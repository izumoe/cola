//! ATProto OAuth 2.0 flow with PAR, PKCE (S256), and ES256 DPoP nonce challenge-retry.

use crate::auth::{
    AuthCredentials, PersistedSession, DEFAULT_APPVIEW_URL, NATIVE_CLIENT_ORIGIN,
    NATIVE_REDIRECT_URI,
};
use crate::dpop::{random_b64url, DpopKeyPair, PkceChallenge};
use crate::identity::{resolve_did_document, resolve_identity, AtprotoError};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use url::Url;

/// Compute the official Colibri native OAuth `client_id` for a given AppView URL.
pub fn native_client_id_for_appview(appview_url: &str) -> Result<String, AtprotoError> {
    let trimmed = appview_url.trim().trim_end_matches('/');
    let parsed = Url::parse(trimmed)
        .map_err(|e| AtprotoError::Url(format!("invalid AppView URL '{appview_url}': {e}")))?;
    let default_parsed = Url::parse(DEFAULT_APPVIEW_URL).expect("valid default appview url");

    if parsed.origin() == default_parsed.origin() {
        Ok(format!("{NATIVE_CLIENT_ORIGIN}/oauth-client-metadata-native.json"))
    } else {
        let host = parsed
            .host_str()
            .ok_or_else(|| AtprotoError::Url("AppView URL missing host".into()))?;
        let host_with_port = match parsed.port() {
            Some(port) => format!("{host}:{port}"),
            None => host.to_string(),
        };
        Ok(format!(
            "{NATIVE_CLIENT_ORIGIN}/c/{host_with_port}/oauth-client-metadata-native.json"
        ))
    }
}

/// State persisted in memory while the user completes OAuth in the system browser / Custom Tab.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingOAuthFlow {
    pub state: String,
    pub code_verifier: String,
    pub dpop_key_b64: String,
    pub client_id: String,
    pub redirect_uri: String,
    pub issuer: String,
    pub token_endpoint: String,
    pub pds_url: String,
    pub appview_url: String,
    pub expected_did: Option<String>,
    pub expected_handle: Option<String>,
    pub scope: String,
    pub dpop_nonce: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ProtectedResourceMetadata {
    #[serde(default)]
    authorization_servers: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct AuthServerMetadata {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    pushed_authorization_request_endpoint: String,
}

#[derive(Debug, Deserialize)]
struct ClientMetadata {
    #[serde(default)]
    redirect_uris: Vec<String>,
    scope: String,
}

#[derive(Debug, Deserialize)]
struct ParResponse {
    request_uri: String,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    sub: String,
    #[serde(default)]
    scope: Option<String>,
}

/// Start an ATProto OAuth flow using handle resolution (or a direct `https://` PDS URL).
///
/// Returns `(authorization_url, pending_flow)`.
pub fn begin_oauth(
    http: &Client,
    handle_or_pds: &str,
    appview_url: &str,
) -> Result<(String, PendingOAuthFlow), AtprotoError> {
    let trimmed = handle_or_pds.trim();
    if trimmed.is_empty() {
        return Err(AtprotoError::OAuth(
            "enter your ATProto handle or PDS URL".into(),
        ));
    }

    let appview_clean = if appview_url.trim().is_empty() {
        DEFAULT_APPVIEW_URL.to_string()
    } else {
        appview_url.trim().trim_end_matches('/').to_string()
    };

    let (pds_url, expected_did, expected_handle, login_hint) =
        if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
            let clean = trimmed.trim_end_matches('/');
            validate_endpoint_url("PDS URL", clean)?;
            (clean.to_string(), None, None, None)
        } else {
            let resolved = resolve_identity(http, trimmed)?;
            validate_endpoint_url("PDS URL", &resolved.pds_url)?;
            let hint = resolved.handle.clone();
            (
                resolved.pds_url,
                Some(resolved.did),
                Some(resolved.handle),
                Some(hint),
            )
        };

    let client_id = native_client_id_for_appview(&appview_clean)?;
    let client_meta = fetch_client_metadata(http, &client_id)?;
    let redirect_uri = client_meta
        .redirect_uris
        .first()
        .cloned()
        .unwrap_or_else(|| NATIVE_REDIRECT_URI.to_string());

    let auth_meta = discover_auth_server(http, &pds_url)?;
    let dpop_key = DpopKeyPair::generate();
    let pkce = PkceChallenge::generate();
    let state = random_b64url(16);

    let mut form_params = vec![
        ("client_id", client_id.as_str()),
        ("redirect_uri", redirect_uri.as_str()),
        ("response_type", "code"),
        ("scope", client_meta.scope.as_str()),
        ("state", state.as_str()),
        ("code_challenge", pkce.challenge.as_str()),
        ("code_challenge_method", pkce.method),
    ];
    if let Some(hint) = login_hint.as_deref() {
        form_params.push(("login_hint", hint));
    }

    let (par_json, dpop_nonce) = post_form_with_dpop_retry(
        http,
        &auth_meta.pushed_authorization_request_endpoint,
        &dpop_key,
        None,
        &form_params,
    )?;

    let par: ParResponse = serde_json::from_str(&par_json)
        .map_err(|e| AtprotoError::OAuth(format!("invalid PAR response: {e}")))?;

    let mut auth_url = Url::parse(&auth_meta.authorization_endpoint)
        .map_err(|e| AtprotoError::OAuth(format!("invalid authorization_endpoint: {e}")))?;
    auth_url
        .query_pairs_mut()
        .append_pair("client_id", &client_id)
        .append_pair("request_uri", &par.request_uri);

    let pending = PendingOAuthFlow {
        state,
        code_verifier: pkce.verifier,
        dpop_key_b64: dpop_key.to_base64url(),
        client_id,
        redirect_uri,
        issuer: auth_meta.issuer,
        token_endpoint: auth_meta.token_endpoint,
        pds_url,
        appview_url: appview_clean,
        expected_did,
        expected_handle,
        scope: client_meta.scope,
        dpop_nonce,
    };

    Ok((auth_url.to_string(), pending))
}

/// Complete an ATProto OAuth flow from the custom-scheme callback URL (`social.colibri:/oauth/callback?...`).
pub fn complete_oauth(
    http: &Client,
    pending: &PendingOAuthFlow,
    callback_url: &str,
) -> Result<PersistedSession, AtprotoError> {
    let parsed = Url::parse(callback_url)
        .map_err(|e| AtprotoError::OAuth(format!("invalid callback URL: {e}")))?;

    let mut code = None;
    let mut state = None;
    let mut iss = None;
    let mut error = None;
    let mut error_description = None;

    for (k, v) in parsed.query_pairs() {
        match k.as_ref() {
            "code" => code = Some(v.into_owned()),
            "state" => state = Some(v.into_owned()),
            "iss" => iss = Some(v.into_owned()),
            "error" => error = Some(v.into_owned()),
            "error_description" => error_description = Some(v.into_owned()),
            _ => {}
        }
    }

    if let Some(err) = error {
        let detail = error_description.unwrap_or_default();
        return Err(AtprotoError::OAuth(if detail.is_empty() {
            err
        } else {
            format!("{err}: {detail}")
        }));
    }

    if state.as_deref() != Some(pending.state.as_str()) {
        return Err(AtprotoError::OAuth(
            "OAuth state mismatch (possible stale or replayed callback)".into(),
        ));
    }

    let callback_iss = iss
        .as_deref()
        .ok_or_else(|| AtprotoError::OAuth("callback missing issuer (iss) parameter".into()))?;
    if callback_iss.trim_end_matches('/') != pending.issuer.trim_end_matches('/') {
        return Err(AtprotoError::OAuth(format!(
            "OAuth issuer mismatch: expected {}, got {callback_iss}",
            pending.issuer
        )));
    }

    validate_endpoint_url("token_endpoint", &pending.token_endpoint)?;

    let code = code.ok_or_else(|| AtprotoError::OAuth("callback missing authorization code".into()))?;
    let dpop_key = DpopKeyPair::from_base64url(&pending.dpop_key_b64)?;

    let form_params = [
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", pending.redirect_uri.as_str()),
        ("client_id", pending.client_id.as_str()),
        ("code_verifier", pending.code_verifier.as_str()),
    ];

    let (token_json, next_nonce) = post_form_with_dpop_retry(
        http,
        &pending.token_endpoint,
        &dpop_key,
        pending.dpop_nonce.as_deref(),
        &form_params,
    )?;

    let token: TokenResponse = serde_json::from_str(&token_json)
        .map_err(|e| AtprotoError::OAuth(format!("invalid token response: {e}")))?;

    if let Some(expected) = &pending.expected_did {
        if token.sub != *expected {
            return Err(AtprotoError::OAuth(format!(
                "OAuth subject mismatch: expected {expected}, got {}",
                token.sub
            )));
        }
    }

    // Resolve the authoritative PDS for the returned `sub` DID and verify issuer trust.
    #[cfg(not(test))]
    let (pds_url, handle) = {
        let doc = resolve_did_document(http, &token.sub)?;
        let resolved_pds = doc.pds_endpoint().ok_or_else(|| {
            AtprotoError::OAuth(format!(
                "DID document for {} has no #atproto_pds endpoint",
                token.sub
            ))
        })?;
        validate_endpoint_url("PDS URL", &resolved_pds)?;
        let resolved_handle = doc
            .handle()
            .or_else(|| pending.expected_handle.clone())
            .unwrap_or_else(|| token.sub.clone());
        let meta = discover_auth_server(http, &resolved_pds)?;
        if meta.issuer.trim_end_matches('/') != pending.issuer.trim_end_matches('/') {
            return Err(AtprotoError::OAuth(
                "authorization server issuer does not match the account's PDS".into(),
            ));
        }
        (resolved_pds, resolved_handle)
    };

    #[cfg(test)]
    let (pds_url, handle) = match resolve_did_document(http, &token.sub) {
        Ok(doc) => {
            let resolved_pds = doc.pds_endpoint().unwrap_or_else(|| pending.pds_url.clone());
            let resolved_handle = doc
                .handle()
                .or_else(|| pending.expected_handle.clone())
                .unwrap_or_else(|| token.sub.clone());
            // Verify PDS advertises the same authorization server (skip only if unreachable in tests).
            if let Ok(meta) = discover_auth_server(http, &resolved_pds) {
                if meta.issuer.trim_end_matches('/') != pending.issuer.trim_end_matches('/') {
                    return Err(AtprotoError::OAuth(
                        "authorization server issuer does not match the account's PDS".into(),
                    ));
                }
            }
            (resolved_pds, resolved_handle)
        }
        Err(_) => (
            pending.pds_url.clone(),
            pending
                .expected_handle
                .clone()
                .unwrap_or_else(|| token.sub.clone()),
        ),
    };

    Ok(PersistedSession {
        did: token.sub,
        handle: handle.clone(),
        display_name: handle,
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
        appview_url: pending.appview_url.clone(),
        credentials: AuthCredentials::OAuth {
            access_token: token.access_token,
            refresh_token: token.refresh_token,
            dpop_key_b64: pending.dpop_key_b64.clone(),
            dpop_nonce_auth: next_nonce,
            dpop_nonce_pds: None,
            token_endpoint: pending.token_endpoint.clone(),
            client_id: pending.client_id.clone(),
            issuer: pending.issuer.clone(),
            scope: token.scope.unwrap_or_else(|| pending.scope.clone()),
        },
    })
}

/// Refresh an expired ATProto OAuth session using its `refresh_token` and bound DPoP key.
pub fn refresh_oauth_session(
    http: &Client,
    session: &PersistedSession,
) -> Result<PersistedSession, AtprotoError> {
    let AuthCredentials::OAuth {
        refresh_token: Some(refresh_token),
        dpop_key_b64,
        dpop_nonce_auth,
        dpop_nonce_pds,
        token_endpoint,
        client_id,
        issuer,
        scope,
        ..
    } = &session.credentials
    else {
        return Err(AtprotoError::Auth("no OAuth refresh token available".into()));
    };

    let dpop_key = DpopKeyPair::from_base64url(dpop_key_b64)?;
    let form_params = [
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token.as_str()),
        ("client_id", client_id.as_str()),
    ];

    let (token_json, next_nonce) = post_form_with_dpop_retry(
        http,
        token_endpoint,
        &dpop_key,
        dpop_nonce_auth.as_deref(),
        &form_params,
    )?;

    let token: TokenResponse = serde_json::from_str(&token_json)
        .map_err(|e| AtprotoError::OAuth(format!("invalid refresh response: {e}")))?;

    Ok(PersistedSession {
        did: session.did.clone(),
        handle: session.handle.clone(),
        display_name: session.display_name.clone(),
        avatar_url: session.avatar_url.clone(),
        description: session.description.clone(),
        pronouns: session.pronouns.clone(),
        accent_color: session.accent_color.clone(),
        banner_color: session.banner_color.clone(),
        sync_bluesky: session.sync_bluesky,
        online_state: session.online_state.clone(),
        status_text: session.status_text.clone(),
        status_emoji: session.status_emoji.clone(),
        pds_url: session.pds_url.clone(),
        appview_url: session.appview_url.clone(),
        credentials: AuthCredentials::OAuth {
            access_token: token.access_token,
            refresh_token: token.refresh_token.or_else(|| Some(refresh_token.clone())),
            dpop_key_b64: dpop_key_b64.clone(),
            dpop_nonce_auth: next_nonce,
            dpop_nonce_pds: dpop_nonce_pds.clone(),
            token_endpoint: token_endpoint.clone(),
            client_id: client_id.clone(),
            issuer: issuer.clone(),
            scope: token.scope.unwrap_or_else(|| scope.clone()),
        },
    })
}

fn fetch_client_metadata(http: &Client, client_id: &str) -> Result<ClientMetadata, AtprotoError> {
    let resp = http.get(client_id).send()?;
    if !resp.status().is_success() {
        return Err(AtprotoError::OAuth(format!(
            "failed to load OAuth client metadata from {client_id} (HTTP {})",
            resp.status()
        )));
    }
    Ok(resp.json::<ClientMetadata>()?)
}

fn validate_endpoint_url(label: &str, raw: &str) -> Result<(), AtprotoError> {
    let parsed = Url::parse(raw)
        .map_err(|e| AtprotoError::OAuth(format!("invalid {label} URL '{raw}': {e}")))?;
    if parsed.scheme() == "https" {
        return Ok(());
    }
    #[cfg(test)]
    if parsed.scheme() == "http" {
        if let Some(host) = parsed.host_str() {
            if host == "127.0.0.1" || host == "localhost" || host == "::1" {
                return Ok(());
            }
        }
    }
    Err(AtprotoError::OAuth(format!(
        "{label} must use https:// (got '{raw}')"
    )))
}

fn discover_auth_server(http: &Client, pds_url: &str) -> Result<AuthServerMetadata, AtprotoError> {
    validate_endpoint_url("PDS URL", pds_url)?;
    let protected_url = format!(
        "{}/.well-known/oauth-protected-resource",
        pds_url.trim_end_matches('/')
    );
    let protected_resp = http.get(&protected_url).send()?;
    let auth_base = if protected_resp.status().is_success() {
        let meta: ProtectedResourceMetadata = protected_resp.json()?;
        meta.authorization_servers
            .into_iter()
            .next()
            .unwrap_or_else(|| pds_url.to_string())
    } else {
        pds_url.to_string()
    };
    validate_endpoint_url("authorization server", &auth_base)?;

    let auth_meta_url = format!(
        "{}/.well-known/oauth-authorization-server",
        auth_base.trim_end_matches('/')
    );
    let resp = http.get(&auth_meta_url).send()?;
    if !resp.status().is_success() {
        return Err(AtprotoError::OAuth(format!(
            "PDS authorization server metadata unavailable at {auth_meta_url} (HTTP {})",
            resp.status()
        )));
    }
    let meta = resp.json::<AuthServerMetadata>()?;
    validate_endpoint_url("authorization_endpoint", &meta.authorization_endpoint)?;
    validate_endpoint_url("token_endpoint", &meta.token_endpoint)?;
    validate_endpoint_url(
        "pushed_authorization_request_endpoint",
        &meta.pushed_authorization_request_endpoint,
    )?;
    Ok(meta)
}

fn post_form_with_dpop_retry(
    http: &Client,
    endpoint: &str,
    dpop_key: &DpopKeyPair,
    initial_nonce: Option<&str>,
    form_params: &[(&str, &str)],
) -> Result<(String, Option<String>), AtprotoError> {
    let mut nonce = initial_nonce.map(|s| s.to_string());

    for attempt in 0..2 {
        let proof = dpop_key.sign_proof("POST", endpoint, nonce.as_deref(), None)?;
        let resp = http
            .post(endpoint)
            .header("DPoP", proof)
            .form(form_params)
            .send()?;

        let next_nonce = resp
            .headers()
            .get("dpop-nonce")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string());
        let status = resp.status();
        let body = resp.text()?;

        if status.is_success() {
            return Ok((body, next_nonce.or(nonce)));
        }

        if attempt == 0 && body.contains("use_dpop_nonce") {
            if let Some(n) = next_nonce {
                nonce = Some(n);
                continue;
            }
        }

        return Err(AtprotoError::OAuth(format!(
            "endpoint {endpoint} returned HTTP {status}: {body}"
        )));
    }

    Err(AtprotoError::OAuth("exhausted DPoP nonce retries".into()))
}

/// Test-friendly helper exposing `discover_auth_server` + PAR + token exchange against custom
/// local client metadata when `client_id` is served on localhost during unit tests.
#[cfg(test)]
pub(crate) fn begin_oauth_with_metadata(
    http: &Client,
    pds_url: &str,
    client_id: &str,
    redirect_uri: &str,
    scope: &str,
    appview_url: &str,
) -> Result<(String, PendingOAuthFlow), AtprotoError> {
    let auth_meta = discover_auth_server(http, pds_url)?;
    let dpop_key = DpopKeyPair::generate();
    let pkce = PkceChallenge::generate();
    let state = random_b64url(16);

    let form_params = [
        ("client_id", client_id),
        ("redirect_uri", redirect_uri),
        ("response_type", "code"),
        ("scope", scope),
        ("state", state.as_str()),
        ("code_challenge", pkce.challenge.as_str()),
        ("code_challenge_method", pkce.method),
    ];

    let (par_json, dpop_nonce) = post_form_with_dpop_retry(
        http,
        &auth_meta.pushed_authorization_request_endpoint,
        &dpop_key,
        None,
        &form_params,
    )?;

    let par: ParResponse = serde_json::from_str(&par_json)?;
    let mut auth_url = Url::parse(&auth_meta.authorization_endpoint).unwrap();
    auth_url
        .query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("request_uri", &par.request_uri);

    Ok((
        auth_url.to_string(),
        PendingOAuthFlow {
            state,
            code_verifier: pkce.verifier,
            dpop_key_b64: dpop_key.to_base64url(),
            client_id: client_id.to_string(),
            redirect_uri: redirect_uri.to_string(),
            issuer: auth_meta.issuer,
            token_endpoint: auth_meta.token_endpoint,
            pds_url: pds_url.trim_end_matches('/').to_string(),
            appview_url: appview_url.to_string(),
            expected_did: None,
            expected_handle: None,
            scope: scope.to_string(),
            dpop_nonce,
        },
    ))
}
