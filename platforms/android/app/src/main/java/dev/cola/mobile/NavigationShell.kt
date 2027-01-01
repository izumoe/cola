package dev.cola.mobile

import android.content.res.Configuration
import android.net.Uri
import android.view.HapticFeedbackConstants
import android.widget.MediaController
import android.widget.VideoView
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxHeight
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
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalContext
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
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import kotlin.math.abs

private const val COMPOSER_EMOJI_DRAWER_HEIGHT_DP = 380f

private enum class HubTab {
    SPACES,
    NOTIFICATIONS,
    PROFILE,
}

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
    onPickFile: () -> Unit = {},
    onPickAvatar: () -> Unit = {},
    pickedAvatarPath: String? = null,
    onClearPickedAvatar: () -> Unit = {},
    initialDrawerOpen: Boolean = false,
    initialComposerToolbarExpanded: Boolean = false,
    initialComposerDraft: String? = null,
    initialEmojiPickerOpen: Boolean = false,
    canvasContent: (@Composable (Modifier) -> Unit)? = null,
) {
    ColaTheme(isDark = snapshot.isDark) {
        val colorScheme = MaterialTheme.colorScheme
        val dynamicPalette = remember(colorScheme) { colorScheme.toDynamicPaletteModel() }
        LaunchedEffect(snapshot.isDark, dynamicPalette) {
            if (snapshot.palette != dynamicPalette) {
                onEvent(HostEvent.ThemeChanged(isDark = snapshot.isDark, palette = dynamicPalette))
            }
        }
        val context = LocalContext.current
        val view = LocalView.current
        val density = LocalDensity.current
        val layoutDirection = LocalLayoutDirection.current
        val keyboardController = LocalSoftwareKeyboardController.current

        var isHubOpen by remember { mutableStateOf(initialDrawerOpen) }
        var hubTab by remember { mutableStateOf(HubTab.SPACES) }
        var showSettingsSheet by remember { mutableStateOf(false) }
        var settings by remember { mutableStateOf(loadColaSettings(context)) }
        var activeImage by remember { mutableStateOf<UiAction.OpenImage?>(null) }
        var activeVideo by remember { mutableStateOf<UiAction.PlayVideo?>(null) }
        var isEmojiSearchFocused by remember { mutableStateOf(false) }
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

        LaunchedEffect(settings.animateGifs) {
            onEvent(HostEvent.SetAnimateGifs(enabled = settings.animateGifs))
        }

        val imeBottomDp = with(density) { WindowInsets.ime.getBottom(density).toDp().value }
        LaunchedEffect(imeBottomDp) {
            if (imeBottomDp > 40f && emojiPickerMode is EmojiPickerMode.Composer && !isEmojiSearchFocused) {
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
                        if (settings.hapticsEnabled) {
                            val constant = when (action.kind) {
                                HapticKind.SELECTION -> HapticFeedbackConstants.CLOCK_TICK
                                HapticKind.LIGHT_IMPACT -> HapticFeedbackConstants.CONTEXT_CLICK
                                HapticKind.MEDIUM_IMPACT -> HapticFeedbackConstants.LONG_PRESS
                                HapticKind.SUCCESS -> HapticFeedbackConstants.CONFIRM
                            }
                            view.performHapticFeedback(constant)
                        }
                    }
                    is UiAction.SetStatusBarStyle -> onStatusBarStyle(action.style)
                    is UiAction.ShowContextMenu -> activeContextMenu = action
                    is UiAction.OpenAuthUrl -> onOpenAuthUrl(action.url)
                    is UiAction.OpenExternalUrl -> onOpenExternalUrl(action.url)
                    is UiAction.PlayVideo -> activeVideo = action
                    is UiAction.OpenImage -> activeImage = action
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

        BackHandler(
            enabled = snapshot.activeSheet == null &&
                activeContextMenu == null &&
                activeImage == null &&
                activeVideo == null &&
                (isHubOpen ||
                    emojiPickerMode != EmojiPickerMode.None ||
                    snapshot.activeThread != null ||
                    snapshot.activeChannelId.isNotEmpty()),
        ) {
            when {
                isHubOpen && hubTab != HubTab.SPACES ->
                    hubTab = HubTab.SPACES
                isHubOpen && snapshot.activeChannelId.isNotEmpty() ->
                    isHubOpen = false
                emojiPickerMode != EmojiPickerMode.None ->
                    emojiPickerMode = EmojiPickerMode.None
                snapshot.activeThread != null ->
                    onEvent(HostEvent.CloseThread)
                !isHubOpen ->
                    isHubOpen = true
            }
        }

        CompositionLocalProvider(LocalAnimateGifs provides settings.animateGifs) {
        Box(modifier = Modifier.fillMaxSize()) {
            // Layer 1: Full-bleed embedded GPUI SurfaceView (single scroll owner, never detached or translated).
            if (canvasContent != null) {
                canvasContent(Modifier.fillMaxSize())
            } else {
                GPUIHostView(
                    modifier = Modifier.fillMaxSize(),
                    onOpenDrawer = {
                        hubTab = HubTab.SPACES
                        isHubOpen = true
                    },
                )
            }

            // Layer 2: Opaque-to-transparent top scrim matching active Material surface tone.
            val topScrimColor = MaterialTheme.colorScheme.surface
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(116.dp)
                    .align(Alignment.TopCenter)
                    .background(
                        Brush.verticalGradient(
                            0.0f to topScrimColor,
                            0.55f to topScrimColor.copy(alpha = 0.96f),
                            0.82f to topScrimColor.copy(alpha = 0.45f),
                            1.0f to Color.Transparent,
                        ),
                    ),
            )

            // Layer 3: Discord-style floating capsule header bar.
            FloatingChannelBar(
                snapshot = snapshot,
                showChannelTopic = settings.showChannelTopic,
                onOpenDrawer = {
                    hubTab = HubTab.SPACES
                    isHubOpen = true
                },
                    onCloseThread = { onEvent(HostEvent.CloseThread) },
                    onToggleFollowThread = { threadId ->
                        onEvent(HostEvent.ToggleFollowThread(threadId = threadId))
                    },
                    onOpenChannelInfo = { onEvent(HostEvent.OpenChannelInfoSheet) },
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
                    if (snapshot.typingUsers.isNotEmpty()) {
                        val typingLabel = when (snapshot.typingUsers.size) {
                            1 -> "${snapshot.typingUsers[0]} is typing…"
                            2 -> "${snapshot.typingUsers[0]} and ${snapshot.typingUsers[1]} are typing…"
                            else -> "${snapshot.typingUsers[0]} and ${snapshot.typingUsers.size - 1} others are typing…"
                        }
                        Text(
                            text = typingLabel,
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurface.copy(
                                alpha = if (snapshot.isDark) 0.72f else 0.65f,
                            ),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier
                                .fillMaxWidth()
                                .background(
                                    Brush.verticalGradient(
                                        colors = listOf(
                                            Color.Transparent,
                                            MaterialTheme.colorScheme.surface.copy(alpha = 0.94f),
                                            MaterialTheme.colorScheme.surface,
                                        ),
                                    ),
                                )
                                .padding(horizontal = 20.dp, vertical = 4.dp),
                        )
                    }
                    ComposerDock(
                        composer = snapshot.composer,
                        members = snapshot.members,
                        channels = snapshot.channels,
                        customEmojis = snapshot.customEmojis,
                        emojiPacks = snapshot.emojiPacks,
                        isDark = snapshot.isDark,
                        onEvent = onEvent,
                        onPickAttachment = onPickAttachment,
                        onPickFile = onPickFile,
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
                        initialToolbarExpanded = initialComposerToolbarExpanded || settings.defaultFormattingToolbar,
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
                                    onSearchFocusChanged = { isEmojiSearchFocused = it },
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

                // Full-screen Material 3 Hub (Spaces / Profile / Settings) sliding over the warm GPUI SurfaceView.
                AnimatedVisibility(
                    visible = isHubOpen,
                    enter = slideInHorizontally(animationSpec = tween(220)) { -it },
                    exit = slideOutHorizontally(animationSpec = tween(200)) { -it },
                    modifier = Modifier.fillMaxSize(),
                ) {
                    var hubDragAccum by remember { mutableFloatStateOf(0f) }
                    val closeThresholdPx = remember(density) { with(density) { 72.dp.toPx() } }
                    Scaffold(
                        containerColor = MaterialTheme.colorScheme.surfaceContainerLow,
                        modifier = Modifier
                            .fillMaxSize()
                            .pointerInput(snapshot.activeChannelId) {
                                detectHorizontalDragGestures(
                                    onDragStart = { hubDragAccum = 0f },
                                    onDragEnd = {
                                        if (hubDragAccum < -closeThresholdPx && snapshot.activeChannelId.isNotEmpty()) {
                                            isHubOpen = false
                                        }
                                        hubDragAccum = 0f
                                    },
                                    onDragCancel = { hubDragAccum = 0f },
                                    onHorizontalDrag = { _, dragAmount ->
                                        hubDragAccum += dragAmount
                                    },
                                )
                            },
                        bottomBar = {
                            NavigationBar {
                                NavigationBarItem(
                                    selected = hubTab == HubTab.SPACES,
                                    onClick = { hubTab = HubTab.SPACES },
                                    icon = {
                                        Icon(
                                            painter = painterResource(R.drawable.ic_phosphor_hash),
                                            contentDescription = "Spaces",
                                            modifier = Modifier.size(22.dp),
                                        )
                                    },
                                    label = { Text("Spaces") },
                                )
                                NavigationBarItem(
                                    selected = hubTab == HubTab.NOTIFICATIONS,
                                    onClick = {
                                        hubTab = HubTab.NOTIFICATIONS
                                        onEvent(HostEvent.RefreshNotifications)
                                    },
                                    icon = {
                                        if (snapshot.unreadNotifications > 0) {
                                            androidx.compose.material3.BadgedBox(
                                                badge = {
                                                    androidx.compose.material3.Badge {
                                                        Text(
                                                            if (snapshot.unreadNotifications > 99) "99+" else snapshot.unreadNotifications.toString(),
                                                        )
                                                    }
                                                },
                                            ) {
                                                Icon(
                                                    painter = painterResource(R.drawable.ic_phosphor_bell),
                                                    contentDescription = "Notifications",
                                                    modifier = Modifier.size(22.dp),
                                                )
                                            }
                                        } else {
                                            Icon(
                                                painter = painterResource(R.drawable.ic_phosphor_bell),
                                                contentDescription = "Notifications",
                                                modifier = Modifier.size(22.dp),
                                            )
                                        }
                                    },
                                    label = { Text("Inbox") },
                                )
                                NavigationBarItem(
                                    selected = hubTab == HubTab.PROFILE,
                                    onClick = { hubTab = HubTab.PROFILE },
                                    icon = {
                                        ColaAvatar(
                                            displayName = snapshot.auth.displayName ?: "Account",
                                            initials = avatarInitialsFromName(snapshot.auth.displayName ?: "U", maxChars = 1),
                                            avatarUrl = snapshot.auth.avatarUrl,
                                            localPath = snapshot.auth.avatarLocalPath,
                                            shape = CircleShape,
                                            backgroundColor = MaterialTheme.colorScheme.primary,
                                            fontSize = 11.sp,
                                            modifier = Modifier.size(24.dp),
                                        )
                                    },
                                    label = { Text("Profile") },
                                )
                            }
                        },
                    ) { innerPadding ->
                        Box(
                            modifier = Modifier
                                .fillMaxSize()
                                .padding(bottom = innerPadding.calculateBottomPadding()),
                        ) {
                            when (hubTab) {
                                HubTab.SPACES -> {
                                    SpaceChannelDrawer(
                                        snapshot = snapshot,
                                        compactChannels = settings.compactChannels,
                                        onSelectSpace = { spaceId ->
                                            onEvent(HostEvent.SpaceSelected(spaceId = spaceId))
                                        },
                                        onReorderSpaces = { ids ->
                                            onEvent(HostEvent.ReorderSpaces(spaceIds = ids))
                                        },
                                        onSelectChannel = { spaceId, channelId ->
                                            onEvent(HostEvent.ChannelSelected(spaceId = spaceId, channelId = channelId))
                                            isHubOpen = false
                                        },
                                        onSelectThread = { spaceId, threadId ->
                                            onEvent(HostEvent.ThreadSelected(spaceId = spaceId, threadId = threadId))
                                            isHubOpen = false
                                        },
                                        onOpenSpaceInfo = { spaceId ->
                                            onEvent(HostEvent.OpenSpaceInfoSheet(spaceId = spaceId))
                                        },
                                        onJoinSpaceByInvite = { input ->
                                            onEvent(HostEvent.JoinSpaceByInvite(input = input))
                                        },
                                        onOpenAccount = { hubTab = HubTab.PROFILE },
                                        onOpenSettings = { showSettingsSheet = true },
                                    )
                                }
                                HubTab.NOTIFICATIONS -> {
                                    NotificationsTabContent(
                                        notifications = snapshot.notifications,
                                        unreadCount = snapshot.unreadNotifications,
                                        hasMore = snapshot.hasMoreNotifications,
                                        isLoading = snapshot.isLoadingNotifications,
                                        onOpenNotification = { notifId ->
                                            onEvent(HostEvent.OpenNotification(notificationId = notifId))
                                            isHubOpen = false
                                        },
                                        onEvent = onEvent,
                                    )
                                }
                                HubTab.PROFILE -> {
                                    val auth = snapshot.auth
                                    val authMethodLabel = when (auth.authMethod) {
                                        AuthMethodLabel.OAUTH -> "OAuth"
                                        AuthMethodLabel.APP_PASSWORD -> "App Password"
                                        AuthMethodLabel.DEMO -> "Demo"
                                    }
                                    Box(
                                        modifier = Modifier
                                            .fillMaxSize()
                                            .statusBarsPadding()
                                            .padding(horizontal = 20.dp, vertical = 12.dp),
                                    ) {
                                        AccountProfileSheetContent(
                                            payload = SheetPayload.AccountProfile(
                                                displayName = auth.displayName ?: auth.handle ?: "Account",
                                                handle = auth.handle ?: "",
                                                did = auth.did ?: "",
                                                avatarUrl = auth.avatarUrl,
                                                avatarLocalPath = auth.avatarLocalPath,
                                                description = auth.description,
                                                pronouns = auth.pronouns,
                                                accentColor = auth.accentColor,
                                                bannerColor = auth.bannerColor,
                                                syncBluesky = auth.syncBluesky,
                                                onlineState = auth.onlineState,
                                                statusText = auth.statusText,
                                                statusEmoji = auth.statusEmoji,
                                                canEdit = auth.status == AuthStatus.SignedIn,
                                                pdsUrl = auth.pdsUrl ?: "",
                                                appviewUrl = auth.appviewUrl,
                                                authMethodLabel = authMethodLabel,
                                            ),
                                            onOpenSettings = { showSettingsSheet = true },
                                            onAction = { action ->
                                                when (action) {
                                                    SheetAction.SignOut -> {
                                                        isHubOpen = false
                                                        onEvent(HostEvent.SignOut)
                                                    }
                                                    SheetAction.SwitchToDemo -> {
                                                        isHubOpen = false
                                                        onEvent(HostEvent.EnterDemoMode)
                                                    }
                                                    SheetAction.OpenEditProfile -> {
                                                        onEvent(HostEvent.OpenEditProfileSheet)
                                                    }
                                                    SheetAction.Close -> {
                                                        if (snapshot.activeChannelId.isNotEmpty()) {
                                                            isHubOpen = false
                                                        }
                                                    }
                                                    else -> Unit
                                                }
                                            },
                                            onEvent = onEvent,
                                        )
                                    }
                                }
                            }
                        }
                    }
                }

                if (showSettingsSheet) {
                    val settingsSheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
                    ModalBottomSheet(
                        onDismissRequest = { showSettingsSheet = false },
                        sheetState = settingsSheetState,
                    ) {
                        SettingsSheetContent(
                            snapshot = snapshot,
                            settings = settings,
                            onUpdateSettings = { next ->
                                settings = next
                                saveColaSettings(context, next)
                            },
                            onThemeModeChanged = { mode ->
                                val targetDark = when (mode) {
                                    "dark" -> true
                                    "light" -> false
                                    else -> (context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
                                        Configuration.UI_MODE_NIGHT_YES
                                }
                                onEvent(HostEvent.ThemeChanged(isDark = targetDark))
                            },
                            onRefreshChannel = { onEvent(HostEvent.RefreshChannel) },
                            onDismiss = { showSettingsSheet = false },
                        )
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
                            frequentReactions = snapshot.frequentReactions,
                            channelId = snapshot.activeParentChannelId ?: snapshot.activeChannelId,
                            threads = snapshot.threads,
                            members = snapshot.members,
                            hasMoreThreads = snapshot.hasMoreThreads,
                            isLoadingMoreThreads = snapshot.isLoadingMoreThreads,
                            hasMoreMembers = snapshot.hasMoreMembers,
                            isLoadingMoreMembers = snapshot.isLoadingMoreMembers,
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

                activeImage?.let { img ->
                    NativeImageLightboxDialog(
                        target = img,
                        onDismiss = { activeImage = null },
                    )
                }

                activeVideo?.let { vid ->
                    NativeVideoPlayerDialog(
                        target = vid,
                        onOpenExternal = { onOpenExternalUrl(vid.url) },
                        onDismiss = { activeVideo = null },
                    )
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
    showChannelTopic: Boolean = true,
    onOpenDrawer: () -> Unit,
    onCloseThread: () -> Unit,
    onToggleFollowThread: (String) -> Unit,
    onOpenChannelInfo: () -> Unit,
    onMeasuredHeightDp: (Float) -> Unit,
    modifier: Modifier = Modifier,
) {
    val density = LocalDensity.current
    val surfaceColor = MaterialTheme.colorScheme.surfaceContainerHigh.copy(
        alpha = if (snapshot.isDark) 0.98f else 0.99f,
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
                if (snapshot.connectionStatus != ConnectionStatus.CONNECTED) {
                    Box(
                        modifier = Modifier
                            .size(8.dp)
                            .clip(CircleShape)
                            .background(dotColor),
                    )
                    Spacer(modifier = Modifier.width(8.dp))
                }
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
                        } else if (showChannelTopic && snapshot.channelTopic.isNotBlank()) {
                            snapshot.channelTopic
                        } else {
                            snapshot.spaceName
                        },
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurface.copy(
                            alpha = if (snapshot.isDark) 0.74f else 0.68f,
                        ),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }

            snapshot.activeThread?.let { activeThread ->
                Surface(
                    shape = RoundedCornerShape(999.dp),
                    color = if (activeThread.following) {
                        MaterialTheme.colorScheme.secondaryContainer
                    } else {
                        MaterialTheme.colorScheme.primary
                    },
                    modifier = Modifier
                        .clip(RoundedCornerShape(999.dp))
                        .clickable { onToggleFollowThread(activeThread.id) },
                ) {
                    Text(
                        text = if (activeThread.following) "Following" else "Follow",
                        style = MaterialTheme.typography.labelSmall,
                        fontWeight = FontWeight.SemiBold,
                        color = if (activeThread.following) {
                            MaterialTheme.colorScheme.onSecondaryContainer
                        } else {
                            MaterialTheme.colorScheme.onPrimary
                        },
                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                    )
                }
            }
        }
    }
}

@Composable
private fun NativeImageLightboxDialog(
    target: UiAction.OpenImage,
    onDismiss: () -> Unit,
) {
    val bitmap = rememberColaBitmap(remoteUrl = target.url, localPath = null, maxDimPx = 2048)
    var scale by remember(target.url) { mutableFloatStateOf(1f) }
    var offsetX by remember(target.url) { mutableFloatStateOf(0f) }
    var offsetY by remember(target.url) { mutableFloatStateOf(0f) }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(Color.Black),
        ) {
            if (bitmap != null) {
                Image(
                    bitmap = bitmap,
                    contentDescription = target.alt ?: target.title,
                    contentScale = ContentScale.Fit,
                    modifier = Modifier
                        .fillMaxSize()
                        .pointerInput(target.url) {
                            detectTransformGestures { _, pan, zoom, _ ->
                                val nextScale = (scale * zoom).coerceIn(1f, 5f)
                                scale = nextScale
                                if (nextScale > 1f) {
                                    offsetX += pan.x
                                    offsetY += pan.y
                                } else {
                                    offsetX = 0f
                                    offsetY = 0f
                                }
                            }
                        }
                        .graphicsLayer {
                            scaleX = scale
                            scaleY = scale
                            translationX = offsetX
                            translationY = offsetY
                        },
                )
            } else {
                Text(
                    text = "Loading image…",
                    color = Color.White.copy(alpha = 0.72f),
                    modifier = Modifier.align(Alignment.Center),
                )
            }

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .align(Alignment.TopCenter)
                    .background(Color.Black.copy(alpha = 0.45f))
                    .statusBarsPadding()
                    .padding(horizontal = 12.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = target.title.ifBlank { "Image" },
                    color = Color.White,
                    style = MaterialTheme.typography.titleSmall,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                IconButton(onClick = onDismiss) {
                    Icon(
                        painter = painterResource(R.drawable.ic_phosphor_x),
                        contentDescription = "Close",
                        tint = Color.White,
                    )
                }
            }

            if (!target.alt.isNullOrBlank()) {
                Surface(
                    color = Color.Black.copy(alpha = 0.65f),
                    modifier = Modifier
                        .fillMaxWidth()
                        .align(Alignment.BottomCenter),
                ) {
                    Text(
                        text = target.alt,
                        color = Color.White.copy(alpha = 0.9f),
                        style = MaterialTheme.typography.bodySmall,
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
                    )
                }
            }
        }
    }
}

@Composable
private fun NativeVideoPlayerDialog(
    target: UiAction.PlayVideo,
    onOpenExternal: () -> Unit,
    onDismiss: () -> Unit,
) {
    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(Color.Black),
        ) {
            AndroidView(
                factory = { ctx ->
                    VideoView(ctx).apply {
                        val controller = MediaController(ctx)
                        controller.setAnchorView(this)
                        setMediaController(controller)
                        setVideoURI(Uri.parse(target.url))
                        setOnPreparedListener { mp ->
                            mp.isLooping = false
                            start()
                        }
                    }
                },
                modifier = Modifier
                    .fillMaxWidth()
                    .align(Alignment.Center),
            )

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .align(Alignment.TopCenter)
                    .background(Color.Black.copy(alpha = 0.55f))
                    .statusBarsPadding()
                    .padding(horizontal = 12.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = target.title.ifBlank { "Video" },
                    color = Color.White,
                    style = MaterialTheme.typography.titleSmall,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                TextButton(onClick = onOpenExternal) {
                    Text("Open", color = Color.White)
                }
                IconButton(onClick = onDismiss) {
                    Icon(
                        painter = painterResource(R.drawable.ic_phosphor_x),
                        contentDescription = "Close",
                        tint = Color.White,
                    )
                }
            }
        }
    }
}

@Composable
private fun SheetContent(
    sheet: ActiveSheetSnapshot,
    customEmojis: List<CustomEmojiModel>,
    frequentReactions: List<String>,
    channelId: String,
    threads: List<ThreadSummaryModel>,
    members: List<MemberSummaryModel>,
    hasMoreThreads: Boolean,
    isLoadingMoreThreads: Boolean,
    hasMoreMembers: Boolean,
    isLoadingMoreMembers: Boolean,
    isInThread: Boolean,
    pickedAvatarPath: String?,
    onPickAvatar: () -> Unit,
    onClearPickedAvatar: () -> Unit,
    onOpenReactionPicker: (String) -> Unit,
    onEvent: (HostEvent) -> Unit,
    onAction: (SheetAction) -> Unit,
    onCancelEdit: () -> Unit,
) {
    val isEdgeToEdge = sheet.payload is SheetPayload.SpaceInfo || sheet.payload is SheetPayload.SpaceAdmin
    val fillHeight = sheet.payload is SheetPayload.SpaceAdmin
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .then(if (fillHeight) Modifier.fillMaxHeight() else Modifier)
            .padding(
                horizontal = if (isEdgeToEdge) 0.dp else 20.dp,
                vertical = if (isEdgeToEdge) 0.dp else 8.dp,
            ),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        when (val payload = sheet.payload) {
            is SheetPayload.MessageDetail -> {
                MessageDetailSheetContent(
                    payload = payload,
                    customEmojis = customEmojis,
                    frequentReactions = frequentReactions,
                    isInThread = isInThread,
                    onOpenReactionPicker = onOpenReactionPicker,
                    onAction = onAction,
                )
            }

            is SheetPayload.ChannelInfo -> {
                ChannelInfoSheetContent(
                    payload = payload,
                    channelId = channelId,
                    threads = threads,
                    members = members,
                    hasMoreThreads = hasMoreThreads,
                    isLoadingMoreThreads = isLoadingMoreThreads,
                    hasMoreMembers = hasMoreMembers,
                    isLoadingMoreMembers = isLoadingMoreMembers,
                    onEvent = onEvent,
                    onAction = onAction,
                    modifier = Modifier.weight(1f, fill = false),
                )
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

            is SheetPayload.MessageReactions -> {
                MessageReactionsSheetContent(
                    payload = payload,
                    onEvent = onEvent,
                    modifier = Modifier.weight(1f, fill = false),
                )
            }

            is SheetPayload.UserProfile -> {
                UserProfileSheetContent(
                    payload = payload,
                    onAction = onAction,
                    onEvent = onEvent,
                    modifier = Modifier.weight(1f, fill = false),
                )
            }

            is SheetPayload.SpaceInfo -> {
                SpaceInfoSheetContent(
                    payload = payload,
                    onAction = onAction,
                    onEvent = onEvent,
                    modifier = Modifier.weight(1f, fill = false),
                )
            }

            is SheetPayload.SpaceAdmin -> {
                SpaceAdminSheetContent(
                    payload = payload,
                    onAction = onAction,
                    onEvent = onEvent,
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f),
                )
            }
        }
        Spacer(modifier = Modifier.height(12.dp))
    }
}
