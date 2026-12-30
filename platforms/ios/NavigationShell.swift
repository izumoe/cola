import SwiftUI

private struct IosReactionPickerTarget: Identifiable {
    let sheetId: String
    let messageId: String
    var id: String { "\(sheetId):\(messageId)" }
}

private let iosComposerEmojiDrawerHeight: CGFloat = 360

/// SwiftUI NavigationStack compositing genuine Liquid Glass chrome over the live GPUI CAMetalLayer.
struct NavigationShell: View {
    @ObservedObject var bridge: ColibriBridge
    @State private var showDrawer = false
    @State private var showComposerEmojiDrawer = false
    @State private var reactionPickerTarget: IosReactionPickerTarget? = nil
    @State private var pendingEmojiInsert: (UInt64, String)? = nil
    @State private var emojiInsertSeq: UInt64 = 0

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
            NavigationStack {
                GeometryReader { geo in
                    ZStack {
                        GPUIHostView()
                            .ignoresSafeArea()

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
                            ComposerDock(
                                composer: snapshot.composer,
                                members: snapshot.members,
                                channels: snapshot.channels,
                                customEmojis: snapshot.customEmojis,
                                emojiPacks: snapshot.emojiPacks,
                                onOpenEmojiPicker: {
                                    if showComposerEmojiDrawer {
                                        showComposerEmojiDrawer = false
                                    } else {
                                        UIApplication.shared.sendAction(
                                            #selector(UIResponder.resignFirstResponder),
                                            to: nil,
                                            from: nil,
                                            for: nil
                                        )
                                        showComposerEmojiDrawer = true
                                    }
                                },
                                isEmojiPickerOpen: showComposerEmojiDrawer,
                                pendingEmojiInsert: pendingEmojiInsert,
                                onConsumeEmojiInsert: { pendingEmojiInsert = nil },
                                onEvent: bridge.dispatch
                            )
                            if showComposerEmojiDrawer {
                                EmojiPickerSheetView(
                                    emojiPacks: snapshot.emojiPacks,
                                    customEmojis: snapshot.customEmojis,
                                    isDocked: true,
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
                                            showComposerEmojiDrawer = false
                                            bridge.dispatch(.openEmojiPackSheet(ownerDid: pack.ownerDid, packRkey: rkey))
                                        }
                                    },
                                    onDismiss: { showComposerEmojiDrawer = false }
                                )
                                .frame(height: iosComposerEmojiDrawerHeight)
                                .background(
                                    RoundedRectangle(cornerRadius: 20, style: .continuous)
                                        .fill(.ultraThinMaterial)
                                        .ignoresSafeArea(edges: .bottom)
                                )
                                .overlay(
                                    RoundedRectangle(cornerRadius: 20, style: .continuous)
                                        .strokeBorder(.primary.opacity(0.08), lineWidth: 0.75)
                                        .ignoresSafeArea(edges: .bottom)
                                )
                            }
                        }
                    }
                    .onAppear { reportSafeAreas(geo.safeAreaInsets) }
                    .onChange(of: geo.safeAreaInsets) { _, insets in reportSafeAreas(insets) }
                    .onChange(of: showComposerEmojiDrawer) { _, open in
                        bridge.dispatch(.keyboardInsetChanged(
                            height: open ? Float(iosComposerEmojiDrawerHeight) : 0,
                            animationDurationMs: 200
                        ))
                    }
                }
                .toolbar(.hidden, for: .navigationBar)
                .preferredColorScheme(snapshot.isDark ? .dark : .light)
                .sheet(isPresented: $showDrawer) {
                    SpaceChannelDrawer(
                        snapshot: snapshot,
                        onSelectSpace: { bridge.dispatch(.spaceSelected(spaceId: $0)) },
                        onSelectChannel: { spaceId, channelId in
                            bridge.dispatch(.channelSelected(spaceId: spaceId, channelId: channelId))
                            showDrawer = false
                        },
                        onOpenAccount: {
                            showDrawer = false
                            bridge.dispatch(.openAccountSheet)
                        }
                    )
                    .presentationDetents([.medium, .large])
                }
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
                    .presentationDetents(sheet.detent == .large ? [.large] : [.medium, .large])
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
    }

    @ViewBuilder
    private func floatingTopBar(snapshot: ViewSnapshot) -> some View {
        HStack(spacing: 10) {
            Button { showDrawer = true } label: {
                PhosphorIcon(name: "ic_phosphor_list", size: 18).padding(6)
            }
            Button { bridge.dispatch(.openChannelInfoSheet) } label: {
                HStack(spacing: 8) {
                    Circle()
                        .fill(snapshot.connectionStatus == .connected ? Color.green : Color.orange)
                        .frame(width: 8, height: 8)
                    VStack(alignment: .leading, spacing: 1) {
                        Text("#\(snapshot.channelName)").font(.colibri(.subheadline, weight: .semibold))
                        Text(snapshot.spaceName).font(.colibri(.caption2)).foregroundStyle(.secondary)
                    }
                }
            }
            .buttonStyle(.plain)
            Spacer()
            if snapshot.auth.status == .signedIn {
                Button { bridge.dispatch(.refreshChannel) } label: {
                    PhosphorIcon(name: "ic_phosphor_arrows_clockwise", size: 17).padding(6)
                }
            }
            Button { bridge.dispatch(.themeChanged(isDark: !snapshot.isDark)) } label: {
                PhosphorIcon(name: snapshot.isDark ? "ic_phosphor_sun" : "ic_phosphor_moon", size: 17).padding(6)
            }
            Button { bridge.dispatch(.openAccountSheet) } label: {
                ColibriAvatarView(
                    initials: String((snapshot.auth.displayName ?? "U").prefix(1)).uppercased(),
                    remoteUrl: snapshot.auth.avatarUrl,
                    localPath: snapshot.auth.avatarLocalPath,
                    size: 30,
                    cornerRadius: 15,
                    background: Color(red: 0.345, green: 0.396, blue: 0.949)
                )
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 8)
        .background {
            if #available(iOS 26.0, *) {
                Capsule().fill(.clear).glassEffect(.regular.interactive(), in: .capsule)
            } else {
                Capsule().fill(.ultraThinMaterial)
            }
        }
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
    var onOpenReactionPicker: (String) -> Void = { _ in }
    let onEvent: (HostEvent) -> Void
    let onAction: (SheetAction) -> Void
    let onCancelEdit: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            switch sheet.payload {
            case let .messageDetail(messageId, authorName, authorHandle, authorAvatarUrl, authorAvatarLocalPath, timestamp, body, _, reactions, bridgedSource, isMine, edited):
                MessageDetailSheetView(
                    messageId: messageId,
                    authorName: authorName,
                    authorHandle: authorHandle,
                    authorAvatarUrl: authorAvatarUrl,
                    authorAvatarLocalPath: authorAvatarLocalPath,
                    timestamp: timestamp,
                    bodyText: body,
                    reactions: reactions,
                    customEmojis: customEmojis,
                    bridgedSource: bridgedSource,
                    isMine: isMine,
                    edited: edited,
                    onOpenReactionPicker: { onOpenReactionPicker(messageId) },
                    onAction: onAction
                )
            case let .channelInfo(spaceName, channelName, topic, memberCount, connectionLabel):
                Text("#\(channelName)").font(.colibri(.title2, weight: .bold))
                Text("\(spaceName) · \(memberCount) members")
                    .font(.colibri(.caption))
                    .foregroundStyle(.secondary)
                Text(topic).font(.colibri(.body))
                Text("Status: \(connectionLabel)").font(.colibri(.caption)).foregroundStyle(.tint)
                HStack {
                    Button("Refresh") { onAction(.refreshChannel) }.buttonStyle(.bordered)
                    Button("Done") { onAction(.close) }.buttonStyle(.borderedProminent)
                }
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
            }
            Spacer(minLength: 0)
        }
        .padding(20)
    }
}
