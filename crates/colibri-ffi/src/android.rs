//! Android JNI bridge isolating `gpui-mobile`, `jni 0.22`, and `ndk 0.9`.

use crate::{dispatch_event_json, drain_update_json, global_store, snapshot_json};
use gpui_mobile::android::host::{self, Pointer};
use gpui_mobile::android::jni as gpui_jni;
use jni::errors::Error as JniError;
use jni::objects::{Global, JClass, JFloatArray, JIntArray, JObject, JString};
use jni::sys::{jboolean, jfloat, jint, jlong, jstring, JNI_FALSE, JNI_TRUE};
use jni::{Env, EnvUnowned, Outcome};
use ndk::native_window::NativeWindow;
use std::ffi::c_void;
use std::sync::{Arc, OnceLock};

struct BridgeNotifierTarget {
    global_ref: Global<JObject<'static>>,
}

// Safety: `Global<JObject<'static>>` is a JNI global ref safe to pass across threads
// and invoke from any thread attached via `gpui_jni::with_env`.
unsafe impl Send for BridgeNotifierTarget {}
unsafe impl Sync for BridgeNotifierTarget {}

static BRIDGE_TARGET: OnceLock<BridgeNotifierTarget> = OnceLock::new();

unsafe fn with_unowned_env<T: Default>(
    env_ptr: *mut c_void,
    f: impl FnOnce(&mut Env<'_>) -> Result<T, JniError>,
) -> T {
    if env_ptr.is_null() {
        return T::default();
    }
    let mut unowned = EnvUnowned::from_raw(env_ptr.cast());
    match unowned.with_env(f).into_outcome() {
        Outcome::Ok(val) => val,
        Outcome::Err(err) => {
            log::error!("colibri-ffi: JNI error: {err}");
            T::default()
        }
        Outcome::Panic(_) => {
            log::error!("colibri-ffi: panic caught at JNI boundary");
            T::default()
        }
    }
}

fn make_jstring(env: &mut Env<'_>, s: &str) -> jstring {
    match env.new_string(s) {
        Ok(js) => js.into_raw(),
        Err(err) => {
            log::error!("colibri-ffi: failed to allocate Java string: {err}");
            std::ptr::null_mut()
        }
    }
}

fn read_jstring(env: &mut Env<'_>, raw: jstring) -> Option<String> {
    if raw.is_null() {
        return None;
    }
    let jstr = unsafe { JString::from_raw(env, raw) };
    match jstr.try_to_string(env) {
        Ok(s) => Some(s),
        Err(err) => {
            log::warn!("colibri-ffi: failed to read Java string: {err}");
            None
        }
    }
}

fn surface_to_native_window(env: &mut Env<'_>, surface: *mut c_void) -> Option<NativeWindow> {
    if surface.is_null() {
        log::warn!("colibri-ffi: null Surface passed to JNI");
        return None;
    }
    unsafe { NativeWindow::from_surface(env.get_raw().cast(), surface.cast()) }
}

/// Initialize the Android host, install logger & panic hook, register the notifier,
/// and start the idempotent GPUI render thread.
///
/// # Safety
/// Called by JNI from `dev.colibri.mobile.ColibriBridge.nativeInitHost`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_dev_colibri_mobile_ColibriBridge_nativeInitHost(
    env_ptr: *mut c_void,
    _class: JClass<'_>,
    activity_raw: *mut c_void,
    bridge_raw: *mut c_void,
    data_dir_raw: jstring,
) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("colibri-mobile"),
    );
    gpui_jni::install_panic_hook();

    let mut initialized_store = None;
    with_unowned_env(env_ptr, |env| {
        if let Some(dir) = read_jstring(env, data_dir_raw) {
            let trimmed = dir.trim();
            if !trimmed.is_empty() {
                colibri_gpui::set_noto_emoji_font_path(
                    std::path::PathBuf::from(trimmed).join("fonts/NotoColorEmoji.ttf"),
                );
                initialized_store = Some(crate::init_store_with_data_dir(trimmed));
            }
        }
        let store = initialized_store
            .clone()
            .unwrap_or_else(global_store);

        if !activity_raw.is_null() {
            let activity = JObject::from_raw(env, activity_raw.cast());
            if let Err(err) = gpui_jni::set_host_activity(env, &activity) {
                log::error!("colibri-ffi: set_host_activity failed: {err}");
            }
        }

        if !bridge_raw.is_null() && BRIDGE_TARGET.get().is_none() {
            let bridge_obj = JObject::from_raw(env, bridge_raw.cast());
            if let Ok(global_ref) = env.new_global_ref(&bridge_obj) {
                let _ = BRIDGE_TARGET.set(BridgeNotifierTarget { global_ref });
                store.set_host_notifier(Arc::new(|| {
                    if let Some(target) = BRIDGE_TARGET.get() {
                        let _ = gpui_jni::with_env(|env| {
                            env.call_method(
                                target.global_ref.as_obj(),
                                jni::jni_str!("onNativeStateChanged"),
                                jni::jni_sig!("()V"),
                                &[],
                            )
                            .map(|_| ())
                            .map_err(|e| e.to_string())
                        });
                    }
                }));
            }
        }
        Ok(())
    });

    let store_for_gpui = initialized_store.unwrap_or_else(global_store);
    host::start(move |cx| {
        colibri_gpui::mount_colibri_window(cx, store_for_gpui);
    });
}

/// # Safety
/// Called by JNI from `SurfaceHolder.Callback.surfaceCreated`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_dev_colibri_mobile_ColibriBridge_nativeSurfaceCreated(
    env_ptr: *mut c_void,
    _class: JClass<'_>,
    surface_raw: *mut c_void,
    scale: jfloat,
) {
    with_unowned_env(env_ptr, |env| {
        if let Some(window) = surface_to_native_window(env, surface_raw) {
            host::surface_created(window, scale.max(1.0));
        }
        Ok(())
    });
}

/// # Safety
/// Called by JNI from `SurfaceHolder.Callback.surfaceChanged`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_dev_colibri_mobile_ColibriBridge_nativeSurfaceChanged(
    env_ptr: *mut c_void,
    _class: JClass<'_>,
    surface_raw: *mut c_void,
    scale: jfloat,
) {
    with_unowned_env(env_ptr, |env| {
        if let Some(window) = surface_to_native_window(env, surface_raw) {
            host::surface_created(window, scale.max(1.0));
        }
        Ok(())
    });
}

/// Blocks until the GPUI render thread releases the outgoing `ANativeWindow`.
///
/// # Safety
/// Called by JNI from `SurfaceHolder.Callback.surfaceDestroyed`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_dev_colibri_mobile_ColibriBridge_nativeSurfaceDestroyed(
    _env_ptr: *mut c_void,
    _class: JClass<'_>,
) {
    host::surface_destroyed();
}

/// # Safety
/// Called by JNI from `Activity.onResume`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_dev_colibri_mobile_ColibriBridge_nativeOnResume(
    _env_ptr: *mut c_void,
    _class: JClass<'_>,
) {
    host::resumed();
}

/// # Safety
/// Called by JNI from `Activity.onPause`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_dev_colibri_mobile_ColibriBridge_nativeOnPause(
    _env_ptr: *mut c_void,
    _class: JClass<'_>,
) {
    host::paused();
}

/// # Safety
/// Called by JNI from `SurfaceView.setOnTouchListener`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_dev_colibri_mobile_ColibriBridge_nativeOnTouchEvent(
    env_ptr: *mut c_void,
    _class: JClass<'_>,
    action: jint,
    action_index: jint,
    pointer_ids_raw: *mut c_void,
    xs_raw: *mut c_void,
    ys_raw: *mut c_void,
) -> jboolean {
    if pointer_ids_raw.is_null() || xs_raw.is_null() || ys_raw.is_null() {
        return JNI_FALSE;
    }

    let consumed = with_unowned_env(env_ptr, |env| {
        let id_arr = JIntArray::from_raw(env, pointer_ids_raw.cast());
        let x_arr = JFloatArray::from_raw(env, xs_raw.cast());
        let y_arr = JFloatArray::from_raw(env, ys_raw.cast());

        let count = id_arr.len(env)?;
        let mut ids = vec![0i32; count];
        let mut xs = vec![0f32; count];
        let mut ys = vec![0f32; count];

        id_arr.get_region(env, 0, &mut ids)?;
        x_arr.get_region(env, 0, &mut xs)?;
        y_arr.get_region(env, 0, &mut ys)?;

        let pointers: Vec<Pointer> = (0..count)
            .map(|i| Pointer {
                id: ids[i],
                x: xs[i],
                y: ys[i],
            })
            .collect();

        Ok(host::motion_event(
            action as u32,
            action_index.max(0) as usize,
            &pointers,
        ))
    });

    if consumed {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

/// # Safety
/// Called by JNI from `Activity.dispatchKeyEvent`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_dev_colibri_mobile_ColibriBridge_nativeOnKeyEvent(
    _env_ptr: *mut c_void,
    _class: JClass<'_>,
    key_code: jint,
    action: jint,
    meta_state: jint,
) {
    host::key(key_code, action, meta_state);
}

/// # Safety
/// Called by JNI from `ColibriBridge.dispatchEvent`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_dev_colibri_mobile_ColibriBridge_nativeDispatchHostEvent(
    env_ptr: *mut c_void,
    _class: JClass<'_>,
    event_json: jstring,
) -> jstring {
    with_unowned_env(env_ptr, |env| {
        let response = match read_jstring(env, event_json) {
            Some(json) => dispatch_event_json(&json),
            None => "{\"snapshot\":null,\"actions\":[]}".to_string(),
        };
        Ok(make_jstring(env, &response))
    })
}

/// # Safety
/// Called by JNI from `ColibriBridge.drainUpdates`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_dev_colibri_mobile_ColibriBridge_nativeDrainBridgeUpdate(
    env_ptr: *mut c_void,
    _class: JClass<'_>,
    last_seen_version: jlong,
) -> jstring {
    with_unowned_env(env_ptr, |env| {
        let response = drain_update_json(last_seen_version.max(0) as u64);
        Ok(make_jstring(env, &response))
    })
}

/// # Safety
/// Called by JNI from `ColibriBridge.getSnapshot`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_dev_colibri_mobile_ColibriBridge_nativeGetSnapshot(
    env_ptr: *mut c_void,
    _class: JClass<'_>,
) -> jstring {
    with_unowned_env(env_ptr, |env| {
        let response = snapshot_json();
        Ok(make_jstring(env, &response))
    })
}
