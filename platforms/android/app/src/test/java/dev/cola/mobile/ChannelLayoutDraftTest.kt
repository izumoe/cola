package dev.cola.mobile

import kotlin.test.Test
import kotlin.test.assertEquals

class ChannelLayoutDraftTest {
    private val categories = listOf(
        SpaceCategoryModel(rkey = "cat-a", name = "Alpha", position = 0),
        SpaceCategoryModel(rkey = "cat-b", name = "Beta", position = 1),
    )
    private val channels = listOf(
        ChannelSummaryModel(id = "u1", spaceId = "s1", name = "lobby", topic = "", kind = ChannelKindModel.TEXT, categoryId = null, categoryOrder = -1, position = 0),
        ChannelSummaryModel(id = "a1", spaceId = "s1", name = "general", topic = "", kind = ChannelKindModel.TEXT, categoryId = "cat-a", categoryOrder = 0, position = 0),
        ChannelSummaryModel(id = "a2", spaceId = "s1", name = "dev", topic = "", kind = ChannelKindModel.TEXT, categoryId = "cat-a", categoryOrder = 0, position = 1),
        ChannelSummaryModel(id = "b1", spaceId = "s1", name = "voice", topic = "", kind = ChannelKindModel.VOICE, categoryId = "cat-b", categoryOrder = 1, position = 0),
    )

    @Test
    fun moveWithinCategory() {
        val rows = buildLayoutRows(categories, channels)
        // [Header(null), u1, Header(cat-a), a1, a2, Header(cat-b), b1]
        val moved = moveChannelLayoutRow(rows, from = 3, to = 4)
        val groups = layoutGroupsFromRows(moved)
        assertEquals(listOf("u1"), groups.first { it.categoryRkey == null }.channelIds)
        assertEquals(listOf("a2", "a1"), groups.first { it.categoryRkey == "cat-a" }.channelIds)
        assertEquals(listOf("b1"), groups.first { it.categoryRkey == "cat-b" }.channelIds)
    }

    @Test
    fun moveAcrossCategories() {
        val rows = buildLayoutRows(categories, channels)
        // Move a1 (index 3) to after Header(cat-b) (index 5 -> becomes index 5 after removal).
        val moved = moveChannelLayoutRow(rows, from = 3, to = 5)
        val groups = layoutGroupsFromRows(moved)
        assertEquals(listOf("a2"), groups.first { it.categoryRkey == "cat-a" }.channelIds)
        assertEquals(listOf("a1", "b1"), groups.first { it.categoryRkey == "cat-b" }.channelIds)
    }

    @Test
    fun moveIntoUncategorized() {
        val rows = buildLayoutRows(categories, channels)
        // Move a1 (index 3) into Uncategorized at index 1.
        val moved = moveChannelLayoutRow(rows, from = 3, to = 1)
        val groups = layoutGroupsFromRows(moved)
        assertEquals(listOf("a1", "u1"), groups.first { it.categoryRkey == null }.channelIds)
        assertEquals(listOf("a2"), groups.first { it.categoryRkey == "cat-a" }.channelIds)
    }

    @Test
    fun movingHeaderIsNoOp() {
        val rows = buildLayoutRows(categories, channels)
        assertEquals(rows, moveChannelLayoutRow(rows, from = 0, to = 3))
        assertEquals(rows, moveChannelLayoutRow(rows, from = 2, to = 4))
    }

    @Test
    fun clampsAboveUncategorizedHeaderToIndexOne() {
        val rows = buildLayoutRows(categories, channels)
        val moved = moveChannelLayoutRow(rows, from = 3, to = 0)
        assertEquals(LayoutRow.Header(null, "Uncategorized"), moved[0])
        assertEquals("a1", (moved[1] as LayoutRow.Channel).id)
    }

    @Test
    fun groupsFromRowsIncludesEmptyGroups() {
        val emptyCats = listOf(SpaceCategoryModel(rkey = "empty-cat", name = "Empty", position = 0))
        val rows = buildLayoutRows(emptyCats, emptyList())
        val groups = layoutGroupsFromRows(rows)
        assertEquals(2, groups.size)
        assertEquals(ChannelLayoutGroupModel(null, emptyList()), groups[0])
        assertEquals(ChannelLayoutGroupModel("empty-cat", emptyList()), groups[1])
    }
}
