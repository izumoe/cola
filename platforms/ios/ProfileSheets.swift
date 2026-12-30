import PhotosUI
import SwiftUI
import UIKit

func colibriPresenceColor(for onlineState: String) -> Color {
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

func colibriColor(fromHex hex: String?) -> Color? {
    guard let raw = hex?.trimmingCharacters(in: .whitespacesAndNewlines) else { return nil }
    let clean = raw.hasPrefix("#") ? String(raw.dropFirst()) : raw
    guard clean.count == 6, let value = UInt64(clean, radix: 16) else { return nil }
    let r = Double((value >> 16) & 0xFF) / 255.0
    let g = Double((value >> 8) & 0xFF) / 255.0
    let b = Double(value & 0xFF) / 255.0
    return Color(red: r, green: g, blue: b)
}

private func isLightHex(_ hex: String?) -> Bool {
    guard let raw = hex?.trimmingCharacters(in: .whitespacesAndNewlines) else { return false }
    let clean = raw.hasPrefix("#") ? String(raw.dropFirst()) : raw
    guard clean.count == 6, let value = UInt64(clean, radix: 16) else { return false }
    let r = Double((value >> 16) & 0xFF) / 255.0
    let g = Double((value >> 8) & 0xFF) / 255.0
    let b = Double(value & 0xFF) / 255.0
    return (0.299 * r + 0.587 * g + 0.114 * b) > 0.62
}

private let presenceChoices: [(String, String)] = [
    ("online", "Online"),
    ("away", "Away"),
    ("dnd", "DND"),
    ("offline", "Offline"),
]

private let accentSwatches: [String] = [
    "#5865F2", "#23A55A", "#E91E63", "#F0B232", "#00A8FC", "#9B59B6", "#ED4245",
]

private let bannerSwatches: [String] = [
    "#5865F2", "#1E1F22", "#2B2D31", "#0F4C81", "#1B4332", "#5A189A", "#7F1D1D",
]

private let quickReactions: [String] = ["🔥", "❤️", "👍", "😂", "🎉", "👀", "⚡"]

struct MessageDetailSheetView: View {
    let messageId: String
    let authorName: String
    let authorHandle: String
    let authorAvatarUrl: String?
    let authorAvatarLocalPath: String?
    let timestamp: String
    let bodyText: String
    let reactions: [ReactionModel]
    var customEmojis: [CustomEmojiModel] = []
    let bridgedSource: String?
    let isMine: Bool
    let edited: Bool
    var onOpenReactionPicker: () -> Void = {}
    let onAction: (SheetAction) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 12) {
                ColibriAvatarView(
                    initials: String(authorName.prefix(2)).uppercased(),
                    remoteUrl: authorAvatarUrl,
                    localPath: authorAvatarLocalPath,
                    size: 40,
                    cornerRadius: 20,
                    background: Color(red: 0.345, green: 0.396, blue: 0.949)
                )
                VStack(alignment: .leading, spacing: 2) {
                    Text(authorName).font(.colibri(.headline, weight: .semibold))
                    HStack(spacing: 6) {
                        Text("@\(authorHandle) · \(timestamp)")
                            .font(.colibri(.caption))
                            .foregroundStyle(.secondary)
                        if edited {
                            Text("(edited)")
                                .font(.colibri(.caption2))
                                .foregroundStyle(.secondary)
                                .padding(.horizontal, 5)
                                .padding(.vertical, 1)
                                .background(.secondary.opacity(0.16), in: RoundedRectangle(cornerRadius: 5))
                        }
                    }
                }
                Spacer()
                if let bridgedSource {
                    Text(bridgedSource)
                        .font(.colibri(.caption2))
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .background(.secondary.opacity(0.15), in: RoundedRectangle(cornerRadius: 8))
                }
            }

            ScrollView {
                Text(bodyText)
                    .font(.colibri(.body))
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .frame(maxHeight: 260)

            let customReactions = reactions.filter {
                $0.customEmojiUri != nil || ($0.emoji.hasPrefix(":") && $0.emoji.hasSuffix(":"))
            }
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    ForEach(customReactions) { rx in
                        let reacted = rx.reactedByMe
                        Button {
                            onAction(.toggleReaction(messageId: messageId, emoji: rx.emoji))
                        } label: {
                            HStack(spacing: 5) {
                                ColibriEmojiImageView(
                                    shortcode: rx.emoji,
                                    remoteUrl: rx.customEmojiUrl,
                                    localPath: rx.customEmojiLocalPath,
                                    size: 18
                                )
                                Text("\(rx.count)")
                                    .font(.colibri(.subheadline, weight: reacted ? .semibold : .medium))
                            }
                            .padding(.horizontal, 10)
                            .padding(.vertical, 6)
                            .background(
                                Capsule().fill(
                                    reacted
                                        ? Color(red: 0.345, green: 0.396, blue: 0.949).opacity(0.24)
                                        : Color.secondary.opacity(0.14)
                                )
                            )
                            .overlay(
                                Capsule().strokeBorder(
                                    reacted ? Color(red: 0.345, green: 0.396, blue: 0.949) : Color.secondary.opacity(0.25),
                                    lineWidth: reacted ? 1.5 : 0.75
                                )
                            )
                        }
                        .buttonStyle(.plain)
                    }
                    ForEach(quickReactions, id: \.self) { emoji in
                        let match = reactions.first(where: { $0.emoji == emoji })
                        let reacted = match?.reactedByMe == true
                        let label = match.map { "\(emoji) \($0.count)" } ?? emoji
                        Button {
                            onAction(.toggleReaction(messageId: messageId, emoji: emoji))
                        } label: {
                            Text(label)
                                .font(.colibri(.subheadline, weight: reacted ? .semibold : .medium))
                                .padding(.horizontal, 12)
                                .padding(.vertical, 7)
                                .background(
                                    Capsule().fill(
                                        reacted
                                            ? Color(red: 0.345, green: 0.396, blue: 0.949).opacity(0.24)
                                            : Color.secondary.opacity(0.14)
                                    )
                                )
                                .overlay(
                                    Capsule().strokeBorder(
                                        reacted ? Color(red: 0.345, green: 0.396, blue: 0.949) : Color.secondary.opacity(0.25),
                                        lineWidth: reacted ? 1.5 : 0.75
                                    )
                                )
                        }
                        .buttonStyle(.plain)
                    }
                    Button(action: onOpenReactionPicker) {
                        HStack(spacing: 4) {
                            PhosphorIcon(name: "ic_phosphor_smiley", size: 15)
                            PhosphorIcon(name: "ic_phosphor_plus", size: 11)
                        }
                        .padding(.horizontal, 10)
                        .padding(.vertical, 7)
                        .background(Capsule().fill(Color.secondary.opacity(0.14)))
                    }
                    .buttonStyle(.plain)
                }
            }

            if !customEmojis.isEmpty {
                let packLabel = customEmojis.compactMap(\.packName).first(where: { !$0.isEmpty }) ?? "Bluemoji Packs"
                VStack(alignment: .leading, spacing: 4) {
                    HStack {
                        Text(packLabel)
                            .font(.colibri(.caption2, weight: .semibold))
                            .foregroundStyle(.secondary)
                        Spacer()
                        Button("More…", action: onOpenReactionPicker)
                            .font(.colibri(.caption2, weight: .semibold))
                            .buttonStyle(.plain)
                    }
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 6) {
                            ForEach(Array(customEmojis.prefix(18))) { em in
                                let reacted = reactions.first(where: { $0.emoji == em.shortcode })?.reactedByMe == true
                                Button {
                                    onAction(.toggleReaction(messageId: messageId, emoji: em.shortcode))
                                } label: {
                                    ColibriEmojiImageView(
                                        shortcode: em.shortcode,
                                        remoteUrl: em.imageUrl,
                                        localPath: em.imageLocalPath,
                                        size: 24
                                    )
                                    .padding(6)
                                    .background(
                                        RoundedRectangle(cornerRadius: 10, style: .continuous).fill(
                                            reacted
                                                ? Color(red: 0.345, green: 0.396, blue: 0.949).opacity(0.24)
                                                : Color.secondary.opacity(0.14)
                                        )
                                    )
                                    .overlay(
                                        RoundedRectangle(cornerRadius: 10, style: .continuous).strokeBorder(
                                            reacted ? Color(red: 0.345, green: 0.396, blue: 0.949) : Color.clear,
                                            lineWidth: 1.25
                                        )
                                    )
                                }
                                .buttonStyle(.plain)
                            }
                        }
                    }
                }
            }

            HStack(spacing: 10) {
                Button("Reply") { onAction(.replyToMessage(messageId: messageId)) }
                    .buttonStyle(.borderedProminent)
                    .frame(maxWidth: .infinity)
                Button {
                    onAction(.copyMessageText(messageId: messageId))
                } label: {
                    HStack(spacing: 6) {
                        PhosphorIcon(name: "ic_phosphor_copy", size: 15)
                        Text("Copy")
                    }
                }
                .buttonStyle(.bordered)
                .frame(maxWidth: .infinity)
            }

            if isMine {
                HStack(spacing: 10) {
                    Button {
                        onAction(.editMessage(messageId: messageId))
                    } label: {
                        HStack(spacing: 6) {
                            PhosphorIcon(name: "ic_phosphor_pencil_simple", size: 15)
                            Text("Edit")
                        }
                    }
                    .buttonStyle(.bordered)
                    .frame(maxWidth: .infinity)

                    Button(role: .destructive) {
                        onAction(.deleteMessage(messageId: messageId))
                    } label: {
                        HStack(spacing: 6) {
                            PhosphorIcon(name: "ic_phosphor_trash", size: 15)
                            Text("Delete")
                        }
                    }
                    .buttonStyle(.borderedProminent)
                    .frame(maxWidth: .infinity)
                }
            } else {
                Button("Simulate Stream") { onAction(.simulateIncomingMessage) }
                    .buttonStyle(.bordered)
                    .frame(maxWidth: .infinity)
            }
        }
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
        let accent = colibriColor(fromHex: accentColor) ?? Color(red: 0.345, green: 0.396, blue: 0.949)
        let banner = colibriColor(fromHex: bannerColor) ?? accent.opacity(0.85)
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
                        ColibriAvatarView(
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
                            .fill(colibriPresenceColor(for: onlineState))
                            .frame(width: 14, height: 14)
                            .padding(2.5)
                            .background(Circle().fill(Color(uiColor: .systemBackground)))
                    }
                    .padding(.leading, 14)
                }

                VStack(alignment: .leading, spacing: 4) {
                    HStack(spacing: 8) {
                        Text(displayName).font(.colibri(.title2, weight: .bold))
                        if !pronouns.trimmingCharacters(in: .whitespaces).isEmpty {
                            Text(pronouns)
                                .font(.colibri(.caption2))
                                .foregroundStyle(.secondary)
                                .padding(.horizontal, 7)
                                .padding(.vertical, 2)
                                .background(.secondary.opacity(0.16), in: RoundedRectangle(cornerRadius: 7))
                        }
                    }
                    Text("@\(handle)").font(.colibri(.body, weight: .medium)).foregroundStyle(accent)
                    if !statusLine.isEmpty {
                        Text(statusLine)
                            .font(.colibri(.caption))
                            .padding(.horizontal, 10)
                            .padding(.vertical, 5)
                            .background(.secondary.opacity(0.14), in: RoundedRectangle(cornerRadius: 10))
                            .padding(.top, 2)
                    }
                    if !descriptionText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                        Text(descriptionText)
                            .font(.colibri(.subheadline))
                            .padding(.top, 4)
                    }
                }

                HStack(spacing: 6) {
                    ForEach(presenceChoices, id: \.0) { stateKey, label in
                        let selected = onlineState.lowercased() == stateKey
                        let color = colibriPresenceColor(for: stateKey)
                        Button {
                            onEvent(.setOnlineStatus(onlineState: stateKey, statusText: statusText, statusEmoji: statusEmoji))
                        } label: {
                            HStack(spacing: 4) {
                                Circle().fill(color).frame(width: 7, height: 7)
                                Text(label).font(.colibri(.caption2, weight: selected ? .bold : .medium))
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
                .font(.colibri(.caption))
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
        let accent = colibriColor(fromHex: accentColor) ?? Color(red: 0.345, green: 0.396, blue: 0.949)
        let banner = colibriColor(fromHex: bannerColor) ?? accent.opacity(0.85)
        let effectiveLocalPath = clearAvatar ? nil : (pickedAvatarPath ?? avatarLocalPath)
        let effectiveUrl = (clearAvatar || pickedAvatarPath != nil) ? nil : avatarUrl

        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("Edit Profile").font(.colibri(.title2, weight: .bold))
                Spacer()
                Text("@\(handle)").font(.colibri(.caption)).foregroundStyle(.secondary)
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
                                    ColibriAvatarView(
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
                                        .background(Circle().fill(Color(red: 0.345, green: 0.396, blue: 0.949)))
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
                                .font(.colibri(.caption, weight: .semibold))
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
                        Text("Display Name (\(displayName.count)/64)").font(.colibri(.caption, weight: .semibold))
                        TextField("Display Name", text: $displayName)
                            .textFieldStyle(.roundedBorder)
                            .disabled(isSaving)
                    }

                    VStack(alignment: .leading, spacing: 4) {
                        Text("Pronouns").font(.colibri(.caption, weight: .semibold))
                        TextField("they/them, she/her, he/him…", text: $pronouns)
                            .textFieldStyle(.roundedBorder)
                            .disabled(isSaving)
                    }

                    VStack(alignment: .leading, spacing: 4) {
                        Text("Bio (\(descriptionText.count)/256)").font(.colibri(.caption, weight: .semibold))
                        TextField("Tell people about yourself", text: $descriptionText, axis: .vertical)
                            .lineLimit(1...3)
                            .textFieldStyle(.roundedBorder)
                            .disabled(isSaving)
                    }

                    VStack(alignment: .leading, spacing: 6) {
                        Text("Presence").font(.colibri(.caption, weight: .semibold))
                        HStack(spacing: 6) {
                            ForEach(presenceChoices, id: \.0) { stateKey, label in
                                let selected = onlineState.lowercased() == stateKey
                                let color = colibriPresenceColor(for: stateKey)
                                Button {
                                    onlineState = stateKey
                                } label: {
                                    HStack(spacing: 4) {
                                        Circle().fill(color).frame(width: 7, height: 7)
                                        Text(label).font(.colibri(.caption2, weight: selected ? .bold : .medium))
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
                            Text("Sync with Bluesky").font(.colibri(.subheadline, weight: .medium))
                            Text("Mirror display name, bio, and avatar updates.")
                                .font(.colibri(.caption2))
                                .foregroundStyle(.secondary)
                        }
                    }
                    .disabled(isSaving)

                    if let error {
                        Text(error)
                            .font(.colibri(.caption))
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
            Text(title).font(.colibri(.caption, weight: .semibold))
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
                                Text("–").font(.colibri(.caption))
                            }
                        }
                        .frame(width: 32, height: 32)
                        .overlay(Circle().strokeBorder(isNone ? Color.accentColor : Color.secondary.opacity(0.4), lineWidth: isNone ? 2 : 1))
                    }
                    .buttonStyle(.plain)
                    .disabled(isSaving)

                    ForEach(swatches, id: \.self) { hex in
                        let selected = selection.wrappedValue?.caseInsensitiveCompare(hex) == .orderedSame
                        let color = colibriColor(fromHex: hex) ?? .accentColor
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

func stagePickedImage(_ item: PhotosPickerItem) async -> String? {
    guard let data = try? await item.loadTransferable(type: Data.self),
          !data.isEmpty,
          data.count <= 8 * 1024 * 1024 else {
        return nil
    }
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent("colibri_uploads", isDirectory: true)
    try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    let fileUrl = dir.appendingPathComponent("\(UUID().uuidString).jpg")
    do {
        try data.write(to: fileUrl, options: .atomic)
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
                    ColibriEmojiImageView(
                        shortcode: spotlight.shortcode,
                        remoteUrl: spotlight.imageUrl,
                        localPath: spotlight.imageLocalPath,
                        size: 52
                    )
                    VStack(alignment: .leading, spacing: 2) {
                        Text(spotlight.shortcode)
                            .font(.colibri(.headline, weight: .bold))
                            .lineLimit(1)
                        Text("From \(name.isEmpty ? "Bluemoji Pack" : name)")
                            .font(.colibri(.caption))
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
                        .font(.colibri(.title2, weight: .bold))
                        .lineLimit(1)
                    Spacer()
                    Text(isLoading ? "Loading…" : "\(emojis.count) emojis")
                        .font(.colibri(.caption2, weight: .semibold))
                        .padding(.horizontal, 9)
                        .padding(.vertical, 4)
                        .background(Capsule().fill(Color.secondary.opacity(0.18)))
                }
                if !descriptionText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    Text(descriptionText)
                        .font(.colibri(.caption))
                        .foregroundStyle(.secondary)
                        .lineLimit(2)
                }
                Text("By \(shortOwner)")
                    .font(.colibri(.caption2))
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
                        .font(.colibri(.caption))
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
                                    ColibriEmojiImageView(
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
                                .font(.colibri(.caption2))
                                .foregroundStyle(.secondary)
                                .padding(.top, 4)
                        }
                    }
                }
            }

            if let sel = selectedEmoji, sel.uri != focusedEmoji?.uri {
                HStack(spacing: 10) {
                    ColibriEmojiImageView(
                        shortcode: sel.shortcode,
                        remoteUrl: sel.imageUrl,
                        localPath: sel.imageLocalPath,
                        size: 28
                    )
                    Text(sel.shortcode)
                        .font(.colibri(.subheadline, weight: .semibold))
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
                    .font(.colibri(.caption))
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
