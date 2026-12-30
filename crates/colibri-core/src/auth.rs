//! Authentication session, persisted ATProto credentials, and AppView configuration.

use serde::{Deserialize, Serialize};

/// Default public Colibri AppView endpoint.
pub const DEFAULT_APPVIEW_URL: &str = "https://api.colibri.social";
/// Official Colibri native OAuth client metadata origin.
pub const NATIVE_CLIENT_ORIGIN: &str = "https://colibri.social";
/// Single-slash RFC 8252 custom scheme redirect URI registered by Colibri.
pub const NATIVE_REDIRECT_URI: &str = "social.colibri:/oauth/callback";
/// Scheme portion of [`NATIVE_REDIRECT_URI`].
pub const NATIVE_CALLBACK_SCHEME: &str = "social.colibri";

/// Configuration for connecting to a Colibri AppView instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppViewConfig {
    pub base_url: String,
    pub streaming_enabled: bool,
}

impl Default for AppViewConfig {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_APPVIEW_URL.to_string(),
            streaming_enabled: true,
        }
    }
}

/// Active credentials backing a live ATProto session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AuthCredentials {
    /// ATProto OAuth 2.0 session using ES256 DPoP sender-constrained tokens.
    OAuth {
        access_token: String,
        refresh_token: Option<String>,
        /// Base64url-encoded 32-byte P-256 private scalar.
        dpop_key_b64: String,
        dpop_nonce_auth: Option<String>,
        dpop_nonce_pds: Option<String>,
        token_endpoint: String,
        client_id: String,
        issuer: String,
        scope: String,
    },
    /// Legacy `com.atproto.server.createSession` App Password session.
    AppPassword {
        access_jwt: String,
        refresh_jwt: String,
    },
}

fn default_online_state() -> String {
    "online".to_string()
}

/// Fully persisted ATProto session saved atomically in `LocalStore`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedSession {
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
    #[serde(default = "default_online_state")]
    pub online_state: String,
    #[serde(default)]
    pub status_text: String,
    #[serde(default)]
    pub status_emoji: String,
    pub pds_url: String,
    pub appview_url: String,
    pub credentials: AuthCredentials,
}

impl PersistedSession {
    pub fn is_oauth(&self) -> bool {
        matches!(self.credentials, AuthCredentials::OAuth { .. })
    }
}

/// High-level client session state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum SessionState {
    SignedOut,
    DemoGuest {
        handle: String,
        display_name: String,
        #[serde(default)]
        avatar_url: Option<String>,
        #[serde(default)]
        description: String,
        #[serde(default)]
        pronouns: String,
        #[serde(default)]
        accent_color: Option<String>,
        #[serde(default)]
        banner_color: Option<String>,
        #[serde(default)]
        sync_bluesky: bool,
        #[serde(default = "default_online_state")]
        online_state: String,
        #[serde(default)]
        status_text: String,
        #[serde(default)]
        status_emoji: String,
    },
    Authenticated {
        did: String,
        handle: String,
        display_name: String,
        #[serde(default)]
        avatar_url: Option<String>,
        #[serde(default)]
        description: String,
        #[serde(default)]
        pronouns: String,
        #[serde(default)]
        accent_color: Option<String>,
        #[serde(default)]
        banner_color: Option<String>,
        #[serde(default)]
        sync_bluesky: bool,
        #[serde(default = "default_online_state")]
        online_state: String,
        #[serde(default)]
        status_text: String,
        #[serde(default)]
        status_emoji: String,
        pds_url: String,
        is_oauth: bool,
    },
}

/// Current client authentication session metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthSession {
    pub state: SessionState,
    pub appview: AppViewConfig,
}

impl AuthSession {
    pub fn signed_out(appview_url: &str) -> Self {
        Self {
            state: SessionState::SignedOut,
            appview: AppViewConfig {
                base_url: appview_url.to_string(),
                streaming_enabled: true,
            },
        }
    }

    pub fn demo() -> Self {
        Self {
            state: SessionState::DemoGuest {
                handle: "you.colibri.social".to_string(),
                display_name: "You (Prototype)".to_string(),
                avatar_url: None,
                description: "Building Colibri Mobile on ATProto + stock GPUI.".to_string(),
                pronouns: "they/them".to_string(),
                accent_color: Some("#5865F2".to_string()),
                banner_color: Some("#4752C4".to_string()),
                sync_bluesky: false,
                online_state: "online".to_string(),
                status_text: "Shipping composer v7".to_string(),
                status_emoji: "🚀".to_string(),
            },
            appview: AppViewConfig::default(),
        }
    }

    pub fn from_persisted(session: &PersistedSession) -> Self {
        Self {
            state: SessionState::Authenticated {
                did: session.did.clone(),
                handle: session.handle.clone(),
                display_name: session.display_name.clone(),
                avatar_url: session.avatar_url.clone(),
                description: session.description.clone(),
                pronouns: session.pronouns.clone(),
                accent_color: session.accent_color.clone(),
                banner_color: session.banner_color.clone(),
                sync_bluesky: session.sync_bluesky,
                online_state: if session.online_state.is_empty() {
                    "online".to_string()
                } else {
                    session.online_state.clone()
                },
                status_text: session.status_text.clone(),
                status_emoji: session.status_emoji.clone(),
                pds_url: session.pds_url.clone(),
                is_oauth: session.is_oauth(),
            },
            appview: AppViewConfig {
                base_url: session.appview_url.clone(),
                streaming_enabled: true,
            },
        }
    }

    pub fn display_name(&self) -> &str {
        match &self.state {
            SessionState::SignedOut => "Signed Out",
            SessionState::DemoGuest { display_name, .. }
            | SessionState::Authenticated { display_name, .. } => display_name,
        }
    }

    pub fn handle(&self) -> &str {
        match &self.state {
            SessionState::SignedOut => "",
            SessionState::DemoGuest { handle, .. }
            | SessionState::Authenticated { handle, .. } => handle,
        }
    }

    pub fn avatar_url(&self) -> Option<&str> {
        match &self.state {
            SessionState::DemoGuest { avatar_url, .. }
            | SessionState::Authenticated { avatar_url, .. } => avatar_url.as_deref(),
            SessionState::SignedOut => None,
        }
    }

    pub fn description(&self) -> &str {
        match &self.state {
            SessionState::DemoGuest { description, .. }
            | SessionState::Authenticated { description, .. } => description,
            SessionState::SignedOut => "",
        }
    }

    pub fn pronouns(&self) -> &str {
        match &self.state {
            SessionState::DemoGuest { pronouns, .. }
            | SessionState::Authenticated { pronouns, .. } => pronouns,
            SessionState::SignedOut => "",
        }
    }

    pub fn accent_color(&self) -> Option<&str> {
        match &self.state {
            SessionState::DemoGuest { accent_color, .. }
            | SessionState::Authenticated { accent_color, .. } => accent_color.as_deref(),
            SessionState::SignedOut => None,
        }
    }

    pub fn banner_color(&self) -> Option<&str> {
        match &self.state {
            SessionState::DemoGuest { banner_color, .. }
            | SessionState::Authenticated { banner_color, .. } => banner_color.as_deref(),
            SessionState::SignedOut => None,
        }
    }

    pub fn sync_bluesky(&self) -> bool {
        match &self.state {
            SessionState::DemoGuest { sync_bluesky, .. }
            | SessionState::Authenticated { sync_bluesky, .. } => *sync_bluesky,
            SessionState::SignedOut => false,
        }
    }

    pub fn online_state(&self) -> &str {
        match &self.state {
            SessionState::DemoGuest { online_state, .. }
            | SessionState::Authenticated { online_state, .. } => {
                if online_state.is_empty() {
                    "online"
                } else {
                    online_state
                }
            }
            SessionState::SignedOut => "offline",
        }
    }

    pub fn status_text(&self) -> &str {
        match &self.state {
            SessionState::DemoGuest { status_text, .. }
            | SessionState::Authenticated { status_text, .. } => status_text,
            SessionState::SignedOut => "",
        }
    }

    pub fn status_emoji(&self) -> &str {
        match &self.state {
            SessionState::DemoGuest { status_emoji, .. }
            | SessionState::Authenticated { status_emoji, .. } => status_emoji,
            SessionState::SignedOut => "",
        }
    }

    pub fn did(&self) -> &str {
        match &self.state {
            SessionState::SignedOut => "",
            SessionState::DemoGuest { .. } => "did:plc:colibri-demo-local",
            SessionState::Authenticated { did, .. } => did,
        }
    }

    pub fn is_authenticated(&self) -> bool {
        matches!(self.state, SessionState::Authenticated { .. })
    }
}
