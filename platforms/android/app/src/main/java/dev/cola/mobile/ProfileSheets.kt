package dev.cola.mobile

import androidx.compose.foundation.BorderStroke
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
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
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

private val QUICK_REACTIONS = listOf("🔥", "❤️", "👍", "😂", "🎉", "👀", "⚡")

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
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            ColaAvatar(
                displayName = payload.authorName,
                initials = avatarInitialsFromName(payload.authorName),
                avatarUrl = payload.authorAvatarUrl,
                localPath = payload.authorAvatarLocalPath,
                shape = CircleShape,
                backgroundColor = MaterialTheme.colorScheme.primary,
                fontSize = 14.sp,
                modifier = Modifier.size(40.dp),
            )
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = payload.authorName,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.SemiBold,
                )
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Text(
                        text = "@${payload.authorHandle} · ${payload.timestamp}",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (payload.edited) {
                        Surface(
                            shape = RoundedCornerShape(6.dp),
                            color = MaterialTheme.colorScheme.surfaceVariant,
                        ) {
                            Text(
                                text = "(edited)",
                                style = MaterialTheme.typography.labelSmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.padding(horizontal = 5.dp, vertical = 1.dp),
                            )
                        }
                    }
                }
            }
            payload.bridgedSource?.let { src ->
                Surface(
                    shape = RoundedCornerShape(8.dp),
                    color = MaterialTheme.colorScheme.secondaryContainer,
                ) {
                    Text(
                        text = src,
                        style = MaterialTheme.typography.labelSmall,
                        modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp),
                    )
                }
            }
        }

        Box(
            modifier = Modifier
                .fillMaxWidth()
                .heightIn(max = 260.dp)
                .verticalScroll(rememberScrollState()),
        ) {
            Text(text = payload.body, style = MaterialTheme.typography.bodyMedium)
        }

        // Expanded reaction pills highlighting reactions already toggled by the current user.
        val existingCustomReactions = payload.reactions.filter {
            it.customEmojiUri != null || (it.emoji.startsWith(":") && it.emoji.endsWith(":"))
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
                existingCustomReactions.forEach { rx ->
                    val reacted = rx.reactedByMe
                    Surface(
                        shape = RoundedCornerShape(999.dp),
                        color = if (reacted) {
                            MaterialTheme.colorScheme.primaryContainer
                        } else {
                            MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.7f)
                        },
                        border = if (reacted) {
                            BorderStroke(1.5.dp, MaterialTheme.colorScheme.primary)
                        } else {
                            BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f))
                        },
                        modifier = Modifier
                            .clip(RoundedCornerShape(999.dp))
                            .clickable {
                                onAction(
                                    SheetAction.ToggleReaction(
                                        messageId = payload.messageId,
                                        emoji = rx.emoji,
                                    ),
                                )
                            },
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(5.dp),
                        ) {
                            ColaEmojiImage(
                                shortcode = rx.emoji,
                                imageUrl = rx.customEmojiUrl,
                                localPath = rx.customEmojiLocalPath,
                                size = 18.dp,
                            )
                            Text(
                                text = "${rx.count}",
                                fontSize = 13.sp,
                                fontWeight = if (reacted) FontWeight.SemiBold else FontWeight.Medium,
                                color = if (reacted) {
                                    MaterialTheme.colorScheme.onPrimaryContainer
                                } else {
                                    MaterialTheme.colorScheme.onSurface
                                },
                            )
                        }
                    }
                }
                QUICK_REACTIONS.forEach { emoji ->
                    val match = payload.reactions.find { it.emoji == emoji }
                    val reacted = match?.reactedByMe == true
                    val label = if (match != null) "$emoji ${match.count}" else emoji
                    Surface(
                        shape = RoundedCornerShape(999.dp),
                        color = if (reacted) {
                            MaterialTheme.colorScheme.primaryContainer
                        } else {
                            MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.7f)
                        },
                        border = if (reacted) {
                            BorderStroke(1.5.dp, MaterialTheme.colorScheme.primary)
                        } else {
                            BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f))
                        },
                        modifier = Modifier
                            .clip(RoundedCornerShape(999.dp))
                            .clickable {
                                onAction(
                                    SheetAction.ToggleReaction(
                                        messageId = payload.messageId,
                                        emoji = emoji,
                                    ),
                                )
                            },
                    ) {
                        Text(
                            text = label,
                            fontSize = 14.sp,
                            fontWeight = if (reacted) FontWeight.SemiBold else FontWeight.Medium,
                            color = if (reacted) {
                                MaterialTheme.colorScheme.onPrimaryContainer
                            } else {
                                MaterialTheme.colorScheme.onSurface
                            },
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 7.dp),
                        )
                    }
                }
            }
            Surface(
                shape = RoundedCornerShape(999.dp),
                color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.85f),
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.6f)),
                modifier = Modifier
                    .clip(RoundedCornerShape(999.dp))
                    .clickable { onOpenReactionPicker(payload.messageId) },
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 10.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(3.dp),
                ) {
                    Icon(
                        painter = painterResource(R.drawable.ic_phosphor_smiley),
                        contentDescription = "Add emoji reaction",
                        tint = MaterialTheme.colorScheme.onSurface,
                        modifier = Modifier.size(16.dp),
                    )
                    Icon(
                        painter = painterResource(R.drawable.ic_phosphor_plus),
                        contentDescription = null,
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.size(11.dp),
                    )
                }
            }
        }

        if (customEmojis.isNotEmpty()) {
            val packLabel = customEmojis.firstNotNullOfOrNull { it.packName?.takeIf(String::isNotBlank) } ?: "Bluemoji Packs"
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text(
                        text = packLabel,
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Text(
                        text = "More…",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.primary,
                        fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.clickable { onOpenReactionPicker(payload.messageId) },
                    )
                }
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    customEmojis.take(18).forEach { em ->
                        val match = payload.reactions.find { it.emoji == em.shortcode }
                        val reacted = match?.reactedByMe == true
                        Surface(
                            shape = RoundedCornerShape(10.dp),
                            color = if (reacted) {
                                MaterialTheme.colorScheme.primaryContainer
                            } else {
                                MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.6f)
                            },
                            border = if (reacted) {
                                BorderStroke(1.25.dp, MaterialTheme.colorScheme.primary)
                            } else {
                                BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.4f))
                            },
                            modifier = Modifier
                                .clip(RoundedCornerShape(10.dp))
                                .clickable {
                                    onAction(
                                        SheetAction.ToggleReaction(
                                            messageId = payload.messageId,
                                            emoji = em.shortcode,
                                        ),
                                    )
                                },
                        ) {
                            Box(
                                modifier = Modifier.padding(6.dp),
                                contentAlignment = Alignment.Center,
                            ) {
                                ColaEmojiImage(
                                    shortcode = em.shortcode,
                                    imageUrl = em.imageUrl,
                                    localPath = em.imageLocalPath,
                                    size = 24.dp,
                                )
                            }
                        }
                    }
                }
            }
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Button(
                onClick = { onAction(SheetAction.ReplyToMessage(messageId = payload.messageId)) },
                modifier = Modifier.weight(1f),
            ) {
                Text("Reply")
            }
            OutlinedButton(
                onClick = { onAction(SheetAction.CopyMessageText(messageId = payload.messageId)) },
                modifier = Modifier.weight(1f),
            ) {
                Icon(
                    painter = painterResource(R.drawable.ic_phosphor_copy),
                    contentDescription = null,
                    modifier = Modifier.size(16.dp),
                )
                Spacer(modifier = Modifier.width(6.dp))
                Text("Copy")
            }
        }

        if (payload.threadId != null) {
            OutlinedButton(
                onClick = {
                    onAction(SheetAction.OpenThread(threadId = payload.threadId))
                },
                modifier = Modifier.fillMaxWidth(),
            ) {
                val countSuffix = if (payload.threadReplyCount > 0) " (${payload.threadReplyCount})" else ""
                Text("Open thread$countSuffix")
            }
        } else if (!isInThread) {
            OutlinedButton(
                onClick = { showCreateThreadDialog = true },
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text("Start thread")
            }
        }

        if (payload.isMine) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                OutlinedButton(
                    onClick = { onAction(SheetAction.EditMessage(messageId = payload.messageId)) },
                    modifier = Modifier.weight(1f),
                ) {
                    Icon(
                        painter = painterResource(R.drawable.ic_phosphor_pencil_simple),
                        contentDescription = null,
                        modifier = Modifier.size(16.dp),
                    )
                    Spacer(modifier = Modifier.width(6.dp))
                    Text("Edit")
                }
                Button(
                    onClick = { onAction(SheetAction.DeleteMessage(messageId = payload.messageId)) },
                    colors = ButtonDefaults.buttonColors(
                        containerColor = MaterialTheme.colorScheme.error,
                        contentColor = MaterialTheme.colorScheme.onError,
                    ),
                    modifier = Modifier.weight(1f),
                ) {
                    Icon(
                        painter = painterResource(R.drawable.ic_phosphor_trash),
                        contentDescription = null,
                        modifier = Modifier.size(16.dp),
                    )
                    Spacer(modifier = Modifier.width(6.dp))
                    Text("Delete")
                }
            }
        } else {
            OutlinedButton(
                onClick = { onAction(SheetAction.SimulateIncomingMessage) },
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text("Simulate Stream")
            }
        }
    }
}

@Composable
fun AccountProfileSheetContent(
    payload: SheetPayload.AccountProfile,
    onAction: (SheetAction) -> Unit,
    onEvent: (HostEvent) -> Unit,
) {
    val accent = parseHexColorOrNull(payload.accentColor) ?: MaterialTheme.colorScheme.primary
    val banner = parseHexColorOrNull(payload.bannerColor) ?: accent.copy(alpha = 0.85f)
    val statusDisplay = listOf(payload.statusEmoji.trim(), payload.statusText.trim())
        .filter { it.isNotEmpty() }
        .joinToString(" ")

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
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
                        color = MaterialTheme.colorScheme.surfaceVariant,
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
                    color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.65f),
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
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            PRESENCE_OPTIONS.forEach { (stateKey, label) ->
                val selected = payload.onlineState.equals(stateKey, ignoreCase = true)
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

        Surface(
            shape = RoundedCornerShape(12.dp),
            color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.5f),
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(
                modifier = Modifier.padding(12.dp),
                verticalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                Text("Auth: ${payload.authMethodLabel}", style = MaterialTheme.typography.bodySmall)
                Text("DID: ${payload.did}", style = MaterialTheme.typography.bodySmall)
                Text("PDS: ${payload.pdsUrl}", style = MaterialTheme.typography.bodySmall)
                Text("AppView: ${payload.appviewUrl}", style = MaterialTheme.typography.bodySmall)
            }
        }

        if (payload.canEdit) {
            Button(
                onClick = { onAction(SheetAction.OpenEditProfile) },
                modifier = Modifier.fillMaxWidth(),
            ) {
                Icon(
                    painter = painterResource(R.drawable.ic_phosphor_pencil_simple),
                    contentDescription = null,
                    modifier = Modifier.size(16.dp),
                )
                Spacer(modifier = Modifier.width(8.dp))
                Text("Edit Profile")
            }
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            OutlinedButton(
                onClick = { onAction(SheetAction.SwitchToDemo) },
                modifier = Modifier.weight(1f),
            ) {
                Text("Demo Space")
            }
            Button(
                onClick = { onAction(SheetAction.SignOut) },
                colors = ButtonDefaults.buttonColors(
                    containerColor = MaterialTheme.colorScheme.error,
                    contentColor = MaterialTheme.colorScheme.onError,
                ),
                modifier = Modifier.weight(1f),
            ) {
                Text("Sign Out")
            }
        }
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

        // Clean Discord-style 6-column dense emoji grid (no truncated label clutter under tiles).
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f, fill = false)
                .verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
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
                    val loadedOnly = payload.emojis.filter { !it.imageLocalPath.isNullOrBlank() }
                    val displayed = if (loadedOnly.isNotEmpty()) {
                        loadedOnly.take(72)
                    } else {
                        payload.emojis.take(48)
                    }
                    displayed.chunked(6).forEach { rowItems ->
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
                        Text(
                            text = "+${payload.emojis.size - displayed.size} more in pack",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier
                                .align(Alignment.CenterHorizontally)
                                .padding(top = 6.dp, bottom = 8.dp),
                        )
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
