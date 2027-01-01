import AuthenticationServices
import Combine
import Foundation
import UIKit

enum SheetDetent: String, Codable {
    case medium
    case large
}

enum HapticKind: String, Codable {
    case selection
    case lightImpact = "light_impact"
    case mediumImpact = "medium_impact"
    case success
}

enum StatusBarStyle: String, Codable {
    case lightContent = "light_content"
    case darkContent = "dark_content"
}

enum ConnectionStatus: String, Codable {
    case connected
    case syncing
    case offline
}

enum AuthMethodLabel: String, Codable {
    case oauth
    case appPassword = "app_password"
    case demo
}

enum AuthStatus: Codable, Equatable {
    case signedOut
    case signingIn(stage: String)
    case signedIn
    case demo

    enum CodingKeys: String, CodingKey {
        case type, stage
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        switch try c.decode(String.self, forKey: .type) {
        case "signing_in":
            self = .signingIn(stage: try c.decode(String.self, forKey: .stage))
        case "signed_in":
            self = .signedIn
        case "demo":
            self = .demo
        default:
            self = .signedOut
        }
    }

    func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .signedOut:
            try c.encode("signed_out", forKey: .type)
        case let .signingIn(stage):
            try c.encode("signing_in", forKey: .type)
            try c.encode(stage, forKey: .stage)
        case .signedIn:
            try c.encode("signed_in", forKey: .type)
        case .demo:
            try c.encode("demo", forKey: .type)
        }
    }
}

struct AuthSnapshot: Codable, Equatable {
    let status: AuthStatus
    let did: String?
    let handle: String?
    let displayName: String?
    let avatarUrl: String?
    let avatarLocalPath: String?
    let description: String
    let pronouns: String
    let accentColor: String?
    let bannerColor: String?
    let syncBluesky: Bool
    let onlineState: String
    let statusText: String
    let statusEmoji: String
    let pdsUrl: String?
    let appviewUrl: String
    let authMethod: AuthMethodLabel
    let error: String?

    static let `default` = AuthSnapshot(
        status: .signedOut,
        did: nil,
        handle: nil,
        displayName: nil,
        avatarUrl: nil,
        avatarLocalPath: nil,
        description: "",
        pronouns: "",
        accentColor: nil,
        bannerColor: nil,
        syncBluesky: false,
        onlineState: "online",
        statusText: "",
        statusEmoji: "",
        pdsUrl: nil,
        appviewUrl: "https://api.colibri.social",
        authMethod: .oauth,
        error: nil
    )

    enum CodingKeys: String, CodingKey {
        case status, did, handle, description, pronouns, error
        case displayName = "display_name"
        case avatarUrl = "avatar_url"
        case avatarLocalPath = "avatar_local_path"
        case accentColor = "accent_color"
        case bannerColor = "banner_color"
        case syncBluesky = "sync_bluesky"
        case onlineState = "online_state"
        case statusText = "status_text"
        case statusEmoji = "status_emoji"
        case pdsUrl = "pds_url"
        case appviewUrl = "appview_url"
        case authMethod = "auth_method"
    }

    init(
        status: AuthStatus,
        did: String?,
        handle: String?,
        displayName: String?,
        avatarUrl: String?,
        avatarLocalPath: String?,
        description: String = "",
        pronouns: String = "",
        accentColor: String? = nil,
        bannerColor: String? = nil,
        syncBluesky: Bool = false,
        onlineState: String = "online",
        statusText: String = "",
        statusEmoji: String = "",
        pdsUrl: String?,
        appviewUrl: String,
        authMethod: AuthMethodLabel,
        error: String?
    ) {
        self.status = status
        self.did = did
        self.handle = handle
        self.displayName = displayName
        self.avatarUrl = avatarUrl
        self.avatarLocalPath = avatarLocalPath
        self.description = description
        self.pronouns = pronouns
        self.accentColor = accentColor
        self.bannerColor = bannerColor
        self.syncBluesky = syncBluesky
        self.onlineState = onlineState
        self.statusText = statusText
        self.statusEmoji = statusEmoji
        self.pdsUrl = pdsUrl
        self.appviewUrl = appviewUrl
        self.authMethod = authMethod
        self.error = error
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        status = try c.decode(AuthStatus.self, forKey: .status)
        did = try c.decodeIfPresent(String.self, forKey: .did)
        handle = try c.decodeIfPresent(String.self, forKey: .handle)
        displayName = try c.decodeIfPresent(String.self, forKey: .displayName)
        avatarUrl = try c.decodeIfPresent(String.self, forKey: .avatarUrl)
        avatarLocalPath = try c.decodeIfPresent(String.self, forKey: .avatarLocalPath)
        description = try c.decodeIfPresent(String.self, forKey: .description) ?? ""
        pronouns = try c.decodeIfPresent(String.self, forKey: .pronouns) ?? ""
        accentColor = try c.decodeIfPresent(String.self, forKey: .accentColor)
        bannerColor = try c.decodeIfPresent(String.self, forKey: .bannerColor)
        syncBluesky = try c.decodeIfPresent(Bool.self, forKey: .syncBluesky) ?? false
        onlineState = try c.decodeIfPresent(String.self, forKey: .onlineState) ?? "online"
        statusText = try c.decodeIfPresent(String.self, forKey: .statusText) ?? ""
        statusEmoji = try c.decodeIfPresent(String.self, forKey: .statusEmoji) ?? ""
        pdsUrl = try c.decodeIfPresent(String.self, forKey: .pdsUrl)
        appviewUrl = try c.decodeIfPresent(String.self, forKey: .appviewUrl) ?? "https://api.colibri.social"
        authMethod = try c.decodeIfPresent(AuthMethodLabel.self, forKey: .authMethod) ?? .oauth
        error = try c.decodeIfPresent(String.self, forKey: .error)
    }
}

enum ChannelKindModel: String, Codable {
    case text
    case voice
}

struct SpaceSummaryModel: Codable, Equatable, Identifiable {
    let id: String
    let name: String
    let initials: String
    let accentColor: UInt32
    let memberCount: Int
    let iconUrl: String?
    let iconLocalPath: String?
    let description: String
    let bannerUrl: String?
    let bannerLocalPath: String?
    let hasUnread: Bool
    let unreadMentions: Int
    let isMuted: Bool

    enum CodingKeys: String, CodingKey {
        case id, name, initials, description
        case accentColor = "accent_color"
        case memberCount = "member_count"
        case iconUrl = "icon_url"
        case iconLocalPath = "icon_local_path"
        case bannerUrl = "banner_url"
        case bannerLocalPath = "banner_local_path"
        case hasUnread = "has_unread"
        case unreadMentions = "unread_mentions"
        case isMuted = "is_muted"
    }

    init(
        id: String,
        name: String,
        initials: String,
        accentColor: UInt32,
        memberCount: Int,
        iconUrl: String?,
        iconLocalPath: String?,
        description: String = "",
        bannerUrl: String? = nil,
        bannerLocalPath: String? = nil,
        hasUnread: Bool = false,
        unreadMentions: Int = 0,
        isMuted: Bool = false
    ) {
        self.id = id
        self.name = name
        self.initials = initials
        self.accentColor = accentColor
        self.memberCount = memberCount
        self.iconUrl = iconUrl
        self.iconLocalPath = iconLocalPath
        self.description = description
        self.bannerUrl = bannerUrl
        self.bannerLocalPath = bannerLocalPath
        self.hasUnread = hasUnread
        self.unreadMentions = unreadMentions
        self.isMuted = isMuted
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        name = try c.decode(String.self, forKey: .name)
        initials = try c.decode(String.self, forKey: .initials)
        accentColor = try c.decode(UInt32.self, forKey: .accentColor)
        memberCount = try c.decode(Int.self, forKey: .memberCount)
        iconUrl = try c.decodeIfPresent(String.self, forKey: .iconUrl)
        iconLocalPath = try c.decodeIfPresent(String.self, forKey: .iconLocalPath)
        description = try c.decodeIfPresent(String.self, forKey: .description) ?? ""
        bannerUrl = try c.decodeIfPresent(String.self, forKey: .bannerUrl)
        bannerLocalPath = try c.decodeIfPresent(String.self, forKey: .bannerLocalPath)
        hasUnread = try c.decodeIfPresent(Bool.self, forKey: .hasUnread) ?? false
        unreadMentions = try c.decodeIfPresent(Int.self, forKey: .unreadMentions) ?? 0
        isMuted = try c.decodeIfPresent(Bool.self, forKey: .isMuted) ?? false
    }
}

struct ChannelSummaryModel: Codable, Equatable, Identifiable {
    let id: String
    let spaceId: String
    let name: String
    let topic: String
    let kind: ChannelKindModel
    let canPost: Bool
    let categoryId: String?
    let categoryName: String?
    let categoryOrder: Int
    let position: Int
    let hasUnread: Bool
    let unreadMentions: Int
    let isMuted: Bool

    enum CodingKeys: String, CodingKey {
        case id, name, topic, kind, position
        case spaceId = "space_id"
        case canPost = "can_post"
        case categoryId = "category_id"
        case categoryName = "category_name"
        case categoryOrder = "category_order"
        case hasUnread = "has_unread"
        case unreadMentions = "unread_mentions"
        case isMuted = "is_muted"
    }

    init(
        id: String,
        spaceId: String,
        name: String,
        topic: String,
        kind: ChannelKindModel,
        canPost: Bool,
        categoryId: String? = nil,
        categoryName: String? = nil,
        categoryOrder: Int = 0,
        position: Int = 0,
        hasUnread: Bool = false,
        unreadMentions: Int = 0,
        isMuted: Bool = false
    ) {
        self.id = id
        self.spaceId = spaceId
        self.name = name
        self.topic = topic
        self.kind = kind
        self.canPost = canPost
        self.categoryId = categoryId
        self.categoryName = categoryName
        self.categoryOrder = categoryOrder
        self.position = position
        self.hasUnread = hasUnread
        self.unreadMentions = unreadMentions
        self.isMuted = isMuted
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        spaceId = try c.decode(String.self, forKey: .spaceId)
        name = try c.decode(String.self, forKey: .name)
        topic = try c.decode(String.self, forKey: .topic)
        kind = try c.decode(ChannelKindModel.self, forKey: .kind)
        canPost = try c.decodeIfPresent(Bool.self, forKey: .canPost) ?? true
        categoryId = try c.decodeIfPresent(String.self, forKey: .categoryId)
        categoryName = try c.decodeIfPresent(String.self, forKey: .categoryName)
        categoryOrder = try c.decodeIfPresent(Int.self, forKey: .categoryOrder) ?? 0
        position = try c.decodeIfPresent(Int.self, forKey: .position) ?? 0
        hasUnread = try c.decodeIfPresent(Bool.self, forKey: .hasUnread) ?? false
        unreadMentions = try c.decodeIfPresent(Int.self, forKey: .unreadMentions) ?? 0
        isMuted = try c.decodeIfPresent(Bool.self, forKey: .isMuted) ?? false
    }
}

struct MemberSummaryModel: Codable, Equatable, Identifiable {
    let did: String
    let handle: String
    let displayName: String
    let initials: String
    let avatarColor: UInt32
    let avatarUrl: String?
    let avatarLocalPath: String?
    let onlineState: String
    let isBot: Bool

    var id: String { did }

    enum CodingKeys: String, CodingKey {
        case did, handle, initials
        case displayName = "display_name"
        case avatarColor = "avatar_color"
        case avatarUrl = "avatar_url"
        case avatarLocalPath = "avatar_local_path"
        case onlineState = "online_state"
        case isBot = "is_bot"
    }
}

struct CustomEmojiModel: Codable, Equatable, Identifiable {
    let uri: String
    let cid: String?
    let name: String
    let shortcode: String
    let imageUrl: String?
    let imageLocalPath: String?
    let alt: String?
    let packName: String?
    let animated: Bool

    var id: String { uri }

    enum CodingKeys: String, CodingKey {
        case uri, cid, name, shortcode, alt, animated
        case imageUrl = "image_url"
        case imageLocalPath = "image_local_path"
        case packName = "pack_name"
    }

    init(
        uri: String,
        cid: String? = nil,
        name: String,
        shortcode: String,
        imageUrl: String? = nil,
        imageLocalPath: String? = nil,
        alt: String? = nil,
        packName: String? = nil,
        animated: Bool = false
    ) {
        self.uri = uri
        self.cid = cid
        self.name = name
        self.shortcode = shortcode
        self.imageUrl = imageUrl
        self.imageLocalPath = imageLocalPath
        self.alt = alt
        self.packName = packName
        self.animated = animated
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        uri = try c.decode(String.self, forKey: .uri)
        cid = try c.decodeIfPresent(String.self, forKey: .cid)
        name = try c.decode(String.self, forKey: .name)
        shortcode = try c.decode(String.self, forKey: .shortcode)
        imageUrl = try c.decodeIfPresent(String.self, forKey: .imageUrl)
        imageLocalPath = try c.decodeIfPresent(String.self, forKey: .imageLocalPath)
        alt = try c.decodeIfPresent(String.self, forKey: .alt)
        packName = try c.decodeIfPresent(String.self, forKey: .packName)
        animated = try c.decodeIfPresent(Bool.self, forKey: .animated) ?? false
    }
}

enum EmojiPackKindModel: String, Codable, Equatable {
    case space
    case followed
    case library
    case discovered
}

struct EmojiPackModel: Codable, Equatable, Identifiable {
    let id: String
    let ownerDid: String
    let packRkey: String?
    let name: String
    let description: String
    let kind: EmojiPackKindModel
    let isFollowed: Bool
    let iconUrl: String?
    let iconLocalPath: String?
    let emojis: [CustomEmojiModel]

    enum CodingKeys: String, CodingKey {
        case id, name, description, kind, emojis
        case ownerDid = "owner_did"
        case packRkey = "pack_rkey"
        case isFollowed = "is_followed"
        case iconUrl = "icon_url"
        case iconLocalPath = "icon_local_path"
    }

    init(
        id: String,
        ownerDid: String = "",
        packRkey: String? = nil,
        name: String,
        description: String = "",
        kind: EmojiPackKindModel = .discovered,
        isFollowed: Bool = false,
        iconUrl: String? = nil,
        iconLocalPath: String? = nil,
        emojis: [CustomEmojiModel] = []
    ) {
        self.id = id
        self.ownerDid = ownerDid
        self.packRkey = packRkey
        self.name = name
        self.description = description
        self.kind = kind
        self.isFollowed = isFollowed
        self.iconUrl = iconUrl
        self.iconLocalPath = iconLocalPath
        self.emojis = emojis
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        ownerDid = try c.decodeIfPresent(String.self, forKey: .ownerDid) ?? ""
        packRkey = try c.decodeIfPresent(String.self, forKey: .packRkey)
        name = try c.decode(String.self, forKey: .name)
        description = try c.decodeIfPresent(String.self, forKey: .description) ?? ""
        kind = try c.decodeIfPresent(EmojiPackKindModel.self, forKey: .kind) ?? .discovered
        isFollowed = try c.decodeIfPresent(Bool.self, forKey: .isFollowed) ?? false
        iconUrl = try c.decodeIfPresent(String.self, forKey: .iconUrl)
        iconLocalPath = try c.decodeIfPresent(String.self, forKey: .iconLocalPath)
        emojis = try c.decodeIfPresent([CustomEmojiModel].self, forKey: .emojis) ?? []
    }
}

struct ReactorModel: Codable, Equatable, Identifiable {
    let did: String
    let displayName: String
    let handle: String
    let initials: String
    let avatarColor: UInt32
    let avatarUrl: String?
    let avatarLocalPath: String?
    let bridgedService: String?

    var id: String { did }

    enum CodingKeys: String, CodingKey {
        case did, handle, initials
        case displayName = "display_name"
        case avatarColor = "avatar_color"
        case avatarUrl = "avatar_url"
        case avatarLocalPath = "avatar_local_path"
        case bridgedService = "bridged_service"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        did = try c.decode(String.self, forKey: .did)
        displayName = try c.decode(String.self, forKey: .displayName)
        handle = try c.decodeIfPresent(String.self, forKey: .handle) ?? ""
        initials = try c.decodeIfPresent(String.self, forKey: .initials) ?? "?"
        avatarColor = try c.decodeIfPresent(UInt32.self, forKey: .avatarColor) ?? 0x5865F2
        avatarUrl = try c.decodeIfPresent(String.self, forKey: .avatarUrl)
        avatarLocalPath = try c.decodeIfPresent(String.self, forKey: .avatarLocalPath)
        bridgedService = try c.decodeIfPresent(String.self, forKey: .bridgedService)
    }
}

struct ReactionGroupModel: Codable, Equatable, Identifiable {
    let emoji: String
    let count: Int
    let reactedByMe: Bool
    let customEmojiUri: String?
    let customEmojiUrl: String?
    let customEmojiLocalPath: String?
    let reactors: [ReactorModel]

    var id: String { emoji }

    enum CodingKeys: String, CodingKey {
        case emoji, count, reactors
        case reactedByMe = "reacted_by_me"
        case customEmojiUri = "custom_emoji_uri"
        case customEmojiUrl = "custom_emoji_url"
        case customEmojiLocalPath = "custom_emoji_local_path"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        emoji = try c.decode(String.self, forKey: .emoji)
        count = try c.decode(Int.self, forKey: .count)
        reactedByMe = try c.decodeIfPresent(Bool.self, forKey: .reactedByMe) ?? false
        customEmojiUri = try c.decodeIfPresent(String.self, forKey: .customEmojiUri)
        customEmojiUrl = try c.decodeIfPresent(String.self, forKey: .customEmojiUrl)
        customEmojiLocalPath = try c.decodeIfPresent(String.self, forKey: .customEmojiLocalPath)
        reactors = try c.decodeIfPresent([ReactorModel].self, forKey: .reactors) ?? []
    }
}

struct ReactionModel: Codable, Equatable, Identifiable {
    let emoji: String
    let count: Int
    let reactedByMe: Bool
    let customEmojiUri: String?
    let customEmojiUrl: String?
    let customEmojiLocalPath: String?

    var id: String { emoji }

    enum CodingKeys: String, CodingKey {
        case emoji, count
        case reactedByMe = "reacted_by_me"
        case customEmojiUri = "custom_emoji_uri"
        case customEmojiUrl = "custom_emoji_url"
        case customEmojiLocalPath = "custom_emoji_local_path"
    }

    init(
        emoji: String,
        count: Int,
        reactedByMe: Bool,
        customEmojiUri: String? = nil,
        customEmojiUrl: String? = nil,
        customEmojiLocalPath: String? = nil
    ) {
        self.emoji = emoji
        self.count = count
        self.reactedByMe = reactedByMe
        self.customEmojiUri = customEmojiUri
        self.customEmojiUrl = customEmojiUrl
        self.customEmojiLocalPath = customEmojiLocalPath
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        emoji = try c.decode(String.self, forKey: .emoji)
        count = try c.decode(Int.self, forKey: .count)
        reactedByMe = try c.decode(Bool.self, forKey: .reactedByMe)
        customEmojiUri = try c.decodeIfPresent(String.self, forKey: .customEmojiUri)
        customEmojiUrl = try c.decodeIfPresent(String.self, forKey: .customEmojiUrl)
        customEmojiLocalPath = try c.decodeIfPresent(String.self, forKey: .customEmojiLocalPath)
    }
}

struct ContextMenuItem: Codable, Equatable, Identifiable {
    let id: String
    let title: String
    let destructive: Bool
}

struct ScreenPoint: Codable, Equatable {
    let x: Float
    let y: Float
}

struct CanvasInsets: Codable, Equatable {
    let top: Float
    let bottom: Float
    let left: Float
    let right: Float
    let safeTop: Float
    let safeBottom: Float
    let topChromeHeight: Float
    let composerHeight: Float
    let keyboardHeight: Float
    let keyboardAnimationMs: UInt32

    static let `default` = CanvasInsets(
        top: 68, bottom: 76, left: 0, right: 0,
        safeTop: 0, safeBottom: 0, topChromeHeight: 68,
        composerHeight: 76, keyboardHeight: 0, keyboardAnimationMs: 0
    )

    enum CodingKeys: String, CodingKey {
        case top, bottom, left, right
        case safeTop = "safe_top"
        case safeBottom = "safe_bottom"
        case topChromeHeight = "top_chrome_height"
        case composerHeight = "composer_height"
        case keyboardHeight = "keyboard_height"
        case keyboardAnimationMs = "keyboard_animation_ms"
    }
}

struct ReplyBannerModel: Codable, Equatable {
    let messageId: String
    let authorName: String
    let preview: String

    enum CodingKeys: String, CodingKey {
        case messageId = "message_id"
        case authorName = "author_name"
        case preview
    }
}

struct EditingBannerModel: Codable, Equatable {
    let messageId: String
    let originalText: String

    enum CodingKeys: String, CodingKey {
        case messageId = "message_id"
        case originalText = "original_text"
    }
}

struct ComposerAttachmentModel: Codable, Equatable, Identifiable {
    let localPath: String
    let fileName: String
    let mimeType: String
    let isImage: Bool
    let byteSize: UInt64
    let alt: String
    let spoiler: Bool

    var id: String { localPath }

    enum CodingKeys: String, CodingKey {
        case localPath = "local_path"
        case fileName = "file_name"
        case mimeType = "mime_type"
        case isImage = "is_image"
        case byteSize = "byte_size"
        case alt, spoiler
    }

    init(
        localPath: String,
        fileName: String,
        mimeType: String,
        isImage: Bool,
        byteSize: UInt64,
        alt: String = "",
        spoiler: Bool = false
    ) {
        self.localPath = localPath
        self.fileName = fileName
        self.mimeType = mimeType
        self.isImage = isImage
        self.byteSize = byteSize
        self.alt = alt
        self.spoiler = spoiler
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        localPath = try c.decode(String.self, forKey: .localPath)
        fileName = try c.decode(String.self, forKey: .fileName)
        mimeType = try c.decode(String.self, forKey: .mimeType)
        isImage = try c.decodeIfPresent(Bool.self, forKey: .isImage) ?? false
        byteSize = try c.decodeIfPresent(UInt64.self, forKey: .byteSize) ?? 0
        alt = try c.decodeIfPresent(String.self, forKey: .alt) ?? ""
        spoiler = try c.decodeIfPresent(Bool.self, forKey: .spoiler) ?? false
    }
}

struct ComposerSnapshot: Codable, Equatable {
    let placeholder: String
    let enabled: Bool
    let replyTo: ReplyBannerModel?
    let editing: EditingBannerModel?
    let draftText: String
    let draftRevision: UInt64
    let pendingAttachments: [ComposerAttachmentModel]
    let maxChars: Int

    static let `default` = ComposerSnapshot(
        placeholder: "Message #welcome",
        enabled: false,
        replyTo: nil,
        editing: nil,
        draftText: "",
        draftRevision: 0,
        pendingAttachments: [],
        maxChars: 2048
    )

    enum CodingKeys: String, CodingKey {
        case placeholder, enabled, editing
        case replyTo = "reply_to"
        case draftText = "draft_text"
        case draftRevision = "draft_revision"
        case pendingAttachments = "pending_attachments"
        case maxChars = "max_chars"
    }

    init(
        placeholder: String,
        enabled: Bool,
        replyTo: ReplyBannerModel?,
        editing: EditingBannerModel? = nil,
        draftText: String = "",
        draftRevision: UInt64 = 0,
        pendingAttachments: [ComposerAttachmentModel] = [],
        maxChars: Int = 2048
    ) {
        self.placeholder = placeholder
        self.enabled = enabled
        self.replyTo = replyTo
        self.editing = editing
        self.draftText = draftText
        self.draftRevision = draftRevision
        self.pendingAttachments = pendingAttachments
        self.maxChars = maxChars
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        placeholder = try c.decode(String.self, forKey: .placeholder)
        enabled = try c.decode(Bool.self, forKey: .enabled)
        replyTo = try c.decodeIfPresent(ReplyBannerModel.self, forKey: .replyTo)
        editing = try c.decodeIfPresent(EditingBannerModel.self, forKey: .editing)
        draftText = try c.decodeIfPresent(String.self, forKey: .draftText) ?? ""
        draftRevision = try c.decodeIfPresent(UInt64.self, forKey: .draftRevision) ?? 0
        pendingAttachments = try c.decodeIfPresent([ComposerAttachmentModel].self, forKey: .pendingAttachments) ?? []
        maxChars = try c.decodeIfPresent(Int.self, forKey: .maxChars) ?? 2048
    }
}

struct ChannelLayoutGroupModel: Codable, Equatable {
    let categoryRkey: String?
    let channelIds: [String]

    enum CodingKeys: String, CodingKey {
        case categoryRkey = "category_rkey"
        case channelIds = "channel_ids"
    }
}

struct SpaceCategoryModel: Codable, Equatable, Identifiable {
    var id: String { rkey }
    let rkey: String
    let name: String
    let position: Int

    init(rkey: String, name: String, position: Int = 0) {
        self.rkey = rkey
        self.name = name
        self.position = position
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        rkey = try c.decode(String.self, forKey: .rkey)
        name = try c.decodeIfPresent(String.self, forKey: .name) ?? ""
        position = try c.decodeIfPresent(Int.self, forKey: .position) ?? 0
    }
}

struct SpaceInvitationModel: Codable, Equatable, Identifiable {
    var id: String { code }
    let code: String
    let url: String
    let createdBy: String
    let active: Bool
    let createdAt: String
    let expiresAt: String?
    let uses: Int
    let maxUses: Int?
    let skipApproval: Bool

    enum CodingKeys: String, CodingKey {
        case code, url, active, uses
        case createdBy = "created_by"
        case createdAt = "created_at"
        case expiresAt = "expires_at"
        case maxUses = "max_uses"
        case skipApproval = "skip_approval"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        code = try c.decode(String.self, forKey: .code)
        url = try c.decodeIfPresent(String.self, forKey: .url) ?? ""
        createdBy = try c.decodeIfPresent(String.self, forKey: .createdBy) ?? ""
        active = try c.decodeIfPresent(Bool.self, forKey: .active) ?? true
        createdAt = try c.decodeIfPresent(String.self, forKey: .createdAt) ?? ""
        expiresAt = try c.decodeIfPresent(String.self, forKey: .expiresAt)
        uses = try c.decodeIfPresent(Int.self, forKey: .uses) ?? 0
        maxUses = try c.decodeIfPresent(Int.self, forKey: .maxUses)
        skipApproval = try c.decodeIfPresent(Bool.self, forKey: .skipApproval) ?? false
    }
}

struct SpaceRoleModel: Codable, Equatable, Identifiable {
    var id: String { rkey }
    let rkey: String
    let name: String
    let color: String?
    let permissions: [String]
    let position: Int
    let hoisted: Bool
    let mentionable: Bool
    let protected: Bool
    let isDefault: Bool
    let memberCount: Int

    enum CodingKeys: String, CodingKey {
        case rkey, name, color, permissions, position, hoisted, mentionable, protected
        case isDefault = "is_default"
        case memberCount = "member_count"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        rkey = try c.decode(String.self, forKey: .rkey)
        name = try c.decodeIfPresent(String.self, forKey: .name) ?? ""
        color = try c.decodeIfPresent(String.self, forKey: .color)
        permissions = try c.decodeIfPresent([String].self, forKey: .permissions) ?? []
        position = try c.decodeIfPresent(Int.self, forKey: .position) ?? 0
        hoisted = try c.decodeIfPresent(Bool.self, forKey: .hoisted) ?? false
        mentionable = try c.decodeIfPresent(Bool.self, forKey: .mentionable) ?? false
        protected = try c.decodeIfPresent(Bool.self, forKey: .protected) ?? false
        isDefault = try c.decodeIfPresent(Bool.self, forKey: .isDefault) ?? false
        memberCount = try c.decodeIfPresent(Int.self, forKey: .memberCount) ?? 0
    }
}

struct BannedMemberModel: Codable, Equatable, Identifiable {
    var id: String { did }
    let did: String
    let handle: String
    let displayName: String
    let avatarUrl: String?
    let reason: String?
    let bannedBy: String
    let bannedAt: String

    enum CodingKeys: String, CodingKey {
        case did, handle, reason
        case displayName = "display_name"
        case avatarUrl = "avatar_url"
        case bannedBy = "banned_by"
        case bannedAt = "banned_at"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        did = try c.decode(String.self, forKey: .did)
        handle = try c.decodeIfPresent(String.self, forKey: .handle) ?? ""
        displayName = try c.decodeIfPresent(String.self, forKey: .displayName) ?? ""
        avatarUrl = try c.decodeIfPresent(String.self, forKey: .avatarUrl)
        reason = try c.decodeIfPresent(String.self, forKey: .reason)
        bannedBy = try c.decodeIfPresent(String.self, forKey: .bannedBy) ?? ""
        bannedAt = try c.decodeIfPresent(String.self, forKey: .bannedAt) ?? ""
    }
}

struct ModerationLogEntryModel: Codable, Equatable, Identifiable {
    var id: String { rkey }
    let rkey: String
    let action: String
    let subjectDid: String
    let subjectName: String
    let reason: String?
    let createdBy: String
    let createdAt: String

    enum CodingKeys: String, CodingKey {
        case rkey, action, reason
        case subjectDid = "subject_did"
        case subjectName = "subject_name"
        case createdBy = "created_by"
        case createdAt = "created_at"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        rkey = try c.decode(String.self, forKey: .rkey)
        action = try c.decodeIfPresent(String.self, forKey: .action) ?? ""
        subjectDid = try c.decodeIfPresent(String.self, forKey: .subjectDid) ?? ""
        subjectName = try c.decodeIfPresent(String.self, forKey: .subjectName) ?? ""
        reason = try c.decodeIfPresent(String.self, forKey: .reason)
        createdBy = try c.decodeIfPresent(String.self, forKey: .createdBy) ?? ""
        createdAt = try c.decodeIfPresent(String.self, forKey: .createdAt) ?? ""
    }
}

struct JoinApplicationModel: Codable, Equatable, Identifiable {
    var id: String { did }
    let did: String
    let handle: String
    let displayName: String
    let avatarUrl: String?
    let createdAt: String
    let dismissed: Bool

    enum CodingKeys: String, CodingKey {
        case did, handle, dismissed
        case displayName = "display_name"
        case avatarUrl = "avatar_url"
        case createdAt = "created_at"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        did = try c.decode(String.self, forKey: .did)
        handle = try c.decodeIfPresent(String.self, forKey: .handle) ?? ""
        displayName = try c.decodeIfPresent(String.self, forKey: .displayName) ?? ""
        avatarUrl = try c.decodeIfPresent(String.self, forKey: .avatarUrl)
        createdAt = try c.decodeIfPresent(String.self, forKey: .createdAt) ?? ""
        dismissed = try c.decodeIfPresent(Bool.self, forKey: .dismissed) ?? false
    }
}

struct SpaceAdminPermissionsModel: Codable, Equatable {
    let canManageSpace: Bool
    let canCreateChannel: Bool
    let canUpdateChannel: Bool
    let canDeleteChannel: Bool
    let canManageCategories: Bool
    let canManageInvites: Bool
    let canKick: Bool
    let canBan: Bool
    let canUnban: Bool
    let canViewModLog: Bool
    let canManageRoles: Bool
    let canManageApplications: Bool

    enum CodingKeys: String, CodingKey {
        case canManageSpace = "can_manage_space"
        case canCreateChannel = "can_create_channel"
        case canUpdateChannel = "can_update_channel"
        case canDeleteChannel = "can_delete_channel"
        case canManageCategories = "can_manage_categories"
        case canManageInvites = "can_manage_invites"
        case canKick = "can_kick"
        case canBan = "can_ban"
        case canUnban = "can_unban"
        case canViewModLog = "can_view_mod_log"
        case canManageRoles = "can_manage_roles"
        case canManageApplications = "can_manage_applications"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        canManageSpace = try c.decodeIfPresent(Bool.self, forKey: .canManageSpace) ?? false
        canCreateChannel = try c.decodeIfPresent(Bool.self, forKey: .canCreateChannel) ?? false
        canUpdateChannel = try c.decodeIfPresent(Bool.self, forKey: .canUpdateChannel) ?? false
        canDeleteChannel = try c.decodeIfPresent(Bool.self, forKey: .canDeleteChannel) ?? false
        canManageCategories = try c.decodeIfPresent(Bool.self, forKey: .canManageCategories) ?? false
        canManageInvites = try c.decodeIfPresent(Bool.self, forKey: .canManageInvites) ?? false
        canKick = try c.decodeIfPresent(Bool.self, forKey: .canKick) ?? false
        canBan = try c.decodeIfPresent(Bool.self, forKey: .canBan) ?? false
        canUnban = try c.decodeIfPresent(Bool.self, forKey: .canUnban) ?? false
        canViewModLog = try c.decodeIfPresent(Bool.self, forKey: .canViewModLog) ?? false
        canManageRoles = try c.decodeIfPresent(Bool.self, forKey: .canManageRoles) ?? false
        canManageApplications = try c.decodeIfPresent(Bool.self, forKey: .canManageApplications) ?? false
    }

    init() {
        canManageSpace = false
        canCreateChannel = false
        canUpdateChannel = false
        canDeleteChannel = false
        canManageCategories = false
        canManageInvites = false
        canKick = false
        canBan = false
        canUnban = false
        canViewModLog = false
        canManageRoles = false
        canManageApplications = false
    }
}

enum SheetPayload: Codable, Equatable {
    case messageDetail(
        messageId: String,
        authorName: String,
        authorHandle: String,
        authorAvatarUrl: String?,
        authorAvatarLocalPath: String?,
        timestamp: String,
        body: String,
        threadReplyCount: Int,
        threadId: String?,
        reactions: [ReactionModel],
        bridgedSource: String?,
        isMine: Bool,
        edited: Bool
    )
    case channelInfo(
        spaceName: String,
        channelName: String,
        topic: String,
        memberCount: Int,
        connectionLabel: String,
        thread: ThreadSummaryModel?,
        isMuted: Bool
    )
    case accountProfile(
        displayName: String,
        handle: String,
        did: String,
        avatarUrl: String?,
        avatarLocalPath: String?,
        description: String,
        pronouns: String,
        accentColor: String?,
        bannerColor: String?,
        syncBluesky: Bool,
        onlineState: String,
        statusText: String,
        statusEmoji: String,
        canEdit: Bool,
        pdsUrl: String,
        appviewUrl: String,
        authMethodLabel: String
    )
    case editProfile(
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
        error: String?
    )
    case emojiPack(
        packUri: String,
        ownerDid: String,
        name: String,
        description: String,
        emojis: [CustomEmojiModel],
        focusedEmoji: CustomEmojiModel?,
        isFollowed: Bool,
        isLoading: Bool,
        isUpdating: Bool,
        error: String?,
        webUrl: String?
    )
    case messageReactions(
        messageId: String,
        initialEmoji: String?,
        reactions: [ReactionGroupModel],
        isLoading: Bool
    )
    case userProfile(
        did: String,
        displayName: String,
        handle: String,
        avatarUrl: String?,
        avatarLocalPath: String?,
        description: String,
        pronouns: String,
        accentColor: String?,
        bannerColor: String?,
        onlineState: String,
        statusText: String,
        statusEmoji: String,
        isBot: Bool,
        isLoading: Bool,
        spaceId: String?,
        canKick: Bool,
        canBan: Bool,
        canManageRoles: Bool,
        memberRoles: [String],
        spaceRoles: [SpaceRoleModel]
    )
    case spaceInfo(
        spaceId: String,
        name: String,
        handle: String,
        description: String,
        memberCount: Int,
        iconUrl: String?,
        iconLocalPath: String?,
        bannerUrl: String?,
        bannerLocalPath: String?,
        inviteUrl: String?,
        isCreatingInvite: Bool,
        isLeaving: Bool,
        error: String?,
        canLeave: Bool,
        isMuted: Bool,
        canManageSpace: Bool
    )
    case spaceAdmin(
        spaceId: String,
        name: String,
        description: String,
        requiresApprovalToJoin: Bool,
        linkEmbeds: Bool,
        permissions: SpaceAdminPermissionsModel,
        categories: [SpaceCategoryModel],
        channels: [ChannelSummaryModel],
        invitations: [SpaceInvitationModel],
        roles: [SpaceRoleModel],
        bans: [BannedMemberModel],
        modLog: [ModerationLogEntryModel],
        applications: [JoinApplicationModel],
        isLoading: Bool,
        isBusy: Bool,
        error: String?
    )

    enum CodingKeys: String, CodingKey {
        case type
        case messageId = "message_id"
        case authorName = "author_name"
        case authorHandle = "author_handle"
        case authorAvatarUrl = "author_avatar_url"
        case authorAvatarLocalPath = "author_avatar_local_path"
        case timestamp, body
        case threadReplyCount = "thread_reply_count"
        case threadId = "thread_id"
        case reactions
        case bridgedSource = "bridged_source"
        case isMine = "is_mine"
        case edited
        case spaceName = "space_name"
        case channelName = "channel_name"
        case topic
        case memberCount = "member_count"
        case connectionLabel = "connection_label"
        case thread
        case displayName = "display_name"
        case handle, did, description, pronouns
        case avatarUrl = "avatar_url"
        case avatarLocalPath = "avatar_local_path"
        case accentColor = "accent_color"
        case bannerColor = "banner_color"
        case syncBluesky = "sync_bluesky"
        case onlineState = "online_state"
        case statusText = "status_text"
        case statusEmoji = "status_emoji"
        case canEdit = "can_edit"
        case isSaving = "is_saving"
        case error
        case pdsUrl = "pds_url"
        case appviewUrl = "appview_url"
        case authMethodLabel = "auth_method_label"
        case packUri = "pack_uri"
        case ownerDid = "owner_did"
        case name, emojis
        case focusedEmoji = "focused_emoji"
        case isFollowed = "is_followed"
        case isLoading = "is_loading"
        case isUpdating = "is_updating"
        case webUrl = "web_url"
        case initialEmoji = "initial_emoji"
        case isBot = "is_bot"
        case spaceId = "space_id"
        case iconUrl = "icon_url"
        case iconLocalPath = "icon_local_path"
        case bannerUrl = "banner_url"
        case bannerLocalPath = "banner_local_path"
        case inviteUrl = "invite_url"
        case isCreatingInvite = "is_creating_invite"
        case isLeaving = "is_leaving"
        case canLeave = "can_leave"
        case isMuted = "is_muted"
        case canManageSpace = "can_manage_space"
        case canKick = "can_kick"
        case canBan = "can_ban"
        case canManageRoles = "can_manage_roles"
        case memberRoles = "member_roles"
        case spaceRoles = "space_roles"
        case requiresApprovalToJoin = "requires_approval_to_join"
        case linkEmbeds = "link_embeds"
        case permissions, categories, channels, invitations, roles, bans, applications
        case modLog = "mod_log"
        case isBusy = "is_busy"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        switch try c.decode(String.self, forKey: .type) {
        case "message_detail":
            self = .messageDetail(
                messageId: try c.decode(String.self, forKey: .messageId),
                authorName: try c.decode(String.self, forKey: .authorName),
                authorHandle: try c.decode(String.self, forKey: .authorHandle),
                authorAvatarUrl: try c.decodeIfPresent(String.self, forKey: .authorAvatarUrl),
                authorAvatarLocalPath: try c.decodeIfPresent(String.self, forKey: .authorAvatarLocalPath),
                timestamp: try c.decode(String.self, forKey: .timestamp),
                body: try c.decode(String.self, forKey: .body),
                threadReplyCount: try c.decode(Int.self, forKey: .threadReplyCount),
                threadId: try c.decodeIfPresent(String.self, forKey: .threadId),
                reactions: try c.decode([ReactionModel].self, forKey: .reactions),
                bridgedSource: try c.decodeIfPresent(String.self, forKey: .bridgedSource),
                isMine: try c.decodeIfPresent(Bool.self, forKey: .isMine) ?? false,
                edited: try c.decodeIfPresent(Bool.self, forKey: .edited) ?? false
            )
        case "account_profile":
            self = .accountProfile(
                displayName: try c.decode(String.self, forKey: .displayName),
                handle: try c.decode(String.self, forKey: .handle),
                did: try c.decode(String.self, forKey: .did),
                avatarUrl: try c.decodeIfPresent(String.self, forKey: .avatarUrl),
                avatarLocalPath: try c.decodeIfPresent(String.self, forKey: .avatarLocalPath),
                description: try c.decodeIfPresent(String.self, forKey: .description) ?? "",
                pronouns: try c.decodeIfPresent(String.self, forKey: .pronouns) ?? "",
                accentColor: try c.decodeIfPresent(String.self, forKey: .accentColor),
                bannerColor: try c.decodeIfPresent(String.self, forKey: .bannerColor),
                syncBluesky: try c.decodeIfPresent(Bool.self, forKey: .syncBluesky) ?? false,
                onlineState: try c.decodeIfPresent(String.self, forKey: .onlineState) ?? "online",
                statusText: try c.decodeIfPresent(String.self, forKey: .statusText) ?? "",
                statusEmoji: try c.decodeIfPresent(String.self, forKey: .statusEmoji) ?? "",
                canEdit: try c.decodeIfPresent(Bool.self, forKey: .canEdit) ?? true,
                pdsUrl: try c.decode(String.self, forKey: .pdsUrl),
                appviewUrl: try c.decode(String.self, forKey: .appviewUrl),
                authMethodLabel: try c.decode(String.self, forKey: .authMethodLabel)
            )
        case "edit_profile":
            self = .editProfile(
                displayName: try c.decode(String.self, forKey: .displayName),
                handle: try c.decode(String.self, forKey: .handle),
                description: try c.decodeIfPresent(String.self, forKey: .description) ?? "",
                pronouns: try c.decodeIfPresent(String.self, forKey: .pronouns) ?? "",
                avatarUrl: try c.decodeIfPresent(String.self, forKey: .avatarUrl),
                avatarLocalPath: try c.decodeIfPresent(String.self, forKey: .avatarLocalPath),
                accentColor: try c.decodeIfPresent(String.self, forKey: .accentColor),
                bannerColor: try c.decodeIfPresent(String.self, forKey: .bannerColor),
                syncBluesky: try c.decodeIfPresent(Bool.self, forKey: .syncBluesky) ?? false,
                onlineState: try c.decodeIfPresent(String.self, forKey: .onlineState) ?? "online",
                statusText: try c.decodeIfPresent(String.self, forKey: .statusText) ?? "",
                statusEmoji: try c.decodeIfPresent(String.self, forKey: .statusEmoji) ?? "",
                isSaving: try c.decodeIfPresent(Bool.self, forKey: .isSaving) ?? false,
                error: try c.decodeIfPresent(String.self, forKey: .error)
            )
        case "emoji_pack":
            self = .emojiPack(
                packUri: try c.decode(String.self, forKey: .packUri),
                ownerDid: try c.decode(String.self, forKey: .ownerDid),
                name: try c.decode(String.self, forKey: .name),
                description: try c.decodeIfPresent(String.self, forKey: .description) ?? "",
                emojis: try c.decodeIfPresent([CustomEmojiModel].self, forKey: .emojis) ?? [],
                focusedEmoji: try c.decodeIfPresent(CustomEmojiModel.self, forKey: .focusedEmoji),
                isFollowed: try c.decodeIfPresent(Bool.self, forKey: .isFollowed) ?? false,
                isLoading: try c.decodeIfPresent(Bool.self, forKey: .isLoading) ?? false,
                isUpdating: try c.decodeIfPresent(Bool.self, forKey: .isUpdating) ?? false,
                error: try c.decodeIfPresent(String.self, forKey: .error),
                webUrl: try c.decodeIfPresent(String.self, forKey: .webUrl)
            )
        case "message_reactions":
            self = .messageReactions(
                messageId: try c.decode(String.self, forKey: .messageId),
                initialEmoji: try c.decodeIfPresent(String.self, forKey: .initialEmoji),
                reactions: try c.decodeIfPresent([ReactionGroupModel].self, forKey: .reactions) ?? [],
                isLoading: try c.decodeIfPresent(Bool.self, forKey: .isLoading) ?? false
            )
        case "user_profile":
            self = .userProfile(
                did: try c.decode(String.self, forKey: .did),
                displayName: try c.decode(String.self, forKey: .displayName),
                handle: try c.decode(String.self, forKey: .handle),
                avatarUrl: try c.decodeIfPresent(String.self, forKey: .avatarUrl),
                avatarLocalPath: try c.decodeIfPresent(String.self, forKey: .avatarLocalPath),
                description: try c.decodeIfPresent(String.self, forKey: .description) ?? "",
                pronouns: try c.decodeIfPresent(String.self, forKey: .pronouns) ?? "",
                accentColor: try c.decodeIfPresent(String.self, forKey: .accentColor),
                bannerColor: try c.decodeIfPresent(String.self, forKey: .bannerColor),
                onlineState: try c.decodeIfPresent(String.self, forKey: .onlineState) ?? "offline",
                statusText: try c.decodeIfPresent(String.self, forKey: .statusText) ?? "",
                statusEmoji: try c.decodeIfPresent(String.self, forKey: .statusEmoji) ?? "",
                isBot: try c.decodeIfPresent(Bool.self, forKey: .isBot) ?? false,
                isLoading: try c.decodeIfPresent(Bool.self, forKey: .isLoading) ?? false,
                spaceId: try c.decodeIfPresent(String.self, forKey: .spaceId),
                canKick: try c.decodeIfPresent(Bool.self, forKey: .canKick) ?? false,
                canBan: try c.decodeIfPresent(Bool.self, forKey: .canBan) ?? false,
                canManageRoles: try c.decodeIfPresent(Bool.self, forKey: .canManageRoles) ?? false,
                memberRoles: try c.decodeIfPresent([String].self, forKey: .memberRoles) ?? [],
                spaceRoles: try c.decodeIfPresent([SpaceRoleModel].self, forKey: .spaceRoles) ?? []
            )
        case "space_info":
            self = .spaceInfo(
                spaceId: try c.decode(String.self, forKey: .spaceId),
                name: try c.decode(String.self, forKey: .name),
                handle: try c.decodeIfPresent(String.self, forKey: .handle) ?? "",
                description: try c.decodeIfPresent(String.self, forKey: .description) ?? "",
                memberCount: try c.decodeIfPresent(Int.self, forKey: .memberCount) ?? 0,
                iconUrl: try c.decodeIfPresent(String.self, forKey: .iconUrl),
                iconLocalPath: try c.decodeIfPresent(String.self, forKey: .iconLocalPath),
                bannerUrl: try c.decodeIfPresent(String.self, forKey: .bannerUrl),
                bannerLocalPath: try c.decodeIfPresent(String.self, forKey: .bannerLocalPath),
                inviteUrl: try c.decodeIfPresent(String.self, forKey: .inviteUrl),
                isCreatingInvite: try c.decodeIfPresent(Bool.self, forKey: .isCreatingInvite) ?? false,
                isLeaving: try c.decodeIfPresent(Bool.self, forKey: .isLeaving) ?? false,
                error: try c.decodeIfPresent(String.self, forKey: .error),
                canLeave: try c.decodeIfPresent(Bool.self, forKey: .canLeave) ?? true,
                isMuted: try c.decodeIfPresent(Bool.self, forKey: .isMuted) ?? false,
                canManageSpace: try c.decodeIfPresent(Bool.self, forKey: .canManageSpace) ?? false
            )
        case "space_admin":
            self = .spaceAdmin(
                spaceId: try c.decode(String.self, forKey: .spaceId),
                name: try c.decodeIfPresent(String.self, forKey: .name) ?? "",
                description: try c.decodeIfPresent(String.self, forKey: .description) ?? "",
                requiresApprovalToJoin: try c.decodeIfPresent(Bool.self, forKey: .requiresApprovalToJoin) ?? false,
                linkEmbeds: try c.decodeIfPresent(Bool.self, forKey: .linkEmbeds) ?? true,
                permissions: try c.decodeIfPresent(SpaceAdminPermissionsModel.self, forKey: .permissions) ?? SpaceAdminPermissionsModel(),
                categories: try c.decodeIfPresent([SpaceCategoryModel].self, forKey: .categories) ?? [],
                channels: try c.decodeIfPresent([ChannelSummaryModel].self, forKey: .channels) ?? [],
                invitations: try c.decodeIfPresent([SpaceInvitationModel].self, forKey: .invitations) ?? [],
                roles: try c.decodeIfPresent([SpaceRoleModel].self, forKey: .roles) ?? [],
                bans: try c.decodeIfPresent([BannedMemberModel].self, forKey: .bans) ?? [],
                modLog: try c.decodeIfPresent([ModerationLogEntryModel].self, forKey: .modLog) ?? [],
                applications: try c.decodeIfPresent([JoinApplicationModel].self, forKey: .applications) ?? [],
                isLoading: try c.decodeIfPresent(Bool.self, forKey: .isLoading) ?? false,
                isBusy: try c.decodeIfPresent(Bool.self, forKey: .isBusy) ?? false,
                error: try c.decodeIfPresent(String.self, forKey: .error)
            )
        default:
            self = .channelInfo(
                spaceName: try c.decode(String.self, forKey: .spaceName),
                channelName: try c.decode(String.self, forKey: .channelName),
                topic: try c.decode(String.self, forKey: .topic),
                memberCount: try c.decode(Int.self, forKey: .memberCount),
                connectionLabel: try c.decode(String.self, forKey: .connectionLabel),
                thread: try c.decodeIfPresent(ThreadSummaryModel.self, forKey: .thread),
                isMuted: try c.decodeIfPresent(Bool.self, forKey: .isMuted) ?? false
            )
        }
    }

    func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .messageDetail(messageId, authorName, authorHandle, authorAvatarUrl, authorAvatarLocalPath, timestamp, body, threadReplyCount, threadId, reactions, bridgedSource, isMine, edited):
            try c.encode("message_detail", forKey: .type)
            try c.encode(messageId, forKey: .messageId)
            try c.encode(authorName, forKey: .authorName)
            try c.encode(authorHandle, forKey: .authorHandle)
            try c.encodeIfPresent(authorAvatarUrl, forKey: .authorAvatarUrl)
            try c.encodeIfPresent(authorAvatarLocalPath, forKey: .authorAvatarLocalPath)
            try c.encode(timestamp, forKey: .timestamp)
            try c.encode(body, forKey: .body)
            try c.encode(threadReplyCount, forKey: .threadReplyCount)
            try c.encodeIfPresent(threadId, forKey: .threadId)
            try c.encode(reactions, forKey: .reactions)
            try c.encodeIfPresent(bridgedSource, forKey: .bridgedSource)
            try c.encode(isMine, forKey: .isMine)
            try c.encode(edited, forKey: .edited)
        case let .channelInfo(spaceName, channelName, topic, memberCount, connectionLabel, thread, isMuted):
            try c.encode("channel_info", forKey: .type)
            try c.encode(spaceName, forKey: .spaceName)
            try c.encode(channelName, forKey: .channelName)
            try c.encode(topic, forKey: .topic)
            try c.encode(memberCount, forKey: .memberCount)
            try c.encode(connectionLabel, forKey: .connectionLabel)
            try c.encodeIfPresent(thread, forKey: .thread)
            try c.encode(isMuted, forKey: .isMuted)
        case let .accountProfile(displayName, handle, did, avatarUrl, avatarLocalPath, description, pronouns, accentColor, bannerColor, syncBluesky, onlineState, statusText, statusEmoji, canEdit, pdsUrl, appviewUrl, authMethodLabel):
            try c.encode("account_profile", forKey: .type)
            try c.encode(displayName, forKey: .displayName)
            try c.encode(handle, forKey: .handle)
            try c.encode(did, forKey: .did)
            try c.encodeIfPresent(avatarUrl, forKey: .avatarUrl)
            try c.encodeIfPresent(avatarLocalPath, forKey: .avatarLocalPath)
            try c.encode(description, forKey: .description)
            try c.encode(pronouns, forKey: .pronouns)
            try c.encodeIfPresent(accentColor, forKey: .accentColor)
            try c.encodeIfPresent(bannerColor, forKey: .bannerColor)
            try c.encode(syncBluesky, forKey: .syncBluesky)
            try c.encode(onlineState, forKey: .onlineState)
            try c.encode(statusText, forKey: .statusText)
            try c.encode(statusEmoji, forKey: .statusEmoji)
            try c.encode(canEdit, forKey: .canEdit)
            try c.encode(pdsUrl, forKey: .pdsUrl)
            try c.encode(appviewUrl, forKey: .appviewUrl)
            try c.encode(authMethodLabel, forKey: .authMethodLabel)
        case let .editProfile(displayName, handle, description, pronouns, avatarUrl, avatarLocalPath, accentColor, bannerColor, syncBluesky, onlineState, statusText, statusEmoji, isSaving, error):
            try c.encode("edit_profile", forKey: .type)
            try c.encode(displayName, forKey: .displayName)
            try c.encode(handle, forKey: .handle)
            try c.encode(description, forKey: .description)
            try c.encode(pronouns, forKey: .pronouns)
            try c.encodeIfPresent(avatarUrl, forKey: .avatarUrl)
            try c.encodeIfPresent(avatarLocalPath, forKey: .avatarLocalPath)
            try c.encodeIfPresent(accentColor, forKey: .accentColor)
            try c.encodeIfPresent(bannerColor, forKey: .bannerColor)
            try c.encode(syncBluesky, forKey: .syncBluesky)
            try c.encode(onlineState, forKey: .onlineState)
            try c.encode(statusText, forKey: .statusText)
            try c.encode(statusEmoji, forKey: .statusEmoji)
            try c.encode(isSaving, forKey: .isSaving)
            try c.encodeIfPresent(error, forKey: .error)
        case let .emojiPack(packUri, ownerDid, name, description, emojis, focusedEmoji, isFollowed, isLoading, isUpdating, error, webUrl):
            try c.encode("emoji_pack", forKey: .type)
            try c.encode(packUri, forKey: .packUri)
            try c.encode(ownerDid, forKey: .ownerDid)
            try c.encode(name, forKey: .name)
            try c.encode(description, forKey: .description)
            try c.encode(emojis, forKey: .emojis)
            try c.encodeIfPresent(focusedEmoji, forKey: .focusedEmoji)
            try c.encode(isFollowed, forKey: .isFollowed)
            try c.encode(isLoading, forKey: .isLoading)
            try c.encode(isUpdating, forKey: .isUpdating)
            try c.encodeIfPresent(error, forKey: .error)
            try c.encodeIfPresent(webUrl, forKey: .webUrl)
        case let .messageReactions(messageId, initialEmoji, reactions, isLoading):
            try c.encode("message_reactions", forKey: .type)
            try c.encode(messageId, forKey: .messageId)
            try c.encodeIfPresent(initialEmoji, forKey: .initialEmoji)
            try c.encode(reactions, forKey: .reactions)
            try c.encode(isLoading, forKey: .isLoading)
        case let .userProfile(did, displayName, handle, avatarUrl, avatarLocalPath, description, pronouns, accentColor, bannerColor, onlineState, statusText, statusEmoji, isBot, isLoading, spaceId, canKick, canBan, canManageRoles, memberRoles, spaceRoles):
            try c.encode("user_profile", forKey: .type)
            try c.encode(did, forKey: .did)
            try c.encode(displayName, forKey: .displayName)
            try c.encode(handle, forKey: .handle)
            try c.encodeIfPresent(avatarUrl, forKey: .avatarUrl)
            try c.encodeIfPresent(avatarLocalPath, forKey: .avatarLocalPath)
            try c.encode(description, forKey: .description)
            try c.encode(pronouns, forKey: .pronouns)
            try c.encodeIfPresent(accentColor, forKey: .accentColor)
            try c.encodeIfPresent(bannerColor, forKey: .bannerColor)
            try c.encode(onlineState, forKey: .onlineState)
            try c.encode(statusText, forKey: .statusText)
            try c.encode(statusEmoji, forKey: .statusEmoji)
            try c.encode(isBot, forKey: .isBot)
            try c.encode(isLoading, forKey: .isLoading)
            try c.encodeIfPresent(spaceId, forKey: .spaceId)
            try c.encode(canKick, forKey: .canKick)
            try c.encode(canBan, forKey: .canBan)
            try c.encode(canManageRoles, forKey: .canManageRoles)
            try c.encode(memberRoles, forKey: .memberRoles)
            try c.encode(spaceRoles, forKey: .spaceRoles)
        case let .spaceInfo(spaceId, name, handle, description, memberCount, iconUrl, iconLocalPath, bannerUrl, bannerLocalPath, inviteUrl, isCreatingInvite, isLeaving, error, canLeave, isMuted, canManageSpace):
            try c.encode("space_info", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(name, forKey: .name)
            try c.encode(handle, forKey: .handle)
            try c.encode(description, forKey: .description)
            try c.encode(memberCount, forKey: .memberCount)
            try c.encodeIfPresent(iconUrl, forKey: .iconUrl)
            try c.encodeIfPresent(iconLocalPath, forKey: .iconLocalPath)
            try c.encodeIfPresent(bannerUrl, forKey: .bannerUrl)
            try c.encodeIfPresent(bannerLocalPath, forKey: .bannerLocalPath)
            try c.encodeIfPresent(inviteUrl, forKey: .inviteUrl)
            try c.encode(isCreatingInvite, forKey: .isCreatingInvite)
            try c.encode(isLeaving, forKey: .isLeaving)
            try c.encodeIfPresent(error, forKey: .error)
            try c.encode(canLeave, forKey: .canLeave)
            try c.encode(isMuted, forKey: .isMuted)
            try c.encode(canManageSpace, forKey: .canManageSpace)
        case let .spaceAdmin(spaceId, name, description, requiresApprovalToJoin, linkEmbeds, permissions, categories, channels, invitations, roles, bans, modLog, applications, isLoading, isBusy, error):
            try c.encode("space_admin", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(name, forKey: .name)
            try c.encode(description, forKey: .description)
            try c.encode(requiresApprovalToJoin, forKey: .requiresApprovalToJoin)
            try c.encode(linkEmbeds, forKey: .linkEmbeds)
            try c.encode(permissions, forKey: .permissions)
            try c.encode(categories, forKey: .categories)
            try c.encode(channels, forKey: .channels)
            try c.encode(invitations, forKey: .invitations)
            try c.encode(roles, forKey: .roles)
            try c.encode(bans, forKey: .bans)
            try c.encode(modLog, forKey: .modLog)
            try c.encode(applications, forKey: .applications)
            try c.encode(isLoading, forKey: .isLoading)
            try c.encode(isBusy, forKey: .isBusy)
            try c.encodeIfPresent(error, forKey: .error)
        }
    }
}

struct ActiveSheetSnapshot: Codable, Equatable, Identifiable {
    let id: String
    let detent: SheetDetent
    let payload: SheetPayload
}

struct ThreadSummaryModel: Codable, Identifiable, Equatable {
    let id: String
    let channelId: String
    let spaceId: String
    let name: String
    let anchorMessageId: String?
    let messageCount: Int
    let isClosed: Bool
    let isLocked: Bool
    let canPost: Bool
    let canClose: Bool
    let canLock: Bool
    let canDelete: Bool
    let following: Bool
    let hasUnread: Bool

    enum CodingKeys: String, CodingKey {
        case id, name, following
        case channelId = "channel_id"
        case spaceId = "space_id"
        case anchorMessageId = "anchor_message_id"
        case messageCount = "message_count"
        case isClosed = "is_closed"
        case isLocked = "is_locked"
        case canPost = "can_post"
        case canClose = "can_close"
        case canLock = "can_lock"
        case canDelete = "can_delete"
        case hasUnread = "has_unread"
    }

    init(
        id: String,
        channelId: String,
        spaceId: String,
        name: String,
        anchorMessageId: String? = nil,
        messageCount: Int = 0,
        isClosed: Bool = false,
        isLocked: Bool = false,
        canPost: Bool = true,
        canClose: Bool = false,
        canLock: Bool = false,
        canDelete: Bool = false,
        following: Bool = false,
        hasUnread: Bool = false
    ) {
        self.id = id
        self.channelId = channelId
        self.spaceId = spaceId
        self.name = name
        self.anchorMessageId = anchorMessageId
        self.messageCount = messageCount
        self.isClosed = isClosed
        self.isLocked = isLocked
        self.canPost = canPost
        self.canClose = canClose
        self.canLock = canLock
        self.canDelete = canDelete
        self.following = following
        self.hasUnread = hasUnread
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        channelId = try c.decode(String.self, forKey: .channelId)
        spaceId = try c.decode(String.self, forKey: .spaceId)
        name = try c.decode(String.self, forKey: .name)
        anchorMessageId = try c.decodeIfPresent(String.self, forKey: .anchorMessageId)
        messageCount = try c.decodeIfPresent(Int.self, forKey: .messageCount) ?? 0
        isClosed = try c.decodeIfPresent(Bool.self, forKey: .isClosed) ?? false
        isLocked = try c.decodeIfPresent(Bool.self, forKey: .isLocked) ?? false
        canPost = try c.decodeIfPresent(Bool.self, forKey: .canPost) ?? true
        canClose = try c.decodeIfPresent(Bool.self, forKey: .canClose) ?? false
        canLock = try c.decodeIfPresent(Bool.self, forKey: .canLock) ?? false
        canDelete = try c.decodeIfPresent(Bool.self, forKey: .canDelete) ?? false
        following = try c.decodeIfPresent(Bool.self, forKey: .following) ?? false
        hasUnread = try c.decodeIfPresent(Bool.self, forKey: .hasUnread) ?? false
    }
}

struct RichTextSpanModel: Codable, Equatable {
    let byteStart: Int
    let byteEnd: Int
    let bold: Bool
    let italic: Bool
    let underline: Bool
    let strikethrough: Bool
    let code: Bool
    let spoiler: Bool
    let linkUrl: String?
    let mentionKind: String?
    let timeLabel: String?
    let customEmojiUrl: String?
    let customEmojiLocalPath: String?
    let customEmojiName: String?

    enum CodingKeys: String, CodingKey {
        case byteStart = "byte_start"
        case byteEnd = "byte_end"
        case bold, italic, underline, strikethrough, code, spoiler
        case linkUrl = "link_url"
        case mentionKind = "mention_kind"
        case timeLabel = "time_label"
        case customEmojiUrl = "custom_emoji_url"
        case customEmojiLocalPath = "custom_emoji_local_path"
        case customEmojiName = "custom_emoji_name"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        byteStart = try c.decodeIfPresent(Int.self, forKey: .byteStart) ?? 0
        byteEnd = try c.decodeIfPresent(Int.self, forKey: .byteEnd) ?? 0
        bold = try c.decodeIfPresent(Bool.self, forKey: .bold) ?? false
        italic = try c.decodeIfPresent(Bool.self, forKey: .italic) ?? false
        underline = try c.decodeIfPresent(Bool.self, forKey: .underline) ?? false
        strikethrough = try c.decodeIfPresent(Bool.self, forKey: .strikethrough) ?? false
        code = try c.decodeIfPresent(Bool.self, forKey: .code) ?? false
        spoiler = try c.decodeIfPresent(Bool.self, forKey: .spoiler) ?? false
        linkUrl = try c.decodeIfPresent(String.self, forKey: .linkUrl)
        mentionKind = try c.decodeIfPresent(String.self, forKey: .mentionKind)
        timeLabel = try c.decodeIfPresent(String.self, forKey: .timeLabel)
        customEmojiUrl = try c.decodeIfPresent(String.self, forKey: .customEmojiUrl)
        customEmojiLocalPath = try c.decodeIfPresent(String.self, forKey: .customEmojiLocalPath)
        customEmojiName = try c.decodeIfPresent(String.self, forKey: .customEmojiName)
    }
}

struct NotificationItemModel: Codable, Equatable, Identifiable {
    let id: String
    let kind: String
    let authorDid: String
    let authorName: String
    let authorHandle: String
    let authorAvatarUrl: String?
    let authorAvatarLocalPath: String?
    let spaceId: String
    let spaceName: String
    let channelId: String
    let channelName: String
    let threadId: String?
    let threadName: String?
    let messageId: String?
    let preview: String
    let richSpans: [RichTextSpanModel]
    let mentionRole: String?
    let timestamp: String
    let indexedAt: String
    let isUnread: Bool

    enum CodingKeys: String, CodingKey {
        case id, kind, preview, timestamp
        case authorDid = "author_did"
        case authorName = "author_name"
        case authorHandle = "author_handle"
        case authorAvatarUrl = "author_avatar_url"
        case authorAvatarLocalPath = "author_avatar_local_path"
        case spaceId = "space_id"
        case spaceName = "space_name"
        case channelId = "channel_id"
        case channelName = "channel_name"
        case threadId = "thread_id"
        case threadName = "thread_name"
        case messageId = "message_id"
        case richSpans = "rich_spans"
        case mentionRole = "mention_role"
        case indexedAt = "indexed_at"
        case isUnread = "is_unread"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        kind = try c.decodeIfPresent(String.self, forKey: .kind) ?? ""
        authorDid = try c.decodeIfPresent(String.self, forKey: .authorDid) ?? ""
        authorName = try c.decodeIfPresent(String.self, forKey: .authorName) ?? ""
        authorHandle = try c.decodeIfPresent(String.self, forKey: .authorHandle) ?? ""
        authorAvatarUrl = try c.decodeIfPresent(String.self, forKey: .authorAvatarUrl)
        authorAvatarLocalPath = try c.decodeIfPresent(String.self, forKey: .authorAvatarLocalPath)
        spaceId = try c.decodeIfPresent(String.self, forKey: .spaceId) ?? ""
        spaceName = try c.decodeIfPresent(String.self, forKey: .spaceName) ?? ""
        channelId = try c.decodeIfPresent(String.self, forKey: .channelId) ?? ""
        channelName = try c.decodeIfPresent(String.self, forKey: .channelName) ?? ""
        threadId = try c.decodeIfPresent(String.self, forKey: .threadId)
        threadName = try c.decodeIfPresent(String.self, forKey: .threadName)
        messageId = try c.decodeIfPresent(String.self, forKey: .messageId)
        preview = try c.decodeIfPresent(String.self, forKey: .preview) ?? ""
        richSpans = try c.decodeIfPresent([RichTextSpanModel].self, forKey: .richSpans) ?? []
        mentionRole = try c.decodeIfPresent(String.self, forKey: .mentionRole)
        timestamp = try c.decodeIfPresent(String.self, forKey: .timestamp) ?? ""
        indexedAt = try c.decodeIfPresent(String.self, forKey: .indexedAt) ?? ""
        isUnread = try c.decodeIfPresent(Bool.self, forKey: .isUnread) ?? false
    }
}

struct ViewSnapshot: Codable, Equatable {
    let version: UInt64
    let scrollToBottomSeq: UInt64
    let auth: AuthSnapshot
    let spaces: [SpaceSummaryModel]
    let channels: [ChannelSummaryModel]
    let threads: [ThreadSummaryModel]
    let activeThread: ThreadSummaryModel?
    let activeParentChannelId: String?
    let activeParentChannelName: String?
    let members: [MemberSummaryModel]
    let customEmojis: [CustomEmojiModel]
    let emojiPacks: [EmojiPackModel]
    let activeSpaceId: String
    let activeChannelId: String
    let spaceName: String
    let channelName: String
    let channelTopic: String
    let unreadCount: Int
    let isDark: Bool
    let isLoadingMessages: Bool
    let hasMoreMembers: Bool
    let isLoadingMoreMembers: Bool
    let hasMoreThreads: Bool
    let isLoadingMoreThreads: Bool
    let typingUsers: [String]
    let frequentReactions: [String]
    let animateGifs: Bool
    let notifications: [NotificationItemModel]
    let unreadNotifications: Int
    let hasMoreNotifications: Bool
    let isLoadingNotifications: Bool
    let feedBanner: String?
    let connectionStatus: ConnectionStatus
    let composer: ComposerSnapshot
    let activeSheet: ActiveSheetSnapshot?
    let canvasInsets: CanvasInsets

    static let `default` = ViewSnapshot(
        version: 0,
        scrollToBottomSeq: 0,
        auth: .default,
        spaces: [],
        channels: [],
        threads: [],
        activeThread: nil,
        activeParentChannelId: nil,
        activeParentChannelName: nil,
        members: [],
        customEmojis: [],
        emojiPacks: [],
        activeSpaceId: "",
        activeChannelId: "",
        spaceName: "Cola",
        channelName: "welcome",
        channelTopic: "",
        unreadCount: 0,
        isDark: true,
        isLoadingMessages: false,
        hasMoreMembers: false,
        isLoadingMoreMembers: false,
        hasMoreThreads: false,
        isLoadingMoreThreads: false,
        typingUsers: [],
        frequentReactions: [],
        animateGifs: true,
        notifications: [],
        unreadNotifications: 0,
        hasMoreNotifications: false,
        isLoadingNotifications: false,
        feedBanner: nil,
        connectionStatus: .offline,
        composer: .default,
        activeSheet: nil,
        canvasInsets: .default
    )

    enum CodingKeys: String, CodingKey {
        case version, auth, spaces, channels, threads, members, composer
        case activeThread = "active_thread"
        case activeParentChannelId = "active_parent_channel_id"
        case activeParentChannelName = "active_parent_channel_name"
        case customEmojis = "custom_emojis"
        case emojiPacks = "emoji_packs"
        case scrollToBottomSeq = "scroll_to_bottom_seq"
        case activeSpaceId = "active_space_id"
        case activeChannelId = "active_channel_id"
        case spaceName = "space_name"
        case channelName = "channel_name"
        case channelTopic = "channel_topic"
        case unreadCount = "unread_count"
        case isDark = "is_dark"
        case isLoadingMessages = "is_loading_messages"
        case hasMoreMembers = "has_more_members"
        case isLoadingMoreMembers = "is_loading_more_members"
        case hasMoreThreads = "has_more_threads"
        case isLoadingMoreThreads = "is_loading_more_threads"
        case typingUsers = "typing_users"
        case frequentReactions = "frequent_reactions"
        case animateGifs = "animate_gifs"
        case notifications
        case unreadNotifications = "unread_notifications"
        case hasMoreNotifications = "has_more_notifications"
        case isLoadingNotifications = "is_loading_notifications"
        case feedBanner = "feed_banner"
        case connectionStatus = "connection_status"
        case activeSheet = "active_sheet"
        case canvasInsets = "canvas_insets"
    }

    init(
        version: UInt64,
        scrollToBottomSeq: UInt64,
        auth: AuthSnapshot,
        spaces: [SpaceSummaryModel],
        channels: [ChannelSummaryModel],
        threads: [ThreadSummaryModel] = [],
        activeThread: ThreadSummaryModel? = nil,
        activeParentChannelId: String? = nil,
        activeParentChannelName: String? = nil,
        members: [MemberSummaryModel] = [],
        customEmojis: [CustomEmojiModel] = [],
        emojiPacks: [EmojiPackModel] = [],
        activeSpaceId: String,
        activeChannelId: String,
        spaceName: String,
        channelName: String,
        channelTopic: String,
        unreadCount: Int,
        isDark: Bool,
        isLoadingMessages: Bool,
        hasMoreMembers: Bool = false,
        isLoadingMoreMembers: Bool = false,
        hasMoreThreads: Bool = false,
        isLoadingMoreThreads: Bool = false,
        typingUsers: [String] = [],
        frequentReactions: [String] = [],
        animateGifs: Bool = true,
        notifications: [NotificationItemModel] = [],
        unreadNotifications: Int = 0,
        hasMoreNotifications: Bool = false,
        isLoadingNotifications: Bool = false,
        feedBanner: String?,
        connectionStatus: ConnectionStatus,
        composer: ComposerSnapshot,
        activeSheet: ActiveSheetSnapshot?,
        canvasInsets: CanvasInsets
    ) {
        self.version = version
        self.scrollToBottomSeq = scrollToBottomSeq
        self.auth = auth
        self.spaces = spaces
        self.channels = channels
        self.threads = threads
        self.activeThread = activeThread
        self.activeParentChannelId = activeParentChannelId
        self.activeParentChannelName = activeParentChannelName
        self.members = members
        self.customEmojis = customEmojis
        self.emojiPacks = emojiPacks
        self.activeSpaceId = activeSpaceId
        self.activeChannelId = activeChannelId
        self.spaceName = spaceName
        self.channelName = channelName
        self.channelTopic = channelTopic
        self.unreadCount = unreadCount
        self.isDark = isDark
        self.isLoadingMessages = isLoadingMessages
        self.hasMoreMembers = hasMoreMembers
        self.isLoadingMoreMembers = isLoadingMoreMembers
        self.hasMoreThreads = hasMoreThreads
        self.isLoadingMoreThreads = isLoadingMoreThreads
        self.typingUsers = typingUsers
        self.frequentReactions = frequentReactions
        self.animateGifs = animateGifs
        self.notifications = notifications
        self.unreadNotifications = unreadNotifications
        self.hasMoreNotifications = hasMoreNotifications
        self.isLoadingNotifications = isLoadingNotifications
        self.feedBanner = feedBanner
        self.connectionStatus = connectionStatus
        self.composer = composer
        self.activeSheet = activeSheet
        self.canvasInsets = canvasInsets
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        version = try c.decode(UInt64.self, forKey: .version)
        scrollToBottomSeq = try c.decode(UInt64.self, forKey: .scrollToBottomSeq)
        auth = try c.decode(AuthSnapshot.self, forKey: .auth)
        spaces = try c.decode([SpaceSummaryModel].self, forKey: .spaces)
        channels = try c.decode([ChannelSummaryModel].self, forKey: .channels)
        threads = try c.decodeIfPresent([ThreadSummaryModel].self, forKey: .threads) ?? []
        activeThread = try c.decodeIfPresent(ThreadSummaryModel.self, forKey: .activeThread)
        activeParentChannelId = try c.decodeIfPresent(String.self, forKey: .activeParentChannelId)
        activeParentChannelName = try c.decodeIfPresent(String.self, forKey: .activeParentChannelName)
        members = try c.decodeIfPresent([MemberSummaryModel].self, forKey: .members) ?? []
        customEmojis = try c.decodeIfPresent([CustomEmojiModel].self, forKey: .customEmojis) ?? []
        emojiPacks = try c.decodeIfPresent([EmojiPackModel].self, forKey: .emojiPacks) ?? []
        activeSpaceId = try c.decode(String.self, forKey: .activeSpaceId)
        activeChannelId = try c.decode(String.self, forKey: .activeChannelId)
        spaceName = try c.decode(String.self, forKey: .spaceName)
        channelName = try c.decode(String.self, forKey: .channelName)
        channelTopic = try c.decode(String.self, forKey: .channelTopic)
        unreadCount = try c.decode(Int.self, forKey: .unreadCount)
        isDark = try c.decode(Bool.self, forKey: .isDark)
        isLoadingMessages = try c.decode(Bool.self, forKey: .isLoadingMessages)
        hasMoreMembers = try c.decodeIfPresent(Bool.self, forKey: .hasMoreMembers) ?? false
        isLoadingMoreMembers = try c.decodeIfPresent(Bool.self, forKey: .isLoadingMoreMembers) ?? false
        hasMoreThreads = try c.decodeIfPresent(Bool.self, forKey: .hasMoreThreads) ?? false
        isLoadingMoreThreads = try c.decodeIfPresent(Bool.self, forKey: .isLoadingMoreThreads) ?? false
        typingUsers = try c.decodeIfPresent([String].self, forKey: .typingUsers) ?? []
        frequentReactions = try c.decodeIfPresent([String].self, forKey: .frequentReactions) ?? []
        animateGifs = try c.decodeIfPresent(Bool.self, forKey: .animateGifs) ?? true
        notifications = try c.decodeIfPresent([NotificationItemModel].self, forKey: .notifications) ?? []
        unreadNotifications = try c.decodeIfPresent(Int.self, forKey: .unreadNotifications) ?? 0
        hasMoreNotifications = try c.decodeIfPresent(Bool.self, forKey: .hasMoreNotifications) ?? false
        isLoadingNotifications = try c.decodeIfPresent(Bool.self, forKey: .isLoadingNotifications) ?? false
        feedBanner = try c.decodeIfPresent(String.self, forKey: .feedBanner)
        connectionStatus = try c.decode(ConnectionStatus.self, forKey: .connectionStatus)
        composer = try c.decode(ComposerSnapshot.self, forKey: .composer)
        activeSheet = try c.decodeIfPresent(ActiveSheetSnapshot.self, forKey: .activeSheet)
        canvasInsets = try c.decode(CanvasInsets.self, forKey: .canvasInsets)
    }
}

enum UiAction: Codable, Equatable {
    case presentSheet(id: String, detent: SheetDetent, payload: SheetPayload)
    case dismissSheet(id: String)
    case showContextMenu(id: String, items: [ContextMenuItem], anchor: ScreenPoint)
    case triggerHaptic(kind: HapticKind)
    case setStatusBarStyle(style: StatusBarStyle)
    case openAuthUrl(url: String, callbackScheme: String)
    case openExternalUrl(url: String)
    case playVideo(url: String, title: String)
    case openImage(url: String, title: String, alt: String?)
    case copyToClipboard(text: String)

    enum CodingKeys: String, CodingKey {
        case type, id, detent, payload, items, anchor, kind, style, url, title, alt, text
        case callbackScheme = "callback_scheme"
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        switch try c.decode(String.self, forKey: .type) {
        case "present_sheet":
            self = .presentSheet(
                id: try c.decode(String.self, forKey: .id),
                detent: try c.decode(SheetDetent.self, forKey: .detent),
                payload: try c.decode(SheetPayload.self, forKey: .payload)
            )
        case "dismiss_sheet":
            self = .dismissSheet(id: try c.decode(String.self, forKey: .id))
        case "show_context_menu":
            self = .showContextMenu(
                id: try c.decode(String.self, forKey: .id),
                items: try c.decode([ContextMenuItem].self, forKey: .items),
                anchor: try c.decode(ScreenPoint.self, forKey: .anchor)
            )
        case "trigger_haptic":
            self = .triggerHaptic(kind: try c.decode(HapticKind.self, forKey: .kind))
        case "open_auth_url":
            self = .openAuthUrl(
                url: try c.decode(String.self, forKey: .url),
                callbackScheme: try c.decode(String.self, forKey: .callbackScheme)
            )
        case "open_external_url":
            self = .openExternalUrl(url: try c.decode(String.self, forKey: .url))
        case "play_video":
            self = .playVideo(
                url: try c.decode(String.self, forKey: .url),
                title: try c.decodeIfPresent(String.self, forKey: .title) ?? ""
            )
        case "open_image":
            self = .openImage(
                url: try c.decode(String.self, forKey: .url),
                title: try c.decodeIfPresent(String.self, forKey: .title) ?? "",
                alt: try c.decodeIfPresent(String.self, forKey: .alt)
            )
        case "copy_to_clipboard":
            self = .copyToClipboard(text: try c.decode(String.self, forKey: .text))
        default:
            self = .setStatusBarStyle(style: try c.decode(StatusBarStyle.self, forKey: .style))
        }
    }

    func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .presentSheet(id, detent, payload):
            try c.encode("present_sheet", forKey: .type)
            try c.encode(id, forKey: .id)
            try c.encode(detent, forKey: .detent)
            try c.encode(payload, forKey: .payload)
        case let .dismissSheet(id):
            try c.encode("dismiss_sheet", forKey: .type)
            try c.encode(id, forKey: .id)
        case let .showContextMenu(id, items, anchor):
            try c.encode("show_context_menu", forKey: .type)
            try c.encode(id, forKey: .id)
            try c.encode(items, forKey: .items)
            try c.encode(anchor, forKey: .anchor)
        case let .triggerHaptic(kind):
            try c.encode("trigger_haptic", forKey: .type)
            try c.encode(kind, forKey: .kind)
        case let .setStatusBarStyle(style):
            try c.encode("set_status_bar_style", forKey: .type)
            try c.encode(style, forKey: .style)
        case let .openAuthUrl(url, callbackScheme):
            try c.encode("open_auth_url", forKey: .type)
            try c.encode(url, forKey: .url)
            try c.encode(callbackScheme, forKey: .callbackScheme)
        case let .openExternalUrl(url):
            try c.encode("open_external_url", forKey: .type)
            try c.encode(url, forKey: .url)
        case let .playVideo(url, title):
            try c.encode("play_video", forKey: .type)
            try c.encode(url, forKey: .url)
            try c.encode(title, forKey: .title)
        case let .openImage(url, title, alt):
            try c.encode("open_image", forKey: .type)
            try c.encode(url, forKey: .url)
            try c.encode(title, forKey: .title)
            try c.encodeIfPresent(alt, forKey: .alt)
        case let .copyToClipboard(text):
            try c.encode("copy_to_clipboard", forKey: .type)
            try c.encode(text, forKey: .text)
        }
    }
}

struct BridgeUpdate: Codable {
    let snapshot: ViewSnapshot?
    let actions: [UiAction]
}

enum SheetAction: Encodable {
    case replyToMessage(messageId: String)
    case editMessage(messageId: String)
    case deleteMessage(messageId: String)
    case copyMessageText(messageId: String)
    case copyMessageLink(messageId: String)
    case copyText(text: String)
    case leaveSpace(spaceId: String)
    case createSpaceInvite(spaceId: String)
    case toggleMuteSpace(spaceId: String)
    case toggleMuteChannel(channelId: String)
    case toggleReaction(messageId: String, emoji: String)
    case inspectReactions(messageId: String, initialEmoji: String?)
    case openThread(threadId: String)
    case createThreadFromMessage(messageId: String, name: String)
    case toggleFollowThread(threadId: String)
    case setThreadClosed(threadId: String, closed: Bool)
    case setThreadLocked(threadId: String, locked: Bool)
    case deleteThread(threadId: String)
    case toggleFollowEmojiPack(packUri: String)
    case insertEmojiIntoComposer(shortcode: String)
    case openExternalUrl(url: String)
    case openEditProfile
    case simulateIncomingMessage
    case refreshChannel
    case switchToDemo
    case signOut
    case close

    enum CodingKeys: String, CodingKey {
        case type
        case messageId = "message_id"
        case threadId = "thread_id"
        case initialEmoji = "initial_emoji"
        case name, closed, locked, text
        case emoji
        case packUri = "pack_uri"
        case shortcode
        case url
        case spaceId = "space_id"
        case channelId = "channel_id"
    }

    func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .replyToMessage(messageId):
            try c.encode("reply_to_message", forKey: .type)
            try c.encode(messageId, forKey: .messageId)
        case let .editMessage(messageId):
            try c.encode("edit_message", forKey: .type)
            try c.encode(messageId, forKey: .messageId)
        case let .deleteMessage(messageId):
            try c.encode("delete_message", forKey: .type)
            try c.encode(messageId, forKey: .messageId)
        case let .copyMessageText(messageId):
            try c.encode("copy_message_text", forKey: .type)
            try c.encode(messageId, forKey: .messageId)
        case let .copyMessageLink(messageId):
            try c.encode("copy_message_link", forKey: .type)
            try c.encode(messageId, forKey: .messageId)
        case let .copyText(text):
            try c.encode("copy_text", forKey: .type)
            try c.encode(text, forKey: .text)
        case let .leaveSpace(spaceId):
            try c.encode("leave_space", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
        case let .createSpaceInvite(spaceId):
            try c.encode("create_space_invite", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
        case let .toggleMuteSpace(spaceId):
            try c.encode("toggle_mute_space", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
        case let .toggleMuteChannel(channelId):
            try c.encode("toggle_mute_channel", forKey: .type)
            try c.encode(channelId, forKey: .channelId)
        case let .toggleReaction(messageId, emoji):
            try c.encode("toggle_reaction", forKey: .type)
            try c.encode(messageId, forKey: .messageId)
            try c.encode(emoji, forKey: .emoji)
        case let .inspectReactions(messageId, initialEmoji):
            try c.encode("inspect_reactions", forKey: .type)
            try c.encode(messageId, forKey: .messageId)
            try c.encodeIfPresent(initialEmoji, forKey: .initialEmoji)
        case let .openThread(threadId):
            try c.encode("open_thread", forKey: .type)
            try c.encode(threadId, forKey: .threadId)
        case let .createThreadFromMessage(messageId, name):
            try c.encode("create_thread_from_message", forKey: .type)
            try c.encode(messageId, forKey: .messageId)
            try c.encode(name, forKey: .name)
        case let .toggleFollowThread(threadId):
            try c.encode("toggle_follow_thread", forKey: .type)
            try c.encode(threadId, forKey: .threadId)
        case let .setThreadClosed(threadId, closed):
            try c.encode("set_thread_closed", forKey: .type)
            try c.encode(threadId, forKey: .threadId)
            try c.encode(closed, forKey: .closed)
        case let .setThreadLocked(threadId, locked):
            try c.encode("set_thread_locked", forKey: .type)
            try c.encode(threadId, forKey: .threadId)
            try c.encode(locked, forKey: .locked)
        case let .deleteThread(threadId):
            try c.encode("delete_thread", forKey: .type)
            try c.encode(threadId, forKey: .threadId)
        case let .toggleFollowEmojiPack(packUri):
            try c.encode("toggle_follow_emoji_pack", forKey: .type)
            try c.encode(packUri, forKey: .packUri)
        case let .insertEmojiIntoComposer(shortcode):
            try c.encode("insert_emoji_into_composer", forKey: .type)
            try c.encode(shortcode, forKey: .shortcode)
        case let .openExternalUrl(url):
            try c.encode("open_external_url", forKey: .type)
            try c.encode(url, forKey: .url)
        case .openEditProfile:
            try c.encode("open_edit_profile", forKey: .type)
        case .simulateIncomingMessage:
            try c.encode("simulate_incoming_message", forKey: .type)
        case .refreshChannel:
            try c.encode("refresh_channel", forKey: .type)
        case .switchToDemo:
            try c.encode("switch_to_demo", forKey: .type)
        case .signOut:
            try c.encode("sign_out", forKey: .type)
        case .close:
            try c.encode("close", forKey: .type)
        }
    }
}

enum HostEvent: Encodable {
    case sheetDismissed(id: String)
    case safeAreaChanged(top: Float, bottom: Float, left: Float, right: Float)
    case keyboardInsetChanged(height: Float, animationDurationMs: UInt32)
    case composerSubmitted(text: String)
    case composerDraftChanged(text: String)
    case editCleared
    case attachmentAdded(localPath: String, fileName: String, mimeType: String)
    case attachmentRemoved(index: Int)
    case attachmentUpdated(index: Int, alt: String, spoiler: Bool)
    case openEditProfileSheet
    case saveProfile(
        displayName: String,
        description: String,
        pronouns: String,
        syncBluesky: Bool,
        accentColor: String?,
        bannerColor: String?,
        avatarLocalPath: String?,
        clearAvatar: Bool,
        onlineState: String,
        statusText: String,
        statusEmoji: String
    )
    case setOnlineStatus(onlineState: String, statusText: String, statusEmoji: String)
    case composerHeightChanged(height: Float)
    case topChromeHeightChanged(height: Float)
    case themeChanged(isDark: Bool)
    case sheetActionTriggered(sheetId: String, action: SheetAction)
    case contextMenuItemSelected(menuId: String, itemId: String)
    case contextMenuDismissed(menuId: String)
    case replyCleared
    case startOAuthLogin(handle: String, appviewUrl: String)
    case authCallbackReceived(url: String)
    case authCancelled
    case loginWithAppPassword(identifier: String, appPassword: String, pdsUrl: String?, appviewUrl: String)
    case enterDemoMode
    case signOut
    case spaceSelected(spaceId: String)
    case reorderSpaces(spaceIds: [String])
    case channelSelected(spaceId: String, channelId: String)
    case refreshChannel
    case openAccountSheet
    case openUserProfile(did: String)
    case openSpaceInfoSheet(spaceId: String)
    case joinSpaceByInvite(input: String)
    case toggleMuteSpace(spaceId: String)
    case toggleMuteChannel(channelId: String)
    case openChannelInfoSheet
    case openEmojiPackSheet(ownerDid: String, packRkey: String)
    case threadSelected(spaceId: String, threadId: String)
    case closeThread
    case createThread(channelId: String, name: String, anchorMessageId: String?)
    case toggleFollowThread(threadId: String)
    case loadMoreMembers
    case loadMoreThreads(channelId: String?)
    case setAnimateGifs(enabled: Bool)
    case refreshNotifications
    case loadMoreNotifications
    case markNotificationsSeen
    case clearNotifications
    case openNotification(notificationId: String)
    case openSpaceAdminSheet(spaceId: String)
    case updateSpaceSettings(spaceId: String, name: String, description: String, requiresApprovalToJoin: Bool, linkEmbeds: Bool)
    case createChannel(spaceId: String, name: String, kind: String, categoryRkey: String?, description: String?)
    case updateChannel(spaceId: String, channelId: String, name: String, description: String?, categoryRkey: String?, removeCategory: Bool)
    case deleteChannel(spaceId: String, channelId: String)
    case createCategory(spaceId: String, name: String)
    case updateCategory(spaceId: String, categoryRkey: String, name: String)
    case applyChannelLayout(spaceId: String, categoryOrder: [String], groups: [ChannelLayoutGroupModel])
    case deleteCategory(spaceId: String, categoryRkey: String)
    case deleteInvitation(spaceId: String, code: String)
    case kickMember(spaceId: String, did: String, reason: String?)
    case banMember(spaceId: String, did: String, reason: String?, hideMessages: String?)
    case unbanMember(spaceId: String, did: String, reason: String?)
    case createRole(spaceId: String, name: String, color: String?, permissions: [String], hoisted: Bool, mentionable: Bool)
    case updateRole(spaceId: String, roleRkey: String, name: String, color: String?, permissions: [String], hoisted: Bool, mentionable: Bool)
    case deleteRole(spaceId: String, roleRkey: String)
    case setMemberRoles(spaceId: String, did: String, roles: [String])
    case approveApplication(spaceId: String, did: String)
    case dismissApplication(spaceId: String, did: String)

    enum CodingKeys: String, CodingKey {
        case type, id, top, bottom, left, right, height, text, action, handle, url, identifier, index, description, pronouns, name, did
        case localPath = "local_path"
        case fileName = "file_name"
        case mimeType = "mime_type"
        case displayName = "display_name"
        case syncBluesky = "sync_bluesky"
        case accentColor = "accent_color"
        case bannerColor = "banner_color"
        case avatarLocalPath = "avatar_local_path"
        case clearAvatar = "clear_avatar"
        case onlineState = "online_state"
        case statusText = "status_text"
        case statusEmoji = "status_emoji"
        case animationDurationMs = "animation_duration_ms"
        case isDark = "is_dark"
        case sheetId = "sheet_id"
        case menuId = "menu_id"
        case itemId = "item_id"
        case appviewUrl = "appview_url"
        case appPassword = "app_password"
        case pdsUrl = "pds_url"
        case spaceId = "space_id"
        case spaceIds = "space_ids"
        case channelId = "channel_id"
        case threadId = "thread_id"
        case anchorMessageId = "anchor_message_id"
        case input, alt, spoiler, enabled
        case ownerDid = "owner_did"
        case notificationId = "notification_id"
        case packRkey = "pack_rkey"
        case requiresApprovalToJoin = "requires_approval_to_join"
        case linkEmbeds = "link_embeds"
        case kind, code, reason, color, permissions, hoisted, mentionable, roles
        case categoryRkey = "category_rkey"
        case categoryOrder = "category_order"
        case groups
        case removeCategory = "remove_category"
        case hideMessages = "hide_messages"
        case roleRkey = "role_rkey"
    }

    func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case let .sheetDismissed(id):
            try c.encode("sheet_dismissed", forKey: .type)
            try c.encode(id, forKey: .id)
        case let .safeAreaChanged(top, bottom, left, right):
            try c.encode("safe_area_changed", forKey: .type)
            try c.encode(top, forKey: .top)
            try c.encode(bottom, forKey: .bottom)
            try c.encode(left, forKey: .left)
            try c.encode(right, forKey: .right)
        case let .keyboardInsetChanged(height, duration):
            try c.encode("keyboard_inset_changed", forKey: .type)
            try c.encode(height, forKey: .height)
            try c.encode(duration, forKey: .animationDurationMs)
        case let .composerSubmitted(text):
            try c.encode("composer_submitted", forKey: .type)
            try c.encode(text, forKey: .text)
        case let .composerDraftChanged(text):
            try c.encode("composer_draft_changed", forKey: .type)
            try c.encode(text, forKey: .text)
        case .editCleared:
            try c.encode("edit_cleared", forKey: .type)
        case let .attachmentAdded(localPath, fileName, mimeType):
            try c.encode("attachment_added", forKey: .type)
            try c.encode(localPath, forKey: .localPath)
            try c.encode(fileName, forKey: .fileName)
            try c.encode(mimeType, forKey: .mimeType)
        case let .attachmentRemoved(index):
            try c.encode("attachment_removed", forKey: .type)
            try c.encode(index, forKey: .index)
        case let .attachmentUpdated(index, alt, spoiler):
            try c.encode("attachment_updated", forKey: .type)
            try c.encode(index, forKey: .index)
            try c.encode(alt, forKey: .alt)
            try c.encode(spoiler, forKey: .spoiler)
        case .openEditProfileSheet:
            try c.encode("open_edit_profile_sheet", forKey: .type)
        case let .saveProfile(displayName, description, pronouns, syncBluesky, accentColor, bannerColor, avatarLocalPath, clearAvatar, onlineState, statusText, statusEmoji):
            try c.encode("save_profile", forKey: .type)
            try c.encode(displayName, forKey: .displayName)
            try c.encode(description, forKey: .description)
            try c.encode(pronouns, forKey: .pronouns)
            try c.encode(syncBluesky, forKey: .syncBluesky)
            try c.encodeIfPresent(accentColor, forKey: .accentColor)
            try c.encodeIfPresent(bannerColor, forKey: .bannerColor)
            try c.encodeIfPresent(avatarLocalPath, forKey: .avatarLocalPath)
            try c.encode(clearAvatar, forKey: .clearAvatar)
            try c.encode(onlineState, forKey: .onlineState)
            try c.encode(statusText, forKey: .statusText)
            try c.encode(statusEmoji, forKey: .statusEmoji)
        case let .setOnlineStatus(onlineState, statusText, statusEmoji):
            try c.encode("set_online_status", forKey: .type)
            try c.encode(onlineState, forKey: .onlineState)
            try c.encode(statusText, forKey: .statusText)
            try c.encode(statusEmoji, forKey: .statusEmoji)
        case let .composerHeightChanged(height):
            try c.encode("composer_height_changed", forKey: .type)
            try c.encode(height, forKey: .height)
        case let .topChromeHeightChanged(height):
            try c.encode("top_chrome_height_changed", forKey: .type)
            try c.encode(height, forKey: .height)
        case let .themeChanged(isDark):
            try c.encode("theme_changed", forKey: .type)
            try c.encode(isDark, forKey: .isDark)
        case let .sheetActionTriggered(sheetId, action):
            try c.encode("sheet_action_triggered", forKey: .type)
            try c.encode(sheetId, forKey: .sheetId)
            try c.encode(action, forKey: .action)
        case let .contextMenuItemSelected(menuId, itemId):
            try c.encode("context_menu_item_selected", forKey: .type)
            try c.encode(menuId, forKey: .menuId)
            try c.encode(itemId, forKey: .itemId)
        case let .contextMenuDismissed(menuId):
            try c.encode("context_menu_dismissed", forKey: .type)
            try c.encode(menuId, forKey: .menuId)
        case .replyCleared:
            try c.encode("reply_cleared", forKey: .type)
        case let .startOAuthLogin(handle, appviewUrl):
            try c.encode("start_oauth_login", forKey: .type)
            try c.encode(handle, forKey: .handle)
            try c.encode(appviewUrl, forKey: .appviewUrl)
        case let .authCallbackReceived(url):
            try c.encode("auth_callback_received", forKey: .type)
            try c.encode(url, forKey: .url)
        case .authCancelled:
            try c.encode("auth_cancelled", forKey: .type)
        case let .loginWithAppPassword(identifier, appPassword, pdsUrl, appviewUrl):
            try c.encode("login_with_app_password", forKey: .type)
            try c.encode(identifier, forKey: .identifier)
            try c.encode(appPassword, forKey: .appPassword)
            try c.encodeIfPresent(pdsUrl, forKey: .pdsUrl)
            try c.encode(appviewUrl, forKey: .appviewUrl)
        case .enterDemoMode:
            try c.encode("enter_demo_mode", forKey: .type)
        case .signOut:
            try c.encode("sign_out", forKey: .type)
        case let .spaceSelected(spaceId):
            try c.encode("space_selected", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
        case let .reorderSpaces(spaceIds):
            try c.encode("reorder_spaces", forKey: .type)
            try c.encode(spaceIds, forKey: .spaceIds)
        case let .channelSelected(spaceId, channelId):
            try c.encode("channel_selected", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(channelId, forKey: .channelId)
        case .refreshChannel:
            try c.encode("refresh_channel", forKey: .type)
        case .openAccountSheet:
            try c.encode("open_account_sheet", forKey: .type)
        case let .openUserProfile(did):
            try c.encode("open_user_profile", forKey: .type)
            try c.encode(did, forKey: .did)
        case let .openSpaceInfoSheet(spaceId):
            try c.encode("open_space_info_sheet", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
        case let .joinSpaceByInvite(input):
            try c.encode("join_space_by_invite", forKey: .type)
            try c.encode(input, forKey: .input)
        case let .toggleMuteSpace(spaceId):
            try c.encode("toggle_mute_space", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
        case let .toggleMuteChannel(channelId):
            try c.encode("toggle_mute_channel", forKey: .type)
            try c.encode(channelId, forKey: .channelId)
        case .openChannelInfoSheet:
            try c.encode("open_channel_info_sheet", forKey: .type)
        case let .openEmojiPackSheet(ownerDid, packRkey):
            try c.encode("open_emoji_pack_sheet", forKey: .type)
            try c.encode(ownerDid, forKey: .ownerDid)
            try c.encode(packRkey, forKey: .packRkey)
        case let .threadSelected(spaceId, threadId):
            try c.encode("thread_selected", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(threadId, forKey: .threadId)
        case .closeThread:
            try c.encode("close_thread", forKey: .type)
        case let .createThread(channelId, name, anchorMessageId):
            try c.encode("create_thread", forKey: .type)
            try c.encode(channelId, forKey: .channelId)
            try c.encode(name, forKey: .name)
            try c.encodeIfPresent(anchorMessageId, forKey: .anchorMessageId)
        case let .toggleFollowThread(threadId):
            try c.encode("toggle_follow_thread", forKey: .type)
            try c.encode(threadId, forKey: .threadId)
        case .loadMoreMembers:
            try c.encode("load_more_members", forKey: .type)
        case let .loadMoreThreads(channelId):
            try c.encode("load_more_threads", forKey: .type)
            try c.encodeIfPresent(channelId, forKey: .channelId)
        case let .setAnimateGifs(enabled):
            try c.encode("set_animate_gifs", forKey: .type)
            try c.encode(enabled, forKey: .enabled)
        case .refreshNotifications:
            try c.encode("refresh_notifications", forKey: .type)
        case .loadMoreNotifications:
            try c.encode("load_more_notifications", forKey: .type)
        case .markNotificationsSeen:
            try c.encode("mark_notifications_seen", forKey: .type)
        case .clearNotifications:
            try c.encode("clear_notifications", forKey: .type)
        case let .openNotification(notificationId):
            try c.encode("open_notification", forKey: .type)
            try c.encode(notificationId, forKey: .notificationId)
        case let .openSpaceAdminSheet(spaceId):
            try c.encode("open_space_admin_sheet", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
        case let .updateSpaceSettings(spaceId, name, description, requiresApprovalToJoin, linkEmbeds):
            try c.encode("update_space_settings", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(name, forKey: .name)
            try c.encode(description, forKey: .description)
            try c.encode(requiresApprovalToJoin, forKey: .requiresApprovalToJoin)
            try c.encode(linkEmbeds, forKey: .linkEmbeds)
        case let .createChannel(spaceId, name, kind, categoryRkey, description):
            try c.encode("create_channel", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(name, forKey: .name)
            try c.encode(kind, forKey: .kind)
            try c.encodeIfPresent(categoryRkey, forKey: .categoryRkey)
            try c.encodeIfPresent(description, forKey: .description)
        case let .updateChannel(spaceId, channelId, name, description, categoryRkey, removeCategory):
            try c.encode("update_channel", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(channelId, forKey: .channelId)
            try c.encode(name, forKey: .name)
            try c.encodeIfPresent(description, forKey: .description)
            try c.encodeIfPresent(categoryRkey, forKey: .categoryRkey)
            try c.encode(removeCategory, forKey: .removeCategory)
        case let .deleteChannel(spaceId, channelId):
            try c.encode("delete_channel", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(channelId, forKey: .channelId)
        case let .createCategory(spaceId, name):
            try c.encode("create_category", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(name, forKey: .name)
        case let .updateCategory(spaceId, categoryRkey, name):
            try c.encode("update_category", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(categoryRkey, forKey: .categoryRkey)
            try c.encode(name, forKey: .name)
        case let .applyChannelLayout(spaceId, categoryOrder, groups):
            try c.encode("apply_channel_layout", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(categoryOrder, forKey: .categoryOrder)
            try c.encode(groups, forKey: .groups)
        case let .deleteCategory(spaceId, categoryRkey):
            try c.encode("delete_category", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(categoryRkey, forKey: .categoryRkey)
        case let .deleteInvitation(spaceId, code):
            try c.encode("delete_invitation", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(code, forKey: .code)
        case let .kickMember(spaceId, did, reason):
            try c.encode("kick_member", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(did, forKey: .did)
            try c.encodeIfPresent(reason, forKey: .reason)
        case let .banMember(spaceId, did, reason, hideMessages):
            try c.encode("ban_member", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(did, forKey: .did)
            try c.encodeIfPresent(reason, forKey: .reason)
            try c.encodeIfPresent(hideMessages, forKey: .hideMessages)
        case let .unbanMember(spaceId, did, reason):
            try c.encode("unban_member", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(did, forKey: .did)
            try c.encodeIfPresent(reason, forKey: .reason)
        case let .createRole(spaceId, name, color, permissions, hoisted, mentionable):
            try c.encode("create_role", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(name, forKey: .name)
            try c.encodeIfPresent(color, forKey: .color)
            try c.encode(permissions, forKey: .permissions)
            try c.encode(hoisted, forKey: .hoisted)
            try c.encode(mentionable, forKey: .mentionable)
        case let .updateRole(spaceId, roleRkey, name, color, permissions, hoisted, mentionable):
            try c.encode("update_role", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(roleRkey, forKey: .roleRkey)
            try c.encode(name, forKey: .name)
            try c.encodeIfPresent(color, forKey: .color)
            try c.encode(permissions, forKey: .permissions)
            try c.encode(hoisted, forKey: .hoisted)
            try c.encode(mentionable, forKey: .mentionable)
        case let .deleteRole(spaceId, roleRkey):
            try c.encode("delete_role", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(roleRkey, forKey: .roleRkey)
        case let .setMemberRoles(spaceId, did, roles):
            try c.encode("set_member_roles", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(did, forKey: .did)
            try c.encode(roles, forKey: .roles)
        case let .approveApplication(spaceId, did):
            try c.encode("approve_application", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(did, forKey: .did)
        case let .dismissApplication(spaceId, did):
            try c.encode("dismiss_application", forKey: .type)
            try c.encode(spaceId, forKey: .spaceId)
            try c.encode(did, forKey: .did)
        }
    }
}

private final class BridgeWeakBox {
    weak var bridge: ColaBridge?

    init(bridge: ColaBridge) {
        self.bridge = bridge
    }
}

private func colaNotifyTrampoline(_ ctx: UnsafeMutableRawPointer?) {
    guard let ctx else { return }
    let box = Unmanaged<BridgeWeakBox>.fromOpaque(ctx).takeUnretainedValue()
    DispatchQueue.main.async {
        box.bridge?.drainUpdates()
    }
}

struct VideoPlayerTarget: Identifiable, Equatable {
    let id = UUID()
    let url: URL
    let title: String
}

struct ImageLightboxTarget: Identifiable, Equatable {
    let id = UUID()
    let url: URL
    let title: String
    let alt: String?
}

@MainActor
final class ColaBridge: NSObject, ObservableObject, ASWebAuthenticationPresentationContextProviding {
    @Published private(set) var snapshot: ViewSnapshot = .default
    @Published var pendingContextMenu: (id: String, items: [ContextMenuItem], anchor: ScreenPoint)?
    @Published var statusBarStyle: StatusBarStyle = .lightContent
    @Published var activeVideo: VideoPlayerTarget?
    @Published var activeImage: ImageLightboxTarget?

    private let decoder = JSONDecoder()
    private let encoder = JSONEncoder()
    private let isPreview: Bool
    private var authSession: ASWebAuthenticationSession?
    private var notifyBox: BridgeWeakBox?
    private var notifyContext: UnsafeMutableRawPointer?
    private let selectionFeedback = UISelectionFeedbackGenerator()
    private let lightImpactFeedback = UIImpactFeedbackGenerator(style: .light)
    private let mediumImpactFeedback = UIImpactFeedbackGenerator(style: .medium)
    private let notificationFeedback = UINotificationFeedbackGenerator()

    override init() {
        self.isPreview = false
        super.init()
        let appSupportUrl = FileManager.default
            .urls(for: .applicationSupportDirectory, in: .userDomainMask)
            .first
        if let dirUrl = appSupportUrl {
            try? FileManager.default.createDirectory(at: dirUrl, withIntermediateDirectories: true)
            var rv = URLResourceValues()
            rv.isExcludedFromBackup = true
            var mutableDirUrl = dirUrl
            try? mutableDirUrl.setResourceValues(rv)
        }
        Self.pruneStaleUploads()

        let appSupport = appSupportUrl?.path ?? NSTemporaryDirectory()
        appSupport.withCString { cola_ffi_init_with_data_dir($0) }

        let box = BridgeWeakBox(bridge: self)
        let rawCtx = Unmanaged.passRetained(box).toOpaque()
        self.notifyBox = box
        self.notifyContext = rawCtx
        cola_ffi_set_notify_callback(colaNotifyTrampoline, rawCtx)
        if let ptr = cola_ffi_get_snapshot() {
            defer { cola_ffi_free_string(ptr) }
            if let data = String(cString: ptr).data(using: .utf8),
               let initial = try? decoder.decode(ViewSnapshot.self, from: data) {
                snapshot = initial
            }
        }
    }

    private static func pruneStaleUploads(maxAge: TimeInterval = 24 * 60 * 60) {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("cola_uploads", isDirectory: true)
        guard let urls = try? FileManager.default.contentsOfDirectory(
            at: dir,
            includingPropertiesForKeys: [.contentModificationDateKey],
            options: .skipsHiddenFiles
        ) else { return }
        let cutoff = Date().addingTimeInterval(-maxAge)
        for url in urls {
            let modified = (try? url.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast
            if modified < cutoff {
                try? FileManager.default.removeItem(at: url)
            }
        }
    }

    #if DEBUG
    init(previewSnapshot: ViewSnapshot) {
        self.isPreview = true
        super.init()
        self.snapshot = previewSnapshot
        self.statusBarStyle = previewSnapshot.isDark ? .lightContent : .darkContent
    }
    #endif

    deinit {
        if !isPreview {
            cola_ffi_set_notify_callback(nil, nil)
            notifyBox?.bridge = nil
            if let rawCtx = notifyContext {
                Unmanaged<BridgeWeakBox>.fromOpaque(rawCtx).release()
                notifyContext = nil
            }
            notifyBox = nil
        }
    }

    func dispatch(_ event: HostEvent) {
        if isPreview {
            if case let .themeChanged(isDark) = event {
                snapshot = ViewSnapshot(
                    version: snapshot.version + 1,
                    scrollToBottomSeq: snapshot.scrollToBottomSeq,
                    auth: snapshot.auth,
                    spaces: snapshot.spaces,
                    channels: snapshot.channels,
                    members: snapshot.members,
                    customEmojis: snapshot.customEmojis,
                    emojiPacks: snapshot.emojiPacks,
                    activeSpaceId: snapshot.activeSpaceId,
                    activeChannelId: snapshot.activeChannelId,
                    spaceName: snapshot.spaceName,
                    channelName: snapshot.channelName,
                    channelTopic: snapshot.channelTopic,
                    unreadCount: snapshot.unreadCount,
                    isDark: isDark,
                    isLoadingMessages: snapshot.isLoadingMessages,
                    feedBanner: snapshot.feedBanner,
                    connectionStatus: snapshot.connectionStatus,
                    composer: snapshot.composer,
                    activeSheet: snapshot.activeSheet,
                    canvasInsets: snapshot.canvasInsets
                )
                statusBarStyle = isDark ? .lightContent : .darkContent
            }
            return
        }
        guard let data = try? encoder.encode(event),
              let json = String(data: data, encoding: .utf8) else { return }
        let ptr = json.withCString { cola_ffi_dispatch_event($0) }
        guard let ptr else { return }
        defer { cola_ffi_free_string(ptr) }
        applyUpdate(from: ptr)
    }

    func drainUpdates() {
        guard !isPreview else { return }
        guard let ptr = cola_ffi_drain_update(snapshot.version) else { return }
        defer { cola_ffi_free_string(ptr) }
        applyUpdate(from: ptr)
    }

    private func applyUpdate(from ptr: UnsafeMutablePointer<CChar>) {
        guard let data = String(cString: ptr).data(using: .utf8),
              let update = try? decoder.decode(BridgeUpdate.self, from: data) else { return }

        if let next = update.snapshot, next.version >= snapshot.version {
            snapshot = next
        }
        for action in update.actions {
            switch action {
            case let .triggerHaptic(kind):
                triggerHaptic(kind)
            case let .setStatusBarStyle(style):
                statusBarStyle = style
            case let .showContextMenu(id, items, anchor):
                pendingContextMenu = (id: id, items: items, anchor: anchor)
            case let .openAuthUrl(url, callbackScheme):
                startWebAuthSession(urlString: url, callbackScheme: callbackScheme)
            case let .openExternalUrl(url):
                if (url.hasPrefix("https://") || url.hasPrefix("http://")),
                   let target = URL(string: url) {
                    UIApplication.shared.open(target)
                }
            case let .playVideo(url, title):
                if (url.hasPrefix("https://") || url.hasPrefix("http://")),
                   let target = URL(string: url) {
                    activeVideo = VideoPlayerTarget(url: target, title: title)
                }
            case let .openImage(url, title, alt):
                if (url.hasPrefix("https://") || url.hasPrefix("http://")),
                   let target = URL(string: url) {
                    activeImage = ImageLightboxTarget(url: target, title: title, alt: alt)
                }
            case let .copyToClipboard(text):
                UIPasteboard.general.string = text
            case .presentSheet, .dismissSheet:
                break
            }
        }
    }

    private func startWebAuthSession(urlString: String, callbackScheme: String) {
        guard let url = URL(string: urlString) else {
            dispatch(.authCancelled)
            return
        }
        let session = ASWebAuthenticationSession(
            url: url,
            callbackURLScheme: callbackScheme
        ) { [weak self] callbackURL, _ in
            Task { @MainActor in
                if let callbackURL {
                    self?.dispatch(.authCallbackReceived(url: callbackURL.absoluteString))
                } else {
                    self?.dispatch(.authCancelled)
                }
            }
        }
        session.presentationContextProvider = self
        session.prefersEphemeralWebBrowserSession = false
        authSession = session
        session.start()
    }

    func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        UIApplication.shared.connectedScenes
            .compactMap { $0 as? UIWindowScene }
            .flatMap(\.windows)
            .first(where: \.isKeyWindow) ?? ASPresentationAnchor()
    }

    private func triggerHaptic(_ kind: HapticKind) {
        let enabled = UserDefaults.standard.object(forKey: "cola.hapticsEnabled") as? Bool ?? true
        guard enabled else { return }
        switch kind {
        case .selection:
            selectionFeedback.selectionChanged()
        case .lightImpact:
            lightImpactFeedback.impactOccurred()
        case .mediumImpact:
            mediumImpactFeedback.impactOccurred()
        case .success:
            notificationFeedback.notificationOccurred(.success)
        }
    }
}
