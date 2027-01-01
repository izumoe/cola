//! Pure data/layout contract shared across GPUI, Kotlin (Android), and Swift (iOS).
//!
//! This crate MUST remain strictly free of `gpui`, `jni`, `ndk`, `objc2`, and UI toolkit
//! dependencies so unit tests and native shells stay decoupled from the renderer graph.

use serde::{Deserialize, Serialize};

/// Events sent from native host shells (Swift / Kotlin) into Rust.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DynamicPaletteModel {
    pub canvas_bg: u32,
    pub embed_bg: u32,
    pub chip_bg: u32,
    pub text_primary: u32,
    pub text_secondary: u32,
    pub text_muted: u32,
    pub accent: u32,
    pub link: u32,
    pub mention_text: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HostEvent {
    SheetDismissed {
        id: String,
    },
    SafeAreaChanged {
        top: f32,
        bottom: f32,
        left: f32,
        right: f32,
    },
    KeyboardInsetChanged {
        height: f32,
        animation_duration_ms: u32,
    },
    ComposerSubmitted {
        text: String,
    },
    ComposerHeightChanged {
        height: f32,
    },
    TopChromeHeightChanged {
        height: f32,
    },
    ThemeChanged {
        is_dark: bool,
        #[serde(default)]
        palette: Option<DynamicPaletteModel>,
    },
    SheetActionTriggered {
        sheet_id: String,
        action: SheetAction,
    },
    ContextMenuItemSelected {
        menu_id: String,
        item_id: String,
    },
    ContextMenuDismissed {
        menu_id: String,
    },
    ReplyCleared,
    ComposerDraftChanged {
        text: String,
    },
    EditCleared,
    AttachmentAdded {
        local_path: String,
        file_name: String,
        mime_type: String,
    },
    AttachmentRemoved {
        index: usize,
    },
    AttachmentUpdated {
        index: usize,
        alt: String,
        spoiler: bool,
    },
    OpenEditProfileSheet,
    SaveProfile {
        display_name: String,
        description: String,
        pronouns: String,
        sync_bluesky: bool,
        accent_color: Option<String>,
        banner_color: Option<String>,
        avatar_local_path: Option<String>,
        clear_avatar: bool,
        online_state: String,
        status_text: String,
        status_emoji: String,
    },
    SetOnlineStatus {
        online_state: String,
        status_text: String,
        status_emoji: String,
    },
    // Auth & Discord-style Space/Channel navigation events
    #[serde(rename = "start_oauth_login")]
    StartOAuthLogin {
        handle: String,
        appview_url: String,
    },
    AuthCallbackReceived {
        url: String,
    },
    AuthCancelled,
    LoginWithAppPassword {
        identifier: String,
        app_password: String,
        pds_url: Option<String>,
        appview_url: String,
    },
    EnterDemoMode,
    SignOut,
    SpaceSelected {
        space_id: String,
    },
    ReorderSpaces {
        space_ids: Vec<String>,
    },
    ChannelSelected {
        space_id: String,
        channel_id: String,
    },
    RefreshChannel,
    OpenAccountSheet,
    OpenUserProfile {
        did: String,
    },
    OpenSpaceInfoSheet {
        space_id: String,
    },
    JoinSpaceByInvite {
        input: String,
    },
    ToggleMuteSpace {
        space_id: String,
    },
    ToggleMuteChannel {
        channel_id: String,
    },
    OpenChannelInfoSheet,
    OpenEmojiPackSheet {
        owner_did: String,
        pack_rkey: String,
    },
    ThreadSelected {
        space_id: String,
        thread_id: String,
    },
    CloseThread,
    CreateThread {
        channel_id: String,
        name: String,
        #[serde(default)]
        anchor_message_id: Option<String>,
    },
    ToggleFollowThread {
        thread_id: String,
    },
    LoadMoreMembers,
    LoadMoreThreads {
        #[serde(default)]
        channel_id: Option<String>,
    },
    SetAnimateGifs {
        enabled: bool,
    },
    RefreshNotifications,
    LoadMoreNotifications,
    MarkNotificationsSeen,
    ClearNotifications,
    OpenNotification {
        notification_id: String,
    },
    OpenSpaceAdminSheet {
        space_id: String,
    },
    UpdateSpaceSettings {
        space_id: String,
        name: String,
        description: String,
        requires_approval_to_join: bool,
        link_embeds: bool,
    },
    CreateChannel {
        space_id: String,
        name: String,
        kind: String,
        #[serde(default)]
        category_rkey: Option<String>,
        #[serde(default)]
        description: Option<String>,
    },
    UpdateChannel {
        space_id: String,
        channel_id: String,
        name: String,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        category_rkey: Option<String>,
        #[serde(default)]
        remove_category: bool,
    },
    DeleteChannel {
        space_id: String,
        channel_id: String,
    },
    CreateCategory {
        space_id: String,
        name: String,
    },
    UpdateCategory {
        space_id: String,
        category_rkey: String,
        name: String,
    },
    ApplyChannelLayout {
        space_id: String,
        category_order: Vec<String>,
        groups: Vec<ChannelLayoutGroupModel>,
    },
    DeleteCategory {
        space_id: String,
        category_rkey: String,
    },
    DeleteInvitation {
        space_id: String,
        code: String,
    },
    KickMember {
        space_id: String,
        did: String,
        #[serde(default)]
        reason: Option<String>,
    },
    BanMember {
        space_id: String,
        did: String,
        #[serde(default)]
        reason: Option<String>,
        #[serde(default)]
        hide_messages: Option<String>,
    },
    UnbanMember {
        space_id: String,
        did: String,
        #[serde(default)]
        reason: Option<String>,
    },
    CreateRole {
        space_id: String,
        name: String,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        permissions: Vec<String>,
        #[serde(default)]
        hoisted: bool,
        #[serde(default)]
        mentionable: bool,
    },
    UpdateRole {
        space_id: String,
        role_rkey: String,
        name: String,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        permissions: Vec<String>,
        #[serde(default)]
        hoisted: bool,
        #[serde(default)]
        mentionable: bool,
    },
    DeleteRole {
        space_id: String,
        role_rkey: String,
    },
    SetMemberRoles {
        space_id: String,
        did: String,
        #[serde(default)]
        roles: Vec<String>,
    },
    ApproveApplication {
        space_id: String,
        did: String,
    },
    DismissApplication {
        space_id: String,
        did: String,
    },
}

/// Actions dispatched from a native modal sheet back into Rust state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SheetAction {
    ReplyToMessage { message_id: String },
    EditMessage { message_id: String },
    DeleteMessage { message_id: String },
    CopyMessageText { message_id: String },
    CopyMessageLink { message_id: String },
    CopyText { text: String },
    LeaveSpace { space_id: String },
    CreateSpaceInvite { space_id: String },
    ToggleMuteSpace { space_id: String },
    ToggleMuteChannel { channel_id: String },
    ToggleReaction { message_id: String, emoji: String },
    InspectReactions {
        message_id: String,
        #[serde(default)]
        initial_emoji: Option<String>,
    },
    OpenThread { thread_id: String },
    CreateThreadFromMessage { message_id: String, name: String },
    ToggleFollowThread { thread_id: String },
    SetThreadClosed { thread_id: String, closed: bool },
    SetThreadLocked { thread_id: String, locked: bool },
    DeleteThread { thread_id: String },
    ToggleFollowEmojiPack { pack_uri: String },
    InsertEmojiIntoComposer { shortcode: String },
    OpenExternalUrl { url: String },
    OpenEditProfile,
    SimulateIncomingMessage,
    RefreshChannel,
    SwitchToDemo,
    SignOut,
    Close,
}

/// Typed asynchronous intents emitted from Rust for main-thread consumption by the host shell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UiAction {
    PresentSheet {
        id: String,
        detent: SheetDetent,
        payload: SheetPayload,
    },
    DismissSheet {
        id: String,
    },
    ShowContextMenu {
        id: String,
        items: Vec<ContextMenuItem>,
        anchor: ScreenPoint,
    },
    TriggerHaptic {
        kind: HapticKind,
    },
    SetStatusBarStyle {
        style: StatusBarStyle,
    },
    OpenAuthUrl {
        url: String,
        callback_scheme: String,
    },
    OpenExternalUrl {
        url: String,
    },
    PlayVideo {
        url: String,
        title: String,
    },
    OpenImage {
        url: String,
        title: String,
        alt: Option<String>,
    },
    CopyToClipboard {
        text: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SheetDetent {
    Medium,
    Large,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SheetPayload {
    MessageDetail {
        message_id: String,
        author_name: String,
        author_handle: String,
        #[serde(default)]
        author_avatar_url: Option<String>,
        #[serde(default)]
        author_avatar_local_path: Option<String>,
        timestamp: String,
        body: String,
        thread_reply_count: u32,
        #[serde(default)]
        thread_id: Option<String>,
        reactions: Vec<ReactionModel>,
        bridged_source: Option<String>,
        #[serde(default)]
        is_mine: bool,
        #[serde(default)]
        edited: bool,
    },
    ChannelInfo {
        space_name: String,
        channel_name: String,
        topic: String,
        member_count: u32,
        connection_label: String,
        #[serde(default)]
        thread: Option<ThreadSummaryModel>,
        #[serde(default)]
        is_muted: bool,
    },
    AccountProfile {
        display_name: String,
        handle: String,
        did: String,
        #[serde(default)]
        avatar_url: Option<String>,
        #[serde(default)]
        avatar_local_path: Option<String>,
        #[serde(default)]
        description: String,
        #[serde(default)]
        pronouns: String,
        #[serde(default)]
        accent_color: Option<String>,
        #[serde(default)]
        banner_color: Option<String>,
        #[serde(default)]
        sync_bluesky: bool,
        #[serde(default = "default_online_state")]
        online_state: String,
        #[serde(default)]
        status_text: String,
        #[serde(default)]
        status_emoji: String,
        #[serde(default = "default_true")]
        can_edit: bool,
        pds_url: String,
        appview_url: String,
        auth_method_label: String,
    },
    EditProfile {
        display_name: String,
        handle: String,
        #[serde(default)]
        description: String,
        #[serde(default)]
        pronouns: String,
        #[serde(default)]
        avatar_url: Option<String>,
        #[serde(default)]
        avatar_local_path: Option<String>,
        #[serde(default)]
        accent_color: Option<String>,
        #[serde(default)]
        banner_color: Option<String>,
        #[serde(default)]
        sync_bluesky: bool,
        #[serde(default = "default_online_state")]
        online_state: String,
        #[serde(default)]
        status_text: String,
        #[serde(default)]
        status_emoji: String,
        #[serde(default)]
        is_saving: bool,
        #[serde(default)]
        error: Option<String>,
    },
    EmojiPack {
        pack_uri: String,
        owner_did: String,
        name: String,
        #[serde(default)]
        description: String,
        #[serde(default)]
        emojis: Vec<CustomEmojiModel>,
        #[serde(default)]
        focused_emoji: Option<CustomEmojiModel>,
        #[serde(default)]
        is_followed: bool,
        #[serde(default)]
        is_loading: bool,
        #[serde(default)]
        is_updating: bool,
        #[serde(default)]
        error: Option<String>,
        #[serde(default)]
        web_url: Option<String>,
    },
    MessageReactions {
        message_id: String,
        #[serde(default)]
        initial_emoji: Option<String>,
        #[serde(default)]
        reactions: Vec<ReactionGroupModel>,
        #[serde(default)]
        is_loading: bool,
    },
    UserProfile {
        did: String,
        display_name: String,
        handle: String,
        #[serde(default)]
        avatar_url: Option<String>,
        #[serde(default)]
        avatar_local_path: Option<String>,
        #[serde(default)]
        description: String,
        #[serde(default)]
        pronouns: String,
        #[serde(default)]
        accent_color: Option<String>,
        #[serde(default)]
        banner_color: Option<String>,
        #[serde(default = "default_online_state")]
        online_state: String,
        #[serde(default)]
        status_text: String,
        #[serde(default)]
        status_emoji: String,
        #[serde(default)]
        is_bot: bool,
        #[serde(default)]
        is_loading: bool,
        #[serde(default)]
        space_id: Option<String>,
        #[serde(default)]
        can_kick: bool,
        #[serde(default)]
        can_ban: bool,
        #[serde(default)]
        can_manage_roles: bool,
        #[serde(default)]
        member_roles: Vec<String>,
        #[serde(default)]
        space_roles: Vec<SpaceRoleModel>,
    },
    SpaceInfo {
        space_id: String,
        name: String,
        handle: String,
        description: String,
        member_count: u32,
        #[serde(default)]
        icon_url: Option<String>,
        #[serde(default)]
        icon_local_path: Option<String>,
        #[serde(default)]
        banner_url: Option<String>,
        #[serde(default)]
        banner_local_path: Option<String>,
        #[serde(default)]
        invite_url: Option<String>,
        #[serde(default)]
        is_creating_invite: bool,
        #[serde(default)]
        is_leaving: bool,
        #[serde(default)]
        error: Option<String>,
        #[serde(default = "default_true")]
        can_leave: bool,
        #[serde(default)]
        is_muted: bool,
        #[serde(default)]
        can_manage_space: bool,
    },
    SpaceAdmin {
        space_id: String,
        name: String,
        description: String,
        #[serde(default)]
        requires_approval_to_join: bool,
        #[serde(default = "default_true")]
        link_embeds: bool,
        permissions: SpaceAdminPermissionsModel,
        #[serde(default)]
        categories: Vec<SpaceCategoryModel>,
        #[serde(default)]
        channels: Vec<ChannelSummaryModel>,
        #[serde(default)]
        invitations: Vec<SpaceInvitationModel>,
        #[serde(default)]
        roles: Vec<SpaceRoleModel>,
        #[serde(default)]
        bans: Vec<BannedMemberModel>,
        #[serde(default)]
        mod_log: Vec<ModerationLogEntryModel>,
        #[serde(default)]
        applications: Vec<JoinApplicationModel>,
        #[serde(default)]
        is_loading: bool,
        #[serde(default)]
        is_busy: bool,
        #[serde(default)]
        error: Option<String>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelLayoutGroupModel {
    #[serde(default)]
    pub category_rkey: Option<String>,
    pub channel_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpaceCategoryModel {
    pub rkey: String,
    pub name: String,
    #[serde(default)]
    pub position: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpaceInvitationModel {
    pub code: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub created_by: String,
    #[serde(default = "default_true")]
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
pub struct SpaceRoleModel {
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
pub struct BannedMemberModel {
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
pub struct ModerationLogEntryModel {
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
pub struct JoinApplicationModel {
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
pub struct SpaceAdminPermissionsModel {
    #[serde(default)]
    pub can_manage_space: bool,
    #[serde(default)]
    pub can_create_channel: bool,
    #[serde(default)]
    pub can_update_channel: bool,
    #[serde(default)]
    pub can_delete_channel: bool,
    #[serde(default)]
    pub can_manage_categories: bool,
    #[serde(default)]
    pub can_manage_invites: bool,
    #[serde(default)]
    pub can_kick: bool,
    #[serde(default)]
    pub can_ban: bool,
    #[serde(default)]
    pub can_unban: bool,
    #[serde(default)]
    pub can_view_mod_log: bool,
    #[serde(default)]
    pub can_manage_roles: bool,
    #[serde(default)]
    pub can_manage_applications: bool,
}

fn default_online_state() -> String {
    "online".to_string()
}

fn default_true() -> bool {
    true
}

fn default_max_chars() -> u32 {
    2048
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AuthStatus {
    SignedOut,
    SigningIn { stage: String },
    SignedIn,
    Demo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMethodLabel {
    #[serde(rename = "oauth")]
    OAuth,
    AppPassword,
    Demo,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthSnapshot {
    pub status: AuthStatus,
    pub did: Option<String>,
    pub handle: Option<String>,
    pub display_name: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub avatar_local_path: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub pronouns: String,
    #[serde(default)]
    pub accent_color: Option<String>,
    #[serde(default)]
    pub banner_color: Option<String>,
    #[serde(default)]
    pub sync_bluesky: bool,
    #[serde(default = "default_online_state")]
    pub online_state: String,
    #[serde(default)]
    pub status_text: String,
    #[serde(default)]
    pub status_emoji: String,
    pub pds_url: Option<String>,
    pub appview_url: String,
    pub auth_method: AuthMethodLabel,
    pub error: Option<String>,
}

impl Default for AuthSnapshot {
    fn default() -> Self {
        Self {
            status: AuthStatus::Demo,
            did: Some("did:plc:colibri-demo-local".to_string()),
            handle: Some("you.colibri.social".to_string()),
            display_name: Some("You (Prototype)".to_string()),
            avatar_url: None,
            avatar_local_path: None,
            description: String::new(),
            pronouns: String::new(),
            accent_color: None,
            banner_color: None,
            sync_bluesky: false,
            online_state: "online".to_string(),
            status_text: String::new(),
            status_emoji: String::new(),
            pds_url: None,
            appview_url: "https://api.colibri.social".to_string(),
            auth_method: AuthMethodLabel::Demo,
            error: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelKindModel {
    Text,
    Voice,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpaceSummaryModel {
    pub id: String,
    pub name: String,
    pub initials: String,
    pub accent_color: u32,
    pub member_count: u32,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub icon_local_path: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub banner_url: Option<String>,
    #[serde(default)]
    pub banner_local_path: Option<String>,
    #[serde(default)]
    pub has_unread: bool,
    #[serde(default)]
    pub unread_mentions: u32,
    #[serde(default)]
    pub is_muted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelSummaryModel {
    pub id: String,
    pub space_id: String,
    pub name: String,
    pub topic: String,
    pub kind: ChannelKindModel,
    pub can_post: bool,
    #[serde(default)]
    pub category_id: Option<String>,
    #[serde(default)]
    pub category_name: Option<String>,
    #[serde(default)]
    pub category_order: i32,
    #[serde(default)]
    pub position: i32,
    #[serde(default)]
    pub has_unread: bool,
    #[serde(default)]
    pub unread_mentions: u32,
    #[serde(default)]
    pub is_muted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadSummaryModel {
    pub id: String,
    pub channel_id: String,
    pub space_id: String,
    pub name: String,
    #[serde(default)]
    pub anchor_message_id: Option<String>,
    #[serde(default)]
    pub message_count: u32,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberSummaryModel {
    pub did: String,
    pub handle: String,
    pub display_name: String,
    pub initials: String,
    pub avatar_color: u32,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub avatar_local_path: Option<String>,
    #[serde(default = "default_online_state")]
    pub online_state: String,
    #[serde(default)]
    pub is_bot: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextMenuItem {
    pub id: String,
    pub title: String,
    pub destructive: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScreenPoint {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HapticKind {
    Selection,
    LightImpact,
    MediumImpact,
    Success,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusBarStyle {
    LightContent,
    DarkContent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionStatus {
    Connected,
    Syncing,
    Offline,
}

/// Canonical insets computed in Rust from host-reported safe areas, chrome heights, and IME.
///
/// GPUI consumes these values directly and never reads platform safe areas on its own.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CanvasInsets {
    /// Effective top content inset (`safe_top + top_chrome_height`) in logical dp/pt.
    pub top: f32,
    /// Effective bottom content inset (`max(safe_bottom, keyboard_height) + composer_height`).
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
    pub safe_top: f32,
    pub safe_bottom: f32,
    pub top_chrome_height: f32,
    pub composer_height: f32,
    pub keyboard_height: f32,
    pub keyboard_animation_ms: u32,
}

impl Default for CanvasInsets {
    fn default() -> Self {
        let top_chrome_height = 68.0;
        let composer_height = 76.0;
        Self {
            top: top_chrome_height,
            bottom: composer_height,
            left: 0.0,
            right: 0.0,
            safe_top: 0.0,
            safe_bottom: 0.0,
            top_chrome_height,
            composer_height,
            keyboard_height: 0.0,
            keyboard_animation_ms: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplyBannerModel {
    pub message_id: String,
    pub author_name: String,
    pub preview: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditingBannerModel {
    pub message_id: String,
    pub original_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposerAttachmentModel {
    pub local_path: String,
    pub file_name: String,
    pub mime_type: String,
    #[serde(default)]
    pub is_image: bool,
    #[serde(default)]
    pub byte_size: u64,
    #[serde(default)]
    pub alt: String,
    #[serde(default)]
    pub spoiler: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposerSnapshot {
    pub placeholder: String,
    pub enabled: bool,
    pub reply_to: Option<ReplyBannerModel>,
    #[serde(default)]
    pub editing: Option<EditingBannerModel>,
    #[serde(default)]
    pub draft_text: String,
    #[serde(default)]
    pub draft_revision: u64,
    #[serde(default)]
    pub pending_attachments: Vec<ComposerAttachmentModel>,
    #[serde(default = "default_max_chars")]
    pub max_chars: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveSheetSnapshot {
    pub id: String,
    pub detent: SheetDetent,
    pub payload: SheetPayload,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorModel {
    #[serde(default)]
    pub did: String,
    pub display_name: String,
    pub handle: String,
    pub initials: String,
    pub avatar_color: u32,
    pub role_badge: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub avatar_local_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomEmojiModel {
    pub uri: String,
    #[serde(default)]
    pub cid: Option<String>,
    pub name: String,
    pub shortcode: String,
    #[serde(default)]
    pub image_url: Option<String>,
    #[serde(default)]
    pub image_local_path: Option<String>,
    #[serde(default)]
    pub alt: Option<String>,
    #[serde(default)]
    pub pack_name: Option<String>,
    #[serde(default)]
    pub animated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmojiPackKindModel {
    Space,
    Followed,
    Library,
    Discovered,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmojiPackModel {
    pub id: String,
    #[serde(default)]
    pub owner_did: String,
    #[serde(default)]
    pub pack_rkey: Option<String>,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub kind: EmojiPackKindModel,
    #[serde(default)]
    pub is_followed: bool,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub icon_local_path: Option<String>,
    #[serde(default)]
    pub emojis: Vec<CustomEmojiModel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReactorModel {
    pub did: String,
    pub display_name: String,
    pub handle: String,
    pub initials: String,
    pub avatar_color: u32,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub avatar_local_path: Option<String>,
    #[serde(default)]
    pub bridged_service: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReactionGroupModel {
    pub emoji: String,
    pub count: u32,
    pub reacted_by_me: bool,
    #[serde(default)]
    pub custom_emoji_uri: Option<String>,
    #[serde(default)]
    pub custom_emoji_url: Option<String>,
    #[serde(default)]
    pub custom_emoji_local_path: Option<String>,
    #[serde(default)]
    pub reactors: Vec<ReactorModel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReactionModel {
    pub emoji: String,
    pub count: u32,
    pub reacted_by_me: bool,
    #[serde(default)]
    pub custom_emoji_uri: Option<String>,
    #[serde(default)]
    pub custom_emoji_url: Option<String>,
    #[serde(default)]
    pub custom_emoji_local_path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentKindModel {
    Image,
    Video,
    Audio,
    Link,
    Code,
    File,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentCardModel {
    pub title: String,
    pub subtitle: String,
    pub kind: AttachmentKindModel,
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
pub enum MentionKindModel {
    User,
    Channel,
    Role,
}

/// Non-overlapping, sorted, UTF-8 char-boundary-aligned rich-text span for renderer consumption.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RichTextSpanModel {
    pub byte_start: usize,
    pub byte_end: usize,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub underline: bool,
    #[serde(default)]
    pub strikethrough: bool,
    #[serde(default)]
    pub code: bool,
    #[serde(default)]
    pub code_block: bool,
    #[serde(default)]
    pub code_lang: Option<String>,
    #[serde(default)]
    pub spoiler: bool,
    #[serde(default)]
    pub heading: bool,
    #[serde(default)]
    pub heading_level: Option<u8>,
    #[serde(default)]
    pub list_ordered: Option<bool>,
    #[serde(default)]
    pub time_label: Option<String>,
    #[serde(default)]
    pub subtext: bool,
    #[serde(default)]
    pub link_url: Option<String>,
    #[serde(default)]
    pub mention_kind: Option<MentionKindModel>,
    #[serde(default)]
    pub mention_did: Option<String>,
    #[serde(default)]
    pub custom_emoji_uri: Option<String>,
    #[serde(default)]
    pub custom_emoji_url: Option<String>,
    #[serde(default)]
    pub custom_emoji_local_path: Option<String>,
    #[serde(default)]
    pub custom_emoji_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplyQuoteModel {
    pub message_id: String,
    pub author_name: String,
    pub preview: String,
    #[serde(default)]
    pub author_avatar_url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryStateModel {
    #[default]
    Sent,
    Sending,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadPreviewModel {
    #[serde(default)]
    pub author: Option<String>,
    pub preview: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedItemModel {
    pub id: String,
    pub author: AuthorModel,
    pub timestamp: String,
    pub body: String,
    #[serde(default)]
    pub rich_spans: Vec<RichTextSpanModel>,
    pub reply_to: Option<ReplyQuoteModel>,
    pub reactions: Vec<ReactionModel>,
    pub attachment: Option<AttachmentCardModel>,
    #[serde(default)]
    pub attachments: Vec<AttachmentCardModel>,
    pub thread_reply_count: u32,
    #[serde(default)]
    pub thread_id: Option<String>,
    #[serde(default)]
    pub thread_name: Option<String>,
    #[serde(default)]
    pub thread_preview: Option<ThreadPreviewModel>,
    pub bridged_label: Option<String>,
    pub is_mine: bool,
    #[serde(default)]
    pub edited: bool,
    #[serde(default)]
    pub grouped_with_prev: bool,
    #[serde(default)]
    pub separator_label: Option<String>,
    #[serde(default)]
    pub is_first_unread: bool,
    #[serde(default)]
    pub delivery_state: DeliveryStateModel,
    #[serde(default)]
    pub delivery_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationItemModel {
    pub id: String,
    pub kind: String,
    pub author_did: String,
    pub author_name: String,
    pub author_handle: String,
    #[serde(default)]
    pub author_avatar_url: Option<String>,
    #[serde(default)]
    pub author_avatar_local_path: Option<String>,
    pub space_id: String,
    pub space_name: String,
    pub channel_id: String,
    pub channel_name: String,
    #[serde(default)]
    pub thread_id: Option<String>,
    #[serde(default)]
    pub thread_name: Option<String>,
    #[serde(default)]
    pub message_id: Option<String>,
    #[serde(default)]
    pub preview: String,
    #[serde(default)]
    pub rich_spans: Vec<RichTextSpanModel>,
    #[serde(default)]
    pub mention_role: Option<String>,
    pub timestamp: String,
    pub indexed_at: String,
    pub is_unread: bool,
}

/// Immutable snapshot published by `cola-state` so native chrome and GPUI stay in sync.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ViewSnapshot {
    pub version: u64,
    pub scroll_to_bottom_seq: u64,
    #[serde(default)]
    pub scroll_to_message_seq: u64,
    #[serde(default)]
    pub scroll_to_message_id: Option<String>,
    pub auth: AuthSnapshot,
    pub spaces: Vec<SpaceSummaryModel>,
    pub channels: Vec<ChannelSummaryModel>,
    #[serde(default)]
    pub threads: Vec<ThreadSummaryModel>,
    #[serde(default)]
    pub active_thread: Option<ThreadSummaryModel>,
    #[serde(default)]
    pub active_parent_channel_id: Option<String>,
    #[serde(default)]
    pub active_parent_channel_name: Option<String>,
    #[serde(default)]
    pub members: Vec<MemberSummaryModel>,
    #[serde(default)]
    pub custom_emojis: Vec<CustomEmojiModel>,
    #[serde(default)]
    pub emoji_packs: Vec<EmojiPackModel>,
    pub active_space_id: String,
    pub active_channel_id: String,
    pub space_name: String,
    pub channel_name: String,
    pub channel_topic: String,
    pub unread_count: u32,
    pub is_dark: bool,
    #[serde(default)]
    pub palette: Option<DynamicPaletteModel>,
    pub is_loading_messages: bool,
    #[serde(default)]
    pub has_older_messages: bool,
    #[serde(default)]
    pub has_more_members: bool,
    #[serde(default)]
    pub is_loading_more_members: bool,
    #[serde(default)]
    pub has_more_threads: bool,
    #[serde(default)]
    pub is_loading_more_threads: bool,
    #[serde(default)]
    pub typing_users: Vec<String>,
    #[serde(default)]
    pub frequent_reactions: Vec<String>,
    #[serde(default = "default_true")]
    pub animate_gifs: bool,
    #[serde(default)]
    pub notifications: Vec<NotificationItemModel>,
    #[serde(default)]
    pub unread_notifications: u32,
    #[serde(default)]
    pub has_more_notifications: bool,
    #[serde(default)]
    pub is_loading_notifications: bool,
    pub feed_banner: Option<String>,
    pub connection_status: ConnectionStatus,
    pub composer: ComposerSnapshot,
    pub active_sheet: Option<ActiveSheetSnapshot>,
    pub canvas_insets: CanvasInsets,
    pub items: Vec<FeedItemModel>,
}

/// Envelope returned over FFI combining optional new snapshot and pending host actions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BridgeUpdate {
    pub snapshot: Option<ViewSnapshot>,
    pub actions: Vec<UiAction>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_event_variants_round_trip_with_snake_case_tags() {
        let events = vec![
            HostEvent::SheetDismissed {
                id: "sheet-1".into(),
            },
            HostEvent::SafeAreaChanged {
                top: 48.0,
                bottom: 24.0,
                left: 0.0,
                right: 0.0,
            },
            HostEvent::KeyboardInsetChanged {
                height: 310.0,
                animation_duration_ms: 250,
            },
            HostEvent::ComposerSubmitted {
                text: "ship it".into(),
            },
            HostEvent::ComposerDraftChanged {
                text: "drafting...".into(),
            },
            HostEvent::EditCleared,
            HostEvent::AttachmentAdded {
                local_path: "/tmp/pic.png".into(),
                file_name: "pic.png".into(),
                mime_type: "image/png".into(),
            },
            HostEvent::AttachmentRemoved { index: 0 },
            HostEvent::OpenEditProfileSheet,
            HostEvent::SaveProfile {
                display_name: "Alice".into(),
                description: "Builder".into(),
                pronouns: "she/her".into(),
                sync_bluesky: true,
                accent_color: Some("#5865f2".into()),
                banner_color: Some("#1e1f22".into()),
                avatar_local_path: None,
                clear_avatar: false,
                online_state: "away".into(),
                status_text: "BRB".into(),
                status_emoji: "☕".into(),
            },
            HostEvent::SetOnlineStatus {
                online_state: "dnd".into(),
                status_text: "Focusing".into(),
                status_emoji: "🎧".into(),
            },
            HostEvent::ComposerHeightChanged { height: 72.0 },
            HostEvent::TopChromeHeightChanged { height: 64.0 },
            HostEvent::ThemeChanged {
                is_dark: true,
                palette: None,
            },
            HostEvent::SheetActionTriggered {
                sheet_id: "sheet-1".into(),
                action: SheetAction::ReplyToMessage {
                    message_id: "tid-seed-0001".into(),
                },
            },
            HostEvent::SheetActionTriggered {
                sheet_id: "sheet-1".into(),
                action: SheetAction::EditMessage {
                    message_id: "tid-seed-0001".into(),
                },
            },
            HostEvent::SheetActionTriggered {
                sheet_id: "sheet-1".into(),
                action: SheetAction::DeleteMessage {
                    message_id: "tid-seed-0001".into(),
                },
            },
            HostEvent::SheetActionTriggered {
                sheet_id: "sheet-1".into(),
                action: SheetAction::CopyMessageText {
                    message_id: "tid-seed-0001".into(),
                },
            },
            HostEvent::SheetActionTriggered {
                sheet_id: "sheet-1".into(),
                action: SheetAction::ToggleFollowEmojiPack {
                    pack_uri: "at://did:plc:h/blue.moji.packs.pack/123".into(),
                },
            },
            HostEvent::SheetActionTriggered {
                sheet_id: "sheet-1".into(),
                action: SheetAction::InsertEmojiIntoComposer {
                    shortcode: ":neocat_wave:".into(),
                },
            },
            HostEvent::SheetActionTriggered {
                sheet_id: "sheet-1".into(),
                action: SheetAction::OpenExternalUrl {
                    url: "https://colibri.social/emoji/did:plc:h/123".into(),
                },
            },
            HostEvent::SheetActionTriggered {
                sheet_id: "sheet-1".into(),
                action: SheetAction::OpenEditProfile,
            },
            HostEvent::SheetActionTriggered {
                sheet_id: "sheet-1".into(),
                action: SheetAction::SignOut,
            },
            HostEvent::StartOAuthLogin {
                handle: "alice.bsky.social".into(),
                appview_url: "https://api.colibri.social".into(),
            },
            HostEvent::AuthCallbackReceived {
                url: "social.colibri:/oauth/callback?code=abc&state=xyz".into(),
            },
            HostEvent::AuthCancelled,
            HostEvent::ApplyChannelLayout {
                space_id: "space-1".into(),
                category_order: vec!["cat-b".into(), "cat-a".into()],
                groups: vec![
                    ChannelLayoutGroupModel {
                        category_rkey: None,
                        channel_ids: vec!["ch-1".into()],
                    },
                    ChannelLayoutGroupModel {
                        category_rkey: Some("cat-b".into()),
                        channel_ids: vec![],
                    },
                ],
            },
            HostEvent::LoginWithAppPassword {
                identifier: "alice.bsky.social".into(),
                app_password: "xxxx-xxxx-xxxx-xxxx".into(),
                pds_url: None,
                appview_url: "https://api.colibri.social".into(),
            },
            HostEvent::EnterDemoMode,
            HostEvent::SignOut,
            HostEvent::SpaceSelected {
                space_id: "space-atmosphere".into(),
            },
            HostEvent::ChannelSelected {
                space_id: "space-atmosphere".into(),
                channel_id: "chan-atproto-oauth".into(),
            },
            HostEvent::RefreshChannel,
            HostEvent::OpenAccountSheet,
            HostEvent::OpenUserProfile {
                did: "did:plc:alice".into(),
            },
            HostEvent::OpenChannelInfoSheet,
            HostEvent::OpenEmojiPackSheet {
                owner_did: "did:plc:h".into(),
                pack_rkey: "3n5".into(),
            },
            HostEvent::ThreadSelected {
                space_id: "space-atmosphere".into(),
                thread_id: "thread-1".into(),
            },
            HostEvent::CloseThread,
            HostEvent::CreateThread {
                channel_id: "chan-general".into(),
                name: "Side topic".into(),
                anchor_message_id: Some("tid-1".into()),
            },
            HostEvent::ToggleFollowThread {
                thread_id: "thread-1".into(),
            },
            HostEvent::LoadMoreMembers,
            HostEvent::LoadMoreThreads {
                channel_id: Some("chan-1".into()),
            },
            HostEvent::SheetActionTriggered {
                sheet_id: "sheet-1".into(),
                action: SheetAction::OpenThread {
                    thread_id: "thread-1".into(),
                },
            },
            HostEvent::SheetActionTriggered {
                sheet_id: "sheet-1".into(),
                action: SheetAction::CreateThreadFromMessage {
                    message_id: "tid-1".into(),
                    name: "Side topic".into(),
                },
            },
            HostEvent::SheetActionTriggered {
                sheet_id: "sheet-1".into(),
                action: SheetAction::ToggleFollowThread {
                    thread_id: "thread-1".into(),
                },
            },
            HostEvent::SheetActionTriggered {
                sheet_id: "sheet-1".into(),
                action: SheetAction::SetThreadClosed {
                    thread_id: "thread-1".into(),
                    closed: true,
                },
            },
            HostEvent::SheetActionTriggered {
                sheet_id: "sheet-1".into(),
                action: SheetAction::SetThreadLocked {
                    thread_id: "thread-1".into(),
                    locked: false,
                },
            },
            HostEvent::SheetActionTriggered {
                sheet_id: "sheet-1".into(),
                action: SheetAction::DeleteThread {
                    thread_id: "thread-1".into(),
                },
            },
            HostEvent::SheetActionTriggered {
                sheet_id: "sheet-1".into(),
                action: SheetAction::InspectReactions {
                    message_id: "tid-1".into(),
                    initial_emoji: Some("🔥".into()),
                },
            },
            HostEvent::SheetActionTriggered {
                sheet_id: "sheet-1".into(),
                action: SheetAction::CopyText {
                    text: "did:plc:alice".into(),
                },
            },
            HostEvent::ReplyCleared,
        ];

        for ev in events {
            let json = serde_json::to_string(&ev).unwrap();
            let decoded: HostEvent = serde_json::from_str(&json).unwrap();
            assert_eq!(decoded, ev);
        }

        let tagged = serde_json::to_value(HostEvent::StartOAuthLogin {
            handle: "alice.bsky.social".into(),
            appview_url: "https://api.colibri.social".into(),
        })
        .unwrap();
        assert_eq!(tagged["type"], "start_oauth_login");
    }

    #[test]
    fn ui_action_and_bridge_update_round_trip() {
        let sample_emoji = CustomEmojiModel {
            uri: "at://did:plc:alice/blue.moji.collection.item/neocat".into(),
            cid: Some("bafy1".into()),
            name: "neocat".into(),
            shortcode: ":neocat:".into(),
            image_url: Some("https://api.colibri.social/xrpc/social.colibri.beta.blob.get?did=did:plc:alice&cid=bafk".into()),
            image_local_path: None,
            alt: Some("Neocat".into()),
            pack_name: Some("Neocats".into()),
            animated: false,
        };
        let update = BridgeUpdate {
            snapshot: Some(ViewSnapshot {
                version: 3,
                scroll_to_bottom_seq: 1,
                scroll_to_message_seq: 0,
                scroll_to_message_id: None,
                auth: AuthSnapshot {
                    status: AuthStatus::SigningIn {
                        stage: "Contacting PDS…".into(),
                    },
                    did: None,
                    handle: None,
                    display_name: None,
                    avatar_url: None,
                    avatar_local_path: None,
                    description: String::new(),
                    pronouns: String::new(),
                    accent_color: None,
                    banner_color: None,
                    sync_bluesky: false,
                    online_state: "online".into(),
                    status_text: String::new(),
                    status_emoji: String::new(),
                    pds_url: None,
                    appview_url: "https://api.colibri.social".into(),
                    auth_method: AuthMethodLabel::OAuth,
                    error: None,
                },
                spaces: vec![SpaceSummaryModel {
                    id: "space-1".into(),
                    name: "ATmosphere".into(),
                    initials: "AT".into(),
                    accent_color: 0x5865F2,
                    member_count: 148,
                    icon_url: None,
                    icon_local_path: None,
                    description: String::new(),
                    banner_url: None,
                    banner_local_path: None,
                    has_unread: true,
                    unread_mentions: 2,
                    is_muted: false,
                }],
                channels: vec![ChannelSummaryModel {
                    id: "chan-1".into(),
                    space_id: "space-1".into(),
                    name: "general".into(),
                    topic: "Hello".into(),
                    kind: ChannelKindModel::Text,
                    can_post: true,
                    category_id: Some("cat-1".into()),
                    category_name: Some("General".into()),
                    category_order: 0,
                    position: 0,
                    has_unread: true,
                    unread_mentions: 2,
                    is_muted: false,
                }],
                members: vec![MemberSummaryModel {
                    did: "did:plc:alice".into(),
                    handle: "alice.bsky.social".into(),
                    display_name: "Alice".into(),
                    initials: "A".into(),
                    avatar_color: 0x5865F2,
                    avatar_url: None,
                    avatar_local_path: None,
                    online_state: "online".into(),
                    is_bot: false,
                }],
                custom_emojis: vec![sample_emoji.clone()],
                emoji_packs: vec![EmojiPackModel {
                    id: "at://did:plc:alice/blue.moji.packs.pack/1".into(),
                    owner_did: "did:plc:alice".into(),
                    pack_rkey: Some("1".into()),
                    name: "Neocats".into(),
                    description: "Cute cats".into(),
                    kind: EmojiPackKindModel::Followed,
                    is_followed: true,
                    icon_url: sample_emoji.image_url.clone(),
                    icon_local_path: None,
                    emojis: vec![sample_emoji.clone()],
                }],
                threads: vec![ThreadSummaryModel {
                    id: "thread-1".into(),
                    channel_id: "chan-1".into(),
                    space_id: "space-1".into(),
                    name: "Topic".into(),
                    anchor_message_id: Some("m1".into()),
                    message_count: 2,
                    is_closed: false,
                    is_locked: false,
                    can_post: true,
                    can_close: true,
                    can_lock: false,
                    can_delete: true,
                    following: true,
                    has_unread: false,
                }],
                active_thread: None,
                active_parent_channel_id: None,
                active_parent_channel_name: None,
                active_space_id: "space-1".into(),
                active_channel_id: "chan-1".into(),
                space_name: "ATmosphere".into(),
                channel_name: "general".into(),
                channel_topic: "Hello".into(),
                unread_count: 0,
                is_dark: true,
                palette: None,
                is_loading_messages: false,
                has_older_messages: false,
                has_more_members: true,
                is_loading_more_members: false,
                has_more_threads: true,
                is_loading_more_threads: true,
                typing_users: vec!["Alice".into()],
                frequent_reactions: vec!["👍".into()],
                animate_gifs: true,
                notifications: Vec::new(),
                unread_notifications: 0,
                has_more_notifications: false,
                is_loading_notifications: false,
                feed_banner: None,
                connection_status: ConnectionStatus::Connected,
                composer: ComposerSnapshot {
                    placeholder: "Message #general".into(),
                    enabled: true,
                    reply_to: None,
                    editing: Some(EditingBannerModel {
                        message_id: "m1".into(),
                        original_text: "orig".into(),
                    }),
                    draft_text: "orig".into(),
                    draft_revision: 2,
                    pending_attachments: vec![ComposerAttachmentModel {
                        local_path: "/tmp/a.png".into(),
                        file_name: "a.png".into(),
                        mime_type: "image/png".into(),
                        is_image: true,
                        byte_size: 42,
                        alt: "sample alt".into(),
                        spoiler: true,
                    }],
                    max_chars: 2048,
                },
                active_sheet: Some(ActiveSheetSnapshot {
                    id: "sheet-pack-1".into(),
                    detent: SheetDetent::Large,
                    payload: SheetPayload::EmojiPack {
                        pack_uri: "at://did:plc:alice/blue.moji.packs.pack/1".into(),
                        owner_did: "did:plc:alice".into(),
                        name: "Neocats".into(),
                        description: "Cute cats".into(),
                        emojis: vec![],
                        focused_emoji: Some(sample_emoji),
                        is_followed: false,
                        is_loading: false,
                        is_updating: false,
                        error: None,
                        web_url: Some("https://colibri.social/emoji/did:plc:alice/1".into()),
                    },
                }),
                canvas_insets: CanvasInsets::default(),
                items: vec![FeedItemModel {
                    id: "m1".into(),
                    author: AuthorModel {
                        did: "did:plc:alice".into(),
                        display_name: "Alice".into(),
                        handle: "alice.bsky.social".into(),
                        initials: "A".into(),
                        avatar_color: 0x5865F2,
                        role_badge: None,
                        avatar_url: None,
                        avatar_local_path: None,
                    },
                    timestamp: "10:00".into(),
                    body: "Docs :neocat:".into(),
                    rich_spans: vec![
                        RichTextSpanModel {
                            byte_start: 0,
                            byte_end: 4,
                            bold: true,
                            italic: false,
                            underline: true,
                            strikethrough: false,
                            code: false,
                            code_block: false,
                            code_lang: None,
                            spoiler: false,
                            heading: false,
                            heading_level: None,
                            list_ordered: None,
                            time_label: None,
                            subtext: false,
                            link_url: Some("https://colibri.social/docs".into()),
                            mention_kind: None,
                            mention_did: None,
                            custom_emoji_uri: None,
                            custom_emoji_url: None,
                            custom_emoji_local_path: None,
                            custom_emoji_name: None,
                        },
                        RichTextSpanModel {
                            byte_start: 5,
                            byte_end: 13,
                            bold: false,
                            italic: false,
                            underline: false,
                            strikethrough: false,
                            code: false,
                            code_block: false,
                            code_lang: None,
                            spoiler: false,
                            heading: false,
                            heading_level: None,
                            list_ordered: None,
                            time_label: None,
                            subtext: false,
                            link_url: None,
                            mention_kind: None,
                            mention_did: None,
                            custom_emoji_uri: Some("at://did:plc:alice/blue.moji.collection.item/neocat".into()),
                            custom_emoji_url: Some("https://api.colibri.social/blob".into()),
                            custom_emoji_local_path: None,
                            custom_emoji_name: Some("neocat".into()),
                        },
                    ],
                    reply_to: None,
                    reactions: vec![ReactionModel {
                        emoji: ":neocat:".into(),
                        count: 2,
                        reacted_by_me: true,
                        custom_emoji_uri: Some("at://did:plc:alice/blue.moji.collection.item/neocat".into()),
                        custom_emoji_url: Some("https://api.colibri.social/blob".into()),
                        custom_emoji_local_path: None,
                    }],
                    attachment: None,
                    attachments: Vec::new(),
                    thread_reply_count: 0,
                    thread_id: Some("thread-1".into()),
                    thread_name: Some("Topic".into()),
                    thread_preview: Some(ThreadPreviewModel {
                        author: Some("Alice".into()),
                        preview: "Latest reply".into(),
                    }),
                    bridged_label: None,
                    is_mine: false,
                    edited: true,
                    grouped_with_prev: true,
                    separator_label: None,
                    is_first_unread: true,
                    delivery_state: DeliveryStateModel::Sent,
                    delivery_error: None,
                }],
            }),
            actions: vec![
                UiAction::OpenAuthUrl {
                    url: "https://bsky.social/oauth/authorize?request_uri=abc".into(),
                    callback_scheme: "social.colibri".into(),
                },
                UiAction::OpenExternalUrl {
                    url: "https://colibri.social/docs".into(),
                },
                UiAction::CopyToClipboard {
                    text: "copied".into(),
                },
                UiAction::TriggerHaptic {
                    kind: HapticKind::LightImpact,
                },
            ],
        };

        let json = serde_json::to_string(&update).unwrap();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["actions"][0]["type"], "open_auth_url");
        assert_eq!(value["actions"][1]["type"], "open_external_url");
        assert_eq!(value["actions"][2]["type"], "copy_to_clipboard");
        assert_eq!(
            value["snapshot"]["auth"]["status"]["type"],
            "signing_in"
        );
        assert_eq!(
            value["snapshot"]["active_sheet"]["payload"]["type"],
            "emoji_pack"
        );

        let decoded: BridgeUpdate = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, update);
    }
}
