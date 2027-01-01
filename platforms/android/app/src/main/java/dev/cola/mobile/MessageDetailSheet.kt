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

