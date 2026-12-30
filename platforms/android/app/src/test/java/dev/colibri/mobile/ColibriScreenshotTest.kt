package dev.colibri.mobile

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color as AndroidColor
import android.view.View
import android.view.WindowManager
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.test.junit4.createComposeRule
import kotlinx.coroutines.flow.MutableSharedFlow
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File
import java.io.FileOutputStream

/**
 * Real Jetpack Compose (Material 3) screenshot capture test powered by Robolectric Native Graphics.
 *
 * When `-Dcolibri.screenshot.dir=...` is unset, tests are skipped cleanly via JUnit Assume so
 * standard `./gradlew testDebugUnitTest` runs remain fast.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [34], qualifiers = "w412dp-h915dp-xhdpi")
class ColibriScreenshotTest {

    @get:Rule
    val composeRule = createComposeRule()

    private fun screenshotDir(): File? {
        val path = System.getProperty("colibri.screenshot.dir")?.trim().orEmpty()
        if (path.isEmpty()) return null
        return File(path)
    }

    private fun finalDir(base: File): File = File(base, "final").apply { mkdirs() }

    private fun loadSnapshot(base: File, name: String): ViewSnapshot {
        val file = File(base, name)
        return ColibriCodec.decodeSnapshot(file.readText())
    }

    private fun loadCanvasComposable(base: File, pngName: String): @Composable (Modifier) -> Unit {
        val file = File(base, pngName)
        val bitmap = BitmapFactory.decodeFile(file.absolutePath)
            ?: error("Failed to decode GPUI canvas PNG: ${file.absolutePath}")
        val imageBitmap = bitmap.asImageBitmap()
        return { modifier ->
            Image(
                bitmap = imageBitmap,
                contentDescription = null,
                contentScale = ContentScale.FillBounds,
                modifier = modifier.fillMaxSize(),
            )
        }
    }

    private fun settleAndCapture(outFile: File, advanceMs: Long = 500L) {
        composeRule.mainClock.advanceTimeBy(advanceMs)
        composeRule.waitForIdle()
        composeRule.runOnIdle {
            val views = getAllWindowRootViews()
            assertTrue("Expected at least one root view to render", views.isNotEmpty())

            val baseView = views.first()
            val width = if (baseView.width > 0) baseView.width else 824
            val height = if (baseView.height > 0) baseView.height else 1830
            val output = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(output)
            canvas.drawColor(AndroidColor.BLACK)

            baseView.draw(canvas)

            // Composite any subsequent Dialog windows (e.g. ModalBottomSheet) over the base window.
            for (index in 1 until views.size) {
                val overlay = views[index]
                if (overlay.visibility != View.VISIBLE || overlay.width == 0 || overlay.height == 0) {
                    continue
                }
                val lp = overlay.layoutParams as? WindowManager.LayoutParams
                if (lp != null && (lp.flags and WindowManager.LayoutParams.FLAG_DIM_BEHIND) != 0) {
                    val dimAlpha = (lp.dimAmount.coerceIn(0f, 1f) * 255f).toInt()
                    canvas.drawColor(AndroidColor.argb(if (dimAlpha > 0) dimAlpha else 140, 0, 0, 0))
                } else {
                    canvas.drawColor(AndroidColor.argb(140, 0, 0, 0))
                }

                val loc = IntArray(2)
                overlay.getLocationOnScreen(loc)
                canvas.save()
                canvas.translate(loc[0].toFloat(), loc[1].toFloat())
                overlay.draw(canvas)
                canvas.restore()
            }

            FileOutputStream(outFile).use { fos ->
                output.compress(Bitmap.CompressFormat.PNG, 100, fos)
            }
            output.recycle()
        }

        assertTrue(
            "Screenshot ${outFile.name} is unexpectedly small (${outFile.length()} bytes)",
            outFile.exists() && outFile.length() > 10_000L,
        )
        println("captured ${outFile.absolutePath} (${outFile.length()} bytes)")
    }

    @Suppress("UNCHECKED_CAST")
    private fun getAllWindowRootViews(): List<View> {
        val wmGlobalClass = Class.forName("android.view.WindowManagerGlobal")
        val instance = wmGlobalClass.getMethod("getInstance").invoke(null)
        val viewsField = wmGlobalClass.getDeclaredField("mViews").apply { isAccessible = true }
        val raw = viewsField.get(instance)
        return when (raw) {
            is List<*> -> raw.filterIsInstance<View>()
            is Array<*> -> raw.filterIsInstance<View>()
            else -> emptyList()
        }
    }

    @Test
    fun capture01AuthOAuth() {
        val base = screenshotDir() ?: return
        val snapshot = loadSnapshot(base, "snapshot_signed_out.json")
        composeRule.setContent {
            ColibriTheme(isDark = true) {
                AuthScreen(
                    auth = snapshot.auth,
                    onEvent = {},
                )
            }
        }
        settleAndCapture(File(finalDir(base), "01_auth_oauth.png"))
    }

    @Test
    fun capture02AuthAppPassword() {
        val base = screenshotDir() ?: return
        val snapshot = loadSnapshot(base, "snapshot_signed_out.json")
        val handle = System.getProperty("colibri.screenshot.handle")
            ?.trim()
            ?.takeIf { it.isNotEmpty() }
            ?: "amber-finch.dplc.rip"
        composeRule.setContent {
            ColibriTheme(isDark = true) {
                AuthScreen(
                    auth = snapshot.auth,
                    onEvent = {},
                    initialUseAppPassword = true,
                    initialHandle = handle,
                )
            }
        }
        settleAndCapture(File(finalDir(base), "02_auth_app_password.png"))
    }

    @Test
    fun capture03ChatFeedDark() {
        val base = screenshotDir() ?: return
        val snapshot = loadSnapshot(base, "snapshot_feed_dark.json")
        val canvas = loadCanvasComposable(base, "gpui_feed_dark.png")
        val actions = MutableSharedFlow<UiAction>()
        composeRule.setContent {
            NavigationShell(
                snapshot = snapshot,
                actions = actions,
                onEvent = {},
                onStatusBarStyle = {},
                onOpenAuthUrl = {},
                canvasContent = canvas,
            )
        }
        settleAndCapture(File(finalDir(base), "03_chat_feed_dark.png"))
    }

    @Test
    fun capture04SpaceChannelDrawer() {
        val base = screenshotDir() ?: return
        val snapshot = loadSnapshot(base, "snapshot_feed_dark.json")
        val canvas = loadCanvasComposable(base, "gpui_feed_dark.png")
        val actions = MutableSharedFlow<UiAction>()
        composeRule.setContent {
            NavigationShell(
                snapshot = snapshot,
                actions = actions,
                onEvent = {},
                onStatusBarStyle = {},
                onOpenAuthUrl = {},
                initialDrawerOpen = true,
                canvasContent = canvas,
            )
        }
        settleAndCapture(File(finalDir(base), "04_space_channel_drawer.png"), advanceMs = 800L)
    }

    @Test
    fun capture05MessageDetailSheet() {
        val base = screenshotDir() ?: return
        val snapshotFile = File(base, "snapshot_message_sheet.json")
        assumeTrue("No message detail snapshot available (live channel may be empty)", snapshotFile.exists())
        val snapshot = ColibriCodec.decodeSnapshot(snapshotFile.readText())
        val canvas = loadCanvasComposable(base, "gpui_feed_dark.png")
        val actions = MutableSharedFlow<UiAction>()
        composeRule.setContent {
            NavigationShell(
                snapshot = snapshot,
                actions = actions,
                onEvent = {},
                onStatusBarStyle = {},
                onOpenAuthUrl = {},
                canvasContent = canvas,
            )
        }
        settleAndCapture(File(finalDir(base), "05_message_detail_sheet.png"), advanceMs = 900L)
    }

    @Test
    fun capture06AccountProfileSheet() {
        val base = screenshotDir() ?: return
        val snapshot = loadSnapshot(base, "snapshot_account_sheet.json")
        val canvas = loadCanvasComposable(base, "gpui_feed_dark.png")
        val actions = MutableSharedFlow<UiAction>()
        composeRule.setContent {
            NavigationShell(
                snapshot = snapshot,
                actions = actions,
                onEvent = {},
                onStatusBarStyle = {},
                onOpenAuthUrl = {},
                canvasContent = canvas,
            )
        }
        settleAndCapture(File(finalDir(base), "06_account_profile_sheet.png"), advanceMs = 900L)
    }

    @Test
    fun capture07ChatFeedLight() {
        val base = screenshotDir() ?: return
        val snapshot = loadSnapshot(base, "snapshot_feed_light.json")
        val canvas = loadCanvasComposable(base, "gpui_feed_light.png")
        val actions = MutableSharedFlow<UiAction>()
        composeRule.setContent {
            NavigationShell(
                snapshot = snapshot,
                actions = actions,
                onEvent = {},
                onStatusBarStyle = {},
                onOpenAuthUrl = {},
                canvasContent = canvas,
            )
        }
        settleAndCapture(File(finalDir(base), "07_chat_feed_light.png"))
    }

    @Test
    fun capture08LiveGeneralChat() {
        val base = screenshotDir() ?: return
        val snapshotFile = File(base, "snapshot_general_dark.json")
        val canvasFile = File(base, "gpui_general_dark.png")
        assumeTrue("No #General snapshot available", snapshotFile.exists() && canvasFile.exists())
        val snapshot = ColibriCodec.decodeSnapshot(snapshotFile.readText())
        val canvas = loadCanvasComposable(base, "gpui_general_dark.png")
        val actions = MutableSharedFlow<UiAction>()
        composeRule.setContent {
            NavigationShell(
                snapshot = snapshot,
                actions = actions,
                onEvent = {},
                onStatusBarStyle = {},
                onOpenAuthUrl = {},
                canvasContent = canvas,
            )
        }
        settleAndCapture(File(finalDir(base), "08_live_general_chat.png"))
    }

    @Test
    fun capture09RichComposerExpanded() {
        val base = screenshotDir() ?: return
        val snapshotFile = File(base, "snapshot_composer_expanded.json")
        val canvasFile = File(base, "gpui_general_dark.png")
        assumeTrue("No composer expanded snapshot available", snapshotFile.exists() && canvasFile.exists())
        val snapshot = ColibriCodec.decodeSnapshot(snapshotFile.readText())
        val canvas = loadCanvasComposable(base, "gpui_general_dark.png")
        val actions = MutableSharedFlow<UiAction>()
        composeRule.setContent {
            NavigationShell(
                snapshot = snapshot,
                actions = actions,
                onEvent = {},
                onStatusBarStyle = {},
                onOpenAuthUrl = {},
                initialComposerToolbarExpanded = true,
                initialComposerDraft = "Checking **inline** formatting with @",
                canvasContent = canvas,
            )
        }
        settleAndCapture(File(finalDir(base), "09_rich_composer_expanded.png"), advanceMs = 700L)
    }

    @Test
    fun capture10EditProfileSheet() {
        val base = screenshotDir() ?: return
        val snapshotFile = File(base, "snapshot_edit_profile_sheet.json")
        assumeTrue("No edit profile snapshot available", snapshotFile.exists())
        val snapshot = ColibriCodec.decodeSnapshot(snapshotFile.readText())
        val canvas = loadCanvasComposable(base, "gpui_feed_dark.png")
        val actions = MutableSharedFlow<UiAction>()
        composeRule.setContent {
            NavigationShell(
                snapshot = snapshot,
                actions = actions,
                onEvent = {},
                onStatusBarStyle = {},
                onOpenAuthUrl = {},
                canvasContent = canvas,
            )
        }
        settleAndCapture(File(finalDir(base), "10_edit_profile_sheet.png"), advanceMs = 900L)
    }

    @Test
    fun capture11LiveShowcaseImages() {
        val base = screenshotDir() ?: return
        val snapshotFile = File(base, "snapshot_showcase_dark.json")
        val canvasFile = File(base, "gpui_showcase_dark.png")
        assumeTrue("No #Showcase snapshot available", snapshotFile.exists() && canvasFile.exists())
        val snapshot = ColibriCodec.decodeSnapshot(snapshotFile.readText())
        val canvas = loadCanvasComposable(base, "gpui_showcase_dark.png")
        val actions = MutableSharedFlow<UiAction>()
        composeRule.setContent {
            NavigationShell(
                snapshot = snapshot,
                actions = actions,
                onEvent = {},
                onStatusBarStyle = {},
                onOpenAuthUrl = {},
                canvasContent = canvas,
            )
        }
        settleAndCapture(File(finalDir(base), "11_live_showcase_images.png"))
    }

    @Test
    fun capture12BluemojiPackSheet() {
        val base = screenshotDir() ?: return
        val snapshotFile = File(base, "snapshot_emoji_pack_sheet.json")
        val canvasFile = File(base, "gpui_showcase_dark.png")
        assumeTrue("No emoji pack snapshot available", snapshotFile.exists() && canvasFile.exists())
        val snapshot = ColibriCodec.decodeSnapshot(snapshotFile.readText())
        val canvas = loadCanvasComposable(base, "gpui_showcase_dark.png")
        val actions = MutableSharedFlow<UiAction>()
        composeRule.setContent {
            NavigationShell(
                snapshot = snapshot,
                actions = actions,
                onEvent = {},
                onStatusBarStyle = {},
                onOpenAuthUrl = {},
                canvasContent = canvas,
            )
        }
        settleAndCapture(File(finalDir(base), "12_bluemoji_pack_sheet.png"), advanceMs = 900L)
    }

    @Test
    fun capture13DiscordEmojiPicker() {
        val base = screenshotDir() ?: return
        val snapshotFile = File(base, "snapshot_general_dark.json")
        val drawerCanvasFile = File(base, "gpui_general_emoji_drawer.png")
        val canvasName = if (drawerCanvasFile.exists()) {
            "gpui_general_emoji_drawer.png"
        } else {
            "gpui_general_dark.png"
        }
        val canvasFile = File(base, canvasName)
        assumeTrue("No #General snapshot available", snapshotFile.exists() && canvasFile.exists())
        val snapshot = ColibriCodec.decodeSnapshot(snapshotFile.readText())
        val canvas = loadCanvasComposable(base, canvasName)
        val actions = MutableSharedFlow<UiAction>()
        composeRule.setContent {
            NavigationShell(
                snapshot = snapshot,
                actions = actions,
                onEvent = {},
                onStatusBarStyle = {},
                onOpenAuthUrl = {},
                initialComposerDraft = "so good 🔥 ",
                initialEmojiPickerOpen = true,
                canvasContent = canvas,
            )
        }
        settleAndCapture(File(finalDir(base), "13_discord_emoji_picker.png"), advanceMs = 900L)
    }
}
