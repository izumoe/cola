package dev.cola.mobile

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlin.test.assertTrue

class ColaBridgeContractTest {
    @Test
    fun hostEventEncodesRustSnakeCaseTags() {
        val kb = ColaCodec.encodeEvent(
            HostEvent.KeyboardInsetChanged(height = 296f, animationDurationMs = 240),
        )
        assertTrue(kb.contains("\"type\":\"keyboard_inset_changed\""))
        assertTrue(kb.contains("\"animation_duration_ms\":240"))

        val oauth = ColaCodec.encodeEvent(
            HostEvent.StartOAuthLogin(
                handle = "alice.bsky.social",
                appviewUrl = "https://api.colibri.social",
            ),
        )
        assertTrue(oauth.contains("\"type\":\"start_oauth_login\""))
        assertTrue(oauth.contains("\"appview_url\":\"https://api.colibri.social\""))

        val pwd = ColaCodec.encodeEvent(
            HostEvent.LoginWithAppPassword(
                identifier = "alice.bsky.social",
                appPassword = "xxxx-xxxx-xxxx-xxxx",
                pdsUrl = null,
                appviewUrl = "https://api.colibri.social",
            ),
        )
        assertTrue(pwd.contains("\"type\":\"login_with_app_password\""))
        assertTrue(pwd.contains("\"app_password\":\"xxxx-xxxx-xxxx-xxxx\""))

        val cb = ColaCodec.encodeEvent(
            HostEvent.AuthCallbackReceived(url = "social.colibri:/oauth/callback?code=1&state=2"),
        )
        assertTrue(cb.contains("\"type\":\"auth_callback_received\""))

        val reply = ColaCodec.encodeEvent(
            HostEvent.SheetActionTriggered(
                sheetId = "sheet-msg-1",
                action = SheetAction.ReplyToMessage(messageId = "tid-seed-0001"),
            ),
        )
        assertEquals(
            HostEvent.SheetActionTriggered(
                sheetId = "sheet-msg-1",
                action = SheetAction.ReplyToMessage(messageId = "tid-seed-0001"),
            ),
            ColaCodec.decodeEvent(reply),
        )
    }

    @Test
    fun composerAndProfileEventsAndActionsRoundTrip() {
        val events = listOf(
            HostEvent.ComposerDraftChanged(text = "hello @akira"),
            HostEvent.EditCleared,
            HostEvent.AttachmentAdded(
                localPath = "/tmp/shot.png",
                fileName = "shot.png",
                mimeType = "image/png",
            ),
            HostEvent.AttachmentRemoved(index = 0),
            HostEvent.OpenEditProfileSheet,
            HostEvent.SaveProfile(
                displayName = "Alice",
                description = "Building Colibri",
                pronouns = "she/her",
                syncBluesky = true,
                accentColor = "#5865F2",
                bannerColor = "#1E1F22",
                avatarLocalPath = "/tmp/avatar.png",
                clearAvatar = false,
                onlineState = "away",
                statusText = "Coffee",
                statusEmoji = "☕",
            ),
            HostEvent.SetOnlineStatus(
                onlineState = "dnd",
                statusText = "Focusing",
                statusEmoji = "🎧",
            ),
            HostEvent.SheetActionTriggered(
                sheetId = "s-msg",
                action = SheetAction.EditMessage(messageId = "m1"),
            ),
            HostEvent.SheetActionTriggered(
                sheetId = "s-msg",
                action = SheetAction.DeleteMessage(messageId = "m1"),
            ),
            HostEvent.SheetActionTriggered(
                sheetId = "s-msg",
                action = SheetAction.CopyMessageText(messageId = "m1"),
            ),
            HostEvent.SheetActionTriggered(
                sheetId = "s-acct",
                action = SheetAction.OpenEditProfile,
            ),
            HostEvent.ApplyChannelLayout(
                spaceId = "space-1",
                categoryOrder = listOf("cat-b", "cat-a"),
                groups = listOf(
                    ChannelLayoutGroupModel(categoryRkey = null, channelIds = listOf("ch-1")),
                    ChannelLayoutGroupModel(categoryRkey = "cat-b", channelIds = emptyList()),
                ),
            ),
        )

        for (event in events) {
            val encoded = ColaCodec.encodeEvent(event)
            val decoded = ColaCodec.decodeEvent(encoded)
            assertEquals(event, decoded, "Failed round-trip for $encoded")
        }
    }

    @Test
    fun bridgeUpdateDecodesAuthSpacesChannelsAccountSheetAndOpenAuthUrl() {
        val raw = """
            {
              "snapshot": {
                "version": 5,
                "scroll_to_bottom_seq": 2,
                "auth": {
                  "status": {"type": "signed_in"},
                  "did": "did:plc:alice",
                  "handle": "alice.bsky.social",
                  "display_name": "Alice",
                  "description": "ATProto tinkerer",
                  "pronouns": "she/her",
                  "accent_color": "#5865F2",
                  "banner_color": "#1E1F22",
                  "sync_bluesky": true,
                  "online_state": "away",
                  "status_text": "Coffee break",
                  "status_emoji": "☕",
                  "pds_url": "https://bsky.social",
                  "appview_url": "https://api.colibri.social",
                  "auth_method": "oauth",
                  "error": null
                },
                "spaces": [
                  {
                    "id": "did:plc:space1",
                    "name": "ATmosphere Builders",
                    "initials": "AB",
                    "accent_color": 5793266,
                    "member_count": 148
                  }
                ],
                "channels": [
                  {
                    "id": "did:plc:space1#general",
                    "space_id": "did:plc:space1",
                    "name": "general",
                    "topic": "Welcome",
                    "kind": "text",
                    "can_post": true
                  }
                ],
                "members": [
                  {
                    "did": "did:plc:akira",
                    "handle": "akira.bsky.social",
                    "display_name": "Akira",
                    "initials": "AK",
                    "avatar_color": 5793266,
                    "online_state": "online",
                    "is_bot": false
                  }
                ],
                "active_space_id": "did:plc:space1",
                "active_channel_id": "did:plc:space1#general",
                "space_name": "ATmosphere Builders",
                "channel_name": "general",
                "channel_topic": "Welcome",
                "unread_count": 0,
                "is_dark": true,
                "is_loading_messages": false,
                "feed_banner": null,
                "connection_status": "connected",
                "composer": {
                  "placeholder": "Message #general",
                  "enabled": true,
                  "reply_to": null,
                  "editing": {
                    "message_id": "m1",
                    "original_text": "orig"
                  },
                  "draft_text": "edited",
                  "draft_revision": 3,
                  "pending_attachments": [
                    {
                      "local_path": "/tmp/a.png",
                      "file_name": "a.png",
                      "mime_type": "image/png",
                      "is_image": true,
                      "byte_size": 1024
                    }
                  ],
                  "max_chars": 2048
                },
                "active_sheet": {
                  "id": "sheet-acct-1",
                  "detent": "medium",
                  "payload": {
                    "type": "account_profile",
                    "display_name": "Alice",
                    "handle": "alice.bsky.social",
                    "did": "did:plc:alice",
                    "description": "ATProto tinkerer",
                    "pronouns": "she/her",
                    "accent_color": "#5865F2",
                    "banner_color": "#1E1F22",
                    "sync_bluesky": true,
                    "online_state": "away",
                    "status_text": "Coffee break",
                    "status_emoji": "☕",
                    "can_edit": true,
                    "pds_url": "https://bsky.social",
                    "appview_url": "https://api.colibri.social",
                    "auth_method_label": "ATProto OAuth (DPoP + PKCE)"
                  }
                },
                "canvas_insets": {
                  "top": 108.0,
                  "bottom": 100.0,
                  "left": 0.0,
                  "right": 0.0,
                  "safe_top": 44.0,
                  "safe_bottom": 24.0,
                  "top_chrome_height": 64.0,
                  "composer_height": 76.0,
                  "keyboard_height": 0.0,
                  "keyboard_animation_ms": 0
                },
                "items": []
              },
              "actions": [
                {
                  "type": "open_auth_url",
                  "url": "https://bsky.social/oauth/authorize?request_uri=urn:1",
                  "callback_scheme": "social.colibri"
                },
                {
                  "type": "open_external_url",
                  "url": "https://colibri.social/docs"
                },
                {
                  "type": "copy_to_clipboard",
                  "text": "hello world"
                },
                {"type": "trigger_haptic", "kind": "selection"}
              ]
            }
        """.trimIndent()

        val update = ColaCodec.decodeUpdate(raw)
        assertEquals(4, update.actions.size)
        assertIs<UiAction.OpenAuthUrl>(update.actions[0])
        assertIs<UiAction.OpenExternalUrl>(update.actions[1])
        val copy = assertIs<UiAction.CopyToClipboard>(update.actions[2])
        assertEquals("hello world", copy.text)
        assertIs<UiAction.TriggerHaptic>(update.actions[3])

        val merged = SheetReconciler.nextSnapshotAfterUpdate(ViewSnapshot(version = 1), update)
        assertEquals(5L, merged.version)
        assertIs<AuthStatus.SignedIn>(merged.auth.status)
        assertEquals(AuthMethodLabel.OAUTH, merged.auth.authMethod)
        assertEquals("away", merged.auth.onlineState)
        assertEquals("she/her", merged.auth.pronouns)
        assertEquals(1, merged.spaces.size)
        assertEquals(1, merged.channels.size)
        assertEquals(1, merged.members.size)
        assertEquals("m1", merged.composer.editing?.messageId)
        assertEquals("edited", merged.composer.draftText)
        assertEquals(3L, merged.composer.draftRevision)
        assertEquals(1, merged.composer.pendingAttachments.size)
        val acct = assertIs<SheetPayload.AccountProfile>(merged.activeSheet?.payload)
        assertEquals("ATProto tinkerer", acct.description)
        assertTrue(acct.canEdit)

        val stale = BridgeUpdate(snapshot = ViewSnapshot(version = 2))
        assertEquals(5L, SheetReconciler.nextSnapshotAfterUpdate(merged, stale).version)
        assertNull(
            SheetReconciler.pendingSheetFromActions(
                listOf(
                    UiAction.PresentSheet(
                        id = "s1",
                        detent = SheetDetent.MEDIUM,
                        payload = merged.activeSheet!!.payload,
                    ),
                    UiAction.DismissSheet(id = "s1"),
                ),
            ),
        )
    }

    @Test
    fun editProfileAndMessageDetailPayloadsDecode() {
        val editRaw = """
            {
              "snapshot": {
                "version": 8,
                "active_sheet": {
                  "id": "sheet-edit-1",
                  "detent": "large",
                  "payload": {
                    "type": "edit_profile",
                    "display_name": "Alice",
                    "handle": "alice.bsky.social",
                    "description": "Bio",
                    "pronouns": "she/her",
                    "accent_color": "#5865F2",
                    "banner_color": "#1E1F22",
                    "sync_bluesky": true,
                    "online_state": "online",
                    "status_text": "Hi",
                    "status_emoji": "👋",
                    "is_saving": false,
                    "error": null
                  }
                }
              },
              "actions": []
            }
        """.trimIndent()
        val edit = assertIs<SheetPayload.EditProfile>(
            ColaCodec.decodeUpdate(editRaw).snapshot?.activeSheet?.payload,
        )
        assertEquals("alice.bsky.social", edit.handle)
        assertEquals("#5865F2", edit.accentColor)
        assertTrue(edit.syncBluesky)

        val msgRaw = """
            {
              "snapshot": {
                "version": 9,
                "active_sheet": {
                  "id": "sheet-msg-2",
                  "detent": "medium",
                  "payload": {
                    "type": "message_detail",
                    "message_id": "m2",
                    "author_name": "Alice",
                    "author_handle": "alice.bsky.social",
                    "timestamp": "12:00",
                    "body": "updated text",
                    "thread_reply_count": 0,
                    "reactions": [{"emoji": "🔥", "count": 1, "reacted_by_me": true}],
                    "is_mine": true,
                    "edited": true
                  }
                }
              },
              "actions": []
            }
        """.trimIndent()
        val msg = assertIs<SheetPayload.MessageDetail>(
            ColaCodec.decodeUpdate(msgRaw).snapshot?.activeSheet?.payload,
        )
        assertTrue(msg.isMine)
        assertTrue(msg.edited)
    }

    @Test
    fun bluemojiModelsPackSheetAndEventsRoundTrip() {
        val events = listOf(
            HostEvent.OpenEmojiPackSheet(
                ownerDid = "did:plc:hhi5ppq45rmexzxcld2f2vzx",
                packRkey = "3n5kkurvgfs2c",
            ),
            HostEvent.SheetActionTriggered(
                sheetId = "sheet-emoji-pack-1",
                action = SheetAction.ToggleFollowEmojiPack(
                    packUri = "at://did:plc:hhi5ppq45rmexzxcld2f2vzx/blue.moji.packs.pack/3n5kkurvgfs2c",
                ),
            ),
            HostEvent.SheetActionTriggered(
                sheetId = "sheet-emoji-pack-1",
                action = SheetAction.InsertEmojiIntoComposer(
                    shortcode = ":neocat_cofe:",
                ),
            ),
            HostEvent.SheetActionTriggered(
                sheetId = "sheet-emoji-pack-1",
                action = SheetAction.OpenExternalUrl(
                    url = "https://colibri.social/emoji/did:plc:hhi5ppq45rmexzxcld2f2vzx/3n5kkurvgfs2c",
                ),
            ),
        )
        for (ev in events) {
            val encoded = ColaCodec.encodeEvent(ev)
            assertEquals(ev, ColaCodec.decodeEvent(encoded), "Failed round-trip for $encoded")
        }

        val raw = """
            {
              "snapshot": {
                "version": 12,
                "custom_emojis": [
                  {
                    "uri": "at://did:plc:em/blue.moji.collection.item/neocat_cofe",
                    "cid": "bafycofe",
                    "name": "neocat_cofe",
                    "shortcode": ":neocat_cofe:",
                    "image_url": "https://api.colibri.social/xrpc/social.colibri.beta.blob.get?did=did%3Aplc%3Aem&cid=bafycofe",
                    "image_local_path": "/tmp/neocat_cofe.webp",
                    "pack_name": "neocat",
                    "animated": false
                  }
                ],
                "emoji_packs": [
                  {
                    "id": "at://did:plc:hhi5ppq45rmexzxcld2f2vzx/blue.moji.packs.pack/3n5kkurvgfs2c",
                    "owner_did": "did:plc:hhi5ppq45rmexzxcld2f2vzx",
                    "pack_rkey": "3n5kkurvgfs2c",
                    "name": "Neocats",
                    "description": "Cute cats",
                    "kind": "followed",
                    "is_followed": true,
                    "icon_url": "https://api.colibri.social/xrpc/social.colibri.beta.blob.get?did=did%3Aplc%3Aem&cid=bafycofe",
                    "emojis": [
                      {
                        "uri": "at://did:plc:em/blue.moji.collection.item/neocat_cofe",
                        "name": "neocat_cofe",
                        "shortcode": ":neocat_cofe:"
                      }
                    ]
                  }
                ],
                "items": [
                  {
                    "id": "m9",
                    "author": {
                      "display_name": "Lou",
                      "handle": "lou.bsky.social",
                      "initials": "LO",
                      "avatar_color": 5793266
                    },
                    "timestamp": "12:05",
                    "body": ":neocat_cofe:",
                    "rich_spans": [
                      {
                        "byte_start": 0,
                        "byte_end": 13,
                        "custom_emoji_uri": "at://did:plc:em/blue.moji.collection.item/neocat_cofe",
                        "custom_emoji_url": "https://api.colibri.social/xrpc/social.colibri.beta.blob.get?did=did%3Aplc%3Aem&cid=bafycofe",
                        "custom_emoji_name": "neocat_cofe"
                      }
                    ],
                    "reactions": [
                      {
                        "emoji": ":neocat_cofe:",
                        "count": 3,
                        "reacted_by_me": true,
                        "custom_emoji_uri": "at://did:plc:em/blue.moji.collection.item/neocat_cofe",
                        "custom_emoji_url": "https://api.colibri.social/xrpc/social.colibri.beta.blob.get?did=did%3Aplc%3Aem&cid=bafycofe",
                        "custom_emoji_local_path": "/tmp/neocat_cofe.webp"
                      }
                    ],
                    "thread_reply_count": 0,
                    "is_mine": false
                  }
                ],
                "active_sheet": {
                  "id": "sheet-emoji-pack-1",
                  "detent": "large",
                  "payload": {
                    "type": "emoji_pack",
                    "pack_uri": "at://did:plc:hhi5ppq45rmexzxcld2f2vzx/blue.moji.packs.pack/3n5kkurvgfs2c",
                    "owner_did": "did:plc:hhi5ppq45rmexzxcld2f2vzx",
                    "name": "neocat",
                    "description": "Cute cats",
                    "emojis": [
                      {
                        "uri": "at://did:plc:hhi5ppq45rmexzxcld2f2vzx/blue.moji.collection.item/neocat_cofe",
                        "name": "neocat_cofe",
                        "shortcode": ":neocat_cofe:"
                      }
                    ],
                    "focused_emoji": {
                      "uri": "at://did:plc:hhi5ppq45rmexzxcld2f2vzx/blue.moji.collection.item/neocat_cofe",
                      "name": "neocat_cofe",
                      "shortcode": ":neocat_cofe:"
                    },
                    "is_followed": true,
                    "is_loading": false,
                    "is_updating": false,
                    "error": null,
                    "web_url": "https://colibri.social/emoji/did:plc:hhi5ppq45rmexzxcld2f2vzx/3n5kkurvgfs2c"
                  }
                }
              },
              "actions": []
            }
        """.trimIndent()

        val snap = ColaCodec.decodeUpdate(raw).snapshot!!
        assertEquals(1, snap.customEmojis.size)
        assertEquals(":neocat_cofe:", snap.customEmojis[0].shortcode)
        assertEquals(1, snap.emojiPacks.size)
        assertEquals(EmojiPackKindModel.FOLLOWED, snap.emojiPacks[0].kind)
        assertEquals("3n5kkurvgfs2c", snap.emojiPacks[0].packRkey)
        assertEquals("neocat_cofe", snap.items[0].richSpans[0].customEmojiName)
        assertEquals("/tmp/neocat_cofe.webp", snap.items[0].reactions[0].customEmojiLocalPath)
        val pack = assertIs<SheetPayload.EmojiPack>(snap.activeSheet?.payload)
        assertEquals("neocat", pack.name)
        assertEquals(":neocat_cofe:", pack.focusedEmoji?.shortcode)
        assertTrue(pack.isFollowed)
        assertEquals(1, pack.emojis.size)
    }
}
