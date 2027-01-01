import SwiftUI

private enum AdminRoute: Hashable {
    case settings
    case invites
    case channels
    case reorder
    case channelEditor(String?)
    case roles
    case roleEditor(String?)
    case requests
    case bans
    case modLog
}

private struct AdminConfirm: Identifiable {
    let id = UUID()
    let title: String
    let message: String
    let confirmLabel: String
    let action: () -> Void
}

private struct AdminTextPrompt: Identifiable {
    let id = UUID()
    let title: String
    let placeholder: String
    let confirmLabel: String
    var text: String
    let onSubmit: (String) -> Void
}

private struct AdminPermissionGroup: Identifiable {
    let title: String
    let permissions: [(key: String, label: String)]
    var id: String { title }
}

private let colaAdminPermissionGroups: [AdminPermissionGroup] = [
    AdminPermissionGroup(
        title: "General",
        permissions: [
            ("community.admin", "Administrator"),
            ("community.manage", "Manage space"),
        ]
    ),
    AdminPermissionGroup(
        title: "Channels",
        permissions: [
            ("channel.create", "Create channels"),
            ("channel.update", "Edit channels"),
            ("channel.delete", "Delete channels"),
        ]
    ),
    AdminPermissionGroup(
        title: "Categories",
        permissions: [
            ("category.create", "Create categories"),
            ("category.update", "Edit categories"),
            ("category.delete", "Delete categories"),
        ]
    ),
    AdminPermissionGroup(
        title: "Invites",
        permissions: [
            ("invitation.create", "Create invites"),
            ("invitation.delete", "Revoke invites"),
        ]
    ),
    AdminPermissionGroup(
        title: "Members",
        permissions: [
            ("member.kick", "Kick members"),
            ("member.ban", "Ban members"),
            ("member.unban", "Unban members"),
            ("approval.manage", "Manage join requests"),
        ]
    ),
    AdminPermissionGroup(
        title: "Moderation",
        permissions: [
            ("moderation.viewLog", "View mod log"),
            ("role.manage", "Manage roles"),
        ]
    ),
]

private let colaRoleColorSwatches: [String] = [
    "#5865F2", "#23A55A", "#F59E0B", "#E91E63", "#00A8FC", "#9B59B6", "#ED4245",
]

struct SpaceAdminSheetView: View {
    let spaceId: String
    let name: String
    let descriptionText: String
    let requiresApprovalToJoin: Bool
    let linkEmbeds: Bool
    let permissions: SpaceAdminPermissionsModel
    let categories: [SpaceCategoryModel]
    let channels: [ChannelSummaryModel]
    let invitations: [SpaceInvitationModel]
    let roles: [SpaceRoleModel]
    let bans: [BannedMemberModel]
    let modLog: [ModerationLogEntryModel]
    let applications: [JoinApplicationModel]
    let isLoading: Bool
    let isBusy: Bool
    let error: String?
    let onAction: (SheetAction) -> Void
    let onEvent: (HostEvent) -> Void

    @Environment(\.colorScheme) private var colorScheme
    @State private var path: [AdminRoute] = []
    @State private var pendingConfirm: AdminConfirm? = nil
    @State private var textPrompt: AdminTextPrompt? = nil
    @State private var promptInput = ""

    @State private var inviteRequestCount: Int? = nil
    @State private var inviteCopied = false

    private var isDark: Bool { colorScheme == .dark }
    private var sheetSurface: Color { ColaTheme.surface(isDark: isDark) }
    private var pendingApplications: [JoinApplicationModel] {
        applications.filter { !$0.dismissed }
    }
    private var activeInvitesCount: Int {
        invitations.filter { $0.active }.count
    }
    private var canSeeChannelsSection: Bool {
        permissions.canCreateChannel
            || permissions.canUpdateChannel
            || permissions.canDeleteChannel
            || permissions.canManageCategories
    }
    private var canSeeSpaceSection: Bool {
        permissions.canManageSpace || permissions.canManageInvites
    }
    private var canSeeStructureSection: Bool {
        canSeeChannelsSection || permissions.canManageRoles
    }
    private var canSeeModerationSection: Bool {
        permissions.canManageApplications
            || permissions.canBan
            || permissions.canUnban
            || permissions.canViewModLog
    }

    var body: some View {
        NavigationStack(path: $path) {
            hubPage
                .navigationDestination(for: AdminRoute.self) { route in
                    destinationView(for: route)
                }
        }
        .tint(ColaTheme.accent)
        .onChange(of: invitations.count) { _, newCount in
            if let requested = inviteRequestCount, newCount > requested {
                inviteRequestCount = nil
                inviteCopied = true
            }
        }
        .onChange(of: error) { _, next in
            if let next, !next.isEmpty {
                inviteRequestCount = nil
            }
        }
        .task(id: inviteCopied) {
            guard inviteCopied else { return }
            try? await Task.sleep(nanoseconds: 1_500_000_000)
            inviteCopied = false
        }
        .alert(
            pendingConfirm?.title ?? "",
            isPresented: Binding(
                get: { pendingConfirm != nil },
                set: { if !$0 { pendingConfirm = nil } }
            ),
            presenting: pendingConfirm
        ) { confirm in
            Button("Cancel", role: .cancel) {
                pendingConfirm = nil
            }
            Button(confirm.confirmLabel, role: .destructive) {
                pendingConfirm = nil
                confirm.action()
            }
        } message: { confirm in
            Text(confirm.message)
        }
        .alert(
            textPrompt?.title ?? "",
            isPresented: Binding(
                get: { textPrompt != nil },
                set: { if !$0 { textPrompt = nil } }
            ),
            presenting: textPrompt
        ) { prompt in
            TextField(prompt.placeholder, text: $promptInput)
            Button("Cancel", role: .cancel) {
                textPrompt = nil
            }
            Button(prompt.confirmLabel) {
                let trimmed = promptInput.trimmingCharacters(in: .whitespacesAndNewlines)
                textPrompt = nil
                if !trimmed.isEmpty {
                    prompt.onSubmit(trimmed)
                }
            }
        }
    }

    @ViewBuilder
    private func destinationView(for route: AdminRoute) -> some View {
        switch route {
        case .settings:
            SpaceAdminSettingsPage(
                spaceId: spaceId,
                name: name,
                descriptionText: descriptionText,
                requiresApprovalToJoin: requiresApprovalToJoin,
                linkEmbeds: linkEmbeds,
                isLoading: isLoading,
                isBusy: isBusy,
                error: error,
                sheetSurface: sheetSurface,
                onEvent: onEvent
            )
        case .invites:
            invitesPage
        case .channels:
            channelsPage
        case .reorder:
            SpaceAdminReorderPage(
                spaceId: spaceId,
                categories: categories,
                channels: channels,
                canUpdateChannels: permissions.canUpdateChannel,
                canManageCategories: permissions.canManageCategories,
                isLoading: isLoading,
                isBusy: isBusy,
                error: error,
                sheetSurface: sheetSurface,
                onEvent: onEvent,
                onDone: { pop() }
            )
        case let .channelEditor(channelId):
            SpaceAdminChannelEditorPage(
                spaceId: spaceId,
                existing: channelId.flatMap { id in channels.first(where: { $0.id == id }) },
                categories: categories,
                canDelete: permissions.canDeleteChannel,
                isLoading: isLoading,
                isBusy: isBusy,
                error: error,
                sheetSurface: sheetSurface,
                onEvent: onEvent,
                onRequestDelete: { ch in
                    pendingConfirm = AdminConfirm(
                        title: "Delete #\(ch.name)?",
                        message: "Messages in this channel will be gone.",
                        confirmLabel: "Delete"
                    ) {
                        onEvent(.deleteChannel(spaceId: spaceId, channelId: ch.id))
                        pop()
                    }
                },
                onDone: { pop() }
            )
        case .roles:
            rolesPage
        case let .roleEditor(roleRkey):
            SpaceAdminRoleEditorPage(
                spaceId: spaceId,
                existing: roleRkey.flatMap { rkey in roles.first(where: { $0.rkey == rkey }) },
                isLoading: isLoading,
                isBusy: isBusy,
                error: error,
                sheetSurface: sheetSurface,
                onEvent: onEvent,
                onRequestDelete: { role in
                    pendingConfirm = AdminConfirm(
                        title: "Delete \(role.name)?",
                        message: "Members will lose this role and its permissions.",
                        confirmLabel: "Delete"
                    ) {
                        onEvent(.deleteRole(spaceId: spaceId, roleRkey: role.rkey))
                        pop()
                    }
                },
                onDone: { pop() }
            )
        case .requests:
            requestsPage
        case .bans:
            bansPage
        case .modLog:
            modLogPage
        }
    }

    private func pop() {
        if !path.isEmpty {
            path.removeLast()
        }
    }

    private func adminPage<C: View>(@ViewBuilder _ content: () -> C) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                if let error, !error.isEmpty {
                    Text(error)
                        .font(.cola(.caption))
                        .foregroundStyle(.red)
                        .padding(10)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(
                            RoundedRectangle(cornerRadius: 10, style: .continuous)
                                .fill(Color.red.opacity(0.10))
                        )
                        .padding(.bottom, 12)
                }
                content()
            }
            .padding(.horizontal, 20)
            .padding(.bottom, 24)
            .padding(.top, 4)
        }
        .navigationBarTitleDisplayMode(.inline)
        .toolbarBackground(sheetSurface, for: .navigationBar)
        .background(sheetSurface.ignoresSafeArea())
    }

    private var busyToolbarItem: some ToolbarContent {
        ToolbarItem(placement: .topBarTrailing) {
            if isLoading || isBusy {
                ProgressView().controlSize(.small)
            }
        }
    }

    private var hubPage: some View {
        adminPage {
            Text(name)
                .font(.cola(.caption))
                .foregroundStyle(.secondary)
                .padding(.bottom, 12)

            let showInviteTile = permissions.canManageInvites
            let pendingCount = pendingApplications.count
            let showRequestsTile = permissions.canManageApplications && pendingCount > 0

            if showInviteTile || showRequestsTile {
                HStack(spacing: 8) {
                    if showInviteTile {
                        SheetActionTile(
                            icon: inviteCopied ? "ic_phosphor_check" : "ic_phosphor_plus",
                            title: inviteCopied ? "Copied" : "Invite",
                            isActive: inviteCopied,
                            isLoading: inviteRequestCount != nil && isBusy,
                            isEnabled: !isBusy
                        ) {
                            inviteRequestCount = invitations.count
                            onAction(.createSpaceInvite(spaceId: spaceId))
                        }
                    }
                    if showRequestsTile {
                        SheetActionTile(
                            icon: "ic_phosphor_user_plus",
                            title: pendingCount == 1 ? "1 request" : "\(pendingCount) requests"
                        ) {
                            path.append(.requests)
                        }
                    }
                }
                .padding(.bottom, 4)
            }

            if canSeeSpaceSection {
                SheetSectionHeader(title: "Space")
                SheetGroup {
                    if permissions.canManageSpace {
                        SheetNavRow(icon: "ic_phosphor_gear_six", title: "Settings") {
                            path.append(.settings)
                        }
                        if permissions.canManageInvites {
                            SheetRowDivider()
                        }
                    }
                    if permissions.canManageInvites {
                        SheetNavRow(
                            icon: "ic_phosphor_link",
                            title: "Invites",
                            value: "\(activeInvitesCount)"
                        ) {
                            path.append(.invites)
                        }
                    }
                }
            }

            if canSeeStructureSection {
                SheetSectionHeader(title: "Structure")
                SheetGroup {
                    if canSeeChannelsSection {
                        SheetNavRow(
                            icon: "ic_phosphor_hash",
                            title: "Channels & categories",
                            value: "\(channels.count)"
                        ) {
                            path.append(.channels)
                        }
                        if permissions.canManageRoles {
                            SheetRowDivider()
                        }
                    }
                    if permissions.canManageRoles {
                        SheetNavRow(
                            icon: "ic_phosphor_shield",
                            title: "Roles",
                            value: "\(roles.count)"
                        ) {
                            path.append(.roles)
                        }
                    }
                }
            }

            if canSeeModerationSection {
                SheetSectionHeader(title: "Moderation")
                SheetGroup {
                    if permissions.canManageApplications {
                        SheetNavRow(
                            icon: "ic_phosphor_user_plus",
                            title: "Join requests",
                            value: "\(pendingCount)"
                        ) {
                            path.append(.requests)
                        }
                        if permissions.canBan || permissions.canUnban || permissions.canViewModLog {
                            SheetRowDivider()
                        }
                    }
                    if permissions.canBan || permissions.canUnban {
                        SheetNavRow(
                            icon: "ic_phosphor_prohibit",
                            title: "Bans",
                            value: "\(bans.count)"
                        ) {
                            path.append(.bans)
                        }
                        if permissions.canViewModLog {
                            SheetRowDivider()
                        }
                    }
                    if permissions.canViewModLog {
                        SheetNavRow(
                            icon: "ic_phosphor_scroll",
                            title: "Mod log"
                        ) {
                            path.append(.modLog)
                        }
                    }
                }
            }
        }
        .navigationTitle("Manage space")
        .toolbar {
            busyToolbarItem
        }
    }

    private var invitesPage: some View {
        adminPage {
            if invitations.isEmpty {
                emptyHint("No active invitations.")
            } else {
                SheetGroup {
                    ForEach(Array(invitations.enumerated()), id: \.element.id) { idx, inv in
                        let usage = inv.maxUses.map { "\(inv.uses)/\($0) uses" } ?? "\(inv.uses) uses"
                        SheetItemRow(
                            title: inv.code,
                            subtitle: usage,
                            action: {
                                if !inv.url.isEmpty {
                                    onAction(.copyText(text: inv.url))
                                }
                            },
                            trailing: {
                                Menu {
                                    Button("Copy link") {
                                        if !inv.url.isEmpty {
                                            onAction(.copyText(text: inv.url))
                                        }
                                    }
                                    if permissions.canManageInvites {
                                        Button("Revoke", role: .destructive) {
                                            pendingConfirm = AdminConfirm(
                                                title: "Revoke invite?",
                                                message: "Anyone with this link won't be able to join.",
                                                confirmLabel: "Revoke"
                                            ) {
                                                onEvent(.deleteInvitation(spaceId: spaceId, code: inv.code))
                                            }
                                        }
                                    }
                                } label: {
                                    SheetMoreMenuLabel()
                                }
                            }
                        )
                        if idx < invitations.count - 1 {
                            SheetRowDivider()
                        }
                    }
                }
            }
        }
        .navigationTitle("Invites")
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                HStack(spacing: 12) {
                    if isLoading || isBusy {
                        ProgressView().controlSize(.small)
                    }
                    if permissions.canManageInvites {
                        Button {
                            onAction(.createSpaceInvite(spaceId: spaceId))
                        } label: {
                            PhosphorIcon(name: "ic_phosphor_plus", size: 18)
                        }
                        .disabled(isBusy)
                        .accessibilityLabel("Create invite")
                    }
                }
            }
        }
    }

    private var channelsPage: some View {
        let validCategoryIds = Set(categories.map(\.rkey))
        let uncategorized = channels.filter { ch in
            guard let cid = ch.categoryId, !cid.isEmpty else { return true }
            return !validCategoryIds.contains(cid)
        }

        return adminPage {
            if !uncategorized.isEmpty {
                SheetSectionHeader(title: "Uncategorized")
                channelGroup(uncategorized)
            }

            ForEach(categories) { cat in
                let catChannels = channels.filter { $0.categoryId == cat.rkey }
                HStack(alignment: .bottom) {
                    SheetSectionHeader(title: cat.name)
                    if permissions.canManageCategories {
                        Menu {
                            Button("Rename") {
                                promptInput = cat.name
                                textPrompt = AdminTextPrompt(
                                    title: "Rename category",
                                    placeholder: "Category name",
                                    confirmLabel: "Save",
                                    text: cat.name
                                ) { newName in
                                    onEvent(.updateCategory(
                                        spaceId: spaceId,
                                        categoryRkey: cat.rkey,
                                        name: newName
                                    ))
                                }
                            }
                            Button("Delete", role: .destructive) {
                                pendingConfirm = AdminConfirm(
                                    title: "Delete category?",
                                    message: "Channels in it become uncategorized.",
                                    confirmLabel: "Delete"
                                ) {
                                    onEvent(.deleteCategory(spaceId: spaceId, categoryRkey: cat.rkey))
                                }
                            }
                        } label: {
                            SheetMoreMenuLabel()
                        }
                    }
                }
                if catChannels.isEmpty {
                    Text("No channels in this category.")
                        .font(.cola(.caption))
                        .foregroundStyle(.secondary)
                        .padding(.horizontal, 4)
                        .padding(.vertical, 6)
                } else {
                    channelGroup(catChannels)
                }
            }

            if uncategorized.isEmpty && categories.isEmpty {
                emptyHint("No channels yet.")
            }
        }
        .navigationTitle("Channels")
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                HStack(spacing: 12) {
                    if isLoading || isBusy {
                        ProgressView().controlSize(.small)
                    }
                    if (permissions.canUpdateChannel || permissions.canManageCategories) && !channels.isEmpty {
                        Button("Reorder") {
                            path.append(.reorder)
                        }
                        .font(.cola(.subheadline, weight: .medium))
                    }
                    if permissions.canCreateChannel || permissions.canManageCategories {
                        Menu {
                            if permissions.canCreateChannel {
                                Button("New channel") {
                                    path.append(.channelEditor(nil))
                                }
                            }
                            if permissions.canManageCategories {
                                Button("New category") {
                                    promptInput = ""
                                    textPrompt = AdminTextPrompt(
                                        title: "New category",
                                        placeholder: "Category name",
                                        confirmLabel: "Create",
                                        text: ""
                                    ) { newName in
                                        onEvent(.createCategory(spaceId: spaceId, name: newName))
                                    }
                                }
                            }
                        } label: {
                            PhosphorIcon(name: "ic_phosphor_plus", size: 18)
                        }
                        .accessibilityLabel("Add")
                    }
                }
            }
        }
    }

    @ViewBuilder
    private func channelGroup(_ list: [ChannelSummaryModel]) -> some View {
        SheetGroup {
            ForEach(Array(list.enumerated()), id: \.element.id) { idx, ch in
                let trimmedTopic = ch.topic.trimmingCharacters(in: .whitespacesAndNewlines)
                SheetItemRow(
                    title: ch.name,
                    subtitle: trimmedTopic.isEmpty ? nil : trimmedTopic,
                    action: permissions.canUpdateChannel ? { path.append(.channelEditor(ch.id)) } : nil,
                    leading: {
                        PhosphorIcon(
                            name: ch.kind == .voice ? "ic_phosphor_speaker_high" : "ic_phosphor_hash",
                            size: 18
                        )
                        .foregroundStyle(.secondary)
                        .frame(width: 22)
                    },
                    trailing: {
                        if permissions.canUpdateChannel {
                            PhosphorIcon(name: "ic_phosphor_caret_right", size: 13)
                                .foregroundStyle(.secondary)
                        }
                    }
                )
                if idx < list.count - 1 {
                    SheetRowDivider()
                }
            }
        }
    }

    private var rolesPage: some View {
        adminPage {
            if roles.isEmpty {
                emptyHint("No roles yet.")
            } else {
                SheetGroup {
                    ForEach(Array(roles.enumerated()), id: \.element.id) { idx, role in
                        let tag: String? = role.protected ? "Protected" : (role.isDefault ? "Default" : nil)
                        SheetItemRow(
                            title: role.name,
                            subtitle: "\(role.memberCount) members · \(role.permissions.count) permissions",
                            tag: tag,
                            action: { path.append(.roleEditor(role.rkey)) },
                            leading: {
                                Circle()
                                    .fill(colaAdminRoleColor(role.color))
                                    .frame(width: 12, height: 12)
                            },
                            trailing: {
                                PhosphorIcon(name: "ic_phosphor_caret_right", size: 13)
                                    .foregroundStyle(.secondary)
                            }
                        )
                        if idx < roles.count - 1 {
                            SheetRowDivider()
                        }
                    }
                }
            }
        }
        .navigationTitle("Roles")
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                HStack(spacing: 12) {
                    if isLoading || isBusy {
                        ProgressView().controlSize(.small)
                    }
                    Button {
                        path.append(.roleEditor(nil))
                    } label: {
                        PhosphorIcon(name: "ic_phosphor_plus", size: 18)
                    }
                    .accessibilityLabel("New role")
                }
            }
        }
    }

    private var requestsPage: some View {
        adminPage {
            if pendingApplications.isEmpty {
                emptyHint("No pending requests.")
            } else {
                VStack(spacing: 10) {
                    ForEach(pendingApplications) { app in
                        VStack(alignment: .leading, spacing: 12) {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(app.displayName)
                                    .font(.cola(.subheadline, weight: .semibold))
                                Text("@\(app.handle) · \(app.createdAt)")
                                    .font(.cola(.caption))
                                    .foregroundStyle(.secondary)
                            }
                            HStack(spacing: 8) {
                                Button {
                                    onEvent(.approveApplication(spaceId: spaceId, did: app.did))
                                } label: {
                                    Text("Approve")
                                        .font(.cola(.caption, weight: .semibold))
                                        .foregroundStyle(.white)
                                        .frame(maxWidth: .infinity)
                                        .padding(.vertical, 9)
                                        .background(Capsule().fill(ColaTheme.accent))
                                }
                                .buttonStyle(.plain)
                                .disabled(isBusy)

                                Button {
                                    onEvent(.dismissApplication(spaceId: spaceId, did: app.did))
                                } label: {
                                    Text("Dismiss")
                                        .font(.cola(.caption, weight: .semibold))
                                        .foregroundStyle(.primary)
                                        .frame(maxWidth: .infinity)
                                        .padding(.vertical, 9)
                                        .background(Capsule().fill(Color.primary.opacity(0.08)))
                                }
                                .buttonStyle(.plain)
                                .disabled(isBusy)
                            }
                        }
                        .padding(14)
                        .background(
                            RoundedRectangle(cornerRadius: 16, style: .continuous)
                                .fill(Color.primary.opacity(0.06))
                        )
                    }
                }
            }
        }
        .navigationTitle("Join requests")
        .toolbar { busyToolbarItem }
    }

    private var bansPage: some View {
        adminPage {
            if bans.isEmpty {
                emptyHint("No banned members.")
            } else {
                SheetGroup {
                    ForEach(Array(bans.enumerated()), id: \.element.id) { idx, ban in
                        let sub: String = {
                            if let r = ban.reason, !r.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                                return r
                            }
                            return "@\(ban.handle)"
                        }()
                        SheetItemRow(
                            title: ban.displayName,
                            subtitle: sub,
                            trailing: {
                                if permissions.canUnban {
                                    Menu {
                                        Button("Unban") {
                                            pendingConfirm = AdminConfirm(
                                                title: "Unban \(ban.displayName)?",
                                                message: "They'll be able to rejoin with an invite.",
                                                confirmLabel: "Unban"
                                            ) {
                                                onEvent(.unbanMember(spaceId: spaceId, did: ban.did, reason: nil))
                                            }
                                        }
                                    } label: {
                                        SheetMoreMenuLabel()
                                    }
                                }
                            }
                        )
                        if idx < bans.count - 1 {
                            SheetRowDivider()
                        }
                    }
                }
            }
        }
        .navigationTitle("Bans")
        .toolbar { busyToolbarItem }
    }

    private var modLogPage: some View {
        adminPage {
            if modLog.isEmpty {
                emptyHint("No moderation entries yet.")
            } else {
                SheetGroup {
                    ForEach(Array(modLog.enumerated()), id: \.element.id) { idx, entry in
                        let icon: String = {
                            switch entry.action.lowercased() {
                            case "ban": return "ic_phosphor_prohibit"
                            case "unban": return "ic_phosphor_check"
                            case "kick": return "ic_phosphor_x"
                            default: return "ic_phosphor_scroll"
                            }
                        }()
                        let reasonText = entry.reason?.trimmingCharacters(in: .whitespacesAndNewlines)
                        SheetItemRow(
                            title: "\(entry.action.capitalized) · \(entry.subjectName)",
                            subtitle: (reasonText?.isEmpty == false) ? reasonText : nil,
                            leading: {
                                PhosphorIcon(name: icon, size: 17)
                                    .foregroundStyle(.secondary)
                                    .frame(width: 22)
                            },
                            trailing: {
                                Text(entry.createdAt)
                                    .font(.cola(.caption2))
                                    .foregroundStyle(.secondary)
                            }
                        )
                        if idx < modLog.count - 1 {
                            SheetRowDivider()
                        }
                    }
                }
            }
        }
        .navigationTitle("Mod log")
        .toolbar { busyToolbarItem }
    }

    private func emptyHint(_ text: String) -> some View {
        Text(text)
            .font(.cola(.subheadline))
            .foregroundStyle(.secondary)
            .padding(.top, 12)
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}

private func colaAdminRoleColor(_ hex: String?) -> Color {
    guard let raw = hex?.trimmingCharacters(in: .whitespacesAndNewlines)
        .trimmingCharacters(in: CharacterSet(charactersIn: "#")),
          raw.count == 6,
          let val = UInt32(raw, radix: 16) else { return ColaTheme.accent }
    return Color(
        red: Double((val >> 16) & 0xFF) / 255.0,
        green: Double((val >> 8) & 0xFF) / 255.0,
        blue: Double(val & 0xFF) / 255.0
    )
}

private struct AdminFieldLabel: View {
    let title: String
    var body: some View {
        Text(title.uppercased())
            .font(.cola(.caption, weight: .semibold))
            .foregroundStyle(.secondary)
            .padding(.top, 14)
            .padding(.bottom, 6)
            .padding(.leading, 4)
    }
}

private struct SpaceAdminSettingsPage: View {
    let spaceId: String
    let name: String
    let descriptionText: String
    let requiresApprovalToJoin: Bool
    let linkEmbeds: Bool
    let isLoading: Bool
    let isBusy: Bool
    let error: String?
    let sheetSurface: Color
    let onEvent: (HostEvent) -> Void

    @State private var draftName = ""
    @State private var draftDescription = ""
    @State private var draftRequiresApproval = false
    @State private var draftLinkEmbeds = true

    private var hasChanges: Bool {
        draftName != name
            || draftDescription != descriptionText
            || draftRequiresApproval != requiresApprovalToJoin
            || draftLinkEmbeds != linkEmbeds
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                if let error, !error.isEmpty {
                    Text(error)
                        .font(.cola(.caption))
                        .foregroundStyle(.red)
                        .padding(10)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(
                            RoundedRectangle(cornerRadius: 10, style: .continuous)
                                .fill(Color.red.opacity(0.10))
                        )
                        .padding(.bottom, 8)
                }

                AdminFieldLabel(title: "Name")
                TextField("Space name", text: $draftName)
                    .padding(12)
                    .background(
                        RoundedRectangle(cornerRadius: 12, style: .continuous)
                            .fill(Color.primary.opacity(0.06))
                    )

                AdminFieldLabel(title: "Description")
                TextField("Describe your space", text: $draftDescription, axis: .vertical)
                    .lineLimit(3...6)
                    .padding(12)
                    .background(
                        RoundedRectangle(cornerRadius: 12, style: .continuous)
                            .fill(Color.primary.opacity(0.06))
                    )

                SheetSectionHeader(title: "Options")
                SheetGroup {
                    SheetToggleRow(title: "Require approval to join", isOn: $draftRequiresApproval)
                    SheetRowDivider()
                    SheetToggleRow(title: "Link embeds", isOn: $draftLinkEmbeds)
                }
            }
            .padding(.horizontal, 20)
            .padding(.bottom, 24)
        }
        .navigationTitle("Settings")
        .navigationBarTitleDisplayMode(.inline)
        .toolbarBackground(sheetSurface, for: .navigationBar)
        .background(sheetSurface.ignoresSafeArea())
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                HStack(spacing: 12) {
                    if isLoading || isBusy {
                        ProgressView().controlSize(.small)
                    }
                    if hasChanges {
                        Button("Save") {
                            onEvent(.updateSpaceSettings(
                                spaceId: spaceId,
                                name: draftName,
                                description: draftDescription,
                                requiresApprovalToJoin: draftRequiresApproval,
                                linkEmbeds: draftLinkEmbeds
                            ))
                        }
                        .fontWeight(.semibold)
                        .disabled(isBusy)
                    }
                }
            }
        }
        .onAppear {
            draftName = name
            draftDescription = descriptionText
            draftRequiresApproval = requiresApprovalToJoin
            draftLinkEmbeds = linkEmbeds
        }
        .onChange(of: name) { _, next in draftName = next }
        .onChange(of: descriptionText) { _, next in draftDescription = next }
        .onChange(of: requiresApprovalToJoin) { _, next in draftRequiresApproval = next }
        .onChange(of: linkEmbeds) { _, next in draftLinkEmbeds = next }
    }
}

private struct SpaceAdminChannelEditorPage: View {
    let spaceId: String
    let existing: ChannelSummaryModel?
    let categories: [SpaceCategoryModel]
    let canDelete: Bool
    let isLoading: Bool
    let isBusy: Bool
    let error: String?
    let sheetSurface: Color
    let onEvent: (HostEvent) -> Void
    let onRequestDelete: (ChannelSummaryModel) -> Void
    let onDone: () -> Void

    @State private var didInit = false
    @State private var channelName = ""
    @State private var channelTopic = ""
    @State private var channelKind = "text"
    @State private var channelCategoryRkey = ""

    private var canSave: Bool {
        let cleanName = channelName.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !cleanName.isEmpty else { return false }
        if let existing {
            let cleanTopic = channelTopic.trimmingCharacters(in: .whitespacesAndNewlines)
            return cleanName != existing.name
                || cleanTopic != existing.topic.trimmingCharacters(in: .whitespacesAndNewlines)
                || channelCategoryRkey != (existing.categoryId ?? "")
        }
        return true
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                if let error, !error.isEmpty {
                    Text(error)
                        .font(.cola(.caption))
                        .foregroundStyle(.red)
                        .padding(10)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(
                            RoundedRectangle(cornerRadius: 10, style: .continuous)
                                .fill(Color.red.opacity(0.10))
                        )
                        .padding(.bottom, 8)
                }

                AdminFieldLabel(title: "Name")
                TextField("Channel name", text: $channelName)
                    .padding(12)
                    .background(
                        RoundedRectangle(cornerRadius: 12, style: .continuous)
                            .fill(Color.primary.opacity(0.06))
                    )

                AdminFieldLabel(title: "Topic")
                TextField("Topic (optional)", text: $channelTopic)
                    .padding(12)
                    .background(
                        RoundedRectangle(cornerRadius: 12, style: .continuous)
                            .fill(Color.primary.opacity(0.06))
                    )

                if existing == nil {
                    AdminFieldLabel(title: "Type")
                    Picker("Type", selection: $channelKind) {
                        Text("Text").tag("text")
                        Text("Voice").tag("voice")
                    }
                    .pickerStyle(.segmented)
                }

                SheetSectionHeader(title: "Category")
                SheetGroup {
                    HStack {
                        Text("Category")
                            .font(.cola(.subheadline, weight: .medium))
                        Spacer()
                        Picker("Category", selection: $channelCategoryRkey) {
                            Text("Uncategorized").tag("")
                            ForEach(categories) { cat in
                                Text(cat.name).tag(cat.rkey)
                            }
                        }
                        .labelsHidden()
                    }
                    .padding(.horizontal, 14)
                    .padding(.vertical, 8)
                }

                if let existing, canDelete {
                    SheetDestructiveRow(
                        title: "Delete channel",
                        isEnabled: !isBusy
                    ) {
                        onRequestDelete(existing)
                    }
                    .padding(.top, 24)
                }
            }
            .padding(.horizontal, 20)
            .padding(.bottom, 24)
        }
        .navigationTitle(existing == nil ? "New channel" : "Edit channel")
        .navigationBarTitleDisplayMode(.inline)
        .toolbarBackground(sheetSurface, for: .navigationBar)
        .background(sheetSurface.ignoresSafeArea())
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                HStack(spacing: 12) {
                    if isLoading || isBusy {
                        ProgressView().controlSize(.small)
                    }
                    Button("Save") {
                        let cleanName = channelName.trimmingCharacters(in: .whitespacesAndNewlines)
                        let cleanTopic = channelTopic.trimmingCharacters(in: .whitespacesAndNewlines)
                        if let existing {
                            onEvent(.updateChannel(
                                spaceId: spaceId,
                                channelId: existing.id,
                                name: cleanName,
                                description: cleanTopic,
                                categoryRkey: channelCategoryRkey.isEmpty ? nil : channelCategoryRkey,
                                removeCategory: channelCategoryRkey.isEmpty
                            ))
                        } else {
                            onEvent(.createChannel(
                                spaceId: spaceId,
                                name: cleanName,
                                kind: channelKind,
                                categoryRkey: channelCategoryRkey.isEmpty ? nil : channelCategoryRkey,
                                description: cleanTopic.isEmpty ? nil : cleanTopic
                            ))
                        }
                        onDone()
                    }
                    .fontWeight(.semibold)
                    .disabled(!canSave || isBusy)
                }
            }
        }
        .onAppear {
            guard !didInit else { return }
            didInit = true
            if let existing {
                channelName = existing.name
                channelTopic = existing.topic
                channelKind = existing.kind == .voice ? "voice" : "text"
                channelCategoryRkey = existing.categoryId ?? ""
            }
        }
    }
}

private struct SpaceAdminRoleEditorPage: View {
    let spaceId: String
    let existing: SpaceRoleModel?
    let isLoading: Bool
    let isBusy: Bool
    let error: String?
    let sheetSurface: Color
    let onEvent: (HostEvent) -> Void
    let onRequestDelete: (SpaceRoleModel) -> Void
    let onDone: () -> Void

    @State private var didInit = false
    @State private var roleName = ""
    @State private var roleColor = "#5865F2"
    @State private var roleHoisted = false
    @State private var roleMentionable = false
    @State private var rolePermissions: Set<String> = []

    private var isProtected: Bool { existing?.protected == true }
    private var canSave: Bool {
        !isProtected && !roleName.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                if let error, !error.isEmpty {
                    Text(error)
                        .font(.cola(.caption))
                        .foregroundStyle(.red)
                        .padding(10)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(
                            RoundedRectangle(cornerRadius: 10, style: .continuous)
                                .fill(Color.red.opacity(0.10))
                        )
                        .padding(.bottom, 8)
                }

                if isProtected {
                    Text("This role is protected and can't be edited.")
                        .font(.cola(.caption))
                        .foregroundStyle(.secondary)
                        .padding(12)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(
                            RoundedRectangle(cornerRadius: 12, style: .continuous)
                                .fill(Color.primary.opacity(0.06))
                        )
                        .padding(.top, 8)
                }

                AdminFieldLabel(title: "Name")
                TextField("Role name", text: $roleName)
                    .disabled(isProtected)
                    .padding(12)
                    .background(
                        RoundedRectangle(cornerRadius: 12, style: .continuous)
                            .fill(Color.primary.opacity(0.06))
                    )

                AdminFieldLabel(title: "Color")
                HStack(spacing: 12) {
                    ForEach(colaRoleColorSwatches, id: \.self) { hex in
                        Button {
                            roleColor = hex
                        } label: {
                            Circle()
                                .fill(colaAdminRoleColor(hex))
                                .frame(width: 28, height: 28)
                                .overlay(
                                    Circle().stroke(Color.primary, lineWidth: roleColor == hex ? 2.5 : 0)
                                )
                        }
                        .buttonStyle(.plain)
                        .disabled(isProtected)
                    }
                    Spacer()
                }
                .padding(.vertical, 4)

                SheetSectionHeader(title: "Display")
                SheetGroup {
                    SheetToggleRow(title: "Display separately", isOn: $roleHoisted, isEnabled: !isProtected)
                    SheetRowDivider()
                    SheetToggleRow(title: "Allow @mentions", isOn: $roleMentionable, isEnabled: !isProtected)
                }

                ForEach(colaAdminPermissionGroups) { group in
                    SheetSectionHeader(title: group.title)
                    SheetGroup {
                        ForEach(Array(group.permissions.enumerated()), id: \.element.key) { idx, perm in
                            SheetToggleRow(
                                title: perm.label,
                                isOn: Binding(
                                    get: { rolePermissions.contains(perm.key) },
                                    set: { on in
                                        if on {
                                            rolePermissions.insert(perm.key)
                                        } else {
                                            rolePermissions.remove(perm.key)
                                        }
                                    }
                                ),
                                isEnabled: !isProtected
                            )
                            if idx < group.permissions.count - 1 {
                                SheetRowDivider()
                            }
                        }
                    }
                }

                if let existing, !existing.protected, !existing.isDefault {
                    SheetDestructiveRow(
                        title: "Delete role",
                        isEnabled: !isBusy
                    ) {
                        onRequestDelete(existing)
                    }
                    .padding(.top, 24)
                }
            }
            .padding(.horizontal, 20)
            .padding(.bottom, 24)
        }
        .navigationTitle(existing == nil ? "New role" : (isProtected ? existing?.name ?? "Role" : "Edit role"))
        .navigationBarTitleDisplayMode(.inline)
        .toolbarBackground(sheetSurface, for: .navigationBar)
        .background(sheetSurface.ignoresSafeArea())
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                HStack(spacing: 12) {
                    if isLoading || isBusy {
                        ProgressView().controlSize(.small)
                    }
                    if !isProtected {
                        Button("Save") {
                            let cleanName = roleName.trimmingCharacters(in: .whitespacesAndNewlines)
                            if let existing {
                                onEvent(.updateRole(
                                    spaceId: spaceId,
                                    roleRkey: existing.rkey,
                                    name: cleanName,
                                    color: roleColor,
                                    permissions: Array(rolePermissions),
                                    hoisted: roleHoisted,
                                    mentionable: roleMentionable
                                ))
                            } else {
                                onEvent(.createRole(
                                    spaceId: spaceId,
                                    name: cleanName,
                                    color: roleColor,
                                    permissions: Array(rolePermissions),
                                    hoisted: roleHoisted,
                                    mentionable: roleMentionable
                                ))
                            }
                            onDone()
                        }
                        .fontWeight(.semibold)
                        .disabled(!canSave || isBusy)
                    }
                }
            }
        }
        .onAppear {
            guard !didInit else { return }
            didInit = true
            if let existing {
                roleName = existing.name
                roleColor = existing.color ?? "#5865F2"
                roleHoisted = existing.hoisted
                roleMentionable = existing.mentionable
                rolePermissions = Set(existing.permissions)
            }
        }
    }
}

private enum AdminReorderMode: String, CaseIterable, Identifiable {
    case channels = "Channels"
    case categories = "Categories"
    var id: String { rawValue }
}

private enum AdminLayoutRow: Identifiable, Equatable {
    case header(categoryRkey: String?, name: String)
    case channel(id: String, name: String, isVoice: Bool)

    var id: String {
        switch self {
        case let .header(rkey, _):
            return "hdr:\(rkey ?? "_uncat")"
        case let .channel(chId, _, _):
            return "ch:\(chId)"
        }
    }

    var isHeader: Bool {
        if case .header = self { return true }
        return false
    }
}

private func buildAdminLayoutRows(
    categories: [SpaceCategoryModel],
    channels: [ChannelSummaryModel]
) -> [AdminLayoutRow] {
    let validIds = Set(categories.map(\.rkey))
    var result: [AdminLayoutRow] = [.header(categoryRkey: nil, name: "Uncategorized")]
    for ch in channels where ch.categoryId.map({ $0.isEmpty || !validIds.contains($0) }) ?? true {
        result.append(.channel(id: ch.id, name: ch.name, isVoice: ch.kind == .voice))
    }
    for cat in categories {
        result.append(.header(categoryRkey: cat.rkey, name: cat.name))
        for ch in channels where ch.categoryId == cat.rkey {
            result.append(.channel(id: ch.id, name: ch.name, isVoice: ch.kind == .voice))
        }
    }
    return result
}

/// Moves a single channel row using SwiftUI's `move(fromOffsets:toOffset:)` semantics
/// (where `toOffset` is relative to the array before removal). Headers cannot be moved
/// and channels are clamped so they stay at index >= 1 below the Uncategorized header.
private func moveAdminLayoutRow(
    _ rows: [AdminLayoutRow],
    fromOffsets: IndexSet,
    toOffset: Int
) -> [AdminLayoutRow] {
    guard fromOffsets.count == 1, let src = fromOffsets.first, rows.indices.contains(src) else {
        return rows
    }
    guard !rows[src].isHeader else { return rows }
    let clampedTo = max(1, min(rows.count, toOffset))
    var next = rows
    next.move(fromOffsets: fromOffsets, toOffset: clampedTo)
    return next
}

private func adminGroupsFromRows(_ rows: [AdminLayoutRow]) -> [ChannelLayoutGroupModel] {
    var result: [ChannelLayoutGroupModel] = []
    var currentCategory: String? = nil
    var currentIds: [String] = []
    var hasHeader = false

    func flush() {
        if hasHeader {
            result.append(ChannelLayoutGroupModel(categoryRkey: currentCategory, channelIds: currentIds))
        }
    }

    for row in rows {
        switch row {
        case let .header(rkey, _):
            flush()
            hasHeader = true
            currentCategory = rkey
            currentIds = []
        case let .channel(chId, _, _):
            if !hasHeader {
                hasHeader = true
                currentCategory = nil
                currentIds = []
            }
            currentIds.append(chId)
        }
    }
    flush()
    return result
}

private struct SpaceAdminReorderPage: View {
    let spaceId: String
    let categories: [SpaceCategoryModel]
    let channels: [ChannelSummaryModel]
    let canUpdateChannels: Bool
    let canManageCategories: Bool
    let isLoading: Bool
    let isBusy: Bool
    let error: String?
    let sheetSurface: Color
    let onEvent: (HostEvent) -> Void
    let onDone: () -> Void

    @State private var didInit = false
    @State private var mode: AdminReorderMode = .channels
    @State private var rows: [AdminLayoutRow] = []
    @State private var categoryDraft: [SpaceCategoryModel] = []
    @State private var initialGroups: [ChannelLayoutGroupModel] = []
    @State private var initialCategoryOrder: [String] = []

    private var hasChanges: Bool {
        let currentGroups = adminGroupsFromRows(rows)
        let currentCatOrder = categoryDraft.map(\.rkey)
        return currentGroups != initialGroups || currentCatOrder != initialCategoryOrder
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let error, !error.isEmpty {
                Text(error)
                    .font(.cola(.caption))
                    .foregroundStyle(.red)
                    .padding(10)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(
                        RoundedRectangle(cornerRadius: 10, style: .continuous)
                            .fill(Color.red.opacity(0.10))
                    )
                    .padding(.horizontal, 20)
                    .padding(.bottom, 8)
            }

            if canUpdateChannels && canManageCategories {
                Picker("Mode", selection: $mode) {
                    ForEach(AdminReorderMode.allCases) { m in
                        Text(m.rawValue).tag(m)
                    }
                }
                .pickerStyle(.segmented)
                .padding(.horizontal, 20)
                .padding(.top, 8)
            }

            Text("Drag to reorder. Nothing changes until you save.")
                .font(.cola(.caption))
                .foregroundStyle(.secondary)
                .padding(.horizontal, 20)
                .padding(.vertical, 10)

            List {
                if mode == .channels {
                    ForEach(rows) { row in
                        switch row {
                        case let .header(_, name):
                            Text(name.uppercased())
                                .font(.cola(.caption, weight: .semibold))
                                .foregroundStyle(.secondary)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .padding(.top, 8)
                                .moveDisabled(true)
                                .listRowBackground(sheetSurface)
                                .listRowSeparator(.hidden)
                        case let .channel(_, name, isVoice):
                            HStack(spacing: 12) {
                                PhosphorIcon(
                                    name: isVoice ? "ic_phosphor_speaker_high" : "ic_phosphor_hash",
                                    size: 18
                                )
                                .foregroundStyle(.secondary)
                                .frame(width: 22)
                                Text(name)
                                    .font(.cola(.subheadline, weight: .medium))
                                    .foregroundStyle(.primary)
                                    .lineLimit(1)
                            }
                            .listRowBackground(sheetSurface)
                        }
                    }
                    .onMove { from, to in
                        rows = moveAdminLayoutRow(rows, fromOffsets: from, toOffset: to)
                    }
                } else {
                    ForEach(categoryDraft) { cat in
                        Text(cat.name)
                            .font(.cola(.subheadline, weight: .medium))
                            .foregroundStyle(.primary)
                            .lineLimit(1)
                            .listRowBackground(sheetSurface)
                    }
                    .onMove { from, to in
                        categoryDraft.move(fromOffsets: from, toOffset: to)
                    }
                }
            }
            .listStyle(.plain)
            .scrollContentBackground(.hidden)
            .environment(\.editMode, .constant(.active))
        }
        .navigationTitle("Reorder")
        .navigationBarTitleDisplayMode(.inline)
        .toolbarBackground(sheetSurface, for: .navigationBar)
        .background(sheetSurface.ignoresSafeArea())
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                HStack(spacing: 12) {
                    if isLoading || isBusy {
                        ProgressView().controlSize(.small)
                    }
                    Button("Save") {
                        let outGroups = canUpdateChannels ? adminGroupsFromRows(rows) : initialGroups
                        let outCats = canManageCategories ? categoryDraft.map(\.rkey) : initialCategoryOrder
                        onEvent(.applyChannelLayout(
                            spaceId: spaceId,
                            categoryOrder: outCats,
                            groups: outGroups
                        ))
                        onDone()
                    }
                    .fontWeight(.semibold)
                    .disabled(!hasChanges || isBusy)
                }
            }
        }
        .onAppear {
            guard !didInit else { return }
            didInit = true
            mode = canUpdateChannels ? .channels : .categories
            let builtRows = buildAdminLayoutRows(categories: categories, channels: channels)
            rows = builtRows
            categoryDraft = categories
            initialGroups = adminGroupsFromRows(builtRows)
            initialCategoryOrder = categories.map(\.rkey)
        }
    }
}
