# Colibri Mobile

**Colibri Mobile** combines a pure-Rust AT Protocol core + embedded stock `gpui` canvas with thin native shells (**Jetpack Compose + Material 3** on Android, **SwiftUI + UIKit + Liquid Glass** on iOS) using a **Discord-inspired mobile layout**.

## What Works

- **Real ATProto Login** (in pure Rust `colibri-core`, persisted atomically in `FileStore`):
  - **ATProto OAuth 2.0** using Colibri's official native metadata (`https://colibri.social/oauth-client-metadata-native.json` or custom AppView `/c/<host>/oauth-client-metadata-native.json`), **PAR**, **PKCE (S256)**, **ES256 DPoP** proofs with automatic `use_dpop_nonce` retry, and single-slash callback URI (`social.colibri:/oauth/callback`).
  - **App Password** sign-in (`com.atproto.server.createSession`) with automatic DID → PDS resolution and optional PDS override.
  - **Demo Space** fallback (2 Discord-like Spaces with `# text` and `🔊 voice` channels and 36 seeded messages).
- **Live Colibri AppView Integration (via PDS `atproto-proxy`):**
  - Reads profile, Spaces (`social.colibri.beta.actor.listCommunities`), channels (`social.colibri.beta.community.listChannels`), and messages (`social.colibri.beta.channel.listMessages`).
  - Auto-routes message & reaction writes between native PDS spaces (`com.atproto.space.createRecord`) and AppView-hosted repos (`social.colibri.beta.polyfill.applyWrites`).
  - Live WebSocket event stream (`social.colibri.beta.sync.subscribeEvents`) authenticated via `com.atproto.server.getServiceAuth` with 25s heartbeats.
- **Discord-Inspired Native Chrome Over Stock GPUI Canvas:**
  - Two-column Space rail + `# text` / `🔊 voice` channel drawer + bottom user bar (native Compose `ModalNavigationDrawer` / SwiftUI sheet).
  - Floating channel header bar with drawer button, connection indicator, refresh, theme toggle, and Account Profile sheet.
  - Discord dark palette (`#1E1F22` / `#2B2D31` / `#313338`, blurple `#5865F2`) inside the embedded `gpui::ListState` single-scroll-owner canvas.
  - Native `ComposerDock` (`adjustNothing` on Android) with Markdown formatting toolbar, attachment picker, `@mention`/`#channel`/`:bluemoji:` autocomplete, reply/edit banners, detented `ModalBottomSheet`, context menu, and haptics.
  - **Typography & Icons:** **LINE Seed Sans App** and **Phosphor Icons (`bold` weight)** across GPUI, Android, and iOS.
  - **Profile, Presence & Rich Media:** Native profile editing (`social.colibri.beta.actor.profile/self`), presence switcher, message Copy/Edit/Delete with `(edited)` indicator, PFPs/Space icons, and inline rounded WebP image attachments.
  - **Bluemoji Packs & Color Unicode Emoji:** Discord-style Bluemoji packs (`blue.moji.*` / `social.colibri.beta.emoji.*`) with inline/jumbo rendering, tap-to-inspect pack spotlight sheet, searchable **docked emoji drawer** underneath the chatbox (bottom-pinned pack rail, multi-emoji insertion), and reaction-picker modal. Full-color **Noto Color Emoji** rasterized via `swash` CBDT on Android/Linux/non-iOS, preserving native **Apple Color Emoji** on iOS.

## Workspace Layout

```text
├── Cargo.toml                  # Pinned gpui, gpui-mobile, gpui-kit, and ATProto deps
├── Cargo.lock                  # Committed lockfile
├── crates/
│   ├── colibri-core/           # Pure Rust: ATProto identity, DPoP/PKCE, OAuth, XRPC client, live sync, storage
│   ├── colibri-ui-models/      # Pure Rust: serde HostEvent, UiAction, AuthSnapshot, ViewSnapshot (zero GPUI deps)
│   ├── colibri-state/          # Pure Rust: reactive ColibriStore orchestrating auth, spaces, channels, live sync
│   ├── colibri-gpui/           # Embedded stock GPUI feed view (Discord palette, loading/empty/banner states)
│   └── colibri-ffi/            # Single crate wrapping gpui-mobile, jni 0.22, ndk 0.9, and C/Swift FFI
├── platforms/
│   ├── android/                # Compose + Material 3 AuthScreen, SpaceChannelDrawer, Chrome Custom Tabs OAuth
│   └── ios/                    # SwiftUI AuthScreen, SpaceChannelDrawer, ASWebAuthenticationSession, Liquid Glass
└── scripts/
    └── build-android.sh        # Builds arm64-v8a + x86_64 .so and runs Gradle assembleDebug + testDebugUnitTest
```

## Testing Real ATProto Login

### Android
1. Build & install `platforms/android/app/build/outputs/apk/debug/app-debug.apk` (via `./scripts/build-android.sh` + `adb install`).
2. Enter your ATProto handle (e.g. `alice.bsky.social`) or PDS URL:
   - **ATProto OAuth:** Opens a Chrome Custom Tab → redirects back to `social.colibri:/oauth/callback` → exchanges DPoP token → loads your real Colibri Spaces & channels.
   - **App Password:** Enter handle + App Password (from Bluesky Settings → Privacy & Security → App Passwords) → logs in directly via `com.atproto.server.createSession`.
3. Tap your avatar or open the drawer (`≡`) → bottom user bar to inspect your DID, PDS, AppView, auth method, switch to Demo Space, or Sign Out.

### iOS (macOS + Xcode + XcodeGen)
```bash
cargo build --target aarch64-apple-ios-sim -p colibri-ffi
cd platforms/ios && xcodegen generate
xcodebuild -project ColibriMobile.xcodeproj -scheme ColibriMobile -sdk iphonesimulator build
```

## Verification Commands

```bash
# Strict crate boundaries (must print nothing)
cargo tree -p colibri-core | grep -i gpui
cargo tree -p colibri-ui-models | grep -i gpui
cargo tree -p colibri-state | grep -i gpui

# Unit, DPoP/OAuth/XRPC mock, GPUI, and C-ABI tests
cargo test --workspace

# Live public ATProto / Colibri smoke check
cargo test -p colibri-core -- --ignored live_smoke_check_resolves_bsky_app_and_colibri_metadata

# Android native libraries + APK + Kotlin JVM contract tests
./scripts/build-android.sh
```
