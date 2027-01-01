//! Pure-Rust image cache for profile avatars and Space icons (`webp`, `png`, `jpeg`, `gif`).
//!
//! Fetches remote avatar URLs off-lock on background threads, verifies magic bytes, persists
//! files atomically to `<cache_dir>/<sha256>.<ext>` when configured, and notifies subscribers
//! via a callback so both GPUI (`RenderImage`) and native shells (`local_path`) update together.

use crate::identity::build_http_client;
use reqwest::blocking::Client;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

const MAX_CACHE_ENTRIES: usize = 8 * 1024;
const MAX_CACHE_BYTES: usize = 96 * 1024 * 1024; // 96 MiB ceiling across memory cache
const MAX_MEDIA_BYTES: u64 = 8 * 1024 * 1024; // 8 MiB ceiling per avatar/icon/attachment
const PREFETCH_MAX_WORKERS: usize = 4;
const FETCH_MAX_WORKERS: usize = 6;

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
    order: VecDeque<String>,
    total_bytes: usize,
    in_flight: HashSet<String>,
    pending_fetches: VecDeque<(String, Arc<dyn Fn() + Send + Sync>)>,
    active_workers: usize,
    http: Option<Client>,
}

/// Thread-safe memory + optional disk cache for avatars and Space icons.
pub struct MediaCache {
    inner: Mutex<MediaCacheInner>,
    disk_index: RwLock<HashMap<String, Option<PathBuf>>>,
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
                order: VecDeque::new(),
                total_bytes: 0,
                in_flight: HashSet::new(),
                pending_fetches: VecDeque::new(),
                active_workers: 0,
                http: None,
            }),
            disk_index: RwLock::new(HashMap::new()),
        }
    }

    fn lock_inner(&self) -> std::sync::MutexGuard<'_, MediaCacheInner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn update_disk_index(&self, url: String, path: Option<PathBuf>) {
        self.disk_index
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(url, path);
    }

    /// Enable atomic on-disk caching inside `dir` (created if missing).
    pub fn set_cache_dir(&self, dir: PathBuf) {
        let _ = fs::create_dir_all(&dir);
        self.lock_inner().cache_dir = Some(dir);
        self.disk_index
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    /// Clear in-memory cache entries and the cached disk path index.
    pub fn clear(&self) {
        {
            let mut guard = self.lock_inner();
            guard.entries.clear();
            guard.order.clear();
            guard.total_bytes = 0;
        }
        self.disk_index
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    /// Retrieve cached media from memory or disk cache without issuing network I/O.
    pub fn get(&self, url: &str) -> Option<CachedMedia> {
        let cache_dir = {
            let mut guard = self.lock_inner();
            if let Some(hit) = guard.entries.get(url).cloned() {
                touch_lru(&mut guard.order, url);
                return Some(hit);
            }
            guard.cache_dir.clone()
        };

        if let Some(dir) = cache_dir {
            if let Some(disk_hit) = load_from_disk(&dir, url) {
                let disk_path = disk_hit.local_path.clone();
                {
                    let mut guard = self.lock_inner();
                    insert_bounded(&mut guard, url.to_string(), disk_hit.clone());
                }
                self.update_disk_index(url.to_string(), disk_path);
                return Some(disk_hit);
            }
        }
        None
    }

    /// Return the local disk path for `url` if already cached on disk (or loadable into memory).
    pub fn local_path_for(&self, url: &str) -> Option<String> {
        if let Some(cached) = self
            .disk_index
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(url)
        {
            return cached.as_ref().map(|p| p.to_string_lossy().into_owned());
        }

        let (mem_path, cache_dir) = {
            let guard = self.lock_inner();
            let mem_path = guard
                .entries
                .get(url)
                .and_then(|hit| hit.local_path.clone());
            (mem_path, guard.cache_dir.clone())
        };
        if let Some(path) = mem_path {
            self.update_disk_index(url.to_string(), Some(path.clone()));
            return Some(path.to_string_lossy().into_owned());
        }
        let dir = cache_dir?;
        let found = find_on_disk(&dir, url).map(|(path, _)| path);
        self.update_disk_index(url.to_string(), found.clone());
        found.map(|p| p.to_string_lossy().into_owned())
    }

    /// Start fetching `url` in the background if not already cached or in flight.
    ///
    /// Calls `on_loaded` after caching completes (or immediately if loaded from disk).
    pub fn fetch_if_needed(self: &Arc<Self>, url: String, on_loaded: Arc<dyn Fn() + Send + Sync>) {
        if !url.starts_with("https://") && !url.starts_with("http://") {
            return;
        }

        let (should_spawn_worker, disk_loaded_path) = {
            let mut guard = self.lock_inner();
            if guard.entries.contains_key(&url) {
                touch_lru(&mut guard.order, &url);
                return;
            }
            if guard.in_flight.contains(&url) {
                return;
            }
            if let Some(dir) = guard.cache_dir.clone() {
                if let Some(disk_hit) = load_from_disk(&dir, &url) {
                    let disk_path = disk_hit.local_path.clone();
                    insert_bounded(&mut guard, url.clone(), disk_hit);
                    (false, Some(disk_path))
                } else {
                    guard.in_flight.insert(url.clone());
                    if guard.http.is_none() {
                        guard.http = build_http_client().ok();
                    }
                    guard
                        .pending_fetches
                        .push_back((url.clone(), Arc::clone(&on_loaded)));
                    let spawn = guard.active_workers < FETCH_MAX_WORKERS;
                    if spawn {
                        guard.active_workers += 1;
                    }
                    (spawn, None)
                }
            } else {
                guard.in_flight.insert(url.clone());
                if guard.http.is_none() {
                    guard.http = build_http_client().ok();
                }
                guard
                    .pending_fetches
                    .push_back((url.clone(), Arc::clone(&on_loaded)));
                let spawn = guard.active_workers < FETCH_MAX_WORKERS;
                if spawn {
                    guard.active_workers += 1;
                }
                (spawn, None)
            }
        };

        if let Some(disk_path) = disk_loaded_path {
            self.update_disk_index(url, disk_path);
            on_loaded();
            return;
        }

        if !should_spawn_worker {
            return;
        }

        let cache = Arc::clone(self);
        let spawn_result = thread::Builder::new()
            .name("colibri-media-fetch".into())
            .spawn(move || loop {
                let next = {
                    let mut guard = cache.lock_inner();
                    match guard.pending_fetches.pop_front() {
                        Some((next_url, cb)) => {
                            let cache_dir = guard.cache_dir.clone();
                            let client = guard.http.clone();
                            Some((next_url, cb, cache_dir, client))
                        }
                        None => {
                            guard.active_workers = guard.active_workers.saturating_sub(1);
                            None
                        }
                    }
                };
                let Some((url_for_task, on_loaded, cache_dir, client)) = next else {
                    break;
                };

                let fetched = client
                    .as_ref()
                    .and_then(|http| download_and_store(http, &url_for_task, cache_dir.as_deref()));

                let mut disk_path_update = None;
                let mut loaded = false;
                {
                    let mut guard = cache.lock_inner();
                    guard.in_flight.remove(&url_for_task);
                    if let Some(media) = fetched {
                        disk_path_update = Some(media.local_path.clone());
                        insert_bounded(&mut guard, url_for_task.clone(), media);
                        loaded = true;
                    }
                }
                if let Some(path_opt) = disk_path_update {
                    cache.update_disk_index(url_for_task, path_opt);
                }
                if loaded {
                    on_loaded();
                }
            });

        if spawn_result.is_err() {
            let mut guard = self.lock_inner();
            guard.active_workers = guard.active_workers.saturating_sub(1);
            if guard.active_workers == 0 {
                if let Some(pos) = guard.pending_fetches.iter().position(|(u, _)| u == &url) {
                    guard.pending_fetches.remove(pos);
                    guard.in_flight.remove(&url);
                }
            }
        }
    }

    /// Trigger fetches for `urls` using a bounded worker pool and wait up to `timeout`.
    pub fn prefetch_urls_blocking(self: &Arc<Self>, urls: &[String], timeout: Duration) {
        let mut unique: Vec<String> = Vec::new();
        let mut seen = HashSet::new();
        for u in urls {
            let trimmed = u.trim();
            if (trimmed.starts_with("https://") || trimmed.starts_with("http://"))
                && seen.insert(trimmed.to_string())
            {
                unique.push(trimmed.to_string());
            }
        }

        if unique.is_empty() {
            return;
        }

        let (cache_dir, client) = {
            let mut guard = self.lock_inner();
            if guard.http.is_none() {
                guard.http = build_http_client().ok();
            }
            (guard.cache_dir.clone(), guard.http.clone())
        };

        let mut to_fetch = VecDeque::new();
        let mut wait_urls = Vec::new();

        for url in unique {
            let already_mem = {
                let mut guard = self.lock_inner();
                if guard.entries.contains_key(&url) {
                    touch_lru(&mut guard.order, &url);
                    true
                } else {
                    false
                }
            };
            if already_mem {
                continue;
            }
            if let Some(dir) = cache_dir.as_deref() {
                if let Some(disk_hit) = load_from_disk(dir, &url) {
                    let disk_path = disk_hit.local_path.clone();
                    {
                        let mut guard = self.lock_inner();
                        insert_bounded(&mut guard, url.clone(), disk_hit);
                    }
                    self.update_disk_index(url, disk_path);
                    continue;
                }
            }
            let guard = self.lock_inner();
            if guard.entries.contains_key(&url) {
                continue;
            }
            if guard.in_flight.contains(&url) {
                wait_urls.push(url);
                continue;
            }
            drop(guard);
            to_fetch.push_back(url.clone());
            wait_urls.push(url);
        }

        let deadline = Instant::now() + timeout;
        let mut handles = Vec::new();
        if !to_fetch.is_empty() {
            let worker_count = to_fetch.len().min(PREFETCH_MAX_WORKERS);
            let queue = Arc::new(Mutex::new(to_fetch));
            for _ in 0..worker_count {
                let cache = Arc::clone(self);
                let queue = Arc::clone(&queue);
                let cache_dir = cache_dir.clone();
                let client = client.clone();
                if let Ok(handle) = thread::Builder::new()
                    .name("colibri-media-prefetch".into())
                    .spawn(move || loop {
                        if Instant::now() >= deadline {
                            break;
                        }
                        let next_url = queue.lock().unwrap_or_else(|e| e.into_inner()).pop_front();
                        let Some(url) = next_url else {
                            break;
                        };
                        let should_download = {
                            let mut guard = cache.lock_inner();
                            if guard.entries.contains_key(&url) || guard.in_flight.contains(&url) {
                                false
                            } else {
                                guard.in_flight.insert(url.clone());
                                true
                            }
                        };
                        if !should_download {
                            continue;
                        }
                        let fetched = client
                            .as_ref()
                            .and_then(|http| download_and_store(http, &url, cache_dir.as_deref()));
                        let mut disk_path_update = None;
                        {
                            let mut guard = cache.lock_inner();
                            guard.in_flight.remove(&url);
                            if let Some(media) = fetched {
                                disk_path_update = Some(media.local_path.clone());
                                insert_bounded(&mut guard, url.clone(), media);
                            }
                        }
                        if let Some(path_opt) = disk_path_update {
                            cache.update_disk_index(url, path_opt);
                        }
                    })
                {
                    handles.push(handle);
                }
            }
        }

        if handles.is_empty() && wait_urls.is_empty() {
            return;
        }

        loop {
            let workers_running = handles.iter().any(|h| !h.is_finished());
            let still_running = {
                let guard = self.lock_inner();
                wait_urls.iter().any(|u| guard.in_flight.contains(u))
            };
            if (!workers_running && !still_running) || Instant::now() >= deadline {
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
        {
            let mut guard = self.lock_inner();
            insert_bounded(&mut guard, key.clone(), media.clone());
        }
        self.update_disk_index(key, Some(path.to_path_buf()));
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

fn touch_lru(order: &mut VecDeque<String>, key: &str) {
    if let Some(pos) = order.iter().position(|k| k == key) {
        if pos + 1 != order.len() {
            if let Some(k) = order.remove(pos) {
                order.push_back(k);
            }
        }
    }
}

fn insert_bounded(inner: &mut MediaCacheInner, key: String, val: CachedMedia) {
    let new_bytes = val.bytes.len();
    if let Some(prev) = inner.entries.insert(key.clone(), val) {
        inner.total_bytes = inner.total_bytes.saturating_sub(prev.bytes.len());
        if let Some(pos) = inner.order.iter().position(|k| k == &key) {
            inner.order.remove(pos);
        }
    }
    inner.total_bytes = inner.total_bytes.saturating_add(new_bytes);
    inner.order.push_back(key);

    while inner.entries.len() > MAX_CACHE_ENTRIES
        || (inner.total_bytes > MAX_CACHE_BYTES && inner.entries.len() > 1)
    {
        let Some(evict_key) = inner.order.pop_front() else {
            break;
        };
        if let Some(evicted) = inner.entries.remove(&evict_key) {
            inner.total_bytes = inner.total_bytes.saturating_sub(evicted.bytes.len());
        }
    }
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
