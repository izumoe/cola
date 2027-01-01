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
    SpaceSummaryModel, StatusBarStyle, ThreadSummaryModel, UiAction, ViewSnapshot,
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

    fn refresh_open_message_sheet(&mut self, message_id: &str) {
        let Some(active) = self.active_sheet.as_ref() else {
            return;
        };
        if let SheetPayload::MessageDetail {
            message_id: open_id,
            ..
        } = &active.payload
        {
            if open_id == message_id {
                if let Some(msg) = self.messages.iter().find(|m| m.id == message_id) {
                    let anchored_thread =
                        self.anchored_thread_for(&self.active_channel_id, message_id);
                    let id = active.id.clone();
                    let detent = active.detent;
                    self.active_sheet = Some(ActiveSheetSnapshot {
                        id,
                        detent,
                        payload: message_to_detail_payload(
                            msg,
                            anchored_thread,
                            &self.media_cache,
                            &self.emoji_registry,
                        ),
                    });
                }
            }
        }
    }

    fn refresh_open_profile_sheets(&mut self) {
        let Some(active) = self.active_sheet.as_ref() else {
            return;
        };
        let id = active.id.clone();
        let detent = active.detent;
        match &active.payload {
            SheetPayload::AccountProfile { .. } => {
                self.active_sheet = Some(ActiveSheetSnapshot {
                    id,
                    detent,
                    payload: self.build_account_payload(),
                });
            }
            SheetPayload::EditProfile { .. } => {
                self.active_sheet = Some(ActiveSheetSnapshot {
                    id,
                    detent,
                    payload: self.build_edit_profile_payload(),
                });
            }
            _ => {}
        }
    }

    fn refresh_open_sheet_media_paths(&mut self) {
        self.invalidate_emoji_cache();
        let Some(active) = self.active_sheet.as_mut() else {
            return;
        };
        match &mut active.payload {
            SheetPayload::MessageDetail {
                author_avatar_url,
                author_avatar_local_path,
                reactions,
                ..
            } => {
                *author_avatar_local_path = author_avatar_url
                    .as_deref()
                    .and_then(|u| self.media_cache.local_path_for(u));
                for rx in reactions.iter_mut() {
                    if rx.custom_emoji_url.is_none() {
                        if let Some(uri) = &rx.custom_emoji_uri {
                            rx.custom_emoji_url = self
                                .emoji_registry
                                .get(uri)
                                .and_then(|e| e.image_url.clone());
                        }
                    }
                    rx.custom_emoji_local_path = rx
                        .custom_emoji_url
                        .as_deref()
                        .and_then(|u| self.media_cache.local_path_for(u));
                }
            }
            SheetPayload::AccountProfile {
                avatar_url,
                avatar_local_path,
                ..
            }
            | SheetPayload::EditProfile {
                avatar_url,
                avatar_local_path,
                ..
            } => {
                *avatar_local_path = avatar_url
                    .as_deref()
                    .and_then(|u| self.media_cache.local_path_for(u));
            }
            SheetPayload::EmojiPack {
                emojis,
                focused_emoji,
                ..
            } => {
                for em in emojis.iter_mut() {
                    em.image_local_path = em
                        .image_url
                        .as_deref()
                        .and_then(|u| self.media_cache.local_path_for(u));
                }
                if let Some(fe) = focused_emoji.as_mut() {
                    fe.image_local_path = fe
                        .image_url
                        .as_deref()
                        .and_then(|u| self.media_cache.local_path_for(u));
                }
            }
            SheetPayload::ChannelInfo { .. } => {}
            SheetPayload::MessageReactions { reactions, .. } => {
                for group in reactions.iter_mut() {
                    group.custom_emoji_local_path = group
                        .custom_emoji_url
                        .as_deref()
                        .and_then(|u| self.media_cache.local_path_for(u));
                    for reactor in group.reactors.iter_mut() {
                        reactor.avatar_local_path = reactor
                            .avatar_url
                            .as_deref()
                            .and_then(|u| self.media_cache.local_path_for(u));
                    }
                }
            }
            SheetPayload::UserProfile {
                avatar_url,
                avatar_local_path,
                ..
            } => {
                *avatar_local_path = avatar_url
                    .as_deref()
                    .and_then(|u| self.media_cache.local_path_for(u));
            }
            SheetPayload::SpaceInfo {
                icon_url,
                icon_local_path,
                banner_url,
                banner_local_path,
                ..
            } => {
                *icon_local_path = icon_url
                    .as_deref()
                    .and_then(|u| self.media_cache.local_path_for(u));
                *banner_local_path = banner_url
                    .as_deref()
                    .and_then(|u| self.media_cache.local_path_for(u));
            }
            SheetPayload::SpaceAdmin { .. } => {}
        }
    }

    fn build_account_payload(&self) -> SheetPayload {
        let method_label = match self.auth_method {
            AuthMethodLabel::OAuth => "ATProto OAuth (DPoP + PKCE)",
            AuthMethodLabel::AppPassword => "ATProto App Password",
            AuthMethodLabel::Demo => "Local Demo Mode",
        };
        let avatar_url = self.session.avatar_url().map(str::to_string);
        let avatar_local_path = avatar_url
            .as_deref()
            .and_then(|u| self.media_cache.local_path_for(u));
        SheetPayload::AccountProfile {
            display_name: self.session.display_name().to_string(),
            handle: self.session.handle().to_string(),
            did: self.session.did().to_string(),
            avatar_url,
            avatar_local_path,
            description: self.session.description().to_string(),
            pronouns: self.session.pronouns().to_string(),
            accent_color: self.session.accent_color().map(str::to_string),
            banner_color: self.session.banner_color().map(str::to_string),
            sync_bluesky: self.session.sync_bluesky(),
            online_state: self.session.online_state().to_string(),
            status_text: self.session.status_text().to_string(),
            status_emoji: self.session.status_emoji().to_string(),
            can_edit: matches!(self.auth_status, AuthStatus::SignedIn | AuthStatus::Demo),
            pds_url: self
                .pds_url
                .clone()
                .unwrap_or_else(|| "Local (no PDS)".to_string()),
            appview_url: self.appview_url.clone(),
            auth_method_label: method_label.to_string(),
        }
    }

    fn build_edit_profile_payload(&self) -> SheetPayload {
        let avatar_url = self.session.avatar_url().map(str::to_string);
        let avatar_local_path = avatar_url
            .as_deref()
            .and_then(|u| self.media_cache.local_path_for(u));
        SheetPayload::EditProfile {
            display_name: self.session.display_name().to_string(),
            handle: self.session.handle().to_string(),
            description: self.session.description().to_string(),
            pronouns: self.session.pronouns().to_string(),
            avatar_url,
            avatar_local_path,
            accent_color: self.session.accent_color().map(str::to_string),
            banner_color: self.session.banner_color().map(str::to_string),
            sync_bluesky: self.session.sync_bluesky(),
            online_state: self.session.online_state().to_string(),
            status_text: self.session.status_text().to_string(),
            status_emoji: self.session.status_emoji().to_string(),
            is_saving: self.is_saving_profile,
            error: self.profile_save_error.clone(),
        }
    }

    fn resolve_reactor(&self, did: &str) -> ReactorModel {
        if !did.is_empty() && did == self.session.did() {
            let avatar_url = self.session.avatar_url().map(str::to_string);
            let avatar_local_path = avatar_url
                .as_deref()
                .and_then(|u| self.media_cache.local_path_for(u));
            let display_name = self.session.display_name().to_string();
            return ReactorModel {
                did: did.to_string(),
                initials: make_initials(&display_name),
                display_name,
                handle: self.session.handle().to_string(),
                avatar_color: color_from_did(did),
                avatar_url,
                avatar_local_path,
                bridged_service: None,
            };
        }
        if let Some(member) = self.active_members().iter().find(|m| m.did == did) {
            let avatar_local_path = member
                .avatar_url
                .as_deref()
                .and_then(|u| self.media_cache.local_path_for(u));
            return ReactorModel {
                did: member.did.clone(),
                display_name: member.display_name.clone(),
                handle: member.handle.clone(),
                initials: make_initials(&member.display_name),
                avatar_color: member.avatar_color,
                avatar_url: member.avatar_url.clone(),
                avatar_local_path,
                bridged_service: None,
            };
        }
        if let Some(msg) = self.messages.iter().find(|m| m.author_did == did) {
            let avatar_local_path = msg
                .author
                .avatar_url
                .as_deref()
                .and_then(|u| self.media_cache.local_path_for(u));
            return ReactorModel {
                did: did.to_string(),
                display_name: msg.author.display_name.clone(),
                handle: msg.author.handle.clone(),
                initials: make_initials(&msg.author.display_name),
                avatar_color: msg.author.avatar_color,
                avatar_url: msg.author.avatar_url.clone(),
                avatar_local_path,
                bridged_service: None,
            };
        }
        let short = did
            .rsplit(':')
            .next()
            .unwrap_or(did)
            .chars()
            .take(12)
            .collect::<String>();
        ReactorModel {
            did: did.to_string(),
            display_name: short.clone(),
            handle: did.to_string(),
            initials: make_initials(&short),
            avatar_color: color_from_did(did),
            avatar_url: None,
            avatar_local_path: None,
            bridged_service: None,
        }
    }

    fn build_reactions_payload(
        &self,
        msg: &Message,
        initial_emoji: Option<String>,
        is_loading: bool,
    ) -> SheetPayload {
        let my_did = self.session.did();
        let groups: Vec<ReactionGroupModel> = msg
            .reactions
            .iter()
            .map(|r| {
                let custom_emoji_url = r
                    .custom_emoji_uri
                    .as_deref()
                    .and_then(|uri| self.emoji_registry.get(uri))
                    .and_then(|em| em.image_url.clone());
                let custom_emoji_local_path = custom_emoji_url
                    .as_deref()
                    .and_then(|u| self.media_cache.local_path_for(u));
                let mut reactors: Vec<ReactorModel> = Vec::new();
                if r.reacted_by_me && !my_did.is_empty() && !r.reactors.iter().any(|d| d == my_did)
                {
                    reactors.push(self.resolve_reactor(my_did));
                }
                for did in &r.reactors {
                    reactors.push(self.resolve_reactor(did));
                }
                for br in &r.bridged_reactors {
                    reactors.push(ReactorModel {
                        did: format!("bridged:{}:{}", br.platform, br.remote_id),
                        display_name: br.name.clone(),
                        handle: String::new(),
                        initials: make_initials(&br.name),
                        avatar_color: color_from_did(&br.remote_id),
                        avatar_url: None,
                        avatar_local_path: None,
                        bridged_service: Some(br.platform.clone()),
                    });
                }
                ReactionGroupModel {
                    emoji: r.emoji.clone(),
                    count: r.count,
                    reacted_by_me: r.reacted_by_me,
                    custom_emoji_uri: r.custom_emoji_uri.clone(),
                    custom_emoji_url,
                    custom_emoji_local_path,
                    reactors,
                }
            })
            .collect();
        SheetPayload::MessageReactions {
            message_id: msg.id.clone(),
            initial_emoji,
            reactions: groups,
            is_loading,
        }
    }

    fn present_reactions_sheet(
        &mut self,
        message_id: &str,
        initial_emoji: Option<String>,
    ) -> Option<BgJob> {
        let msg = self.messages.iter().find(|m| m.id == message_id)?.clone();
        let is_loading = self.auth_status == AuthStatus::SignedIn;
        self.sheet_seq += 1;
        let id = format!("sheet-reactions-{}", self.sheet_seq);
        let payload = self.build_reactions_payload(&msg, initial_emoji.clone(), is_loading);
        let detent = SheetDetent::Medium;
        self.active_sheet = Some(ActiveSheetSnapshot {
            id: id.clone(),
            detent,
            payload: payload.clone(),
        });
        self.pending_actions.push(UiAction::TriggerHaptic {
            kind: HapticKind::MediumImpact,
        });
        self.pending_actions.push(UiAction::PresentSheet {
            id: id.clone(),
            detent,
            payload,
        });
        if is_loading {
            let space = self.active_space().cloned()?;
            Some(BgJob::LoadMessageReactions {
                sheet_id: id,
                space,
                channel_id: msg.channel_id,
                message_author: msg.author_did,
                message_rkey: msg.id.clone(),
                message_id: msg.id,
                initial_emoji,
            })
        } else {
            None
        }
    }

    fn build_user_profile_payload(&self, did: &str, is_loading: bool) -> SheetPayload {
        let active_sp = self.active_space();
        let is_self = !did.is_empty() && did == self.session.did();
        let space_id = active_sp.map(|s| s.id.clone());
        let can_kick = !is_self && active_sp.is_some_and(|s| s.has_permission("member.kick"));
        let can_ban = !is_self && active_sp.is_some_and(|s| s.has_permission("member.ban"));
        let can_manage_roles = active_sp.is_some_and(|s| s.has_permission("role.manage"));
        let member = self.active_members().iter().find(|m| m.did == did);
        let member_roles = member.map(|m| m.roles.clone()).unwrap_or_default();
        let space_roles: Vec<SpaceRoleModel> = if can_manage_roles {
            active_sp
                .and_then(|s| self.roles_by_space.get(&s.id))
                .map(|list| list.iter().map(role_to_model).collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        if let Some(cached) = self.profile_cache.get(did) {
            let avatar_local_path = cached
                .avatar_url
                .as_deref()
                .and_then(|u| self.media_cache.local_path_for(u));
            return SheetPayload::UserProfile {
                did: cached.did.clone(),
                display_name: if cached.display_name.trim().is_empty() {
                    cached.handle.clone()
                } else {
                    cached.display_name.clone()
                },
                handle: cached.handle.clone(),
                avatar_url: cached.avatar_url.clone(),
                avatar_local_path,
                description: cached.description.clone(),
                pronouns: cached.pronouns.clone(),
                accent_color: cached.accent_color.clone(),
                banner_color: cached.banner_color.clone(),
                online_state: if cached.online_state.is_empty() {
                    member
                        .map(|m| m.online_state.clone())
                        .unwrap_or_else(|| "offline".to_string())
                } else {
                    cached.online_state.clone()
                },
                status_text: cached.status_text.clone(),
                status_emoji: cached.status_emoji.clone(),
                is_bot: member.is_some_and(|m| m.is_bot),
                is_loading,
                space_id,
                can_kick,
                can_ban,
                can_manage_roles,
                member_roles,
                space_roles,
            };
        }
        if is_self {
            let avatar_url = self.session.avatar_url().map(str::to_string);
            let avatar_local_path = avatar_url
                .as_deref()
                .and_then(|u| self.media_cache.local_path_for(u));
            return SheetPayload::UserProfile {
                did: did.to_string(),
                display_name: self.session.display_name().to_string(),
                handle: self.session.handle().to_string(),
                avatar_url,
                avatar_local_path,
                description: self.session.description().to_string(),
                pronouns: self.session.pronouns().to_string(),
                accent_color: self.session.accent_color().map(str::to_string),
                banner_color: self.session.banner_color().map(str::to_string),
                online_state: self.session.online_state().to_string(),
                status_text: self.session.status_text().to_string(),
                status_emoji: self.session.status_emoji().to_string(),
                is_bot: false,
                is_loading,
                space_id,
                can_kick,
                can_ban,
                can_manage_roles,
                member_roles,
                space_roles,
            };
        }
        let fallback = self.resolve_reactor(did);
        SheetPayload::UserProfile {
            did: fallback.did,
            display_name: fallback.display_name,
            handle: fallback.handle,
            avatar_url: fallback.avatar_url,
            avatar_local_path: fallback.avatar_local_path,
            description: String::new(),
            pronouns: String::new(),
            accent_color: None,
            banner_color: None,
            online_state: member
                .map(|m| m.online_state.clone())
                .unwrap_or_else(|| "offline".to_string()),
            status_text: String::new(),
            status_emoji: String::new(),
            is_bot: member.is_some_and(|m| m.is_bot),
            is_loading,
            space_id,
            can_kick,
            can_ban,
            can_manage_roles,
            member_roles,
            space_roles,
        }
    }

    fn present_user_profile_sheet(&mut self, did: &str) -> Option<BgJob> {
        if did.trim().is_empty() || did.starts_with("bridged:") {
            return None;
        }
        let should_fetch = self.auth_status == AuthStatus::SignedIn;
        if self.auth_status == AuthStatus::Demo {
            let sid = self.active_space_id.clone();
            self.seed_demo_admin_if_needed(&sid, &MockColaClient::new());
        }
        let is_loading = should_fetch && !self.profile_cache.contains_key(did);
        self.sheet_seq += 1;
        let id = format!("sheet-user-{}", self.sheet_seq);
        let payload = self.build_user_profile_payload(did, is_loading);
        let detent = SheetDetent::Medium;
        self.active_sheet = Some(ActiveSheetSnapshot {
            id: id.clone(),
            detent,
            payload: payload.clone(),
        });
        self.pending_actions.push(UiAction::TriggerHaptic {
            kind: HapticKind::Selection,
        });
        self.pending_actions.push(UiAction::PresentSheet {
            id: id.clone(),
            detent,
            payload,
        });
        if should_fetch {
            Some(BgJob::LoadUserProfile {
                sheet_id: id,
                did: did.to_string(),
            })
        } else {
            None
        }
    }

    fn present_message_sheet(&mut self, message_id: &str) -> bool {
        let Some(msg) = self.messages.iter().find(|m| m.id == message_id) else {
            return false;
        };
        let anchored_thread = self
            .anchored_thread_for(&self.active_channel_id, message_id)
            .cloned();
        self.sheet_seq += 1;
        let id = format!("sheet-msg-{}", self.sheet_seq);
        let payload = message_to_detail_payload(
            msg,
            anchored_thread.as_ref(),
            &self.media_cache,
            &self.emoji_registry,
        );
        let detent = if msg.text.chars().count() > 280 {
            SheetDetent::Large
        } else {
            SheetDetent::Medium
        };
        self.active_sheet = Some(ActiveSheetSnapshot {
            id: id.clone(),
            detent,
            payload: payload.clone(),
        });
        self.pending_actions.push(UiAction::TriggerHaptic {
            kind: HapticKind::MediumImpact,
        });
        self.pending_actions.push(UiAction::PresentSheet {
            id,
            detent,
            payload,
        });
        true
    }

    fn present_emoji_pack_sheet(
        &mut self,
        owner_did: String,
        pack_rkey: String,
        web_url: Option<String>,
        focused_emoji: Option<CustomEmojiModel>,
    ) -> (String, String) {
        let pack_uri = format!("at://{owner_did}/blue.moji.packs.pack/{pack_rkey}");
        self.sheet_seq += 1;
        let id = format!("sheet-emoji-pack-{}", self.sheet_seq);
        let cached = self.pack_cache.get(&pack_uri).cloned();
        let is_followed = self.followed_packs.contains_key(&pack_uri);
        let payload = if let Some((pack, emojis)) = cached {
            SheetPayload::EmojiPack {
                pack_uri: pack.uri.clone(),
                owner_did: pack.owner_did.clone(),
                name: pack.name,
                description: pack.description,
                emojis: emojis
                    .iter()
                    .map(|e| custom_emoji_to_model(e, &self.media_cache))
                    .collect(),
                focused_emoji,
                is_followed,
                is_loading: false,
                is_updating: false,
                error: None,
                web_url,
            }
        } else {
            SheetPayload::EmojiPack {
                pack_uri: pack_uri.clone(),
                owner_did,
                name: pack_rkey,
                description: String::new(),
                emojis: Vec::new(),
                focused_emoji,
                is_followed,
                is_loading: true,
                is_updating: false,
                error: None,
                web_url,
            }
        };
        let detent = SheetDetent::Large;
        self.active_sheet = Some(ActiveSheetSnapshot {
            id: id.clone(),
            detent,
            payload: payload.clone(),
        });
        self.pending_actions.push(UiAction::TriggerHaptic {
            kind: HapticKind::Selection,
        });
        self.pending_actions.push(UiAction::PresentSheet {
            id: id.clone(),
            detent,
            payload,
        });
        (id, pack_uri)
    }

    fn toggle_follow_thread(&mut self, thread_id: &str) -> Option<BgJob> {
        let space_id = self.active_space_id.clone();
        let next_following = {
            let list = self.threads_by_space.get_mut(&space_id)?;
            let thread = list.iter_mut().find(|t| t.id == thread_id)?;
            thread.following = !thread.following;
            thread.following
        };
        self.pending_actions.push(UiAction::TriggerHaptic {
            kind: HapticKind::Selection,
        });
        self.refresh_open_channel_sheet();
        self.commit_snapshot();
        if self.auth_status == AuthStatus::SignedIn {
            let space = self.active_space().cloned()?;
            Some(BgJob::SetThreadFollowing {
                space,
                thread_id: thread_id.to_string(),
                follow: next_following,
            })
        } else {
            None
        }
    }

    fn refresh_open_channel_sheet(&mut self) {
        let Some(active) = self.active_sheet.as_ref() else {
            return;
        };
        if !matches!(active.payload, SheetPayload::ChannelInfo { .. }) {
            return;
        }
        let id = active.id.clone();
        let detent = active.detent;
        if let Some(payload) = self.build_channel_info_payload() {
            self.active_sheet = Some(ActiveSheetSnapshot {
                id,
                detent,
                payload,
            });
        }
    }

    fn build_channel_info_payload(&self) -> Option<SheetPayload> {
        let space = self.active_space()?;
        let space_name = space.name.clone();
        let member_count = space.member_count;
        let connection_label = match (&self.auth_status, self.connection_status) {
            (AuthStatus::Demo, _) => "Demo Space (offline preview)".to_string(),
            (_, ConnectionStatus::Connected) => "Live (ATProto + AppView)".to_string(),
            (_, ConnectionStatus::Syncing) => "Syncing…".to_string(),
            (_, ConnectionStatus::Offline) => "Offline".to_string(),
        };
        if let Some(t) = self.active_thread() {
            let parent_name = self
                .channels_by_space
                .get(&self.active_space_id)
                .and_then(|list| list.iter().find(|c| c.id == t.channel_id))
                .map(|c| c.name.clone());
            let topic = parent_name
                .map(|n| format!("Thread in #{n}"))
                .unwrap_or_else(|| "Thread".to_string());
            Some(SheetPayload::ChannelInfo {
                space_name,
                channel_name: t.name.clone(),
                topic,
                member_count,
                connection_label,
                thread: Some(thread_to_model(t)),
                is_muted: self.muted_spaces.contains(&self.active_space_id)
                    || self.muted_channels.contains(&t.channel_id)
                    || self.muted_channels.contains(&t.id),
            })
        } else {
            let channel = self.active_channel()?;
            Some(SheetPayload::ChannelInfo {
                space_name,
                channel_name: channel.name.clone(),
                topic: channel.topic.clone(),
                member_count,
                connection_label,
                thread: None,
                is_muted: self.muted_spaces.contains(&self.active_space_id)
                    || self.muted_channels.contains(&channel.id),
            })
        }
    }

    fn present_channel_sheet(&mut self) {
        let Some(payload) = self.build_channel_info_payload() else {
            return;
        };
        self.sheet_seq += 1;
        let id = format!("sheet-channel-{}", self.sheet_seq);
        let detent = SheetDetent::Medium;
        self.active_sheet = Some(ActiveSheetSnapshot {
            id: id.clone(),
            detent,
            payload: payload.clone(),
        });
        self.pending_actions.push(UiAction::TriggerHaptic {
            kind: HapticKind::Selection,
        });
        self.pending_actions.push(UiAction::PresentSheet {
            id,
            detent,
            payload,
        });
    }

    fn present_space_info_sheet(&mut self, space_id: &str) {
        let target_id = if space_id.trim().is_empty() {
            self.active_space_id.as_str()
        } else {
            space_id.trim()
        };
        let Some(space) = self
            .spaces
            .iter()
            .find(|s| s.id == target_id)
            .cloned()
        else {
            return;
        };
        let icon_local_path = space
            .icon_url
            .as_deref()
            .and_then(|u| self.media_cache.local_path_for(u));
        let banner_local_path = space
            .banner_url
            .as_deref()
            .and_then(|u| self.media_cache.local_path_for(u));
        let payload = SheetPayload::SpaceInfo {
            space_id: space.id.clone(),
            name: space.name.clone(),
            handle: space.handle.clone(),
            description: space.description.clone(),
            member_count: space.member_count,
            icon_url: space.icon_url.clone(),
            icon_local_path,
            banner_url: space.banner_url.clone(),
            banner_local_path,
            invite_url: None,
            is_creating_invite: false,
            is_leaving: false,
            error: None,
            can_leave: self.spaces.len() > 1 || self.auth_status == AuthStatus::SignedIn,
            is_muted: self.muted_spaces.contains(&space.id),
            can_manage_space: space.can_manage_any(),
        };
        self.sheet_seq += 1;
        let id = format!("sheet-space-{}", self.sheet_seq);
        let detent = SheetDetent::Medium;
        self.active_sheet = Some(ActiveSheetSnapshot {
            id: id.clone(),
            detent,
            payload: payload.clone(),
        });
        self.pending_actions.push(UiAction::TriggerHaptic {
            kind: HapticKind::Selection,
        });
        self.pending_actions.push(UiAction::PresentSheet {
            id,
            detent,
            payload,
        });
    }

    fn build_space_admin_payload(&self, space_id: &str) -> Option<SheetPayload> {
        let space = self.spaces.iter().find(|s| s.id == space_id)?;
        let perms = SpaceAdminPermissionsModel {
            can_manage_space: space.has_permission("community.manage"),
            can_create_channel: space.has_permission("channel.create"),
            can_update_channel: space.has_permission("channel.update"),
            can_delete_channel: space.has_permission("channel.delete"),
            can_manage_categories: space.has_permission("category.create")
                || space.has_permission("category.update")
                || space.has_permission("category.delete"),
            can_manage_invites: space.has_permission("invitation.create")
                || space.has_permission("invitation.delete"),
            can_kick: space.has_permission("member.kick"),
            can_ban: space.has_permission("member.ban"),
            can_unban: space.has_permission("member.unban"),
            can_view_mod_log: space.has_permission("moderation.viewLog"),
            can_manage_roles: space.has_permission("role.manage"),
            can_manage_applications: space.has_permission("approval.manage"),
        };
        let space_muted = self.muted_spaces.contains(space_id);
        let channels = self
            .channels_by_space
            .get(space_id)
            .map(|list| {
                list.iter()
                    .map(|c| {
                        let unread = self.unread_by_channel.get(&c.id);
                        let is_muted = space_muted || self.muted_channels.contains(&c.id);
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
        let categories = self
            .categories_by_space
            .get(space_id)
            .map(|list| {
                list.iter()
                    .map(|c| SpaceCategoryModel {
                        rkey: c.rkey.clone(),
                        name: c.name.clone(),
                        position: c.position,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let invitations = self
            .invitations_by_space
            .get(space_id)
            .map(|list| {
                list.iter()
                    .map(|i| SpaceInvitationModel {
                        code: i.code.clone(),
                        url: invite_url_for_code(&i.code),
                        created_by: i.created_by.clone(),
                        active: i.active,
                        created_at: i.created_at.clone(),
                        expires_at: i.expires_at.clone(),
                        uses: i.uses,
                        max_uses: i.max_uses,
                        skip_approval: i.skip_approval,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let roles = self
            .roles_by_space
            .get(space_id)
            .map(|list| list.iter().map(role_to_model).collect())
            .unwrap_or_default();
        let bans = self
            .bans_by_space
            .get(space_id)
            .map(|list| {
                list.iter()
                    .map(|b| BannedMemberModel {
                        did: b.did.clone(),
                        handle: b.handle.clone(),
                        display_name: b.display_name.clone(),
                        avatar_url: b.avatar_url.clone(),
                        reason: b.reason.clone(),
                        banned_by: b.banned_by.clone(),
                        banned_at: short_time_label(&b.banned_at),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mod_log = self
            .mod_log_by_space
            .get(space_id)
            .map(|list| {
                list.iter()
                    .map(|e| ModerationLogEntryModel {
                        rkey: e.rkey.clone(),
                        action: e.action.clone(),
                        subject_did: e.subject_did.clone(),
                        subject_name: e.subject_name.clone(),
                        reason: e.reason.clone(),
                        created_by: e.created_by.clone(),
                        created_at: short_time_label(&e.created_at),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let applications = self
            .applications_by_space
            .get(space_id)
            .map(|list| {
                list.iter()
                    .map(|a| JoinApplicationModel {
                        did: a.did.clone(),
                        handle: a.handle.clone(),
                        display_name: a.display_name.clone(),
                        avatar_url: a.avatar_url.clone(),
                        created_at: short_time_label(&a.created_at),
                        dismissed: a.dismissed,
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(SheetPayload::SpaceAdmin {
            space_id: space.id.clone(),
            name: space.name.clone(),
            description: space.description.clone(),
            requires_approval_to_join: space.requires_approval_to_join,
            link_embeds: space.link_embeds,
            permissions: perms,
            categories,
            channels,
            invitations,
            roles,
            bans,
            mod_log,
            applications,
            is_loading: self.admin_loading,
            is_busy: self.admin_busy,
            error: self.admin_error.clone(),
        })
    }

    fn refresh_open_admin_sheet(&mut self, space_id: &str) {
        let should_update = self.active_sheet.as_ref().is_some_and(|s| {
            matches!(&s.payload, SheetPayload::SpaceAdmin { space_id: sid, .. } if sid == space_id)
        });
        if should_update {
            if let Some(payload) = self.build_space_admin_payload(space_id) {
                if let Some(active) = &mut self.active_sheet {
                    active.payload = payload;
                }
            }
        }
    }

    fn seed_demo_admin_if_needed(&mut self, space_id: &str, demo_client: &MockColaClient) {
        self.categories_by_space
            .entry(space_id.to_string())
            .or_insert_with(|| demo_client.seed_categories_for_space(space_id));
        self.roles_by_space
            .entry(space_id.to_string())
            .or_insert_with(|| demo_client.seed_roles_for_space(space_id));
        self.invitations_by_space
            .entry(space_id.to_string())
            .or_insert_with(|| demo_client.seed_invitations_for_space(space_id));
        self.bans_by_space
            .entry(space_id.to_string())
            .or_insert_with(|| demo_client.seed_bans_for_space(space_id));
        self.mod_log_by_space
            .entry(space_id.to_string())
            .or_insert_with(|| demo_client.seed_mod_log_for_space(space_id));
        self.applications_by_space
            .entry(space_id.to_string())
            .or_insert_with(|| demo_client.seed_applications_for_space(space_id));
    }

    fn remove_space_locally(&mut self, space_id: &str) -> Option<Space> {
        let removed_channels = self.channels_by_space.remove(space_id).unwrap_or_default();
        let removed_threads = self.threads_by_space.remove(space_id).unwrap_or_default();
        self.threads_cursor_by_space.remove(space_id);
        self.loading_more_threads_spaces.remove(space_id);
        self.members_by_space.remove(space_id);
        self.members_cursor_by_space.remove(space_id);
        self.loading_more_members_spaces.remove(space_id);
        for ch in removed_channels {
            self.unread_by_channel.remove(&ch.id);
            self.unread_divider_cursor_by_channel.remove(&ch.id);
            self.messages_by_channel.remove(&ch.id);
            self.next_cursor_by_channel.remove(&ch.id);
            self.typing_by_channel.remove(&ch.id);
        }
        for th in removed_threads {
            self.unread_by_channel.remove(&th.id);
            self.unread_divider_cursor_by_channel.remove(&th.id);
            self.messages_by_channel.remove(&th.id);
            self.next_cursor_by_channel.remove(&th.id);
            self.typing_by_channel.remove(&th.id);
        }
        self.spaces.retain(|s| s.id != space_id);

        if self.active_space_id == space_id {
            if let Some(next_space) = self.spaces.first().cloned() {
                self.active_space_id = next_space.id.clone();
                let next_ch = self
                    .channels_by_space
                    .get(&next_space.id)
                    .and_then(|chs| {
                        chs.iter()
                            .find(|c| c.kind == ChannelKind::Text)
                            .or_else(|| chs.first())
                            .map(|c| c.id.clone())
                    });
                if let Some(ch_id) = next_ch {
                    self.active_channel_id = ch_id.clone();
                    self.messages = self
                        .messages_by_channel
                        .get(&ch_id)
                        .cloned()
                        .unwrap_or_default();
                    self.is_loading_messages = self.messages.is_empty();
                    return None;
                } else {
                    self.active_channel_id.clear();
                    self.messages.clear();
                    self.is_loading_messages = true;
                    return Some(next_space);
                }
            } else {
                self.active_space_id.clear();
                self.active_channel_id.clear();
                self.messages.clear();
                self.is_loading_messages = false;
            }
        }
        None
    }

    fn present_account_sheet(&mut self) {
        self.sheet_seq += 1;
        let id = format!("sheet-account-{}", self.sheet_seq);
        let payload = self.build_account_payload();
        let detent = SheetDetent::Large;
        self.active_sheet = Some(ActiveSheetSnapshot {
            id: id.clone(),
            detent,
            payload: payload.clone(),
        });
        self.pending_actions.push(UiAction::TriggerHaptic {
            kind: HapticKind::Selection,
        });
        self.pending_actions.push(UiAction::PresentSheet {
            id,
            detent,
            payload,
        });
    }

    fn present_edit_profile_sheet(&mut self) {
        self.profile_save_error = None;
        self.is_saving_profile = false;
        self.sheet_seq += 1;
        let id = format!("sheet-edit-profile-{}", self.sheet_seq);
        let payload = self.build_edit_profile_payload();
        let detent = SheetDetent::Large;
        self.active_sheet = Some(ActiveSheetSnapshot {
            id: id.clone(),
            detent,
            payload: payload.clone(),
        });
        self.pending_actions.push(UiAction::TriggerHaptic {
            kind: HapticKind::Selection,
        });
        self.pending_actions.push(UiAction::PresentSheet {
            id,
            detent,
            payload,
        });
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
        let mut muted_space_ids: Vec<String> = self.muted_spaces.iter().cloned().collect();
        muted_space_ids.sort();
        let mut muted_channel_ids: Vec<String> = self.muted_channels.iter().cloned().collect();
        muted_channel_ids.sort();
        let last_channel_by_space: BTreeMap<String, String> = self
            .last_channel_by_space
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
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
        }
    }

    fn apply_live_sync_update(
        &mut self,
        update: LiveSyncUpdate,
        demo_client: &MockColaClient,
        local_store: &Arc<dyn LocalStore>,
    ) -> LiveSyncOutcome {
        let mut out = LiveSyncOutcome::default();
        let my_did = self.session.did().to_string();

        match update {
            LiveSyncUpdate::Connected | LiveSyncUpdate::Disconnected(_) => {}
            LiveSyncUpdate::MessageCreated {
                channel_id,
                message,
            } => {
                if self.active_channel_id == channel_id
                    && !self.messages.iter().any(|m| m.id == message.id)
                {
                    let has_missing = collect_message_emoji_uris(std::slice::from_ref(&message))
                        .into_iter()
                        .any(|u| !self.emoji_registry.contains_key(&u));
                    if has_missing {
                        out.missing_emoji_msgs.push(message.clone());
                    }
                    let matched_local_id = if message.author_did == my_did {
                        self.outgoing_messages
                            .iter()
                            .find(|(_, rec)| {
                                rec.channel_id == channel_id
                                    && rec.state == DeliveryStateModel::Sending
                                    && rec.text == message.text
                            })
                            .map(|(k, _)| k.clone())
                    } else {
                        None
                    };
                    if let Some(local_id) = matched_local_id {
                        self.outgoing_messages.remove(&local_id);
                        if let Some(slot) = self.messages.iter_mut().find(|m| m.id == local_id) {
                            *slot = message.clone();
                        } else {
                            self.messages.push(message.clone());
                        }
                        if let Some(cached) = self.messages_by_channel.get_mut(&channel_id) {
                            if let Some(slot) = cached.iter_mut().find(|m| m.id == local_id) {
                                *slot = message.clone();
                            }
                        }
                    } else {
                        self.messages.push(message.clone());
                        if let Some(cached) = self.messages_by_channel.get_mut(&channel_id) {
                            if !cached.iter().any(|m| m.id == message.id) {
                                cached.push(message.clone());
                            }
                        }
                    }
                    if let Some(list) = self.typing_by_channel.get_mut(&channel_id) {
                        list.retain(|(d, _)| d != &message.author_did);
                    }
                    if self.near_bottom && message.author_did != my_did {
                        if let Some(job) = self.mark_channel_read(&channel_id) {
                            out.follow_up_jobs.push(job);
                        }
                    }
                    self.scroll_to_bottom_seq += 1;
                    self.commit_snapshot();
                    out.changed = true;
                    out.needs_media = true;
                } else if self.active_channel_id != channel_id && message.author_did != my_did {
                    let mentions_me = message.facets.iter().any(|f| {
                        f.features.iter().any(|feat| {
                            matches!(feat, FacetFeature::Mention { did } if did == &my_did)
                        })
                    });
                    if let Some(cached) = self.messages_by_channel.get_mut(&channel_id) {
                        if !cached.iter().any(|m| m.id == message.id) {
                            cached.push(message.clone());
                        }
                    }
                    let entry = self
                        .unread_by_channel
                        .entry(channel_id)
                        .or_insert_with(|| UnreadStatus {
                            channel_id: message.channel_id.clone(),
                            has_unread: false,
                            unread_mentions: 0,
                            cursor: None,
                        });
                    entry.has_unread = true;
                    if mentions_me {
                        entry.unread_mentions = entry.unread_mentions.saturating_add(1);
                    }
                    self.commit_snapshot();
                    out.changed = true;
                }
            }
            LiveSyncUpdate::MessageUpdated {
                channel_id,
                message,
            } => {
                let mut matched_active = false;
                if let Some(cached) = self.messages_by_channel.get_mut(&channel_id) {
                    if let Some(slot) = cached.iter_mut().find(|m| m.id == message.id) {
                        *slot = message.clone();
                    }
                }
                if self.active_channel_id == channel_id {
                    let has_missing = collect_message_emoji_uris(std::slice::from_ref(&message))
                        .into_iter()
                        .any(|u| !self.emoji_registry.contains_key(&u));
                    if let Some(slot) = self.messages.iter_mut().find(|m| m.id == message.id) {
                        if has_missing {
                            out.missing_emoji_msgs.push(message.clone());
                        }
                        *slot = message.clone();
                        self.refresh_open_message_sheet(&message.id);
                        self.commit_snapshot();
                        out.changed = true;
                        out.needs_media = true;
                        matched_active = true;
                    }
                }
                let _ = matched_active;
            }
            LiveSyncUpdate::MessageDeleted { channel_id, rkey } => {
                if let Some(cached) = self.messages_by_channel.get_mut(&channel_id) {
                    cached.retain(|m| m.id != rkey);
                }
                if self.active_channel_id == channel_id {
                    let before = self.messages.len();
                    self.messages.retain(|m| m.id != rkey);
                    if self.messages.len() != before {
                        self.commit_snapshot();
                        out.changed = true;
                    }
                }
            }
            LiveSyncUpdate::ReactionChanged {
                channel_id,
                target_rkey,
                emoji,
                added,
                actor_did,
            } => {
                let custom = if added {
                    resolve_custom_emoji_by_shortcode(&self.emoji_registry, &emoji)
                } else {
                    None
                };
                let is_me = !my_did.is_empty() && actor_did == my_did;
                let apply_to_msg = |msg: &mut Message| -> bool {
                    if let Some(rx) = msg.reactions.iter_mut().find(|r| r.emoji == emoji) {
                        if added {
                            if !actor_did.is_empty() && rx.reactors.iter().any(|d| d == &actor_did)
                            {
                                if is_me && !rx.reacted_by_me {
                                    rx.reacted_by_me = true;
                                    return true;
                                }
                                return false;
                            }
                            rx.count += 1;
                            if is_me {
                                rx.reacted_by_me = true;
                            }
                            if !actor_did.is_empty() {
                                rx.reactors.push(actor_did.clone());
                            }
                            true
                        } else {
                            let had_actor =
                                !actor_did.is_empty() && rx.reactors.iter().any(|d| d == &actor_did);
                            if is_me && !rx.reacted_by_me && !had_actor {
                                return false;
                            }
                            if !is_me && !actor_did.is_empty() && !had_actor {
                                return false;
                            }
                            rx.count = rx.count.saturating_sub(1);
                            if is_me {
                                rx.reacted_by_me = false;
                            }
                            if !actor_did.is_empty() {
                                rx.reactors.retain(|d| d != &actor_did);
                            }
                            msg.reactions.retain(|r| r.count > 0);
                            true
                        }
                    } else if added {
                        let reactors = if actor_did.is_empty() {
                            Vec::new()
                        } else {
                            vec![actor_did.clone()]
                        };
                        msg.reactions.push(cola_core::Reaction {
                            emoji: emoji.clone(),
                            count: 1,
                            reacted_by_me: is_me,
                            custom_emoji_uri: custom.as_ref().map(|(u, _)| u.clone()),
                            custom_emoji_cid: custom.as_ref().and_then(|(_, c)| c.clone()),
                            reactors,
                            bridged_reactors: Vec::new(),
                        });
                        true
                    } else {
                        false
                    }
                };
                if let Some(cached) = self.messages_by_channel.get_mut(&channel_id) {
                    if let Some(msg) = cached.iter_mut().find(|m| m.id == target_rkey) {
                        let _ = apply_to_msg(msg);
                    }
                }
                if self.active_channel_id == channel_id {
                    if let Some(msg) = self.messages.iter_mut().find(|m| m.id == target_rkey) {
                        if apply_to_msg(msg) {
                            self.refresh_open_message_sheet(&target_rkey);
                            self.commit_snapshot();
                            out.changed = true;
                        }
                    }
                }
            }
            LiveSyncUpdate::ThreadUpserted { space_id, thread } => {
                let entry = self.threads_by_space.entry(space_id).or_default();
                if let Some(slot) = entry.iter_mut().find(|t| t.id == thread.id) {
                    *slot = thread;
                } else {
                    entry.insert(0, thread);
                }
                self.refresh_open_channel_sheet();
                self.commit_snapshot();
                out.changed = true;
            }
            LiveSyncUpdate::ThreadDeleted {
                space_id,
                thread_id,
            } => {
                let parent_ch = self
                    .threads_by_space
                    .get(&space_id)
                    .and_then(|list| list.iter().find(|t| t.id == thread_id))
                    .map(|t| t.channel_id.clone());
                if let Some(list) = self.threads_by_space.get_mut(&space_id) {
                    list.retain(|t| t.id != thread_id);
                }
                if self.active_channel_id == thread_id {
                    let fallback = parent_ch.or_else(|| {
                        self.channels_by_space
                            .get(&space_id)
                            .and_then(|chs| chs.first())
                            .map(|c| c.id.clone())
                    });
                    if let Some(target_ch) = fallback {
                        self.switch_to_channel(
                            space_id,
                            target_ch.clone(),
                            demo_client,
                            local_store,
                        );
                        out.switch_live_channel = Some(target_ch);
                    }
                    self.feed_banner = Some("Thread was deleted".to_string());
                }
                self.commit_snapshot();
                out.changed = true;
            }
            LiveSyncUpdate::ThreadActivity {
                space_id,
                thread_id,
                last_activity_at,
            } => {
                let is_viewing = self.active_channel_id == thread_id;
                if let Some(list) = self.threads_by_space.get_mut(&space_id) {
                    if let Some(t) = list.iter_mut().find(|t| t.id == thread_id) {
                        if !last_activity_at.is_empty() {
                            t.last_activity_at = last_activity_at;
                        }
                        t.message_count = t.message_count.saturating_add(1);
                        if !is_viewing {
                            t.has_unread = true;
                        }
                        self.commit_snapshot();
                        out.changed = true;
                    }
                }
            }
            LiveSyncUpdate::Typing { channel_id, did } => {
                if did != my_did && !did.is_empty() {
                    let now = std::time::Instant::now();
                    let entry = self
                        .typing_by_channel
                        .entry(channel_id.clone())
                        .or_default();
                    entry.retain(|(d, ts)| d != &did && ts.elapsed() < Duration::from_secs(6));
                    entry.push((did, now));
                    if self.active_channel_id == channel_id {
                        self.commit_snapshot();
                        out.changed = true;
                    }
                    out.typing_prune_channel = Some(channel_id);
                }
            }
            LiveSyncUpdate::PresenceChanged {
                did,
                online_state,
                status_text,
                status_emoji,
            } => {
                let mut any = false;
                for list in self.members_by_space.values_mut() {
                    for m in list.iter_mut() {
                        if m.did == did && m.online_state != online_state {
                            m.online_state = online_state.clone();
                            any = true;
                        }
                    }
                }
                if let Some(cached) = self.profile_cache.get_mut(&did) {
                    cached.online_state = online_state.clone();
                    cached.status_text = status_text.clone();
                    cached.status_emoji = status_emoji.clone();
                    any = true;
                }
                if did == my_did {
                    let cur_name = self.session.display_name().to_string();
                    let cur_bio = self.session.description().to_string();
                    let cur_pronouns = self.session.pronouns().to_string();
                    let cur_accent = self.session.accent_color().map(str::to_string);
                    let cur_banner = self.session.banner_color().map(str::to_string);
                    let cur_sync = self.session.sync_bluesky();
                    let cur_avatar = self.session.avatar_url().map(str::to_string);
                    self.apply_session_profile_fields(
                        cur_name,
                        cur_bio,
                        cur_pronouns,
                        cur_accent,
                        cur_banner,
                        cur_sync,
                        cur_avatar,
                        false,
                        online_state,
                        status_text,
                        status_emoji,
                    );
                    any = true;
                }
                if any {
                    self.refresh_open_profile_sheets();
                    self.commit_snapshot();
                    out.changed = true;
                }
            }
            LiveSyncUpdate::ReadCursorUpdated { space_id, cursors } => {
                let mut any = false;
                let mut matched_ids: Vec<(String, String)> = Vec::new();
                if let Some(chs) = self.channels_by_space.get(&space_id) {
                    for (rkey, cur) in &cursors {
                        if let Some(c) = chs
                            .iter()
                            .find(|c| channel_space_key(&c.id) == rkey.as_str())
                        {
                            matched_ids.push((c.id.clone(), cur.clone()));
                        }
                    }
                }
                if let Some(ths) = self.threads_by_space.get(&space_id) {
                    for (rkey, cur) in &cursors {
                        if let Some(t) = ths
                            .iter()
                            .find(|t| channel_space_key(&t.id) == rkey.as_str())
                        {
                            matched_ids.push((t.id.clone(), cur.clone()));
                        }
                    }
                }
                for (ch_id, cur) in matched_ids {
                    let entry = self
                        .unread_by_channel
                        .entry(ch_id.clone())
                        .or_insert_with(|| UnreadStatus {
                            channel_id: ch_id,
                            has_unread: false,
                            unread_mentions: 0,
                            cursor: None,
                        });
                    entry.has_unread = false;
                    entry.unread_mentions = 0;
                    entry.cursor = Some(cur);
                    any = true;
                }
                if any {
                    self.commit_snapshot();
                    out.changed = true;
                }
            }
            LiveSyncUpdate::CommunityUpserted { mut space } => {
                let space_id = space.id.clone();
                if let Some(existing) = self.spaces.iter_mut().find(|s| s.id == space_id) {
                    if space.managing_app.is_empty() {
                        space.managing_app = existing.managing_app.clone();
                    }
                    *existing = space;
                } else {
                    self.spaces.push(space);
                    out.update_subscribed_communities = Some(
                        self.spaces
                            .iter()
                            .map(|s| s.id.clone())
                            .collect(),
                    );
                }
                self.refresh_open_admin_sheet(&space_id);
                self.commit_snapshot();
                out.workspace_cache_to_save = Some(self.to_workspace_cache());
                out.changed = true;
                out.needs_media = true;
            }
            LiveSyncUpdate::CommunityDeleted { space_id } => {
                let next_space = self.remove_space_locally(&space_id);
                let next_ch = self.active_channel_id.clone();
                out.update_subscribed_communities = Some(
                    self.spaces
                        .iter()
                        .map(|s| s.id.clone())
                        .collect(),
                );
                if let Some(sp) = next_space {
                    out.follow_up_jobs.push(BgJob::LoadSpace { space: sp });
                } else if !next_ch.is_empty() {
                    out.switch_live_channel = Some(next_ch);
                }
                self.commit_snapshot();
                out.workspace_cache_to_save = Some(self.to_workspace_cache());
                out.changed = true;
            }
            LiveSyncUpdate::ChannelUpserted {
                space_id,
                mut channel,
            } => {
                let cat_name = channel.category_id.as_ref().and_then(|rkey| {
                    self.categories_by_space
                        .get(&space_id)
                        .and_then(|cats| cats.iter().find(|c| &c.rkey == rkey))
                        .map(|c| c.name.clone())
                });
                let entry = self.channels_by_space.entry(space_id.clone()).or_default();
                if let Some(existing) = entry.iter_mut().find(|c| c.id == channel.id) {
                    if channel.position == 0 && existing.position != 0 {
                        channel.position = existing.position;
                    }
                    if existing.category_id == channel.category_id {
                        channel.category_order = existing.category_order;
                    }
                    channel.category_name = cat_name.or_else(|| existing.category_name.clone());
                    *existing = channel;
                } else {
                    channel.category_name = cat_name;
                    entry.push(channel);
                }
                if !self.admin_busy {
                    if let Some(sp) = self.spaces.iter().find(|s| s.id == space_id).cloned() {
                        out.follow_up_jobs
                            .push(BgJob::RefreshSpaceStructure { space: sp });
                    }
                }
                self.refresh_open_channel_sheet();
                self.refresh_open_admin_sheet(&space_id);
                self.commit_snapshot();
                out.workspace_cache_to_save = Some(self.to_workspace_cache());
                out.changed = true;
            }
            LiveSyncUpdate::ChannelDeleted {
                space_id,
                channel_id,
            } => {
                if let Some(chs) = self.channels_by_space.get_mut(&space_id) {
                    chs.retain(|c| c.id != channel_id);
                }
                self.messages_by_channel.remove(&channel_id);
                self.unread_by_channel.remove(&channel_id);
                self.unread_divider_cursor_by_channel.remove(&channel_id);
                self.next_cursor_by_channel.remove(&channel_id);
                if self.active_channel_id == channel_id {
                    let fallback = self
                        .channels_by_space
                        .get(&space_id)
                        .and_then(|chs| {
                            chs.iter()
                                .find(|c| c.kind == ChannelKind::Text)
                                .or_else(|| chs.first())
                                .map(|c| c.id.clone())
                        });
                    if let Some(target_ch) = fallback {
                        self.switch_to_channel(
                            space_id.clone(),
                            target_ch.clone(),
                            demo_client,
                            local_store,
                        );
                        out.switch_live_channel = Some(target_ch);
                    } else {
                        self.active_channel_id.clear();
                        self.messages.clear();
                        self.is_loading_messages = false;
                    }
                    self.feed_banner = Some("Channel was deleted".to_string());
                }
                self.refresh_open_admin_sheet(&space_id);
                self.commit_snapshot();
                out.workspace_cache_to_save = Some(self.to_workspace_cache());
                out.changed = true;
            }
            LiveSyncUpdate::CategoryChanged {
                space_id,
                event,
                rkey,
                name,
                channels,
            } => {
                if event == "delete" {
                    if let Some(rk) = rkey {
                        if let Some(cats) = self.categories_by_space.get_mut(&space_id) {
                            cats.retain(|c| c.rkey != rk);
                        }
                        if let Some(chs) = self.channels_by_space.get_mut(&space_id) {
                            for ch in chs.iter_mut() {
                                if ch.category_id.as_deref() == Some(rk.as_str()) {
                                    ch.category_id = None;
                                    ch.category_name = None;
                                    ch.category_order = 0;
                                }
                            }
                        }
                    }
                } else if let Some(rk) = rkey {
                    let cat_name = name.unwrap_or_default();
                    let cats = self
                        .categories_by_space
                        .entry(space_id.clone())
                        .or_default();
                    let cat_order = if let Some(existing) = cats.iter_mut().find(|c| c.rkey == rk) {
                        if !cat_name.is_empty() {
                            existing.name = cat_name.clone();
                        }
                        existing.position
                    } else {
                        let next_pos = cats.len() as i32;
                        cats.push(SpaceCategory {
                            rkey: rk.clone(),
                            name: cat_name.clone(),
                            position: next_pos,
                        });
                        next_pos
                    };
                    if !channels.is_empty() && !self.admin_busy {
                        let chs = self.channels_by_space.entry(space_id.clone()).or_default();
                        for (idx, mut ch) in channels.into_iter().enumerate() {
                            ch.category_id = Some(rk.clone());
                            if !cat_name.is_empty() {
                                ch.category_name = Some(cat_name.clone());
                            }
                            ch.category_order = cat_order;
                            ch.position = idx as i32;
                            if let Some(existing) = chs.iter_mut().find(|c| c.id == ch.id) {
                                *existing = ch;
                            } else {
                                chs.push(ch);
                            }
                        }
                    } else if !cat_name.is_empty() {
                        if let Some(chs) = self.channels_by_space.get_mut(&space_id) {
                            for ch in chs.iter_mut() {
                                if ch.category_id.as_deref() == Some(rk.as_str()) {
                                    ch.category_name = Some(cat_name.clone());
                                }
                            }
                        }
                    }
                }
                if !self.admin_busy {
                    if let Some(sp) = self.spaces.iter().find(|s| s.id == space_id).cloned() {
                        out.follow_up_jobs
                            .push(BgJob::RefreshSpaceStructure { space: sp });
                    }
                }
                self.refresh_open_channel_sheet();
                self.refresh_open_admin_sheet(&space_id);
                self.commit_snapshot();
                out.workspace_cache_to_save = Some(self.to_workspace_cache());
                out.changed = true;
            }
            LiveSyncUpdate::RoleUpserted { space_id, role } => {
                let entry = self.roles_by_space.entry(space_id.clone()).or_default();
                if let Some(existing) = entry.iter_mut().find(|r| r.rkey == role.rkey) {
                    *existing = role;
                } else {
                    entry.push(role);
                }
                entry.sort_by(|a, b| b.position.cmp(&a.position));
                self.refresh_open_admin_sheet(&space_id);
                self.refresh_open_profile_sheets();
                self.commit_snapshot();
                out.changed = true;
            }
            LiveSyncUpdate::RoleDeleted { space_id, rkey } => {
                if let Some(roles) = self.roles_by_space.get_mut(&space_id) {
                    roles.retain(|r| r.rkey != rkey);
                }
                if let Some(members) = self.members_by_space.get_mut(&space_id) {
                    for m in members.iter_mut() {
                        m.roles.retain(|r| r != &rkey);
                    }
                }
                self.refresh_open_admin_sheet(&space_id);
                self.refresh_open_profile_sheets();
                self.commit_snapshot();
                out.changed = true;
            }
            LiveSyncUpdate::MemberChanged {
                space_id,
                event,
                member,
                subject_did,
            } => {
                if event == "leave" {
                    if let Some(did) = subject_did {
                        if did == my_did {
                            let next_space = self.remove_space_locally(&space_id);
                            let next_ch = self.active_channel_id.clone();
                            out.update_subscribed_communities = Some(
                                self.spaces.iter().map(|s| s.id.clone()).collect(),
                            );
                            if let Some(sp) = next_space {
                                out.follow_up_jobs.push(BgJob::LoadSpace { space: sp });
                            } else if !next_ch.is_empty() {
                                out.switch_live_channel = Some(next_ch);
                            }
                            out.workspace_cache_to_save = Some(self.to_workspace_cache());
                        } else {
                            if let Some(list) = self.members_by_space.get_mut(&space_id) {
                                let before = list.len();
                                list.retain(|m| m.did != did);
                                if list.len() != before {
                                    if let Some(sp) =
                                        self.spaces.iter_mut().find(|s| s.id == space_id)
                                    {
                                        sp.member_count = sp.member_count.saturating_sub(1);
                                    }
                                }
                            }
                            self.refresh_open_admin_sheet(&space_id);
                            self.refresh_open_profile_sheets();
                        }
                        self.commit_snapshot();
                        out.changed = true;
                    }
                } else if let Some(m) = member {
                    let list = self.members_by_space.entry(space_id.clone()).or_default();
                    if let Some(existing) = list.iter_mut().find(|x| x.did == m.did) {
                        *existing = m;
                    } else {
                        list.push(m);
                        if event == "join" {
                            if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == space_id) {
                                sp.member_count = sp.member_count.saturating_add(1);
                            }
                        }
                    }
                    self.refresh_open_admin_sheet(&space_id);
                    self.refresh_open_profile_sheets();
                    self.commit_snapshot();
                    out.changed = true;
                    out.needs_media = true;
                }
            }
            LiveSyncUpdate::ApplicationChanged {
                space_id,
                event,
                subject_did,
                application,
            } => {
                let list = self
                    .applications_by_space
                    .entry(space_id.clone())
                    .or_default();
                if event == "approve" {
                    list.retain(|a| a.did != subject_did);
                } else if let Some(app) = application {
                    if let Some(existing) = list.iter_mut().find(|a| a.did == app.did) {
                        *existing = app;
                    } else {
                        list.insert(0, app);
                    }
                } else if let Some(existing) = list.iter_mut().find(|a| a.did == subject_did) {
                    if event == "dismiss" {
                        existing.dismissed = true;
                    } else if event == "undismiss" {
                        existing.dismissed = false;
                    }
                }
                self.refresh_open_admin_sheet(&space_id);
                self.commit_snapshot();
                out.changed = true;
            }
            LiveSyncUpdate::InvitationChanged {
                space_id,
                event,
                code,
            } => {
                if event == "delete" {
                    if let Some(invs) = self.invitations_by_space.get_mut(&space_id) {
                        invs.retain(|i| i.code != code);
                    }
                    self.refresh_open_admin_sheet(&space_id);
                    self.commit_snapshot();
                    out.changed = true;
                } else if event == "create" {
                    let admin_open = self.active_sheet.as_ref().is_some_and(|s| {
                        matches!(&s.payload, SheetPayload::SpaceAdmin { space_id: sid, .. } if sid == &space_id)
                    });
                    if admin_open {
                        if let Some(sp) = self.spaces.iter().find(|s| s.id == space_id).cloned() {
                            out.follow_up_jobs
                                .push(BgJob::RefreshInvitations { space: sp });
                        }
                    }
                }
            }
            LiveSyncUpdate::ModerationLogged { space_id, entry } => {
                let needs_bans_refresh = (entry.action == "ban" || entry.action == "unban")
                    && self.active_sheet.as_ref().is_some_and(|s| {
                        matches!(&s.payload, SheetPayload::SpaceAdmin { space_id: sid, .. } if sid == &space_id)
                    });
                let list = self.mod_log_by_space.entry(space_id.clone()).or_default();
                if !list.iter().any(|e| e.rkey == entry.rkey) {
                    list.insert(0, entry);
                    if needs_bans_refresh {
                        if let Some(sp) = self.spaces.iter().find(|s| s.id == space_id).cloned() {
                            out.follow_up_jobs.push(BgJob::RefreshBans { space: sp });
                        }
                    }
                    self.refresh_open_admin_sheet(&space_id);
                    self.commit_snapshot();
                    out.changed = true;
                }
            }
            LiveSyncUpdate::NotificationReceived { notification } => {
                if !self.notifications.iter().any(|n| n.id == notification.id) {
                    if notification.seen_at.is_none() {
                        self.unread_notifications = self.unread_notifications.saturating_add(1);
                    }
                    self.notifications.insert(0, notification);
                    self.commit_snapshot();
                    out.changed = true;
                    out.needs_media = true;
                }
            }
            LiveSyncUpdate::NotificationsSeen {
                seen_at,
                cleared_at,
                unread,
                channel_id,
            } => {
                self.unread_notifications = unread;
                if let Some(ts) = cleared_at.filter(|s| !s.is_empty()) {
                    self.notifications
                        .retain(|n| n.indexed_at.as_str() > ts.as_str());
                } else if let Some(ts) = seen_at.filter(|s| !s.is_empty()) {
                    for n in &mut self.notifications {
                        let ch_matches = channel_id
                            .as_deref()
                            .is_none_or(|cid| n.channel_id == cid);
                        if ch_matches && n.seen_at.is_none() && n.indexed_at.as_str() <= ts.as_str()
                        {
                            n.seen_at = Some(ts.clone());
                        }
                    }
                }
                self.commit_snapshot();
                out.changed = true;
            }
            LiveSyncUpdate::EmojiCatalogUpdated { owner_did, catalog } => {
                let mut uris = Vec::with_capacity(catalog.emojis.len());
                for em in catalog.emojis {
                    uris.push(em.uri.clone());
                    self.emoji_registry.insert(em.uri.clone(), em);
                }
                self.space_emoji_uris.insert(owner_did.clone(), uris);
                self.space_packs.insert(owner_did, catalog.packs);
                self.invalidate_emoji_cache();
                self.refresh_open_sheet_media_paths();
                self.commit_snapshot();
                out.changed = true;
                out.needs_media = true;
            }
            LiveSyncUpdate::EmojiLibraryUpdated { library } => {
                self.own_packs = library.own.packs;
                self.followed_pack_views = library.followed_packs.clone();
                self.followed_packs.clear();
                for pack in &library.followed_packs {
                    if let Some(fk) = &pack.follow_rkey {
                        self.followed_packs.insert(pack.uri.clone(), fk.clone());
                    }
                }
                self.library_emoji_uris.clear();
                for em in library
                    .own
                    .emojis
                    .into_iter()
                    .chain(library.followed_emojis)
                {
                    if !self.library_emoji_uris.contains(&em.uri) {
                        self.library_emoji_uris.push(em.uri.clone());
                    }
                    self.emoji_registry.insert(em.uri.clone(), em);
                }
                self.invalidate_emoji_cache();
                self.refresh_open_sheet_media_paths();
                self.commit_snapshot();
                out.changed = true;
                out.needs_media = true;
            }
            LiveSyncUpdate::HistoryImported { channel_id } => {
                if self.active_channel_id == channel_id {
                    if let Some(sp) = self.active_space().cloned() {
                        out.follow_up_jobs.push(BgJob::RefreshChannelSilent {
                            space: sp,
                            channel_id,
                        });
                    }
                }
            }
            LiveSyncUpdate::PreferencesUpdated { preferences } => {
                self.apply_actor_preferences(preferences);
                self.commit_snapshot();
                out.workspace_cache_to_save = Some(self.to_workspace_cache());
                out.changed = true;
            }
            LiveSyncUpdate::WriteStateChanged { mode } => {
                const READ_ONLY_BANNER: &str = "AppView is currently read-only";
                if mode == "readOnly" {
                    if self.feed_banner.as_deref() != Some(READ_ONLY_BANNER) {
                        self.feed_banner = Some(READ_ONLY_BANNER.to_string());
                        self.commit_snapshot();
                        out.changed = true;
                    }
                } else if self.feed_banner.as_deref() == Some(READ_ONLY_BANNER) {
                    self.feed_banner = None;
                    self.commit_snapshot();
                    out.changed = true;
                }
            }
            LiveSyncUpdate::RateLimited {
                space_id: _,
                collection: _,
                rkey,
                scope,
                window_ms,
                limit,
            } => {
                let secs = (window_ms / 1000).max(1);
                let msg = format!("Rate limited ({limit} per {secs}s in {scope})");
                if let Some((_, rec)) = self
                    .outgoing_messages
                    .iter_mut()
                    .find(|(id, _)| *id == &rkey)
                {
                    rec.state = DeliveryStateModel::Failed;
                    rec.error = Some(msg.clone());
                }
                self.feed_banner = Some(msg);
                self.commit_snapshot();
                out.changed = true;
            }
            LiveSyncUpdate::ServerError { error, message } => {
                if matches!(error.as_str(), "ReadOnly" | "RateLimited" | "Forbidden") {
                    let banner = match message {
                        Some(m) => format!("{error}: {m}"),
                        None => error,
                    };
                    self.feed_banner = Some(banner);
                    self.commit_snapshot();
                    out.changed = true;
                }
            }
        }
        out
    }

    fn apply_actor_preferences(&mut self, prefs: ActorPreferences) {
        self.muted_spaces = prefs.muted_spaces.into_iter().collect();
        self.muted_channels = prefs.muted_channels.into_iter().collect();
        if !prefs.community_order.is_empty() {
            self.spaces.sort_by_key(|s| {
                prefs
                    .community_order
                    .iter()
                    .position(|id| id == &s.id)
                    .unwrap_or(usize::MAX)
            });
        }
        self.refresh_open_channel_sheet();
        let active_sid = self.active_space_id.clone();
        if !active_sid.is_empty() {
            self.refresh_open_admin_sheet(&active_sid);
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

    /// Return cached media immediately if available, or enqueue a background fetch that
    /// refreshes the snapshot and wakes GPUI + native hosts when ready.
    pub fn request_media(self: &Arc<Self>, url: &str) -> Option<CachedMedia> {
        if let Some(hit) = self.media_cache.get(url) {
            return Some(hit);
        }
        let store = Arc::clone(self);
        self.media_cache.fetch_if_needed(
            url.to_string(),
            Arc::new(move || {
                {
                    let mut state = store.inner.lock();
                    state.refresh_open_sheet_media_paths();
                    state.commit_snapshot();
                }
                store.wake_both();
            }),
        );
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

        push_unique(state.session.avatar_url());
        for s in &state.spaces {
            push_unique(s.icon_url.as_deref());
            push_unique(s.banner_url.as_deref());
        }
        for m in &state.messages {
            push_unique(m.author.avatar_url.as_deref());
            if let Some(r) = &m.reply_to {
                push_unique(r.author_avatar_url.as_deref());
            }
            if let Some(att) = &m.attachment {
                if att.kind == AttachmentKind::Image {
                    push_unique(att.preview_url.as_deref().or(att.url.as_deref()));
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
        let store = Arc::clone(self);
        let on_loaded: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            {
                let mut state = store.inner.lock();
                state.refresh_open_sheet_media_paths();
                state.commit_snapshot();
            }
            store.wake_both();
        });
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

    /// Handle an event sent from the native host shell.
    pub fn dispatch_host_event(self: &Arc<Self>, event: HostEvent) -> BridgeUpdate {
        let mut notify_gpui = false;
        let mut persist_snapshot: Option<(String, Vec<Message>)> = None;
        let mut draft_to_save: Option<(String, String)> = None;
        let mut flush_draft = false;
        let mut workspace_cache_to_save: Option<WorkspaceCache> = None;
        let mut bg_job: Option<BgJob> = None;
        let mut extra_bg_jobs: Vec<BgJob> = Vec::new();

        let update = {
            let mut state = self.inner.lock();
            match event {
                HostEvent::SafeAreaChanged {
                    top,
                    bottom,
                    left,
                    right,
                } => {
                    let prev = state.insets;
                    state.insets.safe_top = top.max(0.0);
                    state.insets.safe_bottom = bottom.max(0.0);
                    state.insets.left = left.max(0.0);
                    state.insets.right = right.max(0.0);
                    state.recompute_insets();
                    if insets_changed(&prev, &state.insets) {
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::KeyboardInsetChanged {
                    height,
                    animation_duration_ms,
                } => {
                    let prev_kb = state.insets.keyboard_height;
                    let prev = state.insets;
                    state.insets.keyboard_height = height.max(0.0);
                    state.insets.keyboard_animation_ms = animation_duration_ms;
                    state.recompute_insets();
                    if state.insets.keyboard_height > prev_kb + 0.5 && state.near_bottom {
                        state.scroll_to_bottom_seq += 1;
                    }
                    if insets_changed(&prev, &state.insets)
                        || state.insets.keyboard_animation_ms != prev.keyboard_animation_ms
                    {
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::ComposerHeightChanged { height } => {
                    let prev = state.insets;
                    state.insets.composer_height = height.max(0.0);
                    state.recompute_insets();
                    if insets_changed(&prev, &state.insets) {
                        if state.near_bottom
                            && state.insets.composer_height > prev.composer_height + 0.5
                        {
                            state.scroll_to_bottom_seq += 1;
                        }
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::TopChromeHeightChanged { height } => {
                    let prev = state.insets;
                    state.insets.top_chrome_height = height.max(0.0);
                    state.recompute_insets();
                    if insets_changed(&prev, &state.insets) {
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::StartOAuthLogin {
                    handle,
                    appview_url,
                } => {
                    let av = if appview_url.trim().is_empty() {
                        DEFAULT_APPVIEW_URL.to_string()
                    } else {
                        appview_url.trim().trim_end_matches('/').to_string()
                    };
                    state.appview_url = av.clone();
                    state.auth_method = AuthMethodLabel::OAuth;
                    state.auth_error = None;
                    state.auth_status = AuthStatus::SigningIn {
                        stage: "Resolving ATProto handle & PDS…".to_string(),
                    };
                    state.commit_snapshot();
                    notify_gpui = true;
                    bg_job = Some(BgJob::StartOAuth {
                        handle,
                        appview_url: av,
                    });
                }
                HostEvent::AuthCallbackReceived { url } => {
                    if let Some(pending) = state.pending_oauth.take() {
                        state.auth_error = None;
                        state.auth_status = AuthStatus::SigningIn {
                            stage: "Completing DPoP token exchange…".to_string(),
                        };
                        state.commit_snapshot();
                        notify_gpui = true;
                        bg_job = Some(BgJob::CompleteOAuth { pending, url });
                    }
                }
                HostEvent::AuthCancelled => {
                    state.pending_oauth = None;
                    state.auth_status = AuthStatus::SignedOut;
                    state.auth_error = Some("Sign-in cancelled.".to_string());
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::LoginWithAppPassword {
                    identifier,
                    app_password,
                    pds_url,
                    appview_url,
                } => {
                    let av = if appview_url.trim().is_empty() {
                        DEFAULT_APPVIEW_URL.to_string()
                    } else {
                        appview_url.trim().trim_end_matches('/').to_string()
                    };
                    state.appview_url = av.clone();
                    state.auth_method = AuthMethodLabel::AppPassword;
                    state.auth_error = None;
                    state.auth_status = AuthStatus::SigningIn {
                        stage: "Signing in to PDS…".to_string(),
                    };
                    state.commit_snapshot();
                    notify_gpui = true;
                    bg_job = Some(BgJob::LoginAppPassword {
                        identifier,
                        app_password,
                        pds_url,
                        appview_url: av,
                    });
                }
                HostEvent::EnterDemoMode => {
                    state.load_demo_workspace(&self.demo_client);
                    state.pending_actions.push(UiAction::TriggerHaptic {
                        kind: HapticKind::LightImpact,
                    });
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::SignOut => {
                    flush_draft = true;
                    state.reset_signed_out();
                    state.pending_actions.push(UiAction::TriggerHaptic {
                        kind: HapticKind::MediumImpact,
                    });
                    state.commit_snapshot();
                    notify_gpui = true;
                    bg_job = Some(BgJob::SignOut);
                }
                HostEvent::ReorderSpaces { space_ids } => {
                    let mut reordered: Vec<Space> = Vec::with_capacity(state.spaces.len());
                    let mut remaining = std::mem::take(&mut state.spaces);
                    for id in space_ids {
                        if let Some(pos) = remaining.iter().position(|s| s.id == id) {
                            reordered.push(remaining.remove(pos));
                        }
                    }
                    reordered.append(&mut remaining);
                    state.spaces = reordered;
                    if state.auth_status == AuthStatus::SignedIn {
                        let order: Vec<String> = state.spaces.iter().map(|s| s.id.clone()).collect();
                        bg_job = Some(BgJob::SetCommunityOrder { order });
                    }
                    state.commit_snapshot();
                    workspace_cache_to_save = Some(state.to_workspace_cache());
                    notify_gpui = true;
                }
                HostEvent::SpaceSelected { space_id } => {
                    if state.active_space_id != space_id {
                        if !state.active_space_id.is_empty() && !state.active_channel_id.is_empty() {
                            let prev_sp = state.active_space_id.clone();
                            let prev_ch = state.active_channel_id.clone();
                            state.last_channel_by_space.insert(prev_sp, prev_ch);
                        }
                        if !state.active_channel_id.is_empty() && !state.messages.is_empty() {
                            let prev_ch = state.active_channel_id.clone();
                            let prev_msgs = state.messages.clone();
                            state.cache_channel_messages(prev_ch, prev_msgs);
                        }
                        state.active_space_id = space_id.clone();
                        state.reply_target = None;
                        state.editing_target = None;
                        state.pending_attachments.clear();
                        state.draft_revision += 1;
                        if state.auth_status == AuthStatus::Demo {
                            let target_ch = state
                                .preferred_channel_for_space(&space_id)
                                .unwrap_or_default();
                            state.active_channel_id = target_ch.clone();
                            if !target_ch.is_empty() {
                                state
                                    .last_channel_by_space
                                    .insert(space_id.clone(), target_ch.clone());
                            }
                            if !state.channel_drafts.contains_key(&target_ch) {
                                if let Ok(Some(saved)) = self.local_store.load_draft(&target_ch) {
                                    state.channel_drafts.insert(target_ch.clone(), saved);
                                }
                            }
                            state.messages = state
                                .messages_by_channel
                                .get(&target_ch)
                                .cloned()
                                .filter(|m| !m.is_empty())
                                .unwrap_or_else(|| {
                                    self.demo_client.seed_messages_for_channel(&target_ch)
                                });
                            state.scroll_to_bottom_seq += 1;
                            state.commit_snapshot();
                            workspace_cache_to_save = Some(state.to_workspace_cache());
                            notify_gpui = true;
                        } else if let Some(space) =
                            state.spaces.iter().find(|s| s.id == space_id).cloned()
                        {
                            let cached_target_ch = state.preferred_channel_for_space(&space_id);
                            if let Some(ch_id) = cached_target_ch {
                                let cached_msgs = state
                                    .messages_by_channel
                                    .get(&ch_id)
                                    .cloned()
                                    .or_else(|| {
                                        let disk = self
                                            .local_store
                                            .load_messages(&ch_id)
                                            .unwrap_or_default();
                                        if disk.is_empty() {
                                            None
                                        } else {
                                            Some(disk)
                                        }
                                    });
                                state.active_channel_id = ch_id.clone();
                                state
                                    .last_channel_by_space
                                    .insert(space_id.clone(), ch_id.clone());
                                if let Some(msgs) = cached_msgs {
                                    state.cache_channel_messages(ch_id, msgs.clone());
                                    state.messages = msgs;
                                    state.is_loading_messages = false;
                                    state.scroll_to_bottom_seq += 1;
                                } else {
                                    state.messages.clear();
                                    state.is_loading_messages = true;
                                }
                            } else {
                                state.is_loading_messages = true;
                                state.messages.clear();
                            }
                            state.feed_banner = None;
                            state.commit_snapshot();
                            workspace_cache_to_save = Some(state.to_workspace_cache());
                            notify_gpui = true;
                            bg_job = Some(BgJob::LoadSpace { space });
                        }
                    }
                }
                HostEvent::ChannelSelected {
                    space_id,
                    channel_id,
                } => {
                    bg_job = state.switch_to_channel(
                        space_id,
                        channel_id,
                        &self.demo_client,
                        &self.local_store,
                    );
                    workspace_cache_to_save = Some(state.to_workspace_cache());
                    notify_gpui = true;
                }
                HostEvent::ThreadSelected {
                    space_id,
                    thread_id,
                } => {
                    bg_job = state.switch_to_channel(
                        space_id,
                        thread_id,
                        &self.demo_client,
                        &self.local_store,
                    );
                    workspace_cache_to_save = Some(state.to_workspace_cache());
                    notify_gpui = true;
                }
                HostEvent::CloseThread => {
                    if let Some(parent) = state
                        .active_thread()
                        .map(|t| (t.space_id.clone(), t.channel_id.clone()))
                    {
                        bg_job = state.switch_to_channel(
                            parent.0,
                            parent.1,
                            &self.demo_client,
                            &self.local_store,
                        );
                        workspace_cache_to_save = Some(state.to_workspace_cache());
                        notify_gpui = true;
                    }
                }
                HostEvent::CreateThread {
                    channel_id,
                    name,
                    anchor_message_id,
                } => {
                    let sheet_to_dismiss = state.active_sheet.as_ref().map(|s| s.id.clone());
                    bg_job = state.start_create_thread(
                        channel_id,
                        name,
                        anchor_message_id,
                        sheet_to_dismiss,
                        &self.demo_client,
                        &self.local_store,
                    );
                    notify_gpui = true;
                }
                HostEvent::ToggleFollowThread { thread_id } => {
                    if let Some(job) = state.toggle_follow_thread(&thread_id) {
                        bg_job = Some(job);
                    }
                    notify_gpui = true;
                }
                HostEvent::LoadMoreMembers => {
                    if state.auth_status == AuthStatus::SignedIn {
                        if let Some(space) = state.active_space().cloned() {
                            if !state.loading_more_members_spaces.contains(&space.id) {
                                if let Some(cursor) = state
                                    .members_cursor_by_space
                                    .get(&space.id)
                                    .cloned()
                                    .flatten()
                                {
                                    state.loading_more_members_spaces.insert(space.id.clone());
                                    state.commit_snapshot();
                                    notify_gpui = true;
                                    bg_job = Some(BgJob::LoadMoreMembers { space, cursor });
                                }
                            }
                        }
                    }
                }
                HostEvent::LoadMoreThreads { .. } => {
                    if state.auth_status == AuthStatus::SignedIn {
                        if let Some(space) = state.active_space().cloned() {
                            if !state.loading_more_threads_spaces.contains(&space.id) {
                                if let Some(cursor) = state
                                    .threads_cursor_by_space
                                    .get(&space.id)
                                    .cloned()
                                    .flatten()
                                {
                                    state.loading_more_threads_spaces.insert(space.id.clone());
                                    state.commit_snapshot();
                                    notify_gpui = true;
                                    bg_job = Some(BgJob::LoadMoreThreads { space, cursor });
                                }
                            }
                        }
                    }
                }
                HostEvent::SetAnimateGifs { enabled } => {
                    if state.animate_gifs != enabled {
                        state.animate_gifs = enabled;
                        state.commit_snapshot();
                        workspace_cache_to_save = Some(state.to_workspace_cache());
                        notify_gpui = true;
                    }
                }
                HostEvent::RefreshNotifications => {
                    if state.auth_status == AuthStatus::SignedIn
                        && !state.is_loading_notifications
                    {
                        state.is_loading_notifications = true;
                        state.commit_snapshot();
                        bg_job = Some(BgJob::LoadNotifications { cursor: None });
                    }
                }
                HostEvent::LoadMoreNotifications => {
                    if state.auth_status == AuthStatus::SignedIn
                        && !state.is_loading_notifications
                    {
                        if let Some(cursor) = state.notifications_cursor.clone() {
                            state.is_loading_notifications = true;
                            state.commit_snapshot();
                            bg_job = Some(BgJob::LoadNotifications {
                                cursor: Some(cursor),
                            });
                        }
                    }
                }
                HostEvent::MarkNotificationsSeen => {
                    let now = utc_now_iso();
                    for n in &mut state.notifications {
                        if n.seen_at.is_none() {
                            n.seen_at = Some(now.clone());
                        }
                    }
                    state.unread_notifications = 0;
                    state.pending_actions.push(UiAction::TriggerHaptic {
                        kind: HapticKind::Selection,
                    });
                    state.commit_snapshot();
                    if state.auth_status == AuthStatus::SignedIn {
                        bg_job = Some(BgJob::MarkNotificationsSeen { seen_at: now });
                    }
                }
                HostEvent::ClearNotifications => {
                    let now = utc_now_iso();
                    state.notifications.clear();
                    state.notifications_cursor = None;
                    state.unread_notifications = 0;
                    state.pending_actions.push(UiAction::TriggerHaptic {
                        kind: HapticKind::MediumImpact,
                    });
                    state.commit_snapshot();
                    if state.auth_status == AuthStatus::SignedIn {
                        bg_job = Some(BgJob::ClearNotifications { cleared_at: now });
                    }
                }
                HostEvent::OpenNotification { notification_id } => {
                    let target = state
                        .notifications
                        .iter()
                        .position(|n| n.id == notification_id)
                        .map(|idx| {
                            let n = &mut state.notifications[idx];
                            let was_unread = n.seen_at.is_none();
                            let seen_at = if was_unread {
                                let ts = n.indexed_at.clone();
                                n.seen_at = Some(utc_now_iso());
                                Some(ts)
                            } else {
                                None
                            };
                            (
                                was_unread,
                                seen_at,
                                n.community_did.clone(),
                                n.thread_id.clone().unwrap_or_else(|| n.channel_id.clone()),
                                n.message_id.clone(),
                            )
                        });
                    if let Some((was_unread, seen_at, space_id, target_channel_id, message_id)) =
                        target
                    {
                        if was_unread {
                            state.unread_notifications =
                                state.unread_notifications.saturating_sub(1);
                            if state.auth_status == AuthStatus::SignedIn {
                                if let Some(ts) = seen_at.filter(|s| !s.trim().is_empty()) {
                                    extra_bg_jobs.push(BgJob::MarkNotificationsSeen { seen_at: ts });
                                }
                            }
                        }
                        bg_job = state.switch_to_channel(
                            space_id,
                            target_channel_id,
                            &self.demo_client,
                            &self.local_store,
                        );
                        if let Some(msg_id) = message_id {
                            if state.messages.iter().any(|m| m.id == msg_id) {
                                state.scroll_to_message_id = Some(msg_id);
                                state.scroll_to_message_seq += 1;
                            }
                        }
                        state.commit_snapshot();
                        workspace_cache_to_save = Some(state.to_workspace_cache());
                        notify_gpui = true;
                    }
                }
                HostEvent::RefreshChannel => {
                    if state.auth_status != AuthStatus::Demo {
                        if let Some(space) = state.active_space().cloned() {
                            let channel_id = state.active_channel_id.clone();
                            state.is_loading_messages = true;
                            state.feed_banner = None;
                            state.commit_snapshot();
                            notify_gpui = true;
                            bg_job = Some(BgJob::LoadChannel { space, channel_id });
                        }
                    }
                }
                HostEvent::OpenAccountSheet => {
                    state.present_account_sheet();
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::OpenUserProfile { did } => {
                    bg_job = state.present_user_profile_sheet(&did);
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::OpenEditProfileSheet => {
                    state.present_edit_profile_sheet();
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::OpenSpaceInfoSheet { space_id } => {
                    state.present_space_info_sheet(&space_id);
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::OpenSpaceAdminSheet { space_id } => {
                    if state.auth_status == AuthStatus::Demo {
                        state.seed_demo_admin_if_needed(&space_id, &self.demo_client);
                    }
                    let should_load = state.auth_status == AuthStatus::SignedIn;
                    state.admin_loading = should_load;
                    state.admin_error = None;
                    if let Some(payload) = state.build_space_admin_payload(&space_id) {
                        state.sheet_seq += 1;
                        let id = format!("sheet-admin-{}", state.sheet_seq);
                        let detent = SheetDetent::Large;
                        state.active_sheet = Some(ActiveSheetSnapshot {
                            id: id.clone(),
                            detent,
                            payload: payload.clone(),
                        });
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Selection,
                        });
                        state.pending_actions.push(UiAction::PresentSheet {
                            id,
                            detent,
                            payload,
                        });
                        if should_load {
                            if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                                bg_job = Some(BgJob::LoadSpaceAdmin { space });
                            }
                        }
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::UpdateSpaceSettings {
                    space_id,
                    name,
                    description,
                    requires_approval_to_join,
                    link_embeds,
                } => {
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        if let Some(sp) = state.spaces.iter_mut().find(|s| s.id == space_id) {
                            let clean_name = name.trim();
                            if !clean_name.is_empty() {
                                sp.name = clean_name.to_string();
                            }
                            sp.description = description.trim().to_string();
                            sp.requires_approval_to_join = requires_approval_to_join;
                            sp.link_embeds = link_embeds;
                        }
                        state.refresh_open_admin_sheet(&space_id);
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Success,
                        });
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        state.refresh_open_admin_sheet(&space_id);
                        bg_job = Some(BgJob::UpdateSpaceSettings {
                            space,
                            name,
                            description,
                            requires_approval_to_join,
                            link_embeds,
                        });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::CreateChannel {
                    space_id,
                    name,
                    kind,
                    category_rkey,
                    description,
                } => {
                    let ch_kind = if kind.eq_ignore_ascii_case("voice") {
                        ChannelKind::Voice
                    } else {
                        ChannelKind::Text
                    };
                    let clean_name = name.trim().to_string();
                    if !clean_name.is_empty() {
                        state.admin_error = None;
                        if state.auth_status == AuthStatus::Demo {
                            let cat_name = category_rkey.as_deref().and_then(|rk| {
                                state
                                    .categories_by_space
                                    .get(&space_id)
                                    .and_then(|list| list.iter().find(|c| c.rkey == rk))
                                    .map(|c| c.name.clone())
                            });
                            let new_id = format!("chan-demo-{}", state.version + 1);
                            let entry = state.channels_by_space.entry(space_id.clone()).or_default();
                            let pos = entry.len() as i32;
                            entry.push(Channel {
                                id: new_id,
                                space_id: space_id.clone(),
                                name: clean_name,
                                topic: description.unwrap_or_default().trim().to_string(),
                                kind: ch_kind,
                                can_post: true,
                                category_id: category_rkey.filter(|s| !s.trim().is_empty()),
                                category_name: cat_name,
                                category_order: 0,
                                position: pos,
                            });
                            state.refresh_open_admin_sheet(&space_id);
                        } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                            state.admin_busy = true;
                            state.refresh_open_admin_sheet(&space_id);
                            bg_job = Some(BgJob::CreateChannel {
                                space,
                                name: clean_name,
                                kind: ch_kind,
                                category_rkey,
                                description,
                            });
                        }
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::UpdateChannel {
                    space_id,
                    channel_id,
                    name,
                    description,
                    category_rkey,
                    remove_category,
                } => {
                    let clean_name = name.trim().to_string();
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        let cat_name = if remove_category {
                            None
                        } else {
                            category_rkey.as_deref().and_then(|rk| {
                                state
                                    .categories_by_space
                                    .get(&space_id)
                                    .and_then(|list| list.iter().find(|c| c.rkey == rk))
                                    .map(|c| c.name.clone())
                            })
                        };
                        if let Some(chs) = state.channels_by_space.get_mut(&space_id) {
                            if let Some(ch) = chs.iter_mut().find(|c| c.id == channel_id) {
                                if !clean_name.is_empty() {
                                    ch.name = clean_name;
                                }
                                if let Some(desc) = description {
                                    ch.topic = desc.trim().to_string();
                                }
                                if remove_category {
                                    ch.category_id = None;
                                    ch.category_name = None;
                                } else if category_rkey.is_some() {
                                    ch.category_id = category_rkey.filter(|s| !s.trim().is_empty());
                                    ch.category_name = cat_name;
                                }
                            }
                        }
                        state.refresh_open_admin_sheet(&space_id);
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        state.refresh_open_admin_sheet(&space_id);
                        bg_job = Some(BgJob::UpdateChannel {
                            space,
                            channel_id,
                            name: (!clean_name.is_empty()).then_some(clean_name),
                            description,
                            category_rkey,
                            remove_category,
                        });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::ApplyChannelLayout {
                    space_id,
                    category_order,
                    groups,
                } => {
                    state.admin_error = None;
                    let stored_categories = state
                        .categories_by_space
                        .get(&space_id)
                        .cloned()
                        .unwrap_or_default();
                    let stored_channels = state
                        .channels_by_space
                        .get(&space_id)
                        .cloned()
                        .unwrap_or_default();
                    let (current_categories, current_groups) =
                        current_channel_layout(&stored_categories, &stored_channels);
                    let desired_groups: Vec<(Option<String>, Vec<String>)> = groups
                        .into_iter()
                        .map(|g| (g.category_rkey, g.channel_ids))
                        .collect();

                    match diff_channel_layout(
                        &current_categories,
                        &current_groups,
                        &category_order,
                        &desired_groups,
                    ) {
                        Err(msg) => {
                            state.admin_error = Some(msg.to_string());
                            state.refresh_open_admin_sheet(&space_id);
                        }
                        Ok(diff) => {
                            if !diff.is_empty() {
                                state.layout_generation = state.layout_generation.wrapping_add(1);
                                let generation = state.layout_generation;
                                let cat_pos_map: std::collections::HashMap<String, (usize, String)> =
                                    if let Some(cats) = state.categories_by_space.get_mut(&space_id)
                                    {
                                        let by_rkey: std::collections::HashMap<String, SpaceCategory> =
                                            cats.drain(..).map(|c| (c.rkey.clone(), c)).collect();
                                        let mut reordered = Vec::with_capacity(category_order.len());
                                        let mut pos_map = std::collections::HashMap::new();
                                        for (idx, rkey) in category_order.iter().enumerate() {
                                            if let Some(mut cat) = by_rkey.get(rkey).cloned() {
                                                cat.position = idx as i32;
                                                pos_map.insert(rkey.clone(), (idx, cat.name.clone()));
                                                reordered.push(cat);
                                            }
                                        }
                                        *cats = reordered;
                                        pos_map
                                    } else {
                                        std::collections::HashMap::new()
                                    };

                                if let Some(chs) = state.channels_by_space.get_mut(&space_id) {
                                    let mut placement: std::collections::HashMap<
                                        String,
                                        (Option<String>, Option<String>, i32, i32),
                                    > = std::collections::HashMap::new();
                                    for (cat_opt, ids) in &desired_groups {
                                        let (cat_id, cat_name, cat_order) = match cat_opt {
                                            None => (None, None, -1),
                                            Some(rkey) => {
                                                let (ord, nm) = cat_pos_map
                                                    .get(rkey)
                                                    .map(|(i, n)| (*i as i32, Some(n.clone())))
                                                    .unwrap_or((0, None));
                                                (Some(rkey.clone()), nm, ord)
                                            }
                                        };
                                        for (pos, id) in ids.iter().enumerate() {
                                            placement.insert(
                                                id.clone(),
                                                (cat_id.clone(), cat_name.clone(), cat_order, pos as i32),
                                            );
                                        }
                                    }
                                    for ch in chs.iter_mut() {
                                        if let Some((cid, cname, cord, pos)) = placement.get(&ch.id) {
                                            ch.category_id = cid.clone();
                                            ch.category_name = cname.clone();
                                            ch.category_order = *cord;
                                            ch.position = *pos;
                                        }
                                    }
                                    chs.sort_by_key(|c| (c.category_order, c.position));
                                }

                                state.refresh_open_admin_sheet(&space_id);

                                if state.auth_status != AuthStatus::Demo {
                                    if let Some(space) =
                                        state.spaces.iter().find(|s| s.id == space_id).cloned()
                                    {
                                        state.admin_busy = true;
                                        state.refresh_open_admin_sheet(&space_id);
                                        let canonical_desired_groups: Vec<(Option<String>, Vec<String>)> =
                                            std::iter::once(None)
                                                .chain(category_order.iter().cloned().map(Some))
                                                .map(|cat| {
                                                    let ids = desired_groups
                                                        .iter()
                                                        .find(|(c, _)| c == &cat)
                                                        .map(|(_, ids)| ids.clone())
                                                        .unwrap_or_default();
                                                    (cat, ids)
                                                })
                                                .collect();
                                        bg_job = Some(BgJob::ApplyChannelLayout {
                                            space,
                                            diff,
                                            desired_categories: category_order,
                                            desired_groups: canonical_desired_groups,
                                            generation,
                                        });
                                    }
                                }
                            }
                        }
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::DeleteChannel {
                    space_id,
                    channel_id,
                } => {
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        if let Some(chs) = state.channels_by_space.get_mut(&space_id) {
                            chs.retain(|c| c.id != channel_id);
                        }
                        if state.active_channel_id == channel_id {
                            if let Some(next_ch) = state
                                .channels_by_space
                                .get(&space_id)
                                .and_then(|chs| chs.first())
                                .map(|c| c.id.clone())
                            {
                                state.active_channel_id = next_ch;
                            }
                        }
                        state.refresh_open_admin_sheet(&space_id);
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        state.refresh_open_admin_sheet(&space_id);
                        bg_job = Some(BgJob::DeleteChannel { space, channel_id });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::CreateCategory { space_id, name } => {
                    let clean_name = name.trim().to_string();
                    if !clean_name.is_empty() {
                        state.admin_error = None;
                        if state.auth_status == AuthStatus::Demo {
                            let next_ver = state.version + 1;
                            let entry = state.categories_by_space.entry(space_id.clone()).or_default();
                            let pos = entry.len() as i32;
                            entry.push(SpaceCategory {
                                rkey: format!("cat-demo-{next_ver}"),
                                name: clean_name,
                                position: pos,
                            });
                            state.refresh_open_admin_sheet(&space_id);
                        } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                            state.admin_busy = true;
                            state.refresh_open_admin_sheet(&space_id);
                            bg_job = Some(BgJob::CreateCategory {
                                space,
                                name: clean_name,
                            });
                        }
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::UpdateCategory {
                    space_id,
                    category_rkey,
                    name,
                } => {
                    let clean_name = name.trim().to_string();
                    if !clean_name.is_empty() {
                        state.admin_error = None;
                        if state.auth_status == AuthStatus::Demo {
                            if let Some(cats) = state.categories_by_space.get_mut(&space_id) {
                                if let Some(cat) = cats.iter_mut().find(|c| c.rkey == category_rkey) {
                                    cat.name = clean_name.clone();
                                }
                            }
                            if let Some(chs) = state.channels_by_space.get_mut(&space_id) {
                                for ch in chs.iter_mut() {
                                    if ch.category_id.as_deref() == Some(category_rkey.as_str()) {
                                        ch.category_name = Some(clean_name.clone());
                                    }
                                }
                            }
                            state.refresh_open_admin_sheet(&space_id);
                        } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                            state.admin_busy = true;
                            state.refresh_open_admin_sheet(&space_id);
                            bg_job = Some(BgJob::UpdateCategory {
                                space,
                                category_rkey,
                                name: clean_name,
                            });
                        }
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::DeleteCategory {
                    space_id,
                    category_rkey,
                } => {
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        if let Some(cats) = state.categories_by_space.get_mut(&space_id) {
                            cats.retain(|c| c.rkey != category_rkey);
                        }
                        if let Some(chs) = state.channels_by_space.get_mut(&space_id) {
                            for ch in chs.iter_mut() {
                                if ch.category_id.as_deref() == Some(category_rkey.as_str()) {
                                    ch.category_id = None;
                                    ch.category_name = None;
                                }
                            }
                        }
                        state.refresh_open_admin_sheet(&space_id);
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        state.refresh_open_admin_sheet(&space_id);
                        bg_job = Some(BgJob::DeleteCategory {
                            space,
                            category_rkey,
                        });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::DeleteInvitation { space_id, code } => {
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        if let Some(invs) = state.invitations_by_space.get_mut(&space_id) {
                            invs.retain(|i| i.code != code);
                        }
                        state.refresh_open_admin_sheet(&space_id);
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        state.refresh_open_admin_sheet(&space_id);
                        bg_job = Some(BgJob::DeleteInvitation { space, code });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::KickMember {
                    space_id,
                    did,
                    reason,
                } => {
                    if did != state.session.did() {
                        state.admin_error = None;
                        if state.auth_status == AuthStatus::Demo {
                            let name = state
                                .members_by_space
                                .get(&space_id)
                                .and_then(|ms| ms.iter().find(|m| m.did == did))
                                .map(|m| m.display_name.clone())
                                .unwrap_or_else(|| did.clone());
                            if let Some(ms) = state.members_by_space.get_mut(&space_id) {
                                ms.retain(|m| m.did != did);
                            }
                            let next_ver = state.version + 1;
                            let my_did = state.session.did().to_string();
                            state.mod_log_by_space.entry(space_id.clone()).or_default().insert(
                                0,
                                ModerationLogEntry {
                                    rkey: format!("mod-{next_ver}"),
                                    action: "kick".to_string(),
                                    subject_did: did,
                                    subject_name: name,
                                    reason: reason.filter(|s| !s.trim().is_empty()),
                                    created_by: my_did,
                                    created_at: utc_now_iso(),
                                },
                            );
                            state.refresh_open_admin_sheet(&space_id);
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Success,
                            });
                        } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                            state.admin_busy = true;
                            bg_job = Some(BgJob::KickMember { space, did, reason });
                        }
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::BanMember {
                    space_id,
                    did,
                    reason,
                    hide_messages,
                } => {
                    if did != state.session.did() {
                        state.admin_error = None;
                        if state.auth_status == AuthStatus::Demo {
                            let member = state
                                .members_by_space
                                .get(&space_id)
                                .and_then(|ms| ms.iter().find(|m| m.did == did))
                                .cloned();
                            if let Some(ms) = state.members_by_space.get_mut(&space_id) {
                                ms.retain(|m| m.did != did);
                            }
                            let name = member
                                .as_ref()
                                .map(|m| m.display_name.clone())
                                .unwrap_or_else(|| did.clone());
                            let next_ver = state.version + 1;
                            let my_did = state.session.did().to_string();
                            state.bans_by_space.entry(space_id.clone()).or_default().insert(
                                0,
                                BannedMember {
                                    did: did.clone(),
                                    handle: member
                                        .as_ref()
                                        .map(|m| m.handle.clone())
                                        .unwrap_or_default(),
                                    display_name: name.clone(),
                                    avatar_url: member.and_then(|m| m.avatar_url),
                                    reason: reason.clone().filter(|s| !s.trim().is_empty()),
                                    banned_by: my_did.clone(),
                                    banned_at: utc_now_iso(),
                                },
                            );
                            state.mod_log_by_space.entry(space_id.clone()).or_default().insert(
                                0,
                                ModerationLogEntry {
                                    rkey: format!("mod-{next_ver}"),
                                    action: "ban".to_string(),
                                    subject_did: did,
                                    subject_name: name,
                                    reason: reason.filter(|s| !s.trim().is_empty()),
                                    created_by: my_did,
                                    created_at: utc_now_iso(),
                                },
                            );
                            state.refresh_open_admin_sheet(&space_id);
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Success,
                            });
                        } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                            state.admin_busy = true;
                            bg_job = Some(BgJob::BanMember {
                                space,
                                did,
                                reason,
                                hide_messages,
                            });
                        }
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::UnbanMember {
                    space_id,
                    did,
                    reason,
                } => {
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        let name = state
                            .bans_by_space
                            .get(&space_id)
                            .and_then(|bs| bs.iter().find(|b| b.did == did))
                            .map(|b| b.display_name.clone())
                            .unwrap_or_else(|| did.clone());
                        if let Some(bs) = state.bans_by_space.get_mut(&space_id) {
                            bs.retain(|b| b.did != did);
                        }
                        let next_ver = state.version + 1;
                        let my_did = state.session.did().to_string();
                        state.mod_log_by_space.entry(space_id.clone()).or_default().insert(
                            0,
                            ModerationLogEntry {
                                rkey: format!("mod-{next_ver}"),
                                action: "unban".to_string(),
                                subject_did: did,
                                subject_name: name,
                                reason: reason.filter(|s| !s.trim().is_empty()),
                                created_by: my_did,
                                created_at: utc_now_iso(),
                            },
                        );
                        state.refresh_open_admin_sheet(&space_id);
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        state.refresh_open_admin_sheet(&space_id);
                        bg_job = Some(BgJob::UnbanMember { space, did, reason });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::CreateRole {
                    space_id,
                    name,
                    color,
                    permissions,
                    hoisted,
                    mentionable,
                } => {
                    let clean_name = name.trim().to_string();
                    if !clean_name.is_empty() {
                        state.admin_error = None;
                        if state.auth_status == AuthStatus::Demo {
                            let next_ver = state.version + 1;
                            let entry = state.roles_by_space.entry(space_id.clone()).or_default();
                            entry.push(SpaceRole {
                                rkey: format!("role-demo-{next_ver}"),
                                name: clean_name,
                                color: color.filter(|s| !s.trim().is_empty()),
                                permissions,
                                position: 10,
                                hoisted,
                                mentionable,
                                protected: false,
                                is_default: false,
                                member_count: 0,
                            });
                            state.refresh_open_admin_sheet(&space_id);
                        } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                            state.admin_busy = true;
                            state.refresh_open_admin_sheet(&space_id);
                            bg_job = Some(BgJob::CreateRole {
                                space,
                                name: clean_name,
                                color,
                                permissions,
                                hoisted,
                                mentionable,
                            });
                        }
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::UpdateRole {
                    space_id,
                    role_rkey,
                    name,
                    color,
                    permissions,
                    hoisted,
                    mentionable,
                } => {
                    let clean_name = name.trim().to_string();
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        if let Some(roles) = state.roles_by_space.get_mut(&space_id) {
                            if let Some(r) = roles.iter_mut().find(|r| r.rkey == role_rkey) {
                                if !clean_name.is_empty() {
                                    r.name = clean_name;
                                }
                                r.color = color.filter(|s| !s.trim().is_empty());
                                r.permissions = permissions;
                                r.hoisted = hoisted;
                                r.mentionable = mentionable;
                            }
                        }
                        state.refresh_open_admin_sheet(&space_id);
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        state.refresh_open_admin_sheet(&space_id);
                        bg_job = Some(BgJob::UpdateRole {
                            space,
                            role_rkey,
                            name: (!clean_name.is_empty()).then_some(clean_name),
                            color,
                            permissions,
                            hoisted,
                            mentionable,
                        });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::DeleteRole {
                    space_id,
                    role_rkey,
                } => {
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        if let Some(roles) = state.roles_by_space.get_mut(&space_id) {
                            roles.retain(|r| r.rkey != role_rkey || r.protected || r.is_default);
                        }
                        state.refresh_open_admin_sheet(&space_id);
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        state.refresh_open_admin_sheet(&space_id);
                        bg_job = Some(BgJob::DeleteRole { space, role_rkey });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::SetMemberRoles {
                    space_id,
                    did,
                    roles,
                } => {
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        if let Some(ms) = state.members_by_space.get_mut(&space_id) {
                            if let Some(m) = ms.iter_mut().find(|m| m.did == did) {
                                m.roles = roles.clone();
                            }
                        }
                        if let Some(active) = state.active_sheet.as_mut() {
                            if let SheetPayload::UserProfile {
                                did: pdid,
                                member_roles,
                                ..
                            } = &mut active.payload
                            {
                                if *pdid == did {
                                    *member_roles = roles;
                                }
                            }
                        }
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Success,
                        });
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        bg_job = Some(BgJob::SetMemberRoles { space, did, roles });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::ApproveApplication { space_id, did } => {
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        let app = state
                            .applications_by_space
                            .get(&space_id)
                            .and_then(|list| list.iter().find(|a| a.did == did))
                            .cloned();
                        if let Some(list) = state.applications_by_space.get_mut(&space_id) {
                            list.retain(|a| a.did != did);
                        }
                        if let Some(a) = app {
                            state.members_by_space.entry(space_id.clone()).or_default().push(
                                MemberProfile {
                                    did: a.did,
                                    handle: a.handle,
                                    display_name: a.display_name,
                                    avatar_url: a.avatar_url,
                                    avatar_color: color_from_did(&did),
                                    online_state: "online".to_string(),
                                    is_bot: false,
                                    roles: vec!["members".to_string()],
                                },
                            );
                        }
                        state.refresh_open_admin_sheet(&space_id);
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        state.refresh_open_admin_sheet(&space_id);
                        bg_job = Some(BgJob::ApproveApplication { space, did });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::DismissApplication { space_id, did } => {
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        if let Some(list) = state.applications_by_space.get_mut(&space_id) {
                            list.retain(|a| a.did != did);
                        }
                        state.refresh_open_admin_sheet(&space_id);
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        state.refresh_open_admin_sheet(&space_id);
                        bg_job = Some(BgJob::DismissApplication { space, did });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::ToggleMuteSpace { space_id } => {
                    let now_muted = if state.muted_spaces.contains(&space_id) {
                        state.muted_spaces.remove(&space_id);
                        false
                    } else {
                        state.muted_spaces.insert(space_id.clone());
                        true
                    };
                    if let Some(active) = state.active_sheet.as_mut() {
                        if let SheetPayload::SpaceInfo {
                            space_id: sid,
                            is_muted,
                            ..
                        } = &mut active.payload
                        {
                            if sid == &space_id {
                                *is_muted = now_muted;
                            }
                        }
                    }
                    state.pending_actions.push(UiAction::TriggerHaptic {
                        kind: HapticKind::Selection,
                    });
                    if state.auth_status == AuthStatus::SignedIn {
                        bg_job = Some(BgJob::SetMute {
                            subject: MuteSubject::Actor(space_id),
                            muted: now_muted,
                        });
                    }
                    state.commit_snapshot();
                    workspace_cache_to_save = Some(state.to_workspace_cache());
                    notify_gpui = true;
                }
                HostEvent::ToggleMuteChannel { channel_id } => {
                    let now_muted = if state.muted_channels.contains(&channel_id) {
                        state.muted_channels.remove(&channel_id);
                        false
                    } else {
                        state.muted_channels.insert(channel_id.clone());
                        true
                    };
                    let is_active_ch = state.active_channel_id == channel_id;
                    let effective_muted =
                        now_muted || state.muted_spaces.contains(&state.active_space_id);
                    if is_active_ch {
                        if let Some(active) = state.active_sheet.as_mut() {
                            if let SheetPayload::ChannelInfo { is_muted, .. } = &mut active.payload
                            {
                                *is_muted = effective_muted;
                            }
                        }
                    }
                    state.pending_actions.push(UiAction::TriggerHaptic {
                        kind: HapticKind::Selection,
                    });
                    if state.auth_status == AuthStatus::SignedIn {
                        let is_thread = state
                            .threads_by_space
                            .values()
                            .any(|list| list.iter().any(|t| t.id == channel_id));
                        let subject = if is_thread {
                            MuteSubject::Thread(channel_id)
                        } else {
                            MuteSubject::Channel(channel_id)
                        };
                        bg_job = Some(BgJob::SetMute {
                            subject,
                            muted: now_muted,
                        });
                    }
                    state.commit_snapshot();
                    workspace_cache_to_save = Some(state.to_workspace_cache());
                    notify_gpui = true;
                }
                HostEvent::JoinSpaceByInvite { input } => {
                    match extract_invite_code_and_community(&input) {
                        None => {
                            state.feed_banner =
                                Some("Enter a valid invite code or Colibri invite link.".to_string());
                            state.commit_snapshot();
                            notify_gpui = true;
                        }
                        Some((code, community_did)) => {
                            if !state.invite_joining.contains(&code) {
                                state.invite_joining.insert(code.clone());
                                state.feed_banner = Some("Joining Space...".to_string());
                                state.commit_snapshot();
                                notify_gpui = true;
                                bg_job = Some(BgJob::JoinInvitation {
                                    code,
                                    community_did,
                                });
                            }
                        }
                    }
                }
                HostEvent::OpenChannelInfoSheet => {
                    state.present_channel_sheet();
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::OpenEmojiPackSheet {
                    owner_did,
                    pack_rkey,
                } => {
                    let web_url = Some(format!(
                        "https://colibri.social/emoji/{owner_did}/{pack_rkey}"
                    ));
                    let (sheet_id, pack_uri) = state.present_emoji_pack_sheet(
                        owner_did.clone(),
                        pack_rkey.clone(),
                        web_url.clone(),
                        None,
                    );
                    let needs_load = !state.pack_cache.contains_key(&pack_uri);
                    state.commit_snapshot();
                    notify_gpui = true;
                    if needs_load {
                        bg_job = Some(BgJob::LoadEmojiPack {
                            sheet_id: Some(sheet_id),
                            owner_did,
                            pack_rkey,
                            pack_uri,
                            web_url,
                            focused_emoji_uri: None,
                        });
                    }
                }
                HostEvent::ComposerDraftChanged { text } => {
                    let channel_id = state.active_channel_id.clone();
                    if !channel_id.is_empty() {
                        if state.editing_target.is_some() {
                            state
                                .channel_drafts
                                .insert(format!("__edit__{channel_id}"), text);
                        } else {
                            if text.is_empty() {
                                state.channel_drafts.remove(&channel_id);
                            } else {
                                state.channel_drafts.insert(channel_id.clone(), text.clone());
                            }
                            draft_to_save = Some((channel_id.clone(), text.clone()));
                            if state.auth_status == AuthStatus::SignedIn
                                && !text.trim().is_empty()
                            {
                                let should_send = match &state.last_typing_sent {
                                    Some((last_ch, ts))
                                        if last_ch == &channel_id
                                            && ts.elapsed() < Duration::from_secs(4) =>
                                    {
                                        false
                                    }
                                    _ => true,
                                };
                                if should_send {
                                    state.last_typing_sent =
                                        Some((channel_id.clone(), std::time::Instant::now()));
                                    if let Some(handle) = self.live_sync.lock().as_ref() {
                                        handle.send_typing(&channel_id);
                                    }
                                }
                            }
                        }
                    }
                }
                HostEvent::AttachmentAdded {
                    local_path,
                    file_name,
                    mime_type,
                } => {
                    if state.pending_attachments.len() >= MAX_PENDING_ATTACHMENTS {
                        state.feed_banner = Some(format!(
                            "Maximum {MAX_PENDING_ATTACHMENTS} attachments per message."
                        ));
                        state.commit_snapshot();
                        notify_gpui = true;
                    } else if let Ok(meta) = fs::metadata(&local_path) {
                        let max_bytes = if mime_type.starts_with("video/") {
                            MAX_VIDEO_ATTACHMENT_BYTES
                        } else {
                            MAX_ATTACHMENT_BYTES
                        };
                        if meta.len() == 0 || meta.len() > max_bytes {
                            let limit_mb = max_bytes / (1024 * 1024);
                            state.feed_banner = Some(format!(
                                "Attachment must be between 1 byte and {limit_mb} MB."
                            ));
                            state.commit_snapshot();
                            notify_gpui = true;
                        } else {
                            let sample_bytes = if mime_type.starts_with("image/") {
                                fs::read(&local_path).ok()
                            } else {
                                None
                            };
                            let dims = sample_bytes
                                .as_deref()
                                .and_then(read_image_dimensions);
                            let detected_mime = if mime_type.trim().is_empty() {
                                sample_bytes
                                    .as_deref()
                                    .and_then(|b| detect_media_format(b, None))
                                    .map(|f| match f {
                                        MediaFormat::Png => "image/png",
                                        MediaFormat::Jpeg => "image/jpeg",
                                        MediaFormat::Webp => "image/webp",
                                        MediaFormat::Gif => "image/gif",
                                    })
                                    .unwrap_or("application/octet-stream")
                                    .to_string()
                            } else {
                                mime_type
                            };
                            let safe_name = if file_name.trim().is_empty() {
                                Path::new(&local_path)
                                    .file_name()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("attachment")
                                    .to_string()
                            } else {
                                file_name.trim().to_string()
                            };
                            state.pending_attachments.push(PendingAttachment {
                                local_path,
                                file_name: safe_name,
                                mime_type: detected_mime,
                                alt: String::new(),
                                spoiler: false,
                                width: dims.map(|d| d.0),
                                height: dims.map(|d| d.1),
                                byte_size: meta.len(),
                            });
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Selection,
                            });
                            state.commit_snapshot();
                            notify_gpui = true;
                        }
                    }
                }
                HostEvent::AttachmentRemoved { index } => {
                    if index < state.pending_attachments.len() {
                        state.pending_attachments.remove(index);
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::AttachmentUpdated {
                    index,
                    alt,
                    spoiler,
                } => {
                    if let Some(att) = state.pending_attachments.get_mut(index) {
                        att.alt = alt.trim().chars().take(1000).collect();
                        att.spoiler = spoiler;
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Selection,
                        });
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::EditCleared => {
                    if state.editing_target.take().is_some() {
                        let ch = state.active_channel_id.clone();
                        state.channel_drafts.remove(&format!("__edit__{ch}"));
                        state.draft_revision += 1;
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::ComposerSubmitted { text } => {
                    let trimmed = text.trim();
                    let channel_id = state.active_channel_id.clone();
                    let member_pairs: Vec<(String, String)> = state
                        .active_members()
                        .iter()
                        .map(|m| (m.handle.clone(), m.did.clone()))
                        .collect();
                    let channel_pairs: Vec<(String, String)> = state
                        .active_channels()
                        .iter()
                        .map(|c| (c.name.clone(), c.id.clone()))
                        .collect();
                    let member_refs: Vec<(&str, &str)> = member_pairs
                        .iter()
                        .map(|(h, d)| (h.as_str(), d.as_str()))
                        .collect();
                    let channel_refs: Vec<(&str, &str)> = channel_pairs
                        .iter()
                        .map(|(n, id)| (n.as_str(), id.as_str()))
                        .collect();
                    let emoji_triples: Vec<(String, String, Option<String>)> = state
                        .emoji_registry
                        .values()
                        .map(|e| (e.name.clone(), e.uri.clone(), e.cid.clone()))
                        .collect();
                    let emoji_refs: Vec<(&str, &str, Option<&str>)> = emoji_triples
                        .iter()
                        .map(|(n, u, c)| (n.as_str(), u.as_str(), c.as_deref()))
                        .collect();
                    let (parsed_text, parsed_facets) =
                        parse_composer_text(trimmed, &member_refs, &channel_refs, &emoji_refs);

                    if let Some((edit_msg_id, _)) = state.editing_target.take() {
                        state.channel_drafts.remove(&format!("__edit__{channel_id}"));
                        state.draft_revision += 1;
                        if !parsed_text.is_empty() {
                            let mut edit_meta = None;
                            if let Some(msg) = state
                                .messages
                                .iter_mut()
                                .find(|m| m.id == edit_msg_id && m.is_mine)
                            {
                                msg.text = parsed_text.clone();
                                msg.facets = parsed_facets.clone();
                                msg.updated_at_iso = Some(utc_now_iso());
                                edit_meta = Some((
                                    msg.created_at_iso.clone(),
                                    msg.reply_to.as_ref().map(|r| r.uri.clone()),
                                ));
                            }
                            state.refresh_open_message_sheet(&edit_msg_id);
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::LightImpact,
                            });
                            state.commit_snapshot();
                            persist_snapshot = Some((channel_id.clone(), state.messages.clone()));
                            notify_gpui = true;

                            if state.auth_status == AuthStatus::SignedIn {
                                if let (Some(space), Some((created_at_iso, parent_uri))) =
                                    (state.active_space().cloned(), edit_meta)
                                {
                                    bg_job = Some(BgJob::EditMessage {
                                        space,
                                        channel_id,
                                        rkey: edit_msg_id,
                                        text: parsed_text,
                                        facets: parsed_facets,
                                        created_at_iso,
                                        parent_uri,
                                    });
                                }
                            }
                        } else {
                            state.commit_snapshot();
                            notify_gpui = true;
                        }
                    } else if !parsed_text.is_empty() || !state.pending_attachments.is_empty() {
                        let reply = state.reply_target.take();
                        let attachments = std::mem::take(&mut state.pending_attachments);
                        let parent_uri = reply.as_ref().map(|r| r.uri.clone());

                        // Build optimistic attachment previews for all queued attachments.
                        let optimistic_attachments: Vec<Attachment> = attachments
                            .iter()
                            .map(|att| {
                                let is_img = att.mime_type.starts_with("image/");
                                let is_vid = att.mime_type.starts_with("video/");
                                let is_aud = att.mime_type.starts_with("audio/");
                                let local_key = format!("file://{}", att.local_path);
                                if is_img {
                                    let _ = state.media_cache.insert_local_file(
                                        local_key.clone(),
                                        Path::new(&att.local_path),
                                    );
                                }
                                let subtitle = if att.byte_size > 0 {
                                    format!(
                                        "{} · {} KB",
                                        att.mime_type,
                                        (att.byte_size + 1023) / 1024
                                    )
                                } else {
                                    att.mime_type.clone()
                                };
                                Attachment {
                                    title: att.file_name.clone(),
                                    subtitle,
                                    kind: if is_img {
                                        AttachmentKind::Image
                                    } else if is_vid {
                                        AttachmentKind::Video
                                    } else if is_aud {
                                        AttachmentKind::Audio
                                    } else {
                                        AttachmentKind::File
                                    },
                                    accent_color: 0x5865F2,
                                    url: is_img.then_some(local_key.clone()),
                                    preview_url: is_img.then_some(local_key),
                                    width: att.width,
                                    height: att.height,
                                    alt: (!att.alt.is_empty()).then(|| att.alt.clone()),
                                    spoiler: att.spoiler,
                                    site_name: None,
                                    author_name: None,
                                    author_avatar_url: None,
                                }
                            })
                            .collect();
                        let optimistic_attachment = optimistic_attachments.first().cloned();

                        let mut msg = self.demo_client.create_local_message(
                            &state.session,
                            &channel_id,
                            parsed_text.clone(),
                            parsed_facets.clone(),
                            reply,
                            optimistic_attachment,
                        );
                        msg.attachments = optimistic_attachments;
                        let local_id = msg.id.clone();
                        state.messages.push(msg);
                        state.channel_drafts.remove(&channel_id);
                        draft_to_save = Some((channel_id.clone(), String::new()));
                        flush_draft = true;
                        state.draft_revision += 1;
                        state.scroll_to_bottom_seq += 1;
                        state.near_bottom = true;
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::LightImpact,
                        });

                        if state.auth_status == AuthStatus::SignedIn {
                            if let Some(space) = state.active_space().cloned() {
                                state.outgoing_messages.insert(
                                    local_id.clone(),
                                    OutgoingMessageRecord {
                                        space: space.clone(),
                                        channel_id: channel_id.clone(),
                                        text: parsed_text.clone(),
                                        facets: parsed_facets.clone(),
                                        parent_uri: parent_uri.clone(),
                                        attachments: attachments.clone(),
                                        state: DeliveryStateModel::Sending,
                                        error: None,
                                    },
                                );
                                bg_job = Some(BgJob::SendMessage {
                                    space,
                                    channel_id: channel_id.clone(),
                                    text: parsed_text,
                                    facets: parsed_facets,
                                    parent_uri,
                                    attachments,
                                    local_id,
                                });
                            }
                        }
                        state.commit_snapshot();
                        persist_snapshot = Some((channel_id, state.messages.clone()));
                        notify_gpui = true;
                    }
                }
                HostEvent::ReplyCleared => {
                    if state.reply_target.take().is_some() {
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::SaveProfile {
                    display_name,
                    description,
                    pronouns,
                    sync_bluesky,
                    accent_color,
                    banner_color,
                    avatar_local_path,
                    clear_avatar,
                    online_state,
                    status_text,
                    status_emoji,
                } => {
                    let normalized_state =
                        match online_state.trim().to_ascii_lowercase().as_str() {
                            "online" => "online",
                            "away" | "idle" => "away",
                            "dnd" | "busy" => "dnd",
                            "offline" | "invisible" => "offline",
                            _ => "online",
                        }
                        .to_string();

                    if state.auth_status == AuthStatus::Demo {
                        let local_avatar_url = avatar_local_path.as_deref().and_then(|p| {
                            let key = format!("file://{p}");
                            state
                                .media_cache
                                .insert_local_file(key.clone(), Path::new(p))
                                .map(|_| key)
                        });
                        state.apply_session_profile_fields(
                            display_name,
                            description,
                            pronouns,
                            accent_color,
                            banner_color,
                            sync_bluesky,
                            local_avatar_url,
                            clear_avatar,
                            normalized_state,
                            status_text,
                            status_emoji,
                        );
                        if let Some(sheet) = state.active_sheet.take() {
                            state.pending_actions.push(UiAction::DismissSheet {
                                id: sheet.id,
                            });
                        }
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Success,
                        });
                        state.commit_snapshot();
                        notify_gpui = true;
                    } else if state.auth_status == AuthStatus::SignedIn {
                        state.is_saving_profile = true;
                        state.profile_save_error = None;
                        state.refresh_open_profile_sheets();
                        state.commit_snapshot();
                        notify_gpui = true;
                        bg_job = Some(BgJob::SaveProfile {
                            profile: ProfileUpdateInput {
                                display_name,
                                description,
                                pronouns,
                                sync_bluesky,
                                accent_color,
                                banner_color,
                                avatar_local_path,
                                clear_avatar,
                            },
                            status: StatusUpdateInput {
                                online_state: normalized_state,
                                status_text: Some(status_text),
                                status_emoji: Some(status_emoji),
                            },
                        });
                    }
                }
                HostEvent::SetOnlineStatus {
                    online_state,
                    status_text,
                    status_emoji,
                } => {
                    let normalized = match online_state.trim().to_ascii_lowercase().as_str() {
                        "online" => "online",
                        "away" | "idle" => "away",
                        "dnd" | "busy" => "dnd",
                        "offline" | "invisible" => "offline",
                        _ => "online",
                    }
                    .to_string();
                    let cur_name = state.session.display_name().to_string();
                    let cur_bio = state.session.description().to_string();
                    let cur_pronouns = state.session.pronouns().to_string();
                    let cur_accent = state.session.accent_color().map(str::to_string);
                    let cur_banner = state.session.banner_color().map(str::to_string);
                    let cur_sync = state.session.sync_bluesky();
                    state.apply_session_profile_fields(
                        cur_name,
                        cur_bio,
                        cur_pronouns,
                        cur_accent,
                        cur_banner,
                        cur_sync,
                        None,
                        false,
                        normalized.clone(),
                        status_text.clone(),
                        status_emoji.clone(),
                    );
                    state.refresh_open_profile_sheets();
                    state.pending_actions.push(UiAction::TriggerHaptic {
                        kind: HapticKind::Selection,
                    });
                    state.commit_snapshot();
                    notify_gpui = true;

                    if state.auth_status == AuthStatus::SignedIn {
                        bg_job = Some(BgJob::SetStatus {
                            status: StatusUpdateInput {
                                online_state: normalized,
                                status_text: Some(status_text),
                                status_emoji: Some(status_emoji),
                            },
                        });
                    }
                }
                HostEvent::SheetDismissed { id } => {
                    if state
                        .active_sheet
                        .as_ref()
                        .is_some_and(|active| active.id == id)
                    {
                        state.active_sheet = None;
                        state.is_saving_profile = false;
                        state.profile_save_error = None;
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::SheetActionTriggered { sheet_id, action } => match action {
                    SheetAction::ReplyToMessage { message_id } => {
                        let reply = state.messages.iter().find(|m| m.id == message_id).map(|target| {
                            MessageReplyRef {
                                message_id: target.id.clone(),
                                uri: target.uri.clone(),
                                author_name: target.author.display_name.clone(),
                                preview: truncate_preview(&target.text, 72),
                                author_avatar_url: target.author.avatar_url.clone(),
                            }
                        });
                        if let Some(reply) = reply {
                            state.editing_target = None;
                            state.reply_target = Some(reply);
                        }
                        if state
                            .active_sheet
                            .as_ref()
                            .is_some_and(|s| s.id == sheet_id)
                        {
                            state.active_sheet = None;
                        }
                        state.pending_actions.push(UiAction::DismissSheet {
                            id: sheet_id,
                        });
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Selection,
                        });
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                    SheetAction::EditMessage { message_id } => {
                        let target_text = state
                            .messages
                            .iter()
                            .find(|m| m.id == message_id && m.is_mine)
                            .map(|m| m.text.clone());
                        if let Some(orig) = target_text {
                            let ch = state.active_channel_id.clone();
                            state.reply_target = None;
                            state.pending_attachments.clear();
                            state.channel_drafts.remove(&format!("__edit__{ch}"));
                            state.editing_target = Some((message_id, orig));
                            state.draft_revision += 1;
                            if state
                                .active_sheet
                                .as_ref()
                                .is_some_and(|s| s.id == sheet_id)
                            {
                                state.active_sheet = None;
                            }
                            state.pending_actions.push(UiAction::DismissSheet {
                                id: sheet_id,
                            });
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Selection,
                            });
                            state.commit_snapshot();
                            notify_gpui = true;
                        }
                    }
                    SheetAction::DeleteMessage { message_id } => {
                        let deleted_rkey = state
                            .messages
                            .iter()
                            .find(|m| m.id == message_id && m.is_mine)
                            .map(|m| (m.channel_id.clone(), m.id.clone()));
                        if let Some((ch_id, rkey)) = deleted_rkey {
                            state
                                .messages
                                .retain(|m| !(m.id == message_id && m.is_mine));
                            if state
                                .active_sheet
                                .as_ref()
                                .is_some_and(|s| s.id == sheet_id)
                            {
                                state.active_sheet = None;
                            }
                            state.pending_actions.push(UiAction::DismissSheet {
                                id: sheet_id,
                            });
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::MediumImpact,
                            });
                            state.commit_snapshot();
                            persist_snapshot = Some((
                                state.active_channel_id.clone(),
                                state.messages.clone(),
                            ));
                            notify_gpui = true;
                            if state.auth_status == AuthStatus::SignedIn {
                                if let Some(space) = state.active_space().cloned() {
                                    bg_job = Some(BgJob::DeleteMessage {
                                        space,
                                        channel_id: ch_id,
                                        rkey,
                                    });
                                }
                            }
                        }
                    }
                    SheetAction::CopyMessageText { message_id } => {
                        let text = state
                            .messages
                            .iter()
                            .find(|m| m.id == message_id)
                            .map(|m| m.text.clone());
                        if let Some(text) = text {
                            state.pending_actions.push(UiAction::CopyToClipboard { text });
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Selection,
                            });
                            notify_gpui = true;
                        }
                    }
                    SheetAction::CopyMessageLink { message_id } => {
                        let link = state
                            .messages
                            .iter()
                            .find(|m| m.id == message_id)
                            .map(|m| {
                                if m.uri.trim().is_empty() {
                                    m.id.clone()
                                } else {
                                    m.uri.clone()
                                }
                            });
                        if let Some(text) = link {
                            if state
                                .active_sheet
                                .as_ref()
                                .is_some_and(|s| s.id == sheet_id)
                            {
                                state.active_sheet = None;
                            }
                            state.pending_actions.push(UiAction::CopyToClipboard { text });
                            state.pending_actions.push(UiAction::DismissSheet { id: sheet_id });
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Selection,
                            });
                            state.commit_snapshot();
                            notify_gpui = true;
                        }
                    }
                    SheetAction::InspectReactions {
                        message_id,
                        initial_emoji,
                    } => {
                        bg_job = state.present_reactions_sheet(&message_id, initial_emoji);
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                    SheetAction::CopyText { text } => {
                        state.pending_actions.push(UiAction::CopyToClipboard { text });
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Success,
                        });
                    }
                    SheetAction::ToggleMuteSpace { space_id } => {
                        let now_muted = if state.muted_spaces.contains(&space_id) {
                            state.muted_spaces.remove(&space_id);
                            false
                        } else {
                            state.muted_spaces.insert(space_id.clone());
                            true
                        };
                        if let Some(active) = state.active_sheet.as_mut() {
                            if let SheetPayload::SpaceInfo {
                                space_id: sid,
                                is_muted,
                                ..
                            } = &mut active.payload
                            {
                                if sid == &space_id {
                                    *is_muted = now_muted;
                                }
                            }
                        }
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Selection,
                        });
                        if state.auth_status == AuthStatus::SignedIn {
                            bg_job = Some(BgJob::SetMute {
                                subject: MuteSubject::Actor(space_id),
                                muted: now_muted,
                            });
                        }
                        state.commit_snapshot();
                        workspace_cache_to_save = Some(state.to_workspace_cache());
                        notify_gpui = true;
                    }
                    SheetAction::ToggleMuteChannel { channel_id } => {
                        let now_muted = if state.muted_channels.contains(&channel_id) {
                            state.muted_channels.remove(&channel_id);
                            false
                        } else {
                            state.muted_channels.insert(channel_id.clone());
                            true
                        };
                        let is_active_ch = state.active_channel_id == channel_id;
                        let effective_muted =
                            now_muted || state.muted_spaces.contains(&state.active_space_id);
                        if is_active_ch {
                            if let Some(active) = state.active_sheet.as_mut() {
                                if let SheetPayload::ChannelInfo { is_muted, .. } =
                                    &mut active.payload
                                {
                                    *is_muted = effective_muted;
                                }
                            }
                        }
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Selection,
                        });
                        if state.auth_status == AuthStatus::SignedIn {
                            let is_thread = state
                                .threads_by_space
                                .values()
                                .any(|list| list.iter().any(|t| t.id == channel_id));
                            let subject = if is_thread {
                                MuteSubject::Thread(channel_id)
                            } else {
                                MuteSubject::Channel(channel_id)
                            };
                            bg_job = Some(BgJob::SetMute {
                                subject,
                                muted: now_muted,
                            });
                        }
                        state.commit_snapshot();
                        workspace_cache_to_save = Some(state.to_workspace_cache());
                        notify_gpui = true;
                    }
                    SheetAction::CreateSpaceInvite { space_id } => {
                        if state.auth_status == AuthStatus::Demo
                            || self.live_client.lock().is_none()
                        {
                            let tail: String = space_id.chars().rev().take(6).collect();
                            let code = format!("demo-{tail}");
                            let url = invite_url_for_code(&code);
                            if let Some(active) = state.active_sheet.as_mut() {
                                if active.id == sheet_id {
                                    if let SheetPayload::SpaceInfo {
                                        invite_url,
                                        is_creating_invite,
                                        error,
                                        ..
                                    } = &mut active.payload
                                    {
                                        *invite_url = Some(url.clone());
                                        *is_creating_invite = false;
                                        *error = None;
                                    }
                                }
                            }
                            state
                                .invitations_by_space
                                .entry(space_id.clone())
                                .or_default()
                                .insert(
                                    0,
                                    SpaceInvitation {
                                        code,
                                        created_by: String::new(),
                                        active: true,
                                        created_at: String::new(),
                                        expires_at: None,
                                        uses: 0,
                                        max_uses: None,
                                        skip_approval: false,
                                    },
                                );
                            state.refresh_open_admin_sheet(&space_id);
                            state.pending_actions.push(UiAction::CopyToClipboard { text: url });
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Success,
                            });
                            state.commit_snapshot();
                            notify_gpui = true;
                        } else {
                            let is_admin = state
                                .active_sheet
                                .as_ref()
                                .is_some_and(|s| s.id == sheet_id && matches!(&s.payload, SheetPayload::SpaceAdmin { .. }));
                            if let Some(active) = state.active_sheet.as_mut() {
                                if active.id == sheet_id {
                                    if let SheetPayload::SpaceInfo {
                                        is_creating_invite,
                                        error,
                                        ..
                                    } = &mut active.payload
                                    {
                                        *is_creating_invite = true;
                                        *error = None;
                                    }
                                }
                            }
                            if is_admin {
                                state.admin_busy = true;
                                state.admin_error = None;
                                state.refresh_open_admin_sheet(&space_id);
                            }
                            state.commit_snapshot();
                            notify_gpui = true;
                            bg_job = Some(BgJob::CreateSpaceInvite { sheet_id, space_id });
                        }
                    }
                    SheetAction::LeaveSpace { space_id } => {
                        if state.auth_status == AuthStatus::Demo
                            || self.live_client.lock().is_none()
                        {
                            let _ = state.remove_space_locally(&space_id);
                            if state.active_sheet.as_ref().is_some_and(|s| s.id == sheet_id) {
                                state.active_sheet = None;
                                state
                                    .pending_actions
                                    .push(UiAction::DismissSheet { id: sheet_id });
                            }
                            state.feed_banner = Some("Left Space.".to_string());
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Success,
                            });
                            state.commit_snapshot();
                            workspace_cache_to_save = Some(state.to_workspace_cache());
                            notify_gpui = true;
                        } else {
                            if let Some(active) = state.active_sheet.as_mut() {
                                if active.id == sheet_id {
                                    if let SheetPayload::SpaceInfo {
                                        is_leaving,
                                        error,
                                        ..
                                    } = &mut active.payload
                                    {
                                        *is_leaving = true;
                                        *error = None;
                                    }
                                }
                            }
                            state.commit_snapshot();
                            notify_gpui = true;
                            bg_job = Some(BgJob::LeaveSpace { sheet_id, space_id });
                        }
                    }
                    SheetAction::OpenEditProfile => {
                        state.present_edit_profile_sheet();
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                    SheetAction::OpenThread { thread_id } => {
                        if state.active_sheet.as_ref().is_some_and(|s| s.id == sheet_id) {
                            state.active_sheet = None;
                            state.pending_actions.push(UiAction::DismissSheet { id: sheet_id });
                        }
                        let space_id = state.active_space_id.clone();
                        bg_job = state.switch_to_channel(
                            space_id,
                            thread_id,
                            &self.demo_client,
                            &self.local_store,
                        );
                        notify_gpui = true;
                    }
                    SheetAction::CreateThreadFromMessage { message_id, name } => {
                        let channel_id = state.active_channel_id.clone();
                        bg_job = state.start_create_thread(
                            channel_id,
                            name,
                            Some(message_id),
                            Some(sheet_id),
                            &self.demo_client,
                            &self.local_store,
                        );
                        notify_gpui = true;
                    }
                    SheetAction::ToggleFollowThread { thread_id } => {
                        if let Some(job) = state.toggle_follow_thread(&thread_id) {
                            bg_job = Some(job);
                        }
                        notify_gpui = true;
                    }
                    SheetAction::SetThreadClosed { thread_id, closed } => {
                        let space_id = state.active_space_id.clone();
                        if state.auth_status == AuthStatus::Demo {
                            if let Some(list) = state.threads_by_space.get_mut(&space_id) {
                                if let Some(t) = list.iter_mut().find(|t| t.id == thread_id) {
                                    t.is_closed = closed;
                                }
                            }
                            state.refresh_open_channel_sheet();
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Selection,
                            });
                            state.commit_snapshot();
                            notify_gpui = true;
                        } else if let Some(space) = state.active_space().cloned() {
                            bg_job = Some(BgJob::UpdateThread {
                                space,
                                thread_id,
                                closed: Some(closed),
                                locked: None,
                            });
                        }
                    }
                    SheetAction::SetThreadLocked { thread_id, locked } => {
                        let space_id = state.active_space_id.clone();
                        if state.auth_status == AuthStatus::Demo {
                            if let Some(list) = state.threads_by_space.get_mut(&space_id) {
                                if let Some(t) = list.iter_mut().find(|t| t.id == thread_id) {
                                    t.is_locked = locked;
                                }
                            }
                            state.refresh_open_channel_sheet();
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Selection,
                            });
                            state.commit_snapshot();
                            notify_gpui = true;
                        } else if let Some(space) = state.active_space().cloned() {
                            bg_job = Some(BgJob::UpdateThread {
                                space,
                                thread_id,
                                closed: None,
                                locked: Some(locked),
                            });
                        }
                    }
                    SheetAction::DeleteThread { thread_id } => {
                        let space_id = state.active_space_id.clone();
                        if state.auth_status == AuthStatus::Demo {
                            let parent_ch = state
                                .threads_by_space
                                .get(&space_id)
                                .and_then(|list| list.iter().find(|t| t.id == thread_id))
                                .map(|t| t.channel_id.clone());
                            if let Some(list) = state.threads_by_space.get_mut(&space_id) {
                                list.retain(|t| t.id != thread_id);
                            }
                            if state.active_sheet.as_ref().is_some_and(|s| s.id == sheet_id) {
                                state.active_sheet = None;
                                state.pending_actions.push(UiAction::DismissSheet { id: sheet_id });
                            }
                            if state.active_channel_id == thread_id {
                                let fallback = parent_ch.or_else(|| {
                                    state
                                        .channels_by_space
                                        .get(&space_id)
                                        .and_then(|chs| chs.first())
                                        .map(|c| c.id.clone())
                                });
                                if let Some(target_ch) = fallback {
                                    bg_job = state.switch_to_channel(
                                        space_id,
                                        target_ch,
                                        &self.demo_client,
                                        &self.local_store,
                                    );
                                } else {
                                    state.commit_snapshot();
                                }
                            } else {
                                state.commit_snapshot();
                            }
                            notify_gpui = true;
                        } else if let Some(space) = state.active_space().cloned() {
                            if state.active_sheet.as_ref().is_some_and(|s| s.id == sheet_id) {
                                state.active_sheet = None;
                                state.pending_actions.push(UiAction::DismissSheet { id: sheet_id });
                            }
                            state.commit_snapshot();
                            notify_gpui = true;
                            bg_job = Some(BgJob::DeleteThread { space, thread_id });
                        }
                    }
                    SheetAction::ToggleReaction { message_id, emoji } => {
                        let resolved_custom =
                            resolve_custom_emoji_by_shortcode(&state.emoji_registry, &emoji);
                        let my_did = state.session.did().to_string();
                        let mut live_react = None;
                        if let Some(msg) = state.messages.iter_mut().find(|m| m.id == message_id) {
                            let was_reacted = msg
                                .reactions
                                .iter()
                                .any(|r| r.emoji == emoji && r.reacted_by_me);
                            let existing_custom = msg
                                .reactions
                                .iter()
                                .find(|r| r.emoji == emoji)
                                .and_then(|r| {
                                    r.custom_emoji_uri
                                        .as_ref()
                                        .map(|u| (u.clone(), r.custom_emoji_cid.clone()))
                                });
                            let ce_for_toggle = existing_custom.or_else(|| resolved_custom.clone());
                            msg.toggle_reaction_with_custom(
                                &emoji,
                                ce_for_toggle
                                    .as_ref()
                                    .map(|(u, c)| (u.as_str(), c.as_deref())),
                            );
                            if !my_did.is_empty() {
                                if let Some(rx) = msg.reactions.iter_mut().find(|r| r.emoji == emoji)
                                {
                                    if was_reacted {
                                        rx.reactors.retain(|d| d != &my_did);
                                    } else if !rx.reactors.iter().any(|d| d == &my_did) {
                                        rx.reactors.push(my_did);
                                    }
                                }
                            }
                            live_react = Some((
                                msg.channel_id.clone(),
                                msg.author_did.clone(),
                                msg.id.clone(),
                                msg.uri.clone(),
                                was_reacted,
                                ce_for_toggle,
                            ));
                            if !was_reacted {
                                state.record_reaction_use(&emoji);
                            }
                            state.refresh_open_message_sheet(&message_id);
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::LightImpact,
                            });
                            state.commit_snapshot();
                            if !was_reacted {
                                workspace_cache_to_save = Some(state.to_workspace_cache());
                            }
                            persist_snapshot =
                                Some((state.active_channel_id.clone(), state.messages.clone()));
                            notify_gpui = true;
                        }
                        if state.auth_status == AuthStatus::SignedIn {
                            if let (
                                Some(space),
                                Some((channel_id, author_did, rkey, uri, was_reacted, custom_emoji)),
                            ) = (state.active_space().cloned(), live_react)
                            {
                                if was_reacted {
                                    let known = state.my_reaction_rkeys.remove(&(
                                        channel_id.clone(),
                                        rkey.clone(),
                                        emoji.clone(),
                                    ));
                                    bg_job = Some(BgJob::RemoveReaction {
                                        space,
                                        channel_id,
                                        target_rkey: rkey,
                                        emoji,
                                        known_reaction_rkey: known,
                                    });
                                } else {
                                    bg_job = Some(BgJob::AddReaction {
                                        space,
                                        channel_id,
                                        author_did,
                                        rkey,
                                        uri,
                                        emoji,
                                        custom_emoji,
                                    });
                                }
                            }
                        }
                    }
                    SheetAction::ToggleFollowEmojiPack { pack_uri } => {
                        if state.auth_status == AuthStatus::Demo {
                            let is_followed = if state.followed_packs.contains_key(&pack_uri) {
                                state.followed_packs.remove(&pack_uri);
                                false
                            } else {
                                state
                                    .followed_packs
                                    .insert(pack_uri.clone(), "demo-follow".to_string());
                                true
                            };
                            state.invalidate_emoji_cache();
                            if let Some(active) = state.active_sheet.as_mut() {
                                if active.id == sheet_id {
                                    if let SheetPayload::EmojiPack {
                                        is_followed: f,
                                        is_updating,
                                        error,
                                        ..
                                    } = &mut active.payload
                                    {
                                        *f = is_followed;
                                        *is_updating = false;
                                        *error = None;
                                    }
                                }
                            }
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Success,
                            });
                            state.commit_snapshot();
                            notify_gpui = true;
                        } else if state.auth_status == AuthStatus::SignedIn {
                            let existing_follow_rkey =
                                state.followed_packs.get(&pack_uri).cloned();
                            if let Some(active) = state.active_sheet.as_mut() {
                                if active.id == sheet_id {
                                    if let SheetPayload::EmojiPack {
                                        is_updating,
                                        error,
                                        ..
                                    } = &mut active.payload
                                    {
                                        *is_updating = true;
                                        *error = None;
                                    }
                                }
                            }
                            state.commit_snapshot();
                            notify_gpui = true;
                            bg_job = Some(BgJob::ToggleFollowEmojiPack {
                                sheet_id,
                                pack_uri,
                                existing_follow_rkey,
                            });
                        }
                    }
                    SheetAction::InsertEmojiIntoComposer { shortcode } => {
                        let clean = shortcode.trim();
                        if !clean.is_empty() && !state.active_channel_id.is_empty() {
                            let key = if state.editing_target.is_some() {
                                format!("__edit__{}", state.active_channel_id)
                            } else {
                                state.active_channel_id.clone()
                            };
                            let existing = state.channel_drafts.get(&key).cloned().unwrap_or_default();
                            let needs_space =
                                !existing.is_empty() && !existing.chars().last().is_some_and(char::is_whitespace);
                            let mut next_draft = existing;
                            if needs_space {
                                next_draft.push(' ');
                            }
                            next_draft.push_str(clean);
                            next_draft.push(' ');
                            state.channel_drafts.insert(key.clone(), next_draft.clone());
                            if state.editing_target.is_none() {
                                let _ = self.local_store.save_draft(&key, &next_draft);
                            }
                            state.draft_revision += 1;
                        }
                        if state.active_sheet.as_ref().is_some_and(|s| s.id == sheet_id) {
                            state.active_sheet = None;
                            state.pending_actions.push(UiAction::DismissSheet { id: sheet_id });
                        }
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::LightImpact,
                        });
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                    SheetAction::OpenExternalUrl { url } => {
                        let trimmed = url.trim();
                        if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Selection,
                            });
                            state.pending_actions.push(UiAction::OpenExternalUrl {
                                url: trimmed.to_string(),
                            });
                        }
                    }
                    SheetAction::SimulateIncomingMessage => {
                        let chunks = self
                            .demo_client
                            .next_simulated_stream_chunks(&state.active_channel_id);
                        let mut ingested = false;
                        for chunk in chunks {
                            let parsed = state.stream_parser.push_chunk(&chunk);
                            for stream_event in parsed.events {
                                if let StreamEvent::MessageCreated { message } = stream_event {
                                    state.messages.push(message);
                                    ingested = true;
                                }
                            }
                        }
                        if ingested {
                            state.scroll_to_bottom_seq += 1;
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Success,
                            });
                            state.commit_snapshot();
                            persist_snapshot =
                                Some((state.active_channel_id.clone(), state.messages.clone()));
                            notify_gpui = true;
                        }
                    }
                    SheetAction::RefreshChannel => {
                        state.active_sheet = None;
                        state.pending_actions.push(UiAction::DismissSheet { id: sheet_id });
                        if state.auth_status != AuthStatus::Demo {
                            if let Some(space) = state.active_space().cloned() {
                                let channel_id = state.active_channel_id.clone();
                                state.is_loading_messages = true;
                                bg_job = Some(BgJob::LoadChannel { space, channel_id });
                            }
                        }
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                    SheetAction::SwitchToDemo => {
                        state.load_demo_workspace(&self.demo_client);
                        state.pending_actions.push(UiAction::DismissSheet { id: sheet_id });
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                    SheetAction::SignOut => {
                        state.reset_signed_out();
                        state.pending_actions.push(UiAction::DismissSheet { id: sheet_id });
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::MediumImpact,
                        });
                        state.commit_snapshot();
                        notify_gpui = true;
                        bg_job = Some(BgJob::SignOut);
                    }
                    SheetAction::Close => {
                        if state
                            .active_sheet
                            .as_ref()
                            .is_some_and(|s| s.id == sheet_id)
                        {
                            state.active_sheet = None;
                        }
                        state.pending_actions.push(UiAction::DismissSheet {
                            id: sheet_id,
                        });
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                },
                HostEvent::ContextMenuItemSelected { menu_id, item_id } => {
                    let message_id = state.menu_targets.remove(&menu_id);
                    if let Some(message_id) = message_id {
                        match item_id.as_str() {
                            "reply" => {
                                let reply = state
                                    .messages
                                    .iter()
                                    .find(|m| m.id == message_id)
                                    .map(|target| MessageReplyRef {
                                        message_id: target.id.clone(),
                                        uri: target.uri.clone(),
                                        author_name: target.author.display_name.clone(),
                                        preview: truncate_preview(&target.text, 72),
                                        author_avatar_url: target.author.avatar_url.clone(),
                                    });
                                if let Some(reply) = reply {
                                    state.editing_target = None;
                                    state.reply_target = Some(reply);
                                    state.pending_actions.push(UiAction::TriggerHaptic {
                                        kind: HapticKind::Selection,
                                    });
                                    state.commit_snapshot();
                                    notify_gpui = true;
                                }
                            }
                            "copy" => {
                                let text = state
                                    .messages
                                    .iter()
                                    .find(|m| m.id == message_id)
                                    .map(|m| m.text.clone());
                                if let Some(text) = text {
                                    state.pending_actions.push(UiAction::CopyToClipboard { text });
                                    state.pending_actions.push(UiAction::TriggerHaptic {
                                        kind: HapticKind::Selection,
                                    });
                                    notify_gpui = true;
                                }
                            }
                            "edit" => {
                                if let Some(orig) = state
                                    .messages
                                    .iter()
                                    .find(|m| m.id == message_id && m.is_mine)
                                    .map(|m| m.text.clone())
                                {
                                    let ch = state.active_channel_id.clone();
                                    state.reply_target = None;
                                    state.pending_attachments.clear();
                                    state.channel_drafts.remove(&format!("__edit__{ch}"));
                                    state.editing_target = Some((message_id, orig));
                                    state.draft_revision += 1;
                                    state.pending_actions.push(UiAction::TriggerHaptic {
                                        kind: HapticKind::Selection,
                                    });
                                    state.commit_snapshot();
                                    notify_gpui = true;
                                }
                            }
                            "react_fire" => {
                                let mut live_react = None;
                                if let Some(msg) =
                                    state.messages.iter_mut().find(|m| m.id == message_id)
                                {
                                    let was_reacted = msg
                                        .reactions
                                        .iter()
                                        .any(|r| r.emoji == "🔥" && r.reacted_by_me);
                                    msg.toggle_reaction("🔥");
                                    live_react = Some((
                                        msg.channel_id.clone(),
                                        msg.author_did.clone(),
                                        msg.id.clone(),
                                        msg.uri.clone(),
                                        was_reacted,
                                    ));
                                    if !was_reacted {
                                        state.record_reaction_use("🔥");
                                    }
                                    state.refresh_open_message_sheet(&message_id);
                                    state.pending_actions.push(UiAction::TriggerHaptic {
                                        kind: HapticKind::LightImpact,
                                    });
                                    state.commit_snapshot();
                                    if !was_reacted {
                                        workspace_cache_to_save = Some(state.to_workspace_cache());
                                    }
                                    persist_snapshot = Some((
                                        state.active_channel_id.clone(),
                                        state.messages.clone(),
                                    ));
                                    notify_gpui = true;
                                }
                                if state.auth_status == AuthStatus::SignedIn {
                                    if let (
                                        Some(space),
                                        Some((channel_id, author_did, rkey, uri, was_reacted)),
                                    ) = (state.active_space().cloned(), live_react)
                                    {
                                        if was_reacted {
                                            let known = state.my_reaction_rkeys.remove(&(
                                                channel_id.clone(),
                                                rkey.clone(),
                                                "🔥".to_string(),
                                            ));
                                            bg_job = Some(BgJob::RemoveReaction {
                                                space,
                                                channel_id,
                                                target_rkey: rkey,
                                                emoji: "🔥".to_string(),
                                                known_reaction_rkey: known,
                                            });
                                        } else {
                                            bg_job = Some(BgJob::AddReaction {
                                                space,
                                                channel_id,
                                                author_did,
                                                rkey,
                                                uri,
                                                emoji: "🔥".to_string(),
                                                custom_emoji: None,
                                            });
                                        }
                                    }
                                }
                            }
                            "inspect" => {
                                if state.present_message_sheet(&message_id) {
                                    state.commit_snapshot();
                                    notify_gpui = true;
                                }
                            }
                            "delete" => {
                                let deleted = state
                                    .messages
                                    .iter()
                                    .find(|m| m.id == message_id && m.is_mine)
                                    .map(|m| (m.channel_id.clone(), m.id.clone()));
                                if let Some((ch_id, rkey)) = deleted {
                                    state
                                        .messages
                                        .retain(|m| !(m.id == message_id && m.is_mine));
                                    state.pending_actions.push(UiAction::TriggerHaptic {
                                        kind: HapticKind::MediumImpact,
                                    });
                                    state.commit_snapshot();
                                    persist_snapshot = Some((
                                        state.active_channel_id.clone(),
                                        state.messages.clone(),
                                    ));
                                    notify_gpui = true;
                                    if state.auth_status == AuthStatus::SignedIn {
                                        if let Some(space) = state.active_space().cloned() {
                                            bg_job = Some(BgJob::DeleteMessage {
                                                space,
                                                channel_id: ch_id,
                                                rkey,
                                            });
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
                HostEvent::ContextMenuDismissed { menu_id } => {
                    state.menu_targets.remove(&menu_id);
                }
                HostEvent::ThemeChanged { is_dark, palette } => {
                    let theme_changed = state.is_dark != is_dark;
                    let palette_changed = palette.is_some() && state.dynamic_palette != palette;
                    if theme_changed || palette_changed {
                        state.is_dark = is_dark;
                        if palette.is_some() {
                            state.dynamic_palette = palette;
                        }
                        if theme_changed {
                            state.pending_actions.push(UiAction::SetStatusBarStyle {
                                style: if is_dark {
                                    StatusBarStyle::LightContent
                                } else {
                                    StatusBarStyle::DarkContent
                                },
                            });
                        }
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
            }

            let actions = std::mem::take(&mut state.pending_actions);
            let snapshot = if notify_gpui {
                Some((*state.snapshot).clone())
            } else {
                None
            };
            BridgeUpdate { snapshot, actions }
        };

        if let Some((channel_id, messages)) = persist_snapshot {
            self.inner
                .lock()
                .messages_by_channel
                .insert(channel_id.clone(), messages.clone());
            self.save_messages_async(channel_id, messages);
        }
        if notify_gpui {
            self.wake_gpui();
        }
        if let Some((ch, body)) = draft_to_save {
            if flush_draft {
                self.schedule_save_draft(ch, body);
                self.flush_pending_draft();
            } else {
                self.schedule_save_draft(ch, body);
            }
        } else if flush_draft {
            self.flush_pending_draft();
        }
        if let Some(cache) = workspace_cache_to_save {
            self.save_workspace_cache_async(cache);
        }
        if let Some(job) = bg_job {
            self.run_bg_job(job);
        }
        for job in extra_bg_jobs {
            self.run_bg_job(job);
        }
        update
    }

    pub fn dispatch_canvas_intent(self: &Arc<Self>, intent: CanvasIntent) {
        let mut notify_gpui = false;
        let mut notify_host = false;
        let mut persist_snapshot: Option<(String, Vec<Message>)> = None;
        let mut workspace_cache_to_save: Option<WorkspaceCache> = None;
        let mut bg_job: Option<BgJob> = None;

        {
            let mut state = self.inner.lock();
            match intent {
                CanvasIntent::TapMessage { message_id } => {
                    if state.present_message_sheet(&message_id) {
                        state.commit_snapshot();
                        notify_gpui = true;
                        notify_host = true;
                    }
                }
                CanvasIntent::JumpToMessage { message_id } => {
                    if let Some(found_id) = state
                        .messages
                        .iter()
                        .find(|m| m.id == message_id || m.uri == message_id)
                        .map(|m| m.id.clone())
                    {
                        state.scroll_to_message_seq += 1;
                        state.scroll_to_message_id = Some(found_id);
                        state.feed_banner = None;
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Selection,
                        });
                        state.commit_snapshot();
                        notify_gpui = true;
                        notify_host = true;
                    } else if state.auth_status == AuthStatus::SignedIn {
                        if let Some(space) = state.active_space().cloned() {
                            let channel_id = state.active_channel_id.clone();
                            if !channel_id.is_empty() {
                                let start_cursor = state
                                    .next_cursor_by_channel
                                    .get(&channel_id)
                                    .cloned()
                                    .flatten();
                                state.feed_banner = Some("Finding original message…".to_string());
                                state.commit_snapshot();
                                notify_gpui = true;
                                bg_job = Some(BgJob::FindMessage {
                                    space,
                                    channel_id,
                                    target_message_id: message_id,
                                    start_cursor,
                                });
                            }
                        }
                    } else {
                        state.feed_banner =
                            Some("Original message isn't in loaded history.".to_string());
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                CanvasIntent::ReplyToMessage { message_id } => {
                    let reply = state.messages.iter().find(|m| m.id == message_id).map(|target| {
                        MessageReplyRef {
                            message_id: target.id.clone(),
                            uri: target.uri.clone(),
                            author_name: target.author.display_name.clone(),
                            preview: truncate_preview(&target.text, 72),
                            author_avatar_url: target.author.avatar_url.clone(),
                        }
                    });
                    if let Some(reply) = reply {
                        state.editing_target = None;
                        state.reply_target = Some(reply);
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Selection,
                        });
                        state.commit_snapshot();
                        notify_gpui = true;
                        notify_host = true;
                    }
                }
                CanvasIntent::TriggerHaptic { kind } => {
                    state.pending_actions.push(UiAction::TriggerHaptic { kind });
                    notify_host = true;
                }
                CanvasIntent::OpenContextMenu { message_id, anchor } => {
                    if let Some(msg) = state.messages.iter().find(|m| m.id == message_id) {
                        let is_mine = msg.is_mine;
                        state.menu_seq += 1;
                        let menu_id = format!("menu-{}", state.menu_seq);
                        state.menu_targets.insert(menu_id.clone(), message_id);

                        let mut items = vec![
                            ContextMenuItem {
                                id: "reply".to_string(),
                                title: "Reply".to_string(),
                                destructive: false,
                            },
                            ContextMenuItem {
                                id: "react_fire".to_string(),
                                title: "React 🔥".to_string(),
                                destructive: false,
                            },
                            ContextMenuItem {
                                id: "copy".to_string(),
                                title: "Copy Text".to_string(),
                                destructive: false,
                            },
                            ContextMenuItem {
                                id: "inspect".to_string(),
                                title: "View Details".to_string(),
                                destructive: false,
                            },
                        ];
                        if is_mine {
                            items.push(ContextMenuItem {
                                id: "edit".to_string(),
                                title: "Edit Message".to_string(),
                                destructive: false,
                            });
                            items.push(ContextMenuItem {
                                id: "delete".to_string(),
                                title: "Delete Message".to_string(),
                                destructive: true,
                            });
                        }

                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::MediumImpact,
                        });
                        state.pending_actions.push(UiAction::ShowContextMenu {
                            id: menu_id,
                            items,
                            anchor,
                        });
                        notify_host = true;
                    }
                }
                CanvasIntent::ToggleReaction { message_id, emoji } => {
                    let resolved_custom =
                        resolve_custom_emoji_by_shortcode(&state.emoji_registry, &emoji);
                    let my_did = state.session.did().to_string();
                    let mut live_react = None;
                    if let Some(msg) = state.messages.iter_mut().find(|m| m.id == message_id) {
                        let was_reacted = msg
                            .reactions
                            .iter()
                            .any(|r| r.emoji == emoji && r.reacted_by_me);
                        let existing_custom = msg
                            .reactions
                            .iter()
                            .find(|r| r.emoji == emoji)
                            .and_then(|r| {
                                r.custom_emoji_uri
                                    .as_ref()
                                    .map(|u| (u.clone(), r.custom_emoji_cid.clone()))
                            });
                        let ce_for_toggle = existing_custom.or_else(|| resolved_custom.clone());
                        msg.toggle_reaction_with_custom(
                            &emoji,
                            ce_for_toggle
                                .as_ref()
                                .map(|(u, c)| (u.as_str(), c.as_deref())),
                        );
                        if !my_did.is_empty() {
                            if let Some(rx) = msg.reactions.iter_mut().find(|r| r.emoji == emoji) {
                                if was_reacted {
                                    rx.reactors.retain(|d| d != &my_did);
                                } else if !rx.reactors.iter().any(|d| d == &my_did) {
                                    rx.reactors.push(my_did);
                                }
                            }
                        }
                        live_react = Some((
                            msg.channel_id.clone(),
                            msg.author_did.clone(),
                            msg.id.clone(),
                            msg.uri.clone(),
                            was_reacted,
                            ce_for_toggle,
                        ));
                        if !was_reacted {
                            state.record_reaction_use(&emoji);
                        }
                        state.refresh_open_message_sheet(&message_id);
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::LightImpact,
                        });
                        state.commit_snapshot();
                        if !was_reacted {
                            workspace_cache_to_save = Some(state.to_workspace_cache());
                        }
                        persist_snapshot =
                            Some((state.active_channel_id.clone(), state.messages.clone()));
                        notify_gpui = true;
                        notify_host = true;
                    }
                    if state.auth_status == AuthStatus::SignedIn {
                        if let (
                            Some(space),
                            Some((channel_id, author_did, rkey, uri, was_reacted, custom_emoji)),
                        ) = (state.active_space().cloned(), live_react)
                        {
                            if was_reacted {
                                let known = state.my_reaction_rkeys.remove(&(
                                    channel_id.clone(),
                                    rkey.clone(),
                                    emoji.clone(),
                                ));
                                bg_job = Some(BgJob::RemoveReaction {
                                    space,
                                    channel_id,
                                    target_rkey: rkey,
                                    emoji,
                                    known_reaction_rkey: known,
                                });
                            } else {
                                bg_job = Some(BgJob::AddReaction {
                                    space,
                                    channel_id,
                                    author_did,
                                    rkey,
                                    uri,
                                    emoji,
                                    custom_emoji,
                                });
                            }
                        }
                    }
                }
                CanvasIntent::TapCustomEmoji { uri, shortcode } => {
                    let focused = state
                        .emoji_registry
                        .get(&uri)
                        .map(|em| custom_emoji_to_model(em, &state.media_cache))
                        .unwrap_or_else(|| CustomEmojiModel {
                            uri: uri.clone(),
                            cid: None,
                            name: shortcode.trim_matches(':').to_string(),
                            shortcode: shortcode.clone(),
                            image_url: None,
                            image_local_path: None,
                            alt: None,
                            pack_name: None,
                            animated: false,
                        });
                    let owner_did = state
                        .emoji_registry
                        .get(&uri)
                        .map(|em| em.owner_did.clone())
                        .filter(|d| !d.is_empty())
                        .or_else(|| {
                            uri.strip_prefix("at://")
                                .and_then(|rest| rest.split('/').next())
                                .map(str::to_string)
                        })
                        .unwrap_or_default();

                    let find_cached_pack = || -> Option<(EmojiPack, Vec<CustomEmoji>)> {
                        for (pack, emojis) in state.pack_cache.values() {
                            if pack.emoji_uris.iter().any(|u| u == &uri)
                                || emojis.iter().any(|e| e.uri == uri)
                            {
                                return Some((pack.clone(), emojis.clone()));
                            }
                        }
                        for pack in state
                            .followed_pack_views
                            .iter()
                            .chain(state.own_packs.iter())
                            .chain(state.space_packs.values().flat_map(|v| v.iter()))
                        {
                            if pack.emoji_uris.iter().any(|u| u == &uri) {
                                let emojis: Vec<CustomEmoji> = pack
                                    .emoji_uris
                                    .iter()
                                    .filter_map(|u| state.emoji_registry.get(u).cloned())
                                    .collect();
                                return Some((pack.clone(), emojis));
                            }
                        }
                        None
                    };

                    if let Some((pack, emojis)) = find_cached_pack() {
                        state.sheet_seq += 1;
                        let id = format!("sheet-emoji-pack-{}", state.sheet_seq);
                        let is_followed = state.followed_packs.contains_key(&pack.uri);
                        let pack_rkey = pack.uri.rsplit('/').next().unwrap_or("catalog");
                        let web_url = if !pack.owner_did.is_empty() {
                            Some(format!(
                                "https://colibri.social/emoji/{}/{}",
                                pack.owner_did, pack_rkey
                            ))
                        } else {
                            None
                        };
                        let payload = SheetPayload::EmojiPack {
                            pack_uri: pack.uri.clone(),
                            owner_did: pack.owner_did.clone(),
                            name: pack.name,
                            description: pack.description,
                            emojis: emojis
                                .iter()
                                .map(|e| custom_emoji_to_model(e, &state.media_cache))
                                .collect(),
                            focused_emoji: Some(focused),
                            is_followed,
                            is_loading: false,
                            is_updating: false,
                            error: None,
                            web_url,
                        };
                        let detent = SheetDetent::Large;
                        state.active_sheet = Some(ActiveSheetSnapshot {
                            id: id.clone(),
                            detent,
                            payload: payload.clone(),
                        });
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Selection,
                        });
                        state.pending_actions.push(UiAction::PresentSheet {
                            id,
                            detent,
                            payload,
                        });
                        state.commit_snapshot();
                        notify_gpui = true;
                        notify_host = true;
                    } else if !owner_did.is_empty() {
                        let pack_rkey = "catalog".to_string();
                        let (sheet_id, pack_uri) = state.present_emoji_pack_sheet(
                            owner_did.clone(),
                            pack_rkey.clone(),
                            None,
                            Some(focused),
                        );
                        state.commit_snapshot();
                        notify_gpui = true;
                        notify_host = true;
                        bg_job = Some(BgJob::LoadEmojiPack {
                            sheet_id: Some(sheet_id),
                            owner_did,
                            pack_rkey,
                            pack_uri,
                            web_url: None,
                            focused_emoji_uri: Some(uri),
                        });
                    }
                }
                CanvasIntent::OpenLink { url } => {
                    let trimmed = url.trim();
                    if let Some(ch_token) = trimmed
                        .strip_prefix('#')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        let matched_channel = state
                            .channels_by_space
                            .get(&state.active_space_id)
                            .and_then(|list| {
                                list.iter().find(|ch| {
                                    let tail = ch
                                        .id
                                        .rsplit_once('#')
                                        .map(|(_, f)| f)
                                        .or_else(|| ch.id.rsplit_once('/').map(|(_, t)| t))
                                        .unwrap_or(&ch.id);
                                    ch.name.trim_start_matches('#').eq_ignore_ascii_case(ch_token)
                                        || ch.id.eq_ignore_ascii_case(ch_token)
                                        || tail.eq_ignore_ascii_case(ch_token)
                                })
                            })
                            .map(|ch| ch.id.clone());

                        if let Some(target_ch_id) = matched_channel {
                            if target_ch_id == state.active_channel_id {
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Selection,
                                });
                                notify_host = true;
                            } else {
                                let prev_channel_id = state.active_channel_id.clone();
                                if !prev_channel_id.is_empty() && !state.messages.is_empty() {
                                    let prev_msgs = state.messages.clone();
                                    state.cache_channel_messages(prev_channel_id, prev_msgs);
                                }
                                state.active_channel_id = target_ch_id.clone();
                                state.reply_target = None;
                                state.editing_target = None;
                                state.pending_attachments.clear();
                                state.draft_revision += 1;
                                state.feed_banner = None;
                                if let Some(cached) =
                                    state.messages_by_channel.get(&target_ch_id).cloned()
                                {
                                    state.messages = cached;
                                    state.is_loading_messages = false;
                                } else if let Ok(disk) = self.local_store.load_messages(&target_ch_id)
                                {
                                    state.is_loading_messages = disk.is_empty()
                                        && state.auth_status == AuthStatus::SignedIn;
                                    state.messages = disk;
                                } else {
                                    state.messages.clear();
                                    state.is_loading_messages =
                                        state.auth_status == AuthStatus::SignedIn;
                                }
                                state.scroll_to_bottom_seq += 1;
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Selection,
                                });
                                state.commit_snapshot();
                                notify_gpui = true;
                                notify_host = true;
                                if state.auth_status == AuthStatus::SignedIn {
                                    if let Some(space) = state.active_space().cloned() {
                                        bg_job = Some(BgJob::LoadChannel {
                                            space,
                                            channel_id: target_ch_id,
                                        });
                                    }
                                }
                            }
                        }
                    } else {
                    match parse_colibri_internal_link(trimmed) {
                        Some(ColibriInternalLink::EmojiPack {
                            owner_did,
                            pack_rkey,
                        }) => {
                            let web_url = if trimmed.starts_with("https://")
                                || trimmed.starts_with("http://")
                            {
                                Some(trimmed.to_string())
                            } else {
                                Some(format!(
                                    "https://colibri.social/emoji/{owner_did}/{pack_rkey}"
                                ))
                            };
                            let (sheet_id, pack_uri) = state.present_emoji_pack_sheet(
                                owner_did.clone(),
                                pack_rkey.clone(),
                                web_url.clone(),
                                None,
                            );
                            let needs_load = !state.pack_cache.contains_key(&pack_uri);
                            state.commit_snapshot();
                            notify_gpui = true;
                            notify_host = true;
                            if needs_load {
                                bg_job = Some(BgJob::LoadEmojiPack {
                                    sheet_id: Some(sheet_id),
                                    owner_did,
                                    pack_rkey,
                                    pack_uri,
                                    web_url,
                                    focused_emoji_uri: None,
                                });
                            }
                        }
                        Some(ColibriInternalLink::MessageUri { uri, rkey }) => {
                            if let Some(found_id) = state
                                .messages
                                .iter()
                                .find(|m| m.uri == uri || m.id == rkey)
                                .map(|m| m.id.clone())
                            {
                                state.scroll_to_message_seq += 1;
                                state.scroll_to_message_id = Some(found_id);
                                state.feed_banner = None;
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Selection,
                                });
                                state.commit_snapshot();
                                notify_gpui = true;
                                notify_host = true;
                            } else if let Some((target_ch_id, found_id)) = state
                                .messages_by_channel
                                .iter()
                                .find_map(|(ch_id, msgs)| {
                                    msgs.iter()
                                        .find(|m| m.uri == uri || m.id == rkey)
                                        .map(|m| (ch_id.clone(), m.id.clone()))
                                })
                            {
                                let target_space_id = state
                                    .channels_by_space
                                    .iter()
                                    .find(|(_, chs)| chs.iter().any(|c| c.id == target_ch_id))
                                    .map(|(sid, _)| sid.clone());
                                if let Some(sid) = target_space_id {
                                    state.active_space_id = sid;
                                }
                                state.active_channel_id = target_ch_id.clone();
                                if let Some(msgs) =
                                    state.messages_by_channel.get(&target_ch_id).cloned()
                                {
                                    state.messages = msgs;
                                }
                                state.is_loading_messages = false;
                                state.feed_banner = None;
                                state.scroll_to_message_seq += 1;
                                state.scroll_to_message_id = Some(found_id);
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Selection,
                                });
                                state.commit_snapshot();
                                notify_gpui = true;
                                notify_host = true;
                            } else if state.auth_status == AuthStatus::SignedIn {
                                if let Some(space) = state.active_space().cloned() {
                                    let channel_id = state.active_channel_id.clone();
                                    if !channel_id.is_empty() {
                                        let start_cursor = state
                                            .next_cursor_by_channel
                                            .get(&channel_id)
                                            .cloned()
                                            .flatten();
                                        state.feed_banner =
                                            Some("Finding linked message…".to_string());
                                        state.commit_snapshot();
                                        notify_gpui = true;
                                        bg_job = Some(BgJob::FindMessage {
                                            space,
                                            channel_id,
                                            target_message_id: rkey,
                                            start_cursor,
                                        });
                                    }
                                }
                            }
                        }
                        Some(ColibriInternalLink::Navigate {
                            community,
                            channel,
                            message,
                        }) => {
                            let matched_space = if let Some(key) = community.as_deref() {
                                state
                                    .spaces
                                    .iter()
                                    .find(|s| {
                                        s.id == key
                                            || s.handle.eq_ignore_ascii_case(key)
                                            || s.name.eq_ignore_ascii_case(key)
                                    })
                                    .cloned()
                            } else if let Some(ch_key) = channel.as_deref() {
                                let space_id = state
                                    .channels_by_space
                                    .get(&state.active_space_id)
                                    .and_then(|list| {
                                        list.iter()
                                            .any(|c| channel_matches_key(c, ch_key))
                                            .then(|| state.active_space_id.clone())
                                    })
                                    .or_else(|| {
                                        state.channels_by_space.iter().find_map(|(sid, list)| {
                                            list.iter()
                                                .any(|c| channel_matches_key(c, ch_key))
                                                .then(|| sid.clone())
                                        })
                                    });
                                space_id.and_then(|sid| {
                                    state.spaces.iter().find(|s| s.id == sid).cloned()
                                })
                            } else {
                                None
                            };

                            if let Some(space) = matched_space {
                                let prev_space_id = state.active_space_id.clone();
                                let prev_channel_id = state.active_channel_id.clone();
                                if !prev_channel_id.is_empty() && !state.messages.is_empty() {
                                    let prev_msgs = state.messages.clone();
                                    state.cache_channel_messages(prev_channel_id.clone(), prev_msgs);
                                }

                                let space_changed = prev_space_id != space.id;
                                state.active_space_id = space.id.clone();

                                let has_channels = state
                                    .channels_by_space
                                    .get(&space.id)
                                    .is_some_and(|l| !l.is_empty());

                                let target_channel = state.channels_by_space.get(&space.id).and_then(
                                    |list| {
                                        if let Some(key) = channel.as_deref() {
                                            list.iter().find(|c| channel_matches_key(c, key))
                                        } else if space_changed {
                                            list.iter()
                                                .find(|c| c.kind == ChannelKind::Text)
                                                .or_else(|| list.first())
                                        } else {
                                            list.iter().find(|c| c.id == prev_channel_id)
                                        }
                                        .map(|c| c.id.clone())
                                    },
                                );

                                let mut channel_changed = false;
                                if let Some(ch_id) = target_channel {
                                    if ch_id != prev_channel_id || space_changed {
                                        channel_changed = true;
                                        state.active_channel_id = ch_id.clone();
                                        state.reply_target = None;
                                        state.editing_target = None;
                                        state.pending_attachments.clear();
                                        state.draft_revision += 1;
                                        if let Some(cached) =
                                            state.messages_by_channel.get(&ch_id).cloned()
                                        {
                                            state.messages = cached;
                                            state.is_loading_messages = false;
                                        } else if let Ok(disk) =
                                            self.local_store.load_messages(&ch_id)
                                        {
                                            state.is_loading_messages = disk.is_empty()
                                                && state.auth_status == AuthStatus::SignedIn;
                                            state.messages = disk;
                                        } else {
                                            state.messages.clear();
                                            state.is_loading_messages =
                                                state.auth_status == AuthStatus::SignedIn;
                                        }
                                    }
                                }

                                let mut jumped_to_msg = false;
                                if let Some(msg_ref) = message {
                                    if let Some(found_id) = state
                                        .messages
                                        .iter()
                                        .find(|m| m.id == msg_ref || m.uri == msg_ref)
                                        .map(|m| m.id.clone())
                                    {
                                        state.scroll_to_message_seq += 1;
                                        state.scroll_to_message_id = Some(found_id);
                                        state.feed_banner = None;
                                        jumped_to_msg = true;
                                    } else if state.auth_status == AuthStatus::SignedIn
                                        && !state.active_channel_id.is_empty()
                                    {
                                        let ch_id = state.active_channel_id.clone();
                                        let start_cursor = state
                                            .next_cursor_by_channel
                                            .get(&ch_id)
                                            .cloned()
                                            .flatten();
                                        state.feed_banner =
                                            Some("Finding linked message…".to_string());
                                        bg_job = Some(BgJob::FindMessage {
                                            space: space.clone(),
                                            channel_id: ch_id,
                                            target_message_id: msg_ref,
                                            start_cursor,
                                        });
                                    }
                                }

                                if bg_job.is_none() && state.auth_status == AuthStatus::SignedIn {
                                    if space_changed && !has_channels {
                                        bg_job = Some(BgJob::LoadSpace { space });
                                    } else if channel_changed && !jumped_to_msg {
                                        let ch_id = state.active_channel_id.clone();
                                        bg_job = Some(BgJob::LoadChannel {
                                            space,
                                            channel_id: ch_id,
                                        });
                                    }
                                }

                                if channel_changed && !jumped_to_msg && bg_job.is_none() {
                                    state.scroll_to_bottom_seq += 1;
                                }

                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Selection,
                                });
                                state.commit_snapshot();
                                notify_gpui = true;
                                notify_host = true;
                            } else if trimmed.starts_with("https://")
                                || trimmed.starts_with("http://")
                            {
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Selection,
                                });
                                state.pending_actions.push(UiAction::OpenExternalUrl {
                                    url: trimmed.to_string(),
                                });
                                notify_host = true;
                            }
                        }
                        Some(ColibriInternalLink::Invite {
                            code,
                            community,
                            url,
                        }) => {
                            if state.auth_status != AuthStatus::SignedIn {
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Selection,
                                });
                                state.pending_actions.push(UiAction::OpenExternalUrl { url });
                                notify_host = true;
                            } else {
                                let cached = state.invite_cache.get(&code).cloned();
                                let known_community_did = cached
                                    .as_ref()
                                    .map(|inv| inv.community_did.clone())
                                    .or_else(|| community.clone());
                                let already_member_space =
                                    known_community_did.as_deref().and_then(|did| {
                                        state.spaces.iter().find(|s| s.id == did).cloned()
                                    });
                                if let Some(space) = already_member_space {
                                    let prev_channel_id = state.active_channel_id.clone();
                                    if !prev_channel_id.is_empty() && !state.messages.is_empty() {
                                        let prev_msgs = state.messages.clone();
                                        state.cache_channel_messages(prev_channel_id, prev_msgs);
                                    }
                                    state.active_space_id = space.id.clone();
                                    state.reply_target = None;
                                    state.editing_target = None;
                                    state.pending_attachments.clear();
                                    state.draft_revision += 1;
                                    if let Some(ch) = state
                                        .channels_by_space
                                        .get(&space.id)
                                        .and_then(|list| {
                                            list.iter()
                                                .find(|c| c.kind == ChannelKind::Text)
                                                .or_else(|| list.first())
                                        })
                                        .cloned()
                                    {
                                        state.active_channel_id = ch.id.clone();
                                        state.messages = state
                                            .messages_by_channel
                                            .get(&ch.id)
                                            .cloned()
                                            .unwrap_or_default();
                                        state.is_loading_messages = state.messages.is_empty();
                                        state.scroll_to_bottom_seq += 1;
                                        bg_job = Some(BgJob::LoadChannel {
                                            space,
                                            channel_id: ch.id,
                                        });
                                    } else {
                                        state.active_channel_id.clear();
                                        state.messages.clear();
                                        state.is_loading_messages = true;
                                        bg_job = Some(BgJob::LoadSpace { space });
                                    }
                                    state.pending_actions.push(UiAction::TriggerHaptic {
                                        kind: HapticKind::Selection,
                                    });
                                    state.commit_snapshot();
                                    notify_gpui = true;
                                    notify_host = true;
                                } else if !state.invite_joining.contains(&code) {
                                    state.invite_joining.insert(code.clone());
                                    state.invite_status.remove(&code);
                                    state.pending_actions.push(UiAction::TriggerHaptic {
                                        kind: HapticKind::Selection,
                                    });
                                    state.commit_snapshot();
                                    notify_gpui = true;
                                    notify_host = true;
                                    bg_job = Some(BgJob::JoinInvitation {
                                        code,
                                        community_did: known_community_did,
                                    });
                                }
                            }
                        }
                        None => {
                            if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Selection,
                                });
                                state.pending_actions.push(UiAction::OpenExternalUrl {
                                    url: trimmed.to_string(),
                                });
                                notify_host = true;
                            }
                        }
                    }
                    }
                }
                CanvasIntent::OpenVideo { url, title } => {
                    let trimmed = url.trim();
                    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Selection,
                        });
                        state.pending_actions.push(UiAction::PlayVideo {
                            url: trimmed.to_string(),
                            title,
                        });
                        notify_host = true;
                    }
                }
                CanvasIntent::OpenImage { url, title, alt } => {
                    let trimmed = url.trim();
                    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Selection,
                        });
                        state.pending_actions.push(UiAction::OpenImage {
                            url: trimmed.to_string(),
                            title,
                            alt,
                        });
                        notify_host = true;
                    }
                }
                CanvasIntent::CopyText { text } => {
                    if !text.is_empty() {
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Selection,
                        });
                        state.pending_actions.push(UiAction::CopyToClipboard { text });
                        notify_host = true;
                    }
                }
                CanvasIntent::HydrateInvite { code, community } => {
                    let trimmed = code.trim();
                    if state.auth_status == AuthStatus::SignedIn
                        && !trimmed.is_empty()
                        && !state.invite_cache.contains_key(trimmed)
                        && state.invite_loading.insert(trimmed.to_string())
                    {
                        bg_job = Some(BgJob::LoadInvitation {
                            code: trimmed.to_string(),
                            community,
                        });
                    }
                }
                CanvasIntent::HydrateEmojiPack {
                    owner_did,
                    pack_rkey,
                } => {
                    let owner = owner_did.trim();
                    let rkey = pack_rkey.trim();
                    if state.auth_status == AuthStatus::SignedIn
                        && !owner.is_empty()
                        && !rkey.is_empty()
                    {
                        let pack_uri = format!("at://{owner}/blue.moji.packs.pack/{rkey}");
                        let suffix = format!("/{rkey}");
                        let already_cached = state.pack_cache.contains_key(&pack_uri)
                            || state.pack_cache.values().any(|(p, _)| {
                                p.owner_did == owner && p.uri.ends_with(&suffix)
                            });
                        if !already_cached && state.pack_loading.insert(pack_uri.clone()) {
                            bg_job = Some(BgJob::LoadEmojiPack {
                                sheet_id: None,
                                owner_did: owner.to_string(),
                                pack_rkey: rkey.to_string(),
                                pack_uri,
                                web_url: None,
                                focused_emoji_uri: None,
                            });
                        }
                    }
                }
                CanvasIntent::InspectReactions {
                    message_id,
                    initial_emoji,
                } => {
                    bg_job = state.present_reactions_sheet(&message_id, initial_emoji);
                    state.commit_snapshot();
                    notify_gpui = true;
                    notify_host = true;
                }
                CanvasIntent::TapAuthor { did } => {
                    bg_job = state.present_user_profile_sheet(&did);
                    state.commit_snapshot();
                    notify_gpui = true;
                    notify_host = true;
                }
                CanvasIntent::RetrySend { local_id } => {
                    let retry_job = if let Some(rec) = state.outgoing_messages.get_mut(&local_id) {
                        if rec.state == DeliveryStateModel::Failed {
                            rec.state = DeliveryStateModel::Sending;
                            rec.error = None;
                            Some(BgJob::SendMessage {
                                space: rec.space.clone(),
                                channel_id: rec.channel_id.clone(),
                                text: rec.text.clone(),
                                facets: rec.facets.clone(),
                                parent_uri: rec.parent_uri.clone(),
                                attachments: rec.attachments.clone(),
                                local_id,
                            })
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(job) = retry_job {
                        state.feed_banner = None;
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::LightImpact,
                        });
                        state.commit_snapshot();
                        bg_job = Some(job);
                        notify_gpui = true;
                        notify_host = true;
                    }
                }
                CanvasIntent::DismissFailedSend { local_id } => {
                    let ch_id = state.outgoing_messages.remove(&local_id).map(|r| r.channel_id);
                    state.messages.retain(|m| m.id != local_id);
                    if let Some(ch) = ch_id {
                        if let Some(cached) = state.messages_by_channel.get_mut(&ch) {
                            cached.retain(|m| m.id != local_id);
                        }
                    }
                    state.pending_actions.push(UiAction::TriggerHaptic {
                        kind: HapticKind::Selection,
                    });
                    state.commit_snapshot();
                    notify_gpui = true;
                    notify_host = true;
                }
                CanvasIntent::OpenThread { thread_id } => {
                    let space_id = state.active_space_id.clone();
                    bg_job = state.switch_to_channel(
                        space_id,
                        thread_id,
                        &self.demo_client,
                        &self.local_store,
                    );
                    notify_gpui = true;
                    notify_host = true;
                }
                CanvasIntent::TapChannelHeader => {
                    state.present_channel_sheet();
                    state.commit_snapshot();
                    notify_gpui = true;
                    notify_host = true;
                }
                CanvasIntent::LoadOlderMessages => {
                    if !state.is_loading_messages && state.auth_status == AuthStatus::SignedIn {
                        let channel_id = state.active_channel_id.clone();
                        let cursor = state
                            .next_cursor_by_channel
                            .get(&channel_id)
                            .cloned()
                            .flatten();
                        if let (Some(space), Some(cursor)) = (state.active_space().cloned(), cursor)
                        {
                            state.is_loading_messages = true;
                            state.commit_snapshot();
                            notify_gpui = true;
                            bg_job = Some(BgJob::LoadOlderMessages {
                                space,
                                channel_id,
                                cursor,
                            });
                        }
                    }
                }
                CanvasIntent::ScrolledNearBottom(near_bottom) => {
                    state.near_bottom = near_bottom;
                    if near_bottom {
                        let ch_id = state.active_channel_id.clone();
                        let has_unread = state
                            .unread_by_channel
                            .get(&ch_id)
                            .is_some_and(|u| u.has_unread);
                        if has_unread {
                            bg_job = state.mark_channel_read(&ch_id);
                            state.commit_snapshot();
                            notify_gpui = true;
                            notify_host = true;
                        }
                    }
                }
            }
        }

        if let Some((channel_id, messages)) = persist_snapshot {
            self.inner
                .lock()
                .messages_by_channel
                .insert(channel_id.clone(), messages.clone());
            self.save_messages_async(channel_id, messages);
        }
        if let Some(cache) = workspace_cache_to_save {
            self.save_workspace_cache_async(cache);
        }
        if notify_gpui {
            self.wake_gpui();
        }
        if notify_host {
            self.wake_host();
        }
        if let Some(job) = bg_job {
            self.run_bg_job(job);
        }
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

    fn run_bg_job(self: &Arc<Self>, job: BgJob) {
        let store = Arc::clone(self);
        match job {
            BgJob::LoadNotifications { cursor } => {
                let Some(client) = store.live_client.lock().clone() else {
                    store.inner.lock().is_loading_notifications = false;
                    return;
                };
                std::thread::spawn(move || {
                    let is_initial = cursor.is_none();
                    let page_res = client.list_notifications(50, cursor.as_deref());
                    if let Ok(ref page) = page_res {
                        hydrate_missing_emojis_for_facets(
                            &client,
                            &store,
                            page.notifications.iter().flat_map(|n| n.facets.iter()),
                            std::iter::empty(),
                        );
                    }
                    let count_res = if is_initial {
                        client.get_unread_notification_count().ok()
                    } else {
                        None
                    };
                    {
                        let mut state = store.inner.lock();
                        state.is_loading_notifications = false;
                        if let Ok(page) = page_res {
                            if is_initial {
                                state.notifications = page.notifications;
                            } else {
                                let mut seen: HashSet<String> =
                                    state.notifications.iter().map(|n| n.id.clone()).collect();
                                for n in page.notifications {
                                    if seen.insert(n.id.clone()) {
                                        state.notifications.push(n);
                                    }
                                }
                            }
                            state.notifications_cursor = page.cursor;
                            if let Some(count) = count_res {
                                state.unread_notifications = count;
                            } else if is_initial {
                                state.unread_notifications = state
                                    .notifications
                                    .iter()
                                    .filter(|n| n.seen_at.is_none())
                                    .count() as u32;
                            }
                        }
                        state.commit_snapshot();
                    }
                    store.wake_both();
                    store.queue_media_for_snapshot();
                });
            }
            BgJob::MarkNotificationsSeen { seen_at } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    if let Ok(unread) = client.mark_notifications_seen(&seen_at) {
                        let mut state = store.inner.lock();
                        state.unread_notifications = unread;
                        state.commit_snapshot();
                        store.wake_host();
                    }
                });
            }
            BgJob::ClearNotifications { cleared_at } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    if let Ok(unread) = client.clear_notifications(&cleared_at) {
                        let mut state = store.inner.lock();
                        state.unread_notifications = unread;
                        state.commit_snapshot();
                        store.wake_host();
                    }
                });
            }
            BgJob::LoadSpaceAdmin { space } => {
                let Some(client) = store.live_client.lock().clone() else {
                    store.inner.lock().admin_loading = false;
                    return;
                };
                std::thread::spawn(move || {
                    let sid = space.id.clone();
                    let app = space.managing_app.clone();
                    let categories = if space.has_permission("category.create")
                        || space.has_permission("category.update")
                        || space.has_permission("category.delete")
                        || space.has_permission("channel.create")
                        || space.has_permission("channel.update")
                    {
                        client.list_categories(&sid, &app).ok()
                    } else {
                        None
                    };
                    let channels = client.list_channels(&sid, &app).ok();
                    let invitations = if space.has_permission("invitation.create")
                        || space.has_permission("invitation.delete")
                    {
                        client.list_invitations(&sid, &app).ok()
                    } else {
                        None
                    };
                    let roles = if space.has_permission("role.manage") {
                        client.list_roles(&sid, &app).ok()
                    } else {
                        None
                    };
                    let bans = if space.has_permission("member.ban")
                        || space.has_permission("member.unban")
                    {
                        client.list_bans(&sid, &app).ok()
                    } else {
                        None
                    };
                    let mod_log = if space.has_permission("moderation.viewLog") {
                        client.list_moderation_log(&sid, &app).ok()
                    } else {
                        None
                    };
                    let applications = if space.has_permission("approval.manage") {
                        client.list_applications(&sid, &app, false).ok()
                    } else {
                        None
                    };
                    {
                        let mut state = store.inner.lock();
                        state.admin_loading = false;
                        if let Some(c) = categories {
                            state.categories_by_space.insert(sid.clone(), c);
                        }
                        if let Some(chs) = channels {
                            state.channels_by_space.insert(sid.clone(), chs);
                        }
                        if let Some(i) = invitations {
                            state.invitations_by_space.insert(sid.clone(), i);
                        }
                        if let Some(r) = roles {
                            state.roles_by_space.insert(sid.clone(), r);
                        }
                        if let Some(b) = bans {
                            state.bans_by_space.insert(sid.clone(), b);
                        }
                        if let Some(l) = mod_log {
                            state.mod_log_by_space.insert(sid.clone(), l);
                        }
                        if let Some(a) = applications {
                            state.applications_by_space.insert(sid.clone(), a);
                        }
                        state.refresh_open_admin_sheet(&sid);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::UpdateSpaceSettings {
                space,
                name,
                description,
                requires_approval_to_join,
                link_embeds,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.update_community(
                        &space.id,
                        &space.managing_app,
                        Some(name.trim()).filter(|s| !s.is_empty()),
                        Some(description.trim()),
                        Some(requires_approval_to_join),
                        Some(link_embeds),
                    );
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(updated) => {
                                if let Some(sp) = state.spaces.iter_mut().find(|s| s.id == space.id) {
                                    sp.name = updated.name;
                                    sp.description = updated.description;
                                    sp.requires_approval_to_join = updated.requires_approval_to_join;
                                    sp.link_embeds = updated.link_embeds;
                                }
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Success,
                                });
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::CreateChannel {
                space,
                name,
                kind,
                category_rkey,
                description,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.create_channel(
                        &space.id,
                        &space.managing_app,
                        &name,
                        kind,
                        category_rkey.as_deref(),
                        description.as_deref(),
                    );
                    let refreshed = if res.is_ok() {
                        client.list_channels(&space.id, &space.managing_app).ok()
                    } else {
                        None
                    };
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(_) => {
                                if let Some(chs) = refreshed {
                                    state.channels_by_space.insert(space.id.clone(), chs);
                                }
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Success,
                                });
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::UpdateChannel {
                space,
                channel_id,
                name,
                description,
                category_rkey,
                remove_category,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.update_channel(
                        &channel_id,
                        &space.managing_app,
                        name.as_deref(),
                        description.as_deref(),
                        category_rkey.as_deref(),
                        remove_category,
                    );
                    let refreshed = if res.is_ok() {
                        client.list_channels(&space.id, &space.managing_app).ok()
                    } else {
                        None
                    };
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(_) => {
                                if let Some(chs) = refreshed {
                                    state.channels_by_space.insert(space.id.clone(), chs);
                                }
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::ApplyChannelLayout {
                space,
                diff,
                desired_categories,
                desired_groups,
                generation,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let mut op_err: Option<String> = None;
                    for (channel_id, target) in &diff.moves {
                        if let Err(err) = client.update_channel(
                            channel_id,
                            &space.managing_app,
                            None,
                            None,
                            target.as_deref(),
                            target.is_none(),
                        ) {
                            op_err = Some(err.to_string());
                            break;
                        }
                    }
                    if op_err.is_none() {
                        for (cat, ids) in &diff.reorders {
                            if let Err(err) = client.reorder_channels(
                                &space.id,
                                &space.managing_app,
                                cat.as_deref(),
                                ids,
                            ) {
                                op_err = Some(err.to_string());
                                break;
                            }
                        }
                    }
                    if op_err.is_none() {
                        if let Some(order) = &diff.category_order {
                            if let Err(err) =
                                client.reorder_categories(&space.id, &space.managing_app, order)
                            {
                                op_err = Some(err.to_string());
                            }
                        }
                    }

                    if let Some(err) = op_err {
                        let refreshed_channels =
                            client.list_channels(&space.id, &space.managing_app).ok();
                        let refreshed_categories =
                            client.list_categories(&space.id, &space.managing_app).ok();
                        let cache = {
                            let mut state = store.inner.lock();
                            state.admin_busy = false;
                            state.admin_error = Some(err);
                            if let Some(chs) = refreshed_channels {
                                state.channels_by_space.insert(space.id.clone(), chs);
                            }
                            if let Some(cats) = refreshed_categories {
                                state.categories_by_space.insert(space.id.clone(), cats);
                            }
                            state.refresh_open_admin_sheet(&space.id);
                            state.commit_snapshot();
                            state.to_workspace_cache()
                        };
                        let _ = store.local_store.save_workspace_cache(&cache);
                        store.wake_both();
                        return;
                    }

                    // Keep the optimistic layout visible and persist it immediately while
                    // waiting for AppView indexing to catch up.
                    let optimistic_cache = {
                        let mut state = store.inner.lock();
                        if state.layout_generation == generation {
                            state.admin_busy = false;
                            state.admin_error = None;
                            state.refresh_open_admin_sheet(&space.id);
                            state.commit_snapshot();
                            Some(state.to_workspace_cache())
                        } else {
                            None
                        }
                    };
                    if let Some(cache) = optimistic_cache {
                        let _ = store.local_store.save_workspace_cache(&cache);
                        store.wake_both();
                    }

                    let mut last_channels: Option<Vec<Channel>> = None;
                    let mut last_categories: Option<Vec<SpaceCategory>> = None;
                    for delay_ms in [700u64, 1500, 3000] {
                        std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                        if store.inner.lock().layout_generation != generation {
                            return;
                        }
                        let chs_res = client.list_channels(&space.id, &space.managing_app).ok();
                        let cats_res = client.list_categories(&space.id, &space.managing_app).ok();
                        if let Some(chs) = &chs_res {
                            last_channels = Some(chs.clone());
                        }
                        if let Some(cats) = &cats_res {
                            last_categories = Some(cats.clone());
                        }
                        if let (Some(cats), Some(chs)) = (cats_res, chs_res) {
                            let (srv_cats, srv_groups) = current_channel_layout(&cats, &chs);
                            if srv_cats == desired_categories && srv_groups == desired_groups {
                                let cache = {
                                    let mut state = store.inner.lock();
                                    if state.layout_generation != generation {
                                        return;
                                    }
                                    state.categories_by_space.insert(space.id.clone(), cats);
                                    state.channels_by_space.insert(space.id.clone(), chs);
                                    state.refresh_open_admin_sheet(&space.id);
                                    state.commit_snapshot();
                                    state.to_workspace_cache()
                                };
                                let _ = store.local_store.save_workspace_cache(&cache);
                                store.wake_both();
                                return;
                            }
                        }
                    }

                    let cache = {
                        let mut state = store.inner.lock();
                        if state.layout_generation != generation {
                            return;
                        }
                        if let Some(cats) = last_categories {
                            state.categories_by_space.insert(space.id.clone(), cats);
                        }
                        if let Some(chs) = last_channels {
                            state.channels_by_space.insert(space.id.clone(), chs);
                        }
                        state.admin_error = Some(
                            "Saved, but the server still shows the old order. Try again in a moment."
                                .to_string(),
                        );
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                        state.to_workspace_cache()
                    };
                    let _ = store.local_store.save_workspace_cache(&cache);
                    store.wake_both();
                });
            }
            BgJob::DeleteChannel { space, channel_id } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.delete_channel(&channel_id, &space.managing_app);
                    let refreshed = if res.is_ok() {
                        client.list_channels(&space.id, &space.managing_app).ok()
                    } else {
                        None
                    };
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(()) => {
                                if let Some(chs) = refreshed {
                                    state.channels_by_space.insert(space.id.clone(), chs);
                                } else if let Some(chs) = state.channels_by_space.get_mut(&space.id) {
                                    chs.retain(|c| c.id != channel_id);
                                }
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::CreateCategory { space, name } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.create_category(&space.id, &space.managing_app, &name);
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(cat) => state
                                .categories_by_space
                                .entry(space.id.clone())
                                .or_default()
                                .push(cat),
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::UpdateCategory {
                space,
                category_rkey,
                name,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.update_category(
                        &space.id,
                        &space.managing_app,
                        &category_rkey,
                        &name,
                    );
                    let refreshed = if res.is_ok() {
                        client.list_channels(&space.id, &space.managing_app).ok()
                    } else {
                        None
                    };
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(updated) => {
                                if let Some(cats) = state.categories_by_space.get_mut(&space.id) {
                                    if let Some(c) = cats.iter_mut().find(|c| c.rkey == category_rkey) {
                                        *c = updated;
                                    }
                                }
                                if let Some(chs) = refreshed {
                                    state.channels_by_space.insert(space.id.clone(), chs);
                                }
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::DeleteCategory {
                space,
                category_rkey,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.delete_category(&space.id, &space.managing_app, &category_rkey);
                    let refreshed = if res.is_ok() {
                        client.list_channels(&space.id, &space.managing_app).ok()
                    } else {
                        None
                    };
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(()) => {
                                if let Some(cats) = state.categories_by_space.get_mut(&space.id) {
                                    cats.retain(|c| c.rkey != category_rkey);
                                }
                                if let Some(chs) = refreshed {
                                    state.channels_by_space.insert(space.id.clone(), chs);
                                }
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::DeleteInvitation { space, code } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.delete_invitation(&space.id, &space.managing_app, &code);
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(()) => {
                                if let Some(invs) = state.invitations_by_space.get_mut(&space.id) {
                                    invs.retain(|i| i.code != code);
                                }
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::KickMember { space, did, reason } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.kick_member(
                        &space.id,
                        &space.managing_app,
                        &did,
                        reason.as_deref(),
                    );
                    let log_refreshed = if res.is_ok() && space.has_permission("moderation.viewLog") {
                        client.list_moderation_log(&space.id, &space.managing_app).ok()
                    } else {
                        None
                    };
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(()) => {
                                if let Some(ms) = state.members_by_space.get_mut(&space.id) {
                                    ms.retain(|m| m.did != did);
                                }
                                if let Some(l) = log_refreshed {
                                    state.mod_log_by_space.insert(space.id.clone(), l);
                                }
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Success,
                                });
                            }
                            Err(err) => {
                                state.admin_error = Some(err.to_string());
                                state.feed_banner = Some(format!("Kick failed: {err}"));
                            }
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::BanMember {
                space,
                did,
                reason,
                hide_messages,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.ban_member(
                        &space.id,
                        &space.managing_app,
                        &did,
                        reason.as_deref(),
                        hide_messages.as_deref(),
                    );
                    let bans_refreshed = if res.is_ok() {
                        client.list_bans(&space.id, &space.managing_app).ok()
                    } else {
                        None
                    };
                    let log_refreshed = if res.is_ok() && space.has_permission("moderation.viewLog") {
                        client.list_moderation_log(&space.id, &space.managing_app).ok()
                    } else {
                        None
                    };
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(()) => {
                                if let Some(ms) = state.members_by_space.get_mut(&space.id) {
                                    ms.retain(|m| m.did != did);
                                }
                                if let Some(b) = bans_refreshed {
                                    state.bans_by_space.insert(space.id.clone(), b);
                                }
                                if let Some(l) = log_refreshed {
                                    state.mod_log_by_space.insert(space.id.clone(), l);
                                }
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Success,
                                });
                            }
                            Err(err) => {
                                state.admin_error = Some(err.to_string());
                                state.feed_banner = Some(format!("Ban failed: {err}"));
                            }
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::UnbanMember { space, did, reason } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.unban_member(
                        &space.id,
                        &space.managing_app,
                        &did,
                        reason.as_deref(),
                    );
                    let log_refreshed = if res.is_ok() && space.has_permission("moderation.viewLog") {
                        client.list_moderation_log(&space.id, &space.managing_app).ok()
                    } else {
                        None
                    };
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(()) => {
                                if let Some(bs) = state.bans_by_space.get_mut(&space.id) {
                                    bs.retain(|b| b.did != did);
                                }
                                if let Some(l) = log_refreshed {
                                    state.mod_log_by_space.insert(space.id.clone(), l);
                                }
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::CreateRole {
                space,
                name,
                color,
                permissions,
                hoisted,
                mentionable,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.create_role(
                        &space.id,
                        &space.managing_app,
                        &name,
                        color.as_deref(),
                        &permissions,
                        hoisted,
                        mentionable,
                    );
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(role) => state
                                .roles_by_space
                                .entry(space.id.clone())
                                .or_default()
                                .push(role),
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::UpdateRole {
                space,
                role_rkey,
                name,
                color,
                permissions,
                hoisted,
                mentionable,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.update_role(
                        &space.id,
                        &space.managing_app,
                        &role_rkey,
                        name.as_deref(),
                        color.as_deref(),
                        Some(&permissions),
                        Some(hoisted),
                        Some(mentionable),
                    );
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(role) => {
                                if let Some(list) = state.roles_by_space.get_mut(&space.id) {
                                    if let Some(slot) = list.iter_mut().find(|r| r.rkey == role_rkey) {
                                        *slot = role;
                                    }
                                }
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::DeleteRole { space, role_rkey } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.delete_role(&space.id, &space.managing_app, &role_rkey);
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(()) => {
                                if let Some(list) = state.roles_by_space.get_mut(&space.id) {
                                    list.retain(|r| r.rkey != role_rkey);
                                }
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::SetMemberRoles { space, did, roles } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.set_member_roles(
                        &space.id,
                        &space.managing_app,
                        &did,
                        &roles,
                    );
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(updated_roles) => {
                                if let Some(ms) = state.members_by_space.get_mut(&space.id) {
                                    if let Some(m) = ms.iter_mut().find(|m| m.did == did) {
                                        m.roles = updated_roles.clone();
                                    }
                                }
                                if let Some(active) = state.active_sheet.as_mut() {
                                    if let SheetPayload::UserProfile {
                                        did: pdid,
                                        member_roles,
                                        ..
                                    } = &mut active.payload
                                    {
                                        if *pdid == did {
                                            *member_roles = updated_roles;
                                        }
                                    }
                                }
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Success,
                                });
                            }
                            Err(err) => {
                                state.admin_error = Some(err.to_string());
                                state.feed_banner = Some(format!("Role update failed: {err}"));
                            }
                        }
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::ApproveApplication { space, did } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.approve_application(&space.id, &space.managing_app, &did);
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(()) => {
                                if let Some(list) = state.applications_by_space.get_mut(&space.id) {
                                    list.retain(|a| a.did != did);
                                }
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Success,
                                });
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::DismissApplication { space, did } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.dismiss_application(&space.id, &space.managing_app, &did);
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(()) => {
                                if let Some(list) = state.applications_by_space.get_mut(&space.id) {
                                    list.retain(|a| a.did != did);
                                }
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::RefreshSpaceStructure { space } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let channels = client.list_channels(&space.id, &space.managing_app).ok();
                    let categories = client.list_categories(&space.id, &space.managing_app).ok();
                    if channels.is_none() && categories.is_none() {
                        return;
                    }
                    let cache = {
                        let mut state = store.inner.lock();
                        if state.admin_busy {
                            return;
                        }
                        if let Some(chs) = channels {
                            state.channels_by_space.insert(space.id.clone(), chs);
                        }
                        if let Some(cats) = categories {
                            state.categories_by_space.insert(space.id.clone(), cats);
                        }
                        state.refresh_open_channel_sheet();
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                        state.to_workspace_cache()
                    };
                    store.save_workspace_cache_async(cache);
                    store.wake_both();
                });
            }
            BgJob::RefreshInvitations { space } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let Ok(invs) = client.list_invitations(&space.id, &space.managing_app) else {
                        return;
                    };
                    {
                        let mut state = store.inner.lock();
                        state.invitations_by_space.insert(space.id.clone(), invs);
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::SetCommunityOrder { order } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || match client.set_community_order(&order) {
                    Ok(prefs_space) => {
                        store.notify_wrote_to(&prefs_space, None);
                    }
                    Err(err) => {
                        {
                            let mut state = store.inner.lock();
                            state.feed_banner = Some(format!("Failed to save space order: {err}"));
                            state.commit_snapshot();
                        }
                        store.wake_both();
                    }
                });
            }
            BgJob::SetMute { subject, muted } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || match client.set_mute(&subject, muted) {
                    Ok(prefs_space) => {
                        store.notify_wrote_to(&prefs_space, None);
                    }
                    Err(err) => {
                        {
                            let mut state = store.inner.lock();
                            state.feed_banner = Some(format!("Failed to update mute: {err}"));
                            state.commit_snapshot();
                        }
                        store.wake_both();
                    }
                });
            }
            BgJob::RefreshBans { space } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let Ok(bans) = client.list_bans(&space.id, &space.managing_app) else {
                        return;
                    };
                    {
                        let mut state = store.inner.lock();
                        state.bans_by_space.insert(space.id.clone(), bans);
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::RefreshAfterReconnect { space, channel_id } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let channels = client.list_channels(&space.id, &space.managing_app).ok();
                    let categories = client.list_categories(&space.id, &space.managing_app).ok();
                    let threads_page = client
                        .list_threads_page(&space.id, &space.managing_app, None, 100, None)
                        .ok();
                    let unreads = client
                        .list_unread_status(Some(&space.id), &space.managing_app)
                        .ok();
                    let members_page = client
                        .list_members_page(&space.id, &space.managing_app, 100, None)
                        .ok();
                    let messages_page = if channel_id.is_empty() {
                        None
                    } else {
                        client
                            .list_messages_page(&channel_id, &space.managing_app, 50, None)
                            .ok()
                    };
                    let unread_notifications = client.get_unread_notification_count().ok();
                    let fetched_prefs = client.get_preferences().ok();
                    if let Some(ref page) = messages_page {
                        hydrate_missing_emojis(&client, &store, &page.messages);
                        discover_packs_from_messages(&client, &store, &page.messages);
                    }
                    let (cache, saved_msgs) = {
                        let mut state = store.inner.lock();
                        if !state.admin_busy {
                            if let Some(chs) = channels {
                                state.channels_by_space.insert(space.id.clone(), chs);
                            }
                            if let Some(cats) = categories {
                                state.categories_by_space.insert(space.id.clone(), cats);
                            }
                        }
                        if let Some(tp) = threads_page {
                            state.threads_by_space.insert(space.id.clone(), tp.threads);
                            state
                                .threads_cursor_by_space
                                .insert(space.id.clone(), tp.cursor);
                        }
                        if let Some(us) = unreads {
                            for u in us {
                                state.unread_by_channel.insert(u.channel_id.clone(), u);
                            }
                        }
                        if let Some(mp) = members_page {
                            if !mp.members.is_empty() {
                                state.members_by_space.insert(space.id.clone(), mp.members);
                            }
                            state
                                .members_cursor_by_space
                                .insert(space.id.clone(), mp.cursor);
                        }
                        let mut persist_msgs = None;
                        if let Some(page) = messages_page {
                            state.cache_channel_messages(channel_id.clone(), page.messages.clone());
                            state
                                .next_cursor_by_channel
                                .insert(channel_id.clone(), page.cursor);
                            if state.active_channel_id == channel_id {
                                state.messages = page.messages.clone();
                                state.is_loading_messages = false;
                            }
                            persist_msgs = Some((channel_id.clone(), page.messages));
                        }
                        if let Some(count) = unread_notifications {
                            state.unread_notifications = count;
                        }
                        if let Some(prefs) = fetched_prefs {
                            state.apply_actor_preferences(prefs);
                        }
                        state.refresh_open_channel_sheet();
                        state.refresh_open_admin_sheet(&space.id);
                        state.refresh_open_profile_sheets();
                        state.commit_snapshot();
                        (state.to_workspace_cache(), persist_msgs)
                    };
                    if let Some((cid, msgs)) = saved_msgs {
                        let _ = store.local_store.save_messages(&cid, &msgs);
                    }
                    store.save_workspace_cache_async(cache);
                    store.wake_both();
                    store.queue_media_for_snapshot();
                });
            }
            BgJob::RefreshChannelSilent { space, channel_id } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let Ok(page) =
                        client.list_messages_page(&channel_id, &space.managing_app, 50, None)
                    else {
                        return;
                    };
                    hydrate_missing_emojis(&client, &store, &page.messages);
                    discover_packs_from_messages(&client, &store, &page.messages);
                    {
                        let mut state = store.inner.lock();
                        state.cache_channel_messages(channel_id.clone(), page.messages.clone());
                        state
                            .next_cursor_by_channel
                            .insert(channel_id.clone(), page.cursor);
                        if state.active_channel_id == channel_id {
                            state.messages = page.messages.clone();
                            state.is_loading_messages = false;
                        }
                        state.commit_snapshot();
                    }
                    let _ = store.local_store.save_messages(&channel_id, &page.messages);
                    store.wake_both();
                    store.queue_media_for_snapshot();
                });
            }
            BgJob::SignOut => {
                store.live_sync_gen.fetch_add(1, Ordering::AcqRel);
                store.live_sync_connected_once.store(false, Ordering::Release);
                store.live_sync_url.lock().clear();
                store.live_sync_aud.lock().clear();
                if let Some(mut handle) = store.live_sync.lock().take() {
                    std::thread::spawn(move || {
                        handle.stop();
                    });
                }
                *store.live_client.lock() = None;
                let _ = store.local_store.clear_session();
                let _ = store.local_store.clear_workspace_cache();
            }
            BgJob::StartOAuth {
                handle,
                appview_url,
            } => {
                std::thread::spawn(move || {
                    let result = build_http_client()
                        .and_then(|http| begin_oauth(&http, &handle, &appview_url));
                    match result {
                        Ok((auth_url, pending)) => {
                            {
                                let mut state = store.inner.lock();
                                state.pending_oauth = Some(pending);
                                state.auth_status = AuthStatus::SigningIn {
                                    stage: "Waiting for browser authorization…".to_string(),
                                };
                                state.pending_actions.push(UiAction::OpenAuthUrl {
                                    url: auth_url,
                                    callback_scheme: NATIVE_CALLBACK_SCHEME.to_string(),
                                });
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.auth_status = AuthStatus::SignedOut;
                                state.auth_error = Some(err.to_string());
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::CompleteOAuth { pending, url } => {
                std::thread::spawn(move || {
                    let result = build_http_client()
                        .and_then(|http| complete_oauth(&http, &pending, &url));
                    match result {
                        Ok(session) => store.finish_sign_in(session),
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.auth_status = AuthStatus::SignedOut;
                                state.auth_error = Some(err.to_string());
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::LoginAppPassword {
                identifier,
                app_password,
                pds_url,
                appview_url,
            } => {
                std::thread::spawn(move || {
                    let result = build_http_client().and_then(|http| {
                        login_with_app_password(
                            &http,
                            &identifier,
                            &app_password,
                            pds_url.as_deref(),
                            &appview_url,
                        )
                    });
                    match result {
                        Ok(session) => store.finish_sign_in(session),
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.auth_status = AuthStatus::SignedOut;
                                state.auth_error = Some(err.to_string());
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::LoadMoreMembers { space, cursor } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.list_members_page(
                        &space.id,
                        &space.managing_app,
                        100,
                        Some(&cursor),
                    );
                    let mut avatar_urls = Vec::new();
                    {
                        let mut state = store.inner.lock();
                        state.loading_more_members_spaces.remove(&space.id);
                        if let Ok(page) = res {
                            let list = state
                                .members_by_space
                                .entry(space.id.clone())
                                .or_default();
                            let existing: HashSet<String> =
                                list.iter().map(|m| m.did.clone()).collect();
                            for m in page.members {
                                if !existing.contains(&m.did) {
                                    if let Some(url) = m.avatar_url.clone() {
                                        avatar_urls.push(url);
                                    }
                                    list.push(m);
                                }
                            }
                            let next_cursor = if page.cursor.as_deref() == Some(cursor.as_str()) {
                                None
                            } else {
                                page.cursor
                            };
                            state
                                .members_cursor_by_space
                                .insert(space.id.clone(), next_cursor);
                        }
                        state.commit_snapshot();
                    }
                    store.wake_both();
                    if !avatar_urls.is_empty() {
                        store.queue_media_urls(avatar_urls);
                    }
                });
            }
            BgJob::LoadMoreThreads { space, cursor } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.list_threads_page(
                        &space.id,
                        &space.managing_app,
                        None,
                        100,
                        Some(&cursor),
                    );
                    {
                        let mut state = store.inner.lock();
                        state.loading_more_threads_spaces.remove(&space.id);
                        if let Ok(page) = res {
                            let list = state
                                .threads_by_space
                                .entry(space.id.clone())
                                .or_default();
                            let existing: HashSet<String> =
                                list.iter().map(|t| t.id.clone()).collect();
                            for t in page.threads {
                                if !existing.contains(&t.id) {
                                    list.push(t);
                                }
                            }
                            let next_cursor = if page.cursor.as_deref() == Some(cursor.as_str()) {
                                None
                            } else {
                                page.cursor
                            };
                            state
                                .threads_cursor_by_space
                                .insert(space.id.clone(), next_cursor);
                        }
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::LoadSpace { space } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let (members, members_cursor) = client
                        .list_members_page(&space.id, &space.managing_app, 100, None)
                        .map(|p| (p.members, p.cursor))
                        .unwrap_or_default();
                    let mut space_emoji_uris = Vec::new();
                    let mut fetched_space_packs = Vec::new();
                    if let Ok(catalog) = client.get_emoji_catalog(&space.id) {
                        let mut state = store.inner.lock();
                        for em in catalog.emojis {
                            space_emoji_uris.push(em.uri.clone());
                            state.emoji_registry.insert(em.uri.clone(), em);
                        }
                        fetched_space_packs = catalog.packs;
                        state.invalidate_emoji_cache();
                    }
                    let channels_res = client.list_channels(&space.id, &space.managing_app);
                    let (fetched_threads, threads_cursor) = client
                        .list_threads_page(&space.id, &space.managing_app, None, 100, None)
                        .map(|p| (p.threads, p.cursor))
                        .unwrap_or_default();
                    let fetched_unreads = client
                        .list_unread_status(Some(&space.id), &space.managing_app)
                        .unwrap_or_default();
                    match channels_res {
                        Ok(channels) => {
                            let preferred_ch_id = store
                                .inner
                                .lock()
                                .last_channel_by_space
                                .get(&space.id)
                                .cloned();
                            let target_ch_id = preferred_ch_id
                                .filter(|id| {
                                    channels.iter().any(|c| &c.id == id)
                                        || fetched_threads.iter().any(|t| &t.id == id)
                                })
                                .or_else(|| {
                                    channels
                                        .iter()
                                        .find(|c| c.kind == ChannelKind::Text)
                                        .or_else(|| channels.first())
                                        .map(|c| c.id.clone())
                                });
                            let (messages, next_cursor) = if let Some(ch_id) = &target_ch_id {
                                client
                                    .list_messages_page(ch_id, &space.managing_app, 50, None)
                                    .map(|p| (p.messages, p.cursor))
                                    .unwrap_or_default()
                            } else {
                                (Vec::new(), None)
                            };
                            hydrate_missing_emojis(&client, &store, &messages);
                            discover_packs_from_messages(&client, &store, &messages);
                            let active_ch_id = target_ch_id.unwrap_or_default();
                            let (workspace_to_save, read_job) = {
                                let mut state = store.inner.lock();
                                if !active_ch_id.is_empty() {
                                    state.cache_channel_messages(
                                        active_ch_id.clone(),
                                        messages.clone(),
                                    );
                                    state
                                        .next_cursor_by_channel
                                        .insert(active_ch_id.clone(), next_cursor);
                                    state
                                        .last_channel_by_space
                                        .insert(space.id.clone(), active_ch_id.clone());
                                }
                                state
                                    .channels_by_space
                                    .insert(space.id.clone(), channels);
                                state
                                    .threads_by_space
                                    .insert(space.id.clone(), fetched_threads);
                                state
                                    .threads_cursor_by_space
                                    .insert(space.id.clone(), threads_cursor);
                                if !members.is_empty() {
                                    state.members_by_space.insert(space.id.clone(), members);
                                }
                                state
                                    .members_cursor_by_space
                                    .insert(space.id.clone(), members_cursor);
                                for u in fetched_unreads {
                                    state.unread_by_channel.insert(u.channel_id.clone(), u);
                                }
                                if !space_emoji_uris.is_empty() {
                                    state
                                        .space_emoji_uris
                                        .insert(space.id.clone(), space_emoji_uris);
                                }
                                if !fetched_space_packs.is_empty() {
                                    state
                                        .space_packs
                                        .insert(space.id.clone(), fetched_space_packs);
                                }
                                let mut rj = None;
                                if state.active_space_id == space.id {
                                    state.active_channel_id = active_ch_id.clone();
                                    state.messages = messages.clone();
                                    state.is_loading_messages = false;
                                    state.scroll_to_bottom_seq += 1;
                                    if !active_ch_id.is_empty() {
                                        rj = state.mark_channel_read(&active_ch_id);
                                    }
                                }
                                state.commit_snapshot();
                                (state.to_workspace_cache(), rj)
                            };
                            if let Some(job) = read_job {
                                Self::run_bg_job(&store, job);
                            }
                            if !active_ch_id.is_empty() {
                                let _ = store.local_store.save_messages(&active_ch_id, &messages);
                            }
                            let _ = store.local_store.save_workspace_cache(&workspace_to_save);
                            store.wake_both();
                            store.queue_media_for_snapshot();
                            if !active_ch_id.is_empty() {
                                Self::restart_live_sync(
                                    Arc::clone(&store),
                                    Arc::clone(&client),
                                    space.clone(),
                                    active_ch_id,
                                );
                            }
                            Self::spawn_preload_space_channels(store, client, space);
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.is_loading_messages = false;
                                state.feed_banner = Some(format!("Failed to load channels: {err}"));
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::CreateThread {
                space,
                channel_id,
                name,
                anchor,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    match client.create_thread(
                        &space.id,
                        &space.managing_app,
                        &channel_id,
                        &name,
                        anchor.as_ref(),
                    ) {
                        Ok(created) => {
                            let new_id = created.id.clone();
                            {
                                let mut state = store.inner.lock();
                                let entry = state
                                    .threads_by_space
                                    .entry(space.id.clone())
                                    .or_default();
                                entry.retain(|t| t.id != new_id);
                                entry.insert(0, created);
                                if !state.active_channel_id.is_empty() && !state.messages.is_empty()
                                {
                                    let prev_ch = state.active_channel_id.clone();
                                    let prev_msgs = state.messages.clone();
                                    state.cache_channel_messages(prev_ch, prev_msgs);
                                }
                                state.active_space_id = space.id.clone();
                                state.active_channel_id = new_id.clone();
                                state.messages.clear();
                                state.messages_by_channel.insert(new_id.clone(), Vec::new());
                                state.is_loading_messages = false;
                                state.feed_banner = None;
                                state.reply_target = None;
                                state.editing_target = None;
                                state.pending_attachments.clear();
                                state.draft_revision += 1;
                                state.scroll_to_bottom_seq += 1;
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Success,
                                });
                                state.commit_snapshot();
                            }
                            store.wake_both();
                            Self::restart_live_sync(store, client, space, new_id);
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.is_loading_messages = false;
                                state.feed_banner = Some(format!("Failed to create thread: {err}"));
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::SetThreadFollowing {
                space,
                thread_id,
                follow,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = if follow {
                        client.follow_thread(&thread_id, &space.managing_app)
                    } else {
                        client.unfollow_thread(&thread_id, &space.managing_app)
                    };
                    if let Err(err) = res {
                        {
                            let mut state = store.inner.lock();
                            if let Some(list) = state.threads_by_space.get_mut(&space.id) {
                                if let Some(t) = list.iter_mut().find(|t| t.id == thread_id) {
                                    t.following = !follow;
                                }
                            }
                            state.refresh_open_channel_sheet();
                            state.feed_banner = Some(format!("Failed to update follow: {err}"));
                            state.commit_snapshot();
                        }
                        store.wake_both();
                    }
                });
            }
            BgJob::UpdateThread {
                space,
                thread_id,
                closed,
                locked,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    match client.update_thread(
                        &thread_id,
                        &space.managing_app,
                        None,
                        closed,
                        locked,
                    ) {
                        Ok(updated) => {
                            {
                                let mut state = store.inner.lock();
                                let entry = state
                                    .threads_by_space
                                    .entry(space.id.clone())
                                    .or_default();
                                if let Some(slot) = entry.iter_mut().find(|t| t.id == updated.id) {
                                    *slot = updated;
                                } else {
                                    entry.insert(0, updated);
                                }
                                state.refresh_open_channel_sheet();
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.feed_banner = Some(format!("Failed to update thread: {err}"));
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::DeleteThread { space, thread_id } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    match client.delete_thread(&thread_id, &space.managing_app) {
                        Ok(()) => {
                            let next_channel = {
                                let mut state = store.inner.lock();
                                let parent_ch = state
                                    .threads_by_space
                                    .get(&space.id)
                                    .and_then(|list| list.iter().find(|t| t.id == thread_id))
                                    .map(|t| t.channel_id.clone());
                                if let Some(list) = state.threads_by_space.get_mut(&space.id) {
                                    list.retain(|t| t.id != thread_id);
                                }
                                let switched = if state.active_channel_id == thread_id {
                                    let fallback = parent_ch.or_else(|| {
                                        state
                                            .channels_by_space
                                            .get(&space.id)
                                            .and_then(|chs| chs.first())
                                            .map(|c| c.id.clone())
                                    });
                                    if let Some(target_ch) = fallback {
                                        state.switch_to_channel(
                                            space.id.clone(),
                                            target_ch.clone(),
                                            &store.demo_client,
                                            &store.local_store,
                                        );
                                        Some(target_ch)
                                    } else {
                                        state.commit_snapshot();
                                        None
                                    }
                                } else {
                                    state.commit_snapshot();
                                    None
                                };
                                switched
                            };
                            store.wake_both();
                            if let Some(ch_id) = next_channel {
                                Self::restart_live_sync(store, client, space, ch_id);
                            }
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.feed_banner = Some(format!("Failed to delete thread: {err}"));
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::PutReadCursor {
                space,
                channel_id,
                cursor,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    if let Ok(statuses) = client.put_read_cursors(
                        &space.id,
                        &space.managing_app,
                        &[(&channel_id, &cursor)],
                    ) {
                        {
                            let mut state = store.inner.lock();
                            for u in statuses {
                                state.unread_by_channel.insert(u.channel_id.clone(), u);
                            }
                            state.commit_snapshot();
                        }
                        store.wake_both();
                    }
                });
            }
            BgJob::LoadChannel { space, channel_id } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    match client.list_messages_page(&channel_id, &space.managing_app, 50, None) {
                        Ok(page) => {
                            let messages = page.messages;
                            let next_cursor = page.cursor;
                            hydrate_missing_emojis(&client, &store, &messages);
                            discover_packs_from_messages(&client, &store, &messages);
                            let (workspace_to_save, read_job) = {
                                let mut state = store.inner.lock();
                                state.cache_channel_messages(channel_id.clone(), messages.clone());
                                state
                                    .next_cursor_by_channel
                                    .insert(channel_id.clone(), next_cursor);
                                let mut rj = None;
                                if state.active_channel_id == channel_id {
                                    state.messages = messages.clone();
                                    state.is_loading_messages = false;
                                    state.scroll_to_bottom_seq += 1;
                                    rj = state.mark_channel_read(&channel_id);
                                }
                                state.commit_snapshot();
                                (state.to_workspace_cache(), rj)
                            };
                            if let Some(job) = read_job {
                                Self::run_bg_job(&store, job);
                            }
                            let _ = store.local_store.save_messages(&channel_id, &messages);
                            let _ = store.local_store.save_workspace_cache(&workspace_to_save);
                            store.wake_both();
                            store.queue_media_for_snapshot();
                            Self::restart_live_sync(store, client, space, channel_id);
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                if state.active_channel_id == channel_id {
                                    state.is_loading_messages = false;
                                    state.feed_banner =
                                        Some(format!("Failed to load messages: {err}"));
                                }
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::SendMessage {
                space,
                channel_id,
                text,
                facets,
                parent_uri,
                attachments,
                local_id,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    match client.send_message(
                        &channel_id,
                        &space.managing_app,
                        &text,
                        &facets,
                        parent_uri.as_deref(),
                        &attachments,
                    ) {
                        Ok(real_rkey) => {
                            let _ = store.local_store.save_session(&client.current_session());
                            let to_persist = {
                                let mut state = store.inner.lock();
                                state.outgoing_messages.remove(&local_id);
                                let reconcile = |list: &mut Vec<Message>| {
                                    if list.iter().any(|m| m.id == real_rkey) {
                                        list.retain(|m| m.id != local_id);
                                    } else if let Some(msg) =
                                        list.iter_mut().find(|m| m.id == local_id)
                                    {
                                        msg.id = real_rkey.clone();
                                    }
                                };
                                if state.active_channel_id == channel_id {
                                    reconcile(&mut state.messages);
                                }
                                if let Some(cached) = state.messages_by_channel.get_mut(&channel_id)
                                {
                                    reconcile(cached);
                                }
                                state.feed_banner = None;
                                state.commit_snapshot();
                                if state.active_channel_id == channel_id {
                                    Some((channel_id.clone(), state.messages.clone()))
                                } else {
                                    state
                                        .messages_by_channel
                                        .get(&channel_id)
                                        .map(|m| (channel_id.clone(), m.clone()))
                                }
                            };
                            if let Some((ch, msgs)) = to_persist {
                                let _ = store.local_store.save_messages(&ch, &msgs);
                            }
                            store.notify_wrote_to(&channel_id, None);
                            store.wake_both();
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                if let Some(rec) = state.outgoing_messages.get_mut(&local_id) {
                                    rec.state = DeliveryStateModel::Failed;
                                    rec.error = Some(err.to_string());
                                }
                                state.feed_banner = Some(format!("Send failed: {err}"));
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::MediumImpact,
                                });
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::EditMessage {
                space,
                channel_id,
                rkey,
                text,
                facets,
                created_at_iso,
                parent_uri,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    match client.edit_message(
                        &channel_id,
                        &space.managing_app,
                        &rkey,
                        &text,
                        &facets,
                        &created_at_iso,
                        parent_uri.as_deref(),
                    ) {
                        Ok(updated_at) => {
                            let _ = store.local_store.save_session(&client.current_session());
                            {
                                let mut state = store.inner.lock();
                                if let Some(msg) = state.messages.iter_mut().find(|m| m.id == rkey)
                                {
                                    msg.updated_at_iso = Some(updated_at);
                                }
                                state.feed_banner = None;
                                state.commit_snapshot();
                            }
                            store.notify_wrote_to(&channel_id, None);
                            store.wake_both();
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.feed_banner = Some(format!("Edit failed: {err}"));
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::DeleteMessage {
                space,
                channel_id,
                rkey,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    match client.delete_message(&channel_id, &space.managing_app, &rkey) {
                        Ok(()) => {
                            store.notify_wrote_to(&channel_id, None);
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.feed_banner = Some(format!("Delete failed: {err}"));
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::LoadUserProfile { sheet_id, did } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.get_actor_profile(&did);
                    let space_for_roles = {
                        let state = store.inner.lock();
                        state
                            .active_space()
                            .filter(|s| {
                                s.has_permission("role.manage")
                                    && !state.roles_by_space.contains_key(&s.id)
                            })
                            .cloned()
                    };
                    let fetched_roles = space_for_roles
                        .as_ref()
                        .and_then(|sp| client.list_roles(&sp.id, &sp.managing_app).ok());
                    let mut avatar_url = None;
                    {
                        let mut state = store.inner.lock();
                        if let (Some(sp), Some(roles)) = (space_for_roles, fetched_roles) {
                            state.roles_by_space.insert(sp.id, roles);
                        }
                        if let Ok(profile) = res {
                            avatar_url = profile.avatar_url.clone();
                            state.profile_cache.insert(did.clone(), profile);
                        }
                        if let Some(active) = state.active_sheet.as_ref() {
                            if active.id == sheet_id {
                                let detent = active.detent;
                                let payload = state.build_user_profile_payload(&did, false);
                                state.active_sheet = Some(ActiveSheetSnapshot {
                                    id: sheet_id,
                                    detent,
                                    payload,
                                });
                            }
                        }
                        state.commit_snapshot();
                    }
                    store.wake_both();
                    if let Some(url) = avatar_url {
                        store.queue_media_urls(vec![url]);
                    }
                });
            }
            BgJob::LoadMessageReactions {
                sheet_id,
                space,
                channel_id,
                message_author,
                message_rkey,
                message_id,
                initial_emoji,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.list_reactions(
                        &channel_id,
                        &space.managing_app,
                        &message_author,
                        &message_rkey,
                        None,
                    );
                    {
                        let mut state = store.inner.lock();
                        match res {
                            Ok(reactions) => {
                                let updated_msg = if let Some(msg) =
                                    state.messages.iter_mut().find(|m| m.id == message_id)
                                {
                                    msg.reactions = reactions;
                                    Some(msg.clone())
                                } else {
                                    None
                                };
                                if let Some(active) = state.active_sheet.as_ref() {
                                    if active.id == sheet_id {
                                        let detent = active.detent;
                                        if let Some(msg) = updated_msg {
                                            let payload = state.build_reactions_payload(
                                                &msg,
                                                initial_emoji,
                                                false,
                                            );
                                            state.active_sheet = Some(ActiveSheetSnapshot {
                                                id: sheet_id,
                                                detent,
                                                payload,
                                            });
                                        }
                                    }
                                }
                            }
                            Err(_) => {
                                if let Some(active) = state.active_sheet.as_mut() {
                                    if active.id == sheet_id {
                                        if let SheetPayload::MessageReactions {
                                            is_loading, ..
                                        } = &mut active.payload
                                        {
                                            *is_loading = false;
                                        }
                                    }
                                }
                            }
                        }
                        state.commit_snapshot();
                    }
                    store.wake_both();
                    store.queue_media_for_snapshot();
                });
            }
            BgJob::AddReaction {
                space,
                channel_id,
                author_did,
                rkey,
                uri,
                emoji,
                custom_emoji,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let ce_ref = custom_emoji
                        .as_ref()
                        .map(|(u, c)| (u.as_str(), c.as_deref()));
                    match client.add_reaction(
                        &channel_id,
                        &space.managing_app,
                        &author_did,
                        &rkey,
                        &uri,
                        &emoji,
                        ce_ref,
                    ) {
                        Ok(rx_rkey) => {
                            store
                                .inner
                                .lock()
                                .my_reaction_rkeys
                                .insert((channel_id.clone(), rkey, emoji), rx_rkey);
                            store.notify_wrote_to(&channel_id, None);
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.feed_banner = Some(format!("Reaction failed: {err}"));
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::RemoveReaction {
                space,
                channel_id,
                target_rkey,
                emoji,
                known_reaction_rkey,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    match client.remove_reaction(
                        &channel_id,
                        &space.managing_app,
                        &target_rkey,
                        &emoji,
                        known_reaction_rkey.as_deref(),
                    ) {
                        Ok(()) => {
                            store.notify_wrote_to(&channel_id, None);
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.feed_banner = Some(format!("Remove reaction failed: {err}"));
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::LoadInvitation { code, community } => {
                let Some(client) = store.live_client.lock().clone() else {
                    store.inner.lock().invite_loading.remove(&code);
                    return;
                };
                std::thread::spawn(move || {
                    match client.get_invitation(&code, community.as_deref()) {
                        Ok(details) => {
                            if let Some(icon_url) = details.community_icon_url.as_deref() {
                                let _ = store.request_media(icon_url);
                            }
                            {
                                let mut state = store.inner.lock();
                                state.invite_loading.remove(&code);
                                state.invite_cache.insert(code, details);
                                state.commit_snapshot();
                            }
                            store.wake_gpui();
                        }
                        Err(_) => {
                            store.inner.lock().invite_loading.remove(&code);
                        }
                    }
                });
            }
            BgJob::JoinInvitation {
                code,
                community_did,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    let mut state = store.inner.lock();
                    state.invite_joining.remove(&code);
                    state.feed_banner = Some("Sign in to join Spaces.".to_string());
                    state.commit_snapshot();
                    store.wake_gpui();
                    return;
                };
                std::thread::spawn(move || {
                    let resolved = match community_did {
                        Some(did) => Ok((did, None)),
                        None => client
                            .get_invitation(&code, None)
                            .map(|inv| (inv.community_did.clone(), Some(inv))),
                    };
                    let (target_did, fetched_inv) = match resolved {
                        Ok(pair) => pair,
                        Err(err) => {
                            let mut state = store.inner.lock();
                            state.invite_joining.remove(&code);
                            state.feed_banner = Some(format!("Could not load invite: {err}"));
                            state.commit_snapshot();
                            store.wake_gpui();
                            return;
                        }
                    };
                    let already_member = fetched_inv.as_ref().is_some_and(|i| i.is_member)
                        || store.inner.lock().spaces.iter().any(|s| s.id == target_did);
                    if let Some(inv) = fetched_inv {
                        let mut state = store.inner.lock();
                        state.invite_cache.insert(code.clone(), inv);
                    }

                    let join_outcome = if already_member {
                        Ok(JoinCommunityOutcome::Joined)
                    } else {
                        client.join_community(&target_did, Some(&code))
                    };
                    match join_outcome {
                        Ok(JoinCommunityOutcome::Pending) => {
                            {
                                let mut state = store.inner.lock();
                                state.invite_joining.remove(&code);
                                state.invite_status.insert(code, "Requested".to_string());
                                state.feed_banner =
                                    Some("Join request sent — waiting for approval".to_string());
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Success,
                                });
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                        Ok(JoinCommunityOutcome::Joined) => {
                            let refreshed_spaces = client.list_communities().ok();
                            let target_space = refreshed_spaces
                                .as_ref()
                                .and_then(|list| list.iter().find(|s| s.id == target_did).cloned())
                                .or_else(|| {
                                    let state = store.inner.lock();
                                    state.invite_cache.get(&code).map(|inv| Space {
                                        id: inv.community_did.clone(),
                                        handle: inv.community_handle.clone(),
                                        name: inv.community_name.clone(),
                                        description: inv.community_description.clone(),
                                        managing_app: inv.managing_app.clone(),
                                        member_count: inv.member_count.saturating_add(1),
                                        icon_url: inv.community_icon_url.clone(),
                                        banner_url: None,
                                        is_owner: false,
                                        permissions: Vec::new(),
                                        requires_approval_to_join: false,
                                        link_embeds: true,
                                    })
                                });
                            let (channels, first_msgs, first_cursor, first_ch_id) =
                                if let Some(sp) = &target_space {
                                    let chs = client
                                        .list_channels(&sp.id, &sp.managing_app)
                                        .unwrap_or_default();
                                    let first_ch = chs
                                        .iter()
                                        .find(|c| c.kind == ChannelKind::Text)
                                        .or_else(|| chs.first())
                                        .cloned();
                                    if let Some(ch) = &first_ch {
                                        let (msgs, cursor) = client
                                            .list_messages_page(&ch.id, &sp.managing_app, 50, None)
                                            .map(|p| (p.messages, p.cursor))
                                            .unwrap_or_default();
                                        hydrate_missing_emojis(&client, &store, &msgs);
                                        (chs, msgs, cursor, ch.id.clone())
                                    } else {
                                        (chs, Vec::new(), None, String::new())
                                    }
                                } else {
                                    (Vec::new(), Vec::new(), None, String::new())
                                };
                            {
                                let mut state = store.inner.lock();
                                state.invite_joining.remove(&code);
                                state.invite_status.insert(code.clone(), "Joined".to_string());
                                if let Some(inv) = state.invite_cache.get_mut(&code) {
                                    inv.is_member = true;
                                }
                                if let Some(list) = refreshed_spaces {
                                    state.spaces = list;
                                } else if let Some(sp) = target_space.clone() {
                                    if !state.spaces.iter().any(|s| s.id == sp.id) {
                                        state.spaces.push(sp);
                                    }
                                }
                                state.active_space_id = target_did.clone();
                                if !channels.is_empty() {
                                    state.channels_by_space.insert(target_did, channels);
                                }
                                if !first_ch_id.is_empty() {
                                    state.active_channel_id = first_ch_id.clone();
                                    state.cache_channel_messages(
                                        first_ch_id.clone(),
                                        first_msgs.clone(),
                                    );
                                    state
                                        .next_cursor_by_channel
                                        .insert(first_ch_id, first_cursor);
                                    state.messages = first_msgs;
                                    state.is_loading_messages = false;
                                }
                                state.feed_banner = None;
                                state.scroll_to_bottom_seq += 1;
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Success,
                                });
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                        Err(err) => {
                            let mut state = store.inner.lock();
                            state.invite_joining.remove(&code);
                            state.feed_banner = Some(format!("Could not join invite: {err}"));
                            state.commit_snapshot();
                            store.wake_gpui();
                        }
                    }
                });
            }
            BgJob::CreateSpaceInvite { sheet_id, space_id } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || match client.create_invitation(&space_id) {
                    Ok(code) => {
                        let url = invite_url_for_code(&code);
                        {
                            let mut state = store.inner.lock();
                            let is_admin = state
                                .active_sheet
                                .as_ref()
                                .is_some_and(|s| s.id == sheet_id && matches!(&s.payload, SheetPayload::SpaceAdmin { .. }));
                            if let Some(active) = state.active_sheet.as_mut() {
                                if active.id == sheet_id {
                                    if let SheetPayload::SpaceInfo {
                                        invite_url,
                                        is_creating_invite,
                                        error,
                                        ..
                                    } = &mut active.payload
                                    {
                                        *invite_url = Some(url.clone());
                                        *is_creating_invite = false;
                                        *error = None;
                                    }
                                }
                            }
                            state
                                .invitations_by_space
                                .entry(space_id.clone())
                                .or_default()
                                .insert(
                                    0,
                                    SpaceInvitation {
                                        code,
                                        created_by: String::new(),
                                        active: true,
                                        created_at: String::new(),
                                        expires_at: None,
                                        uses: 0,
                                        max_uses: None,
                                        skip_approval: false,
                                    },
                                );
                            if is_admin {
                                state.admin_busy = false;
                                state.admin_error = None;
                            }
                            state.refresh_open_admin_sheet(&space_id);
                            state.pending_actions.push(UiAction::CopyToClipboard { text: url });
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Success,
                            });
                            state.commit_snapshot();
                        }
                        store.wake_both();
                    }
                    Err(err) => {
                        {
                            let mut state = store.inner.lock();
                            let is_admin = state
                                .active_sheet
                                .as_ref()
                                .is_some_and(|s| s.id == sheet_id && matches!(&s.payload, SheetPayload::SpaceAdmin { .. }));
                            if let Some(active) = state.active_sheet.as_mut() {
                                if active.id == sheet_id {
                                    if let SheetPayload::SpaceInfo {
                                        is_creating_invite,
                                        error,
                                        ..
                                    } = &mut active.payload
                                    {
                                        *is_creating_invite = false;
                                        *error = Some(err.to_string());
                                    }
                                }
                            }
                            if is_admin {
                                state.admin_busy = false;
                                state.admin_error = Some(err.to_string());
                                state.refresh_open_admin_sheet(&space_id);
                            }
                            state.commit_snapshot();
                        }
                        store.wake_both();
                    }
                });
            }
            BgJob::LeaveSpace { sheet_id, space_id } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || match client.leave_community(&space_id) {
                    Ok(()) => {
                        let (next_space, cache) = {
                            let mut state = store.inner.lock();
                            let next = state.remove_space_locally(&space_id);
                            if state.active_sheet.as_ref().is_some_and(|s| s.id == sheet_id) {
                                state.active_sheet = None;
                                state
                                    .pending_actions
                                    .push(UiAction::DismissSheet { id: sheet_id });
                            }
                            state.feed_banner = Some("Left Space.".to_string());
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Success,
                            });
                            state.commit_snapshot();
                            (next, state.to_workspace_cache())
                        };
                        let _ = store.local_store.save_workspace_cache(&cache);
                        store.wake_both();
                        if let Some(space) = next_space {
                            Self::run_bg_job(&store, BgJob::LoadSpace { space });
                        }
                    }
                    Err(err) => {
                        {
                            let mut state = store.inner.lock();
                            if let Some(active) = state.active_sheet.as_mut() {
                                if active.id == sheet_id {
                                    if let SheetPayload::SpaceInfo {
                                        is_leaving,
                                        error,
                                        ..
                                    } = &mut active.payload
                                    {
                                        *is_leaving = false;
                                        *error = Some(err.to_string());
                                    }
                                }
                            }
                            state.commit_snapshot();
                        }
                        store.wake_both();
                    }
                });
            }
            BgJob::LoadEmojiPack {
                sheet_id,
                owner_did,
                pack_rkey,
                pack_uri,
                web_url,
                focused_emoji_uri,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    let mut state = store.inner.lock();
                    state.pack_loading.remove(&pack_uri);
                    if let Some(sid) = sheet_id {
                        if state
                            .active_sheet
                            .as_ref()
                            .is_some_and(|s| s.id == sid)
                        {
                            let existing_focused =
                                state.active_sheet.as_ref().and_then(|s| match &s.payload {
                                    SheetPayload::EmojiPack { focused_emoji, .. } => {
                                        focused_emoji.clone()
                                    }
                                    _ => None,
                                });
                            state.active_sheet = Some(ActiveSheetSnapshot {
                                id: sid,
                                detent: SheetDetent::Large,
                                payload: SheetPayload::EmojiPack {
                                    pack_uri,
                                    owner_did,
                                    name: pack_rkey,
                                    description: String::new(),
                                    emojis: Vec::new(),
                                    focused_emoji: existing_focused,
                                    is_followed: false,
                                    is_loading: false,
                                    is_updating: false,
                                    error: Some(
                                        "Sign in to browse remote Bluemoji packs.".to_string(),
                                    ),
                                    web_url,
                                },
                            });
                            state.commit_snapshot();
                        }
                    }
                    store.wake_both();
                    return;
                };
                std::thread::spawn(move || match client.get_emoji_catalog(&owner_did) {
                    Ok(catalog) => {
                        let pack = catalog
                            .packs
                            .iter()
                            .find(|p| {
                                if let Some(target_uri) = focused_emoji_uri.as_deref() {
                                    p.emoji_uris.iter().any(|u| u == target_uri)
                                } else {
                                    false
                                }
                            })
                            .or_else(|| {
                                catalog
                                    .packs
                                    .iter()
                                    .find(|p| p.uri == pack_uri || p.uri.ends_with(&format!("/{pack_rkey}")))
                            })
                            .cloned()
                            .unwrap_or_else(|| EmojiPack {
                                uri: pack_uri.clone(),
                                owner_did: owner_did.clone(),
                                name: if pack_rkey == "catalog" {
                                    "Bluemoji Pack".to_string()
                                } else {
                                    pack_rkey.clone()
                                },
                                description: String::new(),
                                emoji_uris: catalog.emojis.iter().map(|e| e.uri.clone()).collect(),
                                follow_rkey: None,
                            });
                        let emoji_map: HashMap<String, CustomEmoji> = catalog
                            .emojis
                            .iter()
                            .cloned()
                            .map(|e| (e.uri.clone(), e))
                            .collect();
                        let mut pack_emojis: Vec<CustomEmoji> = Vec::new();
                        for uri in &pack.emoji_uris {
                            if let Some(em) = emoji_map.get(uri) {
                                let mut with_pack = em.clone();
                                if with_pack.pack_name.is_none() {
                                    with_pack.pack_name = Some(pack.name.clone());
                                }
                                pack_emojis.push(with_pack);
                            }
                        }
                        if pack_emojis.is_empty() && !catalog.emojis.is_empty() {
                            pack_emojis = catalog.emojis.clone();
                        }

                        {
                            let mut state = store.inner.lock();
                            state.pack_loading.remove(&pack_uri);
                            for em in catalog.emojis {
                                state.emoji_registry.insert(em.uri.clone(), em);
                            }
                            for em in &pack_emojis {
                                state.emoji_registry.insert(em.uri.clone(), em.clone());
                            }
                            state.cache_pack(pack.uri.clone(), (pack.clone(), pack_emojis.clone()));
                            if pack.uri != pack_uri {
                                state.cache_pack(
                                    pack_uri.clone(),
                                    (pack.clone(), pack_emojis.clone()),
                                );
                            }
                            if !state.discovered_pack_uris.contains(&pack.uri) {
                                state.discovered_pack_uris.push(pack.uri.clone());
                            }
                            state.invalidate_emoji_cache();
                            let is_followed = state.followed_packs.contains_key(&pack.uri)
                                || state.followed_packs.contains_key(&pack_uri);
                            let resolved_focused = focused_emoji_uri
                                .as_deref()
                                .and_then(|u| state.emoji_registry.get(u))
                                .map(|e| custom_emoji_to_model(e, &state.media_cache))
                                .or_else(|| {
                                    state.active_sheet.as_ref().and_then(|s| match &s.payload {
                                        SheetPayload::EmojiPack { focused_emoji, .. } => {
                                            focused_emoji.clone()
                                        }
                                        _ => None,
                                    })
                                });
                            let resolved_web_url = web_url.or_else(|| {
                                let rkey = pack.uri.rsplit('/').next().unwrap_or(&pack_rkey);
                                if !pack.owner_did.is_empty() && rkey != "catalog" {
                                    Some(format!(
                                        "https://colibri.social/emoji/{}/{}",
                                        pack.owner_did, rkey
                                    ))
                                } else {
                                    None
                                }
                            });
                            if let Some(sid) = sheet_id {
                                if state
                                    .active_sheet
                                    .as_ref()
                                    .is_some_and(|s| s.id == sid)
                                {
                                    state.active_sheet = Some(ActiveSheetSnapshot {
                                        id: sid,
                                        detent: SheetDetent::Large,
                                        payload: SheetPayload::EmojiPack {
                                            pack_uri: pack.uri,
                                            owner_did: pack.owner_did,
                                            name: pack.name,
                                            description: pack.description,
                                            emojis: pack_emojis
                                                .iter()
                                                .map(|e| custom_emoji_to_model(e, &state.media_cache))
                                                .collect(),
                                            focused_emoji: resolved_focused,
                                            is_followed,
                                            is_loading: false,
                                            is_updating: false,
                                            error: None,
                                            web_url: resolved_web_url,
                                        },
                                    });
                                }
                            }
                            state.commit_snapshot();
                        }
                        store.wake_both();
                        store.queue_media_for_snapshot();
                    }
                    Err(err) => {
                        {
                            let mut state = store.inner.lock();
                            state.pack_loading.remove(&pack_uri);
                            if let Some(sid) = sheet_id {
                                let existing_focused =
                                    state.active_sheet.as_ref().and_then(|s| match &s.payload {
                                        SheetPayload::EmojiPack { focused_emoji, .. } => {
                                            focused_emoji.clone()
                                        }
                                        _ => None,
                                    });
                                if state
                                    .active_sheet
                                    .as_ref()
                                    .is_some_and(|s| s.id == sid)
                                {
                                    state.active_sheet = Some(ActiveSheetSnapshot {
                                        id: sid,
                                        detent: SheetDetent::Large,
                                        payload: SheetPayload::EmojiPack {
                                            pack_uri,
                                            owner_did,
                                            name: pack_rkey,
                                            description: String::new(),
                                            emojis: Vec::new(),
                                            focused_emoji: existing_focused,
                                            is_followed: false,
                                            is_loading: false,
                                            is_updating: false,
                                            error: Some(format!("Failed to load emoji pack: {err}")),
                                            web_url,
                                        },
                                    });
                                }
                                state.commit_snapshot();
                            }
                        }
                        store.wake_both();
                    }
                });
            }
            BgJob::ToggleFollowEmojiPack {
                sheet_id,
                pack_uri,
                existing_follow_rkey,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let result = if let Some(fk) = existing_follow_rkey {
                        client.unfollow_emoji(&fk).map(|()| None)
                    } else {
                        client.follow_emoji_subject(&pack_uri).map(Some)
                    };
                    match result {
                        Ok(new_follow_rkey) => {
                            let mut state = store.inner.lock();
                            let is_followed = if let Some(fk) = new_follow_rkey {
                                state.followed_packs.insert(pack_uri.clone(), fk);
                                true
                            } else {
                                state.followed_packs.remove(&pack_uri);
                                false
                            };
                            state.invalidate_emoji_cache();
                            if let Some(active) = state.active_sheet.as_mut() {
                                if active.id == sheet_id {
                                    if let SheetPayload::EmojiPack {
                                        is_followed: f,
                                        is_updating,
                                        error,
                                        ..
                                    } = &mut active.payload
                                    {
                                        *f = is_followed;
                                        *is_updating = false;
                                        *error = None;
                                    }
                                }
                            }
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Success,
                            });
                            state.commit_snapshot();
                        }
                        Err(err) => {
                            let mut state = store.inner.lock();
                            if let Some(active) = state.active_sheet.as_mut() {
                                if active.id == sheet_id {
                                    if let SheetPayload::EmojiPack {
                                        is_updating,
                                        error,
                                        ..
                                    } = &mut active.payload
                                    {
                                        *is_updating = false;
                                        *error = Some(format!("Pack update failed: {err}"));
                                    }
                                }
                            }
                            state.commit_snapshot();
                        }
                    }
                    store.wake_both();
                });
            }
            BgJob::SaveProfile { profile, status } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client
                        .update_profile(&profile)
                        .and_then(|_| client.set_presence_status(&status));
                    match res {
                        Ok(()) => {
                            let updated = client.current_session();
                            let _ = store.local_store.save_session(&updated);
                            {
                                let mut state = store.inner.lock();
                                state.session = AuthSession::from_persisted(&updated);
                                state.is_saving_profile = false;
                                state.profile_save_error = None;
                                let new_name = state.session.display_name().to_string();
                                let new_avatar = state.session.avatar_url().map(str::to_string);
                                for msg in &mut state.messages {
                                    if msg.is_mine {
                                        msg.author.display_name = new_name.clone();
                                        if new_avatar.is_some() || profile.clear_avatar {
                                            msg.author.avatar_url = new_avatar.clone();
                                        }
                                    }
                                }
                                if let Some(sheet) = state.active_sheet.take() {
                                    state.pending_actions.push(UiAction::DismissSheet {
                                        id: sheet.id,
                                    });
                                }
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Success,
                                });
                                state.commit_snapshot();
                            }
                            store.wake_both();
                            store.queue_media_for_snapshot();
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.is_saving_profile = false;
                                state.profile_save_error = Some(err.to_string());
                                state.refresh_open_profile_sheets();
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::SetStatus { status } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    if let Err(err) = client.set_presence_status(&status) {
                        {
                            let mut state = store.inner.lock();
                            state.feed_banner = Some(format!("Status update failed: {err}"));
                            state.commit_snapshot();
                        }
                        store.wake_both();
                    } else {
                        let _ = store.local_store.save_session(&client.current_session());
                    }
                });
            }
            BgJob::FindMessage {
                space,
                channel_id,
                target_message_id,
                start_cursor,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    const MAX_LOADED_MESSAGES: usize = 250;
                    const MAX_FIND_MESSAGE_PAGES: usize = 8;

                    let mut cursor = start_cursor;
                    let mut fetched_older: Vec<Message> = Vec::new();
                    let mut found_id: Option<String> = None;

                    for _ in 0..MAX_FIND_MESSAGE_PAGES {
                        let Ok(page) = client.list_messages_page(
                            &channel_id,
                            &space.managing_app,
                            50,
                            cursor.as_deref(),
                        ) else {
                            break;
                        };
                        if page.messages.is_empty() {
                            cursor = page.cursor;
                            break;
                        }
                        if found_id.is_none() {
                            found_id = page
                                .messages
                                .iter()
                                .find(|m| {
                                    m.id == target_message_id || m.uri == target_message_id
                                })
                                .map(|m| m.id.clone());
                        }
                        let mut combined = page.messages;
                        combined.append(&mut fetched_older);
                        fetched_older = combined;
                        cursor = page.cursor;
                        if found_id.is_some() || cursor.is_none() {
                            break;
                        }
                    }

                    hydrate_missing_emojis(&client, &store, &fetched_older);
                    let mut notify_host = false;
                    {
                        let mut state = store.inner.lock();
                        if state.active_channel_id == channel_id {
                            state.feed_banner = None;
                            if !fetched_older.is_empty() {
                                let mut seen = std::collections::HashSet::new();
                                let mut merged = Vec::with_capacity(
                                    fetched_older.len() + state.messages.len(),
                                );
                                for msg in fetched_older
                                    .into_iter()
                                    .chain(state.messages.drain(..))
                                {
                                    if seen.insert(msg.id.clone()) {
                                        merged.push(msg);
                                    }
                                }
                                if merged.len() > MAX_LOADED_MESSAGES {
                                    let len = merged.len();
                                    let start = if let Some(target_idx) = found_id
                                        .as_deref()
                                        .and_then(|id| merged.iter().position(|m| m.id == id))
                                    {
                                        target_idx
                                            .saturating_sub(MAX_LOADED_MESSAGES / 3)
                                            .min(len - MAX_LOADED_MESSAGES)
                                    } else {
                                        len - MAX_LOADED_MESSAGES
                                    };
                                    merged = merged
                                        .into_iter()
                                        .skip(start)
                                        .take(MAX_LOADED_MESSAGES)
                                        .collect();
                                }
                                state.messages = merged;
                            }
                            state
                                .next_cursor_by_channel
                                .insert(channel_id.clone(), cursor);
                            if let Some(id) = found_id {
                                state.scroll_to_message_seq += 1;
                                state.scroll_to_message_id = Some(id);
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Selection,
                                });
                                notify_host = true;
                            } else {
                                state.feed_banner = Some(
                                    "Couldn't find original message in recent history.".to_string(),
                                );
                            }
                            state.commit_snapshot();
                        }
                    }
                    if notify_host {
                        store.wake_both();
                    } else {
                        store.wake_gpui();
                    }
                    store.queue_media_for_snapshot();
                });
            }
            BgJob::LoadOlderMessages {
                space,
                channel_id,
                cursor,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    const MAX_OLDER_WINDOW: usize = 300;
                    let page_res = client.list_messages_page(
                        &channel_id,
                        &space.managing_app,
                        50,
                        Some(&cursor),
                    );
                    if let Ok(ref page) = page_res {
                        hydrate_missing_emojis(&client, &store, &page.messages);
                    }
                    {
                        let mut state = store.inner.lock();
                        if state.active_channel_id == channel_id {
                            state.is_loading_messages = false;
                            match page_res {
                                Ok(page) => {
                                    let mut seen = std::collections::HashSet::new();
                                    let mut merged = Vec::with_capacity(
                                        page.messages.len() + state.messages.len(),
                                    );
                                    for msg in page
                                        .messages
                                        .into_iter()
                                        .chain(state.messages.drain(..))
                                    {
                                        if seen.insert(msg.id.clone()) {
                                            merged.push(msg);
                                        }
                                    }
                                    if merged.len() > MAX_OLDER_WINDOW {
                                        let excess = merged.len() - MAX_OLDER_WINDOW;
                                        merged.drain(..excess);
                                    }
                                    state.messages = merged;
                                    state
                                        .next_cursor_by_channel
                                        .insert(channel_id.clone(), page.cursor);
                                }
                                Err(err) => {
                                    state.feed_banner =
                                        Some(format!("Failed to load older messages: {err}"));
                                }
                            }
                            state.commit_snapshot();
                        }
                    }
                    store.wake_gpui();
                    store.queue_media_for_snapshot();
                });
            }
        }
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
        let store = Arc::clone(self);
        let on_loaded: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            {
                let mut state = store.inner.lock();
                state.refresh_open_sheet_media_paths();
                state.commit_snapshot();
            }
            store.wake_both();
        });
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
                        LiveSyncUpdate::Disconnected(_) => {
                            if state.auth_status == AuthStatus::SignedIn {
                                state.connection_status = ConnectionStatus::Offline;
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

enum BgJob {
    StartOAuth {
        handle: String,
        appview_url: String,
    },
    CompleteOAuth {
        pending: PendingOAuthFlow,
        url: String,
    },
    LoginAppPassword {
        identifier: String,
        app_password: String,
        pds_url: Option<String>,
        appview_url: String,
    },
    LoadSpace {
        space: Space,
    },
    LoadMoreMembers {
        space: Space,
        cursor: String,
    },
    LoadMoreThreads {
        space: Space,
        cursor: String,
    },
    LoadInvitation {
        code: String,
        community: Option<String>,
    },
    JoinInvitation {
        code: String,
        community_did: Option<String>,
    },
    CreateSpaceInvite {
        sheet_id: String,
        space_id: String,
    },
    LeaveSpace {
        sheet_id: String,
        space_id: String,
    },
    LoadChannel {
        space: Space,
        channel_id: String,
    },
    PutReadCursor {
        space: Space,
        channel_id: String,
        cursor: String,
    },
    CreateThread {
        space: Space,
        channel_id: String,
        name: String,
        anchor: Option<ThreadAnchor>,
    },
    SetThreadFollowing {
        space: Space,
        thread_id: String,
        follow: bool,
    },
    UpdateThread {
        space: Space,
        thread_id: String,
        closed: Option<bool>,
        locked: Option<bool>,
    },
    DeleteThread {
        space: Space,
        thread_id: String,
    },
    FindMessage {
        space: Space,
        channel_id: String,
        target_message_id: String,
        start_cursor: Option<String>,
    },
    LoadOlderMessages {
        space: Space,
        channel_id: String,
        cursor: String,
    },
    SendMessage {
        space: Space,
        channel_id: String,
        text: String,
        facets: Vec<TextFacet>,
        parent_uri: Option<String>,
        attachments: Vec<PendingAttachment>,
        local_id: String,
    },
    EditMessage {
        space: Space,
        channel_id: String,
        rkey: String,
        text: String,
        facets: Vec<TextFacet>,
        created_at_iso: String,
        parent_uri: Option<String>,
    },
    DeleteMessage {
        space: Space,
        channel_id: String,
        rkey: String,
    },
    LoadUserProfile {
        sheet_id: String,
        did: String,
    },
    LoadMessageReactions {
        sheet_id: String,
        space: Space,
        channel_id: String,
        message_author: String,
        message_rkey: String,
        message_id: String,
        initial_emoji: Option<String>,
    },
    AddReaction {
        space: Space,
        channel_id: String,
        author_did: String,
        rkey: String,
        uri: String,
        emoji: String,
        custom_emoji: Option<(String, Option<String>)>,
    },
    RemoveReaction {
        space: Space,
        channel_id: String,
        target_rkey: String,
        emoji: String,
        known_reaction_rkey: Option<String>,
    },
    LoadEmojiPack {
        sheet_id: Option<String>,
        owner_did: String,
        pack_rkey: String,
        pack_uri: String,
        web_url: Option<String>,
        focused_emoji_uri: Option<String>,
    },
    ToggleFollowEmojiPack {
        sheet_id: String,
        pack_uri: String,
        existing_follow_rkey: Option<String>,
    },
    SaveProfile {
        profile: ProfileUpdateInput,
        status: StatusUpdateInput,
    },
    SetStatus {
        status: StatusUpdateInput,
    },
    LoadNotifications {
        cursor: Option<String>,
    },
    MarkNotificationsSeen {
        seen_at: String,
    },
    ClearNotifications {
        cleared_at: String,
    },
    LoadSpaceAdmin {
        space: Space,
    },
    UpdateSpaceSettings {
        space: Space,
        name: String,
        description: String,
        requires_approval_to_join: bool,
        link_embeds: bool,
    },
    CreateChannel {
        space: Space,
        name: String,
        kind: ChannelKind,
        category_rkey: Option<String>,
        description: Option<String>,
    },
    UpdateChannel {
        space: Space,
        channel_id: String,
        name: Option<String>,
        description: Option<String>,
        category_rkey: Option<String>,
        remove_category: bool,
    },
    ApplyChannelLayout {
        space: Space,
        diff: ChannelLayoutDiff,
        desired_categories: Vec<String>,
        desired_groups: Vec<(Option<String>, Vec<String>)>,
        generation: u64,
    },
    DeleteChannel {
        space: Space,
        channel_id: String,
    },
    CreateCategory {
        space: Space,
        name: String,
    },
    UpdateCategory {
        space: Space,
        category_rkey: String,
        name: String,
    },
    DeleteCategory {
        space: Space,
        category_rkey: String,
    },
    DeleteInvitation {
        space: Space,
        code: String,
    },
    KickMember {
        space: Space,
        did: String,
        reason: Option<String>,
    },
    BanMember {
        space: Space,
        did: String,
        reason: Option<String>,
        hide_messages: Option<String>,
    },
    UnbanMember {
        space: Space,
        did: String,
        reason: Option<String>,
    },
    CreateRole {
        space: Space,
        name: String,
        color: Option<String>,
        permissions: Vec<String>,
        hoisted: bool,
        mentionable: bool,
    },
    UpdateRole {
        space: Space,
        role_rkey: String,
        name: Option<String>,
        color: Option<String>,
        permissions: Vec<String>,
        hoisted: bool,
        mentionable: bool,
    },
    DeleteRole {
        space: Space,
        role_rkey: String,
    },
    SetMemberRoles {
        space: Space,
        did: String,
        roles: Vec<String>,
    },
    ApproveApplication {
        space: Space,
        did: String,
    },
    DismissApplication {
        space: Space,
        did: String,
    },
    RefreshSpaceStructure {
        space: Space,
    },
    RefreshInvitations {
        space: Space,
    },
    SetCommunityOrder {
        order: Vec<String>,
    },
    SetMute {
        subject: MuteSubject,
        muted: bool,
    },
    RefreshBans {
        space: Space,
    },
    RefreshAfterReconnect {
        space: Space,
        channel_id: String,
    },
    RefreshChannelSilent {
        space: Space,
        channel_id: String,
    },
    SignOut,
}

fn insets_changed(a: &CanvasInsets, b: &CanvasInsets) -> bool {
    (a.top - b.top).abs() > 0.01
        || (a.bottom - b.bottom).abs() > 0.01
        || (a.left - b.left).abs() > 0.01
        || (a.right - b.right).abs() > 0.01
        || (a.safe_top - b.safe_top).abs() > 0.01
        || (a.safe_bottom - b.safe_bottom).abs() > 0.01
        || (a.top_chrome_height - b.top_chrome_height).abs() > 0.01
        || (a.composer_height - b.composer_height).abs() > 0.01
        || (a.keyboard_height - b.keyboard_height).abs() > 0.01
}

fn make_initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|part| part.chars().next())
        .take(2)
        .collect::<String>()
        .to_uppercase()
}

fn custom_emoji_to_model(em: &CustomEmoji, media_cache: &MediaCache) -> CustomEmojiModel {
    let image_local_path = em
        .image_url
        .as_deref()
        .and_then(|u| media_cache.local_path_for(u));
    CustomEmojiModel {
        uri: em.uri.clone(),
        cid: em.cid.clone(),
        name: em.name.clone(),
        shortcode: em.shortcode.clone(),
        image_url: em.image_url.clone(),
        image_local_path,
        alt: em.alt.clone(),
        pack_name: em.pack_name.clone(),
        animated: em.animated,
    }
}

fn collect_message_emoji_uris(messages: &[Message]) -> Vec<String> {
    let mut uris = Vec::new();
    let mut seen = HashSet::new();
    for msg in messages {
        for facet in &msg.facets {
            for feat in &facet.features {
                if let FacetFeature::CustomEmoji { uri, .. } = feat {
                    if !uri.trim().is_empty() && seen.insert(uri.clone()) {
                        uris.push(uri.clone());
                    }
                }
            }
        }
        for rx in &msg.reactions {
            if let Some(uri) = &rx.custom_emoji_uri {
                if !uri.trim().is_empty() && seen.insert(uri.clone()) {
                    uris.push(uri.clone());
                }
            }
        }
    }
    uris
}

fn resolve_custom_emoji_by_shortcode(
    registry: &HashMap<String, CustomEmoji>,
    emoji: &str,
) -> Option<(String, Option<String>)> {
    let clean = emoji.trim();
    if !(clean.starts_with(':') && clean.ends_with(':') && clean.len() > 2) {
        return None;
    }
    registry
        .values()
        .find(|e| e.shortcode == clean)
        .map(|e| (e.uri.clone(), e.cid.clone()))
}

fn discover_packs_from_messages(
    client: &ColibriClient,
    store: &Arc<ColaStore>,
    messages: &[Message],
) {
    const MAX_AUTO_DISCOVERED_PACKS_PER_LOAD: usize = 2;

    let candidates: Vec<(String, String, String)> = {
        let state = store.inner.lock();
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        let mut push_url = |raw: &str| -> bool {
            if out.len() >= MAX_AUTO_DISCOVERED_PACKS_PER_LOAD {
                return true;
            }
            let trimmed = raw.trim().trim_end_matches(|c: char| matches!(c, ')' | ']' | ',' | '.' | ';'));
            if let Some((owner_did, pack_rkey)) = parse_colibri_pack_link(trimmed) {
                let pack_uri = format!("at://{owner_did}/blue.moji.packs.pack/{pack_rkey}");
                if !state.pack_cache.contains_key(&pack_uri) && seen.insert(pack_uri.clone()) {
                    out.push((owner_did, pack_rkey, pack_uri));
                }
            }
            out.len() >= MAX_AUTO_DISCOVERED_PACKS_PER_LOAD
        };
        'outer: for msg in messages.iter().rev() {
            for facet in &msg.facets {
                for feat in &facet.features {
                    if let FacetFeature::Link { uri } = feat {
                        if push_url(uri) {
                            break 'outer;
                        }
                    }
                }
            }
            for token in msg.text.split_whitespace() {
                if token.contains("colibri.social/emoji/") && push_url(token) {
                    break 'outer;
                }
            }
        }
        out
    };

    for (owner_did, pack_rkey, pack_uri) in candidates {
        let Ok(catalog) = client.get_emoji_catalog(&owner_did) else {
            continue;
        };
        let pack = catalog
            .packs
            .iter()
            .find(|p| p.uri == pack_uri || p.uri.ends_with(&format!("/{pack_rkey}")))
            .cloned()
            .unwrap_or_else(|| EmojiPack {
                uri: pack_uri.clone(),
                owner_did: owner_did.clone(),
                name: pack_rkey.clone(),
                description: String::new(),
                emoji_uris: catalog.emojis.iter().map(|e| e.uri.clone()).collect(),
                follow_rkey: None,
            });
        let emoji_map: HashMap<String, CustomEmoji> = catalog
            .emojis
            .iter()
            .cloned()
            .map(|e| (e.uri.clone(), e))
            .collect();
        let mut pack_emojis = Vec::new();
        for uri in &pack.emoji_uris {
            if let Some(em) = emoji_map.get(uri) {
                let mut with_pack = em.clone();
                if with_pack.pack_name.is_none() {
                    with_pack.pack_name = Some(pack.name.clone());
                }
                pack_emojis.push(with_pack);
            }
        }
        if pack_emojis.is_empty() && !catalog.emojis.is_empty() {
            pack_emojis = catalog.emojis.clone();
        }
        let mut state = store.inner.lock();
        for em in catalog.emojis {
            state.emoji_registry.insert(em.uri.clone(), em);
        }
        for em in &pack_emojis {
            state.emoji_registry.insert(em.uri.clone(), em.clone());
        }
        state.cache_pack(pack.uri.clone(), (pack.clone(), pack_emojis.clone()));
        if pack.uri != pack_uri {
            state.cache_pack(pack_uri.clone(), (pack.clone(), pack_emojis));
        }
        if !state.discovered_pack_uris.contains(&pack.uri) {
            state.discovered_pack_uris.push(pack.uri);
        }
        state.invalidate_emoji_cache();
    }
}

fn hydrate_missing_emojis(
    client: &ColibriClient,
    store: &Arc<ColaStore>,
    messages: &[Message],
) {
    hydrate_missing_emojis_for_facets(
        client,
        store,
        messages.iter().flat_map(|m| m.facets.iter()),
        messages
            .iter()
            .flat_map(|m| m.reactions.iter().filter_map(|rx| rx.custom_emoji_uri.as_deref())),
    );
}

fn hydrate_missing_emojis_for_facets<'a>(
    client: &ColibriClient,
    store: &Arc<ColaStore>,
    facets: impl Iterator<Item = &'a TextFacet>,
    reaction_uris: impl Iterator<Item = &'a str>,
) {
    let mut inline_entries: Vec<CustomEmoji> = Vec::new();
    let mut missing_uris: Vec<String> = Vec::new();
    {
        let state = store.inner.lock();
        let mut seen = HashSet::new();
        for facet in facets {
            for feat in &facet.features {
                if let FacetFeature::CustomEmoji {
                    uri,
                    cid,
                    name,
                    image_url,
                } = feat
                {
                    if let Some(url) = image_url.as_ref().filter(|u| !u.is_empty()) {
                        if !state.emoji_registry.contains_key(uri) && seen.insert(uri.clone()) {
                            let clean_name = name
                                .clone()
                                .or_else(|| uri.rsplit('/').next().map(str::to_string))
                                .unwrap_or_else(|| "emoji".to_string());
                            let shortcode = if clean_name.starts_with(':') {
                                clean_name.clone()
                            } else {
                                format!(":{clean_name}:")
                            };
                            inline_entries.push(CustomEmoji {
                                uri: uri.clone(),
                                cid: cid.clone(),
                                owner_did: String::new(),
                                name: clean_name.trim_matches(':').to_string(),
                                shortcode,
                                image_url: Some(url.clone()),
                                alt: None,
                                fallback: None,
                                animated: false,
                                pack_name: None,
                            });
                        }
                    } else if !state.emoji_registry.contains_key(uri) && seen.insert(uri.clone()) {
                        missing_uris.push(uri.clone());
                    }
                }
            }
        }
        for uri in reaction_uris {
            if !state.emoji_registry.contains_key(uri) && seen.insert(uri.to_string()) {
                missing_uris.push(uri.to_string());
            }
        }
    }

    if !inline_entries.is_empty() {
        let mut state = store.inner.lock();
        for em in inline_entries {
            state.emoji_registry.entry(em.uri.clone()).or_insert(em);
        }
    }

    if missing_uris.is_empty() {
        return;
    }

    if let Ok(fetched) = client.get_emojis(&missing_uris) {
        if !fetched.is_empty() {
            let mut state = store.inner.lock();
            for em in fetched {
                state.emoji_registry.insert(em.uri.clone(), em);
            }
            state.invalidate_emoji_cache();
        }
    }
}

/// Flatten potentially overlapping ATProto/Colibri facets into strictly sorted,
/// non-overlapping, UTF-8 char-boundary-aligned `RichTextSpanModel` runs for GPUI rendering.
fn format_local_time_pill(datetime: &str) -> String {
    let trimmed = datetime.trim();
    let secs = cola_core::identity::parse_iso_unix_secs(trimmed)
        .or_else(|| trimmed.parse::<i64>().ok());
    let Some(secs) = secs else {
        return trimmed.to_string();
    };
    let dt = cola_core::identity::unix_secs_to_local(secs);
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mon = MONTHS
        .get(dt.month.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("");
    format!("{mon} {}, {:02}:{:02}", dt.day, dt.hour, dt.minute)
}

fn flatten_facets(
    text: &str,
    facets: &[TextFacet],
    emoji_registry: &HashMap<String, CustomEmoji>,
) -> Vec<RichTextSpanModel> {
    let text_len = text.len();
    let valid: Vec<&TextFacet> = facets
        .iter()
        .filter(|f| {
            f.byte_start < f.byte_end
                && f.byte_end <= text_len
                && text.is_char_boundary(f.byte_start)
                && text.is_char_boundary(f.byte_end)
                && !f.features.is_empty()
        })
        .collect();
    if valid.is_empty() {
        return Vec::new();
    }

    let mut bounds: Vec<usize> = Vec::with_capacity(valid.len() * 2);
    for f in &valid {
        bounds.push(f.byte_start);
        bounds.push(f.byte_end);
    }
    bounds.sort_unstable();
    bounds.dedup();

    let mut spans = Vec::new();
    for pair in bounds.windows(2) {
        let start = pair[0];
        let end = pair[1];
        if start >= end {
            continue;
        }
        let mut bold = false;
        let mut italic = false;
        let mut underline = false;
        let mut strikethrough = false;
        let mut code = false;
        let mut code_block = false;
        let mut code_lang: Option<String> = None;
        let mut spoiler = false;
        let mut heading = false;
        let mut heading_level: Option<u8> = None;
        let mut list_ordered: Option<bool> = None;
        let mut time_label: Option<String> = None;
        let mut subtext = false;
        let mut link_url: Option<String> = None;
        let mut mention_kind: Option<MentionKindModel> = None;
        let mut mention_did: Option<String> = None;
        let mut custom_emoji_uri: Option<String> = None;
        let mut custom_emoji_url: Option<String> = None;
        let mut custom_emoji_name: Option<String> = None;

        for f in &valid {
            if f.byte_start <= start && end <= f.byte_end {
                for feat in &f.features {
                    match feat {
                        FacetFeature::Link { uri } => link_url = Some(uri.clone()),
                        FacetFeature::Mention { did } => {
                            mention_kind = Some(MentionKindModel::User);
                            mention_did = Some(did.clone());
                        }
                        FacetFeature::Channel { .. } => {
                            mention_kind = Some(MentionKindModel::Channel);
                        }
                        FacetFeature::Role { .. } => {
                            mention_kind = Some(MentionKindModel::Role);
                        }
                        FacetFeature::CustomEmoji {
                            uri,
                            name,
                            image_url,
                            ..
                        } => {
                            let reg = emoji_registry.get(uri);
                            custom_emoji_uri = Some(uri.clone());
                            custom_emoji_url = reg
                                .and_then(|e| e.image_url.clone())
                                .or_else(|| image_url.clone());
                            custom_emoji_name = reg
                                .map(|e| e.name.clone())
                                .or_else(|| name.clone())
                                .or_else(|| Some(text[start..end].trim_matches(':').to_string()));
                        }
                        FacetFeature::Bold => bold = true,
                        FacetFeature::Italic => italic = true,
                        FacetFeature::Underline => underline = true,
                        FacetFeature::Strikethrough => strikethrough = true,
                        FacetFeature::Code => code = true,
                        FacetFeature::CodeBlock { lang } => {
                            code = true;
                            code_block = true;
                            code_lang = lang.clone().filter(|s| !s.trim().is_empty());
                        }
                        FacetFeature::Spoiler => spoiler = true,
                        FacetFeature::Heading { level } => {
                            heading = true;
                            heading_level = Some((*level).clamp(1, 3));
                        }
                        FacetFeature::Subtext => subtext = true,
                        FacetFeature::List { ordered } => list_ordered = Some(*ordered),
                        FacetFeature::Time { datetime } => {
                            time_label = Some(format_local_time_pill(datetime));
                        }
                    }
                }
            }
        }

        if bold
            || italic
            || underline
            || strikethrough
            || code
            || code_block
            || spoiler
            || heading
            || list_ordered.is_some()
            || time_label.is_some()
            || subtext
            || link_url.is_some()
            || mention_kind.is_some()
            || custom_emoji_uri.is_some()
        {
            spans.push(RichTextSpanModel {
                byte_start: start,
                byte_end: end,
                bold,
                italic,
                underline,
                strikethrough,
                code,
                code_block,
                code_lang,
                spoiler,
                heading,
                heading_level,
                list_ordered,
                time_label,
                subtext,
                link_url,
                mention_kind,
                mention_did,
                custom_emoji_uri,
                custom_emoji_url,
                custom_emoji_local_path: None,
                custom_emoji_name,
            });
        }
    }

    spans
}

fn reaction_to_model(
    r: &cola_core::Reaction,
    media_cache: &MediaCache,
    emoji_registry: &HashMap<String, CustomEmoji>,
) -> ReactionModel {
    let custom_emoji_url = r
        .custom_emoji_uri
        .as_deref()
        .and_then(|uri| emoji_registry.get(uri))
        .and_then(|em| em.image_url.clone());
    let custom_emoji_local_path = custom_emoji_url
        .as_deref()
        .and_then(|u| media_cache.local_path_for(u));
    ReactionModel {
        emoji: r.emoji.clone(),
        count: r.count,
        reacted_by_me: r.reacted_by_me,
        custom_emoji_uri: r.custom_emoji_uri.clone(),
        custom_emoji_url,
        custom_emoji_local_path,
    }
}

fn role_to_model(r: &SpaceRole) -> SpaceRoleModel {
    SpaceRoleModel {
        rkey: r.rkey.clone(),
        name: r.name.clone(),
        color: r.color.clone(),
        permissions: r.permissions.clone(),
        position: r.position,
        hoisted: r.hoisted,
        mentionable: r.mentionable,
        protected: r.protected,
        is_default: r.is_default,
        member_count: r.member_count,
    }
}

fn thread_to_model(t: &ThreadSummary) -> ThreadSummaryModel {
    ThreadSummaryModel {
        id: t.id.clone(),
        channel_id: t.channel_id.clone(),
        space_id: t.space_id.clone(),
        name: t.name.clone(),
        anchor_message_id: t.anchor.as_ref().map(|a| a.rkey.clone()),
        message_count: t.message_count,
        is_closed: t.is_closed,
        is_locked: t.is_locked,
        can_post: t.can_post,
        can_close: t.can_close,
        can_lock: t.can_lock,
        can_delete: t.can_delete,
        following: t.following,
        has_unread: t.has_unread,
    }
}

fn channel_space_key(space_ref: &str) -> &str {
    space_ref
        .rsplit_once('#')
        .map(|(_, k)| k)
        .or_else(|| space_ref.rsplit_once('/').map(|(_, k)| k))
        .unwrap_or(space_ref)
}

fn message_to_item_model(
    msg: &Message,
    grouped_with_prev: bool,
    separator_label: Option<String>,
    is_first_unread: bool,
    delivery_state: DeliveryStateModel,
    delivery_error: Option<String>,
    anchored_thread: Option<&ThreadSummary>,
    media_cache: &MediaCache,
    emoji_registry: &HashMap<String, CustomEmoji>,
) -> FeedItemModel {
    let initials = make_initials(&msg.author.display_name);

    let bridged_label = msg
        .bridged_from
        .as_ref()
        .map(|b| format!("{} · {}", b.service, b.external_author));

    let reply_to = msg.reply_to.as_ref().map(|r| ReplyQuoteModel {
        message_id: r.message_id.clone(),
        author_name: r.author_name.clone(),
        preview: r.preview.clone(),
        author_avatar_url: r.author_avatar_url.clone(),
    });

    let map_att = |a: &Attachment| AttachmentCardModel {
        title: a.title.clone(),
        subtitle: a.subtitle.clone(),
        kind: match a.kind {
            AttachmentKind::Image => AttachmentKindModel::Image,
            AttachmentKind::Video => AttachmentKindModel::Video,
            AttachmentKind::Audio => AttachmentKindModel::Audio,
            AttachmentKind::Link => AttachmentKindModel::Link,
            AttachmentKind::Code => AttachmentKindModel::Code,
            AttachmentKind::File => AttachmentKindModel::File,
        },
        accent_color: a.accent_color,
        url: a.url.clone(),
        preview_url: a.preview_url.clone(),
        width: a.width,
        height: a.height,
        alt: a.alt.clone(),
        spoiler: a.spoiler,
        site_name: a.site_name.clone(),
        author_name: a.author_name.clone(),
        author_avatar_url: a.author_avatar_url.clone(),
    };
    let attachments: Vec<AttachmentCardModel> = if !msg.attachments.is_empty() {
        msg.attachments.iter().map(map_att).collect()
    } else {
        msg.attachment.iter().map(map_att).collect()
    };
    let attachment = attachments.first().cloned();

    let reactions = msg
        .reactions
        .iter()
        .map(|r| reaction_to_model(r, media_cache, emoji_registry))
        .collect();

    let rich_spans = flatten_facets(&msg.text, &msg.facets, emoji_registry);
    let avatar_local_path = msg
        .author
        .avatar_url
        .as_deref()
        .and_then(|u| media_cache.local_path_for(u));

    FeedItemModel {
        id: msg.id.clone(),
        author: AuthorModel {
            did: msg.author_did.clone(),
            display_name: msg.author.display_name.clone(),
            handle: msg.author.handle.clone(),
            initials,
            avatar_color: msg.author.avatar_color,
            role_badge: msg.author.role_badge.clone(),
            avatar_url: msg.author.avatar_url.clone(),
            avatar_local_path,
        },
        timestamp: msg.timestamp_label.clone(),
        body: msg.text.clone(),
        rich_spans,
        reply_to,
        reactions,
        attachment,
        attachments,
        thread_reply_count: anchored_thread
            .map(|t| t.message_count.max(msg.thread_reply_count))
            .unwrap_or(msg.thread_reply_count),
        thread_id: anchored_thread.map(|t| t.id.clone()),
        thread_name: anchored_thread.map(|t| t.name.clone()),
        bridged_label,
        is_mine: msg.is_mine,
        edited: msg.updated_at_iso.is_some(),
        grouped_with_prev,
        separator_label,
        is_first_unread,
        delivery_state,
        delivery_error,
    }
}

fn message_to_detail_payload(
    msg: &Message,
    anchored_thread: Option<&ThreadSummary>,
    media_cache: &MediaCache,
    emoji_registry: &HashMap<String, CustomEmoji>,
) -> SheetPayload {
    let author_avatar_local_path = msg
        .author
        .avatar_url
        .as_deref()
        .and_then(|u| media_cache.local_path_for(u));
    SheetPayload::MessageDetail {
        message_id: msg.id.clone(),
        author_name: msg.author.display_name.clone(),
        author_handle: msg.author.handle.clone(),
        author_avatar_url: msg.author.avatar_url.clone(),
        author_avatar_local_path,
        timestamp: msg.timestamp_label.clone(),
        body: msg.text.clone(),
        thread_reply_count: anchored_thread
            .map(|t| t.message_count.max(msg.thread_reply_count))
            .unwrap_or(msg.thread_reply_count),
        thread_id: anchored_thread.map(|t| t.id.clone()),
        reactions: msg
            .reactions
            .iter()
            .map(|r| reaction_to_model(r, media_cache, emoji_registry))
            .collect(),
        bridged_source: msg
            .bridged_from
            .as_ref()
            .map(|b| format!("{} · {}", b.service, b.external_author)),
        is_mine: msg.is_mine,
        edited: msg.updated_at_iso.is_some(),
    }
}

fn truncate_preview(text: &str, max_chars: usize) -> String {
    let single_line = text.replace('\n', " ");
    if single_line.chars().count() <= max_chars {
        single_line
    } else {
        let mut out: String = single_line
            .chars()
            .take(max_chars.saturating_sub(1))
            .collect();
        out.push('…');
        out
    }
}

fn channel_key_tail(raw: &str) -> &str {
    raw.rsplit_once('#')
        .map(|(_, f)| f)
        .or_else(|| raw.rsplit_once('/').map(|(_, t)| t))
        .unwrap_or(raw)
}

fn channel_matches_key(c: &Channel, key: &str) -> bool {
    c.id == key
        || channel_key_tail(&c.id).eq_ignore_ascii_case(channel_key_tail(key))
        || c.name
            .trim_start_matches('#')
            .eq_ignore_ascii_case(key.trim_start_matches('#'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn inset_math_uses_safe_area_max_keyboard_and_chrome_heights() {
        let store = ColaStore::new_demo();
        let initial = store.snapshot();
        assert_eq!(initial.items.len(), 36);
        assert_eq!(initial.spaces.len(), 2);

        store.dispatch_host_event(HostEvent::SafeAreaChanged {
            top: 44.0,
            bottom: 34.0,
            left: 0.0,
            right: 0.0,
        });
        store.dispatch_host_event(HostEvent::TopChromeHeightChanged { height: 60.0 });
        store.dispatch_host_event(HostEvent::ComposerHeightChanged { height: 80.0 });

        let s1 = store.snapshot();
        assert!((s1.canvas_insets.top - 104.0).abs() < 0.01);
        assert!((s1.canvas_insets.bottom - 114.0).abs() < 0.01);

        let seq_before = s1.scroll_to_bottom_seq;
        store.dispatch_host_event(HostEvent::KeyboardInsetChanged {
            height: 300.0,
            animation_duration_ms: 250,
        });
        let s2 = store.snapshot();
        assert!((s2.canvas_insets.bottom - 380.0).abs() < 0.01);
        assert_eq!(s2.canvas_insets.keyboard_animation_ms, 250);
        assert!(s2.scroll_to_bottom_seq > seq_before);
    }

    #[test]
    fn sheet_present_swipe_dismiss_and_stale_dismiss_reconcile() {
        let store = ColaStore::new_demo();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_cb = Arc::clone(&hits);
        store.set_host_notifier(Arc::new(move || {
            hits_cb.fetch_add(1, Ordering::SeqCst);
        }));

        let first_id = store.snapshot().items[0].id.clone();
        store.dispatch_canvas_intent(CanvasIntent::TapMessage {
            message_id: first_id.clone(),
        });
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        let update = store.drain_bridge_update(1);
        let sheet_id = match update.actions.as_slice() {
            [UiAction::TriggerHaptic {
                kind: HapticKind::MediumImpact,
            }, UiAction::PresentSheet { id, payload, .. }] => {
                assert!(matches!(payload, SheetPayload::MessageDetail { .. }));
                id.clone()
            }
            other => panic!("unexpected actions: {other:?}"),
        };

        let v_before = store.snapshot().version;
        let stale = store.dispatch_host_event(HostEvent::SheetDismissed {
            id: "sheet-stale".into(),
        });
        assert!(stale.snapshot.is_none());
        assert_eq!(store.snapshot().version, v_before);

        let dismissed = store.dispatch_host_event(HostEvent::SheetDismissed { id: sheet_id });
        assert!(dismissed.snapshot.is_some());
        assert!(store.snapshot().active_sheet.is_none());
    }

    #[test]
    fn auth_sign_out_enter_demo_and_space_channel_switching_work() {
        let store = ColaStore::new_with_store(Arc::new(InMemoryStore::new()));
        assert_eq!(store.snapshot().auth.status, AuthStatus::SignedOut);
        assert!(!store.snapshot().composer.enabled);

        store.dispatch_host_event(HostEvent::EnterDemoMode);
        assert_eq!(store.snapshot().auth.status, AuthStatus::Demo);
        assert_eq!(store.snapshot().spaces.len(), 2);
        assert_eq!(store.snapshot().channel_name, "general");

        store.dispatch_host_event(HostEvent::ChannelSelected {
            space_id: "space-atmosphere".into(),
            channel_id: "chan-atproto".into(),
        });
        assert_eq!(store.snapshot().channel_name, "atproto");
        assert_eq!(store.snapshot().items.len(), 3);

        store.dispatch_host_event(HostEvent::SpaceSelected {
            space_id: "space-design".into(),
        });
        assert_eq!(store.snapshot().space_name, "Cola Craft");
        assert_eq!(store.snapshot().channel_name, "design");

        store.dispatch_host_event(HostEvent::OpenAccountSheet);
        assert!(matches!(
            store.snapshot().active_sheet.as_ref().map(|s| &s.payload),
            Some(SheetPayload::AccountProfile { .. })
        ));

        store.dispatch_host_event(HostEvent::SignOut);
        assert_eq!(store.snapshot().auth.status, AuthStatus::SignedOut);
        assert!(store.snapshot().spaces.is_empty());
        assert!(store.snapshot().active_sheet.is_none());
    }

    #[test]
    fn reply_composer_submit_reaction_and_stream_simulation_work() {
        let store = ColaStore::new_demo();
        let target_id = store.snapshot().items[0].id.clone();

        store.dispatch_canvas_intent(CanvasIntent::TapMessage {
            message_id: target_id.clone(),
        });
        let sheet_id = store.snapshot().active_sheet.as_ref().unwrap().id.clone();
        let _ = store.drain_bridge_update(0);

        let reply_update = store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id,
            action: SheetAction::ReplyToMessage {
                message_id: target_id.clone(),
            },
        });
        assert!(reply_update
            .actions
            .iter()
            .any(|a| matches!(a, UiAction::DismissSheet { .. })));

        let before_count = store.snapshot().items.len();
        store.dispatch_host_event(HostEvent::ComposerSubmitted {
            text: "  Replying from native dock  ".into(),
        });
        let after = store.snapshot();
        assert_eq!(after.items.len(), before_count + 1);
        assert_eq!(after.items.last().unwrap().body, "Replying from native dock");

        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: "sheet-any".into(),
            action: SheetAction::SimulateIncomingMessage,
        });
        assert_eq!(store.snapshot().items.len(), before_count + 2);
    }

    #[test]
    fn theme_changed_emits_matching_status_bar_style() {
        let store = ColaStore::new_demo();
        let light = store.dispatch_host_event(HostEvent::ThemeChanged {
            is_dark: false,
            palette: None,
        });
        assert_eq!(
            light.actions,
            vec![UiAction::SetStatusBarStyle {
                style: StatusBarStyle::DarkContent
            }]
        );
        let sample_palette = DynamicPaletteModel {
            canvas_bg: 0x101418,
            embed_bg: 0x181C20,
            chip_bg: 0x22262A,
            text_primary: 0xE2E2E6,
            text_secondary: 0xC6C6CA,
            text_muted: 0x8E9199,
            accent: 0x8AB4F8,
            link: 0x7FCFFF,
            mention_text: 0xA8C7FA,
        };
        let dark = store.dispatch_host_event(HostEvent::ThemeChanged {
            is_dark: true,
            palette: Some(sample_palette.clone()),
        });
        assert_eq!(
            dark.actions,
            vec![UiAction::SetStatusBarStyle {
                style: StatusBarStyle::LightContent
            }]
        );
        assert_eq!(store.snapshot().palette.as_ref(), Some(&sample_palette));
    }

    #[test]
    fn flatten_facets_handles_overlaps_multibyte_and_open_link_intent() {
        let text = "Hello 🚀 bold link!";
        let bold_start = text.find("bold").unwrap();
        let link_start = text.find("link").unwrap();
        let facets = vec![
            TextFacet {
                byte_start: bold_start,
                byte_end: text.len() - 1,
                features: vec![FacetFeature::Bold, FacetFeature::List { ordered: false }],
            },
            TextFacet {
                byte_start: link_start,
                byte_end: text.len() - 1,
                features: vec![FacetFeature::Link {
                    uri: "https://colibri.social".into(),
                }],
            },
            // Invalid mid-emoji byte offset must be safely ignored.
            TextFacet {
                byte_start: 7,
                byte_end: 10,
                features: vec![FacetFeature::Italic],
            },
        ];
        let spans = flatten_facets(text, &facets, &HashMap::new());
        assert_eq!(spans.len(), 2);
        assert_eq!(&text[spans[0].byte_start..spans[0].byte_end], "bold ");
        assert!(spans[0].bold && spans[0].link_url.is_none());
        assert_eq!(&text[spans[1].byte_start..spans[1].byte_end], "link");
        assert!(spans[1].bold);
        assert_eq!(
            spans[1].link_url.as_deref(),
            Some("https://colibri.social")
        );

        let store = ColaStore::new_demo();
        store.dispatch_canvas_intent(CanvasIntent::OpenLink {
            url: "https://colibri.social/docs".into(),
        });
        store.dispatch_canvas_intent(CanvasIntent::OpenLink {
            url: "javascript:alert(1)".into(),
        });
        let update = store.drain_bridge_update(0);
        assert!(update.actions.contains(&UiAction::OpenExternalUrl {
            url: "https://colibri.social/docs".into(),
        }));
        assert!(!update.actions.iter().any(|a| matches!(
            a,
            UiAction::OpenExternalUrl { url } if url.starts_with("javascript:")
        )));

        // Consecutive posts from the same author group together.
        store.dispatch_host_event(HostEvent::ComposerSubmitted {
            text: "first".into(),
        });
        store.dispatch_host_event(HostEvent::ComposerSubmitted {
            text: "second".into(),
        });
        let snap = store.snapshot();
        assert!(!snap.items[snap.items.len() - 2].grouped_with_prev);
        assert!(snap.items[snap.items.len() - 1].grouped_with_prev);
    }

    #[test]
    fn composer_drafts_edit_mode_attachments_copy_delete_and_profile_edit_work() {
        let store = ColaStore::new_demo();
        let initial_members = store.snapshot().members.len();
        assert!(initial_members >= 4);

        // Per-channel draft persistence without redrawing GPUI or bumping draft_revision.
        let v_before = store.snapshot().version;
        let rev_before = store.snapshot().composer.draft_revision;
        let draft_upd = store.dispatch_host_event(HostEvent::ComposerDraftChanged {
            text: "unsent draft".into(),
        });
        assert!(draft_upd.snapshot.is_none());
        assert_eq!(store.snapshot().version, v_before);
        assert_eq!(store.snapshot().composer.draft_revision, rev_before);

        store.dispatch_host_event(HostEvent::ChannelSelected {
            space_id: "space-atmosphere".into(),
            channel_id: "chan-atproto".into(),
        });
        assert_eq!(store.snapshot().composer.draft_text, "");
        store.dispatch_host_event(HostEvent::ChannelSelected {
            space_id: "space-atmosphere".into(),
            channel_id: "chan-general".into(),
        });
        assert_eq!(store.snapshot().composer.draft_text, "unsent draft");

        // Queue and remove local PNG attachment, then submit with markdown & @mention.
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let tmp_png = std::env::temp_dir().join(format!("colibri-st-{}-{nonce}.png", std::process::id()));
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&120u32.to_be_bytes());
        png.extend_from_slice(&80u32.to_be_bytes());
        std::fs::write(&tmp_png, &png).unwrap();

        store.dispatch_host_event(HostEvent::AttachmentAdded {
            local_path: tmp_png.to_string_lossy().into_owned(),
            file_name: "shot.png".into(),
            mime_type: "image/png".into(),
        });
        assert_eq!(store.snapshot().composer.pending_attachments.len(), 1);
        store.dispatch_host_event(HostEvent::AttachmentAdded {
            local_path: tmp_png.to_string_lossy().into_owned(),
            file_name: "dropme.png".into(),
            mime_type: "image/png".into(),
        });
        store.dispatch_host_event(HostEvent::AttachmentRemoved { index: 1 });
        assert_eq!(store.snapshot().composer.pending_attachments.len(), 1);
        store.dispatch_host_event(HostEvent::AttachmentUpdated {
            index: 0,
            alt: "  screenshot alt  ".into(),
            spoiler: true,
        });
        let updated_att = &store.snapshot().composer.pending_attachments[0];
        assert_eq!(updated_att.alt, "screenshot alt");
        assert!(updated_att.spoiler);

        store.dispatch_host_event(HostEvent::ComposerSubmitted {
            text: "Hello **@akira.colibri.social** check this!".into(),
        });
        let after_send = store.snapshot();
        let mine = after_send.items.last().unwrap().clone();
        assert!(mine.is_mine);
        assert!(mine.body.contains("@akira.colibri.social"));
        assert!(!mine.rich_spans.is_empty());
        assert_eq!(after_send.composer.pending_attachments.len(), 0);
        assert_eq!(mine.attachment.as_ref().unwrap().title, "shot.png");

        // Edit own message via MessageDetail sheet action.
        store.dispatch_canvas_intent(CanvasIntent::TapMessage {
            message_id: mine.id.clone(),
        });
        let sheet_id = store.snapshot().active_sheet.as_ref().unwrap().id.clone();
        let copy_upd = store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: sheet_id.clone(),
            action: SheetAction::CopyMessageText {
                message_id: mine.id.clone(),
            },
        });
        assert!(copy_upd
            .actions
            .iter()
            .any(|a| matches!(a, UiAction::CopyToClipboard { text } if text == &mine.body)));

        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id,
            action: SheetAction::EditMessage {
                message_id: mine.id.clone(),
            },
        });
        assert_eq!(
            store.snapshot().composer.editing.as_ref().unwrap().message_id,
            mine.id
        );
        store.dispatch_host_event(HostEvent::ComposerSubmitted {
            text: "Edited body".into(),
        });
        let edited = store.snapshot().items.last().unwrap().clone();
        assert_eq!(edited.body, "Edited body");
        assert!(edited.edited);
        assert!(store.snapshot().composer.editing.is_none());

        // Delete own message.
        let count_before_del = store.snapshot().items.len();
        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: "any".into(),
            action: SheetAction::DeleteMessage {
                message_id: edited.id,
            },
        });
        assert_eq!(store.snapshot().items.len(), count_before_del - 1);

        // Edit Profile + Set Online Status in Demo mode.
        store.dispatch_host_event(HostEvent::OpenEditProfileSheet);
        assert!(matches!(
            store.snapshot().active_sheet.as_ref().map(|s| &s.payload),
            Some(SheetPayload::EditProfile { .. })
        ));
        store.dispatch_host_event(HostEvent::SaveProfile {
            display_name: "Ada".into(),
            description: "Rust dev".into(),
            pronouns: "she/her".into(),
            sync_bluesky: true,
            accent_color: Some("#eb459e".into()),
            banner_color: Some("#2b2d31".into()),
            avatar_local_path: None,
            clear_avatar: false,
            online_state: "dnd".into(),
            status_text: "Deep focus".into(),
            status_emoji: "🎧".into(),
        });
        let after_profile = store.snapshot();
        assert!(after_profile.active_sheet.is_none());
        assert_eq!(after_profile.auth.display_name.as_deref(), Some("Ada"));
        assert_eq!(after_profile.auth.pronouns, "she/her");
        assert_eq!(after_profile.auth.online_state, "dnd");
        assert_eq!(after_profile.auth.status_text, "Deep focus");

        store.dispatch_host_event(HostEvent::SetOnlineStatus {
            online_state: "away".into(),
            status_text: "Lunch".into(),
            status_emoji: "🍜".into(),
        });
        assert_eq!(store.snapshot().auth.online_state, "away");
        assert_eq!(store.snapshot().auth.status_emoji, "🍜");

        let _ = std::fs::remove_file(&tmp_png);
    }

    #[test]
    fn bluemoji_composer_facets_reactions_and_pack_sheet_work() {
        let store = ColaStore::new_demo();
        let snap = store.snapshot();
        assert!(
            snap.custom_emojis.iter().any(|e| e.name == "colibri_wave"),
            "demo custom_emojis should be seeded with :colibri_wave:"
        );
        assert!(
            snap.emoji_packs.len() >= 2,
            "expected at least 2 demo emoji packs, got {}",
            snap.emoji_packs.len()
        );
        assert!(snap.emoji_packs.iter().any(|p| p.name == "Colibri Mascots"));
        assert!(snap.emoji_packs.iter().any(|p| p.name == "ATmosphere Reactions"));

        // Submitting :colibri_wave: should emit a RichTextSpanModel with custom emoji metadata.
        store.dispatch_host_event(HostEvent::ComposerSubmitted {
            text: "Hey :colibri_wave:!".into(),
        });
        let sent = store.snapshot().items.last().unwrap().clone();
        let ce_span = sent
            .rich_spans
            .iter()
            .find(|s| s.custom_emoji_name.as_deref() == Some("colibri_wave"))
            .expect("expected custom_emoji span for :colibri_wave:");
        assert!(ce_span.custom_emoji_uri.is_some());

        // Toggling :colibri_wave: reaction attaches custom_emoji_uri.
        store.dispatch_canvas_intent(CanvasIntent::ToggleReaction {
            message_id: sent.id.clone(),
            emoji: ":colibri_wave:".into(),
        });
        let reacted_msg = store
            .snapshot()
            .items
            .iter()
            .find(|m| m.id == sent.id)
            .unwrap()
            .clone();
        let rx = reacted_msg
            .reactions
            .iter()
            .find(|r| r.emoji == ":colibri_wave:")
            .expect("expected :colibri_wave: reaction");
        assert!(rx.reacted_by_me);
        assert!(rx.custom_emoji_uri.is_some());

        // Tapping an inline custom Bluemoji opens SheetPayload::EmojiPack with focused_emoji.
        let ce_uri = ce_span.custom_emoji_uri.clone().unwrap();
        store.dispatch_canvas_intent(CanvasIntent::TapCustomEmoji {
            uri: ce_uri.clone(),
            shortcode: ":colibri_wave:".into(),
        });
        let focused_sheet_id = match store.snapshot().active_sheet.as_ref().map(|s| (&s.id, &s.payload)) {
            Some((
                id,
                SheetPayload::EmojiPack {
                    name,
                    focused_emoji,
                    is_loading,
                    ..
                },
            )) => {
                assert!(!*is_loading);
                assert_eq!(name, "Colibri Mascots");
                assert_eq!(
                    focused_emoji.as_ref().map(|e| e.shortcode.as_str()),
                    Some(":colibri_wave:")
                );
                id.clone()
            }
            other => panic!("expected EmojiPack spotlight sheet, got {other:?}"),
        };

        // InsertEmojiIntoComposer appends the shortcode, bumps draft_revision, and dismisses sheet.
        let prev_rev = store.snapshot().composer.draft_revision;
        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: focused_sheet_id,
            action: SheetAction::InsertEmojiIntoComposer {
                shortcode: ":colibri_wave:".into(),
            },
        });
        let after_insert = store.snapshot();
        assert!(after_insert.active_sheet.is_none());
        assert!(after_insert.composer.draft_revision > prev_rev);
        assert!(after_insert.composer.draft_text.contains(":colibri_wave:"));

        // Opening a Colibri pack link opens SheetPayload::EmojiPack instead of OpenExternalUrl.
        let _ = store.drain_bridge_update(0);
        store.dispatch_canvas_intent(CanvasIntent::OpenLink {
            url: "https://colibri.social/emoji/did:plc:demo/pack1".into(),
        });
        let upd = store.drain_bridge_update(0);
        assert!(!upd
            .actions
            .iter()
            .any(|a| matches!(a, UiAction::OpenExternalUrl { .. })));
        let (sheet_id, pack_uri) = match store.snapshot().active_sheet.as_ref().map(|s| (&s.id, &s.payload)) {
            Some((id, SheetPayload::EmojiPack { pack_uri, is_followed, .. })) => {
                assert!(!*is_followed);
                (id.clone(), pack_uri.clone())
            }
            other => panic!("expected EmojiPack sheet, got {other:?}"),
        };

        // Toggling follow in Demo mode flips is_followed on the open sheet.
        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: sheet_id.clone(),
            action: SheetAction::ToggleFollowEmojiPack {
                pack_uri: pack_uri.clone(),
            },
        });
        match store.snapshot().active_sheet.as_ref().map(|s| &s.payload) {
            Some(SheetPayload::EmojiPack { is_followed, .. }) => assert!(*is_followed),
            other => panic!("expected EmojiPack sheet after follow, got {other:?}"),
        }
    }

    #[test]
    fn cached_channel_switch_serves_local_messages_immediately() {
        let local_store = Arc::new(InMemoryStore::new());
        let mock = MockColaClient::new();
        let (space, channel) = mock.seed_space_and_channel();
        let msgs = mock.seed_messages(&channel.id);
        let second_ch = Channel {
            id: "chan-cached-2".into(),
            space_id: space.id.clone(),
            name: "cached-two".into(),
            topic: String::new(),
            kind: ChannelKind::Text,
            can_post: true,
            category_id: None,
            category_name: None,
            category_order: 0,
            position: 1,
        };
        local_store.save_messages(&second_ch.id, &msgs[..2]).unwrap();

        let store = ColaStore::new_with_store(local_store);
        {
            let mut state = store.inner.lock();
            state.auth_status = AuthStatus::SignedIn;
            state.spaces = vec![space.clone()];
            state
                .channels_by_space
                .insert(space.id.clone(), vec![channel.clone(), second_ch.clone()]);
            state.active_space_id = space.id.clone();
            state.active_channel_id = channel.id.clone();
            state.commit_snapshot();
        }

        store.dispatch_host_event(HostEvent::ChannelSelected {
            space_id: space.id.clone(),
            channel_id: second_ch.id.clone(),
        });

        let snap = store.snapshot();
        assert_eq!(snap.active_channel_id, second_ch.id);
        assert!(!snap.is_loading_messages);
        assert_eq!(snap.items.len(), 2);
    }

    #[test]
    fn jump_to_message_scrolls_and_triggers_haptic_when_loaded() {
        let store = ColaStore::new_demo();
        let target_id = store.snapshot().items[0].id.clone();
        let seq_before = store.snapshot().scroll_to_message_seq;

        store.dispatch_canvas_intent(CanvasIntent::JumpToMessage {
            message_id: target_id.clone(),
        });

        let update = store.drain_bridge_update(0);
        let snap = store.snapshot();
        assert_eq!(snap.scroll_to_message_seq, seq_before + 1);
        assert_eq!(snap.scroll_to_message_id.as_deref(), Some(target_id.as_str()));
        assert!(update.actions.iter().any(|a| matches!(
            a,
            UiAction::TriggerHaptic {
                kind: HapticKind::Selection
            }
        )));
    }

    #[test]
    fn swipe_reply_intent_sets_reply_target_and_triggers_haptic() {
        let store = ColaStore::new_demo();
        let target_id = store.snapshot().items[0].id.clone();

        store.dispatch_canvas_intent(CanvasIntent::ReplyToMessage {
            message_id: target_id.clone(),
        });

        let update = store.drain_bridge_update(0);
        let snap = store.snapshot();
        assert_eq!(
            snap.composer.reply_to.as_ref().map(|r| r.message_id.as_str()),
            Some(target_id.as_str())
        );
        assert!(update.actions.iter().any(|a| matches!(
            a,
            UiAction::TriggerHaptic {
                kind: HapticKind::Selection
            }
        )));
    }

    #[test]
    fn reorder_spaces_updates_order_and_persists_cache() {
        let local_store = Arc::new(InMemoryStore::new());
        let store = ColaStore::new_with_store(local_store.clone());
        store.dispatch_host_event(HostEvent::EnterDemoMode);

        let initial_ids: Vec<String> = store
            .snapshot()
            .spaces
            .iter()
            .map(|s| s.id.clone())
            .collect();
        assert!(initial_ids.len() >= 2);
        let mut reversed = initial_ids.clone();
        reversed.reverse();

        store.dispatch_host_event(HostEvent::ReorderSpaces {
            space_ids: reversed.clone(),
        });

        let after_ids: Vec<String> = store
            .snapshot()
            .spaces
            .iter()
            .map(|s| s.id.clone())
            .collect();
        assert_eq!(after_ids, reversed);

        let cached = local_store.load_workspace_cache().unwrap();
        let cached_ids: Vec<String> = cached.spaces.into_iter().map(|s| s.id).collect();
        assert_eq!(cached_ids, reversed);
    }

    #[test]
    fn internal_colibri_link_navigates_in_app_without_opening_external_browser() {
        let store = ColaStore::new_demo();
        let target_space = store.snapshot().spaces[1].id.clone();
        let target_ch = {
            let state = store.inner.lock();
            state.channels_by_space[&target_space][0].clone()
        };
        let target_msg = {
            let mock = MockColaClient::new();
            let msgs = mock.seed_messages_for_channel(&target_ch.id);
            let mut state = store.inner.lock();
            state.cache_channel_messages(target_ch.id.clone(), msgs.clone());
            msgs[0].clone()
        };

        let link = format!(
            "https://colibri.social/c/{}/{}/{}",
            target_space, target_ch.name, target_msg.id
        );
        store.dispatch_canvas_intent(CanvasIntent::OpenLink { url: link });

        let update = store.drain_bridge_update(0);
        let snap = store.snapshot();
        assert_eq!(snap.active_space_id, target_space);
        assert_eq!(snap.active_channel_id, target_ch.id);
        assert_eq!(
            snap.scroll_to_message_id.as_deref(),
            Some(target_msg.id.as_str())
        );
        assert!(
            !update
                .actions
                .iter()
                .any(|a| matches!(a, UiAction::OpenExternalUrl { .. }))
        );
    }

    #[test]
    fn hash_channel_link_switches_channel_in_app_without_opening_browser() {
        let store = ColaStore::new_demo();
        let active_space = store.snapshot().active_space_id.clone();
        let target_ch = {
            let state = store.inner.lock();
            state.channels_by_space[&active_space]
                .iter()
                .find(|c| c.id != state.active_channel_id)
                .cloned()
                .expect("demo space should have at least two channels")
        };

        store.dispatch_canvas_intent(CanvasIntent::OpenLink {
            url: format!("#{}", target_ch.name),
        });

        let update = store.drain_bridge_update(0);
        let snap = store.snapshot();
        assert_eq!(snap.active_channel_id, target_ch.id);
        assert!(
            !update
                .actions
                .iter()
                .any(|a| matches!(a, UiAction::OpenExternalUrl { .. }))
        );
    }

    #[test]
    fn resolve_internal_link_channel_name_checks_access() {
        let store = ColaStore::new_demo();
        let target_space = store.snapshot().spaces[1].id.clone();
        let target_ch = {
            let state = store.inner.lock();
            state.channels_by_space[&target_space][0].clone()
        };
        let target_msg = {
            let mock = MockColaClient::new();
            let msgs = mock.seed_messages_for_channel(&target_ch.id);
            let mut state = store.inner.lock();
            state.cache_channel_messages(target_ch.id.clone(), msgs.clone());
            msgs[0].clone()
        };

        assert_eq!(
            store.resolve_internal_link_channel_name(&ColibriInternalLink::Navigate {
                community: Some(target_space.clone()),
                channel: Some(target_ch.id.clone()),
                message: None,
            }),
            Some(target_ch.name.trim_start_matches('#').to_string())
        );
        assert_eq!(
            store.resolve_internal_link_channel_name(&ColibriInternalLink::MessageUri {
                uri: target_msg.uri.clone(),
                rkey: target_msg.id.clone(),
            }),
            Some(target_ch.name.trim_start_matches('#').to_string())
        );
        assert_eq!(
            store.resolve_internal_link_channel_name(&ColibriInternalLink::Navigate {
                community: Some("did:plc:no-access".into()),
                channel: Some("secret".into()),
                message: None,
            }),
            None
        );
        assert_eq!(
            store.resolve_internal_link_channel_name(&ColibriInternalLink::Navigate {
                community: Some(target_space),
                channel: Some("does-not-exist".into()),
                message: None,
            }),
            None
        );
    }

    #[test]
    fn open_video_emits_play_video_for_http_and_ignores_other_schemes() {
        let store = ColaStore::new_demo();
        store.dispatch_canvas_intent(CanvasIntent::OpenVideo {
            url: "https://cdn.example.com/clip.mp4".into(),
            title: "clip.mp4".into(),
        });
        let update = store.drain_bridge_update(0);
        assert!(update.actions.contains(&UiAction::PlayVideo {
            url: "https://cdn.example.com/clip.mp4".into(),
            title: "clip.mp4".into(),
        }));

        store.dispatch_canvas_intent(CanvasIntent::OpenVideo {
            url: "javascript:alert(1)".into(),
            title: "bad".into(),
        });
        let update = store.drain_bridge_update(0);
        assert!(
            !update
                .actions
                .iter()
                .any(|a| matches!(a, UiAction::PlayVideo { .. }))
        );
    }

    #[test]
    fn open_image_emits_open_image_for_http_and_ignores_other_schemes() {
        let store = ColaStore::new_demo();
        store.dispatch_canvas_intent(CanvasIntent::OpenImage {
            url: "https://cdn.example.com/pic.png".into(),
            title: "pic.png".into(),
            alt: Some("a cat".into()),
        });
        let update = store.drain_bridge_update(0);
        assert!(update.actions.contains(&UiAction::OpenImage {
            url: "https://cdn.example.com/pic.png".into(),
            title: "pic.png".into(),
            alt: Some("a cat".into()),
        }));

        store.dispatch_canvas_intent(CanvasIntent::OpenImage {
            url: "javascript:alert(1)".into(),
            title: "bad".into(),
            alt: None,
        });
        let update = store.drain_bridge_update(0);
        assert!(
            !update
                .actions
                .iter()
                .any(|a| matches!(a, UiAction::OpenImage { .. }))
        );
    }

    #[test]
    fn flatten_facets_preserves_code_block_heading_list_and_time() {
        let text = "fn main() {} Title Item 2026-12-30T18:30:00Z";
        let facets = vec![
            TextFacet {
                byte_start: 0,
                byte_end: 12,
                features: vec![FacetFeature::CodeBlock {
                    lang: Some("rust".into()),
                }],
            },
            TextFacet {
                byte_start: 13,
                byte_end: 18,
                features: vec![FacetFeature::Heading { level: 2 }],
            },
            TextFacet {
                byte_start: 19,
                byte_end: 23,
                features: vec![FacetFeature::List { ordered: true }],
            },
            TextFacet {
                byte_start: 24,
                byte_end: text.len(),
                features: vec![FacetFeature::Time {
                    datetime: "2026-12-30T18:30:00Z".into(),
                }],
            },
        ];
        let spans = flatten_facets(text, &facets, &HashMap::new());
        assert_eq!(spans.len(), 4);
        assert!(spans[0].code_block);
        assert_eq!(spans[0].code_lang.as_deref(), Some("rust"));
        assert_eq!(spans[1].heading_level, Some(2));
        assert_eq!(spans[2].list_ordered, Some(true));
        assert!(spans[3].time_label.is_some());
    }

    #[test]
    fn demo_threads_match_anchor_open_close_and_create() {
        let store = ColaStore::new_demo();
        let snap = store.snapshot();
        assert_eq!(snap.threads.len(), 1);
        let seeded = &snap.threads[0];
        assert_eq!(seeded.id, "thread-demo-surface-lifecycle");
        assert_eq!(seeded.anchor_message_id.as_deref(), Some("tid-seed-0011"));

        let anchored_item = snap.items.iter().find(|i| i.id == "tid-seed-0011").unwrap();
        assert_eq!(anchored_item.thread_id.as_deref(), Some(seeded.id.as_str()));
        assert_eq!(anchored_item.thread_name.as_deref(), Some(seeded.name.as_str()));
        assert_eq!(anchored_item.thread_reply_count, 2);

        // Open thread via canvas intent
        store.dispatch_canvas_intent(CanvasIntent::OpenThread {
            thread_id: seeded.id.clone(),
        });
        let thread_snap = store.snapshot();
        assert_eq!(thread_snap.active_channel_id, seeded.id);
        assert_eq!(thread_snap.channel_name, seeded.name);
        assert_eq!(
            thread_snap.active_parent_channel_id.as_deref(),
            Some("chan-general")
        );
        assert_eq!(
            thread_snap.active_parent_channel_name.as_deref(),
            Some("general")
        );
        assert_eq!(thread_snap.items.len(), 2);

        // Close thread returns to parent channel
        store.dispatch_host_event(HostEvent::CloseThread);
        let back_snap = store.snapshot();
        assert_eq!(back_snap.active_channel_id, "chan-general");
        assert!(back_snap.active_thread.is_none());

        // Create a new thread from a message sheet
        store.dispatch_canvas_intent(CanvasIntent::TapMessage {
            message_id: "tid-seed-0001".into(),
        });
        let sheet_id = store.snapshot().active_sheet.as_ref().unwrap().id.clone();
        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id,
            action: SheetAction::CreateThreadFromMessage {
                message_id: "tid-seed-0001".into(),
                name: "Build kickoff".into(),
            },
        });
        let created_snap = store.snapshot();
        assert_eq!(created_snap.threads.len(), 2);
        assert_eq!(created_snap.channel_name, "Build kickoff");
        assert_eq!(
            created_snap.active_thread.as_ref().and_then(|t| t.anchor_message_id.as_deref()),
            Some("tid-seed-0001")
        );
        assert!(created_snap.active_sheet.is_none());
    }

    #[test]
    fn demo_thread_follow_close_lock_and_delete_update_snapshot_and_sheet() {
        let store = ColaStore::new_demo();
        let thread_id = store.snapshot().threads[0].id.clone();

        store.dispatch_host_event(HostEvent::ThreadSelected {
            space_id: "space-atmosphere".into(),
            thread_id: thread_id.clone(),
        });
        assert!(store.snapshot().active_thread.as_ref().unwrap().following);

        store.dispatch_canvas_intent(CanvasIntent::TapChannelHeader);
        let sheet_id = store.snapshot().active_sheet.as_ref().unwrap().id.clone();
        match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::ChannelInfo { thread, .. } => {
                assert!(thread.as_ref().unwrap().following);
            }
            other => panic!("unexpected sheet payload: {other:?}"),
        }

        // Toggle follow via header event -> updates both snapshot and open info sheet
        store.dispatch_host_event(HostEvent::ToggleFollowThread {
            thread_id: thread_id.clone(),
        });
        assert!(!store.snapshot().active_thread.as_ref().unwrap().following);
        match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::ChannelInfo { thread, .. } => {
                assert!(!thread.as_ref().unwrap().following);
            }
            other => panic!("unexpected sheet payload: {other:?}"),
        }

        // Close and lock via sheet actions
        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: sheet_id.clone(),
            action: SheetAction::SetThreadClosed {
                thread_id: thread_id.clone(),
                closed: true,
            },
        });
        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: sheet_id.clone(),
            action: SheetAction::SetThreadLocked {
                thread_id: thread_id.clone(),
                locked: true,
            },
        });
        let updated = store.snapshot().active_thread.clone().unwrap();
        assert!(updated.is_closed);
        assert!(updated.is_locked);
        assert!(!store.snapshot().composer.enabled);

        // Delete thread returns to parent channel and dismisses info sheet
        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id,
            action: SheetAction::DeleteThread { thread_id },
        });
        let after_del = store.snapshot();
        assert!(after_del.threads.is_empty());
        assert_eq!(after_del.active_channel_id, "chan-general");
        assert!(after_del.active_sheet.is_none());
    }

    #[test]
    fn inspect_reactions_opens_sheet_from_chip_and_message_menu() {
        let store = ColaStore::new_demo();
        let target = store
            .snapshot()
            .items
            .iter()
            .find(|i| !i.reactions.is_empty())
            .unwrap()
            .clone();
        let first_emoji = target.reactions[0].emoji.clone();

        store.dispatch_canvas_intent(CanvasIntent::InspectReactions {
            message_id: target.id.clone(),
            initial_emoji: Some(first_emoji.clone()),
        });
        match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::MessageReactions {
                message_id,
                initial_emoji,
                reactions,
                is_loading,
            } => {
                assert_eq!(message_id, &target.id);
                assert_eq!(initial_emoji.as_deref(), Some(first_emoji.as_str()));
                assert!(!is_loading);
                assert!(!reactions.is_empty());
                assert!(!reactions[0].reactors.is_empty());
            }
            other => panic!("unexpected sheet payload: {other:?}"),
        }

        // Open via message detail sheet action
        store.dispatch_canvas_intent(CanvasIntent::TapMessage {
            message_id: target.id.clone(),
        });
        let detail_sheet_id = store.snapshot().active_sheet.as_ref().unwrap().id.clone();
        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: detail_sheet_id,
            action: SheetAction::InspectReactions {
                message_id: target.id.clone(),
                initial_emoji: None,
            },
        });
        match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::MessageReactions {
                message_id,
                initial_emoji,
                reactions,
                ..
            } => {
                assert_eq!(message_id, &target.id);
                assert!(initial_emoji.is_none());
                assert!(!reactions.is_empty());
            }
            other => panic!("unexpected sheet payload: {other:?}"),
        }
    }

    #[test]
    fn user_profile_sheet_and_copy_text_work_in_demo() {
        let store = ColaStore::new_demo();
        let target = store.snapshot().items[0].clone();
        store.dispatch_canvas_intent(CanvasIntent::TapAuthor {
            did: target.author.did.clone(),
        });
        let sheet_id = store.snapshot().active_sheet.as_ref().unwrap().id.clone();
        match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::UserProfile {
                did,
                display_name,
                is_loading,
                ..
            } => {
                assert_eq!(did, &target.author.did);
                assert_eq!(display_name, &target.author.display_name);
                assert!(!is_loading);
            }
            other => panic!("unexpected sheet payload: {other:?}"),
        }

        let update = store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id,
            action: SheetAction::CopyText {
                text: target.author.did.clone(),
            },
        });
        assert!(update.actions.contains(&UiAction::CopyToClipboard {
            text: target.author.did,
        }));
    }

    #[test]
    fn unread_badges_divider_and_mark_read_work() {
        let store = ColaStore::new_demo();
        let snap = store.snapshot();
        assert_eq!(snap.unread_count, 1);
        let atproto_ch = snap.channels.iter().find(|c| c.id == "chan-atproto").unwrap();
        assert!(atproto_ch.has_unread);
        assert_eq!(atproto_ch.unread_mentions, 1);
        let space = snap.spaces.iter().find(|s| s.id == "space-atmosphere").unwrap();
        assert!(space.has_unread);
        assert_eq!(space.unread_mentions, 1);

        // Switching to chan-atproto sets the "New" divider and clears unread count.
        store.dispatch_host_event(HostEvent::ChannelSelected {
            space_id: "space-atmosphere".into(),
            channel_id: "chan-atproto".into(),
        });
        let opened = store.snapshot();
        assert_eq!(opened.unread_count, 0);
        assert!(opened.items.iter().any(|i| i.is_first_unread));
        let first_unread = opened.items.iter().find(|i| i.is_first_unread).unwrap();
        assert_eq!(first_unread.id, "tid-seed-0002");
        assert!(!opened.channels.iter().find(|c| c.id == "chan-atproto").unwrap().has_unread);
    }

    #[test]
    fn space_info_create_invite_and_leave_work_in_demo() {
        assert_eq!(
            extract_invite_code_and_community("https://colibri.social/invite/did:plc:sp1/abc123"),
            Some(("abc123".to_string(), Some("did:plc:sp1".to_string())))
        );
        assert_eq!(
            extract_invite_code_and_community("  xyz789  "),
            Some(("xyz789".to_string(), None))
        );
        assert_eq!(extract_invite_code_and_community("   "), None);
        assert_eq!(extract_invite_code_and_community("not a code"), None);

        let store = ColaStore::new_demo();
        let initial_spaces = store.snapshot().spaces.clone();
        assert!(initial_spaces.len() >= 2);
        let target_space_id = initial_spaces[0].id.clone();
        let fallback_space_id = initial_spaces[1].id.clone();

        store.dispatch_host_event(HostEvent::OpenSpaceInfoSheet {
            space_id: target_space_id.clone(),
        });
        let sheet = store.snapshot().active_sheet.clone().unwrap();
        match &sheet.payload {
            SheetPayload::SpaceInfo {
                space_id, can_leave, ..
            } => {
                assert_eq!(space_id, &target_space_id);
                assert!(*can_leave);
            }
            other => panic!("unexpected sheet payload: {other:?}"),
        }

        let invite_update = store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: sheet.id.clone(),
            action: SheetAction::CreateSpaceInvite {
                space_id: target_space_id.clone(),
            },
        });
        let expected_url = match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::SpaceInfo { invite_url, .. } => invite_url.clone().unwrap(),
            other => panic!("unexpected sheet payload: {other:?}"),
        };
        assert!(expected_url.starts_with("https://colibri.social/invite/demo-"));
        assert!(invite_update.actions.contains(&UiAction::CopyToClipboard {
            text: expected_url,
        }));

        let leave_update = store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: sheet.id.clone(),
            action: SheetAction::LeaveSpace {
                space_id: target_space_id.clone(),
            },
        });
        assert!(leave_update
            .actions
            .contains(&UiAction::DismissSheet { id: sheet.id }));
        let after = store.snapshot();
        assert!(after.active_sheet.is_none());
        assert!(!after.spaces.iter().any(|s| s.id == target_space_id));
        assert_eq!(after.active_space_id, fallback_space_id);
    }

    #[test]
    fn optimistic_send_failed_retry_and_dismiss_work() {
        let store = ColaStore::new_demo();
        store.dispatch_host_event(HostEvent::ComposerSubmitted {
            text: "flaky message".into(),
        });
        let local_msg = store.snapshot().items.last().unwrap().clone();
        assert_eq!(local_msg.body, "flaky message");
        assert_eq!(local_msg.delivery_state, DeliveryStateModel::Sent);

        // Simulate a failed live send tracked in outgoing_messages.
        let (space, channel_id) = {
            let state = store.inner.lock();
            (
                state.active_space().cloned().unwrap(),
                state.active_channel_id.clone(),
            )
        };
        {
            let mut state = store.inner.lock();
            state.outgoing_messages.insert(
                local_msg.id.clone(),
                OutgoingMessageRecord {
                    space,
                    channel_id,
                    text: local_msg.body.clone(),
                    facets: Vec::new(),
                    parent_uri: None,
                    attachments: Vec::new(),
                    state: DeliveryStateModel::Failed,
                    error: Some("network down".into()),
                },
            );
            state.commit_snapshot();
        }
        let failed = store
            .snapshot()
            .items
            .iter()
            .find(|i| i.id == local_msg.id)
            .cloned()
            .unwrap();
        assert_eq!(failed.delivery_state, DeliveryStateModel::Failed);
        assert_eq!(failed.delivery_error.as_deref(), Some("network down"));

        // Retry transitions Failed -> Sending and clears error.
        store.dispatch_canvas_intent(CanvasIntent::RetrySend {
            local_id: local_msg.id.clone(),
        });
        let retrying = store
            .snapshot()
            .items
            .iter()
            .find(|i| i.id == local_msg.id)
            .cloned()
            .unwrap();
        assert_eq!(retrying.delivery_state, DeliveryStateModel::Sending);
        assert!(retrying.delivery_error.is_none());

        // Dismiss removes message and outgoing record.
        store.dispatch_canvas_intent(CanvasIntent::DismissFailedSend {
            local_id: local_msg.id.clone(),
        });
        assert!(!store.snapshot().items.iter().any(|i| i.id == local_msg.id));
        assert!(!store.inner.lock().outgoing_messages.contains_key(&local_msg.id));
    }

    #[test]
    fn mute_channel_and_space_suppresses_unreads_and_persists() {
        let store = ColaStore::new_demo();
        assert!(store
            .snapshot()
            .channels
            .iter()
            .find(|c| c.id == "chan-atproto")
            .unwrap()
            .has_unread);

        store.dispatch_host_event(HostEvent::ToggleMuteChannel {
            channel_id: "chan-atproto".into(),
        });
        let snap = store.snapshot();
        let ch = snap.channels.iter().find(|c| c.id == "chan-atproto").unwrap();
        assert!(ch.is_muted);
        assert!(!ch.has_unread);
        assert_eq!(ch.unread_mentions, 1, "direct mention count should remain visible");
        assert!(!snap
            .spaces
            .iter()
            .find(|s| s.id == "space-atmosphere")
            .unwrap()
            .has_unread);
        assert_eq!(
            store.local_store.load_workspace_cache().unwrap().muted_channel_ids,
            vec!["chan-atproto".to_string()]
        );

        store.dispatch_host_event(HostEvent::ToggleMuteSpace {
            space_id: "space-atmosphere".into(),
        });
        assert!(store
            .snapshot()
            .spaces
            .iter()
            .find(|s| s.id == "space-atmosphere")
            .unwrap()
            .is_muted);
        assert_eq!(
            store.local_store.load_workspace_cache().unwrap().muted_space_ids,
            vec!["space-atmosphere".to_string()]
        );
    }

    #[test]
    fn voice_channel_allows_posting_when_can_post() {
        let store = ColaStore::new_demo();
        {
            let mut state = store.inner.lock();
            if let Some(chs) = state.channels_by_space.get_mut("space-atmosphere") {
                if let Some(voice) = chs.iter_mut().find(|c| c.id == "chan-lounge") {
                    voice.can_post = true;
                }
            }
            state.commit_snapshot();
        }
        store.dispatch_host_event(HostEvent::ChannelSelected {
            space_id: "space-atmosphere".into(),
            channel_id: "chan-lounge".into(),
        });
        let snap = store.snapshot();
        assert!(snap.composer.enabled);
        assert!(snap.composer.placeholder.contains("voice chat"));
        store.dispatch_host_event(HostEvent::ComposerSubmitted {
            text: "hello voice chat".into(),
        });
        assert_eq!(
            store.snapshot().items.last().map(|m| m.body.as_str()),
            Some("hello voice chat")
        );
    }

    #[test]
    fn frequent_reactions_tracks_most_used_and_persists() {
        let store = ColaStore::new_demo();
        let msg_ids: Vec<String> = store
            .snapshot()
            .items
            .iter()
            .take(3)
            .map(|m| m.id.clone())
            .collect();
        assert!(msg_ids.len() >= 3);

        // React with 🎉 once, and with 👍 twice (on different messages so both count as adds).
        store.dispatch_canvas_intent(CanvasIntent::ToggleReaction {
            message_id: msg_ids[0].clone(),
            emoji: "🎉".into(),
        });
        store.dispatch_canvas_intent(CanvasIntent::ToggleReaction {
            message_id: msg_ids[0].clone(),
            emoji: "👍".into(),
        });
        store.dispatch_canvas_intent(CanvasIntent::ToggleReaction {
            message_id: msg_ids[1].clone(),
            emoji: "👍".into(),
        });
        // Toggling off should not inflate usage further.
        store.dispatch_canvas_intent(CanvasIntent::ToggleReaction {
            message_id: msg_ids[1].clone(),
            emoji: "👍".into(),
        });

        let freq = store.snapshot().frequent_reactions.clone();
        assert_eq!(freq.first().map(String::as_str), Some("👍"));
        assert_eq!(freq.get(1).map(String::as_str), Some("🎉"));

        let cached = store.local_store.load_workspace_cache().unwrap();
        assert_eq!(cached.reaction_usage.get("👍").copied(), Some(2));
        assert_eq!(cached.reaction_usage.get("🎉").copied(), Some(1));
    }

    #[test]
    fn space_switch_remembers_last_channel_per_space() {
        let store = ColaStore::new_demo();
        let spaces = store.snapshot().spaces.clone();
        assert!(spaces.len() >= 2);
        let space_a = spaces[0].id.clone();
        let space_b = spaces[1].id.clone();

        let chs_a: Vec<String> = store
            .snapshot()
            .channels
            .iter()
            .map(|c| c.id.clone())
            .collect();
        assert!(chs_a.len() >= 2);
        let second_ch_a = chs_a[1].clone();

        store.dispatch_host_event(HostEvent::ChannelSelected {
            space_id: space_a.clone(),
            channel_id: second_ch_a.clone(),
        });
        assert_eq!(store.snapshot().active_channel_id, second_ch_a);

        store.dispatch_host_event(HostEvent::SpaceSelected {
            space_id: space_b.clone(),
        });
        assert_eq!(store.snapshot().active_space_id, space_b);

        store.dispatch_host_event(HostEvent::SpaceSelected {
            space_id: space_a.clone(),
        });
        assert_eq!(store.snapshot().active_space_id, space_a);
        assert_eq!(store.snapshot().active_channel_id, second_ch_a);

        let cached = store.local_store.load_workspace_cache().unwrap();
        assert_eq!(
            cached.last_channel_by_space.get(&space_a).map(String::as_str),
            Some(second_ch_a.as_str())
        );
    }

    #[test]
    fn emoji_pack_preview_serves_cached_pack_beyond_snapshot_cap() {
        let store = ColaStore::new_demo();
        {
            let mut state = store.inner.lock();
            for i in 0..16 {
                let owner = format!("did:plc:owner{i}");
                let rkey = format!("pack{i}");
                let uri = format!("at://{owner}/blue.moji.packs.pack/{rkey}");
                let emojis: Vec<CustomEmoji> = (0..55)
                    .map(|j| CustomEmoji {
                        uri: format!("at://{owner}/blue.moji.collection.item/e{j}"),
                        cid: None,
                        owner_did: owner.clone(),
                        name: format!("e{j}"),
                        shortcode: format!(":e{j}:"),
                        fallback: None,
                        image_url: Some(format!("https://example.com/{i}/{j}.png")),
                        alt: None,
                        pack_name: Some(format!("Pack {i}")),
                        animated: false,
                    })
                    .collect();
                let pack = EmojiPack {
                    uri: uri.clone(),
                    owner_did: owner,
                    name: format!("Pack {i}"),
                    description: String::new(),
                    emoji_uris: emojis.iter().map(|e| e.uri.clone()).collect(),
                    follow_rkey: None,
                };
                state.cache_pack(uri, (pack, emojis));
            }
            state.commit_snapshot();
        }

        let preview = store
            .emoji_pack_preview("did:plc:owner15", "pack15")
            .expect("pack beyond MAX_SNAPSHOT_EMOJI_PACKS should still resolve");
        assert_eq!(preview.name, "Pack 15");
        assert_eq!(preview.total_emojis, 55);
        assert_eq!(preview.preview_urls.len(), 16);
    }

    #[test]
    fn notifications_inbox_open_mark_seen_and_clear_work() {
        let store = ColaStore::new_demo();
        let snap = store.snapshot();
        assert_eq!(snap.notifications.len(), 2);
        assert_eq!(snap.unread_notifications, 1);
        assert!(!snap.notifications[0].rich_spans.is_empty());

        let unread_id = snap
            .notifications
            .iter()
            .find(|n| n.is_unread)
            .unwrap()
            .id
            .clone();
        store.dispatch_host_event(HostEvent::OpenNotification {
            notification_id: unread_id,
        });
        assert_eq!(store.snapshot().unread_notifications, 0);

        store.dispatch_host_event(HostEvent::ClearNotifications);
        assert!(store.snapshot().notifications.is_empty());
        assert_eq!(store.snapshot().unread_notifications, 0);
    }

    #[test]
    fn mark_channel_read_returns_put_cursor_job_and_skips_local_messages() {
        let store = ColaStore::new_demo();
        let (space_id, channel_id) = {
            let mut state = store.inner.lock();
            state.auth_status = AuthStatus::SignedIn;
            let sp_id = state.active_space_id.clone();
            let ch_id = state.active_channel_id.clone();
            let mut real_msg = state.messages.last().cloned().unwrap();
            real_msg.id = "msg-real-2".to_string();
            real_msg.placement = Some("tid-real-2".to_string());
            let mut local_msg = real_msg.clone();
            local_msg.id = "local-123".to_string();
            local_msg.placement = None;
            state.messages.push(real_msg);
            state.messages.push(local_msg);
            state.unread_by_channel.insert(
                ch_id.clone(),
                UnreadStatus {
                    channel_id: ch_id.clone(),
                    has_unread: true,
                    unread_mentions: 1,
                    cursor: Some("tid-old-1".to_string()),
                },
            );
            (sp_id, ch_id)
        };

        let job1 = store.inner.lock().mark_channel_read(&channel_id);
        match job1 {
            Some(BgJob::PutReadCursor {
                space,
                channel_id: ch,
                cursor,
            }) => {
                assert_eq!(space.id, space_id);
                assert_eq!(ch, channel_id);
                assert_eq!(cursor, "tid-real-2");
            }
            _ => panic!("expected PutReadCursor job for tid-real-2"),
        }
        assert!(!store.inner.lock().unread_by_channel[&channel_id].has_unread);

        let job2 = store.inner.lock().mark_channel_read(&channel_id);
        assert!(job2.is_none());

        {
            let mut state = store.inner.lock();
            let mut newer_msg = state.messages.last().cloned().unwrap();
            newer_msg.id = "msg-real-3".to_string();
            newer_msg.placement = Some("tid-real-3".to_string());
            state.messages.push(newer_msg);
        }
        let job3 = store.inner.lock().mark_channel_read(&channel_id);
        match job3 {
            Some(BgJob::PutReadCursor { cursor, .. }) => assert_eq!(cursor, "tid-real-3"),
            _ => panic!("expected PutReadCursor job for tid-real-3"),
        }
    }

    #[test]
    fn demo_space_admin_channels_categories_roles_moderation_and_applications_work() {
        let store = ColaStore::new_demo();
        let space_id = "space-atmosphere".to_string();

        store.dispatch_host_event(HostEvent::OpenSpaceAdminSheet {
            space_id: space_id.clone(),
        });
        match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::SpaceAdmin {
                permissions,
                categories,
                roles,
                invitations,
                bans,
                applications,
                ..
            } => {
                assert!(permissions.can_manage_space);
                assert!(permissions.can_manage_roles);
                assert!(!categories.is_empty());
                assert!(!roles.is_empty());
                assert!(!invitations.is_empty());
                assert!(!bans.is_empty());
                assert!(!applications.is_empty());
            }
            other => panic!("expected SpaceAdmin sheet, got {other:?}"),
        }

        store.dispatch_host_event(HostEvent::UpdateSpaceSettings {
            space_id: space_id.clone(),
            name: "ATmosphere Renamed".into(),
            description: "Updated".into(),
            requires_approval_to_join: true,
            link_embeds: false,
        });
        assert_eq!(store.snapshot().space_name, "ATmosphere Renamed");

        store.dispatch_host_event(HostEvent::CreateCategory {
            space_id: space_id.clone(),
            name: "Admin".into(),
        });
        store.dispatch_host_event(HostEvent::CreateChannel {
            space_id: space_id.clone(),
            name: "ops".into(),
            kind: "text".into(),
            category_rkey: None,
            description: Some("Ops chat".into()),
        });
        assert!(store.snapshot().channels.iter().any(|c| c.name == "ops"));

        store.dispatch_host_event(HostEvent::CreateRole {
            space_id: space_id.clone(),
            name: "Helper".into(),
            color: Some("#23A55A".into()),
            permissions: vec!["approval.manage".into()],
            hoisted: false,
            mentionable: true,
        });
        store.dispatch_host_event(HostEvent::ApproveApplication {
            space_id: space_id.clone(),
            did: "did:plc:applicant-sam".into(),
        });
        store.dispatch_host_event(HostEvent::UnbanMember {
            space_id: space_id.clone(),
            did: "did:plc:banned-spam".into(),
            reason: Some("Reviewed".into()),
        });
        match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::SpaceAdmin {
                roles,
                applications,
                bans,
                mod_log,
                ..
            } => {
                assert!(roles.iter().any(|r| r.name == "Helper"));
                assert!(applications.is_empty());
                assert!(bans.is_empty());
                assert!(mod_log.iter().any(|e| e.action == "unban"));
            }
            other => panic!("expected SpaceAdmin sheet, got {other:?}"),
        }
    }

    #[test]
    fn create_invite_from_admin_sheet_adds_invitation_with_url() {
        let store = ColaStore::new_demo();
        let space_id = "space-atmosphere".to_string();

        store.dispatch_host_event(HostEvent::OpenSpaceAdminSheet {
            space_id: space_id.clone(),
        });
        let sheet = store.snapshot().active_sheet.clone().unwrap();
        let initial_len = match &sheet.payload {
            SheetPayload::SpaceAdmin { invitations, .. } => invitations.len(),
            other => panic!("expected SpaceAdmin sheet, got {other:?}"),
        };

        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: sheet.id.clone(),
            action: SheetAction::CreateSpaceInvite {
                space_id: space_id.clone(),
            },
        });

        match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::SpaceAdmin { invitations, .. } => {
                assert_eq!(invitations.len(), initial_len + 1);
                for inv in invitations {
                    assert!(inv.url.starts_with("https://colibri.social/invite/"));
                    assert!(inv.url.ends_with(&inv.code));
                }
            }
            other => panic!("expected SpaceAdmin sheet, got {other:?}"),
        }
    }

    #[test]
    fn diff_channel_layout_detects_moves_reorders_and_category_order() {
        let cur_cats = vec!["cat-a".to_string(), "cat-b".to_string()];
        let cur_groups = vec![
            (None, vec!["u1".to_string()]),
            (Some("cat-a".to_string()), vec!["a1".to_string(), "a2".to_string()]),
            (Some("cat-b".to_string()), vec!["b1".to_string()]),
        ];

        // No-op produces empty diff.
        let noop = diff_channel_layout(&cur_cats, &cur_groups, &cur_cats, &cur_groups).unwrap();
        assert!(noop.moves.is_empty());
        assert!(noop.reorders.is_empty());
        assert!(noop.category_order.is_none());

        // Move a1 to uncategorized, reverse cat-a remaining, reverse category order.
        let des_cats = vec!["cat-b".to_string(), "cat-a".to_string()];
        let des_groups = vec![
            (None, vec!["a1".to_string(), "u1".to_string()]),
            (Some("cat-b".to_string()), vec!["b1".to_string()]),
            (Some("cat-a".to_string()), vec!["a2".to_string()]),
        ];
        let diff = diff_channel_layout(&cur_cats, &cur_groups, &des_cats, &des_groups).unwrap();
        assert_eq!(diff.moves, vec![("a1".to_string(), None)]);
        assert_eq!(diff.category_order, Some(des_cats));
        assert!(diff.reorders.contains(&(None, vec!["a1".to_string(), "u1".to_string()])));
        assert!(diff.reorders.contains(&(Some("cat-a".to_string()), vec!["a2".to_string()])));
        assert!(!diff.reorders.iter().any(|(c, _)| c.as_deref() == Some("cat-b")));

        // Mismatched channel set returns error.
        let missing_ch = vec![
            (None, vec!["u1".to_string()]),
            (Some("cat-a".to_string()), vec!["a1".to_string()]),
            (Some("cat-b".to_string()), vec!["b1".to_string()]),
        ];
        assert!(diff_channel_layout(&cur_cats, &cur_groups, &cur_cats, &missing_ch).is_err());

        // Mismatched category set returns error.
        assert!(diff_channel_layout(&cur_cats, &cur_groups, &["cat-a".to_string()], &cur_groups).is_err());
    }

    #[test]
    fn demo_apply_channel_layout_updates_admin_payload() {
        let store = ColaStore::new_demo();
        let space_id = "space-atmosphere".to_string();

        store.dispatch_host_event(HostEvent::OpenSpaceAdminSheet {
            space_id: space_id.clone(),
        });
        store.dispatch_host_event(HostEvent::CreateCategory {
            space_id: space_id.clone(),
            name: "Extras".into(),
        });
        let first_cat_rkey = match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::SpaceAdmin { categories, .. } => categories[0].rkey.clone(),
            other => panic!("expected SpaceAdmin sheet, got {other:?}"),
        };
        store.dispatch_host_event(HostEvent::CreateChannel {
            space_id: space_id.clone(),
            name: "alpha".into(),
            kind: "text".into(),
            category_rkey: Some(first_cat_rkey.clone()),
            description: None,
        });
        store.dispatch_host_event(HostEvent::CreateChannel {
            space_id: space_id.clone(),
            name: "beta".into(),
            kind: "text".into(),
            category_rkey: Some(first_cat_rkey.clone()),
            description: None,
        });
        store.dispatch_host_event(HostEvent::CreateChannel {
            space_id: space_id.clone(),
            name: "gamma".into(),
            kind: "text".into(),
            category_rkey: Some(first_cat_rkey),
            description: None,
        });
        let (orig_cats, orig_chs) = match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::SpaceAdmin { categories, channels, .. } => {
                (categories.clone(), channels.clone())
            }
            other => panic!("expected SpaceAdmin sheet, got {other:?}"),
        };
        assert!(orig_cats.len() >= 2);

        let cat_rkeys: Vec<String> = orig_cats.iter().map(|c| c.rkey.clone()).collect();
        let reversed_cats: Vec<String> = cat_rkeys.iter().rev().cloned().collect();

        let first_cat = &cat_rkeys[0];
        let mut uncat_ids: Vec<String> = orig_chs
            .iter()
            .filter(|c| c.category_id.as_deref().is_none_or(|id| !cat_rkeys.contains(&id.to_string())))
            .map(|c| c.id.clone())
            .collect();
        let mut first_cat_ids: Vec<String> = orig_chs
            .iter()
            .filter(|c| c.category_id.as_deref() == Some(first_cat.as_str()))
            .map(|c| c.id.clone())
            .collect();
        assert!(!first_cat_ids.is_empty());
        let moved_id = first_cat_ids.remove(0);
        uncat_ids.push(moved_id.clone());
        first_cat_ids.reverse();

        let mut groups = vec![cola_ui_models::ChannelLayoutGroupModel {
            category_rkey: None,
            channel_ids: uncat_ids.clone(),
        }];
        for rkey in &reversed_cats {
            let ids = if rkey == first_cat {
                first_cat_ids.clone()
            } else {
                orig_chs
                    .iter()
                    .filter(|c| c.category_id.as_deref() == Some(rkey.as_str()))
                    .map(|c| c.id.clone())
                    .collect()
            };
            groups.push(cola_ui_models::ChannelLayoutGroupModel {
                category_rkey: Some(rkey.clone()),
                channel_ids: ids,
            });
        }

        let expected_groups: Vec<(Option<String>, Vec<String>)> = groups
            .iter()
            .map(|g| (g.category_rkey.clone(), g.channel_ids.clone()))
            .collect();

        store.dispatch_host_event(HostEvent::ApplyChannelLayout {
            space_id: space_id.clone(),
            category_order: reversed_cats.clone(),
            groups,
        });

        match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::SpaceAdmin { categories, channels, error, .. } => {
                assert!(error.is_none(), "unexpected error: {error:?}");
                let new_cat_order: Vec<String> = categories.iter().map(|c| c.rkey.clone()).collect();
                assert_eq!(new_cat_order, reversed_cats);
                let moved = channels.iter().find(|c| c.id == moved_id).unwrap();
                assert!(moved.category_id.is_none());
                let new_first_cat_ids: Vec<String> = channels
                    .iter()
                    .filter(|c| c.category_id.as_deref() == Some(first_cat.as_str()))
                    .map(|c| c.id.clone())
                    .collect();
                assert_eq!(new_first_cat_ids, first_cat_ids);
            }
            other => panic!("expected SpaceAdmin sheet, got {other:?}"),
        }

        let state = store.inner.lock();
        let (actual_cats, actual_groups) = current_channel_layout(
            &state.categories_by_space[&space_id],
            &state.channels_by_space[&space_id],
        );
        assert_eq!(actual_cats, reversed_cats);
        assert_eq!(actual_groups, expected_groups);
    }

    #[test]
    fn current_channel_layout_groups_unknown_category_as_uncategorized() {
        let categories = vec![
            SpaceCategory {
                rkey: "cat-a".into(),
                name: "A".into(),
                position: 0,
            },
            SpaceCategory {
                rkey: "cat-b".into(),
                name: "B".into(),
                position: 1,
            },
        ];
        let mk = |id: &str, cat: Option<&str>| Channel {
            id: id.into(),
            space_id: "s1".into(),
            name: id.into(),
            topic: String::new(),
            kind: ChannelKind::Text,
            can_post: true,
            category_id: cat.map(str::to_string),
            category_name: None,
            category_order: 0,
            position: 0,
        };
        let channels = vec![
            mk("c-none", None),
            mk("c-ghost", Some("cat-deleted")),
            mk("c-a1", Some("cat-a")),
            mk("c-b1", Some("cat-b")),
        ];
        let (cat_order, groups) = current_channel_layout(&categories, &channels);
        assert_eq!(cat_order, vec!["cat-a".to_string(), "cat-b".to_string()]);
        assert_eq!(
            groups,
            vec![
                (None, vec!["c-none".to_string(), "c-ghost".to_string()]),
                (Some("cat-a".to_string()), vec!["c-a1".to_string()]),
                (Some("cat-b".to_string()), vec!["c-b1".to_string()]),
            ]
        );
    }

    #[test]
    fn apply_channel_layout_rejects_stale_layout() {
        let store = ColaStore::new_demo();
        let space_id = "space-atmosphere".to_string();

        store.dispatch_host_event(HostEvent::OpenSpaceAdminSheet {
            space_id: space_id.clone(),
        });
        let (orig_cats, orig_chs) = match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::SpaceAdmin { categories, channels, .. } => {
                (categories.clone(), channels.clone())
            }
            other => panic!("expected SpaceAdmin sheet, got {other:?}"),
        };
        let cat_rkeys: Vec<String> = orig_cats.iter().map(|c| c.rkey.clone()).collect();
        let orig_ids: Vec<String> = orig_chs.iter().map(|c| c.id.clone()).collect();

        // Omit the first channel entirely.
        let skipped = &orig_chs[0].id;
        let mut groups = vec![cola_ui_models::ChannelLayoutGroupModel {
            category_rkey: None,
            channel_ids: orig_chs
                .iter()
                .filter(|c| c.id != *skipped && c.category_id.as_deref().is_none_or(|id| !cat_rkeys.contains(&id.to_string())))
                .map(|c| c.id.clone())
                .collect(),
        }];
        for rkey in &cat_rkeys {
            groups.push(cola_ui_models::ChannelLayoutGroupModel {
                category_rkey: Some(rkey.clone()),
                channel_ids: orig_chs
                    .iter()
                    .filter(|c| c.id != *skipped && c.category_id.as_deref() == Some(rkey.as_str()))
                    .map(|c| c.id.clone())
                    .collect(),
            });
        }

        store.dispatch_host_event(HostEvent::ApplyChannelLayout {
            space_id,
            category_order: cat_rkeys,
            groups,
        });

        match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::SpaceAdmin { channels, error, .. } => {
                assert!(error.is_some());
                let after_ids: Vec<String> = channels.iter().map(|c| c.id.clone()).collect();
                assert_eq!(after_ids, orig_ids);
            }
            other => panic!("expected SpaceAdmin sheet, got {other:?}"),
        }
    }

    #[test]
    fn apply_live_sync_update_keeps_cached_messages_and_reactions_in_sync() {
        let store = ColaStore::new_demo();
        let (space_id, ch_id, my_did, target_msg_id) = {
            let mut st = store.inner.lock();
            let sp = st.active_space_id.clone();
            let ch = st.active_channel_id.clone();
            let me = st.session.did().to_string();
            let msgs = st.messages.clone();
            let mid = msgs[0].id.clone();
            st.cache_channel_messages(ch.clone(), msgs);
            (sp, ch, me, mid)
        };

        // Own optimistic reaction already present -> duplicate reactionEvent must not double count.
        {
            let mut st = store.inner.lock();
            let msg = st.messages.iter_mut().find(|m| m.id == target_msg_id).unwrap();
            msg.reactions.push(cola_core::Reaction {
                emoji: "🔥".into(),
                count: 1,
                reacted_by_me: true,
                custom_emoji_uri: None,
                custom_emoji_cid: None,
                reactors: vec![my_did.clone()],
                bridged_reactors: Vec::new(),
            });
            st.apply_live_sync_update(
                LiveSyncUpdate::ReactionChanged {
                    channel_id: ch_id.clone(),
                    target_rkey: target_msg_id.clone(),
                    emoji: "🔥".into(),
                    added: true,
                    actor_did: my_did.clone(),
                },
                &store.demo_client,
                &store.local_store,
            );
            let rx = st
                .messages
                .iter()
                .find(|m| m.id == target_msg_id)
                .unwrap()
                .reactions
                .iter()
                .find(|r| r.emoji == "🔥")
                .unwrap();
            assert_eq!(rx.count, 1);

            // Reaction from own account on another device for a new emoji applies cleanly.
            st.apply_live_sync_update(
                LiveSyncUpdate::ReactionChanged {
                    channel_id: ch_id.clone(),
                    target_rkey: target_msg_id.clone(),
                    emoji: "🎉".into(),
                    added: true,
                    actor_did: my_did.clone(),
                },
                &store.demo_client,
                &store.local_store,
            );
            let rx2 = st
                .messages
                .iter()
                .find(|m| m.id == target_msg_id)
                .unwrap()
                .reactions
                .iter()
                .find(|r| r.emoji == "🎉")
                .unwrap();
            assert_eq!(rx2.count, 1);
            assert!(rx2.reacted_by_me);

            // Removing that reaction from another device removes it cleanly.
            st.apply_live_sync_update(
                LiveSyncUpdate::ReactionChanged {
                    channel_id: ch_id.clone(),
                    target_rkey: target_msg_id.clone(),
                    emoji: "🎉".into(),
                    added: false,
                    actor_did: my_did.clone(),
                },
                &store.demo_client,
                &store.local_store,
            );
            assert!(!st
                .messages
                .iter()
                .find(|m| m.id == target_msg_id)
                .unwrap()
                .reactions
                .iter()
                .any(|r| r.emoji == "🎉"));

            // Community / Channel / Category / Role / Member / Admin / Inbox / Presence updates.
            st.apply_live_sync_update(
                LiveSyncUpdate::CommunityUpserted {
                    space: Space {
                        id: space_id.clone(),
                        handle: "renamed.colibri.social".into(),
                        name: "Renamed Space".into(),
                        description: "Updated".into(),
                        managing_app: String::new(),
                        member_count: 10,
                        icon_url: None,
                        banner_url: None,
                        is_owner: true,
                        permissions: vec!["role.manage".into()],
                        requires_approval_to_join: true,
                        link_embeds: false,
                    },
                },
                &store.demo_client,
                &store.local_store,
            );
            assert_eq!(st.active_space().unwrap().name, "Renamed Space");

            st.apply_live_sync_update(
                LiveSyncUpdate::RoleUpserted {
                    space_id: space_id.clone(),
                    role: SpaceRole {
                        rkey: "r-new".into(),
                        name: "New Role".into(),
                        color: Some("#112233".into()),
                        permissions: vec![],
                        position: 99,
                        hoisted: false,
                        mentionable: true,
                        protected: false,
                        is_default: false,
                        member_count: 1,
                    },
                },
                &store.demo_client,
                &store.local_store,
            );
            assert_eq!(st.roles_by_space[&space_id][0].rkey, "r-new");

            st.members_by_space.entry(space_id.clone()).or_default().push(MemberProfile {
                did: "did:plc:m1".into(),
                handle: "m1.bsky.social".into(),
                display_name: "M1".into(),
                avatar_color: 0,
                avatar_url: None,
                online_state: "online".into(),
                is_bot: false,
                roles: vec!["r-new".into()],
            });
            st.apply_live_sync_update(
                LiveSyncUpdate::RoleDeleted {
                    space_id: space_id.clone(),
                    rkey: "r-new".into(),
                },
                &store.demo_client,
                &store.local_store,
            );
            assert!(!st.roles_by_space[&space_id].iter().any(|r| r.rkey == "r-new"));
            assert!(!st.members_by_space[&space_id]
                .iter()
                .find(|m| m.did == "did:plc:m1")
                .unwrap()
                .roles
                .contains(&"r-new".to_string()));

            let msg_copy = st.messages[0].clone();
            st.apply_live_sync_update(
                LiveSyncUpdate::MessageDeleted {
                    channel_id: ch_id.clone(),
                    rkey: msg_copy.id.clone(),
                },
                &store.demo_client,
                &store.local_store,
            );
            assert!(!st.messages.iter().any(|m| m.id == msg_copy.id));
            assert!(!st.messages_by_channel[&ch_id]
                .iter()
                .any(|m| m.id == msg_copy.id));

            st.apply_live_sync_update(
                LiveSyncUpdate::PresenceChanged {
                    did: my_did,
                    online_state: "dnd".into(),
                    status_text: "Heads down".into(),
                    status_emoji: "🎧".into(),
                },
                &store.demo_client,
                &store.local_store,
            );
            assert_eq!(st.session.online_state(), "dnd");
            assert_eq!(st.session.status_text(), "Heads down");

            st.notifications.clear();
            st.unread_notifications = 0;
            st.apply_live_sync_update(
                LiveSyncUpdate::NotificationReceived {
                    notification: NotificationItem {
                        id: "n1".into(),
                        kind: "mention".into(),
                        author_did: "did:plc:a".into(),
                        author_name: "Alice".into(),
                        author_handle: "alice.bsky.social".into(),
                        author_avatar_url: None,
                        community_did: space_id.clone(),
                        channel_id: ch_id.clone(),
                        thread_id: None,
                        thread_name: None,
                        message_id: None,
                        message_text: String::new(),
                        facets: Vec::new(),
                        mention_role: None,
                        indexed_at: "2026-12-31T01:00:00Z".into(),
                        seen_at: None,
                    },
                },
                &store.demo_client,
                &store.local_store,
            );
            assert_eq!(st.unread_notifications, 1);
            st.apply_live_sync_update(
                LiveSyncUpdate::NotificationsSeen {
                    seen_at: Some("2026-12-31T02:00:00Z".into()),
                    cleared_at: None,
                    unread: 0,
                    channel_id: None,
                },
                &store.demo_client,
                &store.local_store,
            );
            assert_eq!(st.unread_notifications, 0);
            assert!(st.notifications[0].seen_at.is_some());
            st.apply_live_sync_update(
                LiveSyncUpdate::NotificationsSeen {
                    seen_at: None,
                    cleared_at: Some("2026-12-31T02:00:00Z".into()),
                    unread: 0,
                    channel_id: None,
                },
                &store.demo_client,
                &store.local_store,
            );
            assert!(st.notifications.is_empty());

            // Preferences update applies mutes and community order.
            let second_space = st.spaces[1].id.clone();
            let first_space = st.spaces[0].id.clone();
            let ch_copy = ch_id.clone();
            st.apply_live_sync_update(
                LiveSyncUpdate::PreferencesUpdated {
                    preferences: ActorPreferences {
                        muted_spaces: vec![first_space.clone()],
                        muted_channels: vec![ch_copy.clone()],
                        community_order: vec![second_space.clone(), first_space.clone()],
                    },
                },
                &store.demo_client,
                &store.local_store,
            );
            assert!(st.muted_spaces.contains(&first_space));
            assert!(st.muted_channels.contains(&ch_copy));
            assert_eq!(st.spaces[0].id, second_space);

            // writeState sets and clears the read-only banner.
            st.apply_live_sync_update(
                LiveSyncUpdate::WriteStateChanged {
                    mode: "readOnly".into(),
                },
                &store.demo_client,
                &store.local_store,
            );
            assert_eq!(
                st.feed_banner.as_deref(),
                Some("AppView is currently read-only")
            );
            st.apply_live_sync_update(
                LiveSyncUpdate::WriteStateChanged {
                    mode: "normal".into(),
                },
                &store.demo_client,
                &store.local_store,
            );
            assert!(st.feed_banner.is_none());

            // rateLimited surfaces banner and marks matching outgoing record failed.
            let active_space_clone = st.active_space().unwrap().clone();
            st.outgoing_messages.insert(
                "3local".into(),
                OutgoingMessageRecord {
                    space: active_space_clone,
                    channel_id: ch_id.clone(),
                    text: "hello".into(),
                    facets: Vec::new(),
                    parent_uri: None,
                    attachments: Vec::new(),
                    state: DeliveryStateModel::Sending,
                    error: None,
                },
            );
            st.apply_live_sync_update(
                LiveSyncUpdate::RateLimited {
                    space_id: ch_id.clone(),
                    collection: "social.colibri.beta.message".into(),
                    rkey: "3local".into(),
                    scope: "channel".into(),
                    window_ms: 60_000,
                    limit: 10,
                },
                &store.demo_client,
                &store.local_store,
            );
            assert_eq!(
                st.outgoing_messages["3local"].state,
                DeliveryStateModel::Failed
            );
            assert!(st
                .feed_banner
                .as_deref()
                .unwrap()
                .contains("Rate limited (10 per 60s in channel)"));

            // ModerationLogged ban refreshes bans when admin sheet is open for that space.
            let payload = st.build_space_admin_payload(&space_id).unwrap();
            st.active_sheet = Some(ActiveSheetSnapshot {
                id: "admin-test".into(),
                detent: SheetDetent::Large,
                payload,
            });
            let mod_out = st.apply_live_sync_update(
                LiveSyncUpdate::ModerationLogged {
                    space_id: space_id.clone(),
                    entry: ModerationLogEntry {
                        rkey: "mod-ban-1".into(),
                        action: "ban".into(),
                        subject_did: "did:plc:bad".into(),
                        subject_name: "Bad".into(),
                        reason: Some("spam".into()),
                        created_by: "did:plc:mod".into(),
                        created_at: "2026-12-31T03:00:00Z".into(),
                    },
                },
                &store.demo_client,
                &store.local_store,
            );
            assert!(mod_out
                .follow_up_jobs
                .iter()
                .any(|j| matches!(j, BgJob::RefreshBans { space } if space.id == space_id)));
        }
    }
}

fn current_channel_layout(
    categories: &[SpaceCategory],
    channels: &[Channel],
) -> (Vec<String>, Vec<(Option<String>, Vec<String>)>) {
    let cat_order: Vec<String> = categories.iter().map(|c| c.rkey.clone()).collect();
    let valid_cats: std::collections::HashSet<&str> =
        cat_order.iter().map(String::as_str).collect();
    let mut groups: Vec<(Option<String>, Vec<String>)> = Vec::with_capacity(cat_order.len() + 1);
    groups.push((
        None,
        channels
            .iter()
            .filter(|c| {
                c.category_id
                    .as_deref()
                    .is_none_or(|id| !valid_cats.contains(id))
            })
            .map(|c| c.id.clone())
            .collect(),
    ));
    for rkey in &cat_order {
        groups.push((
            Some(rkey.clone()),
            channels
                .iter()
                .filter(|c| c.category_id.as_deref() == Some(rkey.as_str()))
                .map(|c| c.id.clone())
                .collect(),
        ));
    }
    (cat_order, groups)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ChannelLayoutDiff {
    moves: Vec<(String, Option<String>)>,
    reorders: Vec<(Option<String>, Vec<String>)>,
    category_order: Option<Vec<String>>,
}

impl ChannelLayoutDiff {
    fn is_empty(&self) -> bool {
        self.moves.is_empty() && self.reorders.is_empty() && self.category_order.is_none()
    }
}

fn diff_channel_layout(
    current_categories: &[String],
    current_groups: &[(Option<String>, Vec<String>)],
    desired_categories: &[String],
    desired_groups: &[(Option<String>, Vec<String>)],
) -> Result<ChannelLayoutDiff, &'static str> {
    const STALE: &str = "Layout is out of date. Try again.";

    let cur_cat_set: std::collections::HashSet<&str> =
        current_categories.iter().map(String::as_str).collect();
    let des_cat_set: std::collections::HashSet<&str> =
        desired_categories.iter().map(String::as_str).collect();
    if cur_cat_set.len() != current_categories.len()
        || des_cat_set.len() != desired_categories.len()
        || cur_cat_set != des_cat_set
    {
        return Err(STALE);
    }

    let mut cur_channel_cat: std::collections::HashMap<&str, Option<&str>> =
        std::collections::HashMap::new();
    let mut cur_group_map: std::collections::HashMap<Option<&str>, &[String]> =
        std::collections::HashMap::new();
    for (cat, ids) in current_groups {
        cur_group_map.insert(cat.as_deref(), ids.as_slice());
        for id in ids {
            cur_channel_cat.insert(id.as_str(), cat.as_deref());
        }
    }

    let mut seen_groups: std::collections::HashSet<Option<&str>> = std::collections::HashSet::new();
    let mut seen_channels: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut moves: Vec<(String, Option<String>)> = Vec::new();
    let mut reorders: Vec<(Option<String>, Vec<String>)> = Vec::new();

    for (cat, ids) in desired_groups {
        if let Some(rkey) = cat.as_deref() {
            if !cur_cat_set.contains(rkey) {
                return Err(STALE);
            }
        }
        if !seen_groups.insert(cat.as_deref()) {
            return Err(STALE);
        }
        for id in ids {
            if !seen_channels.insert(id.as_str()) {
                return Err(STALE);
            }
            let Some(&old_cat) = cur_channel_cat.get(id.as_str()) else {
                return Err(STALE);
            };
            if old_cat != cat.as_deref() {
                moves.push((id.clone(), cat.clone()));
            }
        }
        let cur_ids = cur_group_map.get(&cat.as_deref()).copied().unwrap_or(&[]);
        if cur_ids != ids.as_slice() {
            reorders.push((cat.clone(), ids.clone()));
        }
    }

    if seen_channels.len() != cur_channel_cat.len() {
        return Err(STALE);
    }

    let category_order = if desired_categories != current_categories {
        Some(desired_categories.to_vec())
    } else {
        None
    };

    Ok(ChannelLayoutDiff {
        moves,
        reorders,
        category_order,
    })
}

fn invite_url_for_code(code: &str) -> String {
    format!("https://colibri.social/invite/{code}")
}

fn extract_invite_code_and_community(input: &str) -> Option<(String, Option<String>)> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(ColibriInternalLink::Invite {
        code, community, ..
    }) = parse_colibri_internal_link(trimmed)
    {
        return Some((code, community));
    }
    if !trimmed.chars().any(char::is_whitespace) && !trimmed.contains('/') {
        return Some((trimmed.to_string(), None));
    }
    None
}
