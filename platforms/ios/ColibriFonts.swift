import SwiftUI

extension Font {
    private static func lineSeedPostScriptName(for weight: Font.Weight) -> String {
        switch weight {
        case .ultraLight, .thin, .light:
            return "LINESeedSansApp-Thin"
        case .semibold, .bold:
            return "LINESeedSansApp-Bold"
        case .heavy:
            return "LINESeedSansApp-ExtraBold"
        case .black:
            return "LINESeedSansApp-Heavy"
        default:
            return "LINESeedSansApp-Regular"
        }
    }

    static func colibri(size: CGFloat, weight: Font.Weight = .regular) -> Font {
        .custom(lineSeedPostScriptName(for: weight), size: size)
    }

    static func colibri(_ style: Font.TextStyle, weight: Font.Weight = .regular) -> Font {
        let baseSize: CGFloat = switch style {
        case .largeTitle: 34
        case .title: 28
        case .title2: 22
        case .title3: 20
        case .headline: 17
        case .subheadline: 15
        case .callout: 16
        case .footnote: 13
        case .caption: 12
        case .caption2: 11
        default: 17
        }
        return .custom(lineSeedPostScriptName(for: weight), size: baseSize, relativeTo: style)
    }
}

extension View {
    func colibriFont(_ style: Font.TextStyle = .body, weight: Font.Weight = .regular) -> some View {
        font(.colibri(style, weight: weight))
    }
}
