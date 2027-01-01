import AVFoundation
import PhotosUI
import SwiftUI
import UIKit
import UniformTypeIdentifiers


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
    var spaceId: String? = nil
    var canKick: Bool = false
    var canBan: Bool = false
    var canManageRoles: Bool = false
    var memberRoles: [String] = []
    var spaceRoles: [SpaceRoleModel] = []
    let onAction: (SheetAction) -> Void
    var onEvent: ((HostEvent) -> Void)? = nil

    @Environment(\.colorScheme) private var colorScheme
    @State private var selectedRoles: Set<String> = []
    @State private var showKickAlert = false
    @State private var kickReason = ""
    @State private var showBanSheet = false
    @State private var banReason = ""
    @State private var banHideMessages = ""

    private var surface: Color { ColaTheme.surface(isDark: colorScheme == .dark) }
    private var rolesDirty: Bool { selectedRoles != Set(memberRoles) }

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
                        .overlay(Circle().stroke(surface, lineWidth: 3))
                        Circle()
                            .fill(memberPresenceColor(onlineState))
                            .frame(width: 16, height: 16)
                            .overlay(Circle().stroke(surface, lineWidth: 2.5))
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
                        SheetActionTile(icon: "ic_phosphor_at", title: "Copy handle") {
                            onAction(.copyText(text: "@\(handle)"))
                        }
                        SheetActionTile(icon: "ic_phosphor_copy", title: "Copy DID") {
                            onAction(.copyText(text: did))
                        }
                    }
                    .padding(.top, 10)

                    if let spaceId, (canManageRoles || canKick || canBan), let onEvent {
                        let editableRoles = spaceRoles.filter { !$0.protected && !$0.isDefault }
                        if canManageRoles && !editableRoles.isEmpty {
                            SheetSectionHeader(title: "Roles")
                            SheetGroup {
                                ForEach(Array(editableRoles.enumerated()), id: \.element.id) { idx, role in
                                    let isOn = selectedRoles.contains(role.rkey)
                                    SheetItemRow(
                                        title: role.name,
                                        action: {
                                            if isOn {
                                                selectedRoles.remove(role.rkey)
                                            } else {
                                                selectedRoles.insert(role.rkey)
                                            }
                                        },
                                        leading: {
                                            Circle()
                                                .fill(colorFromHex(role.color) ?? ColaTheme.accent)
                                                .frame(width: 10, height: 10)
                                        },
                                        trailing: {
                                            if isOn {
                                                PhosphorIcon(name: "ic_phosphor_check", size: 16)
                                                    .foregroundStyle(ColaTheme.accent)
                                            }
                                        }
                                    )
                                    if idx < editableRoles.count - 1 {
                                        SheetRowDivider()
                                    }
                                }
                            }
                            if rolesDirty {
                                Button {
                                    let defaultKeys = spaceRoles.filter { $0.isDefault }.map(\.rkey)
                                    let combined = Array(selectedRoles.union(defaultKeys))
                                    onEvent(.setMemberRoles(spaceId: spaceId, did: did, roles: combined))
                                } label: {
                                    Text("Save roles")
                                        .font(.cola(.subheadline, weight: .semibold))
                                        .foregroundStyle(.white)
                                        .frame(maxWidth: .infinity)
                                        .padding(.vertical, 10)
                                        .background(Capsule().fill(ColaTheme.accent))
                                }
                                .buttonStyle(.plain)
                                .padding(.top, 4)
                            }
                        }

                        if canKick || canBan {
                            VStack(spacing: 0) {
                                if canKick {
                                    SheetDestructiveRow(title: "Kick member") {
                                        kickReason = ""
                                        showKickAlert = true
                                    }
                                }
                                if canBan {
                                    SheetDestructiveRow(title: "Ban member") {
                                        banReason = ""
                                        banHideMessages = ""
                                        showBanSheet = true
                                    }
                                }
                            }
                            .padding(.top, 14)
                        }
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .onAppear { selectedRoles = Set(memberRoles) }
        .onChange(of: memberRoles) { _, next in selectedRoles = Set(next) }
        .alert("Kick \(displayName)?", isPresented: $showKickAlert) {
            TextField("Reason (optional)", text: $kickReason)
            Button("Cancel", role: .cancel) {}
            Button("Kick", role: .destructive) {
                if let spaceId {
                    onEvent?(.kickMember(
                        spaceId: spaceId,
                        did: did,
                        reason: kickReason.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? nil : kickReason.trimmingCharacters(in: .whitespacesAndNewlines)
                    ))
                }
            }
        }
        .sheet(isPresented: $showBanSheet) {
            NavigationStack {
                Form {
                    Section("Ban \(displayName)") {
                        TextField("Reason (optional)", text: $banReason)
                        Picker("Hide recent messages", selection: $banHideMessages) {
                            Text("Don't hide").tag("")
                            Text("Last hour").tag("lastHour")
                            Text("Last day").tag("lastDay")
                            Text("Last week").tag("lastWeek")
                            Text("All").tag("all")
                        }
                    }
                }
                .navigationTitle("Ban Member")
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) {
                        Button("Cancel") { showBanSheet = false }
                    }
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Ban", role: .destructive) {
                            if let spaceId {
                                let cleanReason = banReason.trimmingCharacters(in: .whitespacesAndNewlines)
                                onEvent?(.banMember(
                                    spaceId: spaceId,
                                    did: did,
                                    reason: cleanReason.isEmpty ? nil : cleanReason,
                                    hideMessages: banHideMessages.isEmpty ? nil : banHideMessages
                                ))
                            }
                            showBanSheet = false
                        }
                    }
                }
            }
            .presentationDetents([.medium])
        }
    }
}

