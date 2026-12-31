//! Dark and light flat-stream palettes for the embedded GPUI canvas.

use cola_ui_models::DynamicPaletteModel;
use gpui::{rgb, rgba, Rgba};

fn with_alpha(rgb24: u32, alpha: u8) -> Rgba {
    rgba((rgb24 << 8) | alpha as u32)
}

#[derive(Debug, Clone, Copy)]
pub struct ColaPalette {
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

impl ColaPalette {
    pub fn for_snapshot(is_dark: bool, dynamic: Option<&DynamicPaletteModel>) -> Self {
        let Some(p) = dynamic else {
            return Self::for_mode(is_dark);
        };
        if is_dark {
            Self {
                canvas_bg: rgb(p.canvas_bg),
                row_active_bg: rgba(0xFFFFFF1C),
                divider: rgba(0xFFFFFF14),
                channel_icon_bg: rgb(p.chip_bg),
                quote_bar: with_alpha(p.text_muted, 0x66),
                embed_bg: rgb(p.embed_bg),
                embed_border: rgba(0xFFFFFF14),
                text_primary: rgb(p.text_primary),
                text_secondary: rgb(p.text_secondary),
                text_muted: rgb(p.text_muted),
                accent: rgb(p.accent),
                accent_soft: with_alpha(p.accent, 0x2E),
                link: rgb(p.link),
                mention_bg: with_alpha(p.accent, 0x3A),
                mention_text: rgb(p.mention_text),
                inline_code_bg: rgb(p.chip_bg),
                chip_bg: rgb(p.chip_bg),
                chip_border: rgba(0xFFFFFF14),
                chip_active_bg: with_alpha(p.accent, 0x33),
                chip_active_border: rgb(p.accent),
                badge_bg: rgb(p.accent),
                bridge_bg: rgba(0x9B59B62B),
                bridge_text: rgb(0xD8B4FE),
                banner_bg: with_alpha(p.accent, 0x22),
                banner_border: rgb(p.accent),
            }
        } else {
            Self {
                canvas_bg: rgb(p.canvas_bg),
                row_active_bg: rgba(0x14141618),
                divider: rgba(0x14141614),
                channel_icon_bg: rgb(p.chip_bg),
                quote_bar: with_alpha(p.text_muted, 0x66),
                embed_bg: rgb(p.embed_bg),
                embed_border: rgba(0x14141614),
                text_primary: rgb(p.text_primary),
                text_secondary: rgb(p.text_secondary),
                text_muted: rgb(p.text_muted),
                accent: rgb(p.accent),
                accent_soft: with_alpha(p.accent, 0x24),
                link: rgb(p.link),
                mention_bg: with_alpha(p.accent, 0x26),
                mention_text: rgb(p.mention_text),
                inline_code_bg: rgb(p.chip_bg),
                chip_bg: rgb(p.chip_bg),
                chip_border: rgba(0x14141614),
                chip_active_bg: with_alpha(p.accent, 0x24),
                chip_active_border: rgb(p.accent),
                badge_bg: rgb(p.accent),
                bridge_bg: rgba(0x9B59B61F),
                bridge_text: rgb(0x6B21A8),
                banner_bg: with_alpha(p.accent, 0x22),
                banner_border: rgb(p.accent),
            }
        }
    }

    pub fn for_mode(is_dark: bool) -> Self {
        if is_dark {
            Self {
                canvas_bg: rgb(0x141416),
                row_active_bg: rgba(0xFFFFFF1C),
                divider: rgba(0xFFFFFF14),
                channel_icon_bg: rgb(0x27272A),
                quote_bar: rgb(0x3F3F46),
                embed_bg: rgb(0x1C1C1F),
                embed_border: rgba(0xFFFFFF14),
                text_primary: rgb(0xF4F4F5),
                text_secondary: rgb(0xD4D4D8),
                text_muted: rgb(0xA1A1AA),
                accent: rgb(0xD97736),
                accent_soft: rgba(0xD977362E),
                link: rgb(0x38BDF8),
                mention_bg: rgba(0xD977363D),
                mention_text: rgb(0xFDBA74),
                inline_code_bg: rgb(0x1F1F23),
                chip_bg: rgb(0x1C1C1F),
                chip_border: rgba(0xFFFFFF14),
                chip_active_bg: rgba(0xD9773633),
                chip_active_border: rgb(0xD97736),
                badge_bg: rgb(0xD97736),
                bridge_bg: rgba(0x9B59B62B),
                bridge_text: rgb(0xD8B4FE),
                banner_bg: rgba(0xD9773622),
                banner_border: rgb(0xD97736),
            }
        } else {
            Self {
                canvas_bg: rgb(0xFAF9F7),
                row_active_bg: rgba(0x14141618),
                divider: rgba(0x14141614),
                channel_icon_bg: rgb(0xE7E5E0),
                quote_bar: rgb(0xC8C4BC),
                embed_bg: rgb(0xF1EFEA),
                embed_border: rgba(0x14141614),
                text_primary: rgb(0x141416),
                text_secondary: rgb(0x3F3F46),
                text_muted: rgb(0x52525B),
                accent: rgb(0xC46121),
                accent_soft: rgba(0xC4612124),
                link: rgb(0x0284C7),
                mention_bg: rgba(0xC4612129),
                mention_text: rgb(0x9A3412),
                inline_code_bg: rgb(0xE7E5E0),
                chip_bg: rgb(0xF1EFEA),
                chip_border: rgba(0x14141614),
                chip_active_bg: rgba(0xC4612124),
                chip_active_border: rgb(0xC46121),
                badge_bg: rgb(0xC46121),
                bridge_bg: rgba(0x9B59B61F),
                bridge_text: rgb(0x6B21A8),
                banner_bg: rgba(0xC461211E),
                banner_border: rgb(0xC46121),
            }
        }
    }
}
