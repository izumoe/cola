//! Pure-Rust Colibri core library: ATProto identity, OAuth/DPoP, XRPC client, live sync,
//! domain models, streaming parser, and atomic local persistence.

pub mod atproto_client;
mod atproto_raw;
pub mod auth;
pub mod dpop;
pub mod identity;
pub mod live_sync;
mod live_sync_parse;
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
#[cfg(test)]
mod tests;
