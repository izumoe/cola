//! Live WebSocket sync for `social.colibri.beta.sync.subscribeEvents`.

use crate::atproto_client::{map_raw_message, map_raw_thread, RawMessageView, RawThreadView};
use crate::identity::{install_tls_provider, AtprotoError};
use crate::models::{Message, ThreadSummary};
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
}

/// Handle owning the live WebSocket sync background thread.
pub struct LiveSyncHandle {
    stop_flag: Arc<AtomicBool>,
    outbound_tx: mpsc::Sender<String>,
    join_handle: Option<JoinHandle<()>>,
}

impl LiveSyncHandle {
    pub fn start(
        appview_url: String,
        service_auth_token: String,
        my_did: String,
        community_did: String,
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
        let ws_url = format!(
            "{scheme}://{host}{port}/xrpc/social.colibri.beta.sync.subscribeEvents?auth={}",
            crate::identity::urlencoded_component(&service_auth_token)
        );

        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop_flag);
        let (outbound_tx, outbound_rx) = mpsc::channel::<String>();

        let join_handle = std::thread::Builder::new()
            .name("colibri-live-sync".into())
            .spawn(move || {
                let mut backoff_ms = 1_000u64;
                while !stop_thread.load(Ordering::Relaxed) {
                    let (mut socket, _) = match tungstenite::connect(&ws_url) {
                        Ok(pair) => pair,
                        Err(err) => {
                            on_update(LiveSyncUpdate::Disconnected(err.to_string()));
                            if sleep_with_stop(&stop_thread, Duration::from_millis(backoff_ms)) {
                                break;
                            }
                            backoff_ms = (backoff_ms.saturating_mul(2)).min(30_000);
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

                    let subscribe = json!({
                        "$type": "social.colibri.beta.sync.defs#subscribe",
                        "communities": [&community_did],
                        "channels": [&channel_space],
                    });
                    if socket.send(WsMessage::Text(subscribe.to_string().into())).is_err() {
                        let _ = socket.close(None);
                        on_update(LiveSyncUpdate::Disconnected("subscribe failed".into()));
                        if sleep_with_stop(&stop_thread, Duration::from_millis(backoff_ms)) {
                            break;
                        }
                        backoff_ms = (backoff_ms.saturating_mul(2)).min(30_000);
                        continue;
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

                        while let Ok(frame) = outbound_rx.try_recv() {
                            if socket.send(WsMessage::Text(frame.into())).is_err() {
                                disconnect_reason = Some("outbound send failed".into());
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
                    if sleep_with_stop(&stop_thread, Duration::from_millis(backoff_ms)) {
                        break;
                    }
                    backoff_ms = (backoff_ms.saturating_mul(2)).min(30_000);
                }
            })
            .map_err(|e| AtprotoError::WebSocket(format!("failed to spawn sync thread: {e}")))?;

        Ok(Self {
            stop_flag,
            outbound_tx,
            join_handle: Some(join_handle),
        })
    }

    pub fn send_typing(&self, channel_space: &str) {
        let frame = json!({
            "$type": "social.colibri.beta.sync.defs#typing",
            "channel": channel_space,
        });
        let _ = self.outbound_tx.send(frame.to_string());
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
    }
}

fn sleep_with_stop(stop_flag: &AtomicBool, duration: Duration) -> bool {
    let chunk = Duration::from_millis(250);
    let mut remaining = duration;
    while remaining > Duration::ZERO {
        if stop_flag.load(Ordering::Relaxed) {
            return true;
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
    } else {
        None
    }
}
