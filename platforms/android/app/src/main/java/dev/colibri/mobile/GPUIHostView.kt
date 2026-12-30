package dev.colibri.mobile

import android.annotation.SuppressLint
import android.view.SurfaceHolder
import android.view.SurfaceView
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.viewinterop.AndroidView

/**
 * Full-bleed embedded GPUI rendering surface backed by Vulkan/GL via `gpui-mobile`.
 *
 * Touch events are forwarded directly to Rust so GPUI remains the single scroll owner.
 * `surfaceDestroyed` blocks synchronously inside `ColibriBridge.surfaceDestroyed()` so the
 * render thread releases `ANativeWindow` before Android destroys the underlying buffer.
 */
@SuppressLint("ClickableViewAccessibility")
@Composable
fun GPUIHostView(modifier: Modifier = Modifier) {
    AndroidView(
        modifier = modifier,
        factory = { context ->
            SurfaceView(context).apply {
                val density = context.resources.displayMetrics.density
                holder.addCallback(
                    object : SurfaceHolder.Callback {
                        override fun surfaceCreated(holder: SurfaceHolder) {
                            ColibriBridge.surfaceCreated(holder.surface, density)
                        }

                        override fun surfaceChanged(
                            holder: SurfaceHolder,
                            format: Int,
                            width: Int,
                            height: Int,
                        ) {
                            ColibriBridge.surfaceChanged(holder.surface, density)
                        }

                        override fun surfaceDestroyed(holder: SurfaceHolder) {
                            ColibriBridge.surfaceDestroyed()
                        }
                    },
                )
                setOnTouchListener { _, event ->
                    ColibriBridge.onTouchEvent(event)
                }
            }
        },
    )
}
