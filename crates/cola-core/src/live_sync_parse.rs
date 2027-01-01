//! Frame parser for Colibri `subscribeEvents` WebSocket payloads.

use crate::atproto_client::{
    map_raw_admin_channel, map_raw_admin_community, map_raw_application, map_raw_catalog,
    map_raw_emoji_library, map_raw_member, map_raw_message, map_raw_moderation_entry,
    map_raw_notification, map_raw_preferences, map_raw_role, map_raw_thread, RawActorPreferences,
    RawAdminChannel, RawAdminCommunity, RawAppView, RawEmojiCatalog, RawEmojiLibrary, RawMember,
    RawMessageView, RawModEntry, RawNotificationView, RawRoleView, RawThreadView,
};
use crate::live_sync::LiveSyncUpdate;
use crate::models::Channel;
use serde::de::DeserializeOwned;
use serde_json::Value;

fn str_field(val: &Value, key: &str) -> Option<String> {
    val.get(key)?.as_str().map(str::to_string)
}

fn opt_str(val: &Value, key: &str) -> Option<String> {
    val.get(key).and_then(Value::as_str).map(str::to_string)
}

fn decode_field<T: DeserializeOwned>(val: &Value, key: &str) -> Option<T> {
    serde_json::from_value(val.get(key)?.clone()).ok()
}

/// Parse a raw JSON frame from `social.colibri.beta.sync.subscribeEvents`.
pub fn parse_sync_frame(raw: &str, my_did: &str, appview_url: &str) -> Option<LiveSyncUpdate> {
    let val: Value = serde_json::from_str(raw).ok()?;
    let frame_type = val.get("$type")?.as_str()?;
    let suffix = frame_type.rsplit_once('#').map(|(_, s)| s)?;

    match suffix {
        "messageEvent" => parse_message_event(&val, my_did, appview_url),
        "reactionEvent" => parse_reaction_event(&val),
        "threadEvent" => parse_thread_event(&val),
        "typingEvent" => Some(LiveSyncUpdate::Typing {
            channel_id: str_field(&val, "channel")?,
            did: str_field(&val, "did")?,
        }),
        "presenceEvent" => parse_presence_event(&val),
        "readCursorEvent" => parse_read_cursor_event(&val),
        "communityEvent" => parse_community_event(&val),
        "channelEvent" => parse_channel_event(&val),
        "categoryEvent" => parse_category_event(&val),
        "roleEvent" => parse_role_event(&val),
        "memberEvent" => parse_member_event(&val),
        "applicationEvent" => parse_application_event(&val),
        "invitationEvent" => Some(LiveSyncUpdate::InvitationChanged {
            space_id: str_field(&val, "community")?,
            event: str_field(&val, "event")?,
            code: str_field(&val, "code")?,
        }),
        "moderationEvent" => Some(LiveSyncUpdate::ModerationLogged {
            space_id: str_field(&val, "community")?,
            entry: map_raw_moderation_entry(decode_field::<RawModEntry>(&val, "entry")?),
        }),
        "notificationEvent" => Some(LiveSyncUpdate::NotificationReceived {
            notification: map_raw_notification(
                decode_field::<RawNotificationView>(&val, "notification")?,
                appview_url,
            ),
        }),
        "seenEvent" => parse_seen_event(&val),
        "emojiEvent" => Some(LiveSyncUpdate::EmojiCatalogUpdated {
            owner_did: str_field(&val, "owner")?,
            catalog: map_raw_catalog(decode_field::<RawEmojiCatalog>(&val, "catalog")?, appview_url),
        }),
        "emojiLibraryEvent" => Some(LiveSyncUpdate::EmojiLibraryUpdated {
            library: map_raw_emoji_library(
                decode_field::<RawEmojiLibrary>(&val, "library")?,
                appview_url,
            ),
        }),
        "historyEvent" => Some(LiveSyncUpdate::HistoryImported {
            channel_id: str_field(&val, "channel")?,
        }),
        "preferencesEvent" => Some(LiveSyncUpdate::PreferencesUpdated {
            preferences: map_raw_preferences(decode_field::<RawActorPreferences>(
                &val,
                "preferences",
            )?),
        }),
        "writeState" => Some(LiveSyncUpdate::WriteStateChanged {
            mode: str_field(&val, "mode")?,
        }),
        "rateLimited" => parse_rate_limited(&val),
        "error" => Some(LiveSyncUpdate::ServerError {
            error: str_field(&val, "error")?,
            message: val
                .get("message")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string),
        }),
        _ => None,
    }
}

fn parse_message_event(val: &Value, my_did: &str, appview_url: &str) -> Option<LiveSyncUpdate> {
    let kind = val.get("event")?.as_str()?;
    let channel_id = str_field(val, "channel")?;
    match kind {
        "create" => Some(LiveSyncUpdate::MessageCreated {
            channel_id,
            message: map_raw_message(decode_field::<RawMessageView>(val, "message")?, my_did, appview_url),
        }),
        "update" => Some(LiveSyncUpdate::MessageUpdated {
            channel_id,
            message: map_raw_message(decode_field::<RawMessageView>(val, "message")?, my_did, appview_url),
        }),
        "delete" => Some(LiveSyncUpdate::MessageDeleted {
            channel_id,
            rkey: val.get("subject")?.get("rkey")?.as_str()?.to_string(),
        }),
        _ => None,
    }
}

fn parse_reaction_event(val: &Value) -> Option<LiveSyncUpdate> {
    let kind = val.get("event")?.as_str()?;
    Some(LiveSyncUpdate::ReactionChanged {
        channel_id: str_field(val, "channel")?,
        target_rkey: val.get("target")?.get("rkey")?.as_str()?.to_string(),
        emoji: str_field(val, "emoji")?,
        added: kind == "create",
        actor_did: opt_str(val, "actor").unwrap_or_default(),
    })
}

fn parse_thread_event(val: &Value) -> Option<LiveSyncUpdate> {
    let kind = val.get("event")?.as_str()?;
    let space_id = str_field(val, "community")?;
    match kind {
        "create" | "update" => Some(LiveSyncUpdate::ThreadUpserted {
            space_id,
            thread: map_raw_thread(decode_field::<RawThreadView>(val, "thread")?),
        }),
        "delete" => Some(LiveSyncUpdate::ThreadDeleted {
            space_id,
            thread_id: str_field(val, "space")?,
        }),
        "activity" => Some(LiveSyncUpdate::ThreadActivity {
            space_id,
            thread_id: str_field(val, "space")?,
            last_activity_at: opt_str(val, "lastActivityAt").unwrap_or_default(),
        }),
        _ => None,
    }
}

fn parse_presence_event(val: &Value) -> Option<LiveSyncUpdate> {
    let did = str_field(val, "did")?;
    let presence = val.get("presence")?;
    let status = presence.get("status");
    Some(LiveSyncUpdate::PresenceChanged {
        did,
        online_state: opt_str(presence, "onlineState").unwrap_or_else(|| "offline".to_string()),
        status_text: status.and_then(|s| opt_str(s, "text")).unwrap_or_default(),
        status_emoji: status.and_then(|s| opt_str(s, "emoji")).unwrap_or_default(),
    })
}

fn parse_read_cursor_event(val: &Value) -> Option<LiveSyncUpdate> {
    let space_id = str_field(val, "community")?;
    let cursors: Vec<(String, String)> = val
        .get("cursors")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| Some((str_field(item, "channel")?, str_field(item, "cursor")?)))
                .collect()
        })
        .unwrap_or_default();
    if cursors.is_empty() {
        None
    } else {
        Some(LiveSyncUpdate::ReadCursorUpdated { space_id, cursors })
    }
}

fn parse_community_event(val: &Value) -> Option<LiveSyncUpdate> {
    let kind = val.get("event")?.as_str()?;
    let space_id = str_field(val, "community")?;
    match kind {
        "create" | "update" => Some(LiveSyncUpdate::CommunityUpserted {
            space: map_raw_admin_community(decode_field::<RawAdminCommunity>(val, "view")?, ""),
        }),
        "delete" => Some(LiveSyncUpdate::CommunityDeleted { space_id }),
        _ => None,
    }
}

fn parse_channel_event(val: &Value) -> Option<LiveSyncUpdate> {
    let kind = val.get("event")?.as_str()?;
    let space_id = str_field(val, "community")?;
    match kind {
        "create" | "update" => Some(LiveSyncUpdate::ChannelUpserted {
            channel: map_raw_admin_channel(
                decode_field::<RawAdminChannel>(val, "channel")?,
                &space_id,
                None,
            ),
            space_id,
        }),
        "delete" => Some(LiveSyncUpdate::ChannelDeleted {
            space_id,
            channel_id: str_field(val, "space")?,
        }),
        _ => None,
    }
}

fn parse_category_event(val: &Value) -> Option<LiveSyncUpdate> {
    let event = str_field(val, "event")?;
    let space_id = str_field(val, "community")?;
    if event == "delete" {
        return Some(LiveSyncUpdate::CategoryChanged {
            space_id,
            event,
            rkey: opt_str(val, "rkey"),
            name: None,
            channels: Vec::new(),
        });
    }
    let cat = val.get("category")?;
    let rkey = opt_str(cat, "rkey");
    let name = opt_str(cat, "name");
    let channels: Vec<Channel> = cat
        .get("channels")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| {
                    let raw_ch: RawAdminChannel = serde_json::from_value(v.clone()).ok()?;
                    Some(map_raw_admin_channel(raw_ch, &space_id, rkey.clone()))
                })
                .collect()
        })
        .unwrap_or_default();
    Some(LiveSyncUpdate::CategoryChanged {
        space_id,
        event,
        rkey,
        name,
        channels,
    })
}

fn parse_role_event(val: &Value) -> Option<LiveSyncUpdate> {
    let kind = val.get("event")?.as_str()?;
    let space_id = str_field(val, "community")?;
    match kind {
        "create" | "update" => Some(LiveSyncUpdate::RoleUpserted {
            space_id,
            role: map_raw_role(decode_field::<RawRoleView>(val, "role")?),
        }),
        "delete" => Some(LiveSyncUpdate::RoleDeleted {
            space_id,
            rkey: str_field(val, "rkey")?,
        }),
        _ => None,
    }
}

fn parse_member_event(val: &Value) -> Option<LiveSyncUpdate> {
    let event = str_field(val, "event")?;
    let space_id = str_field(val, "community")?;
    let member = decode_field::<RawMember>(val, "member").map(map_raw_member);
    let subject_did = opt_str(val, "subject").or_else(|| member.as_ref().map(|m| m.did.clone()));
    if member.is_none() && subject_did.is_none() {
        return None;
    }
    Some(LiveSyncUpdate::MemberChanged {
        space_id,
        event,
        member,
        subject_did,
    })
}

fn parse_application_event(val: &Value) -> Option<LiveSyncUpdate> {
    Some(LiveSyncUpdate::ApplicationChanged {
        space_id: str_field(val, "community")?,
        event: str_field(val, "event")?,
        subject_did: str_field(val, "subject")?,
        application: decode_field::<RawAppView>(val, "application").map(map_raw_application),
    })
}

fn parse_seen_event(val: &Value) -> Option<LiveSyncUpdate> {
    Some(LiveSyncUpdate::NotificationsSeen {
        seen_at: opt_str(val, "seenAt"),
        cleared_at: opt_str(val, "clearedAt"),
        unread: val.get("unread")?.as_u64().unwrap_or(0) as u32,
        channel_id: opt_str(val, "channel"),
    })
}

fn parse_rate_limited(val: &Value) -> Option<LiveSyncUpdate> {
    Some(LiveSyncUpdate::RateLimited {
        space_id: str_field(val, "space")?,
        collection: str_field(val, "collection")?,
        rkey: str_field(val, "rkey")?,
        scope: str_field(val, "scope")?,
        window_ms: val.get("windowMs")?.as_u64()?,
        limit: val.get("limit")?.as_u64()? as u32,
    })
}
