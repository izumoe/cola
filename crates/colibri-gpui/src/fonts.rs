//! Embedded LINE Seed Sans App typeface registration for stock GPUI.

use gpui::App;
use std::borrow::Cow;

/// OpenType family name shared by `LINE_Seed_Sans_V1.003/App/TTF/LINESeedSans_A_*.ttf`.
pub const COLIBRI_FONT_FAMILY: &str = "LINE Seed Sans App";

const LINE_SEED_SANS_APP_FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/LINESeedSans_A_Th.ttf"),
    include_bytes!("../assets/fonts/LINESeedSans_A_Rg.ttf"),
    include_bytes!("../assets/fonts/LINESeedSans_A_Bd.ttf"),
    include_bytes!("../assets/fonts/LINESeedSans_A_XBd.ttf"),
    include_bytes!("../assets/fonts/LINESeedSans_A_He.ttf"),
];

/// Register bundled LINE Seed Sans App fonts idempotently on `cx`'s `TextSystem`.
pub fn register_colibri_fonts(cx: &App) {
    let text_system = cx.text_system();
    if text_system
        .all_font_names()
        .iter()
        .any(|name| name == COLIBRI_FONT_FAMILY)
    {
        return;
    }

    let fonts = LINE_SEED_SANS_APP_FONTS
        .iter()
        .map(|bytes| Cow::Borrowed(*bytes))
        .collect();
    if let Err(err) = text_system.add_fonts(fonts) {
        log::warn!("colibri-gpui: failed to register {COLIBRI_FONT_FAMILY}: {err:#}");
    }
}
