import PhotosUI
import SwiftUI
import UIKit

private enum IosAutocompleteItem: Identifiable {
    case member(MemberSummaryModel)
    case channel(ChannelSummaryModel)
    case emoji(CustomEmojiModel)

    var id: String {
        switch self {
        case let .member(m): return "m:\(m.did)"
        case let .channel(c): return "c:\(c.id)"
        case let .emoji(e): return "e:\(e.uri)"
        }
    }
}

/// Native SwiftUI composer pinned above the keyboard.
///
/// Mirrors Android ComposerDock parity: draft revision sync, @mention/#channel/:bluemoji: autocomplete,
/// reply/edit banners, PhotosPicker pending attachment strip, formatting toolbar, quick emoji row,
/// and character counter. Only the main glass dock reports its height to Rust.
struct ComposerDock: View {
    let composer: ComposerSnapshot
    let members: [MemberSummaryModel]
    let channels: [ChannelSummaryModel]
    var customEmojis: [CustomEmojiModel] = []
    var emojiPacks: [EmojiPackModel] = []
    var onOpenEmojiPicker: () -> Void = {}
    var isEmojiPickerOpen: Bool = false
    var pendingEmojiInsert: (UInt64, String)? = nil
    var onConsumeEmojiInsert: () -> Void = {}
    let onEvent: (HostEvent) -> Void

    @State private var draft: String = ""
    @State private var lastSyncedRevision: UInt64 = 0
    @State private var toolbarExpanded: Bool = false
    @State private var pickedPhoto: PhotosPickerItem?
    @FocusState private var isFocused: Bool

    var body: some View {
        let isEditing = composer.editing != nil
        let overLimit = draft.count > composer.maxChars
        let canSend = composer.enabled && !overLimit && (
            !draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ||
                !composer.pendingAttachments.isEmpty
        )
        let suggestions = activeAutocomplete()

        VStack(spacing: 6) {
            if composer.enabled, !suggestions.items.isEmpty {
                VStack(spacing: 0) {
                    ForEach(Array(suggestions.items.enumerated()), id: \.element.id) { idx, item in
                        if idx > 0 { Divider().opacity(0.4) }
                        Button {
                            applySuggestion(item, tokenStart: suggestions.tokenStart)
                        } label: {
                            switch item {
                            case let .member(m):
                                HStack(spacing: 10) {
                                    ZStack(alignment: .bottomTrailing) {
                                        ColibriAvatarView(
                                            initials: m.initials,
                                            remoteUrl: m.avatarUrl,
                                            localPath: m.avatarLocalPath,
                                            size: 26,
                                            cornerRadius: 13,
                                            background: Color(
                                                red: Double((m.avatarColor >> 16) & 0xFF) / 255.0,
                                                green: Double((m.avatarColor >> 8) & 0xFF) / 255.0,
                                                blue: Double(m.avatarColor & 0xFF) / 255.0
                                            )
                                        )
                                        Circle()
                                            .fill(colibriPresenceColor(for: m.onlineState))
                                            .frame(width: 8, height: 8)
                                    }
                                    VStack(alignment: .leading, spacing: 1) {
                                        Text(m.displayName).font(.colibri(.subheadline, weight: .semibold))
                                        Text("@\(m.handle)").font(.colibri(.caption2)).foregroundStyle(.secondary)
                                    }
                                    Spacer()
                                }
                                .padding(.horizontal, 12)
                                .padding(.vertical, 8)
                            case let .channel(c):
                                HStack(spacing: 10) {
                                    PhosphorIcon(name: "ic_phosphor_hash", size: 15).foregroundStyle(.secondary)
                                    VStack(alignment: .leading, spacing: 1) {
                                        Text("#\(c.name)").font(.colibri(.subheadline, weight: .semibold))
                                        if !c.topic.isEmpty {
                                            Text(c.topic)
                                                .font(.colibri(.caption2))
                                                .foregroundStyle(.secondary)
                                                .lineLimit(1)
                                        }
                                    }
                                    Spacer()
                                }
                                .padding(.horizontal, 12)
                                .padding(.vertical, 9)
                            case let .emoji(em):
                                HStack(spacing: 10) {
                                    ColibriEmojiImageView(
                                        shortcode: em.shortcode,
                                        remoteUrl: em.imageUrl,
                                        localPath: em.imageLocalPath,
                                        size: 24
                                    )
                                    VStack(alignment: .leading, spacing: 1) {
                                        Text(em.shortcode).font(.colibri(.subheadline, weight: .semibold))
                                        if let pack = em.packName, !pack.isEmpty {
                                            Text(pack)
                                                .font(.colibri(.caption2))
                                                .foregroundStyle(.secondary)
                                                .lineLimit(1)
                                        }
                                    }
                                    Spacer()
                                }
                                .padding(.horizontal, 12)
                                .padding(.vertical, 8)
                            }
                        }
                        .buttonStyle(.plain)
                    }
                }
                .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 18, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 18, style: .continuous)
                        .strokeBorder(.primary.opacity(0.12), lineWidth: 0.75)
                )
                .padding(.horizontal, 12)
            }

            VStack(spacing: 6) {
                if let editing = composer.editing {
                    HStack(spacing: 8) {
                        PhosphorIcon(name: "ic_phosphor_pencil_simple", size: 14)
                            .foregroundStyle(.tint)
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Editing message")
                                .font(.colibri(.caption, weight: .semibold))
                                .foregroundStyle(.tint)
                            Text(editing.originalText)
                                .font(.colibri(.caption2))
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                        }
                        Spacer()
                        Button {
                            onEvent(.editCleared)
                        } label: {
                            PhosphorIcon(name: "ic_phosphor_x", size: 15)
                                .foregroundStyle(.secondary)
                                .padding(4)
                        }
                    }
                    .padding(.horizontal, 14)
                    .padding(.top, 8)
                } else if let reply = composer.replyTo {
                    HStack(spacing: 8) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Replying to \(reply.authorName)")
                                .font(.colibri(.caption, weight: .semibold))
                                .foregroundStyle(.tint)
                            Text(reply.preview)
                                .font(.colibri(.caption2))
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                        }
                        Spacer()
                        Button {
                            onEvent(.replyCleared)
                        } label: {
                            PhosphorIcon(name: "ic_phosphor_x", size: 15)
                                .foregroundStyle(.secondary)
                                .padding(4)
                        }
                    }
                    .padding(.horizontal, 14)
                    .padding(.top, 8)
                }

                if !composer.pendingAttachments.isEmpty {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) {
                            ForEach(Array(composer.pendingAttachments.enumerated()), id: \.element.id) { idx, att in
                                ZStack(alignment: .topTrailing) {
                                    if att.isImage, let img = UIImage(contentsOfFile: att.localPath) {
                                        Image(uiImage: img)
                                            .resizable()
                                            .scaledToFill()
                                            .frame(width: 64, height: 64)
                                            .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                                    } else {
                                        HStack(spacing: 6) {
                                            PhosphorIcon(name: "ic_phosphor_paperclip", size: 15)
                                            Text(att.fileName).font(.colibri(.caption2)).lineLimit(1)
                                        }
                                        .padding(.horizontal, 10)
                                        .padding(.vertical, 12)
                                        .background(.secondary.opacity(0.16), in: RoundedRectangle(cornerRadius: 12))
                                    }

                                    Button {
                                        onEvent(.attachmentRemoved(index: idx))
                                    } label: {
                                        PhosphorIcon(name: "ic_phosphor_x", size: 10)
                                            .foregroundStyle(.white)
                                            .frame(width: 18, height: 18)
                                            .background(Circle().fill(Color.black.opacity(0.75)))
                                    }
                                    .padding(2)
                                }
                            }
                        }
                        .padding(.horizontal, 12)
                    }
                    .padding(.top, 6)
                }

                if toolbarExpanded {
                    VStack(spacing: 6) {
                        HStack(spacing: 6) {
                            formatButton("ic_phosphor_text_b") { wrapDraft("**", "**") }
                            formatButton("ic_phosphor_text_italic") { wrapDraft("*", "*") }
                            formatButton("ic_phosphor_text_strikethrough") { wrapDraft("~~", "~~") }
                            formatButton("ic_phosphor_code") { wrapDraft("`", "`") }
                            formatButton("ic_phosphor_at") { appendDraft("@") }
                            formatButton("ic_phosphor_hash") { appendDraft("#") }
                            Spacer()
                            Button(action: onOpenEmojiPicker) {
                                HStack(spacing: 4) {
                                    PhosphorIcon(name: "ic_phosphor_sparkle", size: 12)
                                    Text(emojiPacks.isEmpty ? "Emoji Packs" : "Packs (\(emojiPacks.count))")
                                        .font(.colibri(.caption2, weight: .semibold))
                                }
                                .foregroundStyle(.tint)
                                .padding(.horizontal, 8)
                                .padding(.vertical, 5)
                                .background(RoundedRectangle(cornerRadius: 8).fill(Color.accentColor.opacity(0.14)))
                            }
                            .buttonStyle(.plain)
                        }
                        if draft.count > 1500 {
                            HStack {
                                Spacer()
                                Text("\(draft.count)/\(composer.maxChars)")
                                    .font(.colibri(.caption2))
                                    .foregroundStyle(overLimit ? .red : .secondary)
                            }
                        }
                        Divider().opacity(0.35)
                    }
                    .padding(.horizontal, 10)
                    .padding(.top, 8)
                }

                HStack(alignment: .bottom, spacing: 4) {
                    PhotosPicker(selection: $pickedPhoto, matching: .images) {
                        PhosphorIcon(name: "ic_phosphor_plus", size: 17)
                            .frame(width: 34, height: 34)
                            .background(Circle().fill(Color.secondary.opacity(0.18)))
                    }
                    .disabled(!composer.enabled || isEditing)
                    .padding(.leading, 8)
                    .padding(.bottom, 5)

                    TextField(isEditing ? "Edit message…" : composer.placeholder, text: $draft, axis: .vertical)
                        .lineLimit(1...4)
                        .focused($isFocused)
                        .submitLabel(.send)
                        .onSubmit(submit)
                        .onChange(of: draft) { _, newValue in
                            onEvent(.composerDraftChanged(text: newValue))
                        }
                        .padding(.vertical, 9)
                        .padding(.horizontal, 4)

                    if !toolbarExpanded && draft.count > 1500 {
                        Text("\(draft.count)/\(composer.maxChars)")
                            .font(.colibri(.caption2))
                            .foregroundStyle(overLimit ? .red : .secondary)
                            .padding(.bottom, 12)
                    }

                    Button {
                        toolbarExpanded.toggle()
                    } label: {
                        PhosphorIcon(name: "ic_phosphor_text_b", size: 15)
                            .foregroundStyle(toolbarExpanded ? .tint : .secondary)
                            .frame(width: 30, height: 34)
                    }
                    .disabled(!composer.enabled)
                    .padding(.bottom, 5)

                    Button(action: onOpenEmojiPicker) {
                        PhosphorIcon(name: "ic_phosphor_smiley", size: 18)
                            .foregroundStyle(isEmojiPickerOpen ? .tint : .secondary)
                            .frame(width: 32, height: 34)
                            .background(
                                Circle().fill(isEmojiPickerOpen ? Color.accentColor.opacity(0.16) : Color.clear)
                            )
                    }
                    .disabled(!composer.enabled)
                    .padding(.bottom, 5)

                    Button(action: submit) {
                        PhosphorIcon(name: isEditing ? "ic_phosphor_check" : "ic_phosphor_arrow_up", size: 17)
                            .foregroundStyle(.white)
                            .frame(width: 34, height: 34)
                            .background(
                                Circle().fill(
                                    canSend
                                        ? Color(red: 0.345, green: 0.396, blue: 0.949)
                                        : Color.secondary.opacity(0.35)
                                )
                            )
                    }
                    .disabled(!canSend)
                    .padding(.trailing, 8)
                    .padding(.bottom, 5)
                }
            }
            .background {
                if #available(iOS 26.0, *) {
                    RoundedRectangle(cornerRadius: 24, style: .continuous)
                        .fill(.clear)
                        .glassEffect(.regular.interactive(), in: .rect(cornerRadius: 24))
                } else {
                    RoundedRectangle(cornerRadius: 24, style: .continuous)
                        .fill(.ultraThinMaterial)
                }
            }
            .overlay {
                RoundedRectangle(cornerRadius: 24, style: .continuous)
                    .strokeBorder(.primary.opacity(0.12), lineWidth: 0.75)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .background(
                GeometryReader { geo in
                    Color.clear
                        .onAppear {
                            onEvent(.composerHeightChanged(height: Float(geo.size.height)))
                        }
                        .onChange(of: geo.size.height) { _, newHeight in
                            onEvent(.composerHeightChanged(height: Float(newHeight)))
                        }
                }
            )
        }
        .onAppear {
            draft = composer.draftText
            lastSyncedRevision = composer.draftRevision
        }
        .onChange(of: composer.draftRevision) { _, rev in
            if rev != lastSyncedRevision {
                lastSyncedRevision = rev
                draft = composer.draftText
            }
        }
        .onChange(of: pendingEmojiInsert?.0) { _, _ in
            if let (_, snippet) = pendingEmojiInsert {
                appendDraft(snippet)
                onConsumeEmojiInsert()
            }
        }
        .onChange(of: pickedPhoto) { _, item in
            guard let item else { return }
            Task {
                if let path = await stagePickedImage(item) {
                    let name = URL(fileURLWithPath: path).lastPathComponent
                    onEvent(.attachmentAdded(localPath: path, fileName: name, mimeType: "image/jpeg"))
                }
                pickedPhoto = nil
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillChangeFrameNotification)) { note in
            guard let frame = note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect,
                  let duration = note.userInfo?[UIResponder.keyboardAnimationDurationUserInfoKey] as? Double else { return }
            let screenHeight = UIScreen.main.bounds.height
            let overlap = max(0, screenHeight - frame.origin.y)
            onEvent(.keyboardInsetChanged(
                height: Float(overlap),
                animationDurationMs: UInt32(duration * 1000.0)
            ))
        }
    }

    private func activeAutocomplete() -> (tokenStart: String.Index, items: [IosAutocompleteItem]) {
        let tokenStart: String.Index
        if let spaceIdx = draft.lastIndex(where: { $0.isWhitespace }) {
            tokenStart = draft.index(after: spaceIdx)
        } else {
            tokenStart = draft.startIndex
        }
        let token = String(draft[tokenStart...])
        if token.hasPrefix("@"), token.count <= 48 {
            let q = String(token.dropFirst()).lowercased()
            let hits = members.filter {
                q.isEmpty || $0.handle.lowercased().contains(q) || $0.displayName.lowercased().contains(q)
            }.prefix(5).map(IosAutocompleteItem.member)
            return (tokenStart, Array(hits))
        }
        if token.hasPrefix("#"), token.count <= 48 {
            let q = String(token.dropFirst()).lowercased()
            let hits = channels.filter {
                $0.kind == .text && (q.isEmpty || $0.name.lowercased().contains(q))
            }.prefix(5).map(IosAutocompleteItem.channel)
            return (tokenStart, Array(hits))
        }
        if token.hasPrefix(":"), token.count >= 2, token.count <= 33, !token.dropFirst().contains(":") {
            let q = String(token.dropFirst()).lowercased()
            let hits = customEmojis.filter {
                $0.name.lowercased().contains(q) || $0.shortcode.lowercased().contains(q)
            }.prefix(6).map(IosAutocompleteItem.emoji)
            return (tokenStart, Array(hits))
        }
        return (draft.endIndex, [])
    }

    private func applySuggestion(_ item: IosAutocompleteItem, tokenStart: String.Index) {
        let replacement: String
        switch item {
        case let .member(m): replacement = "@\(m.handle) "
        case let .channel(c): replacement = "#\(c.name) "
        case let .emoji(e): replacement = "\(e.shortcode) "
        }
        draft = String(draft[..<tokenStart]) + replacement
    }

    private func formatButton(_ icon: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            PhosphorIcon(name: icon, size: 15)
                .frame(width: 32, height: 30)
                .background(.secondary.opacity(0.14), in: RoundedRectangle(cornerRadius: 8))
        }
        .buttonStyle(.plain)
    }

    private func wrapDraft(_ prefix: String, _ suffix: String) {
        draft.append(prefix)
        draft.append(suffix)
    }

    private func appendDraft(_ snippet: String) {
        draft.append(snippet)
    }

    private func submit() {
        let trimmed = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard composer.enabled, draft.count <= composer.maxChars,
              (!trimmed.isEmpty || !composer.pendingAttachments.isEmpty) else { return }
        onEvent(.composerSubmitted(text: trimmed))
        draft = ""
    }
}
