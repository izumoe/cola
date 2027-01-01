use super::*;

impl ColaStore {
    pub fn dispatch_canvas_intent(self: &Arc<Self>, intent: CanvasIntent) {
        let mut notify_gpui = false;
        let mut notify_host = false;
        let mut persist_snapshot: Option<(String, Vec<Message>)> = None;
        let mut workspace_cache_to_save: Option<WorkspaceCache> = None;
        let mut bg_job: Option<BgJob> = None;

        {
            let mut state = self.inner.lock();
            match intent {
                CanvasIntent::TapMessage { message_id } => {
                    if state.present_message_sheet(&message_id) {
                        state.commit_snapshot();
                        notify_gpui = true;
                        notify_host = true;
                    }
                }
                CanvasIntent::JumpToMessage { message_id } => {
                    if let Some(found_id) = state
                        .messages
                        .iter()
                        .find(|m| m.id == message_id || m.uri == message_id)
                        .map(|m| m.id.clone())
                    {
                        state.scroll_to_message_seq += 1;
                        state.scroll_to_message_id = Some(found_id);
                        state.feed_banner = None;
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Selection,
                        });
                        state.commit_snapshot();
                        notify_gpui = true;
                        notify_host = true;
                    } else if state.auth_status == AuthStatus::SignedIn {
                        if let Some(space) = state.active_space().cloned() {
                            let channel_id = state.active_channel_id.clone();
                            if !channel_id.is_empty() {
                                let start_cursor = state
                                    .next_cursor_by_channel
                                    .get(&channel_id)
                                    .cloned()
                                    .flatten();
                                state.feed_banner = Some("Finding original message…".to_string());
                                state.commit_snapshot();
                                notify_gpui = true;
                                bg_job = Some(BgJob::FindMessage {
                                    space,
                                    channel_id,
                                    target_message_id: message_id,
                                    start_cursor,
                                });
                            }
                        }
                    } else {
                        state.feed_banner =
                            Some("Original message isn't in loaded history.".to_string());
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                CanvasIntent::ReplyToMessage { message_id } => {
                    let reply = state.messages.iter().find(|m| m.id == message_id).map(|target| {
                        MessageReplyRef {
                            message_id: target.id.clone(),
                            uri: target.uri.clone(),
                            author_name: target.author.display_name.clone(),
                            preview: truncate_preview(&target.text, 72),
                            author_avatar_url: target.author.avatar_url.clone(),
                        }
                    });
                    if let Some(reply) = reply {
                        state.editing_target = None;
                        state.reply_target = Some(reply);
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Selection,
                        });
                        state.commit_snapshot();
                        notify_gpui = true;
                        notify_host = true;
                    }
                }
                CanvasIntent::TriggerHaptic { kind } => {
                    state.pending_actions.push(UiAction::TriggerHaptic { kind });
                    notify_host = true;
                }
                CanvasIntent::OpenContextMenu { message_id, anchor } => {
                    if let Some(msg) = state.messages.iter().find(|m| m.id == message_id) {
                        let is_mine = msg.is_mine;
                        state.menu_seq += 1;
                        let menu_id = format!("menu-{}", state.menu_seq);
                        state.menu_targets.insert(menu_id.clone(), message_id);

                        let mut items = vec![
                            ContextMenuItem {
                                id: "reply".to_string(),
                                title: "Reply".to_string(),
                                destructive: false,
                            },
                            ContextMenuItem {
                                id: "react_fire".to_string(),
                                title: "React 🔥".to_string(),
                                destructive: false,
                            },
                            ContextMenuItem {
                                id: "copy".to_string(),
                                title: "Copy Text".to_string(),
                                destructive: false,
                            },
                            ContextMenuItem {
                                id: "inspect".to_string(),
                                title: "View Details".to_string(),
                                destructive: false,
                            },
                        ];
                        if is_mine {
                            items.push(ContextMenuItem {
                                id: "edit".to_string(),
                                title: "Edit Message".to_string(),
                                destructive: false,
                            });
                            items.push(ContextMenuItem {
                                id: "delete".to_string(),
                                title: "Delete Message".to_string(),
                                destructive: true,
                            });
                        }

                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::MediumImpact,
                        });
                        state.pending_actions.push(UiAction::ShowContextMenu {
                            id: menu_id,
                            items,
                            anchor,
                        });
                        notify_host = true;
                    }
                }
                CanvasIntent::ToggleReaction { message_id, emoji } => {
                    let resolved_custom =
                        resolve_custom_emoji_by_shortcode(&state.emoji_registry, &emoji);
                    let my_did = state.session.did().to_string();
                    let mut live_react = None;
                    if let Some(msg) = state.messages.iter_mut().find(|m| m.id == message_id) {
                        let was_reacted = msg
                            .reactions
                            .iter()
                            .any(|r| r.emoji == emoji && r.reacted_by_me);
                        let existing_custom = msg
                            .reactions
                            .iter()
                            .find(|r| r.emoji == emoji)
                            .and_then(|r| {
                                r.custom_emoji_uri
                                    .as_ref()
                                    .map(|u| (u.clone(), r.custom_emoji_cid.clone()))
                            });
                        let ce_for_toggle = existing_custom.or_else(|| resolved_custom.clone());
                        msg.toggle_reaction_with_custom(
                            &emoji,
                            ce_for_toggle
                                .as_ref()
                                .map(|(u, c)| (u.as_str(), c.as_deref())),
                        );
                        if !my_did.is_empty() {
                            if let Some(rx) = msg.reactions.iter_mut().find(|r| r.emoji == emoji) {
                                if was_reacted {
                                    rx.reactors.retain(|d| d != &my_did);
                                } else if !rx.reactors.iter().any(|d| d == &my_did) {
                                    rx.reactors.push(my_did);
                                }
                            }
                        }
                        live_react = Some((
                            msg.channel_id.clone(),
                            msg.author_did.clone(),
                            msg.id.clone(),
                            msg.uri.clone(),
                            was_reacted,
                            ce_for_toggle,
                        ));
                        if !was_reacted {
                            state.record_reaction_use(&emoji);
                        }
                        state.refresh_open_message_sheet(&message_id);
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::LightImpact,
                        });
                        state.commit_snapshot();
                        if !was_reacted {
                            workspace_cache_to_save = Some(state.to_workspace_cache());
                        }
                        persist_snapshot =
                            Some((state.active_channel_id.clone(), state.messages.clone()));
                        notify_gpui = true;
                        notify_host = true;
                    }
                    if state.auth_status == AuthStatus::SignedIn {
                        if let (
                            Some(space),
                            Some((channel_id, author_did, rkey, uri, was_reacted, custom_emoji)),
                        ) = (state.active_space().cloned(), live_react)
                        {
                            if was_reacted {
                                let known = state.my_reaction_rkeys.remove(&(
                                    channel_id.clone(),
                                    rkey.clone(),
                                    emoji.clone(),
                                ));
                                bg_job = Some(BgJob::RemoveReaction {
                                    space,
                                    channel_id,
                                    target_rkey: rkey,
                                    emoji,
                                    known_reaction_rkey: known,
                                });
                            } else {
                                bg_job = Some(BgJob::AddReaction {
                                    space,
                                    channel_id,
                                    author_did,
                                    rkey,
                                    uri,
                                    emoji,
                                    custom_emoji,
                                });
                            }
                        }
                    }
                }
                CanvasIntent::TapCustomEmoji { uri, shortcode } => {
                    let focused = state
                        .emoji_registry
                        .get(&uri)
                        .map(|em| custom_emoji_to_model(em, &state.media_cache))
                        .unwrap_or_else(|| CustomEmojiModel {
                            uri: uri.clone(),
                            cid: None,
                            name: shortcode.trim_matches(':').to_string(),
                            shortcode: shortcode.clone(),
                            image_url: None,
                            image_local_path: None,
                            alt: None,
                            pack_name: None,
                            animated: false,
                        });
                    let owner_did = state
                        .emoji_registry
                        .get(&uri)
                        .map(|em| em.owner_did.clone())
                        .filter(|d| !d.is_empty())
                        .or_else(|| {
                            uri.strip_prefix("at://")
                                .and_then(|rest| rest.split('/').next())
                                .map(str::to_string)
                        })
                        .unwrap_or_default();

                    let find_cached_pack = || -> Option<(EmojiPack, Vec<CustomEmoji>)> {
                        for (pack, emojis) in state.pack_cache.values() {
                            if pack.emoji_uris.iter().any(|u| u == &uri)
                                || emojis.iter().any(|e| e.uri == uri)
                            {
                                return Some((pack.clone(), emojis.clone()));
                            }
                        }
                        for pack in state
                            .followed_pack_views
                            .iter()
                            .chain(state.own_packs.iter())
                            .chain(state.space_packs.values().flat_map(|v| v.iter()))
                        {
                            if pack.emoji_uris.iter().any(|u| u == &uri) {
                                let emojis: Vec<CustomEmoji> = pack
                                    .emoji_uris
                                    .iter()
                                    .filter_map(|u| state.emoji_registry.get(u).cloned())
                                    .collect();
                                return Some((pack.clone(), emojis));
                            }
                        }
                        None
                    };

                    if let Some((pack, emojis)) = find_cached_pack() {
                        state.sheet_seq += 1;
                        let id = format!("sheet-emoji-pack-{}", state.sheet_seq);
                        let is_followed = state.followed_packs.contains_key(&pack.uri);
                        let pack_rkey = pack.uri.rsplit('/').next().unwrap_or("catalog");
                        let web_url = if !pack.owner_did.is_empty() {
                            Some(format!(
                                "https://colibri.social/emoji/{}/{}",
                                pack.owner_did, pack_rkey
                            ))
                        } else {
                            None
                        };
                        let payload = SheetPayload::EmojiPack {
                            pack_uri: pack.uri.clone(),
                            owner_did: pack.owner_did.clone(),
                            name: pack.name,
                            description: pack.description,
                            emojis: emojis
                                .iter()
                                .map(|e| custom_emoji_to_model(e, &state.media_cache))
                                .collect(),
                            focused_emoji: Some(focused),
                            is_followed,
                            is_loading: false,
                            is_updating: false,
                            error: None,
                            web_url,
                        };
                        let detent = SheetDetent::Large;
                        state.active_sheet = Some(ActiveSheetSnapshot {
                            id: id.clone(),
                            detent,
                            payload: payload.clone(),
                        });
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Selection,
                        });
                        state.pending_actions.push(UiAction::PresentSheet {
                            id,
                            detent,
                            payload,
                        });
                        state.commit_snapshot();
                        notify_gpui = true;
                        notify_host = true;
                    } else if !owner_did.is_empty() {
                        let pack_rkey = "catalog".to_string();
                        let (sheet_id, pack_uri) = state.present_emoji_pack_sheet(
                            owner_did.clone(),
                            pack_rkey.clone(),
                            None,
                            Some(focused),
                        );
                        state.commit_snapshot();
                        notify_gpui = true;
                        notify_host = true;
                        bg_job = Some(BgJob::LoadEmojiPack {
                            sheet_id: Some(sheet_id),
                            owner_did,
                            pack_rkey,
                            pack_uri,
                            web_url: None,
                            focused_emoji_uri: Some(uri),
                        });
                    }
                }
                CanvasIntent::OpenLink { url } => {
                    let trimmed = url.trim();
                    if let Some(ch_token) = trimmed
                        .strip_prefix('#')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        let matched_channel = state
                            .channels_by_space
                            .get(&state.active_space_id)
                            .and_then(|list| {
                                list.iter().find(|ch| {
                                    let tail = ch
                                        .id
                                        .rsplit_once('#')
                                        .map(|(_, f)| f)
                                        .or_else(|| ch.id.rsplit_once('/').map(|(_, t)| t))
                                        .unwrap_or(&ch.id);
                                    ch.name.trim_start_matches('#').eq_ignore_ascii_case(ch_token)
                                        || ch.id.eq_ignore_ascii_case(ch_token)
                                        || tail.eq_ignore_ascii_case(ch_token)
                                })
                            })
                            .map(|ch| ch.id.clone());

                        if let Some(target_ch_id) = matched_channel {
                            if target_ch_id == state.active_channel_id {
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Selection,
                                });
                                notify_host = true;
                            } else {
                                let prev_channel_id = state.active_channel_id.clone();
                                if !prev_channel_id.is_empty() && !state.messages.is_empty() {
                                    let prev_msgs = state.messages.clone();
                                    state.cache_channel_messages(prev_channel_id, prev_msgs);
                                }
                                state.active_channel_id = target_ch_id.clone();
                                state.reply_target = None;
                                state.editing_target = None;
                                state.pending_attachments.clear();
                                state.draft_revision += 1;
                                state.feed_banner = None;
                                if let Some(cached) =
                                    state.messages_by_channel.get(&target_ch_id).cloned()
                                {
                                    state.messages = cached;
                                    state.is_loading_messages = false;
                                } else if let Ok(disk) = self.local_store.load_messages(&target_ch_id)
                                {
                                    state.is_loading_messages = disk.is_empty()
                                        && state.auth_status == AuthStatus::SignedIn;
                                    state.messages = disk;
                                } else {
                                    state.messages.clear();
                                    state.is_loading_messages =
                                        state.auth_status == AuthStatus::SignedIn;
                                }
                                state.scroll_to_bottom_seq += 1;
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Selection,
                                });
                                state.commit_snapshot();
                                notify_gpui = true;
                                notify_host = true;
                                if state.auth_status == AuthStatus::SignedIn {
                                    if let Some(space) = state.active_space().cloned() {
                                        bg_job = Some(BgJob::LoadChannel {
                                            space,
                                            channel_id: target_ch_id,
                                        });
                                    }
                                }
                            }
                        }
                    } else {
                    match parse_colibri_internal_link(trimmed) {
                        Some(ColibriInternalLink::EmojiPack {
                            owner_did,
                            pack_rkey,
                        }) => {
                            let web_url = if trimmed.starts_with("https://")
                                || trimmed.starts_with("http://")
                            {
                                Some(trimmed.to_string())
                            } else {
                                Some(format!(
                                    "https://colibri.social/emoji/{owner_did}/{pack_rkey}"
                                ))
                            };
                            let (sheet_id, pack_uri) = state.present_emoji_pack_sheet(
                                owner_did.clone(),
                                pack_rkey.clone(),
                                web_url.clone(),
                                None,
                            );
                            let needs_load = !state.pack_cache.contains_key(&pack_uri);
                            state.commit_snapshot();
                            notify_gpui = true;
                            notify_host = true;
                            if needs_load {
                                bg_job = Some(BgJob::LoadEmojiPack {
                                    sheet_id: Some(sheet_id),
                                    owner_did,
                                    pack_rkey,
                                    pack_uri,
                                    web_url,
                                    focused_emoji_uri: None,
                                });
                            }
                        }
                        Some(ColibriInternalLink::MessageUri { uri, rkey }) => {
                            if let Some(found_id) = state
                                .messages
                                .iter()
                                .find(|m| m.uri == uri || m.id == rkey)
                                .map(|m| m.id.clone())
                            {
                                state.scroll_to_message_seq += 1;
                                state.scroll_to_message_id = Some(found_id);
                                state.feed_banner = None;
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Selection,
                                });
                                state.commit_snapshot();
                                notify_gpui = true;
                                notify_host = true;
                            } else if let Some((target_ch_id, found_id)) = state
                                .messages_by_channel
                                .iter()
                                .find_map(|(ch_id, msgs)| {
                                    msgs.iter()
                                        .find(|m| m.uri == uri || m.id == rkey)
                                        .map(|m| (ch_id.clone(), m.id.clone()))
                                })
                            {
                                let target_space_id = state
                                    .channels_by_space
                                    .iter()
                                    .find(|(_, chs)| chs.iter().any(|c| c.id == target_ch_id))
                                    .map(|(sid, _)| sid.clone());
                                if let Some(sid) = target_space_id {
                                    state.active_space_id = sid;
                                }
                                state.active_channel_id = target_ch_id.clone();
                                if let Some(msgs) =
                                    state.messages_by_channel.get(&target_ch_id).cloned()
                                {
                                    state.messages = msgs;
                                }
                                state.is_loading_messages = false;
                                state.feed_banner = None;
                                state.scroll_to_message_seq += 1;
                                state.scroll_to_message_id = Some(found_id);
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Selection,
                                });
                                state.commit_snapshot();
                                notify_gpui = true;
                                notify_host = true;
                            } else if state.auth_status == AuthStatus::SignedIn {
                                if let Some(space) = state.active_space().cloned() {
                                    let channel_id = state.active_channel_id.clone();
                                    if !channel_id.is_empty() {
                                        let start_cursor = state
                                            .next_cursor_by_channel
                                            .get(&channel_id)
                                            .cloned()
                                            .flatten();
                                        state.feed_banner =
                                            Some("Finding linked message…".to_string());
                                        state.commit_snapshot();
                                        notify_gpui = true;
                                        bg_job = Some(BgJob::FindMessage {
                                            space,
                                            channel_id,
                                            target_message_id: rkey,
                                            start_cursor,
                                        });
                                    }
                                }
                            }
                        }
                        Some(ColibriInternalLink::Navigate {
                            community,
                            channel,
                            message,
                        }) => {
                            let matched_space = if let Some(key) = community.as_deref() {
                                state
                                    .spaces
                                    .iter()
                                    .find(|s| {
                                        s.id == key
                                            || s.handle.eq_ignore_ascii_case(key)
                                            || s.name.eq_ignore_ascii_case(key)
                                    })
                                    .cloned()
                            } else if let Some(ch_key) = channel.as_deref() {
                                let space_id = state
                                    .channels_by_space
                                    .get(&state.active_space_id)
                                    .and_then(|list| {
                                        list.iter()
                                            .any(|c| channel_matches_key(c, ch_key))
                                            .then(|| state.active_space_id.clone())
                                    })
                                    .or_else(|| {
                                        state.channels_by_space.iter().find_map(|(sid, list)| {
                                            list.iter()
                                                .any(|c| channel_matches_key(c, ch_key))
                                                .then(|| sid.clone())
                                        })
                                    });
                                space_id.and_then(|sid| {
                                    state.spaces.iter().find(|s| s.id == sid).cloned()
                                })
                            } else {
                                None
                            };

                            if let Some(space) = matched_space {
                                let prev_space_id = state.active_space_id.clone();
                                let prev_channel_id = state.active_channel_id.clone();
                                if !prev_channel_id.is_empty() && !state.messages.is_empty() {
                                    let prev_msgs = state.messages.clone();
                                    state.cache_channel_messages(prev_channel_id.clone(), prev_msgs);
                                }

                                let space_changed = prev_space_id != space.id;
                                state.active_space_id = space.id.clone();

                                let has_channels = state
                                    .channels_by_space
                                    .get(&space.id)
                                    .is_some_and(|l| !l.is_empty());

                                let target_channel = state.channels_by_space.get(&space.id).and_then(
                                    |list| {
                                        if let Some(key) = channel.as_deref() {
                                            list.iter().find(|c| channel_matches_key(c, key))
                                        } else if space_changed {
                                            list.iter()
                                                .find(|c| c.kind == ChannelKind::Text)
                                                .or_else(|| list.first())
                                        } else {
                                            list.iter().find(|c| c.id == prev_channel_id)
                                        }
                                        .map(|c| c.id.clone())
                                    },
                                );

                                let mut channel_changed = false;
                                if let Some(ch_id) = target_channel {
                                    if ch_id != prev_channel_id || space_changed {
                                        channel_changed = true;
                                        state.active_channel_id = ch_id.clone();
                                        state.reply_target = None;
                                        state.editing_target = None;
                                        state.pending_attachments.clear();
                                        state.draft_revision += 1;
                                        if let Some(cached) =
                                            state.messages_by_channel.get(&ch_id).cloned()
                                        {
                                            state.messages = cached;
                                            state.is_loading_messages = false;
                                        } else if let Ok(disk) =
                                            self.local_store.load_messages(&ch_id)
                                        {
                                            state.is_loading_messages = disk.is_empty()
                                                && state.auth_status == AuthStatus::SignedIn;
                                            state.messages = disk;
                                        } else {
                                            state.messages.clear();
                                            state.is_loading_messages =
                                                state.auth_status == AuthStatus::SignedIn;
                                        }
                                    }
                                }

                                let mut jumped_to_msg = false;
                                if let Some(msg_ref) = message {
                                    if let Some(found_id) = state
                                        .messages
                                        .iter()
                                        .find(|m| m.id == msg_ref || m.uri == msg_ref)
                                        .map(|m| m.id.clone())
                                    {
                                        state.scroll_to_message_seq += 1;
                                        state.scroll_to_message_id = Some(found_id);
                                        state.feed_banner = None;
                                        jumped_to_msg = true;
                                    } else if state.auth_status == AuthStatus::SignedIn
                                        && !state.active_channel_id.is_empty()
                                    {
                                        let ch_id = state.active_channel_id.clone();
                                        let start_cursor = state
                                            .next_cursor_by_channel
                                            .get(&ch_id)
                                            .cloned()
                                            .flatten();
                                        state.feed_banner =
                                            Some("Finding linked message…".to_string());
                                        bg_job = Some(BgJob::FindMessage {
                                            space: space.clone(),
                                            channel_id: ch_id,
                                            target_message_id: msg_ref,
                                            start_cursor,
                                        });
                                    }
                                }

                                if bg_job.is_none() && state.auth_status == AuthStatus::SignedIn {
                                    if space_changed && !has_channels {
                                        bg_job = Some(BgJob::LoadSpace { space });
                                    } else if channel_changed && !jumped_to_msg {
                                        let ch_id = state.active_channel_id.clone();
                                        bg_job = Some(BgJob::LoadChannel {
                                            space,
                                            channel_id: ch_id,
                                        });
                                    }
                                }

                                if channel_changed && !jumped_to_msg && bg_job.is_none() {
                                    state.scroll_to_bottom_seq += 1;
                                }

                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Selection,
                                });
                                state.commit_snapshot();
                                notify_gpui = true;
                                notify_host = true;
                            } else if trimmed.starts_with("https://")
                                || trimmed.starts_with("http://")
                            {
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Selection,
                                });
                                state.pending_actions.push(UiAction::OpenExternalUrl {
                                    url: trimmed.to_string(),
                                });
                                notify_host = true;
                            }
                        }
                        Some(ColibriInternalLink::Invite {
                            code,
                            community,
                            url,
                        }) => {
                            if state.auth_status != AuthStatus::SignedIn {
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Selection,
                                });
                                state.pending_actions.push(UiAction::OpenExternalUrl { url });
                                notify_host = true;
                            } else {
                                let cached = state.invite_cache.get(&code).cloned();
                                let known_community_did = cached
                                    .as_ref()
                                    .map(|inv| inv.community_did.clone())
                                    .or_else(|| community.clone());
                                let already_member_space =
                                    known_community_did.as_deref().and_then(|did| {
                                        state.spaces.iter().find(|s| s.id == did).cloned()
                                    });
                                if let Some(space) = already_member_space {
                                    let prev_channel_id = state.active_channel_id.clone();
                                    if !prev_channel_id.is_empty() && !state.messages.is_empty() {
                                        let prev_msgs = state.messages.clone();
                                        state.cache_channel_messages(prev_channel_id, prev_msgs);
                                    }
                                    state.active_space_id = space.id.clone();
                                    state.reply_target = None;
                                    state.editing_target = None;
                                    state.pending_attachments.clear();
                                    state.draft_revision += 1;
                                    if let Some(ch) = state
                                        .channels_by_space
                                        .get(&space.id)
                                        .and_then(|list| {
                                            list.iter()
                                                .find(|c| c.kind == ChannelKind::Text)
                                                .or_else(|| list.first())
                                        })
                                        .cloned()
                                    {
                                        state.active_channel_id = ch.id.clone();
                                        state.messages = state
                                            .messages_by_channel
                                            .get(&ch.id)
                                            .cloned()
                                            .unwrap_or_default();
                                        state.is_loading_messages = state.messages.is_empty();
                                        state.scroll_to_bottom_seq += 1;
                                        bg_job = Some(BgJob::LoadChannel {
                                            space,
                                            channel_id: ch.id,
                                        });
                                    } else {
                                        state.active_channel_id.clear();
                                        state.messages.clear();
                                        state.is_loading_messages = true;
                                        bg_job = Some(BgJob::LoadSpace { space });
                                    }
                                    state.pending_actions.push(UiAction::TriggerHaptic {
                                        kind: HapticKind::Selection,
                                    });
                                    state.commit_snapshot();
                                    notify_gpui = true;
                                    notify_host = true;
                                } else if !state.invite_joining.contains(&code) {
                                    state.invite_joining.insert(code.clone());
                                    state.invite_status.remove(&code);
                                    state.pending_actions.push(UiAction::TriggerHaptic {
                                        kind: HapticKind::Selection,
                                    });
                                    state.commit_snapshot();
                                    notify_gpui = true;
                                    notify_host = true;
                                    bg_job = Some(BgJob::JoinInvitation {
                                        code,
                                        community_did: known_community_did,
                                    });
                                }
                            }
                        }
                        None => {
                            if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Selection,
                                });
                                state.pending_actions.push(UiAction::OpenExternalUrl {
                                    url: trimmed.to_string(),
                                });
                                notify_host = true;
                            }
                        }
                    }
                    }
                }
                CanvasIntent::OpenVideo { url, title } => {
                    let trimmed = url.trim();
                    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Selection,
                        });
                        state.pending_actions.push(UiAction::PlayVideo {
                            url: trimmed.to_string(),
                            title,
                        });
                        notify_host = true;
                    }
                }
                CanvasIntent::OpenImage { url, title, alt } => {
                    let trimmed = url.trim();
                    if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Selection,
                        });
                        state.pending_actions.push(UiAction::OpenImage {
                            url: trimmed.to_string(),
                            title,
                            alt,
                        });
                        notify_host = true;
                    }
                }
                CanvasIntent::CopyText { text } => {
                    if !text.is_empty() {
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Selection,
                        });
                        state.pending_actions.push(UiAction::CopyToClipboard { text });
                        notify_host = true;
                    }
                }
                CanvasIntent::HydrateInvite { code, community } => {
                    let trimmed = code.trim();
                    if state.auth_status == AuthStatus::SignedIn
                        && !trimmed.is_empty()
                        && !state.invite_cache.contains_key(trimmed)
                        && state.invite_loading.insert(trimmed.to_string())
                    {
                        bg_job = Some(BgJob::LoadInvitation {
                            code: trimmed.to_string(),
                            community,
                        });
                    }
                }
                CanvasIntent::HydrateEmojiPack {
                    owner_did,
                    pack_rkey,
                } => {
                    let owner = owner_did.trim();
                    let rkey = pack_rkey.trim();
                    if state.auth_status == AuthStatus::SignedIn
                        && !owner.is_empty()
                        && !rkey.is_empty()
                    {
                        let pack_uri = format!("at://{owner}/blue.moji.packs.pack/{rkey}");
                        let suffix = format!("/{rkey}");
                        let already_cached = state.pack_cache.contains_key(&pack_uri)
                            || state.pack_cache.values().any(|(p, _)| {
                                p.owner_did == owner && p.uri.ends_with(&suffix)
                            });
                        if !already_cached && state.pack_loading.insert(pack_uri.clone()) {
                            bg_job = Some(BgJob::LoadEmojiPack {
                                sheet_id: None,
                                owner_did: owner.to_string(),
                                pack_rkey: rkey.to_string(),
                                pack_uri,
                                web_url: None,
                                focused_emoji_uri: None,
                            });
                        }
                    }
                }
                CanvasIntent::InspectReactions {
                    message_id,
                    initial_emoji,
                } => {
                    bg_job = state.present_reactions_sheet(&message_id, initial_emoji);
                    state.commit_snapshot();
                    notify_gpui = true;
                    notify_host = true;
                }
                CanvasIntent::TapAuthor { did } => {
                    bg_job = state.present_user_profile_sheet(&did);
                    state.commit_snapshot();
                    notify_gpui = true;
                    notify_host = true;
                }
                CanvasIntent::RetrySend { local_id } => {
                    let retry_job = if let Some(rec) = state.outgoing_messages.get_mut(&local_id) {
                        if rec.state == DeliveryStateModel::Failed {
                            rec.state = DeliveryStateModel::Sending;
                            rec.error = None;
                            Some(BgJob::SendMessage {
                                space: rec.space.clone(),
                                channel_id: rec.channel_id.clone(),
                                text: rec.text.clone(),
                                facets: rec.facets.clone(),
                                parent_uri: rec.parent_uri.clone(),
                                attachments: rec.attachments.clone(),
                                local_id,
                            })
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(job) = retry_job {
                        state.feed_banner = None;
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::LightImpact,
                        });
                        state.commit_snapshot();
                        bg_job = Some(job);
                        notify_gpui = true;
                        notify_host = true;
                    }
                }
                CanvasIntent::DismissFailedSend { local_id } => {
                    let ch_id = state.outgoing_messages.remove(&local_id).map(|r| r.channel_id);
                    state.messages.retain(|m| m.id != local_id);
                    if let Some(ch) = ch_id {
                        if let Some(cached) = state.messages_by_channel.get_mut(&ch) {
                            cached.retain(|m| m.id != local_id);
                        }
                    }
                    state.pending_actions.push(UiAction::TriggerHaptic {
                        kind: HapticKind::Selection,
                    });
                    state.commit_snapshot();
                    notify_gpui = true;
                    notify_host = true;
                }
                CanvasIntent::OpenThread { thread_id } => {
                    let space_id = state.active_space_id.clone();
                    bg_job = state.switch_to_channel(
                        space_id,
                        thread_id,
                        &self.demo_client,
                        &self.local_store,
                    );
                    notify_gpui = true;
                    notify_host = true;
                }
                CanvasIntent::TapChannelHeader => {
                    state.present_channel_sheet();
                    state.commit_snapshot();
                    notify_gpui = true;
                    notify_host = true;
                }
                CanvasIntent::LoadOlderMessages => {
                    if !state.is_loading_messages && state.auth_status == AuthStatus::SignedIn {
                        let channel_id = state.active_channel_id.clone();
                        let cursor = state
                            .next_cursor_by_channel
                            .get(&channel_id)
                            .cloned()
                            .flatten();
                        if let (Some(space), Some(cursor)) = (state.active_space().cloned(), cursor)
                        {
                            state.is_loading_messages = true;
                            state.commit_snapshot();
                            notify_gpui = true;
                            bg_job = Some(BgJob::LoadOlderMessages {
                                space,
                                channel_id,
                                cursor,
                            });
                        }
                    }
                }
                CanvasIntent::ScrolledNearBottom(near_bottom) => {
                    state.near_bottom = near_bottom;
                    if near_bottom {
                        let ch_id = state.active_channel_id.clone();
                        let has_unread = state
                            .unread_by_channel
                            .get(&ch_id)
                            .is_some_and(|u| u.has_unread);
                        if has_unread {
                            bg_job = state.mark_channel_read(&ch_id);
                            state.commit_snapshot();
                            notify_gpui = true;
                            notify_host = true;
                        }
                    }
                }
            }
        }

        if let Some((channel_id, messages)) = persist_snapshot {
            self.inner
                .lock()
                .messages_by_channel
                .insert(channel_id.clone(), messages.clone());
            self.save_messages_async(channel_id, messages);
        }
        if let Some(cache) = workspace_cache_to_save {
            self.save_workspace_cache_async(cache);
        }
        if notify_gpui {
            self.wake_gpui();
        }
        if notify_host {
            self.wake_host();
        }
        if let Some(job) = bg_job {
            self.run_bg_job(job);
        }
    }

}
