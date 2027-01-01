import AVFoundation
import PhotosUI
import SwiftUI
import UIKit
import UniformTypeIdentifiers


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
    var onOpenSettings: (() -> Void)? = nil
    let onAction: (SheetAction) -> Void
    let onEvent: (HostEvent) -> Void

    @Environment(\.colorScheme) private var colorScheme
    @State private var statusEmojiDraft: String = ""
    @State private var statusTextDraft: String = ""
    @State private var showConnectionDetails: Bool = false
    @State private var confirmSignOut: Bool = false

    var body: some View {
        let surface = ColaTheme.surface(isDark: colorScheme == .dark)
        let accent = colaColor(fromHex: accentColor) ?? ColaTheme.accent
        let banner = colaColor(fromHex: bannerColor) ?? accent.opacity(0.85)
        let statusLine = [statusEmoji.trimmingCharacters(in: .whitespaces), statusText.trimmingCharacters(in: .whitespaces)]
            .filter { !$0.isEmpty }
            .joined(separator: " ")
        let statusDirty = statusTextDraft.trimmingCharacters(in: .whitespacesAndNewlines) != statusText.trimmingCharacters(in: .whitespacesAndNewlines)
            || statusEmojiDraft.trimmingCharacters(in: .whitespacesAndNewlines) != statusEmoji.trimmingCharacters(in: .whitespacesAndNewlines)

        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                if let onOpenSettings {
                    HStack {
                        Text("Profile")
                            .font(.cola(.title3, weight: .bold))
                        Spacer()
                        Button(action: onOpenSettings) {
                            PhosphorIcon(name: "ic_phosphor_gear_six", size: 20)
                                .foregroundStyle(.primary)
                                .frame(width: 38, height: 38)
                                .background(Circle().fill(Color.primary.opacity(0.06)))
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Settings")
                    }
                    .padding(.bottom, 12)
                }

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
                        .background(Circle().fill(surface))

                        Circle()
                            .fill(colaPresenceColor(for: onlineState))
                            .frame(width: 14, height: 14)
                            .padding(2.5)
                            .background(Circle().fill(surface))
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
                                .background(Color.primary.opacity(0.08), in: RoundedRectangle(cornerRadius: 7))
                        }
                    }
                    Text("@\(handle)").font(.cola(.body, weight: .medium)).foregroundStyle(accent)
                    if !statusLine.isEmpty {
                        Text(statusLine)
                            .font(.cola(.caption))
                            .padding(.horizontal, 10)
                            .padding(.vertical, 5)
                            .background(Color.primary.opacity(0.06), in: RoundedRectangle(cornerRadius: 10))
                            .padding(.top, 2)
                    }
                    if !descriptionText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                        Text(descriptionText)
                            .font(.cola(.subheadline))
                            .padding(.top, 4)
                    }
                }
                .padding(.top, 6)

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
                            .padding(.vertical, 8)
                            .background(Capsule().fill(selected ? color.opacity(0.18) : Color.primary.opacity(0.06)))
                            .overlay(Capsule().strokeBorder(selected ? color : Color.clear, lineWidth: 1.25))
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(.top, 14)

                SheetSectionHeader(title: "Custom status")
                VStack(alignment: .leading, spacing: 10) {
                    HStack(spacing: 8) {
                        TextField("😊", text: $statusEmojiDraft)
                            .frame(width: 48)
                            .multilineTextAlignment(.center)
                            .padding(.vertical, 9)
                            .background(Color.primary.opacity(0.06), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                        TextField("What's your status?", text: $statusTextDraft)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 9)
                            .background(Color.primary.opacity(0.06), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                    }
                    if statusDirty || !statusLine.isEmpty || !statusTextDraft.isEmpty || !statusEmojiDraft.isEmpty {
                        HStack(spacing: 10) {
                            if statusDirty {
                                Button {
                                    onEvent(.setOnlineStatus(
                                        onlineState: onlineState,
                                        statusText: statusTextDraft.trimmingCharacters(in: .whitespacesAndNewlines),
                                        statusEmoji: statusEmojiDraft.trimmingCharacters(in: .whitespacesAndNewlines)
                                    ))
                                } label: {
                                    Text("Save status")
                                        .font(.cola(.caption, weight: .semibold))
                                        .foregroundStyle(.white)
                                        .padding(.horizontal, 14)
                                        .padding(.vertical, 7)
                                        .background(Capsule().fill(ColaTheme.accent))
                                }
                                .buttonStyle(.plain)
                            }
                            if !statusLine.isEmpty || !statusTextDraft.isEmpty || !statusEmojiDraft.isEmpty {
                                Button("Clear") {
                                    statusEmojiDraft = ""
                                    statusTextDraft = ""
                                    onEvent(.setOnlineStatus(onlineState: onlineState, statusText: "", statusEmoji: ""))
                                }
                                .buttonStyle(.plain)
                                .font(.cola(.caption, weight: .semibold))
                                .foregroundStyle(.secondary)
                            }
                            Spacer()
                        }
                    }
                }
                .padding(12)
                .background(RoundedRectangle(cornerRadius: 16, style: .continuous).fill(Color.primary.opacity(0.06)))
                .onAppear {
                    statusEmojiDraft = statusEmoji
                    statusTextDraft = statusText
                }
                .onChange(of: statusText) { _, next in statusTextDraft = next }
                .onChange(of: statusEmoji) { _, next in statusEmojiDraft = next }

                SheetSectionHeader(title: "Account")
                SheetGroup {
                    if canEdit {
                        SheetNavRow(icon: "ic_phosphor_pencil_simple", title: "Edit profile") {
                            onAction(.openEditProfile)
                        }
                        SheetRowDivider()
                    }
                    SheetNavRow(icon: "ic_phosphor_sparkle", title: "Switch to demo space") {
                        onAction(.switchToDemo)
                    }
                    SheetRowDivider()
                    Button {
                        withAnimation(.easeOut(duration: 0.2)) {
                            showConnectionDetails.toggle()
                        }
                    } label: {
                        HStack(spacing: 12) {
                            PhosphorIcon(name: "ic_phosphor_link", size: 18)
                                .foregroundStyle(ColaTheme.accent)
                                .frame(width: 22)
                            Text("Connection details")
                                .font(.cola(.subheadline, weight: .medium))
                                .foregroundStyle(.primary)
                            Spacer()
                            PhosphorIcon(
                                name: showConnectionDetails ? "ic_phosphor_caret_down" : "ic_phosphor_caret_right",
                                size: 13
                            )
                            .foregroundStyle(.secondary)
                        }
                        .padding(.horizontal, 14)
                        .padding(.vertical, 12)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)

                    if showConnectionDetails {
                        SheetRowDivider()
                        VStack(alignment: .leading, spacing: 6) {
                            Text("Auth: \(authMethodLabel)")
                            Button {
                                onAction(.copyText(text: did))
                            } label: {
                                Text("DID: \(did)")
                                    .multilineTextAlignment(.leading)
                            }
                            .buttonStyle(.plain)
                            Text("PDS: \(pdsUrl)")
                            Text("AppView: \(appviewUrl)")
                        }
                        .font(.cola(.caption))
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.horizontal, 14)
                        .padding(.vertical, 12)
                    }
                }

                SheetDestructiveRow(title: "Sign out") {
                    confirmSignOut = true
                }
                .padding(.top, 20)
            }
        }
        .alert("Sign out?", isPresented: $confirmSignOut) {
            Button("Cancel", role: .cancel) {}
            Button("Sign out", role: .destructive) {
                onAction(.signOut)
            }
        } message: {
            Text("You'll need to sign in again to access your spaces.")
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

