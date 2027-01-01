use super::*;

impl InnerState {
    pub(super) fn apply_live_sync_update(
        &mut self,
        update: LiveSyncUpdate,
        demo_client: &MockColaClient,
        local_store: &Arc<dyn LocalStore>,
    ) -> LiveSyncOutcome {
        let mut out = LiveSyncOutcome::default();
        let my_did = self.session.did().to_string();

        match update {
            LiveSyncUpdate::Connected | LiveSyncUpdate::Disconnected(_) => {}
            LiveSyncUpdate::MessageCreated {
                channel_id,
                message,
            } => {
                if self.active_channel_id == channel_id
                    && !self.messages.iter().any(|m| m.id == message.id)
                {
                    let has_missing = collect_message_emoji_uris(std::slice::from_ref(&message))
                        .into_iter()
                        .any(|u| !self.emoji_registry.contains_key(&u));
                    if has_missing {
                        out.missing_emoji_msgs.push(message.clone());
                    }
                    let matched_local_id = if message.author_did == my_did {
                        self.outgoing_messages
                            .iter()
                            .find(|(_, rec)| {
                                rec.channel_id == channel_id
                                    && rec.state == DeliveryStateModel::Sending
                                    && rec.text == message.text
                            })
                            .map(|(k, _)| k.clone())
                    } else {
                        None
                    };
                    if let Some(local_id) = matched_local_id {
                        self.outgoing_messages.remove(&local_id);
                        if let Some(slot) = self.messages.iter_mut().find(|m| m.id == local_id) {
                            *slot = message.clone();
                        } else {
                            self.messages.push(message.clone());
                        }
                        if let Some(cached) = self.messages_by_channel.get_mut(&channel_id) {
                            if let Some(slot) = cached.iter_mut().find(|m| m.id == local_id) {
                                *slot = message.clone();
                            }
                        }
                    } else {
                        self.messages.push(message.clone());
                        if let Some(cached) = self.messages_by_channel.get_mut(&channel_id) {
                            if !cached.iter().any(|m| m.id == message.id) {
                                cached.push(message.clone());
                            }
                        }
                    }
                    if let Some(list) = self.typing_by_channel.get_mut(&channel_id) {
                        list.retain(|(d, _)| d != &message.author_did);
                    }
                    if self.near_bottom && message.author_did != my_did {
                        if let Some(job) = self.mark_channel_read(&channel_id) {
                            out.follow_up_jobs.push(job);
                        }
                    }
                    self.scroll_to_bottom_seq += 1;
                    self.commit_snapshot();
                    out.changed = true;
                    out.needs_media = true;
                } else if self.active_channel_id != channel_id && message.author_did != my_did {
                    let mentions_me = message.facets.iter().any(|f| {
                        f.features.iter().any(|feat| {
                            matches!(feat, FacetFeature::Mention { did } if did == &my_did)
                        })
                    });
                    if let Some(cached) = self.messages_by_channel.get_mut(&channel_id) {
                        if !cached.iter().any(|m| m.id == message.id) {
                            cached.push(message.clone());
                        }
                    }
                    let entry = self
                        .unread_by_channel
                        .entry(channel_id)
                        .or_insert_with(|| UnreadStatus {
                            channel_id: message.channel_id.clone(),
                            has_unread: false,
                            unread_mentions: 0,
                            cursor: None,
                        });
                    entry.has_unread = true;
                    if mentions_me {
                        entry.unread_mentions = entry.unread_mentions.saturating_add(1);
                    }
                    self.commit_snapshot();
                    out.changed = true;
                }
            }
            LiveSyncUpdate::MessageUpdated {
                channel_id,
                message,
            } => {
                let mut updated_cached = false;
                if let Some(cached) = self.messages_by_channel.get_mut(&channel_id) {
                    if let Some(slot) = cached.iter_mut().find(|m| m.id == message.id) {
                        *slot = message.clone();
                        updated_cached = true;
                    }
                }
                if self.active_channel_id == channel_id {
                    let has_missing = collect_message_emoji_uris(std::slice::from_ref(&message))
                        .into_iter()
                        .any(|u| !self.emoji_registry.contains_key(&u));
                    if let Some(slot) = self.messages.iter_mut().find(|m| m.id == message.id) {
                        if has_missing {
                            out.missing_emoji_msgs.push(message.clone());
                        }
                        *slot = message.clone();
                        self.refresh_open_message_sheet(&message.id);
                        self.commit_snapshot();
                        out.changed = true;
                        out.needs_media = true;
                    }
                } else if updated_cached && self.is_thread_anchored_in_active_channel(&channel_id) {
                    self.commit_snapshot();
                    out.changed = true;
                }
            }
            LiveSyncUpdate::MessageDeleted { channel_id, rkey } => {
                let mut deleted_cached = false;
                if let Some(cached) = self.messages_by_channel.get_mut(&channel_id) {
                    let before = cached.len();
                    cached.retain(|m| m.id != rkey);
                    deleted_cached = cached.len() != before;
                }
                if self.active_channel_id == channel_id {
                    let before = self.messages.len();
                    self.messages.retain(|m| m.id != rkey);
                    if self.messages.len() != before {
                        self.commit_snapshot();
                        out.changed = true;
                    }
                } else if deleted_cached && self.is_thread_anchored_in_active_channel(&channel_id) {
                    self.commit_snapshot();
                    out.changed = true;
                }
            }
            LiveSyncUpdate::ReactionChanged {
                channel_id,
                target_rkey,
                emoji,
                added,
                actor_did,
            } => {
                let custom = if added {
                    resolve_custom_emoji_by_shortcode(&self.emoji_registry, &emoji)
                } else {
                    None
                };
                let is_me = !my_did.is_empty() && actor_did == my_did;
                let apply_to_msg = |msg: &mut Message| -> bool {
                    if let Some(rx) = msg.reactions.iter_mut().find(|r| r.emoji == emoji) {
                        if added {
                            if !actor_did.is_empty() && rx.reactors.iter().any(|d| d == &actor_did)
                            {
                                if is_me && !rx.reacted_by_me {
                                    rx.reacted_by_me = true;
                                    return true;
                                }
                                return false;
                            }
                            rx.count += 1;
                            if is_me {
                                rx.reacted_by_me = true;
                            }
                            if !actor_did.is_empty() {
                                rx.reactors.push(actor_did.clone());
                            }
                            true
                        } else {
                            let had_actor =
                                !actor_did.is_empty() && rx.reactors.iter().any(|d| d == &actor_did);
                            if is_me && !rx.reacted_by_me && !had_actor {
                                return false;
                            }
                            if !is_me && !actor_did.is_empty() && !had_actor {
                                return false;
                            }
                            rx.count = rx.count.saturating_sub(1);
                            if is_me {
                                rx.reacted_by_me = false;
                            }
                            if !actor_did.is_empty() {
                                rx.reactors.retain(|d| d != &actor_did);
                            }
                            msg.reactions.retain(|r| r.count > 0);
                            true
                        }
                    } else if added {
                        let reactors = if actor_did.is_empty() {
                            Vec::new()
                        } else {
                            vec![actor_did.clone()]
                        };
                        msg.reactions.push(cola_core::Reaction {
                            emoji: emoji.clone(),
                            count: 1,
                            reacted_by_me: is_me,
                            custom_emoji_uri: custom.as_ref().map(|(u, _)| u.clone()),
                            custom_emoji_cid: custom.as_ref().and_then(|(_, c)| c.clone()),
                            reactors,
                            bridged_reactors: Vec::new(),
                        });
                        true
                    } else {
                        false
                    }
                };
                if let Some(cached) = self.messages_by_channel.get_mut(&channel_id) {
                    if let Some(msg) = cached.iter_mut().find(|m| m.id == target_rkey) {
                        let _ = apply_to_msg(msg);
                    }
                }
                if self.active_channel_id == channel_id {
                    if let Some(msg) = self.messages.iter_mut().find(|m| m.id == target_rkey) {
                        if apply_to_msg(msg) {
                            self.refresh_open_message_sheet(&target_rkey);
                            self.commit_snapshot();
                            out.changed = true;
                        }
                    }
                }
            }
            LiveSyncUpdate::ThreadUpserted { space_id, thread } => {
                let entry = self.threads_by_space.entry(space_id).or_default();
                if let Some(slot) = entry.iter_mut().find(|t| t.id == thread.id) {
                    *slot = thread;
                } else {
                    entry.insert(0, thread);
                }
                self.refresh_open_channel_sheet();
                self.commit_snapshot();
                out.changed = true;
            }
            LiveSyncUpdate::ThreadDeleted {
                space_id,
                thread_id,
            } => {
                let parent_ch = self
                    .threads_by_space
                    .get(&space_id)
                    .and_then(|list| list.iter().find(|t| t.id == thread_id))
                    .map(|t| t.channel_id.clone());
                if let Some(list) = self.threads_by_space.get_mut(&space_id) {
                    list.retain(|t| t.id != thread_id);
                }
                if self.active_channel_id == thread_id {
                    let fallback = parent_ch.or_else(|| {
                        self.channels_by_space
                            .get(&space_id)
                            .and_then(|chs| chs.first())
                            .map(|c| c.id.clone())
                    });
                    if let Some(target_ch) = fallback {
                        self.switch_to_channel(
                            space_id,
                            target_ch.clone(),
                            demo_client,
                            local_store,
                        );
                        out.switch_live_channel = Some(target_ch);
                    }
                    self.feed_banner = Some("Thread was deleted".to_string());
                }
                self.commit_snapshot();
                out.changed = true;
            }
            LiveSyncUpdate::ThreadActivity {
                space_id,
                thread_id,
                last_activity_at,
            } => {
                let is_viewing = self.active_channel_id == thread_id;
                if let Some(list) = self.threads_by_space.get_mut(&space_id) {
                    if let Some(t) = list.iter_mut().find(|t| t.id == thread_id) {
                        if !last_activity_at.is_empty() {
                            t.last_activity_at = last_activity_at;
                        }
                        t.message_count = t.message_count.saturating_add(1);
                        if !is_viewing {
                            t.has_unread = true;
                        }
                        self.commit_snapshot();
                        out.changed = true;
                    }
                }
            }
            LiveSyncUpdate::Typing { channel_id, did } => {
                if did != my_did && !did.is_empty() {
                    let now = std::time::Instant::now();
                    let entry = self
                        .typing_by_channel
                        .entry(channel_id.clone())
                        .or_default();
                    entry.retain(|(d, ts)| d != &did && ts.elapsed() < Duration::from_secs(6));
                    entry.push((did, now));
                    if self.active_channel_id == channel_id {
                        self.commit_snapshot();
                        out.changed = true;
                    }
                    out.typing_prune_channel = Some(channel_id);
                }
            }
            LiveSyncUpdate::PresenceChanged {
                did,
                online_state,
                status_text,
                status_emoji,
            } => {
                let mut any = false;
                for list in self.members_by_space.values_mut() {
                    for m in list.iter_mut() {
                        if m.did == did && m.online_state != online_state {
                            m.online_state = online_state.clone();
                            any = true;
                        }
                    }
                }
                if let Some(cached) = self.profile_cache.get_mut(&did) {
                    cached.online_state = online_state.clone();
                    cached.status_text = status_text.clone();
                    cached.status_emoji = status_emoji.clone();
                    any = true;
                }
                if did == my_did {
                    let cur_name = self.session.display_name().to_string();
                    let cur_bio = self.session.description().to_string();
                    let cur_pronouns = self.session.pronouns().to_string();
                    let cur_accent = self.session.accent_color().map(str::to_string);
                    let cur_banner = self.session.banner_color().map(str::to_string);
                    let cur_sync = self.session.sync_bluesky();
                    let cur_avatar = self.session.avatar_url().map(str::to_string);
                    self.apply_session_profile_fields(
                        cur_name,
                        cur_bio,
                        cur_pronouns,
                        cur_accent,
                        cur_banner,
                        cur_sync,
                        cur_avatar,
                        false,
                        online_state,
                        status_text,
                        status_emoji,
                    );
                    any = true;
                }
                if any {
                    self.refresh_open_profile_sheets();
                    self.commit_snapshot();
                    out.changed = true;
                }
            }
            LiveSyncUpdate::ReadCursorUpdated { space_id, cursors } => {
                let mut any = false;
                let mut matched_ids: Vec<(String, String)> = Vec::new();
                if let Some(chs) = self.channels_by_space.get(&space_id) {
                    for (rkey, cur) in &cursors {
                        if let Some(c) = chs
                            .iter()
                            .find(|c| channel_space_key(&c.id) == rkey.as_str())
                        {
                            matched_ids.push((c.id.clone(), cur.clone()));
                        }
                    }
                }
                if let Some(ths) = self.threads_by_space.get(&space_id) {
                    for (rkey, cur) in &cursors {
                        if let Some(t) = ths
                            .iter()
                            .find(|t| channel_space_key(&t.id) == rkey.as_str())
                        {
                            matched_ids.push((t.id.clone(), cur.clone()));
                        }
                    }
                }
                for (ch_id, cur) in matched_ids {
                    let entry = self
                        .unread_by_channel
                        .entry(ch_id.clone())
                        .or_insert_with(|| UnreadStatus {
                            channel_id: ch_id,
                            has_unread: false,
                            unread_mentions: 0,
                            cursor: None,
                        });
                    entry.has_unread = false;
                    entry.unread_mentions = 0;
                    entry.cursor = Some(cur);
                    any = true;
                }
                if any {
                    self.commit_snapshot();
                    out.changed = true;
                }
            }
            LiveSyncUpdate::CommunityUpserted { mut space } => {
                let space_id = space.id.clone();
                if let Some(existing) = self.spaces.iter_mut().find(|s| s.id == space_id) {
                    if space.managing_app.is_empty() {
                        space.managing_app = existing.managing_app.clone();
                    }
                    *existing = space;
                } else {
                    self.spaces.push(space);
                    out.update_subscribed_communities = Some(
                        self.spaces
                            .iter()
                            .map(|s| s.id.clone())
                            .collect(),
                    );
                }
                self.refresh_open_admin_sheet(&space_id);
                self.commit_snapshot();
                out.workspace_cache_to_save = Some(self.to_workspace_cache());
                out.changed = true;
                out.needs_media = true;
            }
            LiveSyncUpdate::CommunityDeleted { space_id } => {
                let next_space = self.remove_space_locally(&space_id);
                let next_ch = self.active_channel_id.clone();
                out.update_subscribed_communities = Some(
                    self.spaces
                        .iter()
                        .map(|s| s.id.clone())
                        .collect(),
                );
                if let Some(sp) = next_space {
                    out.follow_up_jobs.push(BgJob::LoadSpace { space: sp });
                } else if !next_ch.is_empty() {
                    out.switch_live_channel = Some(next_ch);
                }
                self.commit_snapshot();
                out.workspace_cache_to_save = Some(self.to_workspace_cache());
                out.changed = true;
            }
            LiveSyncUpdate::ChannelUpserted {
                space_id,
                mut channel,
            } => {
                let cat_name = channel.category_id.as_ref().and_then(|rkey| {
                    self.categories_by_space
                        .get(&space_id)
                        .and_then(|cats| cats.iter().find(|c| &c.rkey == rkey))
                        .map(|c| c.name.clone())
                });
                let entry = self.channels_by_space.entry(space_id.clone()).or_default();
                if let Some(existing) = entry.iter_mut().find(|c| c.id == channel.id) {
                    if channel.position == 0 && existing.position != 0 {
                        channel.position = existing.position;
                    }
                    if existing.category_id == channel.category_id {
                        channel.category_order = existing.category_order;
                    }
                    channel.category_name = cat_name.or_else(|| existing.category_name.clone());
                    *existing = channel;
                } else {
                    channel.category_name = cat_name;
                    entry.push(channel);
                }
                if !self.admin_busy {
                    if let Some(sp) = self.spaces.iter().find(|s| s.id == space_id).cloned() {
                        out.follow_up_jobs
                            .push(BgJob::RefreshSpaceStructure { space: sp });
                    }
                }
                self.refresh_open_channel_sheet();
                self.refresh_open_admin_sheet(&space_id);
                self.commit_snapshot();
                out.workspace_cache_to_save = Some(self.to_workspace_cache());
                out.changed = true;
            }
            LiveSyncUpdate::ChannelDeleted {
                space_id,
                channel_id,
            } => {
                if let Some(chs) = self.channels_by_space.get_mut(&space_id) {
                    chs.retain(|c| c.id != channel_id);
                }
                self.messages_by_channel.remove(&channel_id);
                self.unread_by_channel.remove(&channel_id);
                self.unread_divider_cursor_by_channel.remove(&channel_id);
                self.next_cursor_by_channel.remove(&channel_id);
                if self.active_channel_id == channel_id {
                    let fallback = self
                        .channels_by_space
                        .get(&space_id)
                        .and_then(|chs| {
                            chs.iter()
                                .find(|c| c.kind == ChannelKind::Text)
                                .or_else(|| chs.first())
                                .map(|c| c.id.clone())
                        });
                    if let Some(target_ch) = fallback {
                        self.switch_to_channel(
                            space_id.clone(),
                            target_ch.clone(),
                            demo_client,
                            local_store,
                        );
                        out.switch_live_channel = Some(target_ch);
                    } else {
                        self.active_channel_id.clear();
                        self.messages.clear();
                        self.is_loading_messages = false;
                    }
                    self.feed_banner = Some("Channel was deleted".to_string());
                }
                self.refresh_open_admin_sheet(&space_id);
                self.commit_snapshot();
                out.workspace_cache_to_save = Some(self.to_workspace_cache());
                out.changed = true;
            }
            LiveSyncUpdate::CategoryChanged {
                space_id,
                event,
                rkey,
                name,
                channels,
            } => {
                if event == "delete" {
                    if let Some(rk) = rkey {
                        if let Some(cats) = self.categories_by_space.get_mut(&space_id) {
                            cats.retain(|c| c.rkey != rk);
                        }
                        if let Some(chs) = self.channels_by_space.get_mut(&space_id) {
                            for ch in chs.iter_mut() {
                                if ch.category_id.as_deref() == Some(rk.as_str()) {
                                    ch.category_id = None;
                                    ch.category_name = None;
                                    ch.category_order = 0;
                                }
                            }
                        }
                    }
                } else if let Some(rk) = rkey {
                    let cat_name = name.unwrap_or_default();
                    let cats = self
                        .categories_by_space
                        .entry(space_id.clone())
                        .or_default();
                    let cat_order = if let Some(existing) = cats.iter_mut().find(|c| c.rkey == rk) {
                        if !cat_name.is_empty() {
                            existing.name = cat_name.clone();
                        }
                        existing.position
                    } else {
                        let next_pos = cats.len() as i32;
                        cats.push(SpaceCategory {
                            rkey: rk.clone(),
                            name: cat_name.clone(),
                            position: next_pos,
                        });
                        next_pos
                    };
                    if !channels.is_empty() && !self.admin_busy {
                        let chs = self.channels_by_space.entry(space_id.clone()).or_default();
                        for (idx, mut ch) in channels.into_iter().enumerate() {
                            ch.category_id = Some(rk.clone());
                            if !cat_name.is_empty() {
                                ch.category_name = Some(cat_name.clone());
                            }
                            ch.category_order = cat_order;
                            ch.position = idx as i32;
                            if let Some(existing) = chs.iter_mut().find(|c| c.id == ch.id) {
                                *existing = ch;
                            } else {
                                chs.push(ch);
                            }
                        }
                    } else if !cat_name.is_empty() {
                        if let Some(chs) = self.channels_by_space.get_mut(&space_id) {
                            for ch in chs.iter_mut() {
                                if ch.category_id.as_deref() == Some(rk.as_str()) {
                                    ch.category_name = Some(cat_name.clone());
                                }
                            }
                        }
                    }
                }
                if !self.admin_busy {
                    if let Some(sp) = self.spaces.iter().find(|s| s.id == space_id).cloned() {
                        out.follow_up_jobs
                            .push(BgJob::RefreshSpaceStructure { space: sp });
                    }
                }
                self.refresh_open_channel_sheet();
                self.refresh_open_admin_sheet(&space_id);
                self.commit_snapshot();
                out.workspace_cache_to_save = Some(self.to_workspace_cache());
                out.changed = true;
            }
            LiveSyncUpdate::RoleUpserted { space_id, role } => {
                let entry = self.roles_by_space.entry(space_id.clone()).or_default();
                if let Some(existing) = entry.iter_mut().find(|r| r.rkey == role.rkey) {
                    *existing = role;
                } else {
                    entry.push(role);
                }
                entry.sort_by(|a, b| b.position.cmp(&a.position));
                self.refresh_open_admin_sheet(&space_id);
                self.refresh_open_profile_sheets();
                self.commit_snapshot();
                out.changed = true;
            }
            LiveSyncUpdate::RoleDeleted { space_id, rkey } => {
                if let Some(roles) = self.roles_by_space.get_mut(&space_id) {
                    roles.retain(|r| r.rkey != rkey);
                }
                if let Some(members) = self.members_by_space.get_mut(&space_id) {
                    for m in members.iter_mut() {
                        m.roles.retain(|r| r != &rkey);
                    }
                }
                self.refresh_open_admin_sheet(&space_id);
                self.refresh_open_profile_sheets();
                self.commit_snapshot();
                out.changed = true;
            }
            LiveSyncUpdate::MemberChanged {
                space_id,
                event,
                member,
                subject_did,
            } => {
                if event == "leave" {
                    if let Some(did) = subject_did {
                        if did == my_did {
                            let next_space = self.remove_space_locally(&space_id);
                            let next_ch = self.active_channel_id.clone();
                            out.update_subscribed_communities = Some(
                                self.spaces.iter().map(|s| s.id.clone()).collect(),
                            );
                            if let Some(sp) = next_space {
                                out.follow_up_jobs.push(BgJob::LoadSpace { space: sp });
                            } else if !next_ch.is_empty() {
                                out.switch_live_channel = Some(next_ch);
                            }
                            out.workspace_cache_to_save = Some(self.to_workspace_cache());
                        } else {
                            if let Some(list) = self.members_by_space.get_mut(&space_id) {
                                let before = list.len();
                                list.retain(|m| m.did != did);
                                if list.len() != before {
                                    if let Some(sp) =
                                        self.spaces.iter_mut().find(|s| s.id == space_id)
                                    {
                                        sp.member_count = sp.member_count.saturating_sub(1);
                                    }
                                }
                            }
                            self.refresh_open_admin_sheet(&space_id);
                            self.refresh_open_profile_sheets();
                        }
                        self.commit_snapshot();
                        out.changed = true;
                    }
                } else if let Some(m) = member {
                    let list = self.members_by_space.entry(space_id.clone()).or_default();
                    if let Some(existing) = list.iter_mut().find(|x| x.did == m.did) {
                        *existing = m;
                    } else {
                        list.push(m);
                        if event == "join" {
                            if let Some(sp) = self.spaces.iter_mut().find(|s| s.id == space_id) {
                                sp.member_count = sp.member_count.saturating_add(1);
                            }
                        }
                    }
                    self.refresh_open_admin_sheet(&space_id);
                    self.refresh_open_profile_sheets();
                    self.commit_snapshot();
                    out.changed = true;
                    out.needs_media = true;
                }
            }
            LiveSyncUpdate::ApplicationChanged {
                space_id,
                event,
                subject_did,
                application,
            } => {
                let list = self
                    .applications_by_space
                    .entry(space_id.clone())
                    .or_default();
                if event == "approve" {
                    list.retain(|a| a.did != subject_did);
                } else if let Some(app) = application {
                    if let Some(existing) = list.iter_mut().find(|a| a.did == app.did) {
                        *existing = app;
                    } else {
                        list.insert(0, app);
                    }
                } else if let Some(existing) = list.iter_mut().find(|a| a.did == subject_did) {
                    if event == "dismiss" {
                        existing.dismissed = true;
                    } else if event == "undismiss" {
                        existing.dismissed = false;
                    }
                }
                self.refresh_open_admin_sheet(&space_id);
                self.commit_snapshot();
                out.changed = true;
            }
            LiveSyncUpdate::InvitationChanged {
                space_id,
                event,
                code,
            } => {
                if event == "delete" {
                    if let Some(invs) = self.invitations_by_space.get_mut(&space_id) {
                        invs.retain(|i| i.code != code);
                    }
                    self.refresh_open_admin_sheet(&space_id);
                    self.commit_snapshot();
                    out.changed = true;
                } else if event == "create" {
                    let admin_open = self.active_sheet.as_ref().is_some_and(|s| {
                        matches!(&s.payload, SheetPayload::SpaceAdmin { space_id: sid, .. } if sid == &space_id)
                    });
                    if admin_open {
                        if let Some(sp) = self.spaces.iter().find(|s| s.id == space_id).cloned() {
                            out.follow_up_jobs
                                .push(BgJob::RefreshInvitations { space: sp });
                        }
                    }
                }
            }
            LiveSyncUpdate::ModerationLogged { space_id, entry } => {
                let needs_bans_refresh = (entry.action == "ban" || entry.action == "unban")
                    && self.active_sheet.as_ref().is_some_and(|s| {
                        matches!(&s.payload, SheetPayload::SpaceAdmin { space_id: sid, .. } if sid == &space_id)
                    });
                let list = self.mod_log_by_space.entry(space_id.clone()).or_default();
                if !list.iter().any(|e| e.rkey == entry.rkey) {
                    list.insert(0, entry);
                    if needs_bans_refresh {
                        if let Some(sp) = self.spaces.iter().find(|s| s.id == space_id).cloned() {
                            out.follow_up_jobs.push(BgJob::RefreshBans { space: sp });
                        }
                    }
                    self.refresh_open_admin_sheet(&space_id);
                    self.commit_snapshot();
                    out.changed = true;
                }
            }
            LiveSyncUpdate::NotificationReceived { notification } => {
                if !self.notifications.iter().any(|n| n.id == notification.id) {
                    if notification.seen_at.is_none() {
                        self.unread_notifications = self.unread_notifications.saturating_add(1);
                    }
                    self.notifications.insert(0, notification);
                    self.commit_snapshot();
                    out.changed = true;
                    out.needs_media = true;
                }
            }
            LiveSyncUpdate::NotificationsSeen {
                seen_at,
                cleared_at,
                unread,
                channel_id,
            } => {
                self.unread_notifications = unread;
                if let Some(ts) = cleared_at.filter(|s| !s.is_empty()) {
                    self.notifications
                        .retain(|n| n.indexed_at.as_str() > ts.as_str());
                } else if let Some(ts) = seen_at.filter(|s| !s.is_empty()) {
                    for n in &mut self.notifications {
                        let ch_matches = channel_id
                            .as_deref()
                            .is_none_or(|cid| n.channel_id == cid);
                        if ch_matches && n.seen_at.is_none() && n.indexed_at.as_str() <= ts.as_str()
                        {
                            n.seen_at = Some(ts.clone());
                        }
                    }
                }
                self.commit_snapshot();
                out.changed = true;
            }
            LiveSyncUpdate::EmojiCatalogUpdated { owner_did, catalog } => {
                let mut uris = Vec::with_capacity(catalog.emojis.len());
                for em in catalog.emojis {
                    uris.push(em.uri.clone());
                    self.emoji_registry.insert(em.uri.clone(), em);
                }
                self.space_emoji_uris.insert(owner_did.clone(), uris);
                self.space_packs.insert(owner_did, catalog.packs);
                self.invalidate_emoji_cache();
                self.refresh_open_sheet_media_paths();
                self.commit_snapshot();
                out.changed = true;
                out.needs_media = true;
            }
            LiveSyncUpdate::EmojiLibraryUpdated { library } => {
                self.own_packs = library.own.packs;
                self.followed_pack_views = library.followed_packs.clone();
                self.followed_packs.clear();
                for pack in &library.followed_packs {
                    if let Some(fk) = &pack.follow_rkey {
                        self.followed_packs.insert(pack.uri.clone(), fk.clone());
                    }
                }
                self.library_emoji_uris.clear();
                for em in library
                    .own
                    .emojis
                    .into_iter()
                    .chain(library.followed_emojis)
                {
                    if !self.library_emoji_uris.contains(&em.uri) {
                        self.library_emoji_uris.push(em.uri.clone());
                    }
                    self.emoji_registry.insert(em.uri.clone(), em);
                }
                self.invalidate_emoji_cache();
                self.refresh_open_sheet_media_paths();
                self.commit_snapshot();
                out.changed = true;
                out.needs_media = true;
            }
            LiveSyncUpdate::HistoryImported { channel_id } => {
                if self.active_channel_id == channel_id {
                    if let Some(sp) = self.active_space().cloned() {
                        out.follow_up_jobs.push(BgJob::RefreshChannelSilent {
                            space: sp,
                            channel_id,
                        });
                    }
                }
            }
            LiveSyncUpdate::PreferencesUpdated { preferences } => {
                self.apply_actor_preferences(preferences);
                self.commit_snapshot();
                out.workspace_cache_to_save = Some(self.to_workspace_cache());
                out.changed = true;
            }
            LiveSyncUpdate::WriteStateChanged { mode } => {
                const READ_ONLY_BANNER: &str = "AppView is currently read-only";
                if mode == "readOnly" {
                    if self.feed_banner.as_deref() != Some(READ_ONLY_BANNER) {
                        self.feed_banner = Some(READ_ONLY_BANNER.to_string());
                        self.commit_snapshot();
                        out.changed = true;
                    }
                } else if self.feed_banner.as_deref() == Some(READ_ONLY_BANNER) {
                    self.feed_banner = None;
                    self.commit_snapshot();
                    out.changed = true;
                }
            }
            LiveSyncUpdate::RateLimited {
                space_id: _,
                collection: _,
                rkey,
                scope,
                window_ms,
                limit,
            } => {
                let secs = (window_ms / 1000).max(1);
                let msg = format!("Rate limited ({limit} per {secs}s in {scope})");
                if let Some((_, rec)) = self
                    .outgoing_messages
                    .iter_mut()
                    .find(|(id, _)| *id == &rkey)
                {
                    rec.state = DeliveryStateModel::Failed;
                    rec.error = Some(msg.clone());
                }
                self.feed_banner = Some(msg);
                self.commit_snapshot();
                out.changed = true;
            }
            LiveSyncUpdate::ServerError { error, message } => {
                if matches!(error.as_str(), "ReadOnly" | "RateLimited" | "Forbidden") {
                    let banner = match message {
                        Some(m) => format!("{error}: {m}"),
                        None => error,
                    };
                    self.feed_banner = Some(banner);
                    self.commit_snapshot();
                    out.changed = true;
                }
            }
        }
        out
    }

    fn is_thread_anchored_in_active_channel(&self, thread_id: &str) -> bool {
        self.threads_by_space
            .get(&self.active_space_id)
            .is_some_and(|list| {
                list.iter().any(|t| {
                    t.id == thread_id
                        && t.anchor
                            .as_ref()
                            .is_some_and(|a| a.space == self.active_channel_id)
                })
            })
    }

    pub(super) fn apply_actor_preferences(&mut self, prefs: ActorPreferences) {
        self.muted_spaces = prefs.muted_spaces.into_iter().collect();
        self.muted_channels = prefs.muted_channels.into_iter().collect();
        if !prefs.community_order.is_empty() {
            self.spaces.sort_by_key(|s| {
                prefs
                    .community_order
                    .iter()
                    .position(|id| id == &s.id)
                    .unwrap_or(usize::MAX)
            });
        }
        self.refresh_open_channel_sheet();
        let active_sid = self.active_space_id.clone();
        if !active_sid.is_empty() {
            self.refresh_open_admin_sheet(&active_sid);
        }
    }
}

