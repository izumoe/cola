//! Pure-Rust image cache for profile avatars and Space icons (`webp`, `png`, `jpeg`, `gif`).
//!
//! Fetches remote avatar URLs off-lock on background threads, verifies magic bytes, persists
//! files atomically to `<cache_dir>/<sha256>.<ext>` when configured, and notifies subscribers
//! via a callback so both GPUI (`RenderImage`) and native shells (`local_path`) update together.

use crate::identity::build_http_client;
use reqwest::blocking::Client;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const MAX_CACHE_ENTRIES: usize = 512;
const MAX_MEDIA_BYTES: u64 = 8 * 1024 * 1024; // 8 MiB ceiling per avatar/icon/attachment

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaFormat {
    Png,
    Jpeg,
    Webp,
    Gif,
}

impl MediaFormat {
    pub const fn extension(self) -> &'static str {
        match self {
            MediaFormat::Png => "png",
            MediaFormat::Jpeg => "jpg",
            MediaFormat::Webp => "webp",
            MediaFormat::Gif => "gif",
        }
    }
}

/// Sniff image format from magic bytes first, falling back to the HTTP `Content-Type` header.
pub fn detect_media_format(bytes: &[u8], content_type: Option<&str>) -> Option<MediaFormat> {
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(MediaFormat::Webp);
    }
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        return Some(MediaFormat::Png);
    }
    if bytes.len() >= 3 && &bytes[0..3] == b"\xFF\xD8\xFF" {
        return Some(MediaFormat::Jpeg);
    }
    if bytes.len() >= 6 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        return Some(MediaFormat::Gif);
    }
    if let Some(ct) = content_type {
        let lower = ct.to_ascii_lowercase();
        if lower.contains("image/webp") {
            return Some(MediaFormat::Webp);
        }
        if lower.contains("image/png") {
            return Some(MediaFormat::Png);
        }
        if lower.contains("image/jpeg") || lower.contains("image/jpg") {
            return Some(MediaFormat::Jpeg);
        }
        if lower.contains("image/gif") {
            return Some(MediaFormat::Gif);
        }
    }
    None
}

#[derive(Debug, Clone)]
pub struct CachedMedia {
    pub bytes: Arc<[u8]>,
    pub format: MediaFormat,
    pub local_path: Option<PathBuf>,
}

struct MediaCacheInner {
    cache_dir: Option<PathBuf>,
    entries: HashMap<String, CachedMedia>,
    in_flight: HashSet<String>,
    http: Option<Client>,
}

/// Thread-safe memory + optional disk cache for avatars and Space icons.
pub struct MediaCache {
    inner: Mutex<MediaCacheInner>,
}

impl Default for MediaCache {
    fn default() -> Self {
        Self::new()
    }
}

impl MediaCache {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(MediaCacheInner {
                cache_dir: None,
                entries: HashMap::new(),
                in_flight: HashSet::new(),
                http: None,
            }),
        }
    }

    fn lock_inner(&self) -> std::sync::MutexGuard<'_, MediaCacheInner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Enable atomic on-disk caching inside `dir` (created if missing).
    pub fn set_cache_dir(&self, dir: PathBuf) {
        let _ = fs::create_dir_all(&dir);
        self.lock_inner().cache_dir = Some(dir);
    }

    /// Retrieve cached media from memory or disk cache without issuing network I/O.
    pub fn get(&self, url: &str) -> Option<CachedMedia> {
        let cache_dir = {
            let guard = self.lock_inner();
            if let Some(hit) = guard.entries.get(url) {
                return Some(hit.clone());
            }
            guard.cache_dir.clone()
        };

        if let Some(dir) = cache_dir {
            if let Some(disk_hit) = load_from_disk(&dir, url) {
                let mut guard = self.lock_inner();
                insert_bounded(&mut guard.entries, url.to_string(), disk_hit.clone());
                return Some(disk_hit);
            }
        }
        None
    }

    /// Return the local disk path for `url` if already cached on disk (or loadable into memory).
    pub fn local_path_for(&self, url: &str) -> Option<String> {
        let cache_dir = {
            let guard = self.lock_inner();
            if let Some(hit) = guard.entries.get(url) {
                return hit
                    .local_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned());
            }
            guard.cache_dir.clone()
        };
        let dir = cache_dir?;
        let (path, _) = find_on_disk(&dir, url)?;
        Some(path.to_string_lossy().into_owned())
    }

    /// Start fetching `url` in the background if not already cached or in flight.
    ///
    /// Calls `on_loaded` after caching completes (or immediately if loaded from disk).
    pub fn fetch_if_needed(self: &Arc<Self>, url: String, on_loaded: Arc<dyn Fn() + Send + Sync>) {
        if !url.starts_with("https://") && !url.starts_with("http://") {
            return;
        }

        let (cache_dir, client) = {
            let mut guard = self.lock_inner();
            if guard.entries.contains_key(&url) || guard.in_flight.contains(&url) {
                return;
            }
            if let Some(dir) = guard.cache_dir.clone() {
                if let Some(disk_hit) = load_from_disk(&dir, &url) {
                    insert_bounded(&mut guard.entries, url, disk_hit);
                    drop(guard);
                    on_loaded();
                    return;
                }
            }
            guard.in_flight.insert(url.clone());
            if guard.http.is_none() {
                guard.http = build_http_client().ok();
            }
            (guard.cache_dir.clone(), guard.http.clone())
        };

        let cache = Arc::clone(self);
        let url_for_thread = url.clone();
        let spawn_result = thread::Builder::new()
            .name("colibri-media-fetch".into())
            .spawn(move || {
                let fetched = client
                    .as_ref()
                    .and_then(|http| download_and_store(http, &url_for_thread, cache_dir.as_deref()));

                let mut loaded = false;
                {
                    let mut guard = cache.lock_inner();
                    guard.in_flight.remove(&url_for_thread);
                    if let Some(media) = fetched {
                        insert_bounded(&mut guard.entries, url_for_thread, media);
                        loaded = true;
                    }
                }
                if loaded {
                    on_loaded();
                }
            });

        if spawn_result.is_err() {
            self.lock_inner().in_flight.remove(&url);
        }
    }

    /// Trigger fetches for `urls` and wait up to `timeout` until none remain in-flight.
    pub fn prefetch_urls_blocking(self: &Arc<Self>, urls: &[String], timeout: Duration) {
        let noop: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        let mut unique: Vec<String> = Vec::new();
        let mut seen = HashSet::new();
        for u in urls {
            let trimmed = u.trim();
            if (trimmed.starts_with("https://") || trimmed.starts_with("http://"))
                && seen.insert(trimmed.to_string())
            {
                unique.push(trimmed.to_string());
                self.fetch_if_needed(trimmed.to_string(), Arc::clone(&noop));
            }
        }

        if unique.is_empty() {
            return;
        }

        let deadline = Instant::now() + timeout;
        loop {
            let still_running = {
                let guard = self.lock_inner();
                unique.iter().any(|u| guard.in_flight.contains(u))
            };
            if !still_running || Instant::now() >= deadline {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    /// Read a local image file, verify magic bytes and size limit, and insert it directly into
    /// memory (for optimistic composer attachments and local avatar previews).
    pub fn insert_local_file(&self, key: String, path: &Path) -> Option<CachedMedia> {
        let meta = fs::metadata(path).ok()?;
        if meta.len() == 0 || meta.len() > MAX_MEDIA_BYTES {
            return None;
        }
        let raw = fs::read(path).ok()?;
        let format = detect_media_format(&raw, None)?;
        let media = CachedMedia {
            bytes: Arc::from(raw.into_boxed_slice()),
            format,
            local_path: Some(path.to_path_buf()),
        };
        let mut guard = self.lock_inner();
        insert_bounded(&mut guard.entries, key, media.clone());
        Some(media)
    }
}

/// Pure-Rust image dimension reader supporting PNG, GIF, WebP (VP8/VP8L/VP8X), and JPEG (SOF).
pub fn read_image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    // PNG: 8-byte signature + length(4) + "IHDR"(4) + width(4 BE) + height(4 BE)
    if bytes.len() >= 24 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" && &bytes[12..16] == b"IHDR" {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        return (w > 0 && h > 0).then_some((w, h));
    }

    // GIF: "GIF87a"/"GIF89a" + width(2 LE) + height(2 LE)
    if bytes.len() >= 10 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        let w = u16::from_le_bytes([bytes[6], bytes[7]]) as u32;
        let h = u16::from_le_bytes([bytes[8], bytes[9]]) as u32;
        return (w > 0 && h > 0).then_some((w, h));
    }

    // WebP: "RIFF" + size(4) + "WEBP" + chunk fourcc(4) + chunk size(4) + payload
    if bytes.len() >= 30 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        let chunk = &bytes[12..16];
        if chunk == b"VP8X" && bytes.len() >= 30 {
            let w = 1 + (bytes[24] as u32 | ((bytes[25] as u32) << 8) | ((bytes[26] as u32) << 16));
            let h = 1 + (bytes[27] as u32 | ((bytes[28] as u32) << 8) | ((bytes[29] as u32) << 16));
            return (w > 0 && h > 0).then_some((w, h));
        }
        if chunk == b"VP8L" && bytes.len() >= 25 && bytes[20] == 0x2F {
            let b0 = bytes[21] as u32;
            let b1 = bytes[22] as u32;
            let b2 = bytes[23] as u32;
            let b3 = bytes[24] as u32;
            let w = 1 + (b0 | ((b1 & 0x3F) << 8));
            let h = 1 + (((b1 >> 6) | (b2 << 2) | ((b3 & 0x0F) << 10)) & 0x3FFF);
            return (w > 0 && h > 0).then_some((w, h));
        }
        if chunk == b"VP8 " && bytes.len() >= 30 {
            // Frame tag is 3 bytes at [20..23], start code 0x9D 0x01 0x2A at [23..26]
            if bytes[23] == 0x9D && bytes[24] == 0x01 && bytes[25] == 0x2A {
                let w = (u16::from_le_bytes([bytes[26], bytes[27]]) & 0x3FFF) as u32;
                let h = (u16::from_le_bytes([bytes[28], bytes[29]]) & 0x3FFF) as u32;
                return (w > 0 && h > 0).then_some((w, h));
            }
        }
        return None;
    }

    // JPEG: SOI (FF D8), walk markers until SOF0..SOF3/SOF5..SOF7/SOF9..SOF11/SOF13..SOF15
    if bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        let mut i = 2usize;
        while i + 3 < bytes.len() {
            if bytes[i] != 0xFF {
                i += 1;
                continue;
            }
            while i < bytes.len() && bytes[i] == 0xFF {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            let marker = bytes[i];
            i += 1;
            if marker == 0xD8 || marker == 0xD9 || marker == 0x01 || (0xD0..=0xD7).contains(&marker)
            {
                continue;
            }
            if i + 2 > bytes.len() {
                break;
            }
            let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
            if seg_len < 2 || i + seg_len > bytes.len() {
                break;
            }
            let is_sof = matches!(
                marker,
                0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
            );
            if is_sof && seg_len >= 7 && i + 7 <= bytes.len() {
                let h = u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]) as u32;
                let w = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
                return (w > 0 && h > 0).then_some((w, h));
            }
            i += seg_len;
        }
    }

    None
}

fn insert_bounded(map: &mut HashMap<String, CachedMedia>, key: String, val: CachedMedia) {
    if map.len() >= MAX_CACHE_ENTRIES && !map.contains_key(&key) {
        if let Some(evict_key) = map.keys().next().cloned() {
            map.remove(&evict_key);
        }
    }
    map.insert(key, val);
}

fn url_hash_hex(url: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(url.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn find_on_disk(dir: &Path, url: &str) -> Option<(PathBuf, MediaFormat)> {
    let hash = url_hash_hex(url);
    for fmt in [
        MediaFormat::Webp,
        MediaFormat::Png,
        MediaFormat::Jpeg,
        MediaFormat::Gif,
    ] {
        let candidate = dir.join(format!("{hash}.{}", fmt.extension()));
        if candidate.is_file() {
            return Some((candidate, fmt));
        }
    }
    None
}

fn load_from_disk(dir: &Path, url: &str) -> Option<CachedMedia> {
    let (path, fmt) = find_on_disk(dir, url)?;
    let raw = fs::read(&path).ok()?;
    let verified = detect_media_format(&raw, None).unwrap_or(fmt);
    Some(CachedMedia {
        bytes: Arc::from(raw.into_boxed_slice()),
        format: verified,
        local_path: Some(path),
    })
}

fn download_and_store(http: &Client, url: &str, cache_dir: Option<&Path>) -> Option<CachedMedia> {
    let resp = http.get(url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    let mut raw = Vec::new();
    resp.take(MAX_MEDIA_BYTES + 1).read_to_end(&mut raw).ok()?;
    if raw.is_empty() || raw.len() as u64 > MAX_MEDIA_BYTES {
        return None;
    }
    let format = detect_media_format(&raw, content_type.as_deref())?;

    let local_path = cache_dir.and_then(|dir| {
        let _ = fs::create_dir_all(dir);
        let hash = url_hash_hex(url);
        let dest = dir.join(format!("{hash}.{}", format.extension()));
        let tmp = dir.join(format!("{hash}.{}.tmp", format.extension()));
        if fs::write(&tmp, &raw).is_ok() && fs::rename(&tmp, &dest).is_ok() {
            Some(dest)
        } else {
            let _ = fs::remove_file(&tmp);
            None
        }
    });

    Some(CachedMedia {
        bytes: Arc::from(raw.into_boxed_slice()),
        format,
        local_path,
    })
}
