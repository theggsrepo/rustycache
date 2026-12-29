package com.theggsrepo.rustycache;

import android.app.Activity;
import android.content.ComponentName;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Binder;
import android.os.Bundle;
import android.os.IBinder;
import android.os.Parcel;
import android.os.ParcelFileDescriptor;
import android.os.RemoteException;
import android.os.SystemClock;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;

import moe.shizuku.server.IRemoteProcess;
import moe.shizuku.server.IShizukuService;
import rikka.shizuku.Shizuku;

/**
 * Thin Java layer over the Shizuku API, called from Rust via JNI
 * (see src/android.rs). Shizuku lets an app run code as the shell user
 * (ADB privileges), which is how RustyCache unlocks other apps' caches on
 * Android 11+ without the "All files access" settings toggle.
 *
 * The app receives Shizuku's binder through {@code rikka.shizuku.ShizukuProvider}
 * (declared in AndroidManifest.xml). If that push was missed (for example
 * Shizuku was started after this app), {@link #ping(Activity)} asks the Shizuku
 * app to hand the binder over directly via the REQUEST_BINDER broadcast.
 *
 * Commands run through Shizuku's remote-process API
 * ({@code IShizukuService.newProcess}) — no user-service class loading or
 * second process is involved.
 */
public final class ShizukuBridge {
    private static final int REQUEST_CODE = 4201;
    private static final String PKG = "com.theggsrepo.rustycache";
    private static final String SHIZUKU_PKG = "moe.shizuku.privileged.api";

    /** Last error message, shown in the app for diagnostics. */
    private static volatile String lastError;
    private static volatile IBinder pendingCallback;
    private static volatile long lastRequestTime;

    /** Returns and clears the last error message ("" if none). */
    public static String takeLastError() {
        String e = lastError;
        lastError = null;
        return e == null ? "" : e;
    }

    private static void record(String where, Throwable t) {
        lastError = where + ": " + t;
    }

    private ShizukuBridge() {}

    /**
     * 1 if the Shizuku service is running and reachable. When no binder has
     * been received yet (Shizuku's push protocol can miss apps that were
     * already running when the service started), asks the Shizuku app to
     * hand the binder over directly via the REQUEST_BINDER broadcast.
     */
    public static int ping(Activity activity) {
        try {
            if (Shizuku.pingBinder()) {
                return 1;
            }
            requestBinder(activity);
            return 0;
        } catch (Throwable t) {
            record("ping", t);
            return 0;
        }
    }

    /**
     * Active binder pull: broadcasts rikka.shizuku.intent.action.REQUEST_BINDER
     * to the Shizuku app; its receiver calls the Binder passed in the "data"
     * bundle (transaction code 1) with Shizuku's IBinder + its APK path.
     * Throttled to at most one request per 1.5 s.
     */
    public static void requestBinder(Activity activity) {
        long now = SystemClock.elapsedRealtime();
        if (now - lastRequestTime < 1500) {
            return;
        }
        lastRequestTime = now;
        try {
            IBinder callback = pendingCallback;
            if (callback == null) {
                callback = new Binder() {
                    @Override
                    protected boolean onTransact(int code, Parcel data, Parcel reply, int flags)
                            throws RemoteException {
                        if (code == 1) {
                            try {
                                IBinder shizuku = data.readStrongBinder();
                                try {
                                    data.readString(); // Shizuku APK path (unused)
                                } catch (Throwable ignored) {
                                }
                                if (shizuku != null) {
                                    Shizuku.onBinderReceived(shizuku, PKG);
                                    lastError = null;
                                } else {
                                    lastError = "Shizuku app returned no binder (service not started?)";
                                }
                            } catch (Throwable t) {
                                record("requestBinder callback", t);
                            }
                            return true;
                        }
                        return super.onTransact(code, data, reply, flags);
                    }
                };
                // Keep a strong reference until the Shizuku app calls us back.
                pendingCallback = callback;
            }
            Bundle data = new Bundle();
            data.putBinder("binder", callback);
            Intent intent = new Intent("rikka.shizuku.intent.action.REQUEST_BINDER");
            intent.setPackage(SHIZUKU_PKG);
            intent.addFlags(Intent.FLAG_INCLUDE_STOPPED_PACKAGES);
            intent.putExtra("data", data);
            activity.sendBroadcast(intent);
        } catch (Throwable t) {
            record("requestBinder", t);
        }
    }

    /** 1 if the Shizuku binder is already held (no active request/pull). */
    public static int connected() {
        try {
            return Shizuku.pingBinder() ? 1 : 0;
        } catch (Throwable t) {
            return 0;
        }
    }

    /** Human-readable connection details for the UI / bug reports. */
    public static String diagnose() {
        StringBuilder sb = new StringBuilder();
        try {
            IBinder binder = Shizuku.getBinder();
            boolean ok = binder != null && binder.pingBinder();
            sb.append("binder ").append(ok ? "ok" : "none");
            if (ok) {
                try {
                    sb.append(" · api ").append(Shizuku.getVersion());
                } catch (Throwable t) {
                    sb.append(" · api ?");
                }
                try {
                    sb.append(" · uid ").append(Shizuku.getUid());
                } catch (Throwable t) {
                    sb.append(" · uid ?");
                }
                try {
                    sb.append(" · perm ")
                            .append(Shizuku.checkSelfPermission() == PackageManager.PERMISSION_GRANTED
                                    ? "granted" : "missing");
                } catch (Throwable t) {
                    sb.append(" · perm err ").append(t);
                }
            }
        } catch (Throwable t) {
            sb.append("diagnose err ").append(t);
        }
        String e = lastError;
        if (e != null && !e.isEmpty()) {
            sb.append(" · ").append(e);
        }
        return sb.toString();
    }

    /** 1 if the Shizuku app is installed on this device. */
    public static int isInstalled(Activity activity) {
        try {
            activity.getPackageManager().getPackageInfo(SHIZUKU_PKG, 0);
            return 1;
        } catch (Throwable t) {
            return 0;
        }
    }

    /** 1 if RustyCache is authorized in Shizuku. */
    public static int permission() {
        try {
            return Shizuku.checkSelfPermission() == PackageManager.PERMISSION_GRANTED ? 1 : 0;
        } catch (Throwable t) {
            record("checkSelfPermission", t);
            return 0;
        }
    }

    /** Asks Shizuku to show its authorization dialog for this app. */
    public static void requestPermission(Activity activity) {
        try {
            Shizuku.requestPermission(REQUEST_CODE);
            lastError = null;
        } catch (Throwable t) {
            record("requestPermission", t);
        }
    }

    private static void drain(InputStream in, ByteArrayOutputStream out) {
        try (InputStream s = in) {
            byte[] buf = new byte[4096];
            int n;
            while ((n = s.read(buf)) > 0) {
                out.write(buf, 0, n);
            }
        } catch (Throwable ignored) {
        }
    }

    /**
     * Runs a shell command as the shell user (UID 2000) via Shizuku's remote
     * process API. Returns "EXIT:<code>\n<output>" (stdout + stderr), or null
     * when the Shizuku binder is not available.
     */
    public static String runCommand(String command) {
        try {
            IBinder binder = Shizuku.getBinder();
            if (binder == null || !binder.pingBinder()) {
                lastError = "Shizuku binder not received";
                return null;
            }
            IShizukuService service = IShizukuService.Stub.asInterface(binder);
            IRemoteProcess process = service.newProcess(
                    new String[]{"/system/bin/sh", "-c", command}, null, "/");
            if (process == null) {
                lastError = "Shizuku newProcess returned null";
                return "ERROR:newProcess returned null";
            }
            InputStream stdout = new ParcelFileDescriptor.AutoCloseInputStream(
                    process.getInputStream());
            InputStream stderr = new ParcelFileDescriptor.AutoCloseInputStream(
                    process.getErrorStream());
            final ByteArrayOutputStream errBuf = new ByteArrayOutputStream();
            Thread errReader = new Thread("shizuku-stderr") {
                @Override
                public void run() {
                    drain(stderr, errBuf);
                }
            };
            errReader.setDaemon(true);
            errReader.start();
            ByteArrayOutputStream outBuf = new ByteArrayOutputStream();
            drain(stdout, outBuf);
            int code = process.waitFor();
            try {
                errReader.join(2000);
            } catch (InterruptedException ignored) {
            }
            String output = outBuf.toString("UTF-8") + errBuf.toString("UTF-8");
            return "EXIT:" + code + "\n" + output;
        } catch (Throwable t) {
            record("runCommand", t);
            return "ERROR:" + t;
        }
    }

    /**
     * Opens the Shizuku app. Returns 1 if it was launched. Tries the regular
     * launcher intent first, then resolves the launcher activity explicitly
     * (some ROMs hide launch intents), then the known MainActivity.
     */
    public static int openShizuku(Activity activity) {
        try {
            PackageManager pm = activity.getPackageManager();
            Intent intent = pm.getLaunchIntentForPackage(SHIZUKU_PKG);
            if (intent == null) {
                Intent query = new Intent(Intent.ACTION_MAIN)
                        .addCategory(Intent.CATEGORY_LAUNCHER)
                        .setPackage(SHIZUKU_PKG);
                java.util.List<android.content.pm.ResolveInfo> acts =
                        pm.queryIntentActivities(query, 0);
                if (acts != null && !acts.isEmpty()) {
                    android.content.pm.ActivityInfo ai = acts.get(0).activityInfo;
                    intent = new Intent(Intent.ACTION_MAIN)
                            .addCategory(Intent.CATEGORY_LAUNCHER)
                            .setComponent(new ComponentName(ai.packageName, ai.name));
                } else {
                    intent = new Intent().setComponent(
                            new ComponentName(SHIZUKU_PKG, "moe.shizuku.manager.MainActivity"));
                }
            }
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            activity.startActivity(intent);
            lastError = null;
            return 1;
        } catch (Throwable t) {
            record("openShizuku", t);
            return 0;
        }
    }
}
