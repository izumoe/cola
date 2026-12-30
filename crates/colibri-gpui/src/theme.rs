//! Discord-inspired dark and light flat-stream palettes for the embedded GPUI canvas.

use gpui::{rgb, rgba, Rgba};

#[derive(Debug, Clone, Copy)]
pub struct ColibriPalette {
    pub canvas_bg: Rgba,
    pub row_active_bg: Rgba,
    pub divider: Rgba,
    pub channel_icon_bg: Rgba,
    pub quote_bar: Rgba,
    pub embed_bg: Rgba,
    pub embed_border: Rgba,
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub accent: Rgba,
    pub accent_soft: Rgba,
    pub link: Rgba,
    pub mention_bg: Rgba,
    pub mention_text: Rgba,
    pub inline_code_bg: Rgba,
    pub chip_bg: Rgba,
    pub chip_border: Rgba,
    pub chip_active_bg: Rgba,
    pub chip_active_border: Rgba,
    pub badge_bg: Rgba,
    pub bridge_bg: Rgba,
    pub bridge_text: Rgba,
    pub banner_bg: Rgba,
    pub banner_border: Rgba,
}

impl ColibriPalette {
    pub fn for_mode(is_dark: bool) -> Self {
        if is_dark {
            // Flat Discord dark stream: #313338 canvas, #2B2D31 embeds only, #00A8FC links.
            Self {
                canvas_bg: rgb(0x313338),
                row_active_bg: rgba(0xFFFFFF0D),
                divider: rgba(0xFFFFFF14),
                channel_icon_bg: rgb(0x41434A),
                quote_bar: rgb(0x4E5058),
                embed_bg: rgb(0x2B2D31),
                embed_border: rgb(0x3F4147),
                text_primary: rgb(0xF2F3F5),
                text_secondary: rgb(0xDBDEE1),
                text_muted: rgb(0x949BA4),
                accent: rgb(0x7984F5),
                accent_soft: rgba(0x5865F22B),
                link: rgb(0x00A8FC),
                mention_bg: rgba(0x5865F240),
                mention_text: rgb(0xC9CDFB),
                inline_code_bg: rgb(0x1E1F22),
                chip_bg: rgb(0x2B2D31),
                chip_border: rgba(0xFFFFFF18),
                chip_active_bg: rgba(0x5865F23A),
                chip_active_border: rgb(0x5865F2),
                badge_bg: rgb(0x5865F2),
                bridge_bg: rgba(0x9B59B630),
                bridge_text: rgb(0xD8B4FE),
                banner_bg: rgba(0xFEE75C22),
                banner_border: rgb(0xFEE75C),
            }
        } else {
            Self {
                canvas_bg: rgb(0xFFFFFF),
                row_active_bg: rgba(0x0606070B),
                divider: rgba(0x06060714),
                channel_icon_bg: rgb(0xE3E5E8),
                quote_bar: rgb(0xC4C9CE),
                embed_bg: rgb(0xF2F3F5),
                embed_border: rgb(0xE3E5E8),
                text_primary: rgb(0x060607),
                text_secondary: rgb(0x2E3338),
                text_muted: rgb(0x5C626A),
                accent: rgb(0x5865F2),
                accent_soft: rgba(0x5865F21E),
                link: rgb(0x006CE7),
                mention_bg: rgba(0x5865F222),
                mention_text: rgb(0x4752C4),
                inline_code_bg: rgb(0xE3E5E8),
                chip_bg: rgb(0xF2F3F5),
                chip_border: rgb(0xD4D7DC),
                chip_active_bg: rgba(0x5865F226),
                chip_active_border: rgb(0x5865F2),
                badge_bg: rgb(0x5865F2),
                bridge_bg: rgba(0x9B59B61F),
                bridge_text: rgb(0x6B21A8),
                banner_bg: rgba(0xFEE75C33),
                banner_border: rgb(0xD9A900),
            }
        }
    }
}
