use super::*;

impl ColaFeedView {
    fn render_thread_card(
        &self,
        item: &FeedItemModel,
        palette: ColaPalette,
        view_entity: &Entity<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let title_label = item
            .thread_name
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|s| SharedString::from(s.to_string()))
            .unwrap_or_else(|| SharedString::from("Thread"));
        let count_label = match item.thread_reply_count {
            0 => None,
            1 => Some(SharedString::from("1 reply")),
            n => Some(SharedString::from(format!("{n} replies"))),
        };

        let mut header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .min_w_0()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.accent)
                    .child(title_label),
            );

        if let Some(cnt) = count_label {
            header = header.child(
                div()
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .text_size(px(11.0))
                    .text_color(palette.text_muted)
                    .child(cnt),
            );
        }

        if item.thread_id.is_some() {
            header = header.child(
                div()
                    .flex_shrink_0()
                    .text_size(px(12.0))
                    .text_color(palette.text_muted)
                    .child("›"),
            );
        }

        let mut card = div()
            .id(SharedString::from(format!("thread-{}", item.id)))
            .mt(px(5.0))
            .max_w_full()
            .min_w_0()
            .overflow_hidden()
            .px(px(10.0))
            .py(px(7.0))
            .rounded(px(10.0))
            .bg(palette.embed_bg)
            .border_1()
            .border_color(palette.embed_border)
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(header);

        if let Some(tp) = item.thread_preview.as_ref() {
            let mut preview_row = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .min_w_0();
            if let Some(author) = tp.author.as_deref() {
                preview_row = preview_row.child(
                    div()
                        .flex_shrink_0()
                        .max_w(px(140.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.text_secondary)
                        .child(SharedString::from(format!("{author}:"))),
                );
            }
            preview_row = preview_row.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(11.5))
                    .text_color(palette.text_muted)
                    .child(SharedString::from(tp.preview.clone())),
            );
            card = card.child(preview_row);
        }

        if let Some(thread_id) = item.thread_id.clone() {
            let store_for_thread = Arc::clone(&self.store);
            let view_for_thread = view_entity.clone();
            card = card.on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                cx.stop_propagation();
                view_for_thread.update(cx, |view, cx| {
                    view.clear_pressed_message(cx);
                });
                store_for_thread.dispatch_canvas_intent(CanvasIntent::OpenThread {
                    thread_id: thread_id.clone(),
                });
            });
        }

        card
    }

    pub(super) fn render_message_row(
        &self,
        item: &FeedItemModel,
        palette: ColaPalette,
        view_entity: &Entity<Self>,
    ) -> gpui::AnyElement {
        let msg_id_for_row = item.id.clone();
        let grouped = item.grouped_with_prev;

        let leading: gpui::AnyElement = if grouped {
            div().w(px(38.0)).flex_shrink_0().into_any_element()
        } else {
            let avatar_raw = if let Some(render_img) = item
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
                    rgb(0x1C1C1F)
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
            if !item.author.did.is_empty() {
                let store_for_av = Arc::clone(&self.store);
                let view_for_av = view_entity.clone();
                let did_for_av = item.author.did.clone();
                div()
                    .id(SharedString::from(format!("av-{}", item.id)))
                    .flex_shrink_0()
                    .on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                        cx.stop_propagation();
                        view_for_av.update(cx, |view, cx| {
                            view.clear_pressed_message(cx);
                        });
                        store_for_av.dispatch_canvas_intent(CanvasIntent::TapAuthor {
                            did: did_for_av.clone(),
                        });
                    })
                    .child(avatar_raw)
                    .into_any_element()
            } else {
                avatar_raw
            }
        };

        let mut content = div().flex().flex_col().gap(px(3.0)).flex_1().min_w(px(0.0));

        if !grouped {
            let mut author_name_el = div()
                .id(SharedString::from(format!("an-{}", item.id)))
                .text_size(px(15.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette.text_primary)
                .child(SharedString::from(item.author.display_name.clone()));
            if !item.author.did.is_empty() {
                let store_for_name = Arc::clone(&self.store);
                let view_for_name = view_entity.clone();
                let did_for_name = item.author.did.clone();
                author_name_el =
                    author_name_el.on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                        cx.stop_propagation();
                        view_for_name.update(cx, |view, cx| {
                            view.clear_pressed_message(cx);
                        });
                        store_for_name.dispatch_canvas_intent(CanvasIntent::TapAuthor {
                            did: did_for_name.clone(),
                        });
                    });
            }

            let mut author_line = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(6.0))
                .flex_1()
                .child(author_name_el);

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

            content = content.child(author_line);
        }

        // Body with ATProto/Colibri rich-text facets & clickable links.
        let is_bare_card_url = matches!(
            parse_colibri_internal_link(item.body.trim()),
            Some(ColibriInternalLink::Invite { .. } | ColibriInternalLink::EmojiPack { .. })
        );
        if !is_bare_card_url {
            content = content.child(self.render_body_element(item, palette, view_entity));
        }
        if grouped && item.edited {
            content = content.child(
                div()
                    .text_size(px(10.5))
                    .text_color(palette.text_muted)
                    .child("(edited)"),
            );
        }

        // Inline image preview(s) when decoded, video preview cards, or embed/attachment cards.
        let all_atts: Vec<&AttachmentCardModel> = if !item.attachments.is_empty() {
            item.attachments.iter().collect()
        } else {
            item.attachment.iter().collect()
        };

        let mut decoded_images_atts: Vec<(usize, &AttachmentCardModel, Option<&Arc<RenderImage>>)> =
            Vec::new();
        let mut other_atts: Vec<(usize, &AttachmentCardModel)> = Vec::new();
        for (idx, att) in all_atts.into_iter().enumerate() {
            if att.kind == AttachmentKindModel::Image {
                if let Some(u) = att.preview_url.as_deref().or(att.url.as_deref()) {
                    if let Some(render_img) = self.decoded_images.get(u) {
                        decoded_images_atts.push((idx, att, Some(render_img)));
                        continue;
                    } else if !self.failed_images.contains(u) {
                        decoded_images_atts.push((idx, att, None));
                        continue;
                    }
                }
            }
            other_atts.push((idx, att));
        }

        let is_multi_img = decoded_images_atts.len() >= 2;
        if is_multi_img {
            let mut grid = div()
                .mt(px(4.0))
                .max_w(px(280.0))
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(px(4.0));
            for (idx, att, render_img_opt) in decoded_images_atts {
                let spoiler_key = format!("att-sp:{}:{idx}", item.id);
                let is_spoiler_hidden =
                    att.spoiler && !self.revealed_spoilers.contains(&spoiler_key);
                let mut tile = div()
                    .id(SharedString::from(format!("img-att-{}-{idx}", item.id)))
                    .relative()
                    .w(px(136.0))
                    .h(px(136.0))
                    .rounded(px(8.0))
                    .bg(palette.embed_bg)
                    .overflow_hidden()
                    .border_1()
                    .border_color(palette.embed_border);
                if let Some(render_img) = render_img_opt {
                    let grid_img = img(ImageSource::Render(Arc::clone(render_img)))
                        .w(px(136.0))
                        .h(px(136.0))
                        .rounded(px(8.0))
                        .object_fit(ObjectFit::Cover);
                    let grid_el = if self.snapshot.animate_gifs {
                        grid_img
                            .id(SharedString::from(format!("att-img-{}-{idx}", item.id)))
                            .into_any_element()
                    } else {
                        grid_img.into_any_element()
                    };
                    tile = tile.child(grid_el);
                }
                if is_spoiler_hidden {
                    let view_for_sp = view_entity.clone();
                    tile = tile
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .bg(rgb(0x18181B))
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .px(px(8.0))
                                        .py(px(3.0))
                                        .rounded(px(10.0))
                                        .bg(rgba(0xFFFFFF22))
                                        .text_size(px(10.5))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(rgb(0xFFFFFF))
                                        .child("SPOILER"),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(rgba(0xFFFFFFAA))
                                        .child("Tap to reveal"),
                                ),
                        )
                        .on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                            cx.stop_propagation();
                            view_for_sp.update(cx, |view, cx| {
                                view.clear_pressed_message(cx);
                                view.reveal_spoiler(spoiler_key.clone(), cx);
                            });
                        });
                } else if let Some(url) = att.url.clone().filter(|u| u.starts_with("http")) {
                    let store_for_att = Arc::clone(&self.store);
                    let view_for_att = view_entity.clone();
                    let title_for_att = att.title.clone();
                    let alt_for_att = att.alt.clone();
                    tile = tile.on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                        cx.stop_propagation();
                        view_for_att.update(cx, |view, cx| {
                            view.clear_pressed_message(cx);
                        });
                        store_for_att.dispatch_canvas_intent(CanvasIntent::OpenImage {
                            url: url.clone(),
                            title: title_for_att.clone(),
                            alt: alt_for_att.clone(),
                        });
                    });
                }
                grid = grid.child(tile);
            }
            content = content.child(grid);
        } else {
            for (idx, att, render_img_opt) in decoded_images_atts {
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

                let spoiler_key = format!("att-sp:{}:{idx}", item.id);
                let is_spoiler_hidden =
                    att.spoiler && !self.revealed_spoilers.contains(&spoiler_key);
                let mut img_wrap = div()
                    .id(SharedString::from(format!("img-att-{}-{idx}", item.id)))
                    .relative()
                    .mt(px(4.0))
                    .w(px(box_w))
                    .h(px(box_h))
                    .rounded(px(10.0))
                    .bg(palette.embed_bg)
                    .overflow_hidden()
                    .border_1()
                    .border_color(palette.embed_border);
                if let Some(render_img) = render_img_opt {
                    let single_img = img(ImageSource::Render(Arc::clone(render_img)))
                        .w(px(box_w))
                        .h(px(box_h))
                        .rounded(px(10.0))
                        .object_fit(ObjectFit::Cover);
                    let single_el = if self.snapshot.animate_gifs {
                        single_img
                            .id(SharedString::from(format!("att-img-{}-{idx}", item.id)))
                            .into_any_element()
                    } else {
                        single_img.into_any_element()
                    };
                    img_wrap = img_wrap.child(single_el);
                }

                if is_spoiler_hidden {
                    let view_for_sp = view_entity.clone();
                    img_wrap = img_wrap
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .bg(rgb(0x18181B))
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .px(px(10.0))
                                        .py(px(4.0))
                                        .rounded(px(12.0))
                                        .bg(rgba(0xFFFFFF22))
                                        .text_size(px(11.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(rgb(0xFFFFFF))
                                        .child("SPOILER"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(rgba(0xFFFFFFAA))
                                        .child("Tap to reveal"),
                                ),
                        )
                        .on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                            cx.stop_propagation();
                            view_for_sp.update(cx, |view, cx| {
                                view.clear_pressed_message(cx);
                                view.reveal_spoiler(spoiler_key.clone(), cx);
                            });
                        });
                } else if let Some(url) = att.url.clone().filter(|u| u.starts_with("http")) {
                    let store_for_att = Arc::clone(&self.store);
                    let view_for_att = view_entity.clone();
                    let title_for_att = att.title.clone();
                    let alt_for_att = att.alt.clone();
                    img_wrap = img_wrap.on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                        cx.stop_propagation();
                        view_for_att.update(cx, |view, cx| {
                            view.clear_pressed_message(cx);
                        });
                        store_for_att.dispatch_canvas_intent(CanvasIntent::OpenImage {
                            url: url.clone(),
                            title: title_for_att.clone(),
                            alt: alt_for_att.clone(),
                        });
                    });
                }

                content = content.child(img_wrap);
            }
        }

        for (idx, att) in other_atts {
            if att.kind == AttachmentKindModel::Video {
                let (box_w, box_h) = match (att.width, att.height) {
                    (Some(w), Some(h)) if w > 0 && h > 0 => {
                        let ratio = (w as f32) / (h as f32);
                        let mut target_w = 280.0_f32;
                        let mut target_h = target_w / ratio;
                        if target_h > 240.0 {
                            target_h = 240.0;
                            target_w = (target_h * ratio).clamp(140.0, 280.0);
                        } else if target_h < 120.0 {
                            target_h = 120.0;
                        }
                        (target_w, target_h)
                    }
                    _ => (260.0, 152.0),
                };

                let poster = att
                    .preview_url
                    .as_deref()
                    .and_then(|u| self.decoded_images.get(u));
                let spoiler_key = format!("att-sp:{}:{idx}", item.id);
                let is_spoiler_hidden =
                    att.spoiler && !self.revealed_spoilers.contains(&spoiler_key);

                let mut video_card = div()
                    .id(SharedString::from(format!("vid-att-{}-{idx}", item.id)))
                    .relative()
                    .mt(px(4.0))
                    .w(px(box_w))
                    .h(px(box_h))
                    .rounded(px(10.0))
                    .overflow_hidden()
                    .bg(rgb(0x111114))
                    .border_1()
                    .border_color(palette.embed_border);

                if let Some(poster_img) = poster {
                    video_card = video_card
                        .child(
                            img(ImageSource::Render(Arc::clone(poster_img)))
                                .absolute()
                                .inset_0()
                                .w_full()
                                .h_full()
                                .object_fit(ObjectFit::Cover),
                        )
                        .child(div().absolute().inset_0().bg(rgba(0x00000055)));
                }

                video_card = video_card
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .w(px(48.0))
                                    .h(px(48.0))
                                    .rounded(px(24.0))
                                    .bg(rgba(0x00000099))
                                    .border_1()
                                    .border_color(rgba(0xFFFFFF44))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        svg()
                                            .data(crate::icons::PLAY)
                                            .w(px(20.0))
                                            .h(px(20.0))
                                            .ml(px(2.0))
                                            .text_color(rgb(0xFFFFFF)),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(8.0))
                            .left(px(8.0))
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(rgba(0x00000088))
                            .text_size(px(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(0xFFFFFF))
                            .child("VIDEO"),
                    )
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom_0()
                            .px(px(10.0))
                            .py(px(6.0))
                            .bg(rgba(0x00000077))
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0xFFFFFF))
                                    .child(SharedString::from(att.title.clone())),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(rgba(0xFFFFFFB8))
                                    .child(SharedString::from(att.subtitle.clone())),
                            ),
                    );

                if is_spoiler_hidden {
                    let view_for_sp = view_entity.clone();
                    video_card = video_card
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .bg(rgb(0x18181B))
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .px(px(10.0))
                                        .py(px(4.0))
                                        .rounded(px(12.0))
                                        .bg(rgba(0xFFFFFF22))
                                        .text_size(px(11.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(rgb(0xFFFFFF))
                                        .child("SPOILER"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(rgba(0xFFFFFFAA))
                                        .child("Tap to reveal"),
                                ),
                        )
                        .on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                            cx.stop_propagation();
                            view_for_sp.update(cx, |view, cx| {
                                view.clear_pressed_message(cx);
                                view.reveal_spoiler(spoiler_key.clone(), cx);
                            });
                        });
                } else if let Some(url) = att.url.clone().filter(|u| u.starts_with("http")) {
                    let store_for_vid = Arc::clone(&self.store);
                    let view_for_vid = view_entity.clone();
                    let title_for_vid = att.title.clone();
                    video_card =
                        video_card.on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                            cx.stop_propagation();
                            view_for_vid.update(cx, |view, cx| {
                                view.clear_pressed_message(cx);
                            });
                            store_for_vid.dispatch_canvas_intent(CanvasIntent::OpenVideo {
                                url: url.clone(),
                                title: title_for_vid.clone(),
                            });
                        });
                }

                content = content.child(video_card);
            } else if att.kind == AttachmentKindModel::Audio {
                let mut audio_card = div()
                    .id(SharedString::from(format!("att-aud-{}-{idx}", item.id)))
                    .mt(px(4.0))
                    .max_w(px(320.0))
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(10.0))
                    .bg(palette.embed_bg)
                    .border_1()
                    .border_color(palette.embed_border)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .w(px(36.0))
                            .h(px(36.0))
                            .rounded(px(18.0))
                            .bg(palette.accent)
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .text_size(px(13.0))
                            .text_color(rgb(0xFFFFFF))
                            .child("▶"),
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
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.text_primary)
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
                    let store_for_aud = Arc::clone(&self.store);
                    let view_for_aud = view_entity.clone();
                    let title_for_aud = att.title.clone();
                    audio_card =
                        audio_card.on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                            cx.stop_propagation();
                            view_for_aud.update(cx, |view, cx| {
                                view.clear_pressed_message(cx);
                            });
                            store_for_aud.dispatch_canvas_intent(CanvasIntent::OpenVideo {
                                url: url.clone(),
                                title: title_for_aud.clone(),
                            });
                        });
                }
                content = content.child(audio_card);
            } else {
                if att.kind == AttachmentKindModel::Link
                    && att
                        .url
                        .as_deref()
                        .and_then(parse_colibri_internal_link)
                        .is_some()
                {
                    continue;
                }
                let mut inner = div().flex().flex_col().gap(px(3.0)).flex_1().min_w(px(0.0));

                if att.kind == AttachmentKindModel::Link {
                    let author_name = att
                        .author_name
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    let site_name = att
                        .site_name
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    let avatar_pending = att
                        .author_avatar_url
                        .as_deref()
                        .is_some_and(|u| !self.failed_images.contains(u));
                    let avatar_img = att
                        .author_avatar_url
                        .as_deref()
                        .and_then(|u| self.decoded_images.get(u));

                    if author_name.is_some() || site_name.is_some() || avatar_pending {
                        let mut meta_row =
                            div().flex().flex_row().items_center().gap(px(6.0)).w_full();
                        if let Some(render_img) = avatar_img {
                            meta_row = meta_row.child(
                                img(ImageSource::Render(Arc::clone(render_img)))
                                    .w(px(18.0))
                                    .h(px(18.0))
                                    .rounded(px(9.0))
                                    .flex_shrink_0()
                                    .object_fit(ObjectFit::Cover),
                            );
                        } else if avatar_pending {
                            meta_row = meta_row.child(
                                div()
                                    .w(px(18.0))
                                    .h(px(18.0))
                                    .rounded(px(9.0))
                                    .bg(palette.embed_border)
                                    .flex_shrink_0(),
                            );
                        }
                        if let Some(an) = author_name {
                            meta_row = meta_row.child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.text_primary)
                                    .child(SharedString::from(an.to_string())),
                            );
                        } else if let Some(sn) = site_name {
                            meta_row = meta_row.child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(palette.text_muted)
                                    .child(SharedString::from(sn.to_string())),
                            );
                        }
                        if author_name.is_some() {
                            if let Some(sn) = site_name {
                                meta_row = meta_row.child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(palette.text_muted)
                                        .child(SharedString::from(sn.to_string())),
                                );
                            }
                        }
                        inner = inner.child(meta_row);
                    }

                    let show_title = !att.title.trim().is_empty()
                        && site_name.is_none_or(|sn| !sn.eq_ignore_ascii_case(att.title.trim()));
                    if show_title {
                        inner = inner.child(
                            div()
                                .text_size(px(13.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if att.url.is_some() {
                                    palette.link
                                } else {
                                    palette.text_primary
                                })
                                .child(SharedString::from(att.title.clone())),
                        );
                    }

                    let sub = att.subtitle.trim();
                    if !sub.is_empty() && site_name.is_none_or(|sn| !sn.eq_ignore_ascii_case(sub)) {
                        let capped: String = if sub.chars().count() > 280 {
                            let mut s: String = sub.chars().take(277).collect();
                            s.push_str("...");
                            s
                        } else {
                            sub.to_string()
                        };
                        inner = inner.child(
                            div()
                                .text_size(px(12.5))
                                .line_height(px(17.5))
                                .text_color(if author_name.is_some() {
                                    palette.text_secondary
                                } else {
                                    palette.text_muted
                                })
                                .child(SharedString::from(capped)),
                        );
                    }

                    if let Some(preview_url) = att
                        .preview_url
                        .as_deref()
                        .filter(|u| !self.failed_images.contains(*u))
                    {
                        let max_w = 312.0_f32;
                        let height = match (att.width, att.height) {
                            (Some(w), Some(h)) if w > 0 && h > 0 => {
                                (max_w * (h as f32 / w as f32)).clamp(84.0, 180.0)
                            }
                            _ => 156.0,
                        };
                        if let Some(render_img) = self.decoded_images.get(preview_url) {
                            inner = inner.child(
                                img(ImageSource::Render(Arc::clone(render_img)))
                                    .mt(px(4.0))
                                    .w_full()
                                    .h(px(height))
                                    .rounded(px(6.0))
                                    .object_fit(ObjectFit::Cover),
                            );
                        } else {
                            inner = inner.child(
                                div()
                                    .mt(px(4.0))
                                    .w_full()
                                    .h(px(height))
                                    .rounded(px(6.0))
                                    .bg(palette.embed_border),
                            );
                        }
                    }
                } else {
                    inner = inner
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
                        );
                }

                let mut card = div()
                    .id(SharedString::from(format!("att-{}-{idx}", item.id)))
                    .mt(px(4.0))
                    .max_w(px(340.0))
                    .flex()
                    .flex_row()
                    .items_stretch()
                    .gap(px(10.0))
                    .pr(px(12.0))
                    .py(px(9.0))
                    .rounded(px(10.0))
                    .bg(palette.embed_bg)
                    .border_1()
                    .border_color(palette.embed_border)
                    .child(
                        div()
                            .w(px(3.0))
                            .rounded_tl(px(9.0))
                            .rounded_bl(px(9.0))
                            .bg(rgb(att.accent_color))
                            .flex_shrink_0(),
                    )
                    .child(inner);

                if let Some(url) = att.url.clone().filter(|u| u.starts_with("http")) {
                    let store_for_att = Arc::clone(&self.store);
                    let view_for_att = view_entity.clone();
                    card = card.on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                        cx.stop_propagation();
                        view_for_att.update(cx, |view, cx| {
                            view.clear_pressed_message(cx);
                        });
                        store_for_att
                            .dispatch_canvas_intent(CanvasIntent::OpenLink { url: url.clone() });
                    });
                }

                content = content.child(card);
            }
        }

        for link_card in self.render_colibri_link_cards(item, palette, view_entity) {
            content = content.child(link_card);
        }

        if !item.reactions.is_empty() {
            let mut footer = div()
                .mt(px(4.0))
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(6.0));

            for reaction in &item.reactions {
                let store_for_chip = Arc::clone(&self.store);
                let view_for_chip = view_entity.clone();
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
                let store_for_chip_up = Arc::clone(&store_for_chip);
                let store_for_chip_lp = Arc::clone(&store_for_chip);
                let view_for_chip_up = view_for_chip.clone();
                let view_for_chip_out = view_for_chip.clone();
                let view_for_chip_lp = view_for_chip.clone();
                let msg_id_for_chip_up = msg_id_for_chip.clone();
                let msg_id_for_chip_lp = msg_id_for_chip.clone();
                let emoji_for_chip_up = emoji_for_chip.clone();
                let emoji_for_chip_lp = emoji_for_chip.clone();
                let rx_lp_overlay = div().absolute().inset_0().child(
                    canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _| {
                            let view_for_lp = view_for_chip_lp.clone();
                            let store_for_lp = Arc::clone(&store_for_chip_lp);
                            let msg_id_for_lp = msg_id_for_chip_lp.clone();
                            let emoji_for_lp = emoji_for_chip_lp.clone();
                            window.on_mouse_event(
                                move |event: &LongPressEvent, phase, window, cx| {
                                    if phase != DispatchPhase::Bubble {
                                        return;
                                    }
                                    if event.phase == TouchPhase::Started
                                        && !window.default_prevented()
                                        && bounds.contains(&event.start_position)
                                    {
                                        window.capture_long_press(&view_for_lp);
                                        window.prevent_default();
                                        cx.stop_propagation();
                                        let _ = view_for_lp.update(cx, |view, cx| {
                                            view.clear_pressed_message(cx);
                                        });
                                        store_for_lp.dispatch_canvas_intent(
                                            CanvasIntent::InspectReactions {
                                                message_id: msg_id_for_lp.clone(),
                                                initial_emoji: Some(emoji_for_lp.clone()),
                                            },
                                        );
                                    }
                                },
                            );
                        },
                    )
                    .size_full(),
                );
                let mut chip = div()
                    .id(SharedString::from(format!(
                        "rx-{}-{}",
                        item.id, reaction.emoji
                    )))
                    .relative()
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
                        view_for_chip.update(cx, |view, cx| {
                            view.clear_pressed_message(cx);
                            view.pending_reaction_tap =
                                Some((msg_id_for_chip.clone(), emoji_for_chip.clone()));
                        });
                    })
                    .on_mouse_up(MouseButton::Left, move |_ev, _win, cx| {
                        cx.stop_propagation();
                        let should_toggle = view_for_chip_up.update(cx, |view, _cx| {
                            view.pending_reaction_tap.take().as_ref()
                                == Some(&(msg_id_for_chip_up.clone(), emoji_for_chip_up.clone()))
                        });
                        if should_toggle {
                            store_for_chip_up.dispatch_canvas_intent(
                                CanvasIntent::ToggleReaction {
                                    message_id: msg_id_for_chip_up.clone(),
                                    emoji: emoji_for_chip_up.clone(),
                                },
                            );
                        }
                    })
                    .on_mouse_up_out(MouseButton::Left, move |_ev, _win, cx| {
                        view_for_chip_out.update(cx, |view, _cx| {
                            view.pending_reaction_tap = None;
                        });
                    })
                    .child(rx_lp_overlay);
                if let Some(render_img) = decoded_rx_img {
                    let rx_img = img(ImageSource::Render(Arc::clone(render_img)))
                        .max_w(px(16.0))
                        .max_h(px(16.0))
                        .object_fit(ObjectFit::Contain);
                    let rx_el = if self.snapshot.animate_gifs {
                        rx_img
                            .id(SharedString::from(format!(
                                "rx-img-{}-{}",
                                item.id, reaction.emoji
                            )))
                            .into_any_element()
                    } else {
                        rx_img.into_any_element()
                    };
                    chip = chip
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            div()
                                .w(px(16.0))
                                .h(px(16.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .flex_shrink_0()
                                .child(rx_el),
                        )
                        .child(SharedString::from(reaction.count.to_string()));
                } else if self.is_custom_emoji_pending(
                    reaction.custom_emoji_url.as_deref(),
                    reaction.custom_emoji_uri.as_deref(),
                ) {
                    chip = chip
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            div()
                                .w(px(16.0))
                                .h(px(16.0))
                                .rounded(px(4.0))
                                .bg(palette.embed_bg)
                                .flex_shrink_0(),
                        )
                        .child(SharedString::from(reaction.count.to_string()));
                } else if let Some(noto_img) =
                    crate::emoji::rasterize_unicode_emoji(&reaction.emoji)
                {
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

            content = content.child(footer);
        }

        if item.thread_id.is_some() || item.thread_reply_count > 0 {
            content = content.child(self.render_thread_card(item, palette, view_entity));
        }

        match item.delivery_state {
            DeliveryStateModel::Sending => {
                content = content.opacity(0.62).child(
                    div()
                        .mt(px(2.0))
                        .text_size(px(11.0))
                        .text_color(palette.text_muted)
                        .child("Sending..."),
                );
            }
            DeliveryStateModel::Failed => {
                let store_for_retry = Arc::clone(&self.store);
                let view_for_retry = view_entity.clone();
                let retry_id = item.id.clone();
                let store_for_dismiss = Arc::clone(&self.store);
                let view_for_dismiss = view_entity.clone();
                let dismiss_id = item.id.clone();
                content = content.child(
                    div()
                        .mt(px(4.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(0xEF4444))
                                .child("Failed to send"),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("retry-send-{}", item.id)))
                                .px(px(8.0))
                                .py(px(2.0))
                                .rounded(px(6.0))
                                .bg(palette.chip_bg)
                                .border_1()
                                .border_color(palette.chip_border)
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.text_primary)
                                .on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                                    cx.stop_propagation();
                                    view_for_retry.update(cx, |view, cx| {
                                        view.clear_pressed_message(cx);
                                    });
                                    store_for_retry.dispatch_canvas_intent(
                                        CanvasIntent::RetrySend {
                                            local_id: retry_id.clone(),
                                        },
                                    );
                                })
                                .child("Retry"),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("dismiss-send-{}", item.id)))
                                .px(px(8.0))
                                .py(px(2.0))
                                .rounded(px(6.0))
                                .bg(palette.chip_bg)
                                .border_1()
                                .border_color(palette.chip_border)
                                .text_size(px(11.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(0xEF4444))
                                .on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                                    cx.stop_propagation();
                                    view_for_dismiss.update(cx, |view, cx| {
                                        view.clear_pressed_message(cx);
                                    });
                                    store_for_dismiss.dispatch_canvas_intent(
                                        CanvasIntent::DismissFailedSend {
                                            local_id: dismiss_id.clone(),
                                        },
                                    );
                                })
                                .child("Delete"),
                        ),
                );
            }
            DeliveryStateModel::Sent => {}
        }

        let is_pressed = self.pressed_message_id.as_deref() == Some(item.id.as_str());
        let is_highlighted = self.highlighted_message_id.as_deref() == Some(item.id.as_str());
        let swipe_offset = self
            .swipe_reply
            .as_ref()
            .filter(|sr| sr.message_id == item.id)
            .map(|sr| sr.offset_x)
            .unwrap_or(0.0);
        let view_for_touch = view_entity.clone();
        let msg_id_for_touch = msg_id_for_row.clone();
        let view_for_lp = view_entity.clone();
        let msg_id_for_lp = msg_id_for_row.clone();
        let view_for_swipe = view_entity.clone();
        let msg_id_for_swipe = msg_id_for_row;

        let touch_overlay = div().absolute().inset_0().child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let view_for_touch = view_for_touch.clone();
                    let msg_id_for_touch = msg_id_for_touch.clone();
                    window.on_mouse_event(move |event: &TouchDragEvent, phase, _window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        match event.phase {
                            TouchPhase::Started if bounds.contains(&event.start_position) => {
                                let _ = view_for_touch.update(cx, |view, cx| {
                                    view.set_pressed_message(msg_id_for_touch.clone(), cx);
                                });
                            }
                            TouchPhase::Moved | TouchPhase::Ended | TouchPhase::Cancelled => {
                                let _ = view_for_touch.update(cx, |view, cx| {
                                    view.clear_pressed_message(cx);
                                });
                            }
                            TouchPhase::Started => {}
                        }
                    });

                    let view_for_up = view_for_lp.clone();
                    window.on_mouse_event(move |_event: &MouseUpEvent, phase, _window, cx| {
                        if phase == DispatchPhase::Bubble {
                            let _ = view_for_up.update(cx, |view, cx| {
                                view.clear_pressed_message(cx);
                            });
                        }
                    });

                    let view_for_lp = view_for_lp.clone();
                    let msg_id_for_lp = msg_id_for_lp.clone();
                    window.on_mouse_event(move |event: &LongPressEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        match event.phase {
                            TouchPhase::Started
                                if !window.default_prevented()
                                    && bounds.contains(&event.start_position) =>
                            {
                                window.capture_long_press(&view_for_lp);
                                window.prevent_default();
                                cx.stop_propagation();
                                let _ = view_for_lp.update(cx, |view, cx| {
                                    view.trigger_long_press_message(msg_id_for_lp.clone(), cx);
                                });
                            }
                            TouchPhase::Ended | TouchPhase::Cancelled => {
                                let _ = view_for_lp.update(cx, |view, cx| {
                                    view.clear_pressed_message(cx);
                                });
                            }
                            TouchPhase::Started | TouchPhase::Moved => {}
                        }
                    });
                },
            )
            .size_full(),
        );

        let mut row = div()
            .id(SharedString::from(format!("msg-{}", item.id)))
            .relative()
            .w_full()
            .px(px(16.0))
            .pt(px(if grouped { 1.0 } else { 11.0 }))
            .pb(px(if grouped { 1.0 } else { 2.0 }))
            .flex()
            .flex_col()
            .gap(px(if item.reply_to.is_some() { 2.0 } else { 4.0 }))
            .when(is_highlighted, |el| el.bg(palette.accent_soft))
            .when(!is_highlighted && is_pressed, |el| {
                el.bg(palette.row_active_bg)
            })
            .when(swipe_offset < -1.0, |el| {
                el.ml(px(swipe_offset)).mr(px(-swipe_offset))
            })
            .on_scroll(move |ev, _win, cx| {
                let handled = view_for_swipe.update(cx, |view, cx| {
                    view.clear_pressed_message(cx);
                    view.handle_swipe_reply_scroll(&msg_id_for_swipe, ev, cx)
                });
                if handled {
                    cx.stop_propagation();
                }
            })
            .child(touch_overlay);

        // Clean flat Discord-style reply indicator above the author row (no box background).
        if let Some(reply) = &item.reply_to {
            let store_for_reply = Arc::clone(&self.store);
            let view_for_reply = view_entity.clone();
            let reply_target_id = reply.message_id.clone();
            let mut reply_row = div()
                .id(SharedString::from(format!("reply-{}", item.id)))
                .pl(px(18.0))
                .py(px(2.0))
                .rounded(px(6.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                    cx.stop_propagation();
                    view_for_reply.update(cx, |view, cx| {
                        view.clear_pressed_message(cx);
                    });
                    store_for_reply.dispatch_canvas_intent(CanvasIntent::JumpToMessage {
                        message_id: reply_target_id.clone(),
                    });
                })
                .child(
                    div()
                        .w(px(20.0))
                        .h(px(10.0))
                        .mt(px(6.0))
                        .border_t_2()
                        .border_l_2()
                        .rounded_tl(px(6.0))
                        .border_color(palette.quote_bar)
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

            let collapsed_preview = reply
                .preview
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            let preview_clean = if collapsed_preview.chars().count() > 72 {
                let mut s: String = collapsed_preview.chars().take(71).collect();
                s.push('…');
                s
            } else {
                collapsed_preview
            };
            reply_row = reply_row
                .child(
                    div()
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.text_secondary)
                        .flex_shrink_0()
                        .child(SharedString::from(reply.author_name.clone())),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .h(px(16.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .text_color(palette.text_muted)
                        .child(SharedString::from(preview_clean)),
                );

            row = row.child(reply_row);
        }

        let msg_element = row.child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_start()
                .gap(px(12.0))
                .child(leading)
                .child(content),
        );

        let wrapped_msg: gpui::AnyElement = if swipe_offset < -1.0 {
            let triggered = swipe_offset <= SWIPE_REPLY_THRESHOLD;
            let badge_bg = if triggered {
                palette.accent
            } else {
                palette.chip_bg
            };
            let badge_fg = if triggered {
                rgb(0xFFFFFF)
            } else {
                palette.text_muted
            };
            div()
                .relative()
                .w_full()
                .overflow_hidden()
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .right(px(16.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .w(px(32.0))
                                .h(px(32.0))
                                .rounded(px(16.0))
                                .bg(badge_bg)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    svg()
                                        .data(crate::icons::REPLY_ARROW)
                                        .w(px(16.0))
                                        .h(px(16.0))
                                        .text_color(badge_fg),
                                ),
                        ),
                )
                .child(msg_element)
                .into_any_element()
        } else {
            msg_element.into_any_element()
        };

        let wrapped_msg = if item.is_first_unread {
            div()
                .w_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .w_full()
                        .px(px(16.0))
                        .pt(px(8.0))
                        .pb(px(4.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().flex_1().h(px(1.5)).bg(palette.accent))
                        .child(
                            div()
                                .px(px(6.0))
                                .py(px(1.0))
                                .rounded(px(4.0))
                                .bg(palette.accent)
                                .text_size(px(10.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(0xFFFFFF))
                                .child(SharedString::from("New")),
                        ),
                )
                .child(wrapped_msg)
                .into_any_element()
        } else {
            wrapped_msg
        };

        if let Some(sep) = &item.separator_label {
            div()
                .w_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .w_full()
                        .px(px(16.0))
                        .pt(px(14.0))
                        .pb(px(6.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().flex_1().h(px(1.0)).bg(palette.divider))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.text_muted)
                                .child(SharedString::from(sep.clone())),
                        )
                        .child(div().flex_1().h(px(1.0)).bg(palette.divider)),
                )
                .child(wrapped_msg)
                .into_any_element()
        } else {
            wrapped_msg
        }
    }
}
