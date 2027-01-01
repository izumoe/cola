use crate::theme::ColaPalette;
use cola_core::richtext::{parse_colibri_internal_link, ColibriInternalLink};
use cola_state::{CanvasIntent, ColaStore, MediaFormat};
use cola_ui_models::{
    AttachmentCardModel, AttachmentKindModel, DeliveryStateModel, FeedItemModel, HapticKind,
    MentionKindModel, RichTextSpanModel, ViewSnapshot,
};
use gpui::{
    canvas, div, img, list, prelude::*, px, rgb, rgba, svg, App, Context, DispatchPhase, Entity,
    FontStyle, FontWeight, HighlightStyle, Image, ImageFormat, ImageSource, InteractiveText,
    ListAlignment, ListOffset, ListState, LongPressEvent, MouseButton, MouseUpEvent, ObjectFit,
    RenderImage, ScrollEvent, SharedString, StrikethroughStyle, StyledText, Task, TouchDragEvent,
    TouchPhase, UnderlineStyle, Window,
};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

static FEED_TOUCH_TRACKED: AtomicBool = AtomicBool::new(false);
static FEED_TOUCH_DOWN: AtomicBool = AtomicBool::new(false);

/// Track physical finger contact from the native host so post-lift scroll momentum
/// cannot continue stretching rubber-band overscroll.
pub fn set_feed_touch_down(down: bool) {
    FEED_TOUCH_TRACKED.store(true, Ordering::Release);
    FEED_TOUCH_DOWN.store(down, Ordering::Release);
}

fn is_physical_touch_down(fallback_phase: TouchPhase) -> bool {
    if FEED_TOUCH_TRACKED.load(Ordering::Acquire) {
        FEED_TOUCH_DOWN.load(Ordering::Acquire)
    } else {
        !matches!(fallback_phase, TouchPhase::Ended | TouchPhase::Cancelled)
    }
}

fn decode_apng_image(bytes: &[u8]) -> Option<Arc<RenderImage>> {
    use image::AnimationDecoder;
    let decoder = image::codecs::png::PngDecoder::new(std::io::Cursor::new(bytes)).ok()?;
    if !decoder.is_apng().ok()? {
        return None;
    }
    let apng = decoder.apng().ok()?;
    let mut frames: smallvec::SmallVec<[image::Frame; 1]> = smallvec::SmallVec::new();
    for frame in apng.into_frames().take(240) {
        if let Ok(mut frame) = frame {
            for pixel in frame.buffer_mut().chunks_exact_mut(4) {
                pixel.swap(0, 2);
            }
            frames.push(frame);
        }
    }
    if frames.len() > 1 {
        Some(Arc::new(RenderImage::new(frames)))
    } else {
        None
    }
}

const SWIPE_REPLY_THRESHOLD: f32 = -56.0;
const SWIPE_REPLY_MAX: f32 = -84.0;
const PACK_EMBED_MAX_PREVIEWS: usize = 16;
const OVERSCROLL_RESISTANCE: f32 = 0.55;
const OVERSCROLL_SPRING_STIFFNESS: f32 = 300.0;
const OVERSCROLL_SPRING_DAMPING: f32 = 36.0;

fn rubber_band(raw: f32, viewport_h: f32) -> f32 {
    let h = viewport_h.max(240.0);
    let abs = raw.abs();
    let damped = (abs * OVERSCROLL_RESISTANCE * h) / (h + OVERSCROLL_RESISTANCE * abs);
    damped.copysign(raw)
}

fn inverse_rubber_band(damped: f32, viewport_h: f32) -> f32 {
    let h = viewport_h.max(240.0);
    let abs = damped.abs().min(h * 0.98);
    let raw = (abs * h) / (OVERSCROLL_RESISTANCE * (h - abs));
    raw.copysign(damped)
}

struct SwipeReplyState {
    message_id: String,
    offset_x: f32,
    threshold_hit: bool,
}

/// Embedded GPUI view rendering the active channel stream.
///
/// Row 0 is a top inset spacer (`snapshot.canvas_insets.top`) plus flat channel intro header,
/// and the last row is a bottom inset spacer (`snapshot.canvas_insets.bottom`) so messages scroll
/// cleanly beneath native floating chrome and stay above the native composer + keyboard.
/// This view never queries platform safe areas directly.
pub struct ColaFeedView {
    store: Arc<ColaStore>,
    snapshot: Arc<ViewSnapshot>,
    list_state: ListState,
    last_scroll_seq: u64,
    last_scroll_to_message_seq: u64,
    last_item_count: usize,
    decoded_images: HashMap<String, Arc<RenderImage>>,
    decoding_images: HashSet<String>,
    failed_images: HashSet<String>,
    media_dirty: bool,
    revealed_spoilers: HashSet<String>,
    requested_invites: HashSet<String>,
    requested_packs: HashSet<String>,
    pressed_message_id: Option<String>,
    pending_reaction_tap: Option<(String, String)>,
    press_seq: u64,
    press_clear_task: Option<Task<()>>,
    highlighted_message_id: Option<String>,
    highlight_seq: u64,
    highlight_clear_task: Option<Task<()>>,
    swipe_reply: Option<SwipeReplyState>,
    overscroll_raw: f32,
    overscroll_y: f32,
    overscroll_vel: f32,
    overscroll_seq: u64,
    overscroll_spring_task: Option<Task<()>>,
}

impl ColaFeedView {
    pub fn new(store: Arc<ColaStore>, cx: &mut Context<Self>) -> Self {
        crate::fonts::register_cola_fonts(cx);
        let snapshot = store.snapshot();
        let item_count = snapshot.items.len();
        let total_rows = item_count + 2; // top spacer + messages + bottom spacer
        let list_state = ListState::new(total_rows, ListAlignment::Bottom, px(360.0));
        let last_scroll_seq = snapshot.scroll_to_bottom_seq;
        let last_scroll_to_message_seq = snapshot.scroll_to_message_seq;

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
            last_scroll_to_message_seq,
            last_item_count: item_count,
            decoded_images: HashMap::new(),
            decoding_images: HashSet::new(),
            failed_images: HashSet::new(),
            media_dirty: true,
            revealed_spoilers: HashSet::new(),
            requested_invites: HashSet::new(),
            requested_packs: HashSet::new(),
            pressed_message_id: None,
            pending_reaction_tap: None,
            press_seq: 0,
            press_clear_task: None,
            highlighted_message_id: None,
            highlight_seq: 0,
            highlight_clear_task: None,
            swipe_reply: None,
            overscroll_raw: 0.0,
            overscroll_y: 0.0,
            overscroll_vel: 0.0,
            overscroll_seq: 0,
            overscroll_spring_task: None,
        }
    }

    fn handle_swipe_reply_scroll(
        &mut self,
        message_id: &str,
        event: &ScrollEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let delta = event.delta.pixel_delta(px(20.0));
        let dx = f32::from(delta.x);
        let dy = f32::from(delta.y);

        match event.touch_phase {
            TouchPhase::Started => {
                if dx.abs() > dy.abs() && dx < 0.0 {
                    self.press_clear_task = None;
                    self.pressed_message_id = None;
                    let offset = dx.clamp(SWIPE_REPLY_MAX, 0.0);
                    let threshold_hit = offset <= SWIPE_REPLY_THRESHOLD;
                    if threshold_hit {
                        self.store
                            .dispatch_canvas_intent(CanvasIntent::TriggerHaptic {
                                kind: HapticKind::LightImpact,
                            });
                    }
                    self.swipe_reply = Some(SwipeReplyState {
                        message_id: message_id.to_string(),
                        offset_x: offset,
                        threshold_hit,
                    });
                    cx.notify();
                    true
                } else {
                    false
                }
            }
            TouchPhase::Moved => {
                if let Some(sr) = &mut self.swipe_reply {
                    if sr.message_id == message_id {
                        let step = if sr.offset_x <= SWIPE_REPLY_THRESHOLD && dx < 0.0 {
                            dx * 0.35
                        } else {
                            dx
                        };
                        sr.offset_x = (sr.offset_x + step).clamp(SWIPE_REPLY_MAX, 0.0);
                        if sr.offset_x <= SWIPE_REPLY_THRESHOLD && !sr.threshold_hit {
                            sr.threshold_hit = true;
                            self.store
                                .dispatch_canvas_intent(CanvasIntent::TriggerHaptic {
                                    kind: HapticKind::LightImpact,
                                });
                        }
                        cx.notify();
                        return true;
                    }
                }
                false
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                if self
                    .swipe_reply
                    .as_ref()
                    .is_some_and(|sr| sr.message_id == message_id)
                {
                    let sr = self.swipe_reply.take().unwrap();
                    if event.touch_phase == TouchPhase::Ended
                        && sr.offset_x <= SWIPE_REPLY_THRESHOLD
                    {
                        self.store
                            .dispatch_canvas_intent(CanvasIntent::ReplyToMessage {
                                message_id: sr.message_id,
                            });
                    }
                    cx.notify();
                    true
                } else {
                    false
                }
            }
        }
    }

    fn finish_or_cancel_active_swipe(&mut self, trigger_reply: bool, cx: &mut Context<Self>) {
        if let Some(sr) = self.swipe_reply.take() {
            if trigger_reply && sr.offset_x <= SWIPE_REPLY_THRESHOLD {
                self.store
                    .dispatch_canvas_intent(CanvasIntent::ReplyToMessage {
                        message_id: sr.message_id,
                    });
            }
            cx.notify();
        }
    }

    fn reset_overscroll(&mut self) {
        self.overscroll_seq = self.overscroll_seq.wrapping_add(1);
        self.overscroll_spring_task = None;
        self.overscroll_raw = 0.0;
        self.overscroll_y = 0.0;
        self.overscroll_vel = 0.0;
    }

    fn handle_overscroll_capture(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) -> bool {
        if self.swipe_reply.is_some() {
            return false;
        }
        let delta = event.delta.pixel_delta(px(20.0));
        let dx = f32::from(delta.x);
        let dy = f32::from(delta.y);
        let viewport = self.list_state.viewport_bounds();
        let viewport_h = f32::from(viewport.size.height);
        let top = self.list_state.logical_scroll_top();
        let max_scroll = f32::from(self.list_state.max_offset_for_scrollbar().y);
        let cur_scroll = -f32::from(self.list_state.scroll_px_offset_for_scrollbar().y);
        let at_top = top.item_ix == 0 && f32::from(top.offset_in_item) <= 0.5;
        let item_count = self.list_state.item_count();
        let at_bottom = item_count == 0
            || top.item_ix >= item_count
            || (max_scroll > 0.5 && cur_scroll >= max_scroll - 1.0)
            || self
                .list_state
                .bounds_for_item(item_count - 1)
                .is_some_and(|b| b.bottom() <= viewport.bottom() + px(1.0));
        let touch_down = is_physical_touch_down(event.touch_phase);

        if !touch_down || matches!(event.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            if self.overscroll_y.abs() > 0.25 || self.overscroll_raw.abs() > 0.25 {
                if self.overscroll_spring_task.is_none() {
                    self.start_overscroll_spring(cx);
                }
                return true;
            }
            return false;
        }

        if self.overscroll_raw == 0.0 && self.overscroll_y.abs() > 0.25 {
            self.overscroll_raw = inverse_rubber_band(self.overscroll_y, viewport_h);
        }

        if self.overscroll_raw != 0.0 {
            self.overscroll_seq = self.overscroll_seq.wrapping_add(1);
            self.overscroll_spring_task = None;
            self.overscroll_vel = 0.0;
            let next = self.overscroll_raw + dy;
            let unwinding_past_zero = (self.overscroll_raw > 0.0 && next <= 0.0 && !at_bottom)
                || (self.overscroll_raw < 0.0 && next >= 0.0 && !at_top);
            if unwinding_past_zero {
                self.overscroll_raw = 0.0;
                self.overscroll_y = 0.0;
            } else {
                self.overscroll_raw = next;
                self.overscroll_y = rubber_band(next, viewport_h);
            }
            cx.notify();
            return true;
        }

        if dy.abs() < dx.abs() {
            return false;
        }
        if (at_top && dy > 0.0) || (at_bottom && dy < 0.0) {
            self.overscroll_seq = self.overscroll_seq.wrapping_add(1);
            self.overscroll_spring_task = None;
            self.overscroll_vel = 0.0;
            self.overscroll_raw = dy;
            self.overscroll_y = rubber_band(dy, viewport_h);
            cx.notify();
            return true;
        }

        false
    }

    fn start_overscroll_spring(&mut self, cx: &mut Context<Self>) {
        self.overscroll_seq = self.overscroll_seq.wrapping_add(1);
        let seq = self.overscroll_seq;
        self.overscroll_raw = 0.0;
        let task = cx.spawn(async move |weak_view, cx| {
            let mut last = Instant::now();
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                let now = Instant::now();
                let dt = now.duration_since(last).as_secs_f32().clamp(0.001, 0.032);
                last = now;
                let keep_going = weak_view
                    .update(cx, |view, cx| {
                        if view.overscroll_seq != seq {
                            return false;
                        }
                        let accel = -OVERSCROLL_SPRING_STIFFNESS * view.overscroll_y
                            - OVERSCROLL_SPRING_DAMPING * view.overscroll_vel;
                        view.overscroll_vel += accel * dt;
                        view.overscroll_y += view.overscroll_vel * dt;
                        if view.overscroll_y.abs() < 0.35 && view.overscroll_vel.abs() < 2.0 {
                            view.overscroll_y = 0.0;
                            view.overscroll_vel = 0.0;
                            view.overscroll_spring_task = None;
                            cx.notify();
                            false
                        } else {
                            cx.notify();
                            true
                        }
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        });
        self.overscroll_spring_task = Some(task);
    }

    fn flash_highlight_message(&mut self, message_id: String, cx: &mut Context<Self>) {
        self.highlight_seq = self.highlight_seq.wrapping_add(1);
        let seq = self.highlight_seq;
        self.highlighted_message_id = Some(message_id);
        let task = cx.spawn(async move |weak_view, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1400))
                .await;
            let _ = weak_view.update(cx, |view, cx| {
                if view.highlight_seq == seq && view.highlighted_message_id.take().is_some() {
                    view.highlight_clear_task = None;
                    cx.notify();
                }
            });
        });
        self.highlight_clear_task = Some(task);
        cx.notify();
    }

    fn reveal_spoiler(&mut self, key: String, cx: &mut Context<Self>) {
        if self.revealed_spoilers.len() >= 256 {
            self.revealed_spoilers.clear();
        }
        if self.revealed_spoilers.insert(key) {
            cx.notify();
        }
    }

    fn set_pressed_message(&mut self, message_id: String, cx: &mut Context<Self>) {
        self.press_seq = self.press_seq.wrapping_add(1);
        let seq = self.press_seq;
        let task = cx.spawn(async move |weak_view, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(140))
                .await;
            let still_active = weak_view
                .update(cx, |view, cx| {
                    if view.press_seq != seq {
                        return false;
                    }
                    view.pressed_message_id = Some(message_id);
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            if !still_active {
                return;
            }
            cx.background_executor()
                .timer(Duration::from_millis(650))
                .await;
            let _ = weak_view.update(cx, |view, cx| {
                if view.press_seq == seq && view.pressed_message_id.take().is_some() {
                    view.press_clear_task = None;
                    cx.notify();
                }
            });
        });
        self.press_clear_task = Some(task);
    }

    fn trigger_long_press_message(&mut self, message_id: String, cx: &mut Context<Self>) {
        self.press_seq = self.press_seq.wrapping_add(1);
        let seq = self.press_seq;
        self.pressed_message_id = Some(message_id.clone());
        let task = cx.spawn(async move |weak_view, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            let _ = weak_view.update(cx, |view, cx| {
                if view.press_seq == seq && view.pressed_message_id.take().is_some() {
                    view.press_clear_task = None;
                    cx.notify();
                }
            });
        });
        self.press_clear_task = Some(task);
        cx.notify();
        self.store
            .dispatch_canvas_intent(CanvasIntent::TapMessage { message_id });
    }

    fn clear_pressed_message(&mut self, cx: &mut Context<Self>) {
        self.press_seq = self.press_seq.wrapping_add(1);
        self.press_clear_task = None;
        self.pending_reaction_tap = None;
        if self.pressed_message_id.take().is_some() {
            cx.notify();
        }
    }

    fn ensure_media_decoded(&mut self, cx: &mut Context<Self>) {
        let mut invite_icon_keep: HashSet<String> = HashSet::new();
        if self.decoded_images.len() > 512 {
            let mut keep: HashSet<&str> = HashSet::new();
            for item in &self.snapshot.items {
                if let Some(u) = item.author.avatar_url.as_deref() {
                    keep.insert(u);
                }
                if let Some(u) = item
                    .reply_to
                    .as_ref()
                    .and_then(|r| r.author_avatar_url.as_deref())
                {
                    keep.insert(u);
                }
                if !item.attachments.is_empty() {
                    for att in &item.attachments {
                        if att.kind == AttachmentKindModel::Image {
                            if let Some(u) = att.preview_url.as_deref().or(att.url.as_deref()) {
                                keep.insert(u);
                            }
                        } else if att.kind == AttachmentKindModel::Video {
                            if let Some(u) = att.preview_url.as_deref() {
                                keep.insert(u);
                            }
                        } else if att.kind == AttachmentKindModel::Link {
                            if let Some(u) = att.preview_url.as_deref() {
                                keep.insert(u);
                            }
                            if let Some(u) = att.author_avatar_url.as_deref() {
                                keep.insert(u);
                            }
                            if let Some(ColibriInternalLink::Invite { code, .. }) =
                                att.url.as_deref().and_then(parse_colibri_internal_link)
                            {
                                if let Some(u) = self
                                    .store
                                    .invitation_preview(&code)
                                    .and_then(|p| p.community_icon_url)
                                {
                                    invite_icon_keep.insert(u);
                                }
                            } else if let Some(ColibriInternalLink::EmojiPack {
                                owner_did,
                                pack_rkey,
                            }) = att.url.as_deref().and_then(parse_colibri_internal_link)
                            {
                                if let Some(preview) =
                                    self.store.emoji_pack_preview(&owner_did, &pack_rkey)
                                {
                                    for u in preview
                                        .preview_urls
                                        .into_iter()
                                        .take(PACK_EMBED_MAX_PREVIEWS)
                                    {
                                        invite_icon_keep.insert(u);
                                    }
                                }
                            }
                        }
                    }
                } else if let Some(att) = &item.attachment {
                    if att.kind == AttachmentKindModel::Image {
                        if let Some(u) = att.preview_url.as_deref().or(att.url.as_deref()) {
                            keep.insert(u);
                        }
                    } else if att.kind == AttachmentKindModel::Video {
                        if let Some(u) = att.preview_url.as_deref() {
                            keep.insert(u);
                        }
                    } else if att.kind == AttachmentKindModel::Link {
                        if let Some(u) = att.preview_url.as_deref() {
                            keep.insert(u);
                        }
                        if let Some(u) = att.author_avatar_url.as_deref() {
                            keep.insert(u);
                        }
                        if let Some(ColibriInternalLink::Invite { code, .. }) =
                            att.url.as_deref().and_then(parse_colibri_internal_link)
                        {
                            if let Some(u) = self
                                .store
                                .invitation_preview(&code)
                                .and_then(|p| p.community_icon_url)
                            {
                                invite_icon_keep.insert(u);
                            }
                        } else if let Some(ColibriInternalLink::EmojiPack {
                            owner_did,
                            pack_rkey,
                        }) = att.url.as_deref().and_then(parse_colibri_internal_link)
                        {
                            if let Some(preview) =
                                self.store.emoji_pack_preview(&owner_did, &pack_rkey)
                            {
                                for u in preview
                                    .preview_urls
                                    .into_iter()
                                    .take(PACK_EMBED_MAX_PREVIEWS)
                                {
                                    invite_icon_keep.insert(u);
                                }
                            }
                        }
                    }
                }
                for span in &item.rich_spans {
                    if let Some(u) = span.custom_emoji_url.as_deref() {
                        keep.insert(u);
                    }
                    if let Some(ColibriInternalLink::Invite { code, .. }) = span
                        .link_url
                        .as_deref()
                        .and_then(parse_colibri_internal_link)
                    {
                        if let Some(u) = self
                            .store
                            .invitation_preview(&code)
                            .and_then(|p| p.community_icon_url)
                        {
                            invite_icon_keep.insert(u);
                        }
                    } else if let Some(ColibriInternalLink::EmojiPack {
                        owner_did,
                        pack_rkey,
                    }) = span
                        .link_url
                        .as_deref()
                        .and_then(parse_colibri_internal_link)
                    {
                        if let Some(preview) = self.store.emoji_pack_preview(&owner_did, &pack_rkey)
                        {
                            for u in preview
                                .preview_urls
                                .into_iter()
                                .take(PACK_EMBED_MAX_PREVIEWS)
                            {
                                invite_icon_keep.insert(u);
                            }
                        }
                    }
                }
                for rx in &item.reactions {
                    if let Some(u) = rx.custom_emoji_url.as_deref() {
                        keep.insert(u);
                    }
                }
            }
            self.decoded_images
                .retain(|k, _| keep.contains(k.as_str()) || invite_icon_keep.contains(k));
        }
        if self.failed_images.len() > 256 {
            self.failed_images.clear();
        }
        let mut urls: Vec<String> = Vec::new();
        let total_items = self.snapshot.items.len();
        let visible_window = 24usize;
        let viewport_h = f32::from(self.list_state.viewport_bounds().size.height);
        let (vis_start, vis_end) = if viewport_h <= 1.0 {
            (total_items.saturating_sub(visible_window), total_items)
        } else {
            let start = self
                .list_state
                .logical_scroll_top()
                .item_ix
                .saturating_sub(1)
                .min(total_items);
            (start, (start + visible_window).min(total_items))
        };
        let ordered_indices = (vis_start..vis_end)
            .rev()
            .chain(vis_end..total_items)
            .chain((0..vis_start).rev());
        for idx in ordered_indices {
            let item = &self.snapshot.items[idx];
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
            if !item.attachments.is_empty() {
                for att in &item.attachments {
                    if att.kind == AttachmentKindModel::Image {
                        if let Some(u) = att.preview_url.as_ref().or(att.url.as_ref()) {
                            if !self.decoded_images.contains_key(u)
                                && !self.failed_images.contains(u)
                            {
                                urls.push(u.clone());
                            }
                        }
                    } else if att.kind == AttachmentKindModel::Video {
                        if let Some(u) = att.preview_url.as_ref() {
                            if !self.decoded_images.contains_key(u)
                                && !self.failed_images.contains(u)
                            {
                                urls.push(u.clone());
                            }
                        }
                    } else if att.kind == AttachmentKindModel::Link {
                        if let Some(u) = att.preview_url.as_ref() {
                            if !self.decoded_images.contains_key(u)
                                && !self.failed_images.contains(u)
                            {
                                urls.push(u.clone());
                            }
                        }
                        if let Some(u) = att.author_avatar_url.as_ref() {
                            if !self.decoded_images.contains_key(u)
                                && !self.failed_images.contains(u)
                            {
                                urls.push(u.clone());
                            }
                        }
                    }
                }
            } else if let Some(att) = &item.attachment {
                if att.kind == AttachmentKindModel::Image {
                    if let Some(u) = att.preview_url.as_ref().or(att.url.as_ref()) {
                        if !self.decoded_images.contains_key(u) && !self.failed_images.contains(u) {
                            urls.push(u.clone());
                        }
                    }
                } else if att.kind == AttachmentKindModel::Video {
                    if let Some(u) = att.preview_url.as_ref() {
                        if !self.decoded_images.contains_key(u) && !self.failed_images.contains(u) {
                            urls.push(u.clone());
                        }
                    }
                } else if att.kind == AttachmentKindModel::Link {
                    if let Some(u) = att.preview_url.as_ref() {
                        if !self.decoded_images.contains_key(u) && !self.failed_images.contains(u) {
                            urls.push(u.clone());
                        }
                    }
                    if let Some(u) = att.author_avatar_url.as_ref() {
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
            for raw_url in item
                .rich_spans
                .iter()
                .filter_map(|s| s.link_url.as_deref())
                .chain(item.attachments.iter().filter_map(|a| a.url.as_deref()))
                .chain(item.attachment.iter().filter_map(|a| a.url.as_deref()))
                .chain(std::iter::once(item.body.trim()))
            {
                match parse_colibri_internal_link(raw_url) {
                    Some(ColibriInternalLink::Invite {
                        code, community, ..
                    }) => {
                        if let Some(preview) = self.store.invitation_preview(&code) {
                            if let Some(u) = preview.community_icon_url {
                                if !self.decoded_images.contains_key(&u)
                                    && !self.failed_images.contains(&u)
                                {
                                    urls.push(u);
                                }
                            }
                        } else {
                            if self.requested_invites.len() >= 128 {
                                self.requested_invites.clear();
                            }
                            if self.requested_invites.insert(code.clone()) {
                                self.store
                                    .dispatch_canvas_intent(CanvasIntent::HydrateInvite {
                                        code,
                                        community,
                                    });
                            }
                        }
                    }
                    Some(ColibriInternalLink::EmojiPack {
                        owner_did,
                        pack_rkey,
                    }) => {
                        if let Some(preview) = self
                            .store
                            .emoji_pack_preview(&owner_did, &pack_rkey)
                            .filter(|p| !p.preview_urls.is_empty())
                        {
                            for u in preview
                                .preview_urls
                                .into_iter()
                                .take(PACK_EMBED_MAX_PREVIEWS)
                            {
                                if !self.decoded_images.contains_key(&u)
                                    && !self.failed_images.contains(&u)
                                {
                                    urls.push(u);
                                }
                            }
                        } else {
                            if self.requested_packs.len() >= 128 {
                                self.requested_packs.clear();
                            }
                            let key = format!("{owner_did}/{pack_rkey}");
                            if self.requested_packs.insert(key) {
                                self.store
                                    .dispatch_canvas_intent(CanvasIntent::HydrateEmojiPack {
                                        owner_did,
                                        pack_rkey,
                                    });
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        if urls.is_empty() {
            return;
        }
        let svg_renderer = cx.svg_renderer();
        let animate_gifs = self.snapshot.animate_gifs;
        let mut to_decode: Vec<(String, Arc<[u8]>, MediaFormat)> = Vec::new();
        for url in urls {
            if self.decoded_images.contains_key(&url)
                || self.decoding_images.contains(&url)
                || self.failed_images.contains(&url)
            {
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
            self.decoding_images.insert(url.clone());
            to_decode.push((url, cached.bytes, cached.format));
        }
        if to_decode.is_empty() {
            return;
        }
        cx.spawn(async move |weak_view, cx| {
            let decoded_batch = cx
                .background_executor()
                .spawn(async move {
                    let mut results: Vec<(String, Result<Arc<RenderImage>, String>)> =
                        Vec::with_capacity(to_decode.len());
                    for (url, bytes, format) in to_decode {
                        let res = if format == MediaFormat::Png && animate_gifs {
                            if let Some(apng) = decode_apng_image(&bytes) {
                                Ok(apng)
                            } else {
                                let image = Image::from_bytes(ImageFormat::Png, bytes.to_vec());
                                image
                                    .to_image_data(svg_renderer.clone())
                                    .map_err(|e| e.to_string())
                            }
                        } else {
                            let fmt = match format {
                                MediaFormat::Webp => ImageFormat::Webp,
                                MediaFormat::Png => ImageFormat::Png,
                                MediaFormat::Jpeg => ImageFormat::Jpeg,
                                MediaFormat::Gif => ImageFormat::Gif,
                            };
                            let image = Image::from_bytes(fmt, bytes.to_vec());
                            image
                                .to_image_data(svg_renderer.clone())
                                .map_err(|e| e.to_string())
                        };
                        results.push((url, res));
                    }
                    results
                })
                .await;
            let _ = weak_view.update(cx, |view, cx| {
                let mut any_ready = false;
                for (url, res) in decoded_batch {
                    view.decoding_images.remove(&url);
                    match res {
                        Ok(render_img) => {
                            view.decoded_images.insert(url, render_img);
                            any_ready = true;
                        }
                        Err(err) => {
                            log::warn!("cola-gpui: failed to decode media image: {err}");
                            view.failed_images.insert(url);
                        }
                    }
                }
                if any_ready {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn snapshot(&self) -> &Arc<ViewSnapshot> {
        &self.snapshot
    }

    pub fn apply_snapshot(&mut self, next: Arc<ViewSnapshot>, cx: &mut Context<Self>) {
        let new_item_count = next.items.len();
        let new_total_rows = new_item_count + 2;
        let should_scroll_to_msg = next.scroll_to_message_seq != self.last_scroll_to_message_seq;
        let should_scroll_bottom = next.scroll_to_bottom_seq != self.last_scroll_seq;

        let channel_changed = self.snapshot.active_channel_id != next.active_channel_id;
        if channel_changed {
            self.pressed_message_id = None;
            self.press_clear_task = None;
            self.highlighted_message_id = None;
            self.highlight_clear_task = None;
            self.swipe_reply = None;
            self.reset_overscroll();
            self.revealed_spoilers.clear();
            self.requested_invites.clear();
            self.requested_packs.clear();
        }

        if channel_changed || new_item_count != self.last_item_count {
            self.list_state.reset(new_total_rows);
            self.last_item_count = new_item_count;
        }

        self.snapshot = next;
        self.media_dirty = true;

        if should_scroll_to_msg {
            self.last_scroll_to_message_seq = self.snapshot.scroll_to_message_seq;
            if let Some(target_id) = self.snapshot.scroll_to_message_id.clone() {
                if let Some(idx) = self.snapshot.items.iter().position(|m| m.id == target_id) {
                    self.list_state.scroll_to_reveal_item(idx + 1);
                    self.flash_highlight_message(target_id, cx);
                }
            }
        } else if should_scroll_bottom && new_total_rows > 0 {
            self.last_scroll_seq = self.snapshot.scroll_to_bottom_seq;
            self.list_state.scroll_to(ListOffset {
                item_ix: new_total_rows - 1,
                offset_in_item: px(0.0),
            });
        }

        cx.notify();
    }

    fn render_top_spacer(&self, palette: ColaPalette) -> gpui::AnyElement {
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

        let intro = div()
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

        let mut wrapper = div()
            .w_full()
            .flex()
            .flex_col()
            .child(div().w_full().h(px(spacer_h)))
            .child(intro);

        if self.snapshot.has_older_messages {
            let store_for_older = Arc::clone(&self.store);
            let label = if self.snapshot.is_loading_messages {
                "Loading older messages…"
            } else {
                "Load older messages"
            };
            wrapper = wrapper.child(
                div().px(px(16.0)).pb(px(10.0)).child(
                    div()
                        .id("load-older-messages")
                        .px(px(12.0))
                        .py(px(6.0))
                        .rounded(px(999.0))
                        .bg(palette.chip_bg)
                        .border_1()
                        .border_color(palette.chip_border)
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.text_secondary)
                        .on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                            cx.stop_propagation();
                            store_for_older.dispatch_canvas_intent(CanvasIntent::LoadOlderMessages);
                        })
                        .child(label),
                ),
            );
        }

        wrapper
            .child(div().mx(px(16.0)).h(px(1.0)).bg(palette.divider))
            .child(div().h(px(4.0)))
            .into_any_element()
    }

    fn render_bottom_spacer(&self) -> gpui::AnyElement {
        let typing_extra = if self.snapshot.typing_users.is_empty() {
            0.0
        } else {
            24.0
        };
        let spacer_h = self.snapshot.canvas_insets.bottom + 14.0 + typing_extra;
        div().w_full().h(px(spacer_h)).into_any_element()
    }

}

impl Render for ColaFeedView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.media_dirty {
            self.media_dirty = false;
            self.ensure_media_decoded(cx);
        }
        if !is_physical_touch_down(TouchPhase::Moved)
            && (self.overscroll_y.abs() > 0.25 || self.overscroll_raw.abs() > 0.25)
            && self.overscroll_spring_task.is_none()
        {
            self.start_overscroll_spring(cx);
        }
        let palette =
            ColaPalette::for_snapshot(self.snapshot.is_dark, self.snapshot.palette.as_ref());
        let insets = self.snapshot.canvas_insets;
        let item_count = self.snapshot.items.len();

        let view_entity = cx.entity().clone();
        let list_view_entity = view_entity.clone();
        let capture_view_entity = view_entity.clone();
        let virtual_list = list(self.list_state.clone(), move |ix, _window, cx| {
            let view = list_view_entity.read(cx);
            if ix == 0 {
                view.render_top_spacer(palette)
            } else if ix <= item_count {
                if let Some(item) = view.snapshot.items.get(ix - 1) {
                    view.render_message_row(item, palette, &list_view_entity)
                } else {
                    div().into_any_element()
                }
            } else {
                view.render_bottom_spacer()
            }
        })
        .size_full();

        let overscroll_capture_overlay = div().absolute().inset_0().child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let view = capture_view_entity.clone();
                    window.on_mouse_event(move |event: &ScrollEvent, phase, _window, cx| {
                        if phase != DispatchPhase::Capture || !bounds.contains(&event.position) {
                            return;
                        }
                        let consumed =
                            view.update(cx, |this, cx| this.handle_overscroll_capture(event, cx));
                        if consumed {
                            cx.stop_propagation();
                        }
                    });
                },
            )
            .size_full(),
        );

        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .font_family(crate::fonts::COLA_FONT_FAMILY)
            .bg(palette.canvas_bg)
            .pl(px(insets.left))
            .pr(px(insets.right))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _win, cx| {
                    this.clear_pressed_message(cx);
                    this.finish_or_cancel_active_swipe(false, cx);
                    if this.overscroll_y.abs() > 0.25 && this.overscroll_spring_task.is_none() {
                        this.start_overscroll_spring(cx);
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _win, cx| {
                    this.clear_pressed_message(cx);
                    this.finish_or_cancel_active_swipe(false, cx);
                    if this.overscroll_y.abs() > 0.25 && this.overscroll_spring_task.is_none() {
                        this.start_overscroll_spring(cx);
                    }
                }),
            )
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, _win, cx| {
                this.clear_pressed_message(cx);
                match ev.touch_phase {
                    TouchPhase::Ended => this.finish_or_cancel_active_swipe(true, cx),
                    TouchPhase::Cancelled => this.finish_or_cancel_active_swipe(false, cx),
                    _ => {}
                }
            }))
            .child(
                div()
                    .size_full()
                    .when(self.overscroll_y.abs() > 0.1, |el| {
                        el.relative().top(px(self.overscroll_y))
                    })
                    .child(virtual_list),
            )
            .child(overscroll_capture_overlay)
            .when_some(self.snapshot.feed_banner.clone(), |el, banner| {
                el.child(
                    div()
                        .absolute()
                        .top(px(insets.top + 8.0))
                        .left(px(12.0 + insets.left))
                        .right(px(12.0 + insets.right))
                        .px(px(12.0))
                        .py(px(8.0))
                        .rounded(px(10.0))
                        .bg(palette.banner_bg)
                        .border_1()
                        .border_color(palette.banner_border)
                        .text_size(px(12.0))
                        .text_color(palette.text_primary)
                        .child(SharedString::from(banner)),
                )
            })
    }
}

/// Mount the Cola feed view as the root of the embedded GPUI window.
///
/// NOTE: In stock `gpui 0.3.0`, `App::open_window` returns a `Task` that cancels
/// window creation if dropped, so we call `.detach_and_log_err(cx)`.
pub fn mount_cola_window(cx: &mut App, store: Arc<ColaStore>) {
    crate::fonts::register_cola_fonts(cx);
    let task = cx.open_window(
        gpui::WindowOptions {
            window_bounds: None,
            ..Default::default()
        },
        move |_window, cx| cx.new(|cx| ColaFeedView::new(store, cx)),
    );
    task.detach_and_log_err(cx);
}

#[cfg(test)]
mod tests {
    use super::{inverse_rubber_band, rubber_band};

    #[test]
    fn rubber_band_is_symmetric_monotonic_and_bounded() {
        let h = 800.0;
        assert_eq!(rubber_band(0.0, h), 0.0);

        let a = rubber_band(50.0, h);
        let b = rubber_band(200.0, h);
        let c = rubber_band(10_000.0, h);
        assert!(a > 0.0 && a < b && b < c);
        assert!(c < h);
        assert!((rubber_band(-200.0, h) + b).abs() < 1e-4);

        for raw in [-350.0, -80.0, -12.0, 0.0, 12.0, 80.0, 350.0] {
            let round_tripped = inverse_rubber_band(rubber_band(raw, h), h);
            assert!((round_tripped - raw).abs() < 1e-3);
        }
    }
}

#[path = "feed_view_row.rs"]
mod feed_view_row;
#[path = "feed_view_text.rs"]
mod feed_view_text;
