import AVFoundation
import PhotosUI
import SwiftUI
import UIKit
import UniformTypeIdentifiers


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

