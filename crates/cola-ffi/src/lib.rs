//! Single crate wrapping `gpui-mobile`, JNI (Android), and C/Swift FFI (iOS).
//!
//! All upstream mobile backend types remain private to this crate so bumping
//! `gpui-mobile` only ever touches `cola-ffi`.

use cola_core::FileStore;
use cola_state::{CanvasIntent, ColaStore};
use cola_ui_models::{BridgeUpdate, HostEvent};
use parking_lot::Mutex;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_void};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "ios")]
mod ios;

static STORE: OnceLock<Arc<ColaStore>> = OnceLock::new();
static C_NOTIFY: Mutex<Option<(extern "C" fn(*mut c_void), usize)>> = Mutex::new(None);

/// Initialize the process-wide `ColaStore` backed by atomic `FileStore` persistence.
pub fn init_store_with_data_dir(data_dir: &str) -> Arc<ColaStore> {
    STORE
        .get_or_init(|| {
            let root = PathBuf::from(data_dir);
            let path = root.join("cola_store.json");
            let store = ColaStore::new_with_store(Arc::new(FileStore::new(path)));
            store.set_media_cache_dir(root.join("media_cache"));
            store
        })
        .clone()
}

/// Access (or lazily initialize in demo mode) the process-wide `ColaStore`.
pub fn global_store() -> Arc<ColaStore> {
    STORE.get_or_init(ColaStore::new_demo).clone()
}

fn json_to_c_string<T: serde::Serialize>(value: &T) -> *mut c_char {
    let json = serde_json::to_string(value).unwrap_or_else(|err| {
        format!(
            "{{\"snapshot\":null,\"actions\":[],\"error\":\"{}\"}}",
            err.to_string().replace('"', "'")
        )
    });
    match CString::new(json) {
        Ok(c) => c.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

fn empty_update_json() -> String {
    serde_json::to_string(&BridgeUpdate {
        snapshot: None,
        actions: Vec::new(),
    })
    .unwrap_or_else(|_| "{\"snapshot\":null,\"actions\":[]}".to_string())
}

#[cfg(any(target_os = "ios", target_os = "android"))]
fn snapshot_for_json(
    snapshot: &cola_ui_models::ViewSnapshot,
) -> std::borrow::Cow<'_, cola_ui_models::ViewSnapshot> {
    let mut stripped = snapshot.clone();
    stripped.items = Vec::new();
    std::borrow::Cow::Owned(stripped)
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
fn snapshot_for_json(
    snapshot: &cola_ui_models::ViewSnapshot,
) -> std::borrow::Cow<'_, cola_ui_models::ViewSnapshot> {
    std::borrow::Cow::Borrowed(snapshot)
}

#[cfg(any(target_os = "ios", target_os = "android"))]
fn update_for_json(update: BridgeUpdate) -> BridgeUpdate {
    BridgeUpdate {
        snapshot: update.snapshot.map(|mut s| {
            s.items = Vec::new();
            s
        }),
        actions: update.actions,
    }
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
fn update_for_json(update: BridgeUpdate) -> BridgeUpdate {
    update
}

#[allow(dead_code)]
pub(crate) fn dispatch_event_json(event_json: &str) -> String {
    match serde_json::from_str::<HostEvent>(event_json) {
        Ok(event) => {
            let update = update_for_json(global_store().dispatch_host_event(event));
            serde_json::to_string(&update).unwrap_or_else(|_| empty_update_json())
        }
        Err(err) => {
            log::warn!("cola-ffi: invalid HostEvent JSON: {err}");
            empty_update_json()
        }
    }
}

#[allow(dead_code)]
pub(crate) fn drain_update_json(last_seen_version: u64) -> String {
    let update = update_for_json(global_store().drain_bridge_update(last_seen_version));
    serde_json::to_string(&update).unwrap_or_else(|_| empty_update_json())
}

#[allow(dead_code)]
pub(crate) fn snapshot_json() -> String {
    let snapshot = global_store().snapshot();
    serde_json::to_string(&*snapshot_for_json(&snapshot)).unwrap_or_else(|_| "{}".to_string())
}

/// Initialize the shared Cola store in demo mode (idempotent).
#[unsafe(no_mangle)]
pub extern "C" fn cola_ffi_init() {
    let _ = global_store();
}

/// Initialize the shared Cola store backed by persistent storage inside `data_dir`.
///
/// # Safety
/// `data_dir` must be a valid NUL-terminated UTF-8 C string or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cola_ffi_init_with_data_dir(data_dir: *const c_char) {
    if data_dir.is_null() {
        let _ = global_store();
        return;
    }
    if let Ok(path) = CStr::from_ptr(data_dir).to_str() {
        if !path.trim().is_empty() {
            let _ = init_store_with_data_dir(path.trim());
            return;
        }
    }
    let _ = global_store();
}

/// Return the latest immutable `ViewSnapshot` as a heap-allocated UTF-8 JSON string.
#[unsafe(no_mangle)]
pub extern "C" fn cola_ffi_get_snapshot() -> *mut c_char {
    let snap = global_store().snapshot();
    json_to_c_string(&*snapshot_for_json(&snap))
}

/// Dispatch a `HostEvent` JSON string into Rust and return the resulting `BridgeUpdate` JSON.
///
/// # Safety
/// `event_json` must be a valid NUL-terminated UTF-8 C string or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cola_ffi_dispatch_event(event_json: *const c_char) -> *mut c_char {
    if event_json.is_null() {
        return json_to_c_string(&BridgeUpdate {
            snapshot: None,
            actions: Vec::new(),
        });
    }
    let Ok(input) = CStr::from_ptr(event_json).to_str() else {
        return json_to_c_string(&BridgeUpdate {
            snapshot: None,
            actions: Vec::new(),
        });
    };
    let json = dispatch_event_json(input);
    match CString::new(json) {
        Ok(c) => c.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// Atomically drain pending `UiAction`s and return a new snapshot if newer than `last_seen_version`.
#[unsafe(no_mangle)]
pub extern "C" fn cola_ffi_drain_update(last_seen_version: u64) -> *mut c_char {
    let json = drain_update_json(last_seen_version);
    match CString::new(json) {
        Ok(c) => c.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// Register a C callback invoked whenever Rust queues new host actions or snapshot updates.
#[unsafe(no_mangle)]
pub extern "C" fn cola_ffi_set_notify_callback(
    cb: Option<extern "C" fn(*mut c_void)>,
    ctx: *mut c_void,
) {
    let store = global_store();
    if let Some(func) = cb {
        *C_NOTIFY.lock() = Some((func, ctx as usize));
        store.set_host_notifier(Arc::new(|| {
            let slot = *C_NOTIFY.lock();
            if let Some((cb_fn, raw_ctx)) = slot {
                cb_fn(raw_ctx as *mut c_void);
            }
        }));
    } else {
        *C_NOTIFY.lock() = None;
        store.clear_host_notifier();
    }
}

/// Free a string previously returned by `cola_ffi_*`.
///
/// # Safety
/// `ptr` must be null or a pointer previously returned by this crate's C-ABI functions.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cola_ffi_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        let _ = CString::from_raw(ptr);
    }
}

/// Convenience helper for integration tests simulating a GPUI message tap.
///
/// # Safety
/// `message_id` must be a valid NUL-terminated UTF-8 C string or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cola_ffi_simulate_tap_message(message_id: *const c_char) {
    if message_id.is_null() {
        return;
    }
    if let Ok(id) = CStr::from_ptr(message_id).to_str() {
        global_store().dispatch_canvas_intent(CanvasIntent::TapMessage {
            message_id: id.to_string(),
        });
    }
}
