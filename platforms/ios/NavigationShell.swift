import SwiftUI
import UIKit
import AVKit
import AVFoundation

private enum DrawerTab: Hashable {
    case spaces
    case notifications
    case profile
}

private struct IosReactionPickerTarget: Identifiable {
    let sheetId: String
    let messageId: String
    var id: String { "\(sheetId):\(messageId)" }
}

/// SwiftUI NavigationStack compositing native chrome over the embedded GPUI CAMetalLayer.
struct NavigationShell: View {
    @ObservedObject var bridge: ColaBridge
    @Namespace private var glassMorphNamespace
    @State private var drawerOpen = false
    @State private var drawerTab: DrawerTab = .spaces
    @State private var showSettingsSheet = false
    @State private var drawerDragOffset: CGFloat = 0
    @State private var isDraggingDrawer = false
    @State private var showComposerEmojiDrawer = false
    @State private var isEmojiSearchFocused = false
    @State private var observedKeyboardHeight: CGFloat = 0
    @State private var reactionPickerTarget: IosReactionPickerTarget? = nil
    @State private var pendingEmojiInsert: (UInt64, String)? = nil
    @State private var emojiInsertSeq: UInt64 = 0

    @AppStorage("cola.edgeSwipeDrawer") private var edgeSwipeDrawer = true
    @AppStorage("cola.hapticsEnabled") private var hapticsEnabled = true
    @AppStorage("cola.showChannelTopics") private var showChannelTopics = false
    @AppStorage("cola.animateGifs") private var animateGifs = true

    var body: some View {
        let snapshot = bridge.snapshot
        let showAuthGate: Bool = {
            switch snapshot.auth.status {
            case .signedOut, .signingIn: return true
            case .signedIn, .demo: return false
            }
        }()

        if showAuthGate {
            AuthScreen(auth: snapshot.auth, onEvent: bridge.dispatch)
        } else {
            GeometryReader { geo in
                    let drawerWidth = geo.size.width
                    let baseOffset: CGFloat = drawerOpen ? drawerWidth : 0
                    let currentOffset = min(max(baseOffset + drawerDragOffset, 0), drawerWidth)
                    let progress = drawerWidth > 0 ? currentOffset / drawerWidth : 0

                    ZStack(alignment: .leading) {
                        drawerLayer(snapshot: snapshot, drawerWidth: drawerWidth, progress: progress)
                        mainChatPane(
                            snapshot: snapshot,
                            drawerWidth: drawerWidth,
                            baseOffset: baseOffset,
                            currentOffset: currentOffset,
                            progress: progress
                        )
                        sharedBottomDock(snapshot: snapshot, progress: progress)
                    }
                    .onAppear {
                        reportSafeAreas(geo.safeAreaInsets)
                        bridge.dispatch(.setAnimateGifs(enabled: animateGifs))
                    }
                    .onChange(of: geo.safeAreaInsets) { _, insets in reportSafeAreas(insets) }
                    .onChange(of: showComposerEmojiDrawer) { _, open in
                        let drawerHeight = observedKeyboardHeight > 120 ? observedKeyboardHeight : 340
                        bridge.dispatch(.keyboardInsetChanged(
                            height: open ? Float(drawerHeight) : 0,
                            animationDurationMs: 220
                        ))
                    }
                }
                .preferredColorScheme(snapshot.isDark ? .dark : .light)
                .tint(ColaTheme.accent)
                .sheet(item: $reactionPickerTarget) { target in
                    EmojiPickerSheetView(
                        emojiPacks: snapshot.emojiPacks,
                        customEmojis: snapshot.customEmojis,
                        title: "Add Reaction",
                        isDocked: false,
                        onPickUnicode: { glyph in
                            bridge.dispatch(.sheetActionTriggered(
                                sheetId: target.sheetId,
                                action: .toggleReaction(messageId: target.messageId, emoji: glyph)
                            ))
                            reactionPickerTarget = nil
                        },
                        onPickCustomEmoji: { em in
                            bridge.dispatch(.sheetActionTriggered(
                                sheetId: target.sheetId,
                                action: .toggleReaction(messageId: target.messageId, emoji: em.shortcode)
                            ))
                            reactionPickerTarget = nil
                        },
                        onInspectPack: { pack in
                            if let rkey = pack.packRkey, !pack.ownerDid.isEmpty, !rkey.isEmpty {
                                reactionPickerTarget = nil
                                bridge.dispatch(.openEmojiPackSheet(ownerDid: pack.ownerDid, packRkey: rkey))
                            }
                        },
                        onDismiss: { reactionPickerTarget = nil }
                    )
                    .presentationDetents([.large])
                    .presentationBackground(ColaTheme.surface(isDark: snapshot.isDark))
                }
                .sheet(isPresented: $showSettingsSheet) {
                    SettingsSheetView(
                        snapshot: snapshot,
                        onEvent: bridge.dispatch,
                        onDismiss: { showSettingsSheet = false },
                        isEmbedded: false
                    )
                    .presentationBackground(ColaTheme.surface(isDark: snapshot.isDark))
                }
                .sheet(
                    item: Binding(
                        get: { snapshot.activeSheet },
                        set: { newValue in
                            if newValue == nil, let prev = snapshot.activeSheet {
                                bridge.dispatch(.sheetDismissed(id: prev.id))
                            }
                        }
                    )
                ) { sheet in
                    SheetDetailView(
                        sheet: sheet,
                        customEmojis: snapshot.customEmojis,
                        frequentReactions: snapshot.frequentReactions,
                        activeChannelId: snapshot.activeParentChannelId ?? snapshot.activeChannelId,
                        threads: snapshot.threads,
                        members: snapshot.members,
                        hasMoreThreads: snapshot.hasMoreThreads,
                        isLoadingMoreThreads: snapshot.isLoadingMoreThreads,
                        hasMoreMembers: snapshot.hasMoreMembers,
                        isLoadingMoreMembers: snapshot.isLoadingMoreMembers,
                        isInThread: snapshot.activeThread != nil,
                        onOpenReactionPicker: { msgId in
                            reactionPickerTarget = IosReactionPickerTarget(sheetId: sheet.id, messageId: msgId)
                        },
                        onEvent: bridge.dispatch,
                        onAction: { action in
                            bridge.dispatch(.sheetActionTriggered(sheetId: sheet.id, action: action))
                        },
                        onCancelEdit: {
                            bridge.dispatch(.sheetDismissed(id: sheet.id))
                        }
                    )
                    .presentationDetents(
                        {
                            if case let .messageDetail(_, _, _, _, _, _, _, _, threadId, _, _, isMine, _) = sheet.payload {
                                let hasThreadRow = threadId != nil || snapshot.activeThread == nil
                                return [.height((isMine ? 444 : 344) + (hasThreadRow ? 50 : 0))]
                            }
                            return sheet.detent == .large ? [.large] : [.medium, .large]
                        }()
                    )
                    .presentationDragIndicator(.visible)
                    .presentationCornerRadius(28)
                    .presentationBackground(ColaTheme.surface(isDark: snapshot.isDark))
                }
                .fullScreenCover(item: $bridge.activeVideo) { target in
                    NativeVideoPlayerSheet(target: target) {
                        bridge.activeVideo = nil
                    }
                }
                .fullScreenCover(item: $bridge.activeImage) { target in
                    NativeImageLightboxSheet(target: target) {
                        bridge.activeImage = nil
                    }
                }
                .confirmationDialog(
                    "Message Actions",
                    isPresented: Binding(
                        get: { bridge.pendingContextMenu != nil },
                        set: { shown in
                            if !shown, let menu = bridge.pendingContextMenu {
                                bridge.dispatch(.contextMenuDismissed(menuId: menu.id))
                                bridge.pendingContextMenu = nil
                            }
                        }
                    ),
                    titleVisibility: .hidden
                ) {
                    if let menu = bridge.pendingContextMenu {
                        ForEach(menu.items) { item in
                            Button(item.title, role: item.destructive ? .destructive : nil) {
                                bridge.dispatch(.contextMenuItemSelected(menuId: menu.id, itemId: item.id))
                                bridge.pendingContextMenu = nil
                            }
                        }
                    }
                }
        }
    }

    @ViewBuilder
    private func drawerLayer(snapshot: ViewSnapshot, drawerWidth: CGFloat, progress: CGFloat) -> some View {
        Group {
            switch drawerTab {
            case .spaces:
                SpaceChannelDrawer(
                    snapshot: snapshot,
                    onSelectSpace: { bridge.dispatch(.spaceSelected(spaceId: $0)) },
                    onReorderSpaces: { bridge.dispatch(.reorderSpaces(spaceIds: $0)) },
                    onSelectChannel: { spaceId, channelId in
                        bridge.dispatch(.channelSelected(spaceId: spaceId, channelId: channelId))
                        setDrawer(open: false)
                    },
                    onSelectThread: { spaceId, threadId in
                        bridge.dispatch(.threadSelected(spaceId: spaceId, threadId: threadId))
                        setDrawer(open: false)
                    },
                    onOpenSpaceInfo: { spaceId in
                        setDrawer(open: false)
                        bridge.dispatch(.openSpaceInfoSheet(spaceId: spaceId))
                    },
                    onJoinSpaceByInvite: { input in
                        setDrawer(open: false)
                        bridge.dispatch(.joinSpaceByInvite(input: input))
                    }
                )
            case .notifications:
                NotificationsTabView(
                    notifications: snapshot.notifications,
                    unreadCount: snapshot.unreadNotifications,
                    hasMore: snapshot.hasMoreNotifications,
                    isLoading: snapshot.isLoadingNotifications,
                    isDark: snapshot.isDark,
                    onOpenNotification: { notifId in
                        bridge.dispatch(.openNotification(notificationId: notifId))
                        setDrawer(open: false)
                    },
                    onEvent: bridge.dispatch
                )
            case .profile:
                let auth = snapshot.auth
                ScrollView {
                    AccountProfileSheetView(
                        displayName: auth.displayName ?? auth.handle ?? "Account",
                        handle: auth.handle ?? "",
                        did: auth.did ?? "",
                        avatarUrl: auth.avatarUrl,
                        avatarLocalPath: auth.avatarLocalPath,
                        descriptionText: auth.description,
                        pronouns: auth.pronouns,
                        accentColor: auth.accentColor,
                        bannerColor: auth.bannerColor,
                        onlineState: auth.onlineState,
                        statusText: auth.statusText,
                        statusEmoji: auth.statusEmoji,
                        canEdit: auth.status == .signedIn,
                        pdsUrl: auth.pdsUrl ?? "",
                        appviewUrl: auth.appviewUrl,
                        authMethodLabel: auth.authMethod == .oauth ? "OAuth" : (auth.authMethod == .demo ? "Demo" : "App Password"),
                        onOpenSettings: {
                            showSettingsSheet = true
                        },
                        onAction: { action in
                            switch action {
                            case .signOut:
                                setDrawer(open: false)
                                bridge.dispatch(.signOut)
                            case .switchToDemo:
                                setDrawer(open: false)
                                bridge.dispatch(.enterDemoMode)
                            case .openEditProfile:
                                bridge.dispatch(.openAccountSheet)
                            case .close:
                                withAnimation(.easeInOut(duration: 0.18)) { drawerTab = .spaces }
                            default:
                                break
                            }
                        },
                        onEvent: bridge.dispatch
                    )
                    .padding(20)
                    .padding(.bottom, 88)
                }
                .background(ColaTheme.surface(isDark: snapshot.isDark).ignoresSafeArea())
            }
        }
        .frame(width: drawerWidth)
        .overlay(alignment: .trailing) {
            LinearGradient(
                colors: [.clear, Color.black.opacity((snapshot.isDark ? 0.42 : 0.16) * progress)],
                startPoint: .leading,
                endPoint: .trailing
            )
            .frame(width: 18)
            .ignoresSafeArea()
            .allowsHitTesting(false)
        }
        .offset(x: -drawerWidth * 0.18 * (1 - progress))
        .opacity(progress > 0.001 ? 1 : 0)
        .allowsHitTesting(drawerOpen)
        .simultaneousGesture(
            DragGesture(minimumDistance: 12, coordinateSpace: .global)
                .onChanged { value in
                    guard drawerOpen else { return }
                    let dx = value.translation.width
                    let dy = value.translation.height
                    if !isDraggingDrawer {
                        guard dx < 0, abs(dx) > abs(dy) else { return }
                        isDraggingDrawer = true
                    }
                    drawerDragOffset = dx
                }
                .onEnded { value in
                    guard isDraggingDrawer else { return }
                    isDraggingDrawer = false
                    let predictedEnd = drawerWidth + value.predictedEndTranslation.width
                    setDrawer(open: predictedEnd > drawerWidth * 0.65)
                }
        )
    }

    @ViewBuilder
    private func mainChatPane(
        snapshot: ViewSnapshot,
        drawerWidth: CGFloat,
        baseOffset: CGFloat,
        currentOffset: CGFloat,
        progress: CGFloat
    ) -> some View {
        ZStack(alignment: .leading) {
            #if DEBUG
            if ProcessInfo.processInfo.environment["XCODE_RUNNING_FOR_PREVIEWS"] == "1" {
                PreviewMockFeedView(isDark: snapshot.isDark)
                    .ignoresSafeArea()
            } else {
                GPUIHostView()
                    .ignoresSafeArea()
            }
            #else
            GPUIHostView()
                .ignoresSafeArea()
            #endif

            VStack(spacing: 0) {
                topScrollFade(isDark: snapshot.isDark)
                Spacer()
            }
            .ignoresSafeArea(edges: .top)
            .allowsHitTesting(false)

            VStack(spacing: 0) {
                floatingTopBar(snapshot: snapshot)
                    .background(
                        GeometryReader { barGeo in
                            Color.clear
                                .onAppear {
                                    bridge.dispatch(.topChromeHeightChanged(height: Float(barGeo.size.height)))
                                }
                                .onChange(of: barGeo.size.height) { _, h in
                                    bridge.dispatch(.topChromeHeightChanged(height: Float(h)))
                                }
                        }
                    )
                Spacer()
            }

            if progress > 0.001 {
                Color.black.opacity(0.42 * progress)
                    .ignoresSafeArea()
                    .onTapGesture {
                        setDrawer(open: false)
                    }
                    .gesture(
                        DragGesture(minimumDistance: 8, coordinateSpace: .global)
                            .onChanged { value in
                                drawerDragOffset = value.translation.width
                            }
                            .onEnded { value in
                                let predictedEnd = baseOffset + value.predictedEndTranslation.width
                                setDrawer(open: predictedEnd > drawerWidth * 0.42)
                            }
                    )
            }

            if !drawerOpen && edgeSwipeDrawer {
                Color.clear
                    .frame(width: 28)
                    .contentShape(Rectangle())
                    .ignoresSafeArea(edges: .leading)
                    .gesture(
                        DragGesture(minimumDistance: 8, coordinateSpace: .global)
                            .onChanged { value in
                                let dx = value.translation.width
                                let dy = value.translation.height
                                if !isDraggingDrawer {
                                    guard dx > 0, abs(dx) > abs(dy) else { return }
                                    isDraggingDrawer = true
                                    dismissKeyboard()
                                    showComposerEmojiDrawer = false
                                }
                                drawerDragOffset = dx
                            }
                            .onEnded { value in
                                guard isDraggingDrawer else { return }
                                isDraggingDrawer = false
                                let predictedEnd = baseOffset + value.predictedEndTranslation.width
                                setDrawer(open: predictedEnd > drawerWidth * 0.42)
                            }
                    )
            }
        }
        .offset(x: currentOffset)
        .shadow(color: .black.opacity((snapshot.isDark ? 0.36 : 0.2) * progress), radius: 16, x: -6, y: 0)
    }

    @ViewBuilder
    private func sharedBottomDock(snapshot: ViewSnapshot, progress: CGFloat) -> some View {
        let emojiDrawerHeight: CGFloat = observedKeyboardHeight > 120 ? observedKeyboardHeight : 340
        let composerOpacity = max(0.0, 1.0 - progress * 1.8)
        let navbarOpacity = max(0.0, (progress - 0.35) / 0.65)
        let isNavbarMode = drawerOpen || progress > 0.45

        VStack(spacing: 0) {
            Spacer(minLength: 0)
            if !snapshot.typingUsers.isEmpty && !isNavbarMode {
                let typingLabel: String = {
                    if snapshot.typingUsers.count == 1 {
                        return "\(snapshot.typingUsers[0]) is typing…"
                    } else if snapshot.typingUsers.count == 2 {
                        return "\(snapshot.typingUsers[0]) and \(snapshot.typingUsers[1]) are typing…"
                    } else {
                        return "\(snapshot.typingUsers[0]) and \(snapshot.typingUsers.count - 1) others are typing…"
                    }
                }()
                Text(typingLabel)
                    .font(.cola(.caption2))
                    .foregroundStyle(Color.primary.opacity(snapshot.isDark ? 0.72 : 0.65))
                    .lineLimit(1)
                    .padding(.horizontal, 20)
                    .padding(.top, 6)
                    .padding(.bottom, 2)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(
                        LinearGradient(
                            stops: [
                                .init(color: .clear, location: 0.0),
                                .init(color: ColaTheme.canvas(isDark: snapshot.isDark).opacity(0.94), location: 0.45),
                                .init(color: ColaTheme.canvas(isDark: snapshot.isDark), location: 1.0),
                            ],
                            startPoint: .top,
                            endPoint: .bottom
                        )
                    )
            }
            sharedBottomBarRow(
                snapshot: snapshot,
                progress: progress,
                composerOpacity: composerOpacity,
                navbarOpacity: navbarOpacity,
                isNavbarMode: isNavbarMode
            )
            .padding(.horizontal, 12)
            .padding(.top, 6)
            .padding(.bottom, 8)

            if showComposerEmojiDrawer && progress < 0.2 {
                EmojiPickerSheetView(
                    emojiPacks: snapshot.emojiPacks,
                    customEmojis: snapshot.customEmojis,
                    isDocked: true,
                    onSearchFocusChanged: { focused in
                        isEmojiSearchFocused = focused
                    },
                    onPickUnicode: { glyph in
                        emojiInsertSeq += 1
                        pendingEmojiInsert = (emojiInsertSeq, glyph)
                    },
                    onPickCustomEmoji: { em in
                        emojiInsertSeq += 1
                        pendingEmojiInsert = (emojiInsertSeq, "\(em.shortcode) ")
                    },
                    onInspectPack: { pack in
                        if let rkey = pack.packRkey, !pack.ownerDid.isEmpty, !rkey.isEmpty {
                            isEmojiSearchFocused = false
                            withAnimation(.spring(response: 0.28, dampingFraction: 0.9)) {
                                showComposerEmojiDrawer = false
                            }
                            bridge.dispatch(.openEmojiPackSheet(ownerDid: pack.ownerDid, packRkey: rkey))
                        }
                    },
                    onDismiss: {
                        isEmojiSearchFocused = false
                        withAnimation(.spring(response: 0.28, dampingFraction: 0.9)) {
                            showComposerEmojiDrawer = false
                        }
                    }
                )
                .frame(height: isEmojiSearchFocused ? min(emojiDrawerHeight, 220) : emojiDrawerHeight)
                .background(
                    ColaTheme.surface(isDark: snapshot.isDark)
                        .ignoresSafeArea(edges: .bottom)
                )
                .overlay(alignment: .top) {
                    Rectangle()
                        .fill(ColaTheme.hairline(isDark: snapshot.isDark))
                        .frame(height: 1)
                }
                .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
    }

    @ViewBuilder
    private func sharedBottomBarRow(
        snapshot: ViewSnapshot,
        progress: CGFloat,
        composerOpacity: Double,
        navbarOpacity: Double,
        isNavbarMode: Bool
    ) -> some View {
        let content = HStack(spacing: isNavbarMode ? 12 : 0) {
            ZStack {
                ComposerDock(
                    composer: snapshot.composer,
                    members: snapshot.members,
                    channels: snapshot.channels,
                    customEmojis: snapshot.customEmojis,
                    emojiPacks: snapshot.emojiPacks,
                    isDark: snapshot.isDark,
                    onOpenEmojiPicker: {
                        if showComposerEmojiDrawer {
                            isEmojiSearchFocused = false
                            withAnimation(.spring(response: 0.28, dampingFraction: 0.9)) {
                                showComposerEmojiDrawer = false
                            }
                        } else {
                            isEmojiSearchFocused = false
                            dismissKeyboard()
                            withAnimation(.spring(response: 0.28, dampingFraction: 0.9)) {
                                showComposerEmojiDrawer = true
                            }
                        }
                    },
                    isEmojiPickerOpen: showComposerEmojiDrawer,
                    pendingEmojiInsert: pendingEmojiInsert,
                    onConsumeEmojiInsert: { pendingEmojiInsert = nil },
                    onKeyboardHeightChanged: { height in
                        if height > 120 {
                            observedKeyboardHeight = height
                            DispatchQueue.main.async {
                                if showComposerEmojiDrawer && !isEmojiSearchFocused {
                                    withAnimation(.spring(response: 0.28, dampingFraction: 0.9)) {
                                        showComposerEmojiDrawer = false
                                    }
                                }
                            }
                        }
                    },
                    useOwnGlassBackground: false,
                    onEvent: bridge.dispatch
                )
                .opacity(composerOpacity)
                .allowsHitTesting(progress < 0.45)

                drawerTabBar(snapshot: snapshot)
                    .opacity(navbarOpacity)
                    .allowsHitTesting(progress >= 0.45)
            }
            .frame(maxWidth: .infinity)
            .colaGlassRoundedRect(
                isDark: snapshot.isDark,
                cornerRadius: isNavbarMode ? 28 : 25,
                interactive: isNavbarMode
            )
            .colaGlassMorph(id: "bottom-main-pill", in: glassMorphNamespace)

            if isNavbarMode {
                Button {
                    setDrawer(open: false)
                } label: {
                    PhosphorIcon(name: "ic_phosphor_caret_right", size: 18)
                        .foregroundStyle(.primary)
                        .frame(width: 48, height: 48)
                }
                .buttonStyle(.plain)
                .colaGlassCapsule(isDark: snapshot.isDark)
                .colaGlassMorph(id: "bottom-back-pill", in: glassMorphNamespace)
                .accessibilityLabel("Back to chat")
            }
        }
        .animation(.spring(response: 0.42, dampingFraction: 0.82), value: isNavbarMode)

        if #available(iOS 26.0, *) {
            GlassEffectContainer(spacing: 4) {
                content
            }
        } else {
            content
        }
    }

    @ViewBuilder
    private func drawerTabBar(snapshot: ViewSnapshot) -> some View {
        HStack(spacing: 4) {
            drawerTabButton(tab: .spaces, label: "Spaces") {
                PhosphorIcon(name: "ic_phosphor_hash", size: 17)
            }
            drawerTabButton(tab: .notifications, label: "Inbox") {
                ZStack(alignment: .topTrailing) {
                    Image(systemName: drawerTab == .notifications ? "bell.fill" : "bell")
                        .font(.system(size: 16, weight: .medium))
                    if snapshot.unreadNotifications > 0 {
                        Text(snapshot.unreadNotifications > 99 ? "99+" : "\(snapshot.unreadNotifications)")
                            .font(.cola(size: 9, weight: .bold))
                            .foregroundStyle(.white)
                            .padding(.horizontal, 4)
                            .padding(.vertical, 1)
                            .background(Capsule().fill(Color.red))
                            .offset(x: 9, y: -6)
                    }
                }
            }
            drawerTabButton(tab: .profile, label: "Profile") {
                ZStack(alignment: .bottomTrailing) {
                    ColaAvatarView(
                        initials: String((snapshot.auth.displayName ?? "U").prefix(1)).uppercased(),
                        remoteUrl: snapshot.auth.avatarUrl,
                        localPath: snapshot.auth.avatarLocalPath,
                        size: 22,
                        cornerRadius: 11,
                        background: ColaTheme.accent
                    )
                    Circle()
                        .fill(colaPresenceColor(for: snapshot.auth.onlineState))
                        .frame(width: 7, height: 7)
                }
            }
        }
        .padding(.horizontal, 6)
        .padding(.vertical, 5)
    }

    @ViewBuilder
    private func drawerTabButton<Icon: View>(
        tab: DrawerTab,
        label: String,
        @ViewBuilder icon: () -> Icon
    ) -> some View {
        let selected = drawerTab == tab
        Button {
            if hapticsEnabled && !selected {
                UISelectionFeedbackGenerator().selectionChanged()
            }
            withAnimation(.spring(response: 0.36, dampingFraction: 0.82)) {
                drawerTab = tab
            }
            if tab == .notifications {
                bridge.dispatch(.refreshNotifications)
            }
        } label: {
            HStack(spacing: 6) {
                icon()
                Text(label)
                    .font(.cola(size: 14.5, weight: selected ? .semibold : .medium))
                    .lineLimit(1)
                    .minimumScaleFactor(0.85)
            }
            .foregroundStyle(selected ? ColaTheme.accent : .primary.opacity(0.75))
            .frame(maxWidth: .infinity)
            .frame(height: 38)
            .contentShape(Capsule())
            .background {
                if selected {
                    if #available(iOS 26.0, *) {
                        Capsule()
                            .fill(ColaTheme.accent.opacity(0.18))
                            .glassEffect(.regular.tint(ColaTheme.accent.opacity(0.22)).interactive(), in: .capsule)
                            .matchedGeometryEffect(id: "drawer-active-tab", in: glassMorphNamespace)
                    } else {
                        Capsule()
                            .fill(ColaTheme.accent.opacity(0.18))
                            .matchedGeometryEffect(id: "drawer-active-tab", in: glassMorphNamespace)
                    }
                }
            }
        }
        .buttonStyle(.plain)
    }

    private func dismissKeyboard() {
        UIApplication.shared.sendAction(
            #selector(UIResponder.resignFirstResponder),
            to: nil,
            from: nil,
            for: nil
        )
    }

    private func setDrawer(open: Bool) {
        if open {
            dismissKeyboard()
            showComposerEmojiDrawer = false
        }
        if open != drawerOpen && hapticsEnabled {
            UIImpactFeedbackGenerator(style: .light).impactOccurred()
        }
        withAnimation(.spring(response: 0.32, dampingFraction: 0.86, blendDuration: 0)) {
            drawerOpen = open
            drawerDragOffset = 0
        }
    }

    @ViewBuilder
    private func topScrollFade(isDark: Bool) -> some View {
        let base = ColaTheme.canvas(isDark: isDark)

        ZStack {
            // tier 1: widest reach, lightest blur tail
            Rectangle()
                .fill(.ultraThinMaterial)
                .mask(
                    LinearGradient(
                        stops: [
                            .init(color: .black, location: 0.0),
                            .init(color: .black.opacity(0.78), location: 0.42),
                            .init(color: .black.opacity(0.28), location: 0.76),
                            .init(color: .clear, location: 1.0),
                        ],
                        startPoint: .top,
                        endPoint: .bottom
                    )
                )

            // tier 2: mid-range medium blur boost
            Rectangle()
                .fill(.thinMaterial)
                .mask(
                    LinearGradient(
                        stops: [
                            .init(color: .black, location: 0.0),
                            .init(color: .black.opacity(0.65), location: 0.30),
                            .init(color: .clear, location: 0.68),
                        ],
                        startPoint: .top,
                        endPoint: .bottom
                    )
                )

            // tier 3: heavy top-edge frosting right behind the status bar / header
            Rectangle()
                .fill(.regularMaterial)
                .mask(
                    LinearGradient(
                        stops: [
                            .init(color: .black.opacity(0.9), location: 0.0),
                            .init(color: .black.opacity(0.4), location: 0.22),
                            .init(color: .clear, location: 0.45),
                        ],
                        startPoint: .top,
                        endPoint: .bottom
                    )
                )

            // eased canvas tint wash so dark/light theme still blends into the chrome
            LinearGradient(
                stops: [
                    .init(color: base, location: 0.0),
                    .init(color: base.opacity(0.98), location: 0.48),
                    .init(color: base.opacity(0.76), location: 0.70),
                    .init(color: base.opacity(0.28), location: 0.88),
                    .init(color: .clear, location: 1.0),
                ],
                startPoint: .top,
                endPoint: .bottom
            )
        }
        .frame(height: 124)
        .allowsHitTesting(false)
    }

    @ViewBuilder
    private func floatingTopBar(snapshot: ViewSnapshot) -> some View {
        let isInThread = snapshot.activeThread != nil
        let subtitle: String = {
            if isInThread {
                return "#\(snapshot.activeParentChannelName ?? "channel") · \(snapshot.spaceName)"
            }
            if showChannelTopics,
               let topic = snapshot.channels.first(where: { $0.id == snapshot.activeChannelId })?.topic,
               !topic.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                return topic
            }
            return snapshot.spaceName
        }()

        HStack(spacing: 10) {
            if isInThread {
                Button { bridge.dispatch(.closeThread) } label: {
                    Image(systemName: "chevron.left")
                        .font(.system(size: 16, weight: .semibold))
                        .foregroundStyle(.primary)
                        .padding(6)
                }
                .buttonStyle(.plain)
            } else {
                Button { setDrawer(open: !drawerOpen) } label: {
                    PhosphorIcon(name: "ic_phosphor_list", size: 18)
                        .foregroundStyle(.primary)
                        .padding(6)
                }
                .buttonStyle(.plain)
            }
            Button { bridge.dispatch(.openChannelInfoSheet) } label: {
                HStack(spacing: 8) {
                    if snapshot.connectionStatus != .connected {
                        Circle()
                            .fill(snapshot.connectionStatus == .offline ? Color.red : Color.orange)
                            .frame(width: 8, height: 8)
                    }
                    VStack(alignment: .leading, spacing: 1) {
                        Text(isInThread ? snapshot.channelName : "#\(snapshot.channelName)")
                            .font(.cola(.subheadline, weight: .semibold))
                            .lineLimit(1)
                        Text(subtitle)
                            .font(.cola(.caption2))
                            .foregroundStyle(Color.primary.opacity(snapshot.isDark ? 0.72 : 0.66))
                            .lineLimit(1)
                    }
                }
            }
            .buttonStyle(.plain)
            Spacer()
            if let activeThread = snapshot.activeThread {
                Button {
                    bridge.dispatch(.toggleFollowThread(threadId: activeThread.id))
                } label: {
                    Text(activeThread.following ? "Following" : "Follow")
                        .font(.cola(.caption, weight: .semibold))
                        .foregroundStyle(activeThread.following ? Color.primary : Color.white)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 5)
                        .background(
                            Capsule().fill(
                                activeThread.following
                                    ? Color.primary.opacity(0.12)
                                    : ColaTheme.accent
                            )
                        )
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 8)
        .colaGlassCapsule(isDark: snapshot.isDark)
        .padding(.horizontal, 12)
        .padding(.vertical, 8)
    }

    private func reportSafeAreas(_ insets: EdgeInsets) {
        bridge.dispatch(.safeAreaChanged(
            top: Float(insets.top),
            bottom: Float(insets.bottom),
            left: Float(insets.leading),
            right: Float(insets.trailing)
        ))
    }
}

private struct SheetDetailView: View {
    let sheet: ActiveSheetSnapshot
    var customEmojis: [CustomEmojiModel] = []
    var frequentReactions: [String] = []
    var activeChannelId: String = ""
    var threads: [ThreadSummaryModel] = []
    var members: [MemberSummaryModel] = []
    var hasMoreThreads: Bool = false
    var isLoadingMoreThreads: Bool = false
    var hasMoreMembers: Bool = false
    var isLoadingMoreMembers: Bool = false
    var isInThread: Bool = false
    var onOpenReactionPicker: (String) -> Void = { _ in }
    let onEvent: (HostEvent) -> Void
    let onAction: (SheetAction) -> Void
    let onCancelEdit: () -> Void

    private var isEdgeToEdge: Bool {
        switch sheet.payload {
        case .spaceInfo, .spaceAdmin:
            return true
        default:
            return false
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            switch sheet.payload {
            case let .messageDetail(messageId, authorName, authorHandle, authorAvatarUrl, authorAvatarLocalPath, timestamp, body, threadReplyCount, threadId, reactions, bridgedSource, isMine, edited):
                MessageDetailSheetView(
                    messageId: messageId,
                    authorName: authorName,
                    authorHandle: authorHandle,
                    authorAvatarUrl: authorAvatarUrl,
                    authorAvatarLocalPath: authorAvatarLocalPath,
                    timestamp: timestamp,
                    previewText: body,
                    reactions: reactions,
                    customEmojis: customEmojis,
                    frequentReactions: frequentReactions,
                    bridgedSource: bridgedSource,
                    isMine: isMine,
                    edited: edited,
                    threadId: threadId,
                    threadReplyCount: threadReplyCount,
                    isInThread: isInThread,
                    onOpenReactionPicker: { onOpenReactionPicker(messageId) },
                    onAction: onAction
                )
            case let .channelInfo(spaceName, channelName, topic, memberCount, _, thread, isMuted):
                ChannelInfoSheetView(
                    spaceName: spaceName,
                    channelName: channelName,
                    topic: topic,
                    memberCount: memberCount,
                    thread: thread,
                    channelId: activeChannelId,
                    threads: threads,
                    members: members,
                    hasMoreThreads: hasMoreThreads,
                    isLoadingMoreThreads: isLoadingMoreThreads,
                    hasMoreMembers: hasMoreMembers,
                    isLoadingMoreMembers: isLoadingMoreMembers,
                    isMuted: isMuted,
                    onEvent: onEvent,
                    onAction: onAction
                )
            case let .accountProfile(displayName, handle, did, avatarUrl, avatarLocalPath, description, pronouns, accentColor, bannerColor, _, onlineState, statusText, statusEmoji, canEdit, pdsUrl, appviewUrl, authMethodLabel):
                AccountProfileSheetView(
                    displayName: displayName,
                    handle: handle,
                    did: did,
                    avatarUrl: avatarUrl,
                    avatarLocalPath: avatarLocalPath,
                    descriptionText: description,
                    pronouns: pronouns,
                    accentColor: accentColor,
                    bannerColor: bannerColor,
                    onlineState: onlineState,
                    statusText: statusText,
                    statusEmoji: statusEmoji,
                    canEdit: canEdit,
                    pdsUrl: pdsUrl,
                    appviewUrl: appviewUrl,
                    authMethodLabel: authMethodLabel,
                    onAction: onAction,
                    onEvent: onEvent
                )
            case let .editProfile(displayName, handle, description, pronouns, avatarUrl, avatarLocalPath, accentColor, bannerColor, syncBluesky, onlineState, statusText, statusEmoji, isSaving, error):
                EditProfileSheetView(
                    displayName: displayName,
                    handle: handle,
                    description: description,
                    pronouns: pronouns,
                    avatarUrl: avatarUrl,
                    avatarLocalPath: avatarLocalPath,
                    accentColor: accentColor,
                    bannerColor: bannerColor,
                    syncBluesky: syncBluesky,
                    onlineState: onlineState,
                    statusText: statusText,
                    statusEmoji: statusEmoji,
                    isSaving: isSaving,
                    error: error,
                    onEvent: onEvent,
                    onCancel: onCancelEdit
                )
            case let .emojiPack(packUri, ownerDid, name, description, emojis, focusedEmoji, isFollowed, isLoading, isUpdating, error, webUrl):
                EmojiPackSheetView(
                    packUri: packUri,
                    ownerDid: ownerDid,
                    name: name,
                    descriptionText: description,
                    emojis: emojis,
                    focusedEmoji: focusedEmoji,
                    isFollowed: isFollowed,
                    isLoading: isLoading,
                    isUpdating: isUpdating,
                    error: error,
                    webUrl: webUrl,
                    onAction: onAction
                )
            case let .messageReactions(_, initialEmoji, reactions, isLoading):
                MessageReactionsSheetView(
                    initialEmoji: initialEmoji,
                    reactions: reactions,
                    isLoading: isLoading,
                    onEvent: onEvent
                )
            case let .userProfile(did, displayName, handle, avatarUrl, avatarLocalPath, description, pronouns, accentColor, bannerColor, onlineState, statusText, statusEmoji, isBot, isLoading, spaceId, canKick, canBan, canManageRoles, memberRoles, spaceRoles):
                UserProfileSheetView(
                    did: did,
                    displayName: displayName,
                    handle: handle,
                    avatarUrl: avatarUrl,
                    avatarLocalPath: avatarLocalPath,
                    descriptionText: description,
                    pronouns: pronouns,
                    accentColor: accentColor,
                    bannerColor: bannerColor,
                    onlineState: onlineState,
                    statusText: statusText,
                    statusEmoji: statusEmoji,
                    isBot: isBot,
                    isLoading: isLoading,
                    spaceId: spaceId,
                    canKick: canKick,
                    canBan: canBan,
                    canManageRoles: canManageRoles,
                    memberRoles: memberRoles,
                    spaceRoles: spaceRoles,
                    onAction: onAction,
                    onEvent: onEvent
                )
            case let .spaceInfo(spaceId, name, handle, description, memberCount, iconUrl, iconLocalPath, bannerUrl, bannerLocalPath, inviteUrl, isCreatingInvite, isLeaving, error, canLeave, isMuted, canManageSpace):
                SpaceInfoSheetView(
                    spaceId: spaceId,
                    name: name,
                    handle: handle,
                    descriptionText: description,
                    memberCount: memberCount,
                    iconUrl: iconUrl,
                    iconLocalPath: iconLocalPath,
                    bannerUrl: bannerUrl,
                    bannerLocalPath: bannerLocalPath,
                    inviteUrl: inviteUrl,
                    isCreatingInvite: isCreatingInvite,
                    isLeaving: isLeaving,
                    error: error,
                    canLeave: canLeave,
                    isMuted: isMuted,
                    canManageSpace: canManageSpace,
                    onAction: onAction,
                    onEvent: onEvent
                )
            case let .spaceAdmin(spaceId, name, description, requiresApprovalToJoin, linkEmbeds, permissions, categories, channels, invitations, roles, bans, modLog, applications, isLoading, isBusy, error):
                SpaceAdminSheetView(
                    spaceId: spaceId,
                    name: name,
                    descriptionText: description,
                    requiresApprovalToJoin: requiresApprovalToJoin,
                    linkEmbeds: linkEmbeds,
                    permissions: permissions,
                    categories: categories,
                    channels: channels,
                    invitations: invitations,
                    roles: roles,
                    bans: bans,
                    modLog: modLog,
                    applications: applications,
                    isLoading: isLoading,
                    isBusy: isBusy,
                    error: error,
                    onAction: onAction,
                    onEvent: onEvent
                )
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .padding(isEdgeToEdge ? 0 : 20)
    }
}

private struct NativeImageLightboxSheet: View {
    let target: ImageLightboxTarget
    let onDismiss: () -> Void

    @State private var scale: CGFloat = 1
    @State private var lastScale: CGFloat = 1
    @State private var offset: CGSize = .zero
    @State private var lastOffset: CGSize = .zero

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()

            AsyncImage(url: target.url) { phase in
                switch phase {
                case .empty:
                    ProgressView()
                        .tint(.white)
                case let .success(image):
                    image
                        .resizable()
                        .scaledToFit()
                        .scaleEffect(scale)
                        .offset(offset)
                        .gesture(
                            MagnificationGesture()
                                .onChanged { value in
                                    scale = min(max(lastScale * value, 1), 5)
                                }
                                .onEnded { _ in
                                    lastScale = scale
                                    if scale <= 1.01 {
                                        withAnimation(.spring(response: 0.25, dampingFraction: 0.85)) {
                                            scale = 1
                                            lastScale = 1
                                            offset = .zero
                                            lastOffset = .zero
                                        }
                                    }
                                }
                        )
                        .simultaneousGesture(
                            DragGesture()
                                .onChanged { value in
                                    if scale > 1.01 {
                                        offset = CGSize(
                                            width: lastOffset.width + value.translation.width,
                                            height: lastOffset.height + value.translation.height
                                        )
                                    } else if value.translation.height > 0 {
                                        offset = CGSize(width: 0, height: value.translation.height)
                                    }
                                }
                                .onEnded { value in
                                    if scale > 1.01 {
                                        lastOffset = offset
                                    } else if value.translation.height > 110 {
                                        onDismiss()
                                    } else {
                                        withAnimation(.spring(response: 0.25, dampingFraction: 0.85)) {
                                            offset = .zero
                                            lastOffset = .zero
                                        }
                                    }
                                }
                        )
                        .onTapGesture(count: 2) {
                            withAnimation(.spring(response: 0.25, dampingFraction: 0.85)) {
                                if scale > 1.01 {
                                    scale = 1
                                    lastScale = 1
                                    offset = .zero
                                    lastOffset = .zero
                                } else {
                                    scale = 2.5
                                    lastScale = 2.5
                                }
                            }
                        }
                case .failure:
                    VStack(spacing: 8) {
                        Image(systemName: "photo")
                            .font(.system(size: 32))
                            .foregroundStyle(.white.opacity(0.6))
                        Text("Could not load image")
                            .font(.cola(.subheadline))
                            .foregroundStyle(.white.opacity(0.75))
                    }
                @unknown default:
                    EmptyView()
                }
            }
            .ignoresSafeArea()

            VStack {
                HStack(spacing: 10) {
                    Button(action: onDismiss) {
                        Image(systemName: "xmark")
                            .font(.system(size: 14, weight: .semibold))
                            .foregroundStyle(.white)
                            .frame(width: 34, height: 34)
                            .background(.black.opacity(0.6), in: Circle())
                            .overlay(Circle().stroke(.white.opacity(0.22), lineWidth: 1))
                    }
                    .accessibilityLabel("Close image")

                    if !target.title.isEmpty {
                        Text(target.title)
                            .font(.cola(.subheadline).weight(.semibold))
                            .foregroundStyle(.white)
                            .lineLimit(1)
                            .padding(.horizontal, 10)
                            .padding(.vertical, 6)
                            .background(.black.opacity(0.55), in: Capsule())
                    }

                    Spacer(minLength: 0)

                    ShareLink(item: target.url) {
                        Image(systemName: "square.and.arrow.up")
                            .font(.system(size: 14, weight: .semibold))
                            .foregroundStyle(.white)
                            .frame(width: 34, height: 34)
                            .background(.black.opacity(0.6), in: Circle())
                            .overlay(Circle().stroke(.white.opacity(0.22), lineWidth: 1))
                    }
                    .accessibilityLabel("Share image")
                }
                .padding(.horizontal, 16)
                .padding(.top, 10)

                Spacer(minLength: 0)

                if let alt = target.alt?.trimmingCharacters(in: .whitespacesAndNewlines), !alt.isEmpty {
                    Text(alt)
                        .font(.cola(.footnote))
                        .foregroundStyle(.white.opacity(0.92))
                        .multilineTextAlignment(.leading)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, 14)
                        .padding(.vertical, 10)
                        .background(.black.opacity(0.62), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                        .padding(.horizontal, 16)
                        .padding(.bottom, 14)
                }
            }
        }
    }
}

private struct NativeVideoPlayerView: UIViewControllerRepresentable {
    let url: URL

    func makeUIViewController(context: Context) -> AVPlayerViewController {
        try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .moviePlayback)
        try? AVAudioSession.sharedInstance().setActive(true)

        let controller = AVPlayerViewController()
        let player = AVPlayer(url: url)
        controller.player = player
        controller.showsPlaybackControls = true
        controller.allowsPictureInPicturePlayback = true
        player.play()
        return controller
    }

    func updateUIViewController(_ uiViewController: AVPlayerViewController, context: Context) {}

    static func dismantleUIViewController(_ uiViewController: AVPlayerViewController, coordinator: ()) {
        uiViewController.player?.pause()
        uiViewController.player?.replaceCurrentItem(with: nil)
    }
}

private struct NativeVideoPlayerSheet: View {
    let target: VideoPlayerTarget
    let onDismiss: () -> Void

    var body: some View {
        ZStack(alignment: .topLeading) {
            Color.black.ignoresSafeArea()
            NativeVideoPlayerView(url: target.url)
                .ignoresSafeArea()

            HStack(spacing: 10) {
                Button(action: onDismiss) {
                    Image(systemName: "xmark")
                        .font(.system(size: 14, weight: .semibold))
                        .foregroundStyle(.white)
                        .frame(width: 34, height: 34)
                        .background(.black.opacity(0.6), in: Circle())
                        .overlay(Circle().stroke(.white.opacity(0.22), lineWidth: 1))
                }
                .accessibilityLabel("Close video")

                if !target.title.isEmpty {
                    Text(target.title)
                        .font(.cola(.subheadline).weight(.semibold))
                        .foregroundStyle(.white)
                        .lineLimit(1)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 6)
                        .background(.black.opacity(0.55), in: Capsule())
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 16)
            .padding(.top, 10)
        }
    }
}

#if DEBUG
#Preview("Chat — Dark") {
    NavigationShell(bridge: ColaBridge(previewSnapshot: ColaPreviewData.snapshot(isDark: true)))
}

#Preview("Chat — Light") {
    NavigationShell(bridge: ColaBridge(previewSnapshot: ColaPreviewData.snapshot(isDark: false)))
}
#endif
