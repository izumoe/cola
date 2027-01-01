package dev.cola.mobile

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay

private sealed interface AdminRoute {
    data object Hub : AdminRoute
    data object Settings : AdminRoute
    data object Invites : AdminRoute
    data object Channels : AdminRoute
    data object Reorder : AdminRoute
    data class ChannelEditor(val channelId: String?) : AdminRoute
    data object Roles : AdminRoute
    data class RoleEditor(val roleRkey: String?) : AdminRoute
    data object Requests : AdminRoute
    data object Bans : AdminRoute
    data object ModLog : AdminRoute
}

private enum class ReorderMode(val label: String) {
    Channels("Channels"),
    Categories("Categories"),
}

private data class AdminConfirm(
    val title: String,
    val message: String,
    val confirmLabel: String,
    val onConfirm: () -> Unit,
)

private data class AdminTextPrompt(
    val title: String,
    val label: String,
    val confirmLabel: String,
    val initialText: String,
    val onSubmit: (String) -> Unit,
)

private data class AdminPermissionGroup(
    val title: String,
    val permissions: List<Pair<String, String>>,
)

private val ADMIN_PERMISSION_GROUPS = listOf(
    AdminPermissionGroup(
        title = "General",
        permissions = listOf(
            "community.admin" to "Administrator",
            "community.manage" to "Manage space",
        ),
    ),
    AdminPermissionGroup(
        title = "Channels",
        permissions = listOf(
            "channel.create" to "Create channels",
            "channel.update" to "Edit channels",
            "channel.delete" to "Delete channels",
        ),
    ),
    AdminPermissionGroup(
        title = "Categories",
        permissions = listOf(
            "category.create" to "Create categories",
            "category.update" to "Edit categories",
            "category.delete" to "Delete categories",
        ),
    ),
    AdminPermissionGroup(
        title = "Invites",
        permissions = listOf(
            "invitation.create" to "Create invites",
            "invitation.delete" to "Revoke invites",
        ),
    ),
    AdminPermissionGroup(
        title = "Members",
        permissions = listOf(
            "member.kick" to "Kick members",
            "member.ban" to "Ban members",
            "member.unban" to "Unban members",
            "approval.manage" to "Manage join requests",
        ),
    ),
    AdminPermissionGroup(
        title = "Moderation",
        permissions = listOf(
            "moderation.viewLog" to "View mod log",
            "role.manage" to "Manage roles",
        ),
    ),
)

private val ROLE_COLOR_SWATCHES = listOf(
    "#5865F2", "#23A55A", "#F59E0B", "#E91E63", "#00A8FC", "#9B59B6", "#ED4245",
)

@Composable
fun SpaceAdminSheetContent(
    payload: SheetPayload.SpaceAdmin,
    onAction: (SheetAction) -> Unit,
    onEvent: (HostEvent) -> Unit,
    modifier: Modifier = Modifier,
) {
    val perms = payload.permissions
    var stack by remember(payload.spaceId) { mutableStateOf(listOf<AdminRoute>(AdminRoute.Hub)) }
    var isForward by remember { mutableStateOf(true) }
    var pendingConfirm by remember { mutableStateOf<AdminConfirm?>(null) }
    var textPrompt by remember { mutableStateOf<AdminTextPrompt?>(null) }
    var promptText by remember { mutableStateOf("") }

    var inviteRequestCount by remember(payload.spaceId) { mutableStateOf<Int?>(null) }
    var inviteCopied by remember(payload.spaceId) { mutableStateOf(false) }

    LaunchedEffect(payload.invitations.size) {
        val requested = inviteRequestCount
        if (requested != null && payload.invitations.size > requested) {
            inviteRequestCount = null
            inviteCopied = true
        }
    }
    LaunchedEffect(payload.error) {
        if (!payload.error.isNullOrBlank()) {
            inviteRequestCount = null
        }
    }
    LaunchedEffect(inviteCopied) {
        if (inviteCopied) {
            delay(1500)
            inviteCopied = false
        }
    }

    fun push(route: AdminRoute) {
        isForward = true
        stack = stack + route
    }

    fun pop() {
        if (stack.size > 1) {
            isForward = false
            stack = stack.dropLast(1)
        }
    }

    BackHandler(enabled = stack.size > 1) { pop() }

    pendingConfirm?.let { confirm ->
        AlertDialog(
            onDismissRequest = { pendingConfirm = null },
            title = { Text(confirm.title) },
            text = { Text(confirm.message) },
            confirmButton = {
                Button(
                    onClick = {
                        pendingConfirm = null
                        confirm.onConfirm()
                    },
                    colors = ButtonDefaults.buttonColors(
                        containerColor = MaterialTheme.colorScheme.error,
                        contentColor = MaterialTheme.colorScheme.onError,
                    ),
                ) {
                    Text(confirm.confirmLabel)
                }
            },
            dismissButton = {
                TextButton(onClick = { pendingConfirm = null }) {
                    Text("Cancel")
                }
            },
        )
    }

    textPrompt?.let { prompt ->
        AlertDialog(
            onDismissRequest = { textPrompt = null },
            title = { Text(prompt.title) },
            text = {
                OutlinedTextField(
                    value = promptText,
                    onValueChange = { promptText = it },
                    label = { Text(prompt.label) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )
            },
            confirmButton = {
                TextButton(
                    enabled = promptText.trim().isNotEmpty(),
                    onClick = {
                        val trimmed = promptText.trim()
                        textPrompt = null
                        if (trimmed.isNotEmpty()) {
                            prompt.onSubmit(trimmed)
                        }
                    },
                ) {
                    Text(prompt.confirmLabel)
                }
            },
            dismissButton = {
                TextButton(onClick = { textPrompt = null }) {
                    Text("Cancel")
                }
            },
        )
    }

    val current = stack.last()
    val pendingApplications = remember(payload.applications) {
        payload.applications.filter { !it.dismissed }
    }
    val activeInvitesCount = remember(payload.invitations) {
        payload.invitations.count { it.active }
    }

    // Hoisted settings draft so Save button can live in the shared header.
    var settingsName by remember(payload.spaceId, payload.name) { mutableStateOf(payload.name) }
    var settingsDesc by remember(payload.spaceId, payload.description) { mutableStateOf(payload.description) }
    var settingsApproval by remember(payload.spaceId, payload.requiresApprovalToJoin) {
        mutableStateOf(payload.requiresApprovalToJoin)
    }
    var settingsEmbeds by remember(payload.spaceId, payload.linkEmbeds) { mutableStateOf(payload.linkEmbeds) }
    val settingsDirty = settingsName != payload.name ||
        settingsDesc != payload.description ||
        settingsApproval != payload.requiresApprovalToJoin ||
        settingsEmbeds != payload.linkEmbeds

    // Hoisted editor drafts keyed by active route so Save button lives in the header.
    val chRoute = current as? AdminRoute.ChannelEditor
    val editingChannel = chRoute?.channelId?.let { id -> payload.channels.firstOrNull { it.id == id } }
    var chName by remember(chRoute) { mutableStateOf(editingChannel?.name ?: "") }
    var chTopic by remember(chRoute) { mutableStateOf(editingChannel?.topic ?: "") }
    var chKind by remember(chRoute) {
        mutableStateOf(if (editingChannel?.kind == ChannelKindModel.VOICE) "voice" else "text")
    }
    var chCategory by remember(chRoute) { mutableStateOf(editingChannel?.categoryId ?: "") }
    val chCanSave = chName.trim().isNotEmpty() && (
        editingChannel == null ||
            chName.trim() != editingChannel.name ||
            chTopic.trim() != editingChannel.topic.trim() ||
            chCategory != (editingChannel.categoryId ?: "")
        )

    val roleRoute = current as? AdminRoute.RoleEditor
    val editingRole = roleRoute?.roleRkey?.let { rkey -> payload.roles.firstOrNull { it.rkey == rkey } }
    val roleProtected = editingRole?.protected == true
    var roleName by remember(roleRoute) { mutableStateOf(editingRole?.name ?: "") }
    var roleColor by remember(roleRoute) { mutableStateOf(editingRole?.color ?: "#5865F2") }
    var roleHoisted by remember(roleRoute) { mutableStateOf(editingRole?.hoisted ?: false) }
    var roleMentionable by remember(roleRoute) { mutableStateOf(editingRole?.mentionable ?: false) }
    var rolePerms by remember(roleRoute) { mutableStateOf(editingRole?.permissions?.toSet() ?: emptySet()) }
    val roleCanSave = !roleProtected && roleName.trim().isNotEmpty()

    // Hoisted reorder draft keyed on entering the Reorder route.
    val reorderRoute = current as? AdminRoute.Reorder
    var reorderMode by remember(reorderRoute) {
        mutableStateOf(if (perms.canUpdateChannel) ReorderMode.Channels else ReorderMode.Categories)
    }
    var reorderRows by remember(reorderRoute) {
        mutableStateOf(buildLayoutRows(payload.categories, payload.channels))
    }
    var reorderCategories by remember(reorderRoute) { mutableStateOf(payload.categories) }
    val initialReorderGroups = remember(reorderRoute) {
        layoutGroupsFromRows(buildLayoutRows(payload.categories, payload.channels))
    }
    val initialCategoryOrder = remember(reorderRoute) {
        payload.categories.map { it.rkey }
    }
    val reorderDirty = layoutGroupsFromRows(reorderRows) != initialReorderGroups ||
        reorderCategories.map { it.rkey } != initialCategoryOrder

    val pageTitle = when (current) {
        AdminRoute.Hub -> "Manage space"
        AdminRoute.Settings -> "Settings"
        AdminRoute.Invites -> "Invites"
        AdminRoute.Channels -> "Channels"
        AdminRoute.Reorder -> "Reorder"
        is AdminRoute.ChannelEditor -> if (editingChannel == null) "New channel" else "Edit channel"
        AdminRoute.Roles -> "Roles"
        is AdminRoute.RoleEditor -> when {
            editingRole == null -> "New role"
            roleProtected -> editingRole.name
            else -> "Edit role"
        }
        AdminRoute.Requests -> "Join requests"
        AdminRoute.Bans -> "Bans"
        AdminRoute.ModLog -> "Mod log"
    }

    var showChannelAddMenu by remember { mutableStateOf(false) }

    Column(modifier = modifier.fillMaxSize()) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 12.dp, vertical = 4.dp),
        ) {
            if (stack.size > 1) {
                IconButton(onClick = { pop() }) {
                    Icon(
                        painter = painterResource(R.drawable.ic_phosphor_caret_left),
                        contentDescription = "Back",
                        tint = MaterialTheme.colorScheme.onSurface,
                        modifier = Modifier.size(20.dp),
                    )
                }
            } else {
                Spacer(modifier = Modifier.width(8.dp))
            }

            Text(
                text = pageTitle,
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.Bold,
                modifier = Modifier.weight(1f),
            )

            if (payload.isLoading || payload.isBusy) {
                CircularProgressIndicator(
                    modifier = Modifier
                        .padding(end = 8.dp)
                        .size(18.dp),
                    strokeWidth = 2.dp,
                )
            }

            when (current) {
                AdminRoute.Settings -> {
                    if (settingsDirty) {
                        TextButton(
                            enabled = !payload.isBusy,
                            onClick = {
                                onEvent(
                                    HostEvent.UpdateSpaceSettings(
                                        spaceId = payload.spaceId,
                                        name = settingsName,
                                        description = settingsDesc,
                                        requiresApprovalToJoin = settingsApproval,
                                        linkEmbeds = settingsEmbeds,
                                    ),
                                )
                            },
                        ) {
                            Text("Save", fontWeight = FontWeight.SemiBold)
                        }
                    }
                }
                AdminRoute.Invites -> {
                    if (perms.canManageInvites) {
                        IconButton(
                            enabled = !payload.isBusy,
                            onClick = { onAction(SheetAction.CreateSpaceInvite(payload.spaceId)) },
                        ) {
                            Icon(
                                painter = painterResource(R.drawable.ic_phosphor_plus),
                                contentDescription = "Create invite",
                                tint = MaterialTheme.colorScheme.primary,
                                modifier = Modifier.size(20.dp),
                            )
                        }
                    }
                }
                AdminRoute.Channels -> {
                    if ((perms.canUpdateChannel || perms.canManageCategories) && payload.channels.isNotEmpty()) {
                        TextButton(onClick = { push(AdminRoute.Reorder) }) {
                            Text("Reorder")
                        }
                    }
                    if (perms.canCreateChannel || perms.canManageCategories) {
                        Box {
                            IconButton(onClick = { showChannelAddMenu = true }) {
                                Icon(
                                    painter = painterResource(R.drawable.ic_phosphor_plus),
                                    contentDescription = "Add",
                                    tint = MaterialTheme.colorScheme.primary,
                                    modifier = Modifier.size(20.dp),
                                )
                            }
                            DropdownMenu(
                                expanded = showChannelAddMenu,
                                onDismissRequest = { showChannelAddMenu = false },
                            ) {
                                if (perms.canCreateChannel) {
                                    DropdownMenuItem(
                                        text = { Text("New channel") },
                                        onClick = {
                                            showChannelAddMenu = false
                                            push(AdminRoute.ChannelEditor(null))
                                        },
                                    )
                                }
                                if (perms.canManageCategories) {
                                    DropdownMenuItem(
                                        text = { Text("New category") },
                                        onClick = {
                                            showChannelAddMenu = false
                                            promptText = ""
                                            textPrompt = AdminTextPrompt(
                                                title = "New category",
                                                label = "Category name",
                                                confirmLabel = "Create",
                                                initialText = "",
                                            ) { newName ->
                                                onEvent(HostEvent.CreateCategory(payload.spaceId, newName))
                                            }
                                        },
                                    )
                                }
                            }
                        }
                    }
                }
                AdminRoute.Reorder -> {
                    TextButton(
                        enabled = reorderDirty && !payload.isBusy,
                        onClick = {
                            val outGroups = if (perms.canUpdateChannel) {
                                layoutGroupsFromRows(reorderRows)
                            } else {
                                initialReorderGroups
                            }
                            val outCats = if (perms.canManageCategories) {
                                reorderCategories.map { it.rkey }
                            } else {
                                initialCategoryOrder
                            }
                            onEvent(
                                HostEvent.ApplyChannelLayout(
                                    spaceId = payload.spaceId,
                                    categoryOrder = outCats,
                                    groups = outGroups,
                                ),
                            )
                            pop()
                        },
                    ) {
                        Text("Save", fontWeight = FontWeight.SemiBold)
                    }
                }
                is AdminRoute.ChannelEditor -> {
                    TextButton(
                        enabled = chCanSave && !payload.isBusy,
                        onClick = {
                            val cleanName = chName.trim()
                            val cleanTopic = chTopic.trim()
                            if (editingChannel != null) {
                                onEvent(
                                    HostEvent.UpdateChannel(
                                        spaceId = payload.spaceId,
                                        channelId = editingChannel.id,
                                        name = cleanName,
                                        description = cleanTopic,
                                        categoryRkey = chCategory.ifEmpty { null },
                                        removeCategory = chCategory.isEmpty(),
                                    ),
                                )
                            } else {
                                onEvent(
                                    HostEvent.CreateChannel(
                                        spaceId = payload.spaceId,
                                        name = cleanName,
                                        kind = chKind,
                                        categoryRkey = chCategory.ifEmpty { null },
                                        description = cleanTopic.ifEmpty { null },
                                    ),
                                )
                            }
                            pop()
                        },
                    ) {
                        Text("Save", fontWeight = FontWeight.SemiBold)
                    }
                }
                AdminRoute.Roles -> {
                    IconButton(onClick = { push(AdminRoute.RoleEditor(null)) }) {
                        Icon(
                            painter = painterResource(R.drawable.ic_phosphor_plus),
                            contentDescription = "New role",
                            tint = MaterialTheme.colorScheme.primary,
                            modifier = Modifier.size(20.dp),
                        )
                    }
                }
                is AdminRoute.RoleEditor -> {
                    if (!roleProtected) {
                        TextButton(
                            enabled = roleCanSave && !payload.isBusy,
                            onClick = {
                                val cleanName = roleName.trim()
                                if (editingRole != null) {
                                    onEvent(
                                        HostEvent.UpdateRole(
                                            spaceId = payload.spaceId,
                                            roleRkey = editingRole.rkey,
                                            name = cleanName,
                                            color = roleColor,
                                            permissions = rolePerms.toList(),
                                            hoisted = roleHoisted,
                                            mentionable = roleMentionable,
                                        ),
                                    )
                                } else {
                                    onEvent(
                                        HostEvent.CreateRole(
                                            spaceId = payload.spaceId,
                                            name = cleanName,
                                            color = roleColor,
                                            permissions = rolePerms.toList(),
                                            hoisted = roleHoisted,
                                            mentionable = roleMentionable,
                                        ),
                                    )
                                }
                                pop()
                            },
                        ) {
                            Text("Save", fontWeight = FontWeight.SemiBold)
                        }
                    }
                }
                else -> Unit
            }
        }

        if (!payload.error.isNullOrBlank()) {
            Surface(
                color = MaterialTheme.colorScheme.errorContainer,
                shape = RoundedCornerShape(10.dp),
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp, vertical = 6.dp),
            ) {
                Text(
                    text = payload.error,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onErrorContainer,
                    modifier = Modifier.padding(10.dp),
                )
            }
        }

        AnimatedContent(
            targetState = current,
            transitionSpec = {
                val dir = if (isForward) 1 else -1
                (slideInHorizontally { it * dir / 3 } + fadeIn()) togetherWith
                    (slideOutHorizontally { -it * dir / 3 } + fadeOut())
            },
            label = "admin_page",
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f),
        ) { route ->
            AdminScrollPage {
                when (route) {
                    AdminRoute.Hub -> {
                        Text(
                            text = payload.name,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Spacer(modifier = Modifier.height(12.dp))

                        val showInviteTile = perms.canManageInvites
                        val showRequestsTile = perms.canManageApplications && pendingApplications.isNotEmpty()
                        if (showInviteTile || showRequestsTile) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                if (showInviteTile) {
                                    SheetActionTile(
                                        iconRes = if (inviteCopied) R.drawable.ic_phosphor_check else R.drawable.ic_phosphor_plus,
                                        title = if (inviteCopied) "Copied" else "Invite",
                                        isActive = inviteCopied,
                                        isLoading = inviteRequestCount != null && payload.isBusy,
                                        enabled = !payload.isBusy,
                                        onClick = {
                                            inviteRequestCount = payload.invitations.size
                                            onAction(SheetAction.CreateSpaceInvite(payload.spaceId))
                                        },
                                        modifier = Modifier.weight(1f),
                                    )
                                }
                                if (showRequestsTile) {
                                    val count = pendingApplications.size
                                    SheetActionTile(
                                        iconRes = R.drawable.ic_phosphor_user_plus,
                                        title = if (count == 1) "1 request" else "$count requests",
                                        onClick = { push(AdminRoute.Requests) },
                                        modifier = Modifier.weight(1f),
                                    )
                                }
                            }
                            Spacer(modifier = Modifier.height(4.dp))
                        }

                        if (perms.canManageSpace || perms.canManageInvites) {
                            SheetSectionHeader("Space")
                            SheetGroup {
                                if (perms.canManageSpace) {
                                    SheetNavRow(
                                        iconRes = R.drawable.ic_phosphor_gear_six,
                                        title = "Settings",
                                        onClick = { push(AdminRoute.Settings) },
                                    )
                                    if (perms.canManageInvites) SheetRowDivider()
                                }
                                if (perms.canManageInvites) {
                                    SheetNavRow(
                                        iconRes = R.drawable.ic_phosphor_link,
                                        title = "Invites",
                                        value = "$activeInvitesCount",
                                        onClick = { push(AdminRoute.Invites) },
                                    )
                                }
                            }
                        }

                        val canChannels = perms.canCreateChannel || perms.canUpdateChannel ||
                            perms.canDeleteChannel || perms.canManageCategories
                        if (canChannels || perms.canManageRoles) {
                            SheetSectionHeader("Structure")
                            SheetGroup {
                                if (canChannels) {
                                    SheetNavRow(
                                        iconRes = R.drawable.ic_phosphor_hash,
                                        title = "Channels & categories",
                                        value = "${payload.channels.size}",
                                        onClick = { push(AdminRoute.Channels) },
                                    )
                                    if (perms.canManageRoles) SheetRowDivider()
                                }
                                if (perms.canManageRoles) {
                                    SheetNavRow(
                                        iconRes = R.drawable.ic_phosphor_shield,
                                        title = "Roles",
                                        value = "${payload.roles.size}",
                                        onClick = { push(AdminRoute.Roles) },
                                    )
                                }
                            }
                        }

                        if (perms.canManageApplications || perms.canBan || perms.canUnban || perms.canViewModLog) {
                            SheetSectionHeader("Moderation")
                            SheetGroup {
                                if (perms.canManageApplications) {
                                    SheetNavRow(
                                        iconRes = R.drawable.ic_phosphor_user_plus,
                                        title = "Join requests",
                                        value = "${pendingApplications.size}",
                                        onClick = { push(AdminRoute.Requests) },
                                    )
                                    if (perms.canBan || perms.canUnban || perms.canViewModLog) SheetRowDivider()
                                }
                                if (perms.canBan || perms.canUnban) {
                                    SheetNavRow(
                                        iconRes = R.drawable.ic_phosphor_prohibit,
                                        title = "Bans",
                                        value = "${payload.bans.size}",
                                        onClick = { push(AdminRoute.Bans) },
                                    )
                                    if (perms.canViewModLog) SheetRowDivider()
                                }
                                if (perms.canViewModLog) {
                                    SheetNavRow(
                                        iconRes = R.drawable.ic_phosphor_scroll,
                                        title = "Mod log",
                                        onClick = { push(AdminRoute.ModLog) },
                                    )
                                }
                            }
                        }
                    }

                    AdminRoute.Settings -> {
                        AdminFieldLabel("Name")
                        OutlinedTextField(
                            value = settingsName,
                            onValueChange = { settingsName = it },
                            placeholder = { Text("Space name") },
                            singleLine = true,
                            shape = RoundedCornerShape(12.dp),
                            modifier = Modifier.fillMaxWidth(),
                        )
                        AdminFieldLabel("Description")
                        OutlinedTextField(
                            value = settingsDesc,
                            onValueChange = { settingsDesc = it },
                            placeholder = { Text("Describe your space") },
                            minLines = 3,
                            maxLines = 6,
                            shape = RoundedCornerShape(12.dp),
                            modifier = Modifier.fillMaxWidth(),
                        )
                        SheetSectionHeader("Options")
                        SheetGroup {
                            SheetToggleRow(
                                title = "Require approval to join",
                                checked = settingsApproval,
                                onCheckedChange = { settingsApproval = it },
                            )
                            SheetRowDivider()
                            SheetToggleRow(
                                title = "Link embeds",
                                checked = settingsEmbeds,
                                onCheckedChange = { settingsEmbeds = it },
                            )
                        }
                    }

                    AdminRoute.Invites -> {
                        if (payload.invitations.isEmpty()) {
                            AdminEmptyHint("No active invitations.")
                        } else {
                            SheetGroup {
                                payload.invitations.forEachIndexed { idx, inv ->
                                    var menuOpen by remember(inv.code) { mutableStateOf(false) }
                                    val usage = inv.maxUses?.let { "${inv.uses}/$it uses" } ?: "${inv.uses} uses"
                                    SheetItemRow(
                                        title = inv.code,
                                        subtitle = usage,
                                        onClick = {
                                            if (inv.url.isNotEmpty()) {
                                                onAction(SheetAction.CopyText(inv.url))
                                            }
                                        },
                                        trailing = {
                                            Box {
                                                SheetMoreButton(onClick = { menuOpen = true })
                                                DropdownMenu(
                                                    expanded = menuOpen,
                                                    onDismissRequest = { menuOpen = false },
                                                ) {
                                                    DropdownMenuItem(
                                                        text = { Text("Copy link") },
                                                        onClick = {
                                                            menuOpen = false
                                                            if (inv.url.isNotEmpty()) {
                                                                onAction(SheetAction.CopyText(inv.url))
                                                            }
                                                        },
                                                    )
                                                    if (perms.canManageInvites) {
                                                        DropdownMenuItem(
                                                            text = {
                                                                Text(
                                                                    "Revoke",
                                                                    color = MaterialTheme.colorScheme.error,
                                                                )
                                                            },
                                                            onClick = {
                                                                menuOpen = false
                                                                pendingConfirm = AdminConfirm(
                                                                    title = "Revoke invite?",
                                                                    message = "Anyone with this link won't be able to join.",
                                                                    confirmLabel = "Revoke",
                                                                ) {
                                                                    onEvent(HostEvent.DeleteInvitation(payload.spaceId, inv.code))
                                                                }
                                                            },
                                                        )
                                                    }
                                                }
                                            }
                                        },
                                    )
                                    if (idx < payload.invitations.lastIndex) SheetRowDivider()
                                }
                            }
                        }
                    }

                    AdminRoute.Channels -> {
                        val validCategoryIds = payload.categories.map { it.rkey }.toSet()
                        val uncategorized = payload.channels.filter {
                            it.categoryId.isNullOrEmpty() || it.categoryId !in validCategoryIds
                        }

                        if (uncategorized.isNotEmpty()) {
                            SheetSectionHeader("Uncategorized")
                            ChannelGroupCard(
                                channels = uncategorized,
                                canUpdate = perms.canUpdateChannel,
                                onEdit = { ch -> push(AdminRoute.ChannelEditor(ch.id)) },
                            )
                        }

                        payload.categories.forEach { cat ->
                            val catChannels = payload.channels.filter { it.categoryId == cat.rkey }
                            var catMenuOpen by remember(cat.rkey) { mutableStateOf(false) }
                            Row(
                                verticalAlignment = Alignment.Bottom,
                                modifier = Modifier.fillMaxWidth(),
                            ) {
                                SheetSectionHeader(
                                    title = cat.name,
                                    modifier = Modifier.weight(1f),
                                )
                                if (perms.canManageCategories) {
                                    Box {
                                        SheetMoreButton(onClick = { catMenuOpen = true })
                                        DropdownMenu(
                                            expanded = catMenuOpen,
                                            onDismissRequest = { catMenuOpen = false },
                                        ) {
                                            DropdownMenuItem(
                                                text = { Text("Rename") },
                                                onClick = {
                                                    catMenuOpen = false
                                                    promptText = cat.name
                                                    textPrompt = AdminTextPrompt(
                                                        title = "Rename category",
                                                        label = "Category name",
                                                        confirmLabel = "Save",
                                                        initialText = cat.name,
                                                    ) { newName ->
                                                        onEvent(HostEvent.UpdateCategory(payload.spaceId, cat.rkey, newName))
                                                    }
                                                },
                                            )
                                            DropdownMenuItem(
                                                text = {
                                                    Text(
                                                        "Delete",
                                                        color = MaterialTheme.colorScheme.error,
                                                    )
                                                },
                                                onClick = {
                                                    catMenuOpen = false
                                                    pendingConfirm = AdminConfirm(
                                                        title = "Delete category?",
                                                        message = "Channels in it become uncategorized.",
                                                        confirmLabel = "Delete",
                                                    ) {
                                                        onEvent(HostEvent.DeleteCategory(payload.spaceId, cat.rkey))
                                                    }
                                                },
                                            )
                                        }
                                    }
                                }
                            }
                            if (catChannels.isEmpty()) {
                                Text(
                                    text = "No channels in this category.",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    modifier = Modifier.padding(horizontal = 4.dp, vertical = 6.dp),
                                )
                            } else {
                                ChannelGroupCard(
                                    channels = catChannels,
                                    canUpdate = perms.canUpdateChannel,
                                    onEdit = { ch -> push(AdminRoute.ChannelEditor(ch.id)) },
                                )
                            }
                        }

                        if (uncategorized.isEmpty() && payload.categories.isEmpty()) {
                            AdminEmptyHint("No channels yet.")
                        }
                    }

                    AdminRoute.Reorder -> {
                        if (perms.canUpdateChannel && perms.canManageCategories) {
                            Spacer(modifier = Modifier.height(4.dp))
                            SingleChoiceSegmentedButtonRow(modifier = Modifier.fillMaxWidth()) {
                                ReorderMode.entries.forEachIndexed { index, mode ->
                                    SegmentedButton(
                                        selected = reorderMode == mode,
                                        onClick = { reorderMode = mode },
                                        shape = SegmentedButtonDefaults.itemShape(
                                            index = index,
                                            count = ReorderMode.entries.size,
                                        ),
                                        label = { Text(mode.label) },
                                    )
                                }
                            }
                        }
                        Spacer(modifier = Modifier.height(10.dp))
                        Text(
                            text = "Drag to reorder. Nothing changes until you save.",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Spacer(modifier = Modifier.height(8.dp))

                        if (reorderMode == ReorderMode.Channels) {
                            ReorderableColumn(
                                items = reorderRows,
                                key = { it.stableKey },
                                canDrag = { it is LayoutRow.Channel },
                                onMove = { from, to ->
                                    reorderRows = moveChannelLayoutRow(reorderRows, from, to)
                                },
                            ) { row, isDragging, handleModifier ->
                                when (row) {
                                    is LayoutRow.Header -> {
                                        SheetSectionHeader(title = row.name)
                                    }
                                    is LayoutRow.Channel -> {
                                        Row(
                                            verticalAlignment = Alignment.CenterVertically,
                                            modifier = Modifier
                                                .fillMaxWidth()
                                                .background(
                                                    if (isDragging) MaterialTheme.colorScheme.surfaceContainerHigh
                                                    else MaterialTheme.colorScheme.surfaceContainerLow,
                                                )
                                                .padding(horizontal = 12.dp, vertical = 12.dp),
                                        ) {
                                            Icon(
                                                painter = painterResource(
                                                    if (row.isVoice) R.drawable.ic_phosphor_speaker_high
                                                    else R.drawable.ic_phosphor_hash,
                                                ),
                                                contentDescription = null,
                                                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                                modifier = Modifier.size(18.dp),
                                            )
                                            Spacer(modifier = Modifier.width(12.dp))
                                            Text(
                                                text = row.name,
                                                style = MaterialTheme.typography.titleSmall,
                                                fontWeight = FontWeight.Medium,
                                                color = MaterialTheme.colorScheme.onSurface,
                                                modifier = Modifier.weight(1f),
                                            )
                                            Box(
                                                modifier = handleModifier
                                                    .size(32.dp),
                                                contentAlignment = Alignment.Center,
                                            ) {
                                                Icon(
                                                    painter = painterResource(R.drawable.ic_phosphor_dots_six_vertical),
                                                    contentDescription = "Drag to reorder",
                                                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                                    modifier = Modifier.size(18.dp),
                                                )
                                            }
                                        }
                                    }
                                }
                            }
                        } else {
                            ReorderableColumn(
                                items = reorderCategories,
                                key = { it.rkey },
                                canDrag = { true },
                                onMove = { from, to ->
                                    reorderCategories = moveListItem(reorderCategories, from, to)
                                },
                            ) { cat, isDragging, handleModifier ->
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .background(
                                            if (isDragging) MaterialTheme.colorScheme.surfaceContainerHigh
                                            else MaterialTheme.colorScheme.surfaceContainerLow,
                                        )
                                        .padding(horizontal = 12.dp, vertical = 12.dp),
                                ) {
                                    Text(
                                        text = cat.name,
                                        style = MaterialTheme.typography.titleSmall,
                                        fontWeight = FontWeight.Medium,
                                        color = MaterialTheme.colorScheme.onSurface,
                                        modifier = Modifier.weight(1f),
                                    )
                                    Box(
                                        modifier = handleModifier
                                            .size(32.dp),
                                        contentAlignment = Alignment.Center,
                                    ) {
                                        Icon(
                                            painter = painterResource(R.drawable.ic_phosphor_dots_six_vertical),
                                            contentDescription = "Drag to reorder",
                                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                            modifier = Modifier.size(18.dp),
                                        )
                                    }
                                }
                            }
                        }
                    }

                    is AdminRoute.ChannelEditor -> {
                        AdminFieldLabel("Name")
                        OutlinedTextField(
                            value = chName,
                            onValueChange = { chName = it },
                            placeholder = { Text("Channel name") },
                            singleLine = true,
                            shape = RoundedCornerShape(12.dp),
                            modifier = Modifier.fillMaxWidth(),
                        )
                        AdminFieldLabel("Topic")
                        OutlinedTextField(
                            value = chTopic,
                            onValueChange = { chTopic = it },
                            placeholder = { Text("Topic (optional)") },
                            singleLine = true,
                            shape = RoundedCornerShape(12.dp),
                            modifier = Modifier.fillMaxWidth(),
                        )
                        if (editingChannel == null) {
                            AdminFieldLabel("Type")
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                FilterChip(
                                    selected = chKind == "text",
                                    onClick = { chKind = "text" },
                                    label = { Text("Text") },
                                )
                                FilterChip(
                                    selected = chKind == "voice",
                                    onClick = { chKind = "voice" },
                                    label = { Text("Voice") },
                                )
                            }
                        }
                        SheetSectionHeader("Category")
                        var catPickerOpen by remember { mutableStateOf(false) }
                        val selectedCatLabel = payload.categories
                            .firstOrNull { it.rkey == chCategory }?.name ?: "Uncategorized"
                        SheetGroup {
                            Box {
                                SheetItemRow(
                                    title = "Category",
                                    onClick = { catPickerOpen = true },
                                    trailing = {
                                        Row(verticalAlignment = Alignment.CenterVertically) {
                                            Text(
                                                text = selectedCatLabel,
                                                style = MaterialTheme.typography.bodySmall,
                                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                            )
                                            Spacer(modifier = Modifier.width(6.dp))
                                            Icon(
                                                painter = painterResource(R.drawable.ic_phosphor_caret_right),
                                                contentDescription = null,
                                                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                                modifier = Modifier.size(13.dp),
                                            )
                                        }
                                    },
                                )
                                DropdownMenu(
                                    expanded = catPickerOpen,
                                    onDismissRequest = { catPickerOpen = false },
                                ) {
                                    DropdownMenuItem(
                                        text = { Text("Uncategorized") },
                                        onClick = {
                                            chCategory = ""
                                            catPickerOpen = false
                                        },
                                    )
                                    payload.categories.forEach { cat ->
                                        DropdownMenuItem(
                                            text = { Text(cat.name) },
                                            onClick = {
                                                chCategory = cat.rkey
                                                catPickerOpen = false
                                            },
                                        )
                                    }
                                }
                            }
                        }
                        if (editingChannel != null && perms.canDeleteChannel) {
                            Spacer(modifier = Modifier.height(24.dp))
                            SheetDestructiveRow(
                                title = "Delete channel",
                                enabled = !payload.isBusy,
                                onClick = {
                                    pendingConfirm = AdminConfirm(
                                        title = "Delete #${editingChannel.name}?",
                                        message = "Messages in this channel will be gone.",
                                        confirmLabel = "Delete",
                                    ) {
                                        onEvent(HostEvent.DeleteChannel(payload.spaceId, editingChannel.id))
                                        pop()
                                    }
                                },
                            )
                        }
                    }

                    AdminRoute.Roles -> {
                        if (payload.roles.isEmpty()) {
                            AdminEmptyHint("No roles yet.")
                        } else {
                            SheetGroup {
                                payload.roles.forEachIndexed { idx, role ->
                                    val tag = when {
                                        role.protected -> "Protected"
                                        role.isDefault -> "Default"
                                        else -> null
                                    }
                                    SheetItemRow(
                                        title = role.name,
                                        subtitle = "${role.memberCount} members · ${role.permissions.size} permissions",
                                        tag = tag,
                                        onClick = { push(AdminRoute.RoleEditor(role.rkey)) },
                                        leading = {
                                            Box(
                                                modifier = Modifier
                                                    .size(12.dp)
                                                    .clip(CircleShape)
                                                    .background(parseHexColorOrNull(role.color) ?: MaterialTheme.colorScheme.primary),
                                            )
                                        },
                                        trailing = {
                                            Icon(
                                                painter = painterResource(R.drawable.ic_phosphor_caret_right),
                                                contentDescription = null,
                                                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                                modifier = Modifier.size(13.dp),
                                            )
                                        },
                                    )
                                    if (idx < payload.roles.lastIndex) SheetRowDivider()
                                }
                            }
                        }
                    }

                    is AdminRoute.RoleEditor -> {
                        if (roleProtected) {
                            Surface(
                                shape = RoundedCornerShape(12.dp),
                                color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.06f),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(top = 8.dp),
                            ) {
                                Text(
                                    text = "This role is protected and can't be edited.",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    modifier = Modifier.padding(12.dp),
                                )
                            }
                        }
                        AdminFieldLabel("Name")
                        OutlinedTextField(
                            value = roleName,
                            onValueChange = { roleName = it },
                            enabled = !roleProtected,
                            placeholder = { Text("Role name") },
                            singleLine = true,
                            shape = RoundedCornerShape(12.dp),
                            modifier = Modifier.fillMaxWidth(),
                        )
                        AdminFieldLabel("Color")
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                            modifier = Modifier.padding(vertical = 4.dp),
                        ) {
                            ROLE_COLOR_SWATCHES.forEach { hex ->
                                val swatchColor = parseHexColorOrNull(hex) ?: MaterialTheme.colorScheme.primary
                                Box(
                                    modifier = Modifier
                                        .size(28.dp)
                                        .clip(CircleShape)
                                        .background(swatchColor)
                                        .alpha(if (roleProtected) 0.5f else 1f)
                                        .clickable(enabled = !roleProtected) { roleColor = hex },
                                    contentAlignment = Alignment.Center,
                                ) {
                                    if (roleColor == hex) {
                                        Box(
                                            modifier = Modifier
                                                .size(10.dp)
                                                .clip(CircleShape)
                                                .background(Color.White),
                                        )
                                    }
                                }
                            }
                        }
                        SheetSectionHeader("Display")
                        SheetGroup {
                            SheetToggleRow(
                                title = "Display separately",
                                checked = roleHoisted,
                                enabled = !roleProtected,
                                onCheckedChange = { roleHoisted = it },
                            )
                            SheetRowDivider()
                            SheetToggleRow(
                                title = "Allow @mentions",
                                checked = roleMentionable,
                                enabled = !roleProtected,
                                onCheckedChange = { roleMentionable = it },
                            )
                        }
                        ADMIN_PERMISSION_GROUPS.forEach { group ->
                            SheetSectionHeader(group.title)
                            SheetGroup {
                                group.permissions.forEachIndexed { idx, (key, label) ->
                                    SheetToggleRow(
                                        title = label,
                                        checked = key in rolePerms,
                                        enabled = !roleProtected,
                                        onCheckedChange = { on ->
                                            rolePerms = if (on) rolePerms + key else rolePerms - key
                                        },
                                    )
                                    if (idx < group.permissions.lastIndex) SheetRowDivider()
                                }
                            }
                        }
                        if (editingRole != null && !editingRole.protected && !editingRole.isDefault) {
                            Spacer(modifier = Modifier.height(24.dp))
                            SheetDestructiveRow(
                                title = "Delete role",
                                enabled = !payload.isBusy,
                                onClick = {
                                    pendingConfirm = AdminConfirm(
                                        title = "Delete ${editingRole.name}?",
                                        message = "Members will lose this role and its permissions.",
                                        confirmLabel = "Delete",
                                    ) {
                                        onEvent(HostEvent.DeleteRole(payload.spaceId, editingRole.rkey))
                                        pop()
                                    }
                                },
                            )
                        }
                    }

                    AdminRoute.Requests -> {
                        if (pendingApplications.isEmpty()) {
                            AdminEmptyHint("No pending requests.")
                        } else {
                            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                                pendingApplications.forEach { app ->
                                    Column(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .clip(RoundedCornerShape(16.dp))
                                            .background(MaterialTheme.colorScheme.onSurface.copy(alpha = 0.06f))
                                            .padding(14.dp),
                                        verticalArrangement = Arrangement.spacedBy(12.dp),
                                    ) {
                                        Column {
                                            Text(
                                                text = app.displayName,
                                                style = MaterialTheme.typography.titleSmall,
                                                fontWeight = FontWeight.SemiBold,
                                            )
                                            Text(
                                                text = "@${app.handle} · ${app.createdAt}",
                                                style = MaterialTheme.typography.bodySmall,
                                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                            )
                                        }
                                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                            Box(
                                                modifier = Modifier
                                                    .weight(1f)
                                                    .clip(CircleShape)
                                                    .background(MaterialTheme.colorScheme.primary)
                                                    .clickable(enabled = !payload.isBusy) {
                                                        onEvent(HostEvent.ApproveApplication(payload.spaceId, app.did))
                                                    }
                                                    .padding(vertical = 9.dp),
                                                contentAlignment = Alignment.Center,
                                            ) {
                                                Text(
                                                    text = "Approve",
                                                    style = MaterialTheme.typography.labelLarge,
                                                    fontWeight = FontWeight.SemiBold,
                                                    color = MaterialTheme.colorScheme.onPrimary,
                                                )
                                            }
                                            Box(
                                                modifier = Modifier
                                                    .weight(1f)
                                                    .clip(CircleShape)
                                                    .background(MaterialTheme.colorScheme.onSurface.copy(alpha = 0.08f))
                                                    .clickable(enabled = !payload.isBusy) {
                                                        onEvent(HostEvent.DismissApplication(payload.spaceId, app.did))
                                                    }
                                                    .padding(vertical = 9.dp),
                                                contentAlignment = Alignment.Center,
                                            ) {
                                                Text(
                                                    text = "Dismiss",
                                                    style = MaterialTheme.typography.labelLarge,
                                                    fontWeight = FontWeight.SemiBold,
                                                    color = MaterialTheme.colorScheme.onSurface,
                                                )
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    AdminRoute.Bans -> {
                        if (payload.bans.isEmpty()) {
                            AdminEmptyHint("No banned members.")
                        } else {
                            SheetGroup {
                                payload.bans.forEachIndexed { idx, ban ->
                                    var banMenuOpen by remember(ban.did) { mutableStateOf(false) }
                                    val subtitle = ban.reason?.takeIf { it.isNotBlank() } ?: "@${ban.handle}"
                                    SheetItemRow(
                                        title = ban.displayName,
                                        subtitle = subtitle,
                                        trailing = {
                                            if (perms.canUnban) {
                                                Box {
                                                    SheetMoreButton(onClick = { banMenuOpen = true })
                                                    DropdownMenu(
                                                        expanded = banMenuOpen,
                                                        onDismissRequest = { banMenuOpen = false },
                                                    ) {
                                                        DropdownMenuItem(
                                                            text = { Text("Unban") },
                                                            onClick = {
                                                                banMenuOpen = false
                                                                pendingConfirm = AdminConfirm(
                                                                    title = "Unban ${ban.displayName}?",
                                                                    message = "They'll be able to rejoin with an invite.",
                                                                    confirmLabel = "Unban",
                                                                ) {
                                                                    onEvent(HostEvent.UnbanMember(payload.spaceId, ban.did, null))
                                                                }
                                                            },
                                                        )
                                                    }
                                                }
                                            }
                                        },
                                    )
                                    if (idx < payload.bans.lastIndex) SheetRowDivider()
                                }
                            }
                        }
                    }

                    AdminRoute.ModLog -> {
                        if (payload.modLog.isEmpty()) {
                            AdminEmptyHint("No moderation entries yet.")
                        } else {
                            SheetGroup {
                                payload.modLog.forEachIndexed { idx, entry ->
                                    val iconRes = when (entry.action.lowercase()) {
                                        "ban" -> R.drawable.ic_phosphor_prohibit
                                        "unban" -> R.drawable.ic_phosphor_check
                                        "kick" -> R.drawable.ic_phosphor_x
                                        else -> R.drawable.ic_phosphor_scroll
                                    }
                                    SheetItemRow(
                                        title = "${entry.action.replaceFirstChar { it.uppercase() }} · ${entry.subjectName}",
                                        subtitle = entry.reason?.takeIf { it.isNotBlank() },
                                        leading = {
                                            Box(
                                                modifier = Modifier.width(22.dp),
                                                contentAlignment = Alignment.Center,
                                            ) {
                                                Icon(
                                                    painter = painterResource(iconRes),
                                                    contentDescription = null,
                                                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                                    modifier = Modifier.size(17.dp),
                                                )
                                            }
                                        },
                                        trailing = {
                                            Text(
                                                text = entry.createdAt,
                                                style = MaterialTheme.typography.labelSmall,
                                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                            )
                                        },
                                    )
                                    if (idx < payload.modLog.lastIndex) SheetRowDivider()
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun AdminScrollPage(content: @Composable ColumnScope.() -> Unit) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp)
            .padding(top = 4.dp, bottom = 24.dp),
        content = content,
    )
}

@Composable
private fun AdminFieldLabel(title: String) {
    Text(
        text = title.uppercase(),
        style = MaterialTheme.typography.labelMedium,
        fontWeight = FontWeight.SemiBold,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(start = 4.dp, top = 14.dp, bottom = 6.dp),
    )
}

@Composable
private fun AdminEmptyHint(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(top = 12.dp),
    )
}

@Composable
private fun ChannelGroupCard(
    channels: List<ChannelSummaryModel>,
    canUpdate: Boolean,
    onEdit: (ChannelSummaryModel) -> Unit,
) {
    SheetGroup {
        channels.forEachIndexed { idx, ch ->
            SheetItemRow(
                title = ch.name,
                subtitle = ch.topic.trim().ifEmpty { null },
                onClick = if (canUpdate) ({ onEdit(ch) }) else null,
                leading = {
                    Box(
                        modifier = Modifier.width(22.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            painter = painterResource(
                                if (ch.kind == ChannelKindModel.VOICE) R.drawable.ic_phosphor_speaker_high
                                else R.drawable.ic_phosphor_hash,
                            ),
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.size(18.dp),
                        )
                    }
                },
                trailing = if (canUpdate) {
                    {
                        Icon(
                            painter = painterResource(R.drawable.ic_phosphor_caret_right),
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.size(13.dp),
                        )
                    }
                } else {
                    null
                },
            )
            if (idx < channels.lastIndex) SheetRowDivider()
        }
    }
}
