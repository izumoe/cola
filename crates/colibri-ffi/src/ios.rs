//! Embedded iOS bridge wrapping `gpui_mobile::ios::ffi`.

use crate::global_store;

// Force link gpui_mobile so its `gpui_ios_*` C-ABI symbols are exported into the staticlib.
extern crate gpui_mobile;

/// Register the Colibri GPUI root window callback with `gpui-mobile` on iOS.
#[unsafe(no_mangle)]
pub extern "C" fn colibri_ios_register_app() {
    let store = global_store();
    gpui_mobile::ios::ffi::set_app_callback(Box::new(move |cx| {
        colibri_gpui::mount_colibri_window(cx, store);
    }));
}

/// Configure `gpui-mobile` for embedded UIViewController hosting and launch the app callback.
#[unsafe(no_mangle)]
pub extern "C" fn colibri_ios_start_embedded() {
    gpui_mobile::ios::ffi::gpui_ios_set_embedded();
    colibri_ios_register_app();
    gpui_mobile::ios::ffi::run_app();
}
