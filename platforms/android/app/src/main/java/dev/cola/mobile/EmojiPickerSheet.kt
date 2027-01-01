package dev.cola.mobile

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

private data class UnicodeEmojiEntry(val glyph: String, val keywords: String)

private data class UnicodeEmojiCategory(
    val id: String,
    val title: String,
    val iconGlyph: String,
    val emojis: List<UnicodeEmojiEntry>,
)

private val UNICODE_CATEGORIES: List<UnicodeEmojiCategory> = listOf(
    UnicodeEmojiCategory(
        id = "unicode:recent",
        title = "Frequently Used",
        iconGlyph = "🔥",
        emojis = listOf(
            UnicodeEmojiEntry("🔥", "fire flame hot lit"),
            UnicodeEmojiEntry("❤️", "heart love red"),
            UnicodeEmojiEntry("👍", "thumbs up yes ok like"),
            UnicodeEmojiEntry("😂", "laugh joy tears funny lol"),
            UnicodeEmojiEntry("🎉", "party tada celebrate confetti"),
            UnicodeEmojiEntry("👀", "eyes look watch"),
            UnicodeEmojiEntry("🚀", "rocket launch ship fast"),
            UnicodeEmojiEntry("⚡", "zap lightning bolt energy"),
            UnicodeEmojiEntry("✨", "sparkles magic shine stars"),
            UnicodeEmojiEntry("🙏", "pray thanks please"),
            UnicodeEmojiEntry("💯", "100 hundred perfect"),
            UnicodeEmojiEntry("🥹", "holding back tears cute"),
            UnicodeEmojiEntry("😭", "cry sob sad"),
            UnicodeEmojiEntry("🫡", "salute respect"),
        ),
    ),
    UnicodeEmojiCategory(
        id = "unicode:smileys",
        title = "Smileys & Emotion",
        iconGlyph = "😀",
        emojis = listOf(
            UnicodeEmojiEntry("😀", "grin smile happy"),
            UnicodeEmojiEntry("😃", "smile happy big"),
            UnicodeEmojiEntry("😄", "laugh smile joy"),
            UnicodeEmojiEntry("😁", "beam grin"),
            UnicodeEmojiEntry("😅", "sweat smile nervous"),
            UnicodeEmojiEntry("🤣", "rofl laugh floor"),
            UnicodeEmojiEntry("😊", "blush warm smile"),
            UnicodeEmojiEntry("😇", "halo angel innocent"),
            UnicodeEmojiEntry("🙂", "slightly smiling"),
            UnicodeEmojiEntry("😉", "wink"),
            UnicodeEmojiEntry("😍", "heart eyes love"),
            UnicodeEmojiEntry("🥰", "hearts smiling love"),
            UnicodeEmojiEntry("😘", "kiss love"),
            UnicodeEmojiEntry("😎", "cool sunglasses"),
            UnicodeEmojiEntry("🤩", "star struck amazed"),
            UnicodeEmojiEntry("🤔", "thinking hmm"),
            UnicodeEmojiEntry("🤨", "raised eyebrow skeptic"),
            UnicodeEmojiEntry("😐", "neutral meh"),
            UnicodeEmojiEntry("🙄", "eye roll"),
            UnicodeEmojiEntry("😬", "grimace awkward"),
            UnicodeEmojiEntry("😴", "sleep zzz"),
            UnicodeEmojiEntry("🤯", "mind blown explode"),
            UnicodeEmojiEntry("🥳", "party hat birthday"),
            UnicodeEmojiEntry("😤", "triumph huff steam"),
            UnicodeEmojiEntry("😱", "scream shock"),
            UnicodeEmojiEntry("💀", "skull dead"),
            UnicodeEmojiEntry("🤡", "clown"),
            UnicodeEmojiEntry("👻", "ghost spooky"),
        ),
    ),
    UnicodeEmojiCategory(
        id = "unicode:gestures",
        title = "Gestures & People",
        iconGlyph = "👋",
        emojis = listOf(
            UnicodeEmojiEntry("👋", "wave hello bye"),
            UnicodeEmojiEntry("🙌", "raised hands celebrate yay"),
            UnicodeEmojiEntry("👏", "clap applause"),
            UnicodeEmojiEntry("🤝", "handshake deal"),
            UnicodeEmojiEntry("👌", "ok perfect"),
            UnicodeEmojiEntry("🤌", "pinched fingers italian"),
            UnicodeEmojiEntry("✌️", "peace victory"),
            UnicodeEmojiEntry("🤞", "crossed fingers luck"),
            UnicodeEmojiEntry("🤟", "love you gesture"),
            UnicodeEmojiEntry("🤙", "call me shaka"),
            UnicodeEmojiEntry("👎", "thumbs down no dislike"),
            UnicodeEmojiEntry("👊", "fist bump"),
            UnicodeEmojiEntry("💪", "muscle strong flex"),
            UnicodeEmojiEntry("🫶", "heart hands"),
            UnicodeEmojiEntry("☝️", "point up"),
            UnicodeEmojiEntry("👉", "point right"),
            UnicodeEmojiEntry("👈", "point left"),
            UnicodeEmojiEntry("🤷", "shrug idk"),
            UnicodeEmojiEntry("🤦", "facepalm"),
            UnicodeEmojiEntry("🫂", "hug"),
            UnicodeEmojiEntry("🧠", "brain smart think"),
        ),
    ),
    UnicodeEmojiCategory(
        id = "unicode:objects",
        title = "Objects & Symbols",
        iconGlyph = "💻",
        emojis = listOf(
            UnicodeEmojiEntry("💻", "laptop computer code"),
            UnicodeEmojiEntry("📱", "phone mobile"),
            UnicodeEmojiEntry("🎧", "headphones music audio"),
            UnicodeEmojiEntry("🎮", "game controller gaming"),
            UnicodeEmojiEntry("💡", "lightbulb idea"),
            UnicodeEmojiEntry("📌", "pin pushpin"),
            UnicodeEmojiEntry("🔗", "link chain url"),
            UnicodeEmojiEntry("🛠️", "tools build fix"),
            UnicodeEmojiEntry("🧪", "test tube lab science"),
            UnicodeEmojiEntry("📦", "package box ship"),
            UnicodeEmojiEntry("🎨", "art palette design"),
            UnicodeEmojiEntry("🎵", "music note"),
            UnicodeEmojiEntry("🏆", "trophy win award"),
            UnicodeEmojiEntry("🎯", "target bullseye"),
            UnicodeEmojiEntry("✅", "check done yes"),
            UnicodeEmojiEntry("❌", "cross no error"),
            UnicodeEmojiEntry("⚠️", "warning alert"),
            UnicodeEmojiEntry("💙", "blue heart bluesky atproto"),
            UnicodeEmojiEntry("💜", "purple heart"),
            UnicodeEmojiEntry("💚", "green heart"),
            UnicodeEmojiEntry("🌟", "star glow"),
        ),
    ),
    UnicodeEmojiCategory(
        id = "unicode:nature",
        title = "Nature & Food",
        iconGlyph = "🌿",
        emojis = listOf(
            UnicodeEmojiEntry("🐱", "cat kitty meow"),
            UnicodeEmojiEntry("🐶", "dog puppy woof"),
            UnicodeEmojiEntry("🦊", "fox"),
            UnicodeEmojiEntry("🐦", "bird blue tweet colibri"),
            UnicodeEmojiEntry("🦋", "butterfly bluesky"),
            UnicodeEmojiEntry("🐸", "frog"),
            UnicodeEmojiEntry("🦈", "shark blahaj"),
            UnicodeEmojiEntry("🌿", "herb plant leaf"),
            UnicodeEmojiEntry("🌸", "cherry blossom flower"),
            UnicodeEmojiEntry("🌻", "sunflower"),
            UnicodeEmojiEntry("🌈", "rainbow pride"),
            UnicodeEmojiEntry("🌙", "moon night"),
            UnicodeEmojiEntry("☀️", "sun bright"),
            UnicodeEmojiEntry("☕", "coffee cafe drink"),
            UnicodeEmojiEntry("🍵", "tea matcha"),
            UnicodeEmojiEntry("🍜", "ramen noodles"),
            UnicodeEmojiEntry("🍕", "pizza food"),
            UnicodeEmojiEntry("🍰", "cake dessert"),
            UnicodeEmojiEntry("🍪", "cookie"),
            UnicodeEmojiEntry("🍓", "strawberry"),
            UnicodeEmojiEntry("🥑", "avocado"),
        ),
    ),
)

/**
 * Discord-style Emoji Picker hosting searchable Bluemoji pack accordions (clean 6-column dense
 * image tiles + pack rail + inspect pill) and standard Unicode emoji categories rendered with
 * Android's system Noto Color Emoji font.
 *
 * Uses a single `verticalScroll` Column with `chunked()` rows so it renders reliably inside
 * Material 3 `ModalBottomSheet` without nested infinite-height lazy grids.
 */
@Composable
fun EmojiPickerSheetContent(
    emojiPacks: List<EmojiPackModel>,
    customEmojis: List<CustomEmojiModel> = emptyList(),
    title: String = "Emoji",
    isDocked: Boolean = false,
    onPickUnicode: (String) -> Unit,
    onPickCustomEmoji: (CustomEmojiModel) -> Unit,
    onInspectPack: (EmojiPackModel) -> Unit,
    onDismiss: () -> Unit,
    onSearchFocusChanged: (Boolean) -> Unit = {},
    modifier: Modifier = Modifier,
) {
    var query by remember { mutableStateOf("") }
    var selectedSectionId by remember { mutableStateOf<String?>(null) }
    var collapsedIds by remember { mutableStateOf<Set<String>>(emptySet()) }

    val effectivePacks = remember(emojiPacks, customEmojis) {
        if (emojiPacks.isNotEmpty()) {
            emojiPacks
        } else if (customEmojis.isNotEmpty()) {
            val grouped = customEmojis.groupBy { it.packName?.takeIf { p -> p.isNotBlank() } ?: "Bluemoji" }
            grouped.entries.map { (packName, list) ->
                val first = list.firstOrNull()
                EmojiPackModel(
                    id = "fallback:$packName",
                    ownerDid = first?.uri?.removePrefix("at://")?.substringBefore("/") ?: "",
                    packRkey = null,
                    name = packName,
                    description = "",
                    kind = EmojiPackKindModel.DISCOVERED,
                    isFollowed = false,
                    iconUrl = first?.imageUrl,
                    iconLocalPath = first?.imageLocalPath,
                    emojis = list,
                )
            }
        } else {
            emptyList()
        }
    }

    val normalizedQuery = query.trim().lowercase()
    val filteredPacks = remember(effectivePacks, normalizedQuery, selectedSectionId) {
        effectivePacks.mapNotNull { pack ->
            if (selectedSectionId != null && selectedSectionId != pack.id && normalizedQuery.isEmpty()) {
                return@mapNotNull null
            }
            if (normalizedQuery.isEmpty()) {
                pack
            } else {
                val packMatches = pack.name.lowercase().contains(normalizedQuery)
                val matching = pack.emojis.filter { em ->
                    packMatches ||
                        em.name.lowercase().contains(normalizedQuery) ||
                        em.shortcode.lowercase().contains(normalizedQuery)
                }
                if (matching.isEmpty()) null else pack.copy(emojis = matching)
            }
        }
    }

    val filteredUnicode = remember(normalizedQuery, selectedSectionId) {
        UNICODE_CATEGORIES.mapNotNull { cat ->
            if (selectedSectionId != null && selectedSectionId != cat.id && normalizedQuery.isEmpty()) {
                return@mapNotNull null
            }
            if (normalizedQuery.isEmpty()) {
                cat
            } else {
                val catMatches = cat.title.lowercase().contains(normalizedQuery)
                val matching = cat.emojis.filter { e ->
                    catMatches || e.keywords.contains(normalizedQuery) || e.glyph.contains(normalizedQuery)
                }
                if (matching.isEmpty()) null else cat.copy(emojis = matching)
            }
        }
    }

    val searchBar: @Composable (Modifier) -> Unit = { barModifier ->
        Surface(
            shape = RoundedCornerShape(999.dp),
            color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.72f),
            border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.45f)),
            modifier = barModifier,
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp, vertical = 9.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Icon(
                    painter = painterResource(R.drawable.ic_phosphor_magnifying_glass),
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(16.dp),
                )
                Box(modifier = Modifier.weight(1f)) {
                    if (query.isEmpty()) {
                        Text(
                            text = "Search emojis & packs…",
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    BasicTextField(
                        value = query,
                        onValueChange = { query = it },
                        singleLine = true,
                        textStyle = TextStyle(
                            color = MaterialTheme.colorScheme.onSurface,
                            fontFamily = LineSeedSansFamily,
                            fontSize = 14.sp,
                        ),
                        cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                        modifier = Modifier
                            .fillMaxWidth()
                            .onFocusChanged { onSearchFocusChanged(it.isFocused) },
                    )
                }
                if (query.isNotEmpty()) {
                    Icon(
                        painter = painterResource(R.drawable.ic_phosphor_x),
                        contentDescription = "Clear search",
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier
                            .size(15.dp)
                            .clickable { query = "" },
                    )
                }
            }
        }
    }

    val closeButton: @Composable () -> Unit = {
        Surface(
            shape = CircleShape,
            color = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.65f),
            modifier = Modifier
                .size(30.dp)
                .clip(CircleShape)
                .clickable(onClick = onDismiss),
        ) {
            Box(contentAlignment = Alignment.Center) {
                Icon(
                    painter = painterResource(R.drawable.ic_phosphor_x),
                    contentDescription = "Close emoji picker",
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(15.dp),
                )
            }
        }
    }

    val packCategoryRail: @Composable () -> Unit = {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState()),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            val allActive = selectedSectionId == null
            Surface(
                shape = RoundedCornerShape(10.dp),
                color = if (allActive) {
                    MaterialTheme.colorScheme.primary.copy(alpha = 0.22f)
                } else {
                    MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.55f)
                },
                border = BorderStroke(
                    width = if (allActive) 1.5.dp else 1.dp,
                    color = if (allActive) {
                        MaterialTheme.colorScheme.primary
                    } else {
                        MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.3f)
                    },
                ),
                modifier = Modifier
                    .height(36.dp)
                    .clip(RoundedCornerShape(10.dp))
                    .clickable { selectedSectionId = null },
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Icon(
                        painter = painterResource(R.drawable.ic_phosphor_sparkle),
                        contentDescription = "All packs",
                        tint = if (allActive) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.size(15.dp),
                    )
                    Text(
                        text = "All",
                        style = MaterialTheme.typography.labelSmall,
                        fontWeight = FontWeight.SemiBold,
                        color = if (allActive) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface,
                    )
                }
            }

            effectivePacks.forEach { pack ->
                val isSelected = selectedSectionId == pack.id
                val cover = pack.emojis.firstOrNull()
                Box(
                    modifier = Modifier
                        .size(36.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .background(
                            if (isSelected) {
                                MaterialTheme.colorScheme.primary.copy(alpha = 0.24f)
                            } else {
                                MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.58f)
                            },
                        )
                        .border(
                            width = if (isSelected) 1.5.dp else 1.dp,
                            color = if (isSelected) {
                                MaterialTheme.colorScheme.primary
                            } else {
                                MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.28f)
                            },
                            shape = RoundedCornerShape(10.dp),
                        )
                        .clickable {
                            selectedSectionId = if (isSelected) null else pack.id
                        },
                    contentAlignment = Alignment.Center,
                ) {
                    ColaEmojiImage(
                        shortcode = cover?.shortcode ?: pack.name.take(2),
                        imageUrl = pack.iconUrl ?: cover?.imageUrl,
                        localPath = pack.iconLocalPath ?: cover?.imageLocalPath,
                        size = 26.dp,
                    )
                }
            }

            if (effectivePacks.isNotEmpty()) {
                Box(
                    modifier = Modifier
                        .width(1.dp)
                        .height(22.dp)
                        .background(MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.55f)),
                )
            }

            UNICODE_CATEGORIES.forEach { cat ->
                val isSelected = selectedSectionId == cat.id
                Box(
                    modifier = Modifier
                        .size(36.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .background(
                            if (isSelected) {
                                MaterialTheme.colorScheme.primary.copy(alpha = 0.22f)
                            } else {
                                MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.45f)
                            },
                        )
                        .border(
                            width = if (isSelected) 1.5.dp else 1.dp,
                            color = if (isSelected) {
                                MaterialTheme.colorScheme.primary
                            } else {
                                Color.Transparent
                            },
                            shape = RoundedCornerShape(10.dp),
                        )
                        .clickable {
                            selectedSectionId = if (isSelected) null else cat.id
                        },
                    contentAlignment = Alignment.Center,
                ) {
                    if (cat.id == "unicode:recent") {
                        Icon(
                            painter = painterResource(R.drawable.ic_phosphor_clock),
                            contentDescription = cat.title,
                            tint = if (isSelected) {
                                MaterialTheme.colorScheme.primary
                            } else {
                                MaterialTheme.colorScheme.onSurfaceVariant
                            },
                            modifier = Modifier.size(18.dp),
                        )
                    } else {
                        Text(text = cat.iconGlyph, fontSize = 18.sp)
                    }
                }
            }
        }
    }

    Column(
        modifier = if (isDocked) {
            modifier.fillMaxWidth()
        } else {
            modifier
                .fillMaxWidth()
                .heightIn(min = 260.dp, max = 560.dp)
        },
        verticalArrangement = Arrangement.spacedBy(if (isDocked) 8.dp else 10.dp),
    ) {
        if (isDocked) {
            // Compact Discord-style top row: search bar + close button
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                searchBar(Modifier.weight(1f))
                closeButton()
            }
        } else {
            // Modal header + dismiss
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = title,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold,
                )
                closeButton()
            }
            searchBar(Modifier.fillMaxWidth())
            packCategoryRail()
            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f))
        }

        // Lazily composed collapsible pack & Unicode category accordions
        val packChunks = remember(filteredPacks) {
            filteredPacks.map { it to it.emojis.chunked(6) }
        }
        val unicodeChunks = remember(filteredUnicode) {
            filteredUnicode.map { it to it.emojis.chunked(7) }
        }
        LazyColumn(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f, fill = isDocked),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            if (filteredPacks.isEmpty() && filteredUnicode.isEmpty()) {
                item(key = "empty") {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(vertical = 32.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = "No emojis matched \"$query\"",
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }

            packChunks.forEach { (pack, packRows) ->
                val isCollapsed = collapsedIds.contains(pack.id) && normalizedQuery.isEmpty()
                val cover = pack.emojis.firstOrNull()
                val canInspect = pack.ownerDid.isNotBlank() && !pack.packRkey.isNullOrBlank()
                val badgeLabel = when {
                    pack.kind == EmojiPackKindModel.SPACE -> "Space"
                    pack.isFollowed -> "Following"
                    canInspect -> "View Pack"
                    else -> null
                }

                item(key = "pack_hdr:${pack.id}") {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(8.dp))
                            .clickable {
                                collapsedIds = if (isCollapsed) {
                                    collapsedIds - pack.id
                                } else {
                                    collapsedIds + pack.id
                                }
                            }
                            .padding(top = 6.dp, bottom = 3.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        ColaEmojiImage(
                            shortcode = cover?.shortcode ?: pack.name.take(2),
                            imageUrl = pack.iconUrl ?: cover?.imageUrl,
                            localPath = pack.iconLocalPath ?: cover?.imageLocalPath,
                            size = 20.dp,
                        )
                        Text(
                            text = pack.name,
                            style = MaterialTheme.typography.labelLarge,
                            fontWeight = FontWeight.Bold,
                            color = MaterialTheme.colorScheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        Text(
                            text = "${pack.emojis.size}",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        if (badgeLabel != null) {
                            Surface(
                                shape = RoundedCornerShape(999.dp),
                                color = if (pack.isFollowed || pack.kind == EmojiPackKindModel.SPACE) {
                                    MaterialTheme.colorScheme.primary.copy(alpha = 0.16f)
                                } else {
                                    MaterialTheme.colorScheme.secondaryContainer
                                },
                                modifier = Modifier
                                    .clip(RoundedCornerShape(999.dp))
                                    .clickable(enabled = canInspect) { onInspectPack(pack) },
                            ) {
                                Text(
                                    text = badgeLabel,
                                    fontSize = 10.sp,
                                    fontWeight = FontWeight.SemiBold,
                                    color = if (pack.isFollowed || pack.kind == EmojiPackKindModel.SPACE) {
                                        MaterialTheme.colorScheme.primary
                                    } else {
                                        MaterialTheme.colorScheme.onSecondaryContainer
                                    },
                                    modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp),
                                )
                            }
                        }
                        Icon(
                            painter = painterResource(
                                if (isCollapsed) R.drawable.ic_phosphor_caret_right else R.drawable.ic_phosphor_caret_down,
                            ),
                            contentDescription = if (isCollapsed) "Expand pack" else "Collapse pack",
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.size(14.dp),
                        )
                    }
                }

                if (!isCollapsed) {
                    itemsIndexed(packRows, key = { idx, _ -> "pack_row:${pack.id}:$idx" }) { _, rowItems ->
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            rowItems.forEach { em ->
                                Box(
                                    modifier = Modifier
                                        .weight(1f)
                                        .height(46.dp)
                                        .clip(RoundedCornerShape(10.dp))
                                        .background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.4f))
                                        .clickable { onPickCustomEmoji(em) },
                                    contentAlignment = Alignment.Center,
                                ) {
                                    ColaEmojiImage(
                                        shortcode = em.shortcode,
                                        imageUrl = em.imageUrl,
                                        localPath = em.imageLocalPath,
                                        size = 36.dp,
                                    )
                                }
                            }
                            repeat(6 - rowItems.size) {
                                Spacer(modifier = Modifier.weight(1f))
                            }
                        }
                    }
                }
            }

            unicodeChunks.forEach { (category, uniRows) ->
                val isCollapsed = collapsedIds.contains(category.id) && normalizedQuery.isEmpty()
                item(key = "uni_hdr:${category.id}") {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(8.dp))
                            .clickable {
                                collapsedIds = if (isCollapsed) {
                                    collapsedIds - category.id
                                } else {
                                    collapsedIds + category.id
                                }
                            }
                            .padding(top = 6.dp, bottom = 3.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Text(
                            text = category.title,
                            style = MaterialTheme.typography.labelLarge,
                            fontWeight = FontWeight.Bold,
                            color = MaterialTheme.colorScheme.onSurface,
                            modifier = Modifier.weight(1f),
                        )
                        Icon(
                            painter = painterResource(
                                if (isCollapsed) R.drawable.ic_phosphor_caret_right else R.drawable.ic_phosphor_caret_down,
                            ),
                            contentDescription = if (isCollapsed) "Expand category" else "Collapse category",
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.size(14.dp),
                        )
                    }
                }

                if (!isCollapsed) {
                    itemsIndexed(uniRows, key = { idx, _ -> "uni_row:${category.id}:$idx" }) { _, rowItems ->
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(2.dp),
                        ) {
                            rowItems.forEach { entry ->
                                Box(
                                    modifier = Modifier
                                        .weight(1f)
                                        .height(44.dp)
                                        .clip(RoundedCornerShape(10.dp))
                                        .clickable { onPickUnicode(entry.glyph) },
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Text(
                                        text = entry.glyph,
                                        fontSize = 26.sp,
                                    )
                                }
                            }
                            repeat(7 - rowItems.size) {
                                Spacer(modifier = Modifier.weight(1f))
                            }
                        }
                    }
                }
            }
            item(key = "bottom_spacer") {
                Spacer(modifier = Modifier.height(6.dp))
            }
        }

        if (isDocked) {
            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.35f))
            packCategoryRail()
        }
    }
}
