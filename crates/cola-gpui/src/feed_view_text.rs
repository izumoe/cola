use super::*;

impl ColaFeedView {
    pub(super) fn render_inline_text_with_emoji(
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
            crate::emoji::EmojiSegment::Emoji(g) => {
                crate::emoji::rasterize_unicode_emoji(g).is_some()
            }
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
            return el
                .child(SharedString::from(text.to_string()))
                .into_any_element();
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
    pub(super) fn push_inline_segments_with_emoji(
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

    pub(super) fn is_mention_of_me(&self, span: &RichTextSpanModel, slice: &str) -> bool {
        let token = slice.trim().trim_start_matches('@');
        match span.mention_kind {
            Some(MentionKindModel::User) => {
                if let (Some(target_did), Some(my_did)) = (
                    span.mention_did.as_deref().filter(|d| !d.is_empty()),
                    self.snapshot.auth.did.as_deref().filter(|d| !d.is_empty()),
                ) {
                    if target_did == my_did {
                        return true;
                    }
                }
                if token.eq_ignore_ascii_case("everyone") || token.eq_ignore_ascii_case("here") {
                    return true;
                }
                if let Some(my_handle) = self
                    .snapshot
                    .auth
                    .handle
                    .as_deref()
                    .map(|h| h.trim().trim_start_matches('@'))
                    .filter(|h| !h.is_empty())
                {
                    if token.eq_ignore_ascii_case(my_handle) {
                        return true;
                    }
                }
                false
            }
            Some(MentionKindModel::Role) => {
                token.eq_ignore_ascii_case("everyone") || token.eq_ignore_ascii_case("here")
            }
            _ => false,
        }
    }

    pub(super) fn render_styled_segment(
        &self,
        id: String,
        text: &str,
        spans: &[RichTextSpanModel],
        palette: ColaPalette,
        view_entity: &Entity<Self>,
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
        let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::with_capacity(spans.len());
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
                if self.is_mention_of_me(span, &text[range.clone()]) {
                    style.background_color = Some(palette.mention_bg.into());
                }
                style.font_weight = Some(FontWeight::MEDIUM);
                if span.mention_kind == Some(MentionKindModel::Channel) {
                    let ch_name = text[range.clone()].trim().trim_start_matches('#');
                    if !ch_name.is_empty() {
                        link_ranges.push(range.clone());
                        link_urls.push(format!("#{ch_name}"));
                    }
                } else if span.mention_kind == Some(MentionKindModel::User) {
                    if let Some(did) = span.mention_did.as_deref().filter(|d| !d.is_empty()) {
                        link_ranges.push(range.clone());
                        link_urls.push(format!("mention:{did}"));
                    }
                }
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
            let view_for_links = view_entity.clone();
            let interactive = InteractiveText::new(SharedString::from(id), styled).on_click(
                link_ranges,
                move |range_ix, _win, cx| {
                    cx.stop_propagation();
                    view_for_links.update(cx, |view, cx| {
                        view.clear_pressed_message(cx);
                    });
                    if let Some(url) = link_urls.get(range_ix) {
                        if let Some(did) = url.strip_prefix("mention:") {
                            store_for_links.dispatch_canvas_intent(CanvasIntent::TapAuthor {
                                did: did.to_string(),
                            });
                        } else {
                            store_for_links.dispatch_canvas_intent(CanvasIntent::OpenLink {
                                url: url.clone(),
                            });
                        }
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

    pub(super) fn is_custom_emoji_pending(&self, url: Option<&str>, uri: Option<&str>) -> bool {
        match url {
            Some(u) => !self.failed_images.contains(u),
            None => uri.is_some(),
        }
    }

    pub(super) fn render_clickable_custom_emoji(
        &self,
        id: String,
        span: &RichTextSpanModel,
        render_img: &Arc<RenderImage>,
        size_px: f32,
        fallback_text: &str,
        view_entity: &Entity<Self>,
    ) -> gpui::AnyElement {
        let inner_img = img(ImageSource::Render(Arc::clone(render_img)))
            .max_w(px(size_px))
            .max_h(px(size_px))
            .object_fit(ObjectFit::Contain);
        let inner_el = if self.snapshot.animate_gifs {
            inner_img
                .id(SharedString::from(format!("img-{id}")))
                .into_any_element()
        } else {
            inner_img.into_any_element()
        };
        let image_el = div()
            .w(px(size_px))
            .h(px(size_px))
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .child(inner_el);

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
        let view_for_emoji = view_entity.clone();

        div()
            .id(SharedString::from(id))
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .mx(px(1.0))
            .on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                cx.stop_propagation();
                view_for_emoji.update(cx, |view, cx| {
                    view.clear_pressed_message(cx);
                });
                store_for_emoji.dispatch_canvas_intent(CanvasIntent::TapCustomEmoji {
                    uri: uri.clone(),
                    shortcode: shortcode.clone(),
                });
            })
            .child(image_el)
            .into_any_element()
    }

    pub(super) fn is_inline_channel_or_message_pill(
        span: &RichTextSpanModel,
    ) -> Option<(&str, ColibriInternalLink)> {
        let url = span.link_url.as_deref()?;
        let parsed = parse_colibri_internal_link(url)?;
        match parsed {
            ColibriInternalLink::Navigate { .. } | ColibriInternalLink::MessageUri { .. } => {
                Some((url, parsed))
            }
            ColibriInternalLink::EmojiPack { .. } | ColibriInternalLink::Invite { .. } => None,
        }
    }

    pub(super) fn render_channel_or_message_pill(
        &self,
        id: String,
        url: &str,
        parsed: &ColibriInternalLink,
        palette: ColaPalette,
        view_entity: &Entity<Self>,
    ) -> gpui::AnyElement {
        let resolved_name = self.store.resolve_internal_link_channel_name(parsed);
        let has_access = resolved_name.is_some();
        let is_message = matches!(
            parsed,
            ColibriInternalLink::MessageUri { .. }
                | ColibriInternalLink::Navigate {
                    message: Some(_),
                    ..
                }
        );
        let label = resolved_name.unwrap_or_else(|| "unknown".to_string());
        let bg = if has_access {
            palette.mention_bg
        } else {
            palette.chip_bg
        };
        let fg = if has_access {
            palette.mention_text
        } else {
            palette.text_muted
        };

        let mut pill = div()
            .id(SharedString::from(id))
            .px(px(6.0))
            .py(px(1.5))
            .mx(px(1.0))
            .rounded(px(5.0))
            .bg(bg)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .child(
                svg()
                    .data(crate::icons::HASH)
                    .w(px(13.0))
                    .h(px(13.0))
                    .flex_shrink_0()
                    .text_color(fg),
            )
            .child(
                div()
                    .text_size(px(14.0))
                    .line_height(px(18.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(fg)
                    .child(SharedString::from(label)),
            );

        if is_message {
            pill = pill
                .child(
                    svg()
                        .data(crate::icons::CHEVRON_RIGHT)
                        .w(px(10.0))
                        .h(px(10.0))
                        .flex_shrink_0()
                        .text_color(palette.text_muted),
                )
                .child(
                    svg()
                        .data(crate::icons::CHAT_BUBBLE)
                        .w(px(13.0))
                        .h(px(13.0))
                        .flex_shrink_0()
                        .text_color(fg),
                );
        }

        let can_dispatch = has_access || matches!(parsed, ColibriInternalLink::MessageUri { .. });
        let url_owned = url.to_string();
        let store_for_pill = Arc::clone(&self.store);
        let view_for_pill = view_entity.clone();
        pill = pill.on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
            cx.stop_propagation();
            view_for_pill.update(cx, |view, cx| {
                view.clear_pressed_message(cx);
            });
            if can_dispatch {
                store_for_pill.dispatch_canvas_intent(CanvasIntent::OpenLink {
                    url: url_owned.clone(),
                });
            }
        });

        pill.into_any_element()
    }

    pub(super) fn line_has_raster_unicode_emoji(text: &str) -> bool {
        crate::emoji::split_text_and_unicode_emojis(text)
            .iter()
            .any(|seg| match seg {
                crate::emoji::EmojiSegment::Emoji(g) => {
                    crate::emoji::rasterize_unicode_emoji(g).is_some()
                }
                crate::emoji::EmojiSegment::Text(_) => false,
            })
    }

    pub(super) fn render_body_element(
        &self,
        item: &FeedItemModel,
        palette: ColaPalette,
        view_entity: &Entity<Self>,
    ) -> gpui::AnyElement {
        let body = item.body.as_str();
        let body_len = body.len();

        let decoded_emoji_spans: Vec<(&RichTextSpanModel, Option<&Arc<RenderImage>>)> = item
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
                if !self.is_custom_emoji_pending(
                    span.custom_emoji_url.as_deref(),
                    span.custom_emoji_uri.as_deref(),
                ) {
                    return None;
                }
                let img_ref = span
                    .custom_emoji_url
                    .as_deref()
                    .and_then(|u| self.decoded_images.get(u));
                Some((span, img_ref))
            })
            .collect();

        // Check Discord-style jumbo mode: 1..=6 total emojis (custom Bluemoji, Unicode emoji, or mix)
        // with only whitespace outside.
        enum JumboEntry<'a> {
            Custom {
                span: &'a RichTextSpanModel,
                img: Option<&'a Arc<RenderImage>>,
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
                img: *render_img,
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
                    JumboEntry::Custom {
                        span,
                        img: Some(rimg),
                        raw,
                    } => {
                        row = row.child(self.render_clickable_custom_emoji(
                            format!("jumbo-ce-{}-{}", item.id, idx),
                            span,
                            rimg,
                            44.0,
                            raw,
                            view_entity,
                        ));
                    }
                    JumboEntry::Custom { img: None, .. } => {
                        row = row.child(
                            div()
                                .w(px(44.0))
                                .h(px(44.0))
                                .mx(px(1.0))
                                .rounded(px(10.0))
                                .bg(palette.embed_bg)
                                .flex_shrink_0(),
                        );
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
        let body_has_special_spans = item.rich_spans.iter().any(|s| {
            Self::is_inline_channel_or_message_pill(s).is_some()
                || s.spoiler
                || s.code_block
                || s.heading_level.is_some()
                || s.list_ordered.is_some()
                || s.time_label.is_some()
        });
        let body_has_blockquote = body.lines().any(|l| l.starts_with("> ") || l == ">");
        if decoded_emoji_spans.is_empty()
            && !body_has_raster_unicode
            && !body_has_special_spans
            && !body_has_blockquote
        {
            return self.render_styled_segment(
                format!("body-{}", item.id),
                body,
                &item.rich_spans,
                palette,
                view_entity,
            );
        }

        struct ParsedLine<'a> {
            line_ix: usize,
            line_text: &'a str,
            line_spans: Vec<RichTextSpanModel>,
            is_code_block: bool,
            code_lang: Option<String>,
            heading_level: Option<u8>,
            list_ordered: Option<bool>,
            is_blockquote: bool,
        }

        let mut parsed_lines: Vec<ParsedLine<'_>> = Vec::new();
        let mut line_start = 0usize;
        let mut line_ix = 0usize;
        loop {
            let next_nl = body[line_start..].find('\n').map(|rel| line_start + rel);
            let line_end = next_nl.unwrap_or(body_len);
            let raw_line_text = &body[line_start..line_end];

            let mut line_spans: Vec<RichTextSpanModel> = item
                .rich_spans
                .iter()
                .filter_map(|s| {
                    let start = s.byte_start.max(line_start);
                    let end = s.byte_end.min(line_end);
                    if start >= end || !body.is_char_boundary(start) || !body.is_char_boundary(end)
                    {
                        return None;
                    }
                    let mut rebased = s.clone();
                    rebased.byte_start = start - line_start;
                    rebased.byte_end = end - line_start;
                    Some(rebased)
                })
                .collect();

            let inside_code_block_span = item
                .rich_spans
                .iter()
                .find(|s| s.code_block && s.byte_start <= line_start && s.byte_end >= line_end);
            let is_code_block = (!line_spans.is_empty()
                && line_spans.iter().all(|s| s.code_block)
                && line_spans.first().is_some_and(|s| s.byte_start == 0)
                && line_spans
                    .last()
                    .is_some_and(|s| s.byte_end == raw_line_text.len()))
                || (raw_line_text.is_empty() && inside_code_block_span.is_some());
            let code_lang = if is_code_block {
                line_spans
                    .iter()
                    .find_map(|s| s.code_lang.clone())
                    .or_else(|| inside_code_block_span.and_then(|s| s.code_lang.clone()))
                    .filter(|s| !s.trim().is_empty())
            } else {
                None
            };
            let heading_level = line_spans.iter().find_map(|s| s.heading_level);
            let list_ordered = line_spans.iter().find_map(|s| s.list_ordered);

            let (line_text, is_blockquote) = if !is_code_block && heading_level.is_none() {
                if let Some(stripped) = raw_line_text.strip_prefix("> ") {
                    line_spans = line_spans
                        .into_iter()
                        .filter_map(|mut s| {
                            if s.byte_end <= 2 {
                                return None;
                            }
                            s.byte_start = s.byte_start.saturating_sub(2);
                            s.byte_end = s.byte_end.saturating_sub(2);
                            if s.byte_start >= s.byte_end {
                                None
                            } else {
                                Some(s)
                            }
                        })
                        .collect();
                    (stripped, true)
                } else if raw_line_text == ">" {
                    line_spans.clear();
                    ("", true)
                } else {
                    (raw_line_text, false)
                }
            } else {
                (raw_line_text, false)
            };

            parsed_lines.push(ParsedLine {
                line_ix,
                line_text,
                line_spans,
                is_code_block,
                code_lang,
                heading_level,
                list_ordered,
                is_blockquote,
            });
            line_ix += 1;
            match next_nl {
                Some(nl) => line_start = nl + 1,
                None => break,
            }
        }

        let render_inline_line = |line: &ParsedLine<'_>| -> gpui::AnyElement {
            let line_ix = line.line_ix;
            let line_text = line.line_text;
            let line_spans = &line.line_spans;
            let has_line_custom_emoji = line_spans.iter().any(|s| {
                self.is_custom_emoji_pending(
                    s.custom_emoji_url.as_deref(),
                    s.custom_emoji_uri.as_deref(),
                )
            });
            let has_line_unicode_emoji = Self::line_has_raster_unicode_emoji(line_text);
            let has_line_special_spans = line_spans.iter().any(|s| {
                Self::is_inline_channel_or_message_pill(s).is_some()
                    || s.spoiler
                    || s.time_label.is_some()
            });

            if let Some(lvl) = line.heading_level {
                let (size_px, lh_px) = match lvl {
                    1 => (20.0, 26.0),
                    2 => (18.0, 24.0),
                    _ => (16.0, 22.0),
                };
                div()
                    .pt(px(2.0))
                    .text_size(px(size_px))
                    .line_height(px(lh_px))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette.text_primary)
                    .child(SharedString::from(line_text.to_string()))
                    .into_any_element()
            } else if line_text.is_empty() {
                div()
                    .text_size(px(15.0))
                    .line_height(px(14.0))
                    .child(" ")
                    .into_any_element()
            } else if !has_line_custom_emoji && !has_line_unicode_emoji && !has_line_special_spans {
                self.render_styled_segment(
                    format!("body-{}-l{}", item.id, line_ix),
                    line_text,
                    line_spans,
                    palette,
                    view_entity,
                )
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

                for span in line_spans {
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
                    if let Some((pill_url, parsed)) = Self::is_inline_channel_or_message_pill(span)
                    {
                        row = row.child(self.render_channel_or_message_pill(
                            format!("pill-{}-l{}-{}", item.id, line_ix, seg_ix),
                            pill_url,
                            &parsed,
                            palette,
                            view_entity,
                        ));
                        seg_ix += 1;
                    } else if span.spoiler {
                        let spoiler_key = format!("sp:{}:{}:{}", item.id, line_ix, span.byte_start);
                        let revealed = self.revealed_spoilers.contains(&spoiler_key);
                        let mut sp_el = div()
                            .id(SharedString::from(format!(
                                "sp-{}-l{}-{}",
                                item.id, line_ix, seg_ix
                            )))
                            .px(px(4.0))
                            .py(px(1.0))
                            .rounded(px(4.0))
                            .text_size(px(15.0))
                            .line_height(px(21.0))
                            .bg(if revealed {
                                palette.inline_code_bg
                            } else {
                                palette.quote_bar
                            })
                            .text_color(if revealed {
                                palette.text_secondary
                            } else {
                                rgba(0x00000000)
                            })
                            .child(SharedString::from(slice.to_string()));
                        if !revealed {
                            let view_for_sp = view_entity.clone();
                            let key_for_sp = spoiler_key;
                            sp_el = sp_el.on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                                cx.stop_propagation();
                                view_for_sp.update(cx, |view, cx| {
                                    view.clear_pressed_message(cx);
                                    view.reveal_spoiler(key_for_sp.clone(), cx);
                                });
                            });
                        }
                        row = row.child(sp_el);
                        seg_ix += 1;
                    } else if let Some(time_label) = span.time_label.as_deref() {
                        row = row.child(
                            div()
                                .px(px(5.0))
                                .py(px(1.0))
                                .mx(px(1.0))
                                .rounded(px(4.0))
                                .bg(palette.inline_code_bg)
                                .text_size(px(13.0))
                                .line_height(px(18.0))
                                .text_color(palette.text_secondary)
                                .child(SharedString::from(time_label.to_string())),
                        );
                        seg_ix += 1;
                    } else if let Some(render_img) = span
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
                            view_entity,
                        ));
                        ce_ix += 1;
                    } else if self.is_custom_emoji_pending(
                        span.custom_emoji_url.as_deref(),
                        span.custom_emoji_uri.as_deref(),
                    ) {
                        row = row.child(
                            div()
                                .w(px(22.0))
                                .h(px(22.0))
                                .mx(px(1.0))
                                .rounded(px(5.0))
                                .bg(palette.embed_bg)
                                .flex_shrink_0(),
                        );
                        ce_ix += 1;
                    } else if span.link_url.is_none() && Self::line_has_raster_unicode_emoji(slice)
                    {
                        let fg = if span.mention_kind.is_some() {
                            palette.mention_text
                        } else if span.subtext {
                            palette.text_muted
                        } else {
                            palette.text_secondary
                        };
                        let bg = if self.is_mention_of_me(span, slice) {
                            Some(palette.mention_bg)
                        } else if span.code {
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
                            view_entity,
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
                row.into_any_element()
            }
        };

        // Mixed text + inline pills, spoilers, grouped code blocks, blockquotes, headings, lists, time pills, or emojis.
        let mut col = div().flex().flex_col().gap(px(2.0)).w_full();
        let mut list_counter = 0usize;
        let mut idx = 0usize;
        while idx < parsed_lines.len() {
            if parsed_lines[idx].is_code_block {
                list_counter = 0;
                let group_start_ix = parsed_lines[idx].line_ix;
                let group_lang = parsed_lines[idx].code_lang.clone();
                let mut code_lines: Vec<&str> = Vec::new();
                while idx < parsed_lines.len()
                    && parsed_lines[idx].is_code_block
                    && parsed_lines[idx].code_lang == group_lang
                {
                    code_lines.push(parsed_lines[idx].line_text);
                    idx += 1;
                }
                let joined_code = code_lines.join("\n");
                let store_for_copy = Arc::clone(&self.store);
                let view_for_copy = view_entity.clone();
                let header = div()
                    .px(px(10.0))
                    .py(px(4.0))
                    .bg(palette.embed_bg)
                    .border_b_1()
                    .border_color(palette.embed_border)
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.text_muted)
                            .child(SharedString::from(
                                group_lang.unwrap_or_else(|| "code".to_string()),
                            )),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!(
                                "codeblk-copy-{}-{}",
                                item.id, group_start_ix
                            )))
                            .px(px(7.0))
                            .py(px(2.0))
                            .rounded(px(5.0))
                            .bg(palette.chip_bg)
                            .border_1()
                            .border_color(palette.chip_border)
                            .text_size(px(10.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.text_secondary)
                            .on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                                cx.stop_propagation();
                                view_for_copy.update(cx, |view, cx| {
                                    view.clear_pressed_message(cx);
                                });
                                store_for_copy.dispatch_canvas_intent(CanvasIntent::CopyText {
                                    text: joined_code.clone(),
                                });
                            })
                            .child("Copy"),
                    );
                let mut code_body = div()
                    .px(px(10.0))
                    .py(px(8.0))
                    .flex()
                    .flex_col()
                    .gap(px(1.0))
                    .w_full();
                for ln in &code_lines {
                    code_body = code_body.child(
                        div()
                            .text_size(px(13.0))
                            .line_height(px(18.0))
                            .text_color(palette.text_primary)
                            .child(SharedString::from(if ln.is_empty() {
                                " ".to_string()
                            } else {
                                (*ln).to_string()
                            })),
                    );
                }
                let block = div()
                    .id(SharedString::from(format!(
                        "codeblk-{}-{}",
                        item.id, group_start_ix
                    )))
                    .my(px(2.0))
                    .w_full()
                    .rounded(px(8.0))
                    .bg(palette.inline_code_bg)
                    .border_1()
                    .border_color(palette.embed_border)
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(header)
                    .child(code_body);
                col = col.child(block);
                continue;
            }

            if parsed_lines[idx].is_blockquote {
                list_counter = 0;
                let mut quote_box = div()
                    .my(px(2.0))
                    .pl(px(10.0))
                    .pr(px(8.0))
                    .py(px(4.0))
                    .border_l_2()
                    .border_color(palette.accent)
                    .bg(palette.embed_bg.opacity(0.45))
                    .rounded_r(px(6.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .w_full();
                while idx < parsed_lines.len() && parsed_lines[idx].is_blockquote {
                    quote_box = quote_box.child(render_inline_line(&parsed_lines[idx]));
                    idx += 1;
                }
                col = col.child(quote_box);
                continue;
            }

            let line = &parsed_lines[idx];
            if line.list_ordered == Some(true) {
                list_counter += 1;
            } else {
                list_counter = 0;
            }
            let line_el = render_inline_line(line);
            if let Some(ordered) = line.list_ordered {
                let starts_with_marker = line.line_text.trim_start().starts_with("- ")
                    || line.line_text.trim_start().starts_with("* ")
                    || line.line_text.trim_start().starts_with("• ");
                let mut list_row = div()
                    .pl(px(12.0))
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(6.0))
                    .w_full();
                if !starts_with_marker {
                    let marker = if ordered {
                        format!("{list_counter}.")
                    } else {
                        "•".to_string()
                    };
                    list_row = list_row.child(
                        div()
                            .text_size(px(15.0))
                            .line_height(px(21.0))
                            .text_color(palette.text_muted)
                            .flex_shrink_0()
                            .child(SharedString::from(marker)),
                    );
                }
                col = col.child(list_row.child(div().flex_1().min_w(px(0.0)).child(line_el)));
            } else {
                col = col.child(line_el);
            }
            idx += 1;
        }

        col.into_any_element()
    }

    pub(super) fn render_colibri_link_cards(
        &self,
        item: &FeedItemModel,
        palette: ColaPalette,
        view_entity: &Entity<Self>,
    ) -> Vec<gpui::AnyElement> {
        let mut og_by_url: HashMap<&str, &AttachmentCardModel> = HashMap::new();
        let all_atts: Vec<&AttachmentCardModel> = if !item.attachments.is_empty() {
            item.attachments.iter().collect()
        } else {
            item.attachment.iter().collect()
        };
        for att in &all_atts {
            if att.kind == AttachmentKindModel::Link {
                if let Some(u) = att.url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    og_by_url.entry(u).or_insert(att);
                }
            }
        }

        let mut candidate_urls: Vec<&str> = Vec::new();
        for span in &item.rich_spans {
            if let Some(u) = span
                .link_url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                candidate_urls.push(u);
            }
        }
        for att in &all_atts {
            if att.kind == AttachmentKindModel::Link {
                if let Some(u) = att.url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    candidate_urls.push(u);
                }
            }
        }
        let body_trimmed = item.body.trim();
        if !body_trimmed.is_empty() {
            candidate_urls.push(body_trimmed);
        }

        let mut seen: HashSet<&str> = HashSet::new();
        let mut cards: Vec<gpui::AnyElement> = Vec::new();

        for (idx, trimmed) in candidate_urls.into_iter().enumerate() {
            if cards.len() >= 3 {
                break;
            }
            if !seen.insert(trimmed) {
                continue;
            }
            let Some(parsed) = parse_colibri_internal_link(trimmed) else {
                continue;
            };
            let og = og_by_url.get(trimmed).copied();
            let og_title = og
                .map(|a| a.title.trim())
                .filter(|t| !t.is_empty() && *t != trimmed);
            let og_subtitle = og
                .map(|a| a.subtitle.trim())
                .filter(|s| !s.is_empty() && *s != trimmed);

            let neutral_pill_bg = if self.snapshot.is_dark {
                rgba(0xFFFFFF14)
            } else {
                rgba(0x14141610)
            };
            let card = match parsed {
                ColibriInternalLink::Invite {
                    code, community, ..
                } => {
                    let preview = self.store.invitation_preview(&code);
                    let fallback_space = if preview.is_none() {
                        community
                            .as_deref()
                            .and_then(|did| self.snapshot.spaces.iter().find(|s| s.id == did))
                    } else {
                        None
                    };

                    let (name, meta_line, icon_img, initial, btn_label, btn_bg, btn_fg, dimmed) =
                        if let Some(p) = preview {
                            let icon = p
                                .community_icon_url
                                .as_deref()
                                .and_then(|u| self.decoded_images.get(u))
                                .map(Arc::clone);
                            let init = p
                                .community_name
                                .chars()
                                .next()
                                .map(|c| c.to_uppercase().to_string())
                                .unwrap_or_else(|| "S".to_string());
                            let count_label = if p.member_count == 1 {
                                "1 member".to_string()
                            } else {
                                format!("{} members", p.member_count)
                            };
                            let desc = p.community_description.trim();
                            let meta = if desc.is_empty() {
                                count_label
                            } else {
                                format!("{count_label} · {desc}")
                            };
                            let (label, bg, fg, is_dim) = if p.is_member {
                                ("Open", palette.accent_soft, palette.accent, false)
                            } else if p.is_joining {
                                ("Joining…", neutral_pill_bg, palette.text_muted, false)
                            } else if p.status_label.as_deref() == Some("Requested") {
                                ("Requested", neutral_pill_bg, palette.text_muted, false)
                            } else if !p.active {
                                ("Expired", neutral_pill_bg, palette.text_muted, true)
                            } else {
                                ("Join", palette.accent, rgb(0xFFFFFF), false)
                            };
                            (p.community_name, meta, icon, init, label, bg, fg, is_dim)
                        } else if let Some(sp) = fallback_space {
                            let icon = sp
                                .icon_url
                                .as_deref()
                                .and_then(|u| self.decoded_images.get(u))
                                .map(Arc::clone);
                            let init = sp
                                .name
                                .chars()
                                .next()
                                .map(|c| c.to_uppercase().to_string())
                                .unwrap_or_else(|| "S".to_string());
                            let count_label = if sp.member_count == 1 {
                                "1 member".to_string()
                            } else {
                                format!("{} members", sp.member_count)
                            };
                            let desc = sp.description.trim();
                            let meta = if desc.is_empty() {
                                count_label
                            } else {
                                format!("{count_label} · {desc}")
                            };
                            (
                                sp.name.clone(),
                                meta,
                                icon,
                                init,
                                "Open",
                                palette.accent_soft,
                                palette.accent,
                                false,
                            )
                        } else {
                            let title = og_title.unwrap_or("Space Invite").to_string();
                            let init = title
                                .chars()
                                .next()
                                .map(|c| c.to_uppercase().to_string())
                                .unwrap_or_else(|| "S".to_string());
                            (
                                title,
                                og_subtitle.unwrap_or(code.as_str()).to_string(),
                                None,
                                init,
                                "Join",
                                palette.accent,
                                rgb(0xFFFFFF),
                                false,
                            )
                        };

                    let icon_el: gpui::AnyElement = if let Some(img_ref) = icon_img {
                        img(ImageSource::Render(img_ref))
                            .w(px(48.0))
                            .h(px(48.0))
                            .rounded(px(12.0))
                            .flex_shrink_0()
                            .object_fit(ObjectFit::Cover)
                            .into_any_element()
                    } else {
                        div()
                            .w(px(48.0))
                            .h(px(48.0))
                            .rounded(px(12.0))
                            .bg(palette.accent_soft)
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(palette.accent)
                            .child(SharedString::from(initial))
                            .into_any_element()
                    };

                    div()
                        .id(SharedString::from(format!(
                            "colibri-invite-{}-{}",
                            item.id, idx
                        )))
                        .mt(px(4.0))
                        .w_full()
                        .max_w(px(320.0))
                        .p(px(12.0))
                        .rounded(px(16.0))
                        .bg(palette.embed_bg)
                        .border_1()
                        .border_color(palette.embed_border)
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .child(icon_el)
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(if dimmed {
                                            palette.text_muted
                                        } else {
                                            palette.text_primary
                                        })
                                        .child(SharedString::from(name)),
                                )
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .text_color(palette.text_muted)
                                        .truncate()
                                        .child(SharedString::from(meta_line)),
                                ),
                        )
                        .child(
                            div()
                                .h(px(30.0))
                                .px(px(14.0))
                                .rounded(px(15.0))
                                .bg(btn_bg)
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(13.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(btn_fg)
                                .child(btn_label),
                        )
                }
                ColibriInternalLink::EmojiPack {
                    owner_did,
                    pack_rkey,
                } => {
                    let matched_pack = self.store.emoji_pack_preview(&owner_did, &pack_rkey);
                    let pack_name = matched_pack
                        .as_ref()
                        .map(|p| p.name.clone())
                        .filter(|n| !n.trim().is_empty())
                        .or_else(|| og_title.map(str::to_string))
                        .unwrap_or_else(|| "Bluemoji Pack".to_string());
                    let is_followed = matched_pack.as_ref().is_some_and(|p| p.is_followed);

                    let mut previews: Vec<Option<Arc<RenderImage>>> = Vec::new();
                    let mut total_emojis = 0usize;
                    if let Some(pack) = matched_pack {
                        total_emojis = pack.total_emojis;
                        for u in pack.preview_urls.into_iter().take(PACK_EMBED_MAX_PREVIEWS) {
                            if let Some(img_ref) = self.decoded_images.get(&u) {
                                previews.push(Some(Arc::clone(img_ref)));
                            } else if !self.failed_images.contains(&u) {
                                previews.push(None);
                            }
                        }
                    }
                    let extra = if !previews.is_empty() && total_emojis > previews.len() {
                        total_emojis - previews.len()
                    } else {
                        0
                    };
                    let sub = if total_emojis > 0 {
                        format!("{total_emojis} emoji")
                    } else {
                        og_subtitle.unwrap_or("bluemoji pack").to_string()
                    };

                    let action_pill = if is_followed {
                        div()
                            .h(px(30.0))
                            .px(px(14.0))
                            .rounded(px(15.0))
                            .bg(neutral_pill_bg)
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.text_muted)
                            .child("Added")
                    } else {
                        div()
                            .h(px(30.0))
                            .px(px(14.0))
                            .rounded(px(15.0))
                            .bg(palette.accent_soft)
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.accent)
                            .child("View")
                    };

                    let mut pack_card = div()
                        .id(SharedString::from(format!(
                            "colibri-pack-{}-{}",
                            item.id, idx
                        )))
                        .mt(px(4.0))
                        .w_full()
                        .max_w(px(320.0))
                        .p(px(12.0))
                        .rounded(px(16.0))
                        .bg(palette.embed_bg)
                        .border_1()
                        .border_color(palette.embed_border)
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_size(px(15.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(palette.text_primary)
                                                .child(SharedString::from(pack_name)),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(13.0))
                                                .text_color(palette.text_muted)
                                                .child(SharedString::from(sub)),
                                        ),
                                )
                                .child(action_pill),
                        );

                    if !previews.is_empty() {
                        let mut preview_row = div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap(px(6.0));
                        for (p_idx, img_ref_opt) in previews.into_iter().enumerate() {
                            if let Some(img_ref) = img_ref_opt {
                                let preview_img = img(ImageSource::Render(img_ref))
                                    .max_w(px(28.0))
                                    .max_h(px(28.0))
                                    .object_fit(ObjectFit::Contain);
                                let preview_el = if self.snapshot.animate_gifs {
                                    preview_img
                                        .id(SharedString::from(format!(
                                            "pack-em-{}-{}-{}",
                                            item.id, idx, p_idx
                                        )))
                                        .into_any_element()
                                } else {
                                    preview_img.into_any_element()
                                };
                                preview_row = preview_row.child(
                                    div()
                                        .w(px(28.0))
                                        .h(px(28.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .flex_shrink_0()
                                        .child(preview_el),
                                );
                            } else {
                                preview_row = preview_row.child(
                                    div()
                                        .w(px(28.0))
                                        .h(px(28.0))
                                        .rounded(px(6.0))
                                        .bg(palette.embed_border)
                                        .flex_shrink_0(),
                                );
                            }
                        }
                        if extra > 0 {
                            preview_row = preview_row.child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(palette.text_muted)
                                    .child(SharedString::from(format!("+{extra}"))),
                            );
                        }
                        pack_card = pack_card.child(preview_row);
                    }

                    pack_card
                }
                ColibriInternalLink::Navigate { .. } | ColibriInternalLink::MessageUri { .. } => {
                    continue;
                }
            };

            let url_for_card = trimmed.to_string();
            let store_for_card = Arc::clone(&self.store);
            let view_for_card = view_entity.clone();
            let card = card.on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                cx.stop_propagation();
                view_for_card.update(cx, |view, cx| {
                    view.clear_pressed_message(cx);
                });
                store_for_card.dispatch_canvas_intent(CanvasIntent::OpenLink {
                    url: url_for_card.clone(),
                });
            });

            cards.push(card.into_any_element());
        }

        cards
    }

}
