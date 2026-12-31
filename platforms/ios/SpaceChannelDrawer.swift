import SwiftUI
import UIKit
import UniformTypeIdentifiers

func resolveMediaURL(localPath: String?, remoteUrl: String?) -> URL? {
    if let path = localPath, !path.isEmpty {
        return URL(fileURLWithPath: path)
    }
    if let urlStr = remoteUrl, !urlStr.isEmpty, let url = URL(string: urlStr) {
        return url
    }
    return nil
}

struct ColaAvatarView: View {
    let initials: String
    let remoteUrl: String?
    let localPath: String?
    let size: CGFloat
    let cornerRadius: CGFloat
    let background: Color

    var body: some View {
        let resolvedUrl = resolveMediaURL(localPath: localPath, remoteUrl: remoteUrl)

        Group {
            if let url = resolvedUrl {
                AsyncImage(url: url) { phase in
                    if let image = phase.image {
                        image.resizable().scaledToFill()
                    } else {
                        fallback
                    }
                }
            } else {
                fallback
            }
        }
        .frame(width: size, height: size)
        .clipShape(RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
    }

    private var fallback: some View {
        ZStack {
            background
            Text(initials.isEmpty ? "U" : initials)
                .font(.cola(size: max(11, size * 0.36), weight: .bold))
                .foregroundStyle(.white)
        }
    }
}

struct ColaEmojiImageView: View {
    let shortcode: String
    let remoteUrl: String?
    let localPath: String?
    let size: CGFloat

    var body: some View {
        let resolvedUrl = resolveMediaURL(localPath: localPath, remoteUrl: remoteUrl)

        Group {
            if let url = resolvedUrl {
                AsyncImage(url: url) { phase in
                    if let image = phase.image {
                        image.resizable().scaledToFit()
                    } else {
                        fallback
                    }
                }
            } else {
                fallback
            }
        }
        .frame(width: size, height: size)
    }

    private var fallback: some View {
        Text(shortcode.isEmpty ? ":emoji:" : shortcode)
            .font(.cola(size: 9))
            .foregroundStyle(.secondary)
            .lineLimit(1)
    }
}

private struct ChannelCategorySection: Identifiable {
    let id: String
    let name: String?
    let order: Int
    let channels: [ChannelSummaryModel]
}

struct SpaceChannelDrawer: View {
    let snapshot: ViewSnapshot
    let onSelectSpace: (String) -> Void
    var onReorderSpaces: ([String]) -> Void = { _ in }
    let onSelectChannel: (String, String) -> Void
    var onSelectThread: (String, String) -> Void = { _, _ in }

    @AppStorage("cola.compactChannels") private var compactChannels = false
    @State private var collapsedCategories: Set<String> = []
    @State private var draggingSpaceId: String? = nil

    private var sections: [ChannelCategorySection] {
        let grouped = Dictionary(grouping: snapshot.channels) { ch -> String in
            if let name = ch.categoryName, !name.trimmingCharacters(in: .whitespaces).isEmpty {
                return ch.categoryId ?? name
            }
            return "__uncategorized__"
        }
        return grouped.map { key, list in
            let sorted = list.sorted {
                if $0.position != $1.position { return $0.position < $1.position }
                return $0.name.localizedCaseInsensitiveCompare($1.name) == .orderedAscending
            }
            let first = sorted.first
            let isUncat = key == "__uncategorized__"
            return ChannelCategorySection(
                id: key,
                name: isUncat ? nil : first?.categoryName,
                order: isUncat ? -1 : (first?.categoryOrder ?? 0),
                channels: sorted
            )
        }
        .sorted {
            if $0.order != $1.order { return $0.order < $1.order }
            return ($0.name ?? "").localizedCaseInsensitiveCompare($1.name ?? "") == .orderedAscending
        }
    }

    var body: some View {
        HStack(spacing: 0) {
            ScrollView(.vertical, showsIndicators: false) {
                VStack(spacing: 10) {
                    ForEach(snapshot.spaces) { space in
                        let active = space.id == snapshot.activeSpaceId
                        Button {
                            onSelectSpace(space.id)
                        } label: {
                            HStack(spacing: 0) {
                                Capsule()
                                    .fill(active ? ColaTheme.accent : Color.clear)
                                    .frame(width: 3, height: active ? 24 : 0)
                                    .padding(.trailing, 7)
                                ColaAvatarView(
                                    initials: space.initials,
                                    remoteUrl: space.iconUrl,
                                    localPath: space.iconLocalPath,
                                    size: 46,
                                    cornerRadius: active ? 14 : 23,
                                    background: active ? ColaTheme.accent : Color.secondary.opacity(0.32)
                                )
                                Spacer(minLength: 0)
                            }
                        }
                        .buttonStyle(.plain)
                        .opacity(draggingSpaceId == space.id ? 0.45 : 1.0)
                        .onDrag {
                            draggingSpaceId = space.id
                            return NSItemProvider(object: space.id as NSString)
                        }
                        .onDrop(
                            of: [.plainText],
                            delegate: SpaceDropDelegate(
                                targetId: space.id,
                                spaces: snapshot.spaces,
                                draggingId: $draggingSpaceId,
                                onReorder: onReorderSpaces
                            )
                        )
                    }
                }
                .padding(.top, 16)
                .padding(.bottom, 88)
            }
            .frame(width: 68)
            .background(ColaTheme.rail(isDark: snapshot.isDark).ignoresSafeArea())

            VStack(alignment: .leading, spacing: 6) {
                let activeSpace = snapshot.spaces.first(where: { $0.id == snapshot.activeSpaceId })
                spaceHeader(activeSpace: activeSpace)

                ScrollView(.vertical, showsIndicators: false) {
                    LazyVStack(alignment: .leading, spacing: 2) {
                        ForEach(sections) { section in
                            if let categoryName = section.name {
                                let isCollapsed = collapsedCategories.contains(section.id)
                                Button {
                                    if isCollapsed {
                                        collapsedCategories.remove(section.id)
                                    } else {
                                        collapsedCategories.insert(section.id)
                                    }
                                } label: {
                                    HStack(spacing: 5) {
                                        PhosphorIcon(
                                            name: isCollapsed ? "ic_phosphor_caret_right" : "ic_phosphor_caret_down",
                                            size: 11
                                        )
                                        .foregroundStyle(.secondary)
                                        Text(categoryName)
                                            .font(.cola(size: 11, weight: .bold))
                                            .foregroundStyle(.secondary)
                                        Spacer()
                                    }
                                    .padding(.horizontal, 12)
                                    .padding(.top, 12)
                                    .padding(.bottom, 4)
                                }
                                .buttonStyle(.plain)
                            }

                            let isCollapsed = section.name != nil && collapsedCategories.contains(section.id)
                            ForEach(section.channels) { ch in
                                let selected = ch.id == snapshot.activeChannelId
                                let channelThreads = snapshot.threads.filter { $0.channelId == ch.id }
                                let hasSelectedThread = channelThreads.contains { $0.id == snapshot.activeChannelId }
                                if !isCollapsed || selected || hasSelectedThread {
                                    Button {
                                        onSelectChannel(ch.spaceId, ch.id)
                                    } label: {
                                        HStack(spacing: 8) {
                                            PhosphorIcon(
                                                name: ch.kind == .voice ? "ic_phosphor_speaker_high" : "ic_phosphor_hash",
                                                size: compactChannels ? 14 : 16
                                            )
                                            .foregroundStyle(selected ? ColaTheme.accent : .secondary)
                                            Text(ch.name)
                                                .font(.cola(compactChannels ? .subheadline : .body, weight: selected ? .semibold : .regular))
                                                .foregroundStyle(selected ? .primary : .secondary)
                                                .lineLimit(1)
                                            Spacer()
                                        }
                                        .padding(.horizontal, 10)
                                        .frame(height: compactChannels ? 30 : 38)
                                        
                                        .background(
                                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                                .fill(selected ? ColaTheme.accent.opacity(0.14) : Color.clear)
                                        )
                                        .padding(.horizontal, 8)
                                    }
                                    .buttonStyle(.plain)

                                    ForEach(channelThreads) { thread in
                                        let threadSelected = thread.id == snapshot.activeChannelId
                                        if !isCollapsed || threadSelected {
                                            Button {
                                                onSelectThread(thread.spaceId, thread.id)
                                            } label: {
                                                HStack(spacing: 8) {
                                                    RoundedRectangle(cornerRadius: 1, style: .continuous)
                                                        .fill(threadSelected ? ColaTheme.accent : Color.secondary.opacity(0.35))
                                                        .frame(width: 2, height: 14)
                                                    Text(thread.name)
                                                        .font(.cola(compactChannels ? .caption : .subheadline, weight: threadSelected ? .semibold : .regular))
                                                        .foregroundStyle(threadSelected ? .primary : .secondary)
                                                        .lineLimit(1)
                                                    Spacer()
                                                    if thread.messageCount > 0 {
                                                        Text("\(thread.messageCount)")
                                                            .font(.cola(.caption2))
                                                            .foregroundStyle(.secondary)
                                                    }
                                                }
                                                .padding(.leading, 22)
                                                .padding(.trailing, 10)
                                                .frame(height: compactChannels ? 26 : 32)
                                                .background(
                                                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                                                        .fill(threadSelected ? ColaTheme.accent.opacity(0.14) : Color.clear)
                                                )
                                                .padding(.horizontal, 8)
                                            }
                                            .buttonStyle(.plain)
                                        }
                                    }
                                }
                            }
                        }
                    }
                    .padding(.bottom, 88)
                }
            }
            .background(ColaTheme.surface(isDark: snapshot.isDark).ignoresSafeArea())
        }
    }

    @ViewBuilder
    private func spaceHeader(activeSpace: SpaceSummaryModel?) -> some View {
        let bannerUrl = resolveMediaURL(
            localPath: activeSpace?.bannerLocalPath,
            remoteUrl: activeSpace?.bannerUrl
        )
        let descriptionText = (activeSpace?.description ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let memberCount = activeSpace?.memberCount ?? 0

        if let bannerUrl {
            ZStack(alignment: .bottomLeading) {
                AsyncImage(url: bannerUrl) { phase in
                    if let image = phase.image {
                        image
                            .resizable()
                            .scaledToFill()
                    } else {
                        ColaTheme.rail(isDark: snapshot.isDark)
                    }
                }
                .frame(maxWidth: .infinity)
                .frame(height: 118)
                .clipped()

                LinearGradient(
                    colors: [.clear, Color.black.opacity(0.75)],
                    startPoint: .top,
                    endPoint: .bottom
                )

                VStack(alignment: .leading, spacing: 2) {
                    Text(snapshot.spaceName)
                        .font(.cola(.headline, weight: .bold))
                        .foregroundStyle(.white)
                        .lineLimit(1)
                    if !descriptionText.isEmpty {
                        Text(descriptionText)
                            .font(.cola(.caption))
                            .foregroundStyle(.white.opacity(0.8))
                            .lineLimit(1)
                    }
                    if memberCount > 0 {
                        Text("\(memberCount) members")
                            .font(.cola(.caption2))
                            .foregroundStyle(.white.opacity(0.72))
                    }
                }
                .padding(.horizontal, 14)
                .padding(.bottom, 10)
            }
            .frame(maxWidth: .infinity)
            .frame(height: 118)
            .clipped()
        } else {
            VStack(alignment: .leading, spacing: 2) {
                Text(snapshot.spaceName)
                    .font(.cola(.headline, weight: .bold))
                    .lineLimit(1)
                if !descriptionText.isEmpty {
                    Text(descriptionText)
                        .font(.cola(.caption))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                }
                if memberCount > 0 {
                    Text("\(memberCount) members")
                        .font(.cola(.caption2))
                        .foregroundStyle(.secondary)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 14)
            .padding(.top, 14)
            .padding(.bottom, 8)
            .overlay(alignment: .bottom) {
                Rectangle()
                    .fill(ColaTheme.hairline(isDark: snapshot.isDark))
                    .frame(height: 1)
            }
        }
    }
}

private struct SpaceDropDelegate: DropDelegate {
    let targetId: String
    let spaces: [SpaceSummaryModel]
    @Binding var draggingId: String?
    let onReorder: ([String]) -> Void

    func dropEntered(info: DropInfo) {
        guard let sourceId = draggingId,
              sourceId != targetId,
              let fromIndex = spaces.firstIndex(where: { $0.id == sourceId }),
              let toIndex = spaces.firstIndex(where: { $0.id == targetId }) else {
            return
        }
        var updated = spaces.map(\.id)
        let moved = updated.remove(at: fromIndex)
        updated.insert(moved, at: toIndex)
        UISelectionFeedbackGenerator().selectionChanged()
        withAnimation(.spring(response: 0.28, dampingFraction: 0.85)) {
            onReorder(updated)
        }
    }

    func dropUpdated(info: DropInfo) -> DropProposal? {
        DropProposal(operation: .move)
    }

    func performDrop(info: DropInfo) -> Bool {
        draggingId = nil
        return true
    }
}

#if DEBUG
#Preview("Drawer — Dark") {
    SpaceChannelDrawer(
        snapshot: ColaPreviewData.snapshot(isDark: true),
        onSelectSpace: { _ in },
        onSelectChannel: { _, _ in }
    )
    .frame(width: 330)
    .preferredColorScheme(.dark)
}

#Preview("Drawer — Light") {
    SpaceChannelDrawer(
        snapshot: ColaPreviewData.snapshot(isDark: false),
        onSelectSpace: { _ in },
        onSelectChannel: { _, _ in }
    )
    .frame(width: 330)
    .preferredColorScheme(.light)
}
#endif
