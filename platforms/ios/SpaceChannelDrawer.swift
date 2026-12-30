import SwiftUI

struct ColibriAvatarView: View {
    let initials: String
    let remoteUrl: String?
    let localPath: String?
    let size: CGFloat
    let cornerRadius: CGFloat
    let background: Color

    var body: some View {
        let resolvedUrl: URL? = {
            if let path = localPath, !path.isEmpty, FileManager.default.fileExists(atPath: path) {
                return URL(fileURLWithPath: path)
            }
            if let urlStr = remoteUrl, let url = URL(string: urlStr) {
                return url
            }
            return nil
        }()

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
                .font(.colibri(size: max(11, size * 0.36), weight: .bold))
                .foregroundStyle(.white)
        }
    }
}

struct ColibriEmojiImageView: View {
    let shortcode: String
    let remoteUrl: String?
    let localPath: String?
    let size: CGFloat

    var body: some View {
        let resolvedUrl: URL? = {
            if let path = localPath, !path.isEmpty, FileManager.default.fileExists(atPath: path) {
                return URL(fileURLWithPath: path)
            }
            if let urlStr = remoteUrl, let url = URL(string: urlStr) {
                return url
            }
            return nil
        }()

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
            .font(.colibri(size: 9))
            .foregroundStyle(.secondary)
            .lineLimit(1)
    }
}

struct SpaceChannelDrawer: View {
    let snapshot: ViewSnapshot
    let onSelectSpace: (String) -> Void
    let onSelectChannel: (String, String) -> Void
    let onOpenAccount: () -> Void

    var body: some View {
        HStack(spacing: 0) {
            VStack(spacing: 10) {
                ForEach(snapshot.spaces) { space in
                    let active = space.id == snapshot.activeSpaceId
                    Button {
                        onSelectSpace(space.id)
                    } label: {
                        ColibriAvatarView(
                            initials: space.initials,
                            remoteUrl: space.iconUrl,
                            localPath: space.iconLocalPath,
                            size: 48,
                            cornerRadius: active ? 15 : 24,
                            background: active ? Color(red: 0.345, green: 0.396, blue: 0.949) : Color.secondary.opacity(0.4)
                        )
                    }
                }
                Spacer()
            }
            .padding(.vertical, 16)
            .frame(width: 68)
            .background(Color(white: snapshot.isDark ? 0.08 : 0.9))

            VStack(alignment: .leading, spacing: 8) {
                Text(snapshot.spaceName)
                    .font(.colibri(.headline, weight: .bold))
                    .padding(.horizontal, 14)
                    .padding(.top, 16)

                List(snapshot.channels) { ch in
                    Button {
                        onSelectChannel(ch.spaceId, ch.id)
                    } label: {
                        HStack {
                            PhosphorIcon(
                                name: ch.kind == .voice ? "ic_phosphor_speaker_high" : "ic_phosphor_hash",
                                size: 16
                            )
                            .foregroundStyle(.secondary)
                            Text(ch.name)
                                .font(.colibri(.body, weight: ch.id == snapshot.activeChannelId ? .semibold : .regular))
                            Spacer()
                        }
                    }
                }
                .listStyle(.plain)

                Button(action: onOpenAccount) {
                    let customStatus = [
                        snapshot.auth.statusEmoji.trimmingCharacters(in: .whitespaces),
                        snapshot.auth.statusText.trimmingCharacters(in: .whitespaces),
                    ].filter { !$0.isEmpty }.joined(separator: " ")

                    HStack(spacing: 10) {
                        ZStack(alignment: .bottomTrailing) {
                            ColibriAvatarView(
                                initials: String((snapshot.auth.displayName ?? "U").prefix(2)).uppercased(),
                                remoteUrl: snapshot.auth.avatarUrl,
                                localPath: snapshot.auth.avatarLocalPath,
                                size: 34,
                                cornerRadius: 17,
                                background: Color(red: 0.345, green: 0.396, blue: 0.949)
                            )
                            Circle()
                                .fill(colibriPresenceColor(for: snapshot.auth.onlineState))
                                .frame(width: 9, height: 9)
                                .padding(1.5)
                                .background(Circle().fill(Color(uiColor: .systemBackground)))
                        }
                        VStack(alignment: .leading, spacing: 1) {
                            Text(snapshot.auth.displayName ?? "Account").font(.colibri(.subheadline, weight: .semibold))
                            Text(customStatus.isEmpty ? (snapshot.auth.handle.map { "@\($0)" } ?? "") : customStatus)
                                .font(.colibri(.caption2))
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                        }
                        Spacer()
                        PhosphorIcon(name: "ic_phosphor_gear_six", size: 18)
                    }
                    .padding(12)
                }
                .background(.ultraThinMaterial)
            }
        }
    }
}
