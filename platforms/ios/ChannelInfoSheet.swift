import AVFoundation
import PhotosUI
import SwiftUI
import UIKit
import UniformTypeIdentifiers


private enum ChannelInfoTab: String, CaseIterable, Identifiable {
    case threads
    case members
    var id: String { rawValue }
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
    @State private var confirmDeleteThread = false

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
                HStack(spacing: 8) {
                    SheetActionTile(
                        icon: "ic_phosphor_bell",
                        title: thread.following ? "Following" : "Follow",
                        isActive: thread.following
                    ) {
                        onAction(.toggleFollowThread(threadId: thread.id))
                    }
                    if thread.canClose {
                        SheetActionTile(
                            icon: thread.isClosed ? "ic_phosphor_arrows_clockwise" : "ic_phosphor_check",
                            title: thread.isClosed ? "Reopen" : "Close",
                            isActive: thread.isClosed
                        ) {
                            onAction(.setThreadClosed(threadId: thread.id, closed: !thread.isClosed))
                        }
                    }
                    if thread.canLock {
                        SheetActionTile(
                            icon: thread.isLocked ? "ic_phosphor_lock_simple_open" : "ic_phosphor_lock_simple",
                            title: thread.isLocked ? "Unlock" : "Lock",
                            isActive: thread.isLocked
                        ) {
                            onAction(.setThreadLocked(threadId: thread.id, locked: !thread.isLocked))
                        }
                    }
                }
            } else {
                HStack(spacing: 8) {
                    SheetActionTile(
                        icon: isMuted ? "ic_phosphor_bell_slash" : "ic_phosphor_bell",
                        title: isMuted ? "Muted" : "Mute",
                        isActive: isMuted
                    ) {
                        onAction(.toggleMuteChannel(channelId: channelId))
                    }
                    SheetActionTile(
                        icon: "ic_phosphor_plus",
                        title: "New thread"
                    ) {
                        newThreadName = ""
                        showNewThreadAlert = true
                    }
                }
            }

            Picker("Section", selection: $selectedTab) {
                Text("Threads (\(channelThreads.count))").tag(ChannelInfoTab.threads)
                Text("Members (\(members.count))").tag(ChannelInfoTab.members)
            }
            .pickerStyle(.segmented)

            switch selectedTab {
            case .threads:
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

            if let thread, thread.canDelete {
                SheetDestructiveRow(title: "Delete thread") {
                    confirmDeleteThread = true
                }
                .padding(.top, 4)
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
        .alert("Delete thread?", isPresented: $confirmDeleteThread) {
            Button("Cancel", role: .cancel) {}
            Button("Delete", role: .destructive) {
                if let thread {
                    onAction(.deleteThread(threadId: thread.id))
                }
            }
        } message: {
            Text("Messages in this thread will be gone.")
        }
    }
}

