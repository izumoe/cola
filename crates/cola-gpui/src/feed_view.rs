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
        if self.decoded_images.len() > 256 {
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

    fn is_mention_of_me(&self, span: &RichTextSpanModel, slice: &str) -> bool {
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

    fn render_styled_segment(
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

    fn render_clickable_custom_emoji(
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

    fn is_inline_channel_or_message_pill(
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

    fn render_channel_or_message_pill(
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
        palette: ColaPalette,
        view_entity: &Entity<Self>,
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
                    JumboEntry::Custom {
                        span,
                        img: rimg,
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
                s.custom_emoji_url
                    .as_deref()
                    .is_some_and(|u| self.decoded_images.contains_key(u))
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

    fn render_colibri_link_cards(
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

                    let mut previews: Vec<Arc<RenderImage>> = Vec::new();
                    let mut total_emojis = 0usize;
                    if let Some(pack) = matched_pack {
                        total_emojis = pack.total_emojis;
                        for u in pack.preview_urls.into_iter().take(PACK_EMBED_MAX_PREVIEWS) {
                            if let Some(img_ref) = self.decoded_images.get(&u) {
                                previews.push(Arc::clone(img_ref));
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
                        for (p_idx, img_ref) in previews.into_iter().enumerate() {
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

    fn render_message_row(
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

        let mut decoded_images_atts: Vec<(usize, &AttachmentCardModel, &Arc<RenderImage>)> =
            Vec::new();
        let mut other_atts: Vec<(usize, &AttachmentCardModel)> = Vec::new();
        for (idx, att) in all_atts.into_iter().enumerate() {
            if att.kind == AttachmentKindModel::Image {
                if let Some(render_img) = att
                    .preview_url
                    .as_deref()
                    .or(att.url.as_deref())
                    .and_then(|u| self.decoded_images.get(u))
                {
                    decoded_images_atts.push((idx, att, render_img));
                    continue;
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
            for (idx, att, render_img) in decoded_images_atts {
                let spoiler_key = format!("att-sp:{}:{idx}", item.id);
                let is_spoiler_hidden =
                    att.spoiler && !self.revealed_spoilers.contains(&spoiler_key);
                let mut tile = div()
                    .id(SharedString::from(format!("img-att-{}-{idx}", item.id)))
                    .relative()
                    .w(px(136.0))
                    .h(px(136.0))
                    .rounded(px(8.0))
                    .overflow_hidden()
                    .border_1()
                    .border_color(palette.embed_border);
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
            for (idx, att, render_img) in decoded_images_atts {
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
                    .overflow_hidden()
                    .border_1()
                    .border_color(palette.embed_border);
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
                    let avatar_img = att
                        .author_avatar_url
                        .as_deref()
                        .and_then(|u| self.decoded_images.get(u));

                    if author_name.is_some() || site_name.is_some() || avatar_img.is_some() {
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

                    if let Some(render_img) = att
                        .preview_url
                        .as_deref()
                        .and_then(|u| self.decoded_images.get(u))
                    {
                        let max_w = 312.0_f32;
                        let height = match (att.width, att.height) {
                            (Some(w), Some(h)) if w > 0 && h > 0 => {
                                (max_w * (h as f32 / w as f32)).clamp(84.0, 180.0)
                            }
                            _ => 156.0,
                        };
                        inner = inner.child(
                            img(ImageSource::Render(Arc::clone(render_img)))
                                .mt(px(4.0))
                                .w_full()
                                .h(px(height))
                                .rounded(px(6.0))
                                .object_fit(ObjectFit::Cover),
                        );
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

        if !item.reactions.is_empty() || item.thread_id.is_some() || item.thread_reply_count > 0 {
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

            if item.thread_id.is_some() || item.thread_reply_count > 0 {
                let count_label = match item.thread_reply_count {
                    0 => None,
                    1 => Some("1 reply".to_string()),
                    n => Some(format!("{n} replies")),
                };
                let thread_label = match (
                    item.thread_name.as_deref().filter(|s| !s.is_empty()),
                    count_label,
                ) {
                    (Some(name), Some(cnt)) => format!("{name} · {cnt}"),
                    (Some(name), None) => name.to_string(),
                    (None, Some(cnt)) => cnt,
                    (None, None) => "Thread".to_string(),
                };
                let mut pill = div()
                    .id(SharedString::from(format!("thread-{}", item.id)))
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(px(8.0))
                    .bg(palette.accent_soft)
                    .text_size(px(11.5))
                    .text_color(palette.accent)
                    .child(SharedString::from(thread_label));
                if let Some(thread_id) = item.thread_id.clone() {
                    let store_for_thread = Arc::clone(&self.store);
                    let view_for_thread = view_entity.clone();
                    pill = pill.on_mouse_down(MouseButton::Left, move |_ev, _win, cx| {
                        cx.stop_propagation();
                        view_for_thread.update(cx, |view, cx| {
                            view.clear_pressed_message(cx);
                        });
                        store_for_thread.dispatch_canvas_intent(CanvasIntent::OpenThread {
                            thread_id: thread_id.clone(),
                        });
                    });
                }
                footer = footer.child(pill);
            }

            content = content.child(footer);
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
            .pt(px(if grouped { 2.0 } else { 11.0 }))
            .pb(px(3.0))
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
