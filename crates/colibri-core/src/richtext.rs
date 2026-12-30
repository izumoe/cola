//! Pure-Rust rich-text facet helpers: bare-URL fallback detection, range validation,
//! outbound facet serialization (`social.colibri.beta.richtext.facet`), and embed color parsing.

use crate::models::{FacetFeature, TextFacet};
use serde_json::{json, Value};

/// Scan plain text for bare `http://` / `https://` URLs and emit UTF-8 byte-slice link facets.
///
/// Strips trailing sentence punctuation while preserving balanced parentheses inside URLs
/// (e.g. Wikipedia links).
pub fn detect_url_facets(text: &str) -> Vec<TextFacet> {
    let mut results = Vec::new();
    let mut cursor = 0usize;

    while cursor < text.len() {
        let rest = &text[cursor..];
        let next_https = rest.find("https://").map(|i| (i, 8usize));
        let next_http = rest.find("http://").map(|i| (i, 7usize));
        let Some((rel_start, scheme_len)) = (match (next_https, next_http) {
            (Some(a), Some(b)) => Some(if a.0 <= b.0 { a } else { b }),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        }) else {
            break;
        };

        let start = cursor + rel_start;
        // Require start-of-text or a non-alphanumeric boundary so `foohttps://` is skipped.
        if start > 0 {
            if let Some(prev) = text[..start].chars().next_back() {
                if prev.is_ascii_alphanumeric() {
                    cursor = start + scheme_len;
                    continue;
                }
            }
        }

        let after_start = &text[start..];
        let raw_len = after_start
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\''))
            .unwrap_or(after_start.len());
        let mut end = start + raw_len;

        // Trim trailing punctuation and unmatched closing brackets.
        while end > start + scheme_len {
            let candidate = &text[start..end];
            let Some(last) = candidate.chars().next_back() else {
                break;
            };
            let should_trim = match last {
                '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"' => true,
                ')' => {
                    candidate.chars().filter(|&c| c == ')').count()
                        > candidate.chars().filter(|&c| c == '(').count()
                }
                ']' => {
                    candidate.chars().filter(|&c| c == ']').count()
                        > candidate.chars().filter(|&c| c == '[').count()
                }
                '}' => {
                    candidate.chars().filter(|&c| c == '}').count()
                        > candidate.chars().filter(|&c| c == '{').count()
                }
                _ => false,
            };
            if should_trim {
                end -= last.len_utf8();
            } else {
                break;
            }
        }

        let uri = &text[start..end];
        if uri.len() > scheme_len {
            let after_scheme = &uri[scheme_len..];
            if !after_scheme.starts_with('/') && after_scheme.contains('.')
                || after_scheme.starts_with("localhost")
            {
                results.push(TextFacet {
                    byte_start: start,
                    byte_end: end,
                    features: vec![FacetFeature::Link {
                        uri: uri.to_string(),
                    }],
                });
            }
        }

        cursor = end.max(start + scheme_len);
    }

    results
}

/// Keep all valid server-supplied facets and append detected bare-URL links that do not overlap
/// an existing `FacetFeature::Link` facet.
pub fn merge_with_detected_links(text: &str, facets: Vec<TextFacet>) -> Vec<TextFacet> {
    let len = text.len();
    let mut merged: Vec<TextFacet> = facets
        .into_iter()
        .filter(|f| {
            f.byte_start < f.byte_end
                && f.byte_end <= len
                && text.is_char_boundary(f.byte_start)
                && text.is_char_boundary(f.byte_end)
                && !f.features.is_empty()
        })
        .collect();

    let existing_link_ranges: Vec<(usize, usize)> = merged
        .iter()
        .filter(|f| f.features.iter().any(|feat| matches!(feat, FacetFeature::Link { .. })))
        .map(|f| (f.byte_start, f.byte_end))
        .collect();

    for detected in detect_url_facets(text) {
        let overlaps_link = existing_link_ranges
            .iter()
            .any(|&(s, e)| detected.byte_start < e && s < detected.byte_end);
        if !overlaps_link {
            merged.push(detected);
        }
    }

    merged.sort_by_key(|f| (f.byte_start, f.byte_end));
    merged
}

/// Parse Colibri web emoji pack links (`https://colibri.social/emoji/<did>/<rkey>`) or
/// AT-URIs (`at://<did>/blue.moji.packs.pack/<rkey>`) into `(owner_did, pack_rkey)`.
pub fn parse_colibri_pack_link(url: &str) -> Option<(String, String)> {
    let trimmed = url.trim();
    let without_query = trimmed
        .split('?')
        .next()
        .unwrap_or(trimmed)
        .split('#')
        .next()
        .unwrap_or(trimmed)
        .trim_end_matches('/');

    if let Some(rest) = without_query.strip_prefix("at://") {
        let mut parts = rest.split('/');
        let did = parts.next()?.trim();
        let collection = parts.next()?.trim();
        let rkey = parts.next()?.trim();
        if did.starts_with("did:")
            && collection == "blue.moji.packs.pack"
            && !rkey.is_empty()
            && parts.next().is_none()
        {
            return Some((did.to_string(), rkey.to_string()));
        }
        return None;
    }

    let path = without_query
        .strip_prefix("https://colibri.social/emoji/")
        .or_else(|| without_query.strip_prefix("http://colibri.social/emoji/"))
        .or_else(|| without_query.strip_prefix("https://www.colibri.social/emoji/"))?;
    let mut parts = path.split('/');
    let did = parts.next()?.trim();
    let rkey = parts.next()?.trim();
    if did.starts_with("did:") && !rkey.is_empty() && parts.next().is_none() {
        Some((did.to_string(), rkey.to_string()))
    } else {
        None
    }
}

/// Parse composer markdown (`**bold**`, `*italic*`, `~~strike~~`, `__underline__`,
/// `` `code` ``, `||spoiler||`), stripping delimiters while keeping unmatched delimiters literal,
/// and detect bare URLs, `@handle` mentions, `#channel` references, and `:shortcode:` Bluemoji
/// facets on the resulting text.
///
/// `members` maps `(handle, did)`, `channels` maps `(channel_name, channel_id_or_space_ref)`,
/// and `custom_emojis` maps `(name, uri, cid)`.
pub fn parse_composer_text(
    input: &str,
    members: &[(&str, &str)],
    channels: &[(&str, &str)],
    custom_emojis: &[(&str, &str, Option<&str>)],
) -> (String, Vec<TextFacet>) {
    let mut output = String::with_capacity(input.len());
    let mut facets: Vec<TextFacet> = Vec::new();
    let mut code_ranges: Vec<(usize, usize)> = Vec::new();

    #[derive(Clone, Copy)]
    struct DelimSpec {
        token: &'static str,
        is_code: bool,
        kind: DelimKind,
    }
    #[derive(Clone, Copy)]
    enum DelimKind {
        Bold,
        Italic,
        Strike,
        Underline,
        Spoiler,
        Code,
    }

    const SPECS: &[DelimSpec] = &[
        DelimSpec { token: "**", is_code: false, kind: DelimKind::Bold },
        DelimSpec { token: "~~", is_code: false, kind: DelimKind::Strike },
        DelimSpec { token: "__", is_code: false, kind: DelimKind::Underline },
        DelimSpec { token: "||", is_code: false, kind: DelimKind::Spoiler },
        DelimSpec { token: "`", is_code: true, kind: DelimKind::Code },
        DelimSpec { token: "*", is_code: false, kind: DelimKind::Italic },
    ];

    fn parse_range(
        src: &str,
        out: &mut String,
        facets: &mut Vec<TextFacet>,
        code_ranges: &mut Vec<(usize, usize)>,
        allow_nested: bool,
    ) {
        let mut i = 0usize;
        while i < src.len() {
            let rest = &src[i..];
            let mut matched = false;
            if allow_nested {
                for spec in SPECS {
                    if let Some(after_open) = rest.strip_prefix(spec.token) {
                        // Avoid matching single `*` when it's really `**` (already ordered before `*`).
                        // Also avoid matching empty delimiter pairs like `****` or ` `` `.
                        if spec.token == "*" && after_open.starts_with('*') {
                            continue;
                        }
                        if let Some(close_rel) = find_closing_delim(after_open, spec.token) {
                            if close_rel > 0 {
                                let inner = &after_open[..close_rel];
                                // Don't treat `* foo *` with surrounding whitespace as italic.
                                let valid_edges = spec.is_code
                                    || (!inner.starts_with(char::is_whitespace)
                                        && !inner.ends_with(char::is_whitespace));
                                if valid_edges {
                                    let out_start = out.len();
                                    if spec.is_code {
                                        out.push_str(inner);
                                    } else {
                                        parse_range(inner, out, facets, code_ranges, true);
                                    }
                                    let out_end = out.len();
                                    if out_end > out_start {
                                        let feat = match spec.kind {
                                            DelimKind::Bold => FacetFeature::Bold,
                                            DelimKind::Italic => FacetFeature::Italic,
                                            DelimKind::Strike => FacetFeature::Strikethrough,
                                            DelimKind::Underline => FacetFeature::Underline,
                                            DelimKind::Spoiler => FacetFeature::Spoiler,
                                            DelimKind::Code => {
                                                code_ranges.push((out_start, out_end));
                                                FacetFeature::Code
                                            }
                                        };
                                        facets.push(TextFacet {
                                            byte_start: out_start,
                                            byte_end: out_end,
                                            features: vec![feat],
                                        });
                                    }
                                    i += spec.token.len() + close_rel + spec.token.len();
                                    matched = true;
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            if !matched {
                if let Some(ch) = rest.chars().next() {
                    out.push(ch);
                    i += ch.len_utf8();
                } else {
                    break;
                }
            }
        }
    }

    fn find_closing_delim(haystack: &str, token: &str) -> Option<usize> {
        let mut pos = 0usize;
        while let Some(rel) = haystack[pos..].find(token) {
            let abs = pos + rel;
            if token == "*" {
                // Skip `**` runs when closing a single `*` italic span.
                let prev_star = abs > 0 && haystack.as_bytes()[abs - 1] == b'*';
                let next_star = haystack[abs + 1..].starts_with('*');
                if prev_star || next_star {
                    pos = abs + 1;
                    continue;
                }
            }
            return Some(abs);
        }
        None
    }

    parse_range(input, &mut output, &mut facets, &mut code_ranges, true);

    let in_code = |s: usize, e: usize| code_ranges.iter().any(|&(cs, ce)| s < ce && cs < e);

    // 1. Bare URL detection outside code spans
    for link in detect_url_facets(&output) {
        if !in_code(link.byte_start, link.byte_end) {
            facets.push(link);
        }
    }

    // 2. @handle mentions (case-insensitive match against known members)
    if !members.is_empty() {
        let mut cursor = 0usize;
        while let Some(rel) = output[cursor..].find('@') {
            let start = cursor + rel;
            let boundary_ok = start == 0
                || !output[..start]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_');
            let after = &output[start + 1..];
            let token_len = after
                .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')))
                .unwrap_or(after.len());
            let mut end = start + 1 + token_len;
            while end > start + 1 && output[..end].ends_with('.') {
                end -= 1;
            }
            if boundary_ok && end > start + 1 && !in_code(start, end) {
                let candidate = &output[start + 1..end];
                if let Some((_, did)) = members
                    .iter()
                    .find(|(h, _)| h.trim_start_matches('@').eq_ignore_ascii_case(candidate))
                {
                    facets.push(TextFacet {
                        byte_start: start,
                        byte_end: end,
                        features: vec![FacetFeature::Mention {
                            did: (*did).to_string(),
                        }],
                    });
                }
            }
            cursor = end.max(start + 1);
        }
    }

    // 3. #channel references (case-insensitive match against known channels)
    if !channels.is_empty() {
        let mut cursor = 0usize;
        while let Some(rel) = output[cursor..].find('#') {
            let start = cursor + rel;
            let boundary_ok = start == 0
                || !output[..start]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_');
            let after = &output[start + 1..];
            let token_len = after
                .find(|c: char| !(c.is_alphanumeric() || matches!(c, '-' | '_')))
                .unwrap_or(after.len());
            let end = start + 1 + token_len;
            if boundary_ok && end > start + 1 && !in_code(start, end) {
                let candidate = &output[start + 1..end];
                if let Some((_, ch_id)) = channels
                    .iter()
                    .find(|(name, _)| name.trim_start_matches('#').eq_ignore_ascii_case(candidate))
                {
                    let rkey = ch_id.rsplit('/').next().unwrap_or(ch_id);
                    facets.push(TextFacet {
                        byte_start: start,
                        byte_end: end,
                        features: vec![FacetFeature::Channel {
                            channel_id: rkey.to_string(),
                        }],
                    });
                }
            }
            cursor = end.max(start + 1);
        }
    }

    // 4. :shortcode: custom Bluemoji tokens (case-insensitive match against known emojis)
    if !custom_emojis.is_empty() {
        let mut cursor = 0usize;
        while let Some(rel) = output[cursor..].find(':') {
            let start = cursor + rel;
            let after = &output[start + 1..];
            let Some(close_rel) = after.find(':') else {
                break;
            };
            let candidate = &after[..close_rel];
            let end = start + 1 + close_rel + 1;
            let valid_name = (1..=32).contains(&candidate.len())
                && candidate
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'));
            if valid_name && !in_code(start, end) {
                if let Some((name, uri, cid)) = custom_emojis
                    .iter()
                    .find(|(n, _, _)| n.trim_matches(':').eq_ignore_ascii_case(candidate))
                {
                    facets.push(TextFacet {
                        byte_start: start,
                        byte_end: end,
                        features: vec![FacetFeature::CustomEmoji {
                            uri: (*uri).to_string(),
                            cid: cid.map(str::to_string),
                            name: Some((*name).trim_matches(':').to_string()),
                            image_url: None,
                        }],
                    });
                    cursor = end;
                    continue;
                }
            }
            // Advance past the opening colon so overlapping `:foo:bar:` still finds `:bar:`.
            cursor = start + 1;
        }
    }

    facets.retain(|f| {
        f.byte_start < f.byte_end
            && f.byte_end <= output.len()
            && output.is_char_boundary(f.byte_start)
            && output.is_char_boundary(f.byte_end)
            && !f.features.is_empty()
    });
    facets.sort_by_key(|f| (f.byte_start, f.byte_end));

    (output, facets)
}

/// Serialize outbound facets into official `social.colibri.beta.richtext.facet` JSON records.
pub fn facets_to_colibri_json(facets: &[TextFacet]) -> Vec<Value> {
    facets
        .iter()
        .filter_map(|facet| {
            let features: Vec<Value> = facet
                .features
                .iter()
                .map(|feat| match feat {
                    FacetFeature::Link { uri } => json!({
                        "$type": "social.colibri.beta.richtext.facet#link",
                        "uri": uri,
                    }),
                    FacetFeature::Mention { did } => json!({
                        "$type": "social.colibri.beta.richtext.facet#mention",
                        "did": did,
                    }),
                    FacetFeature::Channel { channel_id } => {
                        let rkey = channel_id.rsplit('/').next().unwrap_or(channel_id);
                        json!({
                            "$type": "social.colibri.beta.richtext.facet#channel",
                            "channel": rkey,
                        })
                    }
                    FacetFeature::Role { role_id } => json!({
                        "$type": "social.colibri.beta.richtext.facet#role",
                        "role": role_id,
                    }),
                    FacetFeature::CustomEmoji { uri, cid, .. } => {
                        let mut obj = json!({
                            "$type": "social.colibri.beta.richtext.facet#customEmoji",
                            "uri": uri,
                        });
                        if let Some(c) = cid.as_deref().filter(|s| !s.is_empty()) {
                            obj["cid"] = Value::String(c.to_string());
                        }
                        obj
                    }
                    FacetFeature::Bold => json!({
                        "$type": "social.colibri.beta.richtext.facet#bold",
                    }),
                    FacetFeature::Italic => json!({
                        "$type": "social.colibri.beta.richtext.facet#italic",
                    }),
                    FacetFeature::Underline => json!({
                        "$type": "social.colibri.beta.richtext.facet#underline",
                    }),
                    FacetFeature::Strikethrough => json!({
                        "$type": "social.colibri.beta.richtext.facet#strikethrough",
                    }),
                    FacetFeature::Code => json!({
                        "$type": "social.colibri.beta.richtext.facet#code",
                    }),
                    FacetFeature::CodeBlock { lang } => {
                        if let Some(l) = lang.as_deref().filter(|s| !s.is_empty()) {
                            json!({
                                "$type": "social.colibri.beta.richtext.facet#codeblock",
                                "lang": l,
                            })
                        } else {
                            json!({
                                "$type": "social.colibri.beta.richtext.facet#codeblock",
                            })
                        }
                    }
                    FacetFeature::Spoiler => json!({
                        "$type": "social.colibri.beta.richtext.facet#spoiler",
                    }),
                    FacetFeature::Heading { level } => json!({
                        "$type": "social.colibri.beta.richtext.facet#heading",
                        "level": (*level).clamp(1, 3),
                    }),
                    FacetFeature::List { ordered } => json!({
                        "$type": "social.colibri.beta.richtext.facet#list",
                        "ordered": *ordered,
                    }),
                    FacetFeature::Subtext => json!({
                        "$type": "social.colibri.beta.richtext.facet#subtext",
                    }),
                    FacetFeature::Time { datetime } => json!({
                        "$type": "social.colibri.beta.richtext.facet#time",
                        "datetime": datetime,
                    }),
                })
                .collect();
            if features.is_empty() {
                None
            } else {
                Some(json!({
                    "$type": "social.colibri.beta.richtext.facet",
                    "index": {
                        "$type": "social.colibri.beta.richtext.facet#byteSlice",
                        "byteStart": facet.byte_start,
                        "byteEnd": facet.byte_end,
                    },
                    "features": features,
                }))
            }
        })
        .collect()
}

/// Parse `#rrggbb` / `rrggbb` hex strings into packed `0xRRGGBB`.
pub fn parse_hex_color(hex: &str) -> Option<u32> {
    let trimmed = hex.trim().trim_start_matches('#');
    if trimmed.len() == 6 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        u32::from_str_radix(trimmed, 16).ok()
    } else {
        None
    }
}
