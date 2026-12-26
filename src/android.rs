//! Android glue: the NativeActivity entry point and JNI helpers for the
//! "All files access" (`MANAGE_EXTERNAL_STORAGE`) permission screen.
//!
//! On Android 11+ the OS hides other apps' cache folders under
//! `/sdcard/Android/data` until the user grants "All files access". These
//! helpers check that state and open the right settings screen for the app.

use std::sync::OnceLock;

use eframe::NativeOptions;
use jni::objects::JObject;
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
