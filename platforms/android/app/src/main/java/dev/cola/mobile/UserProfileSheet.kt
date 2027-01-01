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

