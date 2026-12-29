//! Android glue: the NativeActivity entry point and JNI helpers for the
//! "All files access" (`MANAGE_EXTERNAL_STORAGE`) permission screen.
//!
//! On Android 11+ the OS hides other apps' cache folders under
//! `/sdcard/Android/data` until the user grants "All files access". These
//! helpers check that state and open the right settings screen for the app.

use std::sync::{Mutex, OnceLock};

use eframe::NativeOptions;
use jni::objects::{JClass, JObject, JString};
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

/// Last JNI / bridge error, shown in the UI for diagnostics.
static LAST_ERROR: Mutex<Option<String>> = Mutex::new(None);

fn set_error(msg: Option<String>) {
    if let Ok(mut g) = LAST_ERROR.lock() {
        *g = msg;
    }
}

/// Last bridge error message (cleared on the next successful call).
pub fn last_error() -> Option<String> {
    LAST_ERROR.lock().ok().and_then(|g| g.clone())
}

/// Runs `f` with the `ShizukuBridge` JClass. Uses `FindClass` first (works
/// because android-activity sets the thread's context class loader); if that
/// fails it loads the class through the Activity's own class loader, so the
/// bridge also works on devices where the context class loader is missing.
fn with_bridge_class<'l, 'a, R>(
    env: &mut jni::Env<'l>,
    activity: Option<&JObject<'a>>,
    f: impl FnOnce(&mut jni::Env<'l>, &JClass<'l>) -> jni::errors::Result<R>,
) -> jni::errors::Result<R> {
    if let Ok(class) = env.find_class(jni_str!("com/theggsrepo/rustycache/ShizukuBridge")) {
        return f(env, &class);
    }
    env.exception_clear();
    let not_found = || jni::errors::Error::ClassNotFound {
        name: String::from("com.theggsrepo.rustycache.ShizukuBridge"),
    };
    let Some(activity) = activity else {
        return Err(not_found());
    };
    let loader = match env.call_method(
        activity,
        jni_str!("getClassLoader"),
        jni_sig!(() -> java.lang.ClassLoader),
        &[],
    )? {
        jni::JValueOwned::Object(o) => o,
        _ => return Err(not_found()),
    };
    let name = env.new_string("com.theggsrepo.rustycache.ShizukuBridge")?;
    let cls_obj = match env.call_method(
        &loader,
        jni_str!("loadClass"),
        jni_sig!((name: JString) -> java.lang.Class),
        &[JValue::Object(&name)],
    )? {
        jni::JValueOwned::Object(o) => o,
        _ => return Err(not_found()),
    };
    // SAFETY: cls_obj is a local reference to the java.lang.Class object of
    // our own bridge; ownership of the local reference moves into `class`.
    let class = unsafe { JClass::from_raw(env, cls_obj.into_raw() as _) };
    f(env, &class)
}

fn bridge_int(
    env: &mut jni::Env<'_>,
    activity: Option<&JObject<'_>>,
    method: &JNIString,
) -> jni::errors::Result<i32> {
    let res = with_bridge_class(env, activity, |env, class| {
        env.call_static_method(class, method, jni_sig!(() -> jint), &[])
    })?;
    Ok(match res {
        jni::JValueOwned::Int(v) => v,
        _ => 0,
    })
}

fn bridge_void_activity(
    env: &mut jni::Env<'_>,
    activity: &JObject<'_>,
    method: &JNIString,
) -> jni::errors::Result<()> {
    with_bridge_class(env, Some(activity), |env, class| {
        env.call_static_method(
            class,
            method,
            jni_sig!((activity: android.app.Activity) -> void),
            &[JValue::Object(activity)],
        )
    })?;
    Ok(())
}

fn bridge_int_activity(
    env: &mut jni::Env<'_>,
    activity: &JObject<'_>,
    method: &JNIString,
) -> jni::errors::Result<i32> {
    let res = with_bridge_class(env, Some(activity), |env, class| {
        env.call_static_method(
            class,
            method,
            jni_sig!((activity: android.app.Activity) -> jint),
            &[JValue::Object(activity)],
        )
    })?;
    Ok(match res {
        jni::JValueOwned::Int(v) => v,
        _ => 0,
    })
}

fn jvalue_to_string(
    env: &mut jni::Env<'_>,
    res: jni::JValueOwned<'_>,
) -> jni::errors::Result<Option<String>> {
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
}

/// Calls a static bridge method `String f(String)`.
fn bridge_string(
    env: &mut jni::Env<'_>,
    activity: Option<&JObject<'_>>,
    method: &JNIString,
    arg: &str,
) -> jni::errors::Result<Option<String>> {
    let arg_j = env.new_string(arg)?;
    let res = with_bridge_class(env, activity, |env, class| {
        env.call_static_method(
            class,
            method,
            jni_sig!((value: JString) -> JString),
            &[JValue::Object(&arg_j)],
        )
    })?;
    jvalue_to_string(env, res)
}

/// Calls a static bridge method `String f()`.
fn bridge_string0(
    env: &mut jni::Env<'_>,
    activity: Option<&JObject<'_>>,
    method: &JNIString,
) -> jni::errors::Result<Option<String>> {
    let res = with_bridge_class(env, activity, |env, class| {
        env.call_static_method(class, method, jni_sig!(() -> JString), &[])
    })?;
    jvalue_to_string(env, res)
}

fn attach<R>(f: impl FnOnce(&mut jni::Env<'_>) -> jni::errors::Result<R>) -> Result<R, String> {
    let vm = vm().ok_or_else(|| String::from("JavaVM not initialized"))?;
    vm.attach_current_thread(|env| f(env))
        .map_err(|e| e.to_string())
}

fn with_activity<R>(
    f: impl FnOnce(&mut jni::Env<'_>, &JObject<'_>) -> jni::errors::Result<R>,
) -> Result<R, String> {
    let app = APP
        .get()
        .ok_or_else(|| String::from("Activity not available"))?;
    attach(|env| {
        // SAFETY: global JNI reference owned by android-activity.
        let activity =
            unsafe { JObject::from_raw(env, app.activity_as_ptr() as jni::sys::jobject) };
        f(env, &activity)
    })
}

/// True when the Shizuku binder is already held (no active binder request).
pub fn shizuku_connected() -> bool {
    let name = JNIString::new("connected");
    with_activity(|env, activity| bridge_int(env, Some(activity), &name))
        .map(|v| v > 0)
        .unwrap_or(false)
}

/// Picks up the Java-side diagnostic message (if any) and stores it.
fn record_java_error(msg: Option<String>) {
    if let Some(msg) = msg.filter(|s| !s.is_empty()) {
        set_error(Some(msg));
    }
}

/// True when the Shizuku service is running and reachable. On a miss this
/// also asks the Shizuku app to hand its binder over (active pull).
pub fn shizuku_ping() -> bool {
    let ping = JNIString::new("ping");
    let take = JNIString::new("takeLastError");
    let res = with_activity(
        |env, activity| -> jni::errors::Result<(i32, Option<String>)> {
            let v = bridge_int_activity(env, activity, &ping)?;
            let err = if v > 0 {
                None
            } else {
                bridge_string0(env, Some(activity), &take)?
            };
            Ok((v, err))
        },
    );
    match res {
        Ok((v, _)) if v > 0 => {
            set_error(None);
            true
        }
        Ok((_, err)) => {
            record_java_error(err);
            false
        }
        Err(e) => {
            set_error(Some(format!("ping: {e}")));
            false
        }
    }
}

/// True when RustyCache is authorized in Shizuku.
pub fn shizuku_permission() -> bool {
    let name = JNIString::new("permission");
    let take = JNIString::new("takeLastError");
    let res = with_activity(
        |env, activity| -> jni::errors::Result<(i32, Option<String>)> {
            let v = bridge_int(env, Some(activity), &name)?;
            let err = if v > 0 {
                None
            } else {
                bridge_string0(env, Some(activity), &take)?
            };
            Ok((v, err))
        },
    );
    match res {
        Ok((v, _)) if v > 0 => true,
        Ok((_, err)) => {
            record_java_error(err);
            false
        }
        Err(e) => {
            set_error(Some(format!("permission: {e}")));
            false
        }
    }
}

/// Human-readable connection details from the Java bridge (binder state,
/// Shizuku API version, uid, permission, last error).
pub fn shizuku_diagnose() -> Option<String> {
    let name = JNIString::new("diagnose");
    with_activity(|env, activity| bridge_string0(env, Some(activity), &name))
        .ok()
        .flatten()
        .filter(|s| !s.is_empty())
}

/// Asks Shizuku to show its authorization dialog for RustyCache.
pub fn shizuku_request_permission() {
    let name = JNIString::new("requestPermission");
    if let Err(e) = with_activity(|env, activity| bridge_void_activity(env, activity, &name)) {
        set_error(Some(format!("requestPermission: {e}")));
    }
}

/// Opens the Shizuku app; returns true if an activity was started. On failure
/// `last_error()` explains why (not installed vs. launch error).
pub fn shizuku_open_app() -> bool {
    let open = JNIString::new("openShizuku");
    let take_error = JNIString::new("takeLastError");
    let installed = JNIString::new("isInstalled");
    let res = with_activity(|env, activity| -> jni::errors::Result<String> {
        if bridge_int_activity(env, activity, &open)? > 0 {
            return Ok(String::new());
        }
        let launch_err = bridge_string0(env, Some(activity), &take_error)?.unwrap_or_default();
        let is_installed = bridge_int_activity(env, activity, &installed).unwrap_or(0) > 0;
        if !launch_err.is_empty() {
            Ok(if is_installed {
                format!("Shizuku is installed but could not be opened: {launch_err}")
            } else {
                format!("Shizuku is not installed: {launch_err}")
            })
        } else if !is_installed {
            Ok(String::from(
                "Shizuku is not installed (package moe.shizuku.privileged.api not found)",
            ))
        } else {
            Ok(String::from("Shizuku is installed but could not be opened"))
        }
    });
    match res {
        Ok(msg) if msg.is_empty() => {
            set_error(None);
            true
        }
        Ok(msg) => {
            set_error(Some(msg));
            false
        }
        Err(e) => {
            set_error(Some(format!("openShizuku: {e}")));
            false
        }
    }
}

/// Runs a shell command as the shell user through Shizuku's remote-process
/// API. Returns the Java result string ("EXIT:<code>\n<output>") or `None`
/// if the Shizuku binder is not available.
pub fn shizuku_run_command(cmd: &str) -> Option<String> {
    let name = JNIString::new("runCommand");
    let take = JNIString::new("takeLastError");
    let res = with_activity(
        |env, activity| -> jni::errors::Result<(Option<String>, Option<String>)> {
            let out = bridge_string(env, Some(activity), &name, cmd)?;
            let err = if out.is_none() {
                bridge_string0(env, Some(activity), &take)?
            } else {
                None
            };
            Ok((out, err))
        },
    );
    match res {
        Ok((Some(v), _)) => Some(v),
        Ok((None, err)) => {
            record_java_error(err);
            None
        }
        Err(e) => {
            set_error(Some(format!("runCommand: {e}")));
            None
        }
    }
}
