//! Demo multi-Space dataset for offline browsing and automated tests.

use crate::auth::AuthSession;
use crate::models::{
    Attachment, AttachmentKind, AuthorProfile, BannedMember, BridgeAttribution, Channel,
    ChannelKind, JoinApplication, MemberProfile, Message, MessageReplyRef, ModerationLogEntry,
    Reaction, Space, SpaceCategory, SpaceInvitation, SpaceRole, TextFacet, ThreadAnchor,
    ThreadSummary,
};
use std::sync::atomic::{AtomicU64, Ordering};

/// Mock Cola client producing ATProto-shaped spaces, channels, and message records.
#[derive(Debug)]
pub struct MockColaClient {
    next_seq: AtomicU64,
    incoming_cursor: AtomicU64,
}

impl Default for MockColaClient {
    fn default() -> Self {
        Self::new()
    }
}

impl MockColaClient {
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

    /// Seed two demo spaces so the rail and channel drawer have realistic content.
    pub fn seed_spaces(&self) -> Vec<Space> {
        vec![
            Space {
                id: "space-atmosphere".to_string(),
                handle: "atmosphere.colibri.social".to_string(),
                name: "ATmosphere".to_string(),
                description: "Open social chat clients and protocols".to_string(),
                managing_app: "did:web:api.colibri.social".to_string(),
                member_count: 148,
                icon_url: None,
                banner_url: None,
                is_owner: true,
                permissions: vec!["community.admin".to_string()],
                requires_approval_to_join: false,
                link_embeds: true,
            },
            Space {
                id: "space-design".to_string(),
                handle: "design.colibri.social".to_string(),
                name: "Cola Craft".to_string(),
                description: "Mobile interface, typography, and motion notes".to_string(),
                managing_app: "did:web:api.colibri.social".to_string(),
                member_count: 42,
                icon_url: None,
                banner_url: None,
                is_owner: false,
                permissions: Vec::new(),
                requires_approval_to_join: false,
                link_embeds: true,
            },
        ]
    }

    pub fn seed_channels_for_space(&self, space_id: &str) -> Vec<Channel> {
        if space_id == "space-design" {
            vec![
                Channel {
                    id: "chan-design".to_string(),
                    space_id: space_id.to_string(),
                    name: "design".to_string(),
                    topic: "Typography, contrast, and spacing".to_string(),
                    kind: ChannelKind::Text,
                    can_post: true,
                    category_id: Some("cat-product".to_string()),
                    category_name: Some("Product".to_string()),
                    category_order: 0,
                    position: 0,
                },
                Channel {
                    id: "chan-ios".to_string(),
                    space_id: space_id.to_string(),
                    name: "ios".to_string(),
                    topic: "SwiftUI shell, Metal surface, and safe areas".to_string(),
                    kind: ChannelKind::Text,
                    can_post: true,
                    category_id: Some("cat-product".to_string()),
                    category_name: Some("Product".to_string()),
                    category_order: 0,
                    position: 1,
                },
            ]
        } else {
            vec![
                Channel {
                    id: "chan-general".to_string(),
                    space_id: space_id.to_string(),
                    name: "general".to_string(),
                    topic: "Cola development and testing".to_string(),
                    kind: ChannelKind::Text,
                    can_post: true,
                    category_id: Some("cat-general".to_string()),
                    category_name: Some("General".to_string()),
                    category_order: 0,
                    position: 0,
                },
                Channel {
                    id: "chan-atproto".to_string(),
                    space_id: space_id.to_string(),
                    name: "atproto".to_string(),
                    topic: "PAR, PKCE S256, ES256 DPoP proofs, and OAuth callbacks".to_string(),
                    kind: ChannelKind::Text,
                    can_post: true,
                    category_id: Some("cat-general".to_string()),
                    category_name: Some("General".to_string()),
                    category_order: 0,
                    position: 1,
                },
                Channel {
                    id: "chan-releases".to_string(),
                    space_id: space_id.to_string(),
                    name: "releases".to_string(),
                    topic: "Build notes and checksums".to_string(),
                    kind: ChannelKind::Text,
                    can_post: false,
                    category_id: Some("cat-updates".to_string()),
                    category_name: Some("Updates".to_string()),
                    category_order: 1,
                    position: 0,
                },
                Channel {
                    id: "chan-lounge".to_string(),
                    space_id: space_id.to_string(),
                    name: "lounge".to_string(),
                    topic: "Voice channel preview".to_string(),
                    kind: ChannelKind::Voice,
                    can_post: false,
                    category_id: Some("cat-voice".to_string()),
                    category_name: Some("Voice".to_string()),
                    category_order: 2,
                    position: 0,
                },
            ]
        }
    }

    pub fn seed_threads_for_space(&self, space_id: &str) -> Vec<ThreadSummary> {
        if space_id != "space-atmosphere" {
            return Vec::new();
        }
        // Anchored to `tid-seed-0011` ("When surfaceDestroyed fires on Android..."), which has `thread_replies: 1`.
        vec![ThreadSummary {
            id: "thread-demo-surface-lifecycle".to_string(),
            channel_id: "chan-general".to_string(),
            space_id: space_id.to_string(),
            name: "ANativeWindow teardown".to_string(),
            anchor: Some(ThreadAnchor {
                space: "chan-general".to_string(),
                did: "did:plc:mateo003".to_string(),
                rkey: "tid-seed-0011".to_string(),
                cid: None,
            }),
            created_by: "did:plc:mateo003".to_string(),
            last_activity_at: "2026-12-30T17:22:00Z".to_string(),
            message_count: 2,
            is_private: false,
            is_closed: false,
            is_locked: false,
            can_post: true,
            can_close: true,
            can_lock: true,
            can_delete: true,
            following: true,
            has_unread: false,
        }]
    }

    pub fn seed_messages_for_channel(&self, channel_id: &str) -> Vec<Message> {
        match channel_id {
            "thread-demo-surface-lifecycle" => self.build_messages(
                channel_id,
                vec![
                    SeedSpec::msg(2, "09:18", "Blocking on the condvar until the Vulkan swapchain is destroyed avoids any use-after-free when backgrounding.", &[("🛡️", 2)], 0),
                    SeedSpec::msg(0, "09:20", "Verified on Pixel and emulator rotations: zero surface errors across 50 cycles.", &[("✅", 3)], 0),
                ],
            ),
            "chan-atproto" => self.build_messages(
                channel_id,
                vec![
                    SeedSpec::msg(0, "10:01", "Wired ATProto OAuth with PAR, PKCE S256, and ES256 DPoP proofs in pure Rust.", &[("🔐", 4)], 1),
                    SeedSpec::msg(2, "10:03", "Colibri's native redirect URI is single-slash `social.colibri:/oauth/callback`; the intent filter matches the scheme without a host.", &[("🙌", 3)], 0),
                    SeedSpec::msg(5, "10:05", "On the first PAR, token, or XRPC request, PDS servers return `use_dpop_nonce` with a `DPoP-Nonce` header. The client retries once automatically.", &[("💯", 5)], 0),
                ],
            ),
            "chan-releases" => self.build_messages(
                channel_id,
                vec![
                    SeedSpec::msg(0, "08:30", "v0.1.0: ATProto login (OAuth and App Password), PDS proxy reads/writes, live WebSocket sync, and native mobile shells.", &[("🚀", 8), ("🎉", 6)], 0),
                ],
            ),
            "chan-design" => self.build_messages(
                channel_id,
                vec![
                    SeedSpec::msg(1, "09:15", "Switched the default dark palette to `#141416` canvas, `#1C1C1F` surface, `#0E0E10` rail, and warm amber `#D97736` accents.", &[("🎨", 5)], 0),
                    SeedSpec::msg(3, "09:18", "Keeping the space rail and channel drawer in native SwiftUI and Compose keeps touch physics and dismissal predictable.", &[("❤️", 4)], 0),
                ],
            ),
            "chan-ios" => self.build_messages(
                channel_id,
                vec![
                    SeedSpec::msg(1, "09:42", "Top bar and composer use `.glassEffect` on iOS 26 with a hairline-bordered `.ultraThinMaterial` fallback on earlier releases.", &[("✨", 6)], 0),
                ],
            ),
            _ => self.seed_messages(channel_id),
        }
    }

    /// Generate 36 varied messages to stress virtualized scrolling, wrapping, cards, and chips.
    pub fn seed_messages(&self, channel_id: &str) -> Vec<Message> {
        let specs: Vec<SeedSpec> = vec![
            SeedSpec::msg(0, "09:02", "Morning. Kicking off a fresh build of Cola with the embedded GPUI feed inside thin native shells.", &[], 2),
            SeedSpec::msg(1, "09:03", "Keeping navigation bars, sheets, and the composer native avoids fighting platform text input and backdrop shaders.", &[("🔥", 5), ("💯", 3)], 0),
            SeedSpec::msg(2, "09:05", "On Android API 35, `windowSoftInputMode=adjustNothing` stops the SurfaceView from resizing mid-IME animation.", &[("🙌", 4)], 4),
            SeedSpec::reply(3, "09:06", 2, "Confirmed. Driving the bottom spacer directly from keyboard inset deltas removes the 1-frame jump.", &[("❤️", 2)]),
            SeedSpec::bridged(4, "09:08", "Discord", "kyle.dev", "Does GPUI own scroll for the whole feed while the host renders floating chrome over it?", 1),
            SeedSpec::msg(0, "09:09", "Yes. Single scroll owner inside GPUI; top chrome and bottom composer report their height as HostEvent deltas.", &[("👍", 6)], 0),
            SeedSpec::attached(
                5,
                "09:11",
                "Here is the shared UI contract crate so unit tests never pull the renderer graph:",
                Attachment {
                    title: "crates/cola-ui-models".to_string(),
                    subtitle: "Pure serde models with zero gpui, jni, or objc2 dependencies".to_string(),
                    kind: AttachmentKind::Code,
                    accent_color: 0xD97736,
                    url: None,
                    preview_url: None,
                    width: None,
                    height: None,
                    alt: None,
                    spoiler: false,
                    site_name: None,
                    author_name: None,
                    author_avatar_url: None,
                },
                &[("✨", 3)],
            ),
            SeedSpec::msg(1, "09:13", "We keep `gpui-mobile` pinned to an exact git rev in the root Cargo.toml alongside the committed Cargo.lock.", &[], 0),
            SeedSpec::msg(3, "09:14", "Should GPUI ever query safe area insets directly?", &[], 0),
            SeedSpec::reply(0, "09:15", 3, "No. The native host is the sole owner of notch, Dynamic Island, cutout, and home-indicator insets.", &[("📌", 4)]),
            SeedSpec::msg(2, "09:17", "When surfaceDestroyed fires on Android, we block until the render thread releases the ANativeWindow.", &[("🛡️", 3)], 1),
            SeedSpec::msg(4, "09:19", "How is frame pacing handled on iOS?", &[], 0),
            SeedSpec::msg(1, "09:20", "CADisplayLink requests 60-120 fps and pauses when `gpui_ios_request_frame` returns false.", &[("⚡", 5)], 2),
            SeedSpec::attached(
                2,
                "09:22",
                "Bridge event sequence for sheet swipe-dismiss reconciliation:",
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
                    site_name: Some("colibri.social".to_string()),
                    author_name: None,
                    author_avatar_url: None,
                },
                &[("👀", 2)],
            ),
            SeedSpec::msg(5, "09:24", "One gpui 0.3.0 gotcha: `cx.open_window` returns a Task. Always detach it so the window is not dropped immediately.", &[("🙏", 7), ("🔥", 3)], 3),
            SeedSpec::msg(3, "09:26", "Ran into that exact issue before. Easy to miss when refactoring.", &[], 0),
            SeedSpec::bridged(4, "09:27", "Discord", "mina", "Do reactions inside GPUI cards emit UiAction::TriggerHaptic?", 0),
            SeedSpec::msg(0, "09:28", "Yes. Tapping a chip toggles state in ColaStore, queues LightImpact, wakes the notifier, and publishes a new snapshot.", &[("🎉", 3)], 0),
            SeedSpec::msg(1, "09:30", "Multi-line wrapping check:\nOn AT Protocol, every message lives in the author's repository as a `social.colibri.beta.message` record keyed by TID, with optional replies, facets, attachments, and bridge attribution.", &[("📚", 2)], 5),
            SeedSpec::msg(2, "09:32", "Bottom-aligned `ListState` keeps new submissions anchored cleanly above the keyboard.", &[], 0),
            SeedSpec::attached(
                3,
                "09:34",
                "Target frame budget on mid-range hardware:",
                Attachment {
                    title: "perf-baseline-note.md".to_string(),
                    subtitle: "60/120 fps scroll target, <1 ms FFI JSON delta, single safe-area owner".to_string(),
                    kind: AttachmentKind::File,
                    accent_color: 0xFEE75C,
                    url: None,
                    preview_url: None,
                    width: None,
                    height: None,
                    alt: None,
                    spoiler: false,
                    site_name: None,
                    author_name: None,
                    author_avatar_url: None,
                },
                &[],
            ),
            SeedSpec::msg(5, "09:36", "`jni` and `ndk` stay strictly inside `cola-ffi`.", &[("👍", 2)], 0),
            SeedSpec::msg(4, "09:38", "Skipping `api-level-31` on `ndk` keeps older Android builds from failing dlopen at startup.", &[("💯", 4)], 0),
            SeedSpec::reply(1, "09:40", 19, "Incremental SSE/NDJSON parsing in `cola-core` handles split UTF-8 chunks cleanly.", &[("🚀", 2)]),
            SeedSpec::msg(0, "09:41", "Tap any message to open its detail sheet, add reactions, copy text, or edit your own posts.", &[("👇", 6)], 1),
            SeedSpec::msg(2, "09:43", "Open the space drawer from the top bar to switch spaces and channels or inspect your ATProto session.", &[], 0),
            SeedSpec::bridged(4, "09:44", "Discord", "devon", "Does the theme toggle also update the native status bar style?", 0),
            SeedSpec::msg(0, "09:45", "Yes. ThemeChanged flips the GPUI palette and emits `UiAction::SetStatusBarStyle`.", &[("🌙", 3), ("☀️", 2)], 0),
            SeedSpec::msg(3, "09:47", "Native composer keeps autocorrect, IME composition, selection handles, and reply banners working out of the box.", &[], 0),
            SeedSpec::msg(5, "09:48", "FileStore writes to a temp file and renames atomically so a crash mid-write cannot corrupt cached state.", &[], 0),
            SeedSpec::attached(
                1,
                "09:50",
                "Floating top bar composited over the live GPU feed:",
                Attachment {
                    title: "chrome-over-metal.png".to_string(),
                    subtitle: "Live CAMetalLayer / Vulkan surface behind native capsule chrome".to_string(),
                    kind: AttachmentKind::Image,
                    accent_color: 0xEB459E,
                    url: None,
                    preview_url: None,
                    width: None,
                    height: None,
                    alt: None,
                    spoiler: false,
                    site_name: None,
                    author_name: None,
                    author_avatar_url: None,
                },
                &[("😍", 5)],
            ),
            SeedSpec::msg(2, "09:52", "Kotlin JVM unit tests validate the exact serde JSON tags against HostEvent and UiAction.", &[("✅", 3)], 0),
            SeedSpec::msg(4, "09:54", "`cargo tree` checks verify zero gpui dependencies in core, ui-models, or state.", &[], 0),
            SeedSpec::msg(3, "09:55", "Scroll anchor check with a short reply.", &[("🚢", 4)], 0),
            SeedSpec::reply(5, "09:57", 25, "Use the simulated stream action to watch chunked NDJSON flow through StreamEventParser live.", &[("⚡", 4)]),
            SeedSpec::msg(0, "09:59", "Sign in with an ATProto account (OAuth or App Password) or browse here in demo mode.", &[("🎉", 5), ("❤️", 3)], 2),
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
                .enumerate()
                .map(|(r_idx, (emoji, count))| {
                    let reactors = (0..(*count as usize).min(authors.len()))
                        .map(|i| authors[(idx + r_idx + i) % authors.len()].did.clone())
                        .collect();
                    Reaction {
                        emoji: (*emoji).to_string(),
                        count: *count,
                        reacted_by_me: false,
                        custom_emoji_uri: None,
                        custom_emoji_cid: None,
                        reactors,
                        bridged_reactors: Vec::new(),
                    }
                })
                .collect();
            let author_did = author.did.clone();
            let text_str = spec.text.to_string();
            let facets = crate::richtext::detect_url_facets(&text_str);
                let attachment = spec.attachment;
                let attachments = attachment.clone().into_iter().collect();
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
                attachment,
                attachments,
                thread_reply_count: spec.thread_replies,
                bridged_from: spec.bridged,
                is_mine: false,
                placement: None,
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
                roles: if i == 0 {
                    vec!["moderator".to_string(), "members".to_string()]
                } else {
                    vec!["members".to_string()]
                },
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

    pub fn seed_notifications(&self) -> Vec<crate::models::NotificationItem> {
        let msgs = self.seed_messages_for_channel("chan-general");
        let first_id = msgs.last().map(|m| m.id.clone());
        let reply_id = msgs.get(msgs.len().saturating_sub(2)).map(|m| m.id.clone());
        vec![
            crate::models::NotificationItem {
                id: "notif-demo-mention".to_string(),
                kind: "mention".to_string(),
                author_did: "did:plc:alice".to_string(),
                author_name: "Alice".to_string(),
                author_handle: "alice.bsky.social".to_string(),
                author_avatar_url: None,
                community_did: "space-atmosphere".to_string(),
                channel_id: "chan-general".to_string(),
                thread_id: None,
                thread_name: None,
                message_id: first_id,
                message_text: "hey @you.colibri.social check out the new notifications inbox!"
                    .to_string(),
                facets: vec![crate::models::TextFacet {
                    byte_start: 4,
                    byte_end: 23,
                    features: vec![crate::models::FacetFeature::Mention {
                        did: "did:plc:demo-you".to_string(),
                    }],
                }],
                mention_role: None,
                indexed_at: "2026-12-30T23:55:00Z".to_string(),
                seen_at: None,
            },
            crate::models::NotificationItem {
                id: "notif-demo-reply".to_string(),
                kind: "reply".to_string(),
                author_did: "did:plc:bob".to_string(),
                author_name: "Bob".to_string(),
                author_handle: "bob.colibri.social".to_string(),
                author_avatar_url: None,
                community_did: "space-design".to_string(),
                channel_id: "chan-design".to_string(),
                thread_id: None,
                thread_name: None,
                message_id: reply_id,
                message_text: "love the cleaner bottom bar with inbox + profile settings."
                    .to_string(),
                facets: Vec::new(),
                mention_role: None,
                indexed_at: "2026-12-30T22:10:00Z".to_string(),
                seen_at: Some("2026-12-30T22:20:00Z".to_string()),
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
            let attachments = attachment.clone().into_iter().collect();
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
            attachments,
            thread_reply_count: 0,
            bridged_from: None,
            is_mine: true,
            placement: None,
        }
    }

    /// Generate a simulated incoming NDJSON stream line split into chunks for live ingestion testing.
    pub fn next_simulated_stream_chunks(&self, channel_id: &str) -> Vec<Vec<u8>> {
        let n = self.incoming_cursor.fetch_add(1, Ordering::Relaxed) + 1;
        let author = demo_authors()[(n as usize) % demo_authors().len()].clone();
        let author_did = author.did.clone();
        let id = format!("tid-live-{n:04}");
        let text = format!(
            "Live streamed event #{n} parsed from chunked NDJSON through cola-core -> cola-state -> GPUI."
        );
        let facets = crate::richtext::detect_url_facets(&text);
        let message = Message {
            id: id.clone(),
            uri: format!("at://{}/social.colibri.beta.message/{id}", author.did),
            channel_id: channel_id.to_string(),
            author_did: author_did.clone(),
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
                reactors: vec![author_did],
                bridged_reactors: Vec::new(),
            }],
            attachment: None,
            attachments: Vec::new(),
            thread_reply_count: 0,
            bridged_from: None,
            is_mine: false,
            placement: None,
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

impl MockColaClient {
    pub fn seed_categories_for_space(&self, space_id: &str) -> Vec<SpaceCategory> {
        if space_id == "space-design" {
            vec![SpaceCategory {
                rkey: "cat-product".to_string(),
                name: "Product".to_string(),
                position: 0,
            }]
        } else {
            vec![SpaceCategory {
                rkey: "cat-core".to_string(),
                name: "Core".to_string(),
                position: 0,
            }]
        }
    }

    pub fn seed_roles_for_space(&self, _space_id: &str) -> Vec<SpaceRole> {
        vec![
            SpaceRole {
                rkey: "owner".to_string(),
                name: "Owner".to_string(),
                color: Some("#F59E0B".to_string()),
                permissions: vec!["community.admin".to_string()],
                position: 100,
                hoisted: true,
                mentionable: false,
                protected: true,
                is_default: false,
                member_count: 1,
            },
            SpaceRole {
                rkey: "moderator".to_string(),
                name: "Moderator".to_string(),
                color: Some("#5865F2".to_string()),
                permissions: vec![
                    "member.kick".to_string(),
                    "member.ban".to_string(),
                    "moderation.viewLog".to_string(),
                    "approval.manage".to_string(),
                ],
                position: 50,
                hoisted: true,
                mentionable: true,
                protected: false,
                is_default: false,
                member_count: 2,
            },
            SpaceRole {
                rkey: "members".to_string(),
                name: "Members".to_string(),
                color: None,
                permissions: vec![
                    "channel.view".to_string(),
                    "message.send".to_string(),
                    "message.react".to_string(),
                ],
                position: 0,
                hoisted: false,
                mentionable: false,
                protected: false,
                is_default: true,
                member_count: 145,
            },
        ]
    }

    pub fn seed_invitations_for_space(&self, _space_id: &str) -> Vec<SpaceInvitation> {
        vec![SpaceInvitation {
            code: "COLA-DEMO".to_string(),
            created_by: "did:plc:demo-you".to_string(),
            active: true,
            created_at: "2026-12-20T12:00:00Z".to_string(),
            expires_at: None,
            uses: 4,
            max_uses: Some(25),
            skip_approval: false,
        }]
    }

    pub fn seed_bans_for_space(&self, _space_id: &str) -> Vec<BannedMember> {
        vec![BannedMember {
            did: "did:plc:banned-spam".to_string(),
            handle: "spambot.example".to_string(),
            display_name: "SpamBot".to_string(),
            avatar_url: None,
            reason: Some("Automated spam".to_string()),
            banned_by: "did:plc:demo-you".to_string(),
            banned_at: "2026-12-22T09:15:00Z".to_string(),
        }]
    }

    pub fn seed_mod_log_for_space(&self, _space_id: &str) -> Vec<ModerationLogEntry> {
        vec![ModerationLogEntry {
            rkey: "mod-log-1".to_string(),
            action: "ban".to_string(),
            subject_did: "did:plc:banned-spam".to_string(),
            subject_name: "SpamBot".to_string(),
            reason: Some("Automated spam".to_string()),
            created_by: "did:plc:demo-you".to_string(),
            created_at: "2026-12-22T09:15:00Z".to_string(),
        }]
    }

    pub fn seed_applications_for_space(&self, _space_id: &str) -> Vec<JoinApplication> {
        vec![JoinApplication {
            did: "did:plc:applicant-sam".to_string(),
            handle: "sam.bsky.social".to_string(),
            display_name: "Sam".to_string(),
            avatar_url: None,
            created_at: "2026-12-30T18:00:00Z".to_string(),
            dismissed: false,
        }]
    }
}
