package dev.cola.mobile

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.foundation.text.appendInlineContent
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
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
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.layout
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.Placeholder
import androidx.compose.ui.text.PlaceholderVerticalAlign
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp


internal val PRESENCE_OPTIONS = listOf(
    "online" to "Online",
    "away" to "Away",
    "dnd" to "DND",
    "offline" to "Offline",
)

internal val ACCENT_SWATCHES = listOf(
    "#5865F2",
    "#23A55A",
    "#E91E63",
    "#F0B232",
    "#00A8FC",
    "#9B59B6",
    "#ED4245",
)

internal val BANNER_SWATCHES = listOf(
    "#5865F2",
    "#1E1F22",
    "#2B2D31",
    "#0F4C81",
    "#1B4332",
    "#5A189A",
    "#7F1D1D",
)

internal val QUICK_REACTIONS = listOf("👍", "❤️", "😂", "🔥", "🎉", "👀", "⚡")

fun presenceColor(onlineState: String): Color = when (onlineState.lowercase()) {
    "online" -> Color(0xFF23A55A)
    "away", "idle" -> Color(0xFFF0B232)
    "dnd", "busy" -> Color(0xFFED4245)
    else -> Color(0xFF80848E)
}

fun parseHexColorOrNull(hex: String?): Color? {
    val clean = hex?.trim()?.removePrefix("#") ?: return null
    if (clean.length != 6) return null
    val rgb = clean.toLongOrNull(16) ?: return null
    return Color(0xFF000000L or rgb)
}

internal fun isLightColor(color: Color): Boolean {
    val lum = 0.299f * color.red + 0.587f * color.green + 0.114f * color.blue
    return lum > 0.62f
}


@Composable
fun ColaRichTextPreview(
    text: String,
    spans: List<RichTextSpanModel>,
    maxLines: Int = 2,
    modifier: Modifier = Modifier,
) {
    val primaryColor = MaterialTheme.colorScheme.primary
    val baseColor = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.88f)
    val mutedColor = MaterialTheme.colorScheme.onSurfaceVariant
    val surfaceVariant = MaterialTheme.colorScheme.surfaceVariant
    val linkColor = Color(0xFF4BA3FF)

    if (spans.isEmpty()) {
        Text(
            text = text,
            style = MaterialTheme.typography.bodySmall,
            color = baseColor,
            maxLines = maxLines,
            overflow = TextOverflow.Ellipsis,
            modifier = modifier,
        )
        return
    }

    val (annotated, inlineContent) = remember(text, spans, primaryColor, mutedColor, surfaceVariant) {
        val bytes = text.toByteArray(Charsets.UTF_8)
        val total = bytes.size
        var cursor = 0
        val inlineMap = mutableMapOf<String, InlineTextContent>()
        val built = buildAnnotatedString {
            spans.sortedBy { it.byteStart }.forEachIndexed { idx, span ->
                val start = span.byteStart.coerceIn(0, total)
                val end = span.byteEnd.coerceIn(start, total)
                if (start > cursor) {
                    append(String(bytes, cursor, start - cursor, Charsets.UTF_8))
                }
                if (span.customEmojiUrl != null || span.customEmojiLocalPath != null) {
                    val id = "emoji_$idx"
                    val alt = span.customEmojiName
                        ?.trim(':')
                        ?.let { ":$it:" }
                        ?: String(bytes, start, end - start, Charsets.UTF_8).ifBlank { ":emoji:" }
                    appendInlineContent(id, alt)
                    inlineMap[id] = InlineTextContent(
                        Placeholder(
                            width = 16.sp,
                            height = 16.sp,
                            placeholderVerticalAlign = PlaceholderVerticalAlign.TextCenter,
                        ),
                    ) {
                        ColaEmojiImage(
                            shortcode = alt,
                            imageUrl = span.customEmojiUrl,
                            localPath = span.customEmojiLocalPath,
                            size = 16.dp,
                        )
                    }
                } else {
                    val raw = String(bytes, start, end - start, Charsets.UTF_8)
                    val display = span.timeLabel ?: raw
                    val decorations = buildList {
                        if (span.underline) add(TextDecoration.Underline)
                        if (span.strikethrough) add(TextDecoration.LineThrough)
                    }
                    val style = SpanStyle(
                        fontWeight = if (span.bold || span.mentionKind != null) FontWeight.SemiBold else null,
                        fontStyle = if (span.italic) FontStyle.Italic else null,
                        textDecoration = if (decorations.isEmpty()) null else TextDecoration.combine(decorations),
                        fontFamily = if (span.code) FontFamily.Monospace else null,
                        background = when {
                            span.code -> surfaceVariant.copy(alpha = 0.7f)
                            span.timeLabel != null -> surfaceVariant.copy(alpha = 0.8f)
                            span.spoiler -> surfaceVariant
                            else -> Color.Unspecified
                        },
                        color = when {
                            span.spoiler -> mutedColor
                            span.mentionKind != null -> primaryColor
                            span.linkUrl != null -> linkColor
                            else -> Color.Unspecified
                        },
                    )
                    withStyle(style) {
                        append(display)
                    }
                }
                cursor = maxOf(cursor, end)
            }
            if (cursor < total) {
                append(String(bytes, cursor, total - cursor, Charsets.UTF_8))
            }
        }
        built to inlineMap
    }

    Text(
        text = annotated,
        inlineContent = inlineContent,
        style = MaterialTheme.typography.bodySmall,
        color = baseColor,
        maxLines = maxLines,
        overflow = TextOverflow.Ellipsis,
        modifier = modifier,
    )
}


internal fun memberPresenceRank(onlineState: String): Int = when (onlineState.lowercase()) {
    "online" -> 0
    "away", "idle" -> 1
    "dnd", "busy" -> 2
    else -> 3
}

