import AVFoundation
import PhotosUI
import SwiftUI
import UIKit
import UniformTypeIdentifiers


#if DEBUG
#Preview("Message Detail") {
    MessageDetailSheetView(
        messageId: "msg-1",
        authorName: "Alice",
        authorHandle: "alice.bsky.social",
        authorAvatarUrl: nil,
        authorAvatarLocalPath: nil,
        timestamp: "09:41",
        previewText: "records, but it's linux-only rn, and i use the ios client",
        reactions: ColaPreviewData.reactions,
        customEmojis: ColaPreviewData.customEmojis,
        bridgedSource: nil,
        isMine: true,
        edited: true,
        onAction: { _ in }
    )
    .padding(20)
    .preferredColorScheme(.dark)
}

#Preview("Space Info") {
    SpaceInfoSheetView(
        spaceId: "space-1",
        name: "Cola Social",
        handle: "cola.social",
        descriptionText: "A place to hang out and talk about Cola.",
        memberCount: 248,
        iconUrl: nil,
        iconLocalPath: nil,
        bannerUrl: nil,
        bannerLocalPath: nil,
        inviteUrl: nil,
        isCreatingInvite: false,
        isLeaving: false,
        error: nil,
        canLeave: true,
        isMuted: false,
        canManageSpace: true,
        onAction: { _ in },
        onEvent: { _ in }
    )
    .background(ColaTheme.surface(isDark: true))
    .preferredColorScheme(.dark)
}

#Preview("Space Info — Invited & Muted") {
    SpaceInfoSheetView(
        spaceId: "space-1",
        name: "Cola Social",
        handle: "cola.social",
        descriptionText: "A place to hang out and talk about Cola.",
        memberCount: 248,
        iconUrl: nil,
        iconLocalPath: nil,
        bannerUrl: nil,
        bannerLocalPath: nil,
        inviteUrl: "https://colibri.social/invite/k3x9p2",
        isCreatingInvite: false,
        isLeaving: false,
        error: nil,
        canLeave: true,
        isMuted: true,
        canManageSpace: true,
        onAction: { _ in },
        onEvent: { _ in }
    )
    .background(ColaTheme.surface(isDark: true))
    .preferredColorScheme(.dark)
}

#Preview("Account Profile") {
    let auth = ColaPreviewData.authSignedIn
    AccountProfileSheetView(
        displayName: auth.displayName ?? "Alice",
        handle: auth.handle ?? "alice.bsky.social",
        did: auth.did ?? "",
        avatarUrl: auth.avatarUrl,
        avatarLocalPath: auth.avatarLocalPath,
        descriptionText: auth.description,
        pronouns: auth.pronouns,
        accentColor: auth.accentColor,
        bannerColor: auth.bannerColor,
        onlineState: auth.onlineState,
        statusText: auth.statusText,
        statusEmoji: auth.statusEmoji,
        canEdit: true,
        pdsUrl: auth.pdsUrl ?? "",
        appviewUrl: auth.appviewUrl,
        authMethodLabel: "OAuth",
        onAction: { _ in },
        onEvent: { _ in }
    )
    .padding(20)
    .preferredColorScheme(.dark)
}

#Preview("Edit Profile") {
    let auth = ColaPreviewData.authSignedIn
    EditProfileSheetView(
        displayName: auth.displayName ?? "Alice",
        handle: auth.handle ?? "alice.bsky.social",
        description: auth.description,
        pronouns: auth.pronouns,
        avatarUrl: auth.avatarUrl,
        avatarLocalPath: auth.avatarLocalPath,
        accentColor: auth.accentColor,
        bannerColor: auth.bannerColor,
        syncBluesky: auth.syncBluesky,
        onlineState: auth.onlineState,
        statusText: auth.statusText,
        statusEmoji: auth.statusEmoji,
        isSaving: false,
        error: nil,
        onEvent: { _ in },
        onCancel: {}
    )
    .padding(20)
    .preferredColorScheme(.dark)
}

#Preview("Emoji Pack") {
    EmojiPackSheetView(
        packUri: "at://did:plc:demo/blue.moji.packs.pack/pack1",
        ownerDid: "did:plc:demo",
        name: "Cola Pack",
        descriptionText: "Sample pack for SwiftUI previews.",
        emojis: ColaPreviewData.customEmojis,
        focusedEmoji: ColaPreviewData.customEmojis.first,
        isFollowed: true,
        isLoading: false,
        isUpdating: false,
        error: nil,
        webUrl: nil,
        onAction: { _ in }
    )
    .padding(20)
    .preferredColorScheme(.dark)
}
#endif

