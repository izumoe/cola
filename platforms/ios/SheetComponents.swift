import SwiftUI

struct SheetActionTile: View {
    let icon: String
    let title: String
    var isActive: Bool = false
    var isLoading: Bool = false
    var isEnabled: Bool = true
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(spacing: 6) {
                if isLoading {
                    ProgressView()
                        .controlSize(.small)
                        .frame(height: 20)
                } else {
                    PhosphorIcon(name: icon, size: 20)
                        .foregroundStyle(isActive ? ColaTheme.accent : .primary)
                }
                Text(title)
                    .font(.cola(.caption, weight: .semibold))
                    .foregroundStyle(isActive ? ColaTheme.accent : .primary)
                    .lineLimit(1)
            }
            .frame(maxWidth: .infinity)
            .padding(.vertical, 14)
            .background(
                RoundedRectangle(cornerRadius: 16, style: .continuous)
                    .fill(isActive ? ColaTheme.accent.opacity(0.18) : Color.primary.opacity(0.06))
            )
            .opacity(isEnabled || isLoading ? 1.0 : 0.45)
        }
        .buttonStyle(.plain)
        .disabled(!isEnabled || isLoading)
    }
}

struct SheetDestructiveRow: View {
    let title: String
    var isLoading: Bool = false
    var isEnabled: Bool = true
    let action: () -> Void

    var body: some View {
        VStack(spacing: 0) {
            Rectangle()
                .fill(Color.primary.opacity(0.08))
                .frame(height: 1)
            Button(action: action) {
                HStack(spacing: 8) {
                    Text(title)
                        .font(.cola(.subheadline, weight: .semibold))
                        .foregroundStyle(.red)
                    Spacer()
                    if isLoading {
                        ProgressView()
                            .controlSize(.small)
                    } else {
                        PhosphorIcon(name: "ic_phosphor_caret_right", size: 13)
                            .foregroundStyle(.secondary)
                    }
                }
                .padding(.vertical, 12)
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
                .opacity(isEnabled || isLoading ? 1.0 : 0.45)
            }
            .buttonStyle(.plain)
            .disabled(!isEnabled || isLoading)
        }
    }
}

struct SheetSectionHeader: View {
    let title: String

    var body: some View {
        Text(title.uppercased())
            .font(.cola(.caption, weight: .semibold))
            .foregroundStyle(.secondary)
            .padding(.top, 18)
            .padding(.bottom, 6)
            .padding(.leading, 4)
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}

struct SheetRowDivider: View {
    var body: some View {
        Rectangle()
            .fill(Color.primary.opacity(0.08))
            .frame(height: 1)
    }
}

struct SheetGroup<Content: View>: View {
    @ViewBuilder let content: () -> Content

    var body: some View {
        VStack(spacing: 0) {
            content()
        }
        .background(
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .fill(Color.primary.opacity(0.06))
        )
        .clipShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
    }
}

struct SheetNavRow: View {
    let icon: String
    let title: String
    var value: String? = nil
    var showsChevron: Bool = true
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 12) {
                PhosphorIcon(name: icon, size: 18)
                    .foregroundStyle(ColaTheme.accent)
                    .frame(width: 22)
                Text(title)
                    .font(.cola(.subheadline, weight: .medium))
                    .foregroundStyle(.primary)
                    .lineLimit(1)
                Spacer()
                if let value, !value.isEmpty {
                    Text(value)
                        .font(.cola(.caption))
                        .foregroundStyle(.secondary)
                }
                if showsChevron {
                    PhosphorIcon(name: "ic_phosphor_caret_right", size: 13)
                        .foregroundStyle(.secondary)
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

struct SheetToggleRow: View {
    let title: String
    var subtitle: String? = nil
    @Binding var isOn: Bool
    var isEnabled: Bool = true

    var body: some View {
        Toggle(isOn: $isOn) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(.cola(.subheadline, weight: .medium))
                    .foregroundStyle(.primary)
                if let subtitle, !subtitle.isEmpty {
                    Text(subtitle)
                        .font(.cola(.caption))
                        .foregroundStyle(.secondary)
                }
            }
        }
        .tint(ColaTheme.accent)
        .disabled(!isEnabled)
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
    }
}

struct SheetItemRow<Leading: View, Trailing: View>: View {
    let title: String
    var subtitle: String? = nil
    var tag: String? = nil
    var action: (() -> Void)? = nil
    @ViewBuilder let leading: () -> Leading
    @ViewBuilder let trailing: () -> Trailing

    var body: some View {
        let rowContent = HStack(spacing: 12) {
            leading()
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    Text(title)
                        .font(.cola(.subheadline, weight: .medium))
                        .foregroundStyle(.primary)
                        .lineLimit(1)
                    if let tag, !tag.isEmpty {
                        Text(tag)
                            .font(.cola(.caption2, weight: .semibold))
                            .foregroundStyle(.secondary)
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(Capsule().fill(Color.primary.opacity(0.08)))
                    }
                }
                if let subtitle, !subtitle.isEmpty {
                    Text(subtitle)
                        .font(.cola(.caption))
                        .foregroundStyle(.secondary)
                        .lineLimit(2)
                }
            }
            Spacer(minLength: 8)
            trailing()
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(Rectangle())

        if let action {
            Button(action: action) {
                rowContent
            }
            .buttonStyle(.plain)
        } else {
            rowContent
        }
    }
}

extension SheetItemRow where Leading == EmptyView {
    init(
        title: String,
        subtitle: String? = nil,
        tag: String? = nil,
        action: (() -> Void)? = nil,
        @ViewBuilder trailing: @escaping () -> Trailing
    ) {
        self.title = title
        self.subtitle = subtitle
        self.tag = tag
        self.action = action
        self.leading = { EmptyView() }
        self.trailing = trailing
    }
}

extension SheetItemRow where Trailing == EmptyView {
    init(
        title: String,
        subtitle: String? = nil,
        tag: String? = nil,
        action: (() -> Void)? = nil,
        @ViewBuilder leading: @escaping () -> Leading
    ) {
        self.title = title
        self.subtitle = subtitle
        self.tag = tag
        self.action = action
        self.leading = leading
        self.trailing = { EmptyView() }
    }
}

struct SheetMoreMenuLabel: View {
    var body: some View {
        PhosphorIcon(name: "ic_phosphor_dots_three", size: 18)
            .foregroundStyle(.secondary)
            .frame(width: 32, height: 32)
            .contentShape(Rectangle())
    }
}
