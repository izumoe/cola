package dev.cola.mobile

sealed interface LayoutRow {
    val stableKey: String

    data class Header(
        val categoryRkey: String?,
        val name: String,
    ) : LayoutRow {
        override val stableKey: String get() = "hdr:${categoryRkey ?: "_uncat"}"
    }

    data class Channel(
        val id: String,
        val name: String,
        val isVoice: Boolean,
    ) : LayoutRow {
        override val stableKey: String get() = "ch:$id"
    }
}

fun buildLayoutRows(
    categories: List<SpaceCategoryModel>,
    channels: List<ChannelSummaryModel>,
): List<LayoutRow> {
    val validIds = categories.map { it.rkey }.toSet()
    val rows = mutableListOf<LayoutRow>()
    rows.add(LayoutRow.Header(categoryRkey = null, name = "Uncategorized"))
    channels
        .filter { it.categoryId.isNullOrEmpty() || it.categoryId !in validIds }
        .forEach { ch ->
            rows.add(
                LayoutRow.Channel(
                    id = ch.id,
                    name = ch.name,
                    isVoice = ch.kind == ChannelKindModel.VOICE,
                ),
            )
        }
    categories.forEach { cat ->
        rows.add(LayoutRow.Header(categoryRkey = cat.rkey, name = cat.name))
        channels
            .filter { it.categoryId == cat.rkey }
            .forEach { ch ->
                rows.add(
                    LayoutRow.Channel(
                        id = ch.id,
                        name = ch.name,
                        isVoice = ch.kind == ChannelKindModel.VOICE,
                    ),
                )
            }
    }
    return rows
}

/**
 * Moves a channel row using remove-then-insert semantics (after removing the item at [from],
 * it is inserted at the clamped [to] index). Headers cannot be moved, and channels are clamped
 * to index >= 1 so they always remain below the leading Uncategorized header.
 */
fun moveChannelLayoutRow(
    rows: List<LayoutRow>,
    from: Int,
    to: Int,
): List<LayoutRow> {
    if (from !in rows.indices) return rows
    val moving = rows[from]
    if (moving !is LayoutRow.Channel) return rows
    val target = to.coerceIn(1, rows.lastIndex)
    if (target == from) return rows
    val mutable = rows.toMutableList()
    mutable.removeAt(from)
    mutable.add(target.coerceIn(1, mutable.size), moving)
    return mutable
}

fun <T> moveListItem(
    items: List<T>,
    from: Int,
    to: Int,
): List<T> {
    if (from !in items.indices) return items
    val target = to.coerceIn(0, items.lastIndex)
    if (target == from) return items
    val mutable = items.toMutableList()
    val moving = mutable.removeAt(from)
    mutable.add(target, moving)
    return mutable
}

fun layoutGroupsFromRows(rows: List<LayoutRow>): List<ChannelLayoutGroupModel> {
    val result = mutableListOf<ChannelLayoutGroupModel>()
    var currentCategory: String? = null
    var currentIds = mutableListOf<String>()
    var hasHeader = false

    fun flush() {
        if (hasHeader) {
            result.add(
                ChannelLayoutGroupModel(
                    categoryRkey = currentCategory,
                    channelIds = currentIds.toList(),
                ),
            )
        }
    }

    for (row in rows) {
        when (row) {
            is LayoutRow.Header -> {
                flush()
                hasHeader = true
                currentCategory = row.categoryRkey
                currentIds = mutableListOf()
            }
            is LayoutRow.Channel -> {
                if (!hasHeader) {
                    hasHeader = true
                    currentCategory = null
                    currentIds = mutableListOf()
                }
                currentIds.add(row.id)
            }
        }
    }
    flush()
    return result
}
