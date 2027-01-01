    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn inset_math_uses_safe_area_max_keyboard_and_chrome_heights() {
        let store = ColaStore::new_demo();
        let initial = store.snapshot();
        assert_eq!(initial.items.len(), 36);
        assert_eq!(initial.spaces.len(), 2);

        store.dispatch_host_event(HostEvent::SafeAreaChanged {
            top: 44.0,
            bottom: 34.0,
            left: 0.0,
            right: 0.0,
        });
        store.dispatch_host_event(HostEvent::TopChromeHeightChanged { height: 60.0 });
        store.dispatch_host_event(HostEvent::ComposerHeightChanged { height: 80.0 });

        let s1 = store.snapshot();
        assert!((s1.canvas_insets.top - 104.0).abs() < 0.01);
        assert!((s1.canvas_insets.bottom - 114.0).abs() < 0.01);

        let seq_before = s1.scroll_to_bottom_seq;
        store.dispatch_host_event(HostEvent::KeyboardInsetChanged {
            height: 300.0,
            animation_duration_ms: 250,
        });
        let s2 = store.snapshot();
        assert!((s2.canvas_insets.bottom - 380.0).abs() < 0.01);
        assert_eq!(s2.canvas_insets.keyboard_animation_ms, 250);
        assert!(s2.scroll_to_bottom_seq > seq_before);
    }

    #[test]
    fn sheet_present_swipe_dismiss_and_stale_dismiss_reconcile() {
        let store = ColaStore::new_demo();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_cb = Arc::clone(&hits);
        store.set_host_notifier(Arc::new(move || {
            hits_cb.fetch_add(1, Ordering::SeqCst);
        }));

        let first_id = store.snapshot().items[0].id.clone();
        store.dispatch_canvas_intent(CanvasIntent::TapMessage {
            message_id: first_id.clone(),
        });
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        let update = store.drain_bridge_update(1);
        let sheet_id = match update.actions.as_slice() {
            [UiAction::TriggerHaptic {
                kind: HapticKind::MediumImpact,
            }, UiAction::PresentSheet { id, payload, .. }] => {
                assert!(matches!(payload, SheetPayload::MessageDetail { .. }));
                id.clone()
            }
            other => panic!("unexpected actions: {other:?}"),
        };

        let v_before = store.snapshot().version;
        let stale = store.dispatch_host_event(HostEvent::SheetDismissed {
            id: "sheet-stale".into(),
        });
        assert!(stale.snapshot.is_none());
        assert_eq!(store.snapshot().version, v_before);

        let dismissed = store.dispatch_host_event(HostEvent::SheetDismissed { id: sheet_id });
        assert!(dismissed.snapshot.is_some());
        assert!(store.snapshot().active_sheet.is_none());
    }

    #[test]
    fn auth_sign_out_enter_demo_and_space_channel_switching_work() {
        let store = ColaStore::new_with_store(Arc::new(InMemoryStore::new()));
        assert_eq!(store.snapshot().auth.status, AuthStatus::SignedOut);
        assert!(!store.snapshot().composer.enabled);

        store.dispatch_host_event(HostEvent::EnterDemoMode);
        assert_eq!(store.snapshot().auth.status, AuthStatus::Demo);
        assert_eq!(store.snapshot().spaces.len(), 2);
        assert_eq!(store.snapshot().channel_name, "general");

        store.dispatch_host_event(HostEvent::ChannelSelected {
            space_id: "space-atmosphere".into(),
            channel_id: "chan-atproto".into(),
        });
        assert_eq!(store.snapshot().channel_name, "atproto");
        assert_eq!(store.snapshot().items.len(), 3);

        store.dispatch_host_event(HostEvent::SpaceSelected {
            space_id: "space-design".into(),
        });
        assert_eq!(store.snapshot().space_name, "Cola Craft");
        assert_eq!(store.snapshot().channel_name, "design");

        store.dispatch_host_event(HostEvent::OpenAccountSheet);
        assert!(matches!(
            store.snapshot().active_sheet.as_ref().map(|s| &s.payload),
            Some(SheetPayload::AccountProfile { .. })
        ));

        store.dispatch_host_event(HostEvent::SignOut);
        assert_eq!(store.snapshot().auth.status, AuthStatus::SignedOut);
        assert!(store.snapshot().spaces.is_empty());
        assert!(store.snapshot().active_sheet.is_none());
    }

    #[test]
    fn reply_composer_submit_reaction_and_stream_simulation_work() {
        let store = ColaStore::new_demo();
        let target_id = store.snapshot().items[0].id.clone();

        store.dispatch_canvas_intent(CanvasIntent::TapMessage {
            message_id: target_id.clone(),
        });
        let sheet_id = store.snapshot().active_sheet.as_ref().unwrap().id.clone();
        let _ = store.drain_bridge_update(0);

        let reply_update = store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id,
            action: SheetAction::ReplyToMessage {
                message_id: target_id.clone(),
            },
        });
        assert!(reply_update
            .actions
            .iter()
            .any(|a| matches!(a, UiAction::DismissSheet { .. })));

        let before_count = store.snapshot().items.len();
        store.dispatch_host_event(HostEvent::ComposerSubmitted {
            text: "  Replying from native dock  ".into(),
        });
        let after = store.snapshot();
        assert_eq!(after.items.len(), before_count + 1);
        assert_eq!(after.items.last().unwrap().body, "Replying from native dock");

        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: "sheet-any".into(),
            action: SheetAction::SimulateIncomingMessage,
        });
        assert_eq!(store.snapshot().items.len(), before_count + 2);
    }

    #[test]
    fn theme_changed_emits_matching_status_bar_style() {
        let store = ColaStore::new_demo();
        let light = store.dispatch_host_event(HostEvent::ThemeChanged {
            is_dark: false,
            palette: None,
        });
        assert_eq!(
            light.actions,
            vec![UiAction::SetStatusBarStyle {
                style: StatusBarStyle::DarkContent
            }]
        );
        let sample_palette = DynamicPaletteModel {
            canvas_bg: 0x101418,
            embed_bg: 0x181C20,
            chip_bg: 0x22262A,
            text_primary: 0xE2E2E6,
            text_secondary: 0xC6C6CA,
            text_muted: 0x8E9199,
            accent: 0x8AB4F8,
            link: 0x7FCFFF,
            mention_text: 0xA8C7FA,
        };
        let dark = store.dispatch_host_event(HostEvent::ThemeChanged {
            is_dark: true,
            palette: Some(sample_palette.clone()),
        });
        assert_eq!(
            dark.actions,
            vec![UiAction::SetStatusBarStyle {
                style: StatusBarStyle::LightContent
            }]
        );
        assert_eq!(store.snapshot().palette.as_ref(), Some(&sample_palette));
    }

    #[test]
    fn flatten_facets_handles_overlaps_multibyte_and_open_link_intent() {
        let text = "Hello 🚀 bold link!";
        let bold_start = text.find("bold").unwrap();
        let link_start = text.find("link").unwrap();
        let facets = vec![
            TextFacet {
                byte_start: bold_start,
                byte_end: text.len() - 1,
                features: vec![FacetFeature::Bold, FacetFeature::List { ordered: false }],
            },
            TextFacet {
                byte_start: link_start,
                byte_end: text.len() - 1,
                features: vec![FacetFeature::Link {
                    uri: "https://colibri.social".into(),
                }],
            },
            // Invalid mid-emoji byte offset must be safely ignored.
            TextFacet {
                byte_start: 7,
                byte_end: 10,
                features: vec![FacetFeature::Italic],
            },
        ];
        let spans = flatten_facets(text, &facets, &HashMap::new());
        assert_eq!(spans.len(), 2);
        assert_eq!(&text[spans[0].byte_start..spans[0].byte_end], "bold ");
        assert!(spans[0].bold && spans[0].link_url.is_none());
        assert_eq!(&text[spans[1].byte_start..spans[1].byte_end], "link");
        assert!(spans[1].bold);
        assert_eq!(
            spans[1].link_url.as_deref(),
            Some("https://colibri.social")
        );

        let store = ColaStore::new_demo();
        store.dispatch_canvas_intent(CanvasIntent::OpenLink {
            url: "https://colibri.social/docs".into(),
        });
        store.dispatch_canvas_intent(CanvasIntent::OpenLink {
            url: "javascript:alert(1)".into(),
        });
        let update = store.drain_bridge_update(0);
        assert!(update.actions.contains(&UiAction::OpenExternalUrl {
            url: "https://colibri.social/docs".into(),
        }));
        assert!(!update.actions.iter().any(|a| matches!(
            a,
            UiAction::OpenExternalUrl { url } if url.starts_with("javascript:")
        )));

        // Consecutive posts from the same author group together.
        store.dispatch_host_event(HostEvent::ComposerSubmitted {
            text: "first".into(),
        });
        store.dispatch_host_event(HostEvent::ComposerSubmitted {
            text: "second".into(),
        });
        let snap = store.snapshot();
        assert!(!snap.items[snap.items.len() - 2].grouped_with_prev);
        assert!(snap.items[snap.items.len() - 1].grouped_with_prev);
    }

    #[test]
    fn composer_drafts_edit_mode_attachments_copy_delete_and_profile_edit_work() {
        let store = ColaStore::new_demo();
        let initial_members = store.snapshot().members.len();
        assert!(initial_members >= 4);

        // Per-channel draft persistence without redrawing GPUI or bumping draft_revision.
        let v_before = store.snapshot().version;
        let rev_before = store.snapshot().composer.draft_revision;
        let draft_upd = store.dispatch_host_event(HostEvent::ComposerDraftChanged {
            text: "unsent draft".into(),
        });
        assert!(draft_upd.snapshot.is_none());
        assert_eq!(store.snapshot().version, v_before);
        assert_eq!(store.snapshot().composer.draft_revision, rev_before);

        store.dispatch_host_event(HostEvent::ChannelSelected {
            space_id: "space-atmosphere".into(),
            channel_id: "chan-atproto".into(),
        });
        assert_eq!(store.snapshot().composer.draft_text, "");
        store.dispatch_host_event(HostEvent::ChannelSelected {
            space_id: "space-atmosphere".into(),
            channel_id: "chan-general".into(),
        });
        assert_eq!(store.snapshot().composer.draft_text, "unsent draft");

        // Queue and remove local PNG attachment, then submit with markdown & @mention.
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let tmp_png = std::env::temp_dir().join(format!("colibri-st-{}-{nonce}.png", std::process::id()));
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&120u32.to_be_bytes());
        png.extend_from_slice(&80u32.to_be_bytes());
        std::fs::write(&tmp_png, &png).unwrap();

        store.dispatch_host_event(HostEvent::AttachmentAdded {
            local_path: tmp_png.to_string_lossy().into_owned(),
            file_name: "shot.png".into(),
            mime_type: "image/png".into(),
        });
        assert_eq!(store.snapshot().composer.pending_attachments.len(), 1);
        store.dispatch_host_event(HostEvent::AttachmentAdded {
            local_path: tmp_png.to_string_lossy().into_owned(),
            file_name: "dropme.png".into(),
            mime_type: "image/png".into(),
        });
        store.dispatch_host_event(HostEvent::AttachmentRemoved { index: 1 });
        assert_eq!(store.snapshot().composer.pending_attachments.len(), 1);
        store.dispatch_host_event(HostEvent::AttachmentUpdated {
            index: 0,
            alt: "  screenshot alt  ".into(),
            spoiler: true,
        });
        let updated_att = &store.snapshot().composer.pending_attachments[0];
        assert_eq!(updated_att.alt, "screenshot alt");
        assert!(updated_att.spoiler);

        store.dispatch_host_event(HostEvent::ComposerSubmitted {
            text: "Hello **@akira.colibri.social** check this!".into(),
        });
        let after_send = store.snapshot();
        let mine = after_send.items.last().unwrap().clone();
        assert!(mine.is_mine);
        assert!(mine.body.contains("@akira.colibri.social"));
        assert!(!mine.rich_spans.is_empty());
        assert_eq!(after_send.composer.pending_attachments.len(), 0);
        assert_eq!(mine.attachment.as_ref().unwrap().title, "shot.png");

        // Edit own message via MessageDetail sheet action.
        store.dispatch_canvas_intent(CanvasIntent::TapMessage {
            message_id: mine.id.clone(),
        });
        let sheet_id = store.snapshot().active_sheet.as_ref().unwrap().id.clone();
        let copy_upd = store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: sheet_id.clone(),
            action: SheetAction::CopyMessageText {
                message_id: mine.id.clone(),
            },
        });
        assert!(copy_upd
            .actions
            .iter()
            .any(|a| matches!(a, UiAction::CopyToClipboard { text } if text == &mine.body)));

        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id,
            action: SheetAction::EditMessage {
                message_id: mine.id.clone(),
            },
        });
        assert_eq!(
            store.snapshot().composer.editing.as_ref().unwrap().message_id,
            mine.id
        );
        store.dispatch_host_event(HostEvent::ComposerSubmitted {
            text: "Edited body".into(),
        });
        let edited = store.snapshot().items.last().unwrap().clone();
        assert_eq!(edited.body, "Edited body");
        assert!(edited.edited);
        assert!(store.snapshot().composer.editing.is_none());

        // Delete own message.
        let count_before_del = store.snapshot().items.len();
        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: "any".into(),
            action: SheetAction::DeleteMessage {
                message_id: edited.id,
            },
        });
        assert_eq!(store.snapshot().items.len(), count_before_del - 1);

        // Edit Profile + Set Online Status in Demo mode.
        store.dispatch_host_event(HostEvent::OpenEditProfileSheet);
        assert!(matches!(
            store.snapshot().active_sheet.as_ref().map(|s| &s.payload),
            Some(SheetPayload::EditProfile { .. })
        ));
        store.dispatch_host_event(HostEvent::SaveProfile {
            display_name: "Ada".into(),
            description: "Rust dev".into(),
            pronouns: "she/her".into(),
            sync_bluesky: true,
            accent_color: Some("#eb459e".into()),
            banner_color: Some("#2b2d31".into()),
            avatar_local_path: None,
            clear_avatar: false,
            online_state: "dnd".into(),
            status_text: "Deep focus".into(),
            status_emoji: "🎧".into(),
        });
        let after_profile = store.snapshot();
        assert!(after_profile.active_sheet.is_none());
        assert_eq!(after_profile.auth.display_name.as_deref(), Some("Ada"));
        assert_eq!(after_profile.auth.pronouns, "she/her");
        assert_eq!(after_profile.auth.online_state, "dnd");
        assert_eq!(after_profile.auth.status_text, "Deep focus");

        store.dispatch_host_event(HostEvent::SetOnlineStatus {
            online_state: "away".into(),
            status_text: "Lunch".into(),
            status_emoji: "🍜".into(),
        });
        assert_eq!(store.snapshot().auth.online_state, "away");
        assert_eq!(store.snapshot().auth.status_emoji, "🍜");

        let _ = std::fs::remove_file(&tmp_png);
    }

    #[test]
    fn bluemoji_composer_facets_reactions_and_pack_sheet_work() {
        let store = ColaStore::new_demo();
        let snap = store.snapshot();
        assert!(
            snap.custom_emojis.iter().any(|e| e.name == "colibri_wave"),
            "demo custom_emojis should be seeded with :colibri_wave:"
        );
        assert!(
            snap.emoji_packs.len() >= 2,
            "expected at least 2 demo emoji packs, got {}",
            snap.emoji_packs.len()
        );
        assert!(snap.emoji_packs.iter().any(|p| p.name == "Colibri Mascots"));
        assert!(snap.emoji_packs.iter().any(|p| p.name == "ATmosphere Reactions"));

        // Submitting :colibri_wave: should emit a RichTextSpanModel with custom emoji metadata.
        store.dispatch_host_event(HostEvent::ComposerSubmitted {
            text: "Hey :colibri_wave:!".into(),
        });
        let sent = store.snapshot().items.last().unwrap().clone();
        let ce_span = sent
            .rich_spans
            .iter()
            .find(|s| s.custom_emoji_name.as_deref() == Some("colibri_wave"))
            .expect("expected custom_emoji span for :colibri_wave:");
        assert!(ce_span.custom_emoji_uri.is_some());

        // Toggling :colibri_wave: reaction attaches custom_emoji_uri.
        store.dispatch_canvas_intent(CanvasIntent::ToggleReaction {
            message_id: sent.id.clone(),
            emoji: ":colibri_wave:".into(),
        });
        let reacted_msg = store
            .snapshot()
            .items
            .iter()
            .find(|m| m.id == sent.id)
            .unwrap()
            .clone();
        let rx = reacted_msg
            .reactions
            .iter()
            .find(|r| r.emoji == ":colibri_wave:")
            .expect("expected :colibri_wave: reaction");
        assert!(rx.reacted_by_me);
        assert!(rx.custom_emoji_uri.is_some());

        // Tapping an inline custom Bluemoji opens SheetPayload::EmojiPack with focused_emoji.
        let ce_uri = ce_span.custom_emoji_uri.clone().unwrap();
        store.dispatch_canvas_intent(CanvasIntent::TapCustomEmoji {
            uri: ce_uri.clone(),
            shortcode: ":colibri_wave:".into(),
        });
        let focused_sheet_id = match store.snapshot().active_sheet.as_ref().map(|s| (&s.id, &s.payload)) {
            Some((
                id,
                SheetPayload::EmojiPack {
                    name,
                    focused_emoji,
                    is_loading,
                    ..
                },
            )) => {
                assert!(!*is_loading);
                assert_eq!(name, "Colibri Mascots");
                assert_eq!(
                    focused_emoji.as_ref().map(|e| e.shortcode.as_str()),
                    Some(":colibri_wave:")
                );
                id.clone()
            }
            other => panic!("expected EmojiPack spotlight sheet, got {other:?}"),
        };

        // InsertEmojiIntoComposer appends the shortcode, bumps draft_revision, and dismisses sheet.
        let prev_rev = store.snapshot().composer.draft_revision;
        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: focused_sheet_id,
            action: SheetAction::InsertEmojiIntoComposer {
                shortcode: ":colibri_wave:".into(),
            },
        });
        let after_insert = store.snapshot();
        assert!(after_insert.active_sheet.is_none());
        assert!(after_insert.composer.draft_revision > prev_rev);
        assert!(after_insert.composer.draft_text.contains(":colibri_wave:"));

        // Opening a Colibri pack link opens SheetPayload::EmojiPack instead of OpenExternalUrl.
        let _ = store.drain_bridge_update(0);
        store.dispatch_canvas_intent(CanvasIntent::OpenLink {
            url: "https://colibri.social/emoji/did:plc:demo/pack1".into(),
        });
        let upd = store.drain_bridge_update(0);
        assert!(!upd
            .actions
            .iter()
            .any(|a| matches!(a, UiAction::OpenExternalUrl { .. })));
        let (sheet_id, pack_uri) = match store.snapshot().active_sheet.as_ref().map(|s| (&s.id, &s.payload)) {
            Some((id, SheetPayload::EmojiPack { pack_uri, is_followed, .. })) => {
                assert!(!*is_followed);
                (id.clone(), pack_uri.clone())
            }
            other => panic!("expected EmojiPack sheet, got {other:?}"),
        };

        // Toggling follow in Demo mode flips is_followed on the open sheet.
        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: sheet_id.clone(),
            action: SheetAction::ToggleFollowEmojiPack {
                pack_uri: pack_uri.clone(),
            },
        });
        match store.snapshot().active_sheet.as_ref().map(|s| &s.payload) {
            Some(SheetPayload::EmojiPack { is_followed, .. }) => assert!(*is_followed),
            other => panic!("expected EmojiPack sheet after follow, got {other:?}"),
        }
    }

    #[test]
    fn cached_channel_switch_serves_local_messages_immediately() {
        let local_store = Arc::new(InMemoryStore::new());
        let mock = MockColaClient::new();
        let (space, channel) = mock.seed_space_and_channel();
        let msgs = mock.seed_messages(&channel.id);
        let second_ch = Channel {
            id: "chan-cached-2".into(),
            space_id: space.id.clone(),
            name: "cached-two".into(),
            topic: String::new(),
            kind: ChannelKind::Text,
            can_post: true,
            category_id: None,
            category_name: None,
            category_order: 0,
            position: 1,
        };
        local_store.save_messages(&second_ch.id, &msgs[..2]).unwrap();

        let store = ColaStore::new_with_store(local_store);
        {
            let mut state = store.inner.lock();
            state.auth_status = AuthStatus::SignedIn;
            state.spaces = vec![space.clone()];
            state
                .channels_by_space
                .insert(space.id.clone(), vec![channel.clone(), second_ch.clone()]);
            state.active_space_id = space.id.clone();
            state.active_channel_id = channel.id.clone();
            state.commit_snapshot();
        }

        store.dispatch_host_event(HostEvent::ChannelSelected {
            space_id: space.id.clone(),
            channel_id: second_ch.id.clone(),
        });

        let snap = store.snapshot();
        assert_eq!(snap.active_channel_id, second_ch.id);
        assert!(!snap.is_loading_messages);
        assert_eq!(snap.items.len(), 2);
    }

    #[test]
    fn jump_to_message_scrolls_and_triggers_haptic_when_loaded() {
        let store = ColaStore::new_demo();
        let target_id = store.snapshot().items[0].id.clone();
        let seq_before = store.snapshot().scroll_to_message_seq;

        store.dispatch_canvas_intent(CanvasIntent::JumpToMessage {
            message_id: target_id.clone(),
        });

        let update = store.drain_bridge_update(0);
        let snap = store.snapshot();
        assert_eq!(snap.scroll_to_message_seq, seq_before + 1);
        assert_eq!(snap.scroll_to_message_id.as_deref(), Some(target_id.as_str()));
        assert!(update.actions.iter().any(|a| matches!(
            a,
            UiAction::TriggerHaptic {
                kind: HapticKind::Selection
            }
        )));
    }

    #[test]
    fn swipe_reply_intent_sets_reply_target_and_triggers_haptic() {
        let store = ColaStore::new_demo();
        let target_id = store.snapshot().items[0].id.clone();

        store.dispatch_canvas_intent(CanvasIntent::ReplyToMessage {
            message_id: target_id.clone(),
        });

        let update = store.drain_bridge_update(0);
        let snap = store.snapshot();
        assert_eq!(
            snap.composer.reply_to.as_ref().map(|r| r.message_id.as_str()),
            Some(target_id.as_str())
        );
        assert!(update.actions.iter().any(|a| matches!(
            a,
            UiAction::TriggerHaptic {
                kind: HapticKind::Selection
            }
        )));
    }

    #[test]
    fn reorder_spaces_updates_order_and_persists_cache() {
        let local_store = Arc::new(InMemoryStore::new());
        let store = ColaStore::new_with_store(local_store.clone());
        store.dispatch_host_event(HostEvent::EnterDemoMode);

        let initial_ids: Vec<String> = store
            .snapshot()
            .spaces
            .iter()
            .map(|s| s.id.clone())
            .collect();
        assert!(initial_ids.len() >= 2);
        let mut reversed = initial_ids.clone();
        reversed.reverse();

        store.dispatch_host_event(HostEvent::ReorderSpaces {
            space_ids: reversed.clone(),
        });

        let after_ids: Vec<String> = store
            .snapshot()
            .spaces
            .iter()
            .map(|s| s.id.clone())
            .collect();
        assert_eq!(after_ids, reversed);

        let cached = local_store.load_workspace_cache().unwrap();
        let cached_ids: Vec<String> = cached.spaces.into_iter().map(|s| s.id).collect();
        assert_eq!(cached_ids, reversed);
    }

    #[test]
    fn internal_colibri_link_navigates_in_app_without_opening_external_browser() {
        let store = ColaStore::new_demo();
        let target_space = store.snapshot().spaces[1].id.clone();
        let target_ch = {
            let state = store.inner.lock();
            state.channels_by_space[&target_space][0].clone()
        };
        let target_msg = {
            let mock = MockColaClient::new();
            let msgs = mock.seed_messages_for_channel(&target_ch.id);
            let mut state = store.inner.lock();
            state.cache_channel_messages(target_ch.id.clone(), msgs.clone());
            msgs[0].clone()
        };

        let link = format!(
            "https://colibri.social/c/{}/{}/{}",
            target_space, target_ch.name, target_msg.id
        );
        store.dispatch_canvas_intent(CanvasIntent::OpenLink { url: link });

        let update = store.drain_bridge_update(0);
        let snap = store.snapshot();
        assert_eq!(snap.active_space_id, target_space);
        assert_eq!(snap.active_channel_id, target_ch.id);
        assert_eq!(
            snap.scroll_to_message_id.as_deref(),
            Some(target_msg.id.as_str())
        );
        assert!(
            !update
                .actions
                .iter()
                .any(|a| matches!(a, UiAction::OpenExternalUrl { .. }))
        );
    }

    #[test]
    fn hash_channel_link_switches_channel_in_app_without_opening_browser() {
        let store = ColaStore::new_demo();
        let active_space = store.snapshot().active_space_id.clone();
        let target_ch = {
            let state = store.inner.lock();
            state.channels_by_space[&active_space]
                .iter()
                .find(|c| c.id != state.active_channel_id)
                .cloned()
                .expect("demo space should have at least two channels")
        };

        store.dispatch_canvas_intent(CanvasIntent::OpenLink {
            url: format!("#{}", target_ch.name),
        });

        let update = store.drain_bridge_update(0);
        let snap = store.snapshot();
        assert_eq!(snap.active_channel_id, target_ch.id);
        assert!(
            !update
                .actions
                .iter()
                .any(|a| matches!(a, UiAction::OpenExternalUrl { .. }))
        );
    }

    #[test]
    fn resolve_internal_link_channel_name_checks_access() {
        let store = ColaStore::new_demo();
        let target_space = store.snapshot().spaces[1].id.clone();
        let target_ch = {
            let state = store.inner.lock();
            state.channels_by_space[&target_space][0].clone()
        };
        let target_msg = {
            let mock = MockColaClient::new();
            let msgs = mock.seed_messages_for_channel(&target_ch.id);
            let mut state = store.inner.lock();
            state.cache_channel_messages(target_ch.id.clone(), msgs.clone());
            msgs[0].clone()
        };

        assert_eq!(
            store.resolve_internal_link_channel_name(&ColibriInternalLink::Navigate {
                community: Some(target_space.clone()),
                channel: Some(target_ch.id.clone()),
                message: None,
            }),
            Some(target_ch.name.trim_start_matches('#').to_string())
        );
        assert_eq!(
            store.resolve_internal_link_channel_name(&ColibriInternalLink::MessageUri {
                uri: target_msg.uri.clone(),
                rkey: target_msg.id.clone(),
            }),
            Some(target_ch.name.trim_start_matches('#').to_string())
        );
        assert_eq!(
            store.resolve_internal_link_channel_name(&ColibriInternalLink::Navigate {
                community: Some("did:plc:no-access".into()),
                channel: Some("secret".into()),
                message: None,
            }),
            None
        );
        assert_eq!(
            store.resolve_internal_link_channel_name(&ColibriInternalLink::Navigate {
                community: Some(target_space),
                channel: Some("does-not-exist".into()),
                message: None,
            }),
            None
        );
    }

    #[test]
    fn open_video_emits_play_video_for_http_and_ignores_other_schemes() {
        let store = ColaStore::new_demo();
        store.dispatch_canvas_intent(CanvasIntent::OpenVideo {
            url: "https://cdn.example.com/clip.mp4".into(),
            title: "clip.mp4".into(),
        });
        let update = store.drain_bridge_update(0);
        assert!(update.actions.contains(&UiAction::PlayVideo {
            url: "https://cdn.example.com/clip.mp4".into(),
            title: "clip.mp4".into(),
        }));

        store.dispatch_canvas_intent(CanvasIntent::OpenVideo {
            url: "javascript:alert(1)".into(),
            title: "bad".into(),
        });
        let update = store.drain_bridge_update(0);
        assert!(
            !update
                .actions
                .iter()
                .any(|a| matches!(a, UiAction::PlayVideo { .. }))
        );
    }

    #[test]
    fn open_image_emits_open_image_for_http_and_ignores_other_schemes() {
        let store = ColaStore::new_demo();
        store.dispatch_canvas_intent(CanvasIntent::OpenImage {
            url: "https://cdn.example.com/pic.png".into(),
            title: "pic.png".into(),
            alt: Some("a cat".into()),
        });
        let update = store.drain_bridge_update(0);
        assert!(update.actions.contains(&UiAction::OpenImage {
            url: "https://cdn.example.com/pic.png".into(),
            title: "pic.png".into(),
            alt: Some("a cat".into()),
        }));

        store.dispatch_canvas_intent(CanvasIntent::OpenImage {
            url: "javascript:alert(1)".into(),
            title: "bad".into(),
            alt: None,
        });
        let update = store.drain_bridge_update(0);
        assert!(
            !update
                .actions
                .iter()
                .any(|a| matches!(a, UiAction::OpenImage { .. }))
        );
    }

    #[test]
    fn flatten_facets_preserves_code_block_heading_list_and_time() {
        let text = "fn main() {} Title Item 2026-12-30T18:30:00Z";
        let facets = vec![
            TextFacet {
                byte_start: 0,
                byte_end: 12,
                features: vec![FacetFeature::CodeBlock {
                    lang: Some("rust".into()),
                }],
            },
            TextFacet {
                byte_start: 13,
                byte_end: 18,
                features: vec![FacetFeature::Heading { level: 2 }],
            },
            TextFacet {
                byte_start: 19,
                byte_end: 23,
                features: vec![FacetFeature::List { ordered: true }],
            },
            TextFacet {
                byte_start: 24,
                byte_end: text.len(),
                features: vec![FacetFeature::Time {
                    datetime: "2026-12-30T18:30:00Z".into(),
                }],
            },
        ];
        let spans = flatten_facets(text, &facets, &HashMap::new());
        assert_eq!(spans.len(), 4);
        assert!(spans[0].code_block);
        assert_eq!(spans[0].code_lang.as_deref(), Some("rust"));
        assert_eq!(spans[1].heading_level, Some(2));
        assert_eq!(spans[2].list_ordered, Some(true));
        assert!(spans[3].time_label.is_some());
    }

    #[test]
    fn demo_threads_match_anchor_open_close_and_create() {
        let store = ColaStore::new_demo();
        let snap = store.snapshot();
        assert_eq!(snap.threads.len(), 1);
        let seeded = &snap.threads[0];
        assert_eq!(seeded.id, "thread-demo-surface-lifecycle");
        assert_eq!(seeded.anchor_message_id.as_deref(), Some("tid-seed-0011"));

        let anchored_item = snap.items.iter().find(|i| i.id == "tid-seed-0011").unwrap();
        assert_eq!(anchored_item.thread_id.as_deref(), Some(seeded.id.as_str()));
        assert_eq!(anchored_item.thread_name.as_deref(), Some(seeded.name.as_str()));
        assert_eq!(anchored_item.thread_reply_count, 2);

        // Open thread via canvas intent
        store.dispatch_canvas_intent(CanvasIntent::OpenThread {
            thread_id: seeded.id.clone(),
        });
        let thread_snap = store.snapshot();
        assert_eq!(thread_snap.active_channel_id, seeded.id);
        assert_eq!(thread_snap.channel_name, seeded.name);
        assert_eq!(
            thread_snap.active_parent_channel_id.as_deref(),
            Some("chan-general")
        );
        assert_eq!(
            thread_snap.active_parent_channel_name.as_deref(),
            Some("general")
        );
        assert_eq!(thread_snap.items.len(), 2);

        // Close thread returns to parent channel
        store.dispatch_host_event(HostEvent::CloseThread);
        let back_snap = store.snapshot();
        assert_eq!(back_snap.active_channel_id, "chan-general");
        assert!(back_snap.active_thread.is_none());

        // Create a new thread from a message sheet
        store.dispatch_canvas_intent(CanvasIntent::TapMessage {
            message_id: "tid-seed-0001".into(),
        });
        let sheet_id = store.snapshot().active_sheet.as_ref().unwrap().id.clone();
        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id,
            action: SheetAction::CreateThreadFromMessage {
                message_id: "tid-seed-0001".into(),
                name: "Build kickoff".into(),
            },
        });
        let created_snap = store.snapshot();
        assert_eq!(created_snap.threads.len(), 2);
        assert_eq!(created_snap.channel_name, "Build kickoff");
        assert_eq!(
            created_snap.active_thread.as_ref().and_then(|t| t.anchor_message_id.as_deref()),
            Some("tid-seed-0001")
        );
        assert!(created_snap.active_sheet.is_none());
    }

    #[test]
    fn demo_thread_follow_close_lock_and_delete_update_snapshot_and_sheet() {
        let store = ColaStore::new_demo();
        let thread_id = store.snapshot().threads[0].id.clone();

        store.dispatch_host_event(HostEvent::ThreadSelected {
            space_id: "space-atmosphere".into(),
            thread_id: thread_id.clone(),
        });
        assert!(store.snapshot().active_thread.as_ref().unwrap().following);

        store.dispatch_canvas_intent(CanvasIntent::TapChannelHeader);
        let sheet_id = store.snapshot().active_sheet.as_ref().unwrap().id.clone();
        match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::ChannelInfo { thread, .. } => {
                assert!(thread.as_ref().unwrap().following);
            }
            other => panic!("unexpected sheet payload: {other:?}"),
        }

        // Toggle follow via header event -> updates both snapshot and open info sheet
        store.dispatch_host_event(HostEvent::ToggleFollowThread {
            thread_id: thread_id.clone(),
        });
        assert!(!store.snapshot().active_thread.as_ref().unwrap().following);
        match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::ChannelInfo { thread, .. } => {
                assert!(!thread.as_ref().unwrap().following);
            }
            other => panic!("unexpected sheet payload: {other:?}"),
        }

        // Close and lock via sheet actions
        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: sheet_id.clone(),
            action: SheetAction::SetThreadClosed {
                thread_id: thread_id.clone(),
                closed: true,
            },
        });
        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: sheet_id.clone(),
            action: SheetAction::SetThreadLocked {
                thread_id: thread_id.clone(),
                locked: true,
            },
        });
        let updated = store.snapshot().active_thread.clone().unwrap();
        assert!(updated.is_closed);
        assert!(updated.is_locked);
        assert!(!store.snapshot().composer.enabled);

        // Delete thread returns to parent channel and dismisses info sheet
        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id,
            action: SheetAction::DeleteThread { thread_id },
        });
        let after_del = store.snapshot();
        assert!(after_del.threads.is_empty());
        assert_eq!(after_del.active_channel_id, "chan-general");
        assert!(after_del.active_sheet.is_none());
    }

    #[test]
    fn inspect_reactions_opens_sheet_from_chip_and_message_menu() {
        let store = ColaStore::new_demo();
        let target = store
            .snapshot()
            .items
            .iter()
            .find(|i| !i.reactions.is_empty())
            .unwrap()
            .clone();
        let first_emoji = target.reactions[0].emoji.clone();

        store.dispatch_canvas_intent(CanvasIntent::InspectReactions {
            message_id: target.id.clone(),
            initial_emoji: Some(first_emoji.clone()),
        });
        match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::MessageReactions {
                message_id,
                initial_emoji,
                reactions,
                is_loading,
            } => {
                assert_eq!(message_id, &target.id);
                assert_eq!(initial_emoji.as_deref(), Some(first_emoji.as_str()));
                assert!(!is_loading);
                assert!(!reactions.is_empty());
                assert!(!reactions[0].reactors.is_empty());
            }
            other => panic!("unexpected sheet payload: {other:?}"),
        }

        // Open via message detail sheet action
        store.dispatch_canvas_intent(CanvasIntent::TapMessage {
            message_id: target.id.clone(),
        });
        let detail_sheet_id = store.snapshot().active_sheet.as_ref().unwrap().id.clone();
        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: detail_sheet_id,
            action: SheetAction::InspectReactions {
                message_id: target.id.clone(),
                initial_emoji: None,
            },
        });
        match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::MessageReactions {
                message_id,
                initial_emoji,
                reactions,
                ..
            } => {
                assert_eq!(message_id, &target.id);
                assert!(initial_emoji.is_none());
                assert!(!reactions.is_empty());
            }
            other => panic!("unexpected sheet payload: {other:?}"),
        }
    }

    #[test]
    fn user_profile_sheet_and_copy_text_work_in_demo() {
        let store = ColaStore::new_demo();
        let target = store.snapshot().items[0].clone();
        store.dispatch_canvas_intent(CanvasIntent::TapAuthor {
            did: target.author.did.clone(),
        });
        let sheet_id = store.snapshot().active_sheet.as_ref().unwrap().id.clone();
        match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::UserProfile {
                did,
                display_name,
                is_loading,
                ..
            } => {
                assert_eq!(did, &target.author.did);
                assert_eq!(display_name, &target.author.display_name);
                assert!(!is_loading);
            }
            other => panic!("unexpected sheet payload: {other:?}"),
        }

        let update = store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id,
            action: SheetAction::CopyText {
                text: target.author.did.clone(),
            },
        });
        assert!(update.actions.contains(&UiAction::CopyToClipboard {
            text: target.author.did,
        }));
    }

    #[test]
    fn unread_badges_divider_and_mark_read_work() {
        let store = ColaStore::new_demo();
        let snap = store.snapshot();
        assert_eq!(snap.unread_count, 1);
        let atproto_ch = snap.channels.iter().find(|c| c.id == "chan-atproto").unwrap();
        assert!(atproto_ch.has_unread);
        assert_eq!(atproto_ch.unread_mentions, 1);
        let space = snap.spaces.iter().find(|s| s.id == "space-atmosphere").unwrap();
        assert!(space.has_unread);
        assert_eq!(space.unread_mentions, 1);

        // Switching to chan-atproto sets the "New" divider and clears unread count.
        store.dispatch_host_event(HostEvent::ChannelSelected {
            space_id: "space-atmosphere".into(),
            channel_id: "chan-atproto".into(),
        });
        let opened = store.snapshot();
        assert_eq!(opened.unread_count, 0);
        assert!(opened.items.iter().any(|i| i.is_first_unread));
        let first_unread = opened.items.iter().find(|i| i.is_first_unread).unwrap();
        assert_eq!(first_unread.id, "tid-seed-0002");
        assert!(!opened.channels.iter().find(|c| c.id == "chan-atproto").unwrap().has_unread);
    }

    #[test]
    fn space_info_create_invite_and_leave_work_in_demo() {
        assert_eq!(
            extract_invite_code_and_community("https://colibri.social/invite/did:plc:sp1/abc123"),
            Some(("abc123".to_string(), Some("did:plc:sp1".to_string())))
        );
        assert_eq!(
            extract_invite_code_and_community("  xyz789  "),
            Some(("xyz789".to_string(), None))
        );
        assert_eq!(extract_invite_code_and_community("   "), None);
        assert_eq!(extract_invite_code_and_community("not a code"), None);

        let store = ColaStore::new_demo();
        let initial_spaces = store.snapshot().spaces.clone();
        assert!(initial_spaces.len() >= 2);
        let target_space_id = initial_spaces[0].id.clone();
        let fallback_space_id = initial_spaces[1].id.clone();

        store.dispatch_host_event(HostEvent::OpenSpaceInfoSheet {
            space_id: target_space_id.clone(),
        });
        let sheet = store.snapshot().active_sheet.clone().unwrap();
        match &sheet.payload {
            SheetPayload::SpaceInfo {
                space_id, can_leave, ..
            } => {
                assert_eq!(space_id, &target_space_id);
                assert!(*can_leave);
            }
            other => panic!("unexpected sheet payload: {other:?}"),
        }

        let invite_update = store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: sheet.id.clone(),
            action: SheetAction::CreateSpaceInvite {
                space_id: target_space_id.clone(),
            },
        });
        let expected_url = match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::SpaceInfo { invite_url, .. } => invite_url.clone().unwrap(),
            other => panic!("unexpected sheet payload: {other:?}"),
        };
        assert!(expected_url.starts_with("https://colibri.social/invite/demo-"));
        assert!(invite_update.actions.contains(&UiAction::CopyToClipboard {
            text: expected_url,
        }));

        let leave_update = store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: sheet.id.clone(),
            action: SheetAction::LeaveSpace {
                space_id: target_space_id.clone(),
            },
        });
        assert!(leave_update
            .actions
            .contains(&UiAction::DismissSheet { id: sheet.id }));
        let after = store.snapshot();
        assert!(after.active_sheet.is_none());
        assert!(!after.spaces.iter().any(|s| s.id == target_space_id));
        assert_eq!(after.active_space_id, fallback_space_id);
    }

    #[test]
    fn optimistic_send_failed_retry_and_dismiss_work() {
        let store = ColaStore::new_demo();
        store.dispatch_host_event(HostEvent::ComposerSubmitted {
            text: "flaky message".into(),
        });
        let local_msg = store.snapshot().items.last().unwrap().clone();
        assert_eq!(local_msg.body, "flaky message");
        assert_eq!(local_msg.delivery_state, DeliveryStateModel::Sent);

        // Simulate a failed live send tracked in outgoing_messages.
        let (space, channel_id) = {
            let state = store.inner.lock();
            (
                state.active_space().cloned().unwrap(),
                state.active_channel_id.clone(),
            )
        };
        {
            let mut state = store.inner.lock();
            state.outgoing_messages.insert(
                local_msg.id.clone(),
                OutgoingMessageRecord {
                    space,
                    channel_id,
                    text: local_msg.body.clone(),
                    facets: Vec::new(),
                    parent_uri: None,
                    attachments: Vec::new(),
                    state: DeliveryStateModel::Failed,
                    error: Some("network down".into()),
                },
            );
            state.commit_snapshot();
        }
        let failed = store
            .snapshot()
            .items
            .iter()
            .find(|i| i.id == local_msg.id)
            .cloned()
            .unwrap();
        assert_eq!(failed.delivery_state, DeliveryStateModel::Failed);
        assert_eq!(failed.delivery_error.as_deref(), Some("network down"));

        // Retry transitions Failed -> Sending and clears error.
        store.dispatch_canvas_intent(CanvasIntent::RetrySend {
            local_id: local_msg.id.clone(),
        });
        let retrying = store
            .snapshot()
            .items
            .iter()
            .find(|i| i.id == local_msg.id)
            .cloned()
            .unwrap();
        assert_eq!(retrying.delivery_state, DeliveryStateModel::Sending);
        assert!(retrying.delivery_error.is_none());

        // Dismiss removes message and outgoing record.
        store.dispatch_canvas_intent(CanvasIntent::DismissFailedSend {
            local_id: local_msg.id.clone(),
        });
        assert!(!store.snapshot().items.iter().any(|i| i.id == local_msg.id));
        assert!(!store.inner.lock().outgoing_messages.contains_key(&local_msg.id));
    }

    #[test]
    fn mute_channel_and_space_suppresses_unreads_and_persists() {
        let store = ColaStore::new_demo();
        assert!(store
            .snapshot()
            .channels
            .iter()
            .find(|c| c.id == "chan-atproto")
            .unwrap()
            .has_unread);

        store.dispatch_host_event(HostEvent::ToggleMuteChannel {
            channel_id: "chan-atproto".into(),
        });
        let snap = store.snapshot();
        let ch = snap.channels.iter().find(|c| c.id == "chan-atproto").unwrap();
        assert!(ch.is_muted);
        assert!(!ch.has_unread);
        assert_eq!(ch.unread_mentions, 1, "direct mention count should remain visible");
        assert!(!snap
            .spaces
            .iter()
            .find(|s| s.id == "space-atmosphere")
            .unwrap()
            .has_unread);
        assert_eq!(
            store.local_store.load_workspace_cache().unwrap().muted_channel_ids,
            vec!["chan-atproto".to_string()]
        );

        store.dispatch_host_event(HostEvent::ToggleMuteSpace {
            space_id: "space-atmosphere".into(),
        });
        assert!(store
            .snapshot()
            .spaces
            .iter()
            .find(|s| s.id == "space-atmosphere")
            .unwrap()
            .is_muted);
        assert_eq!(
            store.local_store.load_workspace_cache().unwrap().muted_space_ids,
            vec!["space-atmosphere".to_string()]
        );
    }

    #[test]
    fn voice_channel_allows_posting_when_can_post() {
        let store = ColaStore::new_demo();
        {
            let mut state = store.inner.lock();
            if let Some(chs) = state.channels_by_space.get_mut("space-atmosphere") {
                if let Some(voice) = chs.iter_mut().find(|c| c.id == "chan-lounge") {
                    voice.can_post = true;
                }
            }
            state.commit_snapshot();
        }
        store.dispatch_host_event(HostEvent::ChannelSelected {
            space_id: "space-atmosphere".into(),
            channel_id: "chan-lounge".into(),
        });
        let snap = store.snapshot();
        assert!(snap.composer.enabled);
        assert!(snap.composer.placeholder.contains("voice chat"));
        store.dispatch_host_event(HostEvent::ComposerSubmitted {
            text: "hello voice chat".into(),
        });
        assert_eq!(
            store.snapshot().items.last().map(|m| m.body.as_str()),
            Some("hello voice chat")
        );
    }

    #[test]
    fn frequent_reactions_tracks_most_used_and_persists() {
        let store = ColaStore::new_demo();
        let msg_ids: Vec<String> = store
            .snapshot()
            .items
            .iter()
            .take(3)
            .map(|m| m.id.clone())
            .collect();
        assert!(msg_ids.len() >= 3);

        // React with 🎉 once, and with 👍 twice (on different messages so both count as adds).
        store.dispatch_canvas_intent(CanvasIntent::ToggleReaction {
            message_id: msg_ids[0].clone(),
            emoji: "🎉".into(),
        });
        store.dispatch_canvas_intent(CanvasIntent::ToggleReaction {
            message_id: msg_ids[0].clone(),
            emoji: "👍".into(),
        });
        store.dispatch_canvas_intent(CanvasIntent::ToggleReaction {
            message_id: msg_ids[1].clone(),
            emoji: "👍".into(),
        });
        // Toggling off should not inflate usage further.
        store.dispatch_canvas_intent(CanvasIntent::ToggleReaction {
            message_id: msg_ids[1].clone(),
            emoji: "👍".into(),
        });

        let freq = store.snapshot().frequent_reactions.clone();
        assert_eq!(freq.first().map(String::as_str), Some("👍"));
        assert_eq!(freq.get(1).map(String::as_str), Some("🎉"));

        let cached = store.local_store.load_workspace_cache().unwrap();
        assert_eq!(cached.reaction_usage.get("👍").copied(), Some(2));
        assert_eq!(cached.reaction_usage.get("🎉").copied(), Some(1));
    }

    #[test]
    fn space_switch_remembers_last_channel_per_space() {
        let store = ColaStore::new_demo();
        let spaces = store.snapshot().spaces.clone();
        assert!(spaces.len() >= 2);
        let space_a = spaces[0].id.clone();
        let space_b = spaces[1].id.clone();

        let chs_a: Vec<String> = store
            .snapshot()
            .channels
            .iter()
            .map(|c| c.id.clone())
            .collect();
        assert!(chs_a.len() >= 2);
        let second_ch_a = chs_a[1].clone();

        store.dispatch_host_event(HostEvent::ChannelSelected {
            space_id: space_a.clone(),
            channel_id: second_ch_a.clone(),
        });
        assert_eq!(store.snapshot().active_channel_id, second_ch_a);

        store.dispatch_host_event(HostEvent::SpaceSelected {
            space_id: space_b.clone(),
        });
        assert_eq!(store.snapshot().active_space_id, space_b);

        store.dispatch_host_event(HostEvent::SpaceSelected {
            space_id: space_a.clone(),
        });
        assert_eq!(store.snapshot().active_space_id, space_a);
        assert_eq!(store.snapshot().active_channel_id, second_ch_a);

        let cached = store.local_store.load_workspace_cache().unwrap();
        assert_eq!(
            cached.last_channel_by_space.get(&space_a).map(String::as_str),
            Some(second_ch_a.as_str())
        );
    }

    #[test]
    fn emoji_pack_preview_serves_cached_pack_beyond_snapshot_cap() {
        let store = ColaStore::new_demo();
        {
            let mut state = store.inner.lock();
            for i in 0..16 {
                let owner = format!("did:plc:owner{i}");
                let rkey = format!("pack{i}");
                let uri = format!("at://{owner}/blue.moji.packs.pack/{rkey}");
                let emojis: Vec<CustomEmoji> = (0..55)
                    .map(|j| CustomEmoji {
                        uri: format!("at://{owner}/blue.moji.collection.item/e{j}"),
                        cid: None,
                        owner_did: owner.clone(),
                        name: format!("e{j}"),
                        shortcode: format!(":e{j}:"),
                        fallback: None,
                        image_url: Some(format!("https://example.com/{i}/{j}.png")),
                        alt: None,
                        pack_name: Some(format!("Pack {i}")),
                        animated: false,
                    })
                    .collect();
                let pack = EmojiPack {
                    uri: uri.clone(),
                    owner_did: owner,
                    name: format!("Pack {i}"),
                    description: String::new(),
                    emoji_uris: emojis.iter().map(|e| e.uri.clone()).collect(),
                    follow_rkey: None,
                };
                state.cache_pack(uri, (pack, emojis));
            }
            state.commit_snapshot();
        }

        let preview = store
            .emoji_pack_preview("did:plc:owner15", "pack15")
            .expect("pack beyond MAX_SNAPSHOT_EMOJI_PACKS should still resolve");
        assert_eq!(preview.name, "Pack 15");
        assert_eq!(preview.total_emojis, 55);
        assert_eq!(preview.preview_urls.len(), 16);
    }

    #[test]
    fn notifications_inbox_open_mark_seen_and_clear_work() {
        let store = ColaStore::new_demo();
        let snap = store.snapshot();
        assert_eq!(snap.notifications.len(), 2);
        assert_eq!(snap.unread_notifications, 1);
        assert!(!snap.notifications[0].rich_spans.is_empty());

        let unread_id = snap
            .notifications
            .iter()
            .find(|n| n.is_unread)
            .unwrap()
            .id
            .clone();
        store.dispatch_host_event(HostEvent::OpenNotification {
            notification_id: unread_id,
        });
        assert_eq!(store.snapshot().unread_notifications, 0);

        store.dispatch_host_event(HostEvent::ClearNotifications);
        assert!(store.snapshot().notifications.is_empty());
        assert_eq!(store.snapshot().unread_notifications, 0);
    }

    #[test]
    fn mark_channel_read_returns_put_cursor_job_and_skips_local_messages() {
        let store = ColaStore::new_demo();
        let (space_id, channel_id) = {
            let mut state = store.inner.lock();
            state.auth_status = AuthStatus::SignedIn;
            let sp_id = state.active_space_id.clone();
            let ch_id = state.active_channel_id.clone();
            let mut real_msg = state.messages.last().cloned().unwrap();
            real_msg.id = "msg-real-2".to_string();
            real_msg.placement = Some("tid-real-2".to_string());
            let mut local_msg = real_msg.clone();
            local_msg.id = "local-123".to_string();
            local_msg.placement = None;
            state.messages.push(real_msg);
            state.messages.push(local_msg);
            state.unread_by_channel.insert(
                ch_id.clone(),
                UnreadStatus {
                    channel_id: ch_id.clone(),
                    has_unread: true,
                    unread_mentions: 1,
                    cursor: Some("tid-old-1".to_string()),
                },
            );
            (sp_id, ch_id)
        };

        let job1 = store.inner.lock().mark_channel_read(&channel_id);
        match job1 {
            Some(BgJob::PutReadCursor {
                space,
                channel_id: ch,
                cursor,
            }) => {
                assert_eq!(space.id, space_id);
                assert_eq!(ch, channel_id);
                assert_eq!(cursor, "tid-real-2");
            }
            _ => panic!("expected PutReadCursor job for tid-real-2"),
        }
        assert!(!store.inner.lock().unread_by_channel[&channel_id].has_unread);

        let job2 = store.inner.lock().mark_channel_read(&channel_id);
        assert!(job2.is_none());

        {
            let mut state = store.inner.lock();
            let mut newer_msg = state.messages.last().cloned().unwrap();
            newer_msg.id = "msg-real-3".to_string();
            newer_msg.placement = Some("tid-real-3".to_string());
            state.messages.push(newer_msg);
        }
        let job3 = store.inner.lock().mark_channel_read(&channel_id);
        match job3 {
            Some(BgJob::PutReadCursor { cursor, .. }) => assert_eq!(cursor, "tid-real-3"),
            _ => panic!("expected PutReadCursor job for tid-real-3"),
        }
    }

    #[test]
    fn demo_space_admin_channels_categories_roles_moderation_and_applications_work() {
        let store = ColaStore::new_demo();
        let space_id = "space-atmosphere".to_string();

        store.dispatch_host_event(HostEvent::OpenSpaceAdminSheet {
            space_id: space_id.clone(),
        });
        match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::SpaceAdmin {
                permissions,
                categories,
                roles,
                invitations,
                bans,
                applications,
                ..
            } => {
                assert!(permissions.can_manage_space);
                assert!(permissions.can_manage_roles);
                assert!(!categories.is_empty());
                assert!(!roles.is_empty());
                assert!(!invitations.is_empty());
                assert!(!bans.is_empty());
                assert!(!applications.is_empty());
            }
            other => panic!("expected SpaceAdmin sheet, got {other:?}"),
        }

        store.dispatch_host_event(HostEvent::UpdateSpaceSettings {
            space_id: space_id.clone(),
            name: "ATmosphere Renamed".into(),
            description: "Updated".into(),
            requires_approval_to_join: true,
            link_embeds: false,
        });
        assert_eq!(store.snapshot().space_name, "ATmosphere Renamed");

        store.dispatch_host_event(HostEvent::CreateCategory {
            space_id: space_id.clone(),
            name: "Admin".into(),
        });
        store.dispatch_host_event(HostEvent::CreateChannel {
            space_id: space_id.clone(),
            name: "ops".into(),
            kind: "text".into(),
            category_rkey: None,
            description: Some("Ops chat".into()),
        });
        assert!(store.snapshot().channels.iter().any(|c| c.name == "ops"));

        store.dispatch_host_event(HostEvent::CreateRole {
            space_id: space_id.clone(),
            name: "Helper".into(),
            color: Some("#23A55A".into()),
            permissions: vec!["approval.manage".into()],
            hoisted: false,
            mentionable: true,
        });
        store.dispatch_host_event(HostEvent::ApproveApplication {
            space_id: space_id.clone(),
            did: "did:plc:applicant-sam".into(),
        });
        store.dispatch_host_event(HostEvent::UnbanMember {
            space_id: space_id.clone(),
            did: "did:plc:banned-spam".into(),
            reason: Some("Reviewed".into()),
        });
        match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::SpaceAdmin {
                roles,
                applications,
                bans,
                mod_log,
                ..
            } => {
                assert!(roles.iter().any(|r| r.name == "Helper"));
                assert!(applications.is_empty());
                assert!(bans.is_empty());
                assert!(mod_log.iter().any(|e| e.action == "unban"));
            }
            other => panic!("expected SpaceAdmin sheet, got {other:?}"),
        }
    }

    #[test]
    fn create_invite_from_admin_sheet_adds_invitation_with_url() {
        let store = ColaStore::new_demo();
        let space_id = "space-atmosphere".to_string();

        store.dispatch_host_event(HostEvent::OpenSpaceAdminSheet {
            space_id: space_id.clone(),
        });
        let sheet = store.snapshot().active_sheet.clone().unwrap();
        let initial_len = match &sheet.payload {
            SheetPayload::SpaceAdmin { invitations, .. } => invitations.len(),
            other => panic!("expected SpaceAdmin sheet, got {other:?}"),
        };

        store.dispatch_host_event(HostEvent::SheetActionTriggered {
            sheet_id: sheet.id.clone(),
            action: SheetAction::CreateSpaceInvite {
                space_id: space_id.clone(),
            },
        });

        match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::SpaceAdmin { invitations, .. } => {
                assert_eq!(invitations.len(), initial_len + 1);
                for inv in invitations {
                    assert!(inv.url.starts_with("https://colibri.social/invite/"));
                    assert!(inv.url.ends_with(&inv.code));
                }
            }
            other => panic!("expected SpaceAdmin sheet, got {other:?}"),
        }
    }

    #[test]
    fn diff_channel_layout_detects_moves_reorders_and_category_order() {
        let cur_cats = vec!["cat-a".to_string(), "cat-b".to_string()];
        let cur_groups = vec![
            (None, vec!["u1".to_string()]),
            (Some("cat-a".to_string()), vec!["a1".to_string(), "a2".to_string()]),
            (Some("cat-b".to_string()), vec!["b1".to_string()]),
        ];

        // No-op produces empty diff.
        let noop = diff_channel_layout(&cur_cats, &cur_groups, &cur_cats, &cur_groups).unwrap();
        assert!(noop.moves.is_empty());
        assert!(noop.reorders.is_empty());
        assert!(noop.category_order.is_none());

        // Move a1 to uncategorized, reverse cat-a remaining, reverse category order.
        let des_cats = vec!["cat-b".to_string(), "cat-a".to_string()];
        let des_groups = vec![
            (None, vec!["a1".to_string(), "u1".to_string()]),
            (Some("cat-b".to_string()), vec!["b1".to_string()]),
            (Some("cat-a".to_string()), vec!["a2".to_string()]),
        ];
        let diff = diff_channel_layout(&cur_cats, &cur_groups, &des_cats, &des_groups).unwrap();
        assert_eq!(diff.moves, vec![("a1".to_string(), None)]);
        assert_eq!(diff.category_order, Some(des_cats));
        assert!(diff.reorders.contains(&(None, vec!["a1".to_string(), "u1".to_string()])));
        assert!(diff.reorders.contains(&(Some("cat-a".to_string()), vec!["a2".to_string()])));
        assert!(!diff.reorders.iter().any(|(c, _)| c.as_deref() == Some("cat-b")));

        // Mismatched channel set returns error.
        let missing_ch = vec![
            (None, vec!["u1".to_string()]),
            (Some("cat-a".to_string()), vec!["a1".to_string()]),
            (Some("cat-b".to_string()), vec!["b1".to_string()]),
        ];
        assert!(diff_channel_layout(&cur_cats, &cur_groups, &cur_cats, &missing_ch).is_err());

        // Mismatched category set returns error.
        assert!(diff_channel_layout(&cur_cats, &cur_groups, &["cat-a".to_string()], &cur_groups).is_err());
    }

    #[test]
    fn demo_apply_channel_layout_updates_admin_payload() {
        let store = ColaStore::new_demo();
        let space_id = "space-atmosphere".to_string();

        store.dispatch_host_event(HostEvent::OpenSpaceAdminSheet {
            space_id: space_id.clone(),
        });
        store.dispatch_host_event(HostEvent::CreateCategory {
            space_id: space_id.clone(),
            name: "Extras".into(),
        });
        let first_cat_rkey = match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::SpaceAdmin { categories, .. } => categories[0].rkey.clone(),
            other => panic!("expected SpaceAdmin sheet, got {other:?}"),
        };
        store.dispatch_host_event(HostEvent::CreateChannel {
            space_id: space_id.clone(),
            name: "alpha".into(),
            kind: "text".into(),
            category_rkey: Some(first_cat_rkey.clone()),
            description: None,
        });
        store.dispatch_host_event(HostEvent::CreateChannel {
            space_id: space_id.clone(),
            name: "beta".into(),
            kind: "text".into(),
            category_rkey: Some(first_cat_rkey.clone()),
            description: None,
        });
        store.dispatch_host_event(HostEvent::CreateChannel {
            space_id: space_id.clone(),
            name: "gamma".into(),
            kind: "text".into(),
            category_rkey: Some(first_cat_rkey),
            description: None,
        });
        let (orig_cats, orig_chs) = match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::SpaceAdmin { categories, channels, .. } => {
                (categories.clone(), channels.clone())
            }
            other => panic!("expected SpaceAdmin sheet, got {other:?}"),
        };
        assert!(orig_cats.len() >= 2);

        let cat_rkeys: Vec<String> = orig_cats.iter().map(|c| c.rkey.clone()).collect();
        let reversed_cats: Vec<String> = cat_rkeys.iter().rev().cloned().collect();

        let first_cat = &cat_rkeys[0];
        let mut uncat_ids: Vec<String> = orig_chs
            .iter()
            .filter(|c| c.category_id.as_deref().is_none_or(|id| !cat_rkeys.contains(&id.to_string())))
            .map(|c| c.id.clone())
            .collect();
        let mut first_cat_ids: Vec<String> = orig_chs
            .iter()
            .filter(|c| c.category_id.as_deref() == Some(first_cat.as_str()))
            .map(|c| c.id.clone())
            .collect();
        assert!(!first_cat_ids.is_empty());
        let moved_id = first_cat_ids.remove(0);
        uncat_ids.push(moved_id.clone());
        first_cat_ids.reverse();

        let mut groups = vec![cola_ui_models::ChannelLayoutGroupModel {
            category_rkey: None,
            channel_ids: uncat_ids.clone(),
        }];
        for rkey in &reversed_cats {
            let ids = if rkey == first_cat {
                first_cat_ids.clone()
            } else {
                orig_chs
                    .iter()
                    .filter(|c| c.category_id.as_deref() == Some(rkey.as_str()))
                    .map(|c| c.id.clone())
                    .collect()
            };
            groups.push(cola_ui_models::ChannelLayoutGroupModel {
                category_rkey: Some(rkey.clone()),
                channel_ids: ids,
            });
        }

        let expected_groups: Vec<(Option<String>, Vec<String>)> = groups
            .iter()
            .map(|g| (g.category_rkey.clone(), g.channel_ids.clone()))
            .collect();

        store.dispatch_host_event(HostEvent::ApplyChannelLayout {
            space_id: space_id.clone(),
            category_order: reversed_cats.clone(),
            groups,
        });

        match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::SpaceAdmin { categories, channels, error, .. } => {
                assert!(error.is_none(), "unexpected error: {error:?}");
                let new_cat_order: Vec<String> = categories.iter().map(|c| c.rkey.clone()).collect();
                assert_eq!(new_cat_order, reversed_cats);
                let moved = channels.iter().find(|c| c.id == moved_id).unwrap();
                assert!(moved.category_id.is_none());
                let new_first_cat_ids: Vec<String> = channels
                    .iter()
                    .filter(|c| c.category_id.as_deref() == Some(first_cat.as_str()))
                    .map(|c| c.id.clone())
                    .collect();
                assert_eq!(new_first_cat_ids, first_cat_ids);
            }
            other => panic!("expected SpaceAdmin sheet, got {other:?}"),
        }

        let state = store.inner.lock();
        let (actual_cats, actual_groups) = current_channel_layout(
            &state.categories_by_space[&space_id],
            &state.channels_by_space[&space_id],
        );
        assert_eq!(actual_cats, reversed_cats);
        assert_eq!(actual_groups, expected_groups);
    }

    #[test]
    fn current_channel_layout_groups_unknown_category_as_uncategorized() {
        let categories = vec![
            SpaceCategory {
                rkey: "cat-a".into(),
                name: "A".into(),
                position: 0,
            },
            SpaceCategory {
                rkey: "cat-b".into(),
                name: "B".into(),
                position: 1,
            },
        ];
        let mk = |id: &str, cat: Option<&str>| Channel {
            id: id.into(),
            space_id: "s1".into(),
            name: id.into(),
            topic: String::new(),
            kind: ChannelKind::Text,
            can_post: true,
            category_id: cat.map(str::to_string),
            category_name: None,
            category_order: 0,
            position: 0,
        };
        let channels = vec![
            mk("c-none", None),
            mk("c-ghost", Some("cat-deleted")),
            mk("c-a1", Some("cat-a")),
            mk("c-b1", Some("cat-b")),
        ];
        let (cat_order, groups) = current_channel_layout(&categories, &channels);
        assert_eq!(cat_order, vec!["cat-a".to_string(), "cat-b".to_string()]);
        assert_eq!(
            groups,
            vec![
                (None, vec!["c-none".to_string(), "c-ghost".to_string()]),
                (Some("cat-a".to_string()), vec!["c-a1".to_string()]),
                (Some("cat-b".to_string()), vec!["c-b1".to_string()]),
            ]
        );
    }

    #[test]
    fn apply_channel_layout_rejects_stale_layout() {
        let store = ColaStore::new_demo();
        let space_id = "space-atmosphere".to_string();

        store.dispatch_host_event(HostEvent::OpenSpaceAdminSheet {
            space_id: space_id.clone(),
        });
        let (orig_cats, orig_chs) = match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::SpaceAdmin { categories, channels, .. } => {
                (categories.clone(), channels.clone())
            }
            other => panic!("expected SpaceAdmin sheet, got {other:?}"),
        };
        let cat_rkeys: Vec<String> = orig_cats.iter().map(|c| c.rkey.clone()).collect();
        let orig_ids: Vec<String> = orig_chs.iter().map(|c| c.id.clone()).collect();

        // Omit the first channel entirely.
        let skipped = &orig_chs[0].id;
        let mut groups = vec![cola_ui_models::ChannelLayoutGroupModel {
            category_rkey: None,
            channel_ids: orig_chs
                .iter()
                .filter(|c| c.id != *skipped && c.category_id.as_deref().is_none_or(|id| !cat_rkeys.contains(&id.to_string())))
                .map(|c| c.id.clone())
                .collect(),
        }];
        for rkey in &cat_rkeys {
            groups.push(cola_ui_models::ChannelLayoutGroupModel {
                category_rkey: Some(rkey.clone()),
                channel_ids: orig_chs
                    .iter()
                    .filter(|c| c.id != *skipped && c.category_id.as_deref() == Some(rkey.as_str()))
                    .map(|c| c.id.clone())
                    .collect(),
            });
        }

        store.dispatch_host_event(HostEvent::ApplyChannelLayout {
            space_id,
            category_order: cat_rkeys,
            groups,
        });

        match &store.snapshot().active_sheet.as_ref().unwrap().payload {
            SheetPayload::SpaceAdmin { channels, error, .. } => {
                assert!(error.is_some());
                let after_ids: Vec<String> = channels.iter().map(|c| c.id.clone()).collect();
                assert_eq!(after_ids, orig_ids);
            }
            other => panic!("expected SpaceAdmin sheet, got {other:?}"),
        }
    }

    #[test]
    fn apply_live_sync_update_keeps_cached_messages_and_reactions_in_sync() {
        let store = ColaStore::new_demo();
        let (space_id, ch_id, my_did, target_msg_id) = {
            let mut st = store.inner.lock();
            let sp = st.active_space_id.clone();
            let ch = st.active_channel_id.clone();
            let me = st.session.did().to_string();
            let msgs = st.messages.clone();
            let mid = msgs[0].id.clone();
            st.cache_channel_messages(ch.clone(), msgs);
            (sp, ch, me, mid)
        };

        // Own optimistic reaction already present -> duplicate reactionEvent must not double count.
        {
            let mut st = store.inner.lock();
            let msg = st.messages.iter_mut().find(|m| m.id == target_msg_id).unwrap();
            msg.reactions.push(cola_core::Reaction {
                emoji: "🔥".into(),
                count: 1,
                reacted_by_me: true,
                custom_emoji_uri: None,
                custom_emoji_cid: None,
                reactors: vec![my_did.clone()],
                bridged_reactors: Vec::new(),
            });
            st.apply_live_sync_update(
                LiveSyncUpdate::ReactionChanged {
                    channel_id: ch_id.clone(),
                    target_rkey: target_msg_id.clone(),
                    emoji: "🔥".into(),
                    added: true,
                    actor_did: my_did.clone(),
                },
                &store.demo_client,
                &store.local_store,
            );
            let rx = st
                .messages
                .iter()
                .find(|m| m.id == target_msg_id)
                .unwrap()
                .reactions
                .iter()
                .find(|r| r.emoji == "🔥")
                .unwrap();
            assert_eq!(rx.count, 1);

            // Reaction from own account on another device for a new emoji applies cleanly.
            st.apply_live_sync_update(
                LiveSyncUpdate::ReactionChanged {
                    channel_id: ch_id.clone(),
                    target_rkey: target_msg_id.clone(),
                    emoji: "🎉".into(),
                    added: true,
                    actor_did: my_did.clone(),
                },
                &store.demo_client,
                &store.local_store,
            );
            let rx2 = st
                .messages
                .iter()
                .find(|m| m.id == target_msg_id)
                .unwrap()
                .reactions
                .iter()
                .find(|r| r.emoji == "🎉")
                .unwrap();
            assert_eq!(rx2.count, 1);
            assert!(rx2.reacted_by_me);

            // Removing that reaction from another device removes it cleanly.
            st.apply_live_sync_update(
                LiveSyncUpdate::ReactionChanged {
                    channel_id: ch_id.clone(),
                    target_rkey: target_msg_id.clone(),
                    emoji: "🎉".into(),
                    added: false,
                    actor_did: my_did.clone(),
                },
                &store.demo_client,
                &store.local_store,
            );
            assert!(!st
                .messages
                .iter()
                .find(|m| m.id == target_msg_id)
                .unwrap()
                .reactions
                .iter()
                .any(|r| r.emoji == "🎉"));

            // Community / Channel / Category / Role / Member / Admin / Inbox / Presence updates.
            st.apply_live_sync_update(
                LiveSyncUpdate::CommunityUpserted {
                    space: Space {
                        id: space_id.clone(),
                        handle: "renamed.colibri.social".into(),
                        name: "Renamed Space".into(),
                        description: "Updated".into(),
                        managing_app: String::new(),
                        member_count: 10,
                        icon_url: None,
                        banner_url: None,
                        is_owner: true,
                        permissions: vec!["role.manage".into()],
                        requires_approval_to_join: true,
                        link_embeds: false,
                    },
                },
                &store.demo_client,
                &store.local_store,
            );
            assert_eq!(st.active_space().unwrap().name, "Renamed Space");

            st.apply_live_sync_update(
                LiveSyncUpdate::RoleUpserted {
                    space_id: space_id.clone(),
                    role: SpaceRole {
                        rkey: "r-new".into(),
                        name: "New Role".into(),
                        color: Some("#112233".into()),
                        permissions: vec![],
                        position: 99,
                        hoisted: false,
                        mentionable: true,
                        protected: false,
                        is_default: false,
                        member_count: 1,
                    },
                },
                &store.demo_client,
                &store.local_store,
            );
            assert_eq!(st.roles_by_space[&space_id][0].rkey, "r-new");

            st.members_by_space.entry(space_id.clone()).or_default().push(MemberProfile {
                did: "did:plc:m1".into(),
                handle: "m1.bsky.social".into(),
                display_name: "M1".into(),
                avatar_color: 0,
                avatar_url: None,
                online_state: "online".into(),
                is_bot: false,
                roles: vec!["r-new".into()],
            });
            st.apply_live_sync_update(
                LiveSyncUpdate::RoleDeleted {
                    space_id: space_id.clone(),
                    rkey: "r-new".into(),
                },
                &store.demo_client,
                &store.local_store,
            );
            assert!(!st.roles_by_space[&space_id].iter().any(|r| r.rkey == "r-new"));
            assert!(!st.members_by_space[&space_id]
                .iter()
                .find(|m| m.did == "did:plc:m1")
                .unwrap()
                .roles
                .contains(&"r-new".to_string()));

            let msg_copy = st.messages[0].clone();
            st.apply_live_sync_update(
                LiveSyncUpdate::MessageDeleted {
                    channel_id: ch_id.clone(),
                    rkey: msg_copy.id.clone(),
                },
                &store.demo_client,
                &store.local_store,
            );
            assert!(!st.messages.iter().any(|m| m.id == msg_copy.id));
            assert!(!st.messages_by_channel[&ch_id]
                .iter()
                .any(|m| m.id == msg_copy.id));

            st.apply_live_sync_update(
                LiveSyncUpdate::PresenceChanged {
                    did: my_did,
                    online_state: "dnd".into(),
                    status_text: "Heads down".into(),
                    status_emoji: "🎧".into(),
                },
                &store.demo_client,
                &store.local_store,
            );
            assert_eq!(st.session.online_state(), "dnd");
            assert_eq!(st.session.status_text(), "Heads down");

            st.notifications.clear();
            st.unread_notifications = 0;
            st.apply_live_sync_update(
                LiveSyncUpdate::NotificationReceived {
                    notification: NotificationItem {
                        id: "n1".into(),
                        kind: "mention".into(),
                        author_did: "did:plc:a".into(),
                        author_name: "Alice".into(),
                        author_handle: "alice.bsky.social".into(),
                        author_avatar_url: None,
                        community_did: space_id.clone(),
                        channel_id: ch_id.clone(),
                        thread_id: None,
                        thread_name: None,
                        message_id: None,
                        message_text: String::new(),
                        facets: Vec::new(),
                        mention_role: None,
                        indexed_at: "2026-12-31T01:00:00Z".into(),
                        seen_at: None,
                    },
                },
                &store.demo_client,
                &store.local_store,
            );
            assert_eq!(st.unread_notifications, 1);
            st.apply_live_sync_update(
                LiveSyncUpdate::NotificationsSeen {
                    seen_at: Some("2026-12-31T02:00:00Z".into()),
                    cleared_at: None,
                    unread: 0,
                    channel_id: None,
                },
                &store.demo_client,
                &store.local_store,
            );
            assert_eq!(st.unread_notifications, 0);
            assert!(st.notifications[0].seen_at.is_some());
            st.apply_live_sync_update(
                LiveSyncUpdate::NotificationsSeen {
                    seen_at: None,
                    cleared_at: Some("2026-12-31T02:00:00Z".into()),
                    unread: 0,
                    channel_id: None,
                },
                &store.demo_client,
                &store.local_store,
            );
            assert!(st.notifications.is_empty());

            // Preferences update applies mutes and community order.
            let second_space = st.spaces[1].id.clone();
            let first_space = st.spaces[0].id.clone();
            let ch_copy = ch_id.clone();
            st.apply_live_sync_update(
                LiveSyncUpdate::PreferencesUpdated {
                    preferences: ActorPreferences {
                        muted_spaces: vec![first_space.clone()],
                        muted_channels: vec![ch_copy.clone()],
                        community_order: vec![second_space.clone(), first_space.clone()],
                    },
                },
                &store.demo_client,
                &store.local_store,
            );
            assert!(st.muted_spaces.contains(&first_space));
            assert!(st.muted_channels.contains(&ch_copy));
            assert_eq!(st.spaces[0].id, second_space);

            // writeState sets and clears the read-only banner.
            st.apply_live_sync_update(
                LiveSyncUpdate::WriteStateChanged {
                    mode: "readOnly".into(),
                },
                &store.demo_client,
                &store.local_store,
            );
            assert_eq!(
                st.feed_banner.as_deref(),
                Some("AppView is currently read-only")
            );
            st.apply_live_sync_update(
                LiveSyncUpdate::WriteStateChanged {
                    mode: "normal".into(),
                },
                &store.demo_client,
                &store.local_store,
            );
            assert!(st.feed_banner.is_none());

            // rateLimited surfaces banner and marks matching outgoing record failed.
            let active_space_clone = st.active_space().unwrap().clone();
            st.outgoing_messages.insert(
                "3local".into(),
                OutgoingMessageRecord {
                    space: active_space_clone,
                    channel_id: ch_id.clone(),
                    text: "hello".into(),
                    facets: Vec::new(),
                    parent_uri: None,
                    attachments: Vec::new(),
                    state: DeliveryStateModel::Sending,
                    error: None,
                },
            );
            st.apply_live_sync_update(
                LiveSyncUpdate::RateLimited {
                    space_id: ch_id.clone(),
                    collection: "social.colibri.beta.message".into(),
                    rkey: "3local".into(),
                    scope: "channel".into(),
                    window_ms: 60_000,
                    limit: 10,
                },
                &store.demo_client,
                &store.local_store,
            );
            assert_eq!(
                st.outgoing_messages["3local"].state,
                DeliveryStateModel::Failed
            );
            assert!(st
                .feed_banner
                .as_deref()
                .unwrap()
                .contains("Rate limited (10 per 60s in channel)"));

            // ModerationLogged ban refreshes bans when admin sheet is open for that space.
            let payload = st.build_space_admin_payload(&space_id).unwrap();
            st.active_sheet = Some(ActiveSheetSnapshot {
                id: "admin-test".into(),
                detent: SheetDetent::Large,
                payload,
            });
            let mod_out = st.apply_live_sync_update(
                LiveSyncUpdate::ModerationLogged {
                    space_id: space_id.clone(),
                    entry: ModerationLogEntry {
                        rkey: "mod-ban-1".into(),
                        action: "ban".into(),
                        subject_did: "did:plc:bad".into(),
                        subject_name: "Bad".into(),
                        reason: Some("spam".into()),
                        created_by: "did:plc:mod".into(),
                        created_at: "2026-12-31T03:00:00Z".into(),
                    },
                },
                &store.demo_client,
                &store.local_store,
            );
            assert!(mod_out
                .follow_up_jobs
                .iter()
                .any(|j| matches!(j, BgJob::RefreshBans { space } if space.id == space_id)));
        }
    }

    #[test]
    fn thread_preview_formats_text_truncation_and_attachments() {
        let store = ColaStore::new_demo();
        let st = store.inner.lock();
        let base = st.messages[0].clone();

        // Whitespace collapse.
        let mut ws_msg = base.clone();
        ws_msg.text = "  hello\n\n  world\t\tfrom   thread  ".into();
        ws_msg.attachments.clear();
        ws_msg.attachment = None;
        assert_eq!(
            format_thread_preview(&ws_msg).as_deref(),
            Some("hello world from thread")
        );

        // 120-char truncation.
        let mut long_msg = base.clone();
        long_msg.text = "a".repeat(150);
        long_msg.attachments.clear();
        long_msg.attachment = None;
        let truncated = format_thread_preview(&long_msg).unwrap();
        assert_eq!(truncated.chars().count(), 120);
        assert!(truncated.ends_with('…'));

        // Empty text + no attachments => None.
        let mut empty_msg = base.clone();
        empty_msg.text = "   \n\t  ".into();
        empty_msg.attachments.clear();
        empty_msg.attachment = None;
        assert_eq!(format_thread_preview(&empty_msg), None);

        // Legacy single attachment fallback.
        let dummy_att = Attachment {
            title: "photo.png".into(),
            subtitle: "".into(),
            kind: AttachmentKind::Image,
            accent_color: 0,
            url: None,
            preview_url: None,
            width: None,
            height: None,
            alt: None,
            spoiler: false,
            site_name: None,
            author_name: None,
            author_avatar_url: None,
        };
        let mut legacy_att_msg = empty_msg.clone();
        legacy_att_msg.attachment = Some(dummy_att.clone());
        assert_eq!(
            format_thread_preview(&legacy_att_msg).as_deref(),
            Some("Sent an attachment")
        );

        // Multiple attachments.
        let mut multi_att_msg = empty_msg.clone();
        multi_att_msg.attachments = vec![dummy_att.clone(), dummy_att];
        assert_eq!(
            format_thread_preview(&multi_att_msg).as_deref(),
            Some("Sent 2 attachments")
        );
    }

    #[test]
    fn thread_preview_updates_on_cached_live_sync_edit_and_delete() {
        let store = ColaStore::new_demo();
        let mut st = store.inner.lock();
        let space_id = st.active_space_id.clone();
        let channel_id = st.active_channel_id.clone();
        let anchor_id = st.messages[0].id.clone();
        let anchor_did = st.messages[0].author_did.clone();
        let my_did = st.session.did().to_string();
        let thread_id = "thread-preview-test".to_string();

        st.threads_by_space
            .entry(space_id.clone())
            .or_default()
            .push(ThreadSummary {
                id: thread_id.clone(),
                channel_id: channel_id.clone(),
                space_id: space_id.clone(),
                name: "Test thread".into(),
                anchor: Some(ThreadAnchor {
                    space: channel_id.clone(),
                    did: anchor_did,
                    rkey: anchor_id.clone(),
                    cid: None,
                }),
                created_by: my_did,
                last_activity_at: "2026-12-31T00:00:00Z".into(),
                message_count: 1,
                is_private: false,
                is_closed: false,
                is_locked: false,
                can_post: true,
                can_close: true,
                can_lock: true,
                can_delete: true,
                following: true,
                has_unread: false,
            });

        // Missing cache => thread_preview is None.
        st.commit_snapshot();
        let missing = st
            .snapshot
            .items
            .iter()
            .find(|i| i.id == anchor_id)
            .unwrap();
        assert!(missing.thread_preview.is_none());

        // Populate cache with two messages.
        let mut m1 = st.messages[0].clone();
        m1.id = "tmsg-1".into();
        m1.channel_id = thread_id.clone();
        m1.author.display_name = "Alice".into();
        m1.text = "First reply".into();

        let mut m2 = m1.clone();
        m2.id = "tmsg-2".into();
        m2.author.display_name = "Bob".into();
        m2.text = "Latest reply".into();

        st.messages_by_channel
            .insert(thread_id.clone(), vec![m1.clone(), m2.clone()]);
        st.commit_snapshot();
        let initial = st
            .snapshot
            .items
            .iter()
            .find(|i| i.id == anchor_id)
            .unwrap();
        assert_eq!(
            initial.thread_preview,
            Some(ThreadPreviewModel {
                author: Some("Bob".into()),
                preview: "Latest reply".into(),
            })
        );

        // Live-sync edit of the latest cached thread message updates the active snapshot.
        let mut m2_edited = m2.clone();
        m2_edited.text = "Edited latest".into();
        let edit_out = st.apply_live_sync_update(
            LiveSyncUpdate::MessageUpdated {
                channel_id: thread_id.clone(),
                message: m2_edited,
            },
            &store.demo_client,
            &store.local_store,
        );
        assert!(edit_out.changed);
        let after_edit = st
            .snapshot
            .items
            .iter()
            .find(|i| i.id == anchor_id)
            .unwrap();
        assert_eq!(
            after_edit.thread_preview,
            Some(ThreadPreviewModel {
                author: Some("Bob".into()),
                preview: "Edited latest".into(),
            })
        );

        // Live-sync delete of the latest cached thread message falls back to m1.
        let del_out = st.apply_live_sync_update(
            LiveSyncUpdate::MessageDeleted {
                channel_id: thread_id,
                rkey: "tmsg-2".into(),
            },
            &store.demo_client,
            &store.local_store,
        );
        assert!(del_out.changed);
        let after_del = st
            .snapshot
            .items
            .iter()
            .find(|i| i.id == anchor_id)
            .unwrap();
        assert_eq!(
            after_del.thread_preview,
            Some(ThreadPreviewModel {
                author: Some("Alice".into()),
                preview: "First reply".into(),
            })
        );
    }

    #[test]
    fn workspace_cache_persists_emoji_registry_with_library_priority_and_cap() {
        let store = ColaStore::new_demo();
        let mut st = store.inner.lock();
        let template = st
            .emoji_registry
            .values()
            .next()
            .cloned()
            .expect("demo seeds at least one custom emoji");

        st.emoji_registry.clear();
        st.library_emoji_uris.clear();

        let mut lib_em = template.clone();
        lib_em.uri = "at://did:plc:me/blue.moji.collection.item/zz-priority".into();
        lib_em.name = "priority".into();
        st.library_emoji_uris.push(lib_em.uri.clone());
        st.emoji_registry.insert(lib_em.uri.clone(), lib_em.clone());

        for i in 0..600 {
            let mut em = template.clone();
            em.uri = format!("at://did:plc:other/blue.moji.collection.item/e{i:04}");
            em.name = format!("e{i:04}");
            st.emoji_registry.insert(em.uri.clone(), em);
        }

        let cache = st.to_workspace_cache();
        assert_eq!(cache.cached_emojis.len(), 512);
        assert_eq!(cache.cached_emojis[0].uri, lib_em.uri);
    }

    #[test]
    fn apply_profile_to_messages_backfills_missing_author_fields_without_overwriting() {
        let store = ColaStore::new_demo();
        let st = store.inner.lock();
        let mut msg = st.messages[0].clone();
        msg.author_did = "did:plc:unknown".into();
        msg.author.display_name = "did:plc:unknown".into();
        msg.author.handle = "".into();
        msg.author.avatar_url = None;

        let mut already_hydrated = msg.clone();
        already_hydrated.author.display_name = "Existing Name".into();
        already_hydrated.author.handle = "existing.bsky.social".into();
        already_hydrated.author.avatar_url = Some("https://cdn.example/existing.png".into());

        let profile = ActorProfileSummary {
            did: "did:plc:unknown".into(),
            handle: "alice.bsky.social".into(),
            display_name: "Alice".into(),
            avatar_url: Some("https://cdn.example/alice.png".into()),
            description: String::new(),
            pronouns: String::new(),
            accent_color: None,
            banner_color: None,
            sync_bluesky: false,
            online_state: "online".into(),
            status_text: String::new(),
            status_emoji: String::new(),
        };

        let mut list = vec![msg, already_hydrated];
        assert!(apply_profile_to_messages(&mut list, &profile));
        assert_eq!(list[0].author.display_name, "Alice");
        assert_eq!(list[0].author.handle, "alice.bsky.social");
        assert_eq!(
            list[0].author.avatar_url.as_deref(),
            Some("https://cdn.example/alice.png")
        );
        // Existing hydrated values are preserved.
        assert_eq!(list[1].author.display_name, "Existing Name");
        assert_eq!(list[1].author.handle, "existing.bsky.social");
        assert_eq!(
            list[1].author.avatar_url.as_deref(),
            Some("https://cdn.example/existing.png")
        );
        // Second pass is a no-op.
        assert!(!apply_profile_to_messages(&mut list, &profile));
    }
