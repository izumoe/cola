package dev.colibri.mobile

import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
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
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.net.HttpURLConnection
import java.net.URL

private object AvatarBitmapCache {
    private const val MAX_ENTRIES = 192
    private val map = object : LinkedHashMap<String, ImageBitmap>(MAX_ENTRIES, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, ImageBitmap>?): Boolean {
            return size > MAX_ENTRIES
        }
    }

    @Synchronized
    fun get(key: String): ImageBitmap? = map[key]

    @Synchronized
    fun put(key: String, bitmap: ImageBitmap) {
        map[key] = bitmap
    }
}

/**
 * Reusable native avatar / Space icon view backed by Rust's local disk cache (`localPath`),
 * with a bounded `HttpURLConnection` fallback and crisp colored-initials placeholder.
 */
@Composable
fun ColibriAvatar(
    displayName: String,
    initials: String,
    avatarUrl: String?,
    localPath: String?,
    shape: Shape,
    backgroundColor: Color,
    fontSize: TextUnit = 13.sp,
    modifier: Modifier = Modifier,
) {
    val cachedBitmap = remember(localPath, avatarUrl) {
        val fromFile = localPath
            ?.takeIf { it.isNotBlank() }
            ?.let { path ->
                AvatarBitmapCache.get(path) ?: run {
                    val file = File(path)
                    if (file.isFile) {
                        BitmapFactory.decodeFile(path)?.asImageBitmap()?.also {
                            AvatarBitmapCache.put(path, it)
                        }
                    } else {
                        null
                    }
                }
            }
        fromFile ?: avatarUrl?.let { AvatarBitmapCache.get(it) }
    }

    var remoteBitmap by remember(localPath, avatarUrl) { mutableStateOf<ImageBitmap?>(null) }

    LaunchedEffect(localPath, avatarUrl) {
        if (cachedBitmap != null) return@LaunchedEffect
        val targetUrl = avatarUrl?.takeIf {
            it.startsWith("https://") || it.startsWith("http://")
        } ?: return@LaunchedEffect

        val decoded = withContext(Dispatchers.IO) {
            AvatarBitmapCache.get(targetUrl) ?: runCatching {
                val conn = (URL(targetUrl).openConnection() as HttpURLConnection).apply {
                    connectTimeout = 5000
                    readTimeout = 5000
                    setRequestProperty("User-Agent", "colibri-mobile/0.1.0")
                }
                try {
                    if (conn.responseCode in 200..299) {
                        conn.inputStream.use { stream ->
                            val bytes = stream.readBytes()
                            if (bytes.isNotEmpty() && bytes.size <= 4 * 1024 * 1024) {
                                BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()
                                    ?.also { AvatarBitmapCache.put(targetUrl, it) }
                            } else {
                                null
                            }
                        }
                    } else {
                        null
                    }
                } finally {
                    conn.disconnect()
                }
            }.getOrNull()
        }
        if (decoded != null) {
            remoteBitmap = decoded
        }
    }

    val activeBitmap = cachedBitmap ?: remoteBitmap
    val lum = 0.299f * backgroundColor.red + 0.587f * backgroundColor.green + 0.114f * backgroundColor.blue
    val initialsColor = if (lum > 0.68f) Color(0xFF1E1F22) else Color.White

    Box(
        modifier = modifier
            .clip(shape)
            .background(backgroundColor),
        contentAlignment = Alignment.Center,
    ) {
        if (activeBitmap != null) {
            Image(
                bitmap = activeBitmap,
                contentDescription = displayName,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
        } else {
            Text(
                text = initials.ifEmpty { "?" },
                color = initialsColor,
                fontWeight = FontWeight.Bold,
                fontSize = fontSize,
            )
        }
    }
}

fun avatarInitialsFromName(name: String, maxChars: Int = 2): String =
    name.split(" ")
        .mapNotNull { part -> part.firstOrNull { it.isLetterOrDigit() }?.uppercaseChar() }
        .take(maxChars)
        .joinToString("")
        .ifEmpty { "U" }

/**
 * Reusable Bluemoji renderer backed by Rust's local disk cache (`localPath`) with a bounded
 * `HttpURLConnection` fallback, preserving aspect ratio via [ContentScale.Fit] and falling back
 * to the `:shortcode:` text label if unavailable.
 */
@Composable
fun ColibriEmojiImage(
    shortcode: String,
    imageUrl: String?,
    localPath: String?,
    size: androidx.compose.ui.unit.Dp,
    modifier: Modifier = Modifier,
) {
    val cachedBitmap = remember(localPath, imageUrl) {
        val fromFile = localPath
            ?.takeIf { it.isNotBlank() }
            ?.let { path ->
                AvatarBitmapCache.get(path) ?: run {
                    val file = File(path)
                    if (file.isFile) {
                        BitmapFactory.decodeFile(path)?.asImageBitmap()?.also {
                            AvatarBitmapCache.put(path, it)
                        }
                    } else {
                        null
                    }
                }
            }
        fromFile ?: imageUrl?.let { AvatarBitmapCache.get(it) }
    }

    var remoteBitmap by remember(localPath, imageUrl) { mutableStateOf<ImageBitmap?>(null) }

    LaunchedEffect(localPath, imageUrl) {
        if (cachedBitmap != null) return@LaunchedEffect
        val targetUrl = imageUrl?.takeIf {
            it.startsWith("https://") || it.startsWith("http://")
        } ?: return@LaunchedEffect

        val decoded = withContext(Dispatchers.IO) {
            AvatarBitmapCache.get(targetUrl) ?: runCatching {
                val conn = (URL(targetUrl).openConnection() as HttpURLConnection).apply {
                    connectTimeout = 5000
                    readTimeout = 5000
                    setRequestProperty("User-Agent", "colibri-mobile/0.1.0")
                }
                try {
                    if (conn.responseCode in 200..299) {
                        conn.inputStream.use { stream ->
                            val bytes = stream.readBytes()
                            if (bytes.isNotEmpty() && bytes.size <= 2 * 1024 * 1024) {
                                BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()
                                    ?.also { AvatarBitmapCache.put(targetUrl, it) }
                            } else {
                                null
                            }
                        }
                    } else {
                        null
                    }
                } finally {
                    conn.disconnect()
                }
            }.getOrNull()
        }
        if (decoded != null) {
            remoteBitmap = decoded
        }
    }

    val activeBitmap = cachedBitmap ?: remoteBitmap
    Box(
        modifier = modifier.size(size),
        contentAlignment = Alignment.Center,
    ) {
        if (activeBitmap != null) {
            Image(
                bitmap = activeBitmap,
                contentDescription = shortcode,
                contentScale = ContentScale.Fit,
                modifier = Modifier.fillMaxSize(),
            )
        } else {
            Text(
                text = shortcode.ifEmpty { ":emoji:" },
                fontSize = 10.sp,
                color = androidx.compose.material3.MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
            )
        }
    }
}
