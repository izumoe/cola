package dev.cola.mobile

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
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
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.ScrollableTabRow
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Tab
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp

private val ADMIN_PERMISSIONS = listOf(
    "community.admin" to "Administrator",
    "community.manage" to "Manage space",
    "channel.create" to "Create channels",
    "channel.update" to "Edit channels",
    "channel.delete" to "Delete channels",
    "category.create" to "Create categories",
    "category.update" to "Edit categories",
    "category.delete" to "Delete categories",
    "invitation.create" to "Create invites",
    "invitation.delete" to "Revoke invites",
    "member.kick" to "Kick members",
    "member.ban" to "Ban members",
    "member.unban" to "Unban members",
    "moderation.viewLog" to "View mod log",
    "role.manage" to "Manage roles",
    "approval.manage" to "Manage join requests",
)

private val ROLE_COLOR_SWATCHES = listOf(
    "#5865F2", "#23A55A", "#F59E0B", "#E91E63", "#00A8FC", "#9B59B6", "#ED4245",
)

private enum class SpaceAdminTab(val title: String) {
    Settings("Settings"),
    Channels("Channels"),
    Roles("Roles"),
    Moderation("Moderation"),
}

@Composable
fun SpaceAdminSheetContent(
    payload: SheetPayload.SpaceAdmin,
    onAction: (SheetAction) -> Unit,
    onEvent: (HostEvent) -> Unit,
    modifier: Modifier = Modifier,
) {
    val perms = payload.permissions
    val availableTabs = remember(perms) {
        buildList {
            if (perms.canManageSpace || perms.canManageInvites) add(SpaceAdminTab.Settings)
            if (perms.canCreateChannel || perms.canUpdateChannel || perms.canDeleteChannel || perms.canManageCategories) {
                add(SpaceAdminTab.Channels)
            }
            if (perms.canManageRoles) add(SpaceAdminTab.Roles)
            if (perms.canManageApplications || perms.canBan || perms.canUnban || perms.canViewModLog) {
                add(SpaceAdminTab.Moderation)
            }
            if (isEmpty()) add(SpaceAdminTab.Settings)
        }
    }
    var selectedTab by remember(payload.spaceId) { mutableStateOf(availableTabs.first()) }
    LaunchedEffect(availableTabs) {
        if (selectedTab !in availableTabs) selectedTab = availableTabs.first()
    }

    var draftName by remember(payload.spaceId, payload.name) { mutableStateOf(payload.name) }
    var draftDesc by remember(payload.spaceId, payload.description) { mutableStateOf(payload.description) }
    var draftApproval by remember(payload.spaceId, payload.requiresApprovalToJoin) {
        mutableStateOf(payload.requiresApprovalToJoin)
    }
    var draftEmbeds by remember(payload.spaceId, payload.linkEmbeds) { mutableStateOf(payload.linkEmbeds) }

    var newCategoryName by remember { mutableStateOf("") }
    var renamingCategory by remember { mutableStateOf<SpaceCategoryModel?>(null) }
    var renamingCategoryName by remember { mutableStateOf("") }

    var showChannelDialog by remember { mutableStateOf(false) }
    var editingChannel by remember { mutableStateOf<ChannelSummaryModel?>(null) }
    var chName by remember { mutableStateOf("") }
    var chTopic by remember { mutableStateOf("") }
    var chKind by remember { mutableStateOf("text") }
    var chCategory by remember { mutableStateOf("") }

    var showRoleDialog by remember { mutableStateOf(false) }
    var editingRole by remember { mutableStateOf<SpaceRoleModel?>(null) }
    var roleName by remember { mutableStateOf("") }
    var roleColor by remember { mutableStateOf("#5865F2") }
    var roleHoisted by remember { mutableStateOf(false) }
    var roleMentionable by remember { mutableStateOf(false) }
    var rolePerms by remember { mutableStateOf(setOf<String>()) }

    renamingCategory?.let { cat ->
        AlertDialog(
            onDismissRequest = { renamingCategory = null },
            title = { Text("Rename category") },
            text = {
                OutlinedTextField(
                    value = renamingCategoryName,
                    onValueChange = { renamingCategoryName = it },
                    label = { Text("Name") },
                    singleLine = true,
                )
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        val trimmed = renamingCategoryName.trim()
                        if (trimmed.isNotEmpty()) {
                            onEvent(HostEvent.UpdateCategory(payload.spaceId, cat.rkey, trimmed))
                        }
                        renamingCategory = null
                    },
                ) { Text("Save") }
            },
            dismissButton = {
                TextButton(onClick = { renamingCategory = null }) { Text("Cancel") }
            },
        )
    }

    if (showChannelDialog) {
        AlertDialog(
            onDismissRequest = { showChannelDialog = false },
            title = { Text(if (editingChannel == null) "New channel" else "Edit channel") },
            text = {
                Column(
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier.verticalScroll(rememberScrollState()),
                ) {
                    OutlinedTextField(
                        value = chName,
                        onValueChange = { chName = it },
                        label = { Text("Name") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    OutlinedTextField(
                        value = chTopic,
                        onValueChange = { chTopic = it },
                        label = { Text("Topic (optional)") },
                        modifier = Modifier.fillMaxWidth(),
                    )
                    if (editingChannel == null) {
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
                    Text("Category", style = MaterialTheme.typography.labelMedium)
                    Row(
                        modifier = Modifier.horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        FilterChip(
                            selected = chCategory.isEmpty(),
                            onClick = { chCategory = "" },
                            label = { Text("None") },
                        )
                        payload.categories.forEach { cat ->
                            FilterChip(
                                selected = chCategory == cat.rkey,
                                onClick = { chCategory = cat.rkey },
                                label = { Text(cat.name) },
                            )
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(
                    enabled = chName.trim().isNotEmpty(),
                    onClick = {
                        val cleanName = chName.trim()
                        val cleanTopic = chTopic.trim()
                        val existing = editingChannel
                        if (existing != null) {
                            onEvent(
                                HostEvent.UpdateChannel(
                                    spaceId = payload.spaceId,
                                    channelId = existing.id,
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
                        showChannelDialog = false
                    },
                ) { Text("Save") }
            },
            dismissButton = {
                TextButton(onClick = { showChannelDialog = false }) { Text("Cancel") }
            },
        )
    }

    if (showRoleDialog) {
        AlertDialog(
            onDismissRequest = { showRoleDialog = false },
            title = { Text(if (editingRole == null) "New role" else "Edit role") },
            text = {
                Column(
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier.verticalScroll(rememberScrollState()),
                ) {
                    OutlinedTextField(
                        value = roleName,
                        onValueChange = { roleName = it },
                        label = { Text("Role name") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        ROLE_COLOR_SWATCHES.forEach { hex ->
                            val swatchColor = parseHexColorOrNull(hex) ?: MaterialTheme.colorScheme.primary
                            Box(
                                modifier = Modifier
                                    .size(28.dp)
                                    .clip(CircleShape)
                                    .background(swatchColor)
                                    .clickable { roleColor = hex }
                                    .padding(2.dp),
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
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text("Display separately")
                        Switch(checked = roleHoisted, onCheckedChange = { roleHoisted = it })
                    }
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text("Allow @mentions")
                        Switch(checked = roleMentionable, onCheckedChange = { roleMentionable = it })
                    }
                    Text("Permissions", style = MaterialTheme.typography.titleSmall)
                    ADMIN_PERMISSIONS.forEach { (key, label) ->
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text(label, style = MaterialTheme.typography.bodySmall)
                            Switch(
                                checked = key in rolePerms,
                                onCheckedChange = { on ->
                                    rolePerms = if (on) rolePerms + key else rolePerms - key
                                },
                            )
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(
                    enabled = roleName.trim().isNotEmpty(),
                    onClick = {
                        val existing = editingRole
                        if (existing != null) {
                            onEvent(
                                HostEvent.UpdateRole(
                                    spaceId = payload.spaceId,
                                    roleRkey = existing.rkey,
                                    name = roleName.trim(),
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
                                    name = roleName.trim(),
                                    color = roleColor,
                                    permissions = rolePerms.toList(),
                                    hoisted = roleHoisted,
                                    mentionable = roleMentionable,
                                ),
                            )
                        }
                        showRoleDialog = false
                    },
                ) { Text("Save") }
            },
            dismissButton = {
                TextButton(onClick = { showRoleDialog = false }) { Text("Cancel") }
            },
        )
    }

    Column(modifier = modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text(
                text = "Manage Space",
                style = MaterialTheme.typography.titleLarge,
                fontWeight = FontWeight.Bold,
                modifier = Modifier.weight(1f),
            )
            if (payload.isLoading || payload.isBusy) {
                CircularProgressIndicator(modifier = Modifier.size(18.dp), strokeWidth = 2.dp)
            }
        }

        if (availableTabs.size > 1) {
            ScrollableTabRow(
                selectedTabIndex = availableTabs.indexOf(selectedTab).coerceAtLeast(0),
                edgePadding = 0.dp,
            ) {
                availableTabs.forEach { tab ->
                    Tab(
                        selected = selectedTab == tab,
                        onClick = { selectedTab = tab },
                        text = { Text(tab.title) },
                    )
                }
            }
        }

        if (!payload.error.isNullOrBlank()) {
            Surface(
                color = MaterialTheme.colorScheme.errorContainer,
                shape = RoundedCornerShape(10.dp),
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(
                    text = payload.error,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onErrorContainer,
                    modifier = Modifier.padding(10.dp),
                )
            }
        }

        Column(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f, fill = false)
                .verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            when (selectedTab) {
                SpaceAdminTab.Settings -> {
                    if (perms.canManageSpace) {
                        Text("Space settings", style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold)
                        OutlinedTextField(
                            value = draftName,
                            onValueChange = { draftName = it },
                            label = { Text("Name") },
                            singleLine = true,
                            modifier = Modifier.fillMaxWidth(),
                        )
                        OutlinedTextField(
                            value = draftDesc,
                            onValueChange = { draftDesc = it },
                            label = { Text("Description") },
                            modifier = Modifier.fillMaxWidth(),
                        )
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text("Require approval to join")
                            Switch(checked = draftApproval, onCheckedChange = { draftApproval = it })
                        }
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text("Link embeds")
                            Switch(checked = draftEmbeds, onCheckedChange = { draftEmbeds = it })
                        }
                        Button(
                            onClick = {
                                onEvent(
                                    HostEvent.UpdateSpaceSettings(
                                        spaceId = payload.spaceId,
                                        name = draftName,
                                        description = draftDesc,
                                        requiresApprovalToJoin = draftApproval,
                                        linkEmbeds = draftEmbeds,
                                    ),
                                )
                            },
                            enabled = !payload.isBusy,
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text("Save settings")
                        }
                    }

                    if (perms.canManageInvites) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text(
                                "Invitations",
                                style = MaterialTheme.typography.titleSmall,
                                fontWeight = FontWeight.SemiBold,
                                modifier = Modifier.weight(1f),
                            )
                            TextButton(onClick = { onAction(SheetAction.CreateSpaceInvite(payload.spaceId)) }) {
                                Text("Create invite")
                            }
                        }
                        if (payload.invitations.isEmpty()) {
                            Text("No active invitations.", style = MaterialTheme.typography.bodySmall)
                        } else {
                            payload.invitations.forEach { inv ->
                                AdminCardRow {
                                    Column(modifier = Modifier.weight(1f)) {
                                        Text(inv.code, fontWeight = FontWeight.Medium)
                                        val usage = inv.maxUses?.let { "${inv.uses}/$it uses" } ?: "${inv.uses} uses"
                                        Text(usage, style = MaterialTheme.typography.labelSmall)
                                    }
                                    TextButton(onClick = { onAction(SheetAction.CopyText("https://colibri.social/invite/${inv.code}")) }) {
                                        Text("Copy")
                                    }
                                    TextButton(
                                        onClick = { onEvent(HostEvent.DeleteInvitation(payload.spaceId, inv.code)) },
                                        colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error),
                                    ) {
                                        Text("Revoke")
                                    }
                                }
                            }
                        }
                    }
                }

                SpaceAdminTab.Channels -> {
                    if (perms.canManageCategories) {
                        Text("Categories", style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold)
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                            OutlinedTextField(
                                value = newCategoryName,
                                onValueChange = { newCategoryName = it },
                                label = { Text("New category") },
                                singleLine = true,
                                modifier = Modifier.weight(1f),
                            )
                            OutlinedButton(
                                onClick = {
                                    val trimmed = newCategoryName.trim()
                                    if (trimmed.isNotEmpty()) {
                                        onEvent(HostEvent.CreateCategory(payload.spaceId, trimmed))
                                        newCategoryName = ""
                                    }
                                },
                            ) { Text("Add") }
                        }
                        payload.categories.forEach { cat ->
                            AdminCardRow {
                                Text(cat.name, modifier = Modifier.weight(1f))
                                TextButton(onClick = {
                                    renamingCategory = cat
                                    renamingCategoryName = cat.name
                                }) { Text("Rename") }
                                TextButton(
                                    onClick = { onEvent(HostEvent.DeleteCategory(payload.spaceId, cat.rkey)) },
                                    colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error),
                                ) { Text("Delete") }
                            }
                        }
                    }

                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(
                            "Channels",
                            style = MaterialTheme.typography.titleSmall,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier.weight(1f),
                        )
                        if (perms.canCreateChannel) {
                            TextButton(
                                onClick = {
                                    editingChannel = null
                                    chName = ""
                                    chTopic = ""
                                    chKind = "text"
                                    chCategory = ""
                                    showChannelDialog = true
                                },
                            ) { Text("New channel") }
                        }
                    }
                    payload.channels.forEach { ch ->
                        AdminCardRow {
                            Column(modifier = Modifier.weight(1f)) {
                                Text(if (ch.kind == ChannelKindModel.VOICE) ch.name else "#${ch.name}", fontWeight = FontWeight.Medium)
                                if (!ch.categoryName.isNullOrBlank()) {
                                    Text(ch.categoryName, style = MaterialTheme.typography.labelSmall)
                                }
                            }
                            if (perms.canUpdateChannel) {
                                TextButton(onClick = {
                                    editingChannel = ch
                                    chName = ch.name
                                    chTopic = ch.topic
                                    chKind = if (ch.kind == ChannelKindModel.VOICE) "voice" else "text"
                                    chCategory = ch.categoryId ?: ""
                                    showChannelDialog = true
                                }) { Text("Edit") }
                            }
                            if (perms.canDeleteChannel) {
                                TextButton(
                                    onClick = { onEvent(HostEvent.DeleteChannel(payload.spaceId, ch.id)) },
                                    colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error),
                                ) { Text("Delete") }
                            }
                        }
                    }
                }

                SpaceAdminTab.Roles -> {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(
                            "Roles",
                            style = MaterialTheme.typography.titleSmall,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier.weight(1f),
                        )
                        TextButton(
                            onClick = {
                                editingRole = null
                                roleName = ""
                                roleColor = "#5865F2"
                                roleHoisted = false
                                roleMentionable = false
                                rolePerms = emptySet()
                                showRoleDialog = true
                            },
                        ) { Text("New role") }
                    }
                    payload.roles.forEach { role ->
                        AdminCardRow {
                            Box(
                                modifier = Modifier
                                    .size(12.dp)
                                    .clip(CircleShape)
                                    .background(parseHexColorOrNull(role.color) ?: MaterialTheme.colorScheme.primary),
                            )
                            Spacer(modifier = Modifier.width(8.dp))
                            Column(modifier = Modifier.weight(1f)) {
                                val tag = when {
                                    role.protected -> " (Protected)"
                                    role.isDefault -> " (Default)"
                                    else -> ""
                                }
                                Text("${role.name}$tag", fontWeight = FontWeight.Medium)
                                Text(
                                    "${role.memberCount} members · ${role.permissions.size} permissions",
                                    style = MaterialTheme.typography.labelSmall,
                                )
                            }
                            if (!role.protected) {
                                TextButton(onClick = {
                                    editingRole = role
                                    roleName = role.name
                                    roleColor = role.color ?: "#5865F2"
                                    roleHoisted = role.hoisted
                                    roleMentionable = role.mentionable
                                    rolePerms = role.permissions.toSet()
                                    showRoleDialog = true
                                }) { Text("Edit") }
                                if (!role.isDefault) {
                                    TextButton(
                                        onClick = { onEvent(HostEvent.DeleteRole(payload.spaceId, role.rkey)) },
                                        colors = ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error),
                                    ) { Text("Delete") }
                                }
                            }
                        }
                    }
                }

                SpaceAdminTab.Moderation -> {
                    if (perms.canManageApplications) {
                        Text("Join applications", style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold)
                        if (payload.applications.isEmpty()) {
                            Text("No pending applications.", style = MaterialTheme.typography.bodySmall)
                        } else {
                            payload.applications.forEach { app ->
                                AdminCardRow {
                                    Column(modifier = Modifier.weight(1f)) {
                                        Text(app.displayName, fontWeight = FontWeight.Medium)
                                        Text("@${app.handle} · ${app.createdAt}", style = MaterialTheme.typography.labelSmall)
                                    }
                                    Button(onClick = { onEvent(HostEvent.ApproveApplication(payload.spaceId, app.did)) }) {
                                        Text("Approve")
                                    }
                                    TextButton(onClick = { onEvent(HostEvent.DismissApplication(payload.spaceId, app.did)) }) {
                                        Text("Dismiss")
                                    }
                                }
                            }
                        }
                    }
                    if (perms.canBan || perms.canUnban) {
                        Text("Bans", style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold)
                        if (payload.bans.isEmpty()) {
                            Text("No banned members.", style = MaterialTheme.typography.bodySmall)
                        } else {
                            payload.bans.forEach { ban ->
                                AdminCardRow {
                                    Column(modifier = Modifier.weight(1f)) {
                                        Text(ban.displayName, fontWeight = FontWeight.Medium)
                                        Text(ban.reason ?: "@${ban.handle}", style = MaterialTheme.typography.labelSmall)
                                    }
                                    if (perms.canUnban) {
                                        OutlinedButton(onClick = { onEvent(HostEvent.UnbanMember(payload.spaceId, ban.did, null)) }) {
                                            Text("Unban")
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if (perms.canViewModLog) {
                        Text("Moderation log", style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold)
                        if (payload.modLog.isEmpty()) {
                            Text("No moderation entries yet.", style = MaterialTheme.typography.bodySmall)
                        } else {
                            payload.modLog.forEach { entry ->
                                AdminCardRow {
                                    Column(modifier = Modifier.weight(1f)) {
                                        Text("${entry.action.replaceFirstChar { it.uppercase() }} · ${entry.subjectName}", fontWeight = FontWeight.Medium)
                                        if (!entry.reason.isNullOrBlank()) {
                                            Text(entry.reason, style = MaterialTheme.typography.bodySmall)
                                        }
                                        Text(entry.createdAt, style = MaterialTheme.typography.labelSmall)
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Spacer(modifier = Modifier.height(12.dp))
        }
    }
}

@Composable
private fun AdminCardRow(content: @Composable androidx.compose.foundation.layout.RowScope.() -> Unit) {
    Surface(
        shape = RoundedCornerShape(12.dp),
        color = MaterialTheme.colorScheme.surfaceContainerLow,
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f)),
        modifier = Modifier.fillMaxWidth(),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
            content = content,
        )
    }
}
