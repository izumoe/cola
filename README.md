# Cola

Cola is a mobile chat client for [Colibri](https://colibri.social) (Chat app).

## Points of Interest

- `crates`: rust stuff
- `crates/cola-gpui`: GPUI based graphics components
- `crates/cola-ffi`: Bindings
- `platforms/ios`: SwiftUI shell
- `platforms/android`: Compose shell, including M3E theming (optional)

## Testing?

```bash
# Crate boundary checks (must print nothing)
cargo tree -p cola-core | grep -i gpui
cargo tree -p cola-ui-models | grep -i gpui
cargo tree -p cola-state | grep -i gpui

# Unit, mock OAuth/XRPC, GPUI, and C-ABI tests
cargo test --workspace
```

## Building iOS

```bash
# Simulator
cargo build --target aarch64-apple-ios-sim -p cola-ffi
cd platforms/ios && xcodegen generate
xcodebuild -project Cola.xcodeproj -scheme Cola -sdk iphonesimulator build

# Physical device
cargo build --target aarch64-apple-ios -p cola-ffi
cd platforms/ios && xcodegen generate
xcodebuild -project Cola.xcodeproj -scheme Cola -sdk iphoneos build
```

## Building Android

```bash
./scripts/build-android.sh
```
