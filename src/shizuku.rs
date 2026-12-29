//! Shizuku integration (Android only; no-ops elsewhere).
//!
//! [Shizuku](https://shizuku.rikka.app/) lets apps run code as the shell user
//! (ADB privileges) on a non-rooted device. RustyCache uses it for one thing:
//! running `appops set com.theggsrepo.rustycache MANAGE_EXTERNAL_STORAGE allow`
//! as the shell user, which unlocks other apps' cache folders under
//! `/sdcard/Android/data` for the app process itself — so the normal
//! scanner/cleaner (running in-process) can see and clean them.

/// Shell command that grants RustyCache "All files access" (`appops` can only
/// be changed by the shell/root user; Shizuku provides exactly that).
pub const GRANT_COMMAND: &str =
    "appops set com.theggsrepo.rustycache MANAGE_EXTERNAL_STORAGE allow";

/// True on platforms where Shizuku exists (Android).
pub const fn supported() -> bool {
    cfg!(target_os = "android")
}

/// True when the Shizuku binder is already held — no active request is
/// made (unlike [`ping`], which triggers an active binder pull on a miss).
pub fn connected() -> bool {
    #[cfg(target_os = "android")]
    {
        crate::android::shizuku_connected()
    }
    #[cfg(not(target_os = "android"))]
    {
        false
    }
}

/// Quotes `value` as a single-quoted POSIX shell word.
pub fn shell_quote(value: &str) -> String {
    crate::shell_cache::shell_quote(value)
}

/// True when the Shizuku service is running and reachable.
pub fn ping() -> bool {
    #[cfg(target_os = "android")]
    {
        crate::android::shizuku_ping()
    }
    #[cfg(not(target_os = "android"))]
    {
        false
    }
}

/// True when RustyCache is authorized in Shizuku.
pub fn has_permission() -> bool {
    #[cfg(target_os = "android")]
    {
        crate::android::shizuku_permission()
    }
    #[cfg(not(target_os = "android"))]
    {
        false
    }
}

/// Asks Shizuku to show its authorization dialog.
pub fn request_permission() {
    #[cfg(target_os = "android")]
    crate::android::shizuku_request_permission();
}

/// Human-readable connection details (binder state, Shizuku API version,
/// uid, permission, last bridge error) for the UI and bug reports.
pub fn diagnose() -> Option<String> {
    #[cfg(target_os = "android")]
    {
        crate::android::shizuku_diagnose()
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

/// Runs a shell command as the shell user through Shizuku.
/// Returns `(success, output)`.
pub fn run_command(cmd: &str) -> Result<String, String> {
    #[cfg(target_os = "android")]
    {
        match crate::android::shizuku_run_command(cmd) {
            None => Err(String::from("Shizuku helper service is not connected.")),
            Some(raw) => {
                if let Some(rest) = raw.strip_prefix("ERROR:") {
                    return Err(rest.to_string());
                }
                if raw.starts_with("EXIT:0\n") || raw == "EXIT:0" {
                    Ok(raw.trim_start_matches("EXIT:0").trim().to_string())
                } else {
                    let first = raw.lines().next().unwrap_or("unknown error");
                    Err(format!("command failed ({first})"))
                }
            }
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = cmd;
        Err(String::from("Shizuku is only available on Android."))
    }
}

/// Last Shizuku bridge / JNI error, for diagnostics in the UI (Android only).
pub fn last_error() -> Option<String> {
    #[cfg(target_os = "android")]
    {
        crate::android::last_error()
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

/// Opens the Shizuku app; returns true if it was launched.
pub fn open_app() -> bool {
    #[cfg(target_os = "android")]
    {
        crate::android::shizuku_open_app()
    }
    #[cfg(not(target_os = "android"))]
    {
        false
    }
}
