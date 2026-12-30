//! Direct CBDT Noto Color Emoji rasterizer for non-iOS GPUI canvases.
//!
//! On Android, Linux, and other non-iOS targets, `cosmic-text`'s built-in fallback list checks
//! monochrome symbol/sans fonts (`DejaVu Sans`, `NotoSansSymbols`) before `Noto Color Emoji`,
//! causing emojis like `🔥`, `❤️`, and `⚡` to render as monochrome outlines. Android 13+ also
//! ships COLR v1 system emoji fonts that `swash` cannot render.
//!
//! This module loads a CBDT/CBLC `NotoColorEmoji.ttf` directly via `swash`, shapes single emoji
//! graphemes (including variation selectors, skin tones, flags, keycaps, and ZWJ sequences), and
//! returns cached BGRA `gpui::RenderImage` bitmaps. On iOS, `rasterize_unicode_emoji` always
//! returns `None` so stock GPUI / CoreText uses native Apple Color Emoji.

use gpui::RenderImage;
use std::path::PathBuf;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

/// A contiguous segment produced by [`split_text_and_unicode_emojis`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmojiSegment<'a> {
    Text(&'a str),
    Emoji(&'a str),
}

/// Split `text` into alternating plain text and Unicode emoji grapheme segments.
pub fn split_text_and_unicode_emojis(text: &str) -> Vec<EmojiSegment<'_>> {
    let mut out = Vec::new();
    let mut text_start: Option<usize> = None;
    let mut offset = 0usize;

    for grapheme in text.graphemes(true) {
        let len = grapheme.len();
        if is_unicode_emoji_grapheme(grapheme) {
            if let Some(start) = text_start.take() {
                if start < offset {
                    out.push(EmojiSegment::Text(&text[start..offset]));
                }
            }
            out.push(EmojiSegment::Emoji(grapheme));
        } else if text_start.is_none() {
            text_start = Some(offset);
        }
        offset += len;
    }

    if let Some(start) = text_start {
        if start < text.len() {
            out.push(EmojiSegment::Text(&text[start..]));
        }
    }

    out
}

/// Returns `true` if `grapheme` should be rendered as a color Unicode emoji.
pub fn is_unicode_emoji_grapheme(grapheme: &str) -> bool {
    if grapheme.is_empty() || grapheme.contains('\u{FE0E}') {
        return false;
    }

    if grapheme.is_ascii() {
        return false;
    }

    let mut has_emoji_indicator = false;
    for ch in grapheme.chars() {
        let cp = ch as u32;
        if matches!(cp, 0xFE0F | 0x200D | 0x20E3)
            || (0x1F1E6..=0x1F1FF).contains(&cp)
            || (0x1F000..=0x1FAFF).contains(&cp)
            || is_bmp_emoji_presentation(cp)
        {
            has_emoji_indicator = true;
            break;
        }
    }

    has_emoji_indicator
}

fn is_bmp_emoji_presentation(cp: u32) -> bool {
    matches!(
        cp,
        0x231A..=0x231B
            | 0x23E9..=0x23F3
            | 0x23F8..=0x23FA
            | 0x25FD..=0x25FE
            | 0x2614..=0x2615
            | 0x2648..=0x2653
            | 0x267F
            | 0x2693
            | 0x26A1
            | 0x26AA..=0x26AB
            | 0x26BD..=0x26BE
            | 0x26C4..=0x26C5
            | 0x26CE
            | 0x26D4
            | 0x26EA
            | 0x26F2..=0x26F3
            | 0x26F5
            | 0x26FA
            | 0x26FD
            | 0x2705
            | 0x270A..=0x270B
            | 0x2728
            | 0x274C
            | 0x274E
            | 0x2753..=0x2755
            | 0x2757
            | 0x2764
            | 0x2795..=0x2797
            | 0x27B0
            | 0x27BF
            | 0x2B1B..=0x2B1C
            | 0x2B50
            | 0x2B55
    )
}

#[cfg(target_os = "ios")]
pub fn set_noto_emoji_font_path(_path: PathBuf) {}

#[cfg(target_os = "ios")]
pub fn register_noto_emoji_font(_bytes: Vec<u8>) {}

#[cfg(target_os = "ios")]
pub fn rasterize_unicode_emoji(_grapheme: &str) -> Option<Arc<RenderImage>> {
    None
}

#[cfg(not(target_os = "ios"))]
mod imp {
    use super::*;
    use image::{Frame, RgbaImage};
    use parking_lot::Mutex;
    use smallvec::SmallVec;
    use std::collections::HashMap;
    use std::fs;
    use std::path::Path;
    use std::sync::OnceLock;
    use swash::scale::image::Content;
    use swash::scale::{ScaleContext, StrikeWith};
    use swash::shape::ShapeContext;
    use swash::FontRef;

    struct EmojiRasterizer {
        font_bytes: Option<Arc<Vec<u8>>>,
        attempted_load: bool,
        shape_ctx: ShapeContext,
        scale_ctx: ScaleContext,
        cache: HashMap<String, Option<Arc<RenderImage>>>,
    }

    impl EmojiRasterizer {
        fn new() -> Self {
            Self {
                font_bytes: None,
                attempted_load: false,
                shape_ctx: ShapeContext::new(),
                scale_ctx: ScaleContext::new(),
                cache: HashMap::new(),
            }
        }

        fn ensure_font_loaded(&mut self) -> Option<Arc<Vec<u8>>> {
            if self.attempted_load {
                return self.font_bytes.clone();
            }
            self.attempted_load = true;

            if let Some(path) = CONFIGURED_PATH.lock().clone() {
                if let Some(bytes) = load_cbdt_font_file(&path) {
                    log::info!("colibri-gpui: loaded CBDT emoji font from {}", path.display());
                    let arc = Arc::new(bytes);
                    self.font_bytes = Some(arc.clone());
                    return Some(arc);
                }
            }

            if let Ok(env_path) = std::env::var("COLIBRI_EMOJI_FONT_PATH") {
                let p = PathBuf::from(env_path.trim());
                if !p.as_os_str().is_empty() {
                    if let Some(bytes) = load_cbdt_font_file(&p) {
                        log::info!("colibri-gpui: loaded CBDT emoji font from env {}", p.display());
                        let arc = Arc::new(bytes);
                        self.font_bytes = Some(arc.clone());
                        return Some(arc);
                    }
                }
            }

            let candidates = [
                "/system/fonts/NotoColorEmoji.ttf",
                "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
                "/usr/share/fonts/noto/NotoColorEmoji.ttf",
                "/usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf",
                "/usr/share/fonts/truetype/noto-color-emoji/NotoColorEmoji.ttf",
            ];
            for candidate in candidates {
                let p = Path::new(candidate);
                if let Some(bytes) = load_cbdt_font_file(p) {
                    log::info!("colibri-gpui: loaded CBDT emoji font from {}", p.display());
                    let arc = Arc::new(bytes);
                    self.font_bytes = Some(arc.clone());
                    return Some(arc);
                }
            }

            let workspace_fallback = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../platforms/android/app/src/main/assets/fonts/NotoColorEmoji.ttf");
            if let Some(bytes) = load_cbdt_font_file(&workspace_fallback) {
                log::info!(
                    "colibri-gpui: loaded CBDT emoji font from workspace asset {}",
                    workspace_fallback.display()
                );
                let arc = Arc::new(bytes);
                self.font_bytes = Some(arc.clone());
                return Some(arc);
            }

            log::warn!("colibri-gpui: no CBDT NotoColorEmoji.ttf found; falling back to text glyph rendering");
            None
        }

        fn rasterize(&mut self, grapheme: &str) -> Option<Arc<RenderImage>> {
            if let Some(cached) = self.cache.get(grapheme) {
                return cached.clone();
            }

            let font_bytes = self.ensure_font_loaded()?;
            let result = rasterize_with_font(
                &font_bytes,
                &mut self.shape_ctx,
                &mut self.scale_ctx,
                grapheme,
            );
            self.cache.insert(grapheme.to_string(), result.clone());
            result
        }
    }

    static CONFIGURED_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);
    static RASTERIZER: OnceLock<Mutex<EmojiRasterizer>> = OnceLock::new();

    fn rasterizer() -> &'static Mutex<EmojiRasterizer> {
        RASTERIZER.get_or_init(|| Mutex::new(EmojiRasterizer::new()))
    }

    fn font_has_cbdt_tables(data: &[u8]) -> bool {
        if data.len() < 12 {
            return false;
        }
        let num_tables = u16::from_be_bytes([data[4], data[5]]) as usize;
        let table_dir_end = 12 + num_tables * 16;
        if data.len() < table_dir_end {
            return false;
        }
        for i in 0..num_tables {
            let offset = 12 + i * 16;
            if &data[offset..offset + 4] == b"CBDT" {
                return true;
            }
        }
        false
    }

    fn load_cbdt_font_file(path: &Path) -> Option<Vec<u8>> {
        let bytes = fs::read(path).ok()?;
        if font_has_cbdt_tables(&bytes) {
            Some(bytes)
        } else {
            log::debug!(
                "colibri-gpui: skipping {} (no CBDT bitmap table)",
                path.display()
            );
            None
        }
    }

    fn shape_single_glyph(shape_ctx: &mut ShapeContext, font: FontRef<'_>, input: &str) -> Option<u16> {
        let mut shaper = shape_ctx.builder(font).build();
        shaper.add_str(input);
        let mut ids: SmallVec<[u16; 2]> = SmallVec::new();
        shaper.shape_with(|cluster| {
            for glyph in cluster.glyphs {
                if glyph.id != 0 {
                    ids.push(glyph.id);
                }
            }
        });
        if ids.len() == 1 {
            Some(ids[0])
        } else {
            None
        }
    }

    fn resolve_emoji_glyph_id(
        shape_ctx: &mut ShapeContext,
        font: FontRef<'_>,
        grapheme: &str,
    ) -> Option<u16> {
        if let Some(id) = shape_single_glyph(shape_ctx, font, grapheme) {
            return Some(id);
        }

        if grapheme.contains('\u{FE0F}') {
            let stripped: String = grapheme.chars().filter(|&c| c != '\u{FE0F}').collect();
            if !stripped.is_empty() {
                if let Some(id) = shape_single_glyph(shape_ctx, font, &stripped) {
                    return Some(id);
                }
            }
        } else if grapheme.chars().count() == 1 {
            let with_vs16 = format!("{grapheme}\u{FE0F}");
            if let Some(id) = shape_single_glyph(shape_ctx, font, &with_vs16) {
                return Some(id);
            }
        }

        None
    }

    fn rasterize_with_font(
        font_bytes: &[u8],
        shape_ctx: &mut ShapeContext,
        scale_ctx: &mut ScaleContext,
        grapheme: &str,
    ) -> Option<Arc<RenderImage>> {
        let font = FontRef::from_index(font_bytes, 0)?;
        let glyph_id = resolve_emoji_glyph_id(shape_ctx, font, grapheme)?;

        let mut scaler = scale_ctx.builder(font).build();
        let mut img = scaler.scale_color_bitmap(glyph_id, StrikeWith::LargestSize)?;
        if img.content != Content::Color || img.placement.width == 0 || img.placement.height == 0 {
            return None;
        }

        let expected_len = (img.placement.width as usize)
            .checked_mul(img.placement.height as usize)?
            .checked_mul(4)?;
        if img.data.len() != expected_len {
            return None;
        }

        // GPUI RenderImage expects BGRA byte order.
        for px in img.data.chunks_exact_mut(4) {
            px.swap(0, 2);
        }

        let rgba = RgbaImage::from_raw(img.placement.width, img.placement.height, img.data)?;
        Some(Arc::new(RenderImage::new(SmallVec::from_elem(
            Frame::new(rgba),
            1,
        ))))
    }

    pub fn set_noto_emoji_font_path(path: PathBuf) {
        *CONFIGURED_PATH.lock() = Some(path);
        if let Some(lock) = RASTERIZER.get() {
            let mut guard = lock.lock();
            if guard.font_bytes.is_none() {
                guard.attempted_load = false;
                guard.cache.clear();
            }
        }
    }

    pub fn register_noto_emoji_font(bytes: Vec<u8>) {
        if !font_has_cbdt_tables(&bytes) {
            log::warn!("colibri-gpui: ignoring registered emoji font without CBDT tables");
            return;
        }
        let mut guard = rasterizer().lock();
        guard.font_bytes = Some(Arc::new(bytes));
        guard.attempted_load = true;
        guard.cache.clear();
    }

    pub fn rasterize_unicode_emoji(grapheme: &str) -> Option<Arc<RenderImage>> {
        if !is_unicode_emoji_grapheme(grapheme) {
            return None;
        }
        rasterizer().lock().rasterize(grapheme)
    }
}

#[cfg(not(target_os = "ios"))]
pub use imp::{rasterize_unicode_emoji, register_noto_emoji_font, set_noto_emoji_font_path};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_unicode_emoji_graphemes_accurately() {
        for emoji in [
            "🔥",
            "❤️",
            "👍",
            "🎉",
            "😂",
            "👀",
            "🚀",
            "⚡",
            "✨",
            "👍🏽",
            "🇺🇸",
            "1️⃣",
            "👨‍👩‍👧‍👦",
        ] {
            assert!(
                is_unicode_emoji_grapheme(emoji),
                "expected '{emoji}' to be detected as emoji"
            );
        }

        for non_emoji in ["A", "1", "#", "*", "→", "·", "—", "©", "™", "hello", ""] {
            assert!(
                !is_unicode_emoji_grapheme(non_emoji),
                "expected '{non_emoji}' NOT to be detected as emoji"
            );
        }
    }

    #[test]
    fn splits_text_and_unicode_emojis() {
        let parts = split_text_and_unicode_emojis("website template 🔥🔥🔥");
        assert_eq!(
            parts,
            vec![
                EmojiSegment::Text("website template "),
                EmojiSegment::Emoji("🔥"),
                EmojiSegment::Emoji("🔥"),
                EmojiSegment::Emoji("🔥"),
            ]
        );
    }

    #[cfg(not(target_os = "ios"))]
    #[test]
    fn rasterizes_cbdt_noto_color_emojis() {
        for emoji in ["🔥", "❤️", "👍", "🚀", "⚡", "👍🏽", "🇺🇸", "👨‍👩‍👧‍👦"] {
            let rendered = rasterize_unicode_emoji(emoji);
            assert!(
                rendered.is_some(),
                "expected NotoColorEmoji CBDT bitmap for '{emoji}'"
            );
            let img = rendered.unwrap();
            let sz = img.size(0);
            assert!(
                sz.width.0 > 0 && sz.height.0 > 0,
                "expected non-zero bitmap dimensions for '{emoji}', got {sz:?}"
            );
        }

        // Verify fire emoji has warm orange/red tones in BGRA order (R > B).
        let fire = rasterize_unicode_emoji("🔥").expect("fire bitmap");
        let bytes = fire.as_bytes(0).expect("fire pixels");
        let mut warm_pixels = 0usize;
        let mut blue_dominant_pixels = 0usize;
        for px in bytes.chunks_exact(4) {
            let (b, _g, r, a) = (px[0], px[1], px[2], px[3]);
            if a > 128 {
                if r > b.saturating_add(40) {
                    warm_pixels += 1;
                } else if b > r.saturating_add(40) {
                    blue_dominant_pixels += 1;
                }
            }
        }
        assert!(
            warm_pixels > blue_dominant_pixels && warm_pixels > 50,
            "fire emoji should be orange/red in BGRA (warm={warm_pixels}, blue={blue_dominant_pixels})"
        );

        for non_emoji in ["A", "#", "1", "→"] {
            assert!(
                rasterize_unicode_emoji(non_emoji).is_none(),
                "expected None for non-emoji '{non_emoji}'"
            );
        }
    }
}
