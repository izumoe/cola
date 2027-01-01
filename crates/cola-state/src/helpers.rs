use super::*;

pub(super) fn insets_changed(a: &CanvasInsets, b: &CanvasInsets) -> bool {
    (a.top - b.top).abs() > 0.01
        || (a.bottom - b.bottom).abs() > 0.01
        || (a.left - b.left).abs() > 0.01
        || (a.right - b.right).abs() > 0.01
        || (a.safe_top - b.safe_top).abs() > 0.01
        || (a.safe_bottom - b.safe_bottom).abs() > 0.01
        || (a.top_chrome_height - b.top_chrome_height).abs() > 0.01
        || (a.composer_height - b.composer_height).abs() > 0.01
        || (a.keyboard_height - b.keyboard_height).abs() > 0.01
}

pub(super) fn make_initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|part| part.chars().next())
        .take(2)
        .collect::<String>()
        .to_uppercase()
}

pub(super) fn custom_emoji_to_model(em: &CustomEmoji, media_cache: &MediaCache) -> CustomEmojiModel {
    let image_local_path = em
        .image_url
        .as_deref()
        .and_then(|u| media_cache.local_path_for(u));
    CustomEmojiModel {
        uri: em.uri.clone(),
        cid: em.cid.clone(),
        name: em.name.clone(),
        shortcode: em.shortcode.clone(),
        image_url: em.image_url.clone(),
        image_local_path,
        alt: em.alt.clone(),
        pack_name: em.pack_name.clone(),
        animated: em.animated,
    }
}

pub(super) fn collect_message_emoji_uris(messages: &[Message]) -> Vec<String> {
    let mut uris = Vec::new();
    let mut seen = HashSet::new();
    for msg in messages {
        for facet in &msg.facets {
            for feat in &facet.features {
                if let FacetFeature::CustomEmoji { uri, .. } = feat {
                    if !uri.trim().is_empty() && seen.insert(uri.clone()) {
                        uris.push(uri.clone());
                    }
                }
            }
        }
        for rx in &msg.reactions {
            if let Some(uri) = &rx.custom_emoji_uri {
                if !uri.trim().is_empty() && seen.insert(uri.clone()) {
                    uris.push(uri.clone());
                }
            }
        }
    }
    uris
}

pub(super) fn resolve_custom_emoji_by_shortcode(
    registry: &HashMap<String, CustomEmoji>,
    emoji: &str,
) -> Option<(String, Option<String>)> {
    let clean = emoji.trim();
    if !(clean.starts_with(':') && clean.ends_with(':') && clean.len() > 2) {
        return None;
    }
    registry
        .values()
        .find(|e| e.shortcode == clean)
        .map(|e| (e.uri.clone(), e.cid.clone()))
}

pub(super) fn discover_packs_from_messages(
    client: &ColibriClient,
    store: &Arc<ColaStore>,
    messages: &[Message],
) {
    const MAX_AUTO_DISCOVERED_PACKS_PER_LOAD: usize = 2;

    let candidates: Vec<(String, String, String)> = {
        let state = store.inner.lock();
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        let mut push_url = |raw: &str| -> bool {
            if out.len() >= MAX_AUTO_DISCOVERED_PACKS_PER_LOAD {
                return true;
            }
            let trimmed = raw.trim().trim_end_matches(|c: char| matches!(c, ')' | ']' | ',' | '.' | ';'));
            if let Some((owner_did, pack_rkey)) = parse_colibri_pack_link(trimmed) {
                let pack_uri = format!("at://{owner_did}/blue.moji.packs.pack/{pack_rkey}");
                if !state.pack_cache.contains_key(&pack_uri) && seen.insert(pack_uri.clone()) {
                    out.push((owner_did, pack_rkey, pack_uri));
                }
            }
            out.len() >= MAX_AUTO_DISCOVERED_PACKS_PER_LOAD
        };
        'outer: for msg in messages.iter().rev() {
            for facet in &msg.facets {
                for feat in &facet.features {
                    if let FacetFeature::Link { uri } = feat {
                        if push_url(uri) {
                            break 'outer;
                        }
                    }
                }
            }
            for token in msg.text.split_whitespace() {
                if token.contains("colibri.social/emoji/") && push_url(token) {
                    break 'outer;
                }
            }
        }
        out
    };

    for (owner_did, pack_rkey, pack_uri) in candidates {
        let Ok(catalog) = client.get_emoji_catalog(&owner_did) else {
            continue;
        };
        let pack = catalog
            .packs
            .iter()
            .find(|p| p.uri == pack_uri || p.uri.ends_with(&format!("/{pack_rkey}")))
            .cloned()
            .unwrap_or_else(|| EmojiPack {
                uri: pack_uri.clone(),
                owner_did: owner_did.clone(),
                name: pack_rkey.clone(),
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
        let mut pack_emojis = Vec::new();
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
        let mut state = store.inner.lock();
        for em in catalog.emojis {
            state.emoji_registry.insert(em.uri.clone(), em);
        }
        for em in &pack_emojis {
            state.emoji_registry.insert(em.uri.clone(), em.clone());
        }
        state.cache_pack(pack.uri.clone(), (pack.clone(), pack_emojis.clone()));
        if pack.uri != pack_uri {
            state.cache_pack(pack_uri.clone(), (pack.clone(), pack_emojis));
        }
        if !state.discovered_pack_uris.contains(&pack.uri) {
            state.discovered_pack_uris.push(pack.uri);
        }
        state.invalidate_emoji_cache();
    }
}

pub(super) fn hydrate_missing_emojis(
    client: &ColibriClient,
    store: &Arc<ColaStore>,
    messages: &[Message],
) {
    hydrate_missing_emojis_for_facets(
        client,
        store,
        messages.iter().flat_map(|m| m.facets.iter()),
        messages
            .iter()
            .flat_map(|m| m.reactions.iter().filter_map(|rx| rx.custom_emoji_uri.as_deref())),
    );
}

pub(super) fn hydrate_missing_emojis_for_facets<'a>(
    client: &ColibriClient,
    store: &Arc<ColaStore>,
    facets: impl Iterator<Item = &'a TextFacet>,
    reaction_uris: impl Iterator<Item = &'a str>,
) {
    let mut inline_entries: Vec<CustomEmoji> = Vec::new();
    let mut missing_uris: Vec<String> = Vec::new();
    {
        let state = store.inner.lock();
        let mut seen = HashSet::new();
        for facet in facets {
            for feat in &facet.features {
                if let FacetFeature::CustomEmoji {
                    uri,
                    cid,
                    name,
                    image_url,
                } = feat
                {
                    if let Some(url) = image_url.as_ref().filter(|u| !u.is_empty()) {
                        if !state.emoji_registry.contains_key(uri) && seen.insert(uri.clone()) {
                            let clean_name = name
                                .clone()
                                .or_else(|| uri.rsplit('/').next().map(str::to_string))
                                .unwrap_or_else(|| "emoji".to_string());
                            let shortcode = if clean_name.starts_with(':') {
                                clean_name.clone()
                            } else {
                                format!(":{clean_name}:")
                            };
                            inline_entries.push(CustomEmoji {
                                uri: uri.clone(),
                                cid: cid.clone(),
                                owner_did: String::new(),
                                name: clean_name.trim_matches(':').to_string(),
                                shortcode,
                                image_url: Some(url.clone()),
                                alt: None,
                                fallback: None,
                                animated: false,
                                pack_name: None,
                            });
                        }
                    } else if !state.emoji_registry.contains_key(uri) && seen.insert(uri.clone()) {
                        missing_uris.push(uri.clone());
                    }
                }
            }
        }
        for uri in reaction_uris {
            if !state.emoji_registry.contains_key(uri) && seen.insert(uri.to_string()) {
                missing_uris.push(uri.to_string());
            }
        }
    }

    if !inline_entries.is_empty() {
        let cache = {
            let mut state = store.inner.lock();
            let mut inserted = false;
            for em in inline_entries {
                if let std::collections::hash_map::Entry::Vacant(slot) =
                    state.emoji_registry.entry(em.uri.clone())
                {
                    slot.insert(em);
                    inserted = true;
                }
            }
            if inserted {
                state.invalidate_emoji_cache();
                Some(state.to_workspace_cache())
            } else {
                None
            }
        };
        if let Some(cache) = cache {
            store.save_workspace_cache_async(cache);
        }
    }

    if missing_uris.is_empty() {
        return;
    }

    if let Ok(fetched) = client.get_emojis(&missing_uris) {
        if !fetched.is_empty() {
            let cache = {
                let mut state = store.inner.lock();
                for em in fetched {
                    state.emoji_registry.insert(em.uri.clone(), em);
                }
                state.invalidate_emoji_cache();
                state.to_workspace_cache()
            };
            store.save_workspace_cache_async(cache);
        }
    }
}

pub(super) fn apply_profile_to_messages(
    messages: &mut [Message],
    profile: &ActorProfileSummary,
) -> bool {
    let mut changed = false;
    let display = if !profile.display_name.trim().is_empty() {
        profile.display_name.as_str()
    } else if !profile.handle.trim().is_empty() {
        profile.handle.as_str()
    } else {
        profile.did.as_str()
    };
    for msg in messages {
        if msg.author_did != profile.did {
            continue;
        }
        if (msg.author.display_name.trim().is_empty() || msg.author.display_name == profile.did)
            && msg.author.display_name != display
        {
            msg.author.display_name = display.to_string();
            changed = true;
        }
        if !profile.handle.trim().is_empty()
            && (msg.author.handle.trim().is_empty() || msg.author.handle == profile.did)
            && msg.author.handle != profile.handle
        {
            msg.author.handle = profile.handle.clone();
            changed = true;
        }
        if msg.author.avatar_url.is_none() && profile.avatar_url.is_some() {
            msg.author.avatar_url = profile.avatar_url.clone();
            changed = true;
        }
    }
    changed
}

pub(super) fn hydrate_missing_profiles(
    client: &ColibriClient,
    store: &Arc<ColaStore>,
    messages: &[Message],
) {
    const MAX_PROFILES_PER_PASS: usize = 24;
    const MAX_IN_FLIGHT_TRACKED: usize = 512;

    let (missing_dids, patched_from_cache) = {
        let mut state = store.inner.lock();
        let mut patched = false;
        if !state.profile_cache.is_empty() {
            let cached_list: Vec<ActorProfileSummary> = state.profile_cache.values().cloned().collect();
            for p in &cached_list {
                patched |= apply_profile_to_messages(&mut state.messages, p);
                for list in state.messages_by_channel.values_mut() {
                    patched |= apply_profile_to_messages(list, p);
                }
            }
            if patched {
                state.commit_snapshot();
            }
        }

        let member_dids: HashSet<String> = state
            .active_members()
            .iter()
            .map(|m| m.did.clone())
            .collect();
        let mut missing = Vec::new();
        let mut seen = HashSet::new();

        for msg in messages {
            if missing.len() >= MAX_PROFILES_PER_PASS {
                break;
            }
            let needs_author = msg.author_did.starts_with("did:")
                && (msg.author.display_name.trim().is_empty()
                    || msg.author.display_name == msg.author_did
                    || msg.author.handle.trim().is_empty()
                    || msg.author.handle == msg.author_did
                    || msg.author.avatar_url.is_none());
            if needs_author
                && !state.profile_cache.contains_key(&msg.author_did)
                && !state.profile_hydrate_in_flight.contains(&msg.author_did)
                && seen.insert(msg.author_did.clone())
            {
                missing.push(msg.author_did.clone());
            }
            for facet in &msg.facets {
                for feat in &facet.features {
                    if missing.len() >= MAX_PROFILES_PER_PASS {
                        break;
                    }
                    if let FacetFeature::Mention { did } = feat {
                        if did.starts_with("did:")
                            && !member_dids.contains(did)
                            && !state.profile_cache.contains_key(did)
                            && !state.profile_hydrate_in_flight.contains(did)
                            && seen.insert(did.clone())
                        {
                            missing.push(did.clone());
                        }
                    }
                }
            }
        }

        if state.profile_hydrate_in_flight.len() > MAX_IN_FLIGHT_TRACKED {
            state.profile_hydrate_in_flight.clear();
        }
        for did in &missing {
            state.profile_hydrate_in_flight.insert(did.clone());
        }
        (missing, patched)
    };

    if patched_from_cache {
        store.wake_both();
        store.queue_media_for_snapshot();
    }

    if missing_dids.is_empty() {
        return;
    }

    let mut fetched = Vec::new();
    for did in missing_dids {
        if let Ok(profile) = client.get_actor_profile(&did) {
            fetched.push(profile);
        }
    }
    if fetched.is_empty() {
        return;
    }

    let changed = {
        let mut state = store.inner.lock();
        let mut any_msg_changed = false;
        for profile in fetched {
            any_msg_changed |= apply_profile_to_messages(&mut state.messages, &profile);
            for list in state.messages_by_channel.values_mut() {
                any_msg_changed |= apply_profile_to_messages(list, &profile);
            }
            state.profile_cache.insert(profile.did.clone(), profile);
        }
        if any_msg_changed {
            state.commit_snapshot();
        }
        any_msg_changed
    };
    if changed {
        store.wake_both();
        store.queue_media_for_snapshot();
    }
}

/// Flatten potentially overlapping ATProto/Colibri facets into strictly sorted,
/// non-overlapping, UTF-8 char-boundary-aligned `RichTextSpanModel` runs for GPUI rendering.
pub(super) fn format_local_time_pill(datetime: &str) -> String {
    let trimmed = datetime.trim();
    let secs = cola_core::identity::parse_iso_unix_secs(trimmed)
        .or_else(|| trimmed.parse::<i64>().ok());
    let Some(secs) = secs else {
        return trimmed.to_string();
    };
    let dt = cola_core::identity::unix_secs_to_local(secs);
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mon = MONTHS
        .get(dt.month.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("");
    format!("{mon} {}, {:02}:{:02}", dt.day, dt.hour, dt.minute)
}

pub(super) fn flatten_facets(
    text: &str,
    facets: &[TextFacet],
    emoji_registry: &HashMap<String, CustomEmoji>,
) -> Vec<RichTextSpanModel> {
    let text_len = text.len();
    let valid: Vec<&TextFacet> = facets
        .iter()
        .filter(|f| {
            f.byte_start < f.byte_end
                && f.byte_end <= text_len
                && text.is_char_boundary(f.byte_start)
                && text.is_char_boundary(f.byte_end)
                && !f.features.is_empty()
        })
        .collect();
    if valid.is_empty() {
        return Vec::new();
    }

    let mut bounds: Vec<usize> = Vec::with_capacity(valid.len() * 2);
    for f in &valid {
        bounds.push(f.byte_start);
        bounds.push(f.byte_end);
    }
    bounds.sort_unstable();
    bounds.dedup();

    let mut spans = Vec::new();
    for pair in bounds.windows(2) {
        let start = pair[0];
        let end = pair[1];
        if start >= end {
            continue;
        }
        let mut bold = false;
        let mut italic = false;
        let mut underline = false;
        let mut strikethrough = false;
        let mut code = false;
        let mut code_block = false;
        let mut code_lang: Option<String> = None;
        let mut spoiler = false;
        let mut heading = false;
        let mut heading_level: Option<u8> = None;
        let mut list_ordered: Option<bool> = None;
        let mut time_label: Option<String> = None;
        let mut subtext = false;
        let mut link_url: Option<String> = None;
        let mut mention_kind: Option<MentionKindModel> = None;
        let mut mention_did: Option<String> = None;
        let mut custom_emoji_uri: Option<String> = None;
        let mut custom_emoji_url: Option<String> = None;
        let mut custom_emoji_name: Option<String> = None;

        for f in &valid {
            if f.byte_start <= start && end <= f.byte_end {
                for feat in &f.features {
                    match feat {
                        FacetFeature::Link { uri } => link_url = Some(uri.clone()),
                        FacetFeature::Mention { did } => {
                            mention_kind = Some(MentionKindModel::User);
                            mention_did = Some(did.clone());
                        }
                        FacetFeature::Channel { .. } => {
                            mention_kind = Some(MentionKindModel::Channel);
                        }
                        FacetFeature::Role { .. } => {
                            mention_kind = Some(MentionKindModel::Role);
                        }
                        FacetFeature::CustomEmoji {
                            uri,
                            name,
                            image_url,
                            ..
                        } => {
                            let reg = emoji_registry.get(uri);
                            custom_emoji_uri = Some(uri.clone());
                            custom_emoji_url = reg
                                .and_then(|e| e.image_url.clone())
                                .or_else(|| image_url.clone());
                            custom_emoji_name = reg
                                .map(|e| e.name.clone())
                                .or_else(|| name.clone())
                                .or_else(|| Some(text[start..end].trim_matches(':').to_string()));
                        }
                        FacetFeature::Bold => bold = true,
                        FacetFeature::Italic => italic = true,
                        FacetFeature::Underline => underline = true,
                        FacetFeature::Strikethrough => strikethrough = true,
                        FacetFeature::Code => code = true,
                        FacetFeature::CodeBlock { lang } => {
                            code = true;
                            code_block = true;
                            code_lang = lang.clone().filter(|s| !s.trim().is_empty());
                        }
                        FacetFeature::Spoiler => spoiler = true,
                        FacetFeature::Heading { level } => {
                            heading = true;
                            heading_level = Some((*level).clamp(1, 3));
                        }
                        FacetFeature::Subtext => subtext = true,
                        FacetFeature::List { ordered } => list_ordered = Some(*ordered),
                        FacetFeature::Time { datetime } => {
                            time_label = Some(format_local_time_pill(datetime));
                        }
                    }
                }
            }
        }

        if bold
            || italic
            || underline
            || strikethrough
            || code
            || code_block
            || spoiler
            || heading
            || list_ordered.is_some()
            || time_label.is_some()
            || subtext
            || link_url.is_some()
            || mention_kind.is_some()
            || custom_emoji_uri.is_some()
        {
            spans.push(RichTextSpanModel {
                byte_start: start,
                byte_end: end,
                bold,
                italic,
                underline,
                strikethrough,
                code,
                code_block,
                code_lang,
                spoiler,
                heading,
                heading_level,
                list_ordered,
                time_label,
                subtext,
                link_url,
                mention_kind,
                mention_did,
                custom_emoji_uri,
                custom_emoji_url,
                custom_emoji_local_path: None,
                custom_emoji_name,
            });
        }
    }

    spans
}

pub(super) fn reaction_to_model(
    r: &cola_core::Reaction,
    media_cache: &MediaCache,
    emoji_registry: &HashMap<String, CustomEmoji>,
) -> ReactionModel {
    let custom_emoji_url = r
        .custom_emoji_uri
        .as_deref()
        .and_then(|uri| emoji_registry.get(uri))
        .and_then(|em| em.image_url.clone());
    let custom_emoji_local_path = custom_emoji_url
        .as_deref()
        .and_then(|u| media_cache.local_path_for(u));
    ReactionModel {
        emoji: r.emoji.clone(),
        count: r.count,
        reacted_by_me: r.reacted_by_me,
        custom_emoji_uri: r.custom_emoji_uri.clone(),
        custom_emoji_url,
        custom_emoji_local_path,
    }
}

pub(super) fn role_to_model(r: &SpaceRole) -> SpaceRoleModel {
    SpaceRoleModel {
        rkey: r.rkey.clone(),
        name: r.name.clone(),
        color: r.color.clone(),
        permissions: r.permissions.clone(),
        position: r.position,
        hoisted: r.hoisted,
        mentionable: r.mentionable,
        protected: r.protected,
        is_default: r.is_default,
        member_count: r.member_count,
    }
}

pub(super) fn thread_to_model(t: &ThreadSummary) -> ThreadSummaryModel {
    ThreadSummaryModel {
        id: t.id.clone(),
        channel_id: t.channel_id.clone(),
        space_id: t.space_id.clone(),
        name: t.name.clone(),
        anchor_message_id: t.anchor.as_ref().map(|a| a.rkey.clone()),
        message_count: t.message_count,
        is_closed: t.is_closed,
        is_locked: t.is_locked,
        can_post: t.can_post,
        can_close: t.can_close,
        can_lock: t.can_lock,
        can_delete: t.can_delete,
        following: t.following,
        has_unread: t.has_unread,
    }
}

pub(super) fn channel_space_key(space_ref: &str) -> &str {
    space_ref
        .rsplit_once('#')
        .map(|(_, k)| k)
        .or_else(|| space_ref.rsplit_once('/').map(|(_, k)| k))
        .unwrap_or(space_ref)
}

pub(super) fn message_to_item_model(
    msg: &Message,
    grouped_with_prev: bool,
    separator_label: Option<String>,
    is_first_unread: bool,
    delivery_state: DeliveryStateModel,
    delivery_error: Option<String>,
    anchored_thread: Option<&ThreadSummary>,
    last_thread_message: Option<&Message>,
    media_cache: &MediaCache,
    emoji_registry: &HashMap<String, CustomEmoji>,
) -> FeedItemModel {
    let initials = make_initials(&msg.author.display_name);

    let bridged_label = msg
        .bridged_from
        .as_ref()
        .map(|b| format!("{} · {}", b.service, b.external_author));

    let reply_to = msg.reply_to.as_ref().map(|r| ReplyQuoteModel {
        message_id: r.message_id.clone(),
        author_name: r.author_name.clone(),
        preview: r.preview.clone(),
        author_avatar_url: r.author_avatar_url.clone(),
    });

    let map_att = |a: &Attachment| AttachmentCardModel {
        title: a.title.clone(),
        subtitle: a.subtitle.clone(),
        kind: match a.kind {
            AttachmentKind::Image => AttachmentKindModel::Image,
            AttachmentKind::Video => AttachmentKindModel::Video,
            AttachmentKind::Audio => AttachmentKindModel::Audio,
            AttachmentKind::Link => AttachmentKindModel::Link,
            AttachmentKind::Code => AttachmentKindModel::Code,
            AttachmentKind::File => AttachmentKindModel::File,
        },
        accent_color: a.accent_color,
        url: a.url.clone(),
        preview_url: a.preview_url.clone(),
        width: a.width,
        height: a.height,
        alt: a.alt.clone(),
        spoiler: a.spoiler,
        site_name: a.site_name.clone(),
        author_name: a.author_name.clone(),
        author_avatar_url: a.author_avatar_url.clone(),
    };
    let attachments: Vec<AttachmentCardModel> = if !msg.attachments.is_empty() {
        msg.attachments.iter().map(map_att).collect()
    } else {
        msg.attachment.iter().map(map_att).collect()
    };
    let attachment = attachments.first().cloned();

    let reactions = msg
        .reactions
        .iter()
        .map(|r| reaction_to_model(r, media_cache, emoji_registry))
        .collect();

    let rich_spans = flatten_facets(&msg.text, &msg.facets, emoji_registry);
    let avatar_local_path = msg
        .author
        .avatar_url
        .as_deref()
        .and_then(|u| media_cache.local_path_for(u));

    FeedItemModel {
        id: msg.id.clone(),
        author: AuthorModel {
            did: msg.author_did.clone(),
            display_name: msg.author.display_name.clone(),
            handle: msg.author.handle.clone(),
            initials,
            avatar_color: msg.author.avatar_color,
            role_badge: msg.author.role_badge.clone(),
            avatar_url: msg.author.avatar_url.clone(),
            avatar_local_path,
        },
        timestamp: msg.timestamp_label.clone(),
        body: msg.text.clone(),
        rich_spans,
        reply_to,
        reactions,
        attachment,
        attachments,
        thread_reply_count: anchored_thread
            .map(|t| t.message_count.max(msg.thread_reply_count))
            .unwrap_or(msg.thread_reply_count),
        thread_id: anchored_thread.map(|t| t.id.clone()),
        thread_name: anchored_thread.map(|t| t.name.clone()),
        thread_preview: last_thread_message.and_then(|m| {
            let preview = format_thread_preview(m)?;
            let author =
                (!m.author.display_name.is_empty()).then(|| m.author.display_name.clone());
            Some(ThreadPreviewModel { author, preview })
        }),
        bridged_label,
        is_mine: msg.is_mine,
        edited: msg.updated_at_iso.is_some(),
        grouped_with_prev,
        separator_label,
        is_first_unread,
        delivery_state,
        delivery_error,
    }
}

pub(super) fn message_to_detail_payload(
    msg: &Message,
    anchored_thread: Option<&ThreadSummary>,
    media_cache: &MediaCache,
    emoji_registry: &HashMap<String, CustomEmoji>,
) -> SheetPayload {
    let author_avatar_local_path = msg
        .author
        .avatar_url
        .as_deref()
        .and_then(|u| media_cache.local_path_for(u));
    SheetPayload::MessageDetail {
        message_id: msg.id.clone(),
        author_name: msg.author.display_name.clone(),
        author_handle: msg.author.handle.clone(),
        author_avatar_url: msg.author.avatar_url.clone(),
        author_avatar_local_path,
        timestamp: msg.timestamp_label.clone(),
        body: msg.text.clone(),
        thread_reply_count: anchored_thread
            .map(|t| t.message_count.max(msg.thread_reply_count))
            .unwrap_or(msg.thread_reply_count),
        thread_id: anchored_thread.map(|t| t.id.clone()),
        reactions: msg
            .reactions
            .iter()
            .map(|r| reaction_to_model(r, media_cache, emoji_registry))
            .collect(),
        bridged_source: msg
            .bridged_from
            .as_ref()
            .map(|b| format!("{} · {}", b.service, b.external_author)),
        is_mine: msg.is_mine,
        edited: msg.updated_at_iso.is_some(),
    }
}

pub(super) fn format_thread_preview(msg: &Message) -> Option<String> {
    const MAX_CHARS: usize = 120;
    let mut out = String::new();
    let mut chars_used = 0usize;
    let mut truncated = false;

    for word in msg.text.split_whitespace() {
        let sep = usize::from(!out.is_empty());
        let remaining = MAX_CHARS.saturating_sub(chars_used + sep);
        if remaining == 0 {
            truncated = true;
            break;
        }
        if sep > 0 {
            out.push(' ');
            chars_used += 1;
        }
        let mut word_chars = word.chars();
        for ch in word_chars.by_ref().take(remaining) {
            out.push(ch);
            chars_used += 1;
        }
        if word_chars.next().is_some() {
            truncated = true;
            break;
        }
    }

    if !out.is_empty() {
        if truncated {
            if chars_used == MAX_CHARS {
                out.pop();
            }
            while out.ends_with(' ') {
                out.pop();
            }
            out.push('…');
        }
        return Some(out);
    }

    let att_count = if !msg.attachments.is_empty() {
        msg.attachments.len()
    } else {
        usize::from(msg.attachment.is_some())
    };
    match att_count {
        0 => None,
        1 => Some("Sent an attachment".to_string()),
        n => Some(format!("Sent {n} attachments")),
    }
}

pub(super) fn truncate_preview(text: &str, max_chars: usize) -> String {
    let single_line = text.replace('\n', " ");
    if single_line.chars().count() <= max_chars {
        single_line
    } else {
        let mut out: String = single_line
            .chars()
            .take(max_chars.saturating_sub(1))
            .collect();
        out.push('…');
        out
    }
}

pub(super) fn channel_key_tail(raw: &str) -> &str {
    raw.rsplit_once('#')
        .map(|(_, f)| f)
        .or_else(|| raw.rsplit_once('/').map(|(_, t)| t))
        .unwrap_or(raw)
}

pub(super) fn channel_matches_key(c: &Channel, key: &str) -> bool {
    c.id == key
        || channel_key_tail(&c.id).eq_ignore_ascii_case(channel_key_tail(key))
        || c.name
            .trim_start_matches('#')
            .eq_ignore_ascii_case(key.trim_start_matches('#'))
}


pub(super) fn current_channel_layout(
    categories: &[SpaceCategory],
    channels: &[Channel],
) -> (Vec<String>, Vec<(Option<String>, Vec<String>)>) {
    let cat_order: Vec<String> = categories.iter().map(|c| c.rkey.clone()).collect();
    let valid_cats: std::collections::HashSet<&str> =
        cat_order.iter().map(String::as_str).collect();
    let mut groups: Vec<(Option<String>, Vec<String>)> = Vec::with_capacity(cat_order.len() + 1);
    groups.push((
        None,
        channels
            .iter()
            .filter(|c| {
                c.category_id
                    .as_deref()
                    .is_none_or(|id| !valid_cats.contains(id))
            })
            .map(|c| c.id.clone())
            .collect(),
    ));
    for rkey in &cat_order {
        groups.push((
            Some(rkey.clone()),
            channels
                .iter()
                .filter(|c| c.category_id.as_deref() == Some(rkey.as_str()))
                .map(|c| c.id.clone())
                .collect(),
        ));
    }
    (cat_order, groups)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ChannelLayoutDiff {
    pub(super) moves: Vec<(String, Option<String>)>,
    pub(super) reorders: Vec<(Option<String>, Vec<String>)>,
    pub(super) category_order: Option<Vec<String>>,
}

impl ChannelLayoutDiff {
    pub(super) fn is_empty(&self) -> bool {
        self.moves.is_empty() && self.reorders.is_empty() && self.category_order.is_none()
    }
}

pub(super) fn diff_channel_layout(
    current_categories: &[String],
    current_groups: &[(Option<String>, Vec<String>)],
    desired_categories: &[String],
    desired_groups: &[(Option<String>, Vec<String>)],
) -> Result<ChannelLayoutDiff, &'static str> {
    const STALE: &str = "Layout is out of date. Try again.";

    let cur_cat_set: std::collections::HashSet<&str> =
        current_categories.iter().map(String::as_str).collect();
    let des_cat_set: std::collections::HashSet<&str> =
        desired_categories.iter().map(String::as_str).collect();
    if cur_cat_set.len() != current_categories.len()
        || des_cat_set.len() != desired_categories.len()
        || cur_cat_set != des_cat_set
    {
        return Err(STALE);
    }

    let mut cur_channel_cat: std::collections::HashMap<&str, Option<&str>> =
        std::collections::HashMap::new();
    let mut cur_group_map: std::collections::HashMap<Option<&str>, &[String]> =
        std::collections::HashMap::new();
    for (cat, ids) in current_groups {
        cur_group_map.insert(cat.as_deref(), ids.as_slice());
        for id in ids {
            cur_channel_cat.insert(id.as_str(), cat.as_deref());
        }
    }

    let mut seen_groups: std::collections::HashSet<Option<&str>> = std::collections::HashSet::new();
    let mut seen_channels: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut moves: Vec<(String, Option<String>)> = Vec::new();
    let mut reorders: Vec<(Option<String>, Vec<String>)> = Vec::new();

    for (cat, ids) in desired_groups {
        if let Some(rkey) = cat.as_deref() {
            if !cur_cat_set.contains(rkey) {
                return Err(STALE);
            }
        }
        if !seen_groups.insert(cat.as_deref()) {
            return Err(STALE);
        }
        for id in ids {
            if !seen_channels.insert(id.as_str()) {
                return Err(STALE);
            }
            let Some(&old_cat) = cur_channel_cat.get(id.as_str()) else {
                return Err(STALE);
            };
            if old_cat != cat.as_deref() {
                moves.push((id.clone(), cat.clone()));
            }
        }
        let cur_ids = cur_group_map.get(&cat.as_deref()).copied().unwrap_or(&[]);
        if cur_ids != ids.as_slice() {
            reorders.push((cat.clone(), ids.clone()));
        }
    }

    if seen_channels.len() != cur_channel_cat.len() {
        return Err(STALE);
    }

    let category_order = if desired_categories != current_categories {
        Some(desired_categories.to_vec())
    } else {
        None
    };

    Ok(ChannelLayoutDiff {
        moves,
        reorders,
        category_order,
    })
}

pub(super) fn invite_url_for_code(code: &str) -> String {
    format!("https://colibri.social/invite/{code}")
}

pub(super) fn extract_invite_code_and_community(input: &str) -> Option<(String, Option<String>)> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(ColibriInternalLink::Invite {
        code, community, ..
    }) = parse_colibri_internal_link(trimmed)
    {
        return Some((code, community));
    }
    if !trimmed.chars().any(char::is_whitespace) && !trimmed.contains('/') {
        return Some((trimmed.to_string(), None));
    }
    None
}
