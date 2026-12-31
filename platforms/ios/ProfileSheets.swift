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

private let quickReactions: [String] = ["👍", "❤️", "😂", "🔥", "🎉", "👀", "⚡"]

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
    var frequentReactions: [String] = []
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

        func appendEmoji(_ emoji: String) {
            guard !emoji.isEmpty, seen.insert(emoji).inserted else { return }
            let rx = reactions.first(where: { $0.emoji == emoji })
            let matchedCustom = customEmojis.first(where: { $0.shortcode == emoji })
            tiles.append(
                QuickReactionTile(
                    id: emoji,
                    emoji: emoji,
                    customUrl: rx?.customEmojiUrl ?? matchedCustom?.imageUrl,
                    customLocalPath: rx?.customEmojiLocalPath ?? matchedCustom?.imageLocalPath,
                    reactedByMe: rx?.reactedByMe ?? false
                )
            )
        }

        for emoji in frequentReactions {
            appendEmoji(emoji)
        }
        for emoji in quickReactions {
            appendEmoji(emoji)
        }
        for rx in reactions {
            appendEmoji(rx.emoji)
        }
        for em in customEmojis.prefix(6) {
            appendEmoji(em.shortcode)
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
                let totalReactions = reactions.reduce(0) { $0 + $1.count }
                actionRow(title: "Reply") {
                    onAction(.replyToMessage(messageId: messageId))
                }
                Divider().opacity(0.35)
                actionRow(title: totalReactions > 0 ? "Reactions (\(totalReactions))" : "Reactions") {
                    onAction(.inspectReactions(messageId: messageId, initialEmoji: nil))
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

struct MessageReactionsSheetView: View {
    let initialEmoji: String?
    let reactions: [ReactionGroupModel]
    let isLoading: Bool
    var onEvent: (HostEvent) -> Void = { _ in }

    @State private var selectedEmoji: String?

    private var activeGroup: ReactionGroupModel? {
        if let sel = selectedEmoji, let found = reactions.first(where: { $0.emoji == sel }) {
            return found
        }
        if let initEm = initialEmoji, let found = reactions.first(where: { $0.emoji == initEm }) {
            return found
        }
        return reactions.first
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text("Reactions")
                    .font(.cola(.title2, weight: .bold))
                Spacer()
                if isLoading {
                    ProgressView()
                        .scaleEffect(0.85)
                }
            }

            if reactions.isEmpty {
                Text(isLoading ? "Loading reactions…" : "No reactions yet")
                    .font(.cola(.body))
                    .foregroundStyle(.secondary)
                    .padding(.vertical, 12)
            } else {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(reactions) { group in
                            let selected = group.emoji == activeGroup?.emoji
                            let isCustom = group.customEmojiUri != nil
                                || (group.emoji.hasPrefix(":") && group.emoji.hasSuffix(":"))
                            Button {
                                selectedEmoji = group.emoji
                            } label: {
                                HStack(spacing: 5) {
                                    if isCustom {
                                        ColaEmojiImageView(
                                            shortcode: group.emoji,
                                            remoteUrl: group.customEmojiUrl,
                                            localPath: group.customEmojiLocalPath,
                                            size: 18
                                        )
                                    } else {
                                        Text(group.emoji)
                                            .font(.system(size: 15))
                                    }
                                    Text("\(group.count)")
                                        .font(.cola(.subheadline, weight: selected ? .semibold : .medium))
                                        .foregroundStyle(selected ? ColaTheme.accent : .primary)
                                }
                                .padding(.horizontal, 12)
                                .padding(.vertical, 7)
                                .background(
                                    Capsule().fill(
                                        selected
                                            ? ColaTheme.accent.opacity(0.18)
                                            : Color.primary.opacity(0.08)
                                    )
                                )
                                .overlay(
                                    Capsule().strokeBorder(
                                        selected ? ColaTheme.accent : Color.clear,
                                        lineWidth: 1.5
                                    )
                                )
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }

                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 10) {
                        let reactors = activeGroup?.reactors ?? []
                        if reactors.isEmpty {
                            Text(isLoading ? "Loading…" : "No reactor details available")
                                .font(.cola(.caption))
                                .foregroundStyle(.secondary)
                        } else {
                            ForEach(reactors) { reactor in
                                Button {
                                    if reactor.bridgedService == nil && !reactor.did.isEmpty {
                                        onEvent(.openUserProfile(did: reactor.did))
                                    }
                                } label: {
                                HStack(spacing: 10) {
                                    ColaAvatarView(
                                        initials: reactor.initials,
                                        remoteUrl: reactor.avatarUrl,
                                        localPath: reactor.avatarLocalPath,
                                        size: 34,
                                        cornerRadius: 17,
                                        background: Color(
                                            red: Double((reactor.avatarColor >> 16) & 0xFF) / 255.0,
                                            green: Double((reactor.avatarColor >> 8) & 0xFF) / 255.0,
                                            blue: Double(reactor.avatarColor & 0xFF) / 255.0
                                        )
                                    )
                                    VStack(alignment: .leading, spacing: 1) {
                                        Text(reactor.displayName)
                                            .font(.cola(.body, weight: .medium))
                                            .foregroundStyle(.primary)
                                            .lineLimit(1)
                                        if let svc = reactor.bridgedService {
                                            Text(svc)
                                                .font(.cola(.caption2))
                                                .foregroundStyle(.secondary)
                                        } else if !reactor.handle.isEmpty {
                                            Text("@\(reactor.handle)")
                                                .font(.cola(.caption2))
                                                .foregroundStyle(.secondary)
                                                .lineLimit(1)
                                        }
                                    }
                                    Spacer()
                                    if let svc = reactor.bridgedService {
                                        Text(svc)
                                            .font(.cola(.caption2, weight: .semibold))
                                            .padding(.horizontal, 6)
                                            .padding(.vertical, 2)
                                            .background(Capsule().fill(Color.primary.opacity(0.08)))
                                    }
                                }
                                }
                                .buttonStyle(.plain)
                            }
                        }
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .onAppear {
            if selectedEmoji == nil {
                selectedEmoji = initialEmoji ?? reactions.first?.emoji
            }
        }
    }
}

private enum ChannelInfoTab: String, CaseIterable, Identifiable {
    case threads
    case members
    var id: String { rawValue }
}

private func memberPresenceRank(_ onlineState: String) -> Int {
    switch onlineState.lowercased() {
    case "online": return 0
    case "away", "idle": return 1
    case "dnd", "busy": return 2
    default: return 3
    }
}

private func memberPresenceColor(_ onlineState: String) -> Color {
    switch onlineState.lowercased() {
    case "online": return Color(red: 0.14, green: 0.65, blue: 0.35)
    case "away", "idle": return Color(red: 0.94, green: 0.70, blue: 0.20)
    case "dnd", "busy": return Color(red: 0.93, green: 0.26, blue: 0.27)
    default: return Color(red: 0.50, green: 0.52, blue: 0.56)
    }
}

struct ChannelInfoSheetView: View {
    let spaceName: String
    let channelName: String
    let topic: String
    let memberCount: Int
    let thread: ThreadSummaryModel?
    let channelId: String
    let threads: [ThreadSummaryModel]
    let members: [MemberSummaryModel]
    var hasMoreThreads: Bool = false
    var isLoadingMoreThreads: Bool = false
    var hasMoreMembers: Bool = false
    var isLoadingMoreMembers: Bool = false
    var isMuted: Bool = false
    let onEvent: (HostEvent) -> Void
    let onAction: (SheetAction) -> Void

    @State private var selectedTab: ChannelInfoTab = .threads
    @State private var memberQuery = ""
    @State private var showNewThreadAlert = false
    @State private var newThreadName = ""

    private var channelThreads: [ThreadSummaryModel] {
        threads
            .filter { $0.channelId == channelId }
            .sorted { a, b in
                if a.isClosed != b.isClosed { return !a.isClosed }
                if a.following != b.following { return a.following }
                if a.hasUnread != b.hasUnread { return a.hasUnread }
                return a.messageCount > b.messageCount
            }
    }

    private var sortedMembers: [MemberSummaryModel] {
        let q = memberQuery.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        return members
            .filter {
                q.isEmpty
                    || $0.displayName.lowercased().contains(q)
                    || $0.handle.lowercased().contains(q)
            }
            .sorted { a, b in
                let ra = memberPresenceRank(a.onlineState)
                let rb = memberPresenceRank(b.onlineState)
                if ra != rb { return ra < rb }
                return a.displayName.localizedCaseInsensitiveCompare(b.displayName) == .orderedAscending
            }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            VStack(alignment: .leading, spacing: 3) {
                Text(thread != nil ? channelName : "#\(channelName)")
                    .font(.cola(.title2, weight: .bold))
                Text("\(spaceName) · \(memberCount) members")
                    .font(.cola(.caption))
                    .foregroundStyle(.secondary)
                if let thread, (thread.isClosed || thread.isLocked) {
                    HStack(spacing: 6) {
                        if thread.isClosed {
                            Text("Closed")
                                .font(.cola(.caption2, weight: .semibold))
                                .padding(.horizontal, 8)
                                .padding(.vertical, 3)
                                .background(Capsule().fill(Color.primary.opacity(0.1)))
                        }
                        if thread.isLocked {
                            Text("Locked")
                                .font(.cola(.caption2, weight: .semibold))
                                .padding(.horizontal, 8)
                                .padding(.vertical, 3)
                                .background(Capsule().fill(Color.primary.opacity(0.1)))
                        }
                    }
                    .padding(.top, 4)
                }
                if !topic.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    Text(topic)
                        .font(.cola(.subheadline))
                        .foregroundStyle(.secondary)
                        .padding(.top, 2)
                }
            }

            if let thread {
                Button {
                    onAction(.toggleFollowThread(threadId: thread.id))
                } label: {
                    Text(thread.following ? "Following" : "Follow thread")
                        .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
                .tint(thread.following ? .secondary : ColaTheme.accent)

                if thread.canClose || thread.canLock {
                    HStack(spacing: 10) {
                        if thread.canClose {
                            Button(thread.isClosed ? "Reopen" : "Close") {
                                onAction(.setThreadClosed(threadId: thread.id, closed: !thread.isClosed))
                            }
                            .buttonStyle(.bordered)
                            .frame(maxWidth: .infinity)
                        }
                        if thread.canLock {
                            Button(thread.isLocked ? "Unlock" : "Lock") {
                                onAction(.setThreadLocked(threadId: thread.id, locked: !thread.isLocked))
                            }
                            .buttonStyle(.bordered)
                            .frame(maxWidth: .infinity)
                        }
                    }
                }
                if thread.canDelete {
                    Button("Delete thread", role: .destructive) {
                        onAction(.deleteThread(threadId: thread.id))
                    }
                    .buttonStyle(.bordered)
                    .frame(maxWidth: .infinity)
                }
            } else {
                Button(isMuted ? "Unmute channel" : "Mute channel") {
                    onAction(.toggleMuteChannel(channelId: channelId))
                }
                .buttonStyle(.bordered)
                .frame(maxWidth: .infinity)
            }

            Picker("Section", selection: $selectedTab) {
                Text("Threads (\(channelThreads.count))").tag(ChannelInfoTab.threads)
                Text("Members (\(members.count))").tag(ChannelInfoTab.members)
            }
            .pickerStyle(.segmented)

            switch selectedTab {
            case .threads:
                if thread == nil {
                    Button {
                        newThreadName = ""
                        showNewThreadAlert = true
                    } label: {
                        HStack(spacing: 6) {
                            PhosphorIcon(name: "ic_phosphor_plus", size: 14)
                            Text("New thread")
                        }
                        .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.bordered)
                }

                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 8) {
                        if channelThreads.isEmpty {
                            Text("No threads in this channel yet")
                                .font(.cola(.subheadline))
                                .foregroundStyle(.secondary)
                                .padding(.vertical, 12)
                        } else {
                            ForEach(channelThreads) { t in
                                let isCurrent = thread?.id == t.id
                                HStack(spacing: 10) {
                                    Button {
                                        onAction(.openThread(threadId: t.id))
                                    } label: {
                                        VStack(alignment: .leading, spacing: 2) {
                                            Text(t.name)
                                                .font(.cola(.body, weight: .semibold))
                                                .foregroundStyle(.primary)
                                                .lineLimit(1)
                                            let parts: [String] = {
                                                var p = [t.messageCount == 1 ? "1 reply" : "\(t.messageCount) replies"]
                                                if t.isClosed { p.append("Closed") }
                                                if t.isLocked { p.append("Locked") }
                                                return p
                                            }()
                                            Text(parts.joined(separator: " · "))
                                                .font(.cola(.caption2))
                                                .foregroundStyle(.secondary)
                                                .lineLimit(1)
                                        }
                                        .frame(maxWidth: .infinity, alignment: .leading)
                                    }
                                    .buttonStyle(.plain)

                                    Button {
                                        onEvent(.toggleFollowThread(threadId: t.id))
                                    } label: {
                                        Text(t.following ? "Following" : "Follow")
                                            .font(.cola(.caption2, weight: .semibold))
                                            .foregroundStyle(t.following ? Color.primary : Color.secondary)
                                            .padding(.horizontal, 10)
                                            .padding(.vertical, 5)
                                            .background(
                                                Capsule().fill(
                                                    t.following
                                                        ? ColaTheme.accent.opacity(0.2)
                                                        : Color.primary.opacity(0.08)
                                                )
                                            )
                                    }
                                    .buttonStyle(.plain)
                                }
                                .padding(.horizontal, 12)
                                .padding(.vertical, 10)
                                .background(
                                    RoundedRectangle(cornerRadius: 12, style: .continuous)
                                        .fill(
                                            isCurrent
                                                ? ColaTheme.accent.opacity(0.14)
                                                : Color.primary.opacity(0.06)
                                        )
                                )
                            }
                            if isLoadingMoreThreads {
                                HStack {
                                    Spacer()
                                    ProgressView()
                                    Spacer()
                                }
                                .padding(.vertical, 8)
                            } else if hasMoreThreads {
                                Button {
                                    onEvent(.loadMoreThreads(channelId: channelId))
                                } label: {
                                    Text("Load more threads")
                                        .font(.cola(.subheadline, weight: .medium))
                                        .frame(maxWidth: .infinity)
                                        .padding(.vertical, 8)
                                }
                                .buttonStyle(.plain)
                                .foregroundStyle(ColaTheme.accent)
                                .onAppear {
                                    onEvent(.loadMoreThreads(channelId: channelId))
                                }
                            }
                        }
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)

            case .members:
                if members.count > 8 {
                    TextField("Search members", text: $memberQuery)
                        .textFieldStyle(.roundedBorder)
                        .autocorrectionDisabled()
                        .textInputAutocapitalization(.never)
                }

                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 10) {
                        if sortedMembers.isEmpty {
                            Text(members.isEmpty ? "No members loaded" : "No matching members")
                                .font(.cola(.subheadline))
                                .foregroundStyle(.secondary)
                                .padding(.vertical, 12)
                        } else {
                            ForEach(sortedMembers) { member in
                                Button {
                                    onEvent(.openUserProfile(did: member.did))
                                } label: {
                                HStack(spacing: 10) {
                                    ZStack(alignment: .bottomTrailing) {
                                        ColaAvatarView(
                                            initials: member.initials,
                                            remoteUrl: member.avatarUrl,
                                            localPath: member.avatarLocalPath,
                                            size: 34,
                                            cornerRadius: 17,
                                            background: Color(
                                                red: Double((member.avatarColor >> 16) & 0xFF) / 255.0,
                                                green: Double((member.avatarColor >> 8) & 0xFF) / 255.0,
                                                blue: Double(member.avatarColor & 0xFF) / 255.0
                                            )
                                        )
                                        Circle()
                                            .fill(memberPresenceColor(member.onlineState))
                                            .frame(width: 10, height: 10)
                                            .overlay(Circle().stroke(Color(.systemBackground), lineWidth: 1.5))
                                    }
                                    VStack(alignment: .leading, spacing: 1) {
                                        HStack(spacing: 6) {
                                            Text(member.displayName)
                                                .font(.cola(.body, weight: .medium))
                                                .foregroundStyle(.primary)
                                                .lineLimit(1)
                                            if member.isBot {
                                                Text("BOT")
                                                    .font(.cola(size: 9, weight: .bold))
                                                    .padding(.horizontal, 4)
                                                    .padding(.vertical, 1)
                                                    .background(
                                                        RoundedRectangle(cornerRadius: 4, style: .continuous)
                                                            .fill(Color.primary.opacity(0.12))
                                                    )
                                            }
                                        }
                                        Text("@\(member.handle)")
                                            .font(.cola(.caption2))
                                            .foregroundStyle(.secondary)
                                            .lineLimit(1)
                                    }
                                    Spacer()
                                }
                                }
                                .buttonStyle(.plain)
                            }
                            if isLoadingMoreMembers {
                                HStack {
                                    Spacer()
                                    ProgressView()
                                    Spacer()
                                }
                                .padding(.vertical, 8)
                            } else if hasMoreMembers {
                                Button {
                                    onEvent(.loadMoreMembers)
                                } label: {
                                    Text("Load more members")
                                        .font(.cola(.subheadline, weight: .medium))
                                        .frame(maxWidth: .infinity)
                                        .padding(.vertical, 8)
                                }
                                .buttonStyle(.plain)
                                .foregroundStyle(ColaTheme.accent)
                                .onAppear {
                                    onEvent(.loadMoreMembers)
                                }
                            }
                        }
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .alert("New Thread", isPresented: $showNewThreadAlert) {
            TextField("Thread name", text: $newThreadName)
            Button("Cancel", role: .cancel) {}
            Button("Create") {
                onEvent(
                    .createThread(
                        channelId: channelId,
                        name: newThreadName.trimmingCharacters(in: .whitespacesAndNewlines),
                        anchorMessageId: nil
                    )
                )
            }
        }
    }
}

struct UserProfileSheetView: View {
    let did: String
    let displayName: String
    let handle: String
    let avatarUrl: String?
    let avatarLocalPath: String?
    let descriptionText: String
    let pronouns: String
    let accentColor: String?
    let bannerColor: String?
    let onlineState: String
    let statusText: String
    let statusEmoji: String
    let isBot: Bool
    let isLoading: Bool
    let onAction: (SheetAction) -> Void

    private var customStatus: String {
        [statusEmoji.trimmingCharacters(in: .whitespaces), statusText.trimmingCharacters(in: .whitespaces)]
            .filter { !$0.isEmpty }
            .joined(separator: " ")
    }

    private func colorFromHex(_ hex: String?) -> Color? {
        guard let raw = hex?.trimmingCharacters(in: .whitespacesAndNewlines)
            .trimmingCharacters(in: CharacterSet(charactersIn: "#")),
              raw.count == 6,
              let val = UInt32(raw, radix: 16) else { return nil }
        return Color(
            red: Double((val >> 16) & 0xFF) / 255.0,
            green: Double((val >> 8) & 0xFF) / 255.0,
            blue: Double(val & 0xFF) / 255.0
        )
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                RoundedRectangle(cornerRadius: 14, style: .continuous)
                    .fill(colorFromHex(bannerColor) ?? ColaTheme.accent.opacity(0.35))
                    .frame(height: 72)

                HStack(alignment: .bottom, spacing: 12) {
                    ZStack(alignment: .bottomTrailing) {
                        ColaAvatarView(
                            initials: String(displayName.prefix(2)).uppercased(),
                            remoteUrl: avatarUrl,
                            localPath: avatarLocalPath,
                            size: 64,
                            cornerRadius: 32,
                            background: colorFromHex(accentColor) ?? ColaTheme.accent
                        )
                        .overlay(Circle().stroke(Color(.systemBackground), lineWidth: 3))
                        Circle()
                            .fill(memberPresenceColor(onlineState))
                            .frame(width: 16, height: 16)
                            .overlay(Circle().stroke(Color(.systemBackground), lineWidth: 2.5))
                    }
                    if isLoading {
                        ProgressView()
                            .padding(.bottom, 8)
                    }
                    Spacer()
                }
                .padding(.top, -34)
                .padding(.horizontal, 8)

                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 8) {
                        Text(displayName)
                            .font(.cola(.title2, weight: .bold))
                            .lineLimit(1)
                        if isBot {
                            Text("BOT")
                                .font(.cola(size: 10, weight: .bold))
                                .padding(.horizontal, 5)
                                .padding(.vertical, 2)
                                .background(
                                    RoundedRectangle(cornerRadius: 4, style: .continuous)
                                        .fill(Color.primary.opacity(0.12))
                                )
                        }
                    }

                    Text(pronouns.isEmpty ? "@\(handle)" : "@\(handle) · \(pronouns)")
                        .font(.cola(.caption))
                        .foregroundStyle(.secondary)

                    if !customStatus.isEmpty {
                        Text(customStatus)
                            .font(.cola(.caption))
                            .padding(.horizontal, 10)
                            .padding(.vertical, 6)
                            .background(
                                RoundedRectangle(cornerRadius: 10, style: .continuous)
                                    .fill(Color.primary.opacity(0.08))
                            )
                    }

                    if !descriptionText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                        Text(descriptionText)
                            .font(.cola(.body))
                            .padding(.top, 4)
                    }

                    HStack(spacing: 8) {
                        Button("Copy handle") {
                            onAction(.copyText(text: "@\(handle)"))
                        }
                        .buttonStyle(.bordered)
                        .frame(maxWidth: .infinity)
                        Button("Copy DID") {
                            onAction(.copyText(text: did))
                        }
                        .buttonStyle(.bordered)
                        .frame(maxWidth: .infinity)
                    }
                    .padding(.top, 8)
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
    }
}

struct SpaceInfoSheetView: View {
    let spaceId: String
    let name: String
    let handle: String
    let descriptionText: String
    let memberCount: Int
    let iconUrl: String?
    let iconLocalPath: String?
    let bannerUrl: String?
    let bannerLocalPath: String?
    let inviteUrl: String?
    let isCreatingInvite: Bool
    let isLeaving: Bool
    let error: String?
    let canLeave: Bool
    var isMuted: Bool = false
    let onAction: (SheetAction) -> Void

    @State private var confirmLeave = false

    private var initials: String {
        let parts = name.split(separator: " ").prefix(2)
        let letters = parts.compactMap { $0.first }.map(String.init).joined()
        return letters.isEmpty ? "S" : letters.uppercased()
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                HStack(spacing: 12) {
                    ColaAvatarView(
                        initials: initials,
                        remoteUrl: iconUrl,
                        localPath: iconLocalPath,
                        size: 56,
                        cornerRadius: 16,
                        background: ColaTheme.accent
                    )
                    VStack(alignment: .leading, spacing: 2) {
                        Text(name)
                            .font(.cola(.title2, weight: .bold))
                            .lineLimit(1)
                        let parts: [String] = {
                            var list: [String] = []
                            if !handle.isEmpty { list.append("@\(handle)") }
                            if memberCount > 0 { list.append("\(memberCount) members") }
                            return list
                        }()
                        if !parts.isEmpty {
                            Text(parts.joined(separator: " · "))
                                .font(.cola(.caption))
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                        }
                    }
                    Spacer()
                }

                if !descriptionText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    Text(descriptionText)
                        .font(.cola(.subheadline))
                        .foregroundStyle(.secondary)
                }

                Button {
                    onAction(.createSpaceInvite(spaceId: spaceId))
                } label: {
                    HStack(spacing: 8) {
                        if isCreatingInvite {
                            ProgressView()
                                .controlSize(.small)
                            Text("Creating invite...")
                        } else {
                            Text("Create & copy invite link")
                        }
                    }
                    .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
                .tint(ColaTheme.accent)
                .disabled(isCreatingInvite || isLeaving)

                if let inviteUrl, !inviteUrl.isEmpty {
                    HStack(spacing: 8) {
                        Text(inviteUrl)
                            .font(.cola(.caption))
                            .foregroundStyle(.primary)
                            .lineLimit(1)
                            .truncationMode(.middle)
                        Spacer()
                        Button("Copy") {
                            onAction(.copyText(text: inviteUrl))
                        }
                        .font(.cola(.caption, weight: .semibold))
                        .buttonStyle(.bordered)
                    }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 10)
                    .background(
                        RoundedRectangle(cornerRadius: 12, style: .continuous)
                            .fill(Color.primary.opacity(0.07))
                    )
                }

                if let error, !error.isEmpty {
                    Text(error)
                        .font(.cola(.caption))
                        .foregroundStyle(.red)
                }

                Button(isMuted ? "Unmute Space" : "Mute Space") {
                    onAction(.toggleMuteSpace(spaceId: spaceId))
                }
                .buttonStyle(.bordered)
                .frame(maxWidth: .infinity)
                .disabled(isLeaving || isCreatingInvite)

                if canLeave {
                    Button(role: .destructive) {
                        confirmLeave = true
                    } label: {
                        HStack(spacing: 8) {
                            if isLeaving {
                                ProgressView()
                                    .controlSize(.small)
                                Text("Leaving...")
                            } else {
                                Text("Leave Space")
                            }
                        }
                        .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.bordered)
                    .disabled(isLeaving || isCreatingInvite)
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .alert("Leave Space?", isPresented: $confirmLeave) {
            Button("Cancel", role: .cancel) {}
            Button("Leave", role: .destructive) {
                onAction(.leaveSpace(spaceId: spaceId))
            }
        } message: {
            Text("You will leave \(name). You can rejoin later with an invite link.")
        }
    }
}
