use super::*;

pub(super) enum BgJob {
    StartOAuth {
        handle: String,
        appview_url: String,
    },
    CompleteOAuth {
        pending: PendingOAuthFlow,
        url: String,
    },
    LoginAppPassword {
        identifier: String,
        app_password: String,
        pds_url: Option<String>,
        appview_url: String,
    },
    LoadSpace {
        space: Space,
    },
    LoadMoreMembers {
        space: Space,
        cursor: String,
    },
    LoadMoreThreads {
        space: Space,
        cursor: String,
    },
    LoadInvitation {
        code: String,
        community: Option<String>,
    },
    JoinInvitation {
        code: String,
        community_did: Option<String>,
    },
    CreateSpaceInvite {
        sheet_id: String,
        space_id: String,
    },
    LeaveSpace {
        sheet_id: String,
        space_id: String,
    },
    LoadChannel {
        space: Space,
        channel_id: String,
    },
    PutReadCursor {
        space: Space,
        channel_id: String,
        cursor: String,
    },
    CreateThread {
        space: Space,
        channel_id: String,
        name: String,
        anchor: Option<ThreadAnchor>,
    },
    SetThreadFollowing {
        space: Space,
        thread_id: String,
        follow: bool,
    },
    UpdateThread {
        space: Space,
        thread_id: String,
        closed: Option<bool>,
        locked: Option<bool>,
    },
    DeleteThread {
        space: Space,
        thread_id: String,
    },
    FindMessage {
        space: Space,
        channel_id: String,
        target_message_id: String,
        start_cursor: Option<String>,
    },
    LoadOlderMessages {
        space: Space,
        channel_id: String,
        cursor: String,
    },
    SendMessage {
        space: Space,
        channel_id: String,
        text: String,
        facets: Vec<TextFacet>,
        parent_uri: Option<String>,
        attachments: Vec<PendingAttachment>,
        local_id: String,
    },
    EditMessage {
        space: Space,
        channel_id: String,
        rkey: String,
        text: String,
        facets: Vec<TextFacet>,
        created_at_iso: String,
        parent_uri: Option<String>,
    },
    DeleteMessage {
        space: Space,
        channel_id: String,
        rkey: String,
    },
    LoadUserProfile {
        sheet_id: String,
        did: String,
    },
    LoadMessageReactions {
        sheet_id: String,
        space: Space,
        channel_id: String,
        message_author: String,
        message_rkey: String,
        message_id: String,
        initial_emoji: Option<String>,
    },
    AddReaction {
        space: Space,
        channel_id: String,
        author_did: String,
        rkey: String,
        uri: String,
        emoji: String,
        custom_emoji: Option<(String, Option<String>)>,
    },
    RemoveReaction {
        space: Space,
        channel_id: String,
        target_rkey: String,
        emoji: String,
        known_reaction_rkey: Option<String>,
    },
    LoadEmojiPack {
        sheet_id: Option<String>,
        owner_did: String,
        pack_rkey: String,
        pack_uri: String,
        web_url: Option<String>,
        focused_emoji_uri: Option<String>,
    },
    ToggleFollowEmojiPack {
        sheet_id: String,
        pack_uri: String,
        existing_follow_rkey: Option<String>,
    },
    SaveProfile {
        profile: ProfileUpdateInput,
        status: StatusUpdateInput,
    },
    SetStatus {
        status: StatusUpdateInput,
    },
    LoadNotifications {
        cursor: Option<String>,
    },
    MarkNotificationsSeen {
        seen_at: String,
    },
    ClearNotifications {
        cleared_at: String,
    },
    LoadSpaceAdmin {
        space: Space,
    },
    UpdateSpaceSettings {
        space: Space,
        name: String,
        description: String,
        requires_approval_to_join: bool,
        link_embeds: bool,
    },
    CreateChannel {
        space: Space,
        name: String,
        kind: ChannelKind,
        category_rkey: Option<String>,
        description: Option<String>,
    },
    UpdateChannel {
        space: Space,
        channel_id: String,
        name: Option<String>,
        description: Option<String>,
        category_rkey: Option<String>,
        remove_category: bool,
    },
    ApplyChannelLayout {
        space: Space,
        diff: ChannelLayoutDiff,
        desired_categories: Vec<String>,
        desired_groups: Vec<(Option<String>, Vec<String>)>,
        generation: u64,
    },
    DeleteChannel {
        space: Space,
        channel_id: String,
    },
    CreateCategory {
        space: Space,
        name: String,
    },
    UpdateCategory {
        space: Space,
        category_rkey: String,
        name: String,
    },
    DeleteCategory {
        space: Space,
        category_rkey: String,
    },
    DeleteInvitation {
        space: Space,
        code: String,
    },
    KickMember {
        space: Space,
        did: String,
        reason: Option<String>,
    },
    BanMember {
        space: Space,
        did: String,
        reason: Option<String>,
        hide_messages: Option<String>,
    },
    UnbanMember {
        space: Space,
        did: String,
        reason: Option<String>,
    },
    CreateRole {
        space: Space,
        name: String,
        color: Option<String>,
        permissions: Vec<String>,
        hoisted: bool,
        mentionable: bool,
    },
    UpdateRole {
        space: Space,
        role_rkey: String,
        name: Option<String>,
        color: Option<String>,
        permissions: Vec<String>,
        hoisted: bool,
        mentionable: bool,
    },
    DeleteRole {
        space: Space,
        role_rkey: String,
    },
    SetMemberRoles {
        space: Space,
        did: String,
        roles: Vec<String>,
    },
    ApproveApplication {
        space: Space,
        did: String,
    },
    DismissApplication {
        space: Space,
        did: String,
    },
    RefreshSpaceStructure {
        space: Space,
    },
    RefreshInvitations {
        space: Space,
    },
    SetCommunityOrder {
        order: Vec<String>,
    },
    SetMute {
        subject: MuteSubject,
        muted: bool,
    },
    RefreshBans {
        space: Space,
    },
    RefreshAfterReconnect {
        space: Space,
        channel_id: String,
    },
    RefreshChannelSilent {
        space: Space,
        channel_id: String,
    },
    SignOut,
}


impl ColaStore {
    pub(super) fn run_bg_job(self: &Arc<Self>, job: BgJob) {
        let store = Arc::clone(self);
        match job {
            BgJob::LoadNotifications { cursor } => {
                let Some(client) = store.live_client.lock().clone() else {
                    store.inner.lock().is_loading_notifications = false;
                    return;
                };
                std::thread::spawn(move || {
                    let is_initial = cursor.is_none();
                    let page_res = client.list_notifications(50, cursor.as_deref());
                    if let Ok(ref page) = page_res {
                        hydrate_missing_emojis_for_facets(
                            &client,
                            &store,
                            page.notifications.iter().flat_map(|n| n.facets.iter()),
                            std::iter::empty(),
                        );
                    }
                    let count_res = if is_initial {
                        client.get_unread_notification_count().ok()
                    } else {
                        None
                    };
                    {
                        let mut state = store.inner.lock();
                        state.is_loading_notifications = false;
                        if let Ok(page) = page_res {
                            if is_initial {
                                state.notifications = page.notifications;
                            } else {
                                let mut seen: HashSet<String> =
                                    state.notifications.iter().map(|n| n.id.clone()).collect();
                                for n in page.notifications {
                                    if seen.insert(n.id.clone()) {
                                        state.notifications.push(n);
                                    }
                                }
                            }
                            state.notifications_cursor = page.cursor;
                            if let Some(count) = count_res {
                                state.unread_notifications = count;
                            } else if is_initial {
                                state.unread_notifications = state
                                    .notifications
                                    .iter()
                                    .filter(|n| n.seen_at.is_none())
                                    .count() as u32;
                            }
                        }
                        state.commit_snapshot();
                    }
                    store.wake_both();
                    store.queue_media_for_snapshot();
                });
            }
            BgJob::MarkNotificationsSeen { seen_at } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    if let Ok(unread) = client.mark_notifications_seen(&seen_at) {
                        let mut state = store.inner.lock();
                        state.unread_notifications = unread;
                        state.commit_snapshot();
                        store.wake_host();
                    }
                });
            }
            BgJob::ClearNotifications { cleared_at } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    if let Ok(unread) = client.clear_notifications(&cleared_at) {
                        let mut state = store.inner.lock();
                        state.unread_notifications = unread;
                        state.commit_snapshot();
                        store.wake_host();
                    }
                });
            }
            BgJob::LoadSpaceAdmin { space } => {
                let Some(client) = store.live_client.lock().clone() else {
                    store.inner.lock().admin_loading = false;
                    return;
                };
                std::thread::spawn(move || {
                    let sid = space.id.clone();
                    let app = space.managing_app.clone();
                    let categories = if space.has_permission("category.create")
                        || space.has_permission("category.update")
                        || space.has_permission("category.delete")
                        || space.has_permission("channel.create")
                        || space.has_permission("channel.update")
                    {
                        client.list_categories(&sid, &app).ok()
                    } else {
                        None
                    };
                    let channels = client.list_channels(&sid, &app).ok();
                    let invitations = if space.has_permission("invitation.create")
                        || space.has_permission("invitation.delete")
                    {
                        client.list_invitations(&sid, &app).ok()
                    } else {
                        None
                    };
                    let roles = if space.has_permission("role.manage") {
                        client.list_roles(&sid, &app).ok()
                    } else {
                        None
                    };
                    let bans = if space.has_permission("member.ban")
                        || space.has_permission("member.unban")
                    {
                        client.list_bans(&sid, &app).ok()
                    } else {
                        None
                    };
                    let mod_log = if space.has_permission("moderation.viewLog") {
                        client.list_moderation_log(&sid, &app).ok()
                    } else {
                        None
                    };
                    let applications = if space.has_permission("approval.manage") {
                        client.list_applications(&sid, &app, false).ok()
                    } else {
                        None
                    };
                    {
                        let mut state = store.inner.lock();
                        state.admin_loading = false;
                        if let Some(c) = categories {
                            state.categories_by_space.insert(sid.clone(), c);
                        }
                        if let Some(chs) = channels {
                            state.channels_by_space.insert(sid.clone(), chs);
                        }
                        if let Some(i) = invitations {
                            state.invitations_by_space.insert(sid.clone(), i);
                        }
                        if let Some(r) = roles {
                            state.roles_by_space.insert(sid.clone(), r);
                        }
                        if let Some(b) = bans {
                            state.bans_by_space.insert(sid.clone(), b);
                        }
                        if let Some(l) = mod_log {
                            state.mod_log_by_space.insert(sid.clone(), l);
                        }
                        if let Some(a) = applications {
                            state.applications_by_space.insert(sid.clone(), a);
                        }
                        state.refresh_open_admin_sheet(&sid);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::UpdateSpaceSettings {
                space,
                name,
                description,
                requires_approval_to_join,
                link_embeds,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.update_community(
                        &space.id,
                        &space.managing_app,
                        Some(name.trim()).filter(|s| !s.is_empty()),
                        Some(description.trim()),
                        Some(requires_approval_to_join),
                        Some(link_embeds),
                    );
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(updated) => {
                                if let Some(sp) = state.spaces.iter_mut().find(|s| s.id == space.id) {
                                    sp.name = updated.name;
                                    sp.description = updated.description;
                                    sp.requires_approval_to_join = updated.requires_approval_to_join;
                                    sp.link_embeds = updated.link_embeds;
                                }
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Success,
                                });
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::CreateChannel {
                space,
                name,
                kind,
                category_rkey,
                description,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.create_channel(
                        &space.id,
                        &space.managing_app,
                        &name,
                        kind,
                        category_rkey.as_deref(),
                        description.as_deref(),
                    );
                    let refreshed = if res.is_ok() {
                        client.list_channels(&space.id, &space.managing_app).ok()
                    } else {
                        None
                    };
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(_) => {
                                if let Some(chs) = refreshed {
                                    state.channels_by_space.insert(space.id.clone(), chs);
                                }
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Success,
                                });
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::UpdateChannel {
                space,
                channel_id,
                name,
                description,
                category_rkey,
                remove_category,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.update_channel(
                        &channel_id,
                        &space.managing_app,
                        name.as_deref(),
                        description.as_deref(),
                        category_rkey.as_deref(),
                        remove_category,
                    );
                    let refreshed = if res.is_ok() {
                        client.list_channels(&space.id, &space.managing_app).ok()
                    } else {
                        None
                    };
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(_) => {
                                if let Some(chs) = refreshed {
                                    state.channels_by_space.insert(space.id.clone(), chs);
                                }
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::ApplyChannelLayout {
                space,
                diff,
                desired_categories,
                desired_groups,
                generation,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let mut op_err: Option<String> = None;
                    for (channel_id, target) in &diff.moves {
                        if let Err(err) = client.update_channel(
                            channel_id,
                            &space.managing_app,
                            None,
                            None,
                            target.as_deref(),
                            target.is_none(),
                        ) {
                            op_err = Some(err.to_string());
                            break;
                        }
                    }
                    if op_err.is_none() {
                        for (cat, ids) in &diff.reorders {
                            if let Err(err) = client.reorder_channels(
                                &space.id,
                                &space.managing_app,
                                cat.as_deref(),
                                ids,
                            ) {
                                op_err = Some(err.to_string());
                                break;
                            }
                        }
                    }
                    if op_err.is_none() {
                        if let Some(order) = &diff.category_order {
                            if let Err(err) =
                                client.reorder_categories(&space.id, &space.managing_app, order)
                            {
                                op_err = Some(err.to_string());
                            }
                        }
                    }

                    if let Some(err) = op_err {
                        let refreshed_channels =
                            client.list_channels(&space.id, &space.managing_app).ok();
                        let refreshed_categories =
                            client.list_categories(&space.id, &space.managing_app).ok();
                        let cache = {
                            let mut state = store.inner.lock();
                            state.admin_busy = false;
                            state.admin_error = Some(err);
                            if let Some(chs) = refreshed_channels {
                                state.channels_by_space.insert(space.id.clone(), chs);
                            }
                            if let Some(cats) = refreshed_categories {
                                state.categories_by_space.insert(space.id.clone(), cats);
                            }
                            state.refresh_open_admin_sheet(&space.id);
                            state.commit_snapshot();
                            state.to_workspace_cache()
                        };
                        let _ = store.local_store.save_workspace_cache(&cache);
                        store.wake_both();
                        return;
                    }

                    // Keep the optimistic layout visible and persist it immediately while
                    // waiting for AppView indexing to catch up.
                    let optimistic_cache = {
                        let mut state = store.inner.lock();
                        if state.layout_generation == generation {
                            state.admin_busy = false;
                            state.admin_error = None;
                            state.refresh_open_admin_sheet(&space.id);
                            state.commit_snapshot();
                            Some(state.to_workspace_cache())
                        } else {
                            None
                        }
                    };
                    if let Some(cache) = optimistic_cache {
                        let _ = store.local_store.save_workspace_cache(&cache);
                        store.wake_both();
                    }

                    let mut last_channels: Option<Vec<Channel>> = None;
                    let mut last_categories: Option<Vec<SpaceCategory>> = None;
                    for delay_ms in [700u64, 1500, 3000] {
                        std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                        if store.inner.lock().layout_generation != generation {
                            return;
                        }
                        let chs_res = client.list_channels(&space.id, &space.managing_app).ok();
                        let cats_res = client.list_categories(&space.id, &space.managing_app).ok();
                        if let Some(chs) = &chs_res {
                            last_channels = Some(chs.clone());
                        }
                        if let Some(cats) = &cats_res {
                            last_categories = Some(cats.clone());
                        }
                        if let (Some(cats), Some(chs)) = (cats_res, chs_res) {
                            let (srv_cats, srv_groups) = current_channel_layout(&cats, &chs);
                            if srv_cats == desired_categories && srv_groups == desired_groups {
                                let cache = {
                                    let mut state = store.inner.lock();
                                    if state.layout_generation != generation {
                                        return;
                                    }
                                    state.categories_by_space.insert(space.id.clone(), cats);
                                    state.channels_by_space.insert(space.id.clone(), chs);
                                    state.refresh_open_admin_sheet(&space.id);
                                    state.commit_snapshot();
                                    state.to_workspace_cache()
                                };
                                let _ = store.local_store.save_workspace_cache(&cache);
                                store.wake_both();
                                return;
                            }
                        }
                    }

                    let cache = {
                        let mut state = store.inner.lock();
                        if state.layout_generation != generation {
                            return;
                        }
                        if let Some(cats) = last_categories {
                            state.categories_by_space.insert(space.id.clone(), cats);
                        }
                        if let Some(chs) = last_channels {
                            state.channels_by_space.insert(space.id.clone(), chs);
                        }
                        state.admin_error = Some(
                            "Saved, but the server still shows the old order. Try again in a moment."
                                .to_string(),
                        );
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                        state.to_workspace_cache()
                    };
                    let _ = store.local_store.save_workspace_cache(&cache);
                    store.wake_both();
                });
            }
            BgJob::DeleteChannel { space, channel_id } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.delete_channel(&channel_id, &space.managing_app);
                    let refreshed = if res.is_ok() {
                        client.list_channels(&space.id, &space.managing_app).ok()
                    } else {
                        None
                    };
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(()) => {
                                if let Some(chs) = refreshed {
                                    state.channels_by_space.insert(space.id.clone(), chs);
                                } else if let Some(chs) = state.channels_by_space.get_mut(&space.id) {
                                    chs.retain(|c| c.id != channel_id);
                                }
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::CreateCategory { space, name } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.create_category(&space.id, &space.managing_app, &name);
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(cat) => state
                                .categories_by_space
                                .entry(space.id.clone())
                                .or_default()
                                .push(cat),
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::UpdateCategory {
                space,
                category_rkey,
                name,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.update_category(
                        &space.id,
                        &space.managing_app,
                        &category_rkey,
                        &name,
                    );
                    let refreshed = if res.is_ok() {
                        client.list_channels(&space.id, &space.managing_app).ok()
                    } else {
                        None
                    };
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(updated) => {
                                if let Some(cats) = state.categories_by_space.get_mut(&space.id) {
                                    if let Some(c) = cats.iter_mut().find(|c| c.rkey == category_rkey) {
                                        *c = updated;
                                    }
                                }
                                if let Some(chs) = refreshed {
                                    state.channels_by_space.insert(space.id.clone(), chs);
                                }
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::DeleteCategory {
                space,
                category_rkey,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.delete_category(&space.id, &space.managing_app, &category_rkey);
                    let refreshed = if res.is_ok() {
                        client.list_channels(&space.id, &space.managing_app).ok()
                    } else {
                        None
                    };
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(()) => {
                                if let Some(cats) = state.categories_by_space.get_mut(&space.id) {
                                    cats.retain(|c| c.rkey != category_rkey);
                                }
                                if let Some(chs) = refreshed {
                                    state.channels_by_space.insert(space.id.clone(), chs);
                                }
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::DeleteInvitation { space, code } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.delete_invitation(&space.id, &space.managing_app, &code);
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(()) => {
                                if let Some(invs) = state.invitations_by_space.get_mut(&space.id) {
                                    invs.retain(|i| i.code != code);
                                }
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::KickMember { space, did, reason } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.kick_member(
                        &space.id,
                        &space.managing_app,
                        &did,
                        reason.as_deref(),
                    );
                    let log_refreshed = if res.is_ok() && space.has_permission("moderation.viewLog") {
                        client.list_moderation_log(&space.id, &space.managing_app).ok()
                    } else {
                        None
                    };
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(()) => {
                                if let Some(ms) = state.members_by_space.get_mut(&space.id) {
                                    ms.retain(|m| m.did != did);
                                }
                                if let Some(l) = log_refreshed {
                                    state.mod_log_by_space.insert(space.id.clone(), l);
                                }
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Success,
                                });
                            }
                            Err(err) => {
                                state.admin_error = Some(err.to_string());
                                state.feed_banner = Some(format!("Kick failed: {err}"));
                            }
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::BanMember {
                space,
                did,
                reason,
                hide_messages,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.ban_member(
                        &space.id,
                        &space.managing_app,
                        &did,
                        reason.as_deref(),
                        hide_messages.as_deref(),
                    );
                    let bans_refreshed = if res.is_ok() {
                        client.list_bans(&space.id, &space.managing_app).ok()
                    } else {
                        None
                    };
                    let log_refreshed = if res.is_ok() && space.has_permission("moderation.viewLog") {
                        client.list_moderation_log(&space.id, &space.managing_app).ok()
                    } else {
                        None
                    };
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(()) => {
                                if let Some(ms) = state.members_by_space.get_mut(&space.id) {
                                    ms.retain(|m| m.did != did);
                                }
                                if let Some(b) = bans_refreshed {
                                    state.bans_by_space.insert(space.id.clone(), b);
                                }
                                if let Some(l) = log_refreshed {
                                    state.mod_log_by_space.insert(space.id.clone(), l);
                                }
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Success,
                                });
                            }
                            Err(err) => {
                                state.admin_error = Some(err.to_string());
                                state.feed_banner = Some(format!("Ban failed: {err}"));
                            }
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::UnbanMember { space, did, reason } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.unban_member(
                        &space.id,
                        &space.managing_app,
                        &did,
                        reason.as_deref(),
                    );
                    let log_refreshed = if res.is_ok() && space.has_permission("moderation.viewLog") {
                        client.list_moderation_log(&space.id, &space.managing_app).ok()
                    } else {
                        None
                    };
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(()) => {
                                if let Some(bs) = state.bans_by_space.get_mut(&space.id) {
                                    bs.retain(|b| b.did != did);
                                }
                                if let Some(l) = log_refreshed {
                                    state.mod_log_by_space.insert(space.id.clone(), l);
                                }
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::CreateRole {
                space,
                name,
                color,
                permissions,
                hoisted,
                mentionable,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.create_role(
                        &space.id,
                        &space.managing_app,
                        &name,
                        color.as_deref(),
                        &permissions,
                        hoisted,
                        mentionable,
                    );
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(role) => state
                                .roles_by_space
                                .entry(space.id.clone())
                                .or_default()
                                .push(role),
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::UpdateRole {
                space,
                role_rkey,
                name,
                color,
                permissions,
                hoisted,
                mentionable,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.update_role(
                        &space.id,
                        &space.managing_app,
                        &role_rkey,
                        name.as_deref(),
                        color.as_deref(),
                        Some(&permissions),
                        Some(hoisted),
                        Some(mentionable),
                    );
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(role) => {
                                if let Some(list) = state.roles_by_space.get_mut(&space.id) {
                                    if let Some(slot) = list.iter_mut().find(|r| r.rkey == role_rkey) {
                                        *slot = role;
                                    }
                                }
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::DeleteRole { space, role_rkey } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.delete_role(&space.id, &space.managing_app, &role_rkey);
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(()) => {
                                if let Some(list) = state.roles_by_space.get_mut(&space.id) {
                                    list.retain(|r| r.rkey != role_rkey);
                                }
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::SetMemberRoles { space, did, roles } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.set_member_roles(
                        &space.id,
                        &space.managing_app,
                        &did,
                        &roles,
                    );
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(updated_roles) => {
                                if let Some(ms) = state.members_by_space.get_mut(&space.id) {
                                    if let Some(m) = ms.iter_mut().find(|m| m.did == did) {
                                        m.roles = updated_roles.clone();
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
                                            *member_roles = updated_roles;
                                        }
                                    }
                                }
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Success,
                                });
                            }
                            Err(err) => {
                                state.admin_error = Some(err.to_string());
                                state.feed_banner = Some(format!("Role update failed: {err}"));
                            }
                        }
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::ApproveApplication { space, did } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.approve_application(&space.id, &space.managing_app, &did);
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(()) => {
                                if let Some(list) = state.applications_by_space.get_mut(&space.id) {
                                    list.retain(|a| a.did != did);
                                }
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Success,
                                });
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::DismissApplication { space, did } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.dismiss_application(&space.id, &space.managing_app, &did);
                    {
                        let mut state = store.inner.lock();
                        state.admin_busy = false;
                        match res {
                            Ok(()) => {
                                if let Some(list) = state.applications_by_space.get_mut(&space.id) {
                                    list.retain(|a| a.did != did);
                                }
                            }
                            Err(err) => state.admin_error = Some(err.to_string()),
                        }
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::RefreshSpaceStructure { space } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let channels = client.list_channels(&space.id, &space.managing_app).ok();
                    let categories = client.list_categories(&space.id, &space.managing_app).ok();
                    if channels.is_none() && categories.is_none() {
                        return;
                    }
                    let cache = {
                        let mut state = store.inner.lock();
                        if state.admin_busy {
                            return;
                        }
                        if let Some(chs) = channels {
                            state.channels_by_space.insert(space.id.clone(), chs);
                        }
                        if let Some(cats) = categories {
                            state.categories_by_space.insert(space.id.clone(), cats);
                        }
                        state.refresh_open_channel_sheet();
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                        state.to_workspace_cache()
                    };
                    store.save_workspace_cache_async(cache);
                    store.wake_both();
                });
            }
            BgJob::RefreshInvitations { space } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let Ok(invs) = client.list_invitations(&space.id, &space.managing_app) else {
                        return;
                    };
                    {
                        let mut state = store.inner.lock();
                        state.invitations_by_space.insert(space.id.clone(), invs);
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::SetCommunityOrder { order } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || match client.set_community_order(&order) {
                    Ok(prefs_space) => {
                        store.notify_wrote_to(&prefs_space, None);
                    }
                    Err(err) => {
                        {
                            let mut state = store.inner.lock();
                            state.feed_banner = Some(format!("Failed to save space order: {err}"));
                            state.commit_snapshot();
                        }
                        store.wake_both();
                    }
                });
            }
            BgJob::SetMute { subject, muted } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || match client.set_mute(&subject, muted) {
                    Ok(prefs_space) => {
                        store.notify_wrote_to(&prefs_space, None);
                    }
                    Err(err) => {
                        {
                            let mut state = store.inner.lock();
                            state.feed_banner = Some(format!("Failed to update mute: {err}"));
                            state.commit_snapshot();
                        }
                        store.wake_both();
                    }
                });
            }
            BgJob::RefreshBans { space } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let Ok(bans) = client.list_bans(&space.id, &space.managing_app) else {
                        return;
                    };
                    {
                        let mut state = store.inner.lock();
                        state.bans_by_space.insert(space.id.clone(), bans);
                        state.refresh_open_admin_sheet(&space.id);
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::RefreshAfterReconnect { space, channel_id } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let channels = client.list_channels(&space.id, &space.managing_app).ok();
                    let categories = client.list_categories(&space.id, &space.managing_app).ok();
                    let threads_page = client
                        .list_threads_page(&space.id, &space.managing_app, None, 100, None)
                        .ok();
                    let unreads = client
                        .list_unread_status(Some(&space.id), &space.managing_app)
                        .ok();
                    let members_page = client
                        .list_members_page(&space.id, &space.managing_app, 100, None)
                        .ok();
                    let messages_page = if channel_id.is_empty() {
                        None
                    } else {
                        client
                            .list_messages_page(&channel_id, &space.managing_app, 50, None)
                            .ok()
                    };
                    let unread_notifications = client.get_unread_notification_count().ok();
                    let fetched_prefs = client.get_preferences().ok();
                    if let Some(ref page) = messages_page {
                        hydrate_missing_emojis(&client, &store, &page.messages);
                        hydrate_missing_profiles(&client, &store, &page.messages);
                        discover_packs_from_messages(&client, &store, &page.messages);
                    }
                    let (cache, saved_msgs) = {
                        let mut state = store.inner.lock();
                        if !state.admin_busy {
                            if let Some(chs) = channels {
                                state.channels_by_space.insert(space.id.clone(), chs);
                            }
                            if let Some(cats) = categories {
                                state.categories_by_space.insert(space.id.clone(), cats);
                            }
                        }
                        if let Some(tp) = threads_page {
                            state.threads_by_space.insert(space.id.clone(), tp.threads);
                            state
                                .threads_cursor_by_space
                                .insert(space.id.clone(), tp.cursor);
                        }
                        if let Some(us) = unreads {
                            for u in us {
                                state.unread_by_channel.insert(u.channel_id.clone(), u);
                            }
                        }
                        if let Some(mp) = members_page {
                            if !mp.members.is_empty() {
                                state.members_by_space.insert(space.id.clone(), mp.members);
                            }
                            state
                                .members_cursor_by_space
                                .insert(space.id.clone(), mp.cursor);
                        }
                        let mut persist_msgs = None;
                        if let Some(page) = messages_page {
                            state.cache_channel_messages(channel_id.clone(), page.messages.clone());
                            state
                                .next_cursor_by_channel
                                .insert(channel_id.clone(), page.cursor);
                            if state.active_channel_id == channel_id {
                                state.messages = page.messages.clone();
                                state.is_loading_messages = false;
                            }
                            persist_msgs = Some((channel_id.clone(), page.messages));
                        }
                        if let Some(count) = unread_notifications {
                            state.unread_notifications = count;
                        }
                        if let Some(prefs) = fetched_prefs {
                            state.apply_actor_preferences(prefs);
                        }
                        state.refresh_open_channel_sheet();
                        state.refresh_open_admin_sheet(&space.id);
                        state.refresh_open_profile_sheets();
                        state.commit_snapshot();
                        (state.to_workspace_cache(), persist_msgs)
                    };
                    if let Some((cid, msgs)) = saved_msgs {
                        let _ = store.local_store.save_messages(&cid, &msgs);
                    }
                    store.save_workspace_cache_async(cache);
                    store.wake_both();
                    store.queue_media_for_snapshot();
                });
            }
            BgJob::RefreshChannelSilent { space, channel_id } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let Ok(page) =
                        client.list_messages_page(&channel_id, &space.managing_app, 50, None)
                    else {
                        return;
                    };
                    hydrate_missing_emojis(&client, &store, &page.messages);
                    hydrate_missing_profiles(&client, &store, &page.messages);
                    discover_packs_from_messages(&client, &store, &page.messages);
                    {
                        let mut state = store.inner.lock();
                        state.cache_channel_messages(channel_id.clone(), page.messages.clone());
                        state
                            .next_cursor_by_channel
                            .insert(channel_id.clone(), page.cursor);
                        if state.active_channel_id == channel_id {
                            state.messages = page.messages.clone();
                            state.is_loading_messages = false;
                        }
                        state.commit_snapshot();
                    }
                    let _ = store.local_store.save_messages(&channel_id, &page.messages);
                    store.wake_both();
                    store.queue_media_for_snapshot();
                });
            }
            BgJob::SignOut => {
                store.live_sync_gen.fetch_add(1, Ordering::AcqRel);
                store.live_sync_connected_once.store(false, Ordering::Release);
                store.live_sync_url.lock().clear();
                store.live_sync_aud.lock().clear();
                if let Some(mut handle) = store.live_sync.lock().take() {
                    std::thread::spawn(move || {
                        handle.stop();
                    });
                }
                *store.live_client.lock() = None;
                let _ = store.local_store.clear_session();
                let _ = store.local_store.clear_workspace_cache();
            }
            BgJob::StartOAuth {
                handle,
                appview_url,
            } => {
                std::thread::spawn(move || {
                    let result = build_http_client()
                        .and_then(|http| begin_oauth(&http, &handle, &appview_url));
                    match result {
                        Ok((auth_url, pending)) => {
                            {
                                let mut state = store.inner.lock();
                                state.pending_oauth = Some(pending);
                                state.auth_status = AuthStatus::SigningIn {
                                    stage: "Waiting for browser authorization…".to_string(),
                                };
                                state.pending_actions.push(UiAction::OpenAuthUrl {
                                    url: auth_url,
                                    callback_scheme: NATIVE_CALLBACK_SCHEME.to_string(),
                                });
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.auth_status = AuthStatus::SignedOut;
                                state.auth_error = Some(err.to_string());
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::CompleteOAuth { pending, url } => {
                std::thread::spawn(move || {
                    let result = build_http_client()
                        .and_then(|http| complete_oauth(&http, &pending, &url));
                    match result {
                        Ok(session) => store.finish_sign_in(session),
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.auth_status = AuthStatus::SignedOut;
                                state.auth_error = Some(err.to_string());
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::LoginAppPassword {
                identifier,
                app_password,
                pds_url,
                appview_url,
            } => {
                std::thread::spawn(move || {
                    let result = build_http_client().and_then(|http| {
                        login_with_app_password(
                            &http,
                            &identifier,
                            &app_password,
                            pds_url.as_deref(),
                            &appview_url,
                        )
                    });
                    match result {
                        Ok(session) => store.finish_sign_in(session),
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.auth_status = AuthStatus::SignedOut;
                                state.auth_error = Some(err.to_string());
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::LoadMoreMembers { space, cursor } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.list_members_page(
                        &space.id,
                        &space.managing_app,
                        100,
                        Some(&cursor),
                    );
                    let mut avatar_urls = Vec::new();
                    {
                        let mut state = store.inner.lock();
                        state.loading_more_members_spaces.remove(&space.id);
                        if let Ok(page) = res {
                            let list = state
                                .members_by_space
                                .entry(space.id.clone())
                                .or_default();
                            let existing: HashSet<String> =
                                list.iter().map(|m| m.did.clone()).collect();
                            for m in page.members {
                                if !existing.contains(&m.did) {
                                    if let Some(url) = m.avatar_url.clone() {
                                        avatar_urls.push(url);
                                    }
                                    list.push(m);
                                }
                            }
                            let next_cursor = if page.cursor.as_deref() == Some(cursor.as_str()) {
                                None
                            } else {
                                page.cursor
                            };
                            state
                                .members_cursor_by_space
                                .insert(space.id.clone(), next_cursor);
                        }
                        state.commit_snapshot();
                    }
                    store.wake_both();
                    if !avatar_urls.is_empty() {
                        store.queue_media_urls(avatar_urls);
                    }
                });
            }
            BgJob::LoadMoreThreads { space, cursor } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.list_threads_page(
                        &space.id,
                        &space.managing_app,
                        None,
                        100,
                        Some(&cursor),
                    );
                    {
                        let mut state = store.inner.lock();
                        state.loading_more_threads_spaces.remove(&space.id);
                        if let Ok(page) = res {
                            let list = state
                                .threads_by_space
                                .entry(space.id.clone())
                                .or_default();
                            let existing: HashSet<String> =
                                list.iter().map(|t| t.id.clone()).collect();
                            for t in page.threads {
                                if !existing.contains(&t.id) {
                                    list.push(t);
                                }
                            }
                            let next_cursor = if page.cursor.as_deref() == Some(cursor.as_str()) {
                                None
                            } else {
                                page.cursor
                            };
                            state
                                .threads_cursor_by_space
                                .insert(space.id.clone(), next_cursor);
                        }
                        state.commit_snapshot();
                    }
                    store.wake_both();
                });
            }
            BgJob::LoadSpace { space } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let (members, members_cursor) = client
                        .list_members_page(&space.id, &space.managing_app, 100, None)
                        .map(|p| (p.members, p.cursor))
                        .unwrap_or_default();
                    let mut space_emoji_uris = Vec::new();
                    let mut fetched_space_packs = Vec::new();
                    if let Ok(catalog) = client.get_emoji_catalog(&space.id) {
                        let mut state = store.inner.lock();
                        for em in catalog.emojis {
                            space_emoji_uris.push(em.uri.clone());
                            state.emoji_registry.insert(em.uri.clone(), em);
                        }
                        fetched_space_packs = catalog.packs;
                        state.invalidate_emoji_cache();
                    }
                    let channels_res = client.list_channels(&space.id, &space.managing_app);
                    let (fetched_threads, threads_cursor) = client
                        .list_threads_page(&space.id, &space.managing_app, None, 100, None)
                        .map(|p| (p.threads, p.cursor))
                        .unwrap_or_default();
                    let fetched_unreads = client
                        .list_unread_status(Some(&space.id), &space.managing_app)
                        .unwrap_or_default();
                    match channels_res {
                        Ok(channels) => {
                            let preferred_ch_id = store
                                .inner
                                .lock()
                                .last_channel_by_space
                                .get(&space.id)
                                .cloned();
                            let target_ch_id = preferred_ch_id
                                .filter(|id| {
                                    channels.iter().any(|c| &c.id == id)
                                        || fetched_threads.iter().any(|t| &t.id == id)
                                })
                                .or_else(|| {
                                    channels
                                        .iter()
                                        .find(|c| c.kind == ChannelKind::Text)
                                        .or_else(|| channels.first())
                                        .map(|c| c.id.clone())
                                });
                            let (messages, next_cursor) = if let Some(ch_id) = &target_ch_id {
                                client
                                    .list_messages_page(ch_id, &space.managing_app, 50, None)
                                    .map(|p| (p.messages, p.cursor))
                                    .unwrap_or_default()
                            } else {
                                (Vec::new(), None)
                            };
                            hydrate_missing_emojis(&client, &store, &messages);
                            hydrate_missing_profiles(&client, &store, &messages);
                            discover_packs_from_messages(&client, &store, &messages);
                            let active_ch_id = target_ch_id.unwrap_or_default();
                            let (workspace_to_save, read_job) = {
                                let mut state = store.inner.lock();
                                if !active_ch_id.is_empty() {
                                    state.cache_channel_messages(
                                        active_ch_id.clone(),
                                        messages.clone(),
                                    );
                                    state
                                        .next_cursor_by_channel
                                        .insert(active_ch_id.clone(), next_cursor);
                                    state
                                        .last_channel_by_space
                                        .insert(space.id.clone(), active_ch_id.clone());
                                }
                                state
                                    .channels_by_space
                                    .insert(space.id.clone(), channels);
                                state
                                    .threads_by_space
                                    .insert(space.id.clone(), fetched_threads);
                                state
                                    .threads_cursor_by_space
                                    .insert(space.id.clone(), threads_cursor);
                                if !members.is_empty() {
                                    state.members_by_space.insert(space.id.clone(), members);
                                }
                                state
                                    .members_cursor_by_space
                                    .insert(space.id.clone(), members_cursor);
                                for u in fetched_unreads {
                                    state.unread_by_channel.insert(u.channel_id.clone(), u);
                                }
                                if !space_emoji_uris.is_empty() {
                                    state
                                        .space_emoji_uris
                                        .insert(space.id.clone(), space_emoji_uris);
                                }
                                if !fetched_space_packs.is_empty() {
                                    state
                                        .space_packs
                                        .insert(space.id.clone(), fetched_space_packs);
                                }
                                let mut rj = None;
                                if state.active_space_id == space.id {
                                    state.active_channel_id = active_ch_id.clone();
                                    state.messages = messages.clone();
                                    state.is_loading_messages = false;
                                    state.scroll_to_bottom_seq += 1;
                                    if !active_ch_id.is_empty() {
                                        rj = state.mark_channel_read(&active_ch_id);
                                    }
                                }
                                state.commit_snapshot();
                                (state.to_workspace_cache(), rj)
                            };
                            if let Some(job) = read_job {
                                Self::run_bg_job(&store, job);
                            }
                            if !active_ch_id.is_empty() {
                                let _ = store.local_store.save_messages(&active_ch_id, &messages);
                            }
                            let _ = store.local_store.save_workspace_cache(&workspace_to_save);
                            store.wake_both();
                            store.queue_media_for_snapshot();
                            if !active_ch_id.is_empty() {
                                Self::restart_live_sync(
                                    Arc::clone(&store),
                                    Arc::clone(&client),
                                    space.clone(),
                                    active_ch_id,
                                );
                            }
                            Self::spawn_preload_space_channels(store, client, space);
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.is_loading_messages = false;
                                state.feed_banner = Some(format!("Failed to load channels: {err}"));
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::CreateThread {
                space,
                channel_id,
                name,
                anchor,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    match client.create_thread(
                        &space.id,
                        &space.managing_app,
                        &channel_id,
                        &name,
                        anchor.as_ref(),
                    ) {
                        Ok(created) => {
                            let new_id = created.id.clone();
                            {
                                let mut state = store.inner.lock();
                                let entry = state
                                    .threads_by_space
                                    .entry(space.id.clone())
                                    .or_default();
                                entry.retain(|t| t.id != new_id);
                                entry.insert(0, created);
                                if !state.active_channel_id.is_empty() && !state.messages.is_empty()
                                {
                                    let prev_ch = state.active_channel_id.clone();
                                    let prev_msgs = state.messages.clone();
                                    state.cache_channel_messages(prev_ch, prev_msgs);
                                }
                                state.active_space_id = space.id.clone();
                                state.active_channel_id = new_id.clone();
                                state.messages.clear();
                                state.messages_by_channel.insert(new_id.clone(), Vec::new());
                                state.is_loading_messages = false;
                                state.feed_banner = None;
                                state.reply_target = None;
                                state.editing_target = None;
                                state.pending_attachments.clear();
                                state.draft_revision += 1;
                                state.scroll_to_bottom_seq += 1;
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Success,
                                });
                                state.commit_snapshot();
                            }
                            store.wake_both();
                            Self::restart_live_sync(store, client, space, new_id);
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.is_loading_messages = false;
                                state.feed_banner = Some(format!("Failed to create thread: {err}"));
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::SetThreadFollowing {
                space,
                thread_id,
                follow,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = if follow {
                        client.follow_thread(&thread_id, &space.managing_app)
                    } else {
                        client.unfollow_thread(&thread_id, &space.managing_app)
                    };
                    if let Err(err) = res {
                        {
                            let mut state = store.inner.lock();
                            if let Some(list) = state.threads_by_space.get_mut(&space.id) {
                                if let Some(t) = list.iter_mut().find(|t| t.id == thread_id) {
                                    t.following = !follow;
                                }
                            }
                            state.refresh_open_channel_sheet();
                            state.feed_banner = Some(format!("Failed to update follow: {err}"));
                            state.commit_snapshot();
                        }
                        store.wake_both();
                    }
                });
            }
            BgJob::UpdateThread {
                space,
                thread_id,
                closed,
                locked,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    match client.update_thread(
                        &thread_id,
                        &space.managing_app,
                        None,
                        closed,
                        locked,
                    ) {
                        Ok(updated) => {
                            {
                                let mut state = store.inner.lock();
                                let entry = state
                                    .threads_by_space
                                    .entry(space.id.clone())
                                    .or_default();
                                if let Some(slot) = entry.iter_mut().find(|t| t.id == updated.id) {
                                    *slot = updated;
                                } else {
                                    entry.insert(0, updated);
                                }
                                state.refresh_open_channel_sheet();
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.feed_banner = Some(format!("Failed to update thread: {err}"));
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::DeleteThread { space, thread_id } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    match client.delete_thread(&thread_id, &space.managing_app) {
                        Ok(()) => {
                            let next_channel = {
                                let mut state = store.inner.lock();
                                let parent_ch = state
                                    .threads_by_space
                                    .get(&space.id)
                                    .and_then(|list| list.iter().find(|t| t.id == thread_id))
                                    .map(|t| t.channel_id.clone());
                                if let Some(list) = state.threads_by_space.get_mut(&space.id) {
                                    list.retain(|t| t.id != thread_id);
                                }
                                let switched = if state.active_channel_id == thread_id {
                                    let fallback = parent_ch.or_else(|| {
                                        state
                                            .channels_by_space
                                            .get(&space.id)
                                            .and_then(|chs| chs.first())
                                            .map(|c| c.id.clone())
                                    });
                                    if let Some(target_ch) = fallback {
                                        state.switch_to_channel(
                                            space.id.clone(),
                                            target_ch.clone(),
                                            &store.demo_client,
                                            &store.local_store,
                                        );
                                        Some(target_ch)
                                    } else {
                                        state.commit_snapshot();
                                        None
                                    }
                                } else {
                                    state.commit_snapshot();
                                    None
                                };
                                switched
                            };
                            store.wake_both();
                            if let Some(ch_id) = next_channel {
                                Self::restart_live_sync(store, client, space, ch_id);
                            }
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.feed_banner = Some(format!("Failed to delete thread: {err}"));
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::PutReadCursor {
                space,
                channel_id,
                cursor,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    if let Ok(statuses) = client.put_read_cursors(
                        &space.id,
                        &space.managing_app,
                        &[(&channel_id, &cursor)],
                    ) {
                        {
                            let mut state = store.inner.lock();
                            for u in statuses {
                                state.unread_by_channel.insert(u.channel_id.clone(), u);
                            }
                            state.commit_snapshot();
                        }
                        store.wake_both();
                    }
                });
            }
            BgJob::LoadChannel { space, channel_id } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    match client.list_messages_page(&channel_id, &space.managing_app, 50, None) {
                        Ok(page) => {
                            let messages = page.messages;
                            let next_cursor = page.cursor;
                            hydrate_missing_emojis(&client, &store, &messages);
                            hydrate_missing_profiles(&client, &store, &messages);
                            discover_packs_from_messages(&client, &store, &messages);
                            let (workspace_to_save, read_job) = {
                                let mut state = store.inner.lock();
                                state.cache_channel_messages(channel_id.clone(), messages.clone());
                                state
                                    .next_cursor_by_channel
                                    .insert(channel_id.clone(), next_cursor);
                                let mut rj = None;
                                if state.active_channel_id == channel_id {
                                    state.messages = messages.clone();
                                    state.is_loading_messages = false;
                                    state.scroll_to_bottom_seq += 1;
                                    rj = state.mark_channel_read(&channel_id);
                                }
                                state.commit_snapshot();
                                (state.to_workspace_cache(), rj)
                            };
                            if let Some(job) = read_job {
                                Self::run_bg_job(&store, job);
                            }
                            let _ = store.local_store.save_messages(&channel_id, &messages);
                            let _ = store.local_store.save_workspace_cache(&workspace_to_save);
                            store.wake_both();
                            store.queue_media_for_snapshot();
                            Self::restart_live_sync(store, client, space, channel_id);
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                if state.active_channel_id == channel_id {
                                    state.is_loading_messages = false;
                                    state.feed_banner =
                                        Some(format!("Failed to load messages: {err}"));
                                }
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::SendMessage {
                space,
                channel_id,
                text,
                facets,
                parent_uri,
                attachments,
                local_id,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    match client.send_message(
                        &channel_id,
                        &space.managing_app,
                        &text,
                        &facets,
                        parent_uri.as_deref(),
                        &attachments,
                    ) {
                        Ok(real_rkey) => {
                            let _ = store.local_store.save_session(&client.current_session());
                            let to_persist = {
                                let mut state = store.inner.lock();
                                state.outgoing_messages.remove(&local_id);
                                let reconcile = |list: &mut Vec<Message>| {
                                    if list.iter().any(|m| m.id == real_rkey) {
                                        list.retain(|m| m.id != local_id);
                                    } else if let Some(msg) =
                                        list.iter_mut().find(|m| m.id == local_id)
                                    {
                                        msg.id = real_rkey.clone();
                                    }
                                };
                                if state.active_channel_id == channel_id {
                                    reconcile(&mut state.messages);
                                }
                                if let Some(cached) = state.messages_by_channel.get_mut(&channel_id)
                                {
                                    reconcile(cached);
                                }
                                state.feed_banner = None;
                                state.commit_snapshot();
                                if state.active_channel_id == channel_id {
                                    Some((channel_id.clone(), state.messages.clone()))
                                } else {
                                    state
                                        .messages_by_channel
                                        .get(&channel_id)
                                        .map(|m| (channel_id.clone(), m.clone()))
                                }
                            };
                            if let Some((ch, msgs)) = to_persist {
                                let _ = store.local_store.save_messages(&ch, &msgs);
                            }
                            store.notify_wrote_to(&channel_id, None);
                            store.wake_both();
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                if let Some(rec) = state.outgoing_messages.get_mut(&local_id) {
                                    rec.state = DeliveryStateModel::Failed;
                                    rec.error = Some(err.to_string());
                                }
                                state.feed_banner = Some(format!("Send failed: {err}"));
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::MediumImpact,
                                });
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::EditMessage {
                space,
                channel_id,
                rkey,
                text,
                facets,
                created_at_iso,
                parent_uri,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    match client.edit_message(
                        &channel_id,
                        &space.managing_app,
                        &rkey,
                        &text,
                        &facets,
                        &created_at_iso,
                        parent_uri.as_deref(),
                    ) {
                        Ok(updated_at) => {
                            let _ = store.local_store.save_session(&client.current_session());
                            {
                                let mut state = store.inner.lock();
                                if let Some(msg) = state.messages.iter_mut().find(|m| m.id == rkey)
                                {
                                    msg.updated_at_iso = Some(updated_at);
                                }
                                state.feed_banner = None;
                                state.commit_snapshot();
                            }
                            store.notify_wrote_to(&channel_id, None);
                            store.wake_both();
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.feed_banner = Some(format!("Edit failed: {err}"));
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::DeleteMessage {
                space,
                channel_id,
                rkey,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    match client.delete_message(&channel_id, &space.managing_app, &rkey) {
                        Ok(()) => {
                            store.notify_wrote_to(&channel_id, None);
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.feed_banner = Some(format!("Delete failed: {err}"));
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::LoadUserProfile { sheet_id, did } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.get_actor_profile(&did);
                    let space_for_roles = {
                        let state = store.inner.lock();
                        state
                            .active_space()
                            .filter(|s| {
                                s.has_permission("role.manage")
                                    && !state.roles_by_space.contains_key(&s.id)
                            })
                            .cloned()
                    };
                    let fetched_roles = space_for_roles
                        .as_ref()
                        .and_then(|sp| client.list_roles(&sp.id, &sp.managing_app).ok());
                    let mut avatar_url = None;
                    {
                        let mut state = store.inner.lock();
                        if let (Some(sp), Some(roles)) = (space_for_roles, fetched_roles) {
                            state.roles_by_space.insert(sp.id, roles);
                        }
                        if let Ok(profile) = res {
                            avatar_url = profile.avatar_url.clone();
                            state.profile_cache.insert(did.clone(), profile);
                        }
                        if let Some(active) = state.active_sheet.as_ref() {
                            if active.id == sheet_id {
                                let detent = active.detent;
                                let payload = state.build_user_profile_payload(&did, false);
                                state.active_sheet = Some(ActiveSheetSnapshot {
                                    id: sheet_id,
                                    detent,
                                    payload,
                                });
                            }
                        }
                        state.commit_snapshot();
                    }
                    store.wake_both();
                    if let Some(url) = avatar_url {
                        store.queue_media_urls(vec![url]);
                    }
                });
            }
            BgJob::LoadMessageReactions {
                sheet_id,
                space,
                channel_id,
                message_author,
                message_rkey,
                message_id,
                initial_emoji,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client.list_reactions(
                        &channel_id,
                        &space.managing_app,
                        &message_author,
                        &message_rkey,
                        None,
                    );
                    {
                        let mut state = store.inner.lock();
                        match res {
                            Ok(reactions) => {
                                let updated_msg = if let Some(msg) =
                                    state.messages.iter_mut().find(|m| m.id == message_id)
                                {
                                    msg.reactions = reactions;
                                    Some(msg.clone())
                                } else {
                                    None
                                };
                                if let Some(active) = state.active_sheet.as_ref() {
                                    if active.id == sheet_id {
                                        let detent = active.detent;
                                        if let Some(msg) = updated_msg {
                                            let payload = state.build_reactions_payload(
                                                &msg,
                                                initial_emoji,
                                                false,
                                            );
                                            state.active_sheet = Some(ActiveSheetSnapshot {
                                                id: sheet_id,
                                                detent,
                                                payload,
                                            });
                                        }
                                    }
                                }
                            }
                            Err(_) => {
                                if let Some(active) = state.active_sheet.as_mut() {
                                    if active.id == sheet_id {
                                        if let SheetPayload::MessageReactions {
                                            is_loading, ..
                                        } = &mut active.payload
                                        {
                                            *is_loading = false;
                                        }
                                    }
                                }
                            }
                        }
                        state.commit_snapshot();
                    }
                    store.wake_both();
                    store.queue_media_for_snapshot();
                });
            }
            BgJob::AddReaction {
                space,
                channel_id,
                author_did,
                rkey,
                uri,
                emoji,
                custom_emoji,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let ce_ref = custom_emoji
                        .as_ref()
                        .map(|(u, c)| (u.as_str(), c.as_deref()));
                    match client.add_reaction(
                        &channel_id,
                        &space.managing_app,
                        &author_did,
                        &rkey,
                        &uri,
                        &emoji,
                        ce_ref,
                    ) {
                        Ok(rx_rkey) => {
                            store
                                .inner
                                .lock()
                                .my_reaction_rkeys
                                .insert((channel_id.clone(), rkey, emoji), rx_rkey);
                            store.notify_wrote_to(&channel_id, None);
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.feed_banner = Some(format!("Reaction failed: {err}"));
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::RemoveReaction {
                space,
                channel_id,
                target_rkey,
                emoji,
                known_reaction_rkey,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    match client.remove_reaction(
                        &channel_id,
                        &space.managing_app,
                        &target_rkey,
                        &emoji,
                        known_reaction_rkey.as_deref(),
                    ) {
                        Ok(()) => {
                            store.notify_wrote_to(&channel_id, None);
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.feed_banner = Some(format!("Remove reaction failed: {err}"));
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::LoadInvitation { code, community } => {
                let Some(client) = store.live_client.lock().clone() else {
                    store.inner.lock().invite_loading.remove(&code);
                    return;
                };
                std::thread::spawn(move || {
                    match client.get_invitation(&code, community.as_deref()) {
                        Ok(details) => {
                            if let Some(icon_url) = details.community_icon_url.as_deref() {
                                let _ = store.request_media(icon_url);
                            }
                            {
                                let mut state = store.inner.lock();
                                state.invite_loading.remove(&code);
                                state.invite_cache.insert(code, details);
                                state.commit_snapshot();
                            }
                            store.wake_gpui();
                        }
                        Err(_) => {
                            store.inner.lock().invite_loading.remove(&code);
                        }
                    }
                });
            }
            BgJob::JoinInvitation {
                code,
                community_did,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    let mut state = store.inner.lock();
                    state.invite_joining.remove(&code);
                    state.feed_banner = Some("Sign in to join Spaces.".to_string());
                    state.commit_snapshot();
                    store.wake_gpui();
                    return;
                };
                std::thread::spawn(move || {
                    let resolved = match community_did {
                        Some(did) => Ok((did, None)),
                        None => client
                            .get_invitation(&code, None)
                            .map(|inv| (inv.community_did.clone(), Some(inv))),
                    };
                    let (target_did, fetched_inv) = match resolved {
                        Ok(pair) => pair,
                        Err(err) => {
                            let mut state = store.inner.lock();
                            state.invite_joining.remove(&code);
                            state.feed_banner = Some(format!("Could not load invite: {err}"));
                            state.commit_snapshot();
                            store.wake_gpui();
                            return;
                        }
                    };
                    let already_member = fetched_inv.as_ref().is_some_and(|i| i.is_member)
                        || store.inner.lock().spaces.iter().any(|s| s.id == target_did);
                    if let Some(inv) = fetched_inv {
                        let mut state = store.inner.lock();
                        state.invite_cache.insert(code.clone(), inv);
                    }

                    let join_outcome = if already_member {
                        Ok(JoinCommunityOutcome::Joined)
                    } else {
                        client.join_community(&target_did, Some(&code))
                    };
                    match join_outcome {
                        Ok(JoinCommunityOutcome::Pending) => {
                            {
                                let mut state = store.inner.lock();
                                state.invite_joining.remove(&code);
                                state.invite_status.insert(code, "Requested".to_string());
                                state.feed_banner =
                                    Some("Join request sent — waiting for approval".to_string());
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Success,
                                });
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                        Ok(JoinCommunityOutcome::Joined) => {
                            let refreshed_spaces = client.list_communities().ok();
                            let target_space = refreshed_spaces
                                .as_ref()
                                .and_then(|list| list.iter().find(|s| s.id == target_did).cloned())
                                .or_else(|| {
                                    let state = store.inner.lock();
                                    state.invite_cache.get(&code).map(|inv| Space {
                                        id: inv.community_did.clone(),
                                        handle: inv.community_handle.clone(),
                                        name: inv.community_name.clone(),
                                        description: inv.community_description.clone(),
                                        managing_app: inv.managing_app.clone(),
                                        member_count: inv.member_count.saturating_add(1),
                                        icon_url: inv.community_icon_url.clone(),
                                        banner_url: None,
                                        is_owner: false,
                                        permissions: Vec::new(),
                                        requires_approval_to_join: false,
                                        link_embeds: true,
                                    })
                                });
                            let (channels, first_msgs, first_cursor, first_ch_id) =
                                if let Some(sp) = &target_space {
                                    let chs = client
                                        .list_channels(&sp.id, &sp.managing_app)
                                        .unwrap_or_default();
                                    let first_ch = chs
                                        .iter()
                                        .find(|c| c.kind == ChannelKind::Text)
                                        .or_else(|| chs.first())
                                        .cloned();
                                    if let Some(ch) = &first_ch {
                                        let (msgs, cursor) = client
                                            .list_messages_page(&ch.id, &sp.managing_app, 50, None)
                                            .map(|p| (p.messages, p.cursor))
                                            .unwrap_or_default();
                                        hydrate_missing_emojis(&client, &store, &msgs);
                                        hydrate_missing_profiles(&client, &store, &msgs);
                                        (chs, msgs, cursor, ch.id.clone())
                                    } else {
                                        (chs, Vec::new(), None, String::new())
                                    }
                                } else {
                                    (Vec::new(), Vec::new(), None, String::new())
                                };
                            {
                                let mut state = store.inner.lock();
                                state.invite_joining.remove(&code);
                                state.invite_status.insert(code.clone(), "Joined".to_string());
                                if let Some(inv) = state.invite_cache.get_mut(&code) {
                                    inv.is_member = true;
                                }
                                if let Some(list) = refreshed_spaces {
                                    state.spaces = list;
                                } else if let Some(sp) = target_space.clone() {
                                    if !state.spaces.iter().any(|s| s.id == sp.id) {
                                        state.spaces.push(sp);
                                    }
                                }
                                state.active_space_id = target_did.clone();
                                if !channels.is_empty() {
                                    state.channels_by_space.insert(target_did, channels);
                                }
                                if !first_ch_id.is_empty() {
                                    state.active_channel_id = first_ch_id.clone();
                                    state.cache_channel_messages(
                                        first_ch_id.clone(),
                                        first_msgs.clone(),
                                    );
                                    state
                                        .next_cursor_by_channel
                                        .insert(first_ch_id, first_cursor);
                                    state.messages = first_msgs;
                                    state.is_loading_messages = false;
                                }
                                state.feed_banner = None;
                                state.scroll_to_bottom_seq += 1;
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Success,
                                });
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                        Err(err) => {
                            let mut state = store.inner.lock();
                            state.invite_joining.remove(&code);
                            state.feed_banner = Some(format!("Could not join invite: {err}"));
                            state.commit_snapshot();
                            store.wake_gpui();
                        }
                    }
                });
            }
            BgJob::CreateSpaceInvite { sheet_id, space_id } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || match client.create_invitation(&space_id) {
                    Ok(code) => {
                        let url = invite_url_for_code(&code);
                        {
                            let mut state = store.inner.lock();
                            let is_admin = state
                                .active_sheet
                                .as_ref()
                                .is_some_and(|s| s.id == sheet_id && matches!(&s.payload, SheetPayload::SpaceAdmin { .. }));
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
                            if is_admin {
                                state.admin_busy = false;
                                state.admin_error = None;
                            }
                            state.refresh_open_admin_sheet(&space_id);
                            state.pending_actions.push(UiAction::CopyToClipboard { text: url });
                            state.pending_actions.push(UiAction::TriggerHaptic {
                                kind: HapticKind::Success,
                            });
                            state.commit_snapshot();
                        }
                        store.wake_both();
                    }
                    Err(err) => {
                        {
                            let mut state = store.inner.lock();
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
                                        *is_creating_invite = false;
                                        *error = Some(err.to_string());
                                    }
                                }
                            }
                            if is_admin {
                                state.admin_busy = false;
                                state.admin_error = Some(err.to_string());
                                state.refresh_open_admin_sheet(&space_id);
                            }
                            state.commit_snapshot();
                        }
                        store.wake_both();
                    }
                });
            }
            BgJob::LeaveSpace { sheet_id, space_id } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || match client.leave_community(&space_id) {
                    Ok(()) => {
                        let (next_space, cache) = {
                            let mut state = store.inner.lock();
                            let next = state.remove_space_locally(&space_id);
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
                            (next, state.to_workspace_cache())
                        };
                        let _ = store.local_store.save_workspace_cache(&cache);
                        store.wake_both();
                        if let Some(space) = next_space {
                            Self::run_bg_job(&store, BgJob::LoadSpace { space });
                        }
                    }
                    Err(err) => {
                        {
                            let mut state = store.inner.lock();
                            if let Some(active) = state.active_sheet.as_mut() {
                                if active.id == sheet_id {
                                    if let SheetPayload::SpaceInfo {
                                        is_leaving,
                                        error,
                                        ..
                                    } = &mut active.payload
                                    {
                                        *is_leaving = false;
                                        *error = Some(err.to_string());
                                    }
                                }
                            }
                            state.commit_snapshot();
                        }
                        store.wake_both();
                    }
                });
            }
            BgJob::LoadEmojiPack {
                sheet_id,
                owner_did,
                pack_rkey,
                pack_uri,
                web_url,
                focused_emoji_uri,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    let mut state = store.inner.lock();
                    state.pack_loading.remove(&pack_uri);
                    if let Some(sid) = sheet_id {
                        if state
                            .active_sheet
                            .as_ref()
                            .is_some_and(|s| s.id == sid)
                        {
                            let existing_focused =
                                state.active_sheet.as_ref().and_then(|s| match &s.payload {
                                    SheetPayload::EmojiPack { focused_emoji, .. } => {
                                        focused_emoji.clone()
                                    }
                                    _ => None,
                                });
                            state.active_sheet = Some(ActiveSheetSnapshot {
                                id: sid,
                                detent: SheetDetent::Large,
                                payload: SheetPayload::EmojiPack {
                                    pack_uri,
                                    owner_did,
                                    name: pack_rkey,
                                    description: String::new(),
                                    emojis: Vec::new(),
                                    focused_emoji: existing_focused,
                                    is_followed: false,
                                    is_loading: false,
                                    is_updating: false,
                                    error: Some(
                                        "Sign in to browse remote Bluemoji packs.".to_string(),
                                    ),
                                    web_url,
                                },
                            });
                            state.commit_snapshot();
                        }
                    }
                    store.wake_both();
                    return;
                };
                std::thread::spawn(move || match client.get_emoji_catalog(&owner_did) {
                    Ok(catalog) => {
                        let pack = catalog
                            .packs
                            .iter()
                            .find(|p| {
                                if let Some(target_uri) = focused_emoji_uri.as_deref() {
                                    p.emoji_uris.iter().any(|u| u == target_uri)
                                } else {
                                    false
                                }
                            })
                            .or_else(|| {
                                catalog
                                    .packs
                                    .iter()
                                    .find(|p| p.uri == pack_uri || p.uri.ends_with(&format!("/{pack_rkey}")))
                            })
                            .cloned()
                            .unwrap_or_else(|| EmojiPack {
                                uri: pack_uri.clone(),
                                owner_did: owner_did.clone(),
                                name: if pack_rkey == "catalog" {
                                    "Bluemoji Pack".to_string()
                                } else {
                                    pack_rkey.clone()
                                },
                                description: String::new(),
                                emoji_uris: catalog.emojis.iter().map(|e| e.uri.clone()).collect(),
                                follow_rkey: None,
                            });
                        let emoji_map: HashMap<String, CustomEmoji> = catalog
                            .emojis
                            .iter()
                            .cloned()
                            .map(|e| (e.uri.clone(), e))
                            .collect();
                        let mut pack_emojis: Vec<CustomEmoji> = Vec::new();
                        for uri in &pack.emoji_uris {
                            if let Some(em) = emoji_map.get(uri) {
                                let mut with_pack = em.clone();
                                if with_pack.pack_name.is_none() {
                                    with_pack.pack_name = Some(pack.name.clone());
                                }
                                pack_emojis.push(with_pack);
                            }
                        }
                        if pack_emojis.is_empty() && !catalog.emojis.is_empty() {
                            pack_emojis = catalog.emojis.clone();
                        }

                        {
                            let mut state = store.inner.lock();
                            state.pack_loading.remove(&pack_uri);
                            for em in catalog.emojis {
                                state.emoji_registry.insert(em.uri.clone(), em);
                            }
                            for em in &pack_emojis {
                                state.emoji_registry.insert(em.uri.clone(), em.clone());
                            }
                            state.cache_pack(pack.uri.clone(), (pack.clone(), pack_emojis.clone()));
                            if pack.uri != pack_uri {
                                state.cache_pack(
                                    pack_uri.clone(),
                                    (pack.clone(), pack_emojis.clone()),
                                );
                            }
                            if !state.discovered_pack_uris.contains(&pack.uri) {
                                state.discovered_pack_uris.push(pack.uri.clone());
                            }
                            state.invalidate_emoji_cache();
                            let is_followed = state.followed_packs.contains_key(&pack.uri)
                                || state.followed_packs.contains_key(&pack_uri);
                            let resolved_focused = focused_emoji_uri
                                .as_deref()
                                .and_then(|u| state.emoji_registry.get(u))
                                .map(|e| custom_emoji_to_model(e, &state.media_cache))
                                .or_else(|| {
                                    state.active_sheet.as_ref().and_then(|s| match &s.payload {
                                        SheetPayload::EmojiPack { focused_emoji, .. } => {
                                            focused_emoji.clone()
                                        }
                                        _ => None,
                                    })
                                });
                            let resolved_web_url = web_url.or_else(|| {
                                let rkey = pack.uri.rsplit('/').next().unwrap_or(&pack_rkey);
                                if !pack.owner_did.is_empty() && rkey != "catalog" {
                                    Some(format!(
                                        "https://colibri.social/emoji/{}/{}",
                                        pack.owner_did, rkey
                                    ))
                                } else {
                                    None
                                }
                            });
                            if let Some(sid) = sheet_id {
                                if state
                                    .active_sheet
                                    .as_ref()
                                    .is_some_and(|s| s.id == sid)
                                {
                                    state.active_sheet = Some(ActiveSheetSnapshot {
                                        id: sid,
                                        detent: SheetDetent::Large,
                                        payload: SheetPayload::EmojiPack {
                                            pack_uri: pack.uri,
                                            owner_did: pack.owner_did,
                                            name: pack.name,
                                            description: pack.description,
                                            emojis: pack_emojis
                                                .iter()
                                                .map(|e| custom_emoji_to_model(e, &state.media_cache))
                                                .collect(),
                                            focused_emoji: resolved_focused,
                                            is_followed,
                                            is_loading: false,
                                            is_updating: false,
                                            error: None,
                                            web_url: resolved_web_url,
                                        },
                                    });
                                }
                            }
                            state.commit_snapshot();
                        }
                        store.wake_both();
                        store.queue_media_for_snapshot();
                    }
                    Err(err) => {
                        {
                            let mut state = store.inner.lock();
                            state.pack_loading.remove(&pack_uri);
                            if let Some(sid) = sheet_id {
                                let existing_focused =
                                    state.active_sheet.as_ref().and_then(|s| match &s.payload {
                                        SheetPayload::EmojiPack { focused_emoji, .. } => {
                                            focused_emoji.clone()
                                        }
                                        _ => None,
                                    });
                                if state
                                    .active_sheet
                                    .as_ref()
                                    .is_some_and(|s| s.id == sid)
                                {
                                    state.active_sheet = Some(ActiveSheetSnapshot {
                                        id: sid,
                                        detent: SheetDetent::Large,
                                        payload: SheetPayload::EmojiPack {
                                            pack_uri,
                                            owner_did,
                                            name: pack_rkey,
                                            description: String::new(),
                                            emojis: Vec::new(),
                                            focused_emoji: existing_focused,
                                            is_followed: false,
                                            is_loading: false,
                                            is_updating: false,
                                            error: Some(format!("Failed to load emoji pack: {err}")),
                                            web_url,
                                        },
                                    });
                                }
                                state.commit_snapshot();
                            }
                        }
                        store.wake_both();
                    }
                });
            }
            BgJob::ToggleFollowEmojiPack {
                sheet_id,
                pack_uri,
                existing_follow_rkey,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let result = if let Some(fk) = existing_follow_rkey {
                        client.unfollow_emoji(&fk).map(|()| None)
                    } else {
                        client.follow_emoji_subject(&pack_uri).map(Some)
                    };
                    match result {
                        Ok(new_follow_rkey) => {
                            let mut state = store.inner.lock();
                            let is_followed = if let Some(fk) = new_follow_rkey {
                                state.followed_packs.insert(pack_uri.clone(), fk);
                                true
                            } else {
                                state.followed_packs.remove(&pack_uri);
                                false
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
                        }
                        Err(err) => {
                            let mut state = store.inner.lock();
                            if let Some(active) = state.active_sheet.as_mut() {
                                if active.id == sheet_id {
                                    if let SheetPayload::EmojiPack {
                                        is_updating,
                                        error,
                                        ..
                                    } = &mut active.payload
                                    {
                                        *is_updating = false;
                                        *error = Some(format!("Pack update failed: {err}"));
                                    }
                                }
                            }
                            state.commit_snapshot();
                        }
                    }
                    store.wake_both();
                });
            }
            BgJob::SaveProfile { profile, status } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    let res = client
                        .update_profile(&profile)
                        .and_then(|_| client.set_presence_status(&status));
                    match res {
                        Ok(()) => {
                            let updated = client.current_session();
                            let _ = store.local_store.save_session(&updated);
                            {
                                let mut state = store.inner.lock();
                                state.session = AuthSession::from_persisted(&updated);
                                state.is_saving_profile = false;
                                state.profile_save_error = None;
                                let new_name = state.session.display_name().to_string();
                                let new_avatar = state.session.avatar_url().map(str::to_string);
                                for msg in &mut state.messages {
                                    if msg.is_mine {
                                        msg.author.display_name = new_name.clone();
                                        if new_avatar.is_some() || profile.clear_avatar {
                                            msg.author.avatar_url = new_avatar.clone();
                                        }
                                    }
                                }
                                if let Some(sheet) = state.active_sheet.take() {
                                    state.pending_actions.push(UiAction::DismissSheet {
                                        id: sheet.id,
                                    });
                                }
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Success,
                                });
                                state.commit_snapshot();
                            }
                            store.wake_both();
                            store.queue_media_for_snapshot();
                        }
                        Err(err) => {
                            {
                                let mut state = store.inner.lock();
                                state.is_saving_profile = false;
                                state.profile_save_error = Some(err.to_string());
                                state.refresh_open_profile_sheets();
                                state.commit_snapshot();
                            }
                            store.wake_both();
                        }
                    }
                });
            }
            BgJob::SetStatus { status } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    if let Err(err) = client.set_presence_status(&status) {
                        {
                            let mut state = store.inner.lock();
                            state.feed_banner = Some(format!("Status update failed: {err}"));
                            state.commit_snapshot();
                        }
                        store.wake_both();
                    } else {
                        let _ = store.local_store.save_session(&client.current_session());
                    }
                });
            }
            BgJob::FindMessage {
                space,
                channel_id,
                target_message_id,
                start_cursor,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    const MAX_LOADED_MESSAGES: usize = 250;
                    const MAX_FIND_MESSAGE_PAGES: usize = 8;

                    let mut cursor = start_cursor;
                    let mut fetched_older: Vec<Message> = Vec::new();
                    let mut found_id: Option<String> = None;

                    for _ in 0..MAX_FIND_MESSAGE_PAGES {
                        let Ok(page) = client.list_messages_page(
                            &channel_id,
                            &space.managing_app,
                            50,
                            cursor.as_deref(),
                        ) else {
                            break;
                        };
                        if page.messages.is_empty() {
                            cursor = page.cursor;
                            break;
                        }
                        if found_id.is_none() {
                            found_id = page
                                .messages
                                .iter()
                                .find(|m| {
                                    m.id == target_message_id || m.uri == target_message_id
                                })
                                .map(|m| m.id.clone());
                        }
                        let mut combined = page.messages;
                        combined.append(&mut fetched_older);
                        fetched_older = combined;
                        cursor = page.cursor;
                        if found_id.is_some() || cursor.is_none() {
                            break;
                        }
                    }

                    hydrate_missing_emojis(&client, &store, &fetched_older);
                    hydrate_missing_profiles(&client, &store, &fetched_older);
                    let mut notify_host = false;
                    {
                        let mut state = store.inner.lock();
                        if state.active_channel_id == channel_id {
                            state.feed_banner = None;
                            if !fetched_older.is_empty() {
                                let mut seen = std::collections::HashSet::new();
                                let mut merged = Vec::with_capacity(
                                    fetched_older.len() + state.messages.len(),
                                );
                                for msg in fetched_older
                                    .into_iter()
                                    .chain(state.messages.drain(..))
                                {
                                    if seen.insert(msg.id.clone()) {
                                        merged.push(msg);
                                    }
                                }
                                if merged.len() > MAX_LOADED_MESSAGES {
                                    let len = merged.len();
                                    let start = if let Some(target_idx) = found_id
                                        .as_deref()
                                        .and_then(|id| merged.iter().position(|m| m.id == id))
                                    {
                                        target_idx
                                            .saturating_sub(MAX_LOADED_MESSAGES / 3)
                                            .min(len - MAX_LOADED_MESSAGES)
                                    } else {
                                        len - MAX_LOADED_MESSAGES
                                    };
                                    merged = merged
                                        .into_iter()
                                        .skip(start)
                                        .take(MAX_LOADED_MESSAGES)
                                        .collect();
                                }
                                state.messages = merged;
                            }
                            state
                                .next_cursor_by_channel
                                .insert(channel_id.clone(), cursor);
                            if let Some(id) = found_id {
                                state.scroll_to_message_seq += 1;
                                state.scroll_to_message_id = Some(id);
                                state.pending_actions.push(UiAction::TriggerHaptic {
                                    kind: HapticKind::Selection,
                                });
                                notify_host = true;
                            } else {
                                state.feed_banner = Some(
                                    "Couldn't find original message in recent history.".to_string(),
                                );
                            }
                            state.commit_snapshot();
                        }
                    }
                    if notify_host {
                        store.wake_both();
                    } else {
                        store.wake_gpui();
                    }
                    store.queue_media_for_snapshot();
                });
            }
            BgJob::LoadOlderMessages {
                space,
                channel_id,
                cursor,
            } => {
                let Some(client) = store.live_client.lock().clone() else {
                    return;
                };
                std::thread::spawn(move || {
                    const MAX_OLDER_WINDOW: usize = 300;
                    let page_res = client.list_messages_page(
                        &channel_id,
                        &space.managing_app,
                        50,
                        Some(&cursor),
                    );
                    if let Ok(ref page) = page_res {
                        hydrate_missing_emojis(&client, &store, &page.messages);
                        hydrate_missing_profiles(&client, &store, &page.messages);
                    }
                    {
                        let mut state = store.inner.lock();
                        if state.active_channel_id == channel_id {
                            state.is_loading_messages = false;
                            match page_res {
                                Ok(page) => {
                                    let mut seen = std::collections::HashSet::new();
                                    let mut merged = Vec::with_capacity(
                                        page.messages.len() + state.messages.len(),
                                    );
                                    for msg in page
                                        .messages
                                        .into_iter()
                                        .chain(state.messages.drain(..))
                                    {
                                        if seen.insert(msg.id.clone()) {
                                            merged.push(msg);
                                        }
                                    }
                                    if merged.len() > MAX_OLDER_WINDOW {
                                        let excess = merged.len() - MAX_OLDER_WINDOW;
                                        merged.drain(..excess);
                                    }
                                    state.messages = merged;
                                    state
                                        .next_cursor_by_channel
                                        .insert(channel_id.clone(), page.cursor);
                                }
                                Err(err) => {
                                    state.feed_banner =
                                        Some(format!("Failed to load older messages: {err}"));
                                }
                            }
                            state.commit_snapshot();
                        }
                    }
                    store.wake_gpui();
                    store.queue_media_for_snapshot();
                });
            }
        }
    }

}
