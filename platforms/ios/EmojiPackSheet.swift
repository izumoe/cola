import AVFoundation
import PhotosUI
import SwiftUI
import UIKit
import UniformTypeIdentifiers


struct EmojiPackSheetView: View {
    let packUri: String
    let ownerDid: String
    let name: String
    let descriptionText: String
    let emojis: [CustomEmojiModel]
    var focusedEmoji: CustomEmojiModel? = nil
    let isFollowed: Bool
    let isLoading: Bool
    let isUpdating: Bool
    let error: String?
    let webUrl: String?
    let onAction: (SheetAction) -> Void

    @State private var selectedEmoji: CustomEmojiModel? = nil
    private let columns = Array(repeating: GridItem(.flexible(), spacing: 6), count: 6)

    var body: some View {
        let shortOwner = ownerDid.count > 26
            ? "\(ownerDid.prefix(18))…\(ownerDid.suffix(6))"
            : ownerDid
        let displayed = Array(emojis.prefix(72))

        VStack(alignment: .leading, spacing: 10) {
            if let spotlight = focusedEmoji {
                HStack(spacing: 12) {
                    ColaEmojiImageView(
                        shortcode: spotlight.shortcode,
                        remoteUrl: spotlight.imageUrl,
                        localPath: spotlight.imageLocalPath,
                        size: 52
                    )
                    VStack(alignment: .leading, spacing: 2) {
                        Text(spotlight.shortcode)
                            .font(.cola(.headline, weight: .bold))
                            .lineLimit(1)
                        Text("From \(name.isEmpty ? "Bluemoji Pack" : name)")
                            .font(.cola(.caption))
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }
                    Spacer()
                    Button("Use") {
                        onAction(.insertEmojiIntoComposer(shortcode: spotlight.shortcode))
                    }
                    .buttonStyle(.borderedProminent)
                }
                .padding(12)
                .background(RoundedRectangle(cornerRadius: 16, style: .continuous).fill(Color.secondary.opacity(0.14)))
            }

            VStack(alignment: .leading, spacing: 4) {
                HStack(alignment: .center, spacing: 8) {
                    Text(name.isEmpty ? "Bluemoji Pack" : name)
                        .font(.cola(.title2, weight: .bold))
                        .lineLimit(1)
                    Spacer()
                    Text(isLoading ? "Loading…" : "\(emojis.count) emojis")
                        .font(.cola(.caption2, weight: .semibold))
                        .padding(.horizontal, 9)
                        .padding(.vertical, 4)
                        .background(Capsule().fill(Color.secondary.opacity(0.18)))
                }
                if !descriptionText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                    Text(descriptionText)
                        .font(.cola(.caption))
                        .foregroundStyle(.secondary)
                        .lineLimit(2)
                }
                Text("By \(shortOwner)")
                    .font(.cola(.caption2))
                    .foregroundStyle(.secondary.opacity(0.85))
                    .lineLimit(1)
            }

            ScrollView {
                if isLoading {
                    ProgressView()
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 36)
                } else if let error, emojis.isEmpty {
                    Text(error)
                        .font(.cola(.caption))
                        .foregroundStyle(.red)
                        .padding(12)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(Color.red.opacity(0.12), in: RoundedRectangle(cornerRadius: 12))
                } else {
                    VStack(spacing: 8) {
                        LazyVGrid(columns: columns, spacing: 6) {
                            ForEach(displayed) { em in
                                let isSelected = (selectedEmoji?.uri ?? focusedEmoji?.uri) == em.uri
                                Button {
                                    selectedEmoji = em
                                } label: {
                                    ColaEmojiImageView(
                                        shortcode: em.shortcode,
                                        remoteUrl: em.imageUrl,
                                        localPath: em.imageLocalPath,
                                        size: 38
                                    )
                                    .frame(maxWidth: .infinity)
                                    .frame(height: 50)
                                    .background(RoundedRectangle(cornerRadius: 12).fill(isSelected ? Color.accentColor.opacity(0.22) : Color.secondary.opacity(0.12)))
                                    .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(isSelected ? Color.accentColor : Color.clear, lineWidth: 1.5))
                                }
                                .buttonStyle(.plain)
                            }
                        }
                        if emojis.count > 72 {
                            Text("+\(emojis.count - 72) more in pack")
                                .font(.cola(.caption2))
                                .foregroundStyle(.secondary)
                                .padding(.top, 4)
                        }
                    }
                }
            }

            if let sel = selectedEmoji, sel.uri != focusedEmoji?.uri {
                HStack(spacing: 10) {
                    ColaEmojiImageView(
                        shortcode: sel.shortcode,
                        remoteUrl: sel.imageUrl,
                        localPath: sel.imageLocalPath,
                        size: 28
                    )
                    Text(sel.shortcode)
                        .font(.cola(.subheadline, weight: .semibold))
                        .lineLimit(1)
                    Spacer()
                    Button("Insert") {
                        onAction(.insertEmojiIntoComposer(shortcode: sel.shortcode))
                    }
                    .buttonStyle(.borderedProminent)
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 7)
                .background(RoundedRectangle(cornerRadius: 12).fill(Color.secondary.opacity(0.14)))
            }

            Divider()

            if let error, !emojis.isEmpty {
                Text(error)
                    .font(.cola(.caption))
                    .foregroundStyle(.red)
                    .padding(10)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(Color.red.opacity(0.12), in: RoundedRectangle(cornerRadius: 10))
            }

            HStack(spacing: 10) {
                Button {
                    onAction(.toggleFollowEmojiPack(packUri: packUri))
                } label: {
                    HStack(spacing: 6) {
                        if isUpdating { ProgressView().scaleEffect(0.8) }
                        Text(isUpdating ? "Updating…" : (isFollowed ? "Following" : "Follow Pack"))
                    }
                    .frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
                .disabled(isLoading || isUpdating)

                Button(webUrl?.isEmpty == false ? "Open Web" : "Close") {
                    if let webUrl, !webUrl.isEmpty {
                        onAction(.openExternalUrl(url: webUrl))
                    } else {
                        onAction(.close)
                    }
                }
                .buttonStyle(.bordered)
                .frame(maxWidth: .infinity)
            }
        }
    }
}

