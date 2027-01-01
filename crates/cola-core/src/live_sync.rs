//! Live WebSocket sync for `social.colibri.beta.sync.subscribeEvents`.

use crate::identity::{install_tls_provider, AtprotoError};
pub use crate::live_sync_parse::parse_sync_frame;
use crate::models::{
    ActorPreferences, Channel, EmojiCatalog, EmojiLibrary, JoinApplication, MemberProfile, Message,
    ModerationLogEntry, NotificationItem, Space, SpaceRole, ThreadSummary,
};
use serde_json::json;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message as WsMessage, WebSocket};
use url::Url;

const WS_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const WS_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const WS_WRITE_TIMEOUT: Duration = Duration::from_secs(10);
const WS_READ_TIMEOUT: Duration = Duration::from_millis(500);
const WS_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(25);
const WS_BACKOFF_INITIAL_MS: u64 = 1_000;
const WS_BACKOFF_MAX_MS: u64 = 30_000;

type WsSocket = WebSocket<MaybeTlsStream<TcpStream>>;

fn connect_ws_with_timeout(ws_url: &str) -> Result<WsSocket, String> {
    let parsed = Url::parse(ws_url).map_err(|e| format!("invalid ws url: {e}"))?;
    let host = parsed
        .host_str()
        .ok_or_else(|| "ws url missing host".to_string())?;
    let port = parsed
        .port_or_known_default()
        .ok_or_else(|| "ws url missing port".to_string())?;

    let addrs = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("resolve {host}:{port}: {e}"))?;
    let mut last_err = None;
    let mut tcp = None;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, WS_CONNECT_TIMEOUT) {
            Ok(stream) => {
                tcp = Some(stream);
                break;
            }
            Err(err) => last_err = Some(err),
        }
    }
    let stream = tcp.ok_or_else(|| {
        last_err
            .map(|e| format!("connect {host}:{port}: {e}"))
            .unwrap_or_else(|| format!("no addresses resolved for {host}:{port}"))
    })?;
    let _ = stream.set_read_timeout(Some(WS_HANDSHAKE_TIMEOUT));
    let _ = stream.set_write_timeout(Some(WS_HANDSHAKE_TIMEOUT));
    let _ = stream.set_nodelay(true);

    let (socket, _) =
        tungstenite::client_tls(ws_url, stream).map_err(|e| format!("ws handshake failed: {e}"))?;
    Ok(socket)
}

fn configure_socket_timeouts(socket: &mut WsSocket) {
    // Short read timeout keeps stop_flag/heartbeat responsive; write timeout prevents
    // half-open mobile sockets from hanging on send().
    match socket.get_mut() {
        MaybeTlsStream::Plain(s) => {
            let _ = s.set_read_timeout(Some(WS_READ_TIMEOUT));
            let _ = s.set_write_timeout(Some(WS_WRITE_TIMEOUT));
        }
        MaybeTlsStream::Rustls(s) => {
            let _ = s.get_mut().set_read_timeout(Some(WS_READ_TIMEOUT));
            let _ = s.get_mut().set_write_timeout(Some(WS_WRITE_TIMEOUT));
        }
        _ => {}
    }
}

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

struct SyncSessionState {
    communities: Vec<String>,
    channel: String,
    last_heartbeat: Instant,
}

impl SyncSessionState {
    fn encode_outbound_cmd(&mut self, cmd: OutboundCmd) -> Vec<String> {
        let mut frames = Vec::new();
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
                if next_ch == self.channel {
                    return frames;
                }
                if !self.channel.is_empty() {
                    frames.push(
                        json!({
                            "$type": "social.colibri.beta.sync.defs#unsubscribe",
                            "channels": [self.channel],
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
                self.channel = next_ch;
            }
            OutboundCmd::SetCommunities(next_communities) => {
                let added: Vec<String> = next_communities
                    .iter()
                    .filter(|c| !self.communities.contains(c))
                    .cloned()
                    .collect();
                let removed: Vec<String> = self
                    .communities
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
                self.communities = next_communities;
            }
            OutboundCmd::Ping => {
                frames.push(
                    json!({ "$type": "social.colibri.beta.sync.defs#heartbeat" }).to_string(),
                );
                self.last_heartbeat = Instant::now();
            }
        }
        frames
    }
}

fn open_session(
    ws_base_url: &str,
    token_provider: &Arc<dyn Fn() -> Result<String, AtprotoError> + Send + Sync>,
    state: &SyncSessionState,
) -> Result<WsSocket, String> {
    let service_auth_token = token_provider().map_err(|err| {
        log::warn!("colibri-live-sync: token provider failed: {err}");
        err.to_string()
    })?;
    let ws_url = format!(
        "{ws_base_url}?auth={}",
        crate::identity::urlencoded_component(&service_auth_token)
    );
    let mut socket = connect_ws_with_timeout(&ws_url).map_err(|err| {
        log::warn!("colibri-live-sync: connect failed: {err}");
        err
    })?;
    configure_socket_timeouts(&mut socket);

    let channels_list: Vec<&str> = if state.channel.is_empty() {
        Vec::new()
    } else {
        vec![state.channel.as_str()]
    };
    let subscribe = json!({
        "$type": "social.colibri.beta.sync.defs#subscribe",
        "communities": state.communities,
        "channels": channels_list,
    });
    if let Err(err) = socket.send(WsMessage::Text(subscribe.to_string().into())) {
        log::warn!("colibri-live-sync: subscribe failed: {err}");
        let _ = socket.close(None);
        return Err("subscribe failed".into());
    }
    if !state.channel.is_empty() {
        let view = json!({
            "$type": "social.colibri.beta.sync.defs#viewChannel",
            "channel": state.channel,
        });
        let _ = socket.send(WsMessage::Text(view.to_string().into()));
    }
    Ok(socket)
}

fn pump_session(
    socket: &mut WsSocket,
    state: &mut SyncSessionState,
    stop_flag: &AtomicBool,
    outbound_rx: &mpsc::Receiver<OutboundCmd>,
    my_did: &str,
    appview_url: &str,
    on_update: &Arc<dyn Fn(LiveSyncUpdate) + Send + Sync>,
) -> String {
    state.last_heartbeat = Instant::now();
    while !stop_flag.load(Ordering::Relaxed) {
        if state.last_heartbeat.elapsed() >= WS_HEARTBEAT_INTERVAL {
            let hb = json!({ "$type": "social.colibri.beta.sync.defs#heartbeat" });
            if socket.send(WsMessage::Text(hb.to_string().into())).is_err() {
                return "heartbeat failed".into();
            }
            state.last_heartbeat = Instant::now();
        }

        while let Ok(cmd) = outbound_rx.try_recv() {
            for frame in state.encode_outbound_cmd(cmd) {
                if socket.send(WsMessage::Text(frame.into())).is_err() {
                    return "outbound send failed".into();
                }
            }
        }

        match socket.read() {
            Ok(WsMessage::Text(text)) => {
                if let Some(ev) = parse_sync_frame(text.as_str(), my_did, appview_url) {
                    on_update(ev);
                }
            }
            Ok(WsMessage::Ping(payload)) => {
                let _ = socket.send(WsMessage::Pong(payload));
            }
            Ok(WsMessage::Close(_)) => return "closed".into(),
            Ok(_) => {}
            Err(tungstenite::Error::Io(ref err))
                if err.kind() == std::io::ErrorKind::WouldBlock
                    || err.kind() == std::io::ErrorKind::TimedOut => {}
            Err(err) => return err.to_string(),
        }
    }
    "closed".into()
}

fn wait_for_retry(stop_flag: &AtomicBool, wake_flag: &AtomicBool, backoff_ms: &mut u64) -> bool {
    if sleep_with_stop_or_wake(stop_flag, wake_flag, Duration::from_millis(*backoff_ms)) {
        return true;
    }
    if wake_flag.swap(false, Ordering::AcqRel) {
        *backoff_ms = WS_BACKOFF_INITIAL_MS;
    } else {
        *backoff_ms = (*backoff_ms).saturating_mul(2).min(WS_BACKOFF_MAX_MS);
    }
    false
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
        let ws_base_url =
            format!("{scheme}://{host}{port}/xrpc/social.colibri.beta.sync.subscribeEvents");

        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop_flag);
        let wake_flag = Arc::new(AtomicBool::new(false));
        let wake_thread = Arc::clone(&wake_flag);
        let (outbound_tx, outbound_rx) = mpsc::channel::<OutboundCmd>();

        let join_handle = std::thread::Builder::new()
            .name("colibri-live-sync".into())
            .spawn(move || {
                let mut state = SyncSessionState {
                    communities,
                    channel: channel_space,
                    last_heartbeat: Instant::now(),
                };
                let mut backoff_ms = WS_BACKOFF_INITIAL_MS;
                while !stop_thread.load(Ordering::Relaxed) {
                    if wake_thread.swap(false, Ordering::AcqRel) {
                        backoff_ms = WS_BACKOFF_INITIAL_MS;
                    }
                    let mut socket = match open_session(&ws_base_url, &token_provider, &state) {
                        Ok(ws) => ws,
                        Err(reason) => {
                            let is_invalid_grant = reason.contains("invalid_grant");
                            on_update(LiveSyncUpdate::Disconnected(reason));
                            if is_invalid_grant {
                                break;
                            }
                            if wait_for_retry(&stop_thread, &wake_thread, &mut backoff_ms) {
                                break;
                            }
                            continue;
                        }
                    };

                    backoff_ms = WS_BACKOFF_INITIAL_MS;
                    on_update(LiveSyncUpdate::Connected);

                    let disconnect_reason = pump_session(
                        &mut socket,
                        &mut state,
                        &stop_thread,
                        &outbound_rx,
                        &my_did,
                        &appview_url,
                        &on_update,
                    );
                    let _ = socket.close(None);
                    on_update(LiveSyncUpdate::Disconnected(disconnect_reason));
                    if stop_thread.load(Ordering::Relaxed) {
                        break;
                    }
                    // Retry once immediately after a previously healthy connection drops;
                    // if that reconnect fails, the top of the loop applies exponential backoff.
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

