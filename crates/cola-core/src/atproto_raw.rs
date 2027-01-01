//! Authenticated Colibri XRPC client talking through the user's PDS with `atproto-proxy`.

use crate::identity::{color_from_did, short_time_label, urlencoded_component, AtprotoError};
use crate::models::{
    ActorPreferences, Attachment, AttachmentKind, AuthorProfile, BridgeAttribution, BridgedReactor,
    Channel, ChannelKind, CustomEmoji, EmojiCatalog, EmojiLibrary, EmojiPack, FacetFeature,
    JoinApplication, MemberProfile, Message, MessageReplyRef, ModerationLogEntry, NotificationItem,
    Reaction, Space, SpaceRole, TextFacet, ThreadAnchor, ThreadSummary, UnreadStatus,
};
use crate::richtext::{merge_with_detected_links, parse_hex_color};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(super) fn default_true() -> bool {
    true
}

pub(super) fn extract_presence(presence: &Option<RawPresence>) -> (String, String, String) {
    let Some(p) = presence else {
        return (String::new(), String::new(), String::new());
    };
    let text = if !p.text.is_empty() {
        p.text.clone()
    } else {
        p.status.as_ref().map(|s| s.text.clone()).unwrap_or_default()
    };
    let emoji = if !p.emoji.is_empty() {
        p.emoji.clone()
    } else {
        p.status.as_ref().map(|s| s.emoji.clone()).unwrap_or_default()
    };
    (p.online_state.clone(), text, emoji)
}

pub(super) fn parse_xrpc_error(status: u16, body: &str) -> AtprotoError {
    #[derive(Deserialize)]
    struct ErrBody {
        #[serde(default)]
        error: String,
        #[serde(default)]
        message: String,
    }
    if let Ok(parsed) = serde_json::from_str::<ErrBody>(body) {
        AtprotoError::Xrpc {
            status,
            error: if parsed.error.is_empty() {
                "Error".into()
            } else {
                parsed.error
            },
            message: parsed.message,
        }
    } else {
        AtprotoError::Xrpc {
            status,
            error: "HttpError".into(),
            message: body.chars().take(240).collect(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawProfileTheme {
    #[serde(default)]
    pub accent_color: Option<String>,
    #[serde(default)]
    pub banner_color: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawPresenceStatus {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub emoji: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawPresence {
    #[serde(default)]
    pub online_state: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub emoji: String,
    #[serde(default)]
    pub status: Option<RawPresenceStatus>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawProfile {
    pub did: String,
    #[serde(default)]
    pub handle: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub pronouns: String,
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default)]
    pub is_bot: bool,
    #[serde(default)]
    pub sync_bluesky: bool,
    #[serde(default)]
    pub theme: Option<RawProfileTheme>,
    #[serde(default)]
    pub presence: Option<RawPresence>,
    #[serde(default)]
    pub bridge: Option<RawBridgedActor>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawBridgedActor {
    #[serde(default)]
    pub service: String,
    #[serde(default, rename = "displayName")]
    pub display_name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawThreadAnchor {
    pub space: String,
    pub did: String,
    pub rkey: String,
    #[serde(default)]
    pub cid: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawThreadViewerState {
    #[serde(default = "default_true")]
    pub can_post: bool,
    #[serde(default)]
    pub can_close: bool,
    #[serde(default)]
    pub can_lock: bool,
    #[serde(default)]
    pub can_delete: bool,
    #[serde(default)]
    pub following: bool,
    #[serde(default)]
    pub has_unread: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawThreadView {
    pub space: String,
    pub channel: String,
    pub community: String,
    pub name: String,
    #[serde(default)]
    pub anchor: Option<RawThreadAnchor>,
    #[serde(default)]
    pub created_by: String,
    #[serde(default)]
    pub last_activity_at: String,
    #[serde(default)]
    pub message_count: u32,
    #[serde(rename = "private", default)]
    pub is_private: Option<bool>,
    #[serde(default)]
    pub closed_at: Option<String>,
    #[serde(default)]
    pub locked: Option<bool>,
    #[serde(default)]
    pub viewer: Option<RawThreadViewerState>,
}

pub(crate) fn map_raw_thread(raw: RawThreadView) -> ThreadSummary {
    let viewer = raw.viewer;
    ThreadSummary {
        id: raw.space,
        channel_id: raw.channel,
        space_id: raw.community,
        name: raw.name,
        anchor: raw.anchor.map(|a| ThreadAnchor {
            space: a.space,
            did: a.did,
            rkey: a.rkey,
            cid: a.cid,
        }),
        created_by: raw.created_by,
        last_activity_at: raw.last_activity_at,
        message_count: raw.message_count,
        is_private: raw.is_private.unwrap_or(false),
        is_closed: raw.closed_at.as_deref().is_some_and(|s| !s.is_empty()),
        is_locked: raw.locked.unwrap_or(false),
        can_post: viewer.as_ref().map(|v| v.can_post).unwrap_or(true),
        can_close: viewer.as_ref().map(|v| v.can_close).unwrap_or(false),
        can_lock: viewer.as_ref().map(|v| v.can_lock).unwrap_or(false),
        can_delete: viewer.as_ref().map(|v| v.can_delete).unwrap_or(false),
        following: viewer.as_ref().map(|v| v.following).unwrap_or(false),
        has_unread: viewer.as_ref().map(|v| v.has_unread).unwrap_or(false),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawMessageView {
    pub uri: String,
    pub rkey: String,
    #[serde(default)]
    pub placement: Option<String>,
    pub channel: String,
    pub author: RawProfile,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub parent: Option<Value>,
    #[serde(default)]
    pub facets: Vec<RawFacet>,
    #[serde(default)]
    pub embeds: Vec<RawEmbed>,
    #[serde(default)]
    pub attachments: Vec<RawAttachment>,
    #[serde(default)]
    pub reactions: Vec<RawReaction>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawFacet {
    #[serde(default)]
    pub index: Option<RawByteSlice>,
    #[serde(default)]
    pub features: Vec<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawByteSlice {
    pub byte_start: usize,
    pub byte_end: usize,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawEmbed {
    #[serde(default)]
    pub uri: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub site_name: String,
    #[serde(default)]
    pub theme_color: String,
    #[serde(default)]
    pub image: Option<RawEmbedImage>,
    #[serde(default)]
    pub provider: Option<RawEmbedProvider>,
    #[serde(default)]
    pub author: Option<RawEmbedAuthor>,
    #[serde(default)]
    pub media: Vec<RawEmbedMedia>,
    #[serde(default)]
    pub post: Option<RawEmbedPost>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawEmbedImage {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub alt: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawEmbedProvider {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawEmbedAuthor {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub handle: String,
    #[serde(default)]
    pub avatar: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawEmbedMedia {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub preview_url: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub alt: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawEmbedPost {
    #[serde(default)]
    pub body: Vec<RawEmbedRichBlock>,
    #[serde(default)]
    pub sensitive: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawEmbedRichBlock {
    #[serde(default)]
    pub spans: Vec<RawEmbedRichSpan>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawEmbedRichSpan {
    #[serde(default)]
    pub text: String,
}

pub(crate) fn build_emoji_blob_url(appview_url: &str, owner_did: &str, cid: &str) -> String {
    let trimmed = appview_url.trim().trim_end_matches('/');
    if !trimmed.is_empty() {
        format!(
            "{trimmed}/xrpc/social.colibri.beta.blob.get?did={}&cid={}",
            urlencoded_component(owner_did),
            urlencoded_component(cid)
        )
    } else {
        format!("https://cdn.bsky.app/img/feed_thumbnail/plain/{owner_did}/{cid}@webp")
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawEmojiImage {
    #[serde(default)]
    pub cid: String,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub animated: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawEmojiView {
    pub uri: String,
    #[serde(default)]
    pub cid: Option<String>,
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub images: Vec<RawEmojiImage>,
    #[serde(default)]
    pub fallback: Option<String>,
    #[serde(default)]
    pub alt: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawEmojiPack {
    pub uri: String,
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub emojis: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawEmojiCatalog {
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub emojis: Vec<RawEmojiView>,
    #[serde(default)]
    pub packs: Vec<RawEmojiPack>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawCustomEmojiRef {
    pub uri: String,
    #[serde(default)]
    pub cid: Option<String>,
}

pub(super) fn select_best_emoji_cid(images: &[RawEmojiImage]) -> Option<(String, bool)> {
    let pick = images
        .iter()
        .find(|i| !i.cid.is_empty() && !i.animated && i.format.eq_ignore_ascii_case("webp"))
        .or_else(|| {
            images
                .iter()
                .find(|i| !i.cid.is_empty() && !i.animated && i.format.eq_ignore_ascii_case("png"))
        })
        .or_else(|| {
            images
                .iter()
                .find(|i| !i.cid.is_empty() && i.format.eq_ignore_ascii_case("gif"))
        })
        .or_else(|| {
            images
                .iter()
                .find(|i| !i.cid.is_empty() && i.animated && i.format.eq_ignore_ascii_case("webp"))
        })
        .or_else(|| {
            images
                .iter()
                .find(|i| !i.cid.is_empty() && i.animated && i.format.eq_ignore_ascii_case("png"))
        })
        .or_else(|| {
            images
                .iter()
                .find(|i| !i.cid.is_empty() && !i.format.eq_ignore_ascii_case("lottie"))
        })?;
    Some((pick.cid.clone(), pick.animated))
}

pub(super) fn map_raw_emoji(raw: RawEmojiView, appview_url: &str, pack_name: Option<&str>) -> CustomEmoji {
    let clean_name = raw.name.trim().trim_matches(':').to_string();
    let owner_did = if raw.owner.trim().is_empty() {
        raw.uri
            .strip_prefix("at://")
            .and_then(|r| r.split('/').next())
            .unwrap_or_default()
            .to_string()
    } else {
        raw.owner.trim().to_string()
    };
    let (image_url, animated) = match select_best_emoji_cid(&raw.images) {
        Some((cid, anim)) => (Some(build_emoji_blob_url(appview_url, &owner_did, &cid)), anim),
        None => (None, false),
    };
    CustomEmoji {
        uri: raw.uri,
        cid: raw.cid.filter(|s| !s.trim().is_empty()),
        owner_did,
        shortcode: format!(":{clean_name}:"),
        name: clean_name,
        image_url,
        alt: raw.alt.filter(|s| !s.trim().is_empty()),
        fallback: raw.fallback.filter(|s| !s.trim().is_empty()),
        animated,
        pack_name: pack_name.map(str::to_string),
    }
}

pub(super) fn map_raw_pack(raw: RawEmojiPack, follow_rkey: Option<String>) -> EmojiPack {
    let owner_did = if raw.owner.trim().is_empty() {
        raw.uri
            .strip_prefix("at://")
            .and_then(|r| r.split('/').next())
            .unwrap_or_default()
            .to_string()
    } else {
        raw.owner.trim().to_string()
    };
    EmojiPack {
        uri: raw.uri,
        owner_did,
        name: raw.name,
        description: raw.description,
        emoji_uris: raw.emojis,
        follow_rkey,
    }
}

pub(crate) fn map_raw_catalog(raw: RawEmojiCatalog, appview_url: &str) -> EmojiCatalog {
    let mut uri_to_pack: std::collections::HashMap<String, String> =
        std::collections::HashMap::new();
    let packs: Vec<EmojiPack> = raw
        .packs
        .into_iter()
        .map(|p| {
            let mapped = map_raw_pack(p, None);
            for u in &mapped.emoji_uris {
                uri_to_pack.entry(u.clone()).or_insert_with(|| mapped.name.clone());
            }
            mapped
        })
        .collect();
    let emojis = raw
        .emojis
        .into_iter()
        .map(|e| {
            let pack_name = uri_to_pack.get(&e.uri).map(String::as_str);
            map_raw_emoji(e, appview_url, pack_name)
        })
        .collect();
    EmojiCatalog {
        owner_did: raw.owner,
        emojis,
        packs,
    }
}

pub(super) fn parse_raw_facets(raw_facets: Vec<RawFacet>, appview_url: &str) -> Vec<TextFacet> {
    raw_facets
        .into_iter()
        .filter_map(|rf| {
            let idx = rf.index?;
            let features: Vec<FacetFeature> = rf
                .features
                .into_iter()
                .filter_map(|feat| {
                    let ty = feat.get("$type")?.as_str()?;
                    if ty == "blue.moji.richtext.facet" {
                        let did = feat.get("did")?.as_str()?.trim();
                        let raw_name = feat.get("name")?.as_str()?.trim();
                        let clean_name = raw_name.trim_matches(':');
                        if did.is_empty() || clean_name.is_empty() {
                            return None;
                        }
                        let formats = feat.get("formats");
                        let cid = formats.and_then(|f| {
                            ["webp_128", "png_128", "gif_128"]
                                .iter()
                                .find_map(|k| f.get(*k).and_then(Value::as_str))
                                .filter(|s| !s.is_empty())
                        });
                        let uri = format!("at://{did}/blue.moji.collection.item/{clean_name}");
                        let image_url = cid.map(|c| build_emoji_blob_url(appview_url, did, c));
                        return Some(FacetFeature::CustomEmoji {
                            uri,
                            cid: None,
                            name: Some(clean_name.to_string()),
                            image_url,
                        });
                    }
                    let suffix = ty.rsplit('#').next().unwrap_or(ty);
                    match suffix {
                        "customEmoji" => {
                            let uri = feat.get("uri")?.as_str()?.trim();
                            if uri.is_empty() {
                                None
                            } else {
                                let cid = feat
                                    .get("cid")
                                    .and_then(Value::as_str)
                                    .filter(|s| !s.trim().is_empty())
                                    .map(str::to_string);
                                let name = uri
                                    .rsplit('/')
                                    .next()
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_string);
                                Some(FacetFeature::CustomEmoji {
                                    uri: uri.to_string(),
                                    cid,
                                    name,
                                    image_url: None,
                                })
                            }
                        }
                        "link" => {
                            let uri = feat.get("uri")?.as_str()?.trim();
                            if uri.is_empty() {
                                None
                            } else {
                                Some(FacetFeature::Link {
                                    uri: uri.to_string(),
                                })
                            }
                        }
                        "mention" => feat
                            .get("did")
                            .and_then(Value::as_str)
                            .map(|did| FacetFeature::Mention {
                                did: did.to_string(),
                            }),
                        "channel" => feat
                            .get("channel")
                            .and_then(Value::as_str)
                            .map(|ch| FacetFeature::Channel {
                                channel_id: ch.to_string(),
                            }),
                        "role" => feat
                            .get("role")
                            .and_then(Value::as_str)
                            .map(|r| FacetFeature::Role {
                                role_id: r.to_string(),
                            }),
                        "bold" => Some(FacetFeature::Bold),
                        "italic" => Some(FacetFeature::Italic),
                        "underline" => Some(FacetFeature::Underline),
                        "strikethrough" => Some(FacetFeature::Strikethrough),
                        "code" => Some(FacetFeature::Code),
                        "codeblock" => Some(FacetFeature::CodeBlock {
                            lang: feat.get("lang").and_then(Value::as_str).map(str::to_string),
                        }),
                        "spoiler" => Some(FacetFeature::Spoiler),
                        "heading" => {
                            let level = feat
                                .get("level")
                                 .and_then(Value::as_u64)
                                .unwrap_or(1)
                                .min(6) as u8;
                            Some(FacetFeature::Heading { level })
                        }
                        "list" => {
                            let ordered = feat
                                .get("ordered")
                                .and_then(Value::as_bool)
                                .unwrap_or(false);
                            Some(FacetFeature::List { ordered })
                        }
                        "subtext" => Some(FacetFeature::Subtext),
                        "time" => feat
                            .get("datetime")
                            .and_then(Value::as_str)
                            .map(|dt| FacetFeature::Time {
                                datetime: dt.to_string(),
                            }),
                        _ => None,
                    }
                })
                .collect();
            if features.is_empty() {
                None
            } else {
                Some(TextFacet {
                    byte_start: idx.byte_start,
                    byte_end: idx.byte_end,
                    features,
                })
            }
        })
        .collect()
}

pub(super) fn select_richest_embed(embeds: &[RawEmbed]) -> Option<Attachment> {
    let best = embeds
        .iter()
        .filter(|e| e.post.is_some())
        .last()
        .or_else(|| embeds.iter().filter(|e| !e.description.trim().is_empty()).last())
        .or_else(|| embeds.iter().filter(|e| !e.title.trim().is_empty()).last())
        .or_else(|| embeds.last())?;

    let site_name = if !best.site_name.trim().is_empty() {
        Some(best.site_name.trim().to_string())
    } else if let Some(provider_name) = best
        .provider
        .as_ref()
        .map(|p| p.name.trim())
        .filter(|s| !s.is_empty())
    {
        Some(provider_name.to_string())
    } else {
        url::Url::parse(best.uri.trim())
            .ok()
            .and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_string()))
            .filter(|s| !s.is_empty())
    };

    let author_name = best.author.as_ref().and_then(|a| {
        let name = a.name.trim();
        let handle = a.handle.trim().trim_start_matches('@');
        if !name.is_empty() && !handle.is_empty() && !name.eq_ignore_ascii_case(handle) {
            Some(format!("{name} · @{handle}"))
        } else if !name.is_empty() {
            Some(name.to_string())
        } else if !handle.is_empty() {
            Some(format!("@{handle}"))
        } else {
            None
        }
    });
    let author_avatar_url = best
        .author
        .as_ref()
        .and_then(|a| a.avatar.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            best.provider
                .as_ref()
                .and_then(|p| p.icon.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        });

    let post_body = best.post.as_ref().and_then(|p| {
        let lines: Vec<String> = p
            .body
            .iter()
            .map(|b| {
                b.spans
                    .iter()
                    .map(|s| s.text.as_str())
                    .collect::<String>()
            })
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if lines.is_empty() {
            None
        } else {
            Some(lines.join("\n"))
        }
    });

    let title = if !best.title.trim().is_empty() {
        best.title.trim().to_string()
    } else if author_name.is_some() {
        String::new()
    } else if let Some(sn) = &site_name {
        sn.clone()
    } else {
        best.uri.clone()
    };

    let subtitle = if !best.description.trim().is_empty() {
        best.description.trim().to_string()
    } else if let Some(pb) = post_body {
        pb
    } else if let Some(sn) = &site_name {
        sn.clone()
    } else {
        best.uri.clone()
    };

    let (preview_url, width, height, alt) = if let Some(img) = best
        .image
        .as_ref()
        .filter(|i| !i.url.trim().is_empty())
    {
        (
            Some(img.url.trim().to_string()),
            img.width,
            img.height,
            img.alt.clone().filter(|s| !s.trim().is_empty()),
        )
    } else if let Some(media) = best.media.first() {
        let resolved = media
            .preview_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                if media.kind == "image" && !media.url.trim().is_empty() {
                    Some(media.url.trim())
                } else {
                    None
                }
            });
        (
            resolved.map(str::to_string),
            media.width,
            media.height,
            media.alt.clone().filter(|s| !s.trim().is_empty()),
        )
    } else {
        (None, None, None, None)
    };

    let url = if best.uri.trim().is_empty() {
        None
    } else {
        Some(best.uri.trim().to_string())
    };

    Some(Attachment {
        title,
        subtitle,
        kind: AttachmentKind::Link,
        accent_color: parse_hex_color(&best.theme_color).unwrap_or(0x5865F2),
        url,
        preview_url,
        width,
        height,
        alt,
        spoiler: best.post.as_ref().is_some_and(|p| p.sensitive),
        site_name,
        author_name,
        author_avatar_url,
    })
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawAttachment {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub mime_type: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub preview_url: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub alt: Option<String>,
    #[serde(default)]
    pub spoiler: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawBridgedReactor {
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub remote_id: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawReaction {
    pub emoji: String,
    pub count: u32,
    #[serde(default)]
    pub viewer_reacted: bool,
    #[serde(default)]
    pub custom_emoji: Option<RawCustomEmojiRef>,
    #[serde(default)]
    pub reactors: Vec<String>,
    #[serde(default)]
    pub bridged_reactors: Vec<RawBridgedReactor>,
}

pub(crate) fn map_raw_reaction(r: RawReaction) -> Reaction {
    let (custom_emoji_uri, custom_emoji_cid) = match r.custom_emoji {
        Some(ce) => (
            Some(ce.uri),
            ce.cid.filter(|s| !s.trim().is_empty()),
        ),
        None => (None, None),
    };
    let bridged_reactors = r
        .bridged_reactors
        .into_iter()
        .map(|b| BridgedReactor {
            platform: b.platform,
            remote_id: b.remote_id,
            name: b.name,
        })
        .collect();
    Reaction {
        emoji: r.emoji,
        count: r.count,
        reacted_by_me: r.viewer_reacted,
        custom_emoji_uri,
        custom_emoji_cid,
        reactors: r.reactors,
        bridged_reactors,
    }
}

pub(crate) fn map_raw_message(raw: RawMessageView, my_did: &str, appview_url: &str) -> Message {
    let display_name = if raw.author.display_name.trim().is_empty() {
        raw.author.handle.clone()
    } else {
        raw.author.display_name.clone()
    };

    let bridged_from = raw.author.bridge.as_ref().map(|b| BridgeAttribution {
        service: if b.service.is_empty() {
            "Bridged".into()
        } else {
            b.service.clone()
        },
        external_author: if b.display_name.is_empty() {
            display_name.clone()
        } else {
            b.display_name.clone()
        },
    });

    let reply_to = raw.parent.as_ref().and_then(|parent| {
        let p_rkey = parent.get("rkey")?.as_str()?;
        let p_uri = parent.get("uri")?.as_str()?;
        let p_text = parent.get("text").and_then(|v| v.as_str()).unwrap_or("Message unavailable");
        let p_author_obj = parent.get("author");
        let p_author = p_author_obj
            .and_then(|a| a.get("displayName").or_else(|| a.get("handle")))
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown");
        let p_avatar = p_author_obj
            .and_then(|a| a.get("avatar"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string);
        Some(MessageReplyRef {
            message_id: p_rkey.to_string(),
            uri: p_uri.to_string(),
            author_name: p_author.to_string(),
            preview: p_text.chars().take(72).collect(),
            author_avatar_url: p_avatar,
        })
    });

    let mut attachments: Vec<Attachment> = raw
        .attachments
        .iter()
        .map(|att| {
            let kind = if att.mime_type.starts_with("image/") {
                AttachmentKind::Image
            } else if att.mime_type.starts_with("video/") {
                AttachmentKind::Video
            } else if att.mime_type.starts_with("audio/") {
                AttachmentKind::Audio
            } else {
                AttachmentKind::File
            };
            let subtitle = if att.size > 0 {
                format!("{} · {} KB", att.mime_type, (att.size + 1023) / 1024)
            } else {
                att.mime_type.clone()
            };
            let preview_url = att
                .preview_url
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .or_else(|| {
                    if kind == AttachmentKind::Image {
                        att.url.clone()
                    } else {
                        None
                    }
                });
            Attachment {
                title: if att.name.is_empty() {
                    "Attachment".into()
                } else {
                    att.name.clone()
                },
                subtitle,
                kind,
                accent_color: 0x5865F2,
                url: att.url.clone(),
                preview_url,
                width: att.width,
                height: att.height,
                alt: att.alt.clone(),
                spoiler: att.spoiler,
                site_name: None,
                author_name: None,
                author_avatar_url: None,
            }
        })
        .collect();
    if attachments.is_empty() {
        if let Some(embed) = select_richest_embed(&raw.embeds) {
            attachments.push(embed);
        }
    }
    let attachment = attachments.first().cloned();

    let facets = merge_with_detected_links(&raw.text, parse_raw_facets(raw.facets, appview_url));

    let reactions = raw.reactions.into_iter().map(map_raw_reaction).collect();

    let is_mine = raw.author.did == my_did;
    let role_badge = if raw.author.is_bot {
        Some("BOT".to_string())
    } else {
        None
    };

    Message {
        id: raw.rkey,
        uri: raw.uri,
        channel_id: raw.channel,
        author_did: raw.author.did.clone(),
        author: AuthorProfile {
            did: raw.author.did.clone(),
            handle: raw.author.handle,
            display_name,
            avatar_color: color_from_did(&raw.author.did),
            role_badge,
            avatar_url: raw.author.avatar.filter(|s| !s.trim().is_empty()),
        },
        text: raw.text,
        facets,
        timestamp_label: short_time_label(&raw.created_at),
        created_at_iso: raw.created_at,
        updated_at_iso: raw.updated_at,
        reply_to,
        reactions,
        attachment,
        attachments,
        thread_reply_count: 0,
        bridged_from,
        is_mine,
        placement: raw.placement.filter(|s| !s.trim().is_empty()),
    }
}

pub(super) fn parse_unread_statuses_response(raw: &str) -> Result<Vec<UnreadStatus>, serde_json::Error> {
    #[derive(Deserialize)]
    struct Resp {
        #[serde(default)]
        statuses: Vec<RawUnreadStatus>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RawUnreadStatus {
        channel: String,
        #[serde(default)]
        has_unread: bool,
        #[serde(default)]
        unread_mentions: u32,
        #[serde(default)]
        cursor: Option<String>,
    }
    let resp: Resp = serde_json::from_str(raw)?;
    Ok(resp
        .statuses
        .into_iter()
        .map(|s| UnreadStatus {
            channel_id: s.channel,
            has_unread: s.has_unread,
            unread_mentions: s.unread_mentions,
            cursor: s.cursor.filter(|c| !c.trim().is_empty()),
        })
        .collect())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawAdminCommunityViewer {
    #[serde(default)]
    is_owner: bool,
    #[serde(default)]
    permissions: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawAdminCommunity {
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
    banner: Option<String>,
    #[serde(default)]
    requires_approval_to_join: bool,
    #[serde(default = "default_true")]
    link_embeds: bool,
    #[serde(default)]
    viewer: Option<RawAdminCommunityViewer>,
}

pub(crate) fn map_raw_admin_community(c: RawAdminCommunity, fallback_proxy: &str) -> Space {
    let viewer = c.viewer.unwrap_or(RawAdminCommunityViewer {
        is_owner: false,
        permissions: Vec::new(),
    });
    Space {
        id: c.did,
        handle: c.handle,
        name: c.name,
        description: c.description,
        managing_app: if c.managing_app.is_empty() {
            fallback_proxy.to_string()
        } else {
            c.managing_app
        },
        member_count: c.member_count,
        icon_url: c.picture.filter(|s| !s.trim().is_empty()),
        banner_url: c.banner.filter(|s| !s.trim().is_empty()),
        is_owner: viewer.is_owner,
        permissions: viewer.permissions,
        requires_approval_to_join: c.requires_approval_to_join,
        link_embeds: c.link_embeds,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawAdminChannel {
    space: String,
    #[serde(rename = "type", default)]
    channel_type: String,
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    position: Option<i32>,
    #[serde(default)]
    order: Option<i32>,
    #[serde(default)]
    viewer: Option<RawAdminChannelViewer>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawAdminChannelViewer {
    #[serde(default = "default_true")]
    can_post: bool,
}

pub(super) fn channel_key(space: &str) -> &str {
    if let Some((_, frag)) = space.rsplit_once('#') {
        frag
    } else if let Some((_, tail)) = space.rsplit_once('/') {
        tail
    } else {
        space
    }
}

pub(crate) fn map_raw_admin_channel(
    c: RawAdminChannel,
    space_id: &str,
    category_id: Option<String>,
) -> Channel {
    let resolved_category = category_id.or_else(|| c.category.filter(|s| !s.trim().is_empty()));
    Channel {
        id: c.space,
        space_id: space_id.to_string(),
        name: c.name,
        topic: c.description,
        kind: if c.channel_type.contains("voice") {
            ChannelKind::Voice
        } else {
            ChannelKind::Text
        },
        can_post: c.viewer.as_ref().is_none_or(|v| v.can_post),
        category_id: resolved_category,
        category_name: None,
        category_order: 0,
        position: c.position.or(c.order).unwrap_or(0),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawRoleView {
    rkey: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    color: Option<String>,
    #[serde(default)]
    permissions: Vec<String>,
    #[serde(default)]
    position: i32,
    #[serde(default)]
    hoisted: bool,
    #[serde(default)]
    mentionable: bool,
    #[serde(default)]
    protected: bool,
    #[serde(default)]
    default: bool,
    #[serde(default)]
    member_count: u32,
}

pub(crate) fn map_raw_role(r: RawRoleView) -> SpaceRole {
    SpaceRole {
        rkey: r.rkey,
        name: r.name,
        color: r.color.filter(|s| !s.trim().is_empty()),
        permissions: r.permissions,
        position: r.position,
        hoisted: r.hoisted,
        mentionable: r.mentionable,
        protected: r.protected,
        is_default: r.default,
        member_count: r.member_count,
    }
}

#[derive(Deserialize)]
pub(crate) struct RawMember {
    actor: RawProfile,
    #[serde(default)]
    roles: Vec<String>,
}

pub(crate) fn map_raw_member(m: RawMember) -> MemberProfile {
    let display_name = if m.actor.display_name.trim().is_empty() {
        m.actor.handle.clone()
    } else {
        m.actor.display_name
    };
    let (online_state, _, _) = extract_presence(&m.actor.presence);
    MemberProfile {
        avatar_color: color_from_did(&m.actor.did),
        did: m.actor.did,
        handle: m.actor.handle,
        display_name,
        avatar_url: m.actor.avatar.filter(|s| !s.trim().is_empty()),
        online_state: if online_state.is_empty() {
            "offline".to_string()
        } else {
            online_state
        },
        is_bot: m.actor.is_bot,
        roles: m.roles,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawAppView {
    actor: RawProfile,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    dismissed: bool,
}

pub(crate) fn map_raw_application(a: RawAppView) -> JoinApplication {
    let display_name = if !a.actor.display_name.trim().is_empty() {
        a.actor.display_name
    } else if !a.actor.handle.trim().is_empty() {
        a.actor.handle.clone()
    } else {
        a.actor.did.clone()
    };
    JoinApplication {
        did: a.actor.did,
        handle: a.actor.handle,
        display_name,
        avatar_url: a.actor.avatar,
        created_at: a.created_at,
        dismissed: a.dismissed,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawModEntry {
    rkey: String,
    #[serde(default)]
    action: String,
    #[serde(default)]
    subject: Option<RawProfile>,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    created_by: String,
    #[serde(default)]
    created_at: String,
}

pub(crate) fn map_raw_moderation_entry(e: RawModEntry) -> ModerationLogEntry {
    let (subject_did, subject_name) = match e.subject {
        Some(s) => {
            let name = if !s.display_name.trim().is_empty() {
                s.display_name
            } else if !s.handle.trim().is_empty() {
                s.handle
            } else {
                s.did.clone()
            };
            (s.did, name)
        }
        None => (String::new(), "Unknown".to_string()),
    };
    ModerationLogEntry {
        rkey: e.rkey,
        action: e.action,
        subject_did,
        subject_name,
        reason: e.reason.filter(|s| !s.trim().is_empty()),
        created_by: e.created_by,
        created_at: e.created_at,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawNotificationView {
    id: String,
    #[serde(default)]
    kind: String,
    author: RawProfile,
    channel: String,
    #[serde(default)]
    thread: Option<String>,
    #[serde(default)]
    thread_name: Option<String>,
    community: String,
    #[serde(default)]
    message: Option<RawMessageView>,
    #[serde(default)]
    mention_role: Option<String>,
    indexed_at: String,
    #[serde(default)]
    seen_at: Option<String>,
}

pub(crate) fn map_raw_notification(n: RawNotificationView, appview_url: &str) -> NotificationItem {
    let author_name = if !n.author.display_name.trim().is_empty() {
        n.author.display_name.clone()
    } else if !n.author.handle.trim().is_empty() {
        n.author.handle.clone()
    } else {
        n.author.did.clone()
    };
    let (message_id, message_text, facets) = match n.message {
        Some(m) => {
            let facets = merge_with_detected_links(
                &m.text,
                parse_raw_facets(m.facets, appview_url),
            );
            (Some(m.rkey), m.text, facets)
        }
        None => (None, String::new(), Vec::new()),
    };
    NotificationItem {
        id: n.id,
        kind: n.kind,
        author_did: n.author.did,
        author_name,
        author_handle: n.author.handle,
        author_avatar_url: n.author.avatar,
        community_did: n.community,
        channel_id: n.channel,
        thread_id: n.thread,
        thread_name: n.thread_name,
        message_id,
        message_text,
        facets,
        mention_role: n.mention_role,
        indexed_at: n.indexed_at,
        seen_at: n.seen_at,
    }
}

#[derive(Deserialize)]
pub(crate) struct RawEmojiLibrary {
    own: RawEmojiCatalog,
    #[serde(default)]
    follows: Vec<RawEmojiFollow>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RawEmojiFollow {
    uri: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    pack: Option<RawEmojiPack>,
    #[serde(default)]
    emojis: Vec<RawEmojiView>,
}

pub(crate) fn map_raw_emoji_library(library: RawEmojiLibrary, appview_url: &str) -> EmojiLibrary {
    let own = map_raw_catalog(library.own, appview_url);
    let mut followed_packs = Vec::new();
    let mut followed_emojis = Vec::new();

    for follow in library.follows {
        let follow_rkey = follow.uri.rsplit('/').next().map(str::to_string);
        let mut pack_name = None;
        if let Some(p) = follow.pack {
            let mut mapped_pack = map_raw_pack(p, follow_rkey);
            if mapped_pack.emoji_uris.is_empty() && !follow.emojis.is_empty() {
                mapped_pack.emoji_uris = follow.emojis.iter().map(|e| e.uri.clone()).collect();
            }
            pack_name = Some(mapped_pack.name.clone());
            followed_packs.push(mapped_pack);
        }
        if follow.kind == "pack" || follow.kind == "emoji" || !follow.emojis.is_empty() {
            for em in follow.emojis {
                followed_emojis.push(map_raw_emoji(em, appview_url, pack_name.as_deref()));
            }
        }
    }

    EmojiLibrary {
        own,
        followed_packs,
        followed_emojis,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawActorPreferences {
    #[serde(default)]
    community_order: Vec<String>,
    #[serde(default)]
    mutes: Vec<RawMute>,
}

#[derive(Deserialize)]
pub(super) struct RawMute {
    subject: Value,
}

pub(crate) fn map_raw_preferences(raw: RawActorPreferences) -> ActorPreferences {
    let mut muted_spaces = Vec::new();
    let mut muted_channels = Vec::new();
    for m in raw.mutes {
        let kind = m
            .subject
            .get("$type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if kind.ends_with("#mutedActor") {
            if let Some(did) = m.subject.get("did").and_then(Value::as_str) {
                if !did.trim().is_empty() {
                    muted_spaces.push(did.to_string());
                }
            }
        } else if kind.ends_with("#mutedChannel") {
            if let Some(ch) = m.subject.get("channel").and_then(Value::as_str) {
                if !ch.trim().is_empty() {
                    muted_channels.push(ch.to_string());
                }
            }
        } else if kind.ends_with("#mutedThread") {
            if let Some(th) = m.subject.get("thread").and_then(Value::as_str) {
                if !th.trim().is_empty() {
                    muted_channels.push(th.to_string());
                }
            }
        }
    }
    ActorPreferences {
        muted_spaces,
        muted_channels,
        community_order: raw.community_order,
    }
}

#[allow(dead_code)]
#[derive(Serialize)]
pub(super) struct Empty {}
