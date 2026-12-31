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
#[allow(deprecated)]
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

fn is_safe_identifier_segment(s: &str) -> bool {
    !s.is_empty()
        && !s.contains('/')
        && !s.contains('?')
        && !s.contains('#')
        && !s.contains('@')
        && !s.contains("..")
        && !s.chars().any(char::is_whitespace)
}

/// Resolve a handle or DID to its DID using `.well-known/atproto-did`, Bluesky public API,
/// and Cloudflare DNS-over-HTTPS TXT fallback.
pub fn resolve_handle_to_did(http: &Client, input: &str) -> Result<String, AtprotoError> {
    let normalized = normalize_handle(input);
    if normalized.is_empty() {
        return Err(AtprotoError::Identity("handle cannot be empty".into()));
    }
    if !is_safe_identifier_segment(&normalized) {
        return Err(AtprotoError::Identity(format!(
            "invalid handle or DID '{normalized}'"
        )));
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
    if !is_safe_identifier_segment(did) {
        return Err(AtprotoError::Identity(format!("invalid DID: {did}")));
    }
    let url = if let Some(plc_id) = did.strip_prefix("did:plc:") {
        if plc_id.is_empty() {
            return Err(AtprotoError::Identity(format!("invalid DID: {did}")));
        }
        format!("https://plc.directory/{did}")
    } else if let Some(rest) = did.strip_prefix("did:web:") {
        if rest.is_empty() {
            return Err(AtprotoError::Identity(format!("invalid DID: {did}")));
        }
        let (raw_host, raw_path) = match rest.split_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (rest, None),
        };
        let host = raw_host.replace("%3A", ":").replace("%3a", ":");
        if !is_safe_identifier_segment(&host) {
            return Err(AtprotoError::Identity(format!("invalid did:web host: {did}")));
        }
        if let Some(path) = raw_path {
            if path.is_empty() || path.split(':').any(|seg| !is_safe_identifier_segment(seg)) {
                return Err(AtprotoError::Identity(format!("invalid did:web path: {did}")));
            }
            format!("https://{host}/{}/did.json", path.replace(':', "/"))
        } else {
            format!("https://{host}/.well-known/did.json")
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

/// Extract a compact local-timezone `HH:MM` label from an ISO timestamp for chat cards.
pub fn short_time_label(iso: &str) -> String {
    if let Some(secs) = parse_iso_unix_secs(iso) {
        let local = unix_secs_to_local(secs);
        return format!("{:02}:{:02}", local.hour, local.minute);
    }
    if let Some((_, time_part)) = iso.split_once('T') {
        let prefix: String = time_part.chars().take(5).collect();
        if prefix.chars().count() == 5 {
            return prefix;
        }
    }
    iso.to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalDateTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = year as i64 - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = month as u64;
    let d = day as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

#[cfg(not(unix))]
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = (if m <= 2 { y + 1 } else { y }) as i32;
    (year, m as u32, d as u32)
}

/// Parse an RFC 3339 / ISO-8601 timestamp (`Z`, fractional seconds, or `±HH:MM` offset) to UTC Unix seconds.
pub fn parse_iso_unix_secs(iso: &str) -> Option<i64> {
    let s = iso.trim();
    if s.len() < 19 {
        return None;
    }
    let bytes = s.as_bytes();
    if bytes.get(4) != Some(&b'-')
        || bytes.get(7) != Some(&b'-')
        || (bytes.get(10) != Some(&b'T') && bytes.get(10) != Some(&b' '))
        || bytes.get(13) != Some(&b':')
        || bytes.get(16) != Some(&b':')
    {
        return None;
    }
    let year: i32 = s[0..4].parse().ok()?;
    let month: u32 = s[5..7].parse().ok()?;
    let day: u32 = s[8..10].parse().ok()?;
    let hour: i64 = s[11..13].parse().ok()?;
    let minute: i64 = s[14..16].parse().ok()?;
    let second: i64 = s[17..19].parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }

    let mut rest = &s[19..];
    if let Some(after_dot) = rest.strip_prefix('.') {
        let digits = after_dot
            .bytes()
            .take_while(|b| b.is_ascii_digit())
            .count();
        rest = &after_dot[digits..];
    }

    let offset_secs: i64 = if rest.is_empty() || rest == "Z" || rest == "z" {
        0
    } else if let Some(sign) = rest.chars().next().filter(|c| *c == '+' || *c == '-') {
        let tz = &rest[1..];
        if !tz.is_ascii() {
            return None;
        }
        let (hh_str, mm_str) = if let Some((h, m)) = tz.split_once(':') {
            (h, m)
        } else if tz.len() == 4 {
            (&tz[0..2], &tz[2..4])
        } else if tz.len() == 2 {
            (tz, "00")
        } else {
            return None;
        };
        let tz_h: i64 = hh_str.parse().ok()?;
        let tz_m: i64 = mm_str.parse().ok()?;
        let mag = tz_h * 3600 + tz_m * 60;
        if sign == '+' { mag } else { -mag }
    } else {
        return None;
    };

    let days = days_from_civil(year, month, day);
    let local_secs = days * 86_400 + hour * 3600 + minute * 60 + second;
    Some(local_secs - offset_secs)
}

#[cfg(unix)]
pub fn unix_secs_to_local(unix_secs: i64) -> LocalDateTime {
    use std::ffi::{c_char, c_int, c_long};
    type TimeT = c_long;

    #[repr(C)]
    struct Tm {
        tm_sec: c_int,
        tm_min: c_int,
        tm_hour: c_int,
        tm_mday: c_int,
        tm_mon: c_int,
        tm_year: c_int,
        tm_wday: c_int,
        tm_yday: c_int,
        tm_isdst: c_int,
        tm_gmtoff: c_long,
        tm_zone: *const c_char,
    }

    extern "C" {
        fn localtime_r(timep: *const TimeT, result: *mut Tm) -> *mut Tm;
    }

    let mut out = Tm {
        tm_sec: 0,
        tm_min: 0,
        tm_hour: 0,
        tm_mday: 1,
        tm_mon: 0,
        tm_year: 70,
        tm_wday: 0,
        tm_yday: 0,
        tm_isdst: 0,
        tm_gmtoff: 0,
        tm_zone: std::ptr::null(),
    };
    #[allow(irrefutable_let_patterns)]
    let Ok(time_t) = TimeT::try_from(unix_secs) else {
        return LocalDateTime {
            year: 1970,
            month: 1,
            day: 1,
            hour: 0,
            minute: 0,
        };
    };
    let ptr = unsafe { localtime_r(&time_t, &mut out) };
    if ptr.is_null() {
        return LocalDateTime {
            year: 1970,
            month: 1,
            day: 1,
            hour: 0,
            minute: 0,
        };
    }
    LocalDateTime {
        year: out.tm_year + 1900,
        month: (out.tm_mon + 1).max(1) as u32,
        day: out.tm_mday.max(1) as u32,
        hour: out.tm_hour.clamp(0, 23) as u32,
        minute: out.tm_min.clamp(0, 59) as u32,
    }
}

#[cfg(not(unix))]
pub fn unix_secs_to_local(unix_secs: i64) -> LocalDateTime {
    let days = unix_secs.div_euclid(86_400);
    let sod = unix_secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    LocalDateTime {
        year,
        month,
        day,
        hour: (sod / 3600) as u32,
        minute: ((sod % 3600) / 60) as u32,
    }
}

fn month_abbrev(month: u32) -> &'static str {
    match month {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        12 => "Dec",
        _ => "",
    }
}

fn format_day_label(curr_local: LocalDateTime, now_local: LocalDateTime) -> String {
    let now_day = days_from_civil(now_local.year, now_local.month, now_local.day);
    let curr_day = days_from_civil(curr_local.year, curr_local.month, curr_local.day);
    if curr_day == now_day {
        "Today".to_string()
    } else if now_day - curr_day == 1 {
        "Yesterday".to_string()
    } else if curr_local.year == now_local.year {
        format!("{} {}", month_abbrev(curr_local.month), curr_local.day)
    } else {
        format!(
            "{} {}, {}",
            month_abbrev(curr_local.month),
            curr_local.day,
            curr_local.year
        )
    }
}

/// Determine a centered feed separator label between two consecutive messages using local date/time.
pub fn format_separator_between_local(
    prev_secs: i64,
    prev_local: LocalDateTime,
    curr_secs: i64,
    curr_local: LocalDateTime,
    now_local: LocalDateTime,
) -> Option<String> {
    if (prev_local.year, prev_local.month, prev_local.day)
        != (curr_local.year, curr_local.month, curr_local.day)
    {
        return Some(format_day_label(curr_local, now_local));
    }

    if curr_secs - prev_secs >= 7_200 {
        return Some(format!(
            "{}, {:02}:{:02}",
            format_day_label(curr_local, now_local),
            curr_local.hour,
            curr_local.minute
        ));
    }

    None
}

/// Compute a separator label between `prev_iso` and `curr_iso` in the device's local timezone.
pub fn message_separator_label(prev_iso: Option<&str>, curr_iso: &str) -> Option<String> {
    let prev_secs = parse_iso_unix_secs(prev_iso?)?;
    let curr_secs = parse_iso_unix_secs(curr_iso)?;
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs() as i64;
    let prev_local = unix_secs_to_local(prev_secs);
    let curr_local = unix_secs_to_local(curr_secs);
    let now_local = unix_secs_to_local(now_secs);
    format_separator_between_local(prev_secs, prev_local, curr_secs, curr_local, now_local)
}

pub(crate) fn urlencoded_component(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}
