import SwiftUI

@main
struct ColaApp: App {
    @StateObject private var bridge = ColaBridge()
    @Environment(\.scenePhase) private var scenePhase

    var body: some Scene {
        WindowGroup {
            NavigationShell(bridge: bridge)
                .font(.cola(.body))
                .tint(ColaTheme.accent)
                #if DEBUG
                .onAppear {
                    if ProcessInfo.processInfo.arguments.contains("--demo") {
                        bridge.dispatch(.enterDemoMode)
                    }
                }
                #endif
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
                cola_ios_on_resume()
            case .inactive:
                gpui_ios_will_resign_active(nil)
            case .background:
                cola_ios_on_pause()
                gpui_ios_did_enter_background(nil)
            @unknown default:
                break
            }
        }
    }
}
