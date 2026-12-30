//! ATProto identity resolution, TLS provider setup, TID generation, and timestamp helpers.

use reqwest::blocking::Client;
use serde::Deserialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use thiserror::Error;
use url::Url;

static TLS_INIT: OnceLock<()> = OnceLock::new();
static TID_COUNTER: AtomicU64 = AtomicU64::new(0);

const BASE32_SORTABLE: &[u8; 32] = b"234567abcdefghijklmnopqrstuvwxyz";

const AVATAR_PALETTE: &[u32] = &[
    0x5865F2, 0x57F287, 0xEB459E, 0xFEE75C, 0x3BA55C, 0xED4245, 0x9B59B6, 0x1ABC9C,
];

#[derive(Debug, Error)]
pub enum AtprotoError {
    #[error("network error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("invalid URL: {0}")]
    Url(String),
    #[error("identity resolution failed: {0}")]
    Identity(String),
    #[error("OAuth error: {0}")]
    OAuth(String),
    #[error("server error ({status}): {error} — {message}")]
    Xrpc {
        status: u16,
        error: String,
        message: String,
    },
    #[error("JSON decode error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("crypto error: {0}")]
    Crypto(String),
    #[error("websocket error: {0}")]
    WebSocket(String),
    #[error("auth expired or missing: {0}")]
    Auth(String),
}

/// Resolved ATProto identity containing DID, canonical handle, and PDS base URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedIdentity {
    pub did: String,
    pub handle: String,
    pub pds_url: String,
}

/// Install the `ring` crypto provider for `rustls 0.23` once per process.
pub fn install_tls_provider() {
    TLS_INIT.get_or_init(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

/// Build a blocking `reqwest::Client` preconfigured with bundled Mozilla WebPKI roots.
pub fn build_http_client() -> Result<Client, AtprotoError> {
    install_tls_provider();
    Ok(Client::builder()
        .timeout(Duration::from_secs(20))
        .connect_timeout(Duration::from_secs(10))
        .user_agent("colibri-mobile/0.1.0")
        .build()?)
}

/// Normalize a user-entered ATProto handle (`@Alice.Bsky.Social ` -> `alice.bsky.social`).
pub fn normalize_handle(input: &str) -> String {
    input
        .trim()
        .trim_start_matches('@')
        .trim_end_matches('.')
        .to_lowercase()
}

/// Convert an AppView URL (e.g. `https://api.colibri.social`) into its `did:web:*` DID.
pub fn appview_did_from_url(appview_url: &str) -> Result<String, AtprotoError> {
    let parsed = Url::parse(appview_url.trim())
        .map_err(|e| AtprotoError::Url(format!("invalid AppView URL '{appview_url}': {e}")))?;
    let host = parsed
        .host_str()
        .ok_or_else(|| AtprotoError::Url(format!("AppView URL missing host: {appview_url}")))?;
    let authority = match parsed.port() {
        Some(port) => format!("{host}%3A{port}"),
        None => host.to_string(),
    };
    Ok(format!("did:web:{authority}"))
}

/// Stable accent color derived from a DID or handle.
pub fn color_from_did(seed: &str) -> u32 {
    let mut hash: u64 = 5381;
    for b in seed.bytes() {
        hash = hash.wrapping_mul(33).wrapping_add(u64::from(b));
    }
    AVATAR_PALETTE[(hash as usize) % AVATAR_PALETTE.len()]
}

/// Resolve a handle or DID to its DID using `.well-known/atproto-did`, Bluesky public API,
/// and Cloudflare DNS-over-HTTPS TXT fallback.
pub fn resolve_handle_to_did(http: &Client, input: &str) -> Result<String, AtprotoError> {
    let normalized = normalize_handle(input);
    if normalized.is_empty() {
        return Err(AtprotoError::Identity("handle cannot be empty".into()));
    }
    if normalized.starts_with("did:") {
        return Ok(normalized);
    }

    // 1. HTTPS well-known lookup (authoritative for self-hosted handles)
    let well_known = format!("https://{normalized}/.well-known/atproto-did");
    if let Ok(resp) = http.get(&well_known).send() {
        if resp.status().is_success() {
            if let Ok(text) = resp.text() {
                let candidate = text.trim();
                if candidate.starts_with("did:") && !candidate.contains(char::is_whitespace) {
                    return Ok(candidate.to_string());
                }
            }
        }
    }

    // 2. Public ATProto handle resolution endpoint
    let resolve_url = format!(
        "https://public.api.bsky.app/xrpc/com.atproto.identity.resolveHandle?handle={}",
        urlencoded_component(&normalized)
    );
    if let Ok(resp) = http.get(&resolve_url).send() {
        if resp.status().is_success() {
            #[derive(Deserialize)]
            struct ResolveResp {
                did: String,
            }
            if let Ok(body) = resp.json::<ResolveResp>() {
                if body.did.starts_with("did:") {
                    return Ok(body.did);
                }
            }
        }
    }

    // 3. Cloudflare DoH TXT lookup for `_atproto.<handle>`
    let doh_url = format!(
        "https://cloudflare-dns.com/dns-query?name=_atproto.{}&type=TXT",
        urlencoded_component(&normalized)
    );
    if let Ok(resp) = http
        .get(&doh_url)
        .header("accept", "application/dns-json")
        .send()
    {
        if resp.status().is_success() {
            #[derive(Deserialize)]
            struct DnsResp {
                #[serde(default, rename = "Answer")]
                answer: Vec<DnsAnswer>,
            }
            #[derive(Deserialize)]
            struct DnsAnswer {
                data: String,
            }
            if let Ok(body) = resp.json::<DnsResp>() {
                for ans in body.answer {
                    let cleaned = ans.data.trim().trim_matches('"');
                    if let Some(did) = cleaned.strip_prefix("did=") {
                        if did.starts_with("did:") {
                            return Ok(did.trim().to_string());
                        }
                    }
                }
            }
        }
    }

    Err(AtprotoError::Identity(format!(
        "could not resolve handle '{normalized}' to a DID"
    )))
}

#[derive(Debug, Clone, Deserialize)]
pub struct DidDocument {
    pub id: String,
    #[serde(default, rename = "alsoKnownAs")]
    pub also_known_as: Vec<String>,
    #[serde(default)]
    pub service: Vec<DidService>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DidService {
    pub id: String,
    #[serde(rename = "type")]
    pub service_type: String,
    #[serde(rename = "serviceEndpoint")]
    pub service_endpoint: String,
}

impl DidDocument {
    /// Extract the user's PDS service endpoint URL (trimmed of trailing slash).
    pub fn pds_endpoint(&self) -> Option<String> {
        self.service
            .iter()
            .find(|s| s.id == "#atproto_pds" || s.id.ends_with("#atproto_pds"))
            .or_else(|| {
                self.service
                    .iter()
                    .find(|s| s.service_type == "AtprotoPersonalDataServer")
            })
            .map(|s| s.service_endpoint.trim_end_matches('/').to_string())
    }

    /// Extract the primary handle from `alsoKnownAs` (`at://alice.bsky.social`).
    pub fn handle(&self) -> Option<String> {
        self.also_known_as
            .iter()
            .find_map(|aka| aka.strip_prefix("at://").map(|h| h.to_string()))
    }
}

/// Resolve a `did:plc:*` or `did:web:*` DID document.
pub fn resolve_did_document(http: &Client, did: &str) -> Result<DidDocument, AtprotoError> {
    let url = if did.starts_with("did:plc:") {
        format!("https://plc.directory/{did}")
    } else if let Some(rest) = did.strip_prefix("did:web:") {
        let decoded = rest.replace("%3A", ":").replace("%3a", ":");
        if let Some((host, path)) = decoded.split_once(':') {
            format!("https://{host}/{}/did.json", path.replace(':', "/"))
        } else {
            format!("https://{decoded}/.well-known/did.json")
        }
    } else {
        return Err(AtprotoError::Identity(format!(
            "unsupported DID method: {did}"
        )));
    };

    let resp = http.get(&url).send()?;
    if !resp.status().is_success() {
        return Err(AtprotoError::Identity(format!(
            "DID lookup failed ({}) for {did}",
            resp.status()
        )));
    }
    Ok(resp.json::<DidDocument>()?)
}

/// Resolve a handle or DID all the way to `{ did, handle, pds_url }`.
pub fn resolve_identity(http: &Client, identifier: &str) -> Result<ResolvedIdentity, AtprotoError> {
    let did = resolve_handle_to_did(http, identifier)?;
    let doc = resolve_did_document(http, &did)?;
    let pds_url = doc
        .pds_endpoint()
        .ok_or_else(|| AtprotoError::Identity(format!("DID document for {did} has no #atproto_pds")))?;
    let handle = doc.handle().unwrap_or_else(|| normalize_handle(identifier));
    Ok(ResolvedIdentity {
        did,
        handle,
        pds_url,
    })
}

/// Generate a valid 13-character base32-sortable ATProto TID (`micros << 10 | clock_id`).
pub fn generate_tid() -> String {
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros() as u64;
    let clock = TID_COUNTER.fetch_add(1, Ordering::Relaxed) & 0x3FF;
    let mut val = ((micros & 0x001F_FFFF_FFFF_FFFF) << 10) | clock;

    let mut chars = [b'2'; 13];
    for i in (0..13).rev() {
        chars[i] = BASE32_SORTABLE[(val & 0x1F) as usize];
        val >>= 5;
    }
    String::from_utf8(chars.to_vec()).expect("valid ASCII TID")
}

/// Pure-Rust RFC 3339 UTC timestamp string (`YYYY-MM-DDTHH:MM:SS.mmmZ`).
pub fn utc_now_iso() -> String {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = dur.as_secs();
    let millis = dur.subsec_millis();
    format_unix_iso(secs, millis)
}

/// Format Unix seconds + millis as RFC 3339 UTC (Howard Hinnant civil-from-days algorithm).
pub fn format_unix_iso(unix_secs: u64, millis: u32) -> String {
    let days = (unix_secs / 86_400) as i64;
    let sod = unix_secs % 86_400;
    let hour = sod / 3600;
    let minute = (sod % 3600) / 60;
    let second = sod % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

/// Extract a compact `HH:MM` label from an ISO timestamp for chat cards.
pub fn short_time_label(iso: &str) -> String {
    if let Some((_, time_part)) = iso.split_once('T') {
        if time_part.len() >= 5 {
            return time_part[..5].to_string();
        }
    }
    iso.to_string()
}

pub(crate) fn urlencoded_component(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}
