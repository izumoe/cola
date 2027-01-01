//! Reactive state machine decoupled from GPUI and native toolkits.
//!
//! Coordinates ATProto OAuth / App Password login, persisted sessions, multi-Space/channel
//! navigation, live WebSocket event ingestion, immutable `ViewSnapshot` publishing, and
//! typed `UiAction` host intents.

use cola_core::{
    begin_oauth, build_http_client, color_from_did, complete_oauth, detect_media_format,
    login_with_app_password, parse_colibri_internal_link, parse_colibri_pack_link,
    parse_composer_text,
    read_image_dimensions, short_time_label, utc_now_iso, ActorPreferences, ActorProfileSummary,
    Attachment,
    AttachmentKind, AuthSession, BannedMember, Channel,
    ChannelKind, ColibriClient, ColibriInternalLink, CustomEmoji, EmojiPack, FacetFeature,
    InMemoryStore, InvitationDetails, JoinApplication, JoinCommunityOutcome, LiveSyncHandle,
    LiveSyncUpdate, LocalStore, MediaCache, MemberProfile, Message,
    MessageReplyRef, MockColaClient, ModerationLogEntry, MuteSubject, NotificationItem,
    PendingAttachment,
    PendingOAuthFlow, PersistedSession, ProfileUpdateInput, SessionState, Space, SpaceCategory,
    SpaceInvitation, SpaceRole, StatusUpdateInput, StreamEvent,
    StreamEventParser, TextFacet, ThreadAnchor, ThreadSummary, UnreadStatus, WorkspaceCache,
    DEFAULT_APPVIEW_URL, NATIVE_CALLBACK_SCHEME,
};
pub use cola_core::{CachedMedia, MediaFormat};
use cola_ui_models::{
    ActiveSheetSnapshot, AttachmentCardModel, AttachmentKindModel, AuthMethodLabel, AuthSnapshot,
    AuthStatus, AuthorModel, BannedMemberModel, BridgeUpdate, CanvasInsets, ChannelKindModel,
    ChannelSummaryModel, ComposerAttachmentModel, ComposerSnapshot, ConnectionStatus,
    ContextMenuItem, CustomEmojiModel, DeliveryStateModel, DynamicPaletteModel, EditingBannerModel,
    EmojiPackKindModel, EmojiPackModel,
    FeedItemModel,
    HapticKind, HostEvent, JoinApplicationModel, MemberSummaryModel, MentionKindModel,
    ModerationLogEntryModel, NotificationItemModel, ReactionGroupModel, ReactionModel,
    ReactorModel, ReplyBannerModel,
    ReplyQuoteModel, RichTextSpanModel, ScreenPoint, SheetAction, SheetDetent, SheetPayload,
    SpaceAdminPermissionsModel, SpaceCategoryModel, SpaceInvitationModel, SpaceRoleModel,
    SpaceSummaryModel, StatusBarStyle, ThreadPreviewModel, ThreadSummaryModel, UiAction,
    ViewSnapshot,
};
use parking_lot::Mutex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

const MAX_PENDING_ATTACHMENTS: usize = 4;
const MAX_ATTACHMENT_BYTES: u64 = 8 * 1024 * 1024;
const MAX_VIDEO_ATTACHMENT_BYTES: u64 = 50 * 1024 * 1024;
const MAX_COMPOSER_CHARS: u32 = 2048;
const MAX_SNAPSHOT_CUSTOM_EMOJIS: usize = 120;
const MAX_SNAPSHOT_EMOJI_PACKS: usize = 12;
const MAX_EMOJIS_PER_PACK: usize = 48;
const MAX_CACHED_CHANNELS: usize = 24;
const MAX_CACHED_PACKS: usize = 64;

pub type HostNotifier = Arc<dyn Fn() + Send + Sync>;

/// User intents emitted by the embedded GPUI canvas.
#[derive(Debug, Clone, PartialEq)]
pub enum CanvasIntent {
    TapMessage {
        message_id: String,
    },
    TapAuthor {
        did: String,
    },
    JumpToMessage {
        message_id: String,
    },
    ReplyToMessage {
        message_id: String,
    },
    TriggerHaptic {
        kind: HapticKind,
    },
    OpenContextMenu {
        message_id: String,
        anchor: ScreenPoint,
    },
    ToggleReaction {
        message_id: String,
        emoji: String,
    },
    InspectReactions {
        message_id: String,
        initial_emoji: Option<String>,
    },
    TapCustomEmoji {
        uri: String,
        shortcode: String,
    },
    OpenLink {
        url: String,
    },
    OpenVideo {
        url: String,
        title: String,
    },
    OpenImage {
        url: String,
        title: String,
        alt: Option<String>,
    },
    CopyText {
        text: String,
    },
    HydrateInvite {
        code: String,
        community: Option<String>,
    },
    HydrateEmojiPack {
        owner_did: String,
        pack_rkey: String,
    },
    OpenThread {
        thread_id: String,
    },
    TapChannelHeader,
    LoadOlderMessages,
    ScrolledNearBottom(bool),
    RetrySend {
        local_id: String,
    },
    DismissFailedSend {
        local_id: String,
    },
}

#[derive(Debug, Clone)]
struct OutgoingMessageRecord {
    space: Space,
    channel_id: String,
    text: String,
    facets: Vec<TextFacet>,
    parent_uri: Option<String>,
    attachments: Vec<PendingAttachment>,
    state: DeliveryStateModel,
    error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct EmojiPackPreview {
    pub name: String,
    pub total_emojis: usize,
    pub is_followed: bool,
    pub preview_urls: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvitationPreview {
    pub community_did: String,
    pub community_name: String,
    pub community_description: String,
    pub community_icon_url: Option<String>,
    pub member_count: u32,
    pub is_member: bool,
    pub active: bool,
    pub is_joining: bool,
    pub status_label: Option<String>,
}

struct InnerState {
    session: AuthSession,
    auth_status: AuthStatus,
    auth_error: Option<String>,
    auth_method: AuthMethodLabel,
    appview_url: String,
    pds_url: Option<String>,
    pending_oauth: Option<PendingOAuthFlow>,
    spaces: Vec<Space>,
    channels_by_space: HashMap<String, Vec<Channel>>,
    threads_by_space: HashMap<String, Vec<ThreadSummary>>,
    threads_cursor_by_space: HashMap<String, Option<String>>,
    loading_more_threads_spaces: HashSet<String>,
    members_by_space: HashMap<String, Vec<MemberProfile>>,
    members_cursor_by_space: HashMap<String, Option<String>>,
    loading_more_members_spaces: HashSet<String>,
    /// Hydrated Bluemoji metadata keyed by canonical AT-URI.
    emoji_registry: HashMap<String, CustomEmoji>,
    /// Ordered AT-URIs from the user's own uploads and followed packs.
    library_emoji_uris: Vec<String>,
    /// Ordered AT-URIs per Space owner DID.
    space_emoji_uris: HashMap<String, Vec<String>>,
    /// Explicit packs from the user's own Bluemoji catalog.
    own_packs: Vec<EmojiPack>,
    /// Followed Bluemoji packs returned by `get_emoji_library`.
    followed_pack_views: Vec<EmojiPack>,
    /// Explicit packs per Space owner DID.
    space_packs: HashMap<String, Vec<EmojiPack>>,
    /// Discovered pack URIs loaded from channel links or tapped emojis.
    discovered_pack_uris: Vec<String>,
    /// Maps followed pack/emoji AT-URI -> follow record key (`rkey`).
    followed_packs: HashMap<String, String>,
    /// Cached emoji pack payloads keyed by pack AT-URI.
    pack_cache: HashMap<String, (EmojiPack, Vec<CustomEmoji>)>,
    /// Monotonic revision bumped whenever emoji registries/packs/follows or media paths change.
    emoji_cache_rev: u64,
    cached_custom_emojis: Option<(u64, String, Vec<CustomEmojiModel>)>,
    cached_emoji_packs: Option<(u64, String, Vec<EmojiPackModel>)>,
    profile_cache: HashMap<String, ActorProfileSummary>,
    profile_hydrate_in_flight: HashSet<String>,
    typing_by_channel: HashMap<String, Vec<(String, std::time::Instant)>>,
    last_typing_sent: Option<(String, std::time::Instant)>,
    invite_cache: HashMap<String, InvitationDetails>,
    invite_loading: HashSet<String>,
    pack_loading: HashSet<String>,
    invite_joining: HashSet<String>,
    invite_status: HashMap<String, String>,
    active_space_id: String,
    active_channel_id: String,
    messages: Vec<Message>,
    messages_by_channel: HashMap<String, Vec<Message>>,
    next_cursor_by_channel: HashMap<String, Option<String>>,
    unread_by_channel: HashMap<String, UnreadStatus>,
    unread_divider_cursor_by_channel: HashMap<String, String>,
    last_read_push: HashMap<String, (String, std::time::Instant)>,
    outgoing_messages: HashMap<String, OutgoingMessageRecord>,
    muted_spaces: HashSet<String>,
    muted_channels: HashSet<String>,
    categories_by_space: HashMap<String, Vec<SpaceCategory>>,
    invitations_by_space: HashMap<String, Vec<SpaceInvitation>>,
    roles_by_space: HashMap<String, Vec<SpaceRole>>,
    bans_by_space: HashMap<String, Vec<BannedMember>>,
    mod_log_by_space: HashMap<String, Vec<ModerationLogEntry>>,
    applications_by_space: HashMap<String, Vec<JoinApplication>>,
    admin_loading: bool,
    admin_busy: bool,
    admin_error: Option<String>,
    layout_generation: u64,
    notifications: Vec<NotificationItem>,
    notifications_cursor: Option<String>,
    unread_notifications: u32,
    is_loading_notifications: bool,
    reaction_usage: BTreeMap<String, u32>,
    last_channel_by_space: HashMap<String, String>,
    reply_target: Option<MessageReplyRef>,
    /// Active edit mode: `(message_id, original_text)`.
    editing_target: Option<(String, String)>,
    pending_attachments: Vec<PendingAttachment>,
    channel_drafts: HashMap<String, String>,
    draft_revision: u64,
    /// Maps `(channel_id, target_message_rkey, emoji)` -> viewer's `social.colibri.beta.reaction` rkey.
    my_reaction_rkeys: HashMap<(String, String, String), String>,
    is_saving_profile: bool,
    profile_save_error: Option<String>,
    active_sheet: Option<ActiveSheetSnapshot>,
    menu_targets: HashMap<String, String>,
    is_dark: bool,
    animate_gifs: bool,
    dynamic_palette: Option<DynamicPaletteModel>,
    is_loading_messages: bool,
    feed_banner: Option<String>,
    connection_status: ConnectionStatus,
    insets: CanvasInsets,
    near_bottom: bool,
    version: u64,
    scroll_to_bottom_seq: u64,
    scroll_to_message_seq: u64,
    scroll_to_message_id: Option<String>,
    sheet_seq: u64,
    menu_seq: u64,
    pending_actions: Vec<UiAction>,
    snapshot: Arc<ViewSnapshot>,
    stream_parser: StreamEventParser,
    media_cache: Arc<MediaCache>,
}

impl InnerState {
    fn active_space(&self) -> Option<&Space> {
        self.spaces
            .iter()
            .find(|s| s.id == self.active_space_id)
            .or_else(|| self.spaces.first())
    }

    fn active_channel(&self) -> Option<&Channel> {
        self.channels_by_space
            .get(&self.active_space_id)
            .and_then(|list| list.iter().find(|c| c.id == self.active_channel_id))
            .or_else(|| {
                self.channels_by_space
                    .get(&self.active_space_id)
                    .and_then(|list| list.first())
            })
    }

    fn active_members(&self) -> &[MemberProfile] {
        self.members_by_space
            .get(&self.active_space_id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    fn active_channels(&self) -> &[Channel] {
        self.channels_by_space
            .get(&self.active_space_id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    fn active_thread(&self) -> Option<&ThreadSummary> {
        self.threads_by_space
            .get(&self.active_space_id)
            .and_then(|list| list.iter().find(|t| t.id == self.active_channel_id))
    }

    fn anchored_thread_for(&self, channel_id: &str, message_id: &str) -> Option<&ThreadSummary> {
        self.threads_by_space
            .get(&self.active_space_id)
            .and_then(|list| {
                list.iter().find(|t| {
                    t.anchor
                        .as_ref()
                        .is_some_and(|a| a.space == channel_id && a.rkey == message_id)
                })
            })
    }

    fn switch_to_channel(
        &mut self,
        space_id: String,
        channel_id: String,
        demo_client: &MockColaClient,
        local_store: &Arc<dyn LocalStore>,
    ) -> Option<BgJob> {
        if !self.active_channel_id.is_empty() && !self.messages.is_empty() {
            let prev_ch = self.active_channel_id.clone();
            let prev_msgs = self.messages.clone();
            self.cache_channel_messages(prev_ch, prev_msgs);
        }
        if let Some(u) = self.unread_by_channel.get(&channel_id) {
            if u.has_unread {
                if let Some(cur) = u.cursor.clone() {
                    self.unread_divider_cursor_by_channel.insert(channel_id.clone(), cur);
                } else {
                    self.unread_divider_cursor_by_channel.remove(&channel_id);
                }
            } else {
                self.unread_divider_cursor_by_channel.remove(&channel_id);
            }
        } else {
            self.unread_divider_cursor_by_channel.remove(&channel_id);
        }
        self.active_space_id = space_id.clone();
        self.active_channel_id = channel_id.clone();
        if !space_id.is_empty() && !channel_id.is_empty() {
            self.last_channel_by_space
                .insert(space_id.clone(), channel_id.clone());
        }
        self.reply_target = None;
        self.editing_target = None;
        self.pending_attachments.clear();
        self.feed_banner = None;
        if !self.channel_drafts.contains_key(&channel_id) {
            if let Ok(Some(saved)) = local_store.load_draft(&channel_id) {
                self.channel_drafts.insert(channel_id.clone(), saved);
            }
        }
        self.draft_revision += 1;
        if self.auth_status == AuthStatus::Demo {
            self.messages = demo_client.seed_messages_for_channel(&channel_id);
            if let Some(cached) = self.messages_by_channel.get(&channel_id).cloned() {
                if !cached.is_empty() {
                    self.messages = cached;
                }
            }
            let _ = self.mark_channel_read(&channel_id);
            self.scroll_to_bottom_seq += 1;
            self.pending_actions.push(UiAction::TriggerHaptic {
                kind: HapticKind::Selection,
            });
            self.commit_snapshot();
            None
        } else if let Some(space) = self.spaces.iter().find(|s| s.id == space_id).cloned() {
            let cached_msgs = self
                .messages_by_channel
                .get(&channel_id)
                .cloned()
                .or_else(|| {
                    let disk = local_store.load_messages(&channel_id).unwrap_or_default();
                    if disk.is_empty() {
                        None
                    } else {
                        Some(disk)
                    }
                });
            if let Some(msgs) = cached_msgs {
                self.cache_channel_messages(channel_id.clone(), msgs.clone());
                self.messages = msgs;
                self.is_loading_messages = false;
                self.scroll_to_bottom_seq += 1;
            } else {
                self.is_loading_messages = true;
                self.messages.clear();
            }
            self.pending_actions.push(UiAction::TriggerHaptic {
                kind: HapticKind::Selection,
            });
            self.commit_snapshot();
            Some(BgJob::LoadChannel { space, channel_id })
        } else {
            self.commit_snapshot();
            None
        }
    }

    fn start_create_thread(
        &mut self,
        channel_id: String,
        raw_name: String,
        anchor_message_id: Option<String>,
        sheet_to_dismiss: Option<String>,
        demo_client: &MockColaClient,
        local_store: &Arc<dyn LocalStore>,
    ) -> Option<BgJob> {
        let anchor_msg = anchor_message_id
            .as_deref()
            .and_then(|id| self.messages.iter().find(|m| m.id == id))
            .cloned();
        let trimmed = raw_name.trim();
        let name = if !trimmed.is_empty() {
            trimmed.chars().take(128).collect::<String>()
        } else if let Some(msg) = &anchor_msg {
            let derived: String = msg
                .text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(48)
                .collect();
            if derived.is_empty() {
                "New thread".to_string()
            } else {
                derived
            }
        } else {
            "New thread".to_string()
        };

        if let Some(sheet_id) = sheet_to_dismiss {
            if self.active_sheet.as_ref().is_some_and(|s| s.id == sheet_id) {
                self.active_sheet = None;
                self.pending_actions.push(UiAction::DismissSheet { id: sheet_id });
            }
        }

        // If anchored to a message that already has a thread, just open it.
        if let Some(msg_id) = anchor_message_id.as_deref() {
            if let Some(existing_id) = self
                .anchored_thread_for(&channel_id, msg_id)
                .map(|t| t.id.clone())
            {
                let space_id = self.active_space_id.clone();
                return self.switch_to_channel(space_id, existing_id, demo_client, local_store);
            }
        }

        let target_channel_id = if self.active_thread().is_some() {
            self.active_thread()
                .map(|t| t.channel_id.clone())
                .unwrap_or(channel_id)
        } else {
            channel_id
        };

        if self.auth_status == AuthStatus::Demo {
            let space_id = self.active_space_id.clone();
            let thread_id = format!("thread-demo-{}", cola_core::generate_tid());
            let anchor = anchor_msg.as_ref().map(|m| ThreadAnchor {
                space: target_channel_id.clone(),
                did: m.author_did.clone(),
                rkey: m.id.clone(),
                cid: None,
            });
            let thread = ThreadSummary {
                id: thread_id.clone(),
                channel_id: target_channel_id,
                space_id: space_id.clone(),
                name,
                anchor,
                created_by: self.session.did().to_string(),
                last_activity_at: utc_now_iso(),
                message_count: 0,
                is_private: false,
                is_closed: false,
                is_locked: false,
                can_post: true,
                can_close: true,
                can_lock: true,
                can_delete: true,
                following: true,
                has_unread: false,
            };
            self.threads_by_space
                .entry(space_id.clone())
                .or_default()
                .insert(0, thread);
            self.messages_by_channel.insert(thread_id.clone(), Vec::new());
            self.switch_to_channel(space_id, thread_id, demo_client, local_store);
            None
        } else if let Some(space) = self.active_space().cloned() {
            let anchor = anchor_msg.as_ref().map(|m| ThreadAnchor {
                space: target_channel_id.clone(),
                did: m.author_did.clone(),
                rkey: m.id.clone(),
                cid: None,
            });
            self.is_loading_messages = true;
            self.feed_banner = None;
            self.commit_snapshot();
            Some(BgJob::CreateThread {
                space,
                channel_id: target_channel_id,
                name,
                anchor,
            })
        } else {
            self.commit_snapshot();
            None
        }
    }

    fn recompute_insets(&mut self) {
        self.insets.top = (self.insets.safe_top + self.insets.top_chrome_height).max(0.0);
        self.insets.bottom = (self.insets.safe_bottom.max(self.insets.keyboard_height)
            + self.insets.composer_height)
            .max(0.0);
    }

    fn mark_channel_read(&mut self, channel_id: &str) -> Option<BgJob> {
        let latest = if self.active_channel_id == channel_id {
            self.messages.iter().rev().find_map(|m| {
                m.placement
                    .clone()
                    .or_else(|| (!m.id.starts_with("local-")).then(|| m.id.clone()))
            })
        } else {
            self.messages_by_channel.get(channel_id).and_then(|list| {
                list.iter().rev().find_map(|m| {
                    m.placement
                        .clone()
                        .or_else(|| (!m.id.starts_with("local-")).then(|| m.id.clone()))
                })
            })
        };
        let entry = self
            .unread_by_channel
            .entry(channel_id.to_string())
            .or_insert_with(|| UnreadStatus {
                channel_id: channel_id.to_string(),
                has_unread: false,
                unread_mentions: 0,
                cursor: None,
            });
        let was_unread = entry.has_unread;
        let prev_cursor = entry.cursor.clone();
        entry.has_unread = false;
        entry.unread_mentions = 0;
        if let Some(ref cur) = latest {
            entry.cursor = Some(cur.clone());
        }
        if self.auth_status != AuthStatus::SignedIn {
            return None;
        }
        let cursor = latest?;
        if !was_unread && prev_cursor.as_deref() == Some(cursor.as_str()) {
            return None;
        }
        let should_push = match self.last_read_push.get(channel_id) {
            Some((prev, ts)) if prev == &cursor && ts.elapsed() < Duration::from_secs(2) => false,
            _ => true,
        };
        if !should_push {
            return None;
        }
        let space = self
            .channels_by_space
            .iter()
            .find(|(_, chs)| chs.iter().any(|c| c.id == channel_id))
            .map(|(sid, _)| sid.as_str())
            .or_else(|| {
                self.threads_by_space
                    .iter()
                    .find(|(_, ths)| ths.iter().any(|t| t.id == channel_id))
                    .map(|(sid, _)| sid.as_str())
            })
            .and_then(|sid| self.spaces.iter().find(|s| s.id == sid))
            .or_else(|| self.active_space())
            .cloned()?;
        self.last_read_push
            .insert(channel_id.to_string(), (cursor.clone(), std::time::Instant::now()));
        Some(BgJob::PutReadCursor {
            space,
            channel_id: channel_id.to_string(),
            cursor,
        })
    }

    fn build_snapshot(&mut self) -> Arc<ViewSnapshot> {
        let custom_emojis = match &self.cached_custom_emojis {
            Some((rev, sid, cached))
                if *rev == self.emoji_cache_rev && *sid == self.active_space_id =>
            {
                cached.clone()
            }
            _ => {
                let built = self.build_custom_emoji_models();
                self.cached_custom_emojis = Some((
                    self.emoji_cache_rev,
                    self.active_space_id.clone(),
                    built.clone(),
                ));
                built
            }
        };
        let emoji_packs = match &self.cached_emoji_packs {
            Some((rev, sid, cached))
                if *rev == self.emoji_cache_rev && *sid == self.active_space_id =>
            {
                cached.clone()
            }
            _ => {
                let built = self.build_emoji_pack_models();
                self.cached_emoji_packs = Some((
                    self.emoji_cache_rev,
                    self.active_space_id.clone(),
                    built.clone(),
                ));
                built
            }
        };
        let active_space = self.active_space();
        let active_channel = self.active_channel();
        let active_thread_ref = self.active_thread();
        let parent_channel = active_thread_ref.and_then(|t| {
            self.channels_by_space
                .get(&self.active_space_id)
                .and_then(|list| list.iter().find(|c| c.id == t.channel_id))
        });
        let space_name = active_space
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "Colibri".to_string());
        let channel_name = if let Some(t) = active_thread_ref {
            t.name.clone()
        } else {
            active_channel
                .map(|c| c.name.clone())
                .unwrap_or_else(|| "welcome".to_string())
        };
        let channel_topic = if active_thread_ref.is_some() {
            parent_channel
                .map(|c| format!("Thread in #{}", c.name))
                .unwrap_or_else(|| "Thread".to_string())
        } else {
            active_channel
                .map(|c| c.topic.clone())
                .unwrap_or_default()
        };
        let can_post = if let Some(t) = active_thread_ref {
            t.can_post && !t.is_closed && !t.is_locked
        } else {
            active_channel.map(|c| c.can_post).unwrap_or(false)
        };
        let threads: Vec<ThreadSummaryModel> = self
            .threads_by_space
            .get(&self.active_space_id)
            .map(|list| list.iter().map(thread_to_model).collect())
            .unwrap_or_default();
        let active_thread = active_thread_ref.map(thread_to_model);
        let active_parent_channel_id = active_thread_ref.map(|t| t.channel_id.clone());
        let active_parent_channel_name = parent_channel.map(|c| c.name.clone());

        let spaces = self
            .spaces
            .iter()
            .map(|s| {
                let icon_local_path = s
                    .icon_url
                    .as_deref()
                    .and_then(|u| self.media_cache.local_path_for(u));
                let banner_local_path = s
                    .banner_url
                    .as_deref()
                    .and_then(|u| self.media_cache.local_path_for(u));
                let space_is_muted = self.muted_spaces.contains(&s.id);
                let mut space_has_unread = false;
                let mut space_unread_mentions = 0u32;
                if let Some(chs) = self.channels_by_space.get(&s.id) {
                    for c in chs {
                        let ch_muted = space_is_muted || self.muted_channels.contains(&c.id);
                        if let Some(u) = self.unread_by_channel.get(&c.id) {
                            if u.has_unread && !ch_muted {
                                space_has_unread = true;
                            }
                            space_unread_mentions =
                                space_unread_mentions.saturating_add(u.unread_mentions);
                        }
                    }
                }
                if let Some(ths) = self.threads_by_space.get(&s.id) {
                    for t in ths {
                        let th_muted = space_is_muted
                            || self.muted_channels.contains(&t.channel_id)
                            || self.muted_channels.contains(&t.id);
                        if let Some(u) = self.unread_by_channel.get(&t.id) {
                            if u.has_unread && !th_muted {
                                space_has_unread = true;
                            }
                            space_unread_mentions =
                                space_unread_mentions.saturating_add(u.unread_mentions);
                        }
                    }
                }
                SpaceSummaryModel {
                    id: s.id.clone(),
                    name: s.name.clone(),
                    initials: make_initials(&s.name),
                    accent_color: color_from_did(&s.id),
                    member_count: s.member_count,
                    icon_url: s.icon_url.clone(),
                    icon_local_path,
                    description: s.description.clone(),
                    banner_url: s.banner_url.clone(),
                    banner_local_path,
                    has_unread: space_has_unread,
                    unread_mentions: space_unread_mentions,
                    is_muted: space_is_muted,
                }
            })
            .collect();

        let active_space_muted = self.muted_spaces.contains(&self.active_space_id);
        let channels = self
            .channels_by_space
            .get(&self.active_space_id)
            .map(|list| {
                list.iter()
                    .map(|c| {
                        let unread = self.unread_by_channel.get(&c.id);
                        let is_muted = active_space_muted || self.muted_channels.contains(&c.id);
                        ChannelSummaryModel {
                            id: c.id.clone(),
                            space_id: c.space_id.clone(),
                            name: c.name.clone(),
                            topic: c.topic.clone(),
                            kind: match c.kind {
                                ChannelKind::Text => ChannelKindModel::Text,
                                ChannelKind::Voice => ChannelKindModel::Voice,
                            },
                            can_post: c.can_post,
                            category_id: c.category_id.clone(),
                            category_name: c.category_name.clone(),
                            category_order: c.category_order,
                            position: c.position,
                            has_unread: !is_muted && unread.is_some_and(|u| u.has_unread),
                            unread_mentions: unread.map(|u| u.unread_mentions).unwrap_or(0),
                            is_muted,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();

        let members = self
            .active_members()
            .iter()
            .map(|m| {
                let avatar_local_path = m
                    .avatar_url
                    .as_deref()
                    .and_then(|u| self.media_cache.local_path_for(u));
                MemberSummaryModel {
                    did: m.did.clone(),
                    handle: m.handle.clone(),
                    display_name: m.display_name.clone(),
                    initials: make_initials(&m.display_name),
                    avatar_color: m.avatar_color,
                    avatar_url: m.avatar_url.clone(),
                    avatar_local_path,
                    online_state: m.online_state.clone(),
                    is_bot: m.is_bot,
                }
            })
            .collect();

        let anchored_by_rkey: HashMap<&str, &ThreadSummary> = self
            .threads_by_space
            .get(&self.active_space_id)
            .map(|list| {
                list.iter()
                    .filter_map(|t| {
                        let a = t.anchor.as_ref()?;
                        if a.space == self.active_channel_id {
                            Some((a.rkey.as_str(), t))
                        } else {
                            None
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();

        let divider_cursor = self
            .unread_divider_cursor_by_channel
            .get(&self.active_channel_id)
            .map(String::as_str);
        let mut marked_first_unread = false;
        let mut items = Vec::with_capacity(self.messages.len());
        let mut prev_msg: Option<&Message> = None;
        for msg in &self.messages {
            let separator_label = cola_core::message_separator_label(
                prev_msg.map(|p| p.created_at_iso.as_str()),
                &msg.created_at_iso,
            );
            let grouped_with_prev = separator_label.is_none()
                && prev_msg.is_some_and(|prev| {
                    !msg.author_did.is_empty()
                        && prev.author_did == msg.author_did
                        && msg.reply_to.is_none()
                        && msg.bridged_from.is_none()
                        && prev.bridged_from.is_none()
                });
            let is_first_unread = if !marked_first_unread {
                if let Some(cur) = divider_cursor {
                    let msg_cur = msg.placement.as_deref().unwrap_or(&msg.id);
                    if msg_cur > cur {
                        marked_first_unread = true;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            } else {
                false
            };
            let anchored_thread = anchored_by_rkey.get(msg.id.as_str()).copied();
            let last_thread_message = anchored_thread.and_then(|t| {
                self.messages_by_channel
                    .get(&t.id)
                    .and_then(|list| list.last())
            });
            let (delivery_state, delivery_error) = self
                .outgoing_messages
                .get(&msg.id)
                .map(|r| (r.state, r.error.clone()))
                .unwrap_or((DeliveryStateModel::Sent, None));
            items.push(message_to_item_model(
                msg,
                grouped_with_prev,
                separator_label,
                is_first_unread,
                delivery_state,
                delivery_error,
                anchored_thread,
                last_thread_message,
                &self.media_cache,
                &self.emoji_registry,
            ));
            prev_msg = Some(msg);
        }

        let reply_to = self.reply_target.as_ref().map(|r| ReplyBannerModel {
            message_id: r.message_id.clone(),
            author_name: r.author_name.clone(),
            preview: r.preview.clone(),
        });
        let editing = self
            .editing_target
            .as_ref()
            .map(|(message_id, original_text)| EditingBannerModel {
                message_id: message_id.clone(),
                original_text: original_text.clone(),
            });
        let draft_text = if let Some((_, orig)) = &self.editing_target {
            self.channel_drafts
                .get(&format!("__edit__{}", self.active_channel_id))
                .cloned()
                .unwrap_or_else(|| orig.clone())
        } else {
            self.channel_drafts
                .get(&self.active_channel_id)
                .cloned()
                .unwrap_or_default()
        };
        let pending_attachments = self
            .pending_attachments
            .iter()
            .map(|a| ComposerAttachmentModel {
                local_path: a.local_path.clone(),
                file_name: a.file_name.clone(),
                mime_type: a.mime_type.clone(),
                is_image: a.mime_type.starts_with("image/"),
                byte_size: a.byte_size,
                alt: a.alt.clone(),
                spoiler: a.spoiler,
            })
            .collect();

        let placeholder = if editing.is_some() {
            "Edit message…".to_string()
        } else if let Some(t) = active_thread_ref {
            if t.is_closed {
                "Thread is closed".to_string()
            } else if t.is_locked {
                "Thread is locked".to_string()
            } else if can_post {
                format!("Message {}", t.name)
            } else {
                format!("Read-only in {}", t.name)
            }
        } else if can_post {
            if active_channel.is_some_and(|c| c.kind == ChannelKind::Voice) {
                format!("Message #{channel_name} (voice chat)")
            } else {
                format!("Message #{channel_name}")
            }
        } else if active_channel.is_some_and(|c| c.kind == ChannelKind::Voice) {
            format!("Voice channel #{channel_name} (read-only)")
        } else if self.spaces.is_empty() {
            "No channel selected".to_string()
        } else {
            format!("Read-only in #{channel_name}")
        };

        let auth_avatar_url = match &self.auth_status {
            AuthStatus::SignedOut | AuthStatus::SigningIn { .. } => None,
            _ => self.session.avatar_url().map(str::to_string),
        };
        let auth_avatar_local_path = auth_avatar_url
            .as_deref()
            .and_then(|u| self.media_cache.local_path_for(u));

        let auth = AuthSnapshot {
            status: self.auth_status.clone(),
            did: if self.session.did().is_empty() {
                None
            } else {
                Some(self.session.did().to_string())
            },
            handle: if self.session.handle().is_empty() {
                None
            } else {
                Some(self.session.handle().to_string())
            },
            display_name: match &self.auth_status {
                AuthStatus::SignedOut | AuthStatus::SigningIn { .. } => None,
                _ => Some(self.session.display_name().to_string()),
            },
            avatar_url: auth_avatar_url,
            avatar_local_path: auth_avatar_local_path,
            description: self.session.description().to_string(),
            pronouns: self.session.pronouns().to_string(),
            accent_color: self.session.accent_color().map(str::to_string),
            banner_color: self.session.banner_color().map(str::to_string),
            sync_bluesky: self.session.sync_bluesky(),
            online_state: self.session.online_state().to_string(),
            status_text: self.session.status_text().to_string(),
            status_emoji: self.session.status_emoji().to_string(),
            pds_url: self.pds_url.clone(),
            appview_url: self.appview_url.clone(),
            auth_method: self.auth_method,
            error: self.auth_error.clone(),
        };

        let notification_models: Vec<NotificationItemModel> = self
            .notifications
            .iter()
            .map(|n| {
                let space_name = self
                    .spaces
                    .iter()
                    .find(|s| s.id == n.community_did)
                    .map(|s| s.name.clone())
                    .unwrap_or_else(|| "Space".to_string());
                let channel_name = self
                    .channels_by_space
                    .get(&n.community_did)
                    .and_then(|chs| chs.iter().find(|c| c.id == n.channel_id))
                    .map(|c| c.name.trim_start_matches('#').to_string())
                    .or_else(|| n.thread_name.clone())
                    .unwrap_or_else(|| {
                        n.channel_id
                            .rsplit('/')
                            .next()
                            .unwrap_or(&n.channel_id)
                            .to_string()
                    });
                let author_avatar_local_path = n
                    .author_avatar_url
                    .as_deref()
                    .and_then(|u| self.media_cache.local_path_for(u));
                let mut rich_spans = flatten_facets(&n.message_text, &n.facets, &self.emoji_registry);
                for span in &mut rich_spans {
                    if let Some(url) = span.custom_emoji_url.as_deref() {
                        span.custom_emoji_local_path = self.media_cache.local_path_for(url);
                    }
                }
                NotificationItemModel {
                    id: n.id.clone(),
                    kind: n.kind.clone(),
                    author_did: n.author_did.clone(),
                    author_name: n.author_name.clone(),
                    author_handle: n.author_handle.clone(),
                    author_avatar_url: n.author_avatar_url.clone(),
                    author_avatar_local_path,
                    space_id: n.community_did.clone(),
                    space_name,
                    channel_id: n.channel_id.clone(),
                    channel_name,
                    thread_id: n.thread_id.clone(),
                    thread_name: n.thread_name.clone(),
                    message_id: n.message_id.clone(),
                    preview: n.message_text.clone(),
                    rich_spans,
                    mention_role: n.mention_role.clone(),
                    timestamp: short_time_label(&n.indexed_at),
                    indexed_at: n.indexed_at.clone(),
                    is_unread: n.seen_at.is_none(),
                }
            })
            .collect();

        let typing_users: Vec<String> = self
            .typing_by_channel
            .get(&self.active_channel_id)
            .map(|list| {
                list.iter()
                    .filter(|(did, ts)| {
                        did != self.session.did() && ts.elapsed() < Duration::from_secs(6)
                    })
                    .map(|(did, _)| self.resolve_reactor(did).display_name)
                    .collect()
            })
            .unwrap_or_default();

        let active_space_mentions: u32 = self
            .channels_by_space
            .get(&self.active_space_id)
            .map(|list| {
                list.iter()
                    .filter_map(|c| self.unread_by_channel.get(&c.id))
                    .map(|u| u.unread_mentions)
                    .sum()
            })
            .unwrap_or(0);

        Arc::new(ViewSnapshot {
            version: self.version,
            scroll_to_bottom_seq: self.scroll_to_bottom_seq,
            scroll_to_message_seq: self.scroll_to_message_seq,
            scroll_to_message_id: self.scroll_to_message_id.clone(),
            auth,
            spaces,
            channels,
            threads,
            active_thread,
            active_parent_channel_id,
            active_parent_channel_name,
            members,
            custom_emojis,
            emoji_packs,
            active_space_id: self.active_space_id.clone(),
            active_channel_id: self.active_channel_id.clone(),
            space_name,
            channel_name,
            channel_topic,
            unread_count: active_space_mentions,
            is_dark: self.is_dark,
            palette: self.dynamic_palette.clone(),
            is_loading_messages: self.is_loading_messages,
            has_older_messages: self
                .next_cursor_by_channel
                .get(&self.active_channel_id)
                .and_then(|c| c.as_ref())
                .is_some(),
            has_more_members: self
                .members_cursor_by_space
                .get(&self.active_space_id)
                .and_then(|c| c.as_ref())
                .is_some(),
            is_loading_more_members: self
                .loading_more_members_spaces
                .contains(&self.active_space_id),
            has_more_threads: self
                .threads_cursor_by_space
                .get(&self.active_space_id)
                .and_then(|c| c.as_ref())
                .is_some(),
            is_loading_more_threads: self
                .loading_more_threads_spaces
                .contains(&self.active_space_id),
            typing_users,
            frequent_reactions: self.frequent_reactions(),
            animate_gifs: self.animate_gifs,
            notifications: notification_models,
            unread_notifications: self.unread_notifications,
            has_more_notifications: self.notifications_cursor.is_some(),
            is_loading_notifications: self.is_loading_notifications,
            feed_banner: self.feed_banner.clone(),
            connection_status: self.connection_status,
            composer: ComposerSnapshot {
                placeholder,
                enabled: can_post,
                reply_to,
                editing,
                draft_text,
                draft_revision: self.draft_revision,
                pending_attachments,
                max_chars: MAX_COMPOSER_CHARS,
            },
            active_sheet: self.active_sheet.clone(),
            canvas_insets: self.insets,
            items,
        })
    }

    fn build_emoji_pack_models(&self) -> Vec<EmojiPackModel> {
        let mut out: Vec<EmojiPackModel> = Vec::new();
        let mut seen_pack_ids: HashSet<String> = HashSet::new();
        let mut assigned_emoji_uris: HashSet<String> = HashSet::new();

        let parse_rkey = |uri: &str| -> Option<String> {
            uri.strip_prefix("at://")
                .and_then(|rest| {
                    let mut parts = rest.split('/');
                    let _did = parts.next()?;
                    let _col = parts.next()?;
                    let rkey = parts.next()?;
                    if rkey.is_empty() { None } else { Some(rkey.to_string()) }
                })
        };

        let make_pack_model = |pack: &EmojiPack,
                               kind: EmojiPackKindModel,
                               is_followed: bool,
                               explicit_icon: Option<&str>,
                               fallback_emojis: Option<&[CustomEmoji]>|
         -> Option<EmojiPackModel> {
            let mut emojis = Vec::new();
            let mut local_seen = HashSet::new();
            for uri in &pack.emoji_uris {
                if emojis.len() >= MAX_EMOJIS_PER_PACK || !local_seen.insert(uri.as_str()) {
                    continue;
                }
                if let Some(em) = self.emoji_registry.get(uri) {
                    emojis.push(custom_emoji_to_model(em, &self.media_cache));
                }
            }
            if emojis.is_empty() {
                if let Some(list) = fallback_emojis {
                    for em in list {
                        if emojis.len() >= MAX_EMOJIS_PER_PACK
                            || !local_seen.insert(em.uri.as_str())
                        {
                            continue;
                        }
                        emojis.push(custom_emoji_to_model(em, &self.media_cache));
                    }
                }
            }
            if emojis.is_empty() {
                return None;
            }
            let icon_url = explicit_icon
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .or_else(|| emojis.iter().find_map(|e| e.image_url.clone()));
            let icon_local_path = icon_url
                .as_deref()
                .and_then(|u| self.media_cache.local_path_for(u));
            let pack_rkey = parse_rkey(&pack.uri);
            Some(EmojiPackModel {
                id: pack.uri.clone(),
                owner_did: pack.owner_did.clone(),
                pack_rkey,
                name: pack.name.clone(),
                description: pack.description.clone(),
                kind,
                is_followed,
                icon_url,
                icon_local_path,
                emojis,
            })
        };

        fn push_pack(
            out: &mut Vec<EmojiPackModel>,
            seen_pack_ids: &mut HashSet<String>,
            assigned_emoji_uris: &mut HashSet<String>,
            model: EmojiPackModel,
        ) {
            if out.len() >= MAX_SNAPSHOT_EMOJI_PACKS || !seen_pack_ids.insert(model.id.clone()) {
                return;
            }
            for em in &model.emojis {
                assigned_emoji_uris.insert(em.uri.clone());
            }
            out.push(model);
        }

        // 1. Active Space pack(s) + remaining Space catalog emojis.
        let active_space = self.active_space();
        let active_space_icon = active_space.and_then(|s| s.icon_url.as_deref());
        let active_space_name = active_space
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "Space Emojis".to_string());
        if let Some(packs) = self.space_packs.get(&self.active_space_id) {
            for pack in packs {
                let cached_emojis = self.pack_cache.get(&pack.uri).map(|(_, e)| e.as_slice());
                if let Some(model) = make_pack_model(
                    pack,
                    EmojiPackKindModel::Space,
                    self.followed_packs.contains_key(&pack.uri),
                    active_space_icon,
                    cached_emojis,
                ) {
                    push_pack(&mut out, &mut seen_pack_ids, &mut assigned_emoji_uris, model);
                }
            }
        }
        if let Some(space_uris) = self.space_emoji_uris.get(&self.active_space_id) {
            let mut unassigned = Vec::new();
            let mut seen_u = HashSet::new();
            for uri in space_uris {
                if !assigned_emoji_uris.contains(uri) && seen_u.insert(uri.as_str()) {
                    if let Some(em) = self.emoji_registry.get(uri) {
                        if unassigned.len() < MAX_EMOJIS_PER_PACK {
                            unassigned.push(custom_emoji_to_model(em, &self.media_cache));
                        }
                    }
                }
            }
            if !unassigned.is_empty() {
                let icon_url = active_space_icon
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_string)
                    .or_else(|| unassigned.iter().find_map(|e| e.image_url.clone()));
                let icon_local_path = icon_url
                    .as_deref()
                    .and_then(|u| self.media_cache.local_path_for(u));
                push_pack(
                    &mut out,
                    &mut seen_pack_ids,
                    &mut assigned_emoji_uris,
                    EmojiPackModel {
                        id: format!("space:{}", self.active_space_id),
                        owner_did: self.active_space_id.clone(),
                        pack_rkey: None,
                        name: active_space_name,
                        description: "Emojis from this Space".to_string(),
                        kind: EmojiPackKindModel::Space,
                        is_followed: false,
                        icon_url,
                        icon_local_path,
                        emojis: unassigned,
                    },
                );
            }
        }

        // 2. Followed packs.
        for pack in &self.followed_pack_views {
            let cached_emojis = self.pack_cache.get(&pack.uri).map(|(_, e)| e.as_slice());
            if let Some(model) =
                make_pack_model(pack, EmojiPackKindModel::Followed, true, None, cached_emojis)
            {
                push_pack(&mut out, &mut seen_pack_ids, &mut assigned_emoji_uris, model);
            }
        }

        // 3. User's own packs + remaining library uploads.
        for pack in &self.own_packs {
            let cached_emojis = self.pack_cache.get(&pack.uri).map(|(_, e)| e.as_slice());
            if let Some(model) = make_pack_model(
                pack,
                EmojiPackKindModel::Library,
                self.followed_packs.contains_key(&pack.uri),
                None,
                cached_emojis,
            ) {
                push_pack(&mut out, &mut seen_pack_ids, &mut assigned_emoji_uris, model);
            }
        }
        if !self.library_emoji_uris.is_empty() {
            let mut unassigned = Vec::new();
            let mut seen_u = HashSet::new();
            for uri in &self.library_emoji_uris {
                if !assigned_emoji_uris.contains(uri) && seen_u.insert(uri.as_str()) {
                    if let Some(em) = self.emoji_registry.get(uri) {
                        if unassigned.len() < MAX_EMOJIS_PER_PACK {
                            unassigned.push(custom_emoji_to_model(em, &self.media_cache));
                        }
                    }
                }
            }
            if !unassigned.is_empty() {
                let icon_url = unassigned.iter().find_map(|e| e.image_url.clone());
                let icon_local_path = icon_url
                    .as_deref()
                    .and_then(|u| self.media_cache.local_path_for(u));
                push_pack(
                    &mut out,
                    &mut seen_pack_ids,
                    &mut assigned_emoji_uris,
                    EmojiPackModel {
                        id: "library:own".to_string(),
                        owner_did: self.session.did().to_string(),
                        pack_rkey: None,
                        name: "My Bluemojis".to_string(),
                        description: "Your saved custom Bluemojis".to_string(),
                        kind: EmojiPackKindModel::Library,
                        is_followed: false,
                        icon_url,
                        icon_local_path,
                        emojis: unassigned,
                    },
                );
            }
        }

        // 4. Discovered packs (from pack links / tapped emojis).
        for pack_uri in &self.discovered_pack_uris {
            if let Some((pack, emojis)) = self.pack_cache.get(pack_uri) {
                let is_followed = self.followed_packs.contains_key(&pack.uri);
                if let Some(model) = make_pack_model(
                    pack,
                    EmojiPackKindModel::Discovered,
                    is_followed,
                    None,
                    Some(emojis.as_slice()),
                ) {
                    push_pack(&mut out, &mut seen_pack_ids, &mut assigned_emoji_uris, model);
                }
            }
        }
        // Any remaining cached packs not listed in discovered_pack_uris.
        let mut extra_cached: Vec<&(EmojiPack, Vec<CustomEmoji>)> = self.pack_cache.values().collect();
        extra_cached.sort_by(|a, b| a.0.name.cmp(&b.0.name).then_with(|| a.0.uri.cmp(&b.0.uri)));
        for (pack, emojis) in extra_cached {
            if seen_pack_ids.contains(&pack.uri) {
                continue;
            }
            let is_followed = self.followed_packs.contains_key(&pack.uri);
            if let Some(model) = make_pack_model(
                pack,
                EmojiPackKindModel::Discovered,
                is_followed,
                None,
                Some(emojis.as_slice()),
            ) {
                push_pack(&mut out, &mut seen_pack_ids, &mut assigned_emoji_uris, model);
            }
        }

        // Fallback "In #<channel>" pack only for unassigned emojis seen in this channel.
        let mut channel_unassigned = Vec::new();
        let mut seen_ch = HashSet::new();
        for msg in &self.messages {
            for facet in &msg.facets {
                for feat in &facet.features {
                    if let FacetFeature::CustomEmoji { uri, .. } = feat {
                        if !assigned_emoji_uris.contains(uri) && seen_ch.insert(uri.as_str()) {
                            if let Some(em) = self.emoji_registry.get(uri) {
                                if channel_unassigned.len() < MAX_EMOJIS_PER_PACK {
                                    channel_unassigned.push(custom_emoji_to_model(em, &self.media_cache));
                                }
                            }
                        }
                    }
                }
            }
            for rx in &msg.reactions {
                if let Some(uri) = &rx.custom_emoji_uri {
                    if !assigned_emoji_uris.contains(uri) && seen_ch.insert(uri.as_str()) {
                        if let Some(em) = self.emoji_registry.get(uri) {
                            if channel_unassigned.len() < MAX_EMOJIS_PER_PACK {
                                channel_unassigned.push(custom_emoji_to_model(em, &self.media_cache));
                            }
                        }
                    }
                }
            }
        }
        if !channel_unassigned.is_empty() {
            let ch_name = self
                .active_channel()
                .map(|c| c.name.clone())
                .unwrap_or_else(|| "channel".to_string());
            let icon_url = channel_unassigned.iter().find_map(|e| e.image_url.clone());
            let icon_local_path = icon_url
                .as_deref()
                .and_then(|u| self.media_cache.local_path_for(u));
            push_pack(
                &mut out,
                &mut seen_pack_ids,
                &mut assigned_emoji_uris,
                EmojiPackModel {
                    id: format!("channel:{}", self.active_channel_id),
                    owner_did: String::new(),
                    pack_rkey: None,
                    name: format!("In #{ch_name}"),
                    description: "Bluemojis used in this channel".to_string(),
                    kind: EmojiPackKindModel::Discovered,
                    is_followed: false,
                    icon_url,
                    icon_local_path,
                    emojis: channel_unassigned,
                },
            );
        }

        out
    }

    fn build_custom_emoji_models(&self) -> Vec<CustomEmojiModel> {
        let mut out = Vec::with_capacity(MAX_SNAPSHOT_CUSTOM_EMOJIS.min(self.emoji_registry.len()));
        let mut seen = HashSet::new();
        let mut push_uri = |uri: &str| {
            if out.len() >= MAX_SNAPSHOT_CUSTOM_EMOJIS || !seen.insert(uri.to_string()) {
                return;
            }
            if let Some(em) = self.emoji_registry.get(uri) {
                out.push(custom_emoji_to_model(em, &self.media_cache));
            }
        };

        for uri in &self.library_emoji_uris {
            push_uri(uri);
        }
        if let Some(space_uris) = self.space_emoji_uris.get(&self.active_space_id) {
            for uri in space_uris {
                push_uri(uri);
            }
        }
        for msg in &self.messages {
            for facet in &msg.facets {
                for feat in &facet.features {
                    if let FacetFeature::CustomEmoji { uri, .. } = feat {
                        push_uri(uri);
                    }
                }
            }
            for rx in &msg.reactions {
                if let Some(uri) = &rx.custom_emoji_uri {
                    push_uri(uri);
                }
            }
        }
        if out.len() < MAX_SNAPSHOT_CUSTOM_EMOJIS {
            let mut rest: Vec<&CustomEmoji> = self.emoji_registry.values().collect();
            rest.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.uri.cmp(&b.uri)));
            for em in rest {
                if out.len() >= MAX_SNAPSHOT_CUSTOM_EMOJIS {
                    break;
                }
                if seen.insert(em.uri.clone()) {
                    out.push(custom_emoji_to_model(em, &self.media_cache));
                }
            }
        }
        out
    }

    fn invalidate_emoji_cache(&mut self) {
        self.emoji_cache_rev = self.emoji_cache_rev.wrapping_add(1);
    }

    fn commit_snapshot(&mut self) {
        self.version += 1;
        self.snapshot = self.build_snapshot();
    }

    fn load_demo_workspace(&mut self, client: &MockColaClient) {
        let spaces = client.seed_spaces();
        let mut channels_by_space = HashMap::new();
        let mut threads_by_space = HashMap::new();
        let mut members_by_space = HashMap::new();
        for s in &spaces {
            channels_by_space.insert(s.id.clone(), client.seed_channels_for_space(&s.id));
            threads_by_space.insert(s.id.clone(), client.seed_threads_for_space(&s.id));
            members_by_space.insert(s.id.clone(), client.seed_members_for_space(&s.id));
        }
        let active_space_id = spaces[0].id.clone();
        let active_channel_id = channels_by_space[&active_space_id][0].id.clone();
        let messages = client.seed_messages_for_channel(&active_channel_id);

        let demo_emojis = client.seed_custom_emojis();
        let demo_packs = client.seed_emoji_packs();
        self.emoji_registry.clear();
        self.library_emoji_uris.clear();
        self.space_emoji_uris.clear();
        self.own_packs.clear();
        self.followed_pack_views.clear();
        self.space_packs.clear();
        self.discovered_pack_uris.clear();
        self.followed_packs.clear();
        self.pack_cache.clear();
        self.invalidate_emoji_cache();
        self.profile_cache.clear();
        self.typing_by_channel.clear();
        self.last_typing_sent = None;
        self.invite_cache.clear();
        self.invite_loading.clear();
        self.pack_loading.clear();
        self.invite_joining.clear();
        self.notifications.clear();
        self.notifications_cursor = None;
        self.unread_notifications = 0;
        self.is_loading_notifications = false;
        self.invite_status.clear();
        for em in &demo_emojis {
            self.library_emoji_uris.push(em.uri.clone());
            self.emoji_registry.insert(em.uri.clone(), em.clone());
        }
        for pack in demo_packs {
            if let Some(fk) = &pack.follow_rkey {
                self.followed_packs.insert(pack.uri.clone(), fk.clone());
            }
            let members: Vec<CustomEmoji> = pack
                .emoji_uris
                .iter()
                .filter_map(|u| self.emoji_registry.get(u).cloned())
                .collect();
            self.cache_pack(pack.uri.clone(), (pack.clone(), members));
            self.followed_pack_views.push(pack);
        }
        self.invalidate_emoji_cache();

        self.session = AuthSession::demo();
        self.auth_status = AuthStatus::Demo;
        self.auth_error = None;
        self.auth_method = AuthMethodLabel::Demo;
        self.pds_url = None;
        self.spaces = spaces;
        self.channels_by_space = channels_by_space;
        self.threads_by_space = threads_by_space;
        self.members_by_space = members_by_space;
        self.active_space_id = active_space_id;
        self.active_channel_id = active_channel_id;
        self.messages = messages;
        self.notifications = client.seed_notifications();
        self.notifications_cursor = None;
        self.unread_notifications = self
            .notifications
            .iter()
            .filter(|n| n.seen_at.is_none())
            .count() as u32;
        self.is_loading_notifications = false;
        self.next_cursor_by_channel.clear();
        self.unread_by_channel.clear();
        self.unread_divider_cursor_by_channel.clear();
        self.last_read_push.clear();
        self.outgoing_messages.clear();
        self.muted_spaces.clear();
        self.muted_channels.clear();
        self.unread_by_channel.insert(
            "chan-atproto".to_string(),
            UnreadStatus {
                channel_id: "chan-atproto".to_string(),
                has_unread: true,
                unread_mentions: 1,
                cursor: Some("tid-seed-0001".to_string()),
            },
        );
        self.members_cursor_by_space.clear();
        self.loading_more_members_spaces.clear();
        self.threads_cursor_by_space.clear();
        self.loading_more_threads_spaces.clear();
        self.scroll_to_message_id = None;
        self.reply_target = None;
        self.editing_target = None;
        self.pending_attachments.clear();
        self.my_reaction_rkeys.clear();
        self.is_saving_profile = false;
        self.profile_save_error = None;
        self.draft_revision += 1;
        self.active_sheet = None;
        self.is_loading_messages = false;
        self.feed_banner = None;
        self.connection_status = ConnectionStatus::Connected;
        self.scroll_to_bottom_seq += 1;
    }

    fn reset_signed_out(&mut self) {
        self.session = AuthSession::signed_out(&self.appview_url);
        self.auth_status = AuthStatus::SignedOut;
        self.auth_error = None;
        self.auth_method = AuthMethodLabel::OAuth;
        self.pds_url = None;
        self.pending_oauth = None;
        self.spaces.clear();
        self.channels_by_space.clear();
        self.threads_by_space.clear();
        self.threads_cursor_by_space.clear();
        self.loading_more_threads_spaces.clear();
        self.members_by_space.clear();
        self.members_cursor_by_space.clear();
        self.loading_more_members_spaces.clear();
        self.emoji_registry.clear();
        self.library_emoji_uris.clear();
        self.space_emoji_uris.clear();
        self.own_packs.clear();
        self.followed_pack_views.clear();
        self.space_packs.clear();
        self.discovered_pack_uris.clear();
        self.followed_packs.clear();
        self.pack_cache.clear();
        self.invalidate_emoji_cache();
        self.profile_cache.clear();
        self.typing_by_channel.clear();
        self.last_typing_sent = None;
        self.invite_cache.clear();
        self.invite_loading.clear();
        self.pack_loading.clear();
        self.invite_joining.clear();
        self.notifications.clear();
        self.notifications_cursor = None;
        self.unread_notifications = 0;
        self.is_loading_notifications = false;
        self.invite_status.clear();
        self.active_space_id.clear();
        self.active_channel_id.clear();
        self.messages.clear();
        self.messages_by_channel.clear();
        self.next_cursor_by_channel.clear();
        self.unread_by_channel.clear();
        self.unread_divider_cursor_by_channel.clear();
        self.last_read_push.clear();
        self.outgoing_messages.clear();
        self.muted_spaces.clear();
        self.muted_channels.clear();
        self.scroll_to_message_id = None;
        self.reply_target = None;
        self.editing_target = None;
        self.pending_attachments.clear();
        self.channel_drafts.clear();
        self.my_reaction_rkeys.clear();
        self.is_saving_profile = false;
        self.profile_save_error = None;
        self.draft_revision += 1;
        self.active_sheet = None;
        self.is_loading_messages = false;
        self.feed_banner = None;
        self.connection_status = ConnectionStatus::Offline;
    }

    fn apply_session_profile_fields(
        &mut self,
        display_name: String,
        description: String,
        pronouns: String,
        accent_color: Option<String>,
        banner_color: Option<String>,
        sync_bluesky: bool,
        avatar_url: Option<String>,
        clear_avatar: bool,
        online_state: String,
        status_text: String,
        status_emoji: String,
    ) {
        match &mut self.session.state {
            SessionState::DemoGuest {
                display_name: d,
                description: bio,
                pronouns: pr,
                accent_color: ac,
                banner_color: bc,
                sync_bluesky: sb,
                avatar_url: av,
                online_state: os,
                status_text: st,
                status_emoji: se,
                ..
            }
            | SessionState::Authenticated {
                display_name: d,
                description: bio,
                pronouns: pr,
                accent_color: ac,
                banner_color: bc,
                sync_bluesky: sb,
                avatar_url: av,
                online_state: os,
                status_text: st,
                status_emoji: se,
                ..
            } => {
                if !display_name.trim().is_empty() {
                    *d = display_name.trim().to_string();
                }
                *bio = description.trim().to_string();
                *pr = pronouns.trim().to_string();
                *ac = accent_color;
                *bc = banner_color;
                *sb = sync_bluesky;
                if avatar_url.is_some() {
                    *av = avatar_url;
                } else if clear_avatar {
                    *av = None;
                }
                if !online_state.is_empty() {
                    *os = online_state;
                }
                *st = status_text.trim().to_string();
                *se = status_emoji.trim().to_string();
            }
            SessionState::SignedOut => {}
        }

        let new_name = self.session.display_name().to_string();
        let new_avatar = self.session.avatar_url().map(str::to_string);
        for msg in &mut self.messages {
            if msg.is_mine {
                msg.author.display_name = new_name.clone();
                if new_avatar.is_some() || clear_avatar {
                    msg.author.avatar_url = new_avatar.clone();
                }
            }
        }
    }

    fn cache_channel_messages(&mut self, channel_id: String, messages: Vec<Message>) {
        self.messages_by_channel.insert(channel_id, messages);
        while self.messages_by_channel.len() > MAX_CACHED_CHANNELS {
            let evict_key = self
                .messages_by_channel
                .keys()
                .find(|k| k.as_str() != self.active_channel_id.as_str())
                .cloned();
            let Some(key) = evict_key else {
                break;
            };
            self.messages_by_channel.remove(&key);
        }
    }

    fn cache_pack(&mut self, key: String, value: (EmojiPack, Vec<CustomEmoji>)) {
        if !self.pack_cache.contains_key(&key) {
            while self.pack_cache.len() >= MAX_CACHED_PACKS {
                let Some(evict_key) = self.pack_cache.keys().next().cloned() else {
                    break;
                };
                self.pack_cache.remove(&evict_key);
            }
        }
        self.pack_cache.insert(key, value);
    }

    fn record_reaction_use(&mut self, emoji: &str) {
        if !emoji.is_empty() {
            *self.reaction_usage.entry(emoji.to_string()).or_insert(0) += 1;
        }
    }

    fn frequent_reactions(&self) -> Vec<String> {
        let mut entries: Vec<(&String, u32)> = self
            .reaction_usage
            .iter()
            .filter_map(|(emoji, &count)| (count > 0).then_some((emoji, count)))
            .collect();
        entries.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        entries.into_iter().take(12).map(|(e, _)| e.clone()).collect()
    }

    fn preferred_channel_for_space(&self, space_id: &str) -> Option<String> {
        if let Some(last_id) = self.last_channel_by_space.get(space_id) {
            let in_channels = self
                .channels_by_space
                .get(space_id)
                .is_some_and(|chs| chs.iter().any(|c| &c.id == last_id));
            let in_threads = self
                .threads_by_space
                .get(space_id)
                .is_some_and(|ths| ths.iter().any(|t| &t.id == last_id));
            if in_channels || in_threads {
                return Some(last_id.clone());
            }
        }
        self.channels_by_space.get(space_id).and_then(|chs| {
            chs.iter()
                .find(|c| c.kind == ChannelKind::Text)
                .or_else(|| chs.first())
                .map(|c| c.id.clone())
        })
    }

    fn to_workspace_cache(&self) -> WorkspaceCache {
        const MAX_PERSISTED_EMOJIS: usize = 512;
        let mut muted_space_ids: Vec<String> = self.muted_spaces.iter().cloned().collect();
        muted_space_ids.sort();
        let mut muted_channel_ids: Vec<String> = self.muted_channels.iter().cloned().collect();
        muted_channel_ids.sort();
        let last_channel_by_space: BTreeMap<String, String> = self
            .last_channel_by_space
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let mut cached_emojis =
            Vec::with_capacity(self.emoji_registry.len().min(MAX_PERSISTED_EMOJIS));
        let mut seen_emojis = HashSet::new();
        for uri in &self.library_emoji_uris {
            if cached_emojis.len() >= MAX_PERSISTED_EMOJIS {
                break;
            }
            if let Some(em) = self.emoji_registry.get(uri) {
                if seen_emojis.insert(em.uri.as_str()) {
                    cached_emojis.push(em.clone());
                }
            }
        }
        if cached_emojis.len() < MAX_PERSISTED_EMOJIS {
            let mut rest: Vec<&CustomEmoji> = self
                .emoji_registry
                .values()
                .filter(|em| !seen_emojis.contains(em.uri.as_str()))
                .collect();
            rest.sort_by(|a, b| a.uri.cmp(&b.uri));
            for em in rest {
                if cached_emojis.len() >= MAX_PERSISTED_EMOJIS {
                    break;
                }
                cached_emojis.push(em.clone());
            }
        }
        WorkspaceCache {
            spaces: self.spaces.clone(),
            channels_by_space: self
                .channels_by_space
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            last_active_space_id: if self.active_space_id.is_empty() {
                None
            } else {
                Some(self.active_space_id.clone())
            },
            last_active_channel_id: if self.active_channel_id.is_empty() {
                None
            } else {
                Some(self.active_channel_id.clone())
            },
            muted_space_ids,
            muted_channel_ids,
            reaction_usage: self.reaction_usage.clone(),
            last_channel_by_space,
            animate_gifs: self.animate_gifs,
            cached_emojis,
        }
    }

}

#[derive(Default)]
struct LiveSyncOutcome {
    changed: bool,
    needs_media: bool,
    missing_emoji_msgs: Vec<Message>,
    follow_up_jobs: Vec<BgJob>,
    typing_prune_channel: Option<String>,
    update_subscribed_communities: Option<Vec<String>>,
    switch_live_channel: Option<String>,
    workspace_cache_to_save: Option<WorkspaceCache>,
}

#[cfg(not(test))]
enum PersistCmd {
    Messages(String, Vec<Message>),
    Draft(String, String),
    FlushDrafts,
    WorkspaceCache(WorkspaceCache),
}

#[cfg(not(test))]
fn spawn_persist_worker(
    local_store: Arc<dyn LocalStore>,
) -> std::sync::mpsc::Sender<PersistCmd> {
    let (tx, rx) = std::sync::mpsc::channel::<PersistCmd>();
    let _ = std::thread::Builder::new()
        .name("cola-persist".into())
        .spawn(move || {
            let mut pending_msgs: HashMap<String, Vec<Message>> = HashMap::new();
            let mut pending_drafts: HashMap<String, String> = HashMap::new();
            let mut pending_workspace: Option<WorkspaceCache> = None;
            let mut draft_deadline: Option<std::time::Instant> = None;
            let flush_non_drafts = |msgs: &mut HashMap<String, Vec<Message>>,
                                    ws: &mut Option<WorkspaceCache>| {
                for (ch, list) in msgs.drain() {
                    let _ = local_store.save_messages(&ch, &list);
                }
                if let Some(cache) = ws.take() {
                    let _ = local_store.save_workspace_cache(&cache);
                }
            };
            let flush_drafts = |drafts: &mut HashMap<String, String>| {
                for (ch, text) in drafts.drain() {
                    let _ = local_store.save_draft(&ch, &text);
                }
            };

            loop {
                let first = if let Some(deadline) = draft_deadline {
                    let wait = deadline.saturating_duration_since(std::time::Instant::now());
                    match rx.recv_timeout(wait) {
                        Ok(cmd) => Some(cmd),
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                            flush_drafts(&mut pending_drafts);
                            draft_deadline = None;
                            None
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                } else {
                    match rx.recv() {
                        Ok(cmd) => Some(cmd),
                        Err(_) => break,
                    }
                };
                if let Some(cmd) = first {
                    let mut force_draft_flush = false;
                    let mut apply = |c: PersistCmd| match c {
                        PersistCmd::Messages(ch, list) => {
                            pending_msgs.insert(ch, list);
                        }
                        PersistCmd::Draft(ch, text) => {
                            pending_drafts.insert(ch, text);
                            draft_deadline =
                                Some(std::time::Instant::now() + Duration::from_millis(350));
                        }
                        PersistCmd::FlushDrafts => {
                            force_draft_flush = true;
                        }
                        PersistCmd::WorkspaceCache(cache) => {
                            pending_workspace = Some(cache);
                        }
                    };
                    apply(cmd);
                    while let Ok(next) = rx.try_recv() {
                        apply(next);
                    }
                    flush_non_drafts(&mut pending_msgs, &mut pending_workspace);
                    if force_draft_flush {
                        flush_drafts(&mut pending_drafts);
                        draft_deadline = None;
                    }
                }
            }
            flush_non_drafts(&mut pending_msgs, &mut pending_workspace);
            flush_drafts(&mut pending_drafts);
        });
    tx
}

/// Thread-safe reactive store shared by the embedded GPUI view and the FFI host bridge.
pub struct ColaStore {
    inner: Mutex<InnerState>,
    demo_client: MockColaClient,
    local_store: Arc<dyn LocalStore>,
    media_cache: Arc<MediaCache>,
    #[cfg(not(test))]
    persist_tx: std::sync::mpsc::Sender<PersistCmd>,
    live_client: Mutex<Option<Arc<ColibriClient>>>,
    live_sync: Mutex<Option<LiveSyncHandle>>,
    live_sync_gen: AtomicU64,
    live_sync_url: Mutex<String>,
    live_sync_aud: Mutex<String>,
    live_sync_connected_once: AtomicBool,
    media_flush_pending: AtomicBool,
    host_notifier: Mutex<Option<HostNotifier>>,
    gpui_wake_tx: async_channel::Sender<()>,
    gpui_wake_rx: async_channel::Receiver<()>,
}

impl ColaStore {
    /// Create a demo store seeded with 2 Discord-like Spaces and 36 messages.
    pub fn new_demo() -> Arc<Self> {
        let store = Self::create_base(Arc::new(InMemoryStore::new()));
        {
            let mut state = store.inner.lock();
            state.load_demo_workspace(&store.demo_client);
            state.commit_snapshot();
        }
        store
    }

    /// Create an app store backed by persistent storage (starts SignedOut unless a session
    /// was saved on disk, in which case it restores and hydrates asynchronously).
    pub fn new_with_store(local_store: Arc<dyn LocalStore>) -> Arc<Self> {
        let restored = local_store.load_session().ok().flatten();
        let store = Self::create_base(local_store);

        if let Some(session) = restored {
            if let Ok(client) = ColibriClient::new(session.clone()) {
                let local_store_cb = Arc::clone(&store.local_store);
                client.set_session_refreshed_callback(Arc::new(
                    move |refreshed: &PersistedSession| {
                        let _ = local_store_cb.save_session(refreshed);
                    },
                ));
                let client = Arc::new(client);
                *store.live_client.lock() = Some(Arc::clone(&client));
                let cached_workspace = store.local_store.load_workspace_cache().unwrap_or_default();
                let mut cached_active_ch = String::new();
                {
                    let mut state = store.inner.lock();
                    state.session = AuthSession::from_persisted(&session);
                    state.auth_method = if session.is_oauth() {
                        AuthMethodLabel::OAuth
                    } else {
                        AuthMethodLabel::AppPassword
                    };
                    state.pds_url = Some(session.pds_url.clone());
                    state.appview_url = session.appview_url.clone();
                    state.connection_status = ConnectionStatus::Syncing;
                    state.muted_spaces = cached_workspace.muted_space_ids.into_iter().collect();
                    state.muted_channels = cached_workspace.muted_channel_ids.into_iter().collect();
                    state.reaction_usage = cached_workspace.reaction_usage;
                    state.last_channel_by_space = cached_workspace
                        .last_channel_by_space
                        .into_iter()
                        .collect();
                    state.animate_gifs = cached_workspace.animate_gifs;
                    for em in cached_workspace.cached_emojis {
                        state.emoji_registry.insert(em.uri.clone(), em);
                    }
                    state.invalidate_emoji_cache();

                    if !cached_workspace.spaces.is_empty() {
                        state.auth_status = AuthStatus::SignedIn;
                        state.spaces = cached_workspace.spaces;
                        state.channels_by_space = cached_workspace
                            .channels_by_space
                            .into_iter()
                            .collect();
                        let sp_id = cached_workspace
                            .last_active_space_id
                            .filter(|id| state.spaces.iter().any(|s| &s.id == id))
                            .unwrap_or_else(|| state.spaces[0].id.clone());
                        if let Some(chs) = state.channels_by_space.get(&sp_id) {
                            let ch_id = cached_workspace
                                .last_active_channel_id
                                .filter(|id| chs.iter().any(|c| &c.id == id))
                                .or_else(|| {
                                    chs.iter()
                                        .find(|c| c.kind == ChannelKind::Text)
                                        .or_else(|| chs.first())
                                        .map(|c| c.id.clone())
                                })
                                .unwrap_or_default();
                            cached_active_ch = ch_id;
                        }
                        state.active_space_id = sp_id;
                        state.active_channel_id = cached_active_ch.clone();
                    } else {
                        state.auth_status = AuthStatus::SigningIn {
                            stage: "Restoring ATProto session…".to_string(),
                        };
                    }
                    state.commit_snapshot();
                }
                if !cached_active_ch.is_empty() {
                    let cached_msgs = store
                        .local_store
                        .load_messages(&cached_active_ch)
                        .unwrap_or_default();
                    let mut state = store.inner.lock();
                    if !cached_msgs.is_empty() {
                        state.cache_channel_messages(cached_active_ch.clone(), cached_msgs.clone());
                        state.messages = cached_msgs;
                        state.is_loading_messages = false;
                        state.scroll_to_bottom_seq += 1;
                    } else {
                        state.is_loading_messages = true;
                    }
                    state.commit_snapshot();
                }
                store.queue_media_for_snapshot();
                Self::spawn_hydrate_workspace(Arc::clone(&store), client);
            }
        }

        store
    }

    fn create_base(local_store: Arc<dyn LocalStore>) -> Arc<Self> {
        let (gpui_wake_tx, gpui_wake_rx) = async_channel::bounded(1);
        let media_cache = Arc::new(MediaCache::new());
        let mut inner = InnerState {
            session: AuthSession::signed_out(DEFAULT_APPVIEW_URL),
            auth_status: AuthStatus::SignedOut,
            auth_error: None,
            auth_method: AuthMethodLabel::OAuth,
            appview_url: DEFAULT_APPVIEW_URL.to_string(),
            pds_url: None,
            pending_oauth: None,
            spaces: Vec::new(),
            channels_by_space: HashMap::new(),
            threads_by_space: HashMap::new(),
            threads_cursor_by_space: HashMap::new(),
            loading_more_threads_spaces: HashSet::new(),
            members_by_space: HashMap::new(),
            members_cursor_by_space: HashMap::new(),
            loading_more_members_spaces: HashSet::new(),
            emoji_registry: HashMap::new(),
            library_emoji_uris: Vec::new(),
            space_emoji_uris: HashMap::new(),
            own_packs: Vec::new(),
            followed_pack_views: Vec::new(),
            space_packs: HashMap::new(),
            discovered_pack_uris: Vec::new(),
            followed_packs: HashMap::new(),
            pack_cache: HashMap::new(),
            emoji_cache_rev: 0,
            cached_custom_emojis: None,
            cached_emoji_packs: None,
            profile_cache: HashMap::new(),
            profile_hydrate_in_flight: HashSet::new(),
            typing_by_channel: HashMap::new(),
            last_typing_sent: None,
            invite_cache: HashMap::new(),
            invite_loading: HashSet::new(),
            pack_loading: HashSet::new(),
            invite_joining: HashSet::new(),
            invite_status: HashMap::new(),
            active_space_id: String::new(),
            active_channel_id: String::new(),
            messages: Vec::new(),
            messages_by_channel: HashMap::new(),
            next_cursor_by_channel: HashMap::new(),
            unread_by_channel: HashMap::new(),
            unread_divider_cursor_by_channel: HashMap::new(),
            last_read_push: HashMap::new(),
            outgoing_messages: HashMap::new(),
            muted_spaces: HashSet::new(),
            muted_channels: HashSet::new(),
            categories_by_space: HashMap::new(),
            invitations_by_space: HashMap::new(),
            roles_by_space: HashMap::new(),
            bans_by_space: HashMap::new(),
            mod_log_by_space: HashMap::new(),
            applications_by_space: HashMap::new(),
            admin_loading: false,
            admin_busy: false,
            admin_error: None,
            layout_generation: 0,
            notifications: Vec::new(),
            notifications_cursor: None,
            unread_notifications: 0,
            is_loading_notifications: false,
            reaction_usage: BTreeMap::new(),
            last_channel_by_space: HashMap::new(),
            reply_target: None,
            editing_target: None,
            pending_attachments: Vec::new(),
            channel_drafts: HashMap::new(),
            draft_revision: 0,
            my_reaction_rkeys: HashMap::new(),
            is_saving_profile: false,
            profile_save_error: None,
            active_sheet: None,
            menu_targets: HashMap::new(),
            is_dark: true,
            animate_gifs: true,
            dynamic_palette: None,
            is_loading_messages: false,
            feed_banner: None,
            connection_status: ConnectionStatus::Offline,
            insets: CanvasInsets::default(),
            near_bottom: true,
            version: 1,
            scroll_to_bottom_seq: 1,
            scroll_to_message_seq: 0,
            scroll_to_message_id: None,
            sheet_seq: 0,
            menu_seq: 0,
            pending_actions: Vec::new(),
            snapshot: Arc::new(ViewSnapshot {
                version: 0,
                scroll_to_bottom_seq: 0,
                scroll_to_message_seq: 0,
                scroll_to_message_id: None,
                auth: AuthSnapshot::default(),
                spaces: Vec::new(),
                channels: Vec::new(),
                threads: Vec::new(),
                active_thread: None,
                active_parent_channel_id: None,
                active_parent_channel_name: None,
                members: Vec::new(),
                custom_emojis: Vec::new(),
                emoji_packs: Vec::new(),
                active_space_id: String::new(),
                active_channel_id: String::new(),
                space_name: String::new(),
                channel_name: String::new(),
                channel_topic: String::new(),
                unread_count: 0,
                is_dark: true,
                palette: None,
                is_loading_messages: false,
                has_older_messages: false,
                has_more_members: false,
                is_loading_more_members: false,
                has_more_threads: false,
                is_loading_more_threads: false,
                typing_users: Vec::new(),
                frequent_reactions: Vec::new(),
                animate_gifs: true,
                notifications: Vec::new(),
                unread_notifications: 0,
                has_more_notifications: false,
                is_loading_notifications: false,
                feed_banner: None,
                connection_status: ConnectionStatus::Offline,
                composer: ComposerSnapshot {
                    placeholder: String::new(),
                    enabled: false,
                    reply_to: None,
                    editing: None,
                    draft_text: String::new(),
                    draft_revision: 0,
                    pending_attachments: Vec::new(),
                    max_chars: MAX_COMPOSER_CHARS,
                },
                active_sheet: None,
                canvas_insets: CanvasInsets::default(),
                items: Vec::new(),
            }),
            stream_parser: StreamEventParser::new(),
            media_cache: Arc::clone(&media_cache),
        };
        inner.recompute_insets();
        inner.snapshot = inner.build_snapshot();

        #[cfg(not(test))]
        let persist_tx = spawn_persist_worker(Arc::clone(&local_store));
        Arc::new(Self {
            inner: Mutex::new(inner),
            demo_client: MockColaClient::new(),
            local_store,
            media_cache,
            #[cfg(not(test))]
            persist_tx,
            live_client: Mutex::new(None),
            live_sync: Mutex::new(None),
            live_sync_gen: AtomicU64::new(0),
            live_sync_url: Mutex::new(String::new()),
            live_sync_aud: Mutex::new(String::new()),
            live_sync_connected_once: AtomicBool::new(false),
            media_flush_pending: AtomicBool::new(false),
            host_notifier: Mutex::new(None),
            gpui_wake_tx,
            gpui_wake_rx,
        })
    }

    pub fn set_media_cache_dir(&self, dir: PathBuf) {
        self.media_cache.set_cache_dir(dir);
    }

    pub fn cached_media(&self, url: &str) -> Option<CachedMedia> {
        self.media_cache.get(url)
    }

    fn schedule_media_snapshot_flush(self: &Arc<Self>) {
        if self
            .media_flush_pending
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let store = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("colibri-media-flush".into())
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(80));
                store.media_flush_pending.store(false, Ordering::Release);
                {
                    let mut state = store.inner.lock();
                    state.refresh_open_sheet_media_paths();
                    state.commit_snapshot();
                }
                store.wake_both();
            });
        if spawned.is_err() {
            self.media_flush_pending.store(false, Ordering::Release);
            {
                let mut state = self.inner.lock();
                state.refresh_open_sheet_media_paths();
                state.commit_snapshot();
            }
            self.wake_both();
        }
    }

    fn media_loaded_callback(self: &Arc<Self>) -> Arc<dyn Fn() + Send + Sync> {
        let store = Arc::clone(self);
        Arc::new(move || {
            store.schedule_media_snapshot_flush();
        })
    }

    /// Return cached media immediately if available, or enqueue a background fetch that
    /// refreshes the snapshot and wakes GPUI + native hosts when ready.
    pub fn request_media(self: &Arc<Self>, url: &str) -> Option<CachedMedia> {
        if let Some(hit) = self.media_cache.get(url) {
            return Some(hit);
        }
        self.media_cache
            .fetch_if_needed(url.to_string(), self.media_loaded_callback());
        None
    }

    fn collect_snapshot_media_urls(&self) -> Vec<String> {
        let state = self.inner.lock();
        let mut urls = Vec::new();
        let mut seen = HashSet::new();
        let mut push_unique = |opt: Option<&str>| {
            if let Some(u) = opt {
                if (u.starts_with("https://") || u.starts_with("http://"))
                    && seen.insert(u.to_string())
                {
                    urls.push(u.to_string());
                }
            }
        };

        for m in state.messages.iter().rev() {
            push_unique(m.author.avatar_url.as_deref());
            if let Some(r) = &m.reply_to {
                push_unique(r.author_avatar_url.as_deref());
            }
            let atts: Vec<&Attachment> = if !m.attachments.is_empty() {
                m.attachments.iter().collect()
            } else {
                m.attachment.iter().collect()
            };
            for att in atts {
                if att.kind == AttachmentKind::Image {
                    push_unique(att.preview_url.as_deref().or(att.url.as_deref()));
                } else if att.kind == AttachmentKind::Video {
                    push_unique(att.preview_url.as_deref());
                } else if att.kind == AttachmentKind::Link {
                    push_unique(att.preview_url.as_deref());
                    push_unique(att.author_avatar_url.as_deref());
                }
            }
            for facet in &m.facets {
                for feat in &facet.features {
                    if let FacetFeature::CustomEmoji { uri, image_url, .. } = feat {
                        let resolved = state
                            .emoji_registry
                            .get(uri)
                            .and_then(|e| e.image_url.as_deref())
                            .or(image_url.as_deref());
                        push_unique(resolved);
                    }
                }
            }
            for rx in &m.reactions {
                if let Some(uri) = &rx.custom_emoji_uri {
                    push_unique(
                        state
                            .emoji_registry
                            .get(uri)
                            .and_then(|e| e.image_url.as_deref()),
                    );
                }
            }
        }
        push_unique(state.session.avatar_url());
        for s in &state.spaces {
            push_unique(s.icon_url.as_deref());
            push_unique(s.banner_url.as_deref());
        }
        for em in state.snapshot.custom_emojis.iter().take(48) {
            push_unique(em.image_url.as_deref());
        }
        for pack in &state.snapshot.emoji_packs {
            push_unique(pack.icon_url.as_deref());
            for em in pack.emojis.iter().take(24) {
                push_unique(em.image_url.as_deref());
            }
        }
        if let Some(active) = &state.active_sheet {
            if let SheetPayload::EmojiPack {
                emojis,
                focused_emoji,
                ..
            } = &active.payload
            {
                if let Some(fe) = focused_emoji {
                    push_unique(fe.image_url.as_deref());
                }
                for em in emojis.iter().take(48) {
                    push_unique(em.image_url.as_deref());
                }
            }
        }
        for member in state.active_members().iter().take(24) {
            push_unique(member.avatar_url.as_deref());
        }
        for n in state.notifications.iter().take(30) {
            push_unique(n.author_avatar_url.as_deref());
            for facet in &n.facets {
                for feat in &facet.features {
                    if let FacetFeature::CustomEmoji { uri, image_url, .. } = feat {
                        let resolved = state
                            .emoji_registry
                            .get(uri)
                            .and_then(|e| e.image_url.as_deref())
                            .or(image_url.as_deref());
                        push_unique(resolved);
                    }
                }
            }
        }
        urls
    }

    pub fn queue_media_for_snapshot(self: &Arc<Self>) {
        let urls = self.collect_snapshot_media_urls();
        if urls.is_empty() {
            return;
        }
        let on_loaded = self.media_loaded_callback();
        for url in urls {
            self.media_cache
                .fetch_if_needed(url, Arc::clone(&on_loaded));
        }
    }

    pub fn prefetch_snapshot_media(self: &Arc<Self>, timeout: Duration) {
        let urls = self.collect_snapshot_media_urls();
        if !urls.is_empty() {
            self.media_cache.prefetch_urls_blocking(&urls, timeout);
            {
                let mut state = self.inner.lock();
                state.refresh_open_sheet_media_paths();
                state.commit_snapshot();
            }
            self.wake_both();
        }
    }

    pub fn snapshot(&self) -> Arc<ViewSnapshot> {
        self.inner.lock().snapshot.clone()
    }

    pub fn invitation_preview(&self, code: &str) -> Option<InvitationPreview> {
        let state = self.inner.lock();
        let inv = state.invite_cache.get(code)?;
        let is_member = inv.is_member || state.spaces.iter().any(|s| s.id == inv.community_did);
        Some(InvitationPreview {
            community_did: inv.community_did.clone(),
            community_name: inv.community_name.clone(),
            community_description: inv.community_description.clone(),
            community_icon_url: inv.community_icon_url.clone(),
            member_count: inv.member_count,
            is_member,
            active: inv.active,
            is_joining: state.invite_joining.contains(code),
            status_label: state.invite_status.get(code).cloned(),
        })
    }

    pub fn emoji_pack_preview(&self, owner_did: &str, pack_rkey: &str) -> Option<EmojiPackPreview> {
        let state = self.inner.lock();
        let pack_uri = format!("at://{owner_did}/blue.moji.packs.pack/{pack_rkey}");
        let suffix = format!("/{pack_rkey}");

        let from_cache = state.pack_cache.get(&pack_uri).or_else(|| {
            state
                .pack_cache
                .values()
                .find(|(p, _)| p.owner_did == owner_did && p.uri.ends_with(&suffix))
        });

        if let Some((pack, emojis)) = from_cache {
            let total_emojis = emojis.len().max(pack.emoji_uris.len());
            let mut preview_urls = Vec::with_capacity(16);
            for em in emojis {
                if preview_urls.len() >= 16 {
                    break;
                }
                if let Some(u) = em
                    .image_url
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    preview_urls.push(u.to_string());
                }
            }
            if preview_urls.is_empty() {
                for uri in &pack.emoji_uris {
                    if preview_urls.len() >= 16 {
                        break;
                    }
                    if let Some(u) = state
                        .emoji_registry
                        .get(uri)
                        .and_then(|e| e.image_url.as_deref())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        preview_urls.push(u.to_string());
                    }
                }
            }
            let is_followed = state.followed_packs.contains_key(&pack.uri)
                || state.followed_packs.contains_key(&pack_uri);
            return Some(EmojiPackPreview {
                name: pack.name.clone(),
                total_emojis,
                is_followed,
                preview_urls,
            });
        }

        let fallback_pack = state
            .followed_pack_views
            .iter()
            .chain(state.own_packs.iter())
            .chain(state.space_packs.values().flatten())
            .find(|p| p.uri == pack_uri || (p.owner_did == owner_did && p.uri.ends_with(&suffix)))?;

        let mut preview_urls = Vec::with_capacity(16);
        for uri in &fallback_pack.emoji_uris {
            if preview_urls.len() >= 16 {
                break;
            }
            if let Some(u) = state
                .emoji_registry
                .get(uri)
                .and_then(|e| e.image_url.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                preview_urls.push(u.to_string());
            }
        }
        if preview_urls.is_empty() {
            return None;
        }
        let is_followed = state.followed_packs.contains_key(&fallback_pack.uri)
            || state.followed_packs.contains_key(&pack_uri);
        Some(EmojiPackPreview {
            name: fallback_pack.name.clone(),
            total_emojis: fallback_pack.emoji_uris.len(),
            is_followed,
            preview_urls,
        })
    }

    pub fn resolve_internal_link_channel_name(
        &self,
        link: &ColibriInternalLink,
    ) -> Option<String> {
        let state = self.inner.lock();
        match link {
            ColibriInternalLink::Navigate {
                community, channel, ..
            } => {
                if let Some(comm_key) = community.as_deref() {
                    let space = state.spaces.iter().find(|s| {
                        s.id == comm_key
                            || s.handle.eq_ignore_ascii_case(comm_key)
                            || s.name.eq_ignore_ascii_case(comm_key)
                    })?;
                    if let Some(ch_key) = channel.as_deref() {
                        state
                            .channels_by_space
                            .get(&space.id)?
                            .iter()
                            .find(|c| channel_matches_key(c, ch_key))
                            .map(|c| c.name.trim_start_matches('#').to_string())
                    } else {
                        Some(space.name.clone())
                    }
                } else if let Some(ch_key) = channel.as_deref() {
                    state
                        .channels_by_space
                        .get(&state.active_space_id)
                        .and_then(|list| list.iter().find(|c| channel_matches_key(c, ch_key)))
                        .or_else(|| {
                            state
                                .channels_by_space
                                .values()
                                .flat_map(|list| list.iter())
                                .find(|c| channel_matches_key(c, ch_key))
                        })
                        .map(|c| c.name.trim_start_matches('#').to_string())
                } else {
                    None
                }
            }
            ColibriInternalLink::MessageUri { uri, rkey } => {
                let channel_name_for_id = |cid: &str| {
                    state
                        .channels_by_space
                        .values()
                        .flat_map(|list| list.iter())
                        .find(|c| c.id == cid)
                        .map(|c| c.name.trim_start_matches('#').to_string())
                };
                if state.messages.iter().any(|m| !uri.is_empty() && m.uri == *uri) {
                    return channel_name_for_id(&state.active_channel_id);
                }
                if let Some(ch_id) = state.messages_by_channel.iter().find_map(|(cid, msgs)| {
                    msgs.iter()
                        .any(|m| !uri.is_empty() && m.uri == *uri)
                        .then_some(cid)
                }) {
                    return channel_name_for_id(ch_id);
                }
                if state.messages.iter().any(|m| m.id == *rkey) {
                    return channel_name_for_id(&state.active_channel_id);
                }
                let ch_id = state.messages_by_channel.iter().find_map(|(cid, msgs)| {
                    msgs.iter().any(|m| m.id == *rkey).then_some(cid)
                })?;
                channel_name_for_id(ch_id)
            }
            ColibriInternalLink::EmojiPack { .. } | ColibriInternalLink::Invite { .. } => None,
        }
    }

    pub fn subscribe_gpui(&self) -> async_channel::Receiver<()> {
        self.gpui_wake_rx.clone()
    }

    pub fn set_host_notifier(&self, notifier: HostNotifier) {
        *self.host_notifier.lock() = Some(notifier);
    }

    pub fn clear_host_notifier(&self) {
        *self.host_notifier.lock() = None;
    }

    fn save_workspace_cache_async(&self, cache: WorkspaceCache) {
        #[cfg(test)]
        {
            let _ = self.local_store.save_workspace_cache(&cache);
        }
        #[cfg(not(test))]
        {
            let _ = self.persist_tx.send(PersistCmd::WorkspaceCache(cache));
        }
    }

    fn save_messages_async(&self, channel_id: String, messages: Vec<Message>) {
        #[cfg(test)]
        {
            let _ = self.local_store.save_messages(&channel_id, &messages);
        }
        #[cfg(not(test))]
        {
            let _ = self.persist_tx.send(PersistCmd::Messages(channel_id, messages));
        }
    }

    fn schedule_save_draft(&self, channel_id: String, text: String) {
        #[cfg(test)]
        {
            let _ = self.local_store.save_draft(&channel_id, &text);
        }
        #[cfg(not(test))]
        {
            let _ = self.persist_tx.send(PersistCmd::Draft(channel_id, text));
        }
    }

    fn flush_pending_draft(&self) {
        #[cfg(not(test))]
        {
            let _ = self.persist_tx.send(PersistCmd::FlushDrafts);
        }
    }

    /// Called by Android/iOS lifecycle hooks when the app returns to the foreground.
    pub fn on_app_resumed(self: &Arc<Self>) {
        let (signed_in, is_offline, active_space, active_channel) = {
            let state = self.inner.lock();
            (
                state.auth_status == AuthStatus::SignedIn,
                state.connection_status == ConnectionStatus::Offline,
                state.active_space().cloned(),
                state.active_channel_id.clone(),
            )
        };
        if !signed_in {
            return;
        }
        if let Some(handle) = self.live_sync.lock().as_ref() {
            handle.wake_and_ping();
        } else if let (Some(client), Some(space)) =
            (self.live_client.lock().clone(), active_space.clone())
        {
            let store = Arc::clone(self);
            let ch = active_channel.clone();
            std::thread::spawn(move || {
                Self::restart_live_sync(store, client, space, ch);
            });
        }
        if is_offline {
            if let Some(space) = active_space {
                Self::run_bg_job(
                    self,
                    BgJob::RefreshAfterReconnect {
                        space,
                        channel_id: active_channel,
                    },
                );
            }
        }
    }

    /// Called by Android/iOS lifecycle hooks when the app moves to the background.
    pub fn on_app_paused(&self) {
        self.flush_pending_draft();
    }

    pub fn drain_bridge_update(&self, last_seen_version: u64) -> BridgeUpdate {
        let mut state = self.inner.lock();
        let actions = std::mem::take(&mut state.pending_actions);
        let snapshot = if state.snapshot.version > last_seen_version {
            Some((*state.snapshot).clone())
        } else {
            None
        };
        BridgeUpdate { snapshot, actions }
    }

    fn finish_sign_in(self: &Arc<Self>, session: PersistedSession) {
        let client = match ColibriClient::new(session.clone()) {
            Ok(c) => {
                let local_store_cb = Arc::clone(&self.local_store);
                c.set_session_refreshed_callback(Arc::new(
                    move |refreshed: &PersistedSession| {
                        let _ = local_store_cb.save_session(refreshed);
                    },
                ));
                Arc::new(c)
            }
            Err(err) => {
                {
                    let mut state = self.inner.lock();
                    state.auth_status = AuthStatus::SignedOut;
                    state.auth_error = Some(err.to_string());
                    state.commit_snapshot();
                }
                self.wake_both();
                return;
            }
        };

        let _ = self.local_store.save_session(&session);
        *self.live_client.lock() = Some(Arc::clone(&client));
        {
            let mut state = self.inner.lock();
            state.session = AuthSession::from_persisted(&session);
            state.auth_status = AuthStatus::SigningIn {
                stage: "Loading Spaces & channels…".to_string(),
            };
            state.auth_method = if session.is_oauth() {
                AuthMethodLabel::OAuth
            } else {
                AuthMethodLabel::AppPassword
            };
            state.pds_url = Some(session.pds_url.clone());
            state.appview_url = session.appview_url.clone();
            state.pending_actions.push(UiAction::TriggerHaptic {
                kind: HapticKind::Success,
            });
            state.commit_snapshot();
        }
        self.wake_both();

        Self::spawn_hydrate_workspace(Arc::clone(self), client);
    }

    fn spawn_hydrate_workspace(store: Arc<Self>, client: Arc<ColibriClient>) {
        std::thread::spawn(move || {
            let _ = client.get_profile();
            let _ = client.get_polyfill_status();
            let updated_session = client.current_session();
            let _ = store.local_store.save_session(&updated_session);

            if let Ok(lib) = client.get_emoji_library() {
                let mut state = store.inner.lock();
                state.own_packs = lib.own.packs;
                state.followed_pack_views = lib.followed_packs.clone();
                for pack in &lib.followed_packs {
                    if let Some(fk) = &pack.follow_rkey {
                        state.followed_packs.insert(pack.uri.clone(), fk.clone());
                    }
                }
                for em in lib.own.emojis.into_iter().chain(lib.followed_emojis) {
                    if !state.library_emoji_uris.contains(&em.uri) {
                        state.library_emoji_uris.push(em.uri.clone());
                    }
                    state.emoji_registry.insert(em.uri.clone(), em);
                }
                state.invalidate_emoji_cache();
            }

            let fetched_prefs = client.get_preferences().ok();
            match client.list_communities() {
                Ok(spaces) => {
                    let initial_unreads = client.list_unread_status(None, "").unwrap_or_default();
                    let (preferred_space, preferred_channel) = {
                        let state = store.inner.lock();
                        (
                            state.active_space_id.clone(),
                            state.active_channel_id.clone(),
                        )
                    };
                    let mut channels_by_space = HashMap::new();
                    let mut threads_by_space = HashMap::new();
                    let mut threads_cursor_by_space = HashMap::new();
                    let mut members_by_space = HashMap::new();
                    let mut members_cursor_by_space = HashMap::new();
                    let first_space = spaces
                        .iter()
                        .find(|s| s.id == preferred_space)
                        .or_else(|| spaces.first())
                        .cloned();
                    let mut first_channel_id = String::new();
                    let mut initial_messages = Vec::new();
                    let mut initial_cursor: Option<String> = None;
                    let mut space_emoji_uris = Vec::new();
                    let mut fetched_space_packs = Vec::new();
                    let mut banner = None;

                    if let Some(sp) = &first_space {
                        if let Ok(page) =
                            client.list_members_page(&sp.id, &sp.managing_app, 100, None)
                        {
                            members_by_space.insert(sp.id.clone(), page.members);
                            members_cursor_by_space.insert(sp.id.clone(), page.cursor);
                        }
                        if let Ok(catalog) = client.get_emoji_catalog(&sp.id) {
                            let mut state = store.inner.lock();
                            for em in catalog.emojis {
                                space_emoji_uris.push(em.uri.clone());
                                state.emoji_registry.insert(em.uri.clone(), em);
                            }
                            fetched_space_packs = catalog.packs;
                        }
                        if let Ok(channels) = client.list_channels(&sp.id, &sp.managing_app) {
                            let first_ch = channels
                                .iter()
                                .find(|c| c.id == preferred_channel)
                                .or_else(|| channels.iter().find(|c| c.kind == ChannelKind::Text))
                                .or_else(|| channels.first())
                                .cloned();
                            if let Some(ch) = first_ch {
                                first_channel_id = ch.id.clone();
                                if let Ok(page) =
                                    client.list_messages_page(&ch.id, &sp.managing_app, 50, None)
                                {
                                    initial_messages = page.messages;
                                    initial_cursor = page.cursor;
                                }
                            }
                            channels_by_space.insert(sp.id.clone(), channels);
                        }
                        if let Ok(page) =
                            client.list_threads_page(&sp.id, &sp.managing_app, None, 100, None)
                        {
                            threads_by_space.insert(sp.id.clone(), page.threads);
                            threads_cursor_by_space.insert(sp.id.clone(), page.cursor);
                        }
                    } else {
                        banner = Some(
                            "Signed in! No Colibri Spaces yet on this account. Join a Space on colibri.social or tap your avatar to switch to Demo Space."
                                .to_string(),
                        );
                    }

                    hydrate_missing_emojis(&client, &store, &initial_messages);
                    hydrate_missing_profiles(&client, &store, &initial_messages);
                    discover_packs_from_messages(&client, &store, &initial_messages);

                    let (workspace_to_save, read_job) = {
                        let mut state = store.inner.lock();
                        state.session = AuthSession::from_persisted(&updated_session);
                        state.auth_status = AuthStatus::SignedIn;
                        state.auth_error = None;
                        // Preserve any user-chosen local space ordering across refreshes.
                        let prev_order: Vec<String> =
                            state.spaces.iter().map(|s| s.id.clone()).collect();
                        let mut ordered_spaces = spaces;
                        if !prev_order.is_empty() {
                            ordered_spaces.sort_by_key(|s| {
                                prev_order
                                    .iter()
                                    .position(|id| id == &s.id)
                                    .unwrap_or(usize::MAX)
                            });
                        }
                        state.spaces = ordered_spaces;
                        if let Some(prefs) = fetched_prefs {
                            state.apply_actor_preferences(prefs);
                        }
                        for (k, v) in channels_by_space {
                            state.channels_by_space.insert(k, v);
                        }
                        for (k, v) in threads_by_space {
                            state.threads_by_space.insert(k, v);
                        }
                        for (k, v) in threads_cursor_by_space {
                            state.threads_cursor_by_space.insert(k, v);
                        }
                        for (k, v) in members_by_space {
                            state.members_by_space.insert(k, v);
                        }
                        for (k, v) in members_cursor_by_space {
                            state.members_cursor_by_space.insert(k, v);
                        }
                        for u in initial_unreads {
                            state.unread_by_channel.insert(u.channel_id.clone(), u);
                        }
                        if let Some(sp) = &first_space {
                            if !space_emoji_uris.is_empty() {
                                state
                                    .space_emoji_uris
                                    .insert(sp.id.clone(), space_emoji_uris);
                            }
                            if !fetched_space_packs.is_empty() {
                                state
                                    .space_packs
                                    .insert(sp.id.clone(), fetched_space_packs);
                            }
                        }
                        state.active_space_id = first_space
                            .as_ref()
                            .map(|s| s.id.clone())
                            .unwrap_or_default();
                        state.active_channel_id = first_channel_id.clone();
                        if !first_channel_id.is_empty() {
                            state.cache_channel_messages(
                                first_channel_id.clone(),
                                initial_messages.clone(),
                            );
                            state
                                .next_cursor_by_channel
                                .insert(first_channel_id.clone(), initial_cursor);
                        }
                        state.messages = initial_messages.clone();
                        state.is_loading_messages = false;
                        state.feed_banner = banner;
                        state.connection_status = ConnectionStatus::Connected;
                        state.scroll_to_bottom_seq += 1;
                        let rj = if !first_channel_id.is_empty() {
                            state.mark_channel_read(&first_channel_id)
                        } else {
                            None
                        };
                        state.commit_snapshot();
                        (state.to_workspace_cache(), rj)
                    };
                    if let Some(job) = read_job {
                        Self::run_bg_job(&store, job);
                    }
                    if !first_channel_id.is_empty() {
                        let _ = store
                            .local_store
                            .save_messages(&first_channel_id, &initial_messages);
                    }
                    let _ = store.local_store.save_workspace_cache(&workspace_to_save);
                    store.wake_both();
                    store.queue_media_for_snapshot();

                    if let Some(sp) = first_space {
                        if !first_channel_id.is_empty() {
                            Self::restart_live_sync(
                                Arc::clone(&store),
                                Arc::clone(&client),
                                sp,
                                first_channel_id,
                            );
                        }
                    }
                    Self::spawn_preload_workspace(Arc::clone(&store), Arc::clone(&client));
                    Self::run_bg_job(&store, BgJob::LoadNotifications { cursor: None });
                }
                Err(err) => {
                    {
                        let mut state = store.inner.lock();
                        state.session = AuthSession::from_persisted(&updated_session);
                        state.auth_status = AuthStatus::SignedIn;
                        state.is_loading_messages = false;
                        state.connection_status = ConnectionStatus::Offline;
                        state.feed_banner = Some(format!(
                            "Signed in as @{}, but couldn't reach Colibri AppView: {err}",
                            updated_session.handle
                        ));
                        state.commit_snapshot();
                    }
                    store.wake_both();
                }
            }
        });
    }

    fn spawn_preload_workspace(store: Arc<Self>, client: Arc<ColibriClient>) {
        std::thread::spawn(move || {
            let (active_space, other_spaces) = {
                let state = store.inner.lock();
                let active = state.active_space().cloned();
                let others: Vec<Space> = state
                    .spaces
                    .iter()
                    .filter(|s| s.id != state.active_space_id)
                    .take(12)
                    .cloned()
                    .collect();
                (active, others)
            };

            if let Some(sp) = active_space {
                Self::preload_space_channels_sync(&store, &client, &sp, 8);
            }

            let mut preloaded_msgs = 0usize;
            for sp in other_spaces {
                if store.live_client.lock().is_none() {
                    return;
                }
                let (has_channels, has_members, cached_first_text_ch) = {
                    let state = store.inner.lock();
                    let chs = state.channels_by_space.get(&sp.id);
                    let first_text = chs
                        .and_then(|list| list.iter().find(|c| c.kind == ChannelKind::Text))
                        .map(|c| c.id.clone());
                    (chs.is_some(), state.members_by_space.contains_key(&sp.id), first_text)
                };

                if !has_members {
                    if let Ok(page) =
                        client.list_members_page(&sp.id, &sp.managing_app, 100, None)
                    {
                        let urls: Vec<String> = page
                            .members
                            .iter()
                            .filter_map(|m| m.avatar_url.clone())
                            .collect();
                        {
                            let mut state = store.inner.lock();
                            state.members_by_space.insert(sp.id.clone(), page.members);
                            state
                                .members_cursor_by_space
                                .insert(sp.id.clone(), page.cursor);
                        }
                        store.queue_media_urls(urls);
                    }
                }

                let mut first_text_ch = cached_first_text_ch;
                if !has_channels {
                    if let Ok(channels) = client.list_channels(&sp.id, &sp.managing_app) {
                        first_text_ch = channels
                            .iter()
                            .find(|c| c.kind == ChannelKind::Text)
                            .map(|c| c.id.clone());
                        let workspace_to_save = {
                            let mut state = store.inner.lock();
                            state.channels_by_space.insert(sp.id.clone(), channels);
                            state.to_workspace_cache()
                        };
                        let _ = store.local_store.save_workspace_cache(&workspace_to_save);
                    }
                }

                if preloaded_msgs < 8 {
                    if let Some(ch_id) = first_text_ch {
                        let already_cached = store
                            .inner
                            .lock()
                            .messages_by_channel
                            .contains_key(&ch_id);
                        if !already_cached {
                            if let Ok(page) =
                                client.list_messages_page(&ch_id, &sp.managing_app, 50, None)
                            {
                                preloaded_msgs += 1;
                                Self::store_preloaded_messages(
                                    &store,
                                    &client,
                                    ch_id,
                                    page.messages,
                                    page.cursor,
                                );
                            }
                        }
                    }
                }
            }
        });
    }

    fn spawn_preload_space_channels(store: Arc<Self>, client: Arc<ColibriClient>, space: Space) {
        std::thread::spawn(move || {
            Self::preload_space_channels_sync(&store, &client, &space, 8);
        });
    }

    fn preload_space_channels_sync(
        store: &Arc<Self>,
        client: &Arc<ColibriClient>,
        space: &Space,
        limit: usize,
    ) {
        let targets: Vec<String> = {
            let state = store.inner.lock();
            state
                .channels_by_space
                .get(&space.id)
                .map(|chs| {
                    chs.iter()
                        .filter(|c| {
                            c.kind == ChannelKind::Text
                                && c.id != state.active_channel_id
                                && !state.messages_by_channel.contains_key(&c.id)
                        })
                        .take(limit)
                        .map(|c| c.id.clone())
                        .collect()
                })
                .unwrap_or_default()
        };

        for ch_id in targets {
            if store.live_client.lock().is_none() {
                return;
            }
            if let Ok(page) = client.list_messages_page(&ch_id, &space.managing_app, 50, None) {
                Self::store_preloaded_messages(store, client, ch_id, page.messages, page.cursor);
            }
        }
    }

    fn store_preloaded_messages(
        store: &Arc<Self>,
        client: &Arc<ColibriClient>,
        channel_id: String,
        messages: Vec<Message>,
        next_cursor: Option<String>,
    ) {
        hydrate_missing_emojis(client, store, &messages);
        hydrate_missing_profiles(client, store, &messages);
        let mut urls = Vec::new();
        for msg in &messages {
            if let Some(u) = &msg.author.avatar_url {
                urls.push(u.clone());
            }
            if let Some(att) = &msg.attachment {
                if let Some(u) = att.preview_url.as_ref().or(att.url.as_ref()) {
                    if matches!(att.kind, AttachmentKind::Image) {
                        urls.push(u.clone());
                    }
                }
            }
        }
        let _ = store.local_store.save_messages(&channel_id, &messages);
        let mut updated_active = false;
        {
            let mut state = store.inner.lock();
            state.cache_channel_messages(channel_id.clone(), messages.clone());
            state
                .next_cursor_by_channel
                .insert(channel_id.clone(), next_cursor);
            if state.active_channel_id == channel_id && state.messages.is_empty() {
                state.messages = messages;
                state.is_loading_messages = false;
                state.scroll_to_bottom_seq += 1;
                state.commit_snapshot();
                updated_active = true;
            }
        }
        if updated_active {
            store.wake_both();
        }
        store.queue_media_urls(urls);
    }

    fn queue_media_urls(self: &Arc<Self>, urls: Vec<String>) {
        if urls.is_empty() {
            return;
        }
        let on_loaded = self.media_loaded_callback();
        for url in urls {
            self.media_cache
                .fetch_if_needed(url, Arc::clone(&on_loaded));
        }
    }

    fn restart_live_sync(
        store: Arc<Self>,
        client: Arc<ColibriClient>,
        space: Space,
        channel_id: String,
    ) {
        let session = client.current_session();
        let (appview_url, aud) = {
            let state = store.inner.lock();
            let url = if state.appview_url.is_empty() {
                session.appview_url.clone()
            } else {
                state.appview_url.clone()
            };
            (url, space.managing_app.clone())
        };
        let aud = if aud.is_empty() {
            match client.appview_did() {
                Ok(d) => d,
                Err(_) => return,
            }
        } else {
            aud
        };
        let communities: Vec<String> = {
            let state = store.inner.lock();
            let mut list: Vec<String> = state
                .spaces
                .iter()
                .filter(|s| s.managing_app.is_empty() || s.managing_app == aud)
                .map(|s| s.id.clone())
                .collect();
            if !list.contains(&space.id) {
                list.push(space.id.clone());
            }
            list
        };

        // Reuse the existing WebSocket when staying on the same AppView.
        {
            let same_endpoint = *store.live_sync_url.lock() == appview_url
                && *store.live_sync_aud.lock() == aud;
            if same_endpoint {
                if let Some(handle) = store.live_sync.lock().as_ref() {
                    handle.set_communities(communities);
                    handle.switch_channel(&channel_id);
                    return;
                }
            }
        }

        let my_gen = store.live_sync_gen.fetch_add(1, Ordering::AcqRel) + 1;
        store.live_sync_connected_once.store(false, Ordering::Release);
        let old = store.live_sync.lock().take();
        if let Some(mut old) = old {
            old.stop();
        }
        let store_cb = Arc::clone(&store);
        let client_cb = Arc::clone(&client);
        let client_auth = Arc::clone(&client);
        let aud_auth = aud.clone();
        let token_provider: Arc<
            dyn Fn() -> Result<String, cola_core::AtprotoError> + Send + Sync,
        > = Arc::new(move || {
            client_auth.get_service_auth(&aud_auth, "social.colibri.beta.sync.subscribeEvents")
        });
        let handle = LiveSyncHandle::start(
            appview_url.clone(),
            token_provider,
            session.did,
            communities,
            channel_id,
            Arc::new(move |update| {
                if store_cb.live_sync_gen.load(Ordering::Acquire) != my_gen {
                    return;
                }
                let outcome = {
                    let mut state = store_cb.inner.lock();
                    match update {
                        LiveSyncUpdate::Connected => {
                            let is_reconnect =
                                store_cb.live_sync_connected_once.swap(true, Ordering::AcqRel);
                            state.connection_status = ConnectionStatus::Connected;
                            state.commit_snapshot();
                            let mut jobs = Vec::new();
                            if is_reconnect {
                                if let Some(sp) = state.active_space().cloned() {
                                    jobs.push(BgJob::RefreshAfterReconnect {
                                        space: sp,
                                        channel_id: state.active_channel_id.clone(),
                                    });
                                }
                            }
                            LiveSyncOutcome {
                                changed: true,
                                follow_up_jobs: jobs,
                                ..Default::default()
                            }
                        }
                        LiveSyncUpdate::Disconnected(reason) => {
                            if state.auth_status == AuthStatus::SignedIn {
                                state.connection_status = ConnectionStatus::Offline;
                                if reason.contains("invalid_grant") {
                                    state.feed_banner = Some(
                                        "Session expired. Sign out and sign in again.".to_string(),
                                    );
                                }
                                state.commit_snapshot();
                                LiveSyncOutcome {
                                    changed: true,
                                    ..Default::default()
                                }
                            } else {
                                LiveSyncOutcome::default()
                            }
                        }
                        other => state.apply_live_sync_update(
                            other,
                            &store_cb.demo_client,
                            &store_cb.local_store,
                        ),
                    }
                };
                if let Some(ch_prune) = outcome.typing_prune_channel {
                    let s_prune = Arc::clone(&store_cb);
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_secs(6));
                        let did_change = {
                            let mut st = s_prune.inner.lock();
                            let mut removed = false;
                            if let Some(list) = st.typing_by_channel.get_mut(&ch_prune) {
                                let before = list.len();
                                list.retain(|(_, ts)| ts.elapsed() < Duration::from_secs(6));
                                removed = list.len() != before;
                            }
                            if removed && st.active_channel_id == ch_prune {
                                st.commit_snapshot();
                                true
                            } else {
                                false
                            }
                        };
                        if did_change {
                            s_prune.wake_both();
                        }
                    });
                }
                if let Some(communities) = outcome.update_subscribed_communities {
                    let aud = store_cb.live_sync_aud.lock().clone();
                    let filtered: Vec<String> = {
                        let st = store_cb.inner.lock();
                        communities
                            .into_iter()
                            .filter(|id| {
                                st.spaces.iter().any(|s| {
                                    &s.id == id && (s.managing_app.is_empty() || s.managing_app == aud)
                                })
                            })
                            .collect()
                    };
                    if let Some(handle) = store_cb.live_sync.lock().as_ref() {
                        handle.set_communities(filtered);
                    }
                }
                if let Some(next_ch) = outcome.switch_live_channel {
                    if let Some(handle) = store_cb.live_sync.lock().as_ref() {
                        handle.switch_channel(&next_ch);
                    }
                }
                if let Some(cache) = outcome.workspace_cache_to_save {
                    store_cb.save_workspace_cache_async(cache);
                }
                for job in outcome.follow_up_jobs {
                    Self::run_bg_job(&store_cb, job);
                }
                if !outcome.missing_emoji_msgs.is_empty() {
                    let s = Arc::clone(&store_cb);
                    let c = Arc::clone(&client_cb);
                    let msgs = outcome.missing_emoji_msgs;
                    std::thread::spawn(move || {
                        hydrate_missing_emojis(&c, &s, &msgs);
                        hydrate_missing_profiles(&c, &s, &msgs);
                        {
                            let mut state = s.inner.lock();
                            state.refresh_open_sheet_media_paths();
                            state.commit_snapshot();
                        }
                        s.wake_both();
                        s.queue_media_for_snapshot();
                    });
                }
                if outcome.changed {
                    store_cb.wake_both();
                }
                if outcome.needs_media {
                    store_cb.queue_media_for_snapshot();
                }
            }),
        );

        if let Ok(mut h) = handle {
            if store.live_sync_gen.load(Ordering::Acquire) == my_gen {
                *store.live_sync_url.lock() = appview_url;
                *store.live_sync_aud.lock() = aud;
                *store.live_sync.lock() = Some(h);
            } else {
                std::thread::spawn(move || {
                    h.stop();
                });
            }
        }
    }

    fn notify_wrote_to(&self, space: &str, rev: Option<&str>) {
        if let Some(handle) = self.live_sync.lock().as_ref() {
            handle.send_wrote_to(space, rev);
        }
    }

    pub fn wake_gpui(&self) {
        let _ = self.gpui_wake_tx.try_send(());
    }

    fn wake_host(&self) {
        let cb = self.host_notifier.lock().clone();
        if let Some(cb) = cb {
            cb();
        }
    }

    fn wake_both(&self) {
        self.wake_gpui();
        self.wake_host();
    }
}

mod bg_jobs;
mod canvas_intents;
mod helpers;
mod host_events;
mod live_sync;
mod sheets;

use bg_jobs::BgJob;
use helpers::*;

#[cfg(test)]
mod tests;
