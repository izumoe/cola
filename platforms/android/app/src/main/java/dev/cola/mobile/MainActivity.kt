package dev.cola.mobile

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.net.Uri
import android.os.Bundle
import android.provider.OpenableColumns
import android.view.KeyEvent
import android.view.View
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.browser.customtabs.CustomTabsIntent
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.view.WindowInsetsControllerCompat
import java.io.File
import java.io.FileOutputStream
import java.util.UUID
import kotlin.concurrent.thread

private const val MAX_UPLOAD_BYTES = 8L * 1024L * 1024L

/**
 * Thin native Android host Activity.
 *
 * Uses `adjustNothing` + `singleTask` in AndroidManifest.xml so Compose `WindowInsets.ime`
 * animates smoothly over the GPUI `SurfaceView` and OAuth callbacks route cleanly to `onNewIntent`.
 */
class MainActivity : ComponentActivity() {
    private var pickedAvatarPath by mutableStateOf<String?>(null)

    private val attachmentPicker = registerForActivityResult(
        ActivityResultContracts.PickMultipleVisualMedia(4),
    ) { uris ->
        for (uri in uris) {
            stageUriToCache(uri) { path, fileName, mimeType ->
                ColaBridge.dispatch(
                    HostEvent.AttachmentAdded(
                        localPath = path,
                        fileName = fileName,
                        mimeType = mimeType,
                    ),
                )
            }
        }
    }

    private val filePicker = registerForActivityResult(
        ActivityResultContracts.OpenMultipleDocuments(),
    ) { uris ->
        for (uri in uris.take(4)) {
            stageUriToCache(uri) { path, fileName, mimeType ->
                ColaBridge.dispatch(
                    HostEvent.AttachmentAdded(
                        localPath = path,
                        fileName = fileName,
                        mimeType = mimeType,
                    ),
                )
            }
        }
    }

    private val avatarPicker = registerForActivityResult(
        ActivityResultContracts.PickVisualMedia(),
    ) { uri ->
        if (uri != null) {
            stageUriToCache(uri) { path, _, _ ->
                pickedAvatarPath = path
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()

        ColaBridge.initHost(this, filesDir.absolutePath)
        val systemIsDark =
            (resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
                Configuration.UI_MODE_NIGHT_YES
        ColaBridge.dispatch(HostEvent.ThemeChanged(isDark = systemIsDark))
        handleOAuthIntent(intent)

        setContent {
            val snapshot by ColaBridge.snapshot.collectAsState()
            NavigationShell(
                snapshot = snapshot,
                actions = ColaBridge.actions,
                onEvent = ColaBridge::dispatch,
                onStatusBarStyle = ::applyStatusBarStyle,
                onOpenAuthUrl = ::openAuthUrl,
                onOpenExternalUrl = ::openExternalUrl,
                onCopyToClipboard = ::copyToClipboard,
                onPickAttachment = {
                    attachmentPicker.launch(
                        PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo),
                    )
                },
                onPickFile = {
                    filePicker.launch(arrayOf("*/*"))
                },
                onPickAvatar = {
                    avatarPicker.launch(
                        PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly),
                    )
                },
                pickedAvatarPath = pickedAvatarPath,
                onClearPickedAvatar = { pickedAvatarPath = null },
            )
        }
    }

    private fun stageUriToCache(
        uri: Uri,
        onStaged: (path: String, fileName: String, mimeType: String) -> Unit,
    ) {
        val resolver = applicationContext.contentResolver
        val uploadDir = File(cacheDir, "colibri_uploads")
        thread(name = "colibri-uri-copy") {
            try {
                uploadDir.mkdirs()
                val displayName = resolver.query(
                    uri,
                    arrayOf(OpenableColumns.DISPLAY_NAME),
                    null,
                    null,
                    null,
                )?.use { cursor ->
                    if (cursor.moveToFirst()) cursor.getString(0) else null
                }?.takeIf { it.isNotBlank() } ?: "attachment-${UUID.randomUUID().toString().take(8)}"

                val safeName = displayName.replace(Regex("[^A-Za-z0-9._-]"), "_")
                val mimeType = resolver.getType(uri) ?: "application/octet-stream"
                val dest = File(uploadDir, "${UUID.randomUUID().toString().take(8)}_$safeName")

                var totalBytes = 0L
                val input = resolver.openInputStream(uri) ?: return@thread
                input.use { stream ->
                    FileOutputStream(dest).use { out ->
                        val buf = ByteArray(16 * 1024)
                        while (true) {
                            val n = stream.read(buf)
                            if (n <= 0) break
                            totalBytes += n
                            if (totalBytes > MAX_UPLOAD_BYTES) {
                                dest.delete()
                                return@thread
                            }
                            out.write(buf, 0, n)
                        }
                    }
                }
                if (totalBytes > 0L) {
                    runOnUiThread {
                        onStaged(dest.absolutePath, displayName, mimeType)
                    }
                } else {
                    dest.delete()
                }
            } catch (_: Exception) {
                Unit
            }
        }
    }

    private fun copyToClipboard(text: String) {
        val clipboard = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager ?: return
        clipboard.setPrimaryClip(ClipData.newPlainText("Cola", text))
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleOAuthIntent(intent)
    }

    private fun handleOAuthIntent(intent: Intent?) {
        val data = intent?.data ?: return
        if (data.scheme == "social.colibri") {
            ColaBridge.dispatch(HostEvent.AuthCallbackReceived(url = data.toString()))
        }
    }

    private fun openExternalUrl(url: String) {
        if (!url.startsWith("https://") && !url.startsWith("http://")) return
        val uri = Uri.parse(url)
        try {
            val customTabs = CustomTabsIntent.Builder()
                .setShowTitle(true)
                .build()
            customTabs.launchUrl(this, uri)
        } catch (_: ActivityNotFoundException) {
            try {
                startActivity(Intent(Intent.ACTION_VIEW, uri))
            } catch (_: Exception) {
                Unit
            }
        }
    }

    private fun openAuthUrl(url: String) {
        if (!url.startsWith("https://")) {
            ColaBridge.dispatch(HostEvent.AuthCancelled)
            return
        }
        val uri = Uri.parse(url)
        try {
            val customTabs = CustomTabsIntent.Builder()
                .setShowTitle(true)
                .build()
            customTabs.launchUrl(this, uri)
        } catch (_: ActivityNotFoundException) {
            try {
                startActivity(Intent(Intent.ACTION_VIEW, uri))
            } catch (_: Exception) {
                ColaBridge.dispatch(HostEvent.AuthCancelled)
            }
        }
    }

    override fun onResume() {
        super.onResume()
        ColaBridge.onResume()
    }

    override fun onPause() {
        ColaBridge.onPause()
        super.onPause()
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        val isDark =
            (newConfig.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
                Configuration.UI_MODE_NIGHT_YES
        ColaBridge.dispatch(HostEvent.ThemeChanged(isDark = isDark))
    }

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        val action = when (event.action) {
            KeyEvent.ACTION_DOWN -> 0
            KeyEvent.ACTION_UP -> 1
            else -> return super.dispatchKeyEvent(event)
        }
        if (currentFocus == null || event.keyCode == KeyEvent.KEYCODE_BACK) {
            ColaBridge.onKeyEvent(event.keyCode, action, event.metaState)
        }
        return super.dispatchKeyEvent(event)
    }

    private fun applyStatusBarStyle(style: StatusBarStyle) {
        val controller = WindowInsetsControllerCompat(window, window.decorView)
        val lightBars = style == StatusBarStyle.DARK_CONTENT
        controller.isAppearanceLightStatusBars = lightBars
        controller.isAppearanceLightNavigationBars = lightBars
    }

    // ── gpui-mobile host callback stubs ────────────────────────────────────────────────

    @Suppress("unused")
    fun gpuiShowKeyboard(inputType: Int) = Unit

    @Suppress("unused")
    fun gpuiHideKeyboard() = Unit

    @Suppress("unused")
    fun gpuiResetComposition() = Unit

    @Suppress("unused")
    fun gpuiA11yHost(): View? = window?.decorView
}
