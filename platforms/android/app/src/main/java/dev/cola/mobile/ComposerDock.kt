package dev.cola.mobile

import android.graphics.BitmapFactory
import androidx.annotation.DrawableRes
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.io.File
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

private sealed class AutocompleteSuggestion {
    data class Mention(val member: MemberSummaryModel) : AutocompleteSuggestion()
    data class Channel(val channel: ChannelSummaryModel) : AutocompleteSuggestion()
    data class Emoji(val emoji: CustomEmojiModel) : AutocompleteSuggestion()
}

private data class ActiveAutocomplete(
    val tokenStart: Int,
    val cursorEnd: Int,
    val suggestions: List<AutocompleteSuggestion>,
)

private fun computeAutocomplete(
    tfv: TextFieldValue,
    members: List<MemberSummaryModel>,
    channels: List<ChannelSummaryModel>,
    customEmojis: List<CustomEmojiModel>,
): ActiveAutocomplete? {
    val cursor = tfv.selection.end.coerceIn(0, tfv.text.length)
    val beforeCursor = tfv.text.substring(0, cursor)
    val tokenStart = beforeCursor.indexOfLast { it.isWhitespace() } + 1
    if (tokenStart >= cursor) return null
    val token = beforeCursor.substring(tokenStart)
    return when {
        token.startsWith("@") && token.length <= 48 -> {
            val q = token.drop(1).lowercase()
            val matches = members.filter { m ->
                q.isEmpty() ||
                    m.handle.lowercase().contains(q) ||
                    m.displayName.lowercase().contains(q)
            }.take(5).map { AutocompleteSuggestion.Mention(it) }
            if (matches.isEmpty()) null else ActiveAutocomplete(tokenStart, cursor, matches)
        }
        token.startsWith("#") && token.length <= 48 -> {
            val q = token.drop(1).lowercase()
            val matches = channels.filter { c ->
                c.kind == ChannelKindModel.TEXT &&
                    (q.isEmpty() || c.name.lowercase().contains(q))
            }.take(5).map { AutocompleteSuggestion.Channel(it) }
            if (matches.isEmpty()) null else ActiveAutocomplete(tokenStart, cursor, matches)
        }
        token.startsWith(":") && token.length in 2..33 && !token.drop(1).contains(':') -> {
            val q = token.drop(1).lowercase()
            val matches = customEmojis.filter { e ->
                e.name.lowercase().contains(q) ||
                    e.shortcode.lowercase().contains(q)
            }.take(6).map { AutocompleteSuggestion.Emoji(it) }
            if (matches.isEmpty()) null else ActiveAutocomplete(tokenStart, cursor, matches)
        }
        else -> null
    }
}

/**
 * Native Material 3 floating composer dock anchored above the keyboard/navigation bar.
 *
 * Keeps text input, formatting shortcuts, quick emoji insertion, attachment chips, and
 * `@mention`/`#channel`/`:bluemoji:` autocomplete native while keeping the GPUI feed as the single scroll owner.
 * Only the main dock Surface reports its height to Rust via [HostEvent.ComposerHeightChanged] so
 * transient autocomplete popups never cause the feed to jump while typing.
 */
@Composable
fun ComposerDock(
    composer: ComposerSnapshot,
    members: List<MemberSummaryModel> = emptyList(),
    channels: List<ChannelSummaryModel> = emptyList(),
    customEmojis: List<CustomEmojiModel> = emptyList(),
    emojiPacks: List<EmojiPackModel> = emptyList(),
    isDark: Boolean,
    onEvent: (HostEvent) -> Unit,
    onPickAttachment: () -> Unit = {},
    onPickFile: () -> Unit = {},
    onOpenEmojiPicker: () -> Unit = {},
    isEmojiPickerOpen: Boolean = false,
    pendingEmojiInsert: Pair<Long, String>? = null,
    onConsumeEmojiInsert: () -> Unit = {},
    initialToolbarExpanded: Boolean = false,
    initialDraft: String? = null,
    modifier: Modifier = Modifier,
) {
    val startText = initialDraft ?: composer.draftText
    var tfv by remember {
        mutableStateOf(TextFieldValue(text = startText, selection = TextRange(startText.length)))
    }
    var lastSyncedRevision by remember { mutableLongStateOf(composer.draftRevision) }
    var toolbarExpanded by remember { mutableStateOf(initialToolbarExpanded) }
    var lastReportedHeight by remember { mutableFloatStateOf(-1f) }
    var editingAttachmentIndex by remember { mutableStateOf<Int?>(null) }
    var editAltDraft by remember { mutableStateOf("") }
    var editSpoilerDraft by remember { mutableStateOf(false) }
    var showAttachMenu by remember { mutableStateOf(false) }
    val density = LocalDensity.current

    val editingIdx = editingAttachmentIndex
    if (editingIdx != null && editingIdx in composer.pendingAttachments.indices) {
        AlertDialog(
            onDismissRequest = { editingAttachmentIndex = null },
            title = { Text("Attachment options") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    OutlinedTextField(
                        value = editAltDraft,
                        onValueChange = { editAltDraft = it.take(1000) },
                        label = { Text("Alt text") },
                        placeholder = { Text("Describe this image or video") },
                        maxLines = 4,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(
                            text = "Mark as spoiler",
                            style = MaterialTheme.typography.bodyMedium,
                        )
                        Switch(
                            checked = editSpoilerDraft,
                            onCheckedChange = { editSpoilerDraft = it },
                        )
                    }
                }
            },
            confirmButton = {
                Button(
                    onClick = {
                        onEvent(
                            HostEvent.AttachmentUpdated(
                                index = editingIdx,
                                alt = editAltDraft.trim(),
                                spoiler = editSpoilerDraft,
                            ),
                        )
                        editingAttachmentIndex = null
                    },
                ) {
                    Text("Save")
                }
            },
            dismissButton = {
                TextButton(onClick = { editingAttachmentIndex = null }) {
                    Text("Cancel")
                }
            },
        )
    }

    LaunchedEffect(composer.draftRevision) {
        if (composer.draftRevision != lastSyncedRevision) {
            lastSyncedRevision = composer.draftRevision
            tfv = TextFieldValue(
                text = composer.draftText,
                selection = TextRange(composer.draftText.length),
            )
        }
    }

    val isExpanded = toolbarExpanded ||
        composer.replyTo != null ||
        composer.editing != null ||
        composer.pendingAttachments.isNotEmpty()
    val containerColor = if (isExpanded) {
        MaterialTheme.colorScheme.surfaceContainerHigh
    } else {
        MaterialTheme.colorScheme.surfaceContainerHigh.copy(
            alpha = if (isDark) 0.96f else 0.98f,
        )
    }
    val borderColor = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.65f)
    val autocomplete = remember(tfv, members, channels, customEmojis) {
        if (composer.enabled) computeAutocomplete(tfv, members, channels, customEmojis) else null
    }

    fun updateDraft(next: TextFieldValue) {
        val changed = next.text != tfv.text
        tfv = next
        if (changed) {
            onEvent(HostEvent.ComposerDraftChanged(text = next.text))
        }
    }

    fun wrapSelection(prefix: String, suffix: String) {
        val len = tfv.text.length
        val start = min(tfv.selection.start, tfv.selection.end).coerceIn(0, len)
        val end = max(tfv.selection.start, tfv.selection.end).coerceIn(0, len)
        val selected = tfv.text.substring(start, end)
        val replaced = "$prefix$selected$suffix"
        val newText = tfv.text.substring(0, start) + replaced + tfv.text.substring(end)
        val newCursor = if (selected.isEmpty()) start + prefix.length else start + replaced.length
        updateDraft(TextFieldValue(text = newText, selection = TextRange(newCursor)))
    }

    fun insertSnippet(snippet: String) {
        val len = tfv.text.length
        val start = min(tfv.selection.start, tfv.selection.end).coerceIn(0, len)
        val end = max(tfv.selection.start, tfv.selection.end).coerceIn(0, len)
        val newText = tfv.text.substring(0, start) + snippet + tfv.text.substring(end)
        val newCursor = start + snippet.length
        updateDraft(TextFieldValue(text = newText, selection = TextRange(newCursor)))
    }

    LaunchedEffect(pendingEmojiInsert?.first) {
        pendingEmojiInsert?.let { (_, snippet) ->
            insertSnippet(snippet)
            onConsumeEmojiInsert()
        }
    }

    fun applyAutocomplete(match: ActiveAutocomplete, suggestion: AutocompleteSuggestion) {
        val replacement = when (suggestion) {
            is AutocompleteSuggestion.Mention -> "@${suggestion.member.handle} "
            is AutocompleteSuggestion.Channel -> "#${suggestion.channel.name} "
            is AutocompleteSuggestion.Emoji -> "${suggestion.emoji.shortcode} "
        }
        val newText = tfv.text.substring(0, match.tokenStart) +
            replacement +
            tfv.text.substring(match.cursorEnd)
        val cursor = match.tokenStart + replacement.length
        updateDraft(TextFieldValue(text = newText, selection = TextRange(cursor)))
    }

    val isEditing = composer.editing != null
    val overLimit = tfv.text.length > composer.maxChars
    val canSend = composer.enabled &&
        !overLimit &&
        (tfv.text.isNotBlank() || composer.pendingAttachments.isNotEmpty())

    fun submitDraft() {
        val trimmed = tfv.text.trim()
        if (composer.enabled && !overLimit && (trimmed.isNotEmpty() || composer.pendingAttachments.isNotEmpty())) {
            onEvent(HostEvent.ComposerSubmitted(text = trimmed))
            tfv = TextFieldValue(text = "", selection = TextRange.Zero)
        }
    }

    Column(modifier = modifier.fillMaxWidth()) {
        // Floating @mention / #channel autocomplete card (excluded from ComposerHeightChanged).
        autocomplete?.let { match ->
            Surface(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp),
                shape = RoundedCornerShape(18.dp),
                color = MaterialTheme.colorScheme.surfaceContainerHighest,
                contentColor = MaterialTheme.colorScheme.onSurface,
                border = BorderStroke(1.dp, borderColor),
                tonalElevation = 8.dp,
                shadowElevation = 10.dp,
            ) {
                Column(modifier = Modifier.fillMaxWidth()) {
                    match.suggestions.forEachIndexed { index, suggestion ->
                        if (index > 0) {
                            HorizontalDivider(
                                color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f),
                            )
                        }
                        when (suggestion) {
                            is AutocompleteSuggestion.Mention -> {
                                val m = suggestion.member
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clickable { applyAutocomplete(match, suggestion) }
                                        .padding(horizontal = 12.dp, vertical = 9.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                                ) {
                                    Box(modifier = Modifier.size(28.dp)) {
                                        ColaAvatar(
                                            displayName = m.displayName,
                                            initials = m.initials.ifEmpty { avatarInitialsFromName(m.displayName) },
                                            avatarUrl = m.avatarUrl,
                                            localPath = m.avatarLocalPath,
                                            shape = CircleShape,
                                            backgroundColor = Color(0xFF000000L or m.avatarColor),
                                            fontSize = 11.sp,
                                            modifier = Modifier.size(26.dp),
                                        )
                                        Box(
                                            modifier = Modifier
                                                .size(10.dp)
                                                .align(Alignment.BottomEnd)
                                                .clip(CircleShape)
                                                .background(MaterialTheme.colorScheme.surfaceContainerHighest)
                                                .padding(1.5.dp)
                                                .clip(CircleShape)
                                                .background(presenceColor(m.onlineState)),
                                        )
                                    }
                                    Column(modifier = Modifier.weight(1f)) {
                                        Text(
                                            text = m.displayName,
                                            style = MaterialTheme.typography.bodyMedium,
                                            fontWeight = FontWeight.SemiBold,
                                            color = MaterialTheme.colorScheme.onSurface,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                        Text(
                                            text = "@${m.handle}",
                                            style = MaterialTheme.typography.labelSmall,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                    }
                                }
                            }
                            is AutocompleteSuggestion.Channel -> {
                                val c = suggestion.channel
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clickable { applyAutocomplete(match, suggestion) }
                                        .padding(horizontal = 12.dp, vertical = 10.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                                ) {
                                    Icon(
                                        painter = painterResource(R.drawable.ic_phosphor_hash),
                                        contentDescription = null,
                                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                        modifier = Modifier.size(16.dp),
                                    )
                                    Column(modifier = Modifier.weight(1f)) {
                                        Text(
                                            text = "#${c.name}",
                                            style = MaterialTheme.typography.bodyMedium,
                                            fontWeight = FontWeight.SemiBold,
                                            color = MaterialTheme.colorScheme.onSurface,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                        if (c.topic.isNotBlank()) {
                                            Text(
                                                text = c.topic,
                                                style = MaterialTheme.typography.labelSmall,
                                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                                maxLines = 1,
                                                overflow = TextOverflow.Ellipsis,
                                            )
                                        }
                                    }
                                }
                            }
                            is AutocompleteSuggestion.Emoji -> {
                                val em = suggestion.emoji
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clickable { applyAutocomplete(match, suggestion) }
                                        .padding(horizontal = 12.dp, vertical = 8.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                                ) {
                                    ColaEmojiImage(
                                        shortcode = em.shortcode,
                                        imageUrl = em.imageUrl,
                                        localPath = em.imageLocalPath,
                                        size = 24.dp,
                                    )
                                    Column(modifier = Modifier.weight(1f)) {
                                        Text(
                                            text = em.shortcode,
                                            style = MaterialTheme.typography.bodyMedium,
                                            fontWeight = FontWeight.SemiBold,
                                            color = MaterialTheme.colorScheme.onSurface,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                        em.packName?.takeIf { it.isNotBlank() }?.let { pack ->
                                            Text(
                                                text = pack,
                                                style = MaterialTheme.typography.labelSmall,
                                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                                maxLines = 1,
                                                overflow = TextOverflow.Ellipsis,
                                            )
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Main dock Surface whose measured height syncs GPUI's bottom scroll spacer.
        Surface(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 12.dp, vertical = 8.dp)
                .onGloballyPositioned { coords ->
                    val heightDp = with(density) { coords.size.height.toDp().value } + 16f
                    if (abs(heightDp - lastReportedHeight) > 0.5f) {
                        lastReportedHeight = heightDp
                        onEvent(HostEvent.ComposerHeightChanged(height = heightDp))
                    }
                },
            shape = RoundedCornerShape(24.dp),
            color = containerColor,
            contentColor = MaterialTheme.colorScheme.onSurface,
            border = BorderStroke(1.dp, borderColor),
            tonalElevation = 6.dp,
            shadowElevation = 8.dp,
        ) {
            Column(modifier = Modifier.fillMaxWidth()) {
                // Edit-message banner
                AnimatedVisibility(visible = composer.editing != null) {
                    composer.editing?.let { editing ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .background(MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.45f))
                                .padding(start = 14.dp, end = 6.dp, top = 7.dp, bottom = 7.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Icon(
                                painter = painterResource(R.drawable.ic_phosphor_pencil_simple),
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.primary,
                                modifier = Modifier.size(15.dp),
                            )
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = "Editing message",
                                    style = MaterialTheme.typography.labelSmall,
                                    color = MaterialTheme.colorScheme.primary,
                                    fontWeight = FontWeight.SemiBold,
                                )
                                Text(
                                    text = editing.originalText,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            Surface(
                                shape = CircleShape,
                                color = Color.Transparent,
                                modifier = Modifier
                                    .size(28.dp)
                                    .clip(CircleShape)
                                    .clickable { onEvent(HostEvent.EditCleared) },
                            ) {
                                Box(contentAlignment = Alignment.Center) {
                                    Icon(
                                        painter = painterResource(R.drawable.ic_phosphor_x),
                                        contentDescription = "Cancel edit",
                                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                        modifier = Modifier.size(15.dp),
                                    )
                                }
                            }
                        }
                    }
                }

                // Reply banner
                AnimatedVisibility(visible = composer.replyTo != null && composer.editing == null) {
                    composer.replyTo?.let { reply ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(start = 14.dp, end = 6.dp, top = 8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = "Replying to ${reply.authorName}",
                                    style = MaterialTheme.typography.labelSmall,
                                    color = MaterialTheme.colorScheme.primary,
                                    fontWeight = FontWeight.SemiBold,
                                )
                                Text(
                                    text = reply.preview,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            Surface(
                                shape = CircleShape,
                                color = Color.Transparent,
                                modifier = Modifier
                                    .size(28.dp)
                                    .clip(CircleShape)
                                    .clickable { onEvent(HostEvent.ReplyCleared) },
                            ) {
                                Box(contentAlignment = Alignment.Center) {
                                    Icon(
                                        painter = painterResource(R.drawable.ic_phosphor_x),
                                        contentDescription = "Clear reply",
                                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                        modifier = Modifier.size(15.dp),
                                    )
                                }
                            }
                        }
                    }
                }

                // Pending attachment thumbnail / file chip strip
                AnimatedVisibility(visible = composer.pendingAttachments.isNotEmpty()) {
                    LazyRow(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(top = 8.dp),
                        contentPadding = PaddingValues(horizontal = 12.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        itemsIndexed(composer.pendingAttachments) { index, att ->
                            PendingAttachmentChip(
                                attachment = att,
                                onEdit = {
                                    editAltDraft = att.alt
                                    editSpoilerDraft = att.spoiler
                                    editingAttachmentIndex = index
                                },
                                onRemove = { onEvent(HostEvent.AttachmentRemoved(index = index)) },
                            )
                        }
                    }
                }

                // Expandable formatting + quick-emoji toolbar
                AnimatedVisibility(visible = toolbarExpanded) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(start = 10.dp, end = 10.dp, top = 8.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            ToolbarIconButton(R.drawable.ic_phosphor_text_b, "Bold") {
                                wrapSelection("**", "**")
                            }
                            ToolbarIconButton(R.drawable.ic_phosphor_text_italic, "Italic") {
                                wrapSelection("*", "*")
                            }
                            ToolbarIconButton(R.drawable.ic_phosphor_text_strikethrough, "Strikethrough") {
                                wrapSelection("~~", "~~")
                            }
                            ToolbarIconButton(R.drawable.ic_phosphor_code, "Inline code") {
                                wrapSelection("`", "`")
                            }
                            ToolbarIconButton(R.drawable.ic_phosphor_at, "Mention") {
                                insertSnippet("@")
                            }
                            ToolbarIconButton(R.drawable.ic_phosphor_hash, "Channel") {
                                insertSnippet("#")
                            }
                            Spacer(modifier = Modifier.weight(1f))
                            Surface(
                                shape = RoundedCornerShape(10.dp),
                                color = MaterialTheme.colorScheme.primary.copy(alpha = 0.14f),
                                border = BorderStroke(1.dp, MaterialTheme.colorScheme.primary.copy(alpha = 0.35f)),
                                modifier = Modifier
                                    .heightIn(min = 30.dp)
                                    .clip(RoundedCornerShape(10.dp))
                                    .clickable(enabled = composer.enabled, onClick = onOpenEmojiPicker),
                            ) {
                                Row(
                                    modifier = Modifier.padding(horizontal = 8.dp, vertical = 5.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                                ) {
                                    Icon(
                                        painter = painterResource(R.drawable.ic_phosphor_sparkle),
                                        contentDescription = null,
                                        tint = MaterialTheme.colorScheme.primary,
                                        modifier = Modifier.size(13.dp),
                                    )
                                    val packCount = emojiPacks.size
                                    Text(
                                        text = if (packCount > 0) "Packs ($packCount)" else "Emoji Packs",
                                        style = MaterialTheme.typography.labelSmall,
                                        fontWeight = FontWeight.SemiBold,
                                        color = MaterialTheme.colorScheme.primary,
                                    )
                                }
                            }
                        }
                        if (tfv.text.length > 1500) {
                            Text(
                                text = "${tfv.text.length}/${composer.maxChars}",
                                style = MaterialTheme.typography.labelSmall,
                                color = if (overLimit) {
                                    MaterialTheme.colorScheme.error
                                } else {
                                    MaterialTheme.colorScheme.onSurfaceVariant
                                },
                                modifier = Modifier.align(Alignment.End).padding(end = 4.dp),
                            )
                        }
                        HorizontalDivider(
                            color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.3f),
                        )
                    }
                }

                // Main input row
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(start = 8.dp, end = 8.dp, top = 7.dp, bottom = 7.dp),
                    verticalAlignment = Alignment.Bottom,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Box {
                        Surface(
                            shape = CircleShape,
                            color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.7f),
                            modifier = Modifier
                                .size(36.dp)
                                .clip(CircleShape)
                                .clickable(enabled = composer.enabled && !isEditing) {
                                    showAttachMenu = true
                                },
                        ) {
                            Box(contentAlignment = Alignment.Center) {
                                Icon(
                                    painter = painterResource(R.drawable.ic_phosphor_plus),
                                    contentDescription = "Add attachment",
                                    tint = if (composer.enabled && !isEditing) {
                                        MaterialTheme.colorScheme.onSurface
                                    } else {
                                        MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.45f)
                                    },
                                    modifier = Modifier.size(18.dp),
                                )
                            }
                        }
                        DropdownMenu(
                            expanded = showAttachMenu,
                            onDismissRequest = { showAttachMenu = false },
                        ) {
                            DropdownMenuItem(
                                text = { Text("Photos & Videos") },
                                onClick = {
                                    showAttachMenu = false
                                    onPickAttachment()
                                },
                            )
                            DropdownMenuItem(
                                text = { Text("Files & Audio") },
                                onClick = {
                                    showAttachMenu = false
                                    onPickFile()
                                },
                            )
                        }
                    }

                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .heightIn(min = 36.dp, max = 108.dp)
                            .padding(horizontal = 4.dp, vertical = 7.dp),
                        contentAlignment = Alignment.CenterStart,
                    ) {
                        if (tfv.text.isEmpty()) {
                            Text(
                                text = if (isEditing) "Edit message…" else composer.placeholder,
                                color = MaterialTheme.colorScheme.onSurface.copy(
                                    alpha = if (isDark) 0.62f else 0.58f,
                                ),
                                fontSize = 15.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        BasicTextField(
                            value = tfv,
                            onValueChange = ::updateDraft,
                            enabled = composer.enabled,
                            maxLines = 4,
                            textStyle = TextStyle(
                                color = MaterialTheme.colorScheme.onSurface,
                                fontFamily = LineSeedSansFamily,
                                fontSize = 15.sp,
                                lineHeight = 20.sp,
                            ),
                            cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                            keyboardOptions = KeyboardOptions(
                                capitalization = KeyboardCapitalization.Sentences,
                                imeAction = ImeAction.Send,
                            ),
                            keyboardActions = KeyboardActions(onSend = { submitDraft() }),
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }

                    if (!toolbarExpanded && tfv.text.length > 1500) {
                        Text(
                            text = "${tfv.text.length}/${composer.maxChars}",
                            style = MaterialTheme.typography.labelSmall,
                            color = if (overLimit) {
                                MaterialTheme.colorScheme.error
                            } else {
                                MaterialTheme.colorScheme.onSurfaceVariant
                            },
                            modifier = Modifier.padding(bottom = 10.dp),
                        )
                    }

                    Surface(
                        shape = CircleShape,
                        color = if (toolbarExpanded) {
                            MaterialTheme.colorScheme.primaryContainer
                        } else {
                            Color.Transparent
                        },
                        modifier = Modifier
                            .size(32.dp)
                            .clip(CircleShape)
                            .clickable(enabled = composer.enabled) { toolbarExpanded = !toolbarExpanded },
                    ) {
                        Box(contentAlignment = Alignment.Center) {
                            Text(
                                text = "Aa",
                                style = MaterialTheme.typography.labelLarge,
                                fontWeight = FontWeight.SemiBold,
                                color = if (toolbarExpanded) {
                                    MaterialTheme.colorScheme.primary
                                } else {
                                    MaterialTheme.colorScheme.onSurface.copy(
                                        alpha = if (isDark) 0.76f else 0.68f,
                                    )
                                },
                            )
                        }
                    }

                    Surface(
                        shape = CircleShape,
                        color = if (isEmojiPickerOpen) {
                            MaterialTheme.colorScheme.primaryContainer
                        } else {
                            Color.Transparent
                        },
                        modifier = Modifier
                            .size(34.dp)
                            .clip(CircleShape)
                            .clickable(enabled = composer.enabled, onClick = onOpenEmojiPicker),
                    ) {
                        Box(contentAlignment = Alignment.Center) {
                            Icon(
                                painter = painterResource(R.drawable.ic_phosphor_smiley),
                                contentDescription = if (isEmojiPickerOpen) "Close emoji picker" else "Open emoji picker",
                                tint = if (isEmojiPickerOpen) {
                                    MaterialTheme.colorScheme.primary
                                } else {
                                    MaterialTheme.colorScheme.onSurfaceVariant
                                },
                                modifier = Modifier.size(19.dp),
                            )
                        }
                    }

                    Button(
                        onClick = { submitDraft() },
                        enabled = canSend,
                        shape = CircleShape,
                        contentPadding = PaddingValues(0.dp),
                        colors = ButtonDefaults.buttonColors(
                            containerColor = MaterialTheme.colorScheme.primary,
                            contentColor = MaterialTheme.colorScheme.onPrimary,
                            disabledContainerColor = MaterialTheme.colorScheme.surfaceVariant,
                            disabledContentColor = MaterialTheme.colorScheme.onSurfaceVariant,
                        ),
                        modifier = Modifier.size(36.dp),
                    ) {
                        Icon(
                            painter = painterResource(
                                if (isEditing) R.drawable.ic_phosphor_check else R.drawable.ic_phosphor_arrow_up,
                            ),
                            contentDescription = if (isEditing) "Save edit" else "Send",
                            modifier = Modifier.size(18.dp),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun ToolbarIconButton(
    @DrawableRes iconRes: Int,
    contentDescription: String,
    onClick: () -> Unit,
) {
    Surface(
        shape = RoundedCornerShape(10.dp),
        color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.6f),
        modifier = Modifier
            .size(32.dp)
            .clip(RoundedCornerShape(10.dp))
            .clickable(onClick = onClick),
    ) {
        Box(contentAlignment = Alignment.Center) {
            Icon(
                painter = painterResource(iconRes),
                contentDescription = contentDescription,
                tint = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.size(16.dp),
            )
        }
    }
}

@Composable
private fun PendingAttachmentChip(
    attachment: ComposerAttachmentModel,
    onEdit: () -> Unit,
    onRemove: () -> Unit,
) {
    val isVideo = !attachment.isImage && attachment.mimeType.startsWith("video/")
    val thumb = remember(attachment.localPath, attachment.isImage) {
        if (attachment.isImage) {
            val file = File(attachment.localPath)
            if (file.isFile) {
                BitmapFactory.decodeFile(attachment.localPath)?.asImageBitmap()
            } else {
                null
            }
        } else {
            null
        }
    }

    Box(modifier = Modifier.padding(top = 2.dp, end = 2.dp)) {
        Box(
            modifier = Modifier
                .clip(RoundedCornerShape(12.dp))
                .clickable(onClick = onEdit),
        ) {
            if (thumb != null) {
                Image(
                    bitmap = thumb,
                    contentDescription = attachment.fileName,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier
                        .size(64.dp)
                        .clip(RoundedCornerShape(12.dp)),
                )
            } else if (isVideo) {
                Box(
                    modifier = Modifier
                        .size(64.dp)
                        .clip(RoundedCornerShape(12.dp))
                        .background(MaterialTheme.colorScheme.surfaceVariant),
                    contentAlignment = Alignment.Center,
                ) {
                    Box(
                        modifier = Modifier
                            .size(28.dp)
                            .clip(CircleShape)
                            .background(Color.Black.copy(alpha = 0.6f)),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            painter = painterResource(android.R.drawable.ic_media_play),
                            contentDescription = "Video attachment",
                            tint = Color.White,
                            modifier = Modifier.size(16.dp),
                        )
                    }
                }
            } else {
                Surface(
                    shape = RoundedCornerShape(12.dp),
                    color = MaterialTheme.colorScheme.surfaceVariant,
                    modifier = Modifier.heightIn(min = 44.dp),
                ) {
                    Row(
                        modifier = Modifier.padding(start = 10.dp, end = 24.dp, top = 10.dp, bottom = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Icon(
                            painter = painterResource(
                                when {
                                    attachment.isImage -> R.drawable.ic_phosphor_image
                                    attachment.mimeType.startsWith("audio/") -> R.drawable.ic_phosphor_speaker_high
                                    else -> R.drawable.ic_phosphor_paperclip
                                },
                            ),
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.size(16.dp),
                        )
                        Text(
                            text = attachment.fileName,
                            style = MaterialTheme.typography.labelSmall,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }

            if (attachment.alt.isNotBlank() || attachment.spoiler) {
                Row(
                    modifier = Modifier
                        .align(Alignment.BottomStart)
                        .padding(4.dp),
                    horizontalArrangement = Arrangement.spacedBy(3.dp),
                ) {
                    if (attachment.alt.isNotBlank()) {
                        Surface(
                            shape = CircleShape,
                            color = Color.Black.copy(alpha = 0.78f),
                        ) {
                            Text(
                                text = "ALT",
                                color = Color.White,
                                fontSize = 8.sp,
                                fontWeight = FontWeight.Bold,
                                modifier = Modifier.padding(horizontal = 4.dp, vertical = 1.dp),
                            )
                        }
                    }
                    if (attachment.spoiler) {
                        Surface(
                            shape = CircleShape,
                            color = MaterialTheme.colorScheme.error,
                        ) {
                            Text(
                                text = "SPOILER",
                                color = MaterialTheme.colorScheme.onError,
                                fontSize = 8.sp,
                                fontWeight = FontWeight.Bold,
                                modifier = Modifier.padding(horizontal = 4.dp, vertical = 1.dp),
                            )
                        }
                    }
                }
            }
        }

        Surface(
            shape = CircleShape,
            color = MaterialTheme.colorScheme.surfaceContainerLowest.copy(alpha = 0.88f),
            modifier = Modifier
                .size(20.dp)
                .align(Alignment.TopEnd)
                .clip(CircleShape)
                .clickable(onClick = onRemove),
        ) {
            Box(contentAlignment = Alignment.Center) {
                Icon(
                    painter = painterResource(R.drawable.ic_phosphor_x),
                    contentDescription = "Remove attachment",
                    tint = Color.White,
                    modifier = Modifier.size(12.dp),
                )
            }
        }
    }
}
