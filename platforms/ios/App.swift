import SwiftUI

@main
struct ColibriMobileApp: App {
    @StateObject private var bridge = ColibriBridge()
    @Environment(\.scenePhase) private var scenePhase

    var body: some Scene {
        WindowGroup {
            NavigationShell(bridge: bridge)
                .font(.colibri(.body))
                .onOpenURL { url in
                    if url.scheme == "social.colibri" {
                        bridge.dispatch(.authCallbackReceived(url: url.absoluteString))
                    }
                }
        }
        .onChange(of: scenePhase) { _, phase in
            switch phase {
            case .active:
                gpui_ios_did_become_active(nil)
            case .inactive:
                gpui_ios_will_resign_active(nil)
            case .background:
                gpui_ios_did_enter_background(nil)
            @unknown default:
                break
            }
        }
    }
}
