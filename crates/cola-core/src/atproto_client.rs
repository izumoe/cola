//! Authenticated Colibri XRPC client talking through the user's PDS with `atproto-proxy`.

pub(crate) use crate::atproto_raw::*;
use crate::auth::{AuthCredentials, PersistedSession, DEFAULT_APPVIEW_URL};
use crate::dpop::DpopKeyPair;
use crate::identity::{
    appview_did_from_url, build_http_client, generate_tid, resolve_identity, utc_now_iso,
    AtprotoError,
};
use crate::media::{detect_media_format, read_image_dimensions};
use crate::models::{
    ActorPreferences, BannedMember, Channel, ChannelKind, CustomEmoji, EmojiCatalog, EmojiLibrary,
    JoinApplication, MemberProfile, Message, ModerationLogEntry, MuteSubject, NotificationPage,
    PendingAttachment, ProfileUpdateInput, Reaction, Space, SpaceCategory, SpaceInvitation,
    SpaceRole, StatusUpdateInput, TextFacet, ThreadAnchor, ThreadSummary, UnreadStatus,
};
use crate::oauth::refresh_oauth_session;
use crate::richtext::{detect_url_facets, facets_to_colibri_json, parse_hex_color};
use reqwest::blocking::Client;
use reqwest::Method;
use serde::Deserialize;
use serde_json::{json, Value};
use std::fs;
use std::sync::{Arc, Mutex};

enum SpaceWriteOp {
    Create,
    Update,
    Delete,
}

fn current_access_token(session: &PersistedSession) -> &str {
    match &session.credentials {
        AuthCredentials::OAuth { access_token, .. } => access_token.as_str(),
        AuthCredentials::AppPassword { access_jwt, .. } => access_jwt.as_str(),
    }
}

/// Authenticate using an ATProto App Password via `com.atproto.server.createSession`.
pub fn login_with_app_password(
    http: &Client,
    identifier: &str,
    app_password: &str,
    pds_override: Option<&str>,
    appview_url: &str,
) -> Result<PersistedSession, AtprotoError> {
    let trimmed_id = identifier.trim().trim_start_matches('@');
    if trimmed_id.is_empty() || app_password.trim().is_empty() {
        return Err(AtprotoError::Auth(
            "handle and app password are required".into(),
        ));
    }

    let appview_clean = if appview_url.trim().is_empty() {
        DEFAULT_APPVIEW_URL.to_string()
    } else {
        appview_url.trim().trim_end_matches('/').to_string()
    };

    let pds_url = match pds_override.map(str::trim).filter(|s| !s.is_empty()) {
        Some(url) => url.trim_end_matches('/').to_string(),
        None => resolve_identity(http, trimmed_id)?.pds_url,
    };

    let endpoint = format!("{pds_url}/xrpc/com.atproto.server.createSession");
    let resp = http
        .post(&endpoint)
        .json(&json!({
            "identifier": trimmed_id,
            "password": app_password.trim(),
        }))
        .send()?;

    let status = resp.status();
    let body = resp.text()?;
    if !status.is_success() {
        return Err(parse_xrpc_error(status.as_u16(), &body));
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct CreateSessionResp {
        did: String,
        handle: String,
        access_jwt: String,
        refresh_jwt: String,
    }

    let parsed: CreateSessionResp = serde_json::from_str(&body)?;
    Ok(PersistedSession {
        did: parsed.did,
        handle: parsed.handle.clone(),
        display_name: parsed.handle,
        avatar_url: None,
        description: String::new(),
        pronouns: String::new(),
        accent_color: None,
        banner_color: None,
        sync_bluesky: false,
        online_state: "online".to_string(),
        status_text: String::new(),
        status_emoji: String::new(),
        pds_url,
        appview_url: appview_clean,
        credentials: AuthCredentials::AppPassword {
            access_jwt: parsed.access_jwt,
            refresh_jwt: parsed.refresh_jwt,
        },
    })
}

/// Thread-safe authenticated Colibri client with automatic DPoP nonce retry and token refresh.
pub struct ColibriClient {
    http: Client,
    session: Mutex<PersistedSession>,
    write_mode: Mutex<Option<String>>,
    refresh_lock: Mutex<()>,
    on_session_refreshed: Mutex<Option<Arc<dyn Fn(&PersistedSession) + Send + Sync>>>,
}

#[derive(Debug, Clone)]
pub struct MessagePage {
    pub messages: Vec<Message>,
    pub cursor: Option<String>,
}

#[derive(Debug, Clone)]
pub struct MemberPage {
    pub members: Vec<MemberProfile>,
    pub cursor: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ThreadPage {
    pub threads: Vec<ThreadSummary>,
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ActorProfileSummary {
    pub did: String,
    pub handle: String,
    pub display_name: String,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub pronouns: String,
    #[serde(default)]
    pub accent_color: Option<String>,
    #[serde(default)]
    pub banner_color: Option<String>,
    #[serde(default)]
    pub sync_bluesky: bool,
    #[serde(default)]
    pub online_state: String,
    #[serde(default)]
    pub status_text: String,
    #[serde(default)]
    pub status_emoji: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvitationDetails {
    pub code: String,
    pub active: bool,
    pub community_did: String,
    pub community_handle: String,
    pub managing_app: String,
    pub community_name: String,
    pub community_description: String,
    pub community_icon_url: Option<String>,
    pub member_count: u32,
    pub is_member: bool,
    pub requires_approval: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinCommunityOutcome {
    Joined,
    Pending,
}

impl ColibriClient {
    pub fn new(session: PersistedSession) -> Result<Self, AtprotoError> {
        let http = build_http_client()?;
        Ok(Self::with_http(http, session))
    }

    pub fn with_http(http: Client, session: PersistedSession) -> Self {
        Self {
            http,
            session: Mutex::new(session),
            write_mode: Mutex::new(None),
            refresh_lock: Mutex::new(()),
            on_session_refreshed: Mutex::new(None),
        }
    }

    pub fn set_session_refreshed_callback(
        &self,
        cb: Arc<dyn Fn(&PersistedSession) + Send + Sync>,
    ) {
        *self
            .on_session_refreshed
            .lock()
            .expect("session refreshed callback lock poisoned") = Some(cb);
    }

    pub fn current_session(&self) -> PersistedSession {
        self.session.lock().expect("session lock poisoned").clone()
    }

    pub fn appview_did(&self) -> Result<String, AtprotoError> {
        let url = self
            .session
            .lock()
            .expect("session lock poisoned")
            .appview_url
            .clone();
        appview_did_from_url(&url)
    }

    /// Fetch the signed-in user's profile from Colibri, falling back to `app.bsky.actor.getProfile`.
    pub fn get_profile(&self) -> Result<ActorProfileSummary, AtprotoError> {
        let did = self.current_session().did;
        let appview_did = self.appview_did()?;

        if let Ok(raw) = self.xrpc_get(
            "social.colibri.beta.actor.getProfile",
            &[("actor", &did)],
            Some(&appview_did),
        ) {
            #[derive(Deserialize)]
            struct Wrap {
                profile: RawProfile,
            }
            if let Ok(w) = serde_json::from_str::<Wrap>(&raw) {
                let avatar_url = w
                    .profile
                    .avatar
                    .filter(|s| !s.trim().is_empty());
                let accent_color = w
                    .profile
                    .theme
                    .as_ref()
                    .and_then(|t| t.accent_color.clone())
                    .filter(|s| !s.trim().is_empty());
                let banner_color = w
                    .profile
                    .theme
                    .as_ref()
                    .and_then(|t| t.banner_color.clone())
                    .filter(|s| !s.trim().is_empty());
                let (online_state, status_text, status_emoji) = extract_presence(&w.profile.presence);

                let mut s = self.session.lock().expect("session lock poisoned");
                s.handle = w.profile.handle.clone();
                if !w.profile.display_name.is_empty() {
                    s.display_name = w.profile.display_name.clone();
                }
                s.avatar_url = avatar_url.clone().or_else(|| s.avatar_url.clone());
                s.description = w.profile.description.clone();
                s.pronouns = w.profile.pronouns.clone();
                s.accent_color = accent_color.clone();
                s.banner_color = banner_color.clone();
                s.sync_bluesky = w.profile.sync_bluesky;
                if !online_state.is_empty() {
                    s.online_state = online_state.clone();
                }
                s.status_text = status_text.clone();
                s.status_emoji = status_emoji.clone();

                return Ok(ActorProfileSummary {
                    did: w.profile.did,
                    handle: w.profile.handle,
                    display_name: w.profile.display_name,
                    avatar_url,
                    description: w.profile.description,
                    pronouns: w.profile.pronouns,
                    accent_color,
                    banner_color,
                    sync_bluesky: w.profile.sync_bluesky,
                    online_state,
                    status_text,
                    status_emoji,
                });
            }
        }

        // Fallback to public Bluesky profile for brand-new ATProto users on Colibri.
        let url = format!(
            "https://public.api.bsky.app/xrpc/app.bsky.actor.getProfile?actor={}",
            crate::identity::urlencoded_component(&did)
        );
        if let Ok(resp) = self.http.get(&url).send() {
            if resp.status().is_success() {
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct BskyProfile {
                    did: String,
                    handle: String,
                    display_name: Option<String>,
                    avatar: Option<String>,
                    #[serde(default)]
                    description: Option<String>,
                }
                if let Ok(p) = resp.json::<BskyProfile>() {
                    let display_name = p
                        .display_name
                        .filter(|d| !d.trim().is_empty())
                        .unwrap_or_else(|| p.handle.clone());
                    let avatar_url = p.avatar.filter(|s| !s.trim().is_empty());
                    let description = p.description.unwrap_or_default();
                    let mut s = self.session.lock().expect("session lock poisoned");
                    s.handle = p.handle.clone();
                    s.display_name = display_name.clone();
                    if avatar_url.is_some() {
                        s.avatar_url = avatar_url.clone();
                    }
                    if !description.is_empty() {
                        s.description = description.clone();
                    }
                    let summary = ActorProfileSummary {
                        did: p.did,
                        handle: p.handle,
                        display_name,
                        avatar_url,
                        description,
                        pronouns: s.pronouns.clone(),
                        accent_color: s.accent_color.clone(),
                        banner_color: s.banner_color.clone(),
                        sync_bluesky: s.sync_bluesky,
                        online_state: s.online_state.clone(),
                        status_text: s.status_text.clone(),
                        status_emoji: s.status_emoji.clone(),
                    };
                    return Ok(summary);
                }
            }
        }

        let current = self.current_session();
        Ok(ActorProfileSummary {
            did: current.did,
            handle: current.handle,
            display_name: current.display_name,
            avatar_url: current.avatar_url,
            description: current.description,
            pronouns: current.pronouns,
            accent_color: current.accent_color,
            banner_color: current.banner_color,
            sync_bluesky: current.sync_bluesky,
            online_state: current.online_state,
            status_text: current.status_text,
            status_emoji: current.status_emoji,
        })
    }

    /// Fetch another user's profile from Colibri (`social.colibri.beta.actor.getProfile`),
    /// falling back to public Bluesky `app.bsky.actor.getProfile`, without mutating the active session.
    pub fn get_actor_profile(&self, actor_did: &str) -> Result<ActorProfileSummary, AtprotoError> {
        let appview_did = self.appview_did()?;
        if let Ok(raw) = self.xrpc_get(
            "social.colibri.beta.actor.getProfile",
            &[("actor", actor_did)],
            Some(&appview_did),
        ) {
            #[derive(Deserialize)]
            struct Wrap {
                profile: RawProfile,
            }
            if let Ok(w) = serde_json::from_str::<Wrap>(&raw) {
                let avatar_url = w.profile.avatar.filter(|s| !s.trim().is_empty());
                let accent_color = w
                    .profile
                    .theme
                    .as_ref()
                    .and_then(|t| t.accent_color.clone())
                    .filter(|s| !s.trim().is_empty());
                let banner_color = w
                    .profile
                    .theme
                    .as_ref()
                    .and_then(|t| t.banner_color.clone())
                    .filter(|s| !s.trim().is_empty());
                let (online_state, status_text, status_emoji) = extract_presence(&w.profile.presence);
                return Ok(ActorProfileSummary {
                    did: w.profile.did,
                    handle: w.profile.handle,
                    display_name: w.profile.display_name,
                    avatar_url,
                    description: w.profile.description,
                    pronouns: w.profile.pronouns,
                    accent_color,
                    banner_color,
                    sync_bluesky: w.profile.sync_bluesky,
                    online_state,
                    status_text,
                    status_emoji,
                });
            }
        }

        let url = format!(
            "https://public.api.bsky.app/xrpc/app.bsky.actor.getProfile?actor={}",
            crate::identity::urlencoded_component(actor_did)
        );
        let resp = self.http.get(&url).send()?;
        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let body = resp.text().unwrap_or_default();
            return Err(parse_xrpc_error(status, &body));
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct BskyProfile {
            did: String,
            handle: String,
            display_name: Option<String>,
            avatar: Option<String>,
            #[serde(default)]
            description: Option<String>,
        }
        let p = resp.json::<BskyProfile>()?;
        let display_name = p
            .display_name
            .filter(|d| !d.trim().is_empty())
            .unwrap_or_else(|| p.handle.clone());
        Ok(ActorProfileSummary {
            did: p.did,
            handle: p.handle,
            display_name,
            avatar_url: p.avatar.filter(|s| !s.trim().is_empty()),
            description: p.description.unwrap_or_default(),
            pronouns: String::new(),
            accent_color: None,
            banner_color: None,
            sync_bluesky: false,
            online_state: "offline".to_string(),
            status_text: String::new(),
            status_emoji: String::new(),
        })
    }

    pub fn list_communities(&self) -> Result<Vec<Space>, AtprotoError> {
        let appview_did = self.appview_did()?;
        let raw = self.xrpc_get(
            "social.colibri.beta.actor.listCommunities",
            &[],
            Some(&appview_did),
        )?;

        #[derive(Deserialize)]
        struct Resp {
            #[serde(default)]
            communities: Vec<RawCommunity>,
        }
        #[derive(Deserialize, Default)]
        #[serde(rename_all = "camelCase")]
        struct RawCommunityViewer {
            #[serde(default)]
            is_owner: bool,
            #[serde(default)]
            permissions: Vec<String>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct RawCommunity {
            did: String,
            #[serde(default)]
            handle: String,
            name: String,
            #[serde(default)]
            description: String,
            #[serde(default)]
            managing_app: String,
            #[serde(default)]
            member_count: u32,
            #[serde(default)]
            picture: Option<String>,
            #[serde(default)]
            icon: Option<String>,
            #[serde(default)]
            banner: Option<String>,
            #[serde(default)]
            banner_url: Option<String>,
            #[serde(default)]
            header: Option<String>,
            #[serde(default)]
            cover: Option<String>,
            #[serde(default)]
            requires_approval_to_join: bool,
            #[serde(default = "default_true")]
            link_embeds: bool,
            #[serde(default)]
            viewer: RawCommunityViewer,
        }

        let resp: Resp = serde_json::from_str(&raw)?;
        Ok(resp
            .communities
            .into_iter()
            .map(|c| Space {
                id: c.did,
                handle: c.handle,
                name: c.name,
                description: c.description,
                managing_app: if c.managing_app.is_empty() {
                    appview_did.clone()
                } else {
                    c.managing_app
                },
                member_count: c.member_count,
                icon_url: c.picture.or(c.icon).filter(|s| !s.trim().is_empty()),
                banner_url: c
                    .banner
                    .or(c.banner_url)
                    .or(c.header)
                    .or(c.cover)
                    .filter(|s| !s.trim().is_empty()),
                is_owner: c.viewer.is_owner,
                permissions: c.viewer.permissions,
                requires_approval_to_join: c.requires_approval_to_join,
                link_embeds: c.link_embeds,
            })
            .collect())
    }

    pub fn get_invitation(
        &self,
        code: &str,
        community: Option<&str>,
    ) -> Result<InvitationDetails, AtprotoError> {
        let proxy = self.appview_did()?;
        let trimmed = code.trim();
        let mut params: Vec<(&str, &str)> = vec![("code", trimmed)];
        let comm_trimmed = community.map(str::trim).filter(|s| !s.is_empty());
        if let Some(comm) = comm_trimmed {
            params.push(("community", comm));
        }
        let raw = self.xrpc_get(
            "social.colibri.beta.community.getInvitation",
            &params,
            Some(&proxy),
        )?;

        #[derive(Deserialize)]
        struct Resp {
            invitation: RawInvitation,
            community: RawCommunity,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct RawInvitation {
            #[serde(default)]
            code: String,
            #[serde(default = "default_true")]
            active: bool,
            #[serde(default)]
            expires_at: Option<String>,
            #[serde(default)]
            skip_approval: bool,
        }
        #[derive(Deserialize, Default)]
        #[serde(rename_all = "camelCase")]
        struct RawViewer {
            #[serde(default)]
            is_member: bool,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct RawCommunity {
            did: String,
            #[serde(default)]
            handle: String,
            #[serde(default)]
            managing_app: String,
            #[serde(default)]
            name: String,
            #[serde(default)]
            description: String,
            #[serde(default)]
            picture: Option<String>,
            #[serde(default)]
            member_count: u32,
            #[serde(default)]
            requires_approval_to_join: bool,
            #[serde(default)]
            viewer: RawViewer,
        }

        let resp: Resp = serde_json::from_str(&raw)?;
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let expired = resp
            .invitation
            .expires_at
            .as_deref()
            .and_then(crate::identity::parse_iso_unix_secs)
            .is_some_and(|exp| exp <= now_secs);
        Ok(InvitationDetails {
            code: if resp.invitation.code.is_empty() {
                trimmed.to_string()
            } else {
                resp.invitation.code
            },
            active: resp.invitation.active && !expired,
            community_did: resp.community.did,
            community_handle: resp.community.handle,
            managing_app: if resp.community.managing_app.is_empty() {
                proxy
            } else {
                resp.community.managing_app
            },
            community_name: if resp.community.name.is_empty() {
                "Colibri Space".to_string()
            } else {
                resp.community.name
            },
            community_description: resp.community.description,
            community_icon_url: resp.community.picture.filter(|s| !s.trim().is_empty()),
            member_count: resp.community.member_count,
            is_member: resp.community.viewer.is_member,
            requires_approval: resp.community.requires_approval_to_join
                && !resp.invitation.skip_approval,
        })
    }

    pub fn join_community(
        &self,
        community_did: &str,
        invitation_code: Option<&str>,
    ) -> Result<JoinCommunityOutcome, AtprotoError> {
        let proxy = self.appview_did()?;
        let mut body = json!({
            "community": community_did.trim(),
        });
        if let Some(code) = invitation_code.map(str::trim).filter(|s| !s.is_empty()) {
            body["invitation"] = Value::String(code.to_string());
        }
        let raw = self.xrpc_post("social.colibri.beta.community.join", &body, Some(&proxy))?;
        #[derive(Deserialize)]
        struct Resp {
            #[serde(default)]
            status: String,
        }
        let resp: Resp = serde_json::from_str(&raw)?;
        if resp.status.eq_ignore_ascii_case("pending") {
            Ok(JoinCommunityOutcome::Pending)
        } else {
            Ok(JoinCommunityOutcome::Joined)
        }
    }

    pub fn leave_community(&self, community_did: &str) -> Result<(), AtprotoError> {
        let proxy = self.appview_did()?;
        let body = json!({
            "community": community_did.trim(),
        });
        let _ = self.xrpc_post("social.colibri.beta.community.leave", &body, Some(&proxy))?;
        Ok(())
    }

    pub fn create_invitation(&self, community_did: &str) -> Result<String, AtprotoError> {
        let proxy = self.appview_did()?;
        let body = json!({
            "community": community_did.trim(),
        });
        let raw = self.xrpc_post(
            "social.colibri.beta.community.createInvitation",
            &body,
            Some(&proxy),
        )?;
        #[derive(Deserialize)]
        struct Resp {
            invitation: RawInvitation,
        }
        #[derive(Deserialize)]
        struct RawInvitation {
            #[serde(default)]
            code: String,
        }
        let resp: Resp = serde_json::from_str(&raw)?;
        let code = resp.invitation.code.trim();
        if code.is_empty() {
            return Err(AtprotoError::Xrpc {
                status: 502,
                error: "InvalidResponse".to_string(),
                message: "createInvitation returned empty invitation code".to_string(),
            });
        }
        Ok(code.to_string())
    }

    pub fn update_community(
        &self,
        community_did: &str,
        managing_app: &str,
        name: Option<&str>,
        description: Option<&str>,
        requires_approval_to_join: Option<bool>,
        link_embeds: Option<bool>,
    ) -> Result<Space, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let mut body = json!({ "community": community_did });
        let obj = body.as_object_mut().unwrap();
        if let Some(n) = name {
            obj.insert("name".into(), json!(n));
        }
        if let Some(d) = description {
            obj.insert("description".into(), json!(d));
        }
        if let Some(r) = requires_approval_to_join {
            obj.insert("requiresApprovalToJoin".into(), json!(r));
        }
        if let Some(l) = link_embeds {
            obj.insert("linkEmbeds".into(), json!(l));
        }
        let raw = self.xrpc_post("social.colibri.beta.community.update", &body, Some(&proxy))?;
        #[derive(Deserialize)]
        struct Wrap {
            community: RawAdminCommunity,
        }
        let w: Wrap = serde_json::from_str(&raw)?;
        Ok(map_raw_admin_community(w.community, &proxy))
    }

    pub fn list_categories(
        &self,
        community_did: &str,
        managing_app: &str,
    ) -> Result<Vec<SpaceCategory>, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let raw = self.xrpc_get(
            "social.colibri.beta.community.listCategories",
            &[("community", community_did)],
            Some(&proxy),
        )?;
        #[derive(Deserialize)]
        struct Wrap {
            #[serde(default)]
            categories: Vec<RawCategorySummary>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct RawCategorySummary {
            rkey: String,
            #[serde(default)]
            name: String,
            #[serde(default)]
            position: Option<i32>,
            #[serde(default)]
            order: Option<i32>,
        }
        let w: Wrap = serde_json::from_str(&raw)?;
        Ok(w.categories
            .into_iter()
            .enumerate()
            .map(|(idx, c)| SpaceCategory {
                rkey: c.rkey,
                name: c.name,
                position: c.position.or(c.order).unwrap_or(idx as i32),
            })
            .collect())
    }

    pub fn create_channel(
        &self,
        community_did: &str,
        managing_app: &str,
        name: &str,
        kind: ChannelKind,
        category_rkey: Option<&str>,
        description: Option<&str>,
    ) -> Result<Channel, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let ch_type = match kind {
            ChannelKind::Text => "social.colibri.beta.channel.text",
            ChannelKind::Voice => "social.colibri.beta.channel.voice",
        };
        let mut body = json!({
            "community": community_did,
            "type": ch_type,
            "name": name,
        });
        let obj = body.as_object_mut().unwrap();
        if let Some(cat) = category_rkey.map(str::trim).filter(|s| !s.is_empty()) {
            obj.insert("category".into(), json!(cat));
        }
        if let Some(desc) = description.map(str::trim).filter(|s| !s.is_empty()) {
            obj.insert("description".into(), json!(desc));
        }
        let raw = self.xrpc_post("social.colibri.beta.channel.create", &body, Some(&proxy))?;
        #[derive(Deserialize)]
        struct Wrap {
            channel: RawAdminChannel,
        }
        let w: Wrap = serde_json::from_str(&raw)?;
        Ok(map_raw_admin_channel(
            w.channel,
            community_did,
            category_rkey.map(str::to_string),
        ))
    }

    pub fn update_channel(
        &self,
        channel_space: &str,
        managing_app: &str,
        name: Option<&str>,
        description: Option<&str>,
        category_rkey: Option<&str>,
        remove_category: bool,
    ) -> Result<Channel, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let mut body = json!({ "channel": channel_space });
        let obj = body.as_object_mut().unwrap();
        if let Some(n) = name {
            obj.insert("name".into(), json!(n));
        }
        if let Some(d) = description {
            obj.insert("description".into(), json!(d));
        }
        if remove_category {
            obj.insert("removeCategory".into(), json!(true));
        } else if let Some(cat) = category_rkey.map(str::trim).filter(|s| !s.is_empty()) {
            obj.insert("category".into(), json!(cat));
        }
        let raw = self.xrpc_post("social.colibri.beta.channel.update", &body, Some(&proxy))?;
        #[derive(Deserialize)]
        struct Wrap {
            channel: RawAdminChannel,
        }
        let w: Wrap = serde_json::from_str(&raw)?;
        Ok(map_raw_admin_channel(
            w.channel,
            "",
            if remove_category {
                None
            } else {
                category_rkey.map(str::to_string)
            },
        ))
    }

    pub fn delete_channel(
        &self,
        channel_space: &str,
        managing_app: &str,
    ) -> Result<(), AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let body = json!({ "channel": channel_space });
        self.xrpc_post("social.colibri.beta.channel.delete", &body, Some(&proxy))?;
        Ok(())
    }

    pub fn create_category(
        &self,
        community_did: &str,
        managing_app: &str,
        name: &str,
    ) -> Result<SpaceCategory, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let body = json!({
            "community": community_did,
            "name": name,
        });
        let raw = self.xrpc_post("social.colibri.beta.category.create", &body, Some(&proxy))?;
        #[derive(Deserialize)]
        struct Wrap {
            category: RawCatOut,
        }
        #[derive(Deserialize)]
        struct RawCatOut {
            rkey: String,
            #[serde(default)]
            name: String,
            #[serde(default)]
            position: i32,
        }
        let w: Wrap = serde_json::from_str(&raw)?;
        Ok(SpaceCategory {
            rkey: w.category.rkey,
            name: w.category.name,
            position: w.category.position,
        })
    }

    pub fn update_category(
        &self,
        community_did: &str,
        managing_app: &str,
        category_rkey: &str,
        name: &str,
    ) -> Result<SpaceCategory, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let body = json!({
            "community": community_did,
            "category": category_rkey,
            "name": name,
        });
        let raw = self.xrpc_post("social.colibri.beta.category.update", &body, Some(&proxy))?;
        #[derive(Deserialize)]
        struct Wrap {
            category: RawCatOut,
        }
        #[derive(Deserialize)]
        struct RawCatOut {
            rkey: String,
            #[serde(default)]
            name: String,
            #[serde(default)]
            position: i32,
        }
        let w: Wrap = serde_json::from_str(&raw)?;
        Ok(SpaceCategory {
            rkey: w.category.rkey,
            name: w.category.name,
            position: w.category.position,
        })
    }

    pub fn delete_category(
        &self,
        community_did: &str,
        managing_app: &str,
        category_rkey: &str,
    ) -> Result<(), AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let body = json!({
            "community": community_did,
            "category": category_rkey,
        });
        self.xrpc_post("social.colibri.beta.category.delete", &body, Some(&proxy))?;
        Ok(())
    }

    pub fn reorder_channels(
        &self,
        community_did: &str,
        managing_app: &str,
        category_rkey: Option<&str>,
        channel_spaces: &[String],
    ) -> Result<(), AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let keys: Vec<&str> = channel_spaces.iter().map(|s| channel_key(s)).collect();
        let mut body = json!({
            "community": community_did,
            "channels": keys,
        });
        if let Some(cat) = category_rkey.map(str::trim).filter(|s| !s.is_empty()) {
            body.as_object_mut()
                .unwrap()
                .insert("category".into(), json!(cat));
        }
        self.xrpc_post("social.colibri.beta.channel.reorder", &body, Some(&proxy))?;
        Ok(())
    }

    pub fn reorder_categories(
        &self,
        community_did: &str,
        managing_app: &str,
        category_rkeys: &[String],
    ) -> Result<(), AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let body = json!({
            "community": community_did,
            "categories": category_rkeys,
        });
        self.xrpc_post(
            "social.colibri.beta.community.reorderCategories",
            &body,
            Some(&proxy),
        )?;
        Ok(())
    }

    pub fn list_invitations(
        &self,
        community_did: &str,
        managing_app: &str,
    ) -> Result<Vec<SpaceInvitation>, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let raw = self.xrpc_get(
            "social.colibri.beta.community.listInvitations",
            &[("community", community_did), ("limit", "50")],
            Some(&proxy),
        )?;
        #[derive(Deserialize)]
        struct Wrap {
            #[serde(default)]
            invitations: Vec<RawInvitationItem>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct RawInvitationItem {
            code: String,
            #[serde(default)]
            created_by: String,
            #[serde(default = "default_true")]
            active: bool,
            #[serde(default)]
            created_at: String,
            #[serde(default)]
            expires_at: Option<String>,
            #[serde(default)]
            uses: u32,
            #[serde(default)]
            max_uses: Option<u32>,
            #[serde(default)]
            skip_approval: bool,
        }
        let w: Wrap = serde_json::from_str(&raw)?;
        Ok(w.invitations
            .into_iter()
            .map(|i| SpaceInvitation {
                code: i.code,
                created_by: i.created_by,
                active: i.active,
                created_at: i.created_at,
                expires_at: i.expires_at,
                uses: i.uses,
                max_uses: i.max_uses,
                skip_approval: i.skip_approval,
            })
            .collect())
    }

    pub fn delete_invitation(
        &self,
        community_did: &str,
        managing_app: &str,
        code: &str,
    ) -> Result<(), AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let body = json!({
            "community": community_did,
            "code": code,
        });
        self.xrpc_post(
            "social.colibri.beta.community.deleteInvitation",
            &body,
            Some(&proxy),
        )?;
        Ok(())
    }

    pub fn kick_member(
        &self,
        community_did: &str,
        managing_app: &str,
        subject_did: &str,
        reason: Option<&str>,
    ) -> Result<(), AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let mut body = json!({
            "community": community_did,
            "subject": subject_did,
        });
        if let Some(r) = reason.map(str::trim).filter(|s| !s.is_empty()) {
            body.as_object_mut().unwrap().insert("reason".into(), json!(r));
        }
        self.xrpc_post("social.colibri.beta.community.kick", &body, Some(&proxy))?;
        Ok(())
    }

    pub fn ban_member(
        &self,
        community_did: &str,
        managing_app: &str,
        subject_did: &str,
        reason: Option<&str>,
        hide_messages: Option<&str>,
    ) -> Result<(), AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let mut body = json!({
            "community": community_did,
            "subject": subject_did,
        });
        let obj = body.as_object_mut().unwrap();
        if let Some(r) = reason.map(str::trim).filter(|s| !s.is_empty()) {
            obj.insert("reason".into(), json!(r));
        }
        if let Some(h) = hide_messages.map(str::trim).filter(|s| !s.is_empty()) {
            obj.insert("hideMessages".into(), json!(h));
        }
        self.xrpc_post("social.colibri.beta.community.ban", &body, Some(&proxy))?;
        Ok(())
    }

    pub fn unban_member(
        &self,
        community_did: &str,
        managing_app: &str,
        subject_did: &str,
        reason: Option<&str>,
    ) -> Result<(), AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let mut body = json!({
            "community": community_did,
            "subject": subject_did,
        });
        if let Some(r) = reason.map(str::trim).filter(|s| !s.is_empty()) {
            body.as_object_mut().unwrap().insert("reason".into(), json!(r));
        }
        self.xrpc_post("social.colibri.beta.community.unban", &body, Some(&proxy))?;
        Ok(())
    }

    pub fn list_bans(
        &self,
        community_did: &str,
        managing_app: &str,
    ) -> Result<Vec<BannedMember>, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let raw = self.xrpc_get(
            "social.colibri.beta.community.listBans",
            &[("community", community_did), ("limit", "50")],
            Some(&proxy),
        )?;
        #[derive(Deserialize)]
        struct Wrap {
            #[serde(default)]
            bans: Vec<RawBanView>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct RawBanView {
            actor: RawProfile,
            #[serde(default)]
            reason: Option<String>,
            #[serde(default)]
            banned_by: String,
            #[serde(default)]
            banned_at: String,
        }
        let w: Wrap = serde_json::from_str(&raw)?;
        Ok(w.bans
            .into_iter()
            .map(|b| {
                let display_name = if !b.actor.display_name.trim().is_empty() {
                    b.actor.display_name
                } else if !b.actor.handle.trim().is_empty() {
                    b.actor.handle.clone()
                } else {
                    b.actor.did.clone()
                };
                BannedMember {
                    did: b.actor.did,
                    handle: b.actor.handle,
                    display_name,
                    avatar_url: b.actor.avatar,
                    reason: b.reason.filter(|s| !s.trim().is_empty()),
                    banned_by: b.banned_by,
                    banned_at: b.banned_at,
                }
            })
            .collect())
    }

    pub fn list_moderation_log(
        &self,
        community_did: &str,
        managing_app: &str,
    ) -> Result<Vec<ModerationLogEntry>, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let raw = self.xrpc_get(
            "social.colibri.beta.community.listModerationLog",
            &[("community", community_did), ("limit", "50")],
            Some(&proxy),
        )?;
        #[derive(Deserialize)]
        struct Wrap {
            #[serde(default)]
            entries: Vec<RawModEntry>,
        }
        let w: Wrap = serde_json::from_str(&raw)?;
        Ok(w.entries.into_iter().map(map_raw_moderation_entry).collect())
    }

    pub fn list_roles(
        &self,
        community_did: &str,
        managing_app: &str,
    ) -> Result<Vec<SpaceRole>, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let raw = self.xrpc_get(
            "social.colibri.beta.community.listRoles",
            &[("community", community_did)],
            Some(&proxy),
        )?;
        #[derive(Deserialize)]
        struct Wrap {
            #[serde(default)]
            roles: Vec<RawRoleView>,
        }
        let w: Wrap = serde_json::from_str(&raw)?;
        Ok(w.roles.into_iter().map(map_raw_role).collect())
    }

    pub fn create_role(
        &self,
        community_did: &str,
        managing_app: &str,
        name: &str,
        color: Option<&str>,
        permissions: &[String],
        hoisted: bool,
        mentionable: bool,
    ) -> Result<SpaceRole, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let mut body = json!({
            "community": community_did,
            "name": name,
            "permissions": permissions,
            "hoisted": hoisted,
            "mentionable": mentionable,
        });
        if let Some(c) = color.map(str::trim).filter(|s| !s.is_empty()) {
            body.as_object_mut().unwrap().insert("color".into(), json!(c));
        }
        let raw = self.xrpc_post("social.colibri.beta.role.create", &body, Some(&proxy))?;
        #[derive(Deserialize)]
        struct Wrap {
            role: RawRoleView,
        }
        let w: Wrap = serde_json::from_str(&raw)?;
        Ok(map_raw_role(w.role))
    }

    pub fn update_role(
        &self,
        community_did: &str,
        managing_app: &str,
        role_rkey: &str,
        name: Option<&str>,
        color: Option<&str>,
        permissions: Option<&[String]>,
        hoisted: Option<bool>,
        mentionable: Option<bool>,
    ) -> Result<SpaceRole, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let mut body = json!({
            "community": community_did,
            "role": role_rkey,
        });
        let obj = body.as_object_mut().unwrap();
        if let Some(n) = name {
            obj.insert("name".into(), json!(n));
        }
        if let Some(c) = color.map(str::trim).filter(|s| !s.is_empty()) {
            obj.insert("color".into(), json!(c));
        }
        if let Some(p) = permissions {
            obj.insert("permissions".into(), json!(p));
        }
        if let Some(h) = hoisted {
            obj.insert("hoisted".into(), json!(h));
        }
        if let Some(m) = mentionable {
            obj.insert("mentionable".into(), json!(m));
        }
        let raw = self.xrpc_post("social.colibri.beta.role.update", &body, Some(&proxy))?;
        #[derive(Deserialize)]
        struct Wrap {
            role: RawRoleView,
        }
        let w: Wrap = serde_json::from_str(&raw)?;
        Ok(map_raw_role(w.role))
    }

    pub fn delete_role(
        &self,
        community_did: &str,
        managing_app: &str,
        role_rkey: &str,
    ) -> Result<(), AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let body = json!({
            "community": community_did,
            "role": role_rkey,
        });
        self.xrpc_post("social.colibri.beta.role.delete", &body, Some(&proxy))?;
        Ok(())
    }

    pub fn set_member_roles(
        &self,
        community_did: &str,
        managing_app: &str,
        subject_did: &str,
        roles: &[String],
    ) -> Result<Vec<String>, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let body = json!({
            "community": community_did,
            "subject": subject_did,
            "roles": roles,
        });
        let raw = self.xrpc_post(
            "social.colibri.beta.community.setMemberRoles",
            &body,
            Some(&proxy),
        )?;
        #[derive(Deserialize)]
        struct Wrap {
            member: RawMemberRoles,
        }
        #[derive(Deserialize)]
        struct RawMemberRoles {
            #[serde(default)]
            roles: Vec<String>,
        }
        let w: Wrap = serde_json::from_str(&raw)?;
        Ok(w.member.roles)
    }

    pub fn list_applications(
        &self,
        community_did: &str,
        managing_app: &str,
        include_dismissed: bool,
    ) -> Result<Vec<JoinApplication>, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let include = if include_dismissed { "true" } else { "false" };
        let raw = self.xrpc_get(
            "social.colibri.beta.community.listApplications",
            &[
                ("community", community_did),
                ("includeDismissed", include),
                ("limit", "50"),
            ],
            Some(&proxy),
        )?;
        #[derive(Deserialize)]
        struct Wrap {
            #[serde(default)]
            applications: Vec<RawAppView>,
        }
        let w: Wrap = serde_json::from_str(&raw)?;
        Ok(w.applications
            .into_iter()
            .map(map_raw_application)
            .collect())
    }

    pub fn approve_application(
        &self,
        community_did: &str,
        managing_app: &str,
        subject_did: &str,
    ) -> Result<(), AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let body = json!({
            "community": community_did,
            "subject": subject_did,
        });
        self.xrpc_post(
            "social.colibri.beta.community.approveApplication",
            &body,
            Some(&proxy),
        )?;
        Ok(())
    }

    pub fn dismiss_application(
        &self,
        community_did: &str,
        managing_app: &str,
        subject_did: &str,
    ) -> Result<(), AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let body = json!({
            "community": community_did,
            "subject": subject_did,
        });
        self.xrpc_post(
            "social.colibri.beta.community.dismissApplication",
            &body,
            Some(&proxy),
        )?;
        Ok(())
    }

    pub fn list_channels(
        &self,
        community_did: &str,
        managing_app: &str,
    ) -> Result<Vec<Channel>, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };

        #[derive(Deserialize)]
        struct CategoriesResp {
            #[serde(default)]
            categories: Vec<RawCategory>,
            #[serde(default, alias = "uncategorizedChannels", alias = "uncategorized")]
            channels: Vec<RawChannel>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct RawCategory {
            #[serde(default)]
            rkey: Option<String>,
            #[serde(default)]
            id: Option<String>,
            #[serde(default)]
            uri: Option<String>,
            #[serde(default)]
            name: String,
            #[serde(default)]
            order: Option<i32>,
            #[serde(default)]
            position: Option<i32>,
            #[serde(default)]
            channel_order: Vec<String>,
            #[serde(default)]
            channels: Vec<RawChannel>,
        }
        #[derive(Deserialize)]
        struct ChannelsResp {
            #[serde(default)]
            channels: Vec<RawChannel>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct RawChannel {
            space: String,
            #[serde(rename = "type", default)]
            channel_type: String,
            name: String,
            #[serde(default)]
            description: String,
            #[serde(default)]
            position: Option<i32>,
            #[serde(default)]
            order: Option<i32>,
            #[serde(default)]
            viewer: Option<RawChannelViewer>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct RawChannelViewer {
            #[serde(default = "default_true")]
            can_read: bool,
            #[serde(default = "default_true")]
            can_post: bool,
        }

        fn map_channel(
            c: RawChannel,
            community_did: &str,
            category_id: Option<String>,
            category_name: Option<String>,
            category_order: i32,
            position: i32,
        ) -> Channel {
            Channel {
                id: c.space,
                space_id: community_did.to_string(),
                name: c.name,
                topic: c.description,
                kind: if c.channel_type.contains("voice") {
                    ChannelKind::Voice
                } else {
                    ChannelKind::Text
                },
                can_post: c.viewer.as_ref().is_none_or(|v| v.can_post),
                category_id,
                category_name,
                category_order,
                position,
            }
        }

        // Fetch both listCategories (layout + channelOrder) and listChannels (includes uncategorized).
        let categories_resp = self
            .xrpc_get(
                "social.colibri.beta.community.listCategories",
                &[("community", community_did)],
                Some(&proxy),
            )
            .ok()
            .and_then(|raw_cats| serde_json::from_str::<CategoriesResp>(&raw_cats).ok())
            .filter(|resp| !resp.categories.is_empty() || !resp.channels.is_empty());

        let channels_res = self
            .xrpc_get(
                "social.colibri.beta.community.listChannels",
                &[("community", community_did)],
                Some(&proxy),
            )
            .and_then(|raw| serde_json::from_str::<ChannelsResp>(&raw).map_err(Into::into));

        if let Some(resp) = categories_resp {
            let mut out = Vec::new();
            let mut seen_ids: std::collections::HashSet<String> = std::collections::HashSet::new();

            fn record_seen(seen_ids: &mut std::collections::HashSet<String>, space: &str) {
                seen_ids.insert(space.to_string());
                seen_ids.insert(channel_key(space).to_string());
            }

            for (pos, c) in resp.channels.into_iter().enumerate() {
                if c.viewer.as_ref().is_some_and(|v| !v.can_read) {
                    record_seen(&mut seen_ids, &c.space);
                    continue;
                }
                let ch_pos = c.position.or(c.order).unwrap_or(pos as i32);
                record_seen(&mut seen_ids, &c.space);
                out.push(map_channel(c, community_did, None, None, -1, ch_pos));
            }
            for (cat_idx, cat) in resp.categories.into_iter().enumerate() {
                let cat_order = cat.order.or(cat.position).unwrap_or(cat_idx as i32);
                let cat_id = cat
                    .rkey
                    .or(cat.id)
                    .or(cat.uri)
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| Some(format!("cat-{cat_idx}")));
                let cat_name = if cat.name.trim().is_empty() {
                    None
                } else {
                    Some(cat.name)
                };

                let mut chs: Vec<RawChannel> = cat
                    .channels
                    .into_iter()
                    .filter(|c| {
                        if c.viewer.as_ref().is_some_and(|v| !v.can_read) {
                            record_seen(&mut seen_ids, &c.space);
                            false
                        } else {
                            true
                        }
                    })
                    .collect();

                if !cat.channel_order.is_empty() {
                    let order_index = |c: &RawChannel| -> usize {
                        let key = channel_key(&c.space);
                        cat.channel_order
                            .iter()
                            .position(|id| id == &c.space || id == key)
                            .unwrap_or(usize::MAX)
                    };
                    chs.sort_by_key(order_index);
                }

                for (pos, c) in chs.into_iter().enumerate() {
                    let ch_pos = if !cat.channel_order.is_empty() {
                        pos as i32
                    } else {
                        c.position.or(c.order).unwrap_or(pos as i32)
                    };
                    record_seen(&mut seen_ids, &c.space);
                    out.push(map_channel(
                        c,
                        community_did,
                        cat_id.clone(),
                        cat_name.clone(),
                        cat_order,
                        ch_pos,
                    ));
                }
            }

            if let Ok(ch_resp) = channels_res {
                for (pos, c) in ch_resp.channels.into_iter().enumerate() {
                    if c.viewer.as_ref().is_some_and(|v| !v.can_read) {
                        continue;
                    }
                    let key = channel_key(&c.space);
                    if seen_ids.contains(&c.space) || seen_ids.contains(key) {
                        continue;
                    }
                    let ch_pos = c.position.or(c.order).unwrap_or(pos as i32);
                    record_seen(&mut seen_ids, &c.space);
                    out.push(map_channel(c, community_did, None, None, -1, ch_pos));
                }
            }

            out.sort_by_key(|c| (c.category_order, c.position));
            return Ok(out);
        }

        let resp = channels_res?;
        Ok(resp
            .channels
            .into_iter()
            .filter(|c| c.viewer.as_ref().is_none_or(|v| v.can_read))
            .enumerate()
            .map(|(idx, c)| {
                let pos = c.position.or(c.order).unwrap_or(idx as i32);
                map_channel(c, community_did, None, None, -1, pos)
            })
            .collect())
    }

    pub fn list_messages(
        &self,
        channel_space: &str,
        managing_app: &str,
        limit: u32,
    ) -> Result<Vec<Message>, AtprotoError> {
        self.list_messages_page(channel_space, managing_app, limit, None)
            .map(|p| p.messages)
    }

    pub fn list_messages_page(
        &self,
        channel_space: &str,
        managing_app: &str,
        limit: u32,
        cursor: Option<&str>,
    ) -> Result<MessagePage, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let limit_str = limit.clamp(1, 100).to_string();
        let mut params: Vec<(&str, &str)> =
            vec![("channel", channel_space), ("limit", &limit_str)];
        if let Some(c) = cursor.map(str::trim).filter(|c| !c.is_empty()) {
            params.push(("cursor", c));
        }
        let raw = self.xrpc_get(
            "social.colibri.beta.channel.listMessages",
            &params,
            Some(&proxy),
        )?;

        #[derive(Deserialize)]
        struct Resp {
            #[serde(default)]
            messages: Vec<RawMessageView>,
            #[serde(default)]
            cursor: Option<String>,
        }

        let session = self.current_session();
        let my_did = session.did;
        let appview_url = session.appview_url;
        let resp: Resp = serde_json::from_str(&raw)?;
        // AppView returns newest-first; reverse so feed renders chronologically top-to-bottom.
        let mut items: Vec<Message> = resp
            .messages
            .into_iter()
            .map(|m| map_raw_message(m, &my_did, &appview_url))
            .collect();
        items.reverse();
        Ok(MessagePage {
            messages: items,
            cursor: resp.cursor.filter(|c| !c.trim().is_empty()),
        })
    }

    /// Fetch per-channel unread statuses (`social.colibri.beta.channel.listUnreadStatus`).
    pub fn list_unread_status(
        &self,
        community_did: Option<&str>,
        managing_app: &str,
    ) -> Result<Vec<UnreadStatus>, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let mut params: Vec<(&str, &str)> = vec![("limit", "100")];
        if let Some(c) = community_did.map(str::trim).filter(|s| !s.is_empty()) {
            params.push(("community", c));
        }
        let raw = self.xrpc_get(
            "social.colibri.beta.channel.listUnreadStatus",
            &params,
            Some(&proxy),
        )?;
        Ok(parse_unread_statuses_response(&raw)?)
    }

    /// Fetch the requesting user's notification inbox (`social.colibri.beta.notification.listNotifications`).
    pub fn list_notifications(
        &self,
        limit: u32,
        cursor: Option<&str>,
    ) -> Result<NotificationPage, AtprotoError> {
        let appview_did = self.appview_did()?;
        let limit_s = limit.clamp(1, 100).to_string();
        let mut params: Vec<(&str, &str)> = vec![("limit", &limit_s)];
        if let Some(c) = cursor.map(str::trim).filter(|s| !s.is_empty()) {
            params.push(("cursor", c));
        }
        let raw = self.xrpc_get(
            "social.colibri.beta.notification.listNotifications",
            &params,
            Some(&appview_did),
        )?;
        #[derive(Deserialize)]
        struct Wrap {
            #[serde(default)]
            notifications: Vec<RawNotificationView>,
            #[serde(default)]
            cursor: Option<String>,
        }
        let appview_url = self.current_session().appview_url;
        let parsed: Wrap = serde_json::from_str(&raw)?;
        let notifications = parsed
            .notifications
            .into_iter()
            .map(|n| map_raw_notification(n, &appview_url))
            .collect();
        Ok(NotificationPage {
            notifications,
            cursor: parsed.cursor.filter(|c| !c.trim().is_empty()),
        })
    }

    /// Fetch the requesting user's preferences (`social.colibri.beta.actor.getPreferences`).
    pub fn get_preferences(&self) -> Result<ActorPreferences, AtprotoError> {
        let appview_did = self.appview_did()?;
        let raw = self.xrpc_get(
            "social.colibri.beta.actor.getPreferences",
            &[],
            Some(&appview_did),
        )?;
        #[derive(Deserialize)]
        struct Wrap {
            preferences: RawActorPreferences,
        }
        let parsed: Wrap = serde_json::from_str(&raw)?;
        Ok(map_raw_preferences(parsed.preferences))
    }

    fn prefs_space(&self) -> String {
        let my_did = self.current_session().did;
        format!("at:space/{my_did}/social.colibri.beta.actor.preferences/self")
    }

    fn space_get_record(
        &self,
        space: &str,
        collection: &str,
        rkey: &str,
    ) -> Result<Option<Value>, AtprotoError> {
        let mode = self.resolve_write_mode();
        let raw = if mode == "native" {
            let my_did = self.current_session().did;
            self.xrpc_get(
                "com.atproto.space.getRecord",
                &[
                    ("space", space),
                    ("repo", &my_did),
                    ("collection", collection),
                    ("rkey", rkey),
                ],
                None,
            )
        } else {
            let appview_did = self.appview_did()?;
            self.xrpc_get(
                "social.colibri.beta.polyfill.getRecord",
                &[
                    ("space", space),
                    ("collection", collection),
                    ("rkey", rkey),
                ],
                Some(&appview_did),
            )
        };
        match raw {
            Ok(body) => {
                let parsed: Value = serde_json::from_str(&body)?;
                Ok(parsed.get("value").cloned())
            }
            Err(AtprotoError::Xrpc { status: 400 | 404, .. }) => Ok(None),
            Err(err) => Err(err),
        }
    }

    fn space_list_own_records(
        &self,
        space: &str,
        collection: &str,
    ) -> Result<Vec<(String, Value)>, AtprotoError> {
        let mode = self.resolve_write_mode();
        let my_did = self.current_session().did;
        let appview_did = if mode == "native" {
            None
        } else {
            Some(self.appview_did()?)
        };
        let mut out = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let raw = if mode == "native" {
                let mut params = vec![
                    ("space", space),
                    ("repo", my_did.as_str()),
                    ("collection", collection),
                    ("limit", "100"),
                ];
                if let Some(ref c) = cursor {
                    params.push(("cursor", c.as_str()));
                }
                self.xrpc_get("com.atproto.space.listRecords", &params, None)?
            } else {
                let mut params = vec![
                    ("space", space),
                    ("collection", collection),
                    ("limit", "100"),
                ];
                if let Some(ref c) = cursor {
                    params.push(("cursor", c.as_str()));
                }
                self.xrpc_get(
                    "social.colibri.beta.polyfill.listRecords",
                    &params,
                    appview_did.as_deref(),
                )?
            };
            let parsed: Value = serde_json::from_str(&raw)?;
            if let Some(records) = parsed.get("records").and_then(Value::as_array) {
                for rec in records {
                    let rkey = rec
                        .get("uri")
                        .and_then(Value::as_str)
                        .and_then(|u| u.rsplit('/').next())
                        .map(str::to_string);
                    if let (Some(rk), Some(val)) = (rkey, rec.get("value").cloned()) {
                        out.push((rk, val));
                    }
                }
            }
            match parsed
                .get("cursor")
                .and_then(Value::as_str)
                .filter(|c| !c.is_empty())
            {
                Some(next) => cursor = Some(next.to_string()),
                None => break,
            }
        }
        Ok(out)
    }

    /// Persist preferred sidebar community order in `social.colibri.beta.actor.settings/self`,
    /// preserving all other settings fields on the record. Returns the preferences space URI.
    pub fn set_community_order(&self, community_order: &[String]) -> Result<String, AtprotoError> {
        let prefs_space = self.prefs_space();
        let mut record = self
            .space_get_record(&prefs_space, "social.colibri.beta.actor.settings", "self")?
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}));
        if let Some(obj) = record.as_object_mut() {
            obj.insert(
                "$type".into(),
                Value::String("social.colibri.beta.actor.settings".into()),
            );
            obj.insert("communityOrder".into(), json!(community_order));
        }
        self.space_write(
            SpaceWriteOp::Update,
            &prefs_space,
            "",
            "social.colibri.beta.actor.settings",
            "self",
            Some(record),
        )?;
        Ok(prefs_space)
    }

    /// Create or delete `social.colibri.beta.actor.mute` records in the user's preferences space.
    /// Returns the preferences space URI.
    pub fn set_mute(&self, subject: &MuteSubject, muted: bool) -> Result<String, AtprotoError> {
        let prefs_space = self.prefs_space();
        let existing =
            self.space_list_own_records(&prefs_space, "social.colibri.beta.actor.mute")?;
        let matching_rkeys: Vec<String> = existing
            .into_iter()
            .filter_map(|(rkey, val)| {
                let subj = val.get("subject")?;
                let kind = subj.get("$type").and_then(Value::as_str).unwrap_or_default();
                let matches = match subject {
                    MuteSubject::Actor(did) => {
                        kind.ends_with("#mutedActor")
                            && subj.get("did").and_then(Value::as_str) == Some(did.as_str())
                    }
                    MuteSubject::Channel(ch) => {
                        kind.ends_with("#mutedChannel")
                            && subj.get("channel").and_then(Value::as_str) == Some(ch.as_str())
                    }
                    MuteSubject::Thread(th) => {
                        kind.ends_with("#mutedThread")
                            && subj.get("thread").and_then(Value::as_str) == Some(th.as_str())
                    }
                };
                if matches {
                    Some(rkey)
                } else {
                    None
                }
            })
            .collect();

        if muted {
            if matching_rkeys.is_empty() {
                let subject_json = match subject {
                    MuteSubject::Actor(did) => json!({
                        "$type": "social.colibri.beta.actor.defs#mutedActor",
                        "did": did,
                    }),
                    MuteSubject::Channel(ch) => json!({
                        "$type": "social.colibri.beta.actor.defs#mutedChannel",
                        "channel": ch,
                    }),
                    MuteSubject::Thread(th) => json!({
                        "$type": "social.colibri.beta.actor.defs#mutedThread",
                        "thread": th,
                    }),
                };
                let rkey = generate_tid();
                let record = json!({
                    "$type": "social.colibri.beta.actor.mute",
                    "subject": subject_json,
                    "createdAt": utc_now_iso(),
                });
                self.space_write(
                    SpaceWriteOp::Create,
                    &prefs_space,
                    "",
                    "social.colibri.beta.actor.mute",
                    &rkey,
                    Some(record),
                )?;
            }
        } else {
            for rkey in matching_rkeys {
                self.space_write(
                    SpaceWriteOp::Delete,
                    &prefs_space,
                    "",
                    "social.colibri.beta.actor.mute",
                    &rkey,
                    None,
                )?;
            }
        }
        Ok(prefs_space)
    }

    /// Fetch unread notification count (`social.colibri.beta.notification.getUnreadCount`).
    pub fn get_unread_notification_count(&self) -> Result<u32, AtprotoError> {
        let appview_did = self.appview_did()?;
        let raw = self.xrpc_get(
            "social.colibri.beta.notification.getUnreadCount",
            &[],
            Some(&appview_did),
        )?;
        #[derive(Deserialize)]
        struct Wrap {
            #[serde(default)]
            count: u32,
        }
        let parsed: Wrap = serde_json::from_str(&raw)?;
        Ok(parsed.count)
    }

    /// Mark notifications raised at or before `seen_at` as seen (`social.colibri.beta.notification.updateSeen`).
    pub fn mark_notifications_seen(&self, seen_at: &str) -> Result<u32, AtprotoError> {
        let appview_did = self.appview_did()?;
        let body = json!({ "seenAt": seen_at });
        let raw = self.xrpc_post(
            "social.colibri.beta.notification.updateSeen",
            &body,
            Some(&appview_did),
        )?;
        #[derive(Deserialize)]
        struct Wrap {
            #[serde(default)]
            unread: u32,
        }
        let parsed: Wrap = serde_json::from_str(&raw)?;
        Ok(parsed.unread)
    }

    /// Clear notifications up to `cleared_at` (`social.colibri.beta.notification.clear`).
    pub fn clear_notifications(&self, cleared_at: &str) -> Result<u32, AtprotoError> {
        let appview_did = self.appview_did()?;
        let body = json!({ "clearedAt": cleared_at });
        let raw = self.xrpc_post(
            "social.colibri.beta.notification.clear",
            &body,
            Some(&appview_did),
        )?;
        #[derive(Deserialize)]
        struct Wrap {
            #[serde(default)]
            unread: u32,
        }
        let parsed: Wrap = serde_json::from_str(&raw)?;
        Ok(parsed.unread)
    }

    /// Push read cursors for a community (`social.colibri.beta.channel.putReadCursors`).
    pub fn put_read_cursors(
        &self,
        community_did: &str,
        managing_app: &str,
        cursors: &[(&str, &str)],
    ) -> Result<Vec<UnreadStatus>, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let cursor_values: Vec<Value> = cursors
            .iter()
            .filter_map(|(channel, cursor)| {
                let c_trim = cursor.trim();
                if c_trim.is_empty() {
                    return None;
                }
                let rkey = channel
                    .rsplit_once('#')
                    .map(|(_, k)| k)
                    .or_else(|| channel.rsplit_once('/').map(|(_, k)| k))
                    .unwrap_or(channel);
                if rkey.is_empty() {
                    return None;
                }
                Some(json!({ "channel": rkey, "cursor": c_trim }))
            })
            .collect();
        if cursor_values.is_empty() {
            return Ok(Vec::new());
        }
        let body = json!({
            "community": community_did,
            "cursors": cursor_values,
        });
        let raw = self.xrpc_post(
            "social.colibri.beta.channel.putReadCursors",
            &body,
            Some(&proxy),
        )?;
        Ok(parse_unread_statuses_response(&raw)?)
    }

    pub fn list_threads(
        &self,
        community_did: &str,
        managing_app: &str,
        channel_space: Option<&str>,
        limit: u32,
    ) -> Result<Vec<ThreadSummary>, AtprotoError> {
        self.list_threads_page(community_did, managing_app, channel_space, limit, None)
            .map(|p| p.threads)
    }

    pub fn list_threads_page(
        &self,
        community_did: &str,
        managing_app: &str,
        channel_space: Option<&str>,
        limit: u32,
        cursor: Option<&str>,
    ) -> Result<ThreadPage, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let limit_str = limit.clamp(1, 100).to_string();
        let mut params: Vec<(&str, &str)> =
            vec![("community", community_did), ("limit", &limit_str)];
        if let Some(ch) = channel_space.map(str::trim).filter(|c| !c.is_empty()) {
            params.push(("channel", ch));
        }
        if let Some(c) = cursor.map(str::trim).filter(|c| !c.is_empty()) {
            params.push(("cursor", c));
        }
        let raw = self.xrpc_get(
            "social.colibri.beta.thread.listThreads",
            &params,
            Some(&proxy),
        )?;
        #[derive(Deserialize)]
        struct Resp {
            #[serde(default)]
            threads: Vec<RawThreadView>,
            #[serde(default)]
            cursor: Option<String>,
        }
        let resp: Resp = serde_json::from_str(&raw)?;
        Ok(ThreadPage {
            threads: resp.threads.into_iter().map(map_raw_thread).collect(),
            cursor: resp.cursor.filter(|c| !c.trim().is_empty()),
        })
    }

    pub fn get_thread(
        &self,
        thread_space: &str,
        managing_app: &str,
    ) -> Result<ThreadSummary, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let raw = self.xrpc_get(
            "social.colibri.beta.thread.getThread",
            &[("thread", thread_space)],
            Some(&proxy),
        )?;
        #[derive(Deserialize)]
        struct Resp {
            thread: RawThreadView,
        }
        let resp: Resp = serde_json::from_str(&raw)?;
        Ok(map_raw_thread(resp.thread))
    }

    pub fn create_thread(
        &self,
        community_did: &str,
        managing_app: &str,
        channel_space: &str,
        name: &str,
        anchor: Option<&ThreadAnchor>,
    ) -> Result<ThreadSummary, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let mut body = json!({
            "community": community_did,
            "channel": channel_space,
            "name": name,
        });
        if let Some(anchor) = anchor {
            let mut anchor_obj = json!({
                "space": anchor.space,
                "did": anchor.did,
                "rkey": anchor.rkey,
            });
            if let Some(cid) = anchor.cid.as_deref().filter(|c| !c.is_empty()) {
                anchor_obj["cid"] = Value::String(cid.to_string());
            }
            body["anchor"] = anchor_obj;
        }
        let raw = self.xrpc_post(
            "social.colibri.beta.thread.create",
            &body,
            Some(&proxy),
        )?;
        #[derive(Deserialize)]
        struct Resp {
            thread: RawThreadView,
        }
        let resp: Resp = serde_json::from_str(&raw)?;
        Ok(map_raw_thread(resp.thread))
    }

    /// Mark the current user as following a thread (`social.colibri.beta.thread.follow` at key `self`).
    pub fn follow_thread(
        &self,
        thread_space: &str,
        managing_app: &str,
    ) -> Result<(), AtprotoError> {
        let record = json!({
            "$type": "social.colibri.beta.thread.follow",
            "createdAt": utc_now_iso(),
        });
        self.space_write(
            SpaceWriteOp::Update,
            thread_space,
            managing_app,
            "social.colibri.beta.thread.follow",
            "self",
            Some(record),
        )
    }

    /// Remove the current user's follow record (`social.colibri.beta.thread.follow` at key `self`).
    pub fn unfollow_thread(
        &self,
        thread_space: &str,
        managing_app: &str,
    ) -> Result<(), AtprotoError> {
        self.space_write(
            SpaceWriteOp::Delete,
            thread_space,
            managing_app,
            "social.colibri.beta.thread.follow",
            "self",
            None,
        )
    }

    /// Rename, close/reopen, or lock/unlock a thread (`social.colibri.beta.thread.update`).
    pub fn update_thread(
        &self,
        thread_space: &str,
        managing_app: &str,
        name: Option<&str>,
        closed: Option<bool>,
        locked: Option<bool>,
    ) -> Result<ThreadSummary, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let mut body = json!({ "thread": thread_space });
        if let Some(n) = name.map(str::trim).filter(|n| !n.is_empty()) {
            body["name"] = Value::String(n.to_string());
        }
        if let Some(c) = closed {
            body["closed"] = Value::Bool(c);
        }
        if let Some(l) = locked {
            body["locked"] = Value::Bool(l);
        }
        let raw = self.xrpc_post(
            "social.colibri.beta.thread.update",
            &body,
            Some(&proxy),
        )?;
        #[derive(Deserialize)]
        struct Resp {
            thread: RawThreadView,
        }
        let resp: Resp = serde_json::from_str(&raw)?;
        Ok(map_raw_thread(resp.thread))
    }

    /// Delete a thread (`social.colibri.beta.thread.delete`).
    pub fn delete_thread(
        &self,
        thread_space: &str,
        managing_app: &str,
    ) -> Result<(), AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let body = json!({ "thread": thread_space });
        self.xrpc_post("social.colibri.beta.thread.delete", &body, Some(&proxy))?;
        Ok(())
    }

    pub fn get_polyfill_status(&self) -> Result<String, AtprotoError> {
        let appview_did = self.appview_did()?;
        let raw = self.xrpc_get(
            "social.colibri.beta.polyfill.getStatus",
            &[],
            Some(&appview_did),
        )?;
        #[derive(Deserialize)]
        struct Resp {
            mode: String,
        }
        let resp: Resp = serde_json::from_str(&raw)?;
        *self.write_mode.lock().expect("write_mode lock poisoned") = Some(resp.mode.clone());
        Ok(resp.mode)
    }

    fn resolve_write_mode(&self) -> String {
        let cached = self
            .write_mode
            .lock()
            .expect("write_mode lock poisoned")
            .clone();
        match cached {
            Some(m) => m,
            None => self.get_polyfill_status().unwrap_or_else(|_| "polyfill".into()),
        }
    }

    /// List community members for `@mention` autocomplete and member lists.
    pub fn list_members(
        &self,
        community_did: &str,
        managing_app: &str,
        limit: u32,
    ) -> Result<Vec<MemberProfile>, AtprotoError> {
        self.list_members_page(community_did, managing_app, limit, None)
            .map(|p| p.members)
    }

    pub fn list_members_page(
        &self,
        community_did: &str,
        managing_app: &str,
        limit: u32,
        cursor: Option<&str>,
    ) -> Result<MemberPage, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let limit_str = limit.clamp(1, 100).to_string();
        let mut params: Vec<(&str, &str)> =
            vec![("community", community_did), ("limit", &limit_str)];
        if let Some(c) = cursor.map(str::trim).filter(|c| !c.is_empty()) {
            params.push(("cursor", c));
        }
        let raw = self.xrpc_get(
            "social.colibri.beta.community.listMembers",
            &params,
            Some(&proxy),
        )?;

        #[derive(Deserialize)]
        struct Resp {
            #[serde(default)]
            members: Vec<RawMember>,
            #[serde(default)]
            cursor: Option<String>,
        }
        let resp: Resp = serde_json::from_str(&raw)?;
        let members = resp.members.into_iter().map(map_raw_member).collect();
        Ok(MemberPage {
            members,
            cursor: resp.cursor.filter(|c| !c.trim().is_empty()),
        })
    }

    /// Upload raw bytes to the user's PDS via `com.atproto.repo.uploadBlob`.
    pub fn upload_repo_blob(&self, bytes: &[u8], mime_type: &str) -> Result<Value, AtprotoError> {
        let raw = self.xrpc_post_bytes(
            "com.atproto.repo.uploadBlob",
            &[],
            bytes,
            mime_type,
            None,
        )?;
        let parsed: Value = serde_json::from_str(&raw)?;
        parsed
            .get("blob")
            .cloned()
            .ok_or_else(|| AtprotoError::Auth("uploadBlob response missing blob field".into()))
    }

    /// Upload an attachment blob for a Colibri channel (auto-routing native PDS vs polyfill).
    pub fn upload_space_blob(
        &self,
        channel_space: &str,
        managing_app: &str,
        bytes: &[u8],
        mime_type: &str,
    ) -> Result<Value, AtprotoError> {
        let mode = self.resolve_write_mode();
        if mode == "native" {
            self.upload_repo_blob(bytes, mime_type)
        } else {
            let proxy = if managing_app.is_empty() {
                self.appview_did()?
            } else {
                managing_app.to_string()
            };
            let raw = self.xrpc_post_bytes(
                "social.colibri.beta.polyfill.uploadBlob",
                &[("space", channel_space)],
                bytes,
                mime_type,
                Some(&proxy),
            )?;
            let parsed: Value = serde_json::from_str(&raw)?;
            parsed
                .get("blob")
                .cloned()
                .ok_or_else(|| AtprotoError::Auth("polyfill.uploadBlob response missing blob".into()))
        }
    }

    fn space_write(
        &self,
        op: SpaceWriteOp,
        channel_space: &str,
        managing_app: &str,
        collection: &str,
        rkey: &str,
        record: Option<Value>,
    ) -> Result<(), AtprotoError> {
        let mode = self.resolve_write_mode();
        if mode == "native" {
            let my_did = self.current_session().did;
            let nsid = match op {
                SpaceWriteOp::Create => "com.atproto.space.createRecord",
                SpaceWriteOp::Update => "com.atproto.space.putRecord",
                SpaceWriteOp::Delete => "com.atproto.space.deleteRecord",
            };
            let mut body = json!({
                "space": channel_space,
                "repo": my_did,
                "collection": collection,
                "rkey": rkey,
            });
            if let Some(rec) = record {
                body["record"] = rec;
            }
            self.xrpc_post(nsid, &body, None)?;
        } else {
            let proxy = if managing_app.is_empty() {
                self.appview_did()?
            } else {
                managing_app.to_string()
            };
            let write_type = match op {
                SpaceWriteOp::Create => "social.colibri.beta.polyfill.applyWrites#create",
                SpaceWriteOp::Update => "social.colibri.beta.polyfill.applyWrites#update",
                SpaceWriteOp::Delete => "social.colibri.beta.polyfill.applyWrites#delete",
            };
            let mut write = json!({
                "$type": write_type,
                "collection": collection,
                "rkey": rkey,
            });
            if let Some(val) = record {
                write["value"] = val;
            }
            let body = json!({
                "space": channel_space,
                "writes": [write],
            });
            self.xrpc_post(
                "social.colibri.beta.polyfill.applyWrites",
                &body,
                Some(&proxy),
            )?;
        }
        Ok(())
    }

    /// Send a real message to a Colibri channel (auto-routing between native space PDS writes
    /// and AppView `polyfill.applyWrites`), including rich facets and optional attachments.
    pub fn send_message(
        &self,
        channel_space: &str,
        managing_app: &str,
        text: &str,
        facets: &[TextFacet],
        parent_uri: Option<&str>,
        attachments: &[PendingAttachment],
    ) -> Result<String, AtprotoError> {
        let rkey = generate_tid();
        let now = utc_now_iso();
        let mut record = json!({
            "$type": "social.colibri.beta.message",
            "text": text,
            "createdAt": now,
        });
        let effective_facets: Vec<TextFacet> = if facets.is_empty() {
            detect_url_facets(text)
        } else {
            facets.to_vec()
        };
        let facet_json = facets_to_colibri_json(&effective_facets);
        if !facet_json.is_empty() {
            record["facets"] = Value::Array(facet_json);
        }
        if let Some(uri) = parent_uri {
            record["parentUri"] = Value::String(uri.to_string());
        }

        if !attachments.is_empty() {
            let mut uploaded_att = Vec::with_capacity(attachments.len());
            for att in attachments {
                let bytes = fs::read(&att.local_path).map_err(|e| {
                    AtprotoError::Auth(format!("failed to read attachment '{}': {e}", att.file_name))
                })?;
                let mime = if att.mime_type.trim().is_empty() {
                    detect_media_format(&bytes, None)
                        .map(|f| match f {
                            crate::media::MediaFormat::Png => "image/png",
                            crate::media::MediaFormat::Jpeg => "image/jpeg",
                            crate::media::MediaFormat::Webp => "image/webp",
                            crate::media::MediaFormat::Gif => "image/gif",
                        })
                        .unwrap_or("application/octet-stream")
                        .to_string()
                } else {
                    att.mime_type.clone()
                };
                let blob = self.upload_space_blob(channel_space, managing_app, &bytes, &mime)?;
                let mut obj = json!({
                    "blob": blob,
                    "name": att.file_name,
                });
                let dims = att
                    .width
                    .zip(att.height)
                    .or_else(|| read_image_dimensions(&bytes));
                if let Some((w, h)) = dims {
                    obj["width"] = Value::from(w);
                    obj["height"] = Value::from(h);
                }
                if !att.alt.trim().is_empty() {
                    obj["alt"] = Value::String(att.alt.trim().to_string());
                }
                if att.spoiler {
                    obj["spoiler"] = Value::Bool(true);
                }
                uploaded_att.push(obj);
            }
            record["attachments"] = Value::Array(uploaded_att);
        }

        self.space_write(
            SpaceWriteOp::Create,
            channel_space,
            managing_app,
            "social.colibri.beta.message",
            &rkey,
            Some(record),
        )?;

        Ok(rkey)
    }

    /// Edit an existing message authored by the current user, returning the `updatedAt` timestamp.
    pub fn edit_message(
        &self,
        channel_space: &str,
        managing_app: &str,
        rkey: &str,
        new_text: &str,
        facets: &[TextFacet],
        created_at_iso: &str,
        parent_uri: Option<&str>,
    ) -> Result<String, AtprotoError> {
        let my_did = self.current_session().did;
        let updated_at = utc_now_iso();

        // Best-effort fetch of the existing record in both native and polyfill modes so
        // attachments and any unknown fields are preserved on edit.
        let mut record = self
            .xrpc_get(
                "com.atproto.space.getRecord",
                &[
                    ("space", channel_space),
                    ("repo", &my_did),
                    ("collection", "social.colibri.beta.message"),
                    ("rkey", rkey),
                ],
                None,
            )
            .ok()
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            .and_then(|v| v.get("value").cloned())
            .filter(Value::is_object)
            .unwrap_or_else(|| {
                let mut base = json!({
                    "$type": "social.colibri.beta.message",
                    "createdAt": created_at_iso,
                });
                if let Some(uri) = parent_uri {
                    base["parentUri"] = Value::String(uri.to_string());
                }
                base
            });

        record["$type"] = Value::String("social.colibri.beta.message".to_string());
        record["text"] = Value::String(new_text.to_string());
        record["updatedAt"] = Value::String(updated_at.clone());
        let effective_facets: Vec<TextFacet> = if facets.is_empty() {
            detect_url_facets(new_text)
        } else {
            facets.to_vec()
        };
        let facet_json = facets_to_colibri_json(&effective_facets);
        if facet_json.is_empty() {
            if let Some(map) = record.as_object_mut() {
                map.remove("facets");
            }
        } else {
            record["facets"] = Value::Array(facet_json);
        }

        self.space_write(
            SpaceWriteOp::Update,
            channel_space,
            managing_app,
            "social.colibri.beta.message",
            rkey,
            Some(record),
        )?;

        Ok(updated_at)
    }

    /// Delete a message authored by the current user from a Colibri channel.
    pub fn delete_message(
        &self,
        channel_space: &str,
        managing_app: &str,
        rkey: &str,
    ) -> Result<(), AtprotoError> {
        self.space_write(
            SpaceWriteOp::Delete,
            channel_space,
            managing_app,
            "social.colibri.beta.message",
            rkey,
            None,
        )
    }

    /// List everyone who reacted to a message (`social.colibri.beta.channel.listReactions`).
    pub fn list_reactions(
        &self,
        channel_space: &str,
        managing_app: &str,
        message_author: &str,
        message_rkey: &str,
        emoji: Option<&str>,
    ) -> Result<Vec<Reaction>, AtprotoError> {
        let proxy = if managing_app.is_empty() {
            self.appview_did()?
        } else {
            managing_app.to_string()
        };
        let mut params: Vec<(&str, &str)> = vec![
            ("channel", channel_space),
            ("messageAuthor", message_author),
            ("messageRkey", message_rkey),
            ("limit", "100"),
        ];
        if let Some(em) = emoji.map(str::trim).filter(|s| !s.is_empty()) {
            params.push(("emoji", em));
        }
        let raw = self.xrpc_get(
            "social.colibri.beta.channel.listReactions",
            &params,
            Some(&proxy),
        )?;
        #[derive(Deserialize)]
        struct Resp {
            #[serde(default)]
            reactions: Vec<RawReaction>,
        }
        let resp: Resp = serde_json::from_str(&raw)?;
        Ok(resp.reactions.into_iter().map(map_raw_reaction).collect())
    }

    /// Add a reaction record to a message in a Colibri channel.
    pub fn add_reaction(
        &self,
        channel_space: &str,
        managing_app: &str,
        target_author_did: &str,
        target_rkey: &str,
        target_uri: &str,
        emoji: &str,
        custom_emoji: Option<(&str, Option<&str>)>,
    ) -> Result<String, AtprotoError> {
        let rkey = generate_tid();
        let mut record = json!({
            "$type": "social.colibri.beta.reaction",
            "emoji": emoji,
            "target": {
                "did": target_author_did,
                "rkey": target_rkey,
            },
            "uri": target_uri,
        });
        if let Some((uri, cid_opt)) = custom_emoji {
            if !uri.trim().is_empty() {
                let mut ce = json!({ "uri": uri });
                if let Some(c) = cid_opt.filter(|s| !s.trim().is_empty()) {
                    ce["cid"] = Value::String(c.to_string());
                }
                record["customEmoji"] = ce;
            }
        }

        self.space_write(
            SpaceWriteOp::Create,
            channel_space,
            managing_app,
            "social.colibri.beta.reaction",
            &rkey,
            Some(record),
        )?;

        Ok(rkey)
    }

    /// Remove the current user's reaction record for `(target_rkey, emoji)`.
    pub fn remove_reaction(
        &self,
        channel_space: &str,
        managing_app: &str,
        target_rkey: &str,
        emoji: &str,
        known_reaction_rkey: Option<&str>,
    ) -> Result<(), AtprotoError> {
        let mode = self.resolve_write_mode();
        let my_did = self.current_session().did;

        let resolved_rkey = if let Some(k) = known_reaction_rkey.filter(|s| !s.is_empty()) {
            Some(k.to_string())
        } else if mode == "native" {
            self.xrpc_get(
                "com.atproto.space.listRecords",
                &[
                    ("repo", &my_did),
                    ("space", channel_space),
                    ("collection", "social.colibri.beta.reaction"),
                    ("limit", "100"),
                ],
                None,
            )
            .ok()
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            .and_then(|v| v.get("records").and_then(Value::as_array).cloned())
            .and_then(|records| {
                let target_suffix = format!("/{target_rkey}");
                records.into_iter().find_map(|rec| {
                    let val = rec.get("value")?;
                    let rec_emoji = val.get("emoji").and_then(Value::as_str)?;
                    if rec_emoji != emoji {
                        return None;
                    }
                    let target_match = val
                        .get("target")
                        .and_then(|t| t.get("rkey"))
                        .and_then(Value::as_str)
                        == Some(target_rkey);
                    let uri_match = val
                        .get("uri")
                        .and_then(Value::as_str)
                        .is_some_and(|u| u.ends_with(&target_suffix));
                    if target_match || uri_match {
                        rec.get("uri")
                            .and_then(Value::as_str)
                            .and_then(|u| u.rsplit('/').next())
                            .map(str::to_string)
                    } else {
                        None
                    }
                })
            })
        } else {
            None
        };

        let Some(reaction_rkey) = resolved_rkey else {
            return Ok(());
        };

        self.space_write(
            SpaceWriteOp::Delete,
            channel_space,
            managing_app,
            "social.colibri.beta.reaction",
            &reaction_rkey,
            None,
        )
    }

    /// Update the user's `social.colibri.beta.actor.profile/self` record on their PDS, merging
    /// into any existing record so untouched fields (`banner`, `labels`, `theme.gradient`) stay intact.
    pub fn update_profile(
        &self,
        input: &ProfileUpdateInput,
    ) -> Result<ActorProfileSummary, AtprotoError> {
        let my_did = self.current_session().did;

        let mut record = match self.xrpc_get(
            "com.atproto.repo.getRecord",
            &[
                ("repo", &my_did),
                ("collection", "social.colibri.beta.actor.profile"),
                ("rkey", "self"),
            ],
            None,
        ) {
            Ok(raw) => serde_json::from_str::<Value>(&raw)
                .ok()
                .and_then(|v| v.get("value").cloned())
                .filter(Value::is_object)
                .unwrap_or_else(|| json!({ "$type": "social.colibri.beta.actor.profile" })),
            Err(_) => json!({ "$type": "social.colibri.beta.actor.profile" }),
        };

        record["$type"] = Value::String("social.colibri.beta.actor.profile".to_string());

        if let Some(path) = input
            .avatar_local_path
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            let bytes = fs::read(path)
                .map_err(|e| AtprotoError::Auth(format!("failed to read avatar file: {e}")))?;
            let fmt = detect_media_format(&bytes, None).ok_or_else(|| {
                AtprotoError::Auth("unsupported avatar image format (use PNG, JPEG, WebP, or GIF)".into())
            })?;
            let mime = match fmt {
                crate::media::MediaFormat::Png => "image/png",
                crate::media::MediaFormat::Jpeg => "image/jpeg",
                crate::media::MediaFormat::Webp => "image/webp",
                crate::media::MediaFormat::Gif => "image/gif",
            };
            let blob = self.upload_repo_blob(&bytes, mime)?;
            record["avatar"] = blob;
        } else if input.clear_avatar {
            if let Some(map) = record.as_object_mut() {
                map.remove("avatar");
            }
        }

        let set_or_remove_str = |obj: &mut Value, key: &str, val: &str, max_chars: usize| {
            let trimmed = val.trim();
            if trimmed.is_empty() {
                if let Some(map) = obj.as_object_mut() {
                    map.remove(key);
                }
            } else {
                let capped: String = trimmed.chars().take(max_chars).collect();
                obj[key] = Value::String(capped);
            }
        };

        set_or_remove_str(&mut record, "displayName", &input.display_name, 64);
        set_or_remove_str(&mut record, "description", &input.description, 256);
        set_or_remove_str(&mut record, "pronouns", &input.pronouns, 64);
        record["syncBluesky"] = Value::Bool(input.sync_bluesky);

        // Preserve any existing theme fields such as `gradient`.
        let mut theme_obj = record
            .get("theme")
            .cloned()
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}));

        let apply_hex = |obj: &mut Value, key: &str, val: &Option<String>| {
            if let Some(raw) = val.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                if let Some(packed) = parse_hex_color(raw) {
                    obj[key] = Value::String(format!("#{packed:06x}"));
                }
            } else if let Some(map) = obj.as_object_mut() {
                map.remove(key);
            }
        };
        apply_hex(&mut theme_obj, "accentColor", &input.accent_color);
        apply_hex(&mut theme_obj, "bannerColor", &input.banner_color);

        if theme_obj.as_object().is_some_and(|m| !m.is_empty()) {
            record["theme"] = theme_obj;
        } else if let Some(map) = record.as_object_mut() {
            map.remove("theme");
        }

        let put_body = json!({
            "repo": my_did,
            "collection": "social.colibri.beta.actor.profile",
            "rkey": "self",
            "record": record,
        });
        self.xrpc_post("com.atproto.repo.putRecord", &put_body, None)?;

        let normalized_accent = input
            .accent_color
            .as_deref()
            .and_then(parse_hex_color)
            .map(|c| format!("#{c:06x}"));
        let normalized_banner = input
            .banner_color
            .as_deref()
            .and_then(parse_hex_color)
            .map(|c| format!("#{c:06x}"));

        {
            let mut s = self.session.lock().expect("session lock poisoned");
            if !input.display_name.trim().is_empty() {
                s.display_name = input.display_name.trim().chars().take(64).collect();
            } else {
                s.display_name = s.handle.clone();
            }
            s.description = input.description.trim().chars().take(256).collect();
            s.pronouns = input.pronouns.trim().chars().take(64).collect();
            s.sync_bluesky = input.sync_bluesky;
            s.accent_color = normalized_accent.clone();
            s.banner_color = normalized_banner.clone();
            if input.clear_avatar && input.avatar_local_path.is_none() {
                s.avatar_url = None;
            }
        }

        // Refresh signed CDN avatar URL from AppView; fall back cleanly if indexing lags.
        if let Ok(refreshed) = self.get_profile() {
            return Ok(refreshed);
        }

        let current = self.current_session();
        Ok(ActorProfileSummary {
            did: current.did,
            handle: current.handle,
            display_name: current.display_name,
            avatar_url: current.avatar_url,
            description: current.description,
            pronouns: current.pronouns,
            accent_color: normalized_accent,
            banner_color: normalized_banner,
            sync_bluesky: current.sync_bluesky,
            online_state: current.online_state,
            status_text: current.status_text,
            status_emoji: current.status_emoji,
        })
    }

    /// Update online state and custom status via `social.colibri.beta.actor.setStatus`.
    pub fn set_presence_status(&self, input: &StatusUpdateInput) -> Result<(), AtprotoError> {
        let appview_did = self.appview_did()?;
        let normalized_state = match input.online_state.trim().to_ascii_lowercase().as_str() {
            "online" => "online",
            "away" | "idle" => "away",
            "dnd" | "busy" => "dnd",
            "offline" | "invisible" => "offline",
            _ => "online",
        };
        let mut body = json!({
            "onlineState": normalized_state,
        });
        if let Some(text) = &input.status_text {
            let capped: String = text.trim().chars().take(64).collect();
            body["text"] = Value::String(capped);
        }
        if let Some(emoji) = &input.status_emoji {
            body["emoji"] = Value::String(emoji.trim().to_string());
        }
        self.xrpc_post(
            "social.colibri.beta.actor.setStatus",
            &body,
            Some(&appview_did),
        )?;

        let mut s = self.session.lock().expect("session lock poisoned");
        s.online_state = normalized_state.to_string();
        if let Some(text) = &input.status_text {
            s.status_text = text.trim().chars().take(64).collect();
        }
        if let Some(emoji) = &input.status_emoji {
            s.status_emoji = emoji.trim().to_string();
        }
        Ok(())
    }

    /// Hydrate custom Bluemoji records by AT-URI via `social.colibri.beta.emoji.getEmojis`.
    pub fn get_emojis(&self, uris: &[String]) -> Result<Vec<CustomEmoji>, AtprotoError> {
        let appview_did = self.appview_did()?;
        let appview_url = self.current_session().appview_url;
        let unique: Vec<String> = {
            let mut seen = std::collections::HashSet::new();
            uris.iter()
                .map(|u| u.trim().to_string())
                .filter(|u| !u.is_empty() && seen.insert(u.clone()))
                .collect()
        };
        if unique.is_empty() {
            return Ok(Vec::new());
        }

        let mut results = Vec::new();
        for chunk in unique.chunks(100) {
            let params: Vec<(&str, &str)> = chunk.iter().map(|u| ("uris", u.as_str())).collect();
            let raw = self.xrpc_get(
                "social.colibri.beta.emoji.getEmojis",
                &params,
                Some(&appview_did),
            )?;
            #[derive(Deserialize)]
            struct Resp {
                #[serde(default)]
                emojis: Vec<RawEmojiView>,
            }
            let resp: Resp = serde_json::from_str(&raw)?;
            for item in resp.emojis {
                results.push(map_raw_emoji(item, &appview_url, None));
            }
        }
        Ok(results)
    }

    /// Fetch the signed-in user's Bluemoji library (own uploads + followed packs/emojis).
    pub fn get_emoji_library(&self) -> Result<EmojiLibrary, AtprotoError> {
        let appview_did = self.appview_did()?;
        let appview_url = self.current_session().appview_url;
        let raw = self.xrpc_get(
            "social.colibri.beta.emoji.getLibrary",
            &[],
            Some(&appview_did),
        )?;
        #[derive(Deserialize)]
        struct Wrap {
            library: RawEmojiLibrary,
        }

        let parsed: Wrap = serde_json::from_str(&raw)?;
        Ok(map_raw_emoji_library(parsed.library, &appview_url))
    }

    /// Fetch all custom Bluemojis and packs owned by a user or community DID.
    pub fn get_emoji_catalog(&self, owner_did: &str) -> Result<EmojiCatalog, AtprotoError> {
        let appview_did = self.appview_did()?;
        let appview_url = self.current_session().appview_url;
        let raw = self.xrpc_get(
            "social.colibri.beta.emoji.getCatalog",
            &[("owner", owner_did)],
            Some(&appview_did),
        )?;
        #[derive(Deserialize)]
        struct Wrap {
            catalog: RawEmojiCatalog,
        }
        let parsed: Wrap = serde_json::from_str(&raw)?;
        Ok(map_raw_catalog(parsed.catalog, &appview_url))
    }

    /// Follow a Bluemoji pack or single emoji AT-URI in the user's preferences space.
    pub fn follow_emoji_subject(&self, subject_uri: &str) -> Result<String, AtprotoError> {
        let my_did = self.current_session().did;
        let appview_did = self.appview_did()?;
        let prefs_space = format!("at:space/{my_did}/social.colibri.beta.actor.preferences/self");
        let mode = self.resolve_write_mode();
        let rkey = generate_tid();
        let created_at = utc_now_iso();
        let record = json!({
            "$type": "social.colibri.beta.emoji.follow",
            "subject": subject_uri,
            "createdAt": created_at,
        });

        if mode == "native" {
            let body = json!({
                "space": prefs_space,
                "repo": my_did,
                "collection": "social.colibri.beta.emoji.follow",
                "rkey": rkey,
                "record": record,
            });
            self.xrpc_post("com.atproto.space.createRecord", &body, None)?;
        } else {
            let body = json!({
                "space": prefs_space,
                "writes": [
                    {
                        "$type": "social.colibri.beta.polyfill.applyWrites#create",
                        "collection": "social.colibri.beta.emoji.follow",
                        "rkey": rkey,
                        "value": record,
                    }
                ],
            });
            self.xrpc_post(
                "social.colibri.beta.polyfill.applyWrites",
                &body,
                Some(&appview_did),
            )?;
        }

        let put_body = json!({
            "rkey": rkey,
            "subject": subject_uri,
            "createdAt": created_at,
        });
        let _ = self.xrpc_post(
            "social.colibri.beta.emoji.putFollow",
            &put_body,
            Some(&appview_did),
        );
        Ok(rkey)
    }

    /// Unfollow a Bluemoji pack or emoji by deleting its follow record key.
    pub fn unfollow_emoji(&self, follow_rkey: &str) -> Result<(), AtprotoError> {
        let my_did = self.current_session().did;
        let appview_did = self.appview_did()?;
        let prefs_space = format!("at:space/{my_did}/social.colibri.beta.actor.preferences/self");
        let mode = self.resolve_write_mode();

        if mode == "native" {
            let body = json!({
                "space": prefs_space,
                "repo": my_did,
                "collection": "social.colibri.beta.emoji.follow",
                "rkey": follow_rkey,
            });
            self.xrpc_post("com.atproto.space.deleteRecord", &body, None)?;
        } else {
            let body = json!({
                "space": prefs_space,
                "writes": [
                    {
                        "$type": "social.colibri.beta.polyfill.applyWrites#delete",
                        "collection": "social.colibri.beta.emoji.follow",
                        "rkey": follow_rkey,
                    }
                ],
            });
            self.xrpc_post(
                "social.colibri.beta.polyfill.applyWrites",
                &body,
                Some(&appview_did),
            )?;
        }

        let put_body = json!({
            "rkey": follow_rkey,
        });
        let _ = self.xrpc_post(
            "social.colibri.beta.emoji.putFollow",
            &put_body,
            Some(&appview_did),
        );
        Ok(())
    }

    /// Mint a short-lived service auth JWT from the user's PDS for the `subscribeEvents` socket.
    pub fn get_service_auth(&self, aud_did: &str, lxm: &str) -> Result<String, AtprotoError> {
        let raw = self.xrpc_get(
            "com.atproto.server.getServiceAuth",
            &[("aud", aud_did), ("lxm", lxm)],
            None,
        )?;
        #[derive(Deserialize)]
        struct Resp {
            token: String,
        }
        Ok(serde_json::from_str::<Resp>(&raw)?.token)
    }

    fn xrpc_get(
        &self,
        nsid: &str,
        params: &[(&str, &str)],
        proxy_did: Option<&str>,
    ) -> Result<String, AtprotoError> {
        self.xrpc_request(Method::GET, nsid, params, None, None, proxy_did)
    }

    fn xrpc_post(
        &self,
        nsid: &str,
        body: &Value,
        proxy_did: Option<&str>,
    ) -> Result<String, AtprotoError> {
        self.xrpc_request(Method::POST, nsid, &[], Some(body), None, proxy_did)
    }

    fn xrpc_post_bytes(
        &self,
        nsid: &str,
        params: &[(&str, &str)],
        bytes: &[u8],
        content_type: &str,
        proxy_did: Option<&str>,
    ) -> Result<String, AtprotoError> {
        self.xrpc_request(
            Method::POST,
            nsid,
            params,
            None,
            Some((bytes, content_type)),
            proxy_did,
        )
    }

    fn xrpc_request(
        &self,
        method: Method,
        nsid: &str,
        params: &[(&str, &str)],
        json_body: Option<&Value>,
        raw_body: Option<(&[u8], &str)>,
        proxy_did: Option<&str>,
    ) -> Result<String, AtprotoError> {
        let mut refreshed_once = false;

        for _attempt in 0..3 {
            let session = self.current_session();
            let base_url = format!("{}/xrpc/{nsid}", session.pds_url.trim_end_matches('/'));
            let mut req = self.http.request(method.clone(), &base_url);
            if !params.is_empty() {
                req = req.query(params);
            }
            if let Some(proxy) = proxy_did {
                req = req.header("atproto-proxy", format!("{proxy}#colibri_appview"));
            }
            if let Some(body) = json_body {
                req = req.json(body);
            } else if let Some((bytes, content_type)) = raw_body {
                req = req
                    .header(reqwest::header::CONTENT_TYPE, content_type)
                    .body(bytes.to_vec());
            }

            let is_oauth = session.is_oauth();
            let used_access_token = match &session.credentials {
                AuthCredentials::OAuth {
                    access_token,
                    dpop_key_b64,
                    dpop_nonce_pds,
                    ..
                } => {
                    let key = DpopKeyPair::from_base64url(dpop_key_b64)?;
                    let proof = key.sign_proof(
                        method.as_str(),
                        &base_url,
                        dpop_nonce_pds.as_deref(),
                        Some(access_token),
                    )?;
                    req = req
                        .header("Authorization", format!("DPoP {access_token}"))
                        .header("DPoP", proof);
                    access_token.as_str()
                }
                AuthCredentials::AppPassword { access_jwt, .. } => {
                    req = req.header("Authorization", format!("Bearer {access_jwt}"));
                    access_jwt.as_str()
                }
            };

            let resp = req.send()?;
            let next_nonce = resp
                .headers()
                .get("dpop-nonce")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
            if is_oauth {
                if let Some(n) = next_nonce.clone() {
                    let mut s = self.session.lock().expect("session lock poisoned");
                    if let AuthCredentials::OAuth { dpop_nonce_pds, .. } = &mut s.credentials {
                        *dpop_nonce_pds = Some(n);
                    }
                }
            }

            let status = resp.status();
            let text = resp.text()?;
            if status.is_success() {
                return Ok(text);
            }

            if is_oauth && text.contains("use_dpop_nonce") && next_nonce.is_some() {
                continue;
            }

            if status.as_u16() == 401
                && !refreshed_once
                && (text.contains("ExpiredToken") || text.contains("invalid_token"))
            {
                refreshed_once = true;
                self.refresh_session(used_access_token)?;
                continue;
            }

            return Err(parse_xrpc_error(status.as_u16(), &text));
        }

        Err(AtprotoError::Auth("request exhausted auth retries".into()))
    }

    fn refresh_session(&self, failed_access_token: &str) -> Result<(), AtprotoError> {
        let _guard = self.refresh_lock.lock().expect("refresh lock poisoned");
        let current = self.current_session();
        if current_access_token(&current) != failed_access_token {
            return Ok(());
        }
        let updated = match &current.credentials {
            AuthCredentials::OAuth { .. } => refresh_oauth_session(&self.http, &current)?,
            AuthCredentials::AppPassword { refresh_jwt, .. } => {
                let endpoint = format!(
                    "{}/xrpc/com.atproto.server.refreshSession",
                    current.pds_url.trim_end_matches('/')
                );
                let resp = self
                    .http
                    .post(&endpoint)
                    .header("Authorization", format!("Bearer {refresh_jwt}"))
                    .send()?;
                let status = resp.status();
                let body = resp.text()?;
                if !status.is_success() {
                    return Err(parse_xrpc_error(status.as_u16(), &body));
                }
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct RefreshResp {
                    did: String,
                    handle: String,
                    access_jwt: String,
                    refresh_jwt: String,
                }
                let r: RefreshResp = serde_json::from_str(&body)?;
                PersistedSession {
                    did: r.did,
                    handle: r.handle,
                    display_name: current.display_name,
                    avatar_url: current.avatar_url,
                    description: current.description,
                    pronouns: current.pronouns,
                    accent_color: current.accent_color,
                    banner_color: current.banner_color,
                    sync_bluesky: current.sync_bluesky,
                    online_state: current.online_state,
                    status_text: current.status_text,
                    status_emoji: current.status_emoji,
                    pds_url: current.pds_url,
                    appview_url: current.appview_url,
                    credentials: AuthCredentials::AppPassword {
                        access_jwt: r.access_jwt,
                        refresh_jwt: r.refresh_jwt,
                    },
                }
            }
        };

        *self.session.lock().expect("session lock poisoned") = updated.clone();
        let cb = self
            .on_session_refreshed
            .lock()
            .expect("session refreshed callback lock poisoned")
            .clone();
        drop(_guard);
        if let Some(callback) = cb {
            callback(&updated);
        }
        Ok(())
    }
}

