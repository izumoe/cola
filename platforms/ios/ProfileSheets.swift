import AVFoundation
import PhotosUI
import SwiftUI
import UIKit
import UniformTypeIdentifiers

func colaPresenceColor(for onlineState: String) -> Color {
    switch onlineState.lowercased() {
    case "online":
        return Color(red: 0x23 / 255.0, green: 0xA5 / 255.0, blue: 0x5A / 255.0)
    case "away", "idle":
        return Color(red: 0xF0 / 255.0, green: 0xB2 / 255.0, blue: 0x32 / 255.0)
    case "dnd", "busy":
        return Color(red: 0xED / 255.0, green: 0x42 / 255.0, blue: 0x45 / 255.0)
    default:
        return Color(red: 0x80 / 255.0, green: 0x84 / 255.0, blue: 0x8E / 255.0)
    }
}

private func parseHexRGB(_ hex: String?) -> (Double, Double, Double)? {
    guard let raw = hex?.trimmingCharacters(in: .whitespacesAndNewlines) else { return nil }
    let clean = raw.hasPrefix("#") ? String(raw.dropFirst()) : raw
    guard clean.count == 6, let value = UInt64(clean, radix: 16) else { return nil }
    let r = Double((value >> 16) & 0xFF) / 255.0
    let g = Double((value >> 8) & 0xFF) / 255.0
    let b = Double(value & 0xFF) / 255.0
    return (r, g, b)
}

func colaColor(fromHex hex: String?) -> Color? {
    guard let (r, g, b) = parseHexRGB(hex) else { return nil }
    return Color(red: r, green: g, blue: b)
}

private func isLightHex(_ hex: String?) -> Bool {
    guard let (r, g, b) = parseHexRGB(hex) else { return false }
    return (0.299 * r + 0.587 * g + 0.114 * b) > 0.62
}

private let presenceChoices: [(String, String)] = [
    ("online", "Online"),
    ("away", "Away"),
    ("dnd", "DND"),
    ("offline", "Offline"),
]

private let accentSwatches: [String] = [
    "#D97736", "#23A55A", "#E91E63", "#F0B232", "#38BDF8", "#9B59B6", "#ED4245",
]

private let bannerSwatches: [String] = [
    "#9A3412", "#141416", "#1C1C1F", "#0F4C81", "#1B4332", "#5A189A", "#7F1D1D",
]

private let quickReactions: [String] = ["🔥", "❤️", "👍", "😂", "🎉", "👀", "⚡"]

private struct QuickReactionTile: Identifiable {
    let id: String
    let emoji: String
    let customUrl: String?
    let customLocalPath: String?
    let reactedByMe: Bool
    var isCustom: Bool {
        customUrl != nil || customLocalPath != nil || (emoji.hasPrefix(":") && emoji.hasSuffix(":"))
    }
}

struct MessageDetailSheetView: View {
    let messageId: String
    let authorName: String
    let authorHandle: String
    let authorAvatarUrl: String?
    let authorAvatarLocalPath: String?
    let timestamp: String
    var previewText: String = ""
    let reactions: [ReactionModel]
    var customEmojis: [CustomEmojiModel] = []
    let bridgedSource: String?
    let isMine: Bool
    let edited: Bool
    var threadId: String? = nil
    var threadReplyCount: Int = 0
    var isInThread: Bool = false
    var onOpenReactionPicker: () -> Void = {}
    let onAction: (SheetAction) -> Void

    @State private var showCreateThreadAlert = false
    @State private var threadNameDraft = ""

    private var collapsedPreview: String {
        previewText
            .replacingOccurrences(of: "\\s+", with: " ", options: .regularExpression)
            .trimmingCharacters(in: .whitespaces)
    }

    private var reactionTiles: [QuickReactionTile] {
        var tiles: [QuickReactionTile] = []
        var seen: Set<String> = []

        for rx in reactions {
            guard seen.insert(rx.emoji).inserted else { continue }
            let matchedCustom = customEmojis.first(where: { $0.shortcode == rx.emoji })
            tiles.append(
                QuickReactionTile(
                    id: rx.emoji,
                    emoji: rx.emoji,
                    customUrl: rx.customEmojiUrl ?? matchedCustom?.imageUrl,
                    customLocalPath: rx.customEmojiLocalPath ?? matchedCustom?.imageLocalPath,
                    reactedByMe: rx.reactedByMe
                )
            )
        }

        for em in customEmojis.prefix(6) {
            guard seen.insert(em.shortcode).inserted else { continue }
            tiles.append(
                QuickReactionTile(
                    id: em.shortcode,
                    emoji: em.shortcode,
                    customUrl: em.imageUrl,
                    customLocalPath: em.imageLocalPath,
                    reactedByMe: false
                )
            )
        }

        for emoji in quickReactions {
            guard seen.insert(emoji).inserted else { continue }
            tiles.append(
                QuickReactionTile(
                    id: emoji,
                    emoji: emoji,
                    customUrl: nil,
                    customLocalPath: nil,
                    reactedByMe: false
                )
            )
        }

        return tiles
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            (
                Text(authorName)
                    .font(.cola(.body, weight: .bold))
                + Text(collapsedPreview.isEmpty ? "" : " \(collapsedPreview)")
                    .font(.cola(.body))
                    .foregroundStyle(.secondary)
            )
            .lineLimit(1)
            .truncationMode(.tail)

            HStack(spacing: 10) {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(reactionTiles) { tile in
                            Button {
                                onAction(.toggleReaction(messageId: messageId, emoji: tile.emoji))
                            } label: {
                                Group {
                                    if tile.isCustom {
                                        ColaEmojiImageView(
                                            shortcode: tile.emoji,
                                            remoteUrl: tile.customUrl,
                                            localPath: tile.customLocalPath,
                                            size: 28
                                        )
                                    } else {
                                        Text(tile.emoji)
                                            .font(.system(size: 26))
                                    }
                                }
                                .frame(width: 50, height: 50)
                                .background(
                                    RoundedRectangle(cornerRadius: 15, style: .continuous).fill(
                                        tile.reactedByMe
                                            ? ColaTheme.accent.opacity(0.20)
                                            : Color.primary.opacity(0.08)
                                    )
                                )
                                .overlay(
                                    RoundedRectangle(cornerRadius: 15, style: .continuous).strokeBorder(
                                        tile.reactedByMe ? ColaTheme.accent : Color.clear,
                                        lineWidth: 2
                                    )
                                )
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }

                Button(action: onOpenReactionPicker) {
                    PhosphorIcon(name: "ic_phosphor_plus", size: 20)
                        .foregroundStyle(.primary)
                        .frame(width: 50, height: 50)
                        .background(
                            RoundedRectangle(cornerRadius: 15, style: .continuous)
                                .fill(Color.primary.opacity(0.08))
                        )
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Add reaction")
            }

            VStack(spacing: 0) {
                actionRow(title: "Reply") {
                    onAction(.replyToMessage(messageId: messageId))
                }
                if let threadId {
                    Divider().opacity(0.35)
                    let title = threadReplyCount > 0 ? "Open thread (\(threadReplyCount))" : "Open thread"
                    actionRow(title: title) {
                        onAction(.openThread(threadId: threadId))
                    }
                } else if !isInThread {
                    Divider().opacity(0.35)
                    actionRow(title: "Start thread") {
                        threadNameDraft = String(collapsedPreview.prefix(48))
                        showCreateThreadAlert = true
                    }
                }
                Divider().opacity(0.35)
                actionRow(title: "Copy text") {
                    onAction(.copyMessageText(messageId: messageId))
                }
                Divider().opacity(0.35)
                actionRow(title: "Copy message link") {
                    onAction(.copyMessageLink(messageId: messageId))
                }
                if isMine {
                    Divider().opacity(0.35)
                    actionRow(title: "Edit") {
                        onAction(.editMessage(messageId: messageId))
                    }
                    Divider().opacity(0.35)
                    actionRow(title: "Delete", isDestructive: true) {
                        onAction(.deleteMessage(messageId: messageId))
                    }
                }
            }
            .background(
                RoundedRectangle(cornerRadius: 16, style: .continuous)
                    .fill(Color.primary.opacity(0.07))
            )
            .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
        }
        .alert("Start Thread", isPresented: $showCreateThreadAlert) {
            TextField("Thread name", text: $threadNameDraft)
            Button("Cancel", role: .cancel) {}
            Button("Create") {
                onAction(
                    .createThreadFromMessage(
                        messageId: messageId,
                        name: threadNameDraft.trimmingCharacters(in: .whitespacesAndNewlines)
                    )
                )
            }
        }
    }

    @ViewBuilder
    private func actionRow(
        title: String,
        isDestructive: Bool = false,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            Text(title)
                .font(.cola(.body, weight: .medium))
                .foregroundStyle(isDestructive ? Color.red : Color.primary)
                .frame(maxWidth: .infinity, alignment: .leading)
                .frame(height: 50)
                .padding(.horizontal, 18)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

struct AccountProfileSheetView: View {
    let displayName: String
    let handle: String
    let did: String
    let avatarUrl: String?
    let avatarLocalPath: String?
    let descriptionText: String
    let pronouns: String
    let accentColor: String?
    let bannerColor: String?
    let onlineState: String
    let statusText: String
    let statusEmoji: String
    let canEdit: Bool
    let pdsUrl: String
    let appviewUrl: String
    let authMethodLabel: String
    let onAction: (SheetAction) -> Void
    let onEvent: (HostEvent) -> Void

    var body: some View {
        let accent = colaColor(fromHex: accentColor) ?? ColaTheme.accent
        let banner = colaColor(fromHex: bannerColor) ?? accent.opacity(0.85)
        let statusLine = [statusEmoji.trimmingCharacters(in: .whitespaces), statusText.trimmingCharacters(in: .whitespaces)]
            .filter { !$0.isEmpty }
            .joined(separator: " ")

        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                ZStack(alignment: .bottomLeading) {
                    RoundedRectangle(cornerRadius: 16, style: .continuous)
                        .fill(banner)
                        .frame(height: 76)
                        .padding(.bottom, 28)

                    ZStack(alignment: .bottomTrailing) {
                        ColaAvatarView(
                            initials: String(displayName.prefix(2)).uppercased(),
                            remoteUrl: avatarUrl,
                            localPath: avatarLocalPath,
                            size: 60,
                            cornerRadius: 30,
                            background: accent
                        )
                        .padding(3)
                        .background(Circle().fill(Color(uiColor: .systemBackground)))

                        Circle()
                            .fill(colaPresenceColor(for: onlineState))
                            .frame(width: 14, height: 14)
                            .padding(2.5)
                            .background(Circle().fill(Color(uiColor: .systemBackground)))
                    }
                    .padding(.leading, 14)
                }

                VStack(alignment: .leading, spacing: 4) {
                    HStack(spacing: 8) {
                        Text(displayName).font(.cola(.title2, weight: .bold))
                        if !pronouns.trimmingCharacters(in: .whitespaces).isEmpty {
                            Text(pronouns)
                                .font(.cola(.caption2))
                                .foregroundStyle(.secondary)
                                .padding(.horizontal, 7)
                                .padding(.vertical, 2)
                                .background(.secondary.opacity(0.16), in: RoundedRectangle(cornerRadius: 7))
                        }
                    }
                    Text("@\(handle)").font(.cola(.body, weight: .medium)).foregroundStyle(accent)
                    if !statusLine.isEmpty {
                        Text(statusLine)
                            .font(.cola(.caption))
                            .padding(.horizontal, 10)
                            .padding(.vertical, 5)
                            .background(.secondary.opacity(0.14), in: RoundedRectangle(cornerRadius: 10))
                            .padding(.top, 2)
                    }
                    if !descriptionText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                        Text(descriptionText)
                            .font(.cola(.subheadline))
                            .padding(.top, 4)
                    }
                }

                HStack(spacing: 6) {
                    ForEach(presenceChoices, id: \.0) { stateKey, label in
                        let selected = onlineState.lowercased() == stateKey
                        let color = colaPresenceColor(for: stateKey)
                        Button {
                            onEvent(.setOnlineStatus(onlineState: stateKey, statusText: statusText, statusEmoji: statusEmoji))
                        } label: {
                            HStack(spacing: 4) {
                                Circle().fill(color).frame(width: 7, height: 7)
                                Text(label).font(.cola(.caption2, weight: selected ? .bold : .medium))
                            }
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 7)
                            .background(Capsule().fill(selected ? color.opacity(0.2) : Color.secondary.opacity(0.12)))
                            .overlay(Capsule().strokeBorder(selected ? color : Color.clear, lineWidth: 1.25))
                        }
                        .buttonStyle(.plain)
                    }
                }

                VStack(alignment: .leading, spacing: 5) {
                    Text("Auth: \(authMethodLabel)")
                    Text("DID: \(did)")
                    Text("PDS: \(pdsUrl)")
                    Text("AppView: \(appviewUrl)")
                }
                .font(.cola(.caption))
                .foregroundStyle(.secondary)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(12)
                .background(.secondary.opacity(0.1), in: RoundedRectangle(cornerRadius: 12))

                if canEdit {
                    Button {
                        onAction(.openEditProfile)
                    } label: {
                        HStack(spacing: 8) {
                            PhosphorIcon(name: "ic_phosphor_pencil_simple", size: 15)
                            Text("Edit Profile")
                        }
                        .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.borderedProminent)
                }

                HStack(spacing: 10) {
                    Button("Demo Space") { onAction(.switchToDemo) }
                        .buttonStyle(.bordered)
                        .frame(maxWidth: .infinity)
                    Button("Sign Out", role: .destructive) { onAction(.signOut) }
                        .buttonStyle(.borderedProminent)
                        .frame(maxWidth: .infinity)
                }
            }
        }
    }
}

struct EditProfileSheetView: View {
    let initialDisplayName: String
    let handle: String
    let initialDescription: String
    let initialPronouns: String
    let avatarUrl: String?
    let avatarLocalPath: String?
    let initialAccentColor: String?
    let initialBannerColor: String?
    let initialSyncBluesky: Bool
    let initialOnlineState: String
    let initialStatusText: String
    let initialStatusEmoji: String
    let isSaving: Bool
    let error: String?
    let onEvent: (HostEvent) -> Void
    let onCancel: () -> Void

    @State private var displayName: String
    @State private var descriptionText: String
    @State private var pronouns: String
    @State private var accentColor: String?
    @State private var bannerColor: String?
    @State private var syncBluesky: Bool
    @State private var onlineState: String
    @State private var statusText: String
    @State private var statusEmoji: String
    @State private var pickedAvatarItem: PhotosPickerItem?
    @State private var pickedAvatarPath: String?
    @State private var clearAvatar: Bool = false

    init(
        displayName: String,
        handle: String,
        description: String,
        pronouns: String,
        avatarUrl: String?,
        avatarLocalPath: String?,
        accentColor: String?,
        bannerColor: String?,
        syncBluesky: Bool,
        onlineState: String,
        statusText: String,
        statusEmoji: String,
        isSaving: Bool,
        error: String?,
        onEvent: @escaping (HostEvent) -> Void,
        onCancel: @escaping () -> Void
    ) {
        self.initialDisplayName = displayName
        self.handle = handle
        self.initialDescription = description
        self.initialPronouns = pronouns
        self.avatarUrl = avatarUrl
        self.avatarLocalPath = avatarLocalPath
        self.initialAccentColor = accentColor
        self.initialBannerColor = bannerColor
        self.initialSyncBluesky = syncBluesky
        self.initialOnlineState = onlineState
        self.initialStatusText = statusText
        self.initialStatusEmoji = statusEmoji
        self.isSaving = isSaving
        self.error = error
        self.onEvent = onEvent
        self.onCancel = onCancel
        _displayName = State(initialValue: displayName)
        _descriptionText = State(initialValue: description)
        _pronouns = State(initialValue: pronouns)
        _accentColor = State(initialValue: accentColor)
        _bannerColor = State(initialValue: bannerColor)
        _syncBluesky = State(initialValue: syncBluesky)
        _onlineState = State(initialValue: onlineState)
        _statusText = State(initialValue: statusText)
        _statusEmoji = State(initialValue: statusEmoji)
    }

    var body: some View {
        let accent = colaColor(fromHex: accentColor) ?? ColaTheme.accent
        let banner = colaColor(fromHex: bannerColor) ?? accent.opacity(0.85)
        let effectiveLocalPath = clearAvatar ? nil : (pickedAvatarPath ?? avatarLocalPath)
        let effectiveUrl = (clearAvatar || pickedAvatarPath != nil) ? nil : avatarUrl

        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("Edit Profile").font(.cola(.title2, weight: .bold))
                Spacer()
                Text("@\(handle)").font(.cola(.caption)).foregroundStyle(.secondary)
            }

            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    ZStack(alignment: .bottomLeading) {
                        RoundedRectangle(cornerRadius: 16, style: .continuous)
                            .fill(banner)
                            .frame(height: 62)
                            .padding(.bottom, 26)

                        HStack(alignment: .bottom) {
                            PhotosPicker(selection: $pickedAvatarItem, matching: .images) {
                                ZStack(alignment: .bottomTrailing) {
                                    ColaAvatarView(
                                        initials: String((displayName.isEmpty ? handle : displayName).prefix(2)).uppercased(),
                                        remoteUrl: effectiveUrl,
                                        localPath: effectiveLocalPath,
                                        size: 62,
                                        cornerRadius: 31,
                                        background: accent
                                    )
                                    .padding(3)
                                    .background(Circle().fill(Color(uiColor: .systemBackground)))

                                    PhosphorIcon(name: "ic_phosphor_camera", size: 12)
                                        .foregroundStyle(.white)
                                        .frame(width: 24, height: 24)
                                        .background(Circle().fill(ColaTheme.accent))
                                        .overlay(Circle().strokeBorder(Color(uiColor: .systemBackground), lineWidth: 2))
                                }
                            }
                            .disabled(isSaving)

                            Spacer()
                            if effectiveLocalPath != nil || effectiveUrl != nil {
                                Button("Remove Avatar", role: .destructive) {
                                    clearAvatar = true
                                    pickedAvatarPath = nil
                                }
                                .font(.cola(.caption, weight: .semibold))
                                .disabled(isSaving)
                            }
                        }
                        .padding(.horizontal, 12)
                    }
                    .onChange(of: pickedAvatarItem) { _, item in
                        guard let item else { return }
                        Task {
                            if let path = await stagePickedImage(item) {
                                pickedAvatarPath = path
                                clearAvatar = false
                            }
                        }
                    }

                    VStack(alignment: .leading, spacing: 4) {
                        Text("Display Name (\(displayName.count)/64)").font(.cola(.caption, weight: .semibold))
                        TextField("Display Name", text: $displayName)
                            .textFieldStyle(.roundedBorder)
                            .disabled(isSaving)
                    }

                    VStack(alignment: .leading, spacing: 4) {
                        Text("Pronouns").font(.cola(.caption, weight: .semibold))
                        TextField("they/them, she/her, he/him…", text: $pronouns)
                            .textFieldStyle(.roundedBorder)
                            .disabled(isSaving)
                    }

                    VStack(alignment: .leading, spacing: 4) {
                        Text("Bio (\(descriptionText.count)/256)").font(.cola(.caption, weight: .semibold))
                        TextField("Tell people about yourself", text: $descriptionText, axis: .vertical)
                            .lineLimit(1...3)
                            .textFieldStyle(.roundedBorder)
                            .disabled(isSaving)
                    }

                    VStack(alignment: .leading, spacing: 6) {
                        Text("Presence").font(.cola(.caption, weight: .semibold))
                        HStack(spacing: 6) {
                            ForEach(presenceChoices, id: \.0) { stateKey, label in
                                let selected = onlineState.lowercased() == stateKey
                                let color = colaPresenceColor(for: stateKey)
                                Button {
                                    onlineState = stateKey
                                } label: {
                                    HStack(spacing: 4) {
                                        Circle().fill(color).frame(width: 7, height: 7)
                                        Text(label).font(.cola(.caption2, weight: selected ? .bold : .medium))
                                    }
                                    .frame(maxWidth: .infinity)
                                    .padding(.vertical, 7)
                                    .background(Capsule().fill(selected ? color.opacity(0.2) : Color.secondary.opacity(0.12)))
                                    .overlay(Capsule().strokeBorder(selected ? color : Color.clear, lineWidth: 1.25))
                                }
                                .buttonStyle(.plain)
                                .disabled(isSaving)
                            }
                        }
                    }

                    HStack(spacing: 8) {
                        TextField("Emoji", text: $statusEmoji)
                            .textFieldStyle(.roundedBorder)
                            .frame(width: 68)
                            .disabled(isSaving)
                        TextField("Custom status", text: $statusText)
                            .textFieldStyle(.roundedBorder)
                            .disabled(isSaving)
                    }

                    swatchRow(title: "Accent Color", swatches: accentSwatches, selection: $accentColor)
                    swatchRow(title: "Banner Color", swatches: bannerSwatches, selection: $bannerColor)

                    Toggle(isOn: $syncBluesky) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Sync with Bluesky").font(.cola(.subheadline, weight: .medium))
                            Text("Mirror display name, bio, and avatar updates.")
                                .font(.cola(.caption2))
                                .foregroundStyle(.secondary)
                        }
                    }
                    .disabled(isSaving)

                    if let error {
                        Text(error)
                            .font(.cola(.caption))
                            .foregroundStyle(.red)
                            .padding(10)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(Color.red.opacity(0.12), in: RoundedRectangle(cornerRadius: 10))
                    }
                }
            }

            Divider()

            HStack(spacing: 10) {
                Button("Cancel", action: onCancel)
                    .buttonStyle(.bordered)
                    .disabled(isSaving)
                    .frame(maxWidth: .infinity)

                Button {
                    onEvent(.saveProfile(
                        displayName: String(displayName.prefix(64)).trimmingCharacters(in: .whitespaces),
                        description: String(descriptionText.prefix(256)).trimmingCharacters(in: .whitespacesAndNewlines),
                        pronouns: String(pronouns.prefix(64)).trimmingCharacters(in: .whitespaces),
                        syncBluesky: syncBluesky,
                        accentColor: accentColor,
                        bannerColor: bannerColor,
                        avatarLocalPath: clearAvatar ? nil : pickedAvatarPath,
                        clearAvatar: clearAvatar,
                        onlineState: onlineState,
                        statusText: String(statusText.prefix(64)).trimmingCharacters(in: .whitespaces),
                        statusEmoji: String(statusEmoji.prefix(8)).trimmingCharacters(in: .whitespaces)
                    ))
                } label: {
                    HStack(spacing: 6) {
                        if isSaving { ProgressView().scaleEffect(0.8) }
                        Text(isSaving ? "Saving…" : "Save Changes")
                    }
                    .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
                .disabled(isSaving)
            }
        }
    }

    @ViewBuilder
    private func swatchRow(title: String, swatches: [String], selection: Binding<String?>) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(title).font(.cola(.caption, weight: .semibold))
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    let isNone = selection.wrappedValue == nil || selection.wrappedValue?.isEmpty == true
                    Button {
                        selection.wrappedValue = nil
                    } label: {
                        ZStack {
                            Circle().fill(Color.secondary.opacity(0.2))
                            if isNone {
                                PhosphorIcon(name: "ic_phosphor_check", size: 14)
                            } else {
                                Text("–").font(.cola(.caption))
                            }
                        }
                        .frame(width: 32, height: 32)
                        .overlay(Circle().strokeBorder(isNone ? Color.accentColor : Color.secondary.opacity(0.4), lineWidth: isNone ? 2 : 1))
                    }
                    .buttonStyle(.plain)
                    .disabled(isSaving)

                    ForEach(swatches, id: \.self) { hex in
                        let selected = selection.wrappedValue?.caseInsensitiveCompare(hex) == .orderedSame
                        let color = colaColor(fromHex: hex) ?? .accentColor
                        Button {
                            selection.wrappedValue = hex
                        } label: {
                            ZStack {
                                Circle().fill(color)
                                if selected {
                                    PhosphorIcon(name: "ic_phosphor_check", size: 15)
                                        .foregroundStyle(isLightHex(hex) ? Color.black : Color.white)
                                }
                            }
                            .frame(width: 32, height: 32)
                            .overlay(Circle().strokeBorder(selected ? Color.primary : Color.white.opacity(0.25), lineWidth: selected ? 2.5 : 1))
                        }
                        .buttonStyle(.plain)
                        .disabled(isSaving)
                    }
                }
            }
        }
    }
}

struct StagedPickedMedia {
    let localPath: String
    let fileName: String
    let mimeType: String
}

private struct PickedVideoFile: Transferable {
    let url: URL

    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(contentType: .movie) { movie in
            SentTransferredFile(movie.url)
        } importing: { received in
            let dir = FileManager.default.temporaryDirectory.appendingPathComponent("cola_uploads", isDirectory: true)
            try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            let ext = received.file.pathExtension.isEmpty ? "mp4" : received.file.pathExtension.lowercased()
            let dest = dir.appendingPathComponent("\(UUID().uuidString).\(ext)")
            if FileManager.default.fileExists(atPath: dest.path) {
                try? FileManager.default.removeItem(at: dest)
            }
            try FileManager.default.copyItem(at: received.file, to: dest)
            return Self(url: dest)
        }
    }
}

func stagePickedMedia(_ item: PhotosPickerItem) async -> StagedPickedMedia? {
    if item.supportedContentTypes.contains(where: { $0.conforms(to: .movie) }),
       let movie = try? await item.loadTransferable(type: PickedVideoFile.self) {
        let size = (try? movie.url.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0
        guard size > 0, size <= 50 * 1024 * 1024 else {
            try? FileManager.default.removeItem(at: movie.url)
            return nil
        }
        let ext = movie.url.pathExtension.lowercased()
        let mime = (ext == "mov" || ext == "qt") ? "video/quicktime" : "video/mp4"
        return StagedPickedMedia(
            localPath: movie.url.path,
            fileName: movie.url.lastPathComponent,
            mimeType: mime
        )
    }

    guard let path = await stagePickedImage(item) else { return nil }
    let fileUrl = URL(fileURLWithPath: path)
    let mime = fileUrl.pathExtension.lowercased() == "gif" ? "image/gif" : "image/jpeg"
    return StagedPickedMedia(
        localPath: path,
        fileName: fileUrl.lastPathComponent,
        mimeType: mime
    )
}

func videoThumbnailImage(forPath path: String) -> UIImage? {
    let url = URL(fileURLWithPath: path)
    let asset = AVURLAsset(url: url)
    let generator = AVAssetImageGenerator(asset: asset)
    generator.appliesPreferredTrackTransform = true
    generator.maximumSize = CGSize(width: 256, height: 256)
    guard let cgImage = try? generator.copyCGImage(at: .zero, actualTime: nil) else {
        return nil
    }
    return UIImage(cgImage: cgImage)
}

private func isGifData(_ data: Data) -> Bool {
    guard data.count >= 4 else { return false }
    let prefix = data.prefix(4)
    return prefix.elementsEqual([0x47, 0x49, 0x46, 0x38])
}

func stagePickedImage(_ item: PhotosPickerItem) async -> String? {
    guard let data = try? await item.loadTransferable(type: Data.self),
          !data.isEmpty,
          data.count <= 8 * 1024 * 1024 else {
        return nil
    }
    let isGif = item.supportedContentTypes.contains(where: { $0.conforms(to: .gif) }) || isGifData(data)
    let payload: Data
    let ext: String
    if isGif {
        payload = data
        ext = "gif"
    } else {
        guard let image = UIImage(data: data),
              let jpeg = image.jpegData(compressionQuality: 0.88),
              !jpeg.isEmpty,
              jpeg.count <= 8 * 1024 * 1024 else {
            return nil
        }
        payload = jpeg
        ext = "jpg"
    }
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent("cola_uploads", isDirectory: true)
    try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    let fileUrl = dir.appendingPathComponent("\(UUID().uuidString).\(ext)")
    do {
        try payload.write(to: fileUrl, options: .atomic)
        return fileUrl.path
    } catch {
        return nil
    }
}

struct EmojiPackSheetView: View {
    let packUri: String
    let ownerDid: String
    let name: String
    let descriptionText: String
    let emojis: [CustomEmojiModel]
    var focusedEmoji: CustomEmojiModel? = nil
    let isFollowed: Bool
    let isLoading: Bool
    let isUpdating: Bool
    let error: String?
    let webUrl: String?
    let onAction: (SheetAction) -> Void

    @State private var selectedEmoji: CustomEmojiModel? = nil
    private let columns = Array(repeating: GridItem(.flexible(), spacing: 6), count: 6)

    var body: some View {
        let shortOwner = ownerDid.count > 26
            ? "\(ownerDid.prefix(18))…\(ownerDid.suffix(6))"
            : ownerDid
        let displayed = Array(emojis.prefix(72))

        VStack(alignment: .leading, spacing: 10) {
            if let spotlight = focusedEmoji {
                HStack(spacing: 12) {
                    ColaEmojiImageView(
                        shortcode: spotlight.shortcode,
                        remoteUrl: spotlight.imageUrl,
                        localPath: spotlight.imageLocalPath,
                        size: 52
                    )
                    VStack(alignment: .leading, spacing: 2) {
                        Text(spotlight.shortcode)
                            .font(.cola(.headline, weight: .bold))
                            .lineLimit(1)
                        Text("From \(name.isEmpty ? "Bluemoji Pack" : name)")
                            .font(.cola(.caption))
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }
                    Spacer()
                    Button("Use") {
                        onAction(.insertEmojiIntoComposer(shortcode: spotlight.shortcode))
                    }
                    .buttonStyle(.borderedProminent)
                }
                .padding(12)
                .background(RoundedRectangle(cornerRadius: 16, style: .continuous).fill(Color.secondary.opacity(0.14)))
            }

            VStack(alignment: .leading, spacing: 4) {
                HStack(alignment: .center, spacing: 8) {
                    Text(name.isEmpty ? "Bluemoji Pack" : name)
                        .font(.cola(.title2, weight: .bold))
                        .lineLimit(1)
                    Spacer()
                    Text(isLoading ? "Loading…" : "\(emojis.count) emojis")
                        .font(.cola(.caption2, weight: .semibold))
                        .padding(.horizontal, 9)
                        .padding(.vertical, 4)
                        .background(Capsule().fill(Color.secondary.opacity(0.18)))
                }
                if !descriptionText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    Text(descriptionText)
                        .font(.cola(.caption))
                        .foregroundStyle(.secondary)
                        .lineLimit(2)
                }
                Text("By \(shortOwner)")
                    .font(.cola(.caption2))
                    .foregroundStyle(.secondary.opacity(0.85))
                    .lineLimit(1)
            }

            ScrollView {
                if isLoading {
                    ProgressView()
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 36)
                } else if let error, emojis.isEmpty {
                    Text(error)
                        .font(.cola(.caption))
                        .foregroundStyle(.red)
                        .padding(12)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(Color.red.opacity(0.12), in: RoundedRectangle(cornerRadius: 12))
                } else {
                    VStack(spacing: 8) {
                        LazyVGrid(columns: columns, spacing: 6) {
                            ForEach(displayed) { em in
                                let isSelected = (selectedEmoji?.uri ?? focusedEmoji?.uri) == em.uri
                                Button {
                                    selectedEmoji = em
                                } label: {
                                    ColaEmojiImageView(
                                        shortcode: em.shortcode,
                                        remoteUrl: em.imageUrl,
                                        localPath: em.imageLocalPath,
                                        size: 38
                                    )
                                    .frame(maxWidth: .infinity)
                                    .frame(height: 50)
                                    .background(RoundedRectangle(cornerRadius: 12).fill(isSelected ? Color.accentColor.opacity(0.22) : Color.secondary.opacity(0.12)))
                                    .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(isSelected ? Color.accentColor : Color.clear, lineWidth: 1.5))
                                }
                                .buttonStyle(.plain)
                            }
                        }
                        if emojis.count > 72 {
                            Text("+\(emojis.count - 72) more in pack")
                                .font(.cola(.caption2))
                                .foregroundStyle(.secondary)
                                .padding(.top, 4)
                        }
                    }
                }
            }

            if let sel = selectedEmoji, sel.uri != focusedEmoji?.uri {
                HStack(spacing: 10) {
                    ColaEmojiImageView(
                        shortcode: sel.shortcode,
                        remoteUrl: sel.imageUrl,
                        localPath: sel.imageLocalPath,
                        size: 28
                    )
                    Text(sel.shortcode)
                        .font(.cola(.subheadline, weight: .semibold))
                        .lineLimit(1)
                    Spacer()
                    Button("Insert") {
                        onAction(.insertEmojiIntoComposer(shortcode: sel.shortcode))
                    }
                    .buttonStyle(.borderedProminent)
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 7)
                .background(RoundedRectangle(cornerRadius: 12).fill(Color.secondary.opacity(0.14)))
            }

            Divider()

            if let error, !emojis.isEmpty {
                Text(error)
                    .font(.cola(.caption))
                    .foregroundStyle(.red)
                    .padding(10)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(Color.red.opacity(0.12), in: RoundedRectangle(cornerRadius: 10))
            }

            HStack(spacing: 10) {
                Button {
                    onAction(.toggleFollowEmojiPack(packUri: packUri))
                } label: {
                    HStack(spacing: 6) {
                        if isUpdating { ProgressView().scaleEffect(0.8) }
                        Text(isUpdating ? "Updating…" : (isFollowed ? "Following" : "Follow Pack"))
                    }
                    .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
                .disabled(isLoading || isUpdating)

                Button(webUrl?.isEmpty == false ? "Open Web" : "Close") {
                    if let webUrl, !webUrl.isEmpty {
                        onAction(.openExternalUrl(url: webUrl))
                    } else {
                        onAction(.close)
                    }
                }
                .buttonStyle(.bordered)
                .frame(maxWidth: .infinity)
            }
        }
    }
}

#if DEBUG
#Preview("Message Detail") {
    MessageDetailSheetView(
        messageId: "msg-1",
        authorName: "Alice",
        authorHandle: "alice.bsky.social",
        authorAvatarUrl: nil,
        authorAvatarLocalPath: nil,
        timestamp: "09:41",
        previewText: "records, but it's linux-only rn, and i use the ios client",
        reactions: ColaPreviewData.reactions,
        customEmojis: ColaPreviewData.customEmojis,
        bridgedSource: nil,
        isMine: true,
        edited: true,
        onAction: { _ in }
    )
    .padding(20)
    .preferredColorScheme(.dark)
}

#Preview("Account Profile") {
    let auth = ColaPreviewData.authSignedIn
    AccountProfileSheetView(
        displayName: auth.displayName ?? "Alice",
        handle: auth.handle ?? "alice.bsky.social",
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
        canEdit: true,
        pdsUrl: auth.pdsUrl ?? "",
        appviewUrl: auth.appviewUrl,
        authMethodLabel: "OAuth",
        onAction: { _ in },
        onEvent: { _ in }
    )
    .padding(20)
    .preferredColorScheme(.dark)
}

#Preview("Edit Profile") {
    let auth = ColaPreviewData.authSignedIn
    EditProfileSheetView(
        displayName: auth.displayName ?? "Alice",
        handle: auth.handle ?? "alice.bsky.social",
        description: auth.description,
        pronouns: auth.pronouns,
        avatarUrl: auth.avatarUrl,
        avatarLocalPath: auth.avatarLocalPath,
        accentColor: auth.accentColor,
        bannerColor: auth.bannerColor,
        syncBluesky: auth.syncBluesky,
        onlineState: auth.onlineState,
        statusText: auth.statusText,
        statusEmoji: auth.statusEmoji,
        isSaving: false,
        error: nil,
        onEvent: { _ in },
        onCancel: {}
    )
    .padding(20)
    .preferredColorScheme(.dark)
}

#Preview("Emoji Pack") {
    EmojiPackSheetView(
        packUri: "at://did:plc:demo/blue.moji.packs.pack/pack1",
        ownerDid: "did:plc:demo",
        name: "Cola Pack",
        descriptionText: "Sample pack for SwiftUI previews.",
        emojis: ColaPreviewData.customEmojis,
        focusedEmoji: ColaPreviewData.customEmojis.first,
        isFollowed: true,
        isLoading: false,
        isUpdating: false,
        error: nil,
        webUrl: nil,
        onAction: { _ in }
    )
    .padding(20)
    .preferredColorScheme(.dark)
}
#endif
