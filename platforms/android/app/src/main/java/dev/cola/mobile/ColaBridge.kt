package dev.cola.mobile

import android.app.Activity
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.MotionEvent
import android.view.Surface
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.serialization.json.Json

/** Pure JSON codec isolated from JNI so JVM unit tests run without libcola_ffi.so. */
object ColaCodec {
    val json: Json = Json {
        ignoreUnknownKeys = true
        classDiscriminator = "type"
        encodeDefaults = true
        explicitNulls = false
    }

    fun encodeEvent(event: HostEvent): String = json.encodeToString(HostEvent.serializer(), event)

    fun decodeUpdate(raw: String): BridgeUpdate =
        json.decodeFromString(BridgeUpdate.serializer(), raw)

    fun decodeSnapshot(raw: String): ViewSnapshot =
        json.decodeFromString(ViewSnapshot.serializer(), raw)

    fun decodeEvent(raw: String): HostEvent =
        json.decodeFromString(HostEvent.serializer(), raw)
}

/** Pure sheet-state reconciliation helper used by both ColaBridge and JVM tests. */
object SheetReconciler {
    fun nextSnapshotAfterUpdate(current: ViewSnapshot, update: BridgeUpdate): ViewSnapshot {
        val incoming = update.snapshot ?: return current
        return if (incoming.version >= current.version) incoming else current
    }

    fun pendingSheetFromActions(actions: List<UiAction>): ActiveSheetSnapshot? {
        var result: ActiveSheetSnapshot? = null
        for (action in actions) {
            when (action) {
                is UiAction.PresentSheet -> result = ActiveSheetSnapshot(
                    id = action.id,
                    detent = action.detent,
                    payload = action.payload,
                )
                is UiAction.DismissSheet -> if (result?.id == action.id) {
                    result = null
                }
                else -> Unit
            }
        }
        return result
    }
}

/**
 * Thin JNI bridge to `libcola_ffi.so`.
 *
 * Rust may call [onNativeStateChanged] from any thread; updates are marshaled onto the
 * Android main looper before updating Compose [snapshot] or emitting [actions].
 */
object ColaBridge {
    private const val TAG = "ColaBridge"
    private val mainHandler = Handler(Looper.getMainLooper())
    private val drainPending = java.util.concurrent.atomic.AtomicBoolean(false)
    private val drainExecutor = java.util.concurrent.Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, "cola-bridge-drain").apply { isDaemon = true }
    }
    private val _snapshot = MutableStateFlow(ViewSnapshot())
    val snapshot: StateFlow<ViewSnapshot> = _snapshot.asStateFlow()

    private val _actions = MutableSharedFlow<UiAction>(extraBufferCapacity = 32)
    val actions: SharedFlow<UiAction> = _actions.asSharedFlow()

    private var initialized = false

    init {
        System.loadLibrary("cola_ffi")
    }

    @JvmStatic
    private external fun nativeInitHost(activity: Activity, bridge: ColaBridge, dataDir: String)

    @JvmStatic
    private external fun nativeSurfaceCreated(surface: Surface, scale: Float)

    @JvmStatic
    private external fun nativeSurfaceChanged(surface: Surface, scale: Float)

    @JvmStatic
    private external fun nativeSurfaceDestroyed()

    @JvmStatic
    private external fun nativeOnResume()

    @JvmStatic
    private external fun nativeOnPause()

    @JvmStatic
    private external fun nativeOnTouchEvent(
        action: Int,
        actionIndex: Int,
        pointerIds: IntArray,
        xs: FloatArray,
        ys: FloatArray,
    ): Boolean

    @JvmStatic
    private external fun nativeOnKeyEvent(keyCode: Int, action: Int, metaState: Int)

    @JvmStatic
    private external fun nativeDispatchHostEvent(eventJson: String): String

    @JvmStatic
    private external fun nativeDrainBridgeUpdate(lastSeenVersion: Long): String

    @JvmStatic
    private external fun nativeGetSnapshot(): String

    fun initHost(activity: Activity, dataDir: String) {
        ensureNotoEmojiAssetExtracted(activity, dataDir)
        nativeInitHost(activity, this, dataDir)
        initialized = true
        val initial = runCatching {
            ColaCodec.decodeSnapshot(nativeGetSnapshot())
        }.onFailure { err ->
            Log.e(TAG, "Failed to decode initial snapshot", err)
        }.getOrNull()
        if (initial != null) {
            _snapshot.value = initial
        }
    }

    private fun ensureNotoEmojiAssetExtracted(activity: Activity, dataDir: String) {
        if (dataDir.isBlank()) return
        try {
            val outFile = java.io.File(dataDir, "fonts/NotoColorEmoji.ttf")
            if (outFile.exists() && outFile.length() > 0L) return
            outFile.parentFile?.mkdirs()
            activity.assets.open("fonts/NotoColorEmoji.ttf").use { input ->
                outFile.outputStream().use { output ->
                    input.copyTo(output)
                }
            }
        } catch (_: java.io.IOException) {
            // Optional asset in JVM/Robolectric test environments.
        }
    }

    fun surfaceCreated(surface: Surface, scale: Float) {
        nativeSurfaceCreated(surface, scale)
    }

    fun surfaceChanged(surface: Surface, scale: Float) {
        nativeSurfaceChanged(surface, scale)
    }

    /** Blocks until the GPUI render thread releases the outgoing `ANativeWindow`. */
    fun surfaceDestroyed() {
        nativeSurfaceDestroyed()
    }

    fun onResume() {
        nativeOnResume()
    }

    fun onPause() {
        nativeOnPause()
    }

    fun onTouchEvent(event: MotionEvent): Boolean {
        val count = event.pointerCount
        val ids = IntArray(count)
        val xs = FloatArray(count)
        val ys = FloatArray(count)
        for (i in 0 until count) {
            ids[i] = event.getPointerId(i)
            xs[i] = event.getX(i)
            ys[i] = event.getY(i)
        }
        return nativeOnTouchEvent(event.actionMasked, event.actionIndex, ids, xs, ys)
    }

    fun onKeyEvent(keyCode: Int, action: Int, metaState: Int) {
        nativeOnKeyEvent(keyCode, action, metaState)
    }

    fun dispatch(event: HostEvent) {
        val encoded = ColaCodec.encodeEvent(event)
        val raw = nativeDispatchHostEvent(encoded)
        val update = runCatching {
            ColaCodec.decodeUpdate(raw)
        }.onFailure { err ->
            Log.e(TAG, "Failed to decode dispatch update", err)
        }.getOrNull() ?: return
        applyUpdateOnMain(update)
    }

    fun drainUpdates() {
        val raw = nativeDrainBridgeUpdate(_snapshot.value.version)
        val update = runCatching {
            ColaCodec.decodeUpdate(raw)
        }.onFailure { err ->
            Log.e(TAG, "Failed to decode drained update", err)
        }.getOrNull() ?: return
        applyUpdateOnMain(update)
    }

    private fun applyUpdateOnMain(update: BridgeUpdate) {
        val next = SheetReconciler.nextSnapshotAfterUpdate(_snapshot.value, update)
        if (next != _snapshot.value) {
            _snapshot.value = next
        }
        for (action in update.actions) {
            _actions.tryEmit(action)
        }
    }

    /** Called by Rust from any thread whenever GPUI or streaming emits host updates. */
    @Suppress("unused")
    fun onNativeStateChanged() {
        if (!drainPending.compareAndSet(false, true)) return
        drainExecutor.execute {
            drainPending.set(false)
            val raw = nativeDrainBridgeUpdate(_snapshot.value.version)
            val update = runCatching {
                ColaCodec.decodeUpdate(raw)
            }.onFailure { err ->
                Log.e(TAG, "Failed to decode drained update", err)
            }.getOrNull() ?: return@execute
            mainHandler.post { applyUpdateOnMain(update) }
        }
    }
}
