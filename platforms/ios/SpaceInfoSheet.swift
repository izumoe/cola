import AVFoundation
import PhotosUI
import SwiftUI
import UIKit
import UniformTypeIdentifiers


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
    var canManageSpace: Bool = false
    let onAction: (SheetAction) -> Void
    var onEvent: ((HostEvent) -> Void)? = nil

    @Environment(\.colorScheme) private var colorScheme
    @State private var confirmLeave = false

    private var initials: String {
        let parts = name.split(separator: " ").prefix(2)
        let letters = parts.compactMap { $0.first }.map(String.init).joined()
        return letters.isEmpty ? "S" : letters.uppercased()
    }

    private var bannerFallbackGradient: LinearGradient {
        LinearGradient(
            colors: [
                ColaTheme.accent,
                Color(red: 0x7A / 255.0, green: 0x3A / 255.0, blue: 0x12 / 255.0),
            ],
            startPoint: .topLeading,
            endPoint: .bottomTrailing
        )
    }

    var body: some View {
        let hasInvite = !(inviteUrl?.isEmpty ?? true)
        let subtitleParts: [String] = {
            var list: [String] = []
            if !handle.isEmpty { list.append("@\(handle)") }
            if memberCount > 0 { list.append("\(memberCount) members") }
            return list
        }()

        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                ZStack {
                    if let url = resolveMediaURL(localPath: bannerLocalPath, remoteUrl: bannerUrl) {
                        AsyncImage(url: url) { phase in
                            if let image = phase.image {
                                image
                                    .resizable()
                                    .scaledToFill()
                            } else {
                                bannerFallbackGradient
                            }
                        }
                    } else {
                        bannerFallbackGradient
                    }
                }
                .frame(maxWidth: .infinity)
                .frame(height: 104)
                .clipped()

                VStack(alignment: .leading, spacing: 0) {
                    ColaAvatarView(
                        initials: initials,
                        remoteUrl: iconUrl,
                        localPath: iconLocalPath,
                        size: 64,
                        cornerRadius: 18,
                        background: ColaTheme.accent
                    )
                    .padding(4)
                    .background(
                        RoundedRectangle(cornerRadius: 22, style: .continuous)
                            .fill(ColaTheme.surface(isDark: colorScheme == .dark))
                    )
                    .padding(.top, -36)

                    Text(name)
                        .font(.cola(.title2, weight: .bold))
                        .lineLimit(1)
                        .padding(.top, 8)

                    if !subtitleParts.isEmpty {
                        Text(subtitleParts.joined(separator: " · "))
                            .font(.cola(.caption))
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                            .padding(.top, 2)
                    }

                    if !descriptionText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                        Text(descriptionText)
                            .font(.cola(.subheadline))
                            .foregroundStyle(.secondary)
                            .padding(.top, 8)
                    }

                    HStack(spacing: 8) {
                        SheetActionTile(
                            icon: hasInvite ? "ic_phosphor_check" : "ic_phosphor_plus",
                            title: hasInvite ? "Copied" : "Invite",
                            isActive: hasInvite,
                            isLoading: isCreatingInvite,
                            isEnabled: !isLeaving && !isCreatingInvite
                        ) {
                            if let inviteUrl, !inviteUrl.isEmpty {
                                onAction(.copyText(text: inviteUrl))
                            } else {
                                onAction(.createSpaceInvite(spaceId: spaceId))
                            }
                        }

                        SheetActionTile(
                            icon: isMuted ? "ic_phosphor_bell_slash" : "ic_phosphor_bell",
                            title: isMuted ? "Muted" : "Mute",
                            isActive: isMuted,
                            isEnabled: !isLeaving && !isCreatingInvite
                        ) {
                            onAction(.toggleMuteSpace(spaceId: spaceId))
                        }

                        if canManageSpace, let onEvent {
                            SheetActionTile(
                                icon: "ic_phosphor_gear_six",
                                title: "Manage",
                                isEnabled: !isLeaving && !isCreatingInvite
                            ) {
                                onEvent(.openSpaceAdminSheet(spaceId: spaceId))
                            }
                        }
                    }
                    .padding(.top, 18)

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
                            .buttonStyle(.plain)
                            .font(.cola(.caption, weight: .semibold))
                            .foregroundStyle(ColaTheme.accent)
                        }
                        .padding(.horizontal, 12)
                        .padding(.vertical, 10)
                        .background(
                            RoundedRectangle(cornerRadius: 14, style: .continuous)
                                .fill(Color.primary.opacity(0.06))
                        )
                        .padding(.top, 8)
                        .transition(.opacity.combined(with: .move(edge: .top)))
                    }

                    if let error, !error.isEmpty {
                        Text(error)
                            .font(.cola(.caption))
                            .foregroundStyle(.red)
                            .padding(.top, 8)
                    }

                    if canLeave {
                        SheetDestructiveRow(
                            title: isLeaving ? "Leaving…" : "Leave space",
                            isLoading: isLeaving,
                            isEnabled: !isLeaving && !isCreatingInvite
                        ) {
                            confirmLeave = true
                        }
                        .padding(.top, 20)
                    }
                }
                .padding(.horizontal, 20)
                .padding(.bottom, 20)
                .animation(.easeOut(duration: 0.2), value: inviteUrl)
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
