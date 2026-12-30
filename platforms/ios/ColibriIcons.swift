import SwiftUI

/// Template-rendered Phosphor Icons (`bold` weight) loaded from `Assets.xcassets`.
struct PhosphorIcon: View {
    let name: String
    var size: CGFloat = 17

    var body: some View {
        Image(name)
            .renderingMode(.template)
            .resizable()
            .scaledToFit()
            .frame(width: size, height: size)
    }
}
