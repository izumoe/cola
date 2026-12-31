import SwiftUI

/// Centralized Cola color palette matching `crates/cola-gpui/src/theme.rs`.
enum ColaTheme {
    static let accent = Color(red: 0xD9 / 255.0, green: 0x77 / 255.0, blue: 0x36 / 255.0)
    static let accentLight = Color(red: 0xC4 / 255.0, green: 0x61 / 255.0, blue: 0x21 / 255.0)

    static func canvas(isDark: Bool) -> Color {
        isDark
            ? Color(red: 0x14 / 255.0, green: 0x14 / 255.0, blue: 0x16 / 255.0)
            : Color(red: 0xFA / 255.0, green: 0xF9 / 255.0, blue: 0xF7 / 255.0)
    }

    static func surface(isDark: Bool) -> Color {
        isDark
            ? Color(red: 0x1C / 255.0, green: 0x1C / 255.0, blue: 0x1F / 255.0)
            : Color(red: 0xF1 / 255.0, green: 0xEF / 255.0, blue: 0xEA / 255.0)
    }

    static func rail(isDark: Bool) -> Color {
        isDark
            ? Color(red: 0x0E / 255.0, green: 0x0E / 255.0, blue: 0x10 / 255.0)
            : Color(red: 0xEA / 255.0, green: 0xE7 / 255.0, blue: 0xE1 / 255.0)
    }

    static func hairline(isDark: Bool) -> Color {
        isDark ? Color.white.opacity(0.08) : Color.black.opacity(0.08)
    }
}

extension View {
    @ViewBuilder
    func colaGlassCapsule(isDark: Bool) -> some View {
        let tintColor = ColaTheme.surface(isDark: isDark).opacity(isDark ? 0.78 : 0.70)
        if #available(iOS 26.0, *) {
            glassEffect(.regular.tint(tintColor).interactive(), in: .capsule)
        } else {
            background {
                Capsule()
                    .fill(.ultraThinMaterial)
                    .overlay(Capsule().fill(tintColor.opacity(0.88)))
                    .overlay(
                        Capsule()
                            .strokeBorder(ColaTheme.hairline(isDark: isDark), lineWidth: 0.75)
                    )
            }
        }
    }

    @ViewBuilder
    func colaGlassRoundedRect(isDark: Bool, cornerRadius: CGFloat, interactive: Bool = false) -> some View {
        let tintColor = ColaTheme.surface(isDark: isDark).opacity(isDark ? 0.78 : 0.70)
        if #available(iOS 26.0, *) {
            glassEffect(
                interactive ? .regular.tint(tintColor).interactive() : .regular.tint(tintColor),
                in: .rect(cornerRadius: cornerRadius)
            )
        } else {
            background {
                RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                    .fill(.ultraThinMaterial)
                    .overlay(
                        RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                            .fill(tintColor.opacity(0.88))
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                            .strokeBorder(ColaTheme.hairline(isDark: isDark), lineWidth: 0.75)
                    )
            }
        }
    }

    @ViewBuilder
    func colaGlassMorph<ID: Hashable & Sendable>(id: ID, in namespace: Namespace.ID) -> some View {
        if #available(iOS 26.0, *) {
            glassEffectID(id, in: namespace)
                .glassEffectTransition(.matchedGeometry)
        } else {
            self
        }
    }
}
