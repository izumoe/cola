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
