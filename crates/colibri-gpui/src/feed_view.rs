//! Single-scroll-owner virtualized Colibri feed view built on stock GPUI `ListState`.
//!
//! Renders flat Discord-style message rows (no card surfaces around individual posts),
//! grouped consecutive messages, rich-text facet highlights (`StyledText` / `InteractiveText`),
//! and clickable link embeds.

use crate::theme::ColibriPalette;
use colibri_state::{CanvasIntent, ColibriStore, MediaFormat};
use colibri_ui_models::{
    AttachmentKindModel, FeedItemModel, RichTextSpanModel, ScreenPoint, ViewSnapshot,
};
use gpui::{
    div, img, list, prelude::*, px, rgb, svg, App, Context, FontStyle, FontWeight, HighlightStyle,
    Image, ImageFormat, ImageSource, InteractiveText, ListAlignment, ListOffset, ListState,
    MouseButton, MouseDownEvent, ObjectFit, RenderImage, SharedString, StrikethroughStyle,
    StyledText, UnderlineStyle, Window,
};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

/// Embedded GPUI view rendering the Colibri channel stream.
///
/// Row 0 is a top inset spacer (`snapshot.canvas_insets.top`) plus flat channel intro header,
/// and the last row is a bottom inset spacer (`snapshot.canvas_insets.bottom`) so messages scroll
/// cleanly beneath native floating chrome and stay above the native composer + keyboard.
/// This view never queries platform safe areas directly.
pub struct ColibriFeedView {
    store: Arc<ColibriStore>,
    snapshot: Arc<ViewSnapshot>,
    list_state: ListState,
    last_scroll_seq: u64,
    last_item_count: usize,
    decoded_images: HashMap<String, Arc<RenderImage>>,
    failed_images: HashSet<String>,
}

impl ColibriFeedView {
    pub fn new(store: Arc<ColibriStore>, cx: &mut Context<Self>) -> Self {
        crate::fonts::register_colibri_fonts(cx);
        let snapshot = store.snapshot();
        let item_count = snapshot.items.len();
        let total_rows = item_count + 2; // top spacer + messages + bottom spacer
        let list_state = ListState::new(total_rows, ListAlignment::Bottom, px(360.0));
        let last_scroll_seq = snapshot.scroll_to_bottom_seq;

        let rx = store.subscribe_gpui();
        let weak_store = Arc::downgrade(&store);
        cx.spawn(async move |weak_view, cx| {
            while rx.recv().await.is_ok() {
                let Some(store) = weak_store.upgrade() else {
                    break;
                };
                let next_snapshot = store.snapshot();
                let updated = weak_view.update(cx, |view, cx| {
                    view.apply_snapshot(next_snapshot, cx);
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            store,
            snapshot,
            list_state,
            last_scroll_seq,
            last_item_count: item_count,
            decoded_images: HashMap::new(),
            failed_images: HashSet::new(),
        }
    }

    fn ensure_media_decoded(&mut self, cx: &mut Context<Self>) {
        let mut urls: Vec<String> = Vec::new();
        for item in &self.snapshot.items {
            if let Some(u) = &item.author.avatar_url {
                if !self.decoded_images.contains_key(u) && !self.failed_images.contains(u) {
                    urls.push(u.clone());
                }
            }
            if let Some(r) = &item.reply_to {
                if let Some(u) = &r.author_avatar_url {
                    if !self.decoded_images.contains_key(u) && !self.failed_images.contains(u) {
                        urls.push(u.clone());
                    }
                }
            }
            if let Some(att) = &item.attachment {
                if att.kind == AttachmentKindModel::Image {
                    if let Some(u) = att.preview_url.as_ref().or(att.url.as_ref()) {
                        if !self.decoded_images.contains_key(u) && !self.failed_images.contains(u) {
                            urls.push(u.clone());
                        }
                    }
                }
            }
            for span in &item.rich_spans {
                if let Some(u) = &span.custom_emoji_url {
                    if !self.decoded_images.contains_key(u) && !self.failed_images.contains(u) {
                        urls.push(u.clone());
                    }
                }
            }
            for rx in &item.reactions {
                if let Some(u) = &rx.custom_emoji_url {
                    if !self.decoded_images.contains_key(u) && !self.failed_images.contains(u) {
                        urls.push(u.clone());
                    }
                }
            }
        }
        if urls.is_empty() {
            return;
        }
        let svg_renderer = cx.svg_renderer();
        for url in urls {
            if self.decoded_images.contains_key(&url) || self.failed_images.contains(&url) {
                continue;
            }
            let cached_opt = if url.starts_with("file://") {
                self.store.cached_media(&url)
            } else {
                self.store.request_media(&url)
            };
            let Some(cached) = cached_opt else {
                continue;
            };
            let format = match cached.format {
                MediaFormat::Webp => ImageFormat::Webp,
                MediaFormat::Png => ImageFormat::Png,
                MediaFormat::Jpeg => ImageFormat::Jpeg,
                MediaFormat::Gif => ImageFormat::Gif,
            };
            let image = Image::from_bytes(format, cached.bytes.to_vec());
            match image.to_image_data(svg_renderer.clone()) {
                Ok(render_img) => {
                    self.decoded_images.insert(url, render_img);
                }
                Err(err) => {
                    log::warn!("colibri-gpui: failed to decode media image: {err}");
                    self.failed_images.insert(url);
                }
            }
        }
    }

    pub fn snapshot(&self) -> &Arc<ViewSnapshot> {
        &self.snapshot
    }

    pub fn apply_snapshot(&mut self, next: Arc<ViewSnapshot>, cx: &mut Context<Self>) {
        let new_item_count = next.items.len();
        let new_total_rows = new_item_count + 2;
        let should_scroll_bottom = next.scroll_to_bottom_seq != self.last_scroll_seq;

        if new_item_count != self.last_item_count {
            self.list_state.reset(new_total_rows);
            self.last_item_count = new_item_count;
        }

        self.snapshot = next;

        if should_scroll_bottom && new_total_rows > 0 {
            self.last_scroll_seq = self.snapshot.scroll_to_bottom_seq;
            self.list_state.scroll_to(ListOffset {
                item_ix: new_total_rows - 1,
                offset_in_item: px(0.0),
            });
        }

        cx.notify();
    }

    fn render_top_spacer(&self, palette: ColibriPalette) -> gpui::AnyElement {
        let insets = self.snapshot.canvas_insets;
        let spacer_h = insets.top + 12.0;
        let topic = self.snapshot.channel_topic.trim();
        let channel = SharedString::from(format!("Welcome to #{}", self.snapshot.channel_name));
        let subtitle = if self.snapshot.is_loading_messages {
            SharedString::from("Loading messages from ATProto…")
        } else if !topic.is_empty() {
            SharedString::from(topic.to_string())
        } else {
            SharedString::from(format!(
                "This is the start of the #{} channel.",
                self.snapshot.channel_name
            ))
        };

        let mut intro = div()
            .px(px(16.0))
            .pt(px(12.0))
            .pb(px(14.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .w(px(52.0))
                    .h(px(52.0))
                    .rounded(px(26.0))
                    .bg(palette.channel_icon_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        svg()
                            .data(crate::icons::HASH)
                            .w(px(26.0))
                            .h(px(26.0))
                            .text_color(palette.text_primary),
                    ),
            )
            .child(
                div()
                    .mt(px(4.0))
                    .text_size(px(22.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.text_primary)
                    .child(channel),
            )
            .child(
                div()
                    .text_size(px(13.5))
                    .text_color(palette.text_muted)
                    .child(subtitle),
            );

        if let Some(banner) = &self.snapshot.feed_banner {
            intro = intro.child(
                div()
                    .mt(px(6.0))
                    .px(px(10.0))
                    .py(px(8.0))
                    .rounded(px(8.0))
                    .bg(palette.banner_bg)
                    .border_1()
                    .border_color(palette.banner_border)
                    .text_size(px(12.0))
                    .text_color(palette.text_primary)
                    .child(SharedString::from(banner.clone())),
            );
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .child(div().w_full().h(px(spacer_h)))
            .child(intro)
            .child(div().mx(px(16.0)).h(px(1.0)).bg(palette.divider))
            .child(div().h(px(4.0)))
            .into_any_element()
    }

    fn render_bottom_spacer(&self) -> gpui::AnyElement {
        let spacer_h = self.snapshot.canvas_insets.bottom + 14.0;
        div().w_full().h(px(spacer_h)).into_any_element()
    }

    fn render_inline_text_with_emoji(
        &self,
        text: &str,
        text_size_px: f32,
        line_height_px: f32,
        emoji_size_px: f32,
        text_color: gpui::Rgba,
        bold: bool,
        italic: bool,
        strikethrough: bool,
        underline: bool,
        bg_color: Option<gpui::Rgba>,
    ) -> gpui::AnyElement {
        let segments = crate::emoji::split_text_and_unicode_emojis(text);
        let has_raster = segments.iter().any(|seg| match seg {
            crate::emoji::EmojiSegment::Emoji(g) => crate::emoji::rasterize_unicode_emoji(g).is_some(),
            crate::emoji::EmojiSegment::Text(_) => false,
        });

        if !has_raster {
            let mut el = div()
                .text_size(px(text_size_px))
                .line_height(px(line_height_px))
                .text_color(text_color);
            if bold {
                el = el.font_weight(FontWeight::BOLD);
            }
            if italic {
                el = el.italic();
            }
            if underline {
                el = el.underline();
            }
            if strikethrough {
                el = el.line_through();
            }
            if let Some(bg) = bg_color {
                el = el.bg(bg);
            }
            return el.child(SharedString::from(text.to_string())).into_any_element();
        }

        let mut row = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_y(px(2.0));

        row = self.push_inline_segments_with_emoji(
            row,
            text,
            text_size_px,
            line_height_px,
            emoji_size_px,
            text_color,
            bold,
            italic,
            strikethrough,
            underline,
            bg_color,
        );
        row.into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn push_inline_segments_with_emoji(
        &self,
        mut row: gpui::Div,
        text: &str,
        text_size_px: f32,
        line_height_px: f32,
        emoji_size_px: f32,
        text_color: gpui::Rgba,
        bold: bool,
        italic: bool,
        strikethrough: bool,
        underline: bool,
        bg_color: Option<gpui::Rgba>,
    ) -> gpui::Div {
        let make_text_div = |chunk: String| {
            let mut el = div()
                .text_size(px(text_size_px))
                .line_height(px(line_height_px))
                .text_color(text_color);
            if bold {
                el = el.font_weight(FontWeight::BOLD);
            }
            if italic {
                el = el.italic();
            }
            if underline {
                el = el.underline();
            }
            if strikethrough {
                el = el.line_through();
            }
            if let Some(bg) = bg_color {
                el = el.bg(bg);
            }
            el.child(SharedString::from(chunk))
        };

        for seg in crate::emoji::split_text_and_unicode_emojis(text) {
            match seg {
                crate::emoji::EmojiSegment::Text(slice) => {
                    // Split into word tokens while keeping trailing whitespace attached so flex_wrap
                    // wraps naturally at spaces without inflating spacing around punctuation/emojis.
                    let mut token_start = 0usize;
                    let mut saw_non_ws = false;
                    for (idx, ch) in slice.char_indices() {
                        if ch.is_ascii_whitespace() {
                            if saw_non_ws {
                                let end = idx + ch.len_utf8();
                                // Consume consecutive ASCII spaces with the word.
                                let rest = &slice[end..];
                                let extra_ws = rest
                                    .find(|c: char| !c.is_ascii_whitespace())
                                    .unwrap_or(rest.len());
                                let tok_end = end + extra_ws;
                                if tok_end > token_start {
                                    row = row.child(make_text_div(
                                        slice[token_start..tok_end].to_string(),
                                    ));
                                    token_start = tok_end;
                                    saw_non_ws = false;
                                }
                            }
                        } else {
                            saw_non_ws = true;
                        }
                    }
                    if token_start < slice.len() {
                        let tail = &slice[token_start..];
                        if !tail.is_empty() {
                            row = row.child(make_text_div(tail.to_string()));
                        }
                    }
                }
                crate::emoji::EmojiSegment::Emoji(grapheme) => {
                    if let Some(noto_img) = crate::emoji::rasterize_unicode_emoji(grapheme) {
                        row = row.child(
                            img(ImageSource::Render(noto_img))
                                .w(px(emoji_size_px))
                                .h(px(emoji_size_px))
                                .mx(px(0.5))
                                .flex_shrink_0()
                                .object_fit(ObjectFit::Contain),
                        );
                    } else {
                        row = row.child(make_text_div(grapheme.to_string()));
                    }
                }
            }
        }
        row
    }

    fn render_styled_segment(
        &self,
        id: String,
        text: &str,
        spans: &[RichTextSpanModel],
        palette: ColibriPalette,
    ) -> gpui::AnyElement {
        if spans.is_empty() {
            return self.render_inline_text_with_emoji(
                text,
                15.0,
                21.0,
                19.0,
                palette.text_secondary,
                false,
                false,
                false,
                false,
                None,
            );
        }

        let text_len = text.len();
        let mut highlights: Vec<(Range<usize>, HighlightStyle)> =
            Vec::with_capacity(spans.len());
        let mut link_ranges: Vec<Range<usize>> = Vec::new();
        let mut link_urls: Vec<String> = Vec::new();
        let mut last_end = 0usize;

        for span in spans {
            if span.byte_start < last_end
                || span.byte_start >= span.byte_end
                || span.byte_end > text_len
                || !text.is_char_boundary(span.byte_start)
                || !text.is_char_boundary(span.byte_end)
            {
                continue;
            }
            let range = span.byte_start..span.byte_end;
            last_end = span.byte_end;

            let mut style = HighlightStyle::default();
            if let Some(url) = &span.link_url {
                style.color = Some(palette.link.into());
                style.underline = Some(UnderlineStyle {
                    thickness: px(1.0),
                    color: None,
                    wavy: false,
                });
                link_ranges.push(range.clone());
                link_urls.push(url.clone());
            } else if span.mention_kind.is_some() {
                style.color = Some(palette.mention_text.into());
                style.background_color = Some(palette.mention_bg.into());
                style.font_weight = Some(FontWeight::MEDIUM);
            } else if span.subtext {
                style.color = Some(palette.text_muted.into());
            }

            if span.code {
                style.background_color = Some(palette.inline_code_bg.into());
            }
            if span.spoiler {
                style.background_color = Some(palette.inline_code_bg.into());
                style.color = Some(palette.text_muted.into());
            }
            if span.underline && span.link_url.is_none() {
                style.underline = Some(UnderlineStyle {
                    thickness: px(1.0),
                    color: None,
                    wavy: false,
                });
            }
            if span.bold || span.heading {
                style.font_weight = Some(FontWeight::BOLD);
            }
            if span.italic {
                style.font_style = Some(FontStyle::Italic);
            }
            if span.strikethrough {
                style.strikethrough = Some(StrikethroughStyle {
                    thickness: px(1.0),
                    color: None,
                });
            }

            highlights.push((range, style));
        }

        let styled =
            StyledText::new(SharedString::from(text.to_string())).with_highlights(highlights);

        if link_ranges.is_empty() {
            div()
                .text_size(px(15.0))
                .line_height(px(21.0))
                .text_color(palette.text_secondary)
                .child(styled)
                .into_any_element()
        } else {
            let store_for_links = Arc::clone(&self.store);
            let interactive = InteractiveText::new(SharedString::from(id), styled).on_click(
                link_ranges,
                move |range_ix, _win, cx| {
                    cx.stop_propagation();
                    if let Some(url) = link_urls.get(range_ix) {
                        store_for_links.dispatch_canvas_intent(CanvasIntent::OpenLink {
                            url: url.clone(),
                        });
                    }
                },
            );

            div()
                .text_size(px(15.0))
                .line_height(px(21.0))
                .text_color(palette.text_secondary)
                .child(interactive)
                .into_any_element()
        }
    }

    fn render_clickable_custom_emoji(
        &self,
        id: String,
        span: &RichTextSpanModel,
        render_img: &Arc<RenderImage>,
        size_px: f32,
        fallback_text: &str,
    ) -> gpui::AnyElement {
        let image_el = img(ImageSource::Render(Arc::clone(render_img)))
            .w(px(size_px))
            .h(px(size_px))
            .flex_shrink_0()
            .object_fit(ObjectFit::Contain);

        let Some(uri) = span.custom_emoji_uri.clone() else {
            return image_el.into_any_element();
        };

        let shortcode = span
            .custom_emoji_name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|n| format!(":{}:", n.trim().trim_matches(':')))
            .unwrap_or_else(|| fallback_text.to_string());
        let store_for_emoji = Arc::clone(&self.store);

        div()
            .id(SharedString::from(id))
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .mx(px(1.0))
            .on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                cx.stop_propagation();
                store_for_emoji.dispatch_canvas_intent(CanvasIntent::TapCustomEmoji {
                    uri: uri.clone(),
                    shortcode: shortcode.clone(),
                });
            })
            .child(image_el)
            .into_any_element()
    }

    fn line_has_raster_unicode_emoji(text: &str) -> bool {
        crate::emoji::split_text_and_unicode_emojis(text)
            .iter()
            .any(|seg| match seg {
                crate::emoji::EmojiSegment::Emoji(g) => {
                    crate::emoji::rasterize_unicode_emoji(g).is_some()
                }
                crate::emoji::EmojiSegment::Text(_) => false,
            })
    }

    fn render_body_element(
        &self,
        item: &FeedItemModel,
        palette: ColibriPalette,
    ) -> gpui::AnyElement {
        let body = item.body.as_str();
        let body_len = body.len();

        let decoded_emoji_spans: Vec<(&RichTextSpanModel, &Arc<RenderImage>)> = item
            .rich_spans
            .iter()
            .filter_map(|span| {
                if span.byte_start >= span.byte_end
                    || span.byte_end > body_len
                    || !body.is_char_boundary(span.byte_start)
                    || !body.is_char_boundary(span.byte_end)
                {
                    return None;
                }
                let url = span.custom_emoji_url.as_deref()?;
                let img_ref = self.decoded_images.get(url)?;
                Some((span, img_ref))
            })
            .collect();

        // Check Discord-style jumbo mode: 1..=6 total emojis (custom Bluemoji, Unicode emoji, or mix)
        // with only whitespace outside.
        enum JumboEntry<'a> {
            Custom {
                span: &'a RichTextSpanModel,
                img: &'a Arc<RenderImage>,
                raw: &'a str,
            },
            Unicode(&'a str),
        }

        let mut jumbo_entries: Vec<JumboEntry<'_>> = Vec::new();
        let mut only_emojis_and_ws = true;
        let mut scan_cursor = 0usize;
        fn push_gap_emojis<'a>(gap: &'a str, out: &mut Vec<JumboEntry<'a>>) -> bool {
            for seg in crate::emoji::split_text_and_unicode_emojis(gap) {
                match seg {
                    crate::emoji::EmojiSegment::Text(t) => {
                        if !t.trim().is_empty() {
                            return false;
                        }
                    }
                    crate::emoji::EmojiSegment::Emoji(g) => {
                        out.push(JumboEntry::Unicode(g));
                        if out.len() > 6 {
                            return false;
                        }
                    }
                }
            }
            true
        }
        for (span, render_img) in &decoded_emoji_spans {
            if span.byte_start < scan_cursor
                || !push_gap_emojis(&body[scan_cursor..span.byte_start], &mut jumbo_entries)
            {
                only_emojis_and_ws = false;
                break;
            }
            jumbo_entries.push(JumboEntry::Custom {
                span,
                img: render_img,
                raw: &body[span.byte_start..span.byte_end],
            });
            if jumbo_entries.len() > 6 {
                only_emojis_and_ws = false;
                break;
            }
            scan_cursor = span.byte_end;
        }
        if only_emojis_and_ws && !push_gap_emojis(&body[scan_cursor..], &mut jumbo_entries) {
            only_emojis_and_ws = false;
        }

        if only_emojis_and_ws && !jumbo_entries.is_empty() && jumbo_entries.len() <= 6 {
            let mut row = div()
                .mt(px(2.0))
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(6.0));
            for (idx, entry) in jumbo_entries.into_iter().enumerate() {
                match entry {
                    JumboEntry::Custom { span, img: rimg, raw } => {
                        row = row.child(self.render_clickable_custom_emoji(
                            format!("jumbo-ce-{}-{}", item.id, idx),
                            span,
                            rimg,
                            44.0,
                            raw,
                        ));
                    }
                    JumboEntry::Unicode(g) => {
                        if let Some(noto_img) = crate::emoji::rasterize_unicode_emoji(g) {
                            row = row.child(
                                img(ImageSource::Render(noto_img))
                                    .w(px(40.0))
                                    .h(px(40.0))
                                    .flex_shrink_0()
                                    .object_fit(ObjectFit::Contain),
                            );
                        } else {
                            row = row.child(
                                div()
                                    .text_size(px(36.0))
                                    .line_height(px(42.0))
                                    .child(SharedString::from(g.to_string())),
                            );
                        }
                    }
                }
            }
            return row.into_any_element();
        }

        let body_has_raster_unicode = Self::line_has_raster_unicode_emoji(body);
        if decoded_emoji_spans.is_empty() && !body_has_raster_unicode {
            return self.render_styled_segment(
                format!("body-{}", item.id),
                body,
                &item.rich_spans,
                palette,
            );
        }

        // Mixed text + inline Bluemojis and/or Noto Color Emojis: split by line so plain lines stay pure StyledText.
        let mut col = div().flex().flex_col().gap(px(2.0)).w_full();
        let mut line_start = 0usize;
        let mut line_ix = 0usize;
        loop {
            let next_nl = body[line_start..].find('\n').map(|rel| line_start + rel);
            let line_end = next_nl.unwrap_or(body_len);
            let line_text = &body[line_start..line_end];

            let line_spans: Vec<RichTextSpanModel> = item
                .rich_spans
                .iter()
                .filter_map(|s| {
                    let start = s.byte_start.max(line_start);
                    let end = s.byte_end.min(line_end);
                    if start >= end
                        || !body.is_char_boundary(start)
                        || !body.is_char_boundary(end)
                    {
                        return None;
                    }
                    let mut rebased = s.clone();
                    rebased.byte_start = start - line_start;
                    rebased.byte_end = end - line_start;
                    Some(rebased)
                })
                .collect();

            let has_line_custom_emoji = line_spans.iter().any(|s| {
                s.custom_emoji_url
                    .as_deref()
                    .is_some_and(|u| self.decoded_images.contains_key(u))
            });
            let has_line_unicode_emoji = Self::line_has_raster_unicode_emoji(line_text);

            if !has_line_custom_emoji && !has_line_unicode_emoji {
                col = col.child(self.render_styled_segment(
                    format!("body-{}-l{}", item.id, line_ix),
                    line_text,
                    &line_spans,
                    palette,
                ));
            } else {
                let mut row = div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_y(px(2.0))
                    .w_full();
                let mut cursor = 0usize;
                let mut seg_ix = 0usize;
                let mut ce_ix = 0usize;

                for span in &line_spans {
                    if span.byte_start < cursor || span.byte_end > line_text.len() {
                        continue;
                    }
                    if span.byte_start > cursor {
                        row = self.push_inline_segments_with_emoji(
                            row,
                            &line_text[cursor..span.byte_start],
                            15.0,
                            21.0,
                            19.0,
                            palette.text_secondary,
                            false,
                            false,
                            false,
                            false,
                            None,
                        );
                    }
                    let slice = &line_text[span.byte_start..span.byte_end];
                    if let Some(render_img) = span
                        .custom_emoji_url
                        .as_deref()
                        .and_then(|u| self.decoded_images.get(u))
                    {
                        row = row.child(self.render_clickable_custom_emoji(
                            format!("ce-{}-l{}-{}", item.id, line_ix, ce_ix),
                            span,
                            render_img,
                            22.0,
                            slice,
                        ));
                        ce_ix += 1;
                    } else if span.link_url.is_none()
                        && Self::line_has_raster_unicode_emoji(slice)
                    {
                        let fg = if span.mention_kind.is_some() {
                            palette.mention_text
                        } else if span.subtext || span.spoiler {
                            palette.text_muted
                        } else {
                            palette.text_secondary
                        };
                        let bg = if span.mention_kind.is_some() {
                            Some(palette.mention_bg)
                        } else if span.code || span.spoiler {
                            Some(palette.inline_code_bg)
                        } else {
                            None
                        };
                        row = self.push_inline_segments_with_emoji(
                            row,
                            slice,
                            15.0,
                            21.0,
                            19.0,
                            fg,
                            span.bold || span.heading,
                            span.italic,
                            span.strikethrough,
                            span.underline,
                            bg,
                        );
                    } else {
                        let mut rebased = span.clone();
                        rebased.byte_start = 0;
                        rebased.byte_end = slice.len();
                        row = row.child(self.render_styled_segment(
                            format!("body-{}-l{}-s{}", item.id, line_ix, seg_ix),
                            slice,
                            &[rebased],
                            palette,
                        ));
                        seg_ix += 1;
                    }
                    cursor = span.byte_end;
                }
                if cursor < line_text.len() {
                    row = self.push_inline_segments_with_emoji(
                        row,
                        &line_text[cursor..],
                        15.0,
                        21.0,
                        19.0,
                        palette.text_secondary,
                        false,
                        false,
                        false,
                        false,
                        None,
                    );
                }
                col = col.child(row);
            }

            line_ix += 1;
            match next_nl {
                Some(nl) => line_start = nl + 1,
                None => break,
            }
        }

        col.into_any_element()
    }

    fn render_message_row(
        &self,
        item: &FeedItemModel,
        palette: ColibriPalette,
    ) -> gpui::AnyElement {
        let store_for_row = Arc::clone(&self.store);
        let msg_id_for_row = item.id.clone();
        let grouped = item.grouped_with_prev;

        let leading: gpui::AnyElement = if grouped {
            div().w(px(38.0)).flex_shrink_0().into_any_element()
        } else if let Some(render_img) = item
            .author
            .avatar_url
            .as_deref()
            .and_then(|u| self.decoded_images.get(u))
        {
            img(ImageSource::Render(Arc::clone(render_img)))
                .mt(px(2.0))
                .w(px(38.0))
                .h(px(38.0))
                .rounded(px(19.0))
                .flex_shrink_0()
                .object_fit(ObjectFit::Cover)
                .into_any_element()
        } else {
            let c = item.author.avatar_color;
            let lum = 0.299 * ((c >> 16) & 0xFF) as f32
                + 0.587 * ((c >> 8) & 0xFF) as f32
                + 0.114 * (c & 0xFF) as f32;
            let avatar_text = if lum > 175.0 {
                rgb(0x1E1F22)
            } else {
                rgb(0xFFFFFF)
            };

            div()
                .mt(px(2.0))
                .w(px(38.0))
                .h(px(38.0))
                .rounded(px(19.0))
                .flex_shrink_0()
                .bg(rgb(item.author.avatar_color))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(avatar_text)
                .child(SharedString::from(item.author.initials.clone()))
                .into_any_element()
        };

        let mut content = div()
            .flex()
            .flex_col()
            .gap(px(3.0))
            .flex_1()
            .min_w(px(0.0));

        if !grouped {
            let store_for_menu = Arc::clone(&self.store);
            let msg_id_for_menu = item.id.clone();

            let mut author_line = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(6.0))
                .flex_1()
                .child(
                    div()
                        .text_size(px(15.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.text_primary)
                        .child(SharedString::from(item.author.display_name.clone())),
                );

            if let Some(badge) = &item.author.role_badge {
                author_line = author_line.child(
                    div()
                        .px(px(5.0))
                        .py(px(1.0))
                        .rounded(px(4.0))
                        .bg(palette.badge_bg)
                        .text_size(px(10.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(0xFFFFFF))
                        .child(SharedString::from(badge.clone())),
                );
            }

            if let Some(bridge) = &item.bridged_label {
                author_line = author_line.child(
                    div()
                        .px(px(5.0))
                        .py(px(1.0))
                        .rounded(px(4.0))
                        .bg(palette.bridge_bg)
                        .text_size(px(10.0))
                        .text_color(palette.bridge_text)
                        .child(SharedString::from(bridge.clone())),
                );
            }

            author_line = author_line.child(
                div()
                    .text_size(px(11.5))
                    .text_color(palette.text_muted)
                    .child(SharedString::from(item.timestamp.clone())),
            );
            if item.edited {
                author_line = author_line.child(
                    div()
                        .text_size(px(10.5))
                        .text_color(palette.text_muted)
                        .child("(edited)"),
                );
            }

            let menu_button = div()
                .id(SharedString::from(format!("menu-{}", item.id)))
                .px(px(6.0))
                .py(px(3.0))
                .rounded(px(6.0))
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _win, cx| {
                    cx.stop_propagation();
                    let x = f32::from(event.position.x);
                    let y = f32::from(event.position.y);
                    store_for_menu.dispatch_canvas_intent(CanvasIntent::OpenContextMenu {
                        message_id: msg_id_for_menu.clone(),
                        anchor: ScreenPoint { x, y },
                    });
                })
                .child(
                    svg()
                        .data(crate::icons::DOTS_THREE)
                        .w(px(18.0))
                        .h(px(18.0))
                        .text_color(palette.text_muted),
                );

            content = content.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .w_full()
                    .child(author_line)
                    .child(menu_button),
            );
        }

        // Body with ATProto/Colibri rich-text facets & clickable links.
        content = content.child(self.render_body_element(item, palette));
        if grouped && item.edited {
            content = content.child(
                div()
                    .text_size(px(10.5))
                    .text_color(palette.text_muted)
                    .child("(edited)"),
            );
        }

        // Inline image preview when decoded, or Discord-style embed/attachment card.
        if let Some(att) = &item.attachment {
            let decoded_img = if att.kind == AttachmentKindModel::Image {
                att.preview_url
                    .as_deref()
                    .or(att.url.as_deref())
                    .and_then(|u| self.decoded_images.get(u))
            } else {
                None
            };

            if let Some(render_img) = decoded_img {
                let (box_w, box_h) = match (att.width, att.height) {
                    (Some(w), Some(h)) if w > 0 && h > 0 => {
                        let ratio = (w as f32) / (h as f32);
                        let mut target_w = 280.0_f32;
                        let mut target_h = target_w / ratio;
                        if target_h > 240.0 {
                            target_h = 240.0;
                            target_w = (target_h * ratio).clamp(110.0, 280.0);
                        } else if target_h < 96.0 {
                            target_h = 96.0;
                        }
                        (target_w, target_h)
                    }
                    _ => (260.0, 170.0),
                };

                let mut img_wrap = div()
                    .id(SharedString::from(format!("img-att-{}", item.id)))
                    .mt(px(4.0))
                    .w(px(box_w))
                    .h(px(box_h))
                    .rounded(px(10.0))
                    .overflow_hidden()
                    .border_1()
                    .border_color(palette.embed_border)
                    .child(
                        img(ImageSource::Render(Arc::clone(render_img)))
                            .w(px(box_w))
                            .h(px(box_h))
                            .rounded(px(10.0))
                            .object_fit(ObjectFit::Cover),
                    );

                if let Some(url) = att.url.clone().filter(|u| u.starts_with("http")) {
                    let store_for_att = Arc::clone(&self.store);
                    img_wrap = img_wrap.on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                        cx.stop_propagation();
                        store_for_att.dispatch_canvas_intent(CanvasIntent::OpenLink {
                            url: url.clone(),
                        });
                    });
                }

                content = content.child(img_wrap);
            } else {
                let kind_tag = match att.kind {
                    AttachmentKindModel::Image => "IMAGE",
                    AttachmentKindModel::Link => "LINK",
                    AttachmentKindModel::Code => "CODE",
                    AttachmentKindModel::File => "FILE",
                };
                let mut card = div()
                    .id(SharedString::from(format!("att-{}", item.id)))
                    .mt(px(4.0))
                    .max_w(px(340.0))
                    .flex()
                    .flex_row()
                    .items_stretch()
                    .gap(px(10.0))
                    .pr(px(12.0))
                    .py(px(9.0))
                    .rounded(px(8.0))
                    .bg(palette.embed_bg)
                    .border_1()
                    .border_color(palette.embed_border)
                    .child(
                        div()
                            .w(px(4.0))
                            .rounded_tl(px(7.0))
                            .rounded_bl(px(7.0))
                            .bg(rgb(att.accent_color))
                            .flex_shrink_0(),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .flex_1()
                            .min_w(px(0.0))
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(att.accent_color))
                                    .child(kind_tag),
                            )
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if att.url.is_some() {
                                        palette.link
                                    } else {
                                        palette.text_primary
                                    })
                                    .child(SharedString::from(att.title.clone())),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(palette.text_muted)
                                    .child(SharedString::from(att.subtitle.clone())),
                            ),
                    );

                if let Some(url) = att.url.clone().filter(|u| u.starts_with("http")) {
                    let store_for_att = Arc::clone(&self.store);
                    card = card.on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                        cx.stop_propagation();
                        store_for_att.dispatch_canvas_intent(CanvasIntent::OpenLink {
                            url: url.clone(),
                        });
                    });
                }

                content = content.child(card);
            }
        }

        if !item.reactions.is_empty() || item.thread_reply_count > 0 {
            let mut footer = div()
                .mt(px(4.0))
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(6.0));

            for reaction in &item.reactions {
                let store_for_chip = Arc::clone(&self.store);
                let msg_id_for_chip = item.id.clone();
                let emoji_for_chip = reaction.emoji.clone();
                let chip_bg = if reaction.reacted_by_me {
                    palette.chip_active_bg
                } else {
                    palette.chip_bg
                };
                let chip_border = if reaction.reacted_by_me {
                    palette.chip_active_border
                } else {
                    palette.chip_border
                };
                let decoded_rx_img = reaction
                    .custom_emoji_url
                    .as_deref()
                    .and_then(|u| self.decoded_images.get(u));
                let mut chip = div()
                    .id(SharedString::from(format!(
                        "rx-{}-{}",
                        item.id, reaction.emoji
                    )))
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(px(8.0))
                    .bg(chip_bg)
                    .border_1()
                    .border_color(chip_border)
                    .text_size(px(12.0))
                    .text_color(palette.text_primary)
                    .on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                        cx.stop_propagation();
                        store_for_chip.dispatch_canvas_intent(CanvasIntent::ToggleReaction {
                            message_id: msg_id_for_chip.clone(),
                            emoji: emoji_for_chip.clone(),
                        });
                    });
                if let Some(render_img) = decoded_rx_img {
                    chip = chip
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            img(ImageSource::Render(Arc::clone(render_img)))
                                .w(px(16.0))
                                .h(px(16.0))
                                .flex_shrink_0()
                                .object_fit(ObjectFit::Contain),
                        )
                        .child(SharedString::from(reaction.count.to_string()));
                } else if let Some(noto_img) = crate::emoji::rasterize_unicode_emoji(&reaction.emoji) {
                    chip = chip
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            img(ImageSource::Render(noto_img))
                                .w(px(16.0))
                                .h(px(16.0))
                                .flex_shrink_0()
                                .object_fit(ObjectFit::Contain),
                        )
                        .child(SharedString::from(reaction.count.to_string()));
                } else {
                    let label = format!("{} {}", reaction.emoji, reaction.count);
                    chip = chip.child(SharedString::from(label));
                }
                footer = footer.child(chip);
            }

            if item.thread_reply_count > 0 {
                let thread_label = if item.thread_reply_count == 1 {
                    "1 reply".to_string()
                } else {
                    format!("{} replies", item.thread_reply_count)
                };
                footer = footer.child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded(px(8.0))
                        .bg(palette.accent_soft)
                        .text_size(px(11.5))
                        .text_color(palette.accent)
                        .child(SharedString::from(thread_label)),
                );
            }

            content = content.child(footer);
        }

        let mut row = div()
            .id(SharedString::from(format!("msg-{}", item.id)))
            .w_full()
            .px(px(16.0))
            .pt(px(if grouped { 2.0 } else { 11.0 }))
            .pb(px(3.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .active(|s| s.bg(palette.row_active_bg))
            .on_click(move |_ev, _win, _cx| {
                store_for_row.dispatch_canvas_intent(CanvasIntent::TapMessage {
                    message_id: msg_id_for_row.clone(),
                });
            });

        // Clean flat Discord-style reply indicator above the author row (no box background).
        if let Some(reply) = &item.reply_to {
            let mut reply_row = div()
                .pl(px(18.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .w(px(2.0))
                        .h(px(14.0))
                        .rounded(px(1.0))
                        .bg(palette.quote_bar)
                        .flex_shrink_0(),
                );

            if let Some(render_img) = reply
                .author_avatar_url
                .as_deref()
                .and_then(|u| self.decoded_images.get(u))
            {
                reply_row = reply_row.child(
                    img(ImageSource::Render(Arc::clone(render_img)))
                        .w(px(16.0))
                        .h(px(16.0))
                        .rounded(px(8.0))
                        .flex_shrink_0()
                        .object_fit(ObjectFit::Cover),
                );
            }

            let reply_text = format!("{}  {}", reply.author_name, reply.preview);
            reply_row = reply_row.child(
                div().flex_1().min_w(px(0.0)).child(
                    self.render_inline_text_with_emoji(
                        &reply_text,
                        12.0,
                        16.0,
                        14.0,
                        palette.text_muted,
                        false,
                        false,
                        false,
                        false,
                        None,
                    ),
                ),
            );

            row = row.child(reply_row);
        }

        row.child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_start()
                .gap(px(12.0))
                .child(leading)
                .child(content),
        )
        .into_any_element()
    }
}

impl Render for ColibriFeedView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.ensure_media_decoded(cx);
        let palette = ColibriPalette::for_mode(self.snapshot.is_dark);
        let insets = self.snapshot.canvas_insets;
        let item_count = self.snapshot.items.len();

        let view_entity = cx.entity().clone();
        let virtual_list = list(self.list_state.clone(), move |ix, _window, cx| {
            let view = view_entity.read(cx);
            if ix == 0 {
                view.render_top_spacer(palette)
            } else if ix <= item_count {
                if let Some(item) = view.snapshot.items.get(ix - 1) {
                    view.render_message_row(item, palette)
                } else {
                    div().into_any_element()
                }
            } else {
                view.render_bottom_spacer()
            }
        })
        .size_full();

        div()
            .size_full()
            .font_family(crate::fonts::COLIBRI_FONT_FAMILY)
            .bg(palette.canvas_bg)
            .pl(px(insets.left))
            .pr(px(insets.right))
            .child(virtual_list)
    }
}

/// Mount the Colibri feed view as the root of the embedded GPUI window.
///
/// NOTE: In stock `gpui 0.3.0`, `App::open_window` returns a `Task` that cancels
/// window creation if dropped, so we call `.detach_and_log_err(cx)`.
pub fn mount_colibri_window(cx: &mut App, store: Arc<ColibriStore>) {
    crate::fonts::register_colibri_fonts(cx);
    let task = cx.open_window(
        gpui::WindowOptions {
            window_bounds: None,
            ..Default::default()
        },
        move |_window, cx| cx.new(|cx| ColibriFeedView::new(store, cx)),
    );
    task.detach_and_log_err(cx);
}
