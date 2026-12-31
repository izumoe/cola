//! Pure-Rust ES256 DPoP proof signer (RFC 9449) and PKCE S256 challenge generator (RFC 7636).

use crate::identity::AtprotoError;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};
use url::Url;

/// P-256 keypair used to generate ES256 DPoP proofs bound to an ATProto OAuth session.
#[derive(Clone)]
pub struct DpopKeyPair {
    signing_key: SigningKey,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PublicJwk {
    pub kty: &'static str,
    pub crv: &'static str,
    pub x: String,
    pub y: String,
}

impl DpopKeyPair {
    pub fn generate() -> Self {
        let signing_key = SigningKey::random(&mut OsRng);
        Self { signing_key }
    }

    pub fn to_base64url(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.signing_key.to_bytes())
    }

    pub fn from_base64url(encoded: &str) -> Result<Self, AtprotoError> {
        let raw = URL_SAFE_NO_PAD
            .decode(encoded.trim())
            .map_err(|e| AtprotoError::Crypto(format!("invalid DPoP key base64: {e}")))?;
        let signing_key = SigningKey::from_slice(&raw)
            .map_err(|e| AtprotoError::Crypto(format!("invalid P-256 scalar: {e}")))?;
        Ok(Self { signing_key })
    }

    /// Public EC JWK with exact 32-byte big-endian `x` and `y` coordinates.
    pub fn public_jwk(&self) -> PublicJwk {
        let point = self.signing_key.verifying_key().to_encoded_point(false);
        let x = point.x().expect("uncompressed P-256 x coordinate");
        let y = point.y().expect("uncompressed P-256 y coordinate");
        PublicJwk {
            kty: "EC",
            crv: "P-256",
            x: URL_SAFE_NO_PAD.encode(x),
            y: URL_SAFE_NO_PAD.encode(y),
        }
    }

    pub fn verifying_key(&self) -> &p256::ecdsa::VerifyingKey {
        self.signing_key.verifying_key()
    }

    /// Sign a DPoP proof JWT for HTTP method `htm` and URL `htu`.
    ///
    /// Per RFC 9449 §4.2, query parameters and fragments are stripped from `htu`,
    /// and `ath = base64url(SHA256(access_token))` is attached when `access_token` is `Some`.
    pub fn sign_proof(
        &self,
        htm: &str,
        htu: &str,
        nonce: Option<&str>,
        access_token: Option<&str>,
    ) -> Result<String, AtprotoError> {
        #[derive(Serialize)]
        struct Header {
            typ: &'static str,
            alg: &'static str,
            jwk: PublicJwk,
        }
        #[derive(Serialize)]
        struct Claims<'a> {
            jti: String,
            htm: &'a str,
            htu: String,
            iat: u64,
            #[serde(skip_serializing_if = "Option::is_none")]
            nonce: Option<&'a str>,
            #[serde(skip_serializing_if = "Option::is_none")]
            ath: Option<String>,
        }

        let clean_htu = strip_query_and_fragment(htu)?;
        let header = Header {
            typ: "dpop+jwt",
            alg: "ES256",
            jwk: self.public_jwk(),
        };
        let iat = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let ath = access_token.map(sha256_b64url);
        let claims = Claims {
            jti: random_b64url(16),
            htm,
            htu: clean_htu,
            iat,
            nonce,
            ath,
        };

        let header_b64 = URL_SAFE_NO_PAD
            .encode(serde_json::to_vec(&header).map_err(AtprotoError::Json)?);
        let claims_b64 = URL_SAFE_NO_PAD
            .encode(serde_json::to_vec(&claims).map_err(AtprotoError::Json)?);
        let signing_input = format!("{header_b64}.{claims_b64}");

        let signature: Signature = self.signing_key.sign(signing_input.as_bytes());
        let sig_b64 = URL_SAFE_NO_PAD.encode(signature.to_bytes());
        Ok(format!("{signing_input}.{sig_b64}"))
    }
}

/// Strip query string and fragment per RFC 9449 §4.2.
pub fn strip_query_and_fragment(raw: &str) -> Result<String, AtprotoError> {
    let mut parsed =
        Url::parse(raw).map_err(|e| AtprotoError::Url(format!("invalid DPoP htu '{raw}': {e}")))?;
    parsed.set_query(None);
    parsed.set_fragment(None);
    Ok(parsed.to_string())
}

/// PKCE `S256` verifier + challenge pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PkceChallenge {
    pub verifier: String,
    pub challenge: String,
    pub method: &'static str,
}

impl PkceChallenge {
    pub fn generate() -> Self {
        let verifier = random_b64url(32);
        let challenge = sha256_b64url(&verifier);
        Self {
            verifier,
            challenge,
            method: "S256",
        }
    }
}

pub fn sha256_b64url(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

pub fn random_b64url(num_bytes: usize) -> String {
    let mut buf = vec![0u8; num_bytes];
    OsRng.fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}
