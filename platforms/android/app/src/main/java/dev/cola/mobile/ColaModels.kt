package dev.cola.mobile

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/**
 * Pure Kotlin mirror of `cola-ui-models`.
 *
 * Uses `classDiscriminator = "type"` and snake_case `@SerialName` tags to match
 * Rust's `#[serde(tag = "type", rename_all = "snake_case")]` contract exactly.
 */
@Serializable
sealed class HostEvent {
    @Serializable
    @SerialName("sheet_dismissed")
    data class SheetDismissed(val id: String) : HostEvent()

    @Serializable
    @SerialName("safe_area_changed")
    data class SafeAreaChanged(
        val top: Float,
        val bottom: Float,
        val left: Float,
        val right: Float,
    ) : HostEvent()

    @Serializable
    @SerialName("keyboard_inset_changed")
    data class KeyboardInsetChanged(
        val height: Float,
        @SerialName("animation_duration_ms") val animationDurationMs: Int,
    ) : HostEvent()

    @Serializable
    @SerialName("composer_submitted")
    data class ComposerSubmitted(val text: String) : HostEvent()

    @Serializable
    @SerialName("composer_height_changed")
    data class ComposerHeightChanged(val height: Float) : HostEvent()

    @Serializable
    @SerialName("top_chrome_height_changed")
    data class TopChromeHeightChanged(val height: Float) : HostEvent()

    @Serializable
    @SerialName("theme_changed")
    data class ThemeChanged(
        @SerialName("is_dark") val isDark: Boolean,
        val palette: DynamicPaletteModel? = null,
    ) : HostEvent()

    @Serializable
    @SerialName("sheet_action_triggered")
    data class SheetActionTriggered(
        @SerialName("sheet_id") val sheetId: String,
        val action: SheetAction,
    ) : HostEvent()

    @Serializable
    @SerialName("context_menu_item_selected")
    data class ContextMenuItemSelected(
        @SerialName("menu_id") val menuId: String,
        @SerialName("item_id") val itemId: String,
    ) : HostEvent()

    @Serializable
    @SerialName("context_menu_dismissed")
    data class ContextMenuDismissed(@SerialName("menu_id") val menuId: String) : HostEvent()

    @Serializable
    @SerialName("reply_cleared")
    data object ReplyCleared : HostEvent()

    @Serializable
    @SerialName("composer_draft_changed")
    data class ComposerDraftChanged(val text: String) : HostEvent()

    @Serializable
    @SerialName("edit_cleared")
    data object EditCleared : HostEvent()

    @Serializable
    @SerialName("attachment_added")
    data class AttachmentAdded(
        @SerialName("local_path") val localPath: String,
        @SerialName("file_name") val fileName: String,
        @SerialName("mime_type") val mimeType: String,
    ) : HostEvent()

    @Serializable
    @SerialName("attachment_removed")
    data class AttachmentRemoved(val index: Int) : HostEvent()

    @Serializable
    @SerialName("attachment_updated")
    data class AttachmentUpdated(
        val index: Int,
        val alt: String,
        val spoiler: Boolean,
    ) : HostEvent()

    @Serializable
    @SerialName("open_edit_profile_sheet")
    data object OpenEditProfileSheet : HostEvent()

    @Serializable
    @SerialName("save_profile")
    data class SaveProfile(
        @SerialName("display_name") val displayName: String,
        val description: String,
        val pronouns: String,
        @SerialName("sync_bluesky") val syncBluesky: Boolean,
        @SerialName("accent_color") val accentColor: String? = null,
        @SerialName("banner_color") val bannerColor: String? = null,
        @SerialName("avatar_local_path") val avatarLocalPath: String? = null,
        @SerialName("clear_avatar") val clearAvatar: Boolean = false,
        @SerialName("online_state") val onlineState: String = "online",
        @SerialName("status_text") val statusText: String = "",
        @SerialName("status_emoji") val statusEmoji: String = "",
    ) : HostEvent()

    @Serializable
    @SerialName("set_online_status")
    data class SetOnlineStatus(
        @SerialName("online_state") val onlineState: String,
        @SerialName("status_text") val statusText: String = "",
        @SerialName("status_emoji") val statusEmoji: String = "",
    ) : HostEvent()

    @Serializable
    @SerialName("start_oauth_login")
    data class StartOAuthLogin(
        val handle: String,
        @SerialName("appview_url") val appviewUrl: String,
    ) : HostEvent()

    @Serializable
    @SerialName("auth_callback_received")
    data class AuthCallbackReceived(val url: String) : HostEvent()

    @Serializable
    @SerialName("auth_cancelled")
    data object AuthCancelled : HostEvent()

    @Serializable
    @SerialName("login_with_app_password")
    data class LoginWithAppPassword(
        val identifier: String,
        @SerialName("app_password") val appPassword: String,
        @SerialName("pds_url") val pdsUrl: String? = null,
        @SerialName("appview_url") val appviewUrl: String,
    ) : HostEvent()

    @Serializable
    @SerialName("enter_demo_mode")
    data object EnterDemoMode : HostEvent()

    @Serializable
    @SerialName("sign_out")
    data object SignOut : HostEvent()

    @Serializable
    @SerialName("space_selected")
    data class SpaceSelected(@SerialName("space_id") val spaceId: String) : HostEvent()

    @Serializable
    @SerialName("reorder_spaces")
    data class ReorderSpaces(@SerialName("space_ids") val spaceIds: List<String>) : HostEvent()

    @Serializable
    @SerialName("set_animate_gifs")
    data class SetAnimateGifs(val enabled: Boolean) : HostEvent()

    @Serializable
    @SerialName("refresh_notifications")
    data object RefreshNotifications : HostEvent()

    @Serializable
    @SerialName("load_more_notifications")
    data object LoadMoreNotifications : HostEvent()

    @Serializable
    @SerialName("mark_notifications_seen")
    data object MarkNotificationsSeen : HostEvent()

    @Serializable
    @SerialName("clear_notifications")
    data object ClearNotifications : HostEvent()

    @Serializable
    @SerialName("open_notification")
    data class OpenNotification(@SerialName("notification_id") val notificationId: String) : HostEvent()

    @Serializable
    @SerialName("open_space_admin_sheet")
    data class OpenSpaceAdminSheet(@SerialName("space_id") val spaceId: String) : HostEvent()

    @Serializable
    @SerialName("update_space_settings")
    data class UpdateSpaceSettings(
        @SerialName("space_id") val spaceId: String,
        val name: String,
        val description: String,
        @SerialName("requires_approval_to_join") val requiresApprovalToJoin: Boolean,
        @SerialName("link_embeds") val linkEmbeds: Boolean,
    ) : HostEvent()

    @Serializable
    @SerialName("create_channel")
    data class CreateChannel(
        @SerialName("space_id") val spaceId: String,
        val name: String,
        val kind: String,
        @SerialName("category_rkey") val categoryRkey: String? = null,
        val description: String? = null,
    ) : HostEvent()

    @Serializable
    @SerialName("update_channel")
    data class UpdateChannel(
        @SerialName("space_id") val spaceId: String,
        @SerialName("channel_id") val channelId: String,
        val name: String,
        val description: String? = null,
        @SerialName("category_rkey") val categoryRkey: String? = null,
        @SerialName("remove_category") val removeCategory: Boolean = false,
    ) : HostEvent()

    @Serializable
    @SerialName("delete_channel")
    data class DeleteChannel(
        @SerialName("space_id") val spaceId: String,
        @SerialName("channel_id") val channelId: String,
    ) : HostEvent()

    @Serializable
    @SerialName("create_category")
    data class CreateCategory(
        @SerialName("space_id") val spaceId: String,
        val name: String,
    ) : HostEvent()

    @Serializable
    @SerialName("update_category")
    data class UpdateCategory(
        @SerialName("space_id") val spaceId: String,
        @SerialName("category_rkey") val categoryRkey: String,
        val name: String,
    ) : HostEvent()

    @Serializable
    @SerialName("apply_channel_layout")
    data class ApplyChannelLayout(
        @SerialName("space_id") val spaceId: String,
        @SerialName("category_order") val categoryOrder: List<String>,
        val groups: List<ChannelLayoutGroupModel>,
    ) : HostEvent()

    @Serializable
    @SerialName("delete_category")
    data class DeleteCategory(
        @SerialName("space_id") val spaceId: String,
        @SerialName("category_rkey") val categoryRkey: String,
    ) : HostEvent()

    @Serializable
    @SerialName("delete_invitation")
    data class DeleteInvitation(
        @SerialName("space_id") val spaceId: String,
        val code: String,
    ) : HostEvent()

    @Serializable
    @SerialName("kick_member")
    data class KickMember(
        @SerialName("space_id") val spaceId: String,
        val did: String,
        val reason: String? = null,
    ) : HostEvent()

    @Serializable
    @SerialName("ban_member")
    data class BanMember(
        @SerialName("space_id") val spaceId: String,
        val did: String,
        val reason: String? = null,
        @SerialName("hide_messages") val hideMessages: String? = null,
    ) : HostEvent()

    @Serializable
    @SerialName("unban_member")
    data class UnbanMember(
        @SerialName("space_id") val spaceId: String,
        val did: String,
        val reason: String? = null,
    ) : HostEvent()

    @Serializable
    @SerialName("create_role")
    data class CreateRole(
        @SerialName("space_id") val spaceId: String,
        val name: String,
        val color: String? = null,
        val permissions: List<String> = emptyList(),
        val hoisted: Boolean = false,
        val mentionable: Boolean = false,
    ) : HostEvent()

    @Serializable
    @SerialName("update_role")
    data class UpdateRole(
        @SerialName("space_id") val spaceId: String,
        @SerialName("role_rkey") val roleRkey: String,
        val name: String,
        val color: String? = null,
        val permissions: List<String> = emptyList(),
        val hoisted: Boolean = false,
        val mentionable: Boolean = false,
    ) : HostEvent()

    @Serializable
    @SerialName("delete_role")
    data class DeleteRole(
        @SerialName("space_id") val spaceId: String,
        @SerialName("role_rkey") val roleRkey: String,
    ) : HostEvent()

    @Serializable
    @SerialName("set_member_roles")
    data class SetMemberRoles(
        @SerialName("space_id") val spaceId: String,
        val did: String,
        val roles: List<String> = emptyList(),
    ) : HostEvent()

    @Serializable
    @SerialName("approve_application")
    data class ApproveApplication(
        @SerialName("space_id") val spaceId: String,
        val did: String,
    ) : HostEvent()

    @Serializable
    @SerialName("dismiss_application")
    data class DismissApplication(
        @SerialName("space_id") val spaceId: String,
        val did: String,
    ) : HostEvent()

    @Serializable
    @SerialName("channel_selected")
    data class ChannelSelected(
        @SerialName("space_id") val spaceId: String,
        @SerialName("channel_id") val channelId: String,
    ) : HostEvent()

    @Serializable
    @SerialName("refresh_channel")
    data object RefreshChannel : HostEvent()

    @Serializable
    @SerialName("open_account_sheet")
    data object OpenAccountSheet : HostEvent()

    @Serializable
    @SerialName("open_user_profile")
    data class OpenUserProfile(val did: String) : HostEvent()

    @Serializable
    @SerialName("open_space_info_sheet")
    data class OpenSpaceInfoSheet(@SerialName("space_id") val spaceId: String) : HostEvent()

    @Serializable
    @SerialName("join_space_by_invite")
    data class JoinSpaceByInvite(val input: String) : HostEvent()

    @Serializable
    @SerialName("toggle_mute_space")
    data class ToggleMuteSpace(@SerialName("space_id") val spaceId: String) : HostEvent()

    @Serializable
    @SerialName("toggle_mute_channel")
    data class ToggleMuteChannel(@SerialName("channel_id") val channelId: String) : HostEvent()

    @Serializable
    @SerialName("open_channel_info_sheet")
    data object OpenChannelInfoSheet : HostEvent()

    @Serializable
    @SerialName("open_emoji_pack_sheet")
    data class OpenEmojiPackSheet(
        @SerialName("owner_did") val ownerDid: String,
        @SerialName("pack_rkey") val packRkey: String,
    ) : HostEvent()

    @Serializable
    @SerialName("thread_selected")
    data class ThreadSelected(
        @SerialName("space_id") val spaceId: String,
        @SerialName("thread_id") val threadId: String,
    ) : HostEvent()

    @Serializable
    @SerialName("close_thread")
    data object CloseThread : HostEvent()

    @Serializable
    @SerialName("create_thread")
    data class CreateThread(
        @SerialName("channel_id") val channelId: String,
        val name: String,
        @SerialName("anchor_message_id") val anchorMessageId: String? = null,
    ) : HostEvent()

    @Serializable
    @SerialName("toggle_follow_thread")
    data class ToggleFollowThread(@SerialName("thread_id") val threadId: String) : HostEvent()

    @Serializable
    @SerialName("load_more_members")
    data object LoadMoreMembers : HostEvent()

    @Serializable
    @SerialName("load_more_threads")
    data class LoadMoreThreads(@SerialName("channel_id") val channelId: String? = null) : HostEvent()
}

@Serializable
sealed class SheetAction {
    @Serializable
    @SerialName("reply_to_message")
    data class ReplyToMessage(@SerialName("message_id") val messageId: String) : SheetAction()

    @Serializable
    @SerialName("edit_message")
    data class EditMessage(@SerialName("message_id") val messageId: String) : SheetAction()

    @Serializable
    @SerialName("delete_message")
    data class DeleteMessage(@SerialName("message_id") val messageId: String) : SheetAction()

    @Serializable
    @SerialName("copy_message_text")
    data class CopyMessageText(@SerialName("message_id") val messageId: String) : SheetAction()

    @Serializable
    @SerialName("copy_message_link")
    data class CopyMessageLink(@SerialName("message_id") val messageId: String) : SheetAction()

    @Serializable
    @SerialName("copy_text")
    data class CopyText(val text: String) : SheetAction()

    @Serializable
    @SerialName("leave_space")
    data class LeaveSpace(@SerialName("space_id") val spaceId: String) : SheetAction()

    @Serializable
    @SerialName("create_space_invite")
    data class CreateSpaceInvite(@SerialName("space_id") val spaceId: String) : SheetAction()

    @Serializable
    @SerialName("toggle_mute_space")
    data class ToggleMuteSpace(@SerialName("space_id") val spaceId: String) : SheetAction()

    @Serializable
    @SerialName("toggle_mute_channel")
    data class ToggleMuteChannel(@SerialName("channel_id") val channelId: String) : SheetAction()

    @Serializable
    @SerialName("toggle_reaction")
    data class ToggleReaction(
        @SerialName("message_id") val messageId: String,
        val emoji: String,
    ) : SheetAction()

    @Serializable
    @SerialName("inspect_reactions")
    data class InspectReactions(
        @SerialName("message_id") val messageId: String,
        @SerialName("initial_emoji") val initialEmoji: String? = null,
    ) : SheetAction()

    @Serializable
    @SerialName("open_thread")
    data class OpenThread(@SerialName("thread_id") val threadId: String) : SheetAction()

    @Serializable
    @SerialName("create_thread_from_message")
    data class CreateThreadFromMessage(
        @SerialName("message_id") val messageId: String,
        val name: String,
    ) : SheetAction()

    @Serializable
    @SerialName("toggle_follow_thread")
    data class ToggleFollowThread(@SerialName("thread_id") val threadId: String) : SheetAction()

    @Serializable
    @SerialName("set_thread_closed")
    data class SetThreadClosed(
        @SerialName("thread_id") val threadId: String,
        val closed: Boolean,
    ) : SheetAction()

    @Serializable
    @SerialName("set_thread_locked")
    data class SetThreadLocked(
        @SerialName("thread_id") val threadId: String,
        val locked: Boolean,
    ) : SheetAction()

    @Serializable
    @SerialName("delete_thread")
    data class DeleteThread(@SerialName("thread_id") val threadId: String) : SheetAction()

    @Serializable
    @SerialName("toggle_follow_emoji_pack")
    data class ToggleFollowEmojiPack(@SerialName("pack_uri") val packUri: String) : SheetAction()

    @Serializable
    @SerialName("insert_emoji_into_composer")
    data class InsertEmojiIntoComposer(val shortcode: String) : SheetAction()

    @Serializable
    @SerialName("open_external_url")
    data class OpenExternalUrl(val url: String) : SheetAction()

    @Serializable
    @SerialName("open_edit_profile")
    data object OpenEditProfile : SheetAction()

    @Serializable
    @SerialName("simulate_incoming_message")
    data object SimulateIncomingMessage : SheetAction()

    @Serializable
    @SerialName("refresh_channel")
    data object RefreshChannel : SheetAction()

    @Serializable
    @SerialName("switch_to_demo")
    data object SwitchToDemo : SheetAction()

    @Serializable
    @SerialName("sign_out")
    data object SignOut : SheetAction()

    @Serializable
    @SerialName("close")
    data object Close : SheetAction()
}

@Serializable
sealed class UiAction {
    @Serializable
    @SerialName("present_sheet")
    data class PresentSheet(
        val id: String,
        val detent: SheetDetent,
        val payload: SheetPayload,
    ) : UiAction()

    @Serializable
    @SerialName("dismiss_sheet")
    data class DismissSheet(val id: String) : UiAction()

    @Serializable
    @SerialName("show_context_menu")
    data class ShowContextMenu(
        val id: String,
        val items: List<ContextMenuItem>,
        val anchor: ScreenPoint,
    ) : UiAction()

    @Serializable
    @SerialName("trigger_haptic")
    data class TriggerHaptic(val kind: HapticKind) : UiAction()

    @Serializable
    @SerialName("set_status_bar_style")
    data class SetStatusBarStyle(val style: StatusBarStyle) : UiAction()

    @Serializable
    @SerialName("open_auth_url")
    data class OpenAuthUrl(
        val url: String,
        @SerialName("callback_scheme") val callbackScheme: String,
    ) : UiAction()

    @Serializable
    @SerialName("open_external_url")
    data class OpenExternalUrl(
        val url: String,
    ) : UiAction()

    @Serializable
    @SerialName("play_video")
    data class PlayVideo(
        val url: String,
        val title: String = "",
    ) : UiAction()

    @Serializable
    @SerialName("open_image")
    data class OpenImage(
        val url: String,
        val title: String = "",
        val alt: String? = null,
    ) : UiAction()

    @Serializable
    @SerialName("copy_to_clipboard")
    data class CopyToClipboard(
        val text: String,
    ) : UiAction()
}

@Serializable
enum class SheetDetent {
    @SerialName("medium")
    MEDIUM,

    @SerialName("large")
    LARGE,
}

@Serializable
sealed class SheetPayload {
    @Serializable
    @SerialName("message_detail")
    data class MessageDetail(
        @SerialName("message_id") val messageId: String,
        @SerialName("author_name") val authorName: String,
        @SerialName("author_handle") val authorHandle: String,
        @SerialName("author_avatar_url") val authorAvatarUrl: String? = null,
        @SerialName("author_avatar_local_path") val authorAvatarLocalPath: String? = null,
        val timestamp: String,
        val body: String,
        @SerialName("thread_reply_count") val threadReplyCount: Int,
        @SerialName("thread_id") val threadId: String? = null,
        val reactions: List<ReactionModel> = emptyList(),
        @SerialName("bridged_source") val bridgedSource: String? = null,
        @SerialName("is_mine") val isMine: Boolean = false,
        val edited: Boolean = false,
    ) : SheetPayload()

    @Serializable
    @SerialName("channel_info")
    data class ChannelInfo(
        @SerialName("space_name") val spaceName: String,
        @SerialName("channel_name") val channelName: String,
        val topic: String,
        @SerialName("member_count") val memberCount: Int,
        @SerialName("connection_label") val connectionLabel: String,
        val thread: ThreadSummaryModel? = null,
        @SerialName("is_muted") val isMuted: Boolean = false,
    ) : SheetPayload()

    @Serializable
    @SerialName("account_profile")
    data class AccountProfile(
        @SerialName("display_name") val displayName: String,
        val handle: String,
        val did: String,
        @SerialName("avatar_url") val avatarUrl: String? = null,
        @SerialName("avatar_local_path") val avatarLocalPath: String? = null,
        val description: String = "",
        val pronouns: String = "",
        @SerialName("accent_color") val accentColor: String? = null,
        @SerialName("banner_color") val bannerColor: String? = null,
        @SerialName("sync_bluesky") val syncBluesky: Boolean = false,
        @SerialName("online_state") val onlineState: String = "online",
        @SerialName("status_text") val statusText: String = "",
        @SerialName("status_emoji") val statusEmoji: String = "",
        @SerialName("can_edit") val canEdit: Boolean = true,
        @SerialName("pds_url") val pdsUrl: String,
        @SerialName("appview_url") val appviewUrl: String,
        @SerialName("auth_method_label") val authMethodLabel: String,
    ) : SheetPayload()

    @Serializable
    @SerialName("edit_profile")
    data class EditProfile(
        @SerialName("display_name") val displayName: String,
        val handle: String,
        val description: String = "",
        val pronouns: String = "",
        @SerialName("avatar_url") val avatarUrl: String? = null,
        @SerialName("avatar_local_path") val avatarLocalPath: String? = null,
        @SerialName("accent_color") val accentColor: String? = null,
        @SerialName("banner_color") val bannerColor: String? = null,
        @SerialName("sync_bluesky") val syncBluesky: Boolean = false,
        @SerialName("online_state") val onlineState: String = "online",
        @SerialName("status_text") val statusText: String = "",
        @SerialName("status_emoji") val statusEmoji: String = "",
        @SerialName("is_saving") val isSaving: Boolean = false,
        val error: String? = null,
    ) : SheetPayload()

    @Serializable
    @SerialName("emoji_pack")
    data class EmojiPack(
        @SerialName("pack_uri") val packUri: String,
        @SerialName("owner_did") val ownerDid: String,
        val name: String,
        val description: String = "",
        val emojis: List<CustomEmojiModel> = emptyList(),
        @SerialName("focused_emoji") val focusedEmoji: CustomEmojiModel? = null,
        @SerialName("is_followed") val isFollowed: Boolean = false,
        @SerialName("is_loading") val isLoading: Boolean = false,
        @SerialName("is_updating") val isUpdating: Boolean = false,
        val error: String? = null,
        @SerialName("web_url") val webUrl: String? = null,
    ) : SheetPayload()

    @Serializable
    @SerialName("message_reactions")
    data class MessageReactions(
        @SerialName("message_id") val messageId: String,
        @SerialName("initial_emoji") val initialEmoji: String? = null,
        val reactions: List<ReactionGroupModel> = emptyList(),
        @SerialName("is_loading") val isLoading: Boolean = false,
    ) : SheetPayload()

    @Serializable
    @SerialName("user_profile")
    data class UserProfile(
        val did: String,
        @SerialName("display_name") val displayName: String,
        val handle: String,
        @SerialName("avatar_url") val avatarUrl: String? = null,
        @SerialName("avatar_local_path") val avatarLocalPath: String? = null,
        val description: String = "",
        val pronouns: String = "",
        @SerialName("accent_color") val accentColor: String? = null,
        @SerialName("banner_color") val bannerColor: String? = null,
        @SerialName("online_state") val onlineState: String = "offline",
        @SerialName("status_text") val statusText: String = "",
        @SerialName("status_emoji") val statusEmoji: String = "",
        @SerialName("is_bot") val isBot: Boolean = false,
        @SerialName("is_loading") val isLoading: Boolean = false,
        @SerialName("space_id") val spaceId: String? = null,
        @SerialName("can_kick") val canKick: Boolean = false,
        @SerialName("can_ban") val canBan: Boolean = false,
        @SerialName("can_manage_roles") val canManageRoles: Boolean = false,
        @SerialName("member_roles") val memberRoles: List<String> = emptyList(),
        @SerialName("space_roles") val spaceRoles: List<SpaceRoleModel> = emptyList(),
    ) : SheetPayload()

    @Serializable
    @SerialName("space_info")
    data class SpaceInfo(
        @SerialName("space_id") val spaceId: String,
        val name: String,
        val handle: String = "",
        val description: String = "",
        @SerialName("member_count") val memberCount: Int = 0,
        @SerialName("icon_url") val iconUrl: String? = null,
        @SerialName("icon_local_path") val iconLocalPath: String? = null,
        @SerialName("banner_url") val bannerUrl: String? = null,
        @SerialName("banner_local_path") val bannerLocalPath: String? = null,
        @SerialName("invite_url") val inviteUrl: String? = null,
        @SerialName("is_creating_invite") val isCreatingInvite: Boolean = false,
        @SerialName("is_leaving") val isLeaving: Boolean = false,
        val error: String? = null,
        @SerialName("can_leave") val canLeave: Boolean = true,
        @SerialName("is_muted") val isMuted: Boolean = false,
        @SerialName("can_manage_space") val canManageSpace: Boolean = false,
    ) : SheetPayload()

    @Serializable
    @SerialName("space_admin")
    data class SpaceAdmin(
        @SerialName("space_id") val spaceId: String,
        val name: String = "",
        val description: String = "",
        @SerialName("requires_approval_to_join") val requiresApprovalToJoin: Boolean = false,
        @SerialName("link_embeds") val linkEmbeds: Boolean = true,
        val permissions: SpaceAdminPermissionsModel = SpaceAdminPermissionsModel(),
        val categories: List<SpaceCategoryModel> = emptyList(),
        val channels: List<ChannelSummaryModel> = emptyList(),
        val invitations: List<SpaceInvitationModel> = emptyList(),
        val roles: List<SpaceRoleModel> = emptyList(),
        val bans: List<BannedMemberModel> = emptyList(),
        @SerialName("mod_log") val modLog: List<ModerationLogEntryModel> = emptyList(),
        val applications: List<JoinApplicationModel> = emptyList(),
        @SerialName("is_loading") val isLoading: Boolean = false,
        @SerialName("is_busy") val isBusy: Boolean = false,
        val error: String? = null,
    ) : SheetPayload()
}

@Serializable
data class ChannelLayoutGroupModel(
    @SerialName("category_rkey") val categoryRkey: String? = null,
    @SerialName("channel_ids") val channelIds: List<String> = emptyList(),
)

@Serializable
data class SpaceCategoryModel(
    val rkey: String,
    val name: String = "",
    val position: Int = 0,
)

@Serializable
data class SpaceInvitationModel(
    val code: String,
    val url: String = "",
    @SerialName("created_by") val createdBy: String = "",
    val active: Boolean = true,
    @SerialName("created_at") val createdAt: String = "",
    @SerialName("expires_at") val expiresAt: String? = null,
    val uses: Int = 0,
    @SerialName("max_uses") val maxUses: Int? = null,
    @SerialName("skip_approval") val skipApproval: Boolean = false,
)

@Serializable
data class SpaceRoleModel(
    val rkey: String,
    val name: String = "",
    val color: String? = null,
    val permissions: List<String> = emptyList(),
    val position: Int = 0,
    val hoisted: Boolean = false,
    val mentionable: Boolean = false,
    val protected: Boolean = false,
    @SerialName("is_default") val isDefault: Boolean = false,
    @SerialName("member_count") val memberCount: Int = 0,
)

@Serializable
data class BannedMemberModel(
    val did: String,
    val handle: String = "",
    @SerialName("display_name") val displayName: String = "",
    @SerialName("avatar_url") val avatarUrl: String? = null,
    val reason: String? = null,
    @SerialName("banned_by") val bannedBy: String = "",
    @SerialName("banned_at") val bannedAt: String = "",
)

@Serializable
data class ModerationLogEntryModel(
    val rkey: String,
    val action: String = "",
    @SerialName("subject_did") val subjectDid: String = "",
    @SerialName("subject_name") val subjectName: String = "",
    val reason: String? = null,
    @SerialName("created_by") val createdBy: String = "",
    @SerialName("created_at") val createdAt: String = "",
)

@Serializable
data class JoinApplicationModel(
    val did: String,
    val handle: String = "",
    @SerialName("display_name") val displayName: String = "",
    @SerialName("avatar_url") val avatarUrl: String? = null,
    @SerialName("created_at") val createdAt: String = "",
    val dismissed: Boolean = false,
)

@Serializable
data class SpaceAdminPermissionsModel(
    @SerialName("can_manage_space") val canManageSpace: Boolean = false,
    @SerialName("can_create_channel") val canCreateChannel: Boolean = false,
    @SerialName("can_update_channel") val canUpdateChannel: Boolean = false,
    @SerialName("can_delete_channel") val canDeleteChannel: Boolean = false,
    @SerialName("can_manage_categories") val canManageCategories: Boolean = false,
    @SerialName("can_manage_invites") val canManageInvites: Boolean = false,
    @SerialName("can_kick") val canKick: Boolean = false,
    @SerialName("can_ban") val canBan: Boolean = false,
    @SerialName("can_unban") val canUnban: Boolean = false,
    @SerialName("can_view_mod_log") val canViewModLog: Boolean = false,
    @SerialName("can_manage_roles") val canManageRoles: Boolean = false,
    @SerialName("can_manage_applications") val canManageApplications: Boolean = false,
)

@Serializable
sealed class AuthStatus {
    @Serializable
    @SerialName("signed_out")
    data object SignedOut : AuthStatus()

    @Serializable
    @SerialName("signing_in")
    data class SigningIn(val stage: String) : AuthStatus()

    @Serializable
    @SerialName("signed_in")
    data object SignedIn : AuthStatus()

    @Serializable
    @SerialName("demo")
    data object Demo : AuthStatus()
}

@Serializable
enum class AuthMethodLabel {
    @SerialName("oauth")
    OAUTH,

    @SerialName("app_password")
    APP_PASSWORD,

    @SerialName("demo")
    DEMO,
}

@Serializable
data class AuthSnapshot(
    val status: AuthStatus = AuthStatus.SignedOut,
    val did: String? = null,
    val handle: String? = null,
    @SerialName("display_name") val displayName: String? = null,
    @SerialName("avatar_url") val avatarUrl: String? = null,
    @SerialName("avatar_local_path") val avatarLocalPath: String? = null,
    val description: String = "",
    val pronouns: String = "",
    @SerialName("accent_color") val accentColor: String? = null,
    @SerialName("banner_color") val bannerColor: String? = null,
    @SerialName("sync_bluesky") val syncBluesky: Boolean = false,
    @SerialName("online_state") val onlineState: String = "online",
    @SerialName("status_text") val statusText: String = "",
    @SerialName("status_emoji") val statusEmoji: String = "",
    @SerialName("pds_url") val pdsUrl: String? = null,
    @SerialName("appview_url") val appviewUrl: String = "https://api.colibri.social",
    @SerialName("auth_method") val authMethod: AuthMethodLabel = AuthMethodLabel.OAUTH,
    val error: String? = null,
)

@Serializable
enum class ChannelKindModel {
    @SerialName("text")
    TEXT,

    @SerialName("voice")
    VOICE,
}

@Serializable
data class SpaceSummaryModel(
    val id: String,
    val name: String,
    val initials: String,
    @SerialName("accent_color") val accentColor: Long,
    @SerialName("member_count") val memberCount: Int,
    @SerialName("icon_url") val iconUrl: String? = null,
    @SerialName("icon_local_path") val iconLocalPath: String? = null,
    val description: String = "",
    @SerialName("banner_url") val bannerUrl: String? = null,
    @SerialName("banner_local_path") val bannerLocalPath: String? = null,
    @SerialName("has_unread") val hasUnread: Boolean = false,
    @SerialName("unread_mentions") val unreadMentions: Int = 0,
    @SerialName("is_muted") val isMuted: Boolean = false,
)

@Serializable
data class ChannelSummaryModel(
    val id: String,
    @SerialName("space_id") val spaceId: String,
    val name: String,
    val topic: String,
    val kind: ChannelKindModel,
    @SerialName("can_post") val canPost: Boolean = true,
    @SerialName("category_id") val categoryId: String? = null,
    @SerialName("category_name") val categoryName: String? = null,
    @SerialName("category_order") val categoryOrder: Int = 0,
    val position: Int = 0,
    @SerialName("has_unread") val hasUnread: Boolean = false,
    @SerialName("unread_mentions") val unreadMentions: Int = 0,
    @SerialName("is_muted") val isMuted: Boolean = false,
)

@Serializable
data class ThreadSummaryModel(
    val id: String,
    @SerialName("channel_id") val channelId: String,
    @SerialName("space_id") val spaceId: String,
    val name: String,
    @SerialName("anchor_message_id") val anchorMessageId: String? = null,
    @SerialName("message_count") val messageCount: Int = 0,
    @SerialName("is_closed") val isClosed: Boolean = false,
    @SerialName("is_locked") val isLocked: Boolean = false,
    @SerialName("can_post") val canPost: Boolean = true,
    @SerialName("can_close") val canClose: Boolean = false,
    @SerialName("can_lock") val canLock: Boolean = false,
    @SerialName("can_delete") val canDelete: Boolean = false,
    val following: Boolean = false,
    @SerialName("has_unread") val hasUnread: Boolean = false,
)

@Serializable
data class MemberSummaryModel(
    val did: String,
    val handle: String,
    @SerialName("display_name") val displayName: String,
    val initials: String,
    @SerialName("avatar_color") val avatarColor: Long,
    @SerialName("avatar_url") val avatarUrl: String? = null,
    @SerialName("avatar_local_path") val avatarLocalPath: String? = null,
    @SerialName("online_state") val onlineState: String = "offline",
    @SerialName("is_bot") val isBot: Boolean = false,
)

@Serializable
data class ContextMenuItem(
    val id: String,
    val title: String,
    val destructive: Boolean = false,
)

@Serializable
data class ScreenPoint(
    val x: Float,
    val y: Float,
)

@Serializable
enum class HapticKind {
    @SerialName("selection")
    SELECTION,

    @SerialName("light_impact")
    LIGHT_IMPACT,

    @SerialName("medium_impact")
    MEDIUM_IMPACT,

    @SerialName("success")
    SUCCESS,
}

@Serializable
enum class StatusBarStyle {
    @SerialName("light_content")
    LIGHT_CONTENT,

    @SerialName("dark_content")
    DARK_CONTENT,
}

@Serializable
enum class ConnectionStatus {
    @SerialName("connected")
    CONNECTED,

    @SerialName("syncing")
    SYNCING,

    @SerialName("offline")
    OFFLINE,
}

@Serializable
data class CanvasInsets(
    val top: Float = 68f,
    val bottom: Float = 76f,
    val left: Float = 0f,
    val right: Float = 0f,
    @SerialName("safe_top") val safeTop: Float = 0f,
    @SerialName("safe_bottom") val safeBottom: Float = 0f,
    @SerialName("top_chrome_height") val topChromeHeight: Float = 68f,
    @SerialName("composer_height") val composerHeight: Float = 76f,
    @SerialName("keyboard_height") val keyboardHeight: Float = 0f,
    @SerialName("keyboard_animation_ms") val keyboardAnimationMs: Int = 0,
)

@Serializable
data class ReplyBannerModel(
    @SerialName("message_id") val messageId: String,
    @SerialName("author_name") val authorName: String,
    val preview: String,
)

@Serializable
data class EditingBannerModel(
    @SerialName("message_id") val messageId: String,
    @SerialName("original_text") val originalText: String,
)

@Serializable
data class ComposerAttachmentModel(
    @SerialName("local_path") val localPath: String,
    @SerialName("file_name") val fileName: String,
    @SerialName("mime_type") val mimeType: String,
    @SerialName("is_image") val isImage: Boolean = false,
    @SerialName("byte_size") val byteSize: Long = 0L,
    val alt: String = "",
    val spoiler: Boolean = false,
)

@Serializable
data class ComposerSnapshot(
    val placeholder: String = "Message #welcome",
    val enabled: Boolean = false,
    @SerialName("reply_to") val replyTo: ReplyBannerModel? = null,
    val editing: EditingBannerModel? = null,
    @SerialName("draft_text") val draftText: String = "",
    @SerialName("draft_revision") val draftRevision: Long = 0L,
    @SerialName("pending_attachments") val pendingAttachments: List<ComposerAttachmentModel> = emptyList(),
    @SerialName("max_chars") val maxChars: Int = 2048,
)

@Serializable
data class ActiveSheetSnapshot(
    val id: String,
    val detent: SheetDetent,
    val payload: SheetPayload,
)

@Serializable
data class AuthorModel(
    @SerialName("display_name") val displayName: String,
    val handle: String,
    val initials: String,
    @SerialName("avatar_color") val avatarColor: Long,
    @SerialName("role_badge") val roleBadge: String? = null,
    @SerialName("avatar_url") val avatarUrl: String? = null,
    @SerialName("avatar_local_path") val avatarLocalPath: String? = null,
)

@Serializable
data class CustomEmojiModel(
    val uri: String,
    val cid: String? = null,
    val name: String,
    val shortcode: String,
    @SerialName("image_url") val imageUrl: String? = null,
    @SerialName("image_local_path") val imageLocalPath: String? = null,
    val alt: String? = null,
    @SerialName("pack_name") val packName: String? = null,
    val animated: Boolean = false,
)

@Serializable
enum class EmojiPackKindModel {
    @SerialName("space")
    SPACE,

    @SerialName("followed")
    FOLLOWED,

    @SerialName("library")
    LIBRARY,

    @SerialName("discovered")
    DISCOVERED,
}

@Serializable
data class EmojiPackModel(
    val id: String,
    @SerialName("owner_did") val ownerDid: String = "",
    @SerialName("pack_rkey") val packRkey: String? = null,
    val name: String,
    val description: String = "",
    val kind: EmojiPackKindModel = EmojiPackKindModel.DISCOVERED,
    @SerialName("is_followed") val isFollowed: Boolean = false,
    @SerialName("icon_url") val iconUrl: String? = null,
    @SerialName("icon_local_path") val iconLocalPath: String? = null,
    val emojis: List<CustomEmojiModel> = emptyList(),
)

@Serializable
data class ReactorModel(
    val did: String,
    @SerialName("display_name") val displayName: String,
    val handle: String = "",
    val initials: String = "?",
    @SerialName("avatar_color") val avatarColor: Long = 0x5865F2,
    @SerialName("avatar_url") val avatarUrl: String? = null,
    @SerialName("avatar_local_path") val avatarLocalPath: String? = null,
    @SerialName("bridged_service") val bridgedService: String? = null,
)

@Serializable
data class ReactionGroupModel(
    val emoji: String,
    val count: Int,
    @SerialName("reacted_by_me") val reactedByMe: Boolean = false,
    @SerialName("custom_emoji_uri") val customEmojiUri: String? = null,
    @SerialName("custom_emoji_url") val customEmojiUrl: String? = null,
    @SerialName("custom_emoji_local_path") val customEmojiLocalPath: String? = null,
    val reactors: List<ReactorModel> = emptyList(),
)

@Serializable
data class ReactionModel(
    val emoji: String,
    val count: Int,
    @SerialName("reacted_by_me") val reactedByMe: Boolean,
    @SerialName("custom_emoji_uri") val customEmojiUri: String? = null,
    @SerialName("custom_emoji_url") val customEmojiUrl: String? = null,
    @SerialName("custom_emoji_local_path") val customEmojiLocalPath: String? = null,
)

@Serializable
enum class AttachmentKindModel {
    @SerialName("image")
    IMAGE,

    @SerialName("video")
    VIDEO,

    @SerialName("audio")
    AUDIO,

    @SerialName("link")
    LINK,

    @SerialName("code")
    CODE,

    @SerialName("file")
    FILE,
}

@Serializable
data class AttachmentCardModel(
    val title: String,
    val subtitle: String,
    val kind: AttachmentKindModel,
    @SerialName("accent_color") val accentColor: Long,
    val url: String? = null,
    @SerialName("preview_url") val previewUrl: String? = null,
    val width: Int? = null,
    val height: Int? = null,
    val alt: String? = null,
    @SerialName("site_name") val siteName: String? = null,
    @SerialName("author_name") val authorName: String? = null,
    @SerialName("author_avatar_url") val authorAvatarUrl: String? = null,
)

@Serializable
enum class MentionKindModel {
    @SerialName("user")
    USER,

    @SerialName("channel")
    CHANNEL,

    @SerialName("role")
    ROLE,
}

@Serializable
data class RichTextSpanModel(
    @SerialName("byte_start") val byteStart: Int,
    @SerialName("byte_end") val byteEnd: Int,
    val bold: Boolean = false,
    val italic: Boolean = false,
    val underline: Boolean = false,
    val strikethrough: Boolean = false,
    val code: Boolean = false,
    val spoiler: Boolean = false,
    val heading: Boolean = false,
    val subtext: Boolean = false,
    @SerialName("time_label") val timeLabel: String? = null,
    @SerialName("link_url") val linkUrl: String? = null,
    @SerialName("mention_kind") val mentionKind: MentionKindModel? = null,
    @SerialName("custom_emoji_uri") val customEmojiUri: String? = null,
    @SerialName("custom_emoji_url") val customEmojiUrl: String? = null,
    @SerialName("custom_emoji_local_path") val customEmojiLocalPath: String? = null,
    @SerialName("custom_emoji_name") val customEmojiName: String? = null,
)

@Serializable
data class ReplyQuoteModel(
    @SerialName("message_id") val messageId: String,
    @SerialName("author_name") val authorName: String,
    val preview: String,
    @SerialName("author_avatar_url") val authorAvatarUrl: String? = null,
)

@Serializable
data class FeedItemModel(
    val id: String,
    val author: AuthorModel,
    val timestamp: String,
    val body: String,
    @SerialName("rich_spans") val richSpans: List<RichTextSpanModel> = emptyList(),
    @SerialName("reply_to") val replyTo: ReplyQuoteModel? = null,
    val reactions: List<ReactionModel> = emptyList(),
    val attachment: AttachmentCardModel? = null,
    @SerialName("thread_reply_count") val threadReplyCount: Int = 0,
    @SerialName("thread_id") val threadId: String? = null,
    @SerialName("thread_name") val threadName: String? = null,
    @SerialName("bridged_label") val bridgedLabel: String? = null,
    @SerialName("is_mine") val isMine: Boolean = false,
    val edited: Boolean = false,
    @SerialName("grouped_with_prev") val groupedWithPrev: Boolean = false,
    @SerialName("is_first_unread") val isFirstUnread: Boolean = false,
    @SerialName("delivery_state") val deliveryState: String = "sent",
    @SerialName("delivery_error") val deliveryError: String? = null,
)

@Serializable
data class DynamicPaletteModel(
    @SerialName("canvas_bg") val canvasBg: Int,
    @SerialName("embed_bg") val embedBg: Int,
    @SerialName("chip_bg") val chipBg: Int,
    @SerialName("text_primary") val textPrimary: Int,
    @SerialName("text_secondary") val textSecondary: Int,
    @SerialName("text_muted") val textMuted: Int,
    val accent: Int,
    val link: Int,
    @SerialName("mention_text") val mentionText: Int,
)

@Serializable
data class NotificationItemModel(
    val id: String,
    val kind: String,
    @SerialName("author_did") val authorDid: String,
    @SerialName("author_name") val authorName: String,
    @SerialName("author_handle") val authorHandle: String = "",
    @SerialName("author_avatar_url") val authorAvatarUrl: String? = null,
    @SerialName("author_avatar_local_path") val authorAvatarLocalPath: String? = null,
    @SerialName("space_id") val spaceId: String,
    @SerialName("space_name") val spaceName: String,
    @SerialName("channel_id") val channelId: String,
    @SerialName("channel_name") val channelName: String,
    @SerialName("thread_id") val threadId: String? = null,
    @SerialName("thread_name") val threadName: String? = null,
    @SerialName("message_id") val messageId: String? = null,
    val preview: String = "",
    @SerialName("rich_spans") val richSpans: List<RichTextSpanModel> = emptyList(),
    @SerialName("mention_role") val mentionRole: String? = null,
    val timestamp: String = "",
    @SerialName("indexed_at") val indexedAt: String = "",
    @SerialName("is_unread") val isUnread: Boolean = false,
)

@Serializable
data class ViewSnapshot(
    val version: Long = 0,
    @SerialName("scroll_to_bottom_seq") val scrollToBottomSeq: Long = 0,
    val auth: AuthSnapshot = AuthSnapshot(),
    val spaces: List<SpaceSummaryModel> = emptyList(),
    val channels: List<ChannelSummaryModel> = emptyList(),
    val threads: List<ThreadSummaryModel> = emptyList(),
    @SerialName("active_thread") val activeThread: ThreadSummaryModel? = null,
    @SerialName("active_parent_channel_id") val activeParentChannelId: String? = null,
    @SerialName("active_parent_channel_name") val activeParentChannelName: String? = null,
    val members: List<MemberSummaryModel> = emptyList(),
    @SerialName("custom_emojis") val customEmojis: List<CustomEmojiModel> = emptyList(),
    @SerialName("emoji_packs") val emojiPacks: List<EmojiPackModel> = emptyList(),
    @SerialName("active_space_id") val activeSpaceId: String = "",
    @SerialName("active_channel_id") val activeChannelId: String = "",
    @SerialName("space_name") val spaceName: String = "Cola",
    @SerialName("channel_name") val channelName: String = "welcome",
    @SerialName("channel_topic") val channelTopic: String = "",
    @SerialName("unread_count") val unreadCount: Int = 0,
    @SerialName("is_dark") val isDark: Boolean = true,
    val palette: DynamicPaletteModel? = null,
    @SerialName("is_loading_messages") val isLoadingMessages: Boolean = false,
    @SerialName("has_more_members") val hasMoreMembers: Boolean = false,
    @SerialName("is_loading_more_members") val isLoadingMoreMembers: Boolean = false,
    @SerialName("has_more_threads") val hasMoreThreads: Boolean = false,
    @SerialName("is_loading_more_threads") val isLoadingMoreThreads: Boolean = false,
    @SerialName("typing_users") val typingUsers: List<String> = emptyList(),
    @SerialName("frequent_reactions") val frequentReactions: List<String> = emptyList(),
    @SerialName("animate_gifs") val animateGifs: Boolean = true,
    val notifications: List<NotificationItemModel> = emptyList(),
    @SerialName("unread_notifications") val unreadNotifications: Int = 0,
    @SerialName("has_more_notifications") val hasMoreNotifications: Boolean = false,
    @SerialName("is_loading_notifications") val isLoadingNotifications: Boolean = false,
    @SerialName("feed_banner") val feedBanner: String? = null,
    @SerialName("connection_status") val connectionStatus: ConnectionStatus = ConnectionStatus.OFFLINE,
    val composer: ComposerSnapshot = ComposerSnapshot(),
    @SerialName("active_sheet") val activeSheet: ActiveSheetSnapshot? = null,
    @SerialName("canvas_insets") val canvasInsets: CanvasInsets = CanvasInsets(),
    val items: List<FeedItemModel> = emptyList(),
)

@Serializable
data class BridgeUpdate(
    val snapshot: ViewSnapshot? = null,
    val actions: List<UiAction> = emptyList(),
)
