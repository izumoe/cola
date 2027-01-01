import AVFoundation
import PhotosUI
import SwiftUI
import UIKit
import UniformTypeIdentifiers


func colaPresenceColor(for onlineState: String) -> Color {
    switch onlineState.lowercased() {
    case "online":
        return Color(red: 0x23 / 255.0, green: 0xA5 / 255.0, blue: 0x5A / 255.0)
    case "away", "idle":
        return Color(red: 0xF0 / 255.0, green: 0xB2 / 255.0, blue: 0x32 / 255.0)
    case "dnd", "busy":
        return Color(red: 0xED / 255.0, green: 0x42 / 255.0, blue: 0x45 / 255.0)
    default:
        return Color(red: 0x80 / 255.0, green: 0x84 / 255.0, blue: 0x8E / 255.0)
    }
}

private func parseHexRGB(_ hex: String?) -> (Double, Double, Double)? {
    guard let raw = hex?.trimmingCharacters(in: .whitespacesAndNewlines) else { return nil }
    let clean = raw.hasPrefix("#") ? String(raw.dropFirst()) : raw
    guard clean.count == 6, let value = UInt64(clean, radix: 16) else { return nil }
    let r = Double((value >> 16) & 0xFF) / 255.0
    let g = Double((value >> 8) & 0xFF) / 255.0
    let b = Double(value & 0xFF) / 255.0
    return (r, g, b)
}

func colaColor(fromHex hex: String?) -> Color? {
    guard let (r, g, b) = parseHexRGB(hex) else { return nil }
    return Color(red: r, green: g, blue: b)
}

func isLightHex(_ hex: String?) -> Bool {
    guard let (r, g, b) = parseHexRGB(hex) else { return false }
    return (0.299 * r + 0.587 * g + 0.114 * b) > 0.62
}

let presenceChoices: [(String, String)] = [
    ("online", "Online"),
    ("away", "Away"),
    ("dnd", "DND"),
    ("offline", "Offline"),
]

let accentSwatches: [String] = [
    "#D97736", "#23A55A", "#E91E63", "#F0B232", "#38BDF8", "#9B59B6", "#ED4245",
]

let bannerSwatches: [String] = [
    "#9A3412", "#141416", "#1C1C1F", "#0F4C81", "#1B4332", "#5A189A", "#7F1D1D",
]

let quickReactions: [String] = ["👍", "❤️", "😂", "🔥", "🎉", "👀", "⚡"]


struct ColaRichTextPreview: View {
    let text: String
    let spans: [RichTextSpanModel]
    let isDark: Bool
    var lineLimit: Int = 2

    @State private var emojiImages: [String: UIImage] = [:]

    private var emojiTargets: [(key: String, localPath: String?, remoteUrl: String?)] {
        var seen = Set<String>()
        var out: [(String, String?, String?)] = []
        for span in spans where span.customEmojiUrl != nil || span.customEmojiLocalPath != nil {
            let key = span.customEmojiLocalPath ?? span.customEmojiUrl ?? ""
            if !key.isEmpty && seen.insert(key).inserted {
                out.append((key, span.customEmojiLocalPath, span.customEmojiUrl))
            }
        }
        return out
    }

    private var taskId: String {
        emojiTargets.map(\.key).joined(separator: "|")
    }

    var body: some View {
        renderedText
            .font(.cola(.subheadline))
            .foregroundStyle(.primary.opacity(0.88))
            .lineLimit(lineLimit)
            .task(id: taskId) {
                let targets = emojiTargets
                guard !targets.isEmpty else { return }
                var loaded: [String: UIImage] = [:]
                for target in targets {
                    guard let url = resolveMediaURL(localPath: target.localPath, remoteUrl: target.remoteUrl) else {
                        continue
                    }
                    let cacheKey = url.absoluteString as NSString
                    let rawImage: UIImage?
                    if let cached = colaAnimatedImageCache.object(forKey: cacheKey) {
                        rawImage = cached
                    } else {
                        rawImage = await Task.detached(priority: .userInitiated) {
                            let data: Data?
                            if url.isFileURL {
                                data = try? Data(contentsOf: url)
                            } else {
                                data = try? await URLSession.shared.data(from: url).0
                            }
                            guard let data, data.count <= 4 * 1024 * 1024 else { return nil }
                            return decodeColaImage(data: data)
                        }.value
                        if let rawImage {
                            colaAnimatedImageCache.setObject(rawImage, forKey: cacheKey)
                        }
                    }
                    if let rawImage {
                        loaded[target.key] = Self.scaleInlineEmoji(rawImage, size: 16)
                    }
                }
                if !loaded.isEmpty {
                    emojiImages = loaded
                }
            }
    }

    private var renderedText: Text {
        guard !spans.isEmpty else { return Text(text) }
        let utf8 = text.utf8
        let total = utf8.count
        var cursor = 0
        var result = Text("")

        for span in spans.sorted(by: { $0.byteStart < $1.byteStart }) {
            let start = max(0, min(span.byteStart, total))
            let end = max(start, min(span.byteEnd, total))
            if start > cursor, let plain = sliceUTF8(utf8, from: cursor, to: start) {
                result = result + Text(plain)
            }
            if span.customEmojiUrl != nil || span.customEmojiLocalPath != nil {
                let key = span.customEmojiLocalPath ?? span.customEmojiUrl ?? ""
                if let img = emojiImages[key] {
                    result = result + Text(Image(uiImage: img)).baselineOffset(-3)
                } else {
                    let fallback = span.customEmojiName.map { ":\($0.trimmingCharacters(in: CharacterSet(charactersIn: ":"))):" }
                        ?? sliceUTF8(utf8, from: start, to: end)
                        ?? ":emoji:"
                    result = result + Text(fallback).foregroundStyle(.secondary)
                }
            } else if let rawSlice = sliceUTF8(utf8, from: start, to: end) {
                let display = span.timeLabel ?? rawSlice
                var attr = AttributedString(display)
                if span.code {
                    attr.backgroundColor = isDark
                        ? Color.white.opacity(0.10)
                        : Color.black.opacity(0.06)
                } else if span.timeLabel != nil {
                    attr.backgroundColor = isDark
                        ? Color.white.opacity(0.12)
                        : Color.black.opacity(0.07)
                } else if span.spoiler {
                    attr.backgroundColor = isDark
                        ? Color.white.opacity(0.16)
                        : Color.black.opacity(0.12)
                }
                var piece = Text(attr)
                if span.code {
                    piece = piece.font(.system(.footnote, design: .monospaced))
                }
                if span.bold || span.mentionKind != nil {
                    piece = piece.bold()
                }
                if span.italic {
                    piece = piece.italic()
                }
                if span.underline {
                    piece = piece.underline()
                }
                if span.strikethrough {
                    piece = piece.strikethrough()
                }
                if span.spoiler {
                    piece = piece.foregroundStyle(.secondary)
                } else if span.mentionKind != nil {
                    piece = piece.foregroundStyle(ColaTheme.accent)
                } else if span.linkUrl != nil {
                    piece = piece.foregroundStyle(
                        isDark ? Color(red: 0.35, green: 0.68, blue: 1.0) : .blue
                    )
                }
                result = result + piece
            }
            cursor = max(cursor, end)
        }
        if cursor < total, let tail = sliceUTF8(utf8, from: cursor, to: total) {
            result = result + Text(tail)
        }
        return result
    }

    private func sliceUTF8(_ utf8: String.UTF8View, from startByte: Int, to endByte: Int) -> String? {
        guard startByte < endByte,
              let s = utf8.index(utf8.startIndex, offsetBy: startByte, limitedBy: utf8.endIndex),
              let e = utf8.index(utf8.startIndex, offsetBy: endByte, limitedBy: utf8.endIndex)
        else { return nil }
        return String(decoding: utf8[s..<e], as: UTF8.self)
    }

    private static func scaleInlineEmoji(_ source: UIImage, size: CGFloat) -> UIImage {
        let frame = source.images?.first ?? source
        let target = CGSize(width: size, height: size)
        let renderer = UIGraphicsImageRenderer(size: target)
        return renderer.image { _ in
            let w = frame.size.width
            let h = frame.size.height
            guard w > 0, h > 0 else {
                frame.draw(in: CGRect(origin: .zero, size: target))
                return
            }
            let scale = min(size / w, size / h)
            let drawSize = CGSize(width: w * scale, height: h * scale)
            let origin = CGPoint(x: (size - drawSize.width) / 2, y: (size - drawSize.height) / 2)
            frame.draw(in: CGRect(origin: origin, size: drawSize))
        }
    }
}


struct StagedPickedMedia {
    let localPath: String
    let fileName: String
    let mimeType: String
}

private struct PickedVideoFile: Transferable {
    let url: URL

    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(contentType: .movie) { movie in
            SentTransferredFile(movie.url)
        } importing: { received in
            let dir = FileManager.default.temporaryDirectory.appendingPathComponent("cola_uploads", isDirectory: true)
            try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            let ext = received.file.pathExtension.isEmpty ? "mp4" : received.file.pathExtension.lowercased()
            let dest = dir.appendingPathComponent("\(UUID().uuidString).\(ext)")
            if FileManager.default.fileExists(atPath: dest.path) {
                try? FileManager.default.removeItem(at: dest)
            }
            try FileManager.default.copyItem(at: received.file, to: dest)
            return Self(url: dest)
        }
    }
}

func stagePickedMedia(_ item: PhotosPickerItem) async -> StagedPickedMedia? {
    if item.supportedContentTypes.contains(where: { $0.conforms(to: .movie) }),
       let movie = try? await item.loadTransferable(type: PickedVideoFile.self) {
        let size = (try? movie.url.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0
        guard size > 0, size <= 50 * 1024 * 1024 else {
            try? FileManager.default.removeItem(at: movie.url)
            return nil
        }
        let ext = movie.url.pathExtension.lowercased()
        let mime = (ext == "mov" || ext == "qt") ? "video/quicktime" : "video/mp4"
        return StagedPickedMedia(
            localPath: movie.url.path,
            fileName: movie.url.lastPathComponent,
            mimeType: mime
        )
    }

    guard let path = await stagePickedImage(item) else { return nil }
    let fileUrl = URL(fileURLWithPath: path)
    let mime = fileUrl.pathExtension.lowercased() == "gif" ? "image/gif" : "image/jpeg"
    return StagedPickedMedia(
        localPath: path,
        fileName: fileUrl.lastPathComponent,
        mimeType: mime
    )
}

func videoThumbnailImage(forPath path: String) -> UIImage? {
    let url = URL(fileURLWithPath: path)
    let asset = AVURLAsset(url: url)
    let generator = AVAssetImageGenerator(asset: asset)
    generator.appliesPreferredTrackTransform = true
    generator.maximumSize = CGSize(width: 256, height: 256)
    guard let cgImage = try? generator.copyCGImage(at: .zero, actualTime: nil) else {
        return nil
    }
    return UIImage(cgImage: cgImage)
}

private func isGifData(_ data: Data) -> Bool {
    guard data.count >= 4 else { return false }
    let prefix = data.prefix(4)
    return prefix.elementsEqual([0x47, 0x49, 0x46, 0x38])
}

func stagePickedImage(_ item: PhotosPickerItem) async -> String? {
    guard let data = try? await item.loadTransferable(type: Data.self),
          !data.isEmpty,
          data.count <= 8 * 1024 * 1024 else {
        return nil
    }
    let isGif = item.supportedContentTypes.contains(where: { $0.conforms(to: .gif) }) || isGifData(data)
    let payload: Data
    let ext: String
    if isGif {
        payload = data
        ext = "gif"
    } else {
        guard let image = UIImage(data: data),
              let jpeg = image.jpegData(compressionQuality: 0.88),
              !jpeg.isEmpty,
              jpeg.count <= 8 * 1024 * 1024 else {
            return nil
        }
        payload = jpeg
        ext = "jpg"
    }
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent("cola_uploads", isDirectory: true)
    try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    let fileUrl = dir.appendingPathComponent("\(UUID().uuidString).\(ext)")
    do {
        try payload.write(to: fileUrl, options: .atomic)
        return fileUrl.path
    } catch {
        return nil
    }
}


func memberPresenceRank(_ onlineState: String) -> Int {
    switch onlineState.lowercased() {
    case "online": return 0
    case "away", "idle": return 1
    case "dnd", "busy": return 2
    default: return 3
    }
}

func memberPresenceColor(_ onlineState: String) -> Color {
    switch onlineState.lowercased() {
    case "online": return Color(red: 0.14, green: 0.65, blue: 0.35)
    case "away", "idle": return Color(red: 0.94, green: 0.70, blue: 0.20)
    case "dnd", "busy": return Color(red: 0.93, green: 0.26, blue: 0.27)
    default: return Color(red: 0.50, green: 0.52, blue: 0.56)
    }
}

