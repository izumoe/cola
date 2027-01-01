use super::*;

impl ColaStore {
    /// Handle an event sent from the native host shell.
    pub fn dispatch_host_event(self: &Arc<Self>, event: HostEvent) -> BridgeUpdate {
        let mut notify_gpui = false;
        let mut persist_snapshot: Option<(String, Vec<Message>)> = None;
        let mut draft_to_save: Option<(String, String)> = None;
        let mut flush_draft = false;
        let mut workspace_cache_to_save: Option<WorkspaceCache> = None;
        let mut bg_job: Option<BgJob> = None;
        let mut extra_bg_jobs: Vec<BgJob> = Vec::new();

        let update = {
            let mut state = self.inner.lock();
            match event {
                HostEvent::SafeAreaChanged {
                    top,
                    bottom,
                    left,
                    right,
                } => {
                    let prev = state.insets;
                    state.insets.safe_top = top.max(0.0);
                    state.insets.safe_bottom = bottom.max(0.0);
                    state.insets.left = left.max(0.0);
                    state.insets.right = right.max(0.0);
                    state.recompute_insets();
                    if insets_changed(&prev, &state.insets) {
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::KeyboardInsetChanged {
                    height,
                    animation_duration_ms,
                } => {
                    let prev_kb = state.insets.keyboard_height;
                    let prev = state.insets;
                    state.insets.keyboard_height = height.max(0.0);
                    state.insets.keyboard_animation_ms = animation_duration_ms;
                    state.recompute_insets();
                    if state.insets.keyboard_height > prev_kb + 0.5 && state.near_bottom {
                        state.scroll_to_bottom_seq += 1;
                    }
                    if insets_changed(&prev, &state.insets)
                        || state.insets.keyboard_animation_ms != prev.keyboard_animation_ms
                    {
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::ComposerHeightChanged { height } => {
                    let prev = state.insets;
                    state.insets.composer_height = height.max(0.0);
                    state.recompute_insets();
                    if insets_changed(&prev, &state.insets) {
                        if state.near_bottom
                            && state.insets.composer_height > prev.composer_height + 0.5
                        {
                            state.scroll_to_bottom_seq += 1;
                        }
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::TopChromeHeightChanged { height } => {
                    let prev = state.insets;
                    state.insets.top_chrome_height = height.max(0.0);
                    state.recompute_insets();
                    if insets_changed(&prev, &state.insets) {
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::StartOAuthLogin {
                    handle,
                    appview_url,
                } => {
                    let av = if appview_url.trim().is_empty() {
                        DEFAULT_APPVIEW_URL.to_string()
                    } else {
                        appview_url.trim().trim_end_matches('/').to_string()
                    };
                    state.appview_url = av.clone();
                    state.auth_method = AuthMethodLabel::OAuth;
                    state.auth_error = None;
                    state.auth_status = AuthStatus::SigningIn {
                        stage: "Resolving ATProto handle & PDS…".to_string(),
                    };
                    state.commit_snapshot();
                    notify_gpui = true;
                    bg_job = Some(BgJob::StartOAuth {
                        handle,
                        appview_url: av,
                    });
                }
                HostEvent::AuthCallbackReceived { url } => {
                    if let Some(pending) = state.pending_oauth.take() {
                        state.auth_error = None;
                        state.auth_status = AuthStatus::SigningIn {
                            stage: "Completing DPoP token exchange…".to_string(),
                        };
                        state.commit_snapshot();
                        notify_gpui = true;
                        bg_job = Some(BgJob::CompleteOAuth { pending, url });
                    }
                }
                HostEvent::AuthCancelled => {
                    state.pending_oauth = None;
                    state.auth_status = AuthStatus::SignedOut;
                    state.auth_error = Some("Sign-in cancelled.".to_string());
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::LoginWithAppPassword {
                    identifier,
                    app_password,
                    pds_url,
                    appview_url,
                } => {
                    let av = if appview_url.trim().is_empty() {
                        DEFAULT_APPVIEW_URL.to_string()
                    } else {
                        appview_url.trim().trim_end_matches('/').to_string()
                    };
                    state.appview_url = av.clone();
                    state.auth_method = AuthMethodLabel::AppPassword;
                    state.auth_error = None;
                    state.auth_status = AuthStatus::SigningIn {
                        stage: "Signing in to PDS…".to_string(),
                    };
                    state.commit_snapshot();
                    notify_gpui = true;
                    bg_job = Some(BgJob::LoginAppPassword {
                        identifier,
                        app_password,
                        pds_url,
                        appview_url: av,
                    });
                }
                HostEvent::EnterDemoMode => {
                    state.load_demo_workspace(&self.demo_client);
                    state.pending_actions.push(UiAction::TriggerHaptic {
                        kind: HapticKind::LightImpact,
                    });
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::SignOut => {
                    flush_draft = true;
                    state.reset_signed_out();
                    state.pending_actions.push(UiAction::TriggerHaptic {
                        kind: HapticKind::MediumImpact,
                    });
                    state.commit_snapshot();
                    notify_gpui = true;
                    bg_job = Some(BgJob::SignOut);
                }
                HostEvent::ReorderSpaces { space_ids } => {
                    let mut reordered: Vec<Space> = Vec::with_capacity(state.spaces.len());
                    let mut remaining = std::mem::take(&mut state.spaces);
                    for id in space_ids {
                        if let Some(pos) = remaining.iter().position(|s| s.id == id) {
                            reordered.push(remaining.remove(pos));
                        }
                    }
                    reordered.append(&mut remaining);
                    state.spaces = reordered;
                    if state.auth_status == AuthStatus::SignedIn {
                        let order: Vec<String> = state.spaces.iter().map(|s| s.id.clone()).collect();
                        bg_job = Some(BgJob::SetCommunityOrder { order });
                    }
                    state.commit_snapshot();
                    workspace_cache_to_save = Some(state.to_workspace_cache());
                    notify_gpui = true;
                }
                HostEvent::SpaceSelected { space_id } => {
                    if state.active_space_id != space_id {
                        if !state.active_space_id.is_empty() && !state.active_channel_id.is_empty() {
                            let prev_sp = state.active_space_id.clone();
                            let prev_ch = state.active_channel_id.clone();
                            state.last_channel_by_space.insert(prev_sp, prev_ch);
                        }
                        if !state.active_channel_id.is_empty() && !state.messages.is_empty() {
                            let prev_ch = state.active_channel_id.clone();
                            let prev_msgs = state.messages.clone();
                            state.cache_channel_messages(prev_ch, prev_msgs);
                        }
                        state.active_space_id = space_id.clone();
                        state.reply_target = None;
                        state.editing_target = None;
                        state.pending_attachments.clear();
                        state.draft_revision += 1;
                        if state.auth_status == AuthStatus::Demo {
                            let target_ch = state
                                .preferred_channel_for_space(&space_id)
                                .unwrap_or_default();
                            state.active_channel_id = target_ch.clone();
                            if !target_ch.is_empty() {
                                state
                                    .last_channel_by_space
                                    .insert(space_id.clone(), target_ch.clone());
                            }
                            if !state.channel_drafts.contains_key(&target_ch) {
                                if let Ok(Some(saved)) = self.local_store.load_draft(&target_ch) {
                                    state.channel_drafts.insert(target_ch.clone(), saved);
                                }
                            }
                            state.messages = state
                                .messages_by_channel
                                .get(&target_ch)
                                .cloned()
                                .filter(|m| !m.is_empty())
                                .unwrap_or_else(|| {
                                    self.demo_client.seed_messages_for_channel(&target_ch)
                                });
                            state.scroll_to_bottom_seq += 1;
                            state.commit_snapshot();
                            workspace_cache_to_save = Some(state.to_workspace_cache());
                            notify_gpui = true;
                        } else if let Some(space) =
                            state.spaces.iter().find(|s| s.id == space_id).cloned()
                        {
                            let cached_target_ch = state.preferred_channel_for_space(&space_id);
                            if let Some(ch_id) = cached_target_ch {
                                let cached_msgs = state
                                    .messages_by_channel
                                    .get(&ch_id)
                                    .cloned()
                                    .or_else(|| {
                                        let disk = self
                                            .local_store
                                            .load_messages(&ch_id)
                                            .unwrap_or_default();
                                        if disk.is_empty() {
                                            None
                                        } else {
                                            Some(disk)
                                        }
                                    });
                                state.active_channel_id = ch_id.clone();
                                state
                                    .last_channel_by_space
                                    .insert(space_id.clone(), ch_id.clone());
                                if let Some(msgs) = cached_msgs {
                                    state.cache_channel_messages(ch_id, msgs.clone());
                                    state.messages = msgs;
                                    state.is_loading_messages = false;
                                    state.scroll_to_bottom_seq += 1;
                                } else {
                                    state.messages.clear();
                                    state.is_loading_messages = true;
                                }
                            } else {
                                state.is_loading_messages = true;
                                state.messages.clear();
                            }
                            state.feed_banner = None;
                            state.commit_snapshot();
                            workspace_cache_to_save = Some(state.to_workspace_cache());
                            notify_gpui = true;
                            bg_job = Some(BgJob::LoadSpace { space });
                        }
                    }
                }
                HostEvent::ChannelSelected {
                    space_id,
                    channel_id,
                } => {
                    bg_job = state.switch_to_channel(
                        space_id,
                        channel_id,
                        &self.demo_client,
                        &self.local_store,
                    );
                    workspace_cache_to_save = Some(state.to_workspace_cache());
                    notify_gpui = true;
                }
                HostEvent::ThreadSelected {
                    space_id,
                    thread_id,
                } => {
                    bg_job = state.switch_to_channel(
                        space_id,
                        thread_id,
                        &self.demo_client,
                        &self.local_store,
                    );
                    workspace_cache_to_save = Some(state.to_workspace_cache());
                    notify_gpui = true;
                }
                HostEvent::CloseThread => {
                    if let Some(parent) = state
                        .active_thread()
                        .map(|t| (t.space_id.clone(), t.channel_id.clone()))
                    {
                        bg_job = state.switch_to_channel(
                            parent.0,
                            parent.1,
                            &self.demo_client,
                            &self.local_store,
                        );
                        workspace_cache_to_save = Some(state.to_workspace_cache());
                        notify_gpui = true;
                    }
                }
                HostEvent::CreateThread {
                    channel_id,
                    name,
                    anchor_message_id,
                } => {
                    let sheet_to_dismiss = state.active_sheet.as_ref().map(|s| s.id.clone());
                    bg_job = state.start_create_thread(
                        channel_id,
                        name,
                        anchor_message_id,
                        sheet_to_dismiss,
                        &self.demo_client,
                        &self.local_store,
                    );
                    notify_gpui = true;
                }
                HostEvent::ToggleFollowThread { thread_id } => {
                    if let Some(job) = state.toggle_follow_thread(&thread_id) {
                        bg_job = Some(job);
                    }
                    notify_gpui = true;
                }
                HostEvent::LoadMoreMembers => {
                    if state.auth_status == AuthStatus::SignedIn {
                        if let Some(space) = state.active_space().cloned() {
                            if !state.loading_more_members_spaces.contains(&space.id) {
                                if let Some(cursor) = state
                                    .members_cursor_by_space
                                    .get(&space.id)
                                    .cloned()
                                    .flatten()
                                {
                                    state.loading_more_members_spaces.insert(space.id.clone());
                                    state.commit_snapshot();
                                    notify_gpui = true;
                                    bg_job = Some(BgJob::LoadMoreMembers { space, cursor });
                                }
                            }
                        }
                    }
                }
                HostEvent::LoadMoreThreads { .. } => {
                    if state.auth_status == AuthStatus::SignedIn {
                        if let Some(space) = state.active_space().cloned() {
                            if !state.loading_more_threads_spaces.contains(&space.id) {
                                if let Some(cursor) = state
                                    .threads_cursor_by_space
                                    .get(&space.id)
                                    .cloned()
                                    .flatten()
                                {
                                    state.loading_more_threads_spaces.insert(space.id.clone());
                                    state.commit_snapshot();
                                    notify_gpui = true;
                                    bg_job = Some(BgJob::LoadMoreThreads { space, cursor });
                                }
                            }
                        }
                    }
                }
                HostEvent::SetAnimateGifs { enabled } => {
                    if state.animate_gifs != enabled {
                        state.animate_gifs = enabled;
                        state.commit_snapshot();
                        workspace_cache_to_save = Some(state.to_workspace_cache());
                        notify_gpui = true;
                    }
                }
                HostEvent::RefreshNotifications => {
                    if state.auth_status == AuthStatus::SignedIn
                        && !state.is_loading_notifications
                    {
                        state.is_loading_notifications = true;
                        state.commit_snapshot();
                        bg_job = Some(BgJob::LoadNotifications { cursor: None });
                    }
                }
                HostEvent::LoadMoreNotifications => {
                    if state.auth_status == AuthStatus::SignedIn
                        && !state.is_loading_notifications
                    {
                        if let Some(cursor) = state.notifications_cursor.clone() {
                            state.is_loading_notifications = true;
                            state.commit_snapshot();
                            bg_job = Some(BgJob::LoadNotifications {
                                cursor: Some(cursor),
                            });
                        }
                    }
                }
                HostEvent::MarkNotificationsSeen => {
                    let now = utc_now_iso();
                    for n in &mut state.notifications {
                        if n.seen_at.is_none() {
                            n.seen_at = Some(now.clone());
                        }
                    }
                    state.unread_notifications = 0;
                    state.pending_actions.push(UiAction::TriggerHaptic {
                        kind: HapticKind::Selection,
                    });
                    state.commit_snapshot();
                    if state.auth_status == AuthStatus::SignedIn {
                        bg_job = Some(BgJob::MarkNotificationsSeen { seen_at: now });
                    }
                }
                HostEvent::ClearNotifications => {
                    let now = utc_now_iso();
                    state.notifications.clear();
                    state.notifications_cursor = None;
                    state.unread_notifications = 0;
                    state.pending_actions.push(UiAction::TriggerHaptic {
                        kind: HapticKind::MediumImpact,
                    });
                    state.commit_snapshot();
                    if state.auth_status == AuthStatus::SignedIn {
                        bg_job = Some(BgJob::ClearNotifications { cleared_at: now });
                    }
                }
                HostEvent::OpenNotification { notification_id } => {
                    let target = state
                        .notifications
                        .iter()
                        .position(|n| n.id == notification_id)
                        .map(|idx| {
                            let n = &mut state.notifications[idx];
                            let was_unread = n.seen_at.is_none();
                            let seen_at = if was_unread {
                                let ts = n.indexed_at.clone();
                                n.seen_at = Some(utc_now_iso());
                                Some(ts)
                            } else {
                                None
                            };
                            (
                                was_unread,
                                seen_at,
                                n.community_did.clone(),
                                n.thread_id.clone().unwrap_or_else(|| n.channel_id.clone()),
                                n.message_id.clone(),
                            )
                        });
                    if let Some((was_unread, seen_at, space_id, target_channel_id, message_id)) =
                        target
                    {
                        if was_unread {
                            state.unread_notifications =
                                state.unread_notifications.saturating_sub(1);
                            if state.auth_status == AuthStatus::SignedIn {
                                if let Some(ts) = seen_at.filter(|s| !s.trim().is_empty()) {
                                    extra_bg_jobs.push(BgJob::MarkNotificationsSeen { seen_at: ts });
                                }
                            }
                        }
                        bg_job = state.switch_to_channel(
                            space_id,
                            target_channel_id,
                            &self.demo_client,
                            &self.local_store,
                        );
                        if let Some(msg_id) = message_id {
                            if state.messages.iter().any(|m| m.id == msg_id) {
                                state.scroll_to_message_id = Some(msg_id);
                                state.scroll_to_message_seq += 1;
                            }
                        }
                        state.commit_snapshot();
                        workspace_cache_to_save = Some(state.to_workspace_cache());
                        notify_gpui = true;
                    }
                }
                HostEvent::RefreshChannel => {
                    if state.auth_status != AuthStatus::Demo {
                        if let Some(space) = state.active_space().cloned() {
                            let channel_id = state.active_channel_id.clone();
                            state.is_loading_messages = true;
                            state.feed_banner = None;
                            state.commit_snapshot();
                            notify_gpui = true;
                            bg_job = Some(BgJob::LoadChannel { space, channel_id });
                        }
                    }
                }
                HostEvent::OpenAccountSheet => {
                    state.present_account_sheet();
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::OpenUserProfile { did } => {
                    bg_job = state.present_user_profile_sheet(&did);
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::OpenEditProfileSheet => {
                    state.present_edit_profile_sheet();
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::OpenSpaceInfoSheet { space_id } => {
                    state.present_space_info_sheet(&space_id);
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::OpenSpaceAdminSheet { space_id } => {
                    if state.auth_status == AuthStatus::Demo {
                        state.seed_demo_admin_if_needed(&space_id, &self.demo_client);
                    }
                    let should_load = state.auth_status == AuthStatus::SignedIn;
                    state.admin_loading = should_load;
                    state.admin_error = None;
                    if let Some(payload) = state.build_space_admin_payload(&space_id) {
                        state.sheet_seq += 1;
                        let id = format!("sheet-admin-{}", state.sheet_seq);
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
                        if should_load {
                            if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                                bg_job = Some(BgJob::LoadSpaceAdmin { space });
                            }
                        }
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::UpdateSpaceSettings {
                    space_id,
                    name,
                    description,
                    requires_approval_to_join,
                    link_embeds,
                } => {
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        if let Some(sp) = state.spaces.iter_mut().find(|s| s.id == space_id) {
                            let clean_name = name.trim();
                            if !clean_name.is_empty() {
                                sp.name = clean_name.to_string();
                            }
                            sp.description = description.trim().to_string();
                            sp.requires_approval_to_join = requires_approval_to_join;
                            sp.link_embeds = link_embeds;
                        }
                        state.refresh_open_admin_sheet(&space_id);
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Success,
                        });
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        state.refresh_open_admin_sheet(&space_id);
                        bg_job = Some(BgJob::UpdateSpaceSettings {
                            space,
                            name,
                            description,
                            requires_approval_to_join,
                            link_embeds,
                        });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::CreateChannel {
                    space_id,
                    name,
                    kind,
                    category_rkey,
                    description,
                } => {
                    let ch_kind = if kind.eq_ignore_ascii_case("voice") {
                        ChannelKind::Voice
                    } else {
                        ChannelKind::Text
                    };
                    let clean_name = name.trim().to_string();
                    if !clean_name.is_empty() {
                        state.admin_error = None;
                        if state.auth_status == AuthStatus::Demo {
                            let cat_name = category_rkey.as_deref().and_then(|rk| {
                                state
                                    .categories_by_space
                                    .get(&space_id)
                                    .and_then(|list| list.iter().find(|c| c.rkey == rk))
                                    .map(|c| c.name.clone())
                            });
                            let new_id = format!("chan-demo-{}", state.version + 1);
                            let entry = state.channels_by_space.entry(space_id.clone()).or_default();
                            let pos = entry.len() as i32;
                            entry.push(Channel {
                                id: new_id,
                                space_id: space_id.clone(),
                                name: clean_name,
                                topic: description.unwrap_or_default().trim().to_string(),
                                kind: ch_kind,
                                can_post: true,
                                category_id: category_rkey.filter(|s| !s.trim().is_empty()),
                                category_name: cat_name,
                                category_order: 0,
                                position: pos,
                            });
                            state.refresh_open_admin_sheet(&space_id);
                        } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                            state.admin_busy = true;
                            state.refresh_open_admin_sheet(&space_id);
                            bg_job = Some(BgJob::CreateChannel {
                                space,
                                name: clean_name,
                                kind: ch_kind,
                                category_rkey,
                                description,
                            });
                        }
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::UpdateChannel {
                    space_id,
                    channel_id,
                    name,
                    description,
                    category_rkey,
                    remove_category,
                } => {
                    let clean_name = name.trim().to_string();
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        let cat_name = if remove_category {
                            None
                        } else {
                            category_rkey.as_deref().and_then(|rk| {
                                state
                                    .categories_by_space
                                    .get(&space_id)
                                    .and_then(|list| list.iter().find(|c| c.rkey == rk))
                                    .map(|c| c.name.clone())
                            })
                        };
                        if let Some(chs) = state.channels_by_space.get_mut(&space_id) {
                            if let Some(ch) = chs.iter_mut().find(|c| c.id == channel_id) {
                                if !clean_name.is_empty() {
                                    ch.name = clean_name;
                                }
                                if let Some(desc) = description {
                                    ch.topic = desc.trim().to_string();
                                }
                                if remove_category {
                                    ch.category_id = None;
                                    ch.category_name = None;
                                } else if category_rkey.is_some() {
                                    ch.category_id = category_rkey.filter(|s| !s.trim().is_empty());
                                    ch.category_name = cat_name;
                                }
                            }
                        }
                        state.refresh_open_admin_sheet(&space_id);
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        state.refresh_open_admin_sheet(&space_id);
                        bg_job = Some(BgJob::UpdateChannel {
                            space,
                            channel_id,
                            name: (!clean_name.is_empty()).then_some(clean_name),
                            description,
                            category_rkey,
                            remove_category,
                        });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::ApplyChannelLayout {
                    space_id,
                    category_order,
                    groups,
                } => {
                    state.admin_error = None;
                    let stored_categories = state
                        .categories_by_space
                        .get(&space_id)
                        .cloned()
                        .unwrap_or_default();
                    let stored_channels = state
                        .channels_by_space
                        .get(&space_id)
                        .cloned()
                        .unwrap_or_default();
                    let (current_categories, current_groups) =
                        current_channel_layout(&stored_categories, &stored_channels);
                    let desired_groups: Vec<(Option<String>, Vec<String>)> = groups
                        .into_iter()
                        .map(|g| (g.category_rkey, g.channel_ids))
                        .collect();

                    match diff_channel_layout(
                        &current_categories,
                        &current_groups,
                        &category_order,
                        &desired_groups,
                    ) {
                        Err(msg) => {
                            state.admin_error = Some(msg.to_string());
                            state.refresh_open_admin_sheet(&space_id);
                        }
                        Ok(diff) => {
                            if !diff.is_empty() {
                                state.layout_generation = state.layout_generation.wrapping_add(1);
                                let generation = state.layout_generation;
                                let cat_pos_map: std::collections::HashMap<String, (usize, String)> =
                                    if let Some(cats) = state.categories_by_space.get_mut(&space_id)
                                    {
                                        let by_rkey: std::collections::HashMap<String, SpaceCategory> =
                                            cats.drain(..).map(|c| (c.rkey.clone(), c)).collect();
                                        let mut reordered = Vec::with_capacity(category_order.len());
                                        let mut pos_map = std::collections::HashMap::new();
                                        for (idx, rkey) in category_order.iter().enumerate() {
                                            if let Some(mut cat) = by_rkey.get(rkey).cloned() {
                                                cat.position = idx as i32;
                                                pos_map.insert(rkey.clone(), (idx, cat.name.clone()));
                                                reordered.push(cat);
                                            }
                                        }
                                        *cats = reordered;
                                        pos_map
                                    } else {
                                        std::collections::HashMap::new()
                                    };

                                if let Some(chs) = state.channels_by_space.get_mut(&space_id) {
                                    let mut placement: std::collections::HashMap<
                                        String,
                                        (Option<String>, Option<String>, i32, i32),
                                    > = std::collections::HashMap::new();
                                    for (cat_opt, ids) in &desired_groups {
                                        let (cat_id, cat_name, cat_order) = match cat_opt {
                                            None => (None, None, -1),
                                            Some(rkey) => {
                                                let (ord, nm) = cat_pos_map
                                                    .get(rkey)
                                                    .map(|(i, n)| (*i as i32, Some(n.clone())))
                                                    .unwrap_or((0, None));
                                                (Some(rkey.clone()), nm, ord)
                                            }
                                        };
                                        for (pos, id) in ids.iter().enumerate() {
                                            placement.insert(
                                                id.clone(),
                                                (cat_id.clone(), cat_name.clone(), cat_order, pos as i32),
                                            );
                                        }
                                    }
                                    for ch in chs.iter_mut() {
                                        if let Some((cid, cname, cord, pos)) = placement.get(&ch.id) {
                                            ch.category_id = cid.clone();
                                            ch.category_name = cname.clone();
                                            ch.category_order = *cord;
                                            ch.position = *pos;
                                        }
                                    }
                                    chs.sort_by_key(|c| (c.category_order, c.position));
                                }

                                state.refresh_open_admin_sheet(&space_id);

                                if state.auth_status != AuthStatus::Demo {
                                    if let Some(space) =
                                        state.spaces.iter().find(|s| s.id == space_id).cloned()
                                    {
                                        state.admin_busy = true;
                                        state.refresh_open_admin_sheet(&space_id);
                                        let canonical_desired_groups: Vec<(Option<String>, Vec<String>)> =
                                            std::iter::once(None)
                                                .chain(category_order.iter().cloned().map(Some))
                                                .map(|cat| {
                                                    let ids = desired_groups
                                                        .iter()
                                                        .find(|(c, _)| c == &cat)
                                                        .map(|(_, ids)| ids.clone())
                                                        .unwrap_or_default();
                                                    (cat, ids)
                                                })
                                                .collect();
                                        bg_job = Some(BgJob::ApplyChannelLayout {
                                            space,
                                            diff,
                                            desired_categories: category_order,
                                            desired_groups: canonical_desired_groups,
                                            generation,
                                        });
                                    }
                                }
                            }
                        }
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::DeleteChannel {
                    space_id,
                    channel_id,
                } => {
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        if let Some(chs) = state.channels_by_space.get_mut(&space_id) {
                            chs.retain(|c| c.id != channel_id);
                        }
                        if state.active_channel_id == channel_id {
                            if let Some(next_ch) = state
                                .channels_by_space
                                .get(&space_id)
                                .and_then(|chs| chs.first())
                                .map(|c| c.id.clone())
                            {
                                state.active_channel_id = next_ch;
                            }
                        }
                        state.refresh_open_admin_sheet(&space_id);
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        state.refresh_open_admin_sheet(&space_id);
                        bg_job = Some(BgJob::DeleteChannel { space, channel_id });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::CreateCategory { space_id, name } => {
                    let clean_name = name.trim().to_string();
                    if !clean_name.is_empty() {
                        state.admin_error = None;
                        if state.auth_status == AuthStatus::Demo {
                            let next_ver = state.version + 1;
                            let entry = state.categories_by_space.entry(space_id.clone()).or_default();
                            let pos = entry.len() as i32;
                            entry.push(SpaceCategory {
                                rkey: format!("cat-demo-{next_ver}"),
                                name: clean_name,
                                position: pos,
                            });
                            state.refresh_open_admin_sheet(&space_id);
                        } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                            state.admin_busy = true;
                            state.refresh_open_admin_sheet(&space_id);
                            bg_job = Some(BgJob::CreateCategory {
                                space,
                                name: clean_name,
                            });
                        }
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::UpdateCategory {
                    space_id,
                    category_rkey,
                    name,
                } => {
                    let clean_name = name.trim().to_string();
                    if !clean_name.is_empty() {
                        state.admin_error = None;
                        if state.auth_status == AuthStatus::Demo {
                            if let Some(cats) = state.categories_by_space.get_mut(&space_id) {
                                if let Some(cat) = cats.iter_mut().find(|c| c.rkey == category_rkey) {
                                    cat.name = clean_name.clone();
                                }
                            }
                            if let Some(chs) = state.channels_by_space.get_mut(&space_id) {
                                for ch in chs.iter_mut() {
                                    if ch.category_id.as_deref() == Some(category_rkey.as_str()) {
                                        ch.category_name = Some(clean_name.clone());
                                    }
                                }
                            }
                            state.refresh_open_admin_sheet(&space_id);
                        } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                            state.admin_busy = true;
                            state.refresh_open_admin_sheet(&space_id);
                            bg_job = Some(BgJob::UpdateCategory {
                                space,
                                category_rkey,
                                name: clean_name,
                            });
                        }
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::DeleteCategory {
                    space_id,
                    category_rkey,
                } => {
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        if let Some(cats) = state.categories_by_space.get_mut(&space_id) {
                            cats.retain(|c| c.rkey != category_rkey);
                        }
                        if let Some(chs) = state.channels_by_space.get_mut(&space_id) {
                            for ch in chs.iter_mut() {
                                if ch.category_id.as_deref() == Some(category_rkey.as_str()) {
                                    ch.category_id = None;
                                    ch.category_name = None;
                                }
                            }
                        }
                        state.refresh_open_admin_sheet(&space_id);
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        state.refresh_open_admin_sheet(&space_id);
                        bg_job = Some(BgJob::DeleteCategory {
                            space,
                            category_rkey,
                        });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::DeleteInvitation { space_id, code } => {
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        if let Some(invs) = state.invitations_by_space.get_mut(&space_id) {
                            invs.retain(|i| i.code != code);
                        }
                        state.refresh_open_admin_sheet(&space_id);
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        state.refresh_open_admin_sheet(&space_id);
                        bg_job = Some(BgJob::DeleteInvitation { space, code });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::KickMember {
                    space_id,
                    did,
                    reason,
                } => {
                    if did != state.session.did() {
                        state.admin_error = None;
                        if state.auth_status == AuthStatus::Demo {
                            let name = state
                                .members_by_space
                                .get(&space_id)
                                .and_then(|ms| ms.iter().find(|m| m.did == did))
                                .map(|m| m.display_name.clone())
                                .unwrap_or_else(|| did.clone());
                            if let Some(ms) = state.members_by_space.get_mut(&space_id) {
                                ms.retain(|m| m.did != did);
                            }
                            let next_ver = state.version + 1;
                            let my_did = state.session.did().to_string();
                            state.mod_log_by_space.entry(space_id.clone()).or_default().insert(
                                0,
                                ModerationLogEntry {
                                    rkey: format!("mod-{next_ver}"),
                                    action: "kick".to_string(),
                                    subject_did: did,
                                    subject_name: name,
                                    reason: reason.filter(|s| !s.trim().is_empty()),
                                    created_by: my_did,
                                    created_at: utc_now_iso(),
                                },
                            );
                            state.refresh_open_admin_sheet(&space_id);
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Success,
                            });
                        } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                            state.admin_busy = true;
                            bg_job = Some(BgJob::KickMember { space, did, reason });
                        }
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::BanMember {
                    space_id,
                    did,
                    reason,
                    hide_messages,
                } => {
                    if did != state.session.did() {
                        state.admin_error = None;
                        if state.auth_status == AuthStatus::Demo {
                            let member = state
                                .members_by_space
                                .get(&space_id)
                                .and_then(|ms| ms.iter().find(|m| m.did == did))
                                .cloned();
                            if let Some(ms) = state.members_by_space.get_mut(&space_id) {
                                ms.retain(|m| m.did != did);
                            }
                            let name = member
                                .as_ref()
                                .map(|m| m.display_name.clone())
                                .unwrap_or_else(|| did.clone());
                            let next_ver = state.version + 1;
                            let my_did = state.session.did().to_string();
                            state.bans_by_space.entry(space_id.clone()).or_default().insert(
                                0,
                                BannedMember {
                                    did: did.clone(),
                                    handle: member
                                        .as_ref()
                                        .map(|m| m.handle.clone())
                                        .unwrap_or_default(),
                                    display_name: name.clone(),
                                    avatar_url: member.and_then(|m| m.avatar_url),
                                    reason: reason.clone().filter(|s| !s.trim().is_empty()),
                                    banned_by: my_did.clone(),
                                    banned_at: utc_now_iso(),
                                },
                            );
                            state.mod_log_by_space.entry(space_id.clone()).or_default().insert(
                                0,
                                ModerationLogEntry {
                                    rkey: format!("mod-{next_ver}"),
                                    action: "ban".to_string(),
                                    subject_did: did,
                                    subject_name: name,
                                    reason: reason.filter(|s| !s.trim().is_empty()),
                                    created_by: my_did,
                                    created_at: utc_now_iso(),
                                },
                            );
                            state.refresh_open_admin_sheet(&space_id);
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Success,
                            });
                        } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                            state.admin_busy = true;
                            bg_job = Some(BgJob::BanMember {
                                space,
                                did,
                                reason,
                                hide_messages,
                            });
                        }
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::UnbanMember {
                    space_id,
                    did,
                    reason,
                } => {
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        let name = state
                            .bans_by_space
                            .get(&space_id)
                            .and_then(|bs| bs.iter().find(|b| b.did == did))
                            .map(|b| b.display_name.clone())
                            .unwrap_or_else(|| did.clone());
                        if let Some(bs) = state.bans_by_space.get_mut(&space_id) {
                            bs.retain(|b| b.did != did);
                        }
                        let next_ver = state.version + 1;
                        let my_did = state.session.did().to_string();
                        state.mod_log_by_space.entry(space_id.clone()).or_default().insert(
                            0,
                            ModerationLogEntry {
                                rkey: format!("mod-{next_ver}"),
                                action: "unban".to_string(),
                                subject_did: did,
                                subject_name: name,
                                reason: reason.filter(|s| !s.trim().is_empty()),
                                created_by: my_did,
                                created_at: utc_now_iso(),
                            },
                        );
                        state.refresh_open_admin_sheet(&space_id);
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        state.refresh_open_admin_sheet(&space_id);
                        bg_job = Some(BgJob::UnbanMember { space, did, reason });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::CreateRole {
                    space_id,
                    name,
                    color,
                    permissions,
                    hoisted,
                    mentionable,
                } => {
                    let clean_name = name.trim().to_string();
                    if !clean_name.is_empty() {
                        state.admin_error = None;
                        if state.auth_status == AuthStatus::Demo {
                            let next_ver = state.version + 1;
                            let entry = state.roles_by_space.entry(space_id.clone()).or_default();
                            entry.push(SpaceRole {
                                rkey: format!("role-demo-{next_ver}"),
                                name: clean_name,
                                color: color.filter(|s| !s.trim().is_empty()),
                                permissions,
                                position: 10,
                                hoisted,
                                mentionable,
                                protected: false,
                                is_default: false,
                                member_count: 0,
                            });
                            state.refresh_open_admin_sheet(&space_id);
                        } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                            state.admin_busy = true;
                            state.refresh_open_admin_sheet(&space_id);
                            bg_job = Some(BgJob::CreateRole {
                                space,
                                name: clean_name,
                                color,
                                permissions,
                                hoisted,
                                mentionable,
                            });
                        }
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::UpdateRole {
                    space_id,
                    role_rkey,
                    name,
                    color,
                    permissions,
                    hoisted,
                    mentionable,
                } => {
                    let clean_name = name.trim().to_string();
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        if let Some(roles) = state.roles_by_space.get_mut(&space_id) {
                            if let Some(r) = roles.iter_mut().find(|r| r.rkey == role_rkey) {
                                if !clean_name.is_empty() {
                                    r.name = clean_name;
                                }
                                r.color = color.filter(|s| !s.trim().is_empty());
                                r.permissions = permissions;
                                r.hoisted = hoisted;
                                r.mentionable = mentionable;
                            }
                        }
                        state.refresh_open_admin_sheet(&space_id);
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        state.refresh_open_admin_sheet(&space_id);
                        bg_job = Some(BgJob::UpdateRole {
                            space,
                            role_rkey,
                            name: (!clean_name.is_empty()).then_some(clean_name),
                            color,
                            permissions,
                            hoisted,
                            mentionable,
                        });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::DeleteRole {
                    space_id,
                    role_rkey,
                } => {
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        if let Some(roles) = state.roles_by_space.get_mut(&space_id) {
                            roles.retain(|r| r.rkey != role_rkey || r.protected || r.is_default);
                        }
                        state.refresh_open_admin_sheet(&space_id);
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        state.refresh_open_admin_sheet(&space_id);
                        bg_job = Some(BgJob::DeleteRole { space, role_rkey });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::SetMemberRoles {
                    space_id,
                    did,
                    roles,
                } => {
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        if let Some(ms) = state.members_by_space.get_mut(&space_id) {
                            if let Some(m) = ms.iter_mut().find(|m| m.did == did) {
                                m.roles = roles.clone();
                            }
                        }
                        if let Some(active) = state.active_sheet.as_mut() {
                            if let SheetPayload::UserProfile {
                                did: pdid,
                                member_roles,
                                ..
                            } = &mut active.payload
                            {
                                if *pdid == did {
                                    *member_roles = roles;
                                }
                            }
                        }
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Success,
                        });
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        bg_job = Some(BgJob::SetMemberRoles { space, did, roles });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::ApproveApplication { space_id, did } => {
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        let app = state
                            .applications_by_space
                            .get(&space_id)
                            .and_then(|list| list.iter().find(|a| a.did == did))
                            .cloned();
                        if let Some(list) = state.applications_by_space.get_mut(&space_id) {
                            list.retain(|a| a.did != did);
                        }
                        if let Some(a) = app {
                            state.members_by_space.entry(space_id.clone()).or_default().push(
                                MemberProfile {
                                    did: a.did,
                                    handle: a.handle,
                                    display_name: a.display_name,
                                    avatar_url: a.avatar_url,
                                    avatar_color: color_from_did(&did),
                                    online_state: "online".to_string(),
                                    is_bot: false,
                                    roles: vec!["members".to_string()],
                                },
                            );
                        }
                        state.refresh_open_admin_sheet(&space_id);
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        state.refresh_open_admin_sheet(&space_id);
                        bg_job = Some(BgJob::ApproveApplication { space, did });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::DismissApplication { space_id, did } => {
                    state.admin_error = None;
                    if state.auth_status == AuthStatus::Demo {
                        if let Some(list) = state.applications_by_space.get_mut(&space_id) {
                            list.retain(|a| a.did != did);
                        }
                        state.refresh_open_admin_sheet(&space_id);
                    } else if let Some(space) = state.spaces.iter().find(|s| s.id == space_id).cloned() {
                        state.admin_busy = true;
                        state.refresh_open_admin_sheet(&space_id);
                        bg_job = Some(BgJob::DismissApplication { space, did });
                    }
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::ToggleMuteSpace { space_id } => {
                    let now_muted = if state.muted_spaces.contains(&space_id) {
                        state.muted_spaces.remove(&space_id);
                        false
                    } else {
                        state.muted_spaces.insert(space_id.clone());
                        true
                    };
                    if let Some(active) = state.active_sheet.as_mut() {
                        if let SheetPayload::SpaceInfo {
                            space_id: sid,
                            is_muted,
                            ..
                        } = &mut active.payload
                        {
                            if sid == &space_id {
                                *is_muted = now_muted;
                            }
                        }
                    }
                    state.pending_actions.push(UiAction::TriggerHaptic {
                        kind: HapticKind::Selection,
                    });
                    if state.auth_status == AuthStatus::SignedIn {
                        bg_job = Some(BgJob::SetMute {
                            subject: MuteSubject::Actor(space_id),
                            muted: now_muted,
                        });
                    }
                    state.commit_snapshot();
                    workspace_cache_to_save = Some(state.to_workspace_cache());
                    notify_gpui = true;
                }
                HostEvent::ToggleMuteChannel { channel_id } => {
                    let now_muted = if state.muted_channels.contains(&channel_id) {
                        state.muted_channels.remove(&channel_id);
                        false
                    } else {
                        state.muted_channels.insert(channel_id.clone());
                        true
                    };
                    let is_active_ch = state.active_channel_id == channel_id;
                    let effective_muted =
                        now_muted || state.muted_spaces.contains(&state.active_space_id);
                    if is_active_ch {
                        if let Some(active) = state.active_sheet.as_mut() {
                            if let SheetPayload::ChannelInfo { is_muted, .. } = &mut active.payload
                            {
                                *is_muted = effective_muted;
                            }
                        }
                    }
                    state.pending_actions.push(UiAction::TriggerHaptic {
                        kind: HapticKind::Selection,
                    });
                    if state.auth_status == AuthStatus::SignedIn {
                        let is_thread = state
                            .threads_by_space
                            .values()
                            .any(|list| list.iter().any(|t| t.id == channel_id));
                        let subject = if is_thread {
                            MuteSubject::Thread(channel_id)
                        } else {
                            MuteSubject::Channel(channel_id)
                        };
                        bg_job = Some(BgJob::SetMute {
                            subject,
                            muted: now_muted,
                        });
                    }
                    state.commit_snapshot();
                    workspace_cache_to_save = Some(state.to_workspace_cache());
                    notify_gpui = true;
                }
                HostEvent::JoinSpaceByInvite { input } => {
                    match extract_invite_code_and_community(&input) {
                        None => {
                            state.feed_banner =
                                Some("Enter a valid invite code or Colibri invite link.".to_string());
                            state.commit_snapshot();
                            notify_gpui = true;
                        }
                        Some((code, community_did)) => {
                            if !state.invite_joining.contains(&code) {
                                state.invite_joining.insert(code.clone());
                                state.feed_banner = Some("Joining Space...".to_string());
                                state.commit_snapshot();
                                notify_gpui = true;
                                bg_job = Some(BgJob::JoinInvitation {
                                    code,
                                    community_did,
                                });
                            }
                        }
                    }
                }
                HostEvent::OpenChannelInfoSheet => {
                    state.present_channel_sheet();
                    state.commit_snapshot();
                    notify_gpui = true;
                }
                HostEvent::OpenEmojiPackSheet {
                    owner_did,
                    pack_rkey,
                } => {
                    let web_url = Some(format!(
                        "https://colibri.social/emoji/{owner_did}/{pack_rkey}"
                    ));
                    let (sheet_id, pack_uri) = state.present_emoji_pack_sheet(
                        owner_did.clone(),
                        pack_rkey.clone(),
                        web_url.clone(),
                        None,
                    );
                    let needs_load = !state.pack_cache.contains_key(&pack_uri);
                    state.commit_snapshot();
                    notify_gpui = true;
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
                HostEvent::ComposerDraftChanged { text } => {
                    let channel_id = state.active_channel_id.clone();
                    if !channel_id.is_empty() {
                        if state.editing_target.is_some() {
                            state
                                .channel_drafts
                                .insert(format!("__edit__{channel_id}"), text);
                        } else {
                            if text.is_empty() {
                                state.channel_drafts.remove(&channel_id);
                            } else {
                                state.channel_drafts.insert(channel_id.clone(), text.clone());
                            }
                            draft_to_save = Some((channel_id.clone(), text.clone()));
                            if state.auth_status == AuthStatus::SignedIn
                                && !text.trim().is_empty()
                            {
                                let should_send = match &state.last_typing_sent {
                                    Some((last_ch, ts))
                                        if last_ch == &channel_id
                                            && ts.elapsed() < Duration::from_secs(4) =>
                                    {
                                        false
                                    }
                                    _ => true,
                                };
                                if should_send {
                                    state.last_typing_sent =
                                        Some((channel_id.clone(), std::time::Instant::now()));
                                    if let Some(handle) = self.live_sync.lock().as_ref() {
                                        handle.send_typing(&channel_id);
                                    }
                                }
                            }
                        }
                    }
                }
                HostEvent::AttachmentAdded {
                    local_path,
                    file_name,
                    mime_type,
                } => {
                    if state.pending_attachments.len() >= MAX_PENDING_ATTACHMENTS {
                        state.feed_banner = Some(format!(
                            "Maximum {MAX_PENDING_ATTACHMENTS} attachments per message."
                        ));
                        state.commit_snapshot();
                        notify_gpui = true;
                    } else if let Ok(meta) = fs::metadata(&local_path) {
                        let max_bytes = if mime_type.starts_with("video/") {
                            MAX_VIDEO_ATTACHMENT_BYTES
                        } else {
                            MAX_ATTACHMENT_BYTES
                        };
                        if meta.len() == 0 || meta.len() > max_bytes {
                            let limit_mb = max_bytes / (1024 * 1024);
                            state.feed_banner = Some(format!(
                                "Attachment must be between 1 byte and {limit_mb} MB."
                            ));
                            state.commit_snapshot();
                            notify_gpui = true;
                        } else {
                            let sample_bytes = if mime_type.starts_with("image/") {
                                fs::read(&local_path).ok()
                            } else {
                                None
                            };
                            let dims = sample_bytes
                                .as_deref()
                                .and_then(read_image_dimensions);
                            let detected_mime = if mime_type.trim().is_empty() {
                                sample_bytes
                                    .as_deref()
                                    .and_then(|b| detect_media_format(b, None))
                                    .map(|f| match f {
                                        MediaFormat::Png => "image/png",
                                        MediaFormat::Jpeg => "image/jpeg",
                                        MediaFormat::Webp => "image/webp",
                                        MediaFormat::Gif => "image/gif",
                                    })
                                    .unwrap_or("application/octet-stream")
                                    .to_string()
                            } else {
                                mime_type
                            };
                            let safe_name = if file_name.trim().is_empty() {
                                Path::new(&local_path)
                                    .file_name()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("attachment")
                                    .to_string()
                            } else {
                                file_name.trim().to_string()
                            };
                            state.pending_attachments.push(PendingAttachment {
                                local_path,
                                file_name: safe_name,
                                mime_type: detected_mime,
                                alt: String::new(),
                                spoiler: false,
                                width: dims.map(|d| d.0),
                                height: dims.map(|d| d.1),
                                byte_size: meta.len(),
                            });
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Selection,
                            });
                            state.commit_snapshot();
                            notify_gpui = true;
                        }
                    }
                }
                HostEvent::AttachmentRemoved { index } => {
                    if index < state.pending_attachments.len() {
                        state.pending_attachments.remove(index);
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::AttachmentUpdated {
                    index,
                    alt,
                    spoiler,
                } => {
                    if let Some(att) = state.pending_attachments.get_mut(index) {
                        att.alt = alt.trim().chars().take(1000).collect();
                        att.spoiler = spoiler;
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Selection,
                        });
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::EditCleared => {
                    if state.editing_target.take().is_some() {
                        let ch = state.active_channel_id.clone();
                        state.channel_drafts.remove(&format!("__edit__{ch}"));
                        state.draft_revision += 1;
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::ComposerSubmitted { text } => {
                    let trimmed = text.trim();
                    let channel_id = state.active_channel_id.clone();
                    let member_pairs: Vec<(String, String)> = state
                        .active_members()
                        .iter()
                        .map(|m| (m.handle.clone(), m.did.clone()))
                        .collect();
                    let channel_pairs: Vec<(String, String)> = state
                        .active_channels()
                        .iter()
                        .map(|c| (c.name.clone(), c.id.clone()))
                        .collect();
                    let member_refs: Vec<(&str, &str)> = member_pairs
                        .iter()
                        .map(|(h, d)| (h.as_str(), d.as_str()))
                        .collect();
                    let channel_refs: Vec<(&str, &str)> = channel_pairs
                        .iter()
                        .map(|(n, id)| (n.as_str(), id.as_str()))
                        .collect();
                    let emoji_triples: Vec<(String, String, Option<String>)> = state
                        .emoji_registry
                        .values()
                        .map(|e| (e.name.clone(), e.uri.clone(), e.cid.clone()))
                        .collect();
                    let emoji_refs: Vec<(&str, &str, Option<&str>)> = emoji_triples
                        .iter()
                        .map(|(n, u, c)| (n.as_str(), u.as_str(), c.as_deref()))
                        .collect();
                    let (parsed_text, parsed_facets) =
                        parse_composer_text(trimmed, &member_refs, &channel_refs, &emoji_refs);

                    if let Some((edit_msg_id, _)) = state.editing_target.take() {
                        state.channel_drafts.remove(&format!("__edit__{channel_id}"));
                        state.draft_revision += 1;
                        if !parsed_text.is_empty() {
                            let mut edit_meta = None;
                            if let Some(msg) = state
                                .messages
                                .iter_mut()
                                .find(|m| m.id == edit_msg_id && m.is_mine)
                            {
                                msg.text = parsed_text.clone();
                                msg.facets = parsed_facets.clone();
                                msg.updated_at_iso = Some(utc_now_iso());
                                edit_meta = Some((
                                    msg.created_at_iso.clone(),
                                    msg.reply_to.as_ref().map(|r| r.uri.clone()),
                                ));
                            }
                            state.refresh_open_message_sheet(&edit_msg_id);
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::LightImpact,
                            });
                            state.commit_snapshot();
                            persist_snapshot = Some((channel_id.clone(), state.messages.clone()));
                            notify_gpui = true;

                            if state.auth_status == AuthStatus::SignedIn {
                                if let (Some(space), Some((created_at_iso, parent_uri))) =
                                    (state.active_space().cloned(), edit_meta)
                                {
                                    bg_job = Some(BgJob::EditMessage {
                                        space,
                                        channel_id,
                                        rkey: edit_msg_id,
                                        text: parsed_text,
                                        facets: parsed_facets,
                                        created_at_iso,
                                        parent_uri,
                                    });
                                }
                            }
                        } else {
                            state.commit_snapshot();
                            notify_gpui = true;
                        }
                    } else if !parsed_text.is_empty() || !state.pending_attachments.is_empty() {
                        let reply = state.reply_target.take();
                        let attachments = std::mem::take(&mut state.pending_attachments);
                        let parent_uri = reply.as_ref().map(|r| r.uri.clone());

                        // Build optimistic attachment previews for all queued attachments.
                        let optimistic_attachments: Vec<Attachment> = attachments
                            .iter()
                            .map(|att| {
                                let is_img = att.mime_type.starts_with("image/");
                                let is_vid = att.mime_type.starts_with("video/");
                                let is_aud = att.mime_type.starts_with("audio/");
                                let local_key = format!("file://{}", att.local_path);
                                if is_img {
                                    let _ = state.media_cache.insert_local_file(
                                        local_key.clone(),
                                        Path::new(&att.local_path),
                                    );
                                }
                                let subtitle = if att.byte_size > 0 {
                                    format!(
                                        "{} · {} KB",
                                        att.mime_type,
                                        (att.byte_size + 1023) / 1024
                                    )
                                } else {
                                    att.mime_type.clone()
                                };
                                Attachment {
                                    title: att.file_name.clone(),
                                    subtitle,
                                    kind: if is_img {
                                        AttachmentKind::Image
                                    } else if is_vid {
                                        AttachmentKind::Video
                                    } else if is_aud {
                                        AttachmentKind::Audio
                                    } else {
                                        AttachmentKind::File
                                    },
                                    accent_color: 0x5865F2,
                                    url: is_img.then_some(local_key.clone()),
                                    preview_url: is_img.then_some(local_key),
                                    width: att.width,
                                    height: att.height,
                                    alt: (!att.alt.is_empty()).then(|| att.alt.clone()),
                                    spoiler: att.spoiler,
                                    site_name: None,
                                    author_name: None,
                                    author_avatar_url: None,
                                }
                            })
                            .collect();
                        let optimistic_attachment = optimistic_attachments.first().cloned();

                        let mut msg = self.demo_client.create_local_message(
                            &state.session,
                            &channel_id,
                            parsed_text.clone(),
                            parsed_facets.clone(),
                            reply,
                            optimistic_attachment,
                        );
                        msg.attachments = optimistic_attachments;
                        let local_id = msg.id.clone();
                        state.messages.push(msg);
                        state.channel_drafts.remove(&channel_id);
                        draft_to_save = Some((channel_id.clone(), String::new()));
                        flush_draft = true;
                        state.draft_revision += 1;
                        state.scroll_to_bottom_seq += 1;
                        state.near_bottom = true;
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::LightImpact,
                        });

                        if state.auth_status == AuthStatus::SignedIn {
                            if let Some(space) = state.active_space().cloned() {
                                state.outgoing_messages.insert(
                                    local_id.clone(),
                                    OutgoingMessageRecord {
                                        space: space.clone(),
                                        channel_id: channel_id.clone(),
                                        text: parsed_text.clone(),
                                        facets: parsed_facets.clone(),
                                        parent_uri: parent_uri.clone(),
                                        attachments: attachments.clone(),
                                        state: DeliveryStateModel::Sending,
                                        error: None,
                                    },
                                );
                                bg_job = Some(BgJob::SendMessage {
                                    space,
                                    channel_id: channel_id.clone(),
                                    text: parsed_text,
                                    facets: parsed_facets,
                                    parent_uri,
                                    attachments,
                                    local_id,
                                });
                            }
                        }
                        state.commit_snapshot();
                        persist_snapshot = Some((channel_id, state.messages.clone()));
                        notify_gpui = true;
                    }
                }
                HostEvent::ReplyCleared => {
                    if state.reply_target.take().is_some() {
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::SaveProfile {
                    display_name,
                    description,
                    pronouns,
                    sync_bluesky,
                    accent_color,
                    banner_color,
                    avatar_local_path,
                    clear_avatar,
                    online_state,
                    status_text,
                    status_emoji,
                } => {
                    let normalized_state =
                        match online_state.trim().to_ascii_lowercase().as_str() {
                            "online" => "online",
                            "away" | "idle" => "away",
                            "dnd" | "busy" => "dnd",
                            "offline" | "invisible" => "offline",
                            _ => "online",
                        }
                        .to_string();

                    if state.auth_status == AuthStatus::Demo {
                        let local_avatar_url = avatar_local_path.as_deref().and_then(|p| {
                            let key = format!("file://{p}");
                            state
                                .media_cache
                                .insert_local_file(key.clone(), Path::new(p))
                                .map(|_| key)
                        });
                        state.apply_session_profile_fields(
                            display_name,
                            description,
                            pronouns,
                            accent_color,
                            banner_color,
                            sync_bluesky,
                            local_avatar_url,
                            clear_avatar,
                            normalized_state,
                            status_text,
                            status_emoji,
                        );
                        if let Some(sheet) = state.active_sheet.take() {
                            state.pending_actions.push(UiAction::DismissSheet {
                                id: sheet.id,
                            });
                        }
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Success,
                        });
                        state.commit_snapshot();
                        notify_gpui = true;
                    } else if state.auth_status == AuthStatus::SignedIn {
                        state.is_saving_profile = true;
                        state.profile_save_error = None;
                        state.refresh_open_profile_sheets();
                        state.commit_snapshot();
                        notify_gpui = true;
                        bg_job = Some(BgJob::SaveProfile {
                            profile: ProfileUpdateInput {
                                display_name,
                                description,
                                pronouns,
                                sync_bluesky,
                                accent_color,
                                banner_color,
                                avatar_local_path,
                                clear_avatar,
                            },
                            status: StatusUpdateInput {
                                online_state: normalized_state,
                                status_text: Some(status_text),
                                status_emoji: Some(status_emoji),
                            },
                        });
                    }
                }
                HostEvent::SetOnlineStatus {
                    online_state,
                    status_text,
                    status_emoji,
                } => {
                    let normalized = match online_state.trim().to_ascii_lowercase().as_str() {
                        "online" => "online",
                        "away" | "idle" => "away",
                        "dnd" | "busy" => "dnd",
                        "offline" | "invisible" => "offline",
                        _ => "online",
                    }
                    .to_string();
                    let cur_name = state.session.display_name().to_string();
                    let cur_bio = state.session.description().to_string();
                    let cur_pronouns = state.session.pronouns().to_string();
                    let cur_accent = state.session.accent_color().map(str::to_string);
                    let cur_banner = state.session.banner_color().map(str::to_string);
                    let cur_sync = state.session.sync_bluesky();
                    state.apply_session_profile_fields(
                        cur_name,
                        cur_bio,
                        cur_pronouns,
                        cur_accent,
                        cur_banner,
                        cur_sync,
                        None,
                        false,
                        normalized.clone(),
                        status_text.clone(),
                        status_emoji.clone(),
                    );
                    state.refresh_open_profile_sheets();
                    state.pending_actions.push(UiAction::TriggerHaptic {
                        kind: HapticKind::Selection,
                    });
                    state.commit_snapshot();
                    notify_gpui = true;

                    if state.auth_status == AuthStatus::SignedIn {
                        bg_job = Some(BgJob::SetStatus {
                            status: StatusUpdateInput {
                                online_state: normalized,
                                status_text: Some(status_text),
                                status_emoji: Some(status_emoji),
                            },
                        });
                    }
                }
                HostEvent::SheetDismissed { id } => {
                    if state
                        .active_sheet
                        .as_ref()
                        .is_some_and(|active| active.id == id)
                    {
                        state.active_sheet = None;
                        state.is_saving_profile = false;
                        state.profile_save_error = None;
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
                HostEvent::SheetActionTriggered { sheet_id, action } => match action {
                    SheetAction::ReplyToMessage { message_id } => {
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
                        }
                        if state
                            .active_sheet
                            .as_ref()
                            .is_some_and(|s| s.id == sheet_id)
                        {
                            state.active_sheet = None;
                        }
                        state.pending_actions.push(UiAction::DismissSheet {
                            id: sheet_id,
                        });
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Selection,
                        });
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                    SheetAction::EditMessage { message_id } => {
                        let target_text = state
                            .messages
                            .iter()
                            .find(|m| m.id == message_id && m.is_mine)
                            .map(|m| m.text.clone());
                        if let Some(orig) = target_text {
                            let ch = state.active_channel_id.clone();
                            state.reply_target = None;
                            state.pending_attachments.clear();
                            state.channel_drafts.remove(&format!("__edit__{ch}"));
                            state.editing_target = Some((message_id, orig));
                            state.draft_revision += 1;
                            if state
                                .active_sheet
                                .as_ref()
                                .is_some_and(|s| s.id == sheet_id)
                            {
                                state.active_sheet = None;
                            }
                            state.pending_actions.push(UiAction::DismissSheet {
                                id: sheet_id,
                            });
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Selection,
                            });
                            state.commit_snapshot();
                            notify_gpui = true;
                        }
                    }
                    SheetAction::DeleteMessage { message_id } => {
                        let deleted_rkey = state
                            .messages
                            .iter()
                            .find(|m| m.id == message_id && m.is_mine)
                            .map(|m| (m.channel_id.clone(), m.id.clone()));
                        if let Some((ch_id, rkey)) = deleted_rkey {
                            state
                                .messages
                                .retain(|m| !(m.id == message_id && m.is_mine));
                            if state
                                .active_sheet
                                .as_ref()
                                .is_some_and(|s| s.id == sheet_id)
                            {
                                state.active_sheet = None;
                            }
                            state.pending_actions.push(UiAction::DismissSheet {
                                id: sheet_id,
                            });
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::MediumImpact,
                            });
                            state.commit_snapshot();
                            persist_snapshot = Some((
                                state.active_channel_id.clone(),
                                state.messages.clone(),
                            ));
                            notify_gpui = true;
                            if state.auth_status == AuthStatus::SignedIn {
                                if let Some(space) = state.active_space().cloned() {
                                    bg_job = Some(BgJob::DeleteMessage {
                                        space,
                                        channel_id: ch_id,
                                        rkey,
                                    });
                                }
                            }
                        }
                    }
                    SheetAction::CopyMessageText { message_id } => {
                        let text = state
                            .messages
                            .iter()
                            .find(|m| m.id == message_id)
                            .map(|m| m.text.clone());
                        if let Some(text) = text {
                            state.pending_actions.push(UiAction::CopyToClipboard { text });
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Selection,
                            });
                            notify_gpui = true;
                        }
                    }
                    SheetAction::CopyMessageLink { message_id } => {
                        let link = state
                            .messages
                            .iter()
                            .find(|m| m.id == message_id)
                            .map(|m| {
                                if m.uri.trim().is_empty() {
                                    m.id.clone()
                                } else {
                                    m.uri.clone()
                                }
                            });
                        if let Some(text) = link {
                            if state
                                .active_sheet
                                .as_ref()
                                .is_some_and(|s| s.id == sheet_id)
                            {
                                state.active_sheet = None;
                            }
                            state.pending_actions.push(UiAction::CopyToClipboard { text });
                            state.pending_actions.push(UiAction::DismissSheet { id: sheet_id });
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Selection,
                            });
                            state.commit_snapshot();
                            notify_gpui = true;
                        }
                    }
                    SheetAction::InspectReactions {
                        message_id,
                        initial_emoji,
                    } => {
                        bg_job = state.present_reactions_sheet(&message_id, initial_emoji);
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                    SheetAction::CopyText { text } => {
                        state.pending_actions.push(UiAction::CopyToClipboard { text });
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Success,
                        });
                    }
                    SheetAction::ToggleMuteSpace { space_id } => {
                        let now_muted = if state.muted_spaces.contains(&space_id) {
                            state.muted_spaces.remove(&space_id);
                            false
                        } else {
                            state.muted_spaces.insert(space_id.clone());
                            true
                        };
                        if let Some(active) = state.active_sheet.as_mut() {
                            if let SheetPayload::SpaceInfo {
                                space_id: sid,
                                is_muted,
                                ..
                            } = &mut active.payload
                            {
                                if sid == &space_id {
                                    *is_muted = now_muted;
                                }
                            }
                        }
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Selection,
                        });
                        if state.auth_status == AuthStatus::SignedIn {
                            bg_job = Some(BgJob::SetMute {
                                subject: MuteSubject::Actor(space_id),
                                muted: now_muted,
                            });
                        }
                        state.commit_snapshot();
                        workspace_cache_to_save = Some(state.to_workspace_cache());
                        notify_gpui = true;
                    }
                    SheetAction::ToggleMuteChannel { channel_id } => {
                        let now_muted = if state.muted_channels.contains(&channel_id) {
                            state.muted_channels.remove(&channel_id);
                            false
                        } else {
                            state.muted_channels.insert(channel_id.clone());
                            true
                        };
                        let is_active_ch = state.active_channel_id == channel_id;
                        let effective_muted =
                            now_muted || state.muted_spaces.contains(&state.active_space_id);
                        if is_active_ch {
                            if let Some(active) = state.active_sheet.as_mut() {
                                if let SheetPayload::ChannelInfo { is_muted, .. } =
                                    &mut active.payload
                                {
                                    *is_muted = effective_muted;
                                }
                            }
                        }
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::Selection,
                        });
                        if state.auth_status == AuthStatus::SignedIn {
                            let is_thread = state
                                .threads_by_space
                                .values()
                                .any(|list| list.iter().any(|t| t.id == channel_id));
                            let subject = if is_thread {
                                MuteSubject::Thread(channel_id)
                            } else {
                                MuteSubject::Channel(channel_id)
                            };
                            bg_job = Some(BgJob::SetMute {
                                subject,
                                muted: now_muted,
                            });
                        }
                        state.commit_snapshot();
                        workspace_cache_to_save = Some(state.to_workspace_cache());
                        notify_gpui = true;
                    }
                    SheetAction::CreateSpaceInvite { space_id } => {
                        if state.auth_status == AuthStatus::Demo
                            || self.live_client.lock().is_none()
                        {
                            let tail: String = space_id.chars().rev().take(6).collect();
                            let code = format!("demo-{tail}");
                            let url = invite_url_for_code(&code);
                            if let Some(active) = state.active_sheet.as_mut() {
                                if active.id == sheet_id {
                                    if let SheetPayload::SpaceInfo {
                                        invite_url,
                                        is_creating_invite,
                                        error,
                                        ..
                                    } = &mut active.payload
                                    {
                                        *invite_url = Some(url.clone());
                                        *is_creating_invite = false;
                                        *error = None;
                                    }
                                }
                            }
                            state
                                .invitations_by_space
                                .entry(space_id.clone())
                                .or_default()
                                .insert(
                                    0,
                                    SpaceInvitation {
                                        code,
                                        created_by: String::new(),
                                        active: true,
                                        created_at: String::new(),
                                        expires_at: None,
                                        uses: 0,
                                        max_uses: None,
                                        skip_approval: false,
                                    },
                                );
                            state.refresh_open_admin_sheet(&space_id);
                            state.pending_actions.push(UiAction::CopyToClipboard { text: url });
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Success,
                            });
                            state.commit_snapshot();
                            notify_gpui = true;
                        } else {
                            let is_admin = state
                                .active_sheet
                                .as_ref()
                                .is_some_and(|s| s.id == sheet_id && matches!(&s.payload, SheetPayload::SpaceAdmin { .. }));
                            if let Some(active) = state.active_sheet.as_mut() {
                                if active.id == sheet_id {
                                    if let SheetPayload::SpaceInfo {
                                        is_creating_invite,
                                        error,
                                        ..
                                    } = &mut active.payload
                                    {
                                        *is_creating_invite = true;
                                        *error = None;
                                    }
                                }
                            }
                            if is_admin {
                                state.admin_busy = true;
                                state.admin_error = None;
                                state.refresh_open_admin_sheet(&space_id);
                            }
                            state.commit_snapshot();
                            notify_gpui = true;
                            bg_job = Some(BgJob::CreateSpaceInvite { sheet_id, space_id });
                        }
                    }
                    SheetAction::LeaveSpace { space_id } => {
                        if state.auth_status == AuthStatus::Demo
                            || self.live_client.lock().is_none()
                        {
                            let _ = state.remove_space_locally(&space_id);
                            if state.active_sheet.as_ref().is_some_and(|s| s.id == sheet_id) {
                                state.active_sheet = None;
                                state
                                    .pending_actions
                                    .push(UiAction::DismissSheet { id: sheet_id });
                            }
                            state.feed_banner = Some("Left Space.".to_string());
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Success,
                            });
                            state.commit_snapshot();
                            workspace_cache_to_save = Some(state.to_workspace_cache());
                            notify_gpui = true;
                        } else {
                            if let Some(active) = state.active_sheet.as_mut() {
                                if active.id == sheet_id {
                                    if let SheetPayload::SpaceInfo {
                                        is_leaving,
                                        error,
                                        ..
                                    } = &mut active.payload
                                    {
                                        *is_leaving = true;
                                        *error = None;
                                    }
                                }
                            }
                            state.commit_snapshot();
                            notify_gpui = true;
                            bg_job = Some(BgJob::LeaveSpace { sheet_id, space_id });
                        }
                    }
                    SheetAction::OpenEditProfile => {
                        state.present_edit_profile_sheet();
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                    SheetAction::OpenThread { thread_id } => {
                        if state.active_sheet.as_ref().is_some_and(|s| s.id == sheet_id) {
                            state.active_sheet = None;
                            state.pending_actions.push(UiAction::DismissSheet { id: sheet_id });
                        }
                        let space_id = state.active_space_id.clone();
                        bg_job = state.switch_to_channel(
                            space_id,
                            thread_id,
                            &self.demo_client,
                            &self.local_store,
                        );
                        notify_gpui = true;
                    }
                    SheetAction::CreateThreadFromMessage { message_id, name } => {
                        let channel_id = state.active_channel_id.clone();
                        bg_job = state.start_create_thread(
                            channel_id,
                            name,
                            Some(message_id),
                            Some(sheet_id),
                            &self.demo_client,
                            &self.local_store,
                        );
                        notify_gpui = true;
                    }
                    SheetAction::ToggleFollowThread { thread_id } => {
                        if let Some(job) = state.toggle_follow_thread(&thread_id) {
                            bg_job = Some(job);
                        }
                        notify_gpui = true;
                    }
                    SheetAction::SetThreadClosed { thread_id, closed } => {
                        let space_id = state.active_space_id.clone();
                        if state.auth_status == AuthStatus::Demo {
                            if let Some(list) = state.threads_by_space.get_mut(&space_id) {
                                if let Some(t) = list.iter_mut().find(|t| t.id == thread_id) {
                                    t.is_closed = closed;
                                }
                            }
                            state.refresh_open_channel_sheet();
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Selection,
                            });
                            state.commit_snapshot();
                            notify_gpui = true;
                        } else if let Some(space) = state.active_space().cloned() {
                            bg_job = Some(BgJob::UpdateThread {
                                space,
                                thread_id,
                                closed: Some(closed),
                                locked: None,
                            });
                        }
                    }
                    SheetAction::SetThreadLocked { thread_id, locked } => {
                        let space_id = state.active_space_id.clone();
                        if state.auth_status == AuthStatus::Demo {
                            if let Some(list) = state.threads_by_space.get_mut(&space_id) {
                                if let Some(t) = list.iter_mut().find(|t| t.id == thread_id) {
                                    t.is_locked = locked;
                                }
                            }
                            state.refresh_open_channel_sheet();
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Selection,
                            });
                            state.commit_snapshot();
                            notify_gpui = true;
                        } else if let Some(space) = state.active_space().cloned() {
                            bg_job = Some(BgJob::UpdateThread {
                                space,
                                thread_id,
                                closed: None,
                                locked: Some(locked),
                            });
                        }
                    }
                    SheetAction::DeleteThread { thread_id } => {
                        let space_id = state.active_space_id.clone();
                        if state.auth_status == AuthStatus::Demo {
                            let parent_ch = state
                                .threads_by_space
                                .get(&space_id)
                                .and_then(|list| list.iter().find(|t| t.id == thread_id))
                                .map(|t| t.channel_id.clone());
                            if let Some(list) = state.threads_by_space.get_mut(&space_id) {
                                list.retain(|t| t.id != thread_id);
                            }
                            if state.active_sheet.as_ref().is_some_and(|s| s.id == sheet_id) {
                                state.active_sheet = None;
                                state.pending_actions.push(UiAction::DismissSheet { id: sheet_id });
                            }
                            if state.active_channel_id == thread_id {
                                let fallback = parent_ch.or_else(|| {
                                    state
                                        .channels_by_space
                                        .get(&space_id)
                                        .and_then(|chs| chs.first())
                                        .map(|c| c.id.clone())
                                });
                                if let Some(target_ch) = fallback {
                                    bg_job = state.switch_to_channel(
                                        space_id,
                                        target_ch,
                                        &self.demo_client,
                                        &self.local_store,
                                    );
                                } else {
                                    state.commit_snapshot();
                                }
                            } else {
                                state.commit_snapshot();
                            }
                            notify_gpui = true;
                        } else if let Some(space) = state.active_space().cloned() {
                            if state.active_sheet.as_ref().is_some_and(|s| s.id == sheet_id) {
                                state.active_sheet = None;
                                state.pending_actions.push(UiAction::DismissSheet { id: sheet_id });
                            }
                            state.commit_snapshot();
                            notify_gpui = true;
                            bg_job = Some(BgJob::DeleteThread { space, thread_id });
                        }
                    }
                    SheetAction::ToggleReaction { message_id, emoji } => {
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
                                if let Some(rx) = msg.reactions.iter_mut().find(|r| r.emoji == emoji)
                                {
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
                    SheetAction::ToggleFollowEmojiPack { pack_uri } => {
                        if state.auth_status == AuthStatus::Demo {
                            let is_followed = if state.followed_packs.contains_key(&pack_uri) {
                                state.followed_packs.remove(&pack_uri);
                                false
                            } else {
                                state
                                    .followed_packs
                                    .insert(pack_uri.clone(), "demo-follow".to_string());
                                true
                            };
                            state.invalidate_emoji_cache();
                            if let Some(active) = state.active_sheet.as_mut() {
                                if active.id == sheet_id {
                                    if let SheetPayload::EmojiPack {
                                        is_followed: f,
                                        is_updating,
                                        error,
                                        ..
                                    } = &mut active.payload
                                    {
                                        *f = is_followed;
                                        *is_updating = false;
                                        *error = None;
                                    }
                                }
                            }
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Success,
                            });
                            state.commit_snapshot();
                            notify_gpui = true;
                        } else if state.auth_status == AuthStatus::SignedIn {
                            let existing_follow_rkey =
                                state.followed_packs.get(&pack_uri).cloned();
                            if let Some(active) = state.active_sheet.as_mut() {
                                if active.id == sheet_id {
                                    if let SheetPayload::EmojiPack {
                                        is_updating,
                                        error,
                                        ..
                                    } = &mut active.payload
                                    {
                                        *is_updating = true;
                                        *error = None;
                                    }
                                }
                            }
                            state.commit_snapshot();
                            notify_gpui = true;
                            bg_job = Some(BgJob::ToggleFollowEmojiPack {
                                sheet_id,
                                pack_uri,
                                existing_follow_rkey,
                            });
                        }
                    }
                    SheetAction::InsertEmojiIntoComposer { shortcode } => {
                        let clean = shortcode.trim();
                        if !clean.is_empty() && !state.active_channel_id.is_empty() {
                            let key = if state.editing_target.is_some() {
                                format!("__edit__{}", state.active_channel_id)
                            } else {
                                state.active_channel_id.clone()
                            };
                            let existing = state.channel_drafts.get(&key).cloned().unwrap_or_default();
                            let needs_space =
                                !existing.is_empty() && !existing.chars().last().is_some_and(char::is_whitespace);
                            let mut next_draft = existing;
                            if needs_space {
                                next_draft.push(' ');
                            }
                            next_draft.push_str(clean);
                            next_draft.push(' ');
                            state.channel_drafts.insert(key.clone(), next_draft.clone());
                            if state.editing_target.is_none() {
                                let _ = self.local_store.save_draft(&key, &next_draft);
                            }
                            state.draft_revision += 1;
                        }
                        if state.active_sheet.as_ref().is_some_and(|s| s.id == sheet_id) {
                            state.active_sheet = None;
                            state.pending_actions.push(UiAction::DismissSheet { id: sheet_id });
                        }
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::LightImpact,
                        });
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                    SheetAction::OpenExternalUrl { url } => {
                        let trimmed = url.trim();
                        if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Selection,
                            });
                            state.pending_actions.push(UiAction::OpenExternalUrl {
                                url: trimmed.to_string(),
                            });
                        }
                    }
                    SheetAction::SimulateIncomingMessage => {
                        let chunks = self
                            .demo_client
                            .next_simulated_stream_chunks(&state.active_channel_id);
                        let mut ingested = false;
                        for chunk in chunks {
                            let parsed = state.stream_parser.push_chunk(&chunk);
                            for stream_event in parsed.events {
                                if let StreamEvent::MessageCreated { message } = stream_event {
                                    state.messages.push(message);
                                    ingested = true;
                                }
                            }
                        }
                        if ingested {
                            state.scroll_to_bottom_seq += 1;
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Success,
                            });
                            state.commit_snapshot();
                            persist_snapshot =
                                Some((state.active_channel_id.clone(), state.messages.clone()));
                            notify_gpui = true;
                        }
                    }
                    SheetAction::RefreshChannel => {
                        state.active_sheet = None;
                        state.pending_actions.push(UiAction::DismissSheet { id: sheet_id });
                        if state.auth_status != AuthStatus::Demo {
                            if let Some(space) = state.active_space().cloned() {
                                let channel_id = state.active_channel_id.clone();
                                state.is_loading_messages = true;
                                bg_job = Some(BgJob::LoadChannel { space, channel_id });
                            }
                        }
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                    SheetAction::SwitchToDemo => {
                        state.load_demo_workspace(&self.demo_client);
                        state.pending_actions.push(UiAction::DismissSheet { id: sheet_id });
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                    SheetAction::SignOut => {
                        state.reset_signed_out();
                        state.pending_actions.push(UiAction::DismissSheet { id: sheet_id });
                        state.pending_actions.push(UiAction::TriggerHaptic {
                            kind: HapticKind::MediumImpact,
                        });
                        state.commit_snapshot();
                        notify_gpui = true;
                        bg_job = Some(BgJob::SignOut);
                    }
                    SheetAction::Close => {
                        if state
                            .active_sheet
                            .as_ref()
                            .is_some_and(|s| s.id == sheet_id)
                        {
                            state.active_sheet = None;
                        }
                        state.pending_actions.push(UiAction::DismissSheet {
                            id: sheet_id,
                        });
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                },
                HostEvent::ContextMenuItemSelected { menu_id, item_id } => {
                    let message_id = state.menu_targets.remove(&menu_id);
                    if let Some(message_id) = message_id {
                        match item_id.as_str() {
                            "reply" => {
                                let reply = state
                                    .messages
                                    .iter()
                                    .find(|m| m.id == message_id)
                                    .map(|target| MessageReplyRef {
                                        message_id: target.id.clone(),
                                        uri: target.uri.clone(),
                                        author_name: target.author.display_name.clone(),
                                        preview: truncate_preview(&target.text, 72),
                                        author_avatar_url: target.author.avatar_url.clone(),
                                    });
                                if let Some(reply) = reply {
                                    state.editing_target = None;
                                    state.reply_target = Some(reply);
                                    state.pending_actions.push(UiAction::TriggerHaptic {
                                        kind: HapticKind::Selection,
                                    });
                                    state.commit_snapshot();
                                    notify_gpui = true;
                                }
                            }
                            "copy" => {
                                let text = state
                                    .messages
                                    .iter()
                                    .find(|m| m.id == message_id)
                                    .map(|m| m.text.clone());
                                if let Some(text) = text {
                                    state.pending_actions.push(UiAction::CopyToClipboard { text });
                                    state.pending_actions.push(UiAction::TriggerHaptic {
                                        kind: HapticKind::Selection,
                                    });
                                    notify_gpui = true;
                                }
                            }
                            "edit" => {
                                if let Some(orig) = state
                                    .messages
                                    .iter()
                                    .find(|m| m.id == message_id && m.is_mine)
                                    .map(|m| m.text.clone())
                                {
                                    let ch = state.active_channel_id.clone();
                                    state.reply_target = None;
                                    state.pending_attachments.clear();
                                    state.channel_drafts.remove(&format!("__edit__{ch}"));
                                    state.editing_target = Some((message_id, orig));
                                    state.draft_revision += 1;
                                    state.pending_actions.push(UiAction::TriggerHaptic {
                                        kind: HapticKind::Selection,
                                    });
                                    state.commit_snapshot();
                                    notify_gpui = true;
                                }
                            }
                            "react_fire" => {
                                let mut live_react = None;
                                if let Some(msg) =
                                    state.messages.iter_mut().find(|m| m.id == message_id)
                                {
                                    let was_reacted = msg
                                        .reactions
                                        .iter()
                                        .any(|r| r.emoji == "🔥" && r.reacted_by_me);
                                    msg.toggle_reaction("🔥");
                                    live_react = Some((
                                        msg.channel_id.clone(),
                                        msg.author_did.clone(),
                                        msg.id.clone(),
                                        msg.uri.clone(),
                                        was_reacted,
                                    ));
                                    if !was_reacted {
                                        state.record_reaction_use("🔥");
                                    }
                                    state.refresh_open_message_sheet(&message_id);
                                    state.pending_actions.push(UiAction::TriggerHaptic {
                                        kind: HapticKind::LightImpact,
                                    });
                                    state.commit_snapshot();
                                    if !was_reacted {
                                        workspace_cache_to_save = Some(state.to_workspace_cache());
                                    }
                                    persist_snapshot = Some((
                                        state.active_channel_id.clone(),
                                        state.messages.clone(),
                                    ));
                                    notify_gpui = true;
                                }
                                if state.auth_status == AuthStatus::SignedIn {
                                    if let (
                                        Some(space),
                                        Some((channel_id, author_did, rkey, uri, was_reacted)),
                                    ) = (state.active_space().cloned(), live_react)
                                    {
                                        if was_reacted {
                                            let known = state.my_reaction_rkeys.remove(&(
                                                channel_id.clone(),
                                                rkey.clone(),
                                                "🔥".to_string(),
                                            ));
                                            bg_job = Some(BgJob::RemoveReaction {
                                                space,
                                                channel_id,
                                                target_rkey: rkey,
                                                emoji: "🔥".to_string(),
                                                known_reaction_rkey: known,
                                            });
                                        } else {
                                            bg_job = Some(BgJob::AddReaction {
                                                space,
                                                channel_id,
                                                author_did,
                                                rkey,
                                                uri,
                                                emoji: "🔥".to_string(),
                                                custom_emoji: None,
                                            });
                                        }
                                    }
                                }
                            }
                            "inspect" => {
                                if state.present_message_sheet(&message_id) {
                                    state.commit_snapshot();
                                    notify_gpui = true;
                                }
                            }
                            "delete" => {
                                let deleted = state
                                    .messages
                                    .iter()
                                    .find(|m| m.id == message_id && m.is_mine)
                                    .map(|m| (m.channel_id.clone(), m.id.clone()));
                                if let Some((ch_id, rkey)) = deleted {
                                    state
                                        .messages
                                        .retain(|m| !(m.id == message_id && m.is_mine));
                                    state.pending_actions.push(UiAction::TriggerHaptic {
                                        kind: HapticKind::MediumImpact,
                                    });
                                    state.commit_snapshot();
                                    persist_snapshot = Some((
                                        state.active_channel_id.clone(),
                                        state.messages.clone(),
                                    ));
                                    notify_gpui = true;
                                    if state.auth_status == AuthStatus::SignedIn {
                                        if let Some(space) = state.active_space().cloned() {
                                            bg_job = Some(BgJob::DeleteMessage {
                                                space,
                                                channel_id: ch_id,
                                                rkey,
                                            });
                                        }
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
                HostEvent::ContextMenuDismissed { menu_id } => {
                    state.menu_targets.remove(&menu_id);
                }
                HostEvent::ThemeChanged { is_dark, palette } => {
                    let theme_changed = state.is_dark != is_dark;
                    let palette_changed = palette.is_some() && state.dynamic_palette != palette;
                    if theme_changed || palette_changed {
                        state.is_dark = is_dark;
                        if palette.is_some() {
                            state.dynamic_palette = palette;
                        }
                        if theme_changed {
                            state.pending_actions.push(UiAction::SetStatusBarStyle {
                                style: if is_dark {
                                    StatusBarStyle::LightContent
                                } else {
                                    StatusBarStyle::DarkContent
                                },
                            });
                        }
                        state.commit_snapshot();
                        notify_gpui = true;
                    }
                }
            }

            let actions = std::mem::take(&mut state.pending_actions);
            let snapshot = if notify_gpui {
                Some((*state.snapshot).clone())
            } else {
                None
            };
            BridgeUpdate { snapshot, actions }
        };

        if let Some((channel_id, messages)) = persist_snapshot {
            self.inner
                .lock()
                .messages_by_channel
                .insert(channel_id.clone(), messages.clone());
            self.save_messages_async(channel_id, messages);
        }
        if notify_gpui {
            self.wake_gpui();
        }
        if let Some((ch, body)) = draft_to_save {
            if flush_draft {
                self.schedule_save_draft(ch, body);
                self.flush_pending_draft();
            } else {
                self.schedule_save_draft(ch, body);
            }
        } else if flush_draft {
            self.flush_pending_draft();
        }
        if let Some(cache) = workspace_cache_to_save {
            self.save_workspace_cache_async(cache);
        }
        if let Some(job) = bg_job {
            self.run_bg_job(job);
        }
        for job in extra_bg_jobs {
            self.run_bg_job(job);
        }
        update
    }

}
