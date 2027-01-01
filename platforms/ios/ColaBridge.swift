import AuthenticationServices
import Combine
import Foundation
import UIKit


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
