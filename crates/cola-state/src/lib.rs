//! Reactive state machine decoupled from GPUI and native toolkits.
//!
//! Coordinates ATProto OAuth / App Password login, persisted sessions, multi-Space/channel
//! navigation, live WebSocket event ingestion, immutable `ViewSnapshot` publishing, and
//! typed `UiAction` host intents.

use cola_core::{
    begin_oauth, build_http_client, color_from_did, complete_oauth, detect_media_format,
    login_with_app_password, parse_colibri_internal_link, parse_colibri_pack_link,
    parse_composer_text,
    read_image_dimensions, utc_now_iso, Attachment, AttachmentKind, AuthSession, Channel,
    ChannelKind, ColibriClient, ColibriInternalLink, CustomEmoji, EmojiPack, FacetFeature,
    InMemoryStore, InvitationDetails, JoinCommunityOutcome, LiveSyncHandle, LiveSyncUpdate,
    LocalStore, MediaCache, MemberProfile, Message,
    MessageReplyRef, MockColaClient, PendingAttachment, PendingOAuthFlow, PersistedSession,
    ProfileUpdateInput, SessionState, Space, StatusUpdateInput, StreamEvent, StreamEventParser,
    TextFacet, ThreadAnchor, ThreadSummary, WorkspaceCache, DEFAULT_APPVIEW_URL,
    NATIVE_CALLBACK_SCHEME,
};
pub use cola_core::{CachedMedia, MediaFormat};
use cola_ui_models::{
    ActiveSheetSnapshot, AttachmentCardModel, AttachmentKindModel, AuthMethodLabel, AuthSnapshot,
    AuthStatus, AuthorModel, BridgeUpdate, CanvasInsets, ChannelKindModel, ChannelSummaryModel,
    ComposerAttachmentModel, ComposerSnapshot, ConnectionStatus, ContextMenuItem,
    CustomEmojiModel, DynamicPaletteModel, EditingBannerModel, EmojiPackKindModel, EmojiPackModel,
    FeedItemModel,
    HapticKind, HostEvent, MemberSummaryModel, MentionKindModel, ReactionModel, ReplyBannerModel,
    ReplyQuoteModel, RichTextSpanModel, ScreenPoint, SheetAction, SheetDetent, SheetPayload,
    SpaceSummaryModel, StatusBarStyle, ThreadSummaryModel, UiAction, ViewSnapshot,
};
use parking_lot::Mutex;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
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
const MAX_CACHED_PACKS: usize = 32;

pub type HostNotifier = Arc<dyn Fn() + Send + Sync>;

/// User intents emitted by the embedded GPUI canvas.
#[derive(Debug, Clone, PartialEq)]
pub enum CanvasIntent {
    TapMessage {
        message_id: String,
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
    OpenThread {
        thread_id: String,
    },
    TapChannelHeader,
    LoadOlderMessages,
    ScrolledNearBottom(bool),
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
    members_by_space: HashMap<String, Vec<MemberProfile>>,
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
    invite_cache: HashMap<String, InvitationDetails>,
    invite_loading: HashSet<String>,
    invite_joining: HashSet<String>,
    invite_status: HashMap<String, String>,
    active_space_id: String,
    active_channel_id: String,
    messages: Vec<Message>,
    messages_by_channel: HashMap<String, Vec<Message>>,
    next_cursor_by_channel: HashMap<String, Option<String>>,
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
        self.active_space_id = space_id.clone();
        self.active_channel_id = channel_id.clone();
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

    fn build_snapshot(&self) -> Arc<ViewSnapshot> {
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
            active_channel
                .map(|c| c.can_post && c.kind == ChannelKind::Text)
                .unwrap_or(false)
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
                }
            })
            .collect();

        let channels = self
            .channels_by_space
            .get(&self.active_space_id)
            .map(|list| {
                list.iter()
                    .map(|c| ChannelSummaryModel {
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
            let anchored_thread = anchored_by_rkey.get(msg.id.as_str()).copied();
            items.push(message_to_item_model(
                msg,
                grouped_with_prev,
                separator_label,
                anchored_thread,
                &self.media_cache,
                &self.emoji_registry,
            ));
            prev_msg = Some(msg);
        }

        let custom_emojis = self.build_custom_emoji_models();
        let emoji_packs = self.build_emoji_pack_models();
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
            format!("Message #{channel_name}")
        } else if active_channel.is_some_and(|c| c.kind == ChannelKind::Voice) {
            format!("Voice channel #{channel_name} (Phase 2)")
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
            unread_count: 0,
            is_dark: self.is_dark,
            palette: self.dynamic_palette.clone(),
            is_loading_messages: self.is_loading_messages,
            has_older_messages: self
                .next_cursor_by_channel
                .get(&self.active_channel_id)
                .and_then(|c| c.as_ref())
                .is_some(),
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
        self.invite_cache.clear();
        self.invite_loading.clear();
        self.invite_joining.clear();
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
        self.next_cursor_by_channel.clear();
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
        self.members_by_space.clear();
        self.emoji_registry.clear();
        self.library_emoji_uris.clear();
        self.space_emoji_uris.clear();
        self.own_packs.clear();
        self.followed_pack_views.clear();
        self.space_packs.clear();
        self.discovered_pack_uris.clear();
        self.followed_packs.clear();
        self.pack_cache.clear();
        self.invite_cache.clear();
        self.invite_loading.clear();
        self.invite_joining.clear();
        self.invite_status.clear();
        self.active_space_id.clear();
        self.active_channel_id.clear();
        self.messages.clear();
        self.messages_by_channel.clear();
        self.next_cursor_by_channel.clear();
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

    fn present_channel_sheet(&mut self) {
        let Some(space) = self.active_space() else {
            return;
        };
        let space_name = space.name.clone();
        let member_count = space.member_count;
        let Some(channel) = self.active_channel() else {
            return;
        };
        let channel_name = channel.name.clone();
        let topic = channel.topic.clone();
        self.sheet_seq += 1;
        let id = format!("sheet-channel-{}", self.sheet_seq);
        let payload = SheetPayload::ChannelInfo {
            space_name,
            channel_name,
            topic,
            member_count,
            connection_label: match (&self.auth_status, self.connection_status) {
                (AuthStatus::Demo, _) => "Demo Space (offline preview)".to_string(),
                (_, ConnectionStatus::Connected) => "Live (ATProto + AppView)".to_string(),
                (_, ConnectionStatus::Syncing) => "Syncing…".to_string(),
                (_, ConnectionStatus::Offline) => "Offline".to_string(),
            },
        };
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

    fn to_workspace_cache(&self) -> WorkspaceCache {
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
        }
    }
}

/// Thread-safe reactive store shared by the embedded GPUI view and the FFI host bridge.
pub struct ColaStore {
    inner: Mutex<InnerState>,
    demo_client: MockColaClient,
    local_store: Arc<dyn LocalStore>,
    media_cache: Arc<MediaCache>,
    live_client: Mutex<Option<Arc<ColibriClient>>>,
    live_sync: Mutex<Option<LiveSyncHandle>>,
    live_sync_gen: AtomicU64,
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
            members_by_space: HashMap::new(),
            emoji_registry: HashMap::new(),
            library_emoji_uris: Vec::new(),
            space_emoji_uris: HashMap::new(),
            own_packs: Vec::new(),
            followed_pack_views: Vec::new(),
            space_packs: HashMap::new(),
            discovered_pack_uris: Vec::new(),
            followed_packs: HashMap::new(),
            pack_cache: HashMap::new(),
            invite_cache: HashMap::new(),
            invite_loading: HashSet::new(),
            invite_joining: HashSet::new(),
            invite_status: HashMap::new(),
            active_space_id: String::new(),
            active_channel_id: String::new(),
            messages: Vec::new(),
            messages_by_channel: HashMap::new(),
            next_cursor_by_channel: HashMap::new(),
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

        Arc::new(Self {
            inner: Mutex::new(inner),
            demo_client: MockColaClient::new(),
            local_store,
            media_cache,
            live_client: Mutex::new(None),
            live_sync: Mutex::new(None),
            live_sync_gen: AtomicU64::new(0),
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

    /// Handle an event sent from the native host shell.
    pub fn dispatch_host_event(self: &Arc<Self>, event: HostEvent) -> BridgeUpdate {
        let mut notify_gpui = false;
        let mut persist_snapshot: Option<(String, Vec<Message>)> = None;
        let mut bg_job: Option<BgJob> = None;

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
                    state.commit_snapshot();
                    let cache = state.to_workspace_cache();
                    let _ = self.local_store.save_workspace_cache(&cache);
                    notify_gpui = true;
                }
                HostEvent::SpaceSelected { space_id } => {
                    if state.active_space_id != space_id {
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
                            let first_ch = state
                                .channels_by_space
                                .get(&space_id)
                                .and_then(|c| c.first())
                                .map(|c| c.id.clone())
                                .unwrap_or_default();
                            state.active_channel_id = first_ch.clone();
                            if !state.channel_drafts.contains_key(&first_ch) {
                                if let Ok(Some(saved)) = self.local_store.load_draft(&first_ch) {
                                    state.channel_drafts.insert(first_ch.clone(), saved);
                                }
                            }
                            state.messages =
                                self.demo_client.seed_messages_for_channel(&first_ch);
                            state.scroll_to_bottom_seq += 1;
                            state.commit_snapshot();
                            notify_gpui = true;
                        } else if let Some(space) =
                            state.spaces.iter().find(|s| s.id == space_id).cloned()
                        {
                            let cached_first_ch = state
                                .channels_by_space
                                .get(&space_id)
                                .and_then(|chs| {
                                    chs.iter()
                                        .find(|c| c.kind == ChannelKind::Text)
                                        .or_else(|| chs.first())
                                })
                                .map(|c| c.id.clone());
                            if let Some(ch_id) = cached_first_ch {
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
                        notify_gpui = true;
                    }
                }
                HostEvent::CreateThread {
                    channel_id,
                    name,
                    anchor_message_id,
                } => {
                    bg_job = state.start_create_thread(
                        channel_id,
                        name,
                        anchor_message_id,
                        None,
                        &self.demo_client,
                        &self.local_store,
                    );
                    notify_gpui = true;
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
                HostEvent::OpenEditProfileSheet => {
                    state.present_edit_profile_sheet();
                    state.commit_snapshot();
                    notify_gpui = true;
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
                            sheet_id,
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
                            let _ = self.local_store.save_draft(&channel_id, &text);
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

                        // Build optimistic attachment preview from the first queued attachment.
                        let optimistic_attachment = attachments.first().map(|att| {
                            let is_img = att.mime_type.starts_with("image/");
                            let local_key = format!("file://{}", att.local_path);
                            if is_img {
                                let _ = state
                                    .media_cache
                                    .insert_local_file(local_key.clone(), Path::new(&att.local_path));
                            }
                            let subtitle = if att.byte_size > 0 {
                                format!("{} · {} KB", att.mime_type, (att.byte_size + 1023) / 1024)
                            } else {
                                att.mime_type.clone()
                            };
                            Attachment {
                                title: att.file_name.clone(),
                                subtitle,
                                kind: if is_img {
                                    AttachmentKind::Image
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
                            }
                        });

                        let msg = self.demo_client.create_local_message(
                            &state.session,
                            &channel_id,
                            parsed_text.clone(),
                            parsed_facets.clone(),
                            reply,
                            optimistic_attachment,
                        );
                        let local_id = msg.id.clone();
                        state.messages.push(msg);
                        state.channel_drafts.remove(&channel_id);
                        let _ = self.local_store.save_draft(&channel_id, "");
                        state.draft_revision += 1;
                        state.scroll_to_bottom_seq += 1;
                        state.near_bottom = true;
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::LightImpact,
                        });
                        state.commit_snapshot();
                        persist_snapshot = Some((channel_id.clone(), state.messages.clone()));
                        notify_gpui = true;

                        if state.auth_status == AuthStatus::SignedIn {
                            if let Some(space) = state.active_space().cloned() {
                                bg_job = Some(BgJob::SendMessage {
                                    space,
                                    channel_id,
                                    text: parsed_text,
                                    facets: parsed_facets,
                                    parent_uri,
                                    attachments,
                                    local_id,
                                });
                            }
                        }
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
                    SheetAction::ToggleReaction { message_id, emoji } => {
                        let resolved_custom =
                            resolve_custom_emoji_by_shortcode(&state.emoji_registry, &emoji);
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
                            live_react = Some((
                                msg.channel_id.clone(),
                                msg.author_did.clone(),
                                msg.id.clone(),
                                msg.uri.clone(),
                                was_reacted,
                                ce_for_toggle,
                            ));
                            state.refresh_open_message_sheet(&message_id);
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::LightImpact,
                            });
                            state.commit_snapshot();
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
                                    state.refresh_open_message_sheet(&message_id);
                                    state.pending_actions.push(UiAction::TriggerHaptic {
                                        kind: HapticKind::LightImpact,
                                    });
                                    state.commit_snapshot();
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
            let _ = self.local_store.save_messages(&channel_id, &messages);
        }
        if notify_gpui {
            self.wake_gpui();
        }
        if let Some(job) = bg_job {
            self.run_bg_job(job);
        }
        update
    }

    pub fn dispatch_canvas_intent(self: &Arc<Self>, intent: CanvasIntent) {
        let mut notify_gpui = false;
        let mut notify_host = false;
        let mut persist_snapshot: Option<(String, Vec<Message>)> = None;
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
                        live_react = Some((
                            msg.channel_id.clone(),
                            msg.author_did.clone(),
                            msg.id.clone(),
                            msg.uri.clone(),
                            was_reacted,
                            ce_for_toggle,
                        ));
                        state.refresh_open_message_sheet(&message_id);
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::LightImpact,
                        });
                        state.commit_snapshot();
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
                            sheet_id,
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
                                    sheet_id,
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
                }
            }
        }

        if let Some((channel_id, messages)) = persist_snapshot {
            self.inner
                .lock()
                .messages_by_channel
                .insert(channel_id.clone(), messages.clone());
            let _ = self.local_store.save_messages(&channel_id, &messages);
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
            BgJob::SignOut => {
                store.live_sync_gen.fetch_add(1, Ordering::AcqRel);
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
            BgJob::LoadSpace { space } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let members = client
                        .list_members(&space.id, &space.managing_app, 50)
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
                    }
                    let channels_res = client.list_channels(&space.id, &space.managing_app);
                    let fetched_threads = client
                        .list_threads(&space.id, &space.managing_app, None, 100)
                        .unwrap_or_default();
                    match channels_res {
                        Ok(channels) => {
                            let first_channel = channels
                                .iter()
                                .find(|c| c.kind == ChannelKind::Text)
                                .or_else(|| channels.first())
                                .cloned();
                            let (messages, next_cursor) = if let Some(ch) = &first_channel {
                                client
                                    .list_messages_page(&ch.id, &space.managing_app, 50, None)
                                    .map(|p| (p.messages, p.cursor))
                                    .unwrap_or_default()
                            } else {
                                (Vec::new(), None)
                            };
                            hydrate_missing_emojis(&client, &store, &messages);
                            discover_packs_from_messages(&client, &store, &messages);
                            let active_ch_id =
                                first_channel.as_ref().map(|c| c.id.clone()).unwrap_or_default();
                            let workspace_to_save = {
                                let mut state = store.inner.lock();
                                if !active_ch_id.is_empty() {
                                    state.cache_channel_messages(
                                        active_ch_id.clone(),
                                        messages.clone(),
                                    );
                                    state
                                        .next_cursor_by_channel
                                        .insert(active_ch_id.clone(), next_cursor);
                                }
                                state
                                    .channels_by_space
                                    .insert(space.id.clone(), channels);
                                state
                                    .threads_by_space
                                    .insert(space.id.clone(), fetched_threads);
                                if !members.is_empty() {
                                    state.members_by_space.insert(space.id.clone(), members);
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
                                if state.active_space_id == space.id {
                                    state.active_channel_id = active_ch_id.clone();
                                    state.messages = messages.clone();
                                    state.is_loading_messages = false;
                                    state.scroll_to_bottom_seq += 1;
                                }
                                state.commit_snapshot();
                                state.to_workspace_cache()
                            };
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
                            let workspace_to_save = {
                                let mut state = store.inner.lock();
                                state.cache_channel_messages(channel_id.clone(), messages.clone());
                                state
                                    .next_cursor_by_channel
                                    .insert(channel_id.clone(), next_cursor);
                                if state.active_channel_id == channel_id {
                                    state.messages = messages.clone();
                                    state.is_loading_messages = false;
                                    state.scroll_to_bottom_seq += 1;
                                }
                                state.commit_snapshot();
                                state.to_workspace_cache()
                            };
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
                            {
                                let mut state = store.inner.lock();
                                if let Some(msg) = state.messages.iter_mut().find(|m| m.id == local_id)
                                {
                                    msg.id = real_rkey;
                                }
                                state.feed_banner = None;
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.feed_banner = Some(format!("Send failed: {err}"));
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
                    if let Err(err) =
                        client.delete_message(&channel_id, &space.managing_app, &rkey)
                    {
                        {
                            let mut state = store.inner.lock();
                            state.feed_banner = Some(format!("Delete failed: {err}"));
                            state.commit_snapshot();
                        }
                        store.wake_both();
                    }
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
                                .insert((channel_id, rkey, emoji), rx_rkey);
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
                    if let Err(err) = client.remove_reaction(
                        &channel_id,
                        &space.managing_app,
                        &target_rkey,
                        &emoji,
                        known_reaction_rkey.as_deref(),
                    ) {
                        {
                            let mut state = store.inner.lock();
                            state.feed_banner = Some(format!("Remove reaction failed: {err}"));
                            state.commit_snapshot();
                        }
                        store.wake_both();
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
                    if state
                        .active_sheet
                        .as_ref()
                        .is_some_and(|s| s.id == sheet_id)
                    {
                        let existing_focused = state.active_sheet.as_ref().and_then(|s| match &s.payload {
                            SheetPayload::EmojiPack { focused_emoji, .. } => focused_emoji.clone(),
                            _ => None,
                        });
                        state.active_sheet = Some(ActiveSheetSnapshot {
                            id: sheet_id,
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
                                error: Some("Sign in to browse remote Bluemoji packs.".to_string()),
                                web_url,
                            },
                        });
                        state.commit_snapshot();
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
                            if state
                                .active_sheet
                                .as_ref()
                                .is_some_and(|s| s.id == sheet_id)
                            {
                                state.active_sheet = Some(ActiveSheetSnapshot {
                                    id: sheet_id,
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
                            state.commit_snapshot();
                        }
                        store.wake_both();
                        store.queue_media_for_snapshot();
                    }
                    Err(err) => {
                        {
                            let mut state = store.inner.lock();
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
                                .is_some_and(|s| s.id == sheet_id)
                            {
                                state.active_sheet = Some(ActiveSheetSnapshot {
                                    id: sheet_id,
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
            }

            match client.list_communities() {
                Ok(spaces) => {
                    let (preferred_space, preferred_channel) = {
                        let state = store.inner.lock();
                        (
                            state.active_space_id.clone(),
                            state.active_channel_id.clone(),
                        )
                    };
                    let mut channels_by_space = HashMap::new();
                    let mut threads_by_space = HashMap::new();
                    let mut members_by_space = HashMap::new();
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
                        if let Ok(members) = client.list_members(&sp.id, &sp.managing_app, 50) {
                            members_by_space.insert(sp.id.clone(), members);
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
                        if let Ok(threads) =
                            client.list_threads(&sp.id, &sp.managing_app, None, 100)
                        {
                            threads_by_space.insert(sp.id.clone(), threads);
                        }
                    } else {
                        banner = Some(
                            "Signed in! No Colibri Spaces yet on this account. Join a Space on colibri.social or tap your avatar to switch to Demo Space."
                                .to_string(),
                        );
                    }

                    hydrate_missing_emojis(&client, &store, &initial_messages);
                    discover_packs_from_messages(&client, &store, &initial_messages);

                    let workspace_to_save = {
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
                        for (k, v) in channels_by_space {
                            state.channels_by_space.insert(k, v);
                        }
                        for (k, v) in threads_by_space {
                            state.threads_by_space.insert(k, v);
                        }
                        for (k, v) in members_by_space {
                            state.members_by_space.insert(k, v);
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
                        state.commit_snapshot();
                        state.to_workspace_cache()
                    };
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
                    Self::spawn_preload_workspace(store, client);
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
                    if let Ok(members) = client.list_members(&sp.id, &sp.managing_app, 50) {
                        let urls: Vec<String> = members
                            .iter()
                            .filter_map(|m| m.avatar_url.clone())
                            .collect();
                        {
                            let mut state = store.inner.lock();
                            state.members_by_space.insert(sp.id.clone(), members);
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
        let my_gen = store.live_sync_gen.fetch_add(1, Ordering::AcqRel) + 1;
        let old = store.live_sync.lock().take();
        if let Some(mut old) = old {
            old.stop();
        }
        let session = client.current_session();
        let appview_url = {
            let state = store.inner.lock();
            if state.appview_url.is_empty() {
                session.appview_url.clone()
            } else {
                state.appview_url.clone()
            }
        };
        let aud = if space.managing_app.is_empty() {
            match client.appview_did() {
                Ok(d) => d,
                Err(_) => return,
            }
        } else {
            space.managing_app.clone()
        };
        let Ok(token) = client.get_service_auth(&aud, "social.colibri.beta.sync.subscribeEvents")
        else {
            return;
        };
        if store.live_sync_gen.load(Ordering::Acquire) != my_gen {
            return;
        }

        let store_cb = Arc::clone(&store);
        let client_cb = Arc::clone(&client);
        let handle = LiveSyncHandle::start(
            appview_url,
            token,
            session.did,
            space.id,
            channel_id,
            Arc::new(move |update| {
                let mut changed = false;
                let mut needs_media = false;
                let mut missing_emoji_msgs: Vec<Message> = Vec::new();
                {
                    let mut state = store_cb.inner.lock();
                    match update {
                        LiveSyncUpdate::Connected => {
                            if store_cb.live_sync_gen.load(Ordering::Acquire) == my_gen {
                                state.connection_status = ConnectionStatus::Connected;
                                state.commit_snapshot();
                                changed = true;
                            }
                        }
                        LiveSyncUpdate::Disconnected(_) => {
                            if store_cb.live_sync_gen.load(Ordering::Acquire) == my_gen
                                && state.auth_status == AuthStatus::SignedIn
                            {
                                state.connection_status = ConnectionStatus::Offline;
                                state.commit_snapshot();
                                changed = true;
                            }
                        }
                        LiveSyncUpdate::MessageCreated {
                            channel_id,
                            message,
                        } => {
                            if state.active_channel_id == channel_id
                                && !state.messages.iter().any(|m| m.id == message.id)
                            {
                                let has_missing = collect_message_emoji_uris(std::slice::from_ref(&message))
                                    .into_iter()
                                    .any(|u| !state.emoji_registry.contains_key(&u));
                                if has_missing {
                                    missing_emoji_msgs.push(message.clone());
                                }
                                state.messages.push(message);
                                state.scroll_to_bottom_seq += 1;
                                state.commit_snapshot();
                                changed = true;
                                needs_media = true;
                            }
                        }
                        LiveSyncUpdate::MessageUpdated {
                            channel_id,
                            message,
                        } => {
                            if state.active_channel_id == channel_id {
                                let has_missing = collect_message_emoji_uris(std::slice::from_ref(&message))
                                    .into_iter()
                                    .any(|u| !state.emoji_registry.contains_key(&u));
                                if let Some(slot) =
                                    state.messages.iter_mut().find(|m| m.id == message.id)
                                {
                                    if has_missing {
                                        missing_emoji_msgs.push(message.clone());
                                    }
                                    *slot = message;
                                    state.commit_snapshot();
                                    changed = true;
                                    needs_media = true;
                                }
                            }
                        }
                        LiveSyncUpdate::MessageDeleted { channel_id, rkey } => {
                            if state.active_channel_id == channel_id {
                                let before = state.messages.len();
                                state.messages.retain(|m| m.id != rkey);
                                if state.messages.len() != before {
                                    state.commit_snapshot();
                                    changed = true;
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
                            if actor_did != state.session.did()
                                && state.active_channel_id == channel_id
                            {
                                let custom = if added {
                                    resolve_custom_emoji_by_shortcode(&state.emoji_registry, &emoji)
                                } else {
                                    None
                                };
                                if let Some(msg) =
                                    state.messages.iter_mut().find(|m| m.id == target_rkey)
                                {
                                    if let Some(rx) =
                                        msg.reactions.iter_mut().find(|r| r.emoji == emoji)
                                    {
                                        if added {
                                            rx.count += 1;
                                        } else {
                                            rx.count = rx.count.saturating_sub(1);
                                        }
                                        msg.reactions.retain(|r| r.count > 0);
                                    } else if added {
                                        msg.reactions.push(cola_core::Reaction {
                                            emoji,
                                            count: 1,
                                            reacted_by_me: false,
                                            custom_emoji_uri: custom.as_ref().map(|(u, _)| u.clone()),
                                            custom_emoji_cid: custom.and_then(|(_, c)| c),
                                        });
                                    }
                                    state.commit_snapshot();
                                    changed = true;
                                }
                            }
                        }
                    }
                }
                if !missing_emoji_msgs.is_empty() {
                    let s = Arc::clone(&store_cb);
                    let c = Arc::clone(&client_cb);
                    std::thread::spawn(move || {
                        hydrate_missing_emojis(&c, &s, &missing_emoji_msgs);
                        {
                            let mut state = s.inner.lock();
                            state.refresh_open_sheet_media_paths();
                            state.commit_snapshot();
                        }
                        s.wake_both();
                        s.queue_media_for_snapshot();
                    });
                }
                if changed {
                    store_cb.wake_both();
                }
                if needs_media {
                    store_cb.queue_media_for_snapshot();
                }
            }),
        );

        if let Ok(mut h) = handle {
            if store.live_sync_gen.load(Ordering::Acquire) == my_gen {
                *store.live_sync.lock() = Some(h);
            } else {
                std::thread::spawn(move || {
                    h.stop();
                });
            }
        }
    }

    fn wake_gpui(&self) {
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
    LoadInvitation {
        code: String,
        community: Option<String>,
    },
    JoinInvitation {
        code: String,
        community_did: Option<String>,
    },
    LoadChannel {
        space: Space,
        channel_id: String,
    },
    CreateThread {
        space: Space,
        channel_id: String,
        name: String,
        anchor: Option<ThreadAnchor>,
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
        sheet_id: String,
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
    }
}

fn hydrate_missing_emojis(
    client: &ColibriClient,
    store: &Arc<ColaStore>,
    messages: &[Message],
) {
    let mut inline_entries: Vec<CustomEmoji> = Vec::new();
    let mut missing_uris: Vec<String> = Vec::new();
    {
        let state = store.inner.lock();
        let mut seen = HashSet::new();
        for msg in messages {
            for facet in &msg.facets {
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
                        } else if !state.emoji_registry.contains_key(uri)
                            && seen.insert(uri.clone())
                        {
                            missing_uris.push(uri.clone());
                        }
                    }
                }
            }
            for rx in &msg.reactions {
                if let Some(uri) = &rx.custom_emoji_uri {
                    if !state.emoji_registry.contains_key(uri) && seen.insert(uri.clone()) {
                        missing_uris.push(uri.clone());
                    }
                }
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
        let mut custom_emoji_uri: Option<String> = None;
        let mut custom_emoji_url: Option<String> = None;
        let mut custom_emoji_name: Option<String> = None;

        for f in &valid {
            if f.byte_start <= start && end <= f.byte_end {
                for feat in &f.features {
                    match feat {
                        FacetFeature::Link { uri } => link_url = Some(uri.clone()),
                        FacetFeature::Mention { .. } => {
                            mention_kind = Some(MentionKindModel::User);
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
                custom_emoji_uri,
                custom_emoji_url,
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
        following: t.following,
        has_unread: t.has_unread,
    }
}

fn message_to_item_model(
    msg: &Message,
    grouped_with_prev: bool,
    separator_label: Option<String>,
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
}
