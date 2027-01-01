#ifndef COLA_FFI_H
#define COLA_FFI_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Shared reactive bridge C-ABI (used on iOS and Linux integration tests). */
void cola_ffi_init(void);
void cola_ffi_init_with_data_dir(const char *data_dir);
char *cola_ffi_get_snapshot(void);
char *cola_ffi_dispatch_event(const char *event_json);
char *cola_ffi_drain_update(uint64_t last_seen_version);
void cola_ffi_set_notify_callback(void (*cb)(void *ctx), void *ctx);
void cola_ffi_free_string(char *ptr);
void cola_ffi_simulate_tap_message(const char *message_id);

/* Embedded iOS host lifecycle helpers wrapping gpui-mobile. */
void cola_ios_register_app(void);
void cola_ios_start_embedded(void);
void cola_ios_set_feed_touch_down(bool down);
void cola_ios_on_resume(void);
void cola_ios_on_pause(void);
void *gpui_ios_get_window(void);
void *gpui_ios_view_controller(void *window);
void gpui_ios_layout_view(void *window);
bool gpui_ios_request_frame(void *window);
void gpui_ios_set_frame_waker(void *window, void (*waker)(void *context), void *context);
void gpui_ios_did_become_active(void *app);
void gpui_ios_will_resign_active(void *app);
void gpui_ios_will_enter_foreground(void *app);
void gpui_ios_did_enter_background(void *app);
void gpui_ios_set_embedded(void);

#ifdef __cplusplus
}
#endif

#endif /* COLA_FFI_H */
