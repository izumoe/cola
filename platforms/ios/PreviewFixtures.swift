#if DEBUG
import SwiftUI

enum ColaPreviewData {
    static let authSignedOut = AuthSnapshot.default

    static let authError = AuthSnapshot(
        status: .signedOut,
        did: nil,
        handle: "alice.bsky.social",
        displayName: nil,
        avatarUrl: nil,
        avatarLocalPath: nil,
        pdsUrl: nil,
        appviewUrl: "https://api.colibri.social",
        authMethod: .oauth,
        error: "Could not resolve handle. Check your connection and try again."
    )

    static let authSignedIn = AuthSnapshot(
        status: .signedIn,
        did: "did:plc:previewalice123",
        handle: "alice.bsky.social",
        displayName: "Alice",
        avatarUrl: nil,
        avatarLocalPath: nil,
        description: "Designing calm tools on AT Protocol.",
        pronouns: "she/her",
        accentColor: "#D97736",
        bannerColor: "#9A3412",
        syncBluesky: true,
        onlineState: "online",
        statusText: "Shipping iOS builds",
        statusEmoji: "☕",
        pdsUrl: "https://bsky.social",
        appviewUrl: "https://api.colibri.social",
        authMethod: .oauth,
        error: nil
    )

    static let spaces: [SpaceSummaryModel] = [
        SpaceSummaryModel(
            id: "space-atmosphere",
            name: "ATmosphere",
            initials: "AT",
            accentColor: 0xD97736,
            memberCount: 148,
            iconUrl: nil,
            iconLocalPath: nil,
            description: "Open social chat clients and protocols",
            bannerUrl: nil,
            bannerLocalPath: nil
        ),
        SpaceSummaryModel(
            id: "space-craft",
            name: "Cola Craft",
            initials: "CC",
            accentColor: 0x23A55A,
            memberCount: 42,
            iconUrl: nil,
            iconLocalPath: nil,
            description: "Mobile interface, typography, and motion notes",
            bannerUrl: nil,
            bannerLocalPath: nil
        ),
    ]

    static let channels: [ChannelSummaryModel] = [
        ChannelSummaryModel(
            id: "chan-general",
            spaceId: "space-atmosphere",
            name: "general",
            topic: "Cola development and testing",
            kind: .text,
            canPost: true,
            categoryId: "cat-general",
            categoryName: "General",
            categoryOrder: 0,
            position: 0
        ),
        ChannelSummaryModel(
            id: "chan-atproto",
            spaceId: "space-atmosphere",
            name: "atproto",
            topic: "PAR, PKCE S256, ES256 DPoP proofs",
            kind: .text,
            canPost: true,
            categoryId: "cat-general",
            categoryName: "General",
            categoryOrder: 0,
            position: 1
        ),
        ChannelSummaryModel(
            id: "chan-releases",
            spaceId: "space-atmosphere",
            name: "releases",
            topic: "Build notes and checksums",
            kind: .text,
            canPost: false,
            categoryId: "cat-updates",
            categoryName: "Updates",
            categoryOrder: 1,
            position: 0
        ),
        ChannelSummaryModel(
            id: "chan-lounge",
            spaceId: "space-atmosphere",
            name: "lounge",
            topic: "Voice channel preview",
            kind: .voice,
            canPost: false,
            categoryId: "cat-voice",
            categoryName: "Voice",
            categoryOrder: 2,
            position: 0
        ),
    ]

    static let members: [MemberSummaryModel] = [
        MemberSummaryModel(
            did: "did:plc:alice",
            handle: "alice.bsky.social",
            displayName: "Alice",
            initials: "AL",
            avatarColor: 0xD97736,
            avatarUrl: nil,
            avatarLocalPath: nil,
            onlineState: "online",
            isBot: false
        ),
        MemberSummaryModel(
            did: "did:plc:ben",
            handle: "ben.dev",
            displayName: "Ben",
            initials: "BN",
            avatarColor: 0x38BDF8,
            avatarUrl: nil,
            avatarLocalPath: nil,
            onlineState: "away",
            isBot: false
        ),
        MemberSummaryModel(
            did: "did:plc:mira",
            handle: "mira.social",
            displayName: "Mira",
            initials: "MR",
            avatarColor: 0x9B59B6,
            avatarUrl: nil,
            avatarLocalPath: nil,
            onlineState: "dnd",
            isBot: false
        ),
    ]

    static let customEmojis: [CustomEmojiModel] = [
        CustomEmojiModel(
            uri: "at://did:plc:demo/blue.moji.collection.item/cola_wave",
            name: "cola_wave",
            shortcode: ":cola_wave:",
            alt: "Wave",
            packName: "Cola Pack"
        ),
        CustomEmojiModel(
            uri: "at://did:plc:demo/blue.moji.collection.item/neocat_cofe",
            name: "neocat_cofe",
            shortcode: ":neocat_cofe:",
            alt: "Coffee",
            packName: "Cola Pack"
        ),
    ]

    static let emojiPacks: [EmojiPackModel] = [
        EmojiPackModel(
            id: "pack-cola",
            ownerDid: "did:plc:demo",
            packRkey: "pack1",
            name: "Cola Pack",
            description: "Sample pack for SwiftUI previews.",
            kind: .followed,
            isFollowed: true,
            emojis: customEmojis
        ),
    ]

    static let reactions: [ReactionModel] = [
        ReactionModel(emoji: "🔥", count: 4, reactedByMe: true),
        ReactionModel(emoji: "👀", count: 2, reactedByMe: false),
    ]

    static let composerDefault = ComposerSnapshot(
        placeholder: "Message #general",
        enabled: true,
        replyTo: nil
    )

    static let composerReplying = ComposerSnapshot(
        placeholder: "Message #general",
        enabled: true,
        replyTo: ReplyBannerModel(
            messageId: "msg-1",
            authorName: "Ben",
            preview: "Tried the swipe-from-left drawer on device and it feels snappy."
        )
    )

    static func snapshot(isDark: Bool = true) -> ViewSnapshot {
        ViewSnapshot(
            version: 1,
            scrollToBottomSeq: 1,
            auth: authSignedIn,
            spaces: spaces,
            channels: channels,
            members: members,
            customEmojis: customEmojis,
            emojiPacks: emojiPacks,
            activeSpaceId: "space-atmosphere",
            activeChannelId: "chan-general",
            spaceName: "ATmosphere",
            channelName: "general",
            channelTopic: "Cola development and testing",
            unreadCount: 0,
            isDark: isDark,
            isLoadingMessages: false,
            feedBanner: nil,
            connectionStatus: .connected,
            composer: composerDefault,
            activeSheet: nil,
            canvasInsets: .default
        )
    }
}

struct PreviewMockFeedView: View {
    let isDark: Bool

    private let messages: [(String, String, String, Color)] = [
        ("Alice", "09:41", "Added the top scroll fade and dimmed the liquid glass tint.", ColaTheme.accent),
        ("Ben", "09:42", "Nice, the composer alignment feels way cleaner now.", Color.blue),
        ("Mira", "09:44", "Categories and channel ordering come straight from listCategories with a fallback to listChannels.", Color.purple),
        ("Alice", "09:46", "Swipe from the left edge to open the drawer. Works with velocity snapping too.", ColaTheme.accent),
        ("Ben", "09:48", "Also check the new Settings sheet from the gear icon next to your account row.", Color.blue),
        ("Mira", "09:50", "Compact channel list toggle is handy for bigger servers.", Color.purple),
        ("Alice", "09:52", "Scrolling a few more messages so the fade gradient under the top bar is easy to judge.", ColaTheme.accent),
        ("Ben", "09:54", "Looks good in both dark and light mode.", Color.blue),
        ("Mira", "09:55", "Ready for device testing.", Color.purple),
        ("Alice", "09:57", "Same here.", ColaTheme.accent),
    ]

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 14) {
                ForEach(Array(messages.enumerated()), id: \.offset) { _, msg in
                    HStack(alignment: .top, spacing: 10) {
                        Circle()
                            .fill(msg.3)
                            .frame(width: 34, height: 34)
                            .overlay(
                                Text(String(msg.0.prefix(1)))
                                    .font(.cola(.subheadline, weight: .bold))
                                    .foregroundStyle(.white)
                            )
                        VStack(alignment: .leading, spacing: 3) {
                            HStack(spacing: 6) {
                                Text(msg.0).font(.cola(.subheadline, weight: .semibold))
                                Text(msg.1).font(.cola(.caption2)).foregroundStyle(.secondary)
                            }
                            Text(msg.2)
                                .font(.cola(.body))
                                .foregroundStyle(.primary.opacity(0.92))
                        }
                        Spacer(minLength: 0)
                    }
                }
            }
            .padding(.horizontal, 14)
            .padding(.top, 112)
            .padding(.bottom, 96)
        }
        .background(ColaTheme.canvas(isDark: isDark).ignoresSafeArea())
        .scrollDismissesKeyboard(.interactively)
    }
}
#endif
