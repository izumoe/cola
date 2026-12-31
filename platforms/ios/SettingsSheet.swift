import SwiftUI

struct SettingsSheetView: View {
    let snapshot: ViewSnapshot
    let onEvent: (HostEvent) -> Void
    let onDismiss: () -> Void
    var isEmbedded: Bool = false

    @AppStorage("cola.compactChannels") private var compactChannels = false
    @AppStorage("cola.showChannelTopics") private var showChannelTopics = false
    @AppStorage("cola.edgeSwipeDrawer") private var edgeSwipeDrawer = true
    @AppStorage("cola.hapticsEnabled") private var hapticsEnabled = true
    @AppStorage("cola.showFormattingToolbar") private var showFormattingToolbar = false
    @AppStorage("cola.animateGifs") private var animateGifs = true
    @State private var cacheSizeBytes: Int64 = 0

    var body: some View {
        NavigationStack {
            Form {
                Section("Appearance") {
                    Picker("Theme", selection: Binding(
                        get: { snapshot.isDark },
                        set: { onEvent(.themeChanged(isDark: $0)) }
                    )) {
                        Text("Dark").tag(true)
                        Text("Light").tag(false)
                    }
                    .pickerStyle(.menu)

                    Toggle("Compact channel list", isOn: $compactChannels)
                    Toggle("Show channel topic in header", isOn: $showChannelTopics)
                    Toggle("Animate GIFs", isOn: $animateGifs)
                        .onChange(of: animateGifs) { _, enabled in
                            onEvent(.setAnimateGifs(enabled: enabled))
                        }
                }

                Section("Navigation & Input") {
                    Toggle("Swipe from left edge for drawer", isOn: $edgeSwipeDrawer)
                    Toggle("Haptic feedback", isOn: $hapticsEnabled)
                    Toggle("Expand formatting toolbar by default", isOn: $showFormattingToolbar)
                }

                Section("Connection") {
                    labeledRow("Status", value: connectionLabel)
                    if let handle = snapshot.auth.handle, !handle.isEmpty {
                        labeledRow("Handle", value: "@\(handle)")
                    }
                    if let did = snapshot.auth.did, !did.isEmpty {
                        labeledRow("DID", value: did)
                    }
                    if let pds = snapshot.auth.pdsUrl, !pds.isEmpty {
                        labeledRow("PDS", value: pds)
                    }
                    labeledRow("AppView", value: snapshot.auth.appviewUrl)

                    if snapshot.auth.status == .signedIn {
                        Button("Refresh spaces & channels") {
                            onEvent(.refreshChannel)
                        }
                    }
                }

                Section("Storage") {
                    labeledRow("Media cache", value: formattedBytes(cacheSizeBytes))
                    Button("Clear media cache", role: .destructive) {
                        clearMediaCache()
                    }
                    .disabled(cacheSizeBytes == 0)
                }
            }
            .navigationTitle("Settings")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                if !isEmbedded {
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Done", action: onDismiss)
                    }
                }
            }
            .safeAreaInset(edge: .bottom) {
                if isEmbedded {
                    Color.clear.frame(height: 84)
                }
            }
        }
        .onAppear {
            cacheSizeBytes = computeMediaCacheSize()
        }
    }

    private var connectionLabel: String {
        switch snapshot.connectionStatus {
        case .connected: return "Connected"
        case .syncing: return "Syncing"
        case .offline: return "Offline"
        }
    }

    @ViewBuilder
    private func labeledRow(_ label: String, value: String) -> some View {
        HStack {
            Text(label)
            Spacer()
            Text(value)
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .truncationMode(.middle)
        }
    }

    private func mediaCacheDirectory() -> URL? {
        FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)
            .first?
            .appendingPathComponent("media_cache", isDirectory: true)
    }

    private func computeMediaCacheSize() -> Int64 {
        guard let dir = mediaCacheDirectory(),
              let enumerator = FileManager.default.enumerator(
                  at: dir,
                  includingPropertiesForKeys: [.fileSizeKey],
                  options: [.skipsHiddenFiles]
              ) else { return 0 }
        var total: Int64 = 0
        for case let url as URL in enumerator {
            if let size = try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize {
                total += Int64(size)
            }
        }
        return total
    }

    private func clearMediaCache() {
        guard let dir = mediaCacheDirectory() else { return }
        try? FileManager.default.removeItem(at: dir)
        cacheSizeBytes = 0
    }

    private func formattedBytes(_ bytes: Int64) -> String {
        if bytes == 0 { return "Empty" }
        return ByteCountFormatter.string(fromByteCount: bytes, countStyle: .file)
    }
}

#if DEBUG
#Preview("Settings — Dark") {
    SettingsSheetView(
        snapshot: ColaPreviewData.snapshot(isDark: true),
        onEvent: { _ in },
        onDismiss: {}
    )
    .preferredColorScheme(.dark)
}

#Preview("Settings — Light") {
    SettingsSheetView(
        snapshot: ColaPreviewData.snapshot(isDark: false),
        onEvent: { _ in },
        onDismiss: {}
    )
    .preferredColorScheme(.light)
}
#endif
