//! Headless GPUI screenshot capture & live ATProto snapshot exporter.
//!
//! Run with:
//! ```bash
//! COLIBRI_SCREENSHOT_DIR=/path/to/out \
//!   cargo test -p cola-gpui --test render_screenshots -- --ignored --nocapture
//! ```
//!
//! When `COLIBRI_TEMP_HANDLE` and `COLIBRI_TEMP_PASSWORD` are both set, the test signs into the
//! live ATProto PDS and Colibri AppView (never logging or persisting the password) and exports
//! snapshots + GPUI renders from that real account. Otherwise, it uses the Demo Space.

use cola_core::{InMemoryStore, DEFAULT_APPVIEW_URL};
use cola_gpui::ColaFeedView;
use cola_state::{CanvasIntent, ColaStore};
use cola_ui_models::{AttachmentKindModel, AuthStatus, HostEvent, SheetAction, ViewSnapshot};
use gpui::{px, size, AnyWindowHandle, AppContext, HeadlessAppContext};
use gpui_renderer_wgpu::{CosmicTextSystem, WgpuHeadlessRenderer};
use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const LOGICAL_WIDTH: f32 = 412.0;
const LOGICAL_HEIGHT: f32 = 915.0;
const SCALE_FACTOR: f32 = 2.0;
const EXPECTED_PX_WIDTH: u32 = (LOGICAL_WIDTH * SCALE_FACTOR) as u32;
const EXPECTED_PX_HEIGHT: u32 = (LOGICAL_HEIGHT * SCALE_FACTOR) as u32;

fn write_snapshot_json(snapshot: &ViewSnapshot, out_path: &Path) {
    let json = serde_json::to_string_pretty(snapshot).expect("serialize ViewSnapshot");
    fs::write(out_path, json).expect("write snapshot json");
    println!("wrote {}", out_path.display());
}

fn log_emoji_packs(label: &str, snapshot: &ViewSnapshot) {
    let summary: Vec<String> = snapshot
        .emoji_packs
        .iter()
        .map(|p| {
            let local_ready = p
                .emojis
                .iter()
                .filter(|e| e.image_local_path.is_some())
                .count();
            let icon_ready = if p.icon_local_path.is_some() { 1 } else { 0 };
            format!(
                "{}({:?}, {}/{} local, icon={})",
                p.name,
                p.kind,
                local_ready,
                p.emojis.len(),
                icon_ready
            )
        })
        .collect();
    println!(
        "{label} emoji_packs ({}): [{}]",
        snapshot.emoji_packs.len(),
        summary.join(", ")
    );
}

fn render_feed_png(store: Arc<ColaStore>, out_path: &Path) -> Result<(), String> {
    let text_system = Arc::new(CosmicTextSystem::new("DejaVu Sans"));
    let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(()), || {
        Ok(Some(Box::new(WgpuHeadlessRenderer::new()?)))
    });
    cx.update(|cx| {
        cola_gpui::register_cola_fonts(cx);
        let loaded = cx
            .text_system()
            .all_font_names()
            .iter()
            .any(|name| name == cola_gpui::COLA_FONT_FAMILY);
        assert!(
            loaded,
            "expected bundled font '{}' to be registered in CosmicTextSystem",
            cola_gpui::COLA_FONT_FAMILY
        );
    });

    let window_handle = cx
        .open_window(size(px(LOGICAL_WIDTH), px(LOGICAL_HEIGHT)), move |_window, cx| {
            cx.new(|cx| ColaFeedView::new(store.clone(), cx))
        })
        .map_err(|e| format!("open_window failed: {e:#}"))?;
    let any_window: AnyWindowHandle = window_handle.into();

    cx.simulate_window_scale_factor_change(any_window, SCALE_FACTOR);

    // Two draw passes allow `ListState` (ListAlignment::Bottom) to measure rows and settle.
    cx.run_until_parked();
    cx.update_window(any_window, |_, window, cx| {
        window.draw(cx).clear(cx);
    })
    .map_err(|e| format!("first draw failed: {e:#}"))?;
    cx.run_until_parked();
    cx.update_window(any_window, |_, window, cx| {
        window.draw(cx).clear(cx);
    })
    .map_err(|e| format!("second draw failed: {e:#}"))?;

    let img = cx
        .capture_screenshot(any_window)
        .map_err(|e| format!("capture_screenshot failed: {e:#}"))?;

    assert_eq!(
        (img.width(), img.height()),
        (EXPECTED_PX_WIDTH, EXPECTED_PX_HEIGHT),
        "unexpected rendered image dimensions"
    );

    // Confirm rasterized output is not a flat uniform buffer.
    let mut distinct_rgb = HashSet::new();
    for pixel in img.pixels().step_by(37) {
        distinct_rgb.insert((pixel[0], pixel[1], pixel[2]));
        if distinct_rgb.len() >= 12 {
            break;
        }
    }
    assert!(
        distinct_rgb.len() >= 4,
        "rendered GPUI image looks uniform (only {} sampled RGB colors)",
        distinct_rgb.len()
    );

    img.save(out_path)
        .map_err(|e| format!("save png {} failed: {e}", out_path.display()))?;
    println!(
        "rendered {} ({}x{}, >= {} distinct sampled colors)",
        out_path.display(),
        img.width(),
        img.height(),
        distinct_rgb.len()
    );
    Ok(())
}

fn apply_mobile_insets(store: &Arc<ColaStore>) {
    store.dispatch_host_event(HostEvent::SafeAreaChanged {
        top: 0.0,
        bottom: 0.0,
        left: 0.0,
        right: 0.0,
    });
    store.dispatch_host_event(HostEvent::TopChromeHeightChanged { height: 76.0 });
    store.dispatch_host_event(HostEvent::ComposerHeightChanged { height: 76.0 });
}

fn pick_interesting_message_id(snapshot: &ViewSnapshot) -> Option<String> {
    // Prefer a message near the bottom with reactions, a bridged label, or a reply quote.
    snapshot
        .items
        .iter()
        .rev()
        .take(10)
        .find(|m| !m.reactions.is_empty() && (m.bridged_label.is_some() || m.reply_to.is_some()))
        .or_else(|| {
            snapshot
                .items
                .iter()
                .rev()
                .take(10)
                .find(|m| !m.reactions.is_empty())
        })
        .or_else(|| snapshot.items.last())
        .map(|m| m.id.clone())
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let mut s1: u32 = 1;
    let mut s2: u32 = 0;
    for &b in bytes {
        s1 = (s1 + b as u32) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    (s2 << 16) | s1
}

fn write_png_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(tag);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn write_sample_png(path: &Path) {
    let w: u32 = 96;
    let h: u32 = 96;
    let mut raw = Vec::with_capacity((h * (1 + w * 3)) as usize);
    for y in 0..h {
        raw.push(0); // filter type 0 (None)
        for x in 0..w {
            let t = (x + y) as f32 / (w + h) as f32;
            let r = (88.0 * (1.0 - t) + 35.0 * t) as u8;
            let g = (101.0 * (1.0 - t) + 165.0 * t) as u8;
            let b = (242.0 * (1.0 - t) + 180.0 * t) as u8;
            raw.extend_from_slice(&[r, g, b]);
        }
    }
    assert!(raw.len() <= u16::MAX as usize);
    let mut zlib = Vec::with_capacity(raw.len() + 16);
    zlib.extend_from_slice(&[0x78, 0x01]); // zlib header (no compression)
    zlib.push(0x01); // BFINAL=1, BTYPE=00 (stored block)
    let len = raw.len() as u16;
    zlib.extend_from_slice(&len.to_le_bytes());
    zlib.extend_from_slice(&(!len).to_le_bytes());
    zlib.extend_from_slice(&raw);
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::new();
    png.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit RGB
    write_png_chunk(&mut png, b"IHDR", &ihdr);
    write_png_chunk(&mut png, b"IDAT", &zlib);
    write_png_chunk(&mut png, b"IEND", &[]);
    fs::write(path, png).expect("write sample attachment PNG");
}

#[test]
#[ignore = "requires mesa-vulkan-drivers (lavapipe) and writes PNG/JSON artifacts"]
fn capture_gpui_screenshots() {
    assert!(
        cola_gpui::rasterize_unicode_emoji("🔥").is_some(),
        "expected CBDT Noto Color Emoji rasterizer to load and rasterize '🔥'"
    );
    let out_dir = env::var("COLIBRI_SCREENSHOT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| env::temp_dir().join("colibri-screenshots"));
    fs::create_dir_all(&out_dir).expect("create screenshot output dir");

    let live_handle = env::var("COLIBRI_TEMP_HANDLE")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let live_password = env::var("COLIBRI_TEMP_PASSWORD")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    if let (Some(identifier), Some(app_password)) = (live_handle, live_password) {
        println!("Mode: LIVE ATProto login for '{identifier}' (password redacted)");
        let pds_url = env::var("COLIBRI_PDS_URL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let appview_url = env::var("COLIBRI_APPVIEW_URL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| DEFAULT_APPVIEW_URL.to_string());

        let store = ColaStore::new_with_store(Arc::new(InMemoryStore::default()));
        let media_cache_dir = out_dir.join("media_cache");
        store.set_media_cache_dir(media_cache_dir.clone());
        write_snapshot_json(&store.snapshot(), &out_dir.join("snapshot_signed_out.json"));

        store.dispatch_host_event(HostEvent::LoginWithAppPassword {
            identifier,
            app_password,
            pds_url,
            appview_url,
        });

        let deadline = Instant::now() + Duration::from_secs(25);
        loop {
            let snap = store.snapshot();
            if let Some(err) = &snap.auth.error {
                panic!("live ATProto login failed: {err}");
            }
            if snap.auth.status == AuthStatus::SignedIn && !snap.is_loading_messages {
                break;
            }
            if Instant::now() >= deadline {
                panic!(
                    "timed out waiting for live login/feed load (status={:?}, loading={}, spaces={})",
                    snap.auth.status,
                    snap.is_loading_messages,
                    snap.spaces.len()
                );
            }
            thread::sleep(Duration::from_millis(150));
        }

        store.prefetch_snapshot_media(Duration::from_secs(15));
        let cached_count = fs::read_dir(&media_cache_dir)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .filter(|e| e.path().is_file())
                    .count()
            })
            .unwrap_or(0);
        println!("cached {cached_count} media files in {}", media_cache_dir.display());
        assert!(
            cached_count >= 1,
            "expected at least 1 live avatar or Space icon cached in {}",
            media_cache_dir.display()
        );

        apply_mobile_insets(&store);
        store.dispatch_host_event(HostEvent::ThemeChanged { is_dark: true, palette: None });

        let dark_snap = store.snapshot();
        write_snapshot_json(&dark_snap, &out_dir.join("snapshot_feed_dark.json"));
        render_feed_png(Arc::clone(&store), &out_dir.join("gpui_feed_dark.png"))
            .expect("render live dark GPUI feed");

        store.dispatch_host_event(HostEvent::OpenAccountSheet);
        let acct_snap = store.snapshot();
        write_snapshot_json(&acct_snap, &out_dir.join("snapshot_account_sheet.json"));
        if let Some(sheet) = &acct_snap.active_sheet {
            store.dispatch_host_event(HostEvent::SheetDismissed {
                id: sheet.id.clone(),
            });
        }

        // Open EditProfile sheet purely locally (never saving to the live PDS).
        store.dispatch_host_event(HostEvent::OpenEditProfileSheet);
        let edit_snap = store.snapshot();
        assert!(
            edit_snap.active_sheet.is_some(),
            "expected EditProfile sheet to open"
        );
        write_snapshot_json(&edit_snap, &out_dir.join("snapshot_edit_profile_sheet.json"));
        if let Some(sheet) = &edit_snap.active_sheet {
            store.dispatch_host_event(HostEvent::SheetDismissed {
                id: sheet.id.clone(),
            });
        }

        if let Some(message_id) = pick_interesting_message_id(&dark_snap) {
            store.dispatch_canvas_intent(CanvasIntent::TapMessage { message_id });
            let msg_snap = store.snapshot();
            write_snapshot_json(&msg_snap, &out_dir.join("snapshot_message_sheet.json"));
            if let Some(sheet) = &msg_snap.active_sheet {
                store.dispatch_host_event(HostEvent::SheetDismissed {
                    id: sheet.id.clone(),
                });
            }
        }

        store.dispatch_host_event(HostEvent::ThemeChanged { is_dark: false, palette: None });
        write_snapshot_json(&store.snapshot(), &out_dir.join("snapshot_feed_light.json"));
        render_feed_png(Arc::clone(&store), &out_dir.join("gpui_feed_light.png"))
            .expect("render live light GPUI feed");

        // Capture #Showcase (live channel with image attachments).
        let active_snap = store.snapshot();
        let showcase_channel = active_snap
            .channels
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case("Showcase"))
            .cloned();
        if let Some(ch) = showcase_channel {
            store.dispatch_host_event(HostEvent::ThemeChanged { is_dark: true, palette: None });
            store.dispatch_host_event(HostEvent::ChannelSelected {
                space_id: ch.space_id,
                channel_id: ch.id.clone(),
            });
            let ch_deadline = Instant::now() + Duration::from_secs(20);
            loop {
                let s = store.snapshot();
                if s.active_channel_id == ch.id && !s.is_loading_messages && !s.items.is_empty() {
                    break;
                }
                if Instant::now() >= ch_deadline {
                    break;
                }
                thread::sleep(Duration::from_millis(150));
            }
            store.prefetch_snapshot_media(Duration::from_secs(20));
            apply_mobile_insets(&store);
            let showcase_snap = store.snapshot();
            let image_att_count = showcase_snap
                .items
                .iter()
                .filter(|item| {
                    item.attachment
                        .as_ref()
                        .is_some_and(|a| a.kind == AttachmentKindModel::Image)
                })
                .count();
            let cached_image_count = showcase_snap
                .items
                .iter()
                .filter_map(|item| {
                    let att = item.attachment.as_ref()?;
                    if att.kind != AttachmentKindModel::Image {
                        return None;
                    }
                    let u = att.preview_url.as_ref().or(att.url.as_ref())?;
                    store.cached_media(u).map(|_| ())
                })
                .count();
            println!(
                "#Showcase loaded: {} messages, {} image attachments, {} cached in media cache",
                showcase_snap.items.len(),
                image_att_count,
                cached_image_count
            );
            let emoji_url_count = showcase_snap
                .items
                .iter()
                .flat_map(|item| {
                    item.rich_spans
                        .iter()
                        .filter_map(|s| s.custom_emoji_url.as_deref())
                        .chain(
                            item.reactions
                                .iter()
                                .filter_map(|r| r.custom_emoji_url.as_deref()),
                        )
                })
                .collect::<HashSet<_>>()
                .len();
            let cached_emoji_count = showcase_snap
                .items
                .iter()
                .flat_map(|item| {
                    item.rich_spans
                        .iter()
                        .filter_map(|s| s.custom_emoji_url.as_deref())
                        .chain(
                            item.reactions
                                .iter()
                                .filter_map(|r| r.custom_emoji_url.as_deref()),
                        )
                })
                .collect::<HashSet<_>>()
                .into_iter()
                .filter(|u| store.cached_media(u).is_some())
                .count();
            println!(
                "#Showcase Bluemojis: {} unique hydrated URLs, {} cached in media cache",
                emoji_url_count, cached_emoji_count
            );
            assert!(
                cached_emoji_count >= 1,
                "expected at least 1 hydrated Bluemoji cached on #Showcase (found {emoji_url_count} URLs)"
            );
            log_emoji_packs("#Showcase", &showcase_snap);
            write_snapshot_json(&showcase_snap, &out_dir.join("snapshot_showcase_dark.json"));
            render_feed_png(Arc::clone(&store), &out_dir.join("gpui_showcase_dark.png"))
                .expect("render live #Showcase dark GPUI feed");

            // Open the live Neocat Bluemoji pack sheet read-only (never following on the live account).
            store.dispatch_canvas_intent(CanvasIntent::OpenLink {
                url: "https://colibri.social/emoji/did:plc:hhi5ppq45rmexzxcld2f2vzx/3n5kkurvgfs2c"
                    .to_string(),
            });
            let pack_deadline = Instant::now() + Duration::from_secs(20);
            loop {
                let s = store.snapshot();
                if let Some(sheet) = &s.active_sheet {
                    if let cola_ui_models::SheetPayload::EmojiPack { is_loading: false, .. } =
                        &sheet.payload
                    {
                        break;
                    }
                }
                if Instant::now() >= pack_deadline {
                    break;
                }
                thread::sleep(Duration::from_millis(150));
            }
            store.prefetch_snapshot_media(Duration::from_secs(20));
            let pack_snap = store.snapshot();
            if let Some(sheet) = &pack_snap.active_sheet {
                if let cola_ui_models::SheetPayload::EmojiPack {
                    name,
                    emojis,
                    is_loading,
                    error,
                    ..
                } = &sheet.payload
                {
                    let local_ready = emojis
                        .iter()
                        .filter(|e| e.image_local_path.is_some())
                        .count();
                    println!(
                        "Neocat pack sheet: name='{}', loading={}, emojis={}, local_ready={}, error={:?}",
                        name,
                        is_loading,
                        emojis.len(),
                        local_ready,
                        error
                    );
                    assert!(
                        !*is_loading && emojis.len() >= 10,
                        "expected Neocat pack with >= 10 emojis (loading={is_loading}, len={}, err={error:?})",
                        emojis.len()
                    );
                    assert!(
                        local_ready >= 1,
                        "expected at least 1 cached local path in Neocat pack sheet"
                    );
                    write_snapshot_json(&pack_snap, &out_dir.join("snapshot_emoji_pack_sheet.json"));
                }
                store.dispatch_host_event(HostEvent::SheetDismissed {
                    id: sheet.id.clone(),
                });
            }
        } else {
            println!("WARNING: #Showcase channel not found in active space");
        }

        // Also capture an active multi-author live channel (#General or #Development) to inspect
        // flat rows, grouped continuations, reply indicators, mentions, reactions, and links.
        let active_snap = store.snapshot();
        let target_channel = active_snap
            .channels
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case("General"))
            .or_else(|| {
                active_snap
                    .channels
                    .iter()
                    .find(|c| c.name.eq_ignore_ascii_case("Development"))
            })
            .cloned();
        if let Some(ch) = target_channel {
            store.dispatch_host_event(HostEvent::ThemeChanged { is_dark: true, palette: None });
            store.dispatch_host_event(HostEvent::ChannelSelected {
                space_id: ch.space_id,
                channel_id: ch.id.clone(),
            });
            let ch_deadline = Instant::now() + Duration::from_secs(20);
            loop {
                let s = store.snapshot();
                if s.active_channel_id == ch.id && !s.is_loading_messages && !s.items.is_empty() {
                    break;
                }
                if Instant::now() >= ch_deadline {
                    break;
                }
                thread::sleep(Duration::from_millis(150));
            }
            store.prefetch_snapshot_media(Duration::from_secs(20));
            let total_cached = fs::read_dir(&media_cache_dir)
                .map(|entries| {
                    entries
                        .filter_map(Result::ok)
                        .filter(|e| e.path().is_file())
                        .count()
                })
                .unwrap_or(0);
            println!(
                "cached {total_cached} total media files after #{}; members={}, custom_emojis={}",
                ch.name,
                store.snapshot().members.len(),
                store.snapshot().custom_emojis.len()
            );
            apply_mobile_insets(&store);
            let general_snap = store.snapshot();
            log_emoji_packs(&format!("#{}", ch.name), &general_snap);
            write_snapshot_json(&general_snap, &out_dir.join("snapshot_general_dark.json"));
            render_feed_png(Arc::clone(&store), &out_dir.join("gpui_general_dark.png"))
                .expect("render live general dark GPUI feed");

            // Render #General lifted cleanly above the 380dp docked Discord-style emoji drawer.
            store.dispatch_host_event(HostEvent::KeyboardInsetChanged {
                height: 380.0,
                animation_duration_ms: 0,
            });
            render_feed_png(
                Arc::clone(&store),
                &out_dir.join("gpui_general_emoji_drawer.png"),
            )
            .expect("render live general dark GPUI feed with docked emoji drawer inset");
            store.dispatch_host_event(HostEvent::KeyboardInsetChanged {
                height: 0.0,
                animation_duration_ms: 0,
            });

            // Prepare a strictly read-only expanded composer snapshot with reply banner + sample PNG.
            let sample_png_path = out_dir.join("sample_attachment.png");
            write_sample_png(&sample_png_path);
            if let Some(reply_id) = pick_interesting_message_id(&general_snap) {
                store.dispatch_canvas_intent(CanvasIntent::TapMessage {
                    message_id: reply_id.clone(),
                });
                if let Some(sheet) = store.snapshot().active_sheet.clone() {
                    store.dispatch_host_event(HostEvent::SheetActionTriggered {
                        sheet_id: sheet.id,
                        action: SheetAction::ReplyToMessage {
                            message_id: reply_id,
                        },
                    });
                }
            }
            store.dispatch_host_event(HostEvent::AttachmentAdded {
                local_path: sample_png_path.to_string_lossy().into_owned(),
                file_name: "preview.png".into(),
                mime_type: "image/png".into(),
            });
            store.prefetch_snapshot_media(Duration::from_secs(20));
            let composer_snap = store.snapshot();
            println!(
                "composer_expanded snapshot: members={}, channels={}, custom_emojis={}, emoji_packs={}, attachments={}, has_reply={}",
                composer_snap.members.len(),
                composer_snap.channels.len(),
                composer_snap.custom_emojis.len(),
                composer_snap.emoji_packs.len(),
                composer_snap.composer.pending_attachments.len(),
                composer_snap.composer.reply_to.is_some()
            );
            log_emoji_packs("composer_expanded", &composer_snap);
            write_snapshot_json(
                &composer_snap,
                &out_dir.join("snapshot_composer_expanded.json"),
            );
        }
    } else {
        println!("Mode: DEMO preview (COLIBRI_TEMP_HANDLE / COLIBRI_TEMP_PASSWORD unset)");

        let signed_out_store = ColaStore::new_with_store(Arc::new(InMemoryStore::default()));
        write_snapshot_json(
            &signed_out_store.snapshot(),
            &out_dir.join("snapshot_signed_out.json"),
        );

        let store = ColaStore::new_demo();
        apply_mobile_insets(&store);
        store.dispatch_host_event(HostEvent::ThemeChanged { is_dark: true, palette: None });

        let dark_snap = store.snapshot();
        write_snapshot_json(&dark_snap, &out_dir.join("snapshot_feed_dark.json"));
        render_feed_png(Arc::clone(&store), &out_dir.join("gpui_feed_dark.png"))
            .expect("render demo dark GPUI feed");

        let message_id =
            pick_interesting_message_id(&dark_snap).expect("demo space must have messages");
        store.dispatch_canvas_intent(CanvasIntent::TapMessage { message_id });
        let msg_snap = store.snapshot();
        assert!(msg_snap.active_sheet.is_some(), "message sheet should open");
        write_snapshot_json(&msg_snap, &out_dir.join("snapshot_message_sheet.json"));
        if let Some(sheet) = &msg_snap.active_sheet {
            store.dispatch_host_event(HostEvent::SheetDismissed {
                id: sheet.id.clone(),
            });
        }

        store.dispatch_host_event(HostEvent::OpenAccountSheet);
        let acct_snap = store.snapshot();
        assert!(acct_snap.active_sheet.is_some(), "account sheet should open");
        write_snapshot_json(&acct_snap, &out_dir.join("snapshot_account_sheet.json"));
        if let Some(sheet) = &acct_snap.active_sheet {
            store.dispatch_host_event(HostEvent::SheetDismissed {
                id: sheet.id.clone(),
            });
        }

        store.dispatch_host_event(HostEvent::ThemeChanged { is_dark: false, palette: None });
        write_snapshot_json(&store.snapshot(), &out_dir.join("snapshot_feed_light.json"));
        render_feed_png(Arc::clone(&store), &out_dir.join("gpui_feed_light.png"))
            .expect("render demo light GPUI feed");
    }
}
