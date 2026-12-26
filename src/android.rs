//! Android glue: the NativeActivity entry point and JNI helpers for the
//! "All files access" (`MANAGE_EXTERNAL_STORAGE`) permission screen.
//!
//! On Android 11+ the OS hides other apps' cache folders under
//! `/sdcard/Android/data` until the user grants "All files access". These
//! helpers check that state and open the right settings screen for the app.

use std::sync::OnceLock;

use eframe::NativeOptions;
use jni::objects::{JObject, JString};
use jni::strings::JNIString;
use jni::{JValue, JavaVM, jni_sig, jni_str};
use winit::platform::android::activity::AndroidApp;

static APP: OnceLock<AndroidApp> = OnceLock::new();

/// Android entry point called by `android-activity`'s `NativeActivity` glue
/// on a dedicated native thread. The `AndroidApp` handle must be handed to
/// eframe/winit so it can create the event loop.
#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    let _ = APP.set(app.clone());
    let options = NativeOptions {
        renderer: eframe::Renderer::Glow,
        android_app: Some(app),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "RustyCache",
        options,
        Box::new(|cc| Ok(Box::new(crate::app::App::new(cc)))),
    );
}

fn vm() -> Option<JavaVM> {
    let app = APP.get()?;
    // SAFETY: the pointer comes from android-activity and stays valid for the
    // lifetime of the process.
    Some(unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) })
}

/// Whether the app currently holds "All files access" (`MANAGE_EXTERNAL_STORAGE`).
/// `None` when the JNI query fails (e.g. before `android_main`).
pub fn all_files_access_granted() -> Option<bool> {
    let vm = vm()?;
    vm.attach_current_thread(|env| -> jni::errors::Result<bool> {
        let res = env.call_static_method(
            jni_str!("android/os/Environment"),
            jni_str!("isExternalStorageManager"),
            jni_sig!(() -> bool),
            &[],
        )?;
        Ok(matches!(res, jni::JValueOwned::Bool(true)))
    })
    .ok()
}

/// Opens the system "All files access" screen for this app. Falls back to the
/// app-details settings page on Android versions without that screen.
/// Returns `true` if an activity was started.
pub fn open_all_files_access_settings() -> bool {
    let Some(app) = APP.get() else {
        return false;
    };
    let Some(vm) = vm() else {
        return false;
    };
    let pkg = crate::targets::android_package().unwrap_or_default();
    let data_uri = format!("package:{pkg}");

    for action in [
        "android.settings.MANAGE_APP_ALL_FILES_ACCESS_PERMISSION",
        "android.settings.APPLICATION_DETAILS_SETTINGS",
    ] {
        let res = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            // SAFETY: the activity pointer is a global JNI reference owned by
            // android-activity; it stays valid for the duration of the call.
            let activity =
                unsafe { JObject::from_raw(env, app.activity_as_ptr() as jni::sys::jobject) };

            let action_str = env.new_string(action)?;
            let intent = env.new_object(
                jni_str!("android/content/Intent"),
                jni_sig!((action: JString) -> void),
                &[JValue::Object(&action_str)],
            )?;

            let uri_str = env.new_string(&data_uri)?;
            let uri = match env.call_static_method(
                jni_str!("android/net/Uri"),
                jni_str!("parse"),
                jni_sig!((uri: JString) -> android.net.Uri),
                &[JValue::Object(&uri_str)],
            )? {
                jni::JValueOwned::Object(o) => o,
                _ => return Ok(()),
            };

            env.call_method(
                &intent,
                jni_str!("setData"),
                jni_sig!((data: android.net.Uri) -> android.content.Intent),
                &[JValue::Object(&uri)],
            )?;

            env.call_method(
                &activity,
                jni_str!("startActivity"),
                jni_sig!((intent: android.content.Intent) -> void),
                &[JValue::Object(&intent)],
            )?;
            Ok(())
        });
        if res.is_ok() {
            return true;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Shizuku bridge: Java class `com.theggsrepo.rustycache.ShizukuBridge`
// (packaging/android/java) wraps the Shizuku API; it is called from here.
// ---------------------------------------------------------------------------

/// Calls a static, zero-argument `int`-returning bridge method.
fn bridge_int(method: &str) -> Option<i32> {
    let vm = vm()?;
    let name = JNIString::new(method);
    vm.attach_current_thread(|env| -> jni::errors::Result<i32> {
        match env.call_static_method(
            jni_str!("com/theggsrepo/rustycache/ShizukuBridge"),
            &name,
            jni_sig!(() -> jint),
            &[],
        )? {
            jni::JValueOwned::Int(v) => Ok(v),
            _ => Ok(0),
        }
    })
    .ok()
}

/// Calls a static bridge method taking the Activity and returning `void`.
fn bridge_void_activity(method: &str) {
    let Some(app) = APP.get() else { return };
    let Some(vm) = vm() else { return };
    let name = JNIString::new(method);
    let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        // SAFETY: global JNI reference owned by android-activity.
        let activity =
            unsafe { JObject::from_raw(env, app.activity_as_ptr() as jni::sys::jobject) };
        env.call_static_method(
            jni_str!("com/theggsrepo/rustycache/ShizukuBridge"),
            &name,
            jni_sig!((activity: android.app.Activity) -> void),
            &[JValue::Object(&activity)],
        )?;
        Ok(())
    });
}

/// Calls a static bridge method taking the Activity and returning `int`.
fn bridge_int_activity(method: &str) -> i32 {
    let Some(app) = APP.get() else { return 0 };
    let Some(vm) = vm() else { return 0 };
    let name = JNIString::new(method);
    vm.attach_current_thread(|env| -> jni::errors::Result<i32> {
        let activity =
            unsafe { JObject::from_raw(env, app.activity_as_ptr() as jni::sys::jobject) };
        match env.call_static_method(
            jni_str!("com/theggsrepo/rustycache/ShizukuBridge"),
            &name,
            jni_sig!((activity: android.app.Activity) -> jint),
            &[JValue::Object(&activity)],
        )? {
            jni::JValueOwned::Int(v) => Ok(v),
            _ => Ok(0),
        }
    })
    .unwrap_or(0)
}

/// True when the Shizuku service is running and reachable.
pub fn shizuku_ping() -> bool {
    bridge_int("ping").unwrap_or(0) > 0
}

/// True when RustyCache is authorized in Shizuku.
pub fn shizuku_permission() -> bool {
    bridge_int("permission").unwrap_or(0) > 0
}

/// True once the Shizuku helper (user) service is connected.
pub fn shizuku_ready() -> bool {
    bridge_int("ready").unwrap_or(0) > 0
}

/// Asks Shizuku to show its authorization dialog for RustyCache.
pub fn shizuku_request_permission() {
    bridge_void_activity("requestPermission");
}

/// Binds the Shizuku helper service (safe to call repeatedly).
pub fn shizuku_bind() {
    bridge_void_activity("bind");
}

/// Opens the Shizuku app; returns true if it was launched.
pub fn shizuku_open_app() -> bool {
    bridge_int_activity("openShizuku") > 0
}

/// Runs a shell command through Shizuku's helper service. Returns the Java
/// result string ("EXIT:<code>\n<output>") or `None` if not connected.
pub fn shizuku_run_command(cmd: &str) -> Option<String> {
    let vm = vm()?;
    vm.attach_current_thread(|env| -> jni::errors::Result<Option<String>> {
        let cmd_j = env.new_string(cmd)?;
        let res = env.call_static_method(
            jni_str!("com/theggsrepo/rustycache/ShizukuBridge"),
            jni_str!("runCommand"),
            jni_sig!((command: JString) -> JString),
            &[JValue::Object(&cmd_j)],
        )?;
        match res {
            jni::JValueOwned::Object(o) => {
                if o.as_raw().is_null() {
                    return Ok(None);
                }
                let s = env.as_cast::<JString>(&o)?;
                Ok(Some(s.to_string()))
            }
            _ => Ok(None),
        }
    })
    .ok()
    .flatten()
}
