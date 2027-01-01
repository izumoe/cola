package dev.cola.mobile

import androidx.annotation.DrawableRes
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex

/**
 * Discord-style two-column mobile navigation drawer:
 * - Left rail: circular/squircle Space icons with active left indicator pill.
 * - Right pane: active Space header, `# text` / `🔊 voice` channels, and bottom user bar.
 */
private data class ChannelCategorySection(
    val id: String,
    val name: String?,
    val order: Int,
    val channels: List<ChannelSummaryModel>,
)

@Composable
fun SpaceChannelDrawer(
    snapshot: ViewSnapshot,
    compactChannels: Boolean = false,
    onSelectSpace: (String) -> Unit,
    onReorderSpaces: (List<String>) -> Unit = {},
    onSelectChannel: (String, String) -> Unit,
    onSelectThread: (String, String) -> Unit = { _, _ -> },
    onOpenSpaceInfo: (String) -> Unit = {},
    onJoinSpaceByInvite: (String) -> Unit = {},
    onOpenAccount: () -> Unit = {},
    onOpenSettings: () -> Unit = {},
    modifier: Modifier = Modifier,
) {
    var collapsedCategories by remember { mutableStateOf<Set<String>>(emptySet()) }
    var draggingSpaceId by remember { mutableStateOf<String?>(null) }
    var dragOffsetY by remember { mutableFloatStateOf(0f) }
    val density = LocalDensity.current
    val slotPx = remember(density) { with(density) { 58.dp.toPx() } }

    val sections = remember(snapshot.channels) {
        val grouped = snapshot.channels.groupBy { ch ->
            val catName = ch.categoryName?.trim().orEmpty()
            if (catName.isNotEmpty()) ch.categoryId ?: catName else "__uncategorized__"
        }
        grouped.map { (key, list) ->
            val sorted = list.sortedWith(
                compareBy<ChannelSummaryModel> { it.position }
                    .thenBy { it.name.lowercase() },
            )
            val first = sorted.firstOrNull()
            val isUncat = key == "__uncategorized__"
            ChannelCategorySection(
                id = key,
                name = if (isUncat) null else first?.categoryName,
                order = if (isUncat) -1 else (first?.categoryOrder ?: 0),
                channels = sorted,
            )
        }.sortedWith(
            compareBy<ChannelCategorySection> { it.order }
                .thenBy { (it.name ?: "").lowercase() },
        )
    }
    var showJoinSpaceDialog by remember { mutableStateOf(false) }
    var inviteInput by remember { mutableStateOf("") }
    var showQuickSwitcher by remember { mutableStateOf(false) }
    var switcherQuery by remember { mutableStateOf("") }

    val colorScheme = MaterialTheme.colorScheme
    val railBg = colorScheme.surfaceContainerLowest
    val paneBg = colorScheme.surfaceContainerLow
    val userBarBg = colorScheme.surfaceContainer
    val activeRowBg = colorScheme.secondaryContainer
    val primaryText = colorScheme.onSurface
    val mutedText = colorScheme.onSurfaceVariant

    if (showQuickSwitcher) {
        val q = switcherQuery.trim().lowercase()
        val matchingSpaces = snapshot.spaces.filter { q.isEmpty() || it.name.lowercase().contains(q) }
        val matchingChannels = snapshot.channels.filter { q.isEmpty() || it.name.lowercase().contains(q) }
        val matchingThreads = snapshot.threads.filter { q.isEmpty() || it.name.lowercase().contains(q) }
        AlertDialog(
            onDismissRequest = { showQuickSwitcher = false },
            title = { Text("Jump to...") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(
                        value = switcherQuery,
                        onValueChange = { switcherQuery = it },
                        placeholder = { Text("Search spaces, channels, threads") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    LazyColumn(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(260.dp),
                        verticalArrangement = Arrangement.spacedBy(2.dp),
                    ) {
                        items(matchingChannels, key = { "ch-${it.id}" }) { ch ->
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(8.dp))
                                    .clickable {
                                        showQuickSwitcher = false
                                        switcherQuery = ""
                                        onSelectChannel(ch.spaceId, ch.id)
                                    }
                                    .padding(horizontal = 10.dp, vertical = 8.dp),
                            ) {
                                Icon(
                                    painter = painterResource(
                                        if (ch.kind == ChannelKindModel.VOICE) R.drawable.ic_phosphor_speaker_high else R.drawable.ic_phosphor_hash,
                                    ),
                                    contentDescription = null,
                                    tint = mutedText,
                                    modifier = Modifier.size(16.dp),
                                )
                                Spacer(modifier = Modifier.width(8.dp))
                                Text(ch.name, color = primaryText, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                        }
                        items(matchingThreads, key = { "th-${it.id}" }) { th ->
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(8.dp))
                                    .clickable {
                                        showQuickSwitcher = false
                                        switcherQuery = ""
                                        onSelectThread(th.spaceId, th.id)
                                    }
                                    .padding(horizontal = 10.dp, vertical = 8.dp),
                            ) {
                                Text("Thread · ${th.name}", color = primaryText, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                        }
                        items(matchingSpaces, key = { "sp-${it.id}" }) { sp ->
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(8.dp))
                                    .clickable {
                                        showQuickSwitcher = false
                                        switcherQuery = ""
                                        onSelectSpace(sp.id)
                                    }
                                    .padding(horizontal = 10.dp, vertical = 8.dp),
                            ) {
                                Text("Space · ${sp.name}", color = primaryText, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { showQuickSwitcher = false }) {
                    Text("Close")
                }
            },
        )
    }

    if (showJoinSpaceDialog) {
        AlertDialog(
            onDismissRequest = { showJoinSpaceDialog = false },
            title = { Text("Join Space") },
            text = {
                OutlinedTextField(
                    value = inviteInput,
                    onValueChange = { inviteInput = it },
                    label = { Text("Invite code or link") },
                    placeholder = { Text("colibri.social/invite/...") },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
            },
            confirmButton = {
                Button(
                    onClick = {
                        val trimmed = inviteInput.trim()
                        if (trimmed.isNotEmpty()) {
                            showJoinSpaceDialog = false
                            inviteInput = ""
                            onJoinSpaceByInvite(trimmed)
                        }
                    },
                ) {
                    Text("Join")
                }
            },
            dismissButton = {
                TextButton(onClick = { showJoinSpaceDialog = false }) {
                    Text("Cancel")
                }
            },
        )
    }

    Surface(
        color = paneBg,
        modifier = modifier.fillMaxSize(),
    ) {
        Row(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding(),
        ) {
            // Left Space Rail
            Column(
                modifier = Modifier
                    .width(70.dp)
                    .fillMaxHeight()
                    .background(railBg)
                    .padding(vertical = 12.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                if (snapshot.spaces.isEmpty()) {
                    Box(
                        modifier = Modifier
                            .size(46.dp)
                            .clip(RoundedCornerShape(16.dp))
                            .background(colorScheme.primary),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text("C", color = colorScheme.onPrimary, fontWeight = FontWeight.Bold, fontSize = 20.sp)
                    }
                } else {
                    snapshot.spaces.forEachIndexed { idx, space ->
                        val isActive = space.id == snapshot.activeSpaceId
                        val isDragging = draggingSpaceId == space.id
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier
                                .fillMaxWidth()
                                .zIndex(if (isDragging) 1f else 0f)
                                .graphicsLayer {
                                    translationY = if (isDragging) dragOffsetY else 0f
                                    alpha = if (isDragging) 0.72f else 1f
                                }
                                .pointerInput(snapshot.spaces, space.id) {
                                    detectDragGesturesAfterLongPress(
                                        onDragStart = {
                                            draggingSpaceId = space.id
                                            dragOffsetY = 0f
                                        },
                                        onDragEnd = {
                                            draggingSpaceId = null
                                            dragOffsetY = 0f
                                        },
                                        onDragCancel = {
                                            draggingSpaceId = null
                                            dragOffsetY = 0f
                                        },
                                        onDrag = { change, dragAmount ->
                                            change.consume()
                                            dragOffsetY += dragAmount.y
                                            val currentIdx = snapshot.spaces.indexOfFirst { it.id == space.id }
                                            if (currentIdx >= 0) {
                                                val shift = (dragOffsetY / slotPx).toInt()
                                                if (shift != 0) {
                                                    val targetIdx = (currentIdx + shift).coerceIn(0, snapshot.spaces.lastIndex)
                                                    if (targetIdx != currentIdx) {
                                                        val updated = snapshot.spaces.map { it.id }.toMutableList()
                                                        val moved = updated.removeAt(currentIdx)
                                                        updated.add(targetIdx, moved)
                                                        dragOffsetY -= (targetIdx - currentIdx) * slotPx
                                                        onReorderSpaces(updated)
                                                    }
                                                }
                                            }
                                        },
                                    )
                                },
                        ) {
                            Box(
                                modifier = Modifier
                                    .width(4.dp)
                                    .height(
                                        when {
                                            isActive -> 34.dp
                                            space.hasUnread -> 10.dp
                                            else -> 0.dp
                                        },
                                    )
                                    .clip(RoundedCornerShape(topEnd = 4.dp, bottomEnd = 4.dp))
                                    .background(primaryText),
                            )
                            Spacer(modifier = Modifier.weight(1f))
                            Box(modifier = Modifier.size(50.dp)) {
                                ColaAvatar(
                                    displayName = space.name,
                                    initials = space.initials.ifEmpty { "S" },
                                    avatarUrl = space.iconUrl,
                                    localPath = space.iconLocalPath,
                                    shape = RoundedCornerShape(if (isActive) 15.dp else 24.dp),
                                    backgroundColor = if (isActive) {
                                        colorScheme.primary
                                    } else {
                                        Color(0xFF000000 or space.accentColor)
                                    },
                                    fontSize = 16.sp,
                                    modifier = Modifier
                                        .size(48.dp)
                                        .align(Alignment.Center)
                                        .clickable { onSelectSpace(space.id) },
                                )
                                if (space.unreadMentions > 0) {
                                    Box(
                                        modifier = Modifier
                                            .align(Alignment.BottomEnd)
                                            .clip(CircleShape)
                                            .background(railBg)
                                            .padding(2.dp)
                                            .clip(CircleShape)
                                            .background(colorScheme.error)
                                            .padding(horizontal = 5.dp, vertical = 1.dp),
                                        contentAlignment = Alignment.Center,
                                    ) {
                                        Text(
                                            text = if (space.unreadMentions > 99) "99+" else space.unreadMentions.toString(),
                                            color = colorScheme.onError,
                                            fontSize = 9.sp,
                                            fontWeight = FontWeight.Bold,
                                        )
                                    }
                                }
                            }
                            Spacer(modifier = Modifier.weight(1f))
                        }
                    }
                }
                Spacer(modifier = Modifier.weight(1f))
                Surface(
                    shape = CircleShape,
                    color = colorScheme.surfaceContainerHigh,
                    modifier = Modifier
                        .size(48.dp)
                        .clickable {
                            inviteInput = ""
                            showJoinSpaceDialog = true
                        },
                ) {
                    Box(contentAlignment = Alignment.Center) {
                        Icon(
                            painter = painterResource(R.drawable.ic_phosphor_plus),
                            contentDescription = "Join Space",
                            tint = primaryText,
                            modifier = Modifier.size(20.dp),
                        )
                    }
                }
            }

            // Right Channel List + User Bar
            Column(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .background(paneBg),
            ) {
                val activeSpace = snapshot.spaces.find { it.id == snapshot.activeSpaceId }
                val bannerBitmap = rememberColaBitmap(
                    remoteUrl = activeSpace?.bannerUrl,
                    localPath = activeSpace?.bannerLocalPath,
                    maxDimPx = 1024,
                )
                val descriptionText = activeSpace?.description?.trim().orEmpty()
                val memberCount = activeSpace?.memberCount ?: 0
                if (bannerBitmap != null) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(118.dp)
                            .clickable(enabled = snapshot.activeSpaceId.isNotEmpty()) {
                                onOpenSpaceInfo(snapshot.activeSpaceId)
                            },
                    ) {
                        Image(
                            bitmap = bannerBitmap,
                            contentDescription = snapshot.spaceName,
                            contentScale = ContentScale.Crop,
                            modifier = Modifier.fillMaxWidth().height(118.dp),
                        )
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(118.dp)
                                .background(
                                    Brush.verticalGradient(
                                        colors = listOf(Color.Transparent, Color.Black.copy(alpha = 0.78f)),
                                    ),
                                ),
                        )
                        Row(
                            verticalAlignment = Alignment.Bottom,
                            modifier = Modifier
                                .align(Alignment.BottomStart)
                                .fillMaxWidth()
                                .padding(horizontal = 14.dp, vertical = 10.dp),
                        ) {
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = snapshot.spaceName,
                                    color = Color.White,
                                    style = MaterialTheme.typography.titleMedium,
                                    fontWeight = FontWeight.Bold,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                if (descriptionText.isNotEmpty()) {
                                    Text(
                                        text = descriptionText,
                                        color = Color.White.copy(alpha = 0.82f),
                                        style = MaterialTheme.typography.labelSmall,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                                Text(
                                    text = if (snapshot.auth.status == AuthStatus.Demo) {
                                        "Demo Mode · $memberCount members"
                                    } else {
                                        "$memberCount members"
                                    },
                                    color = Color.White.copy(alpha = 0.74f),
                                    style = MaterialTheme.typography.labelSmall,
                                )
                            }
                            Icon(
                                painter = painterResource(R.drawable.ic_phosphor_caret_right),
                                contentDescription = "Space info",
                                tint = Color.White.copy(alpha = 0.8f),
                                modifier = Modifier.size(16.dp),
                            )
                        }
                    }
                } else {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable(enabled = snapshot.activeSpaceId.isNotEmpty()) {
                                onOpenSpaceInfo(snapshot.activeSpaceId)
                            }
                            .padding(horizontal = 16.dp, vertical = 14.dp),
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = snapshot.spaceName,
                                color = primaryText,
                                style = MaterialTheme.typography.titleMedium,
                                fontWeight = FontWeight.Bold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            if (descriptionText.isNotEmpty()) {
                                Text(
                                    text = descriptionText,
                                    color = mutedText,
                                    style = MaterialTheme.typography.labelSmall,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            Text(
                                text = if (snapshot.auth.status == AuthStatus.Demo) {
                                    "Demo Mode · $memberCount members"
                                } else {
                                    "$memberCount members"
                                },
                                color = mutedText,
                                style = MaterialTheme.typography.labelSmall,
                            )
                        }
                        Icon(
                            painter = painterResource(R.drawable.ic_phosphor_caret_right),
                            contentDescription = "Space info",
                            tint = mutedText,
                            modifier = Modifier.size(16.dp),
                        )
                    }
                }

                HorizontalDivider(color = primaryText.copy(alpha = 0.08f))

                Surface(
                    shape = RoundedCornerShape(10.dp),
                    color = colorScheme.surfaceContainerHigh,
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 10.dp, vertical = 8.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .clickable {
                            switcherQuery = ""
                            showQuickSwitcher = true
                        },
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 8.dp),
                    ) {
                        Icon(
                            painter = painterResource(R.drawable.ic_phosphor_magnifying_glass),
                            contentDescription = "Quick switcher",
                            tint = mutedText,
                            modifier = Modifier.size(15.dp),
                        )
                        Spacer(modifier = Modifier.width(8.dp))
                        Text(
                            text = "Jump to...",
                            color = mutedText,
                            fontSize = 13.sp,
                        )
                    }
                }

                LazyColumn(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth()
                        .padding(horizontal = 8.dp, vertical = 8.dp),
                    verticalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    sections.forEach { section ->
                        val catName = section.name
                        val isCollapsed = catName != null && collapsedCategories.contains(section.id)
                        if (catName != null) {
                            item(key = "cat-${section.id}") {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clip(RoundedCornerShape(6.dp))
                                        .clickable {
                                            collapsedCategories = if (isCollapsed) {
                                                collapsedCategories - section.id
                                            } else {
                                                collapsedCategories + section.id
                                            }
                                        }
                                        .padding(horizontal = 8.dp, vertical = 6.dp),
                                ) {
                                    Icon(
                                        painter = painterResource(
                                            if (isCollapsed) R.drawable.ic_phosphor_caret_right else R.drawable.ic_phosphor_caret_down,
                                        ),
                                        contentDescription = null,
                                        tint = mutedText,
                                        modifier = Modifier.size(11.dp),
                                    )
                                    Spacer(modifier = Modifier.width(5.dp))
                                    Text(
                                        text = catName,
                                        color = mutedText,
                                        fontSize = 11.sp,
                                        fontWeight = FontWeight.Bold,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                            }
                        }

                        items(section.channels, key = { it.id }) { ch ->
                            val selected = ch.id == snapshot.activeChannelId
                            val channelThreads = snapshot.threads.filter {
                                it.channelId == ch.id && it.following
                            }
                            val hasSelectedThread = channelThreads.any { it.id == snapshot.activeChannelId }
                            if (!isCollapsed || selected || hasSelectedThread) {
                                ChannelRow(
                                    iconRes = if (ch.kind == ChannelKindModel.VOICE) {
                                        R.drawable.ic_phosphor_speaker_high
                                    } else {
                                        R.drawable.ic_phosphor_hash
                                    },
                                    name = ch.name,
                                    selected = selected,
                                    hasUnread = ch.hasUnread,
                                    unreadMentions = ch.unreadMentions,
                                    isMuted = ch.isMuted,
                                    compact = compactChannels,
                                    activeRowBg = activeRowBg,
                                    primaryText = primaryText,
                                    mutedText = mutedText,
                                    onClick = { onSelectChannel(ch.spaceId, ch.id) },
                                )
                                channelThreads.forEach { thread ->
                                    val threadSelected = thread.id == snapshot.activeChannelId
                                    if (!isCollapsed || threadSelected) {
                                        ThreadRow(
                                            name = thread.name,
                                            messageCount = thread.messageCount,
                                            selected = threadSelected,
                                            compact = compactChannels,
                                            activeRowBg = activeRowBg,
                                            primaryText = primaryText,
                                            mutedText = mutedText,
                                            onClick = { onSelectThread(thread.spaceId, thread.id) },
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
}

@Composable
private fun ChannelRow(
    @DrawableRes iconRes: Int,
    name: String,
    selected: Boolean,
    hasUnread: Boolean = false,
    unreadMentions: Int = 0,
    isMuted: Boolean = false,
    compact: Boolean = false,
    activeRowBg: Color,
    primaryText: Color,
    mutedText: Color,
    onClick: () -> Unit,
) {
    val colorScheme = MaterialTheme.colorScheme
    val emphasize = selected || (hasUnread && !isMuted)
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(8.dp))
            .background(if (selected) activeRowBg else Color.Transparent)
            .clickable(onClick = onClick)
            .alpha(if (isMuted && !selected) 0.52f else 1f)
            .padding(horizontal = 10.dp, vertical = if (compact) 6.dp else 9.dp),
    ) {
        Icon(
            painter = painterResource(iconRes),
            contentDescription = null,
            tint = if (emphasize) primaryText else mutedText,
            modifier = Modifier.size(if (compact) 15.dp else 17.dp),
        )
        Spacer(modifier = Modifier.width(10.dp))
        Text(
            text = name,
            color = if (emphasize) primaryText else mutedText,
            fontSize = if (compact) 13.5.sp else 15.sp,
            fontWeight = if (emphasize) FontWeight.SemiBold else FontWeight.Medium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        if (!selected && unreadMentions > 0) {
            Spacer(modifier = Modifier.width(6.dp))
            Box(
                modifier = Modifier
                    .clip(CircleShape)
                    .background(colorScheme.error)
                    .padding(horizontal = 6.dp, vertical = 1.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = if (unreadMentions > 99) "99+" else unreadMentions.toString(),
                    color = colorScheme.onError,
                    fontSize = 10.sp,
                    fontWeight = FontWeight.Bold,
                )
            }
        } else if (!selected && hasUnread && !isMuted) {
            Spacer(modifier = Modifier.width(6.dp))
            Box(
                modifier = Modifier
                    .size(7.dp)
                    .clip(CircleShape)
                    .background(colorScheme.primary),
            )
        }
    }
}

@Composable
private fun ThreadRow(
    name: String,
    messageCount: Int,
    selected: Boolean,
    compact: Boolean = false,
    activeRowBg: Color,
    primaryText: Color,
    mutedText: Color,
    onClick: () -> Unit,
) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .padding(start = 18.dp, top = 1.dp, bottom = 1.dp)
            .clip(RoundedCornerShape(8.dp))
            .background(if (selected) activeRowBg else Color.Transparent)
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp, vertical = if (compact) 4.dp else 7.dp),
    ) {
        Box(
            modifier = Modifier
                .width(2.dp)
                .height(14.dp)
                .clip(RoundedCornerShape(1.dp))
                .background(if (selected) MaterialTheme.colorScheme.primary else mutedText.copy(alpha = 0.35f)),
        )
        Spacer(modifier = Modifier.width(8.dp))
        Text(
            text = name,
            color = if (selected) primaryText else mutedText,
            fontSize = if (compact) 12.sp else 13.sp,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        if (messageCount > 0) {
            Spacer(modifier = Modifier.width(6.dp))
            Text(
                text = messageCount.toString(),
                color = mutedText,
                fontSize = 11.sp,
            )
        }
    }
}
