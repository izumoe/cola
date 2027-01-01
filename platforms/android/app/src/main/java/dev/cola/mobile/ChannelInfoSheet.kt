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


private enum class ChannelInfoTab {
    THREADS,
    MEMBERS,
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

