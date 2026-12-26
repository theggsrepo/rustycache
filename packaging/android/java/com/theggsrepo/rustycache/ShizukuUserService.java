package com.theggsrepo.rustycache;

import android.content.Context;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;

/**
 * Runs inside the helper process started by Shizuku (as the shell user,
 * UID 2000). Executes shell commands on behalf of the app.
 *
 * Note: this is not a normal Android Service - Shizuku instantiates this
 * class directly in its own spawned process.
 */
public class ShizukuUserService extends IUserService.Stub {
    public ShizukuUserService() {}

    @SuppressWarnings("unused")
    public ShizukuUserService(Context context) {}

    @Override
    public String runCommand(String command) {
        try {
            Process p = new ProcessBuilder("/system/bin/sh", "-c", command)
                    .redirectErrorStream(true)
                    .start();
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            InputStream in = p.getInputStream();
            byte[] buf = new byte[4096];
            long deadline = System.currentTimeMillis() + 20000;
            while (System.currentTimeMillis() < deadline) {
                if (in.available() > 0) {
                    int n = in.read(buf);
                    if (n < 0) {
                        break;
                    }
                    out.write(buf, 0, n);
                } else if (!p.isAlive()) {
                    break;
                } else {
                    Thread.sleep(10);
                }
            }
            if (p.isAlive()) {
                p.destroy();
            }
            int code = p.waitFor();
            return "EXIT:" + code + "\n" + out.toString("UTF-8");
        } catch (Throwable t) {
            return "ERROR:" + t.toString();
        }
    }
}
