use super::*;

impl InnerState {
    pub(super) fn refresh_open_message_sheet(&mut self, message_id: &str) {
        let Some(active) = self.active_sheet.as_ref() else {
            return;
        };
        if let SheetPayload::MessageDetail {
            message_id: open_id,
            ..
        } = &active.payload
        {
            if open_id == message_id {
                if let Some(msg) = self.messages.iter().find(|m| m.id == message_id) {
                    let anchored_thread =
                        self.anchored_thread_for(&self.active_channel_id, message_id);
                    let id = active.id.clone();
                    let detent = active.detent;
                    self.active_sheet = Some(ActiveSheetSnapshot {
                        id,
                        detent,
                        payload: message_to_detail_payload(
                            msg,
                            anchored_thread,
                            &self.media_cache,
                            &self.emoji_registry,
                        ),
                    });
                }
            }
        }
    }

    pub(super) fn refresh_open_profile_sheets(&mut self) {
        let Some(active) = self.active_sheet.as_ref() else {
            return;
        };
        let id = active.id.clone();
        let detent = active.detent;
        match &active.payload {
            SheetPayload::AccountProfile { .. } => {
                self.active_sheet = Some(ActiveSheetSnapshot {
                    id,
                    detent,
                    payload: self.build_account_payload(),
                });
            }
            SheetPayload::EditProfile { .. } => {
                self.active_sheet = Some(ActiveSheetSnapshot {
                    id,
                    detent,
                    payload: self.build_edit_profile_payload(),
                });
            }
            _ => {}
        }
    }

    pub(super) fn refresh_open_sheet_media_paths(&mut self) {
        self.invalidate_emoji_cache();
        let Some(active) = self.active_sheet.as_mut() else {
            return;
        };
        match &mut active.payload {
            SheetPayload::MessageDetail {
                author_avatar_url,
                author_avatar_local_path,
                reactions,
                ..
            } => {
                *author_avatar_local_path = author_avatar_url
                    .as_deref()
                    .and_then(|u| self.media_cache.local_path_for(u));
                for rx in reactions.iter_mut() {
                    if rx.custom_emoji_url.is_none() {
                        if let Some(uri) = &rx.custom_emoji_uri {
                            rx.custom_emoji_url = self
                                .emoji_registry
                                .get(uri)
                                .and_then(|e| e.image_url.clone());
                        }
                    }
                    rx.custom_emoji_local_path = rx
                        .custom_emoji_url
                        .as_deref()
                        .and_then(|u| self.media_cache.local_path_for(u));
                }
            }
            SheetPayload::AccountProfile {
                avatar_url,
                avatar_local_path,
                ..
            }
            | SheetPayload::EditProfile {
                avatar_url,
                avatar_local_path,
                ..
            } => {
                *avatar_local_path = avatar_url
                    .as_deref()
                    .and_then(|u| self.media_cache.local_path_for(u));
            }
            SheetPayload::EmojiPack {
                emojis,
                focused_emoji,
                ..
            } => {
                for em in emojis.iter_mut() {
                    em.image_local_path = em
                        .image_url
                        .as_deref()
                        .and_then(|u| self.media_cache.local_path_for(u));
                }
                if let Some(fe) = focused_emoji.as_mut() {
                    fe.image_local_path = fe
                        .image_url
                        .as_deref()
                        .and_then(|u| self.media_cache.local_path_for(u));
                }
            }
            SheetPayload::ChannelInfo { .. } => {}
            SheetPayload::MessageReactions { reactions, .. } => {
                for group in reactions.iter_mut() {
                    group.custom_emoji_local_path = group
                        .custom_emoji_url
                        .as_deref()
                        .and_then(|u| self.media_cache.local_path_for(u));
                    for reactor in group.reactors.iter_mut() {
                        reactor.avatar_local_path = reactor
                            .avatar_url
                            .as_deref()
                            .and_then(|u| self.media_cache.local_path_for(u));
                    }
                }
            }
            SheetPayload::UserProfile {
                avatar_url,
                avatar_local_path,
                ..
            } => {
                *avatar_local_path = avatar_url
                    .as_deref()
                    .and_then(|u| self.media_cache.local_path_for(u));
            }
            SheetPayload::SpaceInfo {
                icon_url,
                icon_local_path,
                banner_url,
                banner_local_path,
                ..
            } => {
                *icon_local_path = icon_url
                    .as_deref()
                    .and_then(|u| self.media_cache.local_path_for(u));
                *banner_local_path = banner_url
                    .as_deref()
                    .and_then(|u| self.media_cache.local_path_for(u));
            }
            SheetPayload::SpaceAdmin { .. } => {}
        }
    }

    pub(super) fn build_account_payload(&self) -> SheetPayload {
        let method_label = match self.auth_method {
            AuthMethodLabel::OAuth => "ATProto OAuth (DPoP + PKCE)",
            AuthMethodLabel::AppPassword => "ATProto App Password",
            AuthMethodLabel::Demo => "Local Demo Mode",
        };
        let avatar_url = self.session.avatar_url().map(str::to_string);
        let avatar_local_path = avatar_url
            .as_deref()
            .and_then(|u| self.media_cache.local_path_for(u));
        SheetPayload::AccountProfile {
            display_name: self.session.display_name().to_string(),
            handle: self.session.handle().to_string(),
            did: self.session.did().to_string(),
            avatar_url,
            avatar_local_path,
            description: self.session.description().to_string(),
            pronouns: self.session.pronouns().to_string(),
            accent_color: self.session.accent_color().map(str::to_string),
            banner_color: self.session.banner_color().map(str::to_string),
            sync_bluesky: self.session.sync_bluesky(),
            online_state: self.session.online_state().to_string(),
            status_text: self.session.status_text().to_string(),
            status_emoji: self.session.status_emoji().to_string(),
            can_edit: matches!(self.auth_status, AuthStatus::SignedIn | AuthStatus::Demo),
            pds_url: self
                .pds_url
                .clone()
                .unwrap_or_else(|| "Local (no PDS)".to_string()),
            appview_url: self.appview_url.clone(),
            auth_method_label: method_label.to_string(),
        }
    }

    pub(super) fn build_edit_profile_payload(&self) -> SheetPayload {
        let avatar_url = self.session.avatar_url().map(str::to_string);
        let avatar_local_path = avatar_url
            .as_deref()
            .and_then(|u| self.media_cache.local_path_for(u));
        SheetPayload::EditProfile {
            display_name: self.session.display_name().to_string(),
            handle: self.session.handle().to_string(),
            description: self.session.description().to_string(),
            pronouns: self.session.pronouns().to_string(),
            avatar_url,
            avatar_local_path,
            accent_color: self.session.accent_color().map(str::to_string),
            banner_color: self.session.banner_color().map(str::to_string),
            sync_bluesky: self.session.sync_bluesky(),
            online_state: self.session.online_state().to_string(),
            status_text: self.session.status_text().to_string(),
            status_emoji: self.session.status_emoji().to_string(),
            is_saving: self.is_saving_profile,
            error: self.profile_save_error.clone(),
        }
    }

    pub(super) fn resolve_reactor(&self, did: &str) -> ReactorModel {
        if !did.is_empty() && did == self.session.did() {
            let avatar_url = self.session.avatar_url().map(str::to_string);
            let avatar_local_path = avatar_url
                .as_deref()
                .and_then(|u| self.media_cache.local_path_for(u));
            let display_name = self.session.display_name().to_string();
            return ReactorModel {
                did: did.to_string(),
                initials: make_initials(&display_name),
                display_name,
                handle: self.session.handle().to_string(),
                avatar_color: color_from_did(did),
                avatar_url,
                avatar_local_path,
                bridged_service: None,
            };
        }
        if let Some(member) = self.active_members().iter().find(|m| m.did == did) {
            let avatar_local_path = member
                .avatar_url
                .as_deref()
                .and_then(|u| self.media_cache.local_path_for(u));
            return ReactorModel {
                did: member.did.clone(),
                display_name: member.display_name.clone(),
                handle: member.handle.clone(),
                initials: make_initials(&member.display_name),
                avatar_color: member.avatar_color,
                avatar_url: member.avatar_url.clone(),
                avatar_local_path,
                bridged_service: None,
            };
        }
        if let Some(msg) = self.messages.iter().find(|m| m.author_did == did) {
            let avatar_local_path = msg
                .author
                .avatar_url
                .as_deref()
                .and_then(|u| self.media_cache.local_path_for(u));
            return ReactorModel {
                did: did.to_string(),
                display_name: msg.author.display_name.clone(),
                handle: msg.author.handle.clone(),
                initials: make_initials(&msg.author.display_name),
                avatar_color: msg.author.avatar_color,
                avatar_url: msg.author.avatar_url.clone(),
                avatar_local_path,
                bridged_service: None,
            };
        }
        let short = did
            .rsplit(':')
            .next()
            .unwrap_or(did)
            .chars()
            .take(12)
            .collect::<String>();
        ReactorModel {
            did: did.to_string(),
            display_name: short.clone(),
            handle: did.to_string(),
            initials: make_initials(&short),
            avatar_color: color_from_did(did),
            avatar_url: None,
            avatar_local_path: None,
            bridged_service: None,
        }
    }

    pub(super) fn build_reactions_payload(
        &self,
        msg: &Message,
        initial_emoji: Option<String>,
        is_loading: bool,
    ) -> SheetPayload {
        let my_did = self.session.did();
        let groups: Vec<ReactionGroupModel> = msg
            .reactions
            .iter()
            .map(|r| {
                let custom_emoji_url = r
                    .custom_emoji_uri
                    .as_deref()
                    .and_then(|uri| self.emoji_registry.get(uri))
                    .and_then(|em| em.image_url.clone());
                let custom_emoji_local_path = custom_emoji_url
                    .as_deref()
                    .and_then(|u| self.media_cache.local_path_for(u));
                let mut reactors: Vec<ReactorModel> = Vec::new();
                if r.reacted_by_me && !my_did.is_empty() && !r.reactors.iter().any(|d| d == my_did)
                {
                    reactors.push(self.resolve_reactor(my_did));
                }
                for did in &r.reactors {
                    reactors.push(self.resolve_reactor(did));
                }
                for br in &r.bridged_reactors {
                    reactors.push(ReactorModel {
                        did: format!("bridged:{}:{}", br.platform, br.remote_id),
                        display_name: br.name.clone(),
                        handle: String::new(),
                        initials: make_initials(&br.name),
                        avatar_color: color_from_did(&br.remote_id),
                        avatar_url: None,
                        avatar_local_path: None,
                        bridged_service: Some(br.platform.clone()),
                    });
                }
                ReactionGroupModel {
                    emoji: r.emoji.clone(),
                    count: r.count,
                    reacted_by_me: r.reacted_by_me,
                    custom_emoji_uri: r.custom_emoji_uri.clone(),
                    custom_emoji_url,
                    custom_emoji_local_path,
                    reactors,
                }
            })
            .collect();
        SheetPayload::MessageReactions {
            message_id: msg.id.clone(),
            initial_emoji,
            reactions: groups,
            is_loading,
        }
    }

    pub(super) fn present_reactions_sheet(
        &mut self,
        message_id: &str,
        initial_emoji: Option<String>,
    ) -> Option<BgJob> {
        let msg = self.messages.iter().find(|m| m.id == message_id)?.clone();
        let is_loading = self.auth_status == AuthStatus::SignedIn;
        self.sheet_seq += 1;
        let id = format!("sheet-reactions-{}", self.sheet_seq);
        let payload = self.build_reactions_payload(&msg, initial_emoji.clone(), is_loading);
        let detent = SheetDetent::Medium;
        self.active_sheet = Some(ActiveSheetSnapshot {
            id: id.clone(),
            detent,
            payload: payload.clone(),
        });
        self.pending_actions.push(UiAction::TriggerHaptic {
            kind: HapticKind::MediumImpact,
        });
        self.pending_actions.push(UiAction::PresentSheet {
            id: id.clone(),
            detent,
            payload,
        });
        if is_loading {
            let space = self.active_space().cloned()?;
            Some(BgJob::LoadMessageReactions {
                sheet_id: id,
                space,
                channel_id: msg.channel_id,
                message_author: msg.author_did,
                message_rkey: msg.id.clone(),
                message_id: msg.id,
                initial_emoji,
            })
        } else {
            None
        }
    }

    pub(super) fn build_user_profile_payload(&self, did: &str, is_loading: bool) -> SheetPayload {
        let active_sp = self.active_space();
        let is_self = !did.is_empty() && did == self.session.did();
        let space_id = active_sp.map(|s| s.id.clone());
        let can_kick = !is_self && active_sp.is_some_and(|s| s.has_permission("member.kick"));
        let can_ban = !is_self && active_sp.is_some_and(|s| s.has_permission("member.ban"));
        let can_manage_roles = active_sp.is_some_and(|s| s.has_permission("role.manage"));
        let member = self.active_members().iter().find(|m| m.did == did);
        let member_roles = member.map(|m| m.roles.clone()).unwrap_or_default();
        let space_roles: Vec<SpaceRoleModel> = if can_manage_roles {
            active_sp
                .and_then(|s| self.roles_by_space.get(&s.id))
                .map(|list| list.iter().map(role_to_model).collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        if let Some(cached) = self.profile_cache.get(did) {
            let avatar_local_path = cached
                .avatar_url
                .as_deref()
                .and_then(|u| self.media_cache.local_path_for(u));
            return SheetPayload::UserProfile {
                did: cached.did.clone(),
                display_name: if cached.display_name.trim().is_empty() {
                    cached.handle.clone()
                } else {
                    cached.display_name.clone()
                },
                handle: cached.handle.clone(),
                avatar_url: cached.avatar_url.clone(),
                avatar_local_path,
                description: cached.description.clone(),
                pronouns: cached.pronouns.clone(),
                accent_color: cached.accent_color.clone(),
                banner_color: cached.banner_color.clone(),
                online_state: if cached.online_state.is_empty() {
                    member
                        .map(|m| m.online_state.clone())
                        .unwrap_or_else(|| "offline".to_string())
                } else {
                    cached.online_state.clone()
                },
                status_text: cached.status_text.clone(),
                status_emoji: cached.status_emoji.clone(),
                is_bot: member.is_some_and(|m| m.is_bot),
                is_loading,
                space_id,
                can_kick,
                can_ban,
                can_manage_roles,
                member_roles,
                space_roles,
            };
        }
        if is_self {
            let avatar_url = self.session.avatar_url().map(str::to_string);
            let avatar_local_path = avatar_url
                .as_deref()
                .and_then(|u| self.media_cache.local_path_for(u));
            return SheetPayload::UserProfile {
                did: did.to_string(),
                display_name: self.session.display_name().to_string(),
                handle: self.session.handle().to_string(),
                avatar_url,
                avatar_local_path,
                description: self.session.description().to_string(),
                pronouns: self.session.pronouns().to_string(),
                accent_color: self.session.accent_color().map(str::to_string),
                banner_color: self.session.banner_color().map(str::to_string),
                online_state: self.session.online_state().to_string(),
                status_text: self.session.status_text().to_string(),
                status_emoji: self.session.status_emoji().to_string(),
                is_bot: false,
                is_loading,
                space_id,
                can_kick,
                can_ban,
                can_manage_roles,
                member_roles,
                space_roles,
            };
        }
        let fallback = self.resolve_reactor(did);
        SheetPayload::UserProfile {
            did: fallback.did,
            display_name: fallback.display_name,
            handle: fallback.handle,
            avatar_url: fallback.avatar_url,
            avatar_local_path: fallback.avatar_local_path,
            description: String::new(),
            pronouns: String::new(),
            accent_color: None,
            banner_color: None,
            online_state: member
                .map(|m| m.online_state.clone())
                .unwrap_or_else(|| "offline".to_string()),
            status_text: String::new(),
            status_emoji: String::new(),
            is_bot: member.is_some_and(|m| m.is_bot),
            is_loading,
            space_id,
            can_kick,
            can_ban,
            can_manage_roles,
            member_roles,
            space_roles,
        }
    }

    pub(super) fn present_user_profile_sheet(&mut self, did: &str) -> Option<BgJob> {
        if did.trim().is_empty() || did.starts_with("bridged:") {
            return None;
        }
        let should_fetch = self.auth_status == AuthStatus::SignedIn;
        if self.auth_status == AuthStatus::Demo {
            let sid = self.active_space_id.clone();
            self.seed_demo_admin_if_needed(&sid, &MockColaClient::new());
        }
        let is_loading = should_fetch && !self.profile_cache.contains_key(did);
        self.sheet_seq += 1;
        let id = format!("sheet-user-{}", self.sheet_seq);
        let payload = self.build_user_profile_payload(did, is_loading);
        let detent = SheetDetent::Medium;
        self.active_sheet = Some(ActiveSheetSnapshot {
            id: id.clone(),
            detent,
            payload: payload.clone(),
        });
        self.pending_actions.push(UiAction::TriggerHaptic {
            kind: HapticKind::Selection,
        });
        self.pending_actions.push(UiAction::PresentSheet {
            id: id.clone(),
            detent,
            payload,
        });
        if should_fetch {
            Some(BgJob::LoadUserProfile {
                sheet_id: id,
                did: did.to_string(),
            })
        } else {
            None
        }
    }

    pub(super) fn present_message_sheet(&mut self, message_id: &str) -> bool {
        let Some(msg) = self.messages.iter().find(|m| m.id == message_id) else {
            return false;
        };
        let anchored_thread = self
            .anchored_thread_for(&self.active_channel_id, message_id)
            .cloned();
        self.sheet_seq += 1;
        let id = format!("sheet-msg-{}", self.sheet_seq);
        let payload = message_to_detail_payload(
            msg,
            anchored_thread.as_ref(),
            &self.media_cache,
            &self.emoji_registry,
        );
        let detent = if msg.text.chars().count() > 280 {
            SheetDetent::Large
        } else {
            SheetDetent::Medium
        };
        self.active_sheet = Some(ActiveSheetSnapshot {
            id: id.clone(),
            detent,
            payload: payload.clone(),
        });
        self.pending_actions.push(UiAction::TriggerHaptic {
            kind: HapticKind::MediumImpact,
        });
        self.pending_actions.push(UiAction::PresentSheet {
            id,
            detent,
            payload,
        });
        true
    }

    pub(super) fn present_emoji_pack_sheet(
        &mut self,
        owner_did: String,
        pack_rkey: String,
        web_url: Option<String>,
        focused_emoji: Option<CustomEmojiModel>,
    ) -> (String, String) {
        let pack_uri = format!("at://{owner_did}/blue.moji.packs.pack/{pack_rkey}");
        self.sheet_seq += 1;
        let id = format!("sheet-emoji-pack-{}", self.sheet_seq);
        let cached = self.pack_cache.get(&pack_uri).cloned();
        let is_followed = self.followed_packs.contains_key(&pack_uri);
        let payload = if let Some((pack, emojis)) = cached {
            SheetPayload::EmojiPack {
                pack_uri: pack.uri.clone(),
                owner_did: pack.owner_did.clone(),
                name: pack.name,
                description: pack.description,
                emojis: emojis
                    .iter()
                    .map(|e| custom_emoji_to_model(e, &self.media_cache))
                    .collect(),
                focused_emoji,
                is_followed,
                is_loading: false,
                is_updating: false,
                error: None,
                web_url,
            }
        } else {
            SheetPayload::EmojiPack {
                pack_uri: pack_uri.clone(),
                owner_did,
                name: pack_rkey,
                description: String::new(),
                emojis: Vec::new(),
                focused_emoji,
                is_followed,
                is_loading: true,
                is_updating: false,
                error: None,
                web_url,
            }
        };
        let detent = SheetDetent::Large;
        self.active_sheet = Some(ActiveSheetSnapshot {
            id: id.clone(),
            detent,
            payload: payload.clone(),
        });
        self.pending_actions.push(UiAction::TriggerHaptic {
            kind: HapticKind::Selection,
        });
        self.pending_actions.push(UiAction::PresentSheet {
            id: id.clone(),
            detent,
            payload,
        });
        (id, pack_uri)
    }

    pub(super) fn toggle_follow_thread(&mut self, thread_id: &str) -> Option<BgJob> {
        let space_id = self.active_space_id.clone();
        let next_following = {
            let list = self.threads_by_space.get_mut(&space_id)?;
            let thread = list.iter_mut().find(|t| t.id == thread_id)?;
            thread.following = !thread.following;
            thread.following
        };
        self.pending_actions.push(UiAction::TriggerHaptic {
            kind: HapticKind::Selection,
        });
        self.refresh_open_channel_sheet();
        self.commit_snapshot();
        if self.auth_status == AuthStatus::SignedIn {
            let space = self.active_space().cloned()?;
            Some(BgJob::SetThreadFollowing {
                space,
                thread_id: thread_id.to_string(),
                follow: next_following,
            })
        } else {
            None
        }
    }

    pub(super) fn refresh_open_channel_sheet(&mut self) {
        let Some(active) = self.active_sheet.as_ref() else {
            return;
        };
        if !matches!(active.payload, SheetPayload::ChannelInfo { .. }) {
            return;
        }
        let id = active.id.clone();
        let detent = active.detent;
        if let Some(payload) = self.build_channel_info_payload() {
            self.active_sheet = Some(ActiveSheetSnapshot {
                id,
                detent,
                payload,
            });
        }
    }

    pub(super) fn build_channel_info_payload(&self) -> Option<SheetPayload> {
        let space = self.active_space()?;
        let space_name = space.name.clone();
        let member_count = space.member_count;
        let connection_label = match (&self.auth_status, self.connection_status) {
            (AuthStatus::Demo, _) => "Demo Space (offline preview)".to_string(),
            (_, ConnectionStatus::Connected) => "Live (ATProto + AppView)".to_string(),
            (_, ConnectionStatus::Syncing) => "Syncing…".to_string(),
            (_, ConnectionStatus::Offline) => "Offline".to_string(),
        };
        if let Some(t) = self.active_thread() {
            let parent_name = self
                .channels_by_space
                .get(&self.active_space_id)
                .and_then(|list| list.iter().find(|c| c.id == t.channel_id))
                .map(|c| c.name.clone());
            let topic = parent_name
                .map(|n| format!("Thread in #{n}"))
                .unwrap_or_else(|| "Thread".to_string());
            Some(SheetPayload::ChannelInfo {
                space_name,
                channel_name: t.name.clone(),
                topic,
                member_count,
                connection_label,
                thread: Some(thread_to_model(t)),
                is_muted: self.muted_spaces.contains(&self.active_space_id)
                    || self.muted_channels.contains(&t.channel_id)
                    || self.muted_channels.contains(&t.id),
            })
        } else {
            let channel = self.active_channel()?;
            Some(SheetPayload::ChannelInfo {
                space_name,
                channel_name: channel.name.clone(),
                topic: channel.topic.clone(),
                member_count,
                connection_label,
                thread: None,
                is_muted: self.muted_spaces.contains(&self.active_space_id)
                    || self.muted_channels.contains(&channel.id),
            })
        }
    }

    pub(super) fn present_channel_sheet(&mut self) {
        let Some(payload) = self.build_channel_info_payload() else {
            return;
        };
        self.sheet_seq += 1;
        let id = format!("sheet-channel-{}", self.sheet_seq);
        let detent = SheetDetent::Medium;
        self.active_sheet = Some(ActiveSheetSnapshot {
            id: id.clone(),
            detent,
            payload: payload.clone(),
        });
        self.pending_actions.push(UiAction::TriggerHaptic {
            kind: HapticKind::Selection,
        });
        self.pending_actions.push(UiAction::PresentSheet {
            id,
            detent,
            payload,
        });
    }

    pub(super) fn present_space_info_sheet(&mut self, space_id: &str) {
        let target_id = if space_id.trim().is_empty() {
            self.active_space_id.as_str()
        } else {
            space_id.trim()
        };
        let Some(space) = self
            .spaces
            .iter()
            .find(|s| s.id == target_id)
            .cloned()
        else {
            return;
        };
        let icon_local_path = space
            .icon_url
            .as_deref()
            .and_then(|u| self.media_cache.local_path_for(u));
        let banner_local_path = space
            .banner_url
            .as_deref()
            .and_then(|u| self.media_cache.local_path_for(u));
        let payload = SheetPayload::SpaceInfo {
            space_id: space.id.clone(),
            name: space.name.clone(),
            handle: space.handle.clone(),
            description: space.description.clone(),
            member_count: space.member_count,
            icon_url: space.icon_url.clone(),
            icon_local_path,
            banner_url: space.banner_url.clone(),
            banner_local_path,
            invite_url: None,
            is_creating_invite: false,
            is_leaving: false,
            error: None,
            can_leave: self.spaces.len() > 1 || self.auth_status == AuthStatus::SignedIn,
            is_muted: self.muted_spaces.contains(&space.id),
            can_manage_space: space.can_manage_any(),
        };
        self.sheet_seq += 1;
        let id = format!("sheet-space-{}", self.sheet_seq);
        let detent = SheetDetent::Medium;
        self.active_sheet = Some(ActiveSheetSnapshot {
            id: id.clone(),
            detent,
            payload: payload.clone(),
        });
        self.pending_actions.push(UiAction::TriggerHaptic {
            kind: HapticKind::Selection,
        });
        self.pending_actions.push(UiAction::PresentSheet {
            id,
            detent,
            payload,
        });
    }

    pub(super) fn build_space_admin_payload(&self, space_id: &str) -> Option<SheetPayload> {
        let space = self.spaces.iter().find(|s| s.id == space_id)?;
        let perms = SpaceAdminPermissionsModel {
            can_manage_space: space.has_permission("community.manage"),
            can_create_channel: space.has_permission("channel.create"),
            can_update_channel: space.has_permission("channel.update"),
            can_delete_channel: space.has_permission("channel.delete"),
            can_manage_categories: space.has_permission("category.create")
                || space.has_permission("category.update")
                || space.has_permission("category.delete"),
            can_manage_invites: space.has_permission("invitation.create")
                || space.has_permission("invitation.delete"),
            can_kick: space.has_permission("member.kick"),
            can_ban: space.has_permission("member.ban"),
            can_unban: space.has_permission("member.unban"),
            can_view_mod_log: space.has_permission("moderation.viewLog"),
            can_manage_roles: space.has_permission("role.manage"),
            can_manage_applications: space.has_permission("approval.manage"),
        };
        let space_muted = self.muted_spaces.contains(space_id);
        let channels = self
            .channels_by_space
            .get(space_id)
            .map(|list| {
                list.iter()
                    .map(|c| {
                        let unread = self.unread_by_channel.get(&c.id);
                        let is_muted = space_muted || self.muted_channels.contains(&c.id);
                        ChannelSummaryModel {
                            id: c.id.clone(),
                            space_id: c.space_id.clone(),
                            name: c.name.clone(),
                            topic: c.topic.clone(),
                            kind: match c.kind {
                                ChannelKind::Text => ChannelKindModel::Text,
                                ChannelKind::Voice => ChannelKindModel::Voice,
                            },
                            can_post: c.can_post,
                            category_id: c.category_id.clone(),
                            category_name: c.category_name.clone(),
                            category_order: c.category_order,
                            position: c.position,
                            has_unread: !is_muted && unread.is_some_and(|u| u.has_unread),
                            unread_mentions: unread.map(|u| u.unread_mentions).unwrap_or(0),
                            is_muted,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        let categories = self
            .categories_by_space
            .get(space_id)
            .map(|list| {
                list.iter()
                    .map(|c| SpaceCategoryModel {
                        rkey: c.rkey.clone(),
                        name: c.name.clone(),
                        position: c.position,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let invitations = self
            .invitations_by_space
            .get(space_id)
            .map(|list| {
                list.iter()
                    .map(|i| SpaceInvitationModel {
                        code: i.code.clone(),
                        url: invite_url_for_code(&i.code),
                        created_by: i.created_by.clone(),
                        active: i.active,
                        created_at: i.created_at.clone(),
                        expires_at: i.expires_at.clone(),
                        uses: i.uses,
                        max_uses: i.max_uses,
                        skip_approval: i.skip_approval,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let roles = self
            .roles_by_space
            .get(space_id)
            .map(|list| list.iter().map(role_to_model).collect())
            .unwrap_or_default();
        let bans = self
            .bans_by_space
            .get(space_id)
            .map(|list| {
                list.iter()
                    .map(|b| BannedMemberModel {
                        did: b.did.clone(),
                        handle: b.handle.clone(),
                        display_name: b.display_name.clone(),
                        avatar_url: b.avatar_url.clone(),
                        reason: b.reason.clone(),
                        banned_by: b.banned_by.clone(),
                        banned_at: short_time_label(&b.banned_at),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mod_log = self
            .mod_log_by_space
            .get(space_id)
            .map(|list| {
                list.iter()
                    .map(|e| ModerationLogEntryModel {
                        rkey: e.rkey.clone(),
                        action: e.action.clone(),
                        subject_did: e.subject_did.clone(),
                        subject_name: e.subject_name.clone(),
                        reason: e.reason.clone(),
                        created_by: e.created_by.clone(),
                        created_at: short_time_label(&e.created_at),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let applications = self
            .applications_by_space
            .get(space_id)
            .map(|list| {
                list.iter()
                    .map(|a| JoinApplicationModel {
                        did: a.did.clone(),
                        handle: a.handle.clone(),
                        display_name: a.display_name.clone(),
                        avatar_url: a.avatar_url.clone(),
                        created_at: short_time_label(&a.created_at),
                        dismissed: a.dismissed,
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(SheetPayload::SpaceAdmin {
            space_id: space.id.clone(),
            name: space.name.clone(),
            description: space.description.clone(),
            requires_approval_to_join: space.requires_approval_to_join,
            link_embeds: space.link_embeds,
            permissions: perms,
            categories,
            channels,
            invitations,
            roles,
            bans,
            mod_log,
            applications,
            is_loading: self.admin_loading,
            is_busy: self.admin_busy,
            error: self.admin_error.clone(),
        })
    }

    pub(super) fn refresh_open_admin_sheet(&mut self, space_id: &str) {
        let should_update = self.active_sheet.as_ref().is_some_and(|s| {
            matches!(&s.payload, SheetPayload::SpaceAdmin { space_id: sid, .. } if sid == space_id)
        });
        if should_update {
            if let Some(payload) = self.build_space_admin_payload(space_id) {
                if let Some(active) = &mut self.active_sheet {
                    active.payload = payload;
                }
            }
        }
    }

    pub(super) fn seed_demo_admin_if_needed(&mut self, space_id: &str, demo_client: &MockColaClient) {
        self.categories_by_space
            .entry(space_id.to_string())
            .or_insert_with(|| demo_client.seed_categories_for_space(space_id));
        self.roles_by_space
            .entry(space_id.to_string())
            .or_insert_with(|| demo_client.seed_roles_for_space(space_id));
        self.invitations_by_space
            .entry(space_id.to_string())
            .or_insert_with(|| demo_client.seed_invitations_for_space(space_id));
        self.bans_by_space
            .entry(space_id.to_string())
            .or_insert_with(|| demo_client.seed_bans_for_space(space_id));
        self.mod_log_by_space
            .entry(space_id.to_string())
            .or_insert_with(|| demo_client.seed_mod_log_for_space(space_id));
        self.applications_by_space
            .entry(space_id.to_string())
            .or_insert_with(|| demo_client.seed_applications_for_space(space_id));
    }

    pub(super) fn remove_space_locally(&mut self, space_id: &str) -> Option<Space> {
        let removed_channels = self.channels_by_space.remove(space_id).unwrap_or_default();
        let removed_threads = self.threads_by_space.remove(space_id).unwrap_or_default();
        self.threads_cursor_by_space.remove(space_id);
        self.loading_more_threads_spaces.remove(space_id);
        self.members_by_space.remove(space_id);
        self.members_cursor_by_space.remove(space_id);
        self.loading_more_members_spaces.remove(space_id);
        for ch in removed_channels {
            self.unread_by_channel.remove(&ch.id);
            self.unread_divider_cursor_by_channel.remove(&ch.id);
            self.messages_by_channel.remove(&ch.id);
            self.next_cursor_by_channel.remove(&ch.id);
            self.typing_by_channel.remove(&ch.id);
        }
        for th in removed_threads {
            self.unread_by_channel.remove(&th.id);
            self.unread_divider_cursor_by_channel.remove(&th.id);
            self.messages_by_channel.remove(&th.id);
            self.next_cursor_by_channel.remove(&th.id);
            self.typing_by_channel.remove(&th.id);
        }
        self.spaces.retain(|s| s.id != space_id);

        if self.active_space_id == space_id {
            if let Some(next_space) = self.spaces.first().cloned() {
                self.active_space_id = next_space.id.clone();
                let next_ch = self
                    .channels_by_space
                    .get(&next_space.id)
                    .and_then(|chs| {
                        chs.iter()
                            .find(|c| c.kind == ChannelKind::Text)
                            .or_else(|| chs.first())
                            .map(|c| c.id.clone())
                    });
                if let Some(ch_id) = next_ch {
                    self.active_channel_id = ch_id.clone();
                    self.messages = self
                        .messages_by_channel
                        .get(&ch_id)
                        .cloned()
                        .unwrap_or_default();
                    self.is_loading_messages = self.messages.is_empty();
                    return None;
                } else {
                    self.active_channel_id.clear();
                    self.messages.clear();
                    self.is_loading_messages = true;
                    return Some(next_space);
                }
            } else {
                self.active_space_id.clear();
                self.active_channel_id.clear();
                self.messages.clear();
                self.is_loading_messages = false;
            }
        }
        None
    }

    pub(super) fn present_account_sheet(&mut self) {
        self.sheet_seq += 1;
        let id = format!("sheet-account-{}", self.sheet_seq);
        let payload = self.build_account_payload();
        let detent = SheetDetent::Large;
        self.active_sheet = Some(ActiveSheetSnapshot {
            id: id.clone(),
            detent,
            payload: payload.clone(),
        });
        self.pending_actions.push(UiAction::TriggerHaptic {
            kind: HapticKind::Selection,
        });
        self.pending_actions.push(UiAction::PresentSheet {
            id,
            detent,
            payload,
        });
    }

    pub(super) fn present_edit_profile_sheet(&mut self) {
        self.profile_save_error = None;
        self.is_saving_profile = false;
        self.sheet_seq += 1;
        let id = format!("sheet-edit-profile-{}", self.sheet_seq);
        let payload = self.build_edit_profile_payload();
        let detent = SheetDetent::Large;
        self.active_sheet = Some(ActiveSheetSnapshot {
            id: id.clone(),
            detent,
            payload: payload.clone(),
        });
        self.pending_actions.push(UiAction::TriggerHaptic {
            kind: HapticKind::Selection,
        });
        self.pending_actions.push(UiAction::PresentSheet {
            id,
            detent,
            payload,
        });
    }

}
