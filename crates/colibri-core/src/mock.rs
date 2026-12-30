//! Realistic mock Colibri multi-Space dataset for Demo mode and automated tests.

use crate::auth::AuthSession;
use crate::models::{
    Attachment, AttachmentKind, AuthorProfile, BridgeAttribution, Channel, ChannelKind,
    MemberProfile, Message, MessageReplyRef, Reaction, Space, TextFacet,
};
use std::sync::atomic::{AtomicU64, Ordering};

/// Mock Colibri client producing ATProto-shaped spaces, channels, and message records.
#[derive(Debug)]
pub struct MockColibriClient {
    next_seq: AtomicU64,
    incoming_cursor: AtomicU64,
}

impl Default for MockColibriClient {
    fn default() -> Self {
        Self::new()
    }
}

impl MockColibriClient {
    pub fn new() -> Self {
        Self {
            next_seq: AtomicU64::new(100),
            incoming_cursor: AtomicU64::new(0),
        }
    }

    pub fn seed_space_and_channel(&self) -> (Space, Channel) {
        let spaces = self.seed_spaces();
        let channels = self.seed_channels_for_space(&spaces[0].id);
        (spaces[0].clone(), channels[0].clone())
    }

    /// Seed 2 Discord-like demo Spaces so the rail & channel drawer feel authentic immediately.
    pub fn seed_spaces(&self) -> Vec<Space> {
        vec![
            Space {
                id: "space-atmosphere".to_string(),
                handle: "atmosphere.colibri.social".to_string(),
                name: "ATmosphere Builders".to_string(),
                description: "Building open social chat clients on AT Protocol".to_string(),
                managing_app: "did:web:api.colibri.social".to_string(),
                member_count: 148,
                icon_url: None,
            },
            Space {
                id: "space-design".to_string(),
                handle: "design.colibri.social".to_string(),
                name: "Colibri Design".to_string(),
                description: "Mobile chrome, Discord-inspired density, and Liquid Glass notes".to_string(),
                managing_app: "did:web:api.colibri.social".to_string(),
                member_count: 42,
                icon_url: None,
            },
        ]
    }

    pub fn seed_channels_for_space(&self, space_id: &str) -> Vec<Channel> {
        if space_id == "space-design" {
            vec![
                Channel {
                    id: "chan-discord-ui-refs".to_string(),
                    space_id: space_id.to_string(),
                    name: "discord-ui-refs".to_string(),
                    topic: "Server rail, channel drawer, compact headers, and blurple accents".to_string(),
                    kind: ChannelKind::Text,
                    can_post: true,
                },
                Channel {
                    id: "chan-liquid-glass".to_string(),
                    space_id: space_id.to_string(),
                    name: "liquid-glass".to_string(),
                    topic: "Native iOS 26 glass capsules over live CAMetalLayer".to_string(),
                    kind: ChannelKind::Text,
                    can_post: true,
                },
            ]
        } else {
            vec![
                Channel {
                    id: "chan-gpui-mobile-lab".to_string(),
                    space_id: space_id.to_string(),
                    name: "gpui-mobile-lab".to_string(),
                    topic: "Stock GPUI canvas inside native SwiftUI & Compose shells".to_string(),
                    kind: ChannelKind::Text,
                    can_post: true,
                },
                Channel {
                    id: "chan-atproto-oauth".to_string(),
                    space_id: space_id.to_string(),
                    name: "atproto-oauth".to_string(),
                    topic: "PAR, PKCE S256, ES256 DPoP proofs, and social.colibri:/oauth/callback".to_string(),
                    kind: ChannelKind::Text,
                    can_post: true,
                },
                Channel {
                    id: "chan-releases".to_string(),
                    space_id: space_id.to_string(),
                    name: "releases".to_string(),
                    topic: "Milestone drops & APK checksums".to_string(),
                    kind: ChannelKind::Text,
                    can_post: false,
                },
                Channel {
                    id: "chan-lounge".to_string(),
                    space_id: space_id.to_string(),
                    name: "lounge".to_string(),
                    topic: "Voice channel preview (Phase 2)".to_string(),
                    kind: ChannelKind::Voice,
                    can_post: false,
                },
            ]
        }
    }

    pub fn seed_messages_for_channel(&self, channel_id: &str) -> Vec<Message> {
        match channel_id {
            "chan-atproto-oauth" => self.build_messages(
                channel_id,
                vec![
                    SeedSpec::msg(0, "10:01", "Just wired live ATProto OAuth using PAR + PKCE S256 + ES256 DPoP proofs in pure Rust.", &[("🔐", 4)], 1),
                    SeedSpec::msg(2, "10:03", "Important reminder: Colibri's native redirect URI is single-slash `social.colibri:/oauth/callback` — Android intent-filter matches the scheme without a host.", &[("🙌", 3)], 0),
                    SeedSpec::msg(5, "10:05", "And on the very first PAR/token/XRPC hit, PDS servers return `use_dpop_nonce` with a `DPoP-Nonce` header. Our client retries automatically.", &[("💯", 5)], 0),
                ],
            ),
            "chan-releases" => self.build_messages(
                channel_id,
                vec![
                    SeedSpec::msg(0, "08:30", "v0.1.0-alpha: Real ATProto login (OAuth + App Password), PDS proxy reads/writes, live WebSocket sync, and Discord-style drawer navigation.", &[("🚀", 8), ("🎉", 6)], 0),
                ],
            ),
            "chan-discord-ui-refs" => self.build_messages(
                channel_id,
                vec![
                    SeedSpec::msg(1, "09:15", "Discord mobile hierarchy feels right at home here: dark `#1E1F22` rail, `#2B2D31` channel list, `#313338` message surface, `#5865F2` blurple accents.", &[("🎨", 5)], 0),
                    SeedSpec::msg(3, "09:18", "Putting the Space rail & channel drawer in native Compose / SwiftUI keeps touch physics and modal dismissal completely platform-authentic.", &[("❤️", 4)], 0),
                ],
            ),
            "chan-liquid-glass" => self.build_messages(
                channel_id,
                vec![
                    SeedSpec::msg(1, "09:42", "Top floating capsule and composer dock use `.glassEffect(.regular.interactive(), in: .capsule)` on iOS 26 with `.ultraThinMaterial` fallback.", &[("✨", 6)], 0),
                ],
            ),
            _ => self.seed_messages(channel_id),
        }
    }

    /// Generate 36 varied messages to stress virtualized scrolling, wrapping, cards, and chips.
    pub fn seed_messages(&self, channel_id: &str) -> Vec<Message> {
        let specs: Vec<SeedSpec> = vec![
            SeedSpec::msg(0, "09:02", "Morning everyone — kicking off the Phase 1 prototype thread for Colibri Mobile. Goal is stock gpui inside thin native shells.", &[], 2),
            SeedSpec::msg(1, "09:03", "Huge fan of keeping Liquid Glass and Material 3 completely native. Fighting backdrop shaders inside a cross-platform canvas is a trap.", &[("🔥", 5), ("💯", 3)], 0),
            SeedSpec::msg(2, "09:05", "Verified on Android API 35: setting windowSoftInputMode=adjustNothing stops the SurfaceView from resizing mid-IME animation.", &[("🙌", 4)], 4),
            SeedSpec::reply(3, "09:06", 2, "Confirmed — zero 1-frame jump when keyboard inset deltas drive GPUI bottom spacer height directly.", &[("❤️", 2)]),
            SeedSpec::bridged(4, "09:08", "Discord", "kyle.dev", "Wait, so does GPUI own scroll for the whole feed while Compose renders floating capsules over it?", 1),
            SeedSpec::msg(0, "09:09", "Yep! Single scroll owner inside GPUI. Top chrome and bottom composer measure their height and emit HostEvent deltas.", &[("👍", 6)], 0),
            SeedSpec::attached(
                5,
                "09:11",
                "Here is the workspace dependency boundary we agreed on so unit tests never pull the renderer graph:",
                Attachment {
                    title: "crates/colibri-ui-models".to_string(),
                    subtitle: "Pure serde models — zero gpui, zero jni, zero objc2 deps".to_string(),
                    kind: AttachmentKind::Code,
                    accent_color: 0x5865F2,
                    url: None,
                    preview_url: None,
                    width: None,
                    height: None,
                    alt: None,
                    spoiler: false,
                },
                &[("✨", 3)],
            ),
            SeedSpec::msg(1, "09:13", "Also remember to pin exact git revs in the root Cargo.toml and commit Cargo.lock. Experimental mobile crates move fast.", &[], 0),
            SeedSpec::msg(3, "09:14", "Quick question on safe areas: should GPUI ever call gpui_mobile::safe_area_insets()?", &[], 0),
            SeedSpec::reply(0, "09:15", 3, "Never. Native host is the sole owner of notch, Dynamic Island, cutout, and home-indicator insets.", &[("📌", 4)]),
            SeedSpec::msg(2, "09:17", "When surfaceDestroyed fires on Android, we block until the render thread releases the ANativeWindow so Vulkan never writes into freed memory.", &[("🛡️", 3)], 1),
            SeedSpec::msg(4, "09:19", "What about iOS ProMotion 120 Hz?", &[], 0),
            SeedSpec::msg(1, "09:20", "Use CADisplayLink with preferredFrameRateRange(minimum: 60, maximum: maxFPS) and pause it when gpui_ios_request_frame returns false.", &[("⚡", 5)], 2),
            SeedSpec::attached(
                2,
                "09:22",
                "Captured the bridge event sequence for sheet swipe-dismiss reconciliation:",
                Attachment {
                    title: "bridge-lifecycle-diagram.svg".to_string(),
                    subtitle: "Tap -> UiAction::PresentSheet -> Swipe -> HostEvent::SheetDismissed".to_string(),
                    kind: AttachmentKind::Link,
                    accent_color: 0x57F287,
                    url: Some("https://colibri.social/docs".to_string()),
                    preview_url: None,
                    width: None,
                    height: None,
                    alt: None,
                    spoiler: false,
                },
                &[("👀", 2)],
            ),
            SeedSpec::msg(5, "09:24", "One subtle gpui 0.3.0 gotcha: cx.open_window returns a Task. Dropping it cancels the window immediately — always call .detach_and_log_err(cx)!", &[("🙏", 7), ("🔥", 3)], 3),
            SeedSpec::msg(3, "09:26", "Just hit that exact thing in another prototype last week. Good call documenting it.", &[], 0),
            SeedSpec::bridged(4, "09:27", "Discord", "mina", "Do reactions inside GPUI cards emit UiAction::TriggerHaptic?", 0),
            SeedSpec::msg(0, "09:28", "Yes! Tapping a chip toggles state in ColibriStore, queues LightImpact, wakes the host notifier, and updates the immutable ViewSnapshot.", &[("🎉", 3)], 0),
            SeedSpec::msg(1, "09:30", "Testing longer multi-line wrapping inside the virtualized list:\nOn AT Protocol, every Colibri message lives in the author's own repository as a `social.colibri.beta.message` record keyed by TID, with optional `parentUri` replies, facets, attachments, and moderator-verified bridge attribution.", &[("📚", 2)], 5),
            SeedSpec::msg(2, "09:32", "ListState with ListAlignment::Bottom feels awesome for chat streams because new composer submissions anchor cleanly at the bottom above the keyboard.", &[], 0),
            SeedSpec::attached(
                3,
                "09:34",
                "Snapshot of the target frame budget on mid-range hardware:",
                Attachment {
                    title: "perf-baseline-note.md".to_string(),
                    subtitle: "60/120 fps scroll target • <1 ms FFI JSON delta • zero double padding".to_string(),
                    kind: AttachmentKind::File,
                    accent_color: 0xFEE75C,
                    url: None,
                    preview_url: None,
                    width: None,
                    height: None,
                    alt: None,
                    spoiler: false,
                },
                &[],
            ),
            SeedSpec::msg(5, "09:36", "We also keep `jni = \"0.22\"` and `ndk = { version = \"0.9\", features = [\"nativewindow\"] }` strictly inside colibri-ffi.", &[("👍", 2)], 0),
            SeedSpec::msg(4, "09:38", "And NO `api-level-31` feature on ndk so older Android versions don't fail dlopen at startup!", &[("💯", 4)], 0),
            SeedSpec::reply(1, "09:40", 19, "Incremental SSE/NDJSON parsing in colibri-core handles split UTF-8 chunks cleanly too.", &[("🚀", 2)]),
            SeedSpec::msg(0, "09:41", "Try tapping this message to trigger a native ModalBottomSheet with detents — then swipe it down and watch Rust state reconcile.", &[("👇", 6)], 1),
            SeedSpec::msg(2, "09:43", "Open the Space drawer (≡) in the top bar to switch between Discord-style Spaces and channels or inspect your ATProto account!", &[], 0),
            SeedSpec::bridged(4, "09:44", "Discord", "devon", "Wait does the dark/light pill in the top bar also emit SetStatusBarStyle back to the host?", 0),
            SeedSpec::msg(0, "09:45", "It does! ThemeChanged updates ColibriStore, flips the GPUI palette, and emits UiAction::SetStatusBarStyle.", &[("🌙", 3), ("☀️", 2)], 0),
            SeedSpec::msg(3, "09:47", "Love that the native composer dock supports autocorrect, IME composition, selection handles, and reply banners out of the box.", &[], 0),
            SeedSpec::msg(5, "09:48", "Atomic FileStore persistence uses temp-file + rename so a crash mid-write never corrupts cached messages, drafts, or your ATProto session.", &[], 0),
            SeedSpec::attached(
                1,
                "09:50",
                "Reference screenshot placeholder for the floating glass top bar over live GPU content:",
                Attachment {
                    title: "liquid-glass-over-metal.png".to_string(),
                    subtitle: "Live CAMetalLayer / Vulkan surface refracted behind native capsule chrome".to_string(),
                    kind: AttachmentKind::Image,
                    accent_color: 0xEB459E,
                    url: None,
                    preview_url: None,
                    width: None,
                    height: None,
                    alt: None,
                    spoiler: false,
                },
                &[("😍", 5)],
            ),
            SeedSpec::msg(2, "09:52", "We should also make sure Kotlin JVM unit tests validate the exact serde JSON tags against HostEvent and UiAction.", &[("✅", 3)], 0),
            SeedSpec::msg(4, "09:54", "And cargo tree checks confirm zero gpui leaks into core, ui-models, or state.", &[], 0),
            SeedSpec::msg(3, "09:55", "One more scroll test item with a short reply: ships cleanly! 🚢", &[("🚢", 4)], 0),
            SeedSpec::reply(5, "09:57", 25, "Open the detail sheet and hit 'Simulate Live Stream' to watch an NDJSON chunk flow through StreamEventParser live.", &[("⚡", 4)]),
            SeedSpec::msg(0, "09:59", "Ready to test! Sign in with a real ATProto account (OAuth or App Password) or explore right here in demo mode.", &[("🎉", 5), ("❤️", 3)], 2),
        ];
        self.build_messages(channel_id, specs)
    }

    fn build_messages(&self, channel_id: &str, specs: Vec<SeedSpec>) -> Vec<Message> {
        let authors = demo_authors();
        let mut messages: Vec<Message> = Vec::with_capacity(specs.len());
        for (idx, spec) in specs.into_iter().enumerate() {
            let author = authors[spec.author_idx].clone();
            let id = format!("tid-seed-{:04}", idx + 1);
            let uri = format!("at://{}/social.colibri.beta.message/{id}", author.did);
            let reply_to = spec.reply_idx.and_then(|ri| {
                messages.get(ri).map(|parent| MessageReplyRef {
                    message_id: parent.id.clone(),
                    uri: parent.uri.clone(),
                    author_name: parent.author.display_name.clone(),
                    preview: truncate_preview(&parent.text, 72),
                    author_avatar_url: parent.author.avatar_url.clone(),
                })
            });
            let reactions = spec
                .reactions
                .iter()
                .map(|(emoji, count)| Reaction {
                    emoji: (*emoji).to_string(),
                    count: *count,
                    reacted_by_me: false,
                    custom_emoji_uri: None,
                    custom_emoji_cid: None,
                })
                .collect();
            let author_did = author.did.clone();
            let text_str = spec.text.to_string();
            let facets = crate::richtext::detect_url_facets(&text_str);
            messages.push(Message {
                id,
                uri,
                channel_id: channel_id.to_string(),
                author_did,
                author,
                text: text_str,
                facets,
                created_at_iso: format!("2026-12-30T17:{:02}:00Z", (idx + 2) % 60),
                timestamp_label: spec.time.to_string(),
                updated_at_iso: None,
                reply_to,
                reactions,
                attachment: spec.attachment,
                thread_reply_count: spec.thread_replies,
                bridged_from: spec.bridged,
                is_mine: false,
            });
        }
        messages
    }

    /// Seed member profiles for `@mention` autocomplete in Demo spaces.
    pub fn seed_members_for_space(&self, _space_id: &str) -> Vec<MemberProfile> {
        demo_authors()
            .into_iter()
            .enumerate()
            .map(|(i, a)| MemberProfile {
                did: a.did,
                handle: a.handle,
                display_name: a.display_name,
                avatar_url: a.avatar_url,
                avatar_color: a.avatar_color,
                online_state: match i % 4 {
                    0 | 1 => "online",
                    2 => "away",
                    _ => "dnd",
                }
                .to_string(),
                is_bot: a.role_badge.as_deref() == Some("BOT"),
            })
            .collect()
    }

    /// Seed sample Bluemoji metadata for Demo spaces (offline-safe; no external URL required).
    pub fn seed_custom_emojis(&self) -> Vec<crate::models::CustomEmoji> {
        vec![
            crate::models::CustomEmoji {
                uri: "at://did:plc:demo/blue.moji.collection.item/colibri_wave".to_string(),
                cid: Some("bafyreidemowave".to_string()),
                owner_did: "did:plc:demo".to_string(),
                name: "colibri_wave".to_string(),
                shortcode: ":colibri_wave:".to_string(),
                image_url: None,
                alt: Some("Colibri wave".to_string()),
                fallback: Some("👋".to_string()),
                animated: false,
                pack_name: Some("Colibri Mascots".to_string()),
            },
            crate::models::CustomEmoji {
                uri: "at://did:plc:demo/blue.moji.collection.item/neocat_cofe".to_string(),
                cid: Some("bafyreidemocofe".to_string()),
                owner_did: "did:plc:demo".to_string(),
                name: "neocat_cofe".to_string(),
                shortcode: ":neocat_cofe:".to_string(),
                image_url: None,
                alt: Some("Neocat coffee".to_string()),
                fallback: Some("☕".to_string()),
                animated: false,
                pack_name: Some("ATmosphere Reactions".to_string()),
            },
        ]
    }

    pub fn seed_emoji_packs(&self) -> Vec<crate::models::EmojiPack> {
        vec![
            crate::models::EmojiPack {
                uri: "at://did:plc:demo/blue.moji.packs.pack/mascots".to_string(),
                owner_did: "did:plc:demo".to_string(),
                name: "Colibri Mascots".to_string(),
                description: "Friendly Colibri mascot Bluemojis".to_string(),
                emoji_uris: vec![
                    "at://did:plc:demo/blue.moji.collection.item/colibri_wave".to_string(),
                ],
                follow_rkey: Some("demo-follow-mascots".to_string()),
            },
            crate::models::EmojiPack {
                uri: "at://did:plc:demo/blue.moji.packs.pack/reactions".to_string(),
                owner_did: "did:plc:demo".to_string(),
                name: "ATmosphere Reactions".to_string(),
                description: "Everyday ATProto reaction Bluemojis".to_string(),
                emoji_uris: vec![
                    "at://did:plc:demo/blue.moji.collection.item/neocat_cofe".to_string(),
                ],
                follow_rkey: Some("demo-follow-reactions".to_string()),
            },
        ]
    }

    /// Construct a locally authored message from the native composer.
    pub fn create_local_message(
        &self,
        session: &AuthSession,
        channel_id: &str,
        text: String,
        facets: Vec<TextFacet>,
        reply_to: Option<MessageReplyRef>,
        attachment: Option<Attachment>,
    ) -> Message {
        let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
        let id = format!("tid-local-{seq}");
        let did = session.did().to_string();
        let uri = format!("at://{did}/social.colibri.beta.message/{id}");
        let final_facets = if facets.is_empty() {
            crate::richtext::detect_url_facets(&text)
        } else {
            facets
        };
        Message {
            id,
            uri,
            channel_id: channel_id.to_string(),
            author_did: did.clone(),
            author: AuthorProfile {
                did,
                handle: session.handle().to_string(),
                display_name: session.display_name().to_string(),
                avatar_color: 0x5865F2,
                role_badge: Some(if session.is_authenticated() { "You" } else { "Host" }.to_string()),
                avatar_url: session.avatar_url().map(str::to_string),
            },
            text,
            facets: final_facets,
            created_at_iso: crate::identity::utc_now_iso(),
            timestamp_label: "Now".to_string(),
            updated_at_iso: None,
            reply_to,
            reactions: Vec::new(),
            attachment,
            thread_reply_count: 0,
            bridged_from: None,
            is_mine: true,
        }
    }

    /// Generate a simulated incoming NDJSON stream line split into chunks for live ingestion testing.
    pub fn next_simulated_stream_chunks(&self, channel_id: &str) -> Vec<Vec<u8>> {
        let n = self.incoming_cursor.fetch_add(1, Ordering::Relaxed) + 1;
        let author = demo_authors()[(n as usize) % demo_authors().len()].clone();
        let author_did = author.did.clone();
        let id = format!("tid-live-{n:04}");
        let text = format!(
            "Live streamed event #{n} parsed from chunked NDJSON through colibri-core -> colibri-state -> GPUI."
        );
        let facets = crate::richtext::detect_url_facets(&text);
        let message = Message {
            id: id.clone(),
            uri: format!("at://{}/social.colibri.beta.message/{id}", author.did),
            channel_id: channel_id.to_string(),
            author_did,
            author,
            text,
            facets,
            created_at_iso: crate::identity::utc_now_iso(),
            timestamp_label: "Live".to_string(),
            updated_at_iso: None,
            reply_to: None,
            reactions: vec![Reaction {
                emoji: "⚡".to_string(),
                count: 1,
                reacted_by_me: false,
                custom_emoji_uri: None,
                custom_emoji_cid: None,
            }],
            attachment: None,
            thread_reply_count: 0,
            bridged_from: None,
            is_mine: false,
        };
        let event = crate::stream::StreamEvent::MessageCreated { message };
        let mut raw = serde_json::to_vec(&event).expect("serialize stream event");
        raw.push(b'\n');
        let c1 = raw.len() / 3;
        let c2 = (raw.len() * 2) / 3;
        vec![raw[..c1].to_vec(), raw[c1..c2].to_vec(), raw[c2..].to_vec()]
    }
}

fn demo_authors() -> Vec<AuthorProfile> {
    vec![
        AuthorProfile {
            did: "did:plc:akira001".to_string(),
            handle: "akira.colibri.social".to_string(),
            display_name: "Akira Sato".to_string(),
            avatar_color: 0x5865F2,
            role_badge: Some("Core".to_string()),
            avatar_url: None,
        },
        AuthorProfile {
            did: "did:plc:elena002".to_string(),
            handle: "elena.bsky.social".to_string(),
            display_name: "Elena Park".to_string(),
            avatar_color: 0xEB459E,
            role_badge: Some("iOS".to_string()),
            avatar_url: None,
        },
        AuthorProfile {
            did: "did:plc:mateo003".to_string(),
            handle: "mateo.colibri.social".to_string(),
            display_name: "Mateo Rivera".to_string(),
            avatar_color: 0x57F287,
            role_badge: Some("Android".to_string()),
            avatar_url: None,
        },
        AuthorProfile {
            did: "did:plc:priya004".to_string(),
            handle: "priya.atproto.dev".to_string(),
            display_name: "Priya Nair".to_string(),
            avatar_color: 0xFEE75C,
            role_badge: None,
            avatar_url: None,
        },
        AuthorProfile {
            did: "did:plc:bridge05".to_string(),
            handle: "bridge.colibri.social".to_string(),
            display_name: "Bridge Bot".to_string(),
            avatar_color: 0x9B59B6,
            role_badge: Some("BOT".to_string()),
            avatar_url: None,
        },
        AuthorProfile {
            did: "did:plc:soren006".to_string(),
            handle: "soren.rust.social".to_string(),
            display_name: "Soren Lind".to_string(),
            avatar_color: 0xED4245,
            role_badge: Some("GPUI".to_string()),
            avatar_url: None,
        },
    ]
}

fn truncate_preview(text: &str, max_chars: usize) -> String {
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

struct SeedSpec {
    author_idx: usize,
    time: &'static str,
    text: &'static str,
    reactions: &'static [(&'static str, u32)],
    reply_idx: Option<usize>,
    attachment: Option<Attachment>,
    thread_replies: u32,
    bridged: Option<BridgeAttribution>,
}

impl SeedSpec {
    fn msg(
        author_idx: usize,
        time: &'static str,
        text: &'static str,
        reactions: &'static [(&'static str, u32)],
        thread_replies: u32,
    ) -> Self {
        Self {
            author_idx,
            time,
            text,
            reactions,
            reply_idx: None,
            attachment: None,
            thread_replies,
            bridged: None,
        }
    }

    fn reply(
        author_idx: usize,
        time: &'static str,
        reply_idx: usize,
        text: &'static str,
        reactions: &'static [(&'static str, u32)],
    ) -> Self {
        Self {
            author_idx,
            time,
            text,
            reactions,
            reply_idx: Some(reply_idx),
            attachment: None,
            thread_replies: 0,
            bridged: None,
        }
    }

    fn attached(
        author_idx: usize,
        time: &'static str,
        text: &'static str,
        attachment: Attachment,
        reactions: &'static [(&'static str, u32)],
    ) -> Self {
        Self {
            author_idx,
            time,
            text,
            reactions,
            reply_idx: None,
            attachment: Some(attachment),
            thread_replies: 0,
            bridged: None,
        }
    }

    fn bridged(
        author_idx: usize,
        time: &'static str,
        service: &'static str,
        external_author: &'static str,
        text: &'static str,
        thread_replies: u32,
    ) -> Self {
        Self {
            author_idx,
            time,
            text,
            reactions: &[],
            reply_idx: None,
            attachment: None,
            thread_replies,
            bridged: Some(BridgeAttribution {
                service: service.to_string(),
                external_author: external_author.to_string(),
            }),
        }
    }
}
