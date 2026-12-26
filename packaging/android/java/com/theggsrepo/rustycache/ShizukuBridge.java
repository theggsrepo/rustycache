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
            return Shizuku.pingBinder() ? 1 : 0;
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

    /** Opens the Shizuku app. Returns 1 if it was launched. */
    public static int openShizuku(Activity activity) {
        try {
            Intent intent = activity.getPackageManager().getLaunchIntentForPackage(SHIZUKU_PKG);
            if (intent == null) {
                return 0;
            }
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            activity.startActivity(intent);
            return 1;
        } catch (Throwable t) {
            return 0;
        }
    }
}
