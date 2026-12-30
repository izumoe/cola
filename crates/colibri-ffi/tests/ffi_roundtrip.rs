use colibri_ffi::{
    colibri_ffi_dispatch_event, colibri_ffi_drain_update, colibri_ffi_free_string,
    colibri_ffi_get_snapshot, colibri_ffi_init, colibri_ffi_set_notify_callback,
    colibri_ffi_simulate_tap_message,
};
use colibri_ui_models::{BridgeUpdate, HostEvent, SheetAction, UiAction, ViewSnapshot};
use std::ffi::{c_void, CStr, CString};
use std::sync::atomic::{AtomicUsize, Ordering};

static NOTIFY_COUNT: AtomicUsize = AtomicUsize::new(0);

extern "C" fn on_notify(_ctx: *mut c_void) {
    NOTIFY_COUNT.fetch_add(1, Ordering::SeqCst);
}

unsafe fn take_string(ptr: *mut std::os::raw::c_char) -> String {
    assert!(!ptr.is_null(), "expected non-null JSON pointer from FFI");
    let out = CStr::from_ptr(ptr).to_str().unwrap().to_owned();
    colibri_ffi_free_string(ptr);
    out
}

#[test]
fn c_abi_round_trip_supports_snapshot_sheet_and_composer_events() {
    unsafe {
        colibri_ffi_init();
        colibri_ffi_set_notify_callback(Some(on_notify), std::ptr::null_mut());

        let snap_json = take_string(colibri_ffi_get_snapshot());
        let snap: ViewSnapshot = serde_json::from_str(&snap_json).unwrap();
        assert!(snap.items.len() >= 36);
        let target_id = snap.items[0].id.clone();

        // Simulate tapping message in GPUI -> notifier fires + PresentSheet queued.
        let before_notify = NOTIFY_COUNT.load(Ordering::SeqCst);
        let c_id = CString::new(target_id.clone()).unwrap();
        colibri_ffi_simulate_tap_message(c_id.as_ptr());
        assert!(NOTIFY_COUNT.load(Ordering::SeqCst) > before_notify);

        let update_json = take_string(colibri_ffi_drain_update(0));
        let update: BridgeUpdate = serde_json::from_str(&update_json).unwrap();
        let sheet_id = update
            .actions
            .iter()
            .find_map(|a| match a {
                UiAction::PresentSheet { id, .. } => Some(id.clone()),
                _ => None,
            })
            .expect("PresentSheet action expected");

        // Trigger ReplyToMessage from sheet -> dismisses sheet + sets reply banner.
        let ev = HostEvent::SheetActionTriggered {
            sheet_id,
            action: SheetAction::ReplyToMessage {
                message_id: target_id,
            },
        };
        let c_ev = CString::new(serde_json::to_string(&ev).unwrap()).unwrap();
        let reply_json = take_string(colibri_ffi_dispatch_event(c_ev.as_ptr()));
        let reply_update: BridgeUpdate = serde_json::from_str(&reply_json).unwrap();
        assert!(reply_update
            .actions
            .iter()
            .any(|a| matches!(a, UiAction::DismissSheet { .. })));
        assert!(reply_update
            .snapshot
            .as_ref()
            .unwrap()
            .composer
            .reply_to
            .is_some());

        // Clear callback cleanly.
        colibri_ffi_set_notify_callback(None, std::ptr::null_mut());
    }
}
