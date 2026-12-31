package dev.cola.mobile

import android.annotation.SuppressLint
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.ViewConfiguration
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.viewinterop.AndroidView
import kotlin.math.abs

/**
 * Full-bleed embedded GPUI rendering surface backed by Vulkan/GL via `gpui-mobile`.
 *
 * Touch events are forwarded directly to Rust so GPUI remains the single scroll owner.
 * `surfaceDestroyed` blocks synchronously inside `ColaBridge.surfaceDestroyed()` so the
 * render thread releases `ANativeWindow` before Android destroys the underlying buffer.
 *
 * A deliberate rightward swipe that is not already locked to vertical scrolling cancels
 * the in-flight GPUI gesture and invokes [onOpenDrawer].
 */
@SuppressLint("ClickableViewAccessibility")
@Composable
fun GPUIHostView(
    modifier: Modifier = Modifier,
    onOpenDrawer: () -> Unit = {},
) {
    val currentOnOpenDrawer by rememberUpdatedState(onOpenDrawer)
    AndroidView(
        modifier = modifier,
        factory = { context ->
            SurfaceView(context).apply {
                val density = context.resources.displayMetrics.density
                val touchSlop = ViewConfiguration.get(context).scaledTouchSlop.toFloat()
                val drawerTriggerPx = 64f * density
                var downX = 0f
                var downY = 0f
                var lockedVertical = false
                var triggeredDrawer = false

                holder.addCallback(
                    object : SurfaceHolder.Callback {
                        override fun surfaceCreated(holder: SurfaceHolder) {
                            ColaBridge.surfaceCreated(holder.surface, density)
                        }

                        override fun surfaceChanged(
                            holder: SurfaceHolder,
                            format: Int,
                            width: Int,
                            height: Int,
                        ) {
                            ColaBridge.surfaceChanged(holder.surface, density)
                        }

                        override fun surfaceDestroyed(holder: SurfaceHolder) {
                            ColaBridge.surfaceDestroyed()
                        }
                    },
                )
                setOnTouchListener { view, event ->
                    when (event.actionMasked) {
                        MotionEvent.ACTION_DOWN -> {
                            view.parent?.requestDisallowInterceptTouchEvent(true)
                            downX = event.x
                            downY = event.y
                            lockedVertical = false
                            triggeredDrawer = false
                            ColaBridge.onTouchEvent(event)
                        }
                        MotionEvent.ACTION_MOVE -> {
                            if (triggeredDrawer) {
                                return@setOnTouchListener true
                            }
                            if (event.pointerCount == 1 && !lockedVertical) {
                                val dx = event.x - downX
                                val dy = event.y - downY
                                if (abs(dy) > touchSlop && abs(dy) >= abs(dx)) {
                                    lockedVertical = true
                                } else if (dx > drawerTriggerPx && dx > abs(dy) * 2.0f) {
                                    triggeredDrawer = true
                                    val cancel = MotionEvent.obtain(event)
                                    cancel.action = MotionEvent.ACTION_CANCEL
                                    ColaBridge.onTouchEvent(cancel)
                                    cancel.recycle()
                                    view.parent?.requestDisallowInterceptTouchEvent(false)
                                    currentOnOpenDrawer()
                                    return@setOnTouchListener true
                                }
                            }
                            ColaBridge.onTouchEvent(event)
                        }
                        MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                            view.parent?.requestDisallowInterceptTouchEvent(false)
                            if (!triggeredDrawer) {
                                ColaBridge.onTouchEvent(event)
                            }
                            lockedVertical = false
                            triggeredDrawer = false
                        }
                        else -> ColaBridge.onTouchEvent(event)
                    }
                    true
                }
            }
        },
    )
}
