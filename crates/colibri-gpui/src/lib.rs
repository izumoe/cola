//! Embedded GPUI rendering crate for Colibri Mobile.

pub mod emoji;
pub mod feed_view;
pub mod fonts;
pub mod icons;
pub mod theme;

pub use emoji::{
    is_unicode_emoji_grapheme, rasterize_unicode_emoji, register_noto_emoji_font,
    set_noto_emoji_font_path, split_text_and_unicode_emojis, EmojiSegment,
};
pub use feed_view::{mount_colibri_window, ColibriFeedView};
pub use fonts::{register_colibri_fonts, COLIBRI_FONT_FAMILY};
pub use theme::ColibriPalette;

#[cfg(test)]
mod tests {
    use super::*;
    use colibri_state::{CanvasIntent, ColibriStore};
    use colibri_ui_models::{HostEvent, UiAction};
    use gpui::{TestAppContext, VisualTestContext};

    #[gpui::test]
    fn feed_view_mounts_syncs_insets_and_emits_sheet_intent(cx: &mut TestAppContext) {
        let store = ColibriStore::new_demo();
        let store_for_window = store.clone();

        let (view, cx) = cx.add_window_view(move |_window, cx| {
            ColibriFeedView::new(store_for_window, cx)
        });

        // Initial seed is mounted with 36 Colibri messages.
        view.read_with(cx, |v, _| {
            assert_eq!(v.snapshot().items.len(), 36);
        });

        // Apply safe-area + keyboard + composer insets from host.
        store.dispatch_host_event(HostEvent::SafeAreaChanged {
            top: 48.0,
            bottom: 32.0,
            left: 0.0,
            right: 0.0,
        });
        store.dispatch_host_event(HostEvent::ComposerHeightChanged { height: 78.0 });
        store.dispatch_host_event(HostEvent::KeyboardInsetChanged {
            height: 290.0,
            animation_duration_ms: 220,
        });
        cx.run_until_parked();

        view.read_with(cx, |v, _| {
            let insets = v.snapshot().canvas_insets;
            assert!((insets.safe_top - 48.0).abs() < 0.01);
            assert!((insets.bottom - 368.0).abs() < 0.01);
        });

        // Composer submit increases feed item count in the GPUI view.
        store.dispatch_host_event(HostEvent::ComposerSubmitted {
            text: "Hello from GPUI test".into(),
        });
        cx.run_until_parked();

        view.read_with(cx, |v, _| {
            assert_eq!(v.snapshot().items.len(), 37);
            assert_eq!(
                v.snapshot().items.last().unwrap().body,
                "Hello from GPUI test"
            );
        });

        // Simulate tapping the first message -> emits PresentSheet + TriggerHaptic.
        let target_id = store.snapshot().items[0].id.clone();
        store.dispatch_canvas_intent(CanvasIntent::TapMessage {
            message_id: target_id,
        });
        let update = store.drain_bridge_update(0);
        assert!(update
            .actions
            .iter()
            .any(|a| matches!(a, UiAction::PresentSheet { .. })));
        assert!(update
            .actions
            .iter()
            .any(|a| matches!(a, UiAction::TriggerHaptic { .. })));

        // Force a render pass via VisualTestContext to confirm layout/paint succeeds cleanly.
        let _visual: &VisualTestContext = cx;
        cx.refresh().unwrap();
    }
}
