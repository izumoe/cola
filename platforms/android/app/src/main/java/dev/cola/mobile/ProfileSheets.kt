package dev.cola.mobile

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.foundation.text.appendInlineContent
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.layout
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.Placeholder
import androidx.compose.ui.text.PlaceholderVerticalAlign
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

private val PRESENCE_OPTIONS = listOf(
    "online" to "Online",
    "away" to "Away",
    "dnd" to "DND",
    "offline" to "Offline",
)

private val ACCENT_SWATCHES = listOf(
    "#5865F2",
    "#23A55A",
    "#E91E63",
    "#F0B232",
    "#00A8FC",
    "#9B59B6",
    "#ED4245",
)

private val BANNER_SWATCHES = listOf(
    "#5865F2",
    "#1E1F22",
    "#2B2D31",
    "#0F4C81",
    "#1B4332",
    "#5A189A",
    "#7F1D1D",
)

private val QUICK_REACTIONS = listOf("👍", "❤️", "😂", "🔥", "🎉", "👀", "⚡")

fun presenceColor(onlineState: String): Color = when (onlineState.lowercase()) {
    "online" -> Color(0xFF23A55A)
    "away", "idle" -> Color(0xFFF0B232)
    "dnd", "busy" -> Color(0xFFED4245)
    else -> Color(0xFF80848E)
}

fun parseHexColorOrNull(hex: String?): Color? {
    val clean = hex?.trim()?.removePrefix("#") ?: return null
    if (clean.length != 6) return null
    val rgb = clean.toLongOrNull(16) ?: return null
    return Color(0xFF000000L or rgb)
}

private fun isLightColor(color: Color): Boolean {
    val lum = 0.299f * color.red + 0.587f * color.green + 0.114f * color.blue
    return lum > 0.62f
}

@Composable
fun MessageDetailSheetContent(
    payload: SheetPayload.MessageDetail,
    customEmojis: List<CustomEmojiModel> = emptyList(),
    frequentReactions: List<String> = emptyList(),
    isInThread: Boolean = false,
    onOpenReactionPicker: (String) -> Unit = {},
    onAction: (SheetAction) -> Unit,
) {
    var showCreateThreadDialog by remember(payload.messageId) { mutableStateOf(false) }
    var threadNameDraft by remember(payload.messageId) {
        mutableStateOf(
            payload.body.trim().replace(Regex("\\s+"), " ").take(48),
        )
    }

    if (showCreateThreadDialog) {
        AlertDialog(
            onDismissRequest = { showCreateThreadDialog = false },
            title = { Text("Start Thread") },
            text = {
                OutlinedTextField(
                    value = threadNameDraft,
                    onValueChange = { threadNameDraft = it.take(128) },
                    label = { Text("Thread name") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
            },
            confirmButton = {
                Button(
                    onClick = {
                        showCreateThreadDialog = false
                        onAction(
                            SheetAction.CreateThreadFromMessage(
                                messageId = payload.messageId,
                                name = threadNameDraft.trim(),
                            ),
                        )
                    },
                ) {
                    Text("Create")
                }
            },
            dismissButton = {
                TextButton(onClick = { showCreateThreadDialog = false }) {
                    Text("Cancel")
                }
            },
        )
    }

    Column(
        modifier = Modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // Compact single-line header: bold author + truncated message preview (no duplicate full body).
        val preview = payload.body.trim().replace(Regex("\\s+"), " ")
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Text(
                text = payload.authorName,
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
            )
            if (preview.isNotEmpty()) {
                Text(
                    text = preview,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
            } else {
                Spacer(modifier = Modifier.weight(1f))
            }
            payload.bridgedSource?.let { src ->
                Surface(
                    shape = RoundedCornerShape(6.dp),
                    color = MaterialTheme.colorScheme.secondaryContainer,
                ) {
                    Text(
                        text = src,
                        style = MaterialTheme.typography.labelSmall,
                        modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp),
                    )
                }
            }
        }

        // Horizontal quick-reaction row + trailing '+' picker button.
        data class QuickReactionTile(
            val emoji: String,
            val customUrl: String?,
            val customLocalPath: String?,
            val reactedByMe: Boolean,
            val isCustom: Boolean,
        )
        val reactionTiles = remember(frequentReactions, payload.reactions, customEmojis) {
            val tiles = mutableListOf<QuickReactionTile>()
            val seen = mutableSetOf<String>()
            fun addEmoji(emoji: String) {
                if (emoji.isEmpty() || !seen.add(emoji)) return
                val rx = payload.reactions.find { it.emoji == emoji }
                val ce = customEmojis.find { it.shortcode == emoji }
                val customUrl = rx?.customEmojiUrl ?: ce?.imageUrl
                val customLocal = rx?.customEmojiLocalPath ?: ce?.imageLocalPath
                val isCustom = rx?.customEmojiUri != null ||
                    customUrl != null ||
                    customLocal != null ||
                    (emoji.startsWith(":") && emoji.endsWith(":"))
                tiles.add(
                    QuickReactionTile(
                        emoji = emoji,
                        customUrl = customUrl,
                        customLocalPath = customLocal,
                        reactedByMe = rx?.reactedByMe == true,
                        isCustom = isCustom,
                    ),
                )
            }
            frequentReactions.forEach(::addEmoji)
            QUICK_REACTIONS.forEach(::addEmoji)
            payload.reactions.forEach { addEmoji(it.emoji) }
            customEmojis.take(6).forEach { addEmoji(it.shortcode) }
            tiles
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(
                modifier = Modifier
                    .weight(1f)
                    .horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                reactionTiles.forEach { tile ->
                    Surface(
                        shape = RoundedCornerShape(12.dp),
                        color = if (tile.reactedByMe) {
                            MaterialTheme.colorScheme.primaryContainer
                        } else {
                            MaterialTheme.colorScheme.surfaceContainerHighest
                        },
                        border = if (tile.reactedByMe) {
                            BorderStroke(1.5.dp, MaterialTheme.colorScheme.primary)
                        } else {
                            null
                        },
                        modifier = Modifier
                            .size(44.dp)
                            .clip(RoundedCornerShape(12.dp))
                            .clickable {
                                onAction(
                                    SheetAction.ToggleReaction(
                                        messageId = payload.messageId,
                                        emoji = tile.emoji,
                                    ),
                                )
                            },
                    ) {
                        Box(contentAlignment = Alignment.Center) {
                            if (tile.isCustom) {
                                ColaEmojiImage(
                                    shortcode = tile.emoji,
                                    imageUrl = tile.customUrl,
                                    localPath = tile.customLocalPath,
                                    size = 24.dp,
                                )
                            } else {
                                Text(text = tile.emoji, fontSize = 20.sp)
                            }
                        }
                    }
                }
            }
            Surface(
                shape = RoundedCornerShape(12.dp),
                color = MaterialTheme.colorScheme.surfaceContainerHighest,
                modifier = Modifier
                    .size(44.dp)
                    .clip(RoundedCornerShape(12.dp))
                    .clickable { onOpenReactionPicker(payload.messageId) },
            ) {
                Box(contentAlignment = Alignment.Center) {
                    Icon(
                        painter = painterResource(R.drawable.ic_phosphor_plus),
                        contentDescription = "Add emoji reaction",
                        tint = MaterialTheme.colorScheme.onSurface,
                        modifier = Modifier.size(18.dp),
                    )
                }
            }
        }

        // Grouped rounded action list.
        val totalReactionCount = payload.reactions.sumOf { it.count }
        val actions = buildList<Triple<String, Boolean, () -> Unit>> {
            add(Triple("Reply", false) { onAction(SheetAction.ReplyToMessage(messageId = payload.messageId)) })
            if (payload.threadId != null) {
                val countSuffix = if (payload.threadReplyCount > 0) " (${payload.threadReplyCount})" else ""
                add(Triple("Open thread$countSuffix", false) { onAction(SheetAction.OpenThread(threadId = payload.threadId)) })
            } else if (!isInThread) {
                add(Triple("Start thread", false) { showCreateThreadDialog = true })
            }
            if (totalReactionCount > 0) {
                add(Triple("Reactions ($totalReactionCount)", false) { onAction(SheetAction.InspectReactions(messageId = payload.messageId)) })
            }
            if (payload.isMine) {
                add(Triple("Edit", false) { onAction(SheetAction.EditMessage(messageId = payload.messageId)) })
            }
            add(Triple("Copy text", false) { onAction(SheetAction.CopyMessageText(messageId = payload.messageId)) })
            add(Triple("Copy message link", false) { onAction(SheetAction.CopyMessageLink(messageId = payload.messageId)) })
            if (payload.isMine) {
                add(Triple("Delete", true) { onAction(SheetAction.DeleteMessage(messageId = payload.messageId)) })
            }
        }
        Surface(
            shape = RoundedCornerShape(14.dp),
            color = MaterialTheme.colorScheme.surfaceContainerHighest,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(modifier = Modifier.fillMaxWidth()) {
                actions.forEachIndexed { idx, (label, isDestructive, onClick) ->
                    if (idx > 0) {
                        HorizontalDivider(color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.08f))
                    }
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable(onClick = onClick)
                            .padding(horizontal = 16.dp, vertical = 14.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = label,
                            style = MaterialTheme.typography.bodyLarge,
                            color = if (isDestructive) {
                                MaterialTheme.colorScheme.error
                            } else {
                                MaterialTheme.colorScheme.onSurface
                            },
                        )
                    }
                }
            }
        }
    }
}

@Composable
fun ColaRichTextPreview(
    text: String,
    spans: List<RichTextSpanModel>,
    maxLines: Int = 2,
    modifier: Modifier = Modifier,
) {
    val primaryColor = MaterialTheme.colorScheme.primary
    val baseColor = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.88f)
    val mutedColor = MaterialTheme.colorScheme.onSurfaceVariant
    val surfaceVariant = MaterialTheme.colorScheme.surfaceVariant
    val linkColor = Color(0xFF4BA3FF)

    if (spans.isEmpty()) {
        Text(
            text = text,
            style = MaterialTheme.typography.bodySmall,
            color = baseColor,
            maxLines = maxLines,
            overflow = TextOverflow.Ellipsis,
            modifier = modifier,
        )
        return
    }

    val (annotated, inlineContent) = remember(text, spans, primaryColor, mutedColor, surfaceVariant) {
        val bytes = text.toByteArray(Charsets.UTF_8)
        val total = bytes.size
        var cursor = 0
        val inlineMap = mutableMapOf<String, InlineTextContent>()
        val built = buildAnnotatedString {
            spans.sortedBy { it.byteStart }.forEachIndexed { idx, span ->
                val start = span.byteStart.coerceIn(0, total)
                val end = span.byteEnd.coerceIn(start, total)
                if (start > cursor) {
                    append(String(bytes, cursor, start - cursor, Charsets.UTF_8))
                }
                if (span.customEmojiUrl != null || span.customEmojiLocalPath != null) {
                    val id = "emoji_$idx"
                    val alt = span.customEmojiName
                        ?.trim(':')
                        ?.let { ":$it:" }
                        ?: String(bytes, start, end - start, Charsets.UTF_8).ifBlank { ":emoji:" }
                    appendInlineContent(id, alt)
                    inlineMap[id] = InlineTextContent(
                        Placeholder(
                            width = 16.sp,
                            height = 16.sp,
                            placeholderVerticalAlign = PlaceholderVerticalAlign.TextCenter,
                        ),
                    ) {
                        ColaEmojiImage(
                            shortcode = alt,
                            imageUrl = span.customEmojiUrl,
                            localPath = span.customEmojiLocalPath,
                            size = 16.dp,
                        )
                    }
                } else {
                    val raw = String(bytes, start, end - start, Charsets.UTF_8)
                    val display = span.timeLabel ?: raw
                    val decorations = buildList {
                        if (span.underline) add(TextDecoration.Underline)
                        if (span.strikethrough) add(TextDecoration.LineThrough)
                    }
                    val style = SpanStyle(
                        fontWeight = if (span.bold || span.mentionKind != null) FontWeight.SemiBold else null,
                        fontStyle = if (span.italic) FontStyle.Italic else null,
                        textDecoration = if (decorations.isEmpty()) null else TextDecoration.combine(decorations),
                        fontFamily = if (span.code) FontFamily.Monospace else null,
                        background = when {
                            span.code -> surfaceVariant.copy(alpha = 0.7f)
                            span.timeLabel != null -> surfaceVariant.copy(alpha = 0.8f)
                            span.spoiler -> surfaceVariant
                            else -> Color.Unspecified
                        },
                        color = when {
                            span.spoiler -> mutedColor
                            span.mentionKind != null -> primaryColor
                            span.linkUrl != null -> linkColor
                            else -> Color.Unspecified
                        },
                    )
                    withStyle(style) {
                        append(display)
                    }
                }
                cursor = maxOf(cursor, end)
            }
            if (cursor < total) {
                append(String(bytes, cursor, total - cursor, Charsets.UTF_8))
            }
        }
        built to inlineMap
    }

    Text(
        text = annotated,
        inlineContent = inlineContent,
        style = MaterialTheme.typography.bodySmall,
        color = baseColor,
        maxLines = maxLines,
        overflow = TextOverflow.Ellipsis,
        modifier = modifier,
    )
}

@Composable
fun NotificationsTabContent(
    notifications: List<NotificationItemModel>,
    unreadCount: Int,
    hasMore: Boolean,
    isLoading: Boolean,
    onOpenNotification: (String) -> Unit,
    onEvent: (HostEvent) -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .statusBarsPadding(),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = "Notifications",
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.Bold,
                modifier = Modifier.weight(1f),
            )
            IconButton(
                onClick = { onEvent(HostEvent.MarkNotificationsSeen) },
                enabled = unreadCount > 0 || notifications.any { it.isUnread },
            ) {
                Icon(
                    painter = painterResource(R.drawable.ic_phosphor_check),
                    contentDescription = "Mark all read",
                    modifier = Modifier.size(20.dp),
                )
            }
            IconButton(
                onClick = { onEvent(HostEvent.ClearNotifications) },
                enabled = notifications.isNotEmpty(),
            ) {
                Icon(
                    painter = painterResource(R.drawable.ic_phosphor_trash),
                    contentDescription = "Clear notifications",
                    modifier = Modifier.size(20.dp),
                )
            }
        }
        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.4f))

        if (notifications.isEmpty() && !isLoading) {
            Box(
                modifier = Modifier.fillMaxSize().padding(24.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = "No notifications yet. Mentions and replies will show up here.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        } else {
            LazyColumn(modifier = Modifier.fillMaxSize()) {
                items(notifications.size, key = { notifications[it].id }) { idx ->
                    val item = notifications[idx]
                    val actionLabel = when (item.kind.lowercase()) {
                        "reply" -> "replied"
                        "mention" -> if (!item.mentionRole.isNullOrBlank()) "mentioned @${item.mentionRole}" else "mentioned you"
                        else -> "posted"
                    }
                    val contextLabel = if (!item.threadName.isNullOrBlank()) {
                        "${item.threadName} · ${item.spaceName}"
                    } else {
                        "#${item.channelName} · ${item.spaceName}"
                    }
                    Surface(
                        color = if (item.isUnread) {
                            MaterialTheme.colorScheme.primary.copy(alpha = 0.08f)
                        } else {
                            Color.Transparent
                        },
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { onOpenNotification(item.id) },
                    ) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 16.dp, vertical = 12.dp),
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                            verticalAlignment = Alignment.Top,
                        ) {
                            ColaAvatar(
                                displayName = item.authorName,
                                initials = avatarInitialsFromName(item.authorName),
                                avatarUrl = item.authorAvatarUrl,
                                localPath = item.authorAvatarLocalPath,
                                shape = CircleShape,
                                backgroundColor = MaterialTheme.colorScheme.primary,
                                fontSize = 14.sp,
                                modifier = Modifier.size(38.dp),
                            )
                            Column(
                                modifier = Modifier.weight(1f),
                                verticalArrangement = Arrangement.spacedBy(2.dp),
                            ) {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                                    modifier = Modifier.fillMaxWidth(),
                                ) {
                                    Text(
                                        text = item.authorName,
                                        style = MaterialTheme.typography.titleSmall,
                                        fontWeight = FontWeight.SemiBold,
                                        maxLines = 1,
                                    )
                                    Text(
                                        text = actionLabel,
                                        style = MaterialTheme.typography.labelSmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        maxLines = 1,
                                    )
                                    Spacer(modifier = Modifier.weight(1f))
                                    Text(
                                        text = item.timestamp,
                                        style = MaterialTheme.typography.labelSmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                    if (item.isUnread) {
                                        Box(
                                            modifier = Modifier
                                                .size(8.dp)
                                                .clip(CircleShape)
                                                .background(MaterialTheme.colorScheme.primary),
                                        )
                                    }
                                }
                                Text(
                                    text = contextLabel,
                                    style = MaterialTheme.typography.labelSmall,
                                    color = MaterialTheme.colorScheme.primary,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                if (item.preview.isNotBlank()) {
                                    ColaRichTextPreview(
                                        text = item.preview,
                                        spans = item.richSpans,
                                        maxLines = 2,
                                    )
                                }
                            }
                        }
                    }
                    HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.25f))
                    if (idx == notifications.lastIndex && hasMore && !isLoading) {
                        LaunchedEffect(idx, hasMore, isLoading) {
                            onEvent(HostEvent.LoadMoreNotifications)
                        }
                    }
                }
            }
        }
    }
}

@Composable
fun AccountProfileSheetContent(
    payload: SheetPayload.AccountProfile,
    onOpenSettings: (() -> Unit)? = null,
    onAction: (SheetAction) -> Unit,
    onEvent: (HostEvent) -> Unit,
) {
    val accent = parseHexColorOrNull(payload.accentColor) ?: MaterialTheme.colorScheme.primary
    val banner = parseHexColorOrNull(payload.bannerColor) ?: accent.copy(alpha = 0.85f)
    val statusDisplay = listOf(payload.statusEmoji.trim(), payload.statusText.trim())
        .filter { it.isNotEmpty() }
        .joinToString(" ")
    var statusEmojiDraft by remember(payload.statusEmoji) { mutableStateOf(payload.statusEmoji) }
    var statusTextDraft by remember(payload.statusText) { mutableStateOf(payload.statusText) }
    var showConnectionDetails by remember { mutableStateOf(false) }
    var confirmSignOut by remember { mutableStateOf(false) }
    val statusDirty = statusTextDraft.trim() != payload.statusText.trim() ||
        statusEmojiDraft.trim() != payload.statusEmoji.trim()

    if (confirmSignOut) {
        AlertDialog(
            onDismissRequest = { confirmSignOut = false },
            title = { Text("Sign out?") },
            text = { Text("You'll need to sign in again to access your spaces.") },
            confirmButton = {
                Button(
                    onClick = {
                        confirmSignOut = false
                        onAction(SheetAction.SignOut)
                    },
                    colors = ButtonDefaults.buttonColors(
                        containerColor = MaterialTheme.colorScheme.error,
                        contentColor = MaterialTheme.colorScheme.onError,
                    ),
                ) {
                    Text("Sign out")
                }
            },
            dismissButton = {
                TextButton(onClick = { confirmSignOut = false }) {
                    Text("Cancel")
                }
            },
        )
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState()),
    ) {
        if (onOpenSettings != null) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(bottom = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = "Profile",
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier.weight(1f),
                )
                IconButton(
                    onClick = onOpenSettings,
                    modifier = Modifier
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.onSurface.copy(alpha = 0.06f)),
                ) {
                    Icon(
                        painter = painterResource(R.drawable.ic_phosphor_gear_six),
                        contentDescription = "Settings",
                        modifier = Modifier.size(20.dp),
                    )
                }
            }
        }

        // Banner + overlapping avatar header
        Box(modifier = Modifier.fillMaxWidth()) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(74.dp)
                    .clip(RoundedCornerShape(16.dp))
                    .background(banner),
            )
            Box(
                modifier = Modifier
                    .padding(start = 14.dp, top = 40.dp)
                    .size(66.dp),
            ) {
                Box(
                    modifier = Modifier
                        .size(64.dp)
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.surfaceContainerLow)
                        .padding(3.dp),
                ) {
                    ColaAvatar(
                        displayName = payload.displayName,
                        initials = avatarInitialsFromName(payload.displayName),
                        avatarUrl = payload.avatarUrl,
                        localPath = payload.avatarLocalPath,
                        shape = CircleShape,
                        backgroundColor = accent,
                        fontSize = 20.sp,
                        modifier = Modifier.size(58.dp),
                    )
                }
                Box(
                    modifier = Modifier
                        .size(18.dp)
                        .align(Alignment.BottomEnd)
                        .offset(x = (-1).dp, y = (-1).dp)
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.surfaceContainerLow)
                        .padding(3.dp)
                        .clip(CircleShape)
                        .background(presenceColor(payload.onlineState)),
                )
            }
        }

        Spacer(modifier = Modifier.height(6.dp))
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    text = payload.displayName,
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (payload.pronouns.isNotBlank()) {
                    Surface(
                        shape = RoundedCornerShape(8.dp),
                        color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.08f),
                    ) {
                        Text(
                            text = payload.pronouns,
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(horizontal = 7.dp, vertical = 2.dp),
                        )
                    }
                }
            }
            Text(
                text = "@${payload.handle}",
                style = MaterialTheme.typography.bodyMedium,
                color = accent,
                fontWeight = FontWeight.Medium,
            )
            if (statusDisplay.isNotEmpty()) {
                Surface(
                    shape = RoundedCornerShape(10.dp),
                    color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.06f),
                    modifier = Modifier.padding(top = 4.dp),
                ) {
                    Text(
                        text = statusDisplay,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurface,
                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 5.dp),
                    )
                }
            }
            if (payload.description.isNotBlank()) {
                Text(
                    text = payload.description,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.9f),
                    modifier = Modifier.padding(top = 4.dp),
                )
            }
        }

        // Quick 4-pill presence switcher
        Spacer(modifier = Modifier.height(14.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            PRESENCE_OPTIONS.forEach { (stateKey, label) ->
                val selected = payload.onlineState.equals(stateKey, ignoreCase = true)
                Surface(
                    shape = RoundedCornerShape(999.dp),
                    color = if (selected) {
                        presenceColor(stateKey).copy(alpha = 0.18f)
                    } else {
                        MaterialTheme.colorScheme.onSurface.copy(alpha = 0.06f)
                    },
                    border = if (selected) BorderStroke(1.25.dp, presenceColor(stateKey)) else null,
                    modifier = Modifier
                        .weight(1f)
                        .clip(RoundedCornerShape(999.dp))
                        .clickable {
                            onEvent(
                                HostEvent.SetOnlineStatus(
                                    onlineState = stateKey,
                                    statusText = payload.statusText,
                                    statusEmoji = payload.statusEmoji,
                                ),
                            )
                        },
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 6.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.Center,
                    ) {
                        Box(
                            modifier = Modifier
                                .size(7.dp)
                                .clip(CircleShape)
                                .background(presenceColor(stateKey)),
                        )
                        Spacer(modifier = Modifier.width(4.dp))
                        Text(
                            text = label,
                            fontSize = 11.sp,
                            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                            maxLines = 1,
                        )
                    }
                }
            }
        }

        SheetSectionHeader("Custom status")
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(16.dp))
                .background(MaterialTheme.colorScheme.onSurface.copy(alpha = 0.06f))
                .padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                OutlinedTextField(
                    value = statusEmojiDraft,
                    onValueChange = { statusEmojiDraft = it.take(8) },
                    placeholder = { Text("😊") },
                    singleLine = true,
                    shape = RoundedCornerShape(12.dp),
                    modifier = Modifier.width(64.dp),
                )
                OutlinedTextField(
                    value = statusTextDraft,
                    onValueChange = { statusTextDraft = it.take(120) },
                    placeholder = { Text("What's your status?") },
                    singleLine = true,
                    shape = RoundedCornerShape(12.dp),
                    modifier = Modifier.weight(1f),
                )
            }
            if (statusDirty || statusDisplay.isNotEmpty() || statusTextDraft.isNotEmpty() || statusEmojiDraft.isNotEmpty()) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    if (statusDirty) {
                        Box(
                            modifier = Modifier
                                .clip(CircleShape)
                                .background(MaterialTheme.colorScheme.primary)
                                .clickable {
                                    onEvent(
                                        HostEvent.SetOnlineStatus(
                                            onlineState = payload.onlineState,
                                            statusText = statusTextDraft.trim(),
                                            statusEmoji = statusEmojiDraft.trim(),
                                        ),
                                    )
                                }
                                .padding(horizontal = 14.dp, vertical = 7.dp),
                        ) {
                            Text(
                                text = "Save status",
                                style = MaterialTheme.typography.labelMedium,
                                fontWeight = FontWeight.SemiBold,
                                color = MaterialTheme.colorScheme.onPrimary,
                            )
                        }
                    }
                    if (statusDisplay.isNotEmpty() || statusTextDraft.isNotEmpty() || statusEmojiDraft.isNotEmpty()) {
                        Text(
                            text = "Clear",
                            style = MaterialTheme.typography.labelMedium,
                            fontWeight = FontWeight.SemiBold,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier
                                .clip(CircleShape)
                                .clickable {
                                    statusEmojiDraft = ""
                                    statusTextDraft = ""
                                    onEvent(
                                        HostEvent.SetOnlineStatus(
                                            onlineState = payload.onlineState,
                                            statusText = "",
                                            statusEmoji = "",
                                        ),
                                    )
                                }
                                .padding(horizontal = 6.dp, vertical = 6.dp),
                        )
                    }
                }
            }
        }

        SheetSectionHeader("Account")
        SheetGroup {
            if (payload.canEdit) {
                SheetNavRow(
                    iconRes = R.drawable.ic_phosphor_pencil_simple,
                    title = "Edit profile",
                    onClick = { onAction(SheetAction.OpenEditProfile) },
                )
                SheetRowDivider()
            }
            SheetNavRow(
                iconRes = R.drawable.ic_phosphor_sparkle,
                title = "Switch to demo space",
                onClick = { onAction(SheetAction.SwitchToDemo) },
            )
            SheetRowDivider()
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clickable { showConnectionDetails = !showConnectionDetails }
                    .padding(horizontal = 14.dp, vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(modifier = Modifier.width(22.dp), contentAlignment = Alignment.Center) {
                    Icon(
                        painter = painterResource(R.drawable.ic_phosphor_link),
                        contentDescription = null,
                        tint = MaterialTheme.colorScheme.primary,
                        modifier = Modifier.size(18.dp),
                    )
                }
                Spacer(modifier = Modifier.width(12.dp))
                Text(
                    text = "Connection details",
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.Medium,
                    modifier = Modifier.weight(1f),
                )
                Icon(
                    painter = painterResource(
                        if (showConnectionDetails) R.drawable.ic_phosphor_caret_down
                        else R.drawable.ic_phosphor_caret_right,
                    ),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(13.dp),
                )
            }
            AnimatedVisibility(visible = showConnectionDetails) {
                Column {
                    SheetRowDivider()
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 14.dp, vertical = 12.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Text(
                            text = "Auth: ${payload.authMethodLabel}",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Text(
                            text = "DID: ${payload.did}",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.clickable {
                                onAction(SheetAction.CopyText(text = payload.did))
                            },
                        )
                        Text(
                            text = "PDS: ${payload.pdsUrl}",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Text(
                            text = "AppView: ${payload.appviewUrl}",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
        }

        Spacer(modifier = Modifier.height(20.dp))
        SheetDestructiveRow(
            title = "Sign out",
            onClick = { confirmSignOut = true },
        )
    }
}

@Composable
fun EditProfileSheetContent(
    payload: SheetPayload.EditProfile,
    pickedAvatarPath: String?,
    onPickAvatar: () -> Unit,
    onClearPickedAvatar: () -> Unit,
    onEvent: (HostEvent) -> Unit,
    onCancel: () -> Unit,
    modifier: Modifier = Modifier,
) {
    var displayName by remember(payload.handle) { mutableStateOf(payload.displayName) }
    var pronouns by remember(payload.handle) { mutableStateOf(payload.pronouns) }
    var description by remember(payload.handle) { mutableStateOf(payload.description) }
    var onlineState by remember(payload.handle) { mutableStateOf(payload.onlineState) }
    var statusEmoji by remember(payload.handle) { mutableStateOf(payload.statusEmoji) }
    var statusText by remember(payload.handle) { mutableStateOf(payload.statusText) }
    var accentColor by remember(payload.handle) { mutableStateOf(payload.accentColor) }
    var bannerColor by remember(payload.handle) { mutableStateOf(payload.bannerColor) }
    var syncBluesky by remember(payload.handle) { mutableStateOf(payload.syncBluesky) }
    var clearAvatar by remember(payload.handle) { mutableStateOf(false) }

    LaunchedEffect(pickedAvatarPath) {
        if (pickedAvatarPath != null) {
            clearAvatar = false
        }
    }

    val effectiveAccent = parseHexColorOrNull(accentColor) ?: MaterialTheme.colorScheme.primary
    val effectiveBanner = parseHexColorOrNull(bannerColor) ?: effectiveAccent.copy(alpha = 0.85f)
    val effectiveAvatarPath = when {
        clearAvatar -> null
        pickedAvatarPath != null -> pickedAvatarPath
        else -> payload.avatarLocalPath
    }
    val effectiveAvatarUrl = if (clearAvatar || pickedAvatarPath != null) null else payload.avatarUrl

    Column(modifier = modifier.fillMaxWidth()) {
        // Fixed compact header
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(bottom = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = "Edit Profile",
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.Bold,
            )
            Text(
                text = "@${payload.handle}",
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }

        // Scrollable form body
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f, fill = false)
                .verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(9.dp),
        ) {
            // Live banner preview + 66dp avatar with camera badge
            Box(modifier = Modifier.fillMaxWidth()) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(60.dp)
                        .clip(RoundedCornerShape(14.dp))
                        .background(effectiveBanner),
                )
                Row(
                    modifier = Modifier
                        .padding(start = 12.dp, top = 28.dp, end = 8.dp)
                        .fillMaxWidth(),
                    verticalAlignment = Alignment.Bottom,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Box(
                        modifier = Modifier
                            .size(66.dp)
                            .clickable(enabled = !payload.isSaving, onClick = onPickAvatar),
                    ) {
                        Box(
                            modifier = Modifier
                                .size(64.dp)
                                .clip(CircleShape)
                                .background(MaterialTheme.colorScheme.surfaceContainerLow)
                                .padding(3.dp),
                        ) {
                            ColaAvatar(
                                displayName = displayName.ifBlank { payload.handle },
                                initials = avatarInitialsFromName(displayName.ifBlank { payload.handle }),
                                avatarUrl = effectiveAvatarUrl,
                                localPath = effectiveAvatarPath,
                                shape = CircleShape,
                                backgroundColor = effectiveAccent,
                                fontSize = 20.sp,
                                modifier = Modifier.size(58.dp),
                            )
                        }
                        Surface(
                            shape = CircleShape,
                            color = MaterialTheme.colorScheme.primary,
                            contentColor = MaterialTheme.colorScheme.onPrimary,
                            modifier = Modifier
                                .size(24.dp)
                                .align(Alignment.BottomEnd)
                                .border(2.dp, MaterialTheme.colorScheme.surfaceContainerLow, CircleShape),
                        ) {
                            Box(contentAlignment = Alignment.Center) {
                                Icon(
                                    painter = painterResource(R.drawable.ic_phosphor_camera),
                                    contentDescription = "Change avatar",
                                    modifier = Modifier.size(12.dp),
                                )
                            }
                        }
                    }

                    if (effectiveAvatarPath != null || effectiveAvatarUrl != null) {
                        TextButton(
                            enabled = !payload.isSaving,
                            onClick = {
                                clearAvatar = true
                                onClearPickedAvatar()
                            },
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                        ) {
                            Text("Remove Avatar", color = MaterialTheme.colorScheme.error)
                        }
                    }
                }
            }

            OutlinedTextField(
                value = displayName,
                onValueChange = { if (it.length <= 64) displayName = it },
                label = { Text("Display Name (${displayName.length}/64)") },
                singleLine = true,
                enabled = !payload.isSaving,
                modifier = Modifier.fillMaxWidth(),
            )

            OutlinedTextField(
                value = pronouns,
                onValueChange = { if (it.length <= 64) pronouns = it },
                label = { Text("Pronouns") },
                placeholder = { Text("they/them, she/her, he/him…") },
                singleLine = true,
                enabled = !payload.isSaving,
                modifier = Modifier.fillMaxWidth(),
            )

            OutlinedTextField(
                value = description,
                onValueChange = { if (it.length <= 256) description = it },
                label = { Text("Bio (${description.length}/256)") },
                minLines = 1,
                maxLines = 3,
                enabled = !payload.isSaving,
                modifier = Modifier.fillMaxWidth(),
            )

            // Presence selector
            Text(
                text = "Presence",
                style = MaterialTheme.typography.labelLarge,
                fontWeight = FontWeight.SemiBold,
            )
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                PRESENCE_OPTIONS.forEach { (stateKey, label) ->
                    val selected = onlineState.equals(stateKey, ignoreCase = true)
                    Surface(
                        shape = RoundedCornerShape(999.dp),
                        color = if (selected) {
                            presenceColor(stateKey).copy(alpha = 0.2f)
                        } else {
                            MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.55f)
                        },
                        border = if (selected) {
                            BorderStroke(1.25.dp, presenceColor(stateKey))
                        } else {
                            BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.4f))
                        },
                        modifier = Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(999.dp))
                            .clickable(enabled = !payload.isSaving) { onlineState = stateKey },
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 6.dp, vertical = 7.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.Center,
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(7.dp)
                                    .clip(CircleShape)
                                    .background(presenceColor(stateKey)),
                            )
                            Spacer(modifier = Modifier.width(4.dp))
                            Text(
                                text = label,
                                fontSize = 11.sp,
                                fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                                maxLines = 1,
                            )
                        }
                    }
                }
            }

            // Custom status row
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                OutlinedTextField(
                    value = statusEmoji,
                    onValueChange = { if (it.length <= 8) statusEmoji = it },
                    label = { Text("Emoji") },
                    singleLine = true,
                    enabled = !payload.isSaving,
                    modifier = Modifier.width(80.dp),
                )
                OutlinedTextField(
                    value = statusText,
                    onValueChange = { if (it.length <= 64) statusText = it },
                    label = { Text("Custom Status") },
                    placeholder = { Text("What are you up to?") },
                    singleLine = true,
                    enabled = !payload.isSaving,
                    modifier = Modifier.weight(1f),
                )
            }

            ColorSwatchRow(
                title = "Accent Color",
                swatches = ACCENT_SWATCHES,
                selectedHex = accentColor,
                enabled = !payload.isSaving,
                onSelect = { accentColor = it },
            )

            ColorSwatchRow(
                title = "Banner Color",
                swatches = BANNER_SWATCHES,
                selectedHex = bannerColor,
                enabled = !payload.isSaving,
                onSelect = { bannerColor = it },
            )

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(vertical = 2.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = "Sync with Bluesky",
                        style = MaterialTheme.typography.bodyMedium,
                        fontWeight = FontWeight.Medium,
                    )
                    Text(
                        text = "Mirror display name, bio, and avatar updates.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Switch(
                    checked = syncBluesky,
                    enabled = !payload.isSaving,
                    onCheckedChange = { syncBluesky = it },
                )
            }

            payload.error?.let { err ->
                Surface(
                    shape = RoundedCornerShape(10.dp),
                    color = MaterialTheme.colorScheme.errorContainer,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        text = err,
                        color = MaterialTheme.colorScheme.onErrorContainer,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.padding(10.dp),
                    )
                }
            }
        }

        // Pinned footer outside the scroll area so Cancel / Save Changes are never clipped.
        HorizontalDivider(
            color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f),
            modifier = Modifier.padding(vertical = 8.dp),
        )
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            OutlinedButton(
                onClick = onCancel,
                enabled = !payload.isSaving,
                modifier = Modifier.weight(1f),
            ) {
                Text("Cancel")
            }
            Button(
                enabled = !payload.isSaving,
                onClick = {
                    onEvent(
                        HostEvent.SaveProfile(
                            displayName = displayName.trim(),
                            description = description.trim(),
                            pronouns = pronouns.trim(),
                            syncBluesky = syncBluesky,
                            accentColor = accentColor,
                            bannerColor = bannerColor,
                            avatarLocalPath = if (clearAvatar) null else pickedAvatarPath,
                            clearAvatar = clearAvatar,
                            onlineState = onlineState,
                            statusText = statusText.trim(),
                            statusEmoji = statusEmoji.trim(),
                        ),
                    )
                    onClearPickedAvatar()
                },
                modifier = Modifier.weight(1f),
            ) {
                if (payload.isSaving) {
                    CircularProgressIndicator(
                        strokeWidth = 2.dp,
                        color = MaterialTheme.colorScheme.onPrimary,
                        modifier = Modifier.size(16.dp),
                    )
                    Spacer(modifier = Modifier.width(8.dp))
                    Text("Saving…")
                } else {
                    Text("Save Changes")
                }
            }
        }
    }
}

@Composable
private fun ColorSwatchRow(
    title: String,
    swatches: List<String>,
    selectedHex: String?,
    enabled: Boolean,
    onSelect: (String?) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text(
            text = title,
            style = MaterialTheme.typography.labelLarge,
            fontWeight = FontWeight.SemiBold,
        )
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            val isNone = selectedHex.isNullOrBlank()
            Box(
                modifier = Modifier
                    .size(32.dp)
                    .clip(CircleShape)
                    .background(MaterialTheme.colorScheme.surfaceVariant)
                    .border(
                        width = if (isNone) 2.dp else 1.dp,
                        color = if (isNone) {
                            MaterialTheme.colorScheme.primary
                        } else {
                            MaterialTheme.colorScheme.outlineVariant
                        },
                        shape = CircleShape,
                    )
                    .clickable(enabled = enabled) { onSelect(null) },
                contentAlignment = Alignment.Center,
            ) {
                if (isNone) {
                    Icon(
                        painter = painterResource(R.drawable.ic_phosphor_check),
                        contentDescription = "Default",
                        tint = MaterialTheme.colorScheme.onSurface,
                        modifier = Modifier.size(14.dp),
                    )
                } else {
                    Text(
                        text = "–",
                        fontSize = 14.sp,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }

            swatches.forEach { hex ->
                val color = parseHexColorOrNull(hex) ?: MaterialTheme.colorScheme.primary
                val selected = selectedHex.equals(hex, ignoreCase = true)
                Box(
                    modifier = Modifier
                        .size(32.dp)
                        .clip(CircleShape)
                        .background(color)
                        .border(
                            width = if (selected) 2.5.dp else 1.dp,
                            color = if (selected) {
                                MaterialTheme.colorScheme.onSurface
                            } else {
                                Color.White.copy(alpha = 0.25f)
                            },
                            shape = CircleShape,
                        )
                        .clickable(enabled = enabled) { onSelect(hex) },
                    contentAlignment = Alignment.Center,
                ) {
                    if (selected) {
                        Icon(
                            painter = painterResource(R.drawable.ic_phosphor_check),
                            contentDescription = "Selected $hex",
                            tint = if (isLightColor(color)) Color(0xFF1E1F22) else Color.White,
                            modifier = Modifier.size(15.dp),
                        )
                    }
                }
            }
        }
    }
}

@Composable
fun EmojiPackSheetContent(
    payload: SheetPayload.EmojiPack,
    onAction: (SheetAction) -> Unit,
    modifier: Modifier = Modifier,
) {
    var selectedEmoji by remember(payload.packUri, payload.focusedEmoji) {
        mutableStateOf(payload.focusedEmoji)
    }
    val shortOwner = if (payload.ownerDid.length > 26) {
        payload.ownerDid.take(18) + "…" + payload.ownerDid.takeLast(6)
    } else {
        payload.ownerDid
    }

    Column(modifier = modifier.fillMaxWidth()) {
        // Optional Discord-style Emoji Spotlight when opened by tapping an inline Bluemoji.
        payload.focusedEmoji?.let { spotlight ->
            Surface(
                shape = RoundedCornerShape(16.dp),
                color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.65f),
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.45f)),
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(bottom = 12.dp),
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    ColaEmojiImage(
                        shortcode = spotlight.shortcode,
                        imageUrl = spotlight.imageUrl,
                        localPath = spotlight.imageLocalPath,
                        size = 52.dp,
                    )
                    Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(
                            text = spotlight.shortcode,
                            style = MaterialTheme.typography.titleMedium,
                            fontWeight = FontWeight.Bold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = "From ${payload.name.ifBlank { "Bluemoji Pack" }}",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    Button(
                        onClick = {
                            onAction(SheetAction.InsertEmojiIntoComposer(shortcode = spotlight.shortcode))
                        },
                        contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 14.dp, vertical = 6.dp),
                    ) {
                        Text("Use")
                    }
                }
            }
        }

        // Pinned header
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(bottom = 10.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = payload.name.ifBlank { "Bluemoji Pack" },
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                Spacer(modifier = Modifier.width(8.dp))
                Surface(
                    shape = RoundedCornerShape(999.dp),
                    color = MaterialTheme.colorScheme.secondaryContainer,
                ) {
                    Text(
                        text = if (payload.isLoading) "Loading…" else "${payload.emojis.size} emojis",
                        style = MaterialTheme.typography.labelSmall,
                        fontWeight = FontWeight.SemiBold,
                        color = MaterialTheme.colorScheme.onSecondaryContainer,
                        modifier = Modifier.padding(horizontal = 9.dp, vertical = 4.dp),
                    )
                }
            }
            if (payload.description.isNotBlank()) {
                Text(
                    text = payload.description,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Text(
                text = "By $shortOwner",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.8f),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }

        // Clean Discord-style 6-column dense emoji grid (lazily composed).
        when {
            payload.isLoading -> {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(vertical = 36.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    CircularProgressIndicator(strokeWidth = 2.5.dp, modifier = Modifier.size(28.dp))
                }
            }

            payload.error != null && payload.emojis.isEmpty() -> {
                Surface(
                    shape = RoundedCornerShape(12.dp),
                    color = MaterialTheme.colorScheme.errorContainer,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        text = payload.error,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onErrorContainer,
                        modifier = Modifier.padding(12.dp),
                    )
                }
            }

            else -> {
                val loadedOnly = remember(payload.emojis) {
                    payload.emojis.filter { !it.imageLocalPath.isNullOrBlank() }
                }
                val displayed = remember(payload.emojis, loadedOnly) {
                    if (loadedOnly.isNotEmpty()) loadedOnly.take(72) else payload.emojis.take(48)
                }
                val rows = remember(displayed) { displayed.chunked(6) }
                LazyColumn(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(max = 380.dp)
                        .weight(1f, fill = false),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    itemsIndexed(rows, key = { idx, _ -> "pack_sheet_row:$idx" }) { _, rowItems ->
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            rowItems.forEach { em ->
                                val isSelected = selectedEmoji?.uri == em.uri
                                Surface(
                                    shape = RoundedCornerShape(12.dp),
                                    color = if (isSelected) {
                                        MaterialTheme.colorScheme.primary.copy(alpha = 0.22f)
                                    } else {
                                        MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.52f)
                                    },
                                    border = if (isSelected) {
                                        BorderStroke(1.5.dp, MaterialTheme.colorScheme.primary)
                                    } else {
                                        null
                                    },
                                    modifier = Modifier
                                        .weight(1f)
                                        .height(50.dp)
                                        .clip(RoundedCornerShape(12.dp))
                                        .clickable { selectedEmoji = em },
                                ) {
                                    Box(contentAlignment = Alignment.Center) {
                                        ColaEmojiImage(
                                            shortcode = em.shortcode,
                                            imageUrl = em.imageUrl,
                                            localPath = em.imageLocalPath,
                                            size = 38.dp,
                                        )
                                    }
                                }
                            }
                            repeat(6 - rowItems.size) {
                                Spacer(modifier = Modifier.weight(1f))
                            }
                        }
                    }
                    if (payload.emojis.size > displayed.size) {
                        item(key = "pack_sheet_more") {
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(top = 6.dp, bottom = 8.dp),
                                contentAlignment = Alignment.Center,
                            ) {
                                Text(
                                    text = "+${payload.emojis.size - displayed.size} more in pack",
                                    style = MaterialTheme.typography.labelSmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                    }
                }
            }
        }

        // Selected emoji preview/insert strip (only shown when an emoji is tapped or focused).
        selectedEmoji?.takeIf { payload.focusedEmoji?.uri != it.uri }?.let { sel ->
            Surface(
                shape = RoundedCornerShape(12.dp),
                color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.72f),
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 8.dp),
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 10.dp, vertical = 7.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    ColaEmojiImage(
                        shortcode = sel.shortcode,
                        imageUrl = sel.imageUrl,
                        localPath = sel.imageLocalPath,
                        size = 28.dp,
                    )
                    Text(
                        text = sel.shortcode,
                        style = MaterialTheme.typography.bodyMedium,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                    Button(
                        onClick = {
                            onAction(SheetAction.InsertEmojiIntoComposer(shortcode = sel.shortcode))
                        },
                        contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 12.dp, vertical = 4.dp),
                    ) {
                        Text("Insert")
                    }
                }
            }
        }

        // Pinned footer
        HorizontalDivider(
            color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f),
            modifier = Modifier.padding(vertical = 8.dp),
        )
        if (payload.error != null && payload.emojis.isNotEmpty()) {
            Surface(
                shape = RoundedCornerShape(10.dp),
                color = MaterialTheme.colorScheme.errorContainer,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(bottom = 8.dp),
            ) {
                Text(
                    text = payload.error,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onErrorContainer,
                    modifier = Modifier.padding(10.dp),
                )
            }
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Button(
                enabled = !payload.isLoading && !payload.isUpdating,
                onClick = { onAction(SheetAction.ToggleFollowEmojiPack(packUri = payload.packUri)) },
                modifier = Modifier.weight(1f),
            ) {
                if (payload.isUpdating) {
                    CircularProgressIndicator(
                        strokeWidth = 2.dp,
                        color = MaterialTheme.colorScheme.onPrimary,
                        modifier = Modifier.size(16.dp),
                    )
                    Spacer(modifier = Modifier.width(8.dp))
                    Text("Updating…")
                } else {
                    Text(if (payload.isFollowed) "Following" else "Follow Pack")
                }
            }
            OutlinedButton(
                onClick = {
                    val web = payload.webUrl
                    if (!web.isNullOrBlank()) {
                        onAction(SheetAction.OpenExternalUrl(url = web))
                    } else {
                        onAction(SheetAction.Close)
                    }
                },
                modifier = Modifier.weight(1f),
            ) {
                Text(if (!payload.webUrl.isNullOrBlank()) "Open Web" else "Close")
            }
        }
    }
}

@Composable
fun MessageReactionsSheetContent(
    payload: SheetPayload.MessageReactions,
    onEvent: (HostEvent) -> Unit = {},
    modifier: Modifier = Modifier,
) {
    val groups = payload.reactions
    var selectedEmoji by remember(payload.messageId, payload.initialEmoji, groups) {
        mutableStateOf(
            payload.initialEmoji?.takeIf { e -> groups.any { it.emoji == e } }
                ?: groups.firstOrNull()?.emoji,
        )
    }
    val activeGroup = groups.find { it.emoji == selectedEmoji } ?: groups.firstOrNull()

    Column(
        modifier = modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = "Reactions",
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.Bold,
            )
            if (payload.isLoading) {
                CircularProgressIndicator(
                    strokeWidth = 2.dp,
                    modifier = Modifier.size(18.dp),
                )
            }
        }

        if (groups.isEmpty()) {
            Text(
                text = if (payload.isLoading) "Loading reactions…" else "No reactions yet",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(vertical = 12.dp),
            )
        } else {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                groups.forEach { group ->
                    val isSelected = group.emoji == activeGroup?.emoji
                    val isCustom = group.customEmojiUri != null ||
                        (group.emoji.startsWith(":") && group.emoji.endsWith(":"))
                    Surface(
                        shape = RoundedCornerShape(999.dp),
                        color = if (isSelected) {
                            MaterialTheme.colorScheme.primaryContainer
                        } else {
                            MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.7f)
                        },
                        border = BorderStroke(
                            if (isSelected) 1.5.dp else 1.dp,
                            if (isSelected) {
                                MaterialTheme.colorScheme.primary
                            } else {
                                MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f)
                            },
                        ),
                        modifier = Modifier
                            .clip(RoundedCornerShape(999.dp))
                            .clickable { selectedEmoji = group.emoji },
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 7.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(5.dp),
                        ) {
                            if (isCustom) {
                                ColaEmojiImage(
                                    shortcode = group.emoji,
                                    imageUrl = group.customEmojiUrl,
                                    localPath = group.customEmojiLocalPath,
                                    size = 18.dp,
                                )
                            } else {
                                Text(text = group.emoji, fontSize = 15.sp)
                            }
                            Text(
                                text = "${group.count}",
                                style = MaterialTheme.typography.labelLarge,
                                fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Medium,
                                color = if (isSelected) {
                                    MaterialTheme.colorScheme.onPrimaryContainer
                                } else {
                                    MaterialTheme.colorScheme.onSurface
                                },
                            )
                        }
                    }
                }
            }

            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(max = 320.dp)
                    .verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                val reactors = activeGroup?.reactors.orEmpty()
                if (reactors.isEmpty()) {
                    Text(
                        text = if (payload.isLoading) "Loading…" else "No reactor details available",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                } else {
                    reactors.forEach { reactor ->
                        val isClickable = reactor.bridgedService == null && reactor.did.isNotBlank()
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(8.dp))
                                .then(
                                    if (isClickable) {
                                        Modifier.clickable { onEvent(HostEvent.OpenUserProfile(did = reactor.did)) }
                                    } else {
                                        Modifier
                                    },
                                )
                                .padding(vertical = 2.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            ColaAvatar(
                                displayName = reactor.displayName,
                                initials = reactor.initials,
                                avatarUrl = reactor.avatarUrl,
                                localPath = reactor.avatarLocalPath,
                                shape = CircleShape,
                                backgroundColor = Color(0xFF000000L or reactor.avatarColor),
                                fontSize = 13.sp,
                                modifier = Modifier.size(34.dp),
                            )
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = reactor.displayName,
                                    style = MaterialTheme.typography.bodyMedium,
                                    fontWeight = FontWeight.Medium,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                val subtitle = reactor.bridgedService ?: reactor.handle.takeIf { it.isNotBlank() }?.let { "@$it" }
                                if (subtitle != null) {
                                    Text(
                                        text = subtitle,
                                        style = MaterialTheme.typography.labelSmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                            }
                            reactor.bridgedService?.let { service ->
                                Surface(
                                    shape = RoundedCornerShape(6.dp),
                                    color = MaterialTheme.colorScheme.secondaryContainer,
                                ) {
                                    Text(
                                        text = service,
                                        style = MaterialTheme.typography.labelSmall,
                                        color = MaterialTheme.colorScheme.onSecondaryContainer,
                                        modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp),
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

private enum class ChannelInfoTab {
    THREADS,
    MEMBERS,
}

private fun memberPresenceRank(onlineState: String): Int = when (onlineState.lowercase()) {
    "online" -> 0
    "away", "idle" -> 1
    "dnd", "busy" -> 2
    else -> 3
}

@Composable
fun ChannelInfoSheetContent(
    payload: SheetPayload.ChannelInfo,
    channelId: String,
    threads: List<ThreadSummaryModel>,
    members: List<MemberSummaryModel>,
    hasMoreThreads: Boolean = false,
    isLoadingMoreThreads: Boolean = false,
    hasMoreMembers: Boolean = false,
    isLoadingMoreMembers: Boolean = false,
    onEvent: (HostEvent) -> Unit,
    onAction: (SheetAction) -> Unit,
    modifier: Modifier = Modifier,
) {
    val activeThread = payload.thread
    val channelThreads = remember(threads, channelId) {
        threads
            .filter { it.channelId == channelId }
            .sortedWith(
                compareBy<ThreadSummaryModel> { it.isClosed }
                    .thenByDescending { it.following }
                    .thenByDescending { it.hasUnread }
                    .thenByDescending { it.messageCount },
            )
    }
    var selectedTab by remember(channelId) { mutableStateOf(ChannelInfoTab.THREADS) }
    var memberQuery by remember(channelId) { mutableStateOf("") }
    var showNewThreadDialog by remember(channelId) { mutableStateOf(false) }
    var newThreadName by remember(channelId) { mutableStateOf("") }
    var confirmDeleteThread by remember(activeThread?.id) { mutableStateOf(false) }

    val sortedMembers = remember(members, memberQuery) {
        val q = memberQuery.trim().lowercase()
        members
            .filter {
                q.isEmpty() ||
                    it.displayName.lowercase().contains(q) ||
                    it.handle.lowercase().contains(q)
            }
            .sortedWith(
                compareBy<MemberSummaryModel> { memberPresenceRank(it.onlineState) }
                    .thenBy { it.displayName.lowercase() },
            )
    }

    if (showNewThreadDialog) {
        AlertDialog(
            onDismissRequest = { showNewThreadDialog = false },
            title = { Text("New Thread") },
            text = {
                OutlinedTextField(
                    value = newThreadName,
                    onValueChange = { newThreadName = it.take(128) },
                    label = { Text("Thread name") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
            },
            confirmButton = {
                Button(
                    onClick = {
                        val trimmed = newThreadName.trim()
                        showNewThreadDialog = false
                        newThreadName = ""
                        onEvent(
                            HostEvent.CreateThread(
                                channelId = channelId,
                                name = trimmed,
                                anchorMessageId = null,
                            ),
                        )
                    },
                ) {
                    Text("Create")
                }
            },
            dismissButton = {
                TextButton(onClick = { showNewThreadDialog = false }) {
                    Text("Cancel")
                }
            },
        )
    }

    if (confirmDeleteThread && activeThread != null) {
        AlertDialog(
            onDismissRequest = { confirmDeleteThread = false },
            title = { Text("Delete thread?") },
            text = { Text("Messages in this thread will be gone.") },
            confirmButton = {
                Button(
                    onClick = {
                        confirmDeleteThread = false
                        onAction(SheetAction.DeleteThread(threadId = activeThread.id))
                    },
                    colors = ButtonDefaults.buttonColors(
                        containerColor = MaterialTheme.colorScheme.error,
                        contentColor = MaterialTheme.colorScheme.onError,
                    ),
                ) {
                    Text("Delete")
                }
            },
            dismissButton = {
                TextButton(onClick = { confirmDeleteThread = false }) {
                    Text("Cancel")
                }
            },
        )
    }

    Column(
        modifier = modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(
                text = if (activeThread != null) payload.channelName else "#${payload.channelName}",
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.Bold,
            )
            Text(
                text = "${payload.spaceName} · ${payload.memberCount} members",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            if (activeThread != null && (activeThread.isClosed || activeThread.isLocked)) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    modifier = Modifier.padding(top = 4.dp),
                ) {
                    if (activeThread.isClosed) {
                        Surface(
                            shape = RoundedCornerShape(999.dp),
                            color = MaterialTheme.colorScheme.surfaceVariant,
                        ) {
                            Text(
                                text = "Closed",
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp),
                            )
                        }
                    }
                    if (activeThread.isLocked) {
                        Surface(
                            shape = RoundedCornerShape(999.dp),
                            color = MaterialTheme.colorScheme.surfaceVariant,
                        ) {
                            Text(
                                text = "Locked",
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp),
                            )
                        }
                    }
                }
            }
            if (payload.topic.isNotBlank()) {
                Text(
                    text = payload.topic,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(top = 2.dp),
                )
            }
        }

        if (activeThread != null) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                SheetActionTile(
                    iconRes = R.drawable.ic_phosphor_bell_bold,
                    title = if (activeThread.following) "Following" else "Follow",
                    isActive = activeThread.following,
                    onClick = {
                        onAction(SheetAction.ToggleFollowThread(threadId = activeThread.id))
                    },
                    modifier = Modifier.weight(1f),
                )
                if (activeThread.canClose) {
                    SheetActionTile(
                        iconRes = if (activeThread.isClosed) R.drawable.ic_phosphor_arrows_clockwise else R.drawable.ic_phosphor_check,
                        title = if (activeThread.isClosed) "Reopen" else "Close",
                        isActive = activeThread.isClosed,
                        onClick = {
                            onAction(
                                SheetAction.SetThreadClosed(
                                    threadId = activeThread.id,
                                    closed = !activeThread.isClosed,
                                ),
                            )
                        },
                        modifier = Modifier.weight(1f),
                    )
                }
                if (activeThread.canLock) {
                    SheetActionTile(
                        iconRes = if (activeThread.isLocked) R.drawable.ic_phosphor_lock_simple_open else R.drawable.ic_phosphor_lock_simple,
                        title = if (activeThread.isLocked) "Unlock" else "Lock",
                        isActive = activeThread.isLocked,
                        onClick = {
                            onAction(
                                SheetAction.SetThreadLocked(
                                    threadId = activeThread.id,
                                    locked = !activeThread.isLocked,
                                ),
                            )
                        },
                        modifier = Modifier.weight(1f),
                    )
                }
            }
        } else {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                SheetActionTile(
                    iconRes = if (payload.isMuted) R.drawable.ic_phosphor_bell_slash_bold else R.drawable.ic_phosphor_bell_bold,
                    title = if (payload.isMuted) "Muted" else "Mute",
                    isActive = payload.isMuted,
                    onClick = { onAction(SheetAction.ToggleMuteChannel(channelId = channelId)) },
                    modifier = Modifier.weight(1f),
                )
                SheetActionTile(
                    iconRes = R.drawable.ic_phosphor_plus,
                    title = "New thread",
                    onClick = { showNewThreadDialog = true },
                    modifier = Modifier.weight(1f),
                )
            }
        }

        // Segmented tab switcher: Threads / Members
        Surface(
            shape = RoundedCornerShape(12.dp),
            color = MaterialTheme.colorScheme.surfaceContainerHighest.copy(alpha = 0.7f),
            modifier = Modifier.fillMaxWidth(),
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(4.dp),
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                listOf(
                    ChannelInfoTab.THREADS to "Threads (${channelThreads.size})",
                    ChannelInfoTab.MEMBERS to "Members (${members.size})",
                ).forEach { (tab, label) ->
                    val selected = selectedTab == tab
                    Surface(
                        shape = RoundedCornerShape(9.dp),
                        color = if (selected) {
                            MaterialTheme.colorScheme.surface
                        } else {
                            Color.Transparent
                        },
                        tonalElevation = if (selected) 2.dp else 0.dp,
                        modifier = Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(9.dp))
                            .clickable { selectedTab = tab },
                    ) {
                        Box(
                            contentAlignment = Alignment.Center,
                            modifier = Modifier.padding(vertical = 8.dp),
                        ) {
                            Text(
                                text = label,
                                style = MaterialTheme.typography.labelLarge,
                                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                                color = if (selected) {
                                    MaterialTheme.colorScheme.onSurface
                                } else {
                                    MaterialTheme.colorScheme.onSurfaceVariant
                                },
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
            }
        }

        when (selectedTab) {
            ChannelInfoTab.THREADS -> {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(max = 320.dp)
                        .verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    if (channelThreads.isEmpty()) {
                        Text(
                            text = "No threads in this channel yet",
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(vertical = 12.dp),
                        )
                    } else {
                        channelThreads.forEach { t ->
                            val isCurrent = activeThread?.id == t.id
                            Surface(
                                shape = RoundedCornerShape(12.dp),
                                color = if (isCurrent) {
                                    MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.55f)
                                } else {
                                    MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.6f)
                                },
                                border = BorderStroke(
                                    1.dp,
                                    if (isCurrent) {
                                        MaterialTheme.colorScheme.primary.copy(alpha = 0.5f)
                                    } else {
                                        MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)
                                    },
                                ),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(12.dp))
                                    .clickable {
                                        onAction(SheetAction.OpenThread(threadId = t.id))
                                    },
                            ) {
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .padding(horizontal = 12.dp, vertical = 10.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                                ) {
                                    Column(modifier = Modifier.weight(1f)) {
                                        Text(
                                            text = t.name,
                                            style = MaterialTheme.typography.bodyMedium,
                                            fontWeight = FontWeight.SemiBold,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                        val metaParts = buildList {
                                            add(
                                                if (t.messageCount == 1) "1 reply" else "${t.messageCount} replies",
                                            )
                                            if (t.isClosed) add("Closed")
                                            if (t.isLocked) add("Locked")
                                        }
                                        Text(
                                            text = metaParts.joinToString(" · "),
                                            style = MaterialTheme.typography.labelSmall,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                    }
                                    Surface(
                                        shape = RoundedCornerShape(999.dp),
                                        color = if (t.following) {
                                            MaterialTheme.colorScheme.secondaryContainer
                                        } else {
                                            MaterialTheme.colorScheme.surfaceVariant
                                        },
                                        modifier = Modifier
                                            .clip(RoundedCornerShape(999.dp))
                                            .clickable {
                                                onEvent(HostEvent.ToggleFollowThread(threadId = t.id))
                                            },
                                    ) {
                                        Text(
                                            text = if (t.following) "Following" else "Follow",
                                            style = MaterialTheme.typography.labelSmall,
                                            fontWeight = FontWeight.SemiBold,
                                            color = if (t.following) {
                                                MaterialTheme.colorScheme.onSecondaryContainer
                                            } else {
                                                MaterialTheme.colorScheme.onSurfaceVariant
                                            },
                                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 5.dp),
                                        )
                                    }
                                }
                            }
                        }
                    }
                    if (hasMoreThreads || isLoadingMoreThreads) {
                        LaunchedEffect(threads.size, isLoadingMoreThreads) {
                            if (hasMoreThreads && !isLoadingMoreThreads) {
                                onEvent(HostEvent.LoadMoreThreads(channelId = channelId))
                            }
                        }
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(vertical = 8.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            CircularProgressIndicator(
                                strokeWidth = 2.dp,
                                modifier = Modifier.size(20.dp),
                            )
                        }
                    }
                }
            }

            ChannelInfoTab.MEMBERS -> {
                if (members.size > 8) {
                    OutlinedTextField(
                        value = memberQuery,
                        onValueChange = { memberQuery = it },
                        placeholder = { Text("Search members") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }

                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(max = 340.dp)
                        .verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    if (sortedMembers.isEmpty()) {
                        Text(
                            text = if (members.isEmpty()) "No members loaded" else "No matching members",
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(vertical = 12.dp),
                        )
                    } else {
                        sortedMembers.forEach { member ->
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(8.dp))
                                    .clickable { onEvent(HostEvent.OpenUserProfile(did = member.did)) }
                                    .padding(vertical = 2.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(10.dp),
                            ) {
                                Box(modifier = Modifier.size(36.dp)) {
                                    ColaAvatar(
                                        displayName = member.displayName,
                                        initials = member.initials,
                                        avatarUrl = member.avatarUrl,
                                        localPath = member.avatarLocalPath,
                                        shape = CircleShape,
                                        backgroundColor = Color(0xFF000000L or member.avatarColor),
                                        fontSize = 13.sp,
                                        modifier = Modifier.size(34.dp),
                                    )
                                    Box(
                                        modifier = Modifier
                                            .size(11.dp)
                                            .align(Alignment.BottomEnd)
                                            .clip(CircleShape)
                                            .background(MaterialTheme.colorScheme.surfaceContainerLow)
                                            .padding(2.dp)
                                            .clip(CircleShape)
                                            .background(presenceColor(member.onlineState)),
                                    )
                                }
                                Column(modifier = Modifier.weight(1f)) {
                                    Row(
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                                    ) {
                                        Text(
                                            text = member.displayName,
                                            style = MaterialTheme.typography.bodyMedium,
                                            fontWeight = FontWeight.Medium,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                        if (member.isBot) {
                                            Surface(
                                                shape = RoundedCornerShape(4.dp),
                                                color = MaterialTheme.colorScheme.secondaryContainer,
                                            ) {
                                                Text(
                                                    text = "BOT",
                                                    fontSize = 9.sp,
                                                    fontWeight = FontWeight.Bold,
                                                    color = MaterialTheme.colorScheme.onSecondaryContainer,
                                                    modifier = Modifier.padding(horizontal = 4.dp, vertical = 1.dp),
                                                )
                                            }
                                        }
                                    }
                                    Text(
                                        text = "@${member.handle}",
                                        style = MaterialTheme.typography.labelSmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                            }
                        }
                    }
                    if (hasMoreMembers || isLoadingMoreMembers) {
                        LaunchedEffect(members.size, isLoadingMoreMembers) {
                            if (hasMoreMembers && !isLoadingMoreMembers) {
                                onEvent(HostEvent.LoadMoreMembers)
                            }
                        }
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(vertical = 8.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            CircularProgressIndicator(
                                strokeWidth = 2.dp,
                                modifier = Modifier.size(20.dp),
                            )
                        }
                    }
                }
            }
        }

        if (activeThread != null && activeThread.canDelete) {
            SheetDestructiveRow(
                title = "Delete thread",
                onClick = { confirmDeleteThread = true },
            )
        }
    }
}

@Composable
fun UserProfileSheetContent(
    payload: SheetPayload.UserProfile,
    onAction: (SheetAction) -> Unit,
    onEvent: ((HostEvent) -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    var selectedRoles by remember(payload.did, payload.memberRoles) { mutableStateOf(payload.memberRoles.toSet()) }
    var showKickDialog by remember { mutableStateOf(false) }
    var kickReason by remember { mutableStateOf("") }
    var showBanDialog by remember { mutableStateOf(false) }
    var banReason by remember { mutableStateOf("") }
    var banHideMessages by remember { mutableStateOf("") }

    if (showKickDialog && payload.spaceId != null && onEvent != null) {
        AlertDialog(
            onDismissRequest = { showKickDialog = false },
            title = { Text("Kick ${payload.displayName}?") },
            text = {
                OutlinedTextField(
                    value = kickReason,
                    onValueChange = { kickReason = it },
                    label = { Text("Reason (optional)") },
                )
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        onEvent(HostEvent.KickMember(payload.spaceId, payload.did, kickReason.trim().ifEmpty { null }))
                        showKickDialog = false
                    },
                    colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error),
                ) { Text("Kick") }
            },
            dismissButton = {
                TextButton(onClick = { showKickDialog = false }) { Text("Cancel") }
            },
        )
    }

    if (showBanDialog && payload.spaceId != null && onEvent != null) {
        AlertDialog(
            onDismissRequest = { showBanDialog = false },
            title = { Text("Ban ${payload.displayName}?") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(
                        value = banReason,
                        onValueChange = { banReason = it },
                        label = { Text("Reason (optional)") },
                    )
                    Text("Hide recent messages", style = MaterialTheme.typography.labelMedium)
                    Row(
                        modifier = Modifier.horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        listOf("" to "None", "lastHour" to "1h", "lastDay" to "1d", "lastWeek" to "1w", "all" to "All")
                            .forEach { (value, label) ->
                                FilterChip(
                                    selected = banHideMessages == value,
                                    onClick = { banHideMessages = value },
                                    label = { Text(label) },
                                )
                            }
                    }
                }
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        onEvent(
                            HostEvent.BanMember(
                                payload.spaceId,
                                payload.did,
                                banReason.trim().ifEmpty { null },
                                banHideMessages.ifEmpty { null },
                            ),
                        )
                        showBanDialog = false
                    },
                    colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error),
                ) { Text("Ban") }
            },
            dismissButton = {
                TextButton(onClick = { showBanDialog = false }) { Text("Cancel") }
            },
        )
    }
    val bannerColor = parseHexColorOrNull(payload.bannerColor)
        ?: MaterialTheme.colorScheme.primaryContainer
    val accentColor = parseHexColorOrNull(payload.accentColor)
        ?: MaterialTheme.colorScheme.primary
    val customStatus = listOf(payload.statusEmoji.trim(), payload.statusText.trim())
        .filter { it.isNotEmpty() }
        .joinToString(" ")

    Column(
        modifier = modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(72.dp)
                .clip(RoundedCornerShape(14.dp))
                .background(bannerColor),
        )

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .offset(y = (-28).dp)
                .padding(horizontal = 8.dp),
            verticalAlignment = Alignment.Bottom,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Box(modifier = Modifier.size(68.dp)) {
                ColaAvatar(
                    displayName = payload.displayName,
                    initials = avatarInitialsFromName(payload.displayName),
                    avatarUrl = payload.avatarUrl,
                    localPath = payload.avatarLocalPath,
                    shape = CircleShape,
                    backgroundColor = accentColor,
                    fontSize = 22.sp,
                    modifier = Modifier
                        .size(64.dp)
                        .border(3.dp, MaterialTheme.colorScheme.surfaceContainerLow, CircleShape),
                )
                Box(
                    modifier = Modifier
                        .size(18.dp)
                        .align(Alignment.BottomEnd)
                        .clip(CircleShape)
                        .background(MaterialTheme.colorScheme.surfaceContainerLow)
                        .padding(3.dp)
                        .clip(CircleShape)
                        .background(presenceColor(payload.onlineState)),
                )
            }
            if (payload.isLoading) {
                CircularProgressIndicator(
                    strokeWidth = 2.dp,
                    modifier = Modifier
                        .padding(bottom = 8.dp)
                        .size(18.dp),
                )
            }
        }

        Column(
            modifier = Modifier.offset(y = (-22).dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    text = payload.displayName,
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.Bold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (payload.isBot) {
                    Surface(
                        shape = RoundedCornerShape(4.dp),
                        color = MaterialTheme.colorScheme.secondaryContainer,
                    ) {
                        Text(
                            text = "BOT",
                            fontSize = 10.sp,
                            fontWeight = FontWeight.Bold,
                            color = MaterialTheme.colorScheme.onSecondaryContainer,
                            modifier = Modifier.padding(horizontal = 5.dp, vertical = 2.dp),
                        )
                    }
                }
            }

            val handleLine = if (payload.pronouns.isNotBlank()) {
                "@${payload.handle} · ${payload.pronouns}"
            } else {
                "@${payload.handle}"
            }
            Text(
                text = handleLine,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )

            if (customStatus.isNotEmpty()) {
                Surface(
                    shape = RoundedCornerShape(10.dp),
                    color = MaterialTheme.colorScheme.surfaceContainerHigh,
                ) {
                    Text(
                        text = customStatus,
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                    )
                }
            }

            if (payload.description.isNotBlank()) {
                Text(
                    text = payload.description,
                    style = MaterialTheme.typography.bodyMedium,
                    modifier = Modifier.padding(top = 4.dp),
                )
            }

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 10.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                SheetActionTile(
                    iconRes = R.drawable.ic_phosphor_at,
                    title = "Copy handle",
                    onClick = { onAction(SheetAction.CopyText(text = "@${payload.handle}")) },
                    modifier = Modifier.weight(1f),
                )
                SheetActionTile(
                    iconRes = R.drawable.ic_phosphor_copy,
                    title = "Copy DID",
                    onClick = { onAction(SheetAction.CopyText(text = payload.did)) },
                    modifier = Modifier.weight(1f),
                )
            }

            if (payload.spaceId != null && onEvent != null && (payload.canManageRoles || payload.canKick || payload.canBan)) {
                val editableRoles = payload.spaceRoles.filter { !it.protected && !it.isDefault }
                val rolesDirty = selectedRoles != payload.memberRoles.toSet()

                if (payload.canManageRoles && editableRoles.isNotEmpty()) {
                    SheetSectionHeader("Roles")
                    SheetGroup {
                        editableRoles.forEachIndexed { idx, role ->
                            val isOn = role.rkey in selectedRoles
                            SheetItemRow(
                                title = role.name,
                                onClick = {
                                    selectedRoles = if (isOn) selectedRoles - role.rkey else selectedRoles + role.rkey
                                },
                                leading = {
                                    Box(
                                        modifier = Modifier
                                            .size(10.dp)
                                            .clip(CircleShape)
                                            .background(parseHexColorOrNull(role.color) ?: MaterialTheme.colorScheme.primary),
                                    )
                                },
                                trailing = if (isOn) {
                                    {
                                        Icon(
                                            painter = painterResource(R.drawable.ic_phosphor_check),
                                            contentDescription = "Assigned",
                                            tint = MaterialTheme.colorScheme.primary,
                                            modifier = Modifier.size(16.dp),
                                        )
                                    }
                                } else {
                                    null
                                },
                            )
                            if (idx < editableRoles.lastIndex) SheetRowDivider()
                        }
                    }
                    if (rolesDirty) {
                        Spacer(modifier = Modifier.height(6.dp))
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(CircleShape)
                                .background(MaterialTheme.colorScheme.primary)
                                .clickable {
                                    val defaultKeys = payload.spaceRoles.filter { it.isDefault }.map { it.rkey }
                                    onEvent(
                                        HostEvent.SetMemberRoles(
                                            payload.spaceId,
                                            payload.did,
                                            (selectedRoles + defaultKeys).toList(),
                                        ),
                                    )
                                }
                                .padding(vertical = 10.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text(
                                text = "Save roles",
                                style = MaterialTheme.typography.labelLarge,
                                fontWeight = FontWeight.SemiBold,
                                color = MaterialTheme.colorScheme.onPrimary,
                            )
                        }
                    }
                }

                if (payload.canKick || payload.canBan) {
                    Spacer(modifier = Modifier.height(14.dp))
                    if (payload.canKick) {
                        SheetDestructiveRow(
                            title = "Kick member",
                            onClick = {
                                kickReason = ""
                                showKickDialog = true
                            },
                        )
                    }
                    if (payload.canBan) {
                        SheetDestructiveRow(
                            title = "Ban member",
                            onClick = {
                                banReason = ""
                                banHideMessages = ""
                                showBanDialog = true
                            },
                        )
                    }
                }
            }
        }
    }
}

@Composable
fun SpaceInfoSheetContent(
    payload: SheetPayload.SpaceInfo,
    onAction: (SheetAction) -> Unit,
    onEvent: ((HostEvent) -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    var confirmLeave by remember(payload.spaceId) { mutableStateOf(false) }

    if (confirmLeave) {
        AlertDialog(
            onDismissRequest = { confirmLeave = false },
            title = { Text("Leave Space?") },
            text = { Text("You will leave ${payload.name}. You can rejoin later with an invite link.") },
            confirmButton = {
                Button(
                    onClick = {
                        confirmLeave = false
                        onAction(SheetAction.LeaveSpace(spaceId = payload.spaceId))
                    },
                    colors = ButtonDefaults.buttonColors(
                        containerColor = MaterialTheme.colorScheme.error,
                        contentColor = MaterialTheme.colorScheme.onError,
                    ),
                ) {
                    Text("Leave")
                }
            },
            dismissButton = {
                TextButton(onClick = { confirmLeave = false }) {
                    Text("Cancel")
                }
            },
        )
    }

    val hasInvite = !payload.inviteUrl.isNullOrBlank()
    val bannerBitmap = rememberColaBitmap(
        remoteUrl = payload.bannerUrl,
        localPath = payload.bannerLocalPath,
        maxDimPx = 1080,
    )
    val bannerFallbackBrush = Brush.linearGradient(
        colors = listOf(
            MaterialTheme.colorScheme.primary,
            lerp(MaterialTheme.colorScheme.primary, Color.Black, 0.45f),
        ),
    )
    val subtitle = buildList {
        if (payload.handle.isNotBlank()) add("@${payload.handle}")
        if (payload.memberCount > 0) add("${payload.memberCount} members")
    }.joinToString(" · ")

    Column(
        modifier = modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState()),
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(104.dp)
                .background(bannerFallbackBrush),
        ) {
            if (bannerBitmap != null) {
                Image(
                    bitmap = bannerBitmap,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.matchParentSize(),
                )
            }
        }

        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp),
        ) {
            Box(
                modifier = Modifier
                    .layout { measurable, constraints ->
                        val placeable = measurable.measure(constraints)
                        val overlapPx = 36.dp.roundToPx()
                        layout(placeable.width, (placeable.height - overlapPx).coerceAtLeast(0)) {
                            placeable.place(0, -overlapPx)
                        }
                    }
                    .background(
                        color = MaterialTheme.colorScheme.surfaceContainerLow,
                        shape = RoundedCornerShape(22.dp),
                    )
                    .padding(4.dp),
            ) {
                ColaAvatar(
                    displayName = payload.name,
                    initials = avatarInitialsFromName(payload.name),
                    avatarUrl = payload.iconUrl,
                    localPath = payload.iconLocalPath,
                    shape = RoundedCornerShape(18.dp),
                    backgroundColor = MaterialTheme.colorScheme.primary,
                    fontSize = 22.sp,
                    modifier = Modifier.size(64.dp),
                )
            }

            Spacer(modifier = Modifier.height(8.dp))
            Text(
                text = payload.name,
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )

            if (subtitle.isNotEmpty()) {
                Spacer(modifier = Modifier.height(2.dp))
                Text(
                    text = subtitle,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }

            if (payload.description.isNotBlank()) {
                Spacer(modifier = Modifier.height(8.dp))
                Text(
                    text = payload.description,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            Spacer(modifier = Modifier.height(18.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                SheetActionTile(
                    iconRes = if (hasInvite) R.drawable.ic_phosphor_check else R.drawable.ic_phosphor_plus,
                    title = if (hasInvite) "Copied" else "Invite",
                    isActive = hasInvite,
                    isLoading = payload.isCreatingInvite,
                    enabled = !payload.isLeaving && !payload.isCreatingInvite,
                    onClick = {
                        val url = payload.inviteUrl
                        if (!url.isNullOrBlank()) {
                            onAction(SheetAction.CopyText(text = url))
                        } else {
                            onAction(SheetAction.CreateSpaceInvite(spaceId = payload.spaceId))
                        }
                    },
                    modifier = Modifier.weight(1f),
                )

                SheetActionTile(
                    iconRes = if (payload.isMuted) R.drawable.ic_phosphor_bell_slash_bold else R.drawable.ic_phosphor_bell_bold,
                    title = if (payload.isMuted) "Muted" else "Mute",
                    isActive = payload.isMuted,
                    enabled = !payload.isLeaving && !payload.isCreatingInvite,
                    onClick = { onAction(SheetAction.ToggleMuteSpace(spaceId = payload.spaceId)) },
                    modifier = Modifier.weight(1f),
                )

                if (payload.canManageSpace && onEvent != null) {
                    SheetActionTile(
                        iconRes = R.drawable.ic_phosphor_gear_six,
                        title = "Manage",
                        enabled = !payload.isLeaving && !payload.isCreatingInvite,
                        onClick = { onEvent(HostEvent.OpenSpaceAdminSheet(spaceId = payload.spaceId)) },
                        modifier = Modifier.weight(1f),
                    )
                }
            }

            AnimatedVisibility(
                visible = hasInvite,
                enter = fadeIn() + expandVertically(),
            ) {
                Column {
                    Spacer(modifier = Modifier.height(8.dp))
                    Surface(
                        shape = RoundedCornerShape(14.dp),
                        color = MaterialTheme.colorScheme.surfaceContainerHigh,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier.padding(start = 12.dp, end = 4.dp, top = 4.dp, bottom = 4.dp),
                        ) {
                            Text(
                                text = payload.inviteUrl.orEmpty(),
                                style = MaterialTheme.typography.bodySmall,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f),
                            )
                            TextButton(
                                onClick = {
                                    payload.inviteUrl?.let { onAction(SheetAction.CopyText(text = it)) }
                                },
                            ) {
                                Text("Copy")
                            }
                        }
                    }
                }
            }

            if (!payload.error.isNullOrBlank()) {
                Spacer(modifier = Modifier.height(8.dp))
                Text(
                    text = payload.error,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.error,
                )
            }

            if (payload.canLeave) {
                Spacer(modifier = Modifier.height(20.dp))
                SheetDestructiveRow(
                    title = if (payload.isLeaving) "Leaving…" else "Leave space",
                    isLoading = payload.isLeaving,
                    enabled = !payload.isLeaving && !payload.isCreatingInvite,
                    onClick = { confirmLeave = true },
                )
            }

            Spacer(modifier = Modifier.height(20.dp))
        }
    }
}
