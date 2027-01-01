//! Colibri domain models aligned with `social.colibri.beta.*` AT Protocol lexicons.

use serde::{Deserialize, Serialize};

fn default_true_bool() -> bool {
    true
}

/// A Colibri Space (community container holding channels and roles).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Space {
    pub id: String,
    #[serde(default)]
    pub handle: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// DID of the AppView managing this Space (e.g. `did:web:api.colibri.social`).
    #[serde(default)]
    pub managing_app: String,
    pub member_count: u32,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub banner_url: Option<String>,
    #[serde(default)]
    pub is_owner: bool,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub requires_approval_to_join: bool,
    #[serde(default = "default_true_bool")]
    pub link_embeds: bool,
}

impl Space {
    pub fn has_permission(&self, perm: &str) -> bool {
        self.is_owner
            || self
                .permissions
                .iter()
                .any(|p| p == "community.admin" || p == perm)
    }

    pub fn can_manage_any(&self) -> bool {
        const ADMIN_PERMS: &[&str] = &[
            "community.manage",
            "channel.create",
            "channel.update",
            "channel.delete",
            "category.create",
            "category.update",
            "category.delete",
            "invitation.create",
            "invitation.delete",
            "member.kick",
            "member.ban",
            "member.unban",
            "moderation.viewLog",
            "role.manage",
            "approval.manage",
        ];
        ADMIN_PERMS.iter().any(|p| self.has_permission(p))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ChannelKind {
    #[default]
    Text,
    Voice,
}

/// A text or voice channel inside a Colibri Space.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channel {
    /// Channel space reference (its identity on Colibri).
    pub id: String,
    pub space_id: String,
    pub name: String,
    pub topic: String,
    #[serde(default)]
    pub kind: ChannelKind,
    #[serde(default = "default_true")]
    pub can_post: bool,
    #[serde(default)]
    pub category_id: Option<String>,
    #[serde(default)]
    pub category_name: Option<String>,
    #[serde(default)]
    pub category_order: i32,
    #[serde(default)]
    pub position: i32,
}

/// Per-channel unread status (`social.colibri.beta.channel.defs#unreadStatus`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnreadStatus {
    pub channel_id: String,
    #[serde(default)]
    pub has_unread: bool,
    #[serde(default)]
    pub unread_mentions: u32,
    #[serde(default)]
    pub cursor: Option<String>,
}

/// Reference to the message a thread was opened from (`social.colibri.beta.defs#spaceRecordRef`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadAnchor {
    pub space: String,
    pub did: String,
    pub rkey: String,
    #[serde(default)]
    pub cid: Option<String>,
}

/// A thread space sitting beside a text channel (`social.colibri.beta.thread.defs#threadView`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadSummary {
    pub id: String,
    pub channel_id: String,
    pub space_id: String,
    pub name: String,
    #[serde(default)]
    pub anchor: Option<ThreadAnchor>,
    #[serde(default)]
    pub created_by: String,
    #[serde(default)]
    pub last_activity_at: String,
    #[serde(default)]
    pub message_count: u32,
    #[serde(default)]
    pub is_private: bool,
    #[serde(default)]
    pub is_closed: bool,
    #[serde(default)]
    pub is_locked: bool,
    #[serde(default = "default_true")]
    pub can_post: bool,
    #[serde(default)]
    pub can_close: bool,
    #[serde(default)]
    pub can_lock: bool,
    #[serde(default)]
    pub can_delete: bool,
    #[serde(default)]
    pub following: bool,
    #[serde(default)]
    pub has_unread: bool,
}

fn default_true() -> bool {
    true
}

/// Minimal author profile displayed alongside a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorProfile {
    pub did: String,
    pub handle: String,
    pub display_name: String,
    /// Packed `0xRRGGBB` avatar tint color.
    pub avatar_color: u32,
    pub role_badge: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
}

/// Community member summary used for `@mention` autocomplete and member lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberProfile {
    pub did: String,
    pub handle: String,
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    pub avatar_color: u32,
    #[serde(default = "default_online_state")]
    pub online_state: String,
    #[serde(default)]
    pub is_bot: bool,
    #[serde(default)]
    pub roles: Vec<String>,
}

fn default_online_state() -> String {
    "offline".to_string()
}

/// Input payload for updating `social.colibri.beta.actor.profile/self`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProfileUpdateInput {
    pub display_name: String,
    pub description: String,
    pub pronouns: String,
    pub sync_bluesky: bool,
    pub accent_color: Option<String>,
    pub banner_color: Option<String>,
    pub avatar_local_path: Option<String>,
    pub clear_avatar: bool,
}

/// Input payload for updating presence via `social.colibri.beta.actor.setStatus`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusUpdateInput {
    /// Allowed values: `"online"`, `"away"`, `"dnd"`, `"offline"`.
    pub online_state: String,
    pub status_text: Option<String>,
    pub status_emoji: Option<String>,
}

/// Local attachment queued inside the composer prior to upload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingAttachment {
    pub local_path: String,
    pub file_name: String,
    pub mime_type: String,
    #[serde(default)]
    pub alt: String,
    #[serde(default)]
    pub spoiler: bool,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub byte_size: u64,
}

/// Reference to a parent message (`parentUri` in `social.colibri.beta.message`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageReplyRef {
    pub message_id: String,
    pub uri: String,
    pub author_name: String,
    pub preview: String,
    #[serde(default)]
    pub author_avatar_url: Option<String>,
}

/// Normalized custom emoji (`blue.moji.collection.item` / `social.colibri.beta.emoji.defs#emojiView`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomEmoji {
    pub uri: String,
    #[serde(default)]
    pub cid: Option<String>,
    #[serde(default)]
    pub owner_did: String,
    /// Name without surrounding colons (e.g. `"neocat_cute"`).
    pub name: String,
    /// Colon-wrapped shortcode (e.g. `":neocat_cute:"`).
    pub shortcode: String,
    #[serde(default)]
    pub image_url: Option<String>,
    #[serde(default)]
    pub alt: Option<String>,
    #[serde(default)]
    pub fallback: Option<String>,
    #[serde(default)]
    pub animated: bool,
    #[serde(default)]
    pub pack_name: Option<String>,
}

/// Shareable custom emoji pack (`blue.moji.packs.pack` / `social.colibri.beta.emoji.defs#packView`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmojiPack {
    pub uri: String,
    #[serde(default)]
    pub owner_did: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub emoji_uris: Vec<String>,
    #[serde(default)]
    pub follow_rkey: Option<String>,
}

/// All custom emojis and packs owned by a single user or community DID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct EmojiCatalog {
    pub owner_did: String,
    #[serde(default)]
    pub emojis: Vec<CustomEmoji>,
    #[serde(default)]
    pub packs: Vec<EmojiPack>,
}

/// The signed-in user's Bluemoji library (own uploads + followed packs/emojis).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct EmojiLibrary {
    pub own: EmojiCatalog,
    #[serde(default)]
    pub followed_packs: Vec<EmojiPack>,
    #[serde(default)]
    pub followed_emojis: Vec<CustomEmoji>,
}

/// Someone on another service who reacted through a bridge (`social.colibri.beta.bridge.defs#bridgedReactor`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgedReactor {
    pub platform: String,
    pub remote_id: String,
    pub name: String,
}

/// Emoji reaction count and whether the active user has reacted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reaction {
    pub emoji: String,
    pub count: u32,
    pub reacted_by_me: bool,
    #[serde(default)]
    pub custom_emoji_uri: Option<String>,
    #[serde(default)]
    pub custom_emoji_cid: Option<String>,
    #[serde(default)]
    pub reactors: Vec<String>,
    #[serde(default)]
    pub bridged_reactors: Vec<BridgedReactor>,
}

/// Optional rich attachment preview rendered beneath message text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachment {
    pub title: String,
    pub subtitle: String,
    pub kind: AttachmentKind,
    /// Packed `0xRRGGBB` accent color for the attachment badge.
    pub accent_color: u32,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub preview_url: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub alt: Option<String>,
    #[serde(default)]
    pub spoiler: bool,
    #[serde(default)]
    pub site_name: Option<String>,
    #[serde(default)]
    pub author_name: Option<String>,
    #[serde(default)]
    pub author_avatar_url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentKind {
    Image,
    Video,
    Audio,
    Link,
    Code,
    File,
}

/// Rich-text facet anchored by UTF-8 byte offsets (`social.colibri.beta.richtext.facet` /
/// `app.bsky.richtext.facet` / `blue.moji.richtext.facet`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextFacet {
    pub byte_start: usize,
    pub byte_end: usize,
    pub features: Vec<FacetFeature>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FacetFeature {
    Link { uri: String },
    Mention { did: String },
    Channel { channel_id: String },
    Role { role_id: String },
    CustomEmoji {
        uri: String,
        #[serde(default)]
        cid: Option<String>,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        image_url: Option<String>,
    },
    Bold,
    Italic,
    Underline,
    Strikethrough,
    Code,
    CodeBlock { lang: Option<String> },
    Spoiler,
    Heading { level: u8 },
    List { ordered: bool },
    Subtext,
    Time { datetime: String },
}

/// Attribution when a message was bridged from an external service (e.g., Discord).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeAttribution {
    pub service: String,
    pub external_author: String,
}

/// A message in a Colibri channel (`social.colibri.beta.message`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// TID / record key (`rkey`).
    pub id: String,
    /// Canonical AT-URI (`at://<did>/social.colibri.beta.message/<tid>`).
    pub uri: String,
    pub channel_id: String,
    #[serde(default)]
    pub author_did: String,
    pub author: AuthorProfile,
    pub text: String,
    #[serde(default)]
    pub facets: Vec<TextFacet>,
    pub created_at_iso: String,
    pub timestamp_label: String,
    pub updated_at_iso: Option<String>,
    pub reply_to: Option<MessageReplyRef>,
    pub reactions: Vec<Reaction>,
    pub attachment: Option<Attachment>,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    pub thread_reply_count: u32,
    pub bridged_from: Option<BridgeAttribution>,
    /// True for messages authored by the active user.
    pub is_mine: bool,
    #[serde(default)]
    pub placement: Option<String>,
}

impl Message {
    /// Toggle a reaction emoji for the current user, pruning zero-count entries.
    pub fn toggle_reaction(&mut self, emoji: &str) {
        if let Some(existing) = self.reactions.iter_mut().find(|r| r.emoji == emoji) {
            if existing.reacted_by_me {
                existing.reacted_by_me = false;
                existing.count = existing.count.saturating_sub(1);
            } else {
                existing.reacted_by_me = true;
                existing.count += 1;
            }
            self.reactions.retain(|r| r.count > 0);
        } else {
            self.reactions.push(Reaction {
                emoji: emoji.to_string(),
                count: 1,
                reacted_by_me: true,
                custom_emoji_uri: None,
                custom_emoji_cid: None,
                reactors: Vec::new(),
                bridged_reactors: Vec::new(),
            });
        }
    }

    /// Toggle a reaction emoji, attaching custom Bluemoji metadata when creating a new entry.
    pub fn toggle_reaction_with_custom(
        &mut self,
        emoji: &str,
        custom_emoji: Option<(&str, Option<&str>)>,
    ) {
        if let Some(existing) = self.reactions.iter_mut().find(|r| r.emoji == emoji) {
            if existing.reacted_by_me {
                existing.reacted_by_me = false;
                existing.count = existing.count.saturating_sub(1);
            } else {
                existing.reacted_by_me = true;
                existing.count += 1;
                if existing.custom_emoji_uri.is_none() {
                    if let Some((uri, cid)) = custom_emoji {
                        existing.custom_emoji_uri = Some(uri.to_string());
                        existing.custom_emoji_cid = cid.map(str::to_string);
                    }
                }
            }
            self.reactions.retain(|r| r.count > 0);
        } else {
            self.reactions.push(Reaction {
                emoji: emoji.to_string(),
                count: 1,
                reacted_by_me: true,
                custom_emoji_uri: custom_emoji.map(|(u, _)| u.to_string()),
                custom_emoji_cid: custom_emoji.and_then(|(_, c)| c.map(str::to_string)),
                reactors: Vec::new(),
                bridged_reactors: Vec::new(),
            });
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationItem {
    pub id: String,
    pub kind: String,
    pub author_did: String,
    pub author_name: String,
    pub author_handle: String,
    #[serde(default)]
    pub author_avatar_url: Option<String>,
    pub community_did: String,
    pub channel_id: String,
    #[serde(default)]
    pub thread_id: Option<String>,
    #[serde(default)]
    pub thread_name: Option<String>,
    #[serde(default)]
    pub message_id: Option<String>,
    #[serde(default)]
    pub message_text: String,
    #[serde(default)]
    pub facets: Vec<TextFacet>,
    #[serde(default)]
    pub mention_role: Option<String>,
    pub indexed_at: String,
    #[serde(default)]
    pub seen_at: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationPage {
    pub notifications: Vec<NotificationItem>,
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpaceCategory {
    pub rkey: String,
    pub name: String,
    #[serde(default)]
    pub position: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpaceInvitation {
    pub code: String,
    #[serde(default)]
    pub created_by: String,
    #[serde(default = "default_true_bool")]
    pub active: bool,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub expires_at: Option<String>,
    #[serde(default)]
    pub uses: u32,
    #[serde(default)]
    pub max_uses: Option<u32>,
    #[serde(default)]
    pub skip_approval: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpaceRole {
    pub rkey: String,
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub position: i32,
    #[serde(default)]
    pub hoisted: bool,
    #[serde(default)]
    pub mentionable: bool,
    #[serde(default)]
    pub protected: bool,
    #[serde(default)]
    pub is_default: bool,
    #[serde(default)]
    pub member_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BannedMember {
    pub did: String,
    #[serde(default)]
    pub handle: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub banned_by: String,
    #[serde(default)]
    pub banned_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModerationLogEntry {
    pub rkey: String,
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub subject_did: String,
    #[serde(default)]
    pub subject_name: String,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub created_by: String,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoinApplication {
    pub did: String,
    #[serde(default)]
    pub handle: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub dismissed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActorPreferences {
    #[serde(default)]
    pub muted_spaces: Vec<String>,
    #[serde(default)]
    pub muted_channels: Vec<String>,
    #[serde(default)]
    pub community_order: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MuteSubject {
    Actor(String),
    Channel(String),
    Thread(String),
}
