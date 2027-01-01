//! Embedded iOS bridge wrapping `gpui_mobile::ios::ffi`.

use crate::global_store;

// Force link gpui_mobile so its `gpui_ios_*` C-ABI symbols are exported into the staticlib.
extern crate gpui_mobile;

/// Register the Cola GPUI root window callback with `gpui-mobile` on iOS.
#[unsafe(no_mangle)]
pub extern "C" fn cola_ios_register_app() {
    let store = global_store();
    gpui_mobile::ios::ffi::set_app_callback(Box::new(move |cx| {
        cola_gpui::mount_cola_window(cx, store);
    }));
}

/// Configure `gpui-mobile` for embedded UIViewController hosting and launch the app callback.
#[unsafe(no_mangle)]
pub extern "C" fn cola_ios_start_embedded() {
    gpui_mobile::ios::ffi::gpui_ios_set_embedded();
    cola_ios_register_app();
    gpui_mobile::ios::ffi::run_app();
}

/// Forward physical finger contact state from UIKit so GPUI overscroll releases
/// immediately instead of waiting for synthetic post-fling momentum to end.
#[unsafe(no_mangle)]
pub extern "C" fn cola_ios_set_feed_touch_down(down: bool) {
    cola_gpui::set_feed_touch_down(down);
    if !down {
        global_store().wake_gpui();
    }
}

/// Notify Rust that the app returned to the foreground so live sync wakes/reconnects immediately.
#[unsafe(no_mangle)]
pub extern "C" fn cola_ios_on_resume() {
    global_store().on_app_resumed();
}

/// Notify Rust that the app entered the background so any pending draft write flushes immediately.
#[unsafe(no_mangle)]
pub extern "C" fn cola_ios_on_pause() {
    global_store().on_app_paused();
}
