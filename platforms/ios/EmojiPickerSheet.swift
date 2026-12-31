import SwiftUI

private struct IosUnicodeEmojiEntry: Identifiable {
    let glyph: String
    let keywords: String
    var id: String { glyph }
}

private struct IosUnicodeEmojiCategory: Identifiable {
    let id: String
    let title: String
    let iconGlyph: String
    let emojis: [IosUnicodeEmojiEntry]
}

private let iosUnicodeCategories: [IosUnicodeEmojiCategory] = [
    IosUnicodeEmojiCategory(
        id: "unicode:recent",
        title: "Frequently Used",
        iconGlyph: "🔥",
        emojis: [
            .init(glyph: "🔥", keywords: "fire flame hot lit"),
            .init(glyph: "❤️", keywords: "heart love red"),
            .init(glyph: "👍", keywords: "thumbs up yes ok like"),
            .init(glyph: "😂", keywords: "laugh joy tears funny lol"),
            .init(glyph: "🎉", keywords: "party tada celebrate confetti"),
            .init(glyph: "👀", keywords: "eyes look watch"),
            .init(glyph: "🚀", keywords: "rocket launch ship fast"),
            .init(glyph: "⚡", keywords: "zap lightning bolt energy"),
            .init(glyph: "✨", keywords: "sparkles magic shine stars"),
            .init(glyph: "🙏", keywords: "pray thanks please"),
            .init(glyph: "💯", keywords: "100 hundred perfect"),
            .init(glyph: "🥹", keywords: "holding back tears cute"),
            .init(glyph: "😭", keywords: "cry sob sad"),
            .init(glyph: "🫡", keywords: "salute respect"),
        ]
    ),
    IosUnicodeEmojiCategory(
        id: "unicode:smileys",
        title: "Smileys & Emotion",
        iconGlyph: "😀",
        emojis: [
            .init(glyph: "😀", keywords: "grin smile happy"),
            .init(glyph: "😃", keywords: "smile happy big"),
            .init(glyph: "😄", keywords: "laugh smile joy"),
            .init(glyph: "😁", keywords: "beam grin"),
            .init(glyph: "😅", keywords: "sweat smile nervous"),
            .init(glyph: "🤣", keywords: "rofl laugh floor"),
            .init(glyph: "😊", keywords: "blush warm smile"),
            .init(glyph: "😇", keywords: "halo angel innocent"),
            .init(glyph: "🙂", keywords: "slightly smiling"),
            .init(glyph: "😉", keywords: "wink"),
            .init(glyph: "😍", keywords: "heart eyes love"),
            .init(glyph: "🥰", keywords: "hearts smiling love"),
            .init(glyph: "😘", keywords: "kiss love"),
            .init(glyph: "😎", keywords: "cool sunglasses"),
            .init(glyph: "🤩", keywords: "star struck amazed"),
            .init(glyph: "🤔", keywords: "thinking hmm"),
            .init(glyph: "🤨", keywords: "raised eyebrow skeptic"),
            .init(glyph: "😐", keywords: "neutral meh"),
            .init(glyph: "🙄", keywords: "eye roll"),
            .init(glyph: "😬", keywords: "grimace awkward"),
            .init(glyph: "😴", keywords: "sleep zzz"),
            .init(glyph: "🤯", keywords: "mind blown explode"),
            .init(glyph: "🥳", keywords: "party hat birthday"),
            .init(glyph: "😤", keywords: "triumph huff steam"),
            .init(glyph: "😱", keywords: "scream shock"),
            .init(glyph: "💀", keywords: "skull dead"),
            .init(glyph: "🤡", keywords: "clown"),
            .init(glyph: "👻", keywords: "ghost spooky"),
        ]
    ),
    IosUnicodeEmojiCategory(
        id: "unicode:gestures",
        title: "Gestures & People",
        iconGlyph: "👋",
        emojis: [
            .init(glyph: "👋", keywords: "wave hello bye"),
            .init(glyph: "🙌", keywords: "raised hands celebrate yay"),
            .init(glyph: "👏", keywords: "clap applause"),
            .init(glyph: "🤝", keywords: "handshake deal"),
            .init(glyph: "👌", keywords: "ok perfect"),
            .init(glyph: "🤌", keywords: "pinched fingers italian"),
            .init(glyph: "✌️", keywords: "peace victory"),
            .init(glyph: "🤞", keywords: "crossed fingers luck"),
            .init(glyph: "🤟", keywords: "love you gesture"),
            .init(glyph: "🤙", keywords: "call me shaka"),
            .init(glyph: "👎", keywords: "thumbs down no dislike"),
            .init(glyph: "👊", keywords: "fist bump"),
            .init(glyph: "💪", keywords: "muscle strong flex"),
            .init(glyph: "🫶", keywords: "heart hands"),
            .init(glyph: "☝️", keywords: "point up"),
            .init(glyph: "👉", keywords: "point right"),
            .init(glyph: "👈", keywords: "point left"),
            .init(glyph: "🤷", keywords: "shrug idk"),
            .init(glyph: "🤦", keywords: "facepalm"),
            .init(glyph: "🫂", keywords: "hug"),
            .init(glyph: "🧠", keywords: "brain smart think"),
        ]
    ),
    IosUnicodeEmojiCategory(
        id: "unicode:objects",
        title: "Objects & Symbols",
        iconGlyph: "💻",
        emojis: [
            .init(glyph: "💻", keywords: "laptop computer code"),
            .init(glyph: "📱", keywords: "phone mobile"),
            .init(glyph: "🎧", keywords: "headphones music audio"),
            .init(glyph: "🎮", keywords: "game controller gaming"),
            .init(glyph: "💡", keywords: "lightbulb idea"),
            .init(glyph: "📌", keywords: "pin pushpin"),
            .init(glyph: "🔗", keywords: "link chain url"),
            .init(glyph: "🛠️", keywords: "tools build fix"),
            .init(glyph: "🧪", keywords: "test tube lab science"),
            .init(glyph: "📦", keywords: "package box ship"),
            .init(glyph: "🎨", keywords: "art palette design"),
            .init(glyph: "🎵", keywords: "music note"),
            .init(glyph: "🏆", keywords: "trophy win award"),
            .init(glyph: "🎯", keywords: "target bullseye"),
            .init(glyph: "✅", keywords: "check done yes"),
            .init(glyph: "❌", keywords: "cross no error"),
            .init(glyph: "⚠️", keywords: "warning alert"),
            .init(glyph: "💙", keywords: "blue heart bluesky atproto"),
            .init(glyph: "💜", keywords: "purple heart"),
            .init(glyph: "💚", keywords: "green heart"),
            .init(glyph: "🌟", keywords: "star glow"),
        ]
    ),
    IosUnicodeEmojiCategory(
        id: "unicode:nature",
        title: "Nature & Food",
        iconGlyph: "🌿",
        emojis: [
            .init(glyph: "🐱", keywords: "cat kitty meow"),
            .init(glyph: "🐶", keywords: "dog puppy woof"),
            .init(glyph: "🦊", keywords: "fox"),
            .init(glyph: "🐦", keywords: "bird blue tweet colibri"),
            .init(glyph: "🦋", keywords: "butterfly bluesky"),
            .init(glyph: "🐸", keywords: "frog"),
            .init(glyph: "🦈", keywords: "shark blahaj"),
            .init(glyph: "🌿", keywords: "herb plant leaf"),
            .init(glyph: "🌸", keywords: "cherry blossom flower"),
            .init(glyph: "🌻", keywords: "sunflower"),
            .init(glyph: "🌈", keywords: "rainbow pride"),
            .init(glyph: "🌙", keywords: "moon night"),
            .init(glyph: "☀️", keywords: "sun bright"),
            .init(glyph: "☕", keywords: "coffee cafe drink"),
            .init(glyph: "🍵", keywords: "tea matcha"),
            .init(glyph: "🍜", keywords: "ramen noodles"),
            .init(glyph: "🍕", keywords: "pizza food"),
            .init(glyph: "🍰", keywords: "cake dessert"),
            .init(glyph: "🍪", keywords: "cookie"),
            .init(glyph: "🍓", keywords: "strawberry"),
            .init(glyph: "🥑", keywords: "avocado"),
        ]
    ),
]

/// Discord-style Emoji Picker for iOS featuring searchable Bluemoji pack accordions
/// and standard Unicode emoji categories rendered natively in Apple Color Emoji.
struct EmojiPickerSheetView: View {
    let emojiPacks: [EmojiPackModel]
    var customEmojis: [CustomEmojiModel] = []
    var title: String = "Emoji"
    var isDocked: Bool = false
    var onSearchFocusChanged: (Bool) -> Void = { _ in }
    let onPickUnicode: (String) -> Void
    let onPickCustomEmoji: (CustomEmojiModel) -> Void
    let onInspectPack: (EmojiPackModel) -> Void
    let onDismiss: () -> Void

    @State private var query: String = ""
    @State private var selectedSectionId: String? = nil
    @State private var collapsedIds: Set<String> = []
    @FocusState private var isSearchFocused: Bool

    private let bluemojiColumns = Array(repeating: GridItem(.flexible(), spacing: 4), count: 6)
    private let unicodeColumns = Array(repeating: GridItem(.flexible(), spacing: 2), count: 7)

    private var effectivePacks: [EmojiPackModel] {
        if !emojiPacks.isEmpty { return emojiPacks }
        guard !customEmojis.isEmpty else { return [] }
        let grouped = Dictionary(grouping: customEmojis) { em in
            (em.packName?.isEmpty == false) ? em.packName! : "Bluemoji"
        }
        return grouped.keys.sorted().map { name in
            let list = grouped[name] ?? []
            let first = list.first
            return EmojiPackModel(
                id: "fallback:\(name)",
                ownerDid: first?.uri.replacingOccurrences(of: "at://", with: "").split(separator: "/").first.map(String.init) ?? "",
                packRkey: nil,
                name: name,
                description: "",
                kind: .discovered,
                isFollowed: false,
                iconUrl: first?.imageUrl,
                iconLocalPath: first?.imageLocalPath,
                emojis: list
            )
        }
    }

    var body: some View {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let filteredPacks: [EmojiPackModel] = effectivePacks.compactMap { pack in
            if let sel = selectedSectionId, sel != pack.id, q.isEmpty { return nil }
            if q.isEmpty { return pack }
            let packMatches = pack.name.lowercased().contains(q)
            let hits = pack.emojis.filter {
                packMatches || $0.name.lowercased().contains(q) || $0.shortcode.lowercased().contains(q)
            }
            guard !hits.isEmpty else { return nil }
            return EmojiPackModel(
                id: pack.id,
                ownerDid: pack.ownerDid,
                packRkey: pack.packRkey,
                name: pack.name,
                description: pack.description,
                kind: pack.kind,
                isFollowed: pack.isFollowed,
                iconUrl: pack.iconUrl,
                iconLocalPath: pack.iconLocalPath,
                emojis: hits
            )
        }
        let filteredUnicode: [IosUnicodeEmojiCategory] = iosUnicodeCategories.compactMap { cat in
            if let sel = selectedSectionId, sel != cat.id, q.isEmpty { return nil }
            if q.isEmpty { return cat }
            let catMatches = cat.title.lowercased().contains(q)
            let hits = cat.emojis.filter { catMatches || $0.keywords.contains(q) || $0.glyph.contains(q) }
            guard !hits.isEmpty else { return nil }
            return IosUnicodeEmojiCategory(id: cat.id, title: cat.title, iconGlyph: cat.iconGlyph, emojis: hits)
        }

        let searchBar = HStack(spacing: 8) {
            PhosphorIcon(name: "ic_phosphor_magnifying_glass", size: 16)
                .foregroundStyle(.secondary)
            TextField("Search emojis & packs…", text: $query)
                .font(.cola(.subheadline))
                .autocorrectionDisabled()
                .submitLabel(.search)
                .focused($isSearchFocused)
                .id("cola-emoji-search-field")
                .onChange(of: isSearchFocused) { _, focused in
                    onSearchFocusChanged(focused)
                }
            if !query.isEmpty {
                Button { query = "" } label: {
                    PhosphorIcon(name: "ic_phosphor_x", size: 14).foregroundStyle(.secondary)
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 8)
        .background(Capsule().fill(Color.secondary.opacity(0.14)))

        let closeButton = Button {
            isSearchFocused = false
            onDismiss()
        } label: {
            PhosphorIcon(name: "ic_phosphor_x", size: 15)
                .foregroundStyle(.secondary)
                .frame(width: 30, height: 30)
                .background(Circle().fill(Color.secondary.opacity(0.16)))
        }
        .buttonStyle(.plain)

        let packCategoryRail = ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                let allActive = selectedSectionId == nil
                Button { selectedSectionId = nil } label: {
                    HStack(spacing: 4) {
                        PhosphorIcon(name: "ic_phosphor_sparkle", size: 14)
                        Text("All").font(.cola(.caption2, weight: .semibold))
                    }
                    .padding(.horizontal, 10)
                    .frame(height: 36)
                    .background(RoundedRectangle(cornerRadius: 10).fill(allActive ? Color.accentColor.opacity(0.22) : Color.secondary.opacity(0.14)))
                    .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(allActive ? Color.accentColor : Color.clear, lineWidth: 1.5))
                }
                .buttonStyle(.plain)

                ForEach(effectivePacks) { pack in
                    let selected = selectedSectionId == pack.id
                    let cover = pack.emojis.first
                    Button {
                        selectedSectionId = selected ? nil : pack.id
                    } label: {
                        ColaEmojiImageView(
                            shortcode: cover?.shortcode ?? String(pack.name.prefix(2)),
                            remoteUrl: pack.iconUrl ?? cover?.imageUrl,
                            localPath: pack.iconLocalPath ?? cover?.imageLocalPath,
                            size: 26
                        )
                        .frame(width: 36, height: 36)
                        .background(RoundedRectangle(cornerRadius: 10).fill(selected ? Color.accentColor.opacity(0.22) : Color.secondary.opacity(0.14)))
                        .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(selected ? Color.accentColor : Color.clear, lineWidth: 1.5))
                    }
                    .buttonStyle(.plain)
                }

                if !effectivePacks.isEmpty {
                    Rectangle()
                        .fill(Color.secondary.opacity(0.35))
                        .frame(width: 1, height: 22)
                }

                ForEach(iosUnicodeCategories) { cat in
                    let selected = selectedSectionId == cat.id
                    Button {
                        selectedSectionId = selected ? nil : cat.id
                    } label: {
                        Group {
                            if cat.id == "unicode:recent" {
                                PhosphorIcon(name: "ic_phosphor_clock", size: 18)
                                    .foregroundStyle(selected ? ColaTheme.accent : Color.secondary)
                            } else {
                                Text(cat.iconGlyph).font(.system(size: 18))
                            }
                        }
                        .frame(width: 36, height: 36)
                        .background(RoundedRectangle(cornerRadius: 10).fill(selected ? Color.accentColor.opacity(0.22) : Color.secondary.opacity(0.12)))
                        .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(selected ? Color.accentColor : Color.clear, lineWidth: 1.5))
                    }
                    .buttonStyle(.plain)
                }
            }
        }

        VStack(alignment: .leading, spacing: isDocked ? 8 : 10) {
            if isDocked {
                HStack(spacing: 8) {
                    searchBar
                    closeButton
                }
            } else {
                HStack {
                    Text(title).font(.cola(.headline, weight: .bold))
                    Spacer()
                    closeButton
                }
                searchBar
                packCategoryRail
                Divider().opacity(0.4)
            }

            ScrollView {
                LazyVStack(alignment: .leading, spacing: 12) {
                    if filteredPacks.isEmpty && filteredUnicode.isEmpty {
                        Text("No emojis matched \"\(query)\"")
                            .font(.cola(.subheadline))
                            .foregroundStyle(.secondary)
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 32)
                    }

                    ForEach(filteredPacks) { pack in
                        let isCollapsed = collapsedIds.contains(pack.id) && q.isEmpty
                        let cover = pack.emojis.first
                        let canInspect = !pack.ownerDid.isEmpty && (pack.packRkey?.isEmpty == false)
                        let badgeLabel: String? = {
                            if pack.kind == .space { return "Space" }
                            if pack.isFollowed { return "Following" }
                            if canInspect { return "View Pack" }
                            return nil
                        }()

                        VStack(alignment: .leading, spacing: 6) {
                            HStack(spacing: 6) {
                                Button {
                                    if isCollapsed { collapsedIds.remove(pack.id) }
                                    else { collapsedIds.insert(pack.id) }
                                } label: {
                                    HStack(spacing: 6) {
                                        ColaEmojiImageView(
                                            shortcode: cover?.shortcode ?? String(pack.name.prefix(2)),
                                            remoteUrl: pack.iconUrl ?? cover?.imageUrl,
                                            localPath: pack.iconLocalPath ?? cover?.imageLocalPath,
                                            size: 20
                                        )
                                        Text(pack.name)
                                            .font(.cola(.subheadline, weight: .bold))
                                            .lineLimit(1)
                                        Spacer()
                                        Text("\(pack.emojis.count)")
                                            .font(.cola(.caption2))
                                            .foregroundStyle(.secondary)
                                    }
                                }
                                .buttonStyle(.plain)

                                if let badgeLabel {
                                    Button {
                                        if canInspect { onInspectPack(pack) }
                                    } label: {
                                        Text(badgeLabel)
                                            .font(.cola(size: 10, weight: .semibold))
                                            .foregroundStyle((pack.isFollowed || pack.kind == .space) ? Color.accentColor : Color.primary)
                                            .padding(.horizontal, 8)
                                            .padding(.vertical, 3)
                                            .background(Capsule().fill((pack.isFollowed || pack.kind == .space) ? Color.accentColor.opacity(0.16) : Color.secondary.opacity(0.18)))
                                    }
                                    .buttonStyle(.plain)
                                    .disabled(!canInspect)
                                }

                                PhosphorIcon(
                                    name: isCollapsed ? "ic_phosphor_caret_right" : "ic_phosphor_caret_down",
                                    size: 14
                                )
                                .foregroundStyle(.secondary)
                            }

                            if !isCollapsed {
                                LazyVGrid(columns: bluemojiColumns, spacing: 4) {
                                    ForEach(pack.emojis) { em in
                                        Button {
                                            onPickCustomEmoji(em)
                                        } label: {
                                            ColaEmojiImageView(
                                                shortcode: em.shortcode,
                                                remoteUrl: em.imageUrl,
                                                localPath: em.imageLocalPath,
                                                size: 36
                                            )
                                            .frame(maxWidth: .infinity)
                                            .frame(height: 46)
                                            .background(RoundedRectangle(cornerRadius: 10).fill(Color.secondary.opacity(0.12)))
                                        }
                                        .buttonStyle(.plain)
                                    }
                                }
                            }
                        }
                    }

                    ForEach(filteredUnicode) { cat in
                        let isCollapsed = collapsedIds.contains(cat.id) && q.isEmpty
                        VStack(alignment: .leading, spacing: 4) {
                            Button {
                                if isCollapsed { collapsedIds.remove(cat.id) }
                                else { collapsedIds.insert(cat.id) }
                            } label: {
                                HStack {
                                    Text(cat.title)
                                        .font(.cola(.subheadline, weight: .bold))
                                    Spacer()
                                    PhosphorIcon(
                                        name: isCollapsed ? "ic_phosphor_caret_right" : "ic_phosphor_caret_down",
                                        size: 14
                                    )
                                    .foregroundStyle(.secondary)
                                }
                            }
                            .buttonStyle(.plain)

                            if !isCollapsed {
                                LazyVGrid(columns: unicodeColumns, spacing: 2) {
                                    ForEach(cat.emojis) { entry in
                                        Button {
                                            onPickUnicode(entry.glyph)
                                        } label: {
                                            Text(entry.glyph)
                                                .font(.system(size: 26))
                                                .frame(maxWidth: .infinity)
                                                .frame(height: 44)
                                        }
                                        .buttonStyle(.plain)
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if isDocked {
                Divider().opacity(0.4)
                packCategoryRail
            }
        }
        .padding(.horizontal, isDocked ? 14 : 16)
        .padding(.top, isDocked ? 10 : 14)
        .padding(.bottom, 8)
    }
}

#if DEBUG
#Preview("Emoji Picker — Docked") {
    VStack {
        Spacer()
        EmojiPickerSheetView(
            emojiPacks: ColaPreviewData.emojiPacks,
            customEmojis: ColaPreviewData.customEmojis,
            isDocked: true,
            onPickUnicode: { _ in },
            onPickCustomEmoji: { _ in },
            onInspectPack: { _ in },
            onDismiss: {}
        )
        .frame(height: 360)
        .background(.ultraThinMaterial)
    }
    .background(ColaTheme.canvas(isDark: true))
    .preferredColorScheme(.dark)
}

#Preview("Emoji Picker — Modal") {
    EmojiPickerSheetView(
        emojiPacks: ColaPreviewData.emojiPacks,
        customEmojis: ColaPreviewData.customEmojis,
        title: "Add Reaction",
        isDocked: false,
        onPickUnicode: { _ in },
        onPickCustomEmoji: { _ in },
        onInspectPack: { _ in },
        onDismiss: {}
    )
    .preferredColorScheme(.dark)
}
#endif
