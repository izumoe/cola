package dev.cola.mobile

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.rememberDrawerState
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import kotlin.math.abs

private const val COMPOSER_EMOJI_DRAWER_HEIGHT_DP = 380f

private sealed interface EmojiPickerMode {
    data object None : EmojiPickerMode
    data object Composer : EmojiPickerMode
    data class Reaction(val sheetId: String, val messageId: String) : EmojiPickerMode
}

/**
 * Material 3 native shell compositing Discord-style Space/Channel navigation, floating top
 * chrome, ComposerDock, docked emoji drawer, sheets, context menus, and haptics *over* the live GPUI `SurfaceView`.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun NavigationShell(
    snapshot: ViewSnapshot,
    actions: SharedFlow<UiAction>,
    onEvent: (HostEvent) -> Unit,
    onStatusBarStyle: (StatusBarStyle) -> Unit,
    onOpenAuthUrl: (String) -> Unit,
    onOpenExternalUrl: (String) -> Unit = onOpenAuthUrl,
    onCopyToClipboard: (String) -> Unit = {},
    onPickAttachment: () -> Unit = {},
    onPickAvatar: () -> Unit = {},
    pickedAvatarPath: String? = null,
    onClearPickedAvatar: () -> Unit = {},
    initialDrawerOpen: Boolean = false,
    initialComposerToolbarExpanded: Boolean = false,
    initialComposerDraft: String? = null,
    initialEmojiPickerOpen: Boolean = false,
    canvasContent: @Composable (Modifier) -> Unit = { GPUIHostView(modifier = it) },
) {
    ColaTheme(isDark = snapshot.isDark) {
        val colorScheme = MaterialTheme.colorScheme
        val dynamicPalette = remember(colorScheme) { colorScheme.toDynamicPaletteModel() }
        LaunchedEffect(snapshot.isDark, dynamicPalette) {
            if (snapshot.palette != dynamicPalette) {
                onEvent(HostEvent.ThemeChanged(isDark = snapshot.isDark, palette = dynamicPalette))
            }
        }
        val view = LocalView.current
        val density = LocalDensity.current
        val layoutDirection = LocalLayoutDirection.current
        val keyboardController = LocalSoftwareKeyboardController.current
        val drawerState = rememberDrawerState(
            if (initialDrawerOpen) DrawerValue.Open else DrawerValue.Closed,
        )
        val scope = rememberCoroutineScope()

        var activeContextMenu by remember { mutableStateOf<UiAction.ShowContextMenu?>(null) }
        var lastTopChromeHeight by remember { mutableFloatStateOf(-1f) }
        var emojiPickerMode by remember {
            mutableStateOf<EmojiPickerMode>(
                if (initialEmojiPickerOpen) EmojiPickerMode.Composer else EmojiPickerMode.None,
            )
        }
        var pendingEmojiInsert by remember { mutableStateOf<Pair<Long, String>?>(null) }
        var emojiInsertSeq by remember { mutableStateOf(0L) }
        val isComposerEmojiOpen = emojiPickerMode is EmojiPickerMode.Composer

        // Report system safe areas excluding IME so keyboard height never pollutes safe_bottom.
        val safePadding = WindowInsets.systemBars.union(WindowInsets.displayCutout).asPaddingValues()
        val safeTop = safePadding.calculateTopPadding().value
        val safeBottom = safePadding.calculateBottomPadding().value
        val safeLeft = safePadding.calculateLeftPadding(layoutDirection).value
        val safeRight = safePadding.calculateRightPadding(layoutDirection).value

        LaunchedEffect(safeTop, safeBottom, safeLeft, safeRight) {
            onEvent(
                HostEvent.SafeAreaChanged(
                    top = safeTop,
                    bottom = safeBottom,
                    left = safeLeft,
                    right = safeRight,
                ),
            )
        }

        val imeBottomDp = with(density) { WindowInsets.ime.getBottom(density).toDp().value }
        LaunchedEffect(imeBottomDp) {
            if (imeBottomDp > 40f && emojiPickerMode is EmojiPickerMode.Composer) {
                emojiPickerMode = EmojiPickerMode.None
            }
        }
        val effectiveBottomTrayDp = if (isComposerEmojiOpen) {
            maxOf(imeBottomDp, COMPOSER_EMOJI_DRAWER_HEIGHT_DP)
        } else {
            imeBottomDp
        }
        LaunchedEffect(effectiveBottomTrayDp) {
            onEvent(
                HostEvent.KeyboardInsetChanged(
                    height = effectiveBottomTrayDp,
                    animationDurationMs = 200,
                ),
            )
        }

        LaunchedEffect(actions) {
            actions.collectLatest { action ->
                when (action) {
                    is UiAction.TriggerHaptic -> {
                        val constant = when (action.kind) {
                            HapticKind.SELECTION -> HapticFeedbackConstants.CLOCK_TICK
                            HapticKind.LIGHT_IMPACT -> HapticFeedbackConstants.CONTEXT_CLICK
                            HapticKind.MEDIUM_IMPACT -> HapticFeedbackConstants.LONG_PRESS
                            HapticKind.SUCCESS -> HapticFeedbackConstants.CONFIRM
                        }
                        view.performHapticFeedback(constant)
                    }
                    is UiAction.SetStatusBarStyle -> onStatusBarStyle(action.style)
                    is UiAction.ShowContextMenu -> activeContextMenu = action
                    is UiAction.OpenAuthUrl -> onOpenAuthUrl(action.url)
                    is UiAction.OpenExternalUrl -> onOpenExternalUrl(action.url)
                    is UiAction.PlayVideo -> onOpenExternalUrl(action.url)
                    is UiAction.OpenImage -> onOpenExternalUrl(action.url)
                    is UiAction.CopyToClipboard -> onCopyToClipboard(action.text)
                    is UiAction.PresentSheet -> Unit
                    is UiAction.DismissSheet -> Unit
                }
            }
        }

        val showAuthGate =
            snapshot.auth.status is AuthStatus.SignedOut ||
                snapshot.auth.status is AuthStatus.SigningIn

        if (showAuthGate) {
            AuthScreen(auth = snapshot.auth, onEvent = onEvent)
            return@ColaTheme
        }

        ModalNavigationDrawer(
            drawerState = drawerState,
            drawerContent = {
                SpaceChannelDrawer(
                    snapshot = snapshot,
                    onSelectSpace = { spaceId ->
                        onEvent(HostEvent.SpaceSelected(spaceId = spaceId))
                    },
                    onSelectChannel = { spaceId, channelId ->
                        onEvent(HostEvent.ChannelSelected(spaceId = spaceId, channelId = channelId))
                        scope.launch { drawerState.close() }
                    },
                    onSelectThread = { spaceId, threadId ->
                        onEvent(HostEvent.ThreadSelected(spaceId = spaceId, threadId = threadId))
                        scope.launch { drawerState.close() }
                    },
                    onOpenAccount = {
                        scope.launch { drawerState.close() }
                        onEvent(HostEvent.OpenAccountSheet)
                    },
                )
            },
        ) {
            Box(modifier = Modifier.fillMaxSize()) {
                // Layer 1: Full-bleed embedded GPUI SurfaceView (single scroll owner).
                canvasContent(Modifier.fillMaxSize())

                // Layer 2: Subtle top scrim matching active Material surface tone.
                val topScrimColor = MaterialTheme.colorScheme.surface
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(104.dp)
                        .align(Alignment.TopCenter)
                        .background(
                            Brush.verticalGradient(
                                colors = listOf(topScrimColor.copy(alpha = 0.88f), Color.Transparent),
                            ),
                        ),
                )

                // Layer 3: Discord-style floating capsule header bar.
                FloatingChannelBar(
                    snapshot = snapshot,
                    onOpenDrawer = { scope.launch { drawerState.open() } },
                    onCloseThread = { onEvent(HostEvent.CloseThread) },
                    onOpenChannelInfo = { onEvent(HostEvent.OpenChannelInfoSheet) },
                    onRefresh = { onEvent(HostEvent.RefreshChannel) },
                    onToggleTheme = {
                        onEvent(HostEvent.ThemeChanged(isDark = !snapshot.isDark))
                    },
                    onOpenAccount = { onEvent(HostEvent.OpenAccountSheet) },
                    onMeasuredHeightDp = { h ->
                        if (abs(h - lastTopChromeHeight) > 0.5f) {
                            lastTopChromeHeight = h
                            onEvent(HostEvent.TopChromeHeightChanged(height = h))
                        }
                    },
                    modifier = Modifier
                        .align(Alignment.TopCenter)
                        .statusBarsPadding(),
                )

                // Layer 4: Native Material 3 composer dock + optional inline Discord-style emoji drawer.
                Column(
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .fillMaxWidth()
                        .then(
                            if (isComposerEmojiOpen) {
                                Modifier
                            } else {
                                Modifier.windowInsetsPadding(WindowInsets.navigationBars.union(WindowInsets.ime))
                            },
                        ),
                ) {
                    ComposerDock(
                        composer = snapshot.composer,
                        members = snapshot.members,
                        channels = snapshot.channels,
                        customEmojis = snapshot.customEmojis,
                        emojiPacks = snapshot.emojiPacks,
                        isDark = snapshot.isDark,
                        onEvent = onEvent,
                        onPickAttachment = onPickAttachment,
                        onOpenEmojiPicker = {
                            if (isComposerEmojiOpen) {
                                emojiPickerMode = EmojiPickerMode.None
                            } else {
                                keyboardController?.hide()
                                emojiPickerMode = EmojiPickerMode.Composer
                            }
                        },
                        isEmojiPickerOpen = isComposerEmojiOpen,
                        pendingEmojiInsert = pendingEmojiInsert,
                        onConsumeEmojiInsert = { pendingEmojiInsert = null },
                        initialToolbarExpanded = initialComposerToolbarExpanded,
                        initialDraft = initialComposerDraft,
                    )

                    if (isComposerEmojiOpen) {
                        Surface(
                            shape = RoundedCornerShape(topStart = 20.dp, topEnd = 20.dp),
                            color = MaterialTheme.colorScheme.surfaceContainerLow,
                            border = BorderStroke(
                                1.dp,
                                MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f),
                            ),
                            tonalElevation = 4.dp,
                            shadowElevation = 12.dp,
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .windowInsetsPadding(WindowInsets.navigationBars)
                                    .height(COMPOSER_EMOJI_DRAWER_HEIGHT_DP.dp)
                                    .padding(horizontal = 14.dp, vertical = 10.dp),
                            ) {
                                EmojiPickerSheetContent(
                                    emojiPacks = snapshot.emojiPacks,
                                    customEmojis = snapshot.customEmojis,
                                    isDocked = true,
                                    onPickUnicode = { glyph ->
                                        emojiInsertSeq += 1L
                                        pendingEmojiInsert = emojiInsertSeq to glyph
                                    },
                                    onPickCustomEmoji = { em ->
                                        emojiInsertSeq += 1L
                                        pendingEmojiInsert = emojiInsertSeq to "${em.shortcode} "
                                    },
                                    onInspectPack = { pack ->
                                        val rkey = pack.packRkey
                                        if (pack.ownerDid.isNotBlank() && !rkey.isNullOrBlank()) {
                                            emojiPickerMode = EmojiPickerMode.None
                                            onEvent(
                                                HostEvent.OpenEmojiPackSheet(
                                                    ownerDid = pack.ownerDid,
                                                    packRkey = rkey,
                                                ),
                                            )
                                        }
                                    },
                                    onDismiss = { emojiPickerMode = EmojiPickerMode.None },
                                )
                            }
                        }
                    }
                }

                // Layer 5: Native context menu anchored to the GPUI tap coordinate.
                activeContextMenu?.let { menu ->
                    Box(
                        modifier = Modifier.offset {
                            IntOffset(
                                x = with(density) { menu.anchor.x.dp.roundToPx() },
                                y = with(density) { menu.anchor.y.dp.roundToPx() },
                            )
                        },
                    ) {
                        DropdownMenu(
                            expanded = true,
                            onDismissRequest = {
                                onEvent(HostEvent.ContextMenuDismissed(menuId = menu.id))
                                activeContextMenu = null
                            },
                        ) {
                            menu.items.forEach { item ->
                                DropdownMenuItem(
                                    text = {
                                        Text(
                                            text = item.title,
                                            color = if (item.destructive) {
                                                MaterialTheme.colorScheme.error
                                            } else {
                                                MaterialTheme.colorScheme.onSurface
                                            },
                                        )
                                    },
                                    onClick = {
                                        onEvent(
                                            HostEvent.ContextMenuItemSelected(
                                                menuId = menu.id,
                                                itemId = item.id,
                                            ),
                                        )
                                        activeContextMenu = null
                                    },
                                )
                            }
                        }
                    }
                }

                // Layer 6: Native ModalBottomSheet with partial/expanded detents.
                snapshot.activeSheet?.let { sheet ->
                    val sheetState = rememberModalBottomSheetState(
                        skipPartiallyExpanded = sheet.detent == SheetDetent.LARGE ||
                            sheet.payload is SheetPayload.EditProfile ||
                            sheet.payload is SheetPayload.EmojiPack,
                    )
                    ModalBottomSheet(
                        onDismissRequest = {
                            onEvent(HostEvent.SheetDismissed(id = sheet.id))
                            if (sheet.payload is SheetPayload.EditProfile) {
                                onClearPickedAvatar()
                            }
                        },
                        sheetState = sheetState,
                    ) {
                        SheetContent(
                            sheet = sheet,
                            customEmojis = snapshot.customEmojis,
                            isInThread = snapshot.activeThread != null,
                            pickedAvatarPath = pickedAvatarPath,
                            onPickAvatar = onPickAvatar,
                            onClearPickedAvatar = onClearPickedAvatar,
                            onOpenReactionPicker = { msgId ->
                                emojiPickerMode = EmojiPickerMode.Reaction(
                                    sheetId = sheet.id,
                                    messageId = msgId,
                                )
                            },
                            onEvent = onEvent,
                            onAction = { action ->
                                onEvent(
                                    HostEvent.SheetActionTriggered(
                                        sheetId = sheet.id,
                                        action = action,
                                    ),
                                )
                            },
                            onCancelEdit = {
                                onEvent(HostEvent.SheetDismissed(id = sheet.id))
                                onClearPickedAvatar()
                            },
                        )
                    }
                }

                // Layer 7: Modal Reaction Emoji Picker (Composer uses the inline docked drawer above).
                val reactionMode = emojiPickerMode as? EmojiPickerMode.Reaction
                if (reactionMode != null) {
                    val pickerSheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
                    ModalBottomSheet(
                        onDismissRequest = { emojiPickerMode = EmojiPickerMode.None },
                        sheetState = pickerSheetState,
                    ) {
                        Box(modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp)) {
                            EmojiPickerSheetContent(
                                emojiPacks = snapshot.emojiPacks,
                                customEmojis = snapshot.customEmojis,
                                title = "Add Reaction",
                                isDocked = false,
                                onPickUnicode = { glyph ->
                                    onEvent(
                                        HostEvent.SheetActionTriggered(
                                            sheetId = reactionMode.sheetId,
                                            action = SheetAction.ToggleReaction(
                                                messageId = reactionMode.messageId,
                                                emoji = glyph,
                                            ),
                                        ),
                                    )
                                    emojiPickerMode = EmojiPickerMode.None
                                },
                                onPickCustomEmoji = { em ->
                                    onEvent(
                                        HostEvent.SheetActionTriggered(
                                            sheetId = reactionMode.sheetId,
                                            action = SheetAction.ToggleReaction(
                                                messageId = reactionMode.messageId,
                                                emoji = em.shortcode,
                                            ),
                                        ),
                                    )
                                    emojiPickerMode = EmojiPickerMode.None
                                },
                                onInspectPack = { pack ->
                                    val rkey = pack.packRkey
                                    if (pack.ownerDid.isNotBlank() && !rkey.isNullOrBlank()) {
                                        emojiPickerMode = EmojiPickerMode.None
                                        onEvent(
                                            HostEvent.OpenEmojiPackSheet(
                                                ownerDid = pack.ownerDid,
                                                packRkey = rkey,
                                            ),
                                        )
                                    }
                                },
                                onDismiss = { emojiPickerMode = EmojiPickerMode.None },
                            )
                        }
                        Spacer(modifier = Modifier.height(12.dp))
                    }
                }
            }
        }
    }
}

@Composable
private fun FloatingChannelBar(
    snapshot: ViewSnapshot,
    onOpenDrawer: () -> Unit,
    onCloseThread: () -> Unit,
    onOpenChannelInfo: () -> Unit,
    onRefresh: () -> Unit,
    onToggleTheme: () -> Unit,
    onOpenAccount: () -> Unit,
    onMeasuredHeightDp: (Float) -> Unit,
    modifier: Modifier = Modifier,
) {
    val density = LocalDensity.current
    val surfaceColor = MaterialTheme.colorScheme.surfaceContainerHigh.copy(
        alpha = if (snapshot.isDark) 0.95f else 0.97f,
    )
    val dotColor = when (snapshot.connectionStatus) {
        ConnectionStatus.CONNECTED -> Color(0xFF23A55A)
        ConnectionStatus.SYNCING -> Color(0xFFF0B232)
        ConnectionStatus.OFFLINE -> Color(0xFFED4245)
    }

    Surface(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 12.dp, vertical = 8.dp)
            .onGloballyPositioned { coords ->
                onMeasuredHeightDp(with(density) { coords.size.height.toDp().value } + 16f)
            },
        shape = RoundedCornerShape(999.dp),
        color = surfaceColor,
        contentColor = MaterialTheme.colorScheme.onSurface,
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.55f)),
        tonalElevation = 4.dp,
        shadowElevation = 6.dp,
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 10.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Surface(
                shape = CircleShape,
                color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.55f),
                modifier = Modifier
                    .size(32.dp)
                    .clip(CircleShape)
                    .clickable(onClick = if (snapshot.activeThread != null) onCloseThread else onOpenDrawer),
            ) {
                Box(contentAlignment = Alignment.Center) {
                    if (snapshot.activeThread != null) {
                        Icon(
                            painter = painterResource(R.drawable.ic_phosphor_caret_right),
                            contentDescription = "Back to channel",
                            tint = MaterialTheme.colorScheme.onSurface,
                            modifier = Modifier
                                .size(18.dp)
                                .rotate(180f),
                        )
                    } else {
                        Icon(
                            painter = painterResource(R.drawable.ic_phosphor_list),
                            contentDescription = "Open channels drawer",
                            tint = MaterialTheme.colorScheme.onSurface,
                            modifier = Modifier.size(18.dp),
                        )
                    }
                }
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier
                    .weight(1f)
                    .clip(RoundedCornerShape(12.dp))
                    .clickable(onClick = onOpenChannelInfo)
                    .padding(horizontal = 6.dp, vertical = 2.dp),
            ) {
                Box(
                    modifier = Modifier
                        .size(8.dp)
                        .clip(CircleShape)
                        .background(dotColor),
                )
                Spacer(modifier = Modifier.width(8.dp))
                Column {
                    Text(
                        text = if (snapshot.activeThread != null) {
                            snapshot.channelName
                        } else {
                            "#${snapshot.channelName}"
                        },
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        text = if (snapshot.activeThread != null) {
                            "#${snapshot.activeParentChannelName ?: "channel"} · ${snapshot.spaceName}"
                        } else {
                            snapshot.spaceName
                        },
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }

            if (snapshot.auth.status == AuthStatus.SignedIn) {
                Surface(
                    shape = CircleShape,
                    color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.55f),
                    modifier = Modifier
                        .size(32.dp)
                        .clip(CircleShape)
                        .clickable(onClick = onRefresh),
                ) {
                    Box(contentAlignment = Alignment.Center) {
                        Icon(
                            painter = painterResource(R.drawable.ic_phosphor_arrows_clockwise),
                            contentDescription = "Refresh channel",
                            tint = MaterialTheme.colorScheme.onSurface,
                            modifier = Modifier.size(17.dp),
                        )
                    }
                }
            }

            Surface(
                shape = CircleShape,
                color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.55f),
                modifier = Modifier
                    .size(32.dp)
                    .clip(CircleShape)
                    .clickable(onClick = onToggleTheme),
            ) {
                Box(contentAlignment = Alignment.Center) {
                    Icon(
                        painter = painterResource(
                            if (snapshot.isDark) R.drawable.ic_phosphor_sun else R.drawable.ic_phosphor_moon,
                        ),
                        contentDescription = if (snapshot.isDark) "Switch to light mode" else "Switch to dark mode",
                        tint = MaterialTheme.colorScheme.onSurface,
                        modifier = Modifier.size(17.dp),
                    )
                }
            }

            ColaAvatar(
                displayName = snapshot.auth.displayName ?: "Account",
                initials = avatarInitialsFromName(snapshot.auth.displayName ?: "U", maxChars = 1),
                avatarUrl = snapshot.auth.avatarUrl,
                localPath = snapshot.auth.avatarLocalPath,
                shape = CircleShape,
                backgroundColor = MaterialTheme.colorScheme.primary,
                fontSize = 13.sp,
                modifier = Modifier
                    .size(32.dp)
                    .clickable(onClick = onOpenAccount),
            )
        }
    }
}

@Composable
private fun SheetContent(
    sheet: ActiveSheetSnapshot,
    customEmojis: List<CustomEmojiModel>,
    isInThread: Boolean,
    pickedAvatarPath: String?,
    onPickAvatar: () -> Unit,
    onClearPickedAvatar: () -> Unit,
    onOpenReactionPicker: (String) -> Unit,
    onEvent: (HostEvent) -> Unit,
    onAction: (SheetAction) -> Unit,
    onCancelEdit: () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 20.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        when (val payload = sheet.payload) {
            is SheetPayload.MessageDetail -> {
                MessageDetailSheetContent(
                    payload = payload,
                    customEmojis = customEmojis,
                    isInThread = isInThread,
                    onOpenReactionPicker = onOpenReactionPicker,
                    onAction = onAction,
                )
            }

            is SheetPayload.ChannelInfo -> {
                Text(
                    text = "#${payload.channelName}",
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.Bold,
                )
                Text(
                    text = "${payload.spaceName} · ${payload.memberCount} members",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Text(text = payload.topic, style = MaterialTheme.typography.bodyMedium)
                Text(
                    text = "Status: ${payload.connectionLabel}",
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.primary,
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    OutlinedButton(
                        onClick = { onAction(SheetAction.RefreshChannel) },
                        modifier = Modifier.weight(1f),
                    ) {
                        Text("Refresh")
                    }
                    Button(
                        onClick = { onAction(SheetAction.Close) },
                        modifier = Modifier.weight(1f),
                    ) {
                        Text("Done")
                    }
                }
            }

            is SheetPayload.AccountProfile -> {
                AccountProfileSheetContent(
                    payload = payload,
                    onAction = onAction,
                    onEvent = onEvent,
                )
            }

            is SheetPayload.EditProfile -> {
                EditProfileSheetContent(
                    payload = payload,
                    pickedAvatarPath = pickedAvatarPath,
                    onPickAvatar = onPickAvatar,
                    onClearPickedAvatar = onClearPickedAvatar,
                    onEvent = onEvent,
                    onCancel = onCancelEdit,
                    modifier = Modifier.weight(1f, fill = false),
                )
            }

            is SheetPayload.EmojiPack -> {
                EmojiPackSheetContent(
                    payload = payload,
                    onAction = onAction,
                    modifier = Modifier.weight(1f, fill = false),
                )
            }
        }
        Spacer(modifier = Modifier.height(12.dp))
    }
}
