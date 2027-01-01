package dev.cola.mobile

import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.graphics.drawable.AnimatedImageDrawable
import android.graphics.drawable.Drawable
import android.os.Build
import android.widget.ImageView
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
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
import androidx.compose.ui.viewinterop.AndroidView
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.nio.ByteBuffer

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

private fun computeInSampleSize(width: Int, height: Int, maxDimPx: Int): Int {
    var sample = 1
    var w = width
    var h = height
    while (w / 2 >= maxDimPx || h / 2 >= maxDimPx) {
        w /= 2
        h /= 2
        sample *= 2
    }
    return sample
}

private fun decodeSampledBitmapFile(path: String, maxDimPx: Int): ImageBitmap? {
    val file = File(path)
    if (!file.isFile) return null
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(path, bounds)
    if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
    val opts = BitmapFactory.Options().apply {
        inSampleSize = computeInSampleSize(bounds.outWidth, bounds.outHeight, maxDimPx)
    }
    return BitmapFactory.decodeFile(path, opts)?.asImageBitmap()
}

private fun decodeSampledBitmapBytes(bytes: ByteArray, maxDimPx: Int): ImageBitmap? {
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
    val opts = BitmapFactory.Options().apply {
        inSampleSize = computeInSampleSize(bounds.outWidth, bounds.outHeight, maxDimPx)
    }
    return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts)?.asImageBitmap()
}

@Composable
fun rememberColaBitmap(
    remoteUrl: String?,
    localPath: String?,
    maxDimPx: Int = 512,
): ImageBitmap? {
    val cachedBitmap = remember(localPath, remoteUrl) {
        localPath?.takeIf { it.isNotBlank() }?.let { AvatarBitmapCache.get(it) }
            ?: remoteUrl?.let { AvatarBitmapCache.get(it) }
    }

    var loadedBitmap by remember(localPath, remoteUrl) { mutableStateOf<ImageBitmap?>(null) }

    LaunchedEffect(localPath, remoteUrl, maxDimPx) {
        if (cachedBitmap != null) return@LaunchedEffect

        val local = localPath?.takeIf { it.isNotBlank() }
        if (local != null) {
            val decoded = withContext(Dispatchers.IO) {
                AvatarBitmapCache.get(local) ?: decodeSampledBitmapFile(local, maxDimPx)?.also {
                    AvatarBitmapCache.put(local, it)
                }
            }
            if (decoded != null) {
                loadedBitmap = decoded
                return@LaunchedEffect
            }
        }

        val targetUrl = remoteUrl?.takeIf {
            it.startsWith("https://") || it.startsWith("http://")
        } ?: return@LaunchedEffect

        val decoded = withContext(Dispatchers.IO) {
            AvatarBitmapCache.get(targetUrl) ?: runCatching {
                val conn = (URL(targetUrl).openConnection() as HttpURLConnection).apply {
                    connectTimeout = 5000
                    readTimeout = 5000
                    setRequestProperty("User-Agent", "cola/0.1.0")
                }
                try {
                    if (conn.responseCode in 200..299) {
                        conn.inputStream.use { stream ->
                            val bytes = stream.readBytes()
                            if (bytes.isNotEmpty() && bytes.size <= 8 * 1024 * 1024) {
                                decodeSampledBitmapBytes(bytes, maxDimPx)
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
            loadedBitmap = decoded
        }
    }

    return cachedBitmap ?: loadedBitmap
}

/**
 * Reusable native avatar / Space icon view backed by Rust's local disk cache (`localPath`),
 * with a bounded `HttpURLConnection` fallback and crisp colored-initials placeholder.
 */
@Composable
fun ColaAvatar(
    displayName: String,
    initials: String,
    avatarUrl: String?,
    localPath: String?,
    shape: Shape,
    backgroundColor: Color,
    fontSize: TextUnit = 13.sp,
    modifier: Modifier = Modifier,
) {
    val activeBitmap = rememberColaBitmap(remoteUrl = avatarUrl, localPath = localPath, maxDimPx = 256)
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
val LocalAnimateGifs = compositionLocalOf { true }

@Composable
fun ColaEmojiImage(
    shortcode: String,
    imageUrl: String?,
    localPath: String?,
    size: androidx.compose.ui.unit.Dp,
    modifier: Modifier = Modifier,
) {
    val animateGifs = LocalAnimateGifs.current
    val cachedBitmap = remember(localPath, imageUrl) {
        localPath?.takeIf { it.isNotBlank() }?.let { AvatarBitmapCache.get(it) }
            ?: imageUrl?.let { AvatarBitmapCache.get(it) }
    }

    var animatedDrawable by remember(localPath, imageUrl, animateGifs) { mutableStateOf<Drawable?>(null) }
    var remoteBitmap by remember(localPath, imageUrl) { mutableStateOf<ImageBitmap?>(null) }

    LaunchedEffect(localPath, imageUrl, animateGifs) {
        val local = localPath?.takeIf { it.isNotBlank() }
        if (local != null) {
            val fromFile = withContext(Dispatchers.IO) {
                if (animateGifs && Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                    val anim = runCatching {
                        val file = File(local)
                        if (file.isFile) {
                            val d = ImageDecoder.decodeDrawable(ImageDecoder.createSource(file))
                            if (d is AnimatedImageDrawable) d else null
                        } else {
                            null
                        }
                    }.getOrNull()
                    if (anim != null) return@withContext anim to null
                }
                val bmp = AvatarBitmapCache.get(local) ?: decodeSampledBitmapFile(local, 128)?.also {
                    AvatarBitmapCache.put(local, it)
                }
                null to bmp
            }
            if (fromFile.first != null) {
                animatedDrawable = fromFile.first
                return@LaunchedEffect
            }
            if (fromFile.second != null) {
                remoteBitmap = fromFile.second
                return@LaunchedEffect
            }
        }
        if (cachedBitmap != null) return@LaunchedEffect
        val targetUrl = imageUrl?.takeIf {
            it.startsWith("https://") || it.startsWith("http://")
        } ?: return@LaunchedEffect

        val loaded = withContext(Dispatchers.IO) {
            AvatarBitmapCache.get(targetUrl)?.let { return@withContext null to it }
            runCatching {
                val conn = (URL(targetUrl).openConnection() as HttpURLConnection).apply {
                    connectTimeout = 5000
                    readTimeout = 5000
                    setRequestProperty("User-Agent", "cola/0.1.0")
                }
                try {
                    if (conn.responseCode in 200..299) {
                        conn.inputStream.use { stream ->
                            val bytes = stream.readBytes()
                            if (bytes.isNotEmpty() && bytes.size <= 4 * 1024 * 1024) {
                                if (animateGifs && Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                                    val d = runCatching {
                                        ImageDecoder.decodeDrawable(
                                            ImageDecoder.createSource(ByteBuffer.wrap(bytes)),
                                        )
                                    }.getOrNull()
                                    if (d is AnimatedImageDrawable) {
                                        return@use d to null
                                    }
                                }
                                val bmp = decodeSampledBitmapBytes(bytes, 128)
                                    ?.also { AvatarBitmapCache.put(targetUrl, it) }
                                null to bmp
                            } else {
                                null to null
                            }
                        }
                    } else {
                        null to null
                    }
                } finally {
                    conn.disconnect()
                }
            }.getOrNull()
        }
        if (loaded != null) {
            if (loaded.first != null) {
                animatedDrawable = loaded.first
            } else if (loaded.second != null) {
                remoteBitmap = loaded.second
            }
        }
    }

    val activeAnimated = animatedDrawable
    val activeBitmap = cachedBitmap ?: remoteBitmap
    Box(
        modifier = modifier.size(size),
        contentAlignment = Alignment.Center,
    ) {
        if (animateGifs && activeAnimated != null) {
            AndroidView(
                factory = { ctx ->
                    ImageView(ctx).apply {
                        scaleType = ImageView.ScaleType.FIT_CENTER
                    }
                },
                update = { iv ->
                    if (iv.drawable !== activeAnimated) {
                        iv.setImageDrawable(activeAnimated)
                    }
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P && activeAnimated is AnimatedImageDrawable) {
                        activeAnimated.start()
                    }
                },
                onRelease = { iv ->
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                        (iv.drawable as? AnimatedImageDrawable)?.stop()
                    }
                    iv.setImageDrawable(null)
                },
                modifier = Modifier.fillMaxSize(),
            )
        } else if (activeBitmap != null) {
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
