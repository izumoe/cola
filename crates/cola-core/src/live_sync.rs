//! Live WebSocket sync for `social.colibri.beta.sync.subscribeEvents`.

use crate::atproto_client::{
    map_raw_admin_channel, map_raw_admin_community, map_raw_application, map_raw_catalog,
    map_raw_emoji_library, map_raw_member, map_raw_message, map_raw_moderation_entry,
    map_raw_notification, map_raw_preferences, map_raw_role, map_raw_thread, RawActorPreferences,
    RawAdminChannel, RawAdminCommunity, RawAppView, RawEmojiCatalog, RawEmojiLibrary, RawMember,
    RawMessageView, RawModEntry, RawNotificationView, RawRoleView, RawThreadView,
};
use crate::identity::{install_tls_provider, AtprotoError};
use crate::models::{
    ActorPreferences, Channel, EmojiCatalog, EmojiLibrary, JoinApplication, MemberProfile, Message,
    ModerationLogEntry, NotificationItem, Space, SpaceRole, ThreadSummary,
};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tungstenite::Message as WsMessage;
use url::Url;

/// Live events pushed from Colibri's `subscribeEvents` WebSocket.
#[derive(Debug, Clone)]
pub enum LiveSyncUpdate {
    Connected,
    Disconnected(String),
    MessageCreated {
        channel_id: String,
        message: Message,
    },
    MessageUpdated {
        channel_id: String,
        message: Message,
    },
    MessageDeleted {
        channel_id: String,
        rkey: String,
    },
    ReactionChanged {
        channel_id: String,
        target_rkey: String,
        emoji: String,
        added: bool,
        actor_did: String,
    },
    ThreadUpserted {
        space_id: String,
        thread: ThreadSummary,
    },
    ThreadDeleted {
        space_id: String,
        thread_id: String,
    },
    ThreadActivity {
        space_id: String,
        thread_id: String,
        last_activity_at: String,
    },
    Typing {
        channel_id: String,
        did: String,
    },
    PresenceChanged {
        did: String,
        online_state: String,
        status_text: String,
        status_emoji: String,
    },
    ReadCursorUpdated {
        space_id: String,
        cursors: Vec<(String, String)>,
    },
    CommunityUpserted {
        space: Space,
    },
    CommunityDeleted {
        space_id: String,
    },
    ChannelUpserted {
        space_id: String,
        channel: Channel,
    },
    ChannelDeleted {
        space_id: String,
        channel_id: String,
    },
    CategoryChanged {
        space_id: String,
        event: String,
        rkey: Option<String>,
        name: Option<String>,
        channels: Vec<Channel>,
    },
    RoleUpserted {
        space_id: String,
        role: SpaceRole,
    },
    RoleDeleted {
        space_id: String,
        rkey: String,
    },
    MemberChanged {
        space_id: String,
        event: String,
        member: Option<MemberProfile>,
        subject_did: Option<String>,
    },
    ApplicationChanged {
        space_id: String,
        event: String,
        subject_did: String,
        application: Option<JoinApplication>,
    },
    InvitationChanged {
        space_id: String,
        event: String,
        code: String,
    },
    ModerationLogged {
        space_id: String,
        entry: ModerationLogEntry,
    },
    NotificationReceived {
        notification: NotificationItem,
    },
    NotificationsSeen {
        seen_at: Option<String>,
        cleared_at: Option<String>,
        unread: u32,
        channel_id: Option<String>,
    },
    EmojiCatalogUpdated {
        owner_did: String,
        catalog: EmojiCatalog,
    },
    EmojiLibraryUpdated {
        library: EmojiLibrary,
    },
    HistoryImported {
        channel_id: String,
    },
    PreferencesUpdated {
        preferences: ActorPreferences,
    },
    WriteStateChanged {
        mode: String,
    },
    RateLimited {
        space_id: String,
        collection: String,
        rkey: String,
        scope: String,
        window_ms: u64,
        limit: u32,
    },
    ServerError {
        error: String,
        message: Option<String>,
    },
}

enum OutboundCmd {
    Typing(String),
    WroteTo {
        space: String,
        rev: Option<String>,
    },
    SwitchChannel(String),
    SetCommunities(Vec<String>),
    Ping,
}

/// Handle owning the live WebSocket sync background thread.
pub struct LiveSyncHandle {
    stop_flag: Arc<AtomicBool>,
    wake_flag: Arc<AtomicBool>,
    outbound_tx: mpsc::Sender<OutboundCmd>,
    join_handle: Option<JoinHandle<()>>,
}

impl LiveSyncHandle {
    pub fn start(
        appview_url: String,
        token_provider: Arc<dyn Fn() -> Result<String, AtprotoError> + Send + Sync>,
        my_did: String,
        communities: Vec<String>,
        channel_space: String,
        on_update: Arc<dyn Fn(LiveSyncUpdate) + Send + Sync>,
    ) -> Result<Self, AtprotoError> {
        install_tls_provider();
        let parsed = Url::parse(&appview_url)
            .map_err(|e| AtprotoError::Url(format!("invalid AppView URL for ws: {e}")))?;
        let scheme = if parsed.scheme() == "http" { "ws" } else { "wss" };
        let host = parsed
            .host_str()
            .ok_or_else(|| AtprotoError::Url("missing host for ws".into()))?;
        let port = parsed.port().map(|p| format!(":{p}")).unwrap_or_default();
        let ws_base_url = format!("{scheme}://{host}{port}/xrpc/social.colibri.beta.sync.subscribeEvents");

        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop_flag);
        let wake_flag = Arc::new(AtomicBool::new(false));
        let wake_thread = Arc::clone(&wake_flag);
        let (outbound_tx, outbound_rx) = mpsc::channel::<OutboundCmd>();

        let join_handle = std::thread::Builder::new()
            .name("colibri-live-sync".into())
            .spawn(move || {
                let mut current_communities = communities;
                let mut current_channel = channel_space;
                let mut backoff_ms = 1_000u64;
                while !stop_thread.load(Ordering::Relaxed) {
                    if wake_thread.swap(false, Ordering::AcqRel) {
                        backoff_ms = 1_000;
                    }
                    let service_auth_token = match token_provider() {
                        Ok(t) => t,
                        Err(err) => {
                            on_update(LiveSyncUpdate::Disconnected(err.to_string()));
                            if sleep_with_stop_or_wake(
                                &stop_thread,
                                &wake_thread,
                                Duration::from_millis(backoff_ms),
                            ) {
                                break;
                            }
                            if wake_thread.swap(false, Ordering::AcqRel) {
                                backoff_ms = 1_000;
                            } else {
                                backoff_ms = (backoff_ms.saturating_mul(2)).min(30_000);
                            }
                            continue;
                        }
                    };
                    let ws_url = format!(
                        "{ws_base_url}?auth={}",
                        crate::identity::urlencoded_component(&service_auth_token)
                    );
                    let (mut socket, _) = match tungstenite::connect(&ws_url) {
                        Ok(pair) => pair,
                        Err(err) => {
                            on_update(LiveSyncUpdate::Disconnected(err.to_string()));
                            if sleep_with_stop_or_wake(
                                &stop_thread,
                                &wake_thread,
                                Duration::from_millis(backoff_ms),
                            ) {
                                break;
                            }
                            if wake_thread.swap(false, Ordering::AcqRel) {
                                backoff_ms = 1_000;
                            } else {
                                backoff_ms = (backoff_ms.saturating_mul(2)).min(30_000);
                            }
                            continue;
                        }
                    };

                    // Set a short read timeout so stop_flag and heartbeat checks run smoothly.
                    match socket.get_mut() {
                        tungstenite::stream::MaybeTlsStream::Plain(s) => {
                            let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
                        }
                        tungstenite::stream::MaybeTlsStream::Rustls(s) => {
                            let _ = s.get_mut().set_read_timeout(Some(Duration::from_millis(500)));
                        }
                        _ => {}
                    }

                    let channels_list: Vec<&str> = if current_channel.is_empty() {
                        Vec::new()
                    } else {
                        vec![current_channel.as_str()]
                    };
                    let subscribe = json!({
                        "$type": "social.colibri.beta.sync.defs#subscribe",
                        "communities": current_communities,
                        "channels": channels_list,
                    });
                    if socket.send(WsMessage::Text(subscribe.to_string().into())).is_err() {
                        let _ = socket.close(None);
                        on_update(LiveSyncUpdate::Disconnected("subscribe failed".into()));
                        if sleep_with_stop_or_wake(
                            &stop_thread,
                            &wake_thread,
                            Duration::from_millis(backoff_ms),
                        ) {
                            break;
                        }
                        if wake_thread.swap(false, Ordering::AcqRel) {
                            backoff_ms = 1_000;
                        } else {
                            backoff_ms = (backoff_ms.saturating_mul(2)).min(30_000);
                        }
                        continue;
                    }
                    if !current_channel.is_empty() {
                        let view = json!({
                            "$type": "social.colibri.beta.sync.defs#viewChannel",
                            "channel": current_channel,
                        });
                        let _ = socket.send(WsMessage::Text(view.to_string().into()));
                    }

                    backoff_ms = 1_000;
                    on_update(LiveSyncUpdate::Connected);

                    let mut last_heartbeat = Instant::now();
                    let mut disconnect_reason: Option<String> = None;
                    while !stop_thread.load(Ordering::Relaxed) {
                        if last_heartbeat.elapsed() >= Duration::from_secs(25) {
                            let hb = json!({ "$type": "social.colibri.beta.sync.defs#heartbeat" });
                            if socket.send(WsMessage::Text(hb.to_string().into())).is_err() {
                                disconnect_reason = Some("heartbeat failed".into());
                                break;
                            }
                            last_heartbeat = Instant::now();
                        }

                        while let Ok(cmd) = outbound_rx.try_recv() {
                            let mut frames: Vec<String> = Vec::new();
                            match cmd {
                                OutboundCmd::Typing(ch) => {
                                    frames.push(
                                        json!({
                                            "$type": "social.colibri.beta.sync.defs#typing",
                                            "channel": ch,
                                        })
                                        .to_string(),
                                    );
                                }
                                OutboundCmd::WroteTo { space, rev } => {
                                    let mut payload = json!({
                                        "$type": "social.colibri.beta.sync.defs#wroteTo",
                                        "space": space,
                                    });
                                    if let Some(r) = rev.filter(|s| !s.is_empty()) {
                                        payload["rev"] = json!(r);
                                    }
                                    frames.push(payload.to_string());
                                }
                                OutboundCmd::SwitchChannel(next_ch) => {
                                    if next_ch == current_channel {
                                        continue;
                                    }
                                    if !current_channel.is_empty() {
                                        frames.push(
                                            json!({
                                                "$type": "social.colibri.beta.sync.defs#unsubscribe",
                                                "channels": [current_channel],
                                            })
                                            .to_string(),
                                        );
                                    }
                                    if !next_ch.is_empty() {
                                        frames.push(
                                            json!({
                                                "$type": "social.colibri.beta.sync.defs#subscribe",
                                                "channels": [next_ch],
                                            })
                                            .to_string(),
                                        );
                                    }
                                    let mut view = json!({
                                        "$type": "social.colibri.beta.sync.defs#viewChannel",
                                    });
                                    if !next_ch.is_empty() {
                                        view["channel"] = json!(next_ch);
                                    }
                                    frames.push(view.to_string());
                                    current_channel = next_ch;
                                }
                                OutboundCmd::SetCommunities(next_communities) => {
                                    let added: Vec<String> = next_communities
                                        .iter()
                                        .filter(|c| !current_communities.contains(c))
                                        .cloned()
                                        .collect();
                                    let removed: Vec<String> = current_communities
                                        .iter()
                                        .filter(|c| !next_communities.contains(c))
                                        .cloned()
                                        .collect();
                                    if !removed.is_empty() {
                                        frames.push(
                                            json!({
                                                "$type": "social.colibri.beta.sync.defs#unsubscribe",
                                                "communities": removed,
                                            })
                                            .to_string(),
                                        );
                                    }
                                    if !added.is_empty() {
                                        frames.push(
                                            json!({
                                                "$type": "social.colibri.beta.sync.defs#subscribe",
                                                "communities": added,
                                            })
                                            .to_string(),
                                        );
                                    }
                                    current_communities = next_communities;
                                }
                                OutboundCmd::Ping => {
                                    frames.push(
                                        json!({ "$type": "social.colibri.beta.sync.defs#heartbeat" })
                                            .to_string(),
                                    );
                                    last_heartbeat = Instant::now();
                                }
                            }
                            for frame in frames {
                                if socket.send(WsMessage::Text(frame.into())).is_err() {
                                    disconnect_reason = Some("outbound send failed".into());
                                    break;
                                }
                            }
                            if disconnect_reason.is_some() {
                                break;
                            }
                        }
                        if disconnect_reason.is_some() {
                            break;
                        }

                        match socket.read() {
                            Ok(WsMessage::Text(text)) => {
                                if let Some(ev) =
                                    parse_sync_frame(text.as_str(), &my_did, &appview_url)
                                {
                                    on_update(ev);
                                }
                            }
                            Ok(WsMessage::Ping(payload)) => {
                                let _ = socket.send(WsMessage::Pong(payload));
                            }
                            Ok(WsMessage::Close(_)) => {
                                disconnect_reason = Some("closed".into());
                                break;
                            }
                            Ok(_) => {}
                            Err(tungstenite::Error::Io(ref err))
                                if err.kind() == std::io::ErrorKind::WouldBlock
                                    || err.kind() == std::io::ErrorKind::TimedOut => {}
                            Err(err) => {
                                disconnect_reason = Some(err.to_string());
                                break;
                            }
                        }
                    }

                    let _ = socket.close(None);
                    if stop_thread.load(Ordering::Relaxed) {
                        on_update(LiveSyncUpdate::Disconnected("closed".into()));
                        break;
                    }
                    on_update(LiveSyncUpdate::Disconnected(
                        disconnect_reason.unwrap_or_else(|| "disconnected".into()),
                    ));
                    if sleep_with_stop_or_wake(
                        &stop_thread,
                        &wake_thread,
                        Duration::from_millis(backoff_ms),
                    ) {
                        break;
                    }
                    if wake_thread.swap(false, Ordering::AcqRel) {
                        backoff_ms = 1_000;
                    } else {
                        backoff_ms = (backoff_ms.saturating_mul(2)).min(30_000);
                    }
                }
            })
            .map_err(|e| AtprotoError::WebSocket(format!("failed to spawn sync thread: {e}")))?;

        Ok(Self {
            stop_flag,
            wake_flag,
            outbound_tx,
            join_handle: Some(join_handle),
        })
    }

    pub fn wake_and_ping(&self) {
        self.wake_flag.store(true, Ordering::Release);
        let _ = self.outbound_tx.send(OutboundCmd::Ping);
    }

    pub fn send_typing(&self, channel_space: &str) {
        let _ = self
            .outbound_tx
            .send(OutboundCmd::Typing(channel_space.to_string()));
    }

    pub fn send_wrote_to(&self, space: &str, rev: Option<&str>) {
        let _ = self.outbound_tx.send(OutboundCmd::WroteTo {
            space: space.to_string(),
            rev: rev.map(str::to_string),
        });
    }

    pub fn switch_channel(&self, channel_space: &str) {
        let _ = self
            .outbound_tx
            .send(OutboundCmd::SwitchChannel(channel_space.to_string()));
    }

    pub fn set_communities(&self, communities: Vec<String>) {
        let _ = self
            .outbound_tx
            .send(OutboundCmd::SetCommunities(communities));
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
    }
}

fn sleep_with_stop_or_wake(
    stop_flag: &AtomicBool,
    wake_flag: &AtomicBool,
    duration: Duration,
) -> bool {
    let chunk = Duration::from_millis(150);
    let mut remaining = duration;
    while remaining > Duration::ZERO {
        if stop_flag.load(Ordering::Relaxed) {
            return true;
        }
        if wake_flag.load(Ordering::Acquire) {
            return false;
        }
        let step = remaining.min(chunk);
        std::thread::sleep(step);
        remaining = remaining.saturating_sub(step);
    }
    stop_flag.load(Ordering::Relaxed)
}

impl Drop for LiveSyncHandle {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
    }
}

pub fn parse_sync_frame(raw: &str, my_did: &str, appview_url: &str) -> Option<LiveSyncUpdate> {
    let val: Value = serde_json::from_str(raw).ok()?;
    let frame_type = val.get("$type")?.as_str()?;

    if frame_type.ends_with("#messageEvent") {
        let kind = val.get("event")?.as_str()?;
        let channel_id = val.get("channel")?.as_str()?.to_string();
        match kind {
            "create" => {
                let msg_val = val.get("message")?.clone();
                let raw_msg: RawMessageView = serde_json::from_value(msg_val).ok()?;
                Some(LiveSyncUpdate::MessageCreated {
                    channel_id,
                    message: map_raw_message(raw_msg, my_did, appview_url),
                })
            }
            "update" => {
                let msg_val = val.get("message")?.clone();
                let raw_msg: RawMessageView = serde_json::from_value(msg_val).ok()?;
                Some(LiveSyncUpdate::MessageUpdated {
                    channel_id,
                    message: map_raw_message(raw_msg, my_did, appview_url),
                })
            }
            "delete" => {
                let rkey = val
                    .get("subject")
                    .and_then(|s| s.get("rkey"))
                    .and_then(|v| v.as_str())?
                    .to_string();
                Some(LiveSyncUpdate::MessageDeleted { channel_id, rkey })
            }
            _ => None,
        }
    } else if frame_type.ends_with("#reactionEvent") {
        let kind = val.get("event")?.as_str()?;
        let channel_id = val.get("channel")?.as_str()?.to_string();
        let target_rkey = val.get("target")?.get("rkey")?.as_str()?.to_string();
        let emoji = val.get("emoji")?.as_str()?.to_string();
        let actor_did = val.get("actor")?.as_str().unwrap_or_default().to_string();
        Some(LiveSyncUpdate::ReactionChanged {
            channel_id,
            target_rkey,
            emoji,
            added: kind == "create",
            actor_did,
        })
    } else if frame_type.ends_with("#threadEvent") {
        let kind = val.get("event")?.as_str()?;
        let space_id = val.get("community")?.as_str()?.to_string();
        match kind {
            "create" | "update" => {
                let raw_thread: RawThreadView =
                    serde_json::from_value(val.get("thread")?.clone()).ok()?;
                Some(LiveSyncUpdate::ThreadUpserted {
                    space_id,
                    thread: map_raw_thread(raw_thread),
                })
            }
            "delete" => {
                let thread_id = val.get("space")?.as_str()?.to_string();
                Some(LiveSyncUpdate::ThreadDeleted {
                    space_id,
                    thread_id,
                })
            }
            "activity" => {
                let thread_id = val.get("space")?.as_str()?.to_string();
                let last_activity_at = val
                    .get("lastActivityAt")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                Some(LiveSyncUpdate::ThreadActivity {
                    space_id,
                    thread_id,
                    last_activity_at,
                })
            }
            _ => None,
        }
    } else if frame_type.ends_with("#typingEvent") {
        let channel_id = val.get("channel")?.as_str()?.to_string();
        let did = val.get("did")?.as_str()?.to_string();
        Some(LiveSyncUpdate::Typing { channel_id, did })
    } else if frame_type.ends_with("#presenceEvent") {
        let did = val.get("did")?.as_str()?.to_string();
        let presence = val.get("presence")?;
        let online_state = presence
            .get("onlineState")
            .and_then(Value::as_str)
            .unwrap_or("offline")
            .to_string();
        let status = presence.get("status");
        let status_text = status
            .and_then(|s| s.get("text"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let status_emoji = status
            .and_then(|s| s.get("emoji"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        Some(LiveSyncUpdate::PresenceChanged {
            did,
            online_state,
            status_text,
            status_emoji,
        })
    } else if frame_type.ends_with("#readCursorEvent") {
        let space_id = val.get("community")?.as_str()?.to_string();
        let cursors: Vec<(String, String)> = val
            .get("cursors")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| {
                        let ch = item.get("channel")?.as_str()?.to_string();
                        let cur = item.get("cursor")?.as_str()?.to_string();
                        Some((ch, cur))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if cursors.is_empty() {
            None
        } else {
            Some(LiveSyncUpdate::ReadCursorUpdated { space_id, cursors })
        }
    } else if frame_type.ends_with("#communityEvent") {
        let kind = val.get("event")?.as_str()?;
        let space_id = val.get("community")?.as_str()?.to_string();
        match kind {
            "create" | "update" => {
                let raw_comm: RawAdminCommunity =
                    serde_json::from_value(val.get("view")?.clone()).ok()?;
                Some(LiveSyncUpdate::CommunityUpserted {
                    space: map_raw_admin_community(raw_comm, ""),
                })
            }
            "delete" => Some(LiveSyncUpdate::CommunityDeleted { space_id }),
            _ => None,
        }
    } else if frame_type.ends_with("#channelEvent") {
        let kind = val.get("event")?.as_str()?;
        let space_id = val.get("community")?.as_str()?.to_string();
        match kind {
            "create" | "update" => {
                let raw_ch: RawAdminChannel =
                    serde_json::from_value(val.get("channel")?.clone()).ok()?;
                Some(LiveSyncUpdate::ChannelUpserted {
                    channel: map_raw_admin_channel(raw_ch, &space_id, None),
                    space_id,
                })
            }
            "delete" => {
                let channel_id = val.get("space")?.as_str()?.to_string();
                Some(LiveSyncUpdate::ChannelDeleted {
                    space_id,
                    channel_id,
                })
            }
            _ => None,
        }
    } else if frame_type.ends_with("#categoryEvent") {
        let event = val.get("event")?.as_str()?.to_string();
        let space_id = val.get("community")?.as_str()?.to_string();
        if event == "delete" {
            let rkey = val
                .get("rkey")
                .and_then(Value::as_str)
                .map(str::to_string);
            Some(LiveSyncUpdate::CategoryChanged {
                space_id,
                event,
                rkey,
                name: None,
                channels: Vec::new(),
            })
        } else {
            let cat = val.get("category")?;
            let rkey = cat
                .get("rkey")
                .and_then(Value::as_str)
                .map(str::to_string);
            let name = cat
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_string);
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
    } else if frame_type.ends_with("#roleEvent") {
        let kind = val.get("event")?.as_str()?;
        let space_id = val.get("community")?.as_str()?.to_string();
        match kind {
            "create" | "update" => {
                let raw_role: RawRoleView =
                    serde_json::from_value(val.get("role")?.clone()).ok()?;
                Some(LiveSyncUpdate::RoleUpserted {
                    space_id,
                    role: map_raw_role(raw_role),
                })
            }
            "delete" => {
                let rkey = val.get("rkey")?.as_str()?.to_string();
                Some(LiveSyncUpdate::RoleDeleted { space_id, rkey })
            }
            _ => None,
        }
    } else if frame_type.ends_with("#memberEvent") {
        let event = val.get("event")?.as_str()?.to_string();
        let space_id = val.get("community")?.as_str()?.to_string();
        let member = val
            .get("member")
            .and_then(|v| serde_json::from_value::<RawMember>(v.clone()).ok())
            .map(map_raw_member);
        let subject_did = val
            .get("subject")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| member.as_ref().map(|m| m.did.clone()));
        if member.is_none() && subject_did.is_none() {
            return None;
        }
        Some(LiveSyncUpdate::MemberChanged {
            space_id,
            event,
            member,
            subject_did,
        })
    } else if frame_type.ends_with("#applicationEvent") {
        let event = val.get("event")?.as_str()?.to_string();
        let space_id = val.get("community")?.as_str()?.to_string();
        let subject_did = val.get("subject")?.as_str()?.to_string();
        let application = val
            .get("application")
            .and_then(|v| serde_json::from_value::<RawAppView>(v.clone()).ok())
            .map(map_raw_application);
        Some(LiveSyncUpdate::ApplicationChanged {
            space_id,
            event,
            subject_did,
            application,
        })
    } else if frame_type.ends_with("#invitationEvent") {
        let event = val.get("event")?.as_str()?.to_string();
        let space_id = val.get("community")?.as_str()?.to_string();
        let code = val.get("code")?.as_str()?.to_string();
        Some(LiveSyncUpdate::InvitationChanged {
            space_id,
            event,
            code,
        })
    } else if frame_type.ends_with("#moderationEvent") {
        let space_id = val.get("community")?.as_str()?.to_string();
        let raw_entry: RawModEntry = serde_json::from_value(val.get("entry")?.clone()).ok()?;
        Some(LiveSyncUpdate::ModerationLogged {
            space_id,
            entry: map_raw_moderation_entry(raw_entry),
        })
    } else if frame_type.ends_with("#notificationEvent") {
        let raw_notif: RawNotificationView =
            serde_json::from_value(val.get("notification")?.clone()).ok()?;
        Some(LiveSyncUpdate::NotificationReceived {
            notification: map_raw_notification(raw_notif, appview_url),
        })
    } else if frame_type.ends_with("#seenEvent") {
        let unread = val.get("unread")?.as_u64().unwrap_or(0) as u32;
        let seen_at = val
            .get("seenAt")
            .and_then(Value::as_str)
            .map(str::to_string);
        let cleared_at = val
            .get("clearedAt")
            .and_then(Value::as_str)
            .map(str::to_string);
        let channel_id = val
            .get("channel")
            .and_then(Value::as_str)
            .map(str::to_string);
        Some(LiveSyncUpdate::NotificationsSeen {
            seen_at,
            cleared_at,
            unread,
            channel_id,
        })
    } else if frame_type.ends_with("#emojiEvent") {
        let owner_did = val.get("owner")?.as_str()?.to_string();
        let raw_catalog: RawEmojiCatalog =
            serde_json::from_value(val.get("catalog")?.clone()).ok()?;
        Some(LiveSyncUpdate::EmojiCatalogUpdated {
            owner_did,
            catalog: map_raw_catalog(raw_catalog, appview_url),
        })
    } else if frame_type.ends_with("#emojiLibraryEvent") {
        let raw_lib: RawEmojiLibrary =
            serde_json::from_value(val.get("library")?.clone()).ok()?;
        Some(LiveSyncUpdate::EmojiLibraryUpdated {
            library: map_raw_emoji_library(raw_lib, appview_url),
        })
    } else if frame_type.ends_with("#historyEvent") {
        let channel_id = val.get("channel")?.as_str()?.to_string();
        Some(LiveSyncUpdate::HistoryImported { channel_id })
    } else if frame_type.ends_with("#preferencesEvent") {
        let raw_prefs: RawActorPreferences =
            serde_json::from_value(val.get("preferences")?.clone()).ok()?;
        Some(LiveSyncUpdate::PreferencesUpdated {
            preferences: map_raw_preferences(raw_prefs),
        })
    } else if frame_type.ends_with("#writeState") {
        let mode = val.get("mode")?.as_str()?.to_string();
        Some(LiveSyncUpdate::WriteStateChanged { mode })
    } else if frame_type.ends_with("#rateLimited") {
        let space_id = val.get("space")?.as_str()?.to_string();
        let collection = val.get("collection")?.as_str()?.to_string();
        let rkey = val.get("rkey")?.as_str()?.to_string();
        let scope = val.get("scope")?.as_str()?.to_string();
        let window_ms = val.get("windowMs")?.as_u64()?;
        let limit = val.get("limit")?.as_u64()? as u32;
        Some(LiveSyncUpdate::RateLimited {
            space_id,
            collection,
            rkey,
            scope,
            window_ms,
            limit,
        })
    } else if frame_type.ends_with("#error") {
        let error = val.get("error")?.as_str()?.to_string();
        let message = val
            .get("message")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string);
        Some(LiveSyncUpdate::ServerError { error, message })
    } else {
        None
    }
}
