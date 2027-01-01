import AVFoundation
import PhotosUI
import SwiftUI
import UIKit
import UniformTypeIdentifiers


struct NotificationsTabView: View {
    let notifications: [NotificationItemModel]
    let unreadCount: Int
    let hasMore: Bool
    let isLoading: Bool
    let isDark: Bool
    let onOpenNotification: (String) -> Void
    let onEvent: (HostEvent) -> Void

    var body: some View {
        NavigationStack {
            Group {
                if notifications.isEmpty && !isLoading {
                    ContentUnavailableView(
                        "No Notifications",
                        systemImage: "bell.slash",
                        description: Text("Mentions and replies will show up here.")
                    )
                } else {
                    List {
                        ForEach(Array(notifications.enumerated()), id: \.element.id) { idx, item in
                            Button {
                                onOpenNotification(item.id)
                            } label: {
                                notificationRow(item)
                                    .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                            .listRowBackground(
                                item.isUnread
                                    ? ColaTheme.accent.opacity(isDark ? 0.10 : 0.08)
                                    : Color.clear
                            )
                            .onAppear {
                                if idx == notifications.count - 1 && hasMore && !isLoading {
                                    onEvent(.loadMoreNotifications)
                                }
                            }
                        }
                        if isLoading {
                            HStack {
                                Spacer()
                                ProgressView()
                                Spacer()
                            }
                            .listRowBackground(Color.clear)
                        }
                    }
                    .listStyle(.plain)
                    .refreshable {
                        onEvent(.refreshNotifications)
                    }
                }
            }
            .background(ColaTheme.surface(isDark: isDark))
            .navigationTitle("Notifications")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItemGroup(placement: .topBarTrailing) {
                    Button {
                        onEvent(.markNotificationsSeen)
                    } label: {
                        Image(systemName: "checkmark.circle")
                    }
                    .disabled(unreadCount == 0 && notifications.allSatisfy { !$0.isUnread })
                    .accessibilityLabel("Mark all read")

                    Button(role: .destructive) {
                        onEvent(.clearNotifications)
                    } label: {
                        Image(systemName: "trash")
                    }
                    .disabled(notifications.isEmpty)
                    .accessibilityLabel("Clear notifications")
                }
            }
            .safeAreaInset(edge: .bottom) {
                Color.clear.frame(height: 84)
            }
        }
    }

    @ViewBuilder
    private func notificationRow(_ item: NotificationItemModel) -> some View {
        let actionLabel: String = {
            switch item.kind.lowercased() {
            case "reply":
                return "replied"
            case "mention":
                if let role = item.mentionRole, !role.isEmpty {
                    return "mentioned @\(role)"
                }
                return "mentioned you"
            default:
                return "posted"
            }
        }()
        let contextLabel: String = {
            if let t = item.threadName, !t.isEmpty {
                return "\(t) · \(item.spaceName)"
            }
            return "#\(item.channelName) · \(item.spaceName)"
        }()

        HStack(alignment: .top, spacing: 10) {
            ColaAvatarView(
                initials: String(item.authorName.prefix(2)).uppercased(),
                remoteUrl: item.authorAvatarUrl,
                localPath: item.authorAvatarLocalPath,
                size: 38,
                cornerRadius: 19,
                background: ColaTheme.accent
            )

            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 4) {
                    Text(item.authorName)
                        .font(.cola(.subheadline, weight: .semibold))
                        .lineLimit(1)
                    Text(actionLabel)
                        .font(.cola(.caption))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                    Spacer()
                    Text(item.timestamp)
                        .font(.cola(.caption2))
                        .foregroundStyle(.secondary)
                    if item.isUnread {
                        Circle()
                            .fill(ColaTheme.accent)
                            .frame(width: 8, height: 8)
                    }
                }
                Text(contextLabel)
                    .font(.cola(.caption2, weight: .medium))
                    .foregroundStyle(ColaTheme.accent)
                    .lineLimit(1)
                if !item.preview.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    ColaRichTextPreview(
                        text: item.preview,
                        spans: item.richSpans,
                        isDark: isDark,
                        lineLimit: 2
                    )
                }
            }
        }
        .padding(.vertical, 4)
    }
}

