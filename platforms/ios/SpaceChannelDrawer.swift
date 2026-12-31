import ImageIO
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

private let colaAnimatedImageCache: NSCache<NSString, UIImage> = {
    let cache = NSCache<NSString, UIImage>()
    cache.countLimit = 192
    return cache
}()

private func decodeColaImage(data: Data) -> UIImage? {
    guard let source = CGImageSourceCreateWithData(data as CFData, nil) else {
        return UIImage(data: data)
    }
    let count = CGImageSourceGetCount(source)
    guard count > 1 else {
        return UIImage(data: data)
    }
    let maxFrames = min(count, 180)
    var frames: [UIImage] = []
    frames.reserveCapacity(maxFrames)
    var totalDuration: TimeInterval = 0

    for i in 0..<maxFrames {
        guard let cgImage = CGImageSourceCreateImageAtIndex(source, i, nil) else {
            continue
        }
        let props = CGImageSourceCopyPropertiesAtIndex(source, i, nil) as? [CFString: Any]
        var frameDelay: TimeInterval = 0.1
        if let gif = props?[kCGImagePropertyGIFDictionary] as? [CFString: Any] {
            frameDelay = (gif[kCGImagePropertyGIFUnclampedDelayTime] as? Double)
                ?? (gif[kCGImagePropertyGIFDelayTime] as? Double)
                ?? frameDelay
        } else if let png = props?[kCGImagePropertyPNGDictionary] as? [CFString: Any] {
            frameDelay = (png[kCGImagePropertyAPNGUnclampedDelayTime] as? Double)
                ?? (png[kCGImagePropertyAPNGDelayTime] as? Double)
                ?? frameDelay
        } else if let webp = props?[kCGImagePropertyWebPDictionary] as? [CFString: Any] {
            frameDelay = (webp[kCGImagePropertyWebPUnclampedDelayTime] as? Double)
                ?? (webp[kCGImagePropertyWebPDelayTime] as? Double)
                ?? frameDelay
        }
        if frameDelay < 0.02 {
            frameDelay = 0.02
        }
        frames.append(UIImage(cgImage: cgImage))
        totalDuration += frameDelay
    }

    guard frames.count > 1, totalDuration > 0 else {
        return frames.first ?? UIImage(data: data)
    }
    return UIImage.animatedImage(with: frames, duration: totalDuration)
}

private struct ColaUIImageView: UIViewRepresentable {
    let image: UIImage
    let animate: Bool

    func makeUIView(context: Context) -> UIImageView {
        let iv = UIImageView()
        iv.contentMode = .scaleAspectFit
        iv.clipsToBounds = true
        iv.setContentHuggingPriority(.defaultLow, for: .horizontal)
        iv.setContentHuggingPriority(.defaultLow, for: .vertical)
        iv.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        iv.setContentCompressionResistancePriority(.defaultLow, for: .vertical)
        iv.image = animate ? image : (image.images?.first ?? image)
        return iv
    }

    func updateUIView(_ uiView: UIImageView, context: Context) {
        let desired = animate ? image : (image.images?.first ?? image)
        if uiView.image !== desired {
            uiView.image = desired
        }
    }
}

struct ColaEmojiImageView: View {
    let shortcode: String
    let remoteUrl: String?
    let localPath: String?
    let size: CGFloat

    @AppStorage("cola.animateGifs") private var animateGifs = true
    @State private var loadedImage: UIImage? = nil

    var body: some View {
        let resolvedUrl = resolveMediaURL(localPath: localPath, remoteUrl: remoteUrl)

        Group {
            if let img = loadedImage ?? resolvedUrl.flatMap({ colaAnimatedImageCache.object(forKey: $0.absoluteString as NSString) }) {
                ColaUIImageView(image: img, animate: animateGifs)
            } else {
                fallback
            }
        }
        .frame(width: size, height: size)
        .task(id: resolvedUrl?.absoluteString) {
            guard let url = resolvedUrl else {
                loadedImage = nil
                return
            }
            let key = url.absoluteString as NSString
            if let cached = colaAnimatedImageCache.object(forKey: key) {
                loadedImage = cached
                return
            }
            let decoded: UIImage? = await Task.detached(priority: .userInitiated) {
                let data: Data?
                if url.isFileURL {
                    data = try? Data(contentsOf: url)
                } else {
                    data = try? await URLSession.shared.data(from: url).0
                }
                guard let data, data.count <= 4 * 1024 * 1024 else { return nil }
                return decodeColaImage(data: data)
            }.value
            if let decoded {
                colaAnimatedImageCache.setObject(decoded, forKey: key)
                loadedImage = decoded
            }
        }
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
    var onOpenSpaceInfo: (String) -> Void = { _ in }
    var onJoinSpaceByInvite: (String) -> Void = { _ in }

    @AppStorage("cola.compactChannels") private var compactChannels = false
    @State private var collapsedCategories: Set<String> = []
    @State private var draggingSpaceId: String? = nil
    @State private var showJoinSpaceAlert = false
    @State private var inviteInput = ""
    @State private var showQuickSwitcher = false
    @State private var switcherQuery = ""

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
                                    .fill(active ? ColaTheme.accent : (space.hasUnread ? Color.primary.opacity(0.85) : Color.clear))
                                    .frame(width: 3, height: active ? 24 : (space.hasUnread ? 8 : 0))
                                    .padding(.trailing, 7)
                                ColaAvatarView(
                                    initials: space.initials,
                                    remoteUrl: space.iconUrl,
                                    localPath: space.iconLocalPath,
                                    size: 46,
                                    cornerRadius: active ? 14 : 23,
                                    background: active ? ColaTheme.accent : Color.secondary.opacity(0.32)
                                )
                                .overlay(alignment: .bottomTrailing) {
                                    if space.unreadMentions > 0 {
                                        Text(space.unreadMentions > 99 ? "99+" : "\(space.unreadMentions)")
                                            .font(.cola(size: 9, weight: .bold))
                                            .foregroundStyle(.white)
                                            .padding(.horizontal, 4.5)
                                            .padding(.vertical, 1.5)
                                            .background(Capsule().fill(Color.red))
                                            .overlay(Capsule().stroke(ColaTheme.rail(isDark: snapshot.isDark), lineWidth: 1.5))
                                            .offset(x: 2, y: 2)
                                    }
                                }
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

                    Button {
                        inviteInput = ""
                        showJoinSpaceAlert = true
                    } label: {
                        HStack(spacing: 0) {
                            Spacer().frame(width: 10)
                            Circle()
                                .fill(Color.secondary.opacity(0.22))
                                .frame(width: 46, height: 46)
                                .overlay {
                                    PhosphorIcon(name: "ic_phosphor_plus", size: 18)
                                        .foregroundStyle(.primary)
                                }
                            Spacer(minLength: 0)
                        }
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Join Space")
                }
                .padding(.top, 16)
                .padding(.bottom, 88)
            }
            .frame(width: 68)
            .background(ColaTheme.rail(isDark: snapshot.isDark).ignoresSafeArea())

            VStack(alignment: .leading, spacing: 6) {
                let activeSpace = snapshot.spaces.first(where: { $0.id == snapshot.activeSpaceId })
                Button {
                    if !snapshot.activeSpaceId.isEmpty {
                        onOpenSpaceInfo(snapshot.activeSpaceId)
                    }
                } label: {
                    spaceHeader(activeSpace: activeSpace)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)

                Button {
                    switcherQuery = ""
                    showQuickSwitcher = true
                } label: {
                    HStack(spacing: 8) {
                        Image(systemName: "magnifyingglass")
                            .font(.system(size: 13, weight: .medium))
                            .foregroundStyle(.secondary)
                        Text("Jump to...")
                            .font(.cola(.subheadline))
                            .foregroundStyle(.secondary)
                        Spacer()
                    }
                    .padding(.horizontal, 10)
                    .frame(height: 34)
                    .background(
                        RoundedRectangle(cornerRadius: 9, style: .continuous)
                            .fill(Color.secondary.opacity(0.14))
                    )
                    .contentShape(RoundedRectangle(cornerRadius: 9, style: .continuous))
                    .padding(.horizontal, 10)
                    .padding(.top, 2)
                }
                .buttonStyle(.plain)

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
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                    .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                            }

                            let isCollapsed = section.name != nil && collapsedCategories.contains(section.id)
                            ForEach(section.channels) { ch in
                                let selected = ch.id == snapshot.activeChannelId
                                let channelThreads = snapshot.threads.filter { $0.channelId == ch.id && $0.following }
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
                                            .foregroundStyle(selected ? ColaTheme.accent : ((ch.hasUnread && !ch.isMuted) ? .primary : .secondary))
                                            Text(ch.name)
                                                .font(.cola(compactChannels ? .subheadline : .body, weight: (selected || (ch.hasUnread && !ch.isMuted)) ? .semibold : .regular))
                                                .foregroundStyle((selected || (ch.hasUnread && !ch.isMuted)) ? .primary : .secondary)
                                                .lineLimit(1)
                                            Spacer()
                                            if !selected && ch.unreadMentions > 0 {
                                                Text(ch.unreadMentions > 99 ? "99+" : "\(ch.unreadMentions)")
                                                    .font(.cola(size: 10, weight: .bold))
                                                    .foregroundStyle(.white)
                                                    .padding(.horizontal, 5.5)
                                                    .padding(.vertical, 1.5)
                                                    .background(Capsule().fill(Color.red))
                                            } else if !selected && ch.hasUnread && !ch.isMuted {
                                                Circle()
                                                    .fill(ColaTheme.accent)
                                                    .frame(width: 7, height: 7)
                                            }
                                        }
                                        .padding(.horizontal, 10)
                                        .frame(maxWidth: .infinity, minHeight: compactChannels ? 30 : 38, maxHeight: compactChannels ? 30 : 38, alignment: .leading)
                                        .opacity((ch.isMuted && !selected) ? 0.52 : 1.0)
                                        .background(
                                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                                .fill(selected ? ColaTheme.accent.opacity(0.14) : Color.clear)
                                        )
                                        .contentShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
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
                                                .frame(maxWidth: .infinity, minHeight: compactChannels ? 26 : 32, maxHeight: compactChannels ? 26 : 32, alignment: .leading)
                                                .background(
                                                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                                                        .fill(threadSelected ? ColaTheme.accent.opacity(0.14) : Color.clear)
                                                )
                                                .contentShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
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
        .alert("Join Space", isPresented: $showJoinSpaceAlert) {
            TextField("Invite code or link", text: $inviteInput)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
            Button("Cancel", role: .cancel) {}
            Button("Join") {
                let trimmed = inviteInput.trimmingCharacters(in: .whitespacesAndNewlines)
                if !trimmed.isEmpty {
                    onJoinSpaceByInvite(trimmed)
                }
            }
        } message: {
            Text("Enter a Colibri invite code or colibri.social invite link.")
        }
        .sheet(isPresented: $showQuickSwitcher) {
            QuickSwitcherSheetView(
                snapshot: snapshot,
                query: $switcherQuery,
                onSelectSpace: { id in
                    showQuickSwitcher = false
                    onSelectSpace(id)
                },
                onSelectChannel: { sid, cid in
                    showQuickSwitcher = false
                    onSelectChannel(sid, cid)
                },
                onSelectThread: { sid, tid in
                    showQuickSwitcher = false
                    onSelectThread(sid, tid)
                }
            )
            .presentationDetents([.medium, .large])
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

private struct QuickSwitcherSheetView: View {
    let snapshot: ViewSnapshot
    @Binding var query: String
    let onSelectSpace: (String) -> Void
    let onSelectChannel: (String, String) -> Void
    let onSelectThread: (String, String) -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let matchingChannels = snapshot.channels.filter { q.isEmpty || $0.name.lowercased().contains(q) }
        let matchingThreads = snapshot.threads.filter { q.isEmpty || $0.name.lowercased().contains(q) }
        let matchingSpaces = snapshot.spaces.filter { q.isEmpty || $0.name.lowercased().contains(q) }

        NavigationStack {
            List {
                if !matchingChannels.isEmpty {
                    Section("Channels") {
                        ForEach(matchingChannels) { ch in
                            Button {
                                onSelectChannel(ch.spaceId, ch.id)
                            } label: {
                                HStack(spacing: 8) {
                                    PhosphorIcon(
                                        name: ch.kind == .voice ? "ic_phosphor_speaker_high" : "ic_phosphor_hash",
                                        size: 15
                                    )
                                    .foregroundStyle(.secondary)
                                    Text(ch.name)
                                        .foregroundStyle(.primary)
                                        .lineLimit(1)
                                }
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .contentShape(Rectangle())
                            }
                        }
                    }
                }
                if !matchingThreads.isEmpty {
                    Section("Threads") {
                        ForEach(matchingThreads) { th in
                            Button {
                                onSelectThread(th.spaceId, th.id)
                            } label: {
                                Text(th.name)
                                    .foregroundStyle(.primary)
                                    .lineLimit(1)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                    .contentShape(Rectangle())
                            }
                        }
                    }
                }
                if !matchingSpaces.isEmpty {
                    Section("Spaces") {
                        ForEach(matchingSpaces) { sp in
                            Button {
                                onSelectSpace(sp.id)
                            } label: {
                                Text(sp.name)
                                    .foregroundStyle(.primary)
                                    .lineLimit(1)
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                    .contentShape(Rectangle())
                            }
                        }
                    }
                }
            }
            .navigationTitle("Jump to...")
            .navigationBarTitleDisplayMode(.inline)
            .searchable(text: $query, prompt: "Spaces, channels, threads")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close") { dismiss() }
                }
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
