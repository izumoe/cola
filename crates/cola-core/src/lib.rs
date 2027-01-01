//! Pure-Rust Colibri core library: ATProto identity, OAuth/DPoP, XRPC client, live sync,
//! domain models, streaming parser, and atomic local persistence.

pub mod atproto_client;
pub mod auth;
pub mod dpop;
pub mod identity;
pub mod live_sync;
pub mod media;
pub mod mock;
pub mod models;
pub mod oauth;
pub mod richtext;
pub mod storage;
pub mod stream;

pub use atproto_client::{
    login_with_app_password, ActorProfileSummary, ColibriClient, InvitationDetails,
    JoinCommunityOutcome, MemberPage, MessagePage, ThreadPage,
};
pub use auth::{
    AppViewConfig, AuthCredentials, AuthSession, PersistedSession, SessionState,
    DEFAULT_APPVIEW_URL, NATIVE_CALLBACK_SCHEME, NATIVE_CLIENT_ORIGIN, NATIVE_REDIRECT_URI,
};
pub use dpop::{strip_query_and_fragment, DpopKeyPair, PkceChallenge, PublicJwk};
pub use identity::{
    appview_did_from_url, build_http_client, color_from_did, format_separator_between_local,
    generate_tid, install_tls_provider, message_separator_label, normalize_handle,
    parse_iso_unix_secs, resolve_did_document, resolve_handle_to_did, resolve_identity,
    short_time_label, unix_secs_to_local, utc_now_iso, AtprotoError, DidDocument, LocalDateTime,
    ResolvedIdentity,
};
pub use live_sync::{parse_sync_frame, LiveSyncHandle, LiveSyncUpdate};
pub use media::{
    detect_media_format, read_image_dimensions, CachedMedia, MediaCache, MediaFormat,
};
pub use mock::MockColaClient;
pub use models::{
    ActorPreferences, Attachment, AttachmentKind, AuthorProfile, BannedMember, BridgeAttribution,
    BridgedReactor, Channel, ChannelKind, CustomEmoji, EmojiCatalog, EmojiLibrary, EmojiPack,
    FacetFeature, JoinApplication, MemberProfile, Message, MessageReplyRef, ModerationLogEntry,
    MuteSubject, NotificationItem, NotificationPage, PendingAttachment, ProfileUpdateInput,
    Reaction, Space, SpaceCategory, SpaceInvitation, SpaceRole, StatusUpdateInput, TextFacet,
    ThreadAnchor, ThreadSummary, UnreadStatus,
};
pub use oauth::{
    begin_oauth, complete_oauth, native_client_id_for_appview, refresh_oauth_session,
    PendingOAuthFlow,
};
pub use richtext::{
    detect_url_facets, facets_to_colibri_json, merge_with_detected_links,
    parse_colibri_internal_link, parse_colibri_pack_link, parse_composer_text, parse_hex_color,
    ColibriInternalLink,
};
pub use storage::{FileStore, InMemoryStore, LocalStore, StorageError, WorkspaceCache};
pub use stream::{ParseOutput, StreamEvent, StreamEventParser, StreamParseError};

#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine;
    use p256::ecdsa::signature::Verifier;
    use p256::ecdsa::Signature;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::thread;

    #[test]
    fn dpop_keypair_signs_valid_es256_proof_with_stripped_htu_and_ath() {
        let key = DpopKeyPair::generate();
        let encoded = key.to_base64url();
        let restored = DpopKeyPair::from_base64url(&encoded).unwrap();
        assert_eq!(key.public_jwk(), restored.public_jwk());

        let token = "access-token-sample";
        let proof = restored
            .sign_proof(
                "GET",
                "https://bsky.social/xrpc/social.colibri.beta.actor.listCommunities?foo=bar#frag",
                Some("nonce-123"),
                Some(token),
            )
            .unwrap();

        let parts: Vec<&str> = proof.split('.').collect();
        assert_eq!(parts.len(), 3);

        let header: serde_json::Value =
            serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[0]).unwrap()).unwrap();
        assert_eq!(header["typ"], "dpop+jwt");
        assert_eq!(header["alg"], "ES256");
        assert_eq!(header["jwk"]["crv"], "P-256");

        let claims: serde_json::Value =
            serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1]).unwrap()).unwrap();
        assert_eq!(
            claims["htu"],
            "https://bsky.social/xrpc/social.colibri.beta.actor.listCommunities"
        );
        assert_eq!(claims["htm"], "GET");
        assert_eq!(claims["nonce"], "nonce-123");
        assert_eq!(claims["ath"], dpop::sha256_b64url(token));

        let sig_bytes = URL_SAFE_NO_PAD.decode(parts[2]).unwrap();
        let sig = Signature::from_slice(&sig_bytes).unwrap();
        let signing_input = format!("{}.{}", parts[0], parts[1]);
        restored
            .verifying_key()
            .verify(signing_input.as_bytes(), &sig)
            .expect("ES256 DPoP signature must verify");
    }

    #[test]
    fn pkce_tid_and_appview_did_helpers_are_valid() {
        let pkce = PkceChallenge::generate();
        assert_eq!(pkce.method, "S256");
        assert_eq!(pkce.challenge, dpop::sha256_b64url(&pkce.verifier));

        let tid1 = generate_tid();
        let tid2 = generate_tid();
        assert_eq!(tid1.len(), 13);
        assert!(tid1
            .bytes()
            .all(|b| b"234567abcdefghijklmnopqrstuvwxyz".contains(&b)));
        assert!(tid2 > tid1);

        assert_eq!(
            appview_did_from_url("https://api.colibri.social").unwrap(),
            "did:web:api.colibri.social"
        );
        assert_eq!(
            native_client_id_for_appview("https://api.colibri.social").unwrap(),
            "https://colibri.social/oauth-client-metadata-native.json"
        );
        assert_eq!(
            native_client_id_for_appview("https://chat.example.org").unwrap(),
            "https://colibri.social/c/chat.example.org/oauth-client-metadata-native.json"
        );
    }

    fn spawn_mock_http(
        handler: impl Fn(&str, &str, &str, &str) -> (u16, Vec<(&'static str, String)>, String)
            + Send
            + Sync
            + 'static,
    ) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handler = Arc::new(handler);
        let handle = thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut buf = Vec::new();
                let mut temp = [0u8; 4096];
                let mut header_end = None;
                let mut content_length = 0usize;

                loop {
                    let n = stream.read(&mut temp).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&temp[..n]);
                    if header_end.is_none() {
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            let end = pos + 4;
                            header_end = Some(end);
                            let hdr_str = String::from_utf8_lossy(&buf[..end]);
                            for line in hdr_str.lines() {
                                if let Some((k, v)) = line.split_once(':') {
                                    if k.eq_ignore_ascii_case("content-length") {
                                        content_length = v.trim().parse().unwrap_or(0);
                                    }
                                }
                            }
                        }
                    }
                    if let Some(end) = header_end {
                        if buf.len() >= end + content_length {
                            break;
                        }
                    }
                }

                let Some(end) = header_end else {
                    continue;
                };
                let hdr_str = String::from_utf8_lossy(&buf[..end]).to_string();
                let body = String::from_utf8_lossy(&buf[end..]).to_string();
                let first_line = hdr_str.lines().next().unwrap_or("");
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or("");
                let path = parts.next().unwrap_or("");

                if path == "/__stop" {
                    let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
                    break;
                }

                let (status, headers, resp_body) = handler(method, path, &hdr_str, &body);
                let reason = match status {
                    200 => "OK",
                    400 => "Bad Request",
                    401 => "Unauthorized",
                    _ => "Status",
                };
                let mut resp = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
                    resp_body.len()
                );
                for (k, v) in headers {
                    resp.push_str(&format!("{k}: {v}\r\n"));
                }
                resp.push_str("\r\n");
                resp.push_str(&resp_body);
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        (format!("http://127.0.0.1:{}", addr.port()), handle)
    }

    #[test]
    fn oauth_par_and_token_exchange_retry_on_use_dpop_nonce() {
        let par_hits = Arc::new(Mutex::new(0u32));
        let tok_hits = Arc::new(Mutex::new(0u32));
        let par_hits_c = Arc::clone(&par_hits);
        let tok_hits_c = Arc::clone(&tok_hits);
        let base_slot = Arc::new(Mutex::new(String::new()));
        let base_slot_c = Arc::clone(&base_slot);

        let (base_url, join) = spawn_mock_http(move |method, path, hdrs, _body| {
            let base = base_slot_c.lock().unwrap().clone();
            match (method, path) {
                ("GET", "/.well-known/oauth-protected-resource") => (
                    200,
                    vec![],
                    format!(r#"{{"authorization_servers":["{base}"]}}"#),
                ),
                ("GET", "/.well-known/oauth-authorization-server") => (
                    200,
                    vec![],
                    format!(
                        r#"{{"issuer":"{base}","authorization_endpoint":"{base}/oauth/authorize","token_endpoint":"{base}/oauth/token","pushed_authorization_request_endpoint":"{base}/oauth/par"}}"#
                    ),
                ),
                ("POST", "/oauth/par") => {
                    assert!(hdrs.to_ascii_lowercase().contains("dpop:"));
                    let mut n = par_hits_c.lock().unwrap();
                    *n += 1;
                    if *n == 1 {
                        (
                            400,
                            vec![("DPoP-Nonce", "par-nonce-1".into())],
                            r#"{"error":"use_dpop_nonce"}"#.into(),
                        )
                    } else {
                        (
                            200,
                            vec![("DPoP-Nonce", "par-nonce-2".into())],
                            r#"{"request_uri":"urn:ietf:params:oauth:request_uri:abc"}"#.into(),
                        )
                    }
                }
                ("POST", "/oauth/token") => {
                    assert!(hdrs.to_ascii_lowercase().contains("dpop:"));
                    let mut n = tok_hits_c.lock().unwrap();
                    *n += 1;
                    if *n == 1 {
                        (
                            400,
                            vec![("DPoP-Nonce", "tok-nonce-1".into())],
                            r#"{"error":"use_dpop_nonce"}"#.into(),
                        )
                    } else {
                        (
                            200,
                            vec![("DPoP-Nonce", "tok-nonce-2".into())],
                            r#"{"access_token":"at-123","refresh_token":"rt-456","sub":"did:plc:alice123","scope":"atproto"}"#.into(),
                        )
                    }
                }
                _ => (404, vec![], r#"{"error":"NotFound"}"#.into()),
            }
        });
        *base_slot.lock().unwrap() = base_url.clone();

        let http = build_http_client().unwrap();
        let (auth_url, pending) = oauth::begin_oauth_with_metadata(
            &http,
            &base_url,
            "https://colibri.social/oauth-client-metadata-native.json",
            NATIVE_REDIRECT_URI,
            "atproto",
            DEFAULT_APPVIEW_URL,
        )
        .unwrap();
        assert!(auth_url.contains("request_uri=urn"));
        assert_eq!(*par_hits.lock().unwrap(), 2);

        let callback = format!(
            "{NATIVE_REDIRECT_URI}?code=code-xyz&state={}&iss={}",
            pending.state,
            identity::urlencoded_component(&base_url)
        );
        let session = complete_oauth(&http, &pending, &callback).unwrap();
        assert_eq!(*tok_hits.lock().unwrap(), 2);
        assert_eq!(session.did, "did:plc:alice123");
        assert!(session.is_oauth());

        let _ = http.get(format!("{base_url}/__stop")).send();
        let _ = join.join();
    }

    #[test]
    fn app_password_client_proxies_colibri_xrpc_and_writes_message() {
        let saw_proxy = Arc::new(Mutex::new(false));
        let saw_proxy_c = Arc::clone(&saw_proxy);
        let saw_write_body = Arc::new(Mutex::new(String::new()));
        let saw_write_body_c = Arc::clone(&saw_write_body);

        let (base_url, join) = spawn_mock_http(move |method, path, hdrs, body| {
            let lower_hdrs = hdrs.to_ascii_lowercase();
            if path.starts_with("/xrpc/social.colibri.beta.") {
                assert!(lower_hdrs.contains("atproto-proxy: did:web:api.colibri.social#colibri_appview"));
                *saw_proxy_c.lock().unwrap() = true;
            }
            match (method, path.split('?').next().unwrap_or(path)) {
                ("POST", "/xrpc/com.atproto.server.createSession") => (
                    200,
                    vec![],
                    r#"{"did":"did:plc:tester","handle":"tester.bsky.social","accessJwt":"jwt-a","refreshJwt":"jwt-r"}"#.into(),
                ),
                ("GET", "/xrpc/social.colibri.beta.actor.listCommunities") => (
                    200,
                    vec![],
                    r#"{"communities":[{"did":"did:plc:comm1","handle":"c1.colibri.social","name":"Test Space","managingApp":"did:web:api.colibri.social","memberCount":12}]}"#.into(),
                ),
                ("GET", "/xrpc/social.colibri.beta.community.listChannels") => (
                    200,
                    vec![],
                    r#"{"channels":[{"space":"did:plc:comm1#chan1","type":"social.colibri.beta.channel.text","name":"general","description":"Hi","viewer":{"canRead":true,"canPost":true}}]}"#.into(),
                ),
                ("GET", "/xrpc/social.colibri.beta.channel.listMessages") => (
                    200,
                    vec![],
                    r#"{"messages":[{"uri":"at://did:plc:bob/social.colibri.beta.message/3k2","rkey":"3k2","channel":"did:plc:comm1#chan1","author":{"did":"did:plc:bob","handle":"bob.bsky.social","displayName":"Bob","isBot":false,"syncBluesky":true},"text":"Newest","createdAt":"2026-12-30T17:10:00Z","attachments":[],"reactions":[],"labels":[]},{"uri":"at://did:plc:alice/social.colibri.beta.message/3k1","rkey":"3k1","channel":"did:plc:comm1#chan1","author":{"did":"did:plc:alice","handle":"alice.bsky.social","displayName":"Alice","isBot":false,"syncBluesky":true},"text":"Oldest","createdAt":"2026-12-30T17:09:00Z","attachments":[],"reactions":[],"labels":[]}]}"#.into(),
                ),
                ("GET", "/xrpc/social.colibri.beta.polyfill.getStatus") => (
                    200,
                    vec![],
                    r#"{"mode":"polyfill","pdsSupportsSpaces":false}"#.into(),
                ),
                ("POST", "/xrpc/social.colibri.beta.polyfill.applyWrites") => {
                    *saw_write_body_c.lock().unwrap() = body.to_string();
                    (
                        200,
                        vec![],
                        r#"{"rev":"3k9","results":[{"uri":"at://did:plc:tester/social.colibri.beta.message/3k9","cid":"bafy"}]}"#.into(),
                    )
                }
                _ => (404, vec![], r#"{"error":"NotFound"}"#.into()),
            }
        });

        let http = build_http_client().unwrap();
        let session = login_with_app_password(
            &http,
            "tester.bsky.social",
            "abcd-efgh-ijkl-mnop",
            Some(&base_url),
            DEFAULT_APPVIEW_URL,
        )
        .unwrap();
        let client = ColibriClient::with_http(http.clone(), session);

        let spaces = client.list_communities().unwrap();
        assert_eq!(spaces.len(), 1);
        assert_eq!(spaces[0].name, "Test Space");

        let channels = client
            .list_channels(&spaces[0].id, &spaces[0].managing_app)
            .unwrap();
        assert_eq!(channels[0].name, "general");

        let msgs = client
            .list_messages(&channels[0].id, &spaces[0].managing_app, 50)
            .unwrap();
        assert_eq!(msgs.len(), 2);
        // Reversed into chronological order
        assert_eq!(msgs[0].text, "Oldest");
        assert_eq!(msgs[1].text, "Newest");

        let rkey = client
            .send_message(
                &channels[0].id,
                &spaces[0].managing_app,
                "hello live",
                &[],
                None,
                &[],
            )
            .unwrap();
        assert_eq!(rkey.len(), 13);
        assert!(*saw_proxy.lock().unwrap());
        assert!(saw_write_body.lock().unwrap().contains("hello live"));

        let _ = http.get(format!("{base_url}/__stop")).send();
        let _ = join.join();
    }

    #[test]
    fn list_channels_orders_categories_and_channels_via_list_categories() {
        let (base_url, join) = spawn_mock_http(|method, path, _hdrs, _body| {
            match (method, path.split('?').next().unwrap_or(path)) {
                ("POST", "/xrpc/com.atproto.server.createSession") => (
                    200,
                    vec![],
                    r#"{"did":"did:plc:tester","handle":"tester.bsky.social","accessJwt":"jwt-a","refreshJwt":"jwt-r"}"#.into(),
                ),
                ("GET", "/xrpc/social.colibri.beta.community.listCategories") => (
                    200,
                    vec![],
                    r#"{"categories":[
                        {"rkey":"cat-voice","name":"Voice","order":2,"channels":[
                            {"space":"did:plc:c#v1","type":"social.colibri.beta.channel.voice","name":"lounge","description":""}
                        ]},
                        {"rkey":"cat-main","name":"General","order":0,"channelOrder":["c2","c1"],"channels":[
                            {"space":"did:plc:c#c1","type":"social.colibri.beta.channel.text","name":"second","description":""},
                            {"space":"did:plc:c#c2","type":"social.colibri.beta.channel.text","name":"first","description":""},
                            {"space":"did:plc:c#hidden","type":"social.colibri.beta.channel.text","name":"secret","description":"","viewer":{"canRead":false,"canPost":false}}
                        ]}
                    ],"channels":[
                        {"space":"did:plc:c#top","type":"social.colibri.beta.channel.text","name":"welcome","description":""}
                    ]}"#.into(),
                ),
                ("GET", "/xrpc/social.colibri.beta.community.listChannels") => (
                    200,
                    vec![],
                    r#"{"channels":[
                        {"space":"did:plc:c#c1","type":"social.colibri.beta.channel.text","name":"second","description":""},
                        {"space":"did:plc:c#loose","type":"social.colibri.beta.channel.text","name":"announcements","description":"","position":5},
                        {"space":"did:plc:c#hidden","type":"social.colibri.beta.channel.text","name":"secret","description":"","viewer":{"canRead":false,"canPost":false}}
                    ]}"#.into(),
                ),
                _ => (404, vec![], r#"{"error":"NotFound"}"#.into()),
            }
        });

        let http = build_http_client().unwrap();
        let session = login_with_app_password(
            &http,
            "tester.bsky.social",
            "abcd-efgh-ijkl-mnop",
            Some(&base_url),
            DEFAULT_APPVIEW_URL,
        )
        .unwrap();
        let client = ColibriClient::with_http(http.clone(), session);
        let chs = client
            .list_channels("did:plc:c", "did:web:api.colibri.social")
            .unwrap();
        let names: Vec<&str> = chs.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["welcome", "announcements", "first", "second", "lounge"]);
        assert_eq!(chs[0].category_name, None);
        assert_eq!(chs[0].category_order, -1);
        assert_eq!(chs[1].category_name, None);
        assert_eq!(chs[1].category_order, -1);
        assert_eq!(chs[2].category_name.as_deref(), Some("General"));
        assert_eq!(chs[2].category_order, 0);
        assert_eq!(chs[2].position, 0);
        assert_eq!(chs[3].position, 1);
        assert_eq!(chs[4].category_name.as_deref(), Some("Voice"));
        assert_eq!(chs[4].category_order, 2);

        let _ = http.get(format!("{base_url}/__stop")).send();
        let _ = join.join();
    }

    #[test]
    fn stream_parser_handles_split_sse_and_ndjson_and_malformed_lines() {
        let client = MockColaClient::new();
        let (_, channel) = client.seed_space_and_channel();
        let messages = client.seed_messages(&channel.id);
        let event = StreamEvent::MessageCreated {
            message: messages[0].clone(),
        };
        let json = serde_json::to_string(&event).unwrap();

        let mut parser = StreamEventParser::new();

        let sse_frame = format!(": keepalive\r\nevent: msg\r\ndata: {json}\r\n\r\n");
        let part1 = &sse_frame.as_bytes()[..25];
        let part2 = &sse_frame.as_bytes()[25..65];
        let part3 = &sse_frame.as_bytes()[65..];

        assert!(parser.push_chunk(part1).events.is_empty());
        assert!(parser.push_chunk(part2).events.is_empty());
        let out3 = parser.push_chunk(part3);
        assert_eq!(out3.events, vec![event.clone()]);
        assert!(out3.skipped_errors.is_empty());

        let mixed = format!("{{not-json\n{json}\n");
        let out4 = parser.push_chunk(mixed.as_bytes());
        assert_eq!(out4.events.len(), 1);
        assert_eq!(out4.skipped_errors.len(), 1);

        assert!(parser.push_chunk(json.as_bytes()).events.is_empty());
        assert_eq!(parser.flush().events, vec![event]);
    }

    #[test]
    fn file_store_round_trips_workspace_cache_and_clears_on_sign_out() {
        let dir = std::env::temp_dir().join(format!("cola-ws-cache-{}", uuid::Uuid::new_v4()));
        let path = dir.join("store.json");
        let store = FileStore::new(&path);
        let mock = MockColaClient::new();
        let (space, channel) = mock.seed_space_and_channel();
        let msgs = mock.seed_messages(&channel.id);

        store.save_messages(&channel.id, &msgs).unwrap();
        let mut ch_map = std::collections::BTreeMap::new();
        ch_map.insert(space.id.clone(), vec![channel.clone()]);
        let cache = WorkspaceCache {
            spaces: vec![space.clone()],
            channels_by_space: ch_map,
            last_active_space_id: Some(space.id.clone()),
            last_active_channel_id: Some(channel.id.clone()),
            muted_space_ids: Vec::new(),
            muted_channel_ids: Vec::new(),
            reaction_usage: std::collections::BTreeMap::new(),
            last_channel_by_space: std::collections::BTreeMap::new(),
            animate_gifs: true,
        };
        store.save_workspace_cache(&cache).unwrap();

        let reloaded = store.load_workspace_cache().unwrap();
        assert_eq!(reloaded, cache);
        assert_eq!(store.load_messages(&channel.id).unwrap().len(), msgs.len());

        store.clear_workspace_cache().unwrap();
        assert!(store.load_workspace_cache().unwrap().spaces.is_empty());
        assert!(store.load_messages(&channel.id).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_store_round_trips_messages_drafts_and_session() {
        let unique = uuid::Uuid::new_v4();
        let dir = std::env::temp_dir().join(format!("cola-core-test-{unique}"));
        let path = dir.join("store.json");
        let store = FileStore::new(&path);

        let client = MockColaClient::new();
        let (_, channel) = client.seed_space_and_channel();
        let messages = client.seed_messages(&channel.id);

        store.save_messages(&channel.id, &messages[..3]).unwrap();
        store.save_draft(&channel.id, "hello world").unwrap();

        let session = PersistedSession {
            did: "did:plc:alice".into(),
            handle: "alice.bsky.social".into(),
            display_name: "Alice".into(),
            avatar_url: Some("https://cdn.bsky.app/img/avatar.webp".into()),
            description: "Hello ATProto".into(),
            pronouns: "she/her".into(),
            accent_color: Some("#5865f2".into()),
            banner_color: Some("#2b2d31".into()),
            sync_bluesky: false,
            online_state: "online".into(),
            status_text: "Building".into(),
            status_emoji: "🚀".into(),
            pds_url: "https://bsky.social".into(),
            appview_url: DEFAULT_APPVIEW_URL.into(),
            credentials: AuthCredentials::AppPassword {
                access_jwt: "a".into(),
                refresh_jwt: "r".into(),
            },
        };
        store.save_session(&session).unwrap();
        assert_eq!(store.load_session().unwrap(), Some(session));

        store.clear_session().unwrap();
        assert_eq!(store.load_session().unwrap(), None);

        assert_eq!(store.load_messages(&channel.id).unwrap().len(), 3);
        assert_eq!(
            store.load_draft(&channel.id).unwrap().as_deref(),
            Some("hello world")
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "hits live ATProto/Colibri public endpoints"]
    fn live_smoke_check_resolves_bsky_app_and_colibri_metadata() {
        let http = build_http_client().unwrap();
        let resolved = resolve_identity(&http, "bsky.app").unwrap();
        assert!(resolved.did.starts_with("did:plc:"));
        assert!(resolved.pds_url.starts_with("https://"));

        let resp = http
            .get("https://api.colibri.social/xrpc/social.colibri.beta.server.describeServer")
            .send()
            .unwrap();
        assert!(resp.status().is_success());
    }

    #[test]
    fn url_detector_handles_punctuation_balanced_parens_and_existing_links() {
        let text = "Check https://colibri.social/docs, and https://en.wikipedia.org/wiki/Rust_(programming_language).";
        let detected = detect_url_facets(text);
        assert_eq!(detected.len(), 2);
        assert_eq!(
            &text[detected[0].byte_start..detected[0].byte_end],
            "https://colibri.social/docs"
        );
        assert_eq!(
            &text[detected[1].byte_start..detected[1].byte_end],
            "https://en.wikipedia.org/wiki/Rust_(programming_language)"
        );

        let masked = "Docs at https://example.org/a and plain https://example.org/b";
        let server_link = TextFacet {
            byte_start: 8,
            byte_end: 29,
            features: vec![FacetFeature::Link {
                uri: "https://example.org/a".into(),
            }],
        };
        let merged = merge_with_detected_links(masked, vec![server_link]);
        assert_eq!(merged.len(), 2);
        assert_eq!(
            &masked[merged[1].byte_start..merged[1].byte_end],
            "https://example.org/b"
        );
        assert_eq!(parse_hex_color("#8e51ff"), Some(0x8E51FF));

        let at_text = "Old at://did:plc:alice/social.colibri.channel.text/ch1, and at:space/did:plc:sp/social.colibri.beta.channel/ch2.";
        let at_detected = detect_url_facets(at_text);
        assert_eq!(at_detected.len(), 2);
        assert_eq!(
            &at_text[at_detected[0].byte_start..at_detected[0].byte_end],
            "at://did:plc:alice/social.colibri.channel.text/ch1"
        );
        assert_eq!(
            &at_text[at_detected[1].byte_start..at_detected[1].byte_end],
            "at:space/did:plc:sp/social.colibri.beta.channel/ch2"
        );
    }

    #[test]
    fn raw_colibri_message_parses_overlapping_facets_and_embeds() {
        let raw_json = r##"{
            "uri": "at://did:plc:lou/social.colibri.beta.message/3k1",
            "rkey": "3k1",
            "channel": "did:plc:comm#chan",
            "author": {"did": "did:plc:lou", "handle": "lou.gg", "displayName": "Lou"},
            "text": "Welcome Docs @Lou #Bugs `dbg` ~~old~~ now https://example.org",
            "createdAt": "2026-12-30T18:00:00Z",
            "facets": [
                {"index": {"byteStart": 0, "byteEnd": 7}, "features": [{"$type": "social.colibri.beta.richtext.facet#heading", "level": 2}]},
                {"index": {"byteStart": 8, "byteEnd": 12}, "features": [{"$type": "social.colibri.beta.richtext.facet#list", "ordered": false}]},
                {"index": {"byteStart": 8, "byteEnd": 12}, "features": [{"$type": "social.colibri.beta.richtext.facet#link", "uri": "https://colibri.social/docs"}]},
                {"index": {"byteStart": 13, "byteEnd": 17}, "features": [{"$type": "social.colibri.beta.richtext.facet#mention", "did": "did:plc:lou"}]},
                {"index": {"byteStart": 18, "byteEnd": 23}, "features": [{"$type": "social.colibri.beta.richtext.facet#channel", "channel": "3n3k"}]},
                {"index": {"byteStart": 24, "byteEnd": 29}, "features": [{"$type": "social.colibri.beta.richtext.facet#code"}]},
                {"index": {"byteStart": 30, "byteEnd": 37}, "features": [{"$type": "social.colibri.beta.richtext.facet#strikethrough"}]},
                {"index": {"byteStart": 38, "byteEnd": 41}, "features": [{"$type": "social.colibri.beta.richtext.facet#time", "datetime": "2026-12-30T18:00:00Z"}]}
            ],
            "embeds": [
                {"uri": "https://colibri.social/a", "title": "Colibri", "siteName": "colibri.social", "themeColor": "#080808"},
                {"uri": "https://colibri.social/invite/1", "title": "You've been invited", "description": "Open Colibri to accept.", "themeColor": "#8e51ff"}
            ]
        }"##;
        let parsed: atproto_client::RawMessageView = serde_json::from_str(raw_json).unwrap();
        let msg = atproto_client::map_raw_message(parsed, "did:plc:me", DEFAULT_APPVIEW_URL);
        assert!(msg
            .facets
            .iter()
            .any(|f| matches!(f.features.as_slice(), [FacetFeature::Link { uri }] if uri == "https://colibri.social/docs")));
        assert!(msg
            .facets
            .iter()
            .any(|f| matches!(f.features.as_slice(), [FacetFeature::Link { uri }] if uri == "https://example.org")));
        let att = msg.attachment.expect("richest embed should map to attachment");
        assert_eq!(att.title, "You've been invited");
        assert_eq!(att.accent_color, 0x8E51FF);
        assert_eq!(att.url.as_deref(), Some("https://colibri.social/invite/1"));
    }

    #[test]
    fn media_format_sniffing_and_disk_cache_work() {
        let webp = b"RIFF\x24\x00\x00\x00WEBPVP8 ";
        let png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR";
        let jpeg = b"\xFF\xD8\xFF\xE0\x00\x10JFIF";
        let gif = b"GIF89a\x01\x00\x01\x00";
        assert_eq!(detect_media_format(webp, None), Some(MediaFormat::Webp));
        assert_eq!(detect_media_format(png, None), Some(MediaFormat::Png));
        assert_eq!(detect_media_format(jpeg, None), Some(MediaFormat::Jpeg));
        assert_eq!(detect_media_format(gif, None), Some(MediaFormat::Gif));
        assert_eq!(
            detect_media_format(b"opaque", Some("image/webp; charset=binary")),
            Some(MediaFormat::Webp)
        );
        assert_eq!(detect_media_format(b"text", Some("text/plain")), None);

        let webp_payload = webp.to_vec();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            if let Some(Ok(mut stream)) = listener.incoming().next() {
                let mut req_buf = [0u8; 512];
                let _ = stream.read(&mut req_buf);
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: image/webp\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    webp_payload.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(&webp_payload);
            }
        });

        let dir = std::env::temp_dir().join(format!("colibri-media-test-{}", uuid::Uuid::new_v4()));
        let url = format!("http://127.0.0.1:{}/avatar.webp", addr.port());
        let cache = Arc::new(MediaCache::new());
        cache.set_cache_dir(dir.clone());
        cache.prefetch_urls_blocking(&[url.clone()], std::time::Duration::from_secs(5));
        let _ = server.join();

        let hit = cache.get(&url).expect("media should be cached");
        assert_eq!(hit.format, MediaFormat::Webp);
        assert!(hit.local_path.as_ref().is_some_and(|p| p.is_file()));

        // Fresh MediaCache instance loads the same entry straight from disk.
        let cold = MediaCache::new();
        cold.set_cache_dir(dir.clone());
        assert!(cold.local_path_for(&url).is_some());
        assert_eq!(cold.get(&url).unwrap().format, MediaFormat::Webp);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn raw_message_parses_author_and_parent_avatar_urls() {
        let raw_json = r##"{
            "uri": "at://did:plc:evelyn/social.colibri.beta.message/3k2",
            "rkey": "3k2",
            "channel": "did:plc:comm#chan",
            "author": {
                "did": "did:plc:evelyn",
                "handle": "kandake.africa",
                "displayName": "Evelyn",
                "avatar": "https://api.colibri.social/xrpc/social.colibri.beta.blob.get?variant=avatar"
            },
            "parent": {
                "rkey": "3k1",
                "uri": "at://did:plc:lou/social.colibri.beta.message/3k1",
                "text": "Hello",
                "author": {
                    "displayName": "Lou",
                    "avatar": "https://api.colibri.social/xrpc/social.colibri.beta.blob.get?did=lou"
                }
            },
            "text": "Hi Lou",
            "createdAt": "2026-12-30T18:00:00Z"
        }"##;
        let parsed: atproto_client::RawMessageView = serde_json::from_str(raw_json).unwrap();
        let msg = atproto_client::map_raw_message(parsed, "did:plc:me", DEFAULT_APPVIEW_URL);
        assert_eq!(
            msg.author.avatar_url.as_deref(),
            Some("https://api.colibri.social/xrpc/social.colibri.beta.blob.get?variant=avatar")
        );
        assert_eq!(
            msg.reply_to.as_ref().and_then(|r| r.author_avatar_url.as_deref()),
            Some("https://api.colibri.social/xrpc/social.colibri.beta.blob.get?did=lou")
        );
    }

    #[test]
    fn parse_composer_text_handles_markdown_mentions_channels_and_outbound_json() {
        let members = [("akira.colibri.social", "did:plc:akira001")];
        let channels = [(
            "general",
            "at:space/did:plc:comm/social.colibri.beta.channel.text/3n5rgen",
        )];
        let emojis = [(
            "neocat_cute",
            "at://did:plc:h/blue.moji.collection.item/neocat_cute",
            Some("bafycid1"),
        )];
        let raw = "Hey @akira.colibri.social check **bold** *ital* ~~del~~ __und__ ||hid|| `*not*` `:neocat_cute:` :neocat_cute: in #general https://colibri.social *unclosed";
        let (clean, facets) = parse_composer_text(raw, &members, &channels, &emojis);
        assert_eq!(
            clean,
            "Hey @akira.colibri.social check bold ital del und hid *not* :neocat_cute: :neocat_cute: in #general https://colibri.social *unclosed"
        );
        let serialized = facets_to_colibri_json(&facets);
        let has_type = |t: &str| {
            serialized.iter().any(|f| {
                f["features"]
                    .as_array()
                    .is_some_and(|arr| arr.iter().any(|feat| feat["$type"] == t))
            })
        };
        assert!(has_type("social.colibri.beta.richtext.facet#mention"));
        assert!(has_type("social.colibri.beta.richtext.facet#bold"));
        assert!(has_type("social.colibri.beta.richtext.facet#italic"));
        assert!(has_type("social.colibri.beta.richtext.facet#strikethrough"));
        assert!(has_type("social.colibri.beta.richtext.facet#underline"));
        assert!(has_type("social.colibri.beta.richtext.facet#spoiler"));
        assert!(has_type("social.colibri.beta.richtext.facet#code"));
        assert!(has_type("social.colibri.beta.richtext.facet#channel"));
        assert!(has_type("social.colibri.beta.richtext.facet#link"));
        assert!(has_type("social.colibri.beta.richtext.facet#customEmoji"));

        let ce_count = serialized
            .iter()
            .filter(|f| f["features"][0]["$type"] == "social.colibri.beta.richtext.facet#customEmoji")
            .count();
        assert_eq!(ce_count, 1, "code-span :neocat_cute: must not emit a facet");

        let ch_facet = serialized
            .iter()
            .find(|f| f["features"][0]["$type"] == "social.colibri.beta.richtext.facet#channel")
            .unwrap();
        assert_eq!(ch_facet["features"][0]["channel"], "3n5rgen");
    }

    #[test]
    fn parse_composer_text_handles_multiline_fenced_code_blocks() {
        let raw = "Before\n```rs\nlet a = 1;\n\nlet b = 2;\n```\nAfter";
        let (clean, facets) = parse_composer_text(raw, &[], &[], &[]);
        assert_eq!(clean, "Before\nlet a = 1;\n\nlet b = 2;\nAfter");
        let cb = facets
            .iter()
            .find(|f| {
                f.features
                    .iter()
                    .any(|feat| matches!(feat, FacetFeature::CodeBlock { .. }))
            })
            .expect("expected CodeBlock facet");
        assert_eq!(&clean[cb.byte_start..cb.byte_end], "let a = 1;\n\nlet b = 2;");
        assert_eq!(
            cb.features[0],
            FacetFeature::CodeBlock {
                lang: Some("rs".to_string())
            }
        );
        let serialized = facets_to_colibri_json(&facets);
        let cb_json = serialized
            .iter()
            .find(|f| f["features"][0]["$type"] == "social.colibri.beta.richtext.facet#codeblock")
            .expect("expected serialized codeblock facet");
        assert_eq!(cb_json["features"][0]["lang"], "rs");
    }

    #[test]
    fn image_dimension_reader_supports_png_gif_webp_and_jpeg() {
        // PNG 320x180
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&320u32.to_be_bytes());
        png.extend_from_slice(&180u32.to_be_bytes());
        assert_eq!(read_image_dimensions(&png), Some((320, 180)));

        // GIF 64x48
        let mut gif = b"GIF89a".to_vec();
        gif.extend_from_slice(&64u16.to_le_bytes());
        gif.extend_from_slice(&48u16.to_le_bytes());
        assert_eq!(read_image_dimensions(&gif), Some((64, 48)));

        // WebP VP8X 960x544 (stored minus 1 as 24-bit LE)
        let mut webp = b"RIFF\x00\x00\x00\x00WEBPVP8X\x0A\x00\x00\x00\x00\x00\x00\x00".to_vec();
        let w = 960u32 - 1;
        let h = 544u32 - 1;
        webp.extend_from_slice(&[w as u8, (w >> 8) as u8, (w >> 16) as u8]);
        webp.extend_from_slice(&[h as u8, (h >> 8) as u8, (h >> 16) as u8]);
        assert_eq!(read_image_dimensions(&webp), Some((960, 544)));

        // JPEG SOF0 800x600
        let jpeg = vec![
            0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x02, 0x58, 0x03, 0x20, 0x01, 0x01, 0x11,
            0x00,
        ];
        assert_eq!(read_image_dimensions(&jpeg), Some((800, 600)));

        // Local file cache insertion
        let path = std::env::temp_dir().join(format!("colibri-dim-{}.png", uuid::Uuid::new_v4()));
        std::fs::write(&path, &png).unwrap();
        let cache = MediaCache::new();
        let hit = cache.insert_local_file("file://local-test".into(), &path).unwrap();
        assert_eq!(hit.format, MediaFormat::Png);
        assert!(cache.get("file://local-test").is_some());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn client_updates_profile_status_edits_deletes_and_uploads_attachments() {
        let log: Arc<Mutex<Vec<(String, String, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let log_c = Arc::clone(&log);

        let (base_url, join) = spawn_mock_http(move |method, path, _hdrs, body| {
            let clean = path.split('?').next().unwrap_or(path);
            log_c
                .lock()
                .unwrap()
                .push((method.to_string(), clean.to_string(), body.to_string()));
            match (method, clean) {
                ("GET", "/xrpc/social.colibri.beta.polyfill.getStatus") => (
                    200,
                    vec![],
                    r#"{"mode":"native","pdsSupportsSpaces":true}"#.into(),
                ),
                ("GET", "/xrpc/com.atproto.repo.getRecord") => (
                    200,
                    vec![],
                    r##"{"value":{"$type":"social.colibri.beta.actor.profile","displayName":"Old","banner":{"$type":"blob"},"theme":{"gradient":{"primary":"#111111","secondary":"#222222"},"accentColor":"#000000"}}}"##.into(),
                ),
                ("POST", "/xrpc/com.atproto.repo.uploadBlob") => (
                    200,
                    vec![],
                    r#"{"blob":{"$type":"blob","ref":{"$link":"bafkreinew"},"mimeType":"image/png","size":24}}"#.into(),
                ),
                ("POST", "/xrpc/com.atproto.repo.putRecord") => (200, vec![], r#"{"uri":"at://u"}"#.into()),
                ("POST", "/xrpc/social.colibri.beta.actor.setStatus") => (
                    200,
                    vec![],
                    r#"{"presence":{"onlineState":"away","activities":[]}}"#.into(),
                ),
                ("GET", "/xrpc/social.colibri.beta.actor.getProfile") => (
                    200,
                    vec![],
                    r##"{"profile":{"did":"did:plc:me","handle":"me.dplc.rip","displayName":"New Me","description":"My bio","pronouns":"he/him","syncBluesky":false,"theme":{"accentColor":"#5865f2","bannerColor":"#1e1f22"},"presence":{"onlineState":"away","activities":[]}}}"##.into(),
                ),
                ("POST", "/xrpc/com.atproto.space.createRecord") => (200, vec![], r#"{"uri":"at://m"}"#.into()),
                ("GET", "/xrpc/com.atproto.space.getRecord") => (
                    200,
                    vec![],
                    r#"{"value":{"$type":"social.colibri.beta.message","text":"orig","createdAt":"2026-12-30T10:00:00Z","attachments":[{"name":"pic.png","blob":{"$type":"blob"}}]}}"#.into(),
                ),
                ("POST", "/xrpc/com.atproto.space.putRecord") => (200, vec![], r#"{"uri":"at://m"}"#.into()),
                ("POST", "/xrpc/com.atproto.space.deleteRecord") => (200, vec![], r#"{}"#.into()),
                ("GET", "/xrpc/com.atproto.space.listRecords") => (
                    200,
                    vec![],
                    r#"{"records":[{"uri":"at:space/ch/did:plc:me/social.colibri.beta.reaction/rx123","value":{"emoji":"🔥","target":{"did":"did:plc:a","rkey":"msg1"}}}]}"#.into(),
                ),
                _ => (404, vec![], r#"{"error":"NotFound"}"#.into()),
            }
        });

        let http = build_http_client().unwrap();
        let session = PersistedSession {
            did: "did:plc:me".into(),
            handle: "me.dplc.rip".into(),
            display_name: "Old".into(),
            avatar_url: None,
            description: String::new(),
            pronouns: String::new(),
            accent_color: None,
            banner_color: None,
            sync_bluesky: false,
            online_state: "online".into(),
            status_text: String::new(),
            status_emoji: String::new(),
            pds_url: base_url.clone(),
            appview_url: DEFAULT_APPVIEW_URL.into(),
            credentials: AuthCredentials::AppPassword {
                access_jwt: "jwt".into(),
                refresh_jwt: "rjwt".into(),
            },
        };
        let client = ColibriClient::with_http(http.clone(), session);

        // Write a tiny valid PNG header for avatar & attachment upload tests.
        let tmp_png = std::env::temp_dir().join(format!("colibri-up-{}.png", uuid::Uuid::new_v4()));
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&16u32.to_be_bytes());
        png.extend_from_slice(&16u32.to_be_bytes());
        std::fs::write(&tmp_png, &png).unwrap();

        let summary = client
            .update_profile(&ProfileUpdateInput {
                display_name: "New Me".into(),
                description: "My bio".into(),
                pronouns: "he/him".into(),
                sync_bluesky: false,
                accent_color: Some("#5865f2".into()),
                banner_color: Some("#1e1f22".into()),
                avatar_local_path: Some(tmp_png.to_string_lossy().into_owned()),
                clear_avatar: false,
            })
            .unwrap();
        assert_eq!(summary.display_name, "New Me");

        client
            .set_presence_status(&StatusUpdateInput {
                online_state: "idle".into(), // normalized to "away"
                status_text: Some("Coffee break".into()),
                status_emoji: Some("☕".into()),
            })
            .unwrap();

        client
            .send_message(
                "at:space/ch",
                "did:web:api.colibri.social",
                "with photo",
                &[],
                None,
                &[PendingAttachment {
                    local_path: tmp_png.to_string_lossy().into_owned(),
                    file_name: "pic.png".into(),
                    mime_type: "image/png".into(),
                    alt: "tiny".into(),
                    spoiler: false,
                    width: None,
                    height: None,
                    byte_size: png.len() as u64,
                }],
            )
            .unwrap();

        let updated_at = client
            .edit_message(
                "at:space/ch",
                "did:web:api.colibri.social",
                "msg1",
                "edited text",
                &[],
                "2026-12-30T10:00:00Z",
                None,
            )
            .unwrap();
        assert!(!updated_at.is_empty());

        client
            .delete_message("at:space/ch", "did:web:api.colibri.social", "msg1")
            .unwrap();

        client
            .remove_reaction("at:space/ch", "did:web:api.colibri.social", "msg1", "🔥", None)
            .unwrap();

        let _ = http.get(format!("{base_url}/__stop")).send();
        let _ = join.join();
        let _ = std::fs::remove_file(&tmp_png);

        let recorded = log.lock().unwrap();
        // Verify putRecord preserved existing banner and theme.gradient!
        let put_profile = recorded
            .iter()
            .find(|(m, p, _)| m == "POST" && p == "/xrpc/com.atproto.repo.putRecord")
            .unwrap();
        assert!(put_profile.2.contains(r#""banner""#));
        assert!(put_profile.2.contains(r#""gradient""#));
        assert!(put_profile.2.contains(r#""bafkreinew""#));

        // Verify setStatus normalized "idle" -> "away".
        let set_status = recorded
            .iter()
            .find(|(_, p, _)| p == "/xrpc/social.colibri.beta.actor.setStatus")
            .unwrap();
        assert!(set_status.2.contains(r#""onlineState":"away""#));

        // Verify edit_message preserved existing attachments and set updatedAt.
        let edit_req = recorded
            .iter()
            .find(|(m, p, _)| m == "POST" && p == "/xrpc/com.atproto.space.putRecord")
            .unwrap();
        assert!(edit_req.2.contains(r#""attachments""#));
        assert!(edit_req.2.contains(r#""updatedAt""#));

        // Verify remove_reaction deleted rx123.
        let rx_del = recorded
            .iter()
            .find(|(m, p, b)| {
                m == "POST" && p == "/xrpc/com.atproto.space.deleteRecord" && b.contains("rx123")
            });
        assert!(rx_del.is_some());
    }

    #[test]
    fn bluemoji_facets_pack_links_and_http_endpoints_work() {
        assert_eq!(
            parse_colibri_pack_link(
                "https://colibri.social/emoji/did:plc:hhi5ppq45rmexzxcld2f2vzx/3n5kkurvgfs2c"
            ),
            Some((
                "did:plc:hhi5ppq45rmexzxcld2f2vzx".to_string(),
                "3n5kkurvgfs2c".to_string()
            ))
        );
        assert_eq!(
            parse_colibri_pack_link("at://did:plc:abc/blue.moji.packs.pack/rkey1"),
            Some(("did:plc:abc".to_string(), "rkey1".to_string()))
        );
        assert_eq!(
            parse_colibri_pack_link("https://colibri.social/channels/123"),
            None
        );

        let log: Arc<Mutex<Vec<(String, String, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let log_c = Arc::clone(&log);

        let (base_url, join) = spawn_mock_http(move |method, path, _hdrs, body| {
            let clean = path.split('?').next().unwrap_or(path);
            log_c
                .lock()
                .unwrap()
                .push((method.to_string(), path.to_string(), body.to_string()));
            match (method, clean) {
                ("GET", "/xrpc/social.colibri.beta.polyfill.getStatus") => (
                    200,
                    vec![],
                    r#"{"mode":"native","pdsSupportsSpaces":true}"#.into(),
                ),
                ("GET", "/xrpc/social.colibri.beta.emoji.getEmojis") => (
                    200,
                    vec![],
                    r#"{"emojis":[{"uri":"at://did:plc:em/blue.moji.collection.item/neocat_cute","cid":"bafyreiem","provider":"blue.moji","owner":"did:plc:em","name":"neocat_cute","images":[{"cid":"bafywebp","format":"webp","animated":false,"mimeType":"image/webp","size":1200,"pixels":128},{"cid":"bafylottie","format":"lottie","animated":true,"mimeType":"application/json","size":900,"pixels":128}]}]}"#.into(),
                ),
                ("GET", "/xrpc/social.colibri.beta.emoji.getLibrary") => (
                    200,
                    vec![],
                    r#"{"library":{"own":{"owner":"did:plc:me","emojis":[],"packs":[]},"follows":[{"uri":"at:space/did:plc:me/social.colibri.beta.actor.preferences/self/did:plc:me/social.colibri.beta.emoji.follow/f123","kind":"pack","pack":{"uri":"at://did:plc:em/blue.moji.packs.pack/p1","owner":"did:plc:em","name":"Neocat","description":"Cute cats","emojis":["at://did:plc:em/blue.moji.collection.item/neocat_cute"]},"emojis":[{"uri":"at://did:plc:em/blue.moji.collection.item/neocat_cute","owner":"did:plc:em","name":"neocat_cute","images":[{"cid":"bafywebp","format":"webp","animated":false}]}]}]}}"#.into(),
                ),
                ("GET", "/xrpc/social.colibri.beta.emoji.getCatalog") => (
                    200,
                    vec![],
                    r#"{"catalog":{"owner":"did:plc:em","emojis":[{"uri":"at://did:plc:em/blue.moji.collection.item/neocat_cofe","owner":"did:plc:em","name":"neocat_cofe","images":[{"cid":"bafycofe","format":"png","animated":false}]}],"packs":[{"uri":"at://did:plc:em/blue.moji.packs.pack/p1","owner":"did:plc:em","name":"Neocat","description":"Cute cats","emojis":["at://did:plc:em/blue.moji.collection.item/neocat_cofe"]}]}}"#.into(),
                ),
                ("GET", "/xrpc/com.atproto.space.listRecords") | ("GET", "/xrpc/social.colibri.beta.message.listMessages") => (
                    200,
                    vec![],
                    r#"{"messages":[{"uri":"at://did:plc:a/social.colibri.beta.message/m1","rkey":"m1","channel":"at:space/ch","author":{"did":"did:plc:a","handle":"a.bsky.social","displayName":"A"},"text":":neocat_cute: :legacy_blob:","createdAt":"2026-12-30T10:00:00Z","facets":[{"index":{"byteStart":0,"byteEnd":13},"features":[{"$type":"social.colibri.beta.richtext.facet#customEmoji","uri":"at://did:plc:em/blue.moji.collection.item/neocat_cute","cid":"bafywebp"}]},{"index":{"byteStart":14,"byteEnd":27},"features":[{"$type":"blue.moji.richtext.facet","did":"did:plc:old","name":"legacy_blob","formats":{"webp_128":"bafyoldwebp","png_128":true}}]}],"reactions":[{"emoji":":neocat_cute:","count":2,"reacted":false,"customEmoji":{"uri":"at://did:plc:em/blue.moji.collection.item/neocat_cute","cid":"bafywebp"}}]}]}"#.into(),
                ),
                ("POST", "/xrpc/com.atproto.space.createRecord") => (200, vec![], r#"{"uri":"at://r"}"#.into()),
                ("POST", "/xrpc/social.colibri.beta.emoji.putFollow") => (200, vec![], r#"{}"#.into()),
                ("POST", "/xrpc/com.atproto.space.deleteRecord") => (200, vec![], r#"{}"#.into()),
                _ => (404, vec![], r#"{"error":"NotFound"}"#.into()),
            }
        });

        let http = build_http_client().unwrap();
        let session = PersistedSession {
            did: "did:plc:me".into(),
            handle: "me.dplc.rip".into(),
            display_name: "Me".into(),
            avatar_url: None,
            description: String::new(),
            pronouns: String::new(),
            accent_color: None,
            banner_color: None,
            sync_bluesky: false,
            online_state: "online".into(),
            status_text: String::new(),
            status_emoji: String::new(),
            pds_url: base_url.clone(),
            appview_url: DEFAULT_APPVIEW_URL.into(),
            credentials: AuthCredentials::AppPassword {
                access_jwt: "jwt".into(),
                refresh_jwt: "rjwt".into(),
            },
        };
        let client = ColibriClient::with_http(http.clone(), session);

        let hydrated = client
            .get_emojis(&["at://did:plc:em/blue.moji.collection.item/neocat_cute".into()])
            .unwrap();
        assert_eq!(hydrated.len(), 1);
        assert_eq!(hydrated[0].shortcode, ":neocat_cute:");
        assert_eq!(
            hydrated[0].image_url.as_deref(),
            Some("https://api.colibri.social/xrpc/social.colibri.beta.blob.get?did=did%3Aplc%3Aem&cid=bafywebp")
        );

        let lib = client.get_emoji_library().unwrap();
        assert_eq!(lib.followed_packs.len(), 1);
        assert_eq!(lib.followed_packs[0].follow_rkey.as_deref(), Some("f123"));
        assert_eq!(lib.followed_emojis.len(), 1);

        let catalog = client.get_emoji_catalog("did:plc:em").unwrap();
        assert_eq!(catalog.emojis.len(), 1);
        assert_eq!(catalog.packs.len(), 1);

        let follow_rkey = client
            .follow_emoji_subject("at://did:plc:em/blue.moji.packs.pack/p1")
            .unwrap();
        client.unfollow_emoji(&follow_rkey).unwrap();

        client
            .add_reaction(
                "at:space/ch",
                "did:web:api.colibri.social",
                "did:plc:a",
                "m1",
                "at://did:plc:a/social.colibri.beta.message/m1",
                ":neocat_cute:",
                Some((
                    "at://did:plc:em/blue.moji.collection.item/neocat_cute",
                    Some("bafywebp"),
                )),
            )
            .unwrap();

        let _ = http.get(format!("{base_url}/__stop")).send();
        let _ = join.join();

        let recorded = log.lock().unwrap();
        assert!(recorded
            .iter()
            .any(|(m, p, _)| m == "GET" && p.starts_with("/xrpc/social.colibri.beta.emoji.getCatalog?owner=did%3Aplc%3Aem")));
        assert!(recorded.iter().any(|(m, p, b)| {
            m == "POST"
                && p == "/xrpc/com.atproto.space.createRecord"
                && b.contains(r#""customEmoji""#)
                && b.contains("neocat_cute")
        }));
        assert!(recorded
            .iter()
            .any(|(m, p, _)| m == "POST" && p == "/xrpc/social.colibri.beta.emoji.putFollow"));
        assert!(recorded.iter().any(|(m, p, b)| {
            m == "POST"
                && p == "/xrpc/com.atproto.space.deleteRecord"
                && b.contains("social.colibri.beta.emoji.follow")
        }));

        // Direct unit check on map_raw_message parsing both #customEmoji and blue.moji.richtext.facet
        let raw_msg = r#"{
            "uri":"at://did:plc:a/social.colibri.beta.message/m1",
            "rkey":"m1",
            "channel":"at:space/ch",
            "author":{"did":"did:plc:a","handle":"a.bsky.social","displayName":"A"},
            "text":":neocat_cute: :legacy_blob:",
            "createdAt":"2026-12-30T10:00:00Z",
            "facets":[
                {"index":{"byteStart":0,"byteEnd":13},"features":[{"$type":"social.colibri.beta.richtext.facet#customEmoji","uri":"at://did:plc:em/blue.moji.collection.item/neocat_cute","cid":"bafywebp"}]},
                {"index":{"byteStart":14,"byteEnd":27},"features":[{"$type":"blue.moji.richtext.facet","did":"did:plc:old","name":"legacy_blob","formats":{"webp_128":"bafyoldwebp","png_128":true}}]}
            ],
            "reactions":[{"emoji":":neocat_cute:","count":2,"reacted":false,"customEmoji":{"uri":"at://did:plc:em/blue.moji.collection.item/neocat_cute","cid":"bafywebp"}}]
        }"#;
        let parsed: atproto_client::RawMessageView = serde_json::from_str(raw_msg).unwrap();
        let msg = atproto_client::map_raw_message(parsed, "did:plc:me", DEFAULT_APPVIEW_URL);
        assert_eq!(msg.reactions[0].custom_emoji_uri.as_deref(), Some("at://did:plc:em/blue.moji.collection.item/neocat_cute"));
        assert_eq!(msg.facets.len(), 2);
        assert!(matches!(
            &msg.facets[0].features[0],
            FacetFeature::CustomEmoji { uri, cid, .. }
            if uri == "at://did:plc:em/blue.moji.collection.item/neocat_cute" && cid.as_deref() == Some("bafywebp")
        ));
        assert!(matches!(
            &msg.facets[1].features[0],
            FacetFeature::CustomEmoji { name, image_url, .. }
            if name.as_deref() == Some("legacy_blob") && image_url.as_deref().is_some_and(|u| u.contains("bafyoldwebp"))
        ));
    }

    #[test]
    fn parse_iso_and_separator_labels_cover_rollover_and_two_hour_gap() {
        let z = parse_iso_unix_secs("2026-12-30T18:00:00Z").unwrap();
        let frac = parse_iso_unix_secs("2026-12-30T18:00:00.123Z").unwrap();
        let plus = parse_iso_unix_secs("2026-12-30T20:00:00+02:00").unwrap();
        let minus = parse_iso_unix_secs("2026-12-30T12:00:00-06:00").unwrap();
        assert_eq!(z, frac);
        assert_eq!(z, plus);
        assert_eq!(z, minus);

        let now = LocalDateTime { year: 2026, month: 12, day: 30, hour: 17, minute: 0 };
        let prev_yesterday = LocalDateTime { year: 2026, month: 12, day: 29, hour: 23, minute: 50 };
        let curr_today = LocalDateTime { year: 2026, month: 12, day: 30, hour: 0, minute: 5 };
        assert_eq!(
            format_separator_between_local(1_000, prev_yesterday, 1_900, curr_today, now).as_deref(),
            Some("Today")
        );

        let prev_two_days = LocalDateTime { year: 2026, month: 12, day: 28, hour: 20, minute: 0 };
        assert_eq!(
            format_separator_between_local(1_000, prev_two_days, 2_000, prev_yesterday, now).as_deref(),
            Some("Yesterday")
        );

        let prev_older = LocalDateTime { year: 2026, month: 11, day: 4, hour: 9, minute: 0 };
        let curr_older = LocalDateTime { year: 2026, month: 11, day: 5, hour: 9, minute: 0 };
        assert_eq!(
            format_separator_between_local(1_000, prev_older, 90_000, curr_older, now).as_deref(),
            Some("Nov 5")
        );

        let prev_2025 = LocalDateTime { year: 2025, month: 12, day: 30, hour: 10, minute: 0 };
        let curr_2025 = LocalDateTime { year: 2025, month: 12, day: 31, hour: 10, minute: 0 };
        assert_eq!(
            format_separator_between_local(1_000, prev_2025, 90_000, curr_2025, now).as_deref(),
            Some("Dec 31, 2025")
        );

        let earlier = LocalDateTime { year: 2026, month: 12, day: 30, hour: 10, minute: 0 };
        let almost_two_hours = LocalDateTime { year: 2026, month: 12, day: 30, hour: 11, minute: 59 };
        let two_hours_later = LocalDateTime { year: 2026, month: 12, day: 30, hour: 12, minute: 0 };
        assert_eq!(
            format_separator_between_local(10_000, earlier, 17_199, almost_two_hours, now),
            None
        );
        assert_eq!(
            format_separator_between_local(10_000, earlier, 17_200, two_hours_later, now).as_deref(),
            Some("Today, 12:00")
        );

        let yest_earlier = LocalDateTime { year: 2026, month: 12, day: 29, hour: 12, minute: 0 };
        let yest_later = LocalDateTime { year: 2026, month: 12, day: 29, hour: 15, minute: 0 };
        assert_eq!(
            format_separator_between_local(10_000, yest_earlier, 20_800, yest_later, now).as_deref(),
            Some("Yesterday, 15:00")
        );
    }

    #[test]
    fn parse_colibri_internal_link_handles_supported_routes_and_skips_unknown() {
        assert_eq!(
            parse_colibri_internal_link("https://colibri.social/emoji/did:plc:em/pack1"),
            Some(ColibriInternalLink::EmojiPack {
                owner_did: "did:plc:em".into(),
                pack_rkey: "pack1".into(),
            })
        );
        assert_eq!(
            parse_colibri_internal_link(
                "at://did:plc:alice/social.colibri.beta.message/3kabc123"
            ),
            Some(ColibriInternalLink::MessageUri {
                uri: "at://did:plc:alice/social.colibri.beta.message/3kabc123".into(),
                rkey: "3kabc123".into(),
            })
        );
        assert_eq!(
            parse_colibri_internal_link("https://colibri.social/c/did:plc:sp/general/msg-9"),
            Some(ColibriInternalLink::Navigate {
                community: Some("did:plc:sp".into()),
                channel: Some("general".into()),
                message: Some("msg-9".into()),
            })
        );
        assert_eq!(
            parse_colibri_internal_link(
                "https://www.colibri.social/communities/club.bsky.social/channels/chat/messages/m42"
            ),
            Some(ColibriInternalLink::Navigate {
                community: Some("club.bsky.social".into()),
                channel: Some("chat".into()),
                message: Some("m42".into()),
            })
        );
        assert_eq!(
            parse_colibri_internal_link("https://colibri.social/app/c/club.bsky.social/dev"),
            Some(ColibriInternalLink::Navigate {
                community: Some("club.bsky.social".into()),
                channel: Some("dev".into()),
                message: None,
            })
        );
        assert_eq!(
            parse_colibri_internal_link("https://colibri.social/invite/abc123"),
            Some(ColibriInternalLink::Invite {
                code: "abc123".into(),
                community: None,
                url: "https://colibri.social/invite/abc123".into(),
            })
        );
        assert_eq!(
            parse_colibri_internal_link("https://colibri.social/app/i/xyz789"),
            Some(ColibriInternalLink::Invite {
                code: "xyz789".into(),
                community: None,
                url: "https://colibri.social/app/i/xyz789".into(),
            })
        );
        assert_eq!(
            parse_colibri_internal_link("at://did:plc:sp/social.colibri.channel.text/ch1"),
            Some(ColibriInternalLink::Navigate {
                community: Some("did:plc:sp".into()),
                channel: Some("ch1".into()),
                message: None,
            })
        );
        assert_eq!(
            parse_colibri_internal_link("at://did:plc:alice/social.colibri.message/m1"),
            Some(ColibriInternalLink::MessageUri {
                uri: "at://did:plc:alice/social.colibri.message/m1".into(),
                rkey: "m1".into(),
            })
        );
        assert_eq!(
            parse_colibri_internal_link("at:space/did:plc:sp/social.colibri.beta.channel/ch2"),
            Some(ColibriInternalLink::Navigate {
                community: Some("did:plc:sp".into()),
                channel: Some("at:space/did:plc:sp/social.colibri.beta.channel/ch2".into()),
                message: None,
            })
        );
        assert_eq!(
            parse_colibri_internal_link("at:space/did:plc:sp/social.colibri.beta.message/m2"),
            Some(ColibriInternalLink::MessageUri {
                uri: "at:space/did:plc:sp/social.colibri.beta.message/m2".into(),
                rkey: "m2".into(),
            })
        );
        assert_eq!(
            parse_colibri_internal_link("https://colibri.social/did:plc:sp/general/msg-1"),
            Some(ColibriInternalLink::Navigate {
                community: Some("did:plc:sp".into()),
                channel: Some("general".into()),
                message: Some("msg-1".into()),
            })
        );
        assert_eq!(
            parse_colibri_internal_link("https://colibri.social/channel/ch1/msg-2"),
            Some(ColibriInternalLink::Navigate {
                community: None,
                channel: Some("ch1".into()),
                message: Some("msg-2".into()),
            })
        );
        assert_eq!(
            parse_colibri_internal_link("https://colibri.social/m/3kabc"),
            Some(ColibriInternalLink::MessageUri {
                uri: "https://colibri.social/m/3kabc".into(),
                rkey: "3kabc".into(),
            })
        );
        assert_eq!(
            parse_colibri_internal_link("https://colibri.social/join/abc123"),
            Some(ColibriInternalLink::Invite {
                code: "abc123".into(),
                community: None,
                url: "https://colibri.social/join/abc123".into(),
            })
        );
        assert_eq!(
            parse_colibri_internal_link("https://colibri.social/invite/did:plc:sp1/abc123"),
            Some(ColibriInternalLink::Invite {
                code: "abc123".into(),
                community: Some("did:plc:sp1".into()),
                url: "https://colibri.social/invite/did:plc:sp1/abc123".into(),
            })
        );
        assert_eq!(
            parse_colibri_internal_link("https://colibri.social/invite/did%3Aplc%3Asp1/abc123"),
            Some(ColibriInternalLink::Invite {
                code: "abc123".into(),
                community: Some("did:plc:sp1".into()),
                url: "https://colibri.social/invite/did%3Aplc%3Asp1/abc123".into(),
            })
        );
        assert_eq!(
            parse_colibri_internal_link("https://colibri.social/app/invite/did:plc:sp1/abc123"),
            Some(ColibriInternalLink::Invite {
                code: "abc123".into(),
                community: Some("did:plc:sp1".into()),
                url: "https://colibri.social/app/invite/did:plc:sp1/abc123".into(),
            })
        );
        assert_eq!(
            parse_colibri_internal_link("https://colibri.social/app/emoji/did:plc:em/pack1"),
            Some(ColibriInternalLink::EmojiPack {
                owner_did: "did:plc:em".into(),
                pack_rkey: "pack1".into(),
            })
        );
        assert_eq!(
            parse_colibri_internal_link("https://example.com/c/foo/bar"),
            None
        );
    }

    #[test]
    fn invitation_get_and_join_endpoints_parse_joined_and_pending() {
        let log: Arc<Mutex<Vec<(String, String, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let log_c = Arc::clone(&log);
        let (base_url, join) = spawn_mock_http(move |method, path, _hdrs, body| {
            let clean = path.split('?').next().unwrap_or(path);
            log_c
                .lock()
                .unwrap()
                .push((method.to_string(), path.to_string(), body.to_string()));
            match (method, clean) {
                ("GET", "/xrpc/social.colibri.beta.community.getInvitation") => (
                    200,
                    vec![],
                    r#"{"invitation":{"code":"abc123","active":true},"community":{"did":"did:plc:sp1","handle":"club.colibri.social","managingApp":"did:web:api.colibri.social","name":"Club","description":"Hangout","picture":"https://cdn.example.com/club.png","memberCount":42,"requiresApprovalToJoin":false,"viewer":{"isMember":false}}}"#.into(),
                ),
                ("POST", "/xrpc/social.colibri.beta.community.join") => {
                    if body.contains("pending_code") {
                        (200, vec![], r#"{"status":"pending"}"#.into())
                    } else {
                        (200, vec![], r#"{"status":"joined"}"#.into())
                    }
                }
                _ => (404, vec![], r#"{"error":"NotFound"}"#.into()),
            }
        });

        let http = build_http_client().unwrap();
        let session = PersistedSession {
            did: "did:plc:me".into(),
            handle: "me.dplc.rip".into(),
            display_name: "Me".into(),
            avatar_url: None,
            description: String::new(),
            pronouns: String::new(),
            accent_color: None,
            banner_color: None,
            sync_bluesky: false,
            online_state: "online".into(),
            status_text: String::new(),
            status_emoji: String::new(),
            pds_url: base_url,
            appview_url: DEFAULT_APPVIEW_URL.into(),
            credentials: AuthCredentials::AppPassword {
                access_jwt: "jwt".into(),
                refresh_jwt: "rjwt".into(),
            },
        };
        let client = ColibriClient::with_http(http, session);

        let inv = client.get_invitation("abc123", Some("did:plc:sp1")).unwrap();
        assert_eq!(inv.code, "abc123");
        assert!(inv.active);
        assert_eq!(inv.community_did, "did:plc:sp1");
        assert_eq!(inv.community_name, "Club");
        assert_eq!(inv.member_count, 42);
        assert!(!inv.is_member);

        assert_eq!(
            client.join_community("did:plc:sp1", Some("abc123")).unwrap(),
            JoinCommunityOutcome::Joined
        );
        assert_eq!(
            client
                .join_community("did:plc:sp1", Some("pending_code"))
                .unwrap(),
            JoinCommunityOutcome::Pending
        );
        drop(client);
        drop(join);

        let calls = log.lock().unwrap();
        assert!(calls.iter().any(|(m, p, _)| m == "GET"
            && p == "/xrpc/social.colibri.beta.community.getInvitation?code=abc123&community=did%3Aplc%3Asp1"));
        assert!(calls.iter().any(|(m, p, b)| m == "POST"
            && p == "/xrpc/social.colibri.beta.community.join"
            && b.contains(r#""community":"did:plc:sp1""#)
            && b.contains(r#""invitation":"abc123""#)));
    }

    #[test]
    fn thread_endpoints_parse_list_get_and_create() {
        let log = Arc::new(Mutex::new(Vec::<(String, String, String)>::new()));
        let log_srv = Arc::clone(&log);
        let (base_url, join) = spawn_mock_http(move |method, path, _headers, body| {
            log_srv
                .lock()
                .unwrap()
                .push((method.to_string(), path.to_string(), body.to_string()));
            let clean = path.split('?').next().unwrap_or(path);
            match (method, clean) {
                ("GET", "/xrpc/social.colibri.beta.thread.listThreads") => (
                    200,
                    vec![],
                    r#"{"threads":[{"space":"at:space/did:plc:sp1/th-1","channel":"at:space/did:plc:sp1/ch-1","community":"did:plc:sp1","name":"Anchored","anchor":{"space":"at:space/did:plc:sp1/ch-1","did":"did:plc:author","rkey":"tid-1","cid":"bafy1"},"createdBy":"did:plc:author","createdAt":"2026-12-30T10:00:00Z","lastActivityAt":"2026-12-30T11:00:00Z","messageCount":4,"participants":[],"private":true,"viewer":{"canRead":true,"canPost":true,"canManage":false,"canEdit":false,"canClose":false,"canDelete":false,"canLock":false,"following":true,"muted":false,"hasUnread":true,"unreadMentions":0}},{"space":"at:space/did:plc:sp1/th-2","channel":"at:space/did:plc:sp1/ch-1","community":"did:plc:sp1","name":"Standalone","createdBy":"did:plc:author","createdAt":"2026-12-30T09:00:00Z","lastActivityAt":"2026-12-30T09:30:00Z","messageCount":1,"participants":[],"closedAt":"2026-12-30T09:45:00Z","locked":true,"viewer":{"canRead":true,"canPost":false,"canManage":false,"canEdit":false,"canClose":false,"canDelete":false,"canLock":false,"following":false,"muted":false,"hasUnread":false,"unreadMentions":0}}]}"#.into(),
                ),
                ("GET", "/xrpc/social.colibri.beta.thread.getThread") => (
                    200,
                    vec![],
                    r#"{"thread":{"space":"at:space/did:plc:sp1/th-1","channel":"at:space/did:plc:sp1/ch-1","community":"did:plc:sp1","name":"Anchored","createdBy":"did:plc:author","createdAt":"2026-12-30T10:00:00Z","lastActivityAt":"2026-12-30T11:00:00Z","messageCount":4,"participants":[],"viewer":{"canRead":true,"canPost":true,"canManage":false,"canEdit":false,"canClose":false,"canDelete":false,"canLock":false,"following":true,"muted":false,"hasUnread":false,"unreadMentions":0}}}"#.into(),
                ),
                ("POST", "/xrpc/social.colibri.beta.thread.create") => (
                    200,
                    vec![],
                    r#"{"thread":{"space":"at:space/did:plc:sp1/th-new","channel":"at:space/did:plc:sp1/ch-1","community":"did:plc:sp1","name":"New Thread","anchor":{"space":"at:space/did:plc:sp1/ch-1","did":"did:plc:me","rkey":"tid-9"},"createdBy":"did:plc:me","createdAt":"2026-12-30T12:00:00Z","lastActivityAt":"2026-12-30T12:00:00Z","messageCount":0,"participants":[],"viewer":{"canRead":true,"canPost":true,"canManage":true,"canEdit":true,"canClose":true,"canDelete":true,"canLock":true,"following":true,"muted":false,"hasUnread":false,"unreadMentions":0}}}"#.into(),
                ),
                _ => (404, vec![], r#"{"error":"NotFound"}"#.into()),
            }
        });

        let http = build_http_client().unwrap();
        let session = PersistedSession {
            did: "did:plc:me".into(),
            handle: "me.dplc.rip".into(),
            display_name: "Me".into(),
            avatar_url: None,
            description: String::new(),
            pronouns: String::new(),
            accent_color: None,
            banner_color: None,
            sync_bluesky: false,
            online_state: "online".into(),
            status_text: String::new(),
            status_emoji: String::new(),
            pds_url: base_url,
            appview_url: DEFAULT_APPVIEW_URL.into(),
            credentials: AuthCredentials::AppPassword {
                access_jwt: "jwt".into(),
                refresh_jwt: "rjwt".into(),
            },
        };
        let client = ColibriClient::with_http(http, session);

        let threads = client
            .list_threads("did:plc:sp1", "did:web:api.colibri.social", None, 100)
            .unwrap();
        assert_eq!(threads.len(), 2);
        assert_eq!(threads[0].id, "at:space/did:plc:sp1/th-1");
        assert!(threads[0].is_private);
        assert!(!threads[0].is_closed);
        assert!(!threads[0].is_locked);
        assert!(threads[0].can_post);
        assert!(threads[0].following);
        assert!(threads[0].has_unread);
        assert_eq!(
            threads[0].anchor,
            Some(ThreadAnchor {
                space: "at:space/did:plc:sp1/ch-1".into(),
                did: "did:plc:author".into(),
                rkey: "tid-1".into(),
                cid: Some("bafy1".into()),
            })
        );
        assert_eq!(threads[1].anchor, None);
        assert!(threads[1].is_closed);
        assert!(threads[1].is_locked);
        assert!(!threads[1].can_post);

        let fetched = client
            .get_thread("at:space/did:plc:sp1/th-1", "did:web:api.colibri.social")
            .unwrap();
        assert_eq!(fetched.id, "at:space/did:plc:sp1/th-1");
        assert_eq!(fetched.message_count, 4);

        let anchor = ThreadAnchor {
            space: "at:space/did:plc:sp1/ch-1".into(),
            did: "did:plc:me".into(),
            rkey: "tid-9".into(),
            cid: None,
        };
        let created = client
            .create_thread(
                "did:plc:sp1",
                "did:web:api.colibri.social",
                "at:space/did:plc:sp1/ch-1",
                "New Thread",
                Some(&anchor),
            )
            .unwrap();
        assert_eq!(created.id, "at:space/did:plc:sp1/th-new");
        assert_eq!(created.name, "New Thread");
        assert_eq!(created.anchor.as_ref().map(|a| a.rkey.as_str()), Some("tid-9"));

        drop(client);
        drop(join);

        let calls = log.lock().unwrap();
        assert!(calls.iter().any(|(m, p, _)| m == "GET"
            && p == "/xrpc/social.colibri.beta.thread.listThreads?community=did%3Aplc%3Asp1&limit=100"));
        assert!(calls.iter().any(|(m, p, b)| m == "POST"
            && p == "/xrpc/social.colibri.beta.thread.create"
            && b.contains(r#""name":"New Thread""#)
            && b.contains(r#""rkey":"tid-9""#)));
    }

    #[test]
    fn thread_follow_update_delete_and_sync_frames() {
        let log = Arc::new(Mutex::new(Vec::<(String, String, String)>::new()));
        let log_srv = Arc::clone(&log);
        let (base_url, join) = spawn_mock_http(move |method, path, _headers, body| {
            log_srv
                .lock()
                .unwrap()
                .push((method.to_string(), path.to_string(), body.to_string()));
            let clean = path.split('?').next().unwrap_or(path);
            match (method, clean) {
                ("GET", "/xrpc/social.colibri.beta.polyfill.getStatus") => {
                    (200, vec![], r#"{"mode":"native"}"#.into())
                }
                ("POST", "/xrpc/com.atproto.space.putRecord")
                | ("POST", "/xrpc/com.atproto.space.deleteRecord")
                | ("POST", "/xrpc/social.colibri.beta.thread.delete") => {
                    (200, vec![], r#"{}"#.into())
                }
                ("POST", "/xrpc/social.colibri.beta.thread.update") => (
                    200,
                    vec![],
                    r#"{"thread":{"space":"at:space/did:plc:sp1/th-1","channel":"at:space/did:plc:sp1/ch-1","community":"did:plc:sp1","name":"Renamed","createdBy":"did:plc:me","lastActivityAt":"2026-12-30T12:00:00Z","messageCount":2,"closedAt":"2026-12-30T12:30:00Z","locked":true,"viewer":{"canRead":true,"canPost":false,"canClose":true,"canLock":true,"canDelete":true,"following":true,"hasUnread":false}}}"#.into(),
                ),
                _ => (404, vec![], r#"{"error":"NotFound"}"#.into()),
            }
        });

        let http = build_http_client().unwrap();
        let session = PersistedSession {
            did: "did:plc:me".into(),
            handle: "me.dplc.rip".into(),
            display_name: "Me".into(),
            avatar_url: None,
            description: String::new(),
            pronouns: String::new(),
            accent_color: None,
            banner_color: None,
            sync_bluesky: false,
            online_state: "online".into(),
            status_text: String::new(),
            status_emoji: String::new(),
            pds_url: base_url,
            appview_url: DEFAULT_APPVIEW_URL.into(),
            credentials: AuthCredentials::AppPassword {
                access_jwt: "jwt".into(),
                refresh_jwt: "rjwt".into(),
            },
        };
        let client = ColibriClient::with_http(http, session);

        client
            .follow_thread("at:space/did:plc:sp1/th-1", "did:web:api.colibri.social")
            .unwrap();
        client
            .unfollow_thread("at:space/did:plc:sp1/th-1", "did:web:api.colibri.social")
            .unwrap();
        let updated = client
            .update_thread(
                "at:space/did:plc:sp1/th-1",
                "did:web:api.colibri.social",
                Some("Renamed"),
                Some(true),
                Some(true),
            )
            .unwrap();
        assert_eq!(updated.name, "Renamed");
        assert!(updated.is_closed);
        assert!(updated.is_locked);
        assert!(updated.can_close && updated.can_lock && updated.can_delete);
        client
            .delete_thread("at:space/did:plc:sp1/th-1", "did:web:api.colibri.social")
            .unwrap();

        drop(client);
        drop(join);

        let calls = log.lock().unwrap();
        assert!(calls.iter().any(|(m, p, b)| m == "POST"
            && p == "/xrpc/com.atproto.space.putRecord"
            && b.contains(r#""collection":"social.colibri.beta.thread.follow""#)
            && b.contains(r#""rkey":"self""#)));
        assert!(calls.iter().any(|(m, p, b)| m == "POST"
            && p == "/xrpc/com.atproto.space.deleteRecord"
            && b.contains(r#""collection":"social.colibri.beta.thread.follow""#)
            && b.contains(r#""rkey":"self""#)));
        assert!(calls.iter().any(|(m, p, b)| m == "POST"
            && p == "/xrpc/social.colibri.beta.thread.update"
            && b.contains(r#""closed":true"#)
            && b.contains(r#""locked":true"#)));
        assert!(calls.iter().any(|(m, p, b)| m == "POST"
            && p == "/xrpc/social.colibri.beta.thread.delete"
            && b.contains(r#""thread":"at:space/did:plc:sp1/th-1""#)));

        // WebSocket `#threadEvent` parsing
        let create_frame = r#"{"$type":"social.colibri.beta.sync.defs#threadEvent","event":"create","community":"did:plc:sp1","channel":"at:space/did:plc:sp1/ch-1","thread":{"space":"at:space/did:plc:sp1/th-9","channel":"at:space/did:plc:sp1/ch-1","community":"did:plc:sp1","name":"Live Thread","messageCount":1}}"#;
        match parse_sync_frame(create_frame, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::ThreadUpserted { space_id, thread } => {
                assert_eq!(space_id, "did:plc:sp1");
                assert_eq!(thread.id, "at:space/did:plc:sp1/th-9");
                assert_eq!(thread.name, "Live Thread");
            }
            other => panic!("unexpected update: {other:?}"),
        }
        let delete_frame = r#"{"$type":"social.colibri.beta.sync.defs#threadEvent","event":"delete","community":"did:plc:sp1","space":"at:space/did:plc:sp1/th-9"}"#;
        match parse_sync_frame(delete_frame, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::ThreadDeleted {
                space_id,
                thread_id,
            } => {
                assert_eq!(space_id, "did:plc:sp1");
                assert_eq!(thread_id, "at:space/did:plc:sp1/th-9");
            }
            other => panic!("unexpected update: {other:?}"),
        }
        let activity_frame = r#"{"$type":"social.colibri.beta.sync.defs#threadEvent","event":"activity","community":"did:plc:sp1","space":"at:space/did:plc:sp1/th-9","lastActivityAt":"2026-12-30T13:00:00Z"}"#;
        match parse_sync_frame(activity_frame, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::ThreadActivity {
                space_id,
                thread_id,
                last_activity_at,
            } => {
                assert_eq!(space_id, "did:plc:sp1");
                assert_eq!(thread_id, "at:space/did:plc:sp1/th-9");
                assert_eq!(last_activity_at, "2026-12-30T13:00:00Z");
            }
            other => panic!("unexpected update: {other:?}"),
        }
    }

    #[test]
    fn list_reactions_parses_reactors_and_bridged_reactors() {
        let log = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let log_srv = Arc::clone(&log);
        let (base_url, join) = spawn_mock_http(move |method, path, _headers, _body| {
            log_srv.lock().unwrap().push((method.to_string(), path.to_string()));
            let clean = path.split('?').next().unwrap_or(path);
            match (method, clean) {
                ("GET", "/xrpc/social.colibri.beta.channel.listReactions") => (
                    200,
                    vec![],
                    r#"{"reactions":[{"emoji":"🔥","count":3,"viewerReacted":true,"reactors":["did:plc:me","did:plc:bob"],"bridgedReactors":[{"registration":"tid1","platform":"Discord","remoteId":"u42","name":"mina"}]}]}"#.into(),
                ),
                _ => (404, vec![], r#"{"error":"NotFound"}"#.into()),
            }
        });

        let http = build_http_client().unwrap();
        let session = PersistedSession {
            did: "did:plc:me".into(),
            handle: "me.dplc.rip".into(),
            display_name: "Me".into(),
            avatar_url: None,
            description: String::new(),
            pronouns: String::new(),
            accent_color: None,
            banner_color: None,
            sync_bluesky: false,
            online_state: "online".into(),
            status_text: String::new(),
            status_emoji: String::new(),
            pds_url: base_url,
            appview_url: DEFAULT_APPVIEW_URL.into(),
            credentials: AuthCredentials::AppPassword {
                access_jwt: "jwt".into(),
                refresh_jwt: "rjwt".into(),
            },
        };
        let client = ColibriClient::with_http(http, session);
        let reactions = client
            .list_reactions(
                "at:space/did:plc:sp1/ch-1",
                "did:web:api.colibri.social",
                "did:plc:alice",
                "tid-1",
                Some("🔥"),
            )
            .unwrap();
        assert_eq!(reactions.len(), 1);
        assert_eq!(reactions[0].emoji, "🔥");
        assert_eq!(reactions[0].count, 3);
        assert!(reactions[0].reacted_by_me);
        assert_eq!(reactions[0].reactors, vec!["did:plc:me", "did:plc:bob"]);
        assert_eq!(reactions[0].bridged_reactors.len(), 1);
        assert_eq!(reactions[0].bridged_reactors[0].platform, "Discord");
        assert_eq!(reactions[0].bridged_reactors[0].name, "mina");
        drop(client);
        drop(join);

        let calls = log.lock().unwrap();
        assert!(calls.iter().any(|(m, p)| m == "GET"
            && p.starts_with("/xrpc/social.colibri.beta.channel.listReactions?")
            && p.contains("messageAuthor=did%3Aplc%3Aalice")
            && p.contains("messageRkey=tid-1")));
    }

    #[test]
    fn member_and_thread_pagination_passes_and_returns_cursor() {
        let log = Arc::new(Mutex::new(Vec::<String>::new()));
        let log_srv = Arc::clone(&log);
        let (base_url, join) = spawn_mock_http(move |method, path, _headers, _body| {
            log_srv.lock().unwrap().push(path.to_string());
            let clean = path.split('?').next().unwrap_or(path);
            match (method, clean) {
                ("GET", "/xrpc/social.colibri.beta.community.listMembers") => {
                    if path.contains("cursor=m-next") {
                        (
                            200,
                            vec![],
                            r#"{"members":[{"actor":{"did":"did:plc:m2","handle":"m2.bsky.social","displayName":"M2"}}]}"#.into(),
                        )
                    } else {
                        (
                            200,
                            vec![],
                            r#"{"cursor":"m-next","members":[{"actor":{"did":"did:plc:m1","handle":"m1.bsky.social","displayName":"M1"}}]}"#.into(),
                        )
                    }
                }
                ("GET", "/xrpc/social.colibri.beta.thread.listThreads") => {
                    if path.contains("cursor=t-next") {
                        (
                            200,
                            vec![],
                            r#"{"threads":[{"space":"at:space/did:plc:sp1/th-2","channel":"at:space/did:plc:sp1/ch-1","community":"did:plc:sp1","name":"Page 2","messageCount":1}]}"#.into(),
                        )
                    } else {
                        (
                            200,
                            vec![],
                            r#"{"cursor":"t-next","threads":[{"space":"at:space/did:plc:sp1/th-1","channel":"at:space/did:plc:sp1/ch-1","community":"did:plc:sp1","name":"Page 1","messageCount":2}]}"#.into(),
                        )
                    }
                }
                _ => (404, vec![], r#"{"error":"NotFound"}"#.into()),
            }
        });

        let http = build_http_client().unwrap();
        let session = PersistedSession {
            did: "did:plc:me".into(),
            handle: "me.dplc.rip".into(),
            display_name: "Me".into(),
            avatar_url: None,
            description: String::new(),
            pronouns: String::new(),
            accent_color: None,
            banner_color: None,
            sync_bluesky: false,
            online_state: "online".into(),
            status_text: String::new(),
            status_emoji: String::new(),
            pds_url: base_url,
            appview_url: DEFAULT_APPVIEW_URL.into(),
            credentials: AuthCredentials::AppPassword {
                access_jwt: "jwt".into(),
                refresh_jwt: "rjwt".into(),
            },
        };
        let client = ColibriClient::with_http(http, session);

        let m1 = client
            .list_members_page("did:plc:sp1", "did:web:api.colibri.social", 100, None)
            .unwrap();
        assert_eq!(m1.members.len(), 1);
        assert_eq!(m1.cursor.as_deref(), Some("m-next"));
        let m2 = client
            .list_members_page(
                "did:plc:sp1",
                "did:web:api.colibri.social",
                100,
                m1.cursor.as_deref(),
            )
            .unwrap();
        assert_eq!(m2.members[0].did, "did:plc:m2");
        assert!(m2.cursor.is_none());

        let t1 = client
            .list_threads_page("did:plc:sp1", "did:web:api.colibri.social", None, 100, None)
            .unwrap();
        assert_eq!(t1.threads.len(), 1);
        assert_eq!(t1.cursor.as_deref(), Some("t-next"));
        let t2 = client
            .list_threads_page(
                "did:plc:sp1",
                "did:web:api.colibri.social",
                None,
                100,
                t1.cursor.as_deref(),
            )
            .unwrap();
        assert_eq!(t2.threads[0].name, "Page 2");
        assert!(t2.cursor.is_none());

        drop(client);
        drop(join);
    }

    #[test]
    fn actor_profile_and_typing_presence_sync_frames() {
        let (base_url, join) = spawn_mock_http(move |method, path, _headers, _body| {
            let clean = path.split('?').next().unwrap_or(path);
            match (method, clean) {
                ("GET", "/xrpc/social.colibri.beta.actor.getProfile") => (
                    200,
                    vec![],
                    r##"{"profile":{"did":"did:plc:alice","handle":"alice.colibri.social","displayName":"Alice","description":"Hi there","pronouns":"she/her","theme":{"accentColor":"#d97736","bannerColor":"#1e1f22"},"presence":{"onlineState":"away","status":{"text":"Coffee","emoji":"☕"}}}}"##.into(),
                ),
                _ => (404, vec![], r#"{"error":"NotFound"}"#.into()),
            }
        });
        let http = build_http_client().unwrap();
        let session = PersistedSession {
            did: "did:plc:me".into(),
            handle: "me.dplc.rip".into(),
            display_name: "Me".into(),
            avatar_url: None,
            description: String::new(),
            pronouns: String::new(),
            accent_color: None,
            banner_color: None,
            sync_bluesky: false,
            online_state: "online".into(),
            status_text: String::new(),
            status_emoji: String::new(),
            pds_url: base_url,
            appview_url: DEFAULT_APPVIEW_URL.into(),
            credentials: AuthCredentials::AppPassword {
                access_jwt: "jwt".into(),
                refresh_jwt: "rjwt".into(),
            },
        };
        let client = ColibriClient::with_http(http, session);
        let p = client.get_actor_profile("did:plc:alice").unwrap();
        assert_eq!(p.did, "did:plc:alice");
        assert_eq!(p.display_name, "Alice");
        assert_eq!(p.pronouns, "she/her");
        assert_eq!(p.online_state, "away");
        assert_eq!(p.status_text, "Coffee");
        assert_eq!(p.status_emoji, "☕");
        // Verify active session was NOT overwritten.
        assert_eq!(client.current_session().did, "did:plc:me");
        drop(client);
        drop(join);

        let typing = r#"{"$type":"social.colibri.beta.sync.defs#typingEvent","did":"did:plc:alice","channel":"at:space/did:plc:sp1/ch-1"}"#;
        match parse_sync_frame(typing, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::Typing { channel_id, did } => {
                assert_eq!(channel_id, "at:space/did:plc:sp1/ch-1");
                assert_eq!(did, "did:plc:alice");
            }
            other => panic!("unexpected: {other:?}"),
        }

        let presence = r#"{"$type":"social.colibri.beta.sync.defs#presenceEvent","did":"did:plc:alice","presence":{"onlineState":"dnd","status":{"text":"Focus","emoji":"🎧"}}}"#;
        match parse_sync_frame(presence, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::PresenceChanged {
                did,
                online_state,
                status_text,
                status_emoji,
            } => {
                assert_eq!(did, "did:plc:alice");
                assert_eq!(online_state, "dnd");
                assert_eq!(status_text, "Focus");
                assert_eq!(status_emoji, "🎧");
            }
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn unread_status_put_read_cursors_and_sync_frame() {
        let log = Arc::new(Mutex::new(Vec::<(String, String, String)>::new()));
        let log_srv = Arc::clone(&log);
        let (base_url, join) = spawn_mock_http(move |method, path, _headers, body| {
            log_srv
                .lock()
                .unwrap()
                .push((method.to_string(), path.to_string(), body.to_string()));
            let clean = path.split('?').next().unwrap_or(path);
            match (method, clean) {
                ("GET", "/xrpc/social.colibri.beta.channel.listUnreadStatus") => (
                    200,
                    vec![],
                    r#"{"statuses":[{"channel":"at:space/did:plc:sp1/ch-1","hasUnread":true,"unreadMentions":2,"cursor":"tid-cur-1"}]}"#.into(),
                ),
                ("POST", "/xrpc/social.colibri.beta.channel.putReadCursors") => (
                    200,
                    vec![],
                    r#"{"statuses":[{"channel":"at:space/did:plc:sp1/ch-1","hasUnread":false,"unreadMentions":0,"cursor":"tid-cur-2"}]}"#.into(),
                ),
                _ => (404, vec![], r#"{"error":"NotFound"}"#.into()),
            }
        });

        let http = build_http_client().unwrap();
        let session = PersistedSession {
            did: "did:plc:me".into(),
            handle: "me.dplc.rip".into(),
            display_name: "Me".into(),
            avatar_url: None,
            description: String::new(),
            pronouns: String::new(),
            accent_color: None,
            banner_color: None,
            sync_bluesky: false,
            online_state: "online".into(),
            status_text: String::new(),
            status_emoji: String::new(),
            pds_url: base_url,
            appview_url: DEFAULT_APPVIEW_URL.into(),
            credentials: AuthCredentials::AppPassword {
                access_jwt: "jwt".into(),
                refresh_jwt: "rjwt".into(),
            },
        };
        let client = ColibriClient::with_http(http, session);
        let statuses = client
            .list_unread_status(Some("did:plc:sp1"), "did:web:api.colibri.social")
            .unwrap();
        assert_eq!(statuses.len(), 1);
        assert!(statuses[0].has_unread);
        assert_eq!(statuses[0].unread_mentions, 2);
        assert_eq!(statuses[0].cursor.as_deref(), Some("tid-cur-1"));

        let updated = client
            .put_read_cursors(
                "did:plc:sp1",
                "did:web:api.colibri.social",
                &[("at:space/did:plc:sp1/ch-1", "tid-cur-2")],
            )
            .unwrap();
        assert!(!updated[0].has_unread);
        assert_eq!(updated[0].cursor.as_deref(), Some("tid-cur-2"));
        drop(client);
        drop(join);

        let calls = log.lock().unwrap();
        assert!(calls.iter().any(|(m, p, b)| m == "POST"
            && p == "/xrpc/social.colibri.beta.channel.putReadCursors"
            && b.contains(r#""channel":"ch-1""#)
            && b.contains(r#""cursor":"tid-cur-2""#)));

        let frame = r#"{"$type":"social.colibri.beta.sync.defs#readCursorEvent","community":"did:plc:sp1","cursors":[{"channel":"ch-1","cursor":"tid-cur-3"}]}"#;
        match parse_sync_frame(frame, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::ReadCursorUpdated { space_id, cursors } => {
                assert_eq!(space_id, "did:plc:sp1");
                assert_eq!(cursors, vec![("ch-1".to_string(), "tid-cur-3".to_string())]);
            }
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn leave_and_create_invitation_endpoints_work() {
        let log = Arc::new(Mutex::new(Vec::<(String, String, String)>::new()));
        let log_srv = Arc::clone(&log);
        let (base_url, join) = spawn_mock_http(move |method, path, _headers, body| {
            log_srv
                .lock()
                .unwrap()
                .push((method.to_string(), path.to_string(), body.to_string()));
            let clean = path.split('?').next().unwrap_or(path);
            match (method, clean) {
                ("POST", "/xrpc/social.colibri.beta.community.createInvitation") => (
                    200,
                    vec![],
                    r#"{"invitation":{"code":"inv-xyz789"}}"#.into(),
                ),
                ("POST", "/xrpc/social.colibri.beta.community.leave") => (200, vec![], "{}".into()),
                _ => (404, vec![], r#"{"error":"NotFound"}"#.into()),
            }
        });

        let http = build_http_client().unwrap();
        let session = PersistedSession {
            did: "did:plc:me".into(),
            handle: "me.dplc.rip".into(),
            display_name: "Me".into(),
            avatar_url: None,
            description: String::new(),
            pronouns: String::new(),
            accent_color: None,
            banner_color: None,
            sync_bluesky: false,
            online_state: "online".into(),
            status_text: String::new(),
            status_emoji: String::new(),
            pds_url: base_url,
            appview_url: DEFAULT_APPVIEW_URL.into(),
            credentials: AuthCredentials::AppPassword {
                access_jwt: "jwt".into(),
                refresh_jwt: "rjwt".into(),
            },
        };
        let client = ColibriClient::with_http(http, session);
        let code = client.create_invitation("did:plc:sp1").unwrap();
        assert_eq!(code, "inv-xyz789");
        client.leave_community("did:plc:sp1").unwrap();
        drop(client);
        drop(join);

        let calls = log.lock().unwrap();
        assert!(calls.iter().any(|(m, p, b)| m == "POST"
            && p == "/xrpc/social.colibri.beta.community.createInvitation"
            && b.contains(r#""community":"did:plc:sp1""#)));
        assert!(calls.iter().any(|(m, p, b)| m == "POST"
            && p == "/xrpc/social.colibri.beta.community.leave"
            && b.contains(r#""community":"did:plc:sp1""#)));
    }

    #[test]
    fn raw_embed_parses_bluesky_post_and_og_preview_fields() {
        let og_json = r##"{
            "uri": "at://did:plc:a/social.colibri.beta.message/m1",
            "rkey": "m1",
            "channel": "at:space/did:plc:sp1/ch-1",
            "author": { "did": "did:plc:a", "handle": "a.bsky.social", "displayName": "Alice" },
            "text": "check https://example.com/post",
            "createdAt": "2026-12-30T10:00:00Z",
            "embeds": [{
                "uri": "https://example.com/post",
                "title": "Cool Article",
                "description": "Short OG summary",
                "siteName": "Example",
                "themeColor": "#0ea5e9",
                "image": { "url": "https://example.com/og.png", "width": 1200, "height": 630, "alt": "OG" }
            }]
        }"##;
        let og_parsed: atproto_client::RawMessageView = serde_json::from_str(og_json).unwrap();
        let og_msg = atproto_client::map_raw_message(og_parsed, "did:plc:me", DEFAULT_APPVIEW_URL);
        let og_att = og_msg.attachment.unwrap();
        assert_eq!(og_att.title, "Cool Article");
        assert_eq!(og_att.subtitle, "Short OG summary");
        assert_eq!(og_att.site_name.as_deref(), Some("Example"));
        assert_eq!(og_att.preview_url.as_deref(), Some("https://example.com/og.png"));
        assert_eq!(og_att.width, Some(1200));
        assert_eq!(og_att.height, Some(630));
        assert_eq!(og_att.accent_color, 0x0ea5e9);

        let bsky_json = r##"{
            "uri": "at://did:plc:a/social.colibri.beta.message/m2",
            "rkey": "m2",
            "channel": "at:space/did:plc:sp1/ch-1",
            "author": { "did": "did:plc:a", "handle": "a.bsky.social", "displayName": "Alice" },
            "text": "https://bsky.app/profile/bob.bsky.social/post/3k",
            "createdAt": "2026-12-30T10:01:00Z",
            "embeds": [{
                "uri": "https://bsky.app/profile/bob.bsky.social/post/3k",
                "provider": { "name": "Bluesky" },
                "author": { "name": "Bob", "handle": "bob.bsky.social", "avatar": "https://cdn.bsky.app/av.jpg" },
                "media": [{ "kind": "image", "url": "https://cdn.bsky.app/pic.jpg", "width": 800, "height": 600, "alt": "Pic" }],
                "post": {
                    "sensitive": true,
                    "body": [{ "spans": [{ "text": "Hello from " }, { "text": "Bluesky" }] }]
                }
            }]
        }"##;
        let bsky_parsed: atproto_client::RawMessageView = serde_json::from_str(bsky_json).unwrap();
        let bsky_msg =
            atproto_client::map_raw_message(bsky_parsed, "did:plc:me", DEFAULT_APPVIEW_URL);
        let bsky_att = bsky_msg.attachment.unwrap();
        assert_eq!(bsky_att.site_name.as_deref(), Some("Bluesky"));
        assert_eq!(bsky_att.author_name.as_deref(), Some("Bob · @bob.bsky.social"));
        assert_eq!(bsky_att.author_avatar_url.as_deref(), Some("https://cdn.bsky.app/av.jpg"));
        assert_eq!(bsky_att.subtitle, "Hello from Bluesky");
        assert_eq!(bsky_att.preview_url.as_deref(), Some("https://cdn.bsky.app/pic.jpg"));
        assert!(bsky_att.spoiler);
    }

    #[test]
    fn audio_and_file_attachments_parse_correctly() {
        let raw_json = r#"{
            "uri": "at://did:plc:a/social.colibri.beta.message/m3",
            "rkey": "m3",
            "channel": "at:space/did:plc:sp1/ch-1",
            "author": { "did": "did:plc:a", "handle": "a.bsky.social", "displayName": "Alice" },
            "text": "files",
            "createdAt": "2026-12-30T10:02:00Z",
            "attachments": [
                { "name": "track.mp3", "mimeType": "audio/mpeg", "size": 4096, "url": "https://cdn.example.com/track.mp3" },
                { "name": "notes.pdf", "mimeType": "application/pdf", "size": 2048, "url": "https://cdn.example.com/notes.pdf" }
            ]
        }"#;
        let parsed: atproto_client::RawMessageView = serde_json::from_str(raw_json).unwrap();
        let msg = atproto_client::map_raw_message(parsed, "did:plc:me", DEFAULT_APPVIEW_URL);
        assert_eq!(msg.attachments.len(), 2);
        assert_eq!(msg.attachments[0].kind, AttachmentKind::Audio);
        assert_eq!(msg.attachments[0].title, "track.mp3");
        assert_eq!(msg.attachments[0].subtitle, "audio/mpeg · 4 KB");
        assert_eq!(msg.attachments[1].kind, AttachmentKind::File);
        assert_eq!(msg.attachments[1].title, "notes.pdf");
        assert_eq!(msg.attachments[1].subtitle, "application/pdf · 2 KB");
    }

    #[test]
    fn notification_endpoints_parse_list_unread_seen_and_clear() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{addr}");

        let server = std::thread::spawn(move || {
            for _ in 0..4 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 4096];
                let n = std::io::Read::read(&mut stream, &mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let body = if req.contains("listNotifications") {
                    r#"{
                        "cursor": "next-1",
                        "notifications": [{
                            "id": "n1",
                            "kind": "mention",
                            "author": { "did": "did:plc:alice", "handle": "alice.bsky.social", "displayName": "Alice" },
                            "channel": "at:space/did:plc:sp1/ch-gen",
                            "community": "did:plc:sp1",
                            "message": {
                                "uri": "at://did:plc:alice/social.colibri.beta.message/m9",
                                "rkey": "m9",
                                "channel": "at:space/did:plc:sp1/ch-gen",
                                "author": { "did": "did:plc:alice", "handle": "alice.bsky.social", "displayName": "Alice" },
                                "text": "ping @me",
                                "facets": [{
                                    "index": { "byteStart": 5, "byteEnd": 8 },
                                    "features": [{ "$type": "social.colibri.richtext.facet#mention", "did": "did:plc:me" }]
                                }],
                                "createdAt": "2026-12-30T20:00:00Z"
                            },
                            "indexedAt": "2026-12-30T20:00:01Z"
                        }]
                    }"#
                } else if req.contains("getUnreadCount") {
                    r#"{"count": 3}"#
                } else if req.contains("updateSeen") {
                    r#"{"unread": 0}"#
                } else if req.contains("notification.clear") {
                    r#"{"clearedAt": "2026-12-31T00:00:00Z", "unread": 0}"#
                } else {
                    r#"{}"#
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = std::io::Write::write_all(&mut stream, resp.as_bytes());
            }
        });

        let session = PersistedSession {
            did: "did:plc:me".into(),
            handle: "me.bsky.social".into(),
            display_name: "Me".into(),
            avatar_url: None,
            description: String::new(),
            pronouns: String::new(),
            accent_color: None,
            banner_color: None,
            sync_bluesky: false,
            online_state: "online".into(),
            status_text: String::new(),
            status_emoji: String::new(),
            pds_url: base_url.clone(),
            appview_url: base_url,
            credentials: auth::AuthCredentials::AppPassword {
                access_jwt: "jwt".into(),
                refresh_jwt: "rjwt".into(),
            },
        };
        let client = ColibriClient::new(session).unwrap();
        let page = client.list_notifications(50, None).unwrap();
        assert_eq!(page.cursor.as_deref(), Some("next-1"));
        assert_eq!(page.notifications.len(), 1);
        assert_eq!(page.notifications[0].id, "n1");
        assert_eq!(page.notifications[0].kind, "mention");
        assert_eq!(page.notifications[0].message_id.as_deref(), Some("m9"));
        assert_eq!(page.notifications[0].message_text, "ping @me");
        assert_eq!(page.notifications[0].facets.len(), 1);

        assert_eq!(client.get_unread_notification_count().unwrap(), 3);
        assert_eq!(
            client.mark_notifications_seen("2026-12-31T00:00:00Z").unwrap(),
            0
        );
        assert_eq!(client.clear_notifications("2026-12-31T00:00:00Z").unwrap(), 0);
        let _ = server.join();
    }

    #[test]
    fn admin_endpoints_cover_channels_categories_moderation_roles_and_applications() {
        let log = Arc::new(Mutex::new(Vec::<(String, String, String)>::new()));
        let log_srv = Arc::clone(&log);
        let (base_url, join) = spawn_mock_http(move |method, path, _headers, body| {
            log_srv
                .lock()
                .unwrap()
                .push((method.to_string(), path.to_string(), body.to_string()));
            let clean = path.split('?').next().unwrap_or(path);
            match (method, clean) {
                ("POST", "/xrpc/social.colibri.beta.community.update") => (
                    200,
                    vec![],
                    r#"{"community":{"did":"did:plc:sp1","handle":"sp.bsky","name":"Renamed","description":"New","managingApp":"did:web:api.colibri.social","memberCount":5,"requiresApprovalToJoin":true,"linkEmbeds":false,"viewer":{"isOwner":true,"permissions":["community.admin"]}}}"#.into(),
                ),
                ("GET", "/xrpc/social.colibri.beta.community.listCategories") => (
                    200,
                    vec![],
                    r#"{"categories":[{"rkey":"cat-1","name":"General","position":0}]}"#.into(),
                ),
                ("POST", "/xrpc/social.colibri.beta.channel.create") => (
                    200,
                    vec![],
                    r#"{"channel":{"space":"at:space/did:plc:sp1/ch-new","type":"social.colibri.beta.channel.voice","name":"lounge","description":"Hangout"}}"#.into(),
                ),
                ("POST", "/xrpc/social.colibri.beta.channel.update") => (
                    200,
                    vec![],
                    r#"{"channel":{"space":"at:space/did:plc:sp1/ch-new","type":"social.colibri.beta.channel.voice","name":"chill","description":"Updated"}}"#.into(),
                ),
                ("POST", "/xrpc/social.colibri.beta.channel.delete")
                | ("POST", "/xrpc/social.colibri.beta.category.delete")
                | ("POST", "/xrpc/social.colibri.beta.community.deleteInvitation")
                | ("POST", "/xrpc/social.colibri.beta.community.kick")
                | ("POST", "/xrpc/social.colibri.beta.community.ban")
                | ("POST", "/xrpc/social.colibri.beta.community.unban")
                | ("POST", "/xrpc/social.colibri.beta.role.delete")
                | ("POST", "/xrpc/social.colibri.beta.community.dismissApplication") => {
                    (200, vec![], r#"{}"#.into())
                }
                ("POST", "/xrpc/social.colibri.beta.category.create") => (
                    200,
                    vec![],
                    r#"{"category":{"rkey":"cat-2","name":"Voice","position":1}}"#.into(),
                ),
                ("POST", "/xrpc/social.colibri.beta.category.update") => (
                    200,
                    vec![],
                    r#"{"category":{"rkey":"cat-2","name":"Audio","position":1}}"#.into(),
                ),
                ("GET", "/xrpc/social.colibri.beta.community.listInvitations") => (
                    200,
                    vec![],
                    r#"{"invitations":[{"code":"ABC123","createdBy":"did:plc:me","active":true,"createdAt":"2026-12-30T00:00:00Z","uses":2,"maxUses":10,"skipApproval":false}]}"#.into(),
                ),
                ("GET", "/xrpc/social.colibri.beta.community.listBans") => (
                    200,
                    vec![],
                    r#"{"bans":[{"actor":{"did":"did:plc:bad","handle":"bad.bsky","displayName":"Bad"},"reason":"spam","bannedBy":"did:plc:me","bannedAt":"2026-12-30T01:00:00Z"}]}"#.into(),
                ),
                ("GET", "/xrpc/social.colibri.beta.community.listModerationLog") => (
                    200,
                    vec![],
                    r#"{"entries":[{"rkey":"e1","action":"ban","subject":{"did":"did:plc:bad","handle":"bad.bsky","displayName":"Bad"},"reason":"spam","createdBy":"did:plc:me","createdAt":"2026-12-30T01:00:00Z"}]}"#.into(),
                ),
                ("GET", "/xrpc/social.colibri.beta.community.listRoles") => (
                    200,
                    vec![],
                    r##"{"roles":[{"rkey":"r1","name":"Mod","color":"#5865F2","permissions":["member.kick"],"position":10,"hoisted":true,"mentionable":true,"protected":false,"default":false,"memberCount":1}]}"##.into(),
                ),
                ("POST", "/xrpc/social.colibri.beta.role.create") => (
                    200,
                    vec![],
                    r##"{"role":{"rkey":"r2","name":"Helper","color":"#23A55A","permissions":["approval.manage"],"position":5,"hoisted":false,"mentionable":true,"protected":false,"default":false,"memberCount":0}}"##.into(),
                ),
                ("POST", "/xrpc/social.colibri.beta.role.update") => (
                    200,
                    vec![],
                    r##"{"role":{"rkey":"r2","name":"Helper+","color":"#23A55A","permissions":["approval.manage"],"position":5,"hoisted":true,"mentionable":true,"protected":false,"default":false,"memberCount":0}}"##.into(),
                ),
                ("POST", "/xrpc/social.colibri.beta.community.setMemberRoles") => {
                    (200, vec![], r#"{"member":{"roles":["r1","r2"]}}"#.into())
                }
                ("GET", "/xrpc/social.colibri.beta.community.listApplications") => (
                    200,
                    vec![],
                    r#"{"applications":[{"actor":{"did":"did:plc:app","handle":"app.bsky","displayName":"Applicant"},"createdAt":"2026-12-30T02:00:00Z","dismissed":false}]}"#.into(),
                ),
                ("POST", "/xrpc/social.colibri.beta.community.approveApplication") => {
                    (200, vec![], r#"{"member":{"roles":["members"]}}"#.into())
                }
                _ => (404, vec![], r#"{"error":"NotFound"}"#.into()),
            }
        });

        let http = build_http_client().unwrap();
        let session = PersistedSession {
            did: "did:plc:me".into(),
            handle: "me.dplc.rip".into(),
            display_name: "Me".into(),
            avatar_url: None,
            description: String::new(),
            pronouns: String::new(),
            accent_color: None,
            banner_color: None,
            sync_bluesky: false,
            online_state: "online".into(),
            status_text: String::new(),
            status_emoji: String::new(),
            pds_url: base_url,
            appview_url: DEFAULT_APPVIEW_URL.into(),
            credentials: AuthCredentials::AppPassword {
                access_jwt: "jwt".into(),
                refresh_jwt: "rjwt".into(),
            },
        };
        let client = ColibriClient::with_http(http, session);
        let sp = client
            .update_community("did:plc:sp1", "", Some("Renamed"), Some("New"), Some(true), Some(false))
            .unwrap();
        assert_eq!(sp.name, "Renamed");
        assert!(sp.requires_approval_to_join);
        assert!(!sp.link_embeds);
        assert!(sp.is_owner);

        let cats = client.list_categories("did:plc:sp1", "").unwrap();
        assert_eq!(cats[0].rkey, "cat-1");
        let ch = client
            .create_channel("did:plc:sp1", "", "lounge", ChannelKind::Voice, Some("cat-1"), Some("Hangout"))
            .unwrap();
        assert_eq!(ch.kind, ChannelKind::Voice);
        let ch2 = client
            .update_channel(&ch.id, "", Some("chill"), Some("Updated"), None, true)
            .unwrap();
        assert_eq!(ch2.name, "chill");
        client.delete_channel(&ch.id, "").unwrap();

        let c2 = client.create_category("did:plc:sp1", "", "Voice").unwrap();
        assert_eq!(c2.rkey, "cat-2");
        let c3 = client.update_category("did:plc:sp1", "", "cat-2", "Audio").unwrap();
        assert_eq!(c3.name, "Audio");
        client.delete_category("did:plc:sp1", "", "cat-2").unwrap();

        let invs = client.list_invitations("did:plc:sp1", "").unwrap();
        assert_eq!(invs[0].code, "ABC123");
        client.delete_invitation("did:plc:sp1", "", "ABC123").unwrap();

        client.kick_member("did:plc:sp1", "", "did:plc:bad", Some("bye")).unwrap();
        client.ban_member("did:plc:sp1", "", "did:plc:bad", Some("spam"), Some("lastDay")).unwrap();
        client.unban_member("did:plc:sp1", "", "did:plc:bad", None).unwrap();
        assert_eq!(client.list_bans("did:plc:sp1", "").unwrap()[0].did, "did:plc:bad");
        assert_eq!(client.list_moderation_log("did:plc:sp1", "").unwrap()[0].action, "ban");

        let roles = client.list_roles("did:plc:sp1", "").unwrap();
        assert_eq!(roles[0].name, "Mod");
        let r2 = client
            .create_role("did:plc:sp1", "", "Helper", Some("#23A55A"), &["approval.manage".into()], false, true)
            .unwrap();
        assert_eq!(r2.rkey, "r2");
        let r3 = client
            .update_role("did:plc:sp1", "", "r2", Some("Helper+"), None, None, Some(true), None)
            .unwrap();
        assert!(r3.hoisted);
        client.delete_role("did:plc:sp1", "", "r2").unwrap();
        assert_eq!(
            client
                .set_member_roles("did:plc:sp1", "", "did:plc:u", &["r1".into(), "r2".into()])
                .unwrap()
                .len(),
            2
        );

        let apps = client.list_applications("did:plc:sp1", "", false).unwrap();
        assert_eq!(apps[0].did, "did:plc:app");
        client.approve_application("did:plc:sp1", "", "did:plc:app").unwrap();
        client.dismiss_application("did:plc:sp1", "", "did:plc:app").unwrap();

        drop(client);
        drop(join);
        let calls = log.lock().unwrap();
        assert!(calls.iter().any(|(m, p, b)| m == "POST"
            && p == "/xrpc/social.colibri.beta.community.ban"
            && b.contains(r#""hideMessages":"lastDay""#)));
    }

    #[test]
    fn parse_sync_frame_handles_community_admin_inbox_and_emoji_events() {
        let comm = r#"{"$type":"social.colibri.beta.sync.defs#communityEvent","event":"update","community":"did:plc:sp1","view":{"did":"did:plc:sp1","handle":"sp1.colibri.social","name":"Renamed","managingApp":"did:web:app.colibri.social","requiresApprovalToJoin":true,"linkEmbeds":false,"viewer":{"isOwner":true,"permissions":["role.manage"]}}}"#;
        match parse_sync_frame(comm, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::CommunityUpserted { space } => {
                assert_eq!(space.id, "did:plc:sp1");
                assert_eq!(space.name, "Renamed");
                assert!(space.requires_approval_to_join);
                assert!(!space.link_embeds);
                assert!(space.is_owner);
            }
            other => panic!("unexpected community event: {other:?}"),
        }

        let ch = r#"{"$type":"social.colibri.beta.sync.defs#channelEvent","event":"update","community":"did:plc:sp1","channel":{"space":"at:space/did:plc:sp1/ch-1","type":"social.colibri.beta.channel.text","name":"announcements","description":"New topic","category":"cat-1","viewer":{"canPost":false}}}"#;
        match parse_sync_frame(ch, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::ChannelUpserted { space_id, channel } => {
                assert_eq!(space_id, "did:plc:sp1");
                assert_eq!(channel.name, "announcements");
                assert_eq!(channel.topic, "New topic");
                assert_eq!(channel.category_id.as_deref(), Some("cat-1"));
                assert!(!channel.can_post);
            }
            other => panic!("unexpected channel event: {other:?}"),
        }

        let cat = r#"{"$type":"social.colibri.beta.sync.defs#categoryEvent","event":"update","community":"did:plc:sp1","category":{"rkey":"cat-1","name":"Info","channels":[{"space":"at:space/did:plc:sp1/ch-1","type":"social.colibri.beta.channel.text","name":"rules","viewer":{"canPost":true}}]}}"#;
        match parse_sync_frame(cat, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::CategoryChanged {
                space_id,
                event,
                rkey,
                name,
                channels,
            } => {
                assert_eq!(space_id, "did:plc:sp1");
                assert_eq!(event, "update");
                assert_eq!(rkey.as_deref(), Some("cat-1"));
                assert_eq!(name.as_deref(), Some("Info"));
                assert_eq!(channels.len(), 1);
                assert_eq!(channels[0].name, "rules");
            }
            other => panic!("unexpected category event: {other:?}"),
        }

        let role = r##"{"$type":"social.colibri.beta.sync.defs#roleEvent","event":"update","community":"did:plc:sp1","role":{"rkey":"r-mod","name":"Mods","color":"#00ff00","permissions":["member.kick"],"position":5}}"##;
        match parse_sync_frame(role, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::RoleUpserted { space_id, role } => {
                assert_eq!(space_id, "did:plc:sp1");
                assert_eq!(role.rkey, "r-mod");
                assert_eq!(role.position, 5);
            }
            other => panic!("unexpected role event: {other:?}"),
        }

        let member = r#"{"$type":"social.colibri.beta.sync.defs#memberEvent","event":"update","community":"did:plc:sp1","member":{"actor":{"did":"did:plc:u","handle":"u.bsky.social","displayName":"User"},"roles":["r-mod"],"joinedAt":"2026-12-31T00:00:00Z"}}"#;
        match parse_sync_frame(member, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::MemberChanged {
                space_id,
                event,
                member,
                subject_did,
            } => {
                assert_eq!(space_id, "did:plc:sp1");
                assert_eq!(event, "update");
                assert_eq!(subject_did.as_deref(), Some("did:plc:u"));
                assert_eq!(member.unwrap().roles, vec!["r-mod"]);
            }
            other => panic!("unexpected member event: {other:?}"),
        }

        let app = r#"{"$type":"social.colibri.beta.sync.defs#applicationEvent","event":"dismiss","community":"did:plc:sp1","subject":"did:plc:app"}"#;
        match parse_sync_frame(app, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::ApplicationChanged {
                space_id,
                event,
                subject_did,
                application,
            } => {
                assert_eq!(space_id, "did:plc:sp1");
                assert_eq!(event, "dismiss");
                assert_eq!(subject_did, "did:plc:app");
                assert!(application.is_none());
            }
            other => panic!("unexpected application event: {other:?}"),
        }

        let inv = r#"{"$type":"social.colibri.beta.sync.defs#invitationEvent","event":"delete","community":"did:plc:sp1","code":"abc123"}"#;
        match parse_sync_frame(inv, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::InvitationChanged {
                space_id,
                event,
                code,
            } => {
                assert_eq!(space_id, "did:plc:sp1");
                assert_eq!(event, "delete");
                assert_eq!(code, "abc123");
            }
            other => panic!("unexpected invitation event: {other:?}"),
        }

        let mod_ev = r#"{"$type":"social.colibri.beta.sync.defs#moderationEvent","community":"did:plc:sp1","entry":{"rkey":"m1","action":"kick","subject":{"did":"did:plc:u","handle":"u.bsky.social"},"createdBy":"did:plc:mod","createdAt":"2026-12-31T00:00:00Z"}}"#;
        match parse_sync_frame(mod_ev, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::ModerationLogged { space_id, entry } => {
                assert_eq!(space_id, "did:plc:sp1");
                assert_eq!(entry.rkey, "m1");
                assert_eq!(entry.action, "kick");
            }
            other => panic!("unexpected moderation event: {other:?}"),
        }

        let seen = r#"{"$type":"social.colibri.beta.sync.defs#seenEvent","unread":2,"seenAt":"2026-12-31T01:00:00Z","channel":"at:space/did:plc:sp1/ch-1"}"#;
        match parse_sync_frame(seen, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::NotificationsSeen {
                seen_at,
                cleared_at,
                unread,
                channel_id,
            } => {
                assert_eq!(unread, 2);
                assert_eq!(seen_at.as_deref(), Some("2026-12-31T01:00:00Z"));
                assert!(cleared_at.is_none());
                assert_eq!(channel_id.as_deref(), Some("at:space/did:plc:sp1/ch-1"));
            }
            other => panic!("unexpected seen event: {other:?}"),
        }

        let notif = r#"{"$type":"social.colibri.beta.sync.defs#notificationEvent","notification":{"id":"n1","kind":"mention","author":{"did":"did:plc:alice","handle":"alice.bsky.social"},"channel":"at:space/did:plc:sp1/ch-1","community":"did:plc:sp1","indexedAt":"2026-12-31T02:00:00Z"}}"#;
        match parse_sync_frame(notif, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::NotificationReceived { notification } => {
                assert_eq!(notification.id, "n1");
                assert_eq!(notification.author_did, "did:plc:alice");
            }
            other => panic!("unexpected notification event: {other:?}"),
        }

        let emoji = r#"{"$type":"social.colibri.beta.sync.defs#emojiEvent","owner":"did:plc:sp1","catalog":{"owner":"did:plc:sp1","emojis":[{"uri":"at://did:plc:sp1/blue.moji.collection.item/wave","owner":"did:plc:sp1","name":"wave","images":[{"cid":"bafy1","format":"webp","animated":false}]}],"packs":[]}}"#;
        match parse_sync_frame(emoji, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::EmojiCatalogUpdated { owner_did, catalog } => {
                assert_eq!(owner_did, "did:plc:sp1");
                assert_eq!(catalog.emojis.len(), 1);
                assert_eq!(catalog.emojis[0].shortcode, ":wave:");
            }
            other => panic!("unexpected emoji event: {other:?}"),
        }

        let lib = r#"{"$type":"social.colibri.beta.sync.defs#emojiLibraryEvent","library":{"own":{"owner":"did:plc:me","emojis":[],"packs":[]},"follows":[]}}"#;
        match parse_sync_frame(lib, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::EmojiLibraryUpdated { library } => {
                assert!(library.own.emojis.is_empty());
                assert!(library.followed_packs.is_empty());
            }
            other => panic!("unexpected emoji library event: {other:?}"),
        }

        let hist = r#"{"$type":"social.colibri.beta.sync.defs#historyEvent","channel":"at:space/did:plc:sp1/ch-1","oldest":"t1","newest":"t9"}"#;
        match parse_sync_frame(hist, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::HistoryImported { channel_id } => {
                assert_eq!(channel_id, "at:space/did:plc:sp1/ch-1");
            }
            other => panic!("unexpected history event: {other:?}"),
        }

        let prefs = r#"{"$type":"social.colibri.beta.sync.defs#preferencesEvent","preferences":{"notificationLevel":"mentionsAndReplies","communityOrder":["did:plc:sp2","did:plc:sp1"],"mutes":[{"subject":{"$type":"social.colibri.beta.actor.defs#mutedActor","did":"did:plc:sp1"},"createdAt":"2026-12-31T00:00:00Z"},{"subject":{"$type":"social.colibri.beta.actor.defs#mutedChannel","channel":"at:space/did:plc:sp2/ch-9"},"createdAt":"2026-12-31T00:00:00Z"},{"subject":{"$type":"social.colibri.beta.actor.defs#mutedThread","thread":"at:space/did:plc:sp2/th-3"},"createdAt":"2026-12-31T00:00:00Z"}],"gifFavorites":[]}}"#;
        match parse_sync_frame(prefs, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::PreferencesUpdated { preferences } => {
                assert_eq!(preferences.community_order, vec!["did:plc:sp2", "did:plc:sp1"]);
                assert_eq!(preferences.muted_spaces, vec!["did:plc:sp1"]);
                assert_eq!(
                    preferences.muted_channels,
                    vec!["at:space/did:plc:sp2/ch-9", "at:space/did:plc:sp2/th-3"]
                );
            }
            other => panic!("unexpected preferences event: {other:?}"),
        }

        let ws = r#"{"$type":"social.colibri.beta.sync.defs#writeState","mode":"readOnly"}"#;
        match parse_sync_frame(ws, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::WriteStateChanged { mode } => assert_eq!(mode, "readOnly"),
            other => panic!("unexpected writeState: {other:?}"),
        }

        let rl = r#"{"$type":"social.colibri.beta.sync.defs#rateLimited","space":"at:space/did:plc:sp1/ch-1","collection":"social.colibri.beta.message","rkey":"3abc","scope":"channel","windowMs":60000,"limit":10}"#;
        match parse_sync_frame(rl, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::RateLimited {
                space_id,
                collection,
                rkey,
                scope,
                window_ms,
                limit,
            } => {
                assert_eq!(space_id, "at:space/did:plc:sp1/ch-1");
                assert_eq!(collection, "social.colibri.beta.message");
                assert_eq!(rkey, "3abc");
                assert_eq!(scope, "channel");
                assert_eq!(window_ms, 60000);
                assert_eq!(limit, 10);
            }
            other => panic!("unexpected rateLimited: {other:?}"),
        }

        let err = r#"{"$type":"social.colibri.beta.sync.defs#error","error":"ReadOnly","message":"Maintenance"}"#;
        match parse_sync_frame(err, "did:plc:me", DEFAULT_APPVIEW_URL).unwrap() {
            LiveSyncUpdate::ServerError { error, message } => {
                assert_eq!(error, "ReadOnly");
                assert_eq!(message.as_deref(), Some("Maintenance"));
            }
            other => panic!("unexpected error frame: {other:?}"),
        }
    }

    #[test]
    fn preferences_write_back_preserves_settings_and_manages_mutes() {
        let log = Arc::new(Mutex::new(Vec::<(String, String, String)>::new()));
        let log_srv = Arc::clone(&log);
        let (base_url, join) = spawn_mock_http(move |method, path, _headers, body| {
            log_srv
                .lock()
                .unwrap()
                .push((method.to_string(), path.to_string(), body.to_string()));
            let clean = path.split('?').next().unwrap_or(path);
            match (method, clean) {
                ("GET", "/xrpc/com.atproto.space.getRecord")
                | ("GET", "/xrpc/social.colibri.beta.polyfill.getRecord") => (
                    200,
                    vec![],
                    r#"{"uri":"at://did:plc:me/social.colibri.beta.actor.settings/self","cid":"bafy1","value":{"$type":"social.colibri.beta.actor.settings","notificationLevel":"mentionsAndReplies","shareActivity":true,"communityOrder":["did:plc:old"]}}"#.into(),
                ),
                ("GET", "/xrpc/com.atproto.space.listRecords")
                | ("GET", "/xrpc/social.colibri.beta.polyfill.listRecords") => (
                    200,
                    vec![],
                    r#"{"records":[{"uri":"at://did:plc:me/social.colibri.beta.actor.mute/m-existing","cid":"bafy2","value":{"$type":"social.colibri.beta.actor.mute","subject":{"$type":"social.colibri.beta.actor.defs#mutedActor","did":"did:plc:sp1"},"createdAt":"2026-12-31T00:00:00Z"}}]}"#.into(),
                ),
                ("POST", "/xrpc/com.atproto.space.putRecord")
                | ("POST", "/xrpc/com.atproto.space.createRecord")
                | ("POST", "/xrpc/com.atproto.space.deleteRecord")
                | ("POST", "/xrpc/social.colibri.beta.polyfill.applyWrites") => {
                    (200, vec![], "{}".into())
                }
                ("GET", "/xrpc/social.colibri.beta.actor.getPreferences") => (
                    200,
                    vec![],
                    r#"{"preferences":{"notificationLevel":"all","communityOrder":["did:plc:sp2","did:plc:sp1"],"mutes":[{"subject":{"$type":"social.colibri.beta.actor.defs#mutedChannel","channel":"at:space/did:plc:sp1/ch-1"},"createdAt":"2026-12-31T00:00:00Z"}],"gifFavorites":[]}}"#.into(),
                ),
                ("GET", "/xrpc/social.colibri.beta.server.describe") => (
                    200,
                    vec![],
                    r#"{"writeMode":"polyfill"}"#.into(),
                ),
                _ => (404, vec![], r#"{"error":"NotFound"}"#.into()),
            }
        });

        let http = build_http_client().unwrap();
        let session = PersistedSession {
            did: "did:plc:me".into(),
            handle: "me.dplc.rip".into(),
            display_name: "Me".into(),
            avatar_url: None,
            description: String::new(),
            pronouns: String::new(),
            accent_color: None,
            banner_color: None,
            sync_bluesky: false,
            online_state: "online".into(),
            status_text: String::new(),
            status_emoji: String::new(),
            pds_url: base_url,
            appview_url: DEFAULT_APPVIEW_URL.into(),
            credentials: AuthCredentials::AppPassword {
                access_jwt: "jwt".into(),
                refresh_jwt: "rjwt".into(),
            },
        };
        let client = ColibriClient::with_http(http, session);

        let prefs = client.get_preferences().unwrap();
        assert_eq!(prefs.community_order, vec!["did:plc:sp2", "did:plc:sp1"]);
        assert_eq!(prefs.muted_channels, vec!["at:space/did:plc:sp1/ch-1"]);

        client
            .set_community_order(&["did:plc:sp2".into(), "did:plc:sp1".into()])
            .unwrap();
        // Existing mute should not create a duplicate record.
        client
            .set_mute(&MuteSubject::Actor("did:plc:sp1".into()), true)
            .unwrap();
        // Unmuting deletes the existing mute record.
        client
            .set_mute(&MuteSubject::Actor("did:plc:sp1".into()), false)
            .unwrap();
        // New channel mute creates a record.
        client
            .set_mute(&MuteSubject::Channel("at:space/did:plc:sp1/ch-2".into()), true)
            .unwrap();

        drop(client);
        drop(join);

        let calls = log.lock().unwrap();
        assert!(calls.iter().any(|(m, p, b)| m == "POST"
            && p.contains("applyWrites")
            && b.contains("social.colibri.beta.actor.settings")
            && b.contains(r#""shareActivity":true"#)
            && b.contains(r#""notificationLevel":"mentionsAndReplies""#)
            && b.contains(r#""communityOrder":["did:plc:sp2","did:plc:sp1"]"#)));
        assert!(calls.iter().any(|(m, p, b)| m == "POST"
            && p.contains("applyWrites")
            && b.contains("applyWrites#delete")
            && b.contains("m-existing")));
        let create_mute_calls = calls
            .iter()
            .filter(|(m, p, b)| {
                m == "POST"
                    && p.contains("applyWrites")
                    && b.contains("applyWrites#create")
                    && b.contains("social.colibri.beta.actor.mute")
            })
            .count();
        assert_eq!(create_mute_calls, 1);
    }
}
