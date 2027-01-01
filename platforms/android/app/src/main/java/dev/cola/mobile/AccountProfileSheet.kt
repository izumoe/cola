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

