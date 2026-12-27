package com.theggsrepo.rustycache;

import android.app.Activity;
import android.content.ComponentName;
import android.content.Intent;
import android.content.ServiceConnection;
import android.content.pm.PackageManager;
import android.os.IBinder;

import rikka.shizuku.Shizuku;

/**
 * Thin Java layer over the Shizuku API, called from Rust via JNI
 * (see src/android.rs). Shizuku lets an app run code as the shell user
 * (ADB privileges), which is how RustyCache unlocks other apps' caches on
 * Android 11+ without the "All files access" settings toggle.
 */
public final class ShizukuBridge {
    private static final int REQUEST_CODE = 4201;
    private static final String PKG = "com.theggsrepo.rustycache";
    private static final String SHIZUKU_PKG = "moe.shizuku.privileged.api";

    private static volatile IUserService userService;
    private static volatile boolean bound;
    /** Last error message, shown in the app for diagnostics. */
    private static volatile String lastError;

    /** Returns and clears the last error message ("" if none). */
    public static String takeLastError() {
        String e = lastError;
        lastError = null;
        return e == null ? "" : e;
    }

    private static final ServiceConnection CONNECTION = new ServiceConnection() {
        @Override
        public void onServiceConnected(ComponentName name, IBinder binder) {
            try {
                userService = IUserService.Stub.asInterface(binder);
            } catch (Throwable t) {
                userService = null;
            }
        }

        @Override
        public void onServiceDisconnected(ComponentName name) {
            userService = null;
            bound = false;
        }
    };

    private ShizukuBridge() {}

    /** 1 if the Shizuku service is running and reachable. */
    public static int ping() {
        try {
            boolean ok = Shizuku.pingBinder();
            if (!ok) {
                userService = null;
                bound = false;
            }
            return ok ? 1 : 0;
        } catch (Throwable t) {
            lastError = "ping: " + t;
            return 0;
        }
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
            return 0;
        }
    }

    /** Asks Shizuku to show its authorization dialog for this app. */
    public static void requestPermission(Activity activity) {
        try {
            Shizuku.requestPermission(REQUEST_CODE);
        } catch (Throwable ignored) {
        }
    }

    /** Binds the helper user service (safe to call repeatedly). */
    public static void bind(Activity activity) {
        if (bound) {
            return;
        }
        bound = true;
        try {
            Shizuku.UserServiceArgs args = new Shizuku.UserServiceArgs(
                    new ComponentName(PKG, ShizukuUserService.class.getName()))
                    .daemon(false)
                    .processNameSuffix("shizuku")
                    .debuggable(false)
                    .version(1);
            Shizuku.bindUserService(args, CONNECTION);
        } catch (Throwable t) {
            bound = false;
        }
    }

    /** 1 once the helper service is connected. */
    public static int ready() {
        return userService != null ? 1 : 0;
    }

    /** Runs a shell command as the shell user. Returns null if not connected. */
    public static String runCommand(String command) {
        IUserService s = userService;
        if (s == null) {
            return null;
        }
        try {
            return s.runCommand(command);
        } catch (Throwable t) {
            userService = null;
            bound = false;
            return "ERROR:" + t.toString();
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
            lastError = t.toString();
            return 0;
        }
    }
}
