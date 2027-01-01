package dev.cola.mobile

import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex

/**
 * Plain non-lazy reorderable column with drag-handle gestures and threshold-based swapping.
 * Intended for small admin lists; does not auto-scroll while dragging.
 */
@Composable
fun <T> ReorderableColumn(
    items: List<T>,
    key: (T) -> Any,
    canDrag: (T) -> Boolean,
    onMove: (from: Int, to: Int) -> Unit,
    modifier: Modifier = Modifier,
    itemContent: @Composable (item: T, isDragging: Boolean, handleModifier: Modifier) -> Unit,
) {
    val heights = remember { mutableStateMapOf<Any, Int>() }
    var draggingKey by remember { mutableStateOf<Any?>(null) }
    var dragOffsetY by remember { mutableFloatStateOf(0f) }

    val currentItems by rememberUpdatedState(items)
    val currentOnMove by rememberUpdatedState(onMove)

    Column(modifier = modifier.fillMaxWidth()) {
        items.forEach { item ->
            val itemKey = key(item)
            val isDragging = draggingKey == itemKey
            val draggable = canDrag(item)

            val handleModifier = if (draggable) {
                Modifier.pointerInput(itemKey) {
                    detectDragGestures(
                        onDragStart = {
                            draggingKey = itemKey
                            dragOffsetY = 0f
                        },
                        onDragEnd = {
                            draggingKey = null
                            dragOffsetY = 0f
                        },
                        onDragCancel = {
                            draggingKey = null
                            dragOffsetY = 0f
                        },
                        onDrag = { change, dragAmount ->
                            change.consume()
                            if (draggingKey != itemKey) return@detectDragGestures
                            dragOffsetY += dragAmount.y

                            var idx = currentItems.indexOfFirst { key(it) == itemKey }
                            if (idx < 0) return@detectDragGestures

                            // Swap downward while dragged past half of the next item.
                            while (idx < currentItems.lastIndex) {
                                val nextKey = key(currentItems[idx + 1])
                                val nextHeight = (heights[nextKey] ?: 0).toFloat()
                                if (nextHeight <= 0f || dragOffsetY <= nextHeight / 2f) break
                                currentOnMove(idx, idx + 1)
                                dragOffsetY -= nextHeight
                                idx += 1
                            }

                            // Swap upward while dragged past half of the previous draggable item
                            // (or past a non-draggable header so channels can cross categories).
                            while (idx > 0) {
                                val prevItem = currentItems[idx - 1]
                                if (idx == 1 && !canDrag(prevItem)) break
                                val prevKey = key(prevItem)
                                val prevHeight = (heights[prevKey] ?: 0).toFloat()
                                if (prevHeight <= 0f || -dragOffsetY <= prevHeight / 2f) break
                                currentOnMove(idx, idx - 1)
                                dragOffsetY += prevHeight
                                idx -= 1
                            }
                        },
                    )
                }
            } else {
                Modifier
            }

            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .zIndex(if (isDragging) 1f else 0f)
                    .onGloballyPositioned { coords ->
                        heights[itemKey] = coords.size.height
                    }
                    .graphicsLayer {
                        if (isDragging) {
                            translationY = dragOffsetY
                            shadowElevation = 8.dp.toPx()
                        }
                    },
            ) {
                itemContent(item, isDragging, handleModifier)
            }
        }
    }
}
