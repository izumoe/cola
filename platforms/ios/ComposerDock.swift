import PhotosUI
import SwiftUI
import UIKit
import UniformTypeIdentifiers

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

private struct ComposerCardChromeModifier: ViewModifier {
    let isDark: Bool
    let useOwnGlass: Bool

    @ViewBuilder
    func body(content: Content) -> some View {
        if useOwnGlass {
            content.colaGlassRoundedRect(isDark: isDark, cornerRadius: 25)
        } else {
            content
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
    var isDark: Bool = true
    var onOpenEmojiPicker: () -> Void = {}
    var isEmojiPickerOpen: Bool = false
    var pendingEmojiInsert: (UInt64, String)? = nil
    var onConsumeEmojiInsert: () -> Void = {}
    var onKeyboardHeightChanged: (CGFloat) -> Void = { _ in }
    var useOwnGlassBackground: Bool = true
    let onEvent: (HostEvent) -> Void

    @AppStorage("cola.showFormattingToolbar") private var defaultFormattingToolbar = false
    @State private var draft: String = ""
    @State private var lastSyncedRevision: UInt64 = 0
    @State private var toolbarExpanded: Bool = false
    @State private var pickedPhotos: [PhotosPickerItem] = []
    @State private var attachmentThumbnails: [String: UIImage] = [:]
    @State private var editingAttachmentIndex: Int? = nil
    @State private var editAltText: String = ""
    @State private var editSpoiler: Bool = false
    @State private var showPhotosPicker: Bool = false
    @State private var showFileImporter: Bool = false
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
                                        ColaAvatarView(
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
                                            .fill(colaPresenceColor(for: m.onlineState))
                                            .frame(width: 8, height: 8)
                                    }
                                    VStack(alignment: .leading, spacing: 1) {
                                        Text(m.displayName).font(.cola(.subheadline, weight: .semibold))
                                        Text("@\(m.handle)").font(.cola(.caption2)).foregroundStyle(.secondary)
                                    }
                                    Spacer()
                                }
                                .padding(.horizontal, 12)
                                .padding(.vertical, 8)
                            case let .channel(c):
                                HStack(spacing: 10) {
                                    PhosphorIcon(name: "ic_phosphor_hash", size: 15).foregroundStyle(.secondary)
                                    VStack(alignment: .leading, spacing: 1) {
                                        Text("#\(c.name)").font(.cola(.subheadline, weight: .semibold))
                                        if !c.topic.isEmpty {
                                            Text(c.topic)
                                                .font(.cola(.caption2))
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
                                    ColaEmojiImageView(
                                        shortcode: em.shortcode,
                                        remoteUrl: em.imageUrl,
                                        localPath: em.imageLocalPath,
                                        size: 24
                                    )
                                    VStack(alignment: .leading, spacing: 1) {
                                        Text(em.shortcode).font(.cola(.subheadline, weight: .semibold))
                                        if let pack = em.packName, !pack.isEmpty {
                                            Text(pack)
                                                .font(.cola(.caption2))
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
                .background(
                    ColaTheme.surface(isDark: isDark).opacity(0.96),
                    in: RoundedRectangle(cornerRadius: 18, style: .continuous)
                )
                .overlay(
                    RoundedRectangle(cornerRadius: 18, style: .continuous)
                        .strokeBorder(.primary.opacity(0.12), lineWidth: 0.75)
                )
                .padding(.horizontal, 12)
            }

            VStack(spacing: 6) {
                replyOrEditBanner
                pendingAttachmentStrip
                if toolbarExpanded {
                    formattingToolbar(overLimit: overLimit)
                }
                composerInputRow(isEditing: isEditing, overLimit: overLimit, canSend: canSend)
            }
            .modifier(ComposerCardChromeModifier(isDark: isDark, useOwnGlass: useOwnGlassBackground))
            .simultaneousGesture(
                DragGesture(minimumDistance: 12)
                    .onChanged { value in
                        if value.translation.height > 20 && value.translation.height > abs(value.translation.width) * 1.25 {
                            isFocused = false
                        }
                    }
            )
            .padding(.horizontal, useOwnGlassBackground ? 12 : 0)
            .padding(.top, useOwnGlassBackground ? 6 : 0)
            .padding(.bottom, useOwnGlassBackground ? 8 : 0)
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
            toolbarExpanded = defaultFormattingToolbar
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
        .onChange(of: pickedPhotos) { _, items in
            guard !items.isEmpty else { return }
            let batch = items
            pickedPhotos = []
            Task {
                for item in batch {
                    if let media = await stagePickedMedia(item) {
                        onEvent(.attachmentAdded(localPath: media.localPath, fileName: media.fileName, mimeType: media.mimeType))
                    }
                }
            }
        }
        .sheet(
            isPresented: Binding(
                get: { editingAttachmentIndex != nil },
                set: { if !$0 { editingAttachmentIndex = nil } }
            )
        ) {
            NavigationStack {
                Form {
                    Section("Alt text") {
                        TextField("Describe this image or video", text: $editAltText, axis: .vertical)
                            .lineLimit(3...6)
                    }
                    Section {
                        Toggle("Mark as spoiler", isOn: $editSpoiler)
                    }
                }
                .navigationTitle("Attachment options")
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) {
                        Button("Cancel") {
                            editingAttachmentIndex = nil
                        }
                    }
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Save") {
                            if let idx = editingAttachmentIndex {
                                onEvent(.attachmentUpdated(index: idx, alt: editAltText, spoiler: editSpoiler))
                            }
                            editingAttachmentIndex = nil
                        }
                    }
                }
            }
            .presentationDetents([.medium])
        }
        .photosPicker(
            isPresented: $showPhotosPicker,
            selection: $pickedPhotos,
            maxSelectionCount: max(1, 4 - composer.pendingAttachments.count),
            matching: .any(of: [.images, .videos])
        )
        .fileImporter(
            isPresented: $showFileImporter,
            allowedContentTypes: [.item],
            allowsMultipleSelection: true
        ) { result in
            guard case let .success(urls) = result else { return }
            let remaining = max(0, 4 - composer.pendingAttachments.count)
            guard remaining > 0 else { return }
            let uploadsDir = FileManager.default.temporaryDirectory
                .appendingPathComponent("cola_uploads", isDirectory: true)
            try? FileManager.default.createDirectory(at: uploadsDir, withIntermediateDirectories: true)
            for url in urls.prefix(remaining) {
                let accessed = url.startAccessingSecurityScopedResource()
                defer { if accessed { url.stopAccessingSecurityScopedResource() } }
                let fileName = url.lastPathComponent
                let dest = uploadsDir.appendingPathComponent("\(UUID().uuidString)-\(fileName)")
                do {
                    if FileManager.default.fileExists(atPath: dest.path) {
                        try FileManager.default.removeItem(at: dest)
                    }
                    try FileManager.default.copyItem(at: url, to: dest)
                    let mime = UTType(filenameExtension: url.pathExtension)?.preferredMIMEType ?? "application/octet-stream"
                    onEvent(.attachmentAdded(localPath: dest.path, fileName: fileName, mimeType: mime))
                } catch {
                    continue
                }
            }
        }
        .task(id: composer.pendingAttachments.map(\.localPath)) {
            let attachments = composer.pendingAttachments
            let activePaths = Set(attachments.map(\.localPath))
            attachmentThumbnails = attachmentThumbnails.filter { activePaths.contains($0.key) }

            let missing = attachments.filter { attachmentThumbnails[$0.localPath] == nil }
            guard !missing.isEmpty else { return }

            let loaded = await Task.detached(priority: .userInitiated) { () -> [String: UIImage] in
                var result: [String: UIImage] = [:]
                for att in missing {
                    if att.isImage, let img = UIImage(contentsOfFile: att.localPath) {
                        result[att.localPath] = img
                    } else if ["mp4", "mov", "m4v"].contains(URL(fileURLWithPath: att.fileName).pathExtension.lowercased()),
                              let thumb = videoThumbnailImage(forPath: att.localPath) {
                        result[att.localPath] = thumb
                    }
                }
                return result
            }.value

            if !Task.isCancelled && !loaded.isEmpty {
                for (path, image) in loaded {
                    attachmentThumbnails[path] = image
                }
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillChangeFrameNotification)) { note in
            guard let frame = note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect,
                  let duration = note.userInfo?[UIResponder.keyboardAnimationDurationUserInfoKey] as? Double else { return }
            let screenHeight = UIScreen.main.bounds.height
            let overlap = max(0, screenHeight - frame.origin.y)
            onKeyboardHeightChanged(overlap)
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

    @ViewBuilder
    private var replyOrEditBanner: some View {
        if let editing = composer.editing {
            HStack(spacing: 8) {
                PhosphorIcon(name: "ic_phosphor_pencil_simple", size: 14)
                    .foregroundStyle(ColaTheme.accent)
                VStack(alignment: .leading, spacing: 2) {
                    Text("Editing message")
                        .font(.cola(.caption, weight: .semibold))
                        .foregroundStyle(ColaTheme.accent)
                    Text(editing.originalText)
                        .font(.cola(.caption2))
                        .foregroundStyle(Color.secondary)
                        .lineLimit(1)
                }
                Spacer()
                Button {
                    onEvent(.editCleared)
                } label: {
                    PhosphorIcon(name: "ic_phosphor_x", size: 15)
                        .foregroundStyle(Color.secondary)
                        .padding(4)
                }
            }
            .padding(.horizontal, 14)
            .padding(.top, 8)
        } else if let reply = composer.replyTo {
            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Replying to \(reply.authorName)")
                        .font(.cola(.caption, weight: .semibold))
                        .foregroundStyle(ColaTheme.accent)
                    Text(reply.preview)
                        .font(.cola(.caption2))
                        .foregroundStyle(Color.secondary)
                        .lineLimit(1)
                }
                Spacer()
                Button {
                    onEvent(.replyCleared)
                } label: {
                    PhosphorIcon(name: "ic_phosphor_x", size: 15)
                        .foregroundStyle(Color.secondary)
                        .padding(4)
                }
            }
            .padding(.horizontal, 14)
            .padding(.top, 8)
        }
    }

    @ViewBuilder
    private var pendingAttachmentStrip: some View {
        if !composer.pendingAttachments.isEmpty {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    ForEach(Array(composer.pendingAttachments.enumerated()), id: \.element.id) { idx, att in
                        ZStack(alignment: .topTrailing) {
                            Button {
                                editAltText = att.alt
                                editSpoiler = att.spoiler
                                editingAttachmentIndex = idx
                            } label: {
                                ZStack(alignment: .bottomLeading) {
                                    if att.isImage {
                                        if let img = attachmentThumbnails[att.localPath] {
                                            Image(uiImage: img)
                                                .resizable()
                                                .scaledToFill()
                                                .frame(width: 64, height: 64)
                                                .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                                        } else {
                                            RoundedRectangle(cornerRadius: 12, style: .continuous)
                                                .fill(Color.secondary.opacity(0.24))
                                                .frame(width: 64, height: 64)
                                        }
                                    } else if ["mp4", "mov", "m4v"].contains(URL(fileURLWithPath: att.fileName).pathExtension.lowercased()) {
                                        ZStack {
                                            if let thumb = attachmentThumbnails[att.localPath] {
                                                Image(uiImage: thumb)
                                                    .resizable()
                                                    .scaledToFill()
                                                    .frame(width: 64, height: 64)
                                                    .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                                            } else {
                                                RoundedRectangle(cornerRadius: 12, style: .continuous)
                                                    .fill(Color.secondary.opacity(0.24))
                                                    .frame(width: 64, height: 64)
                                            }
                                            Image(systemName: "play.fill")
                                                .font(.system(size: 16, weight: .bold))
                                                .foregroundStyle(.white)
                                                .padding(7)
                                                .background(Circle().fill(Color.black.opacity(0.55)))
                                        }
                                    } else {
                                        HStack(spacing: 6) {
                                            PhosphorIcon(
                                                name: att.mimeType.hasPrefix("audio/") ? "ic_phosphor_speaker_high" : "ic_phosphor_paperclip",
                                                size: 15
                                            )
                                            Text(att.fileName).font(.cola(.caption2)).lineLimit(1)
                                        }
                                        .padding(.horizontal, 10)
                                        .padding(.vertical, 12)
                                        .background(.secondary.opacity(0.16), in: RoundedRectangle(cornerRadius: 12))
                                    }

                                    if att.spoiler || !att.alt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                                        HStack(spacing: 3) {
                                            if !att.alt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                                                Text("ALT")
                                                    .font(.cola(size: 8, weight: .bold))
                                                    .foregroundStyle(.white)
                                                    .padding(.horizontal, 4)
                                                    .padding(.vertical, 1.5)
                                                    .background(Capsule().fill(Color.black.opacity(0.75)))
                                            }
                                            if att.spoiler {
                                                Text("SPOILER")
                                                    .font(.cola(size: 8, weight: .bold))
                                                    .foregroundStyle(.white)
                                                    .padding(.horizontal, 4)
                                                    .padding(.vertical, 1.5)
                                                    .background(Capsule().fill(Color.red.opacity(0.85)))
                                            }
                                        }
                                        .padding(4)
                                    }
                                }
                            }
                            .buttonStyle(.plain)

                            Button {
                                deleteStagedUploadIfOwned(at: att.localPath)
                                attachmentThumbnails.removeValue(forKey: att.localPath)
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
    }

    private func deleteStagedUploadIfOwned(at path: String) {
        let uploadsDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("cola_uploads", isDirectory: true)
            .standardizedFileURL
            .resolvingSymlinksInPath()
        let fileUrl = URL(fileURLWithPath: path)
            .standardizedFileURL
            .resolvingSymlinksInPath()
        let prefix = uploadsDir.path.hasSuffix("/") ? uploadsDir.path : uploadsDir.path + "/"
        guard fileUrl.path.hasPrefix(prefix) else { return }
        try? FileManager.default.removeItem(at: fileUrl)
    }

    private func formattingToolbar(overLimit: Bool) -> some View {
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
                            .font(.cola(.caption2, weight: .semibold))
                    }
                    .foregroundStyle(ColaTheme.accent)
                    .padding(.horizontal, 8)
                    .padding(.vertical, 5)
                    .background(RoundedRectangle(cornerRadius: 8).fill(ColaTheme.accent.opacity(0.14)))
                }
                .buttonStyle(.plain)
            }
            if draft.count > 1500 {
                HStack {
                    Spacer()
                    Text("\(draft.count)/\(composer.maxChars)")
                        .font(.cola(.caption2))
                        .foregroundStyle(overLimit ? .red : .secondary)
                }
            }
            Divider().opacity(0.35)
        }
        .padding(.horizontal, 10)
        .padding(.top, 8)
    }

    private func composerInputRow(isEditing: Bool, overLimit: Bool, canSend: Bool) -> some View {
        HStack(alignment: .bottom, spacing: 6) {
            Menu {
                Button {
                    showPhotosPicker = true
                } label: {
                    Label("Photos & Videos", systemImage: "photo.on.rectangle")
                }
                Button {
                    showFileImporter = true
                } label: {
                    Label("Files & Audio", systemImage: "doc")
                }
            } label: {
                PhosphorIcon(name: "ic_phosphor_plus", size: 18)
                    .foregroundStyle(.primary)
                    .frame(width: 38, height: 38)
                    .background(Circle().fill(Color.secondary.opacity(0.20)))
            }
            .disabled(!composer.enabled || isEditing || composer.pendingAttachments.count >= 4)

            TextField(
                "",
                text: $draft,
                prompt: Text(isEditing ? "Edit message…" : composer.placeholder)
                    .foregroundStyle(Color.primary.opacity(isDark ? 0.58 : 0.52)),
                axis: .vertical
            )
                .id("cola-composer-textfield")
                .font(.cola(.body))
                .lineLimit(1...5)
                .focused($isFocused)
                .submitLabel(.send)
                .onSubmit(submit)
                .onChange(of: draft) { _, newValue in
                    onEvent(.composerDraftChanged(text: newValue))
                }
                .frame(minHeight: 38)
                .padding(.horizontal, 4)

            if !toolbarExpanded && draft.count > 1500 {
                Text("\(draft.count)/\(composer.maxChars)")
                    .font(.cola(.caption2))
                    .foregroundStyle(overLimit ? .red : .secondary)
                    .frame(height: 38)
            }

            Button {
                toolbarExpanded.toggle()
            } label: {
                Text("Aa")
                    .font(.cola(size: 14, weight: .semibold))
                    .foregroundStyle(toolbarExpanded ? ColaTheme.accent : Color.primary.opacity(isDark ? 0.72 : 0.65))
                    .frame(width: 36, height: 38)
            }
            .accessibilityLabel(toolbarExpanded ? "Hide formatting tools" : "Show formatting tools")
            .disabled(!composer.enabled)

            Button(action: onOpenEmojiPicker) {
                PhosphorIcon(name: "ic_phosphor_smiley", size: 20)
                    .foregroundStyle(isEmojiPickerOpen ? ColaTheme.accent : Color.primary.opacity(isDark ? 0.72 : 0.65))
                    .frame(width: 36, height: 38)
                    .background(
                        Circle().fill(isEmojiPickerOpen ? ColaTheme.accent.opacity(0.16) : Color.clear)
                    )
            }
            .disabled(!composer.enabled)

            Button(action: submit) {
                PhosphorIcon(name: isEditing ? "ic_phosphor_check" : "ic_phosphor_arrow_up", size: 18)
                    .foregroundStyle(.white)
                    .frame(width: 38, height: 38)
                    .background(
                        Circle().fill(
                            canSend
                                ? ColaTheme.accent
                                : Color.secondary.opacity(0.32)
                        )
                    )
            }
            .disabled(!canSend)
        }
        .padding(.horizontal, 8)
        .padding(.vertical, 6)
    }
}

#if DEBUG
#Preview("Composer — Default") {
    ZStack(alignment: .bottom) {
        ColaTheme.canvas(isDark: true).ignoresSafeArea()
        ComposerDock(
            composer: ColaPreviewData.composerDefault,
            members: ColaPreviewData.members,
            channels: ColaPreviewData.channels,
            customEmojis: ColaPreviewData.customEmojis,
            emojiPacks: ColaPreviewData.emojiPacks,
            isDark: true,
            onEvent: { _ in }
        )
    }
    .preferredColorScheme(.dark)
}

#Preview("Composer — Replying") {
    ZStack(alignment: .bottom) {
        ColaTheme.canvas(isDark: true).ignoresSafeArea()
        ComposerDock(
            composer: ColaPreviewData.composerReplying,
            members: ColaPreviewData.members,
            channels: ColaPreviewData.channels,
            customEmojis: ColaPreviewData.customEmojis,
            emojiPacks: ColaPreviewData.emojiPacks,
            isDark: true,
            onEvent: { _ in }
        )
    }
    .preferredColorScheme(.dark)
}
#endif
