//! Pure-Rust, fail-open YouTube JSON, Multipart & SSR HTML ad pruner (zero Win32 dependencies).
//!
//! Coverage (zero browser extension required):
//! 1. YouTube JSON & Multipart API responses:
//!    - `/youtubei/v1/player` (initial / refresh player responses)
//!    - `/youtubei/v1/get_watch` (Desktop SPA combined `[playerResponse, watchNextResponse]` — JSON & `multipart/mixed`)
//!    - `/youtubei/v1/player/ad_break` & `/youtubei/v1/ad_break` (mid-roll / dynamic ad breaks)
//!    - `/youtubei/v1/next` (watch-next companion & sidebar ad slots)
//!    - `/youtubei/v1/browse` (homepage masthead & in-feed sponsored cards)
//!    - `/youtubei/v1/search` (search promoted/sponsored results)
//!    - `/youtubei/v1/reel/reel_item_watch` & `/youtubei/v1/reel/reel_watch_sequence` (Shorts ads)
//! 2. YouTube SSR HTML responses (`/watch`, `/`, `/results`, `/shorts/...`):
//!    - Prunes BOTH `ytInitialPlayerResponse = { ... }` AND `ytInitialData = { ... }` in a single pass
//!    - HTML-script-escapes `<`, `>`, `&`, U+2028, U+2029 so spliced JSON can never break `<script>` tags
//! 3. Pure-ad/telemetry subpaths short-circuited with `204 No Content`.
//!
//! Security & playback safety invariants:
//! - NEVER modifies `po_token`, `streamingData`, `signatureCipher`, `serverAbrStreamingUrl`,
//!   `playabilityStatus`, `videoDetails`, `captions`, `storyboards`, `microformat`, or `liveChatRenderer`.
//! - 100% fail-open: any malformed JSON, oversized payload, unsupported encoding,
//!   or unexpected shape returns `None` so callers forward the original bytes untouched.

use std::io::Read;

use flate2::read::{DeflateDecoder, GzDecoder};
use serde_json::Value;

/// Maximum decompressed body size we will inspect in memory (24 MiB safety cap).
pub const MAX_INSPECT_BODY_BYTES: usize = 24 * 1024 * 1024;

/// Max recursion depth & node visits for bounded JSON tree traversal (DoS protection).
const MAX_PRUNE_DEPTH: usize = 24;
const MAX_PRUNE_NODES: usize = 60_000;

/// Strictly allowlisted YouTube hosts eligible for selective HTTPS filtering.
/// NEVER includes `googlevideo.com` (video CDN), banks, wallets, auth, or any other domain!
pub const SELECTIVE_YOUTUBE_MITM_HOSTS: &[&str] = &[
    "www.youtube.com",
    "m.youtube.com",
    "music.youtube.com",
    "youtubei.googleapis.com",
];

/// Exact player ad-scheduling JSON keys stripped from player / get_watch / ad_break responses.
pub const YOUTUBE_AD_JSON_KEYS: &[&str] = &[
    "adPlacements",
    "adSlots",
    "playerAds",
    "adBreakHeartbeatParams",
    "adBreakParams",
];

/// Verified feed / sidebar / companion / masthead / search ad renderer keys stripped from
/// `ytInitialData`, `watchNextResponse`, `/next`, `/browse`, `/search`, and Shorts payloads.
pub const YOUTUBE_FEED_AD_WRAPPER_KEYS: &[&str] = &[
    "adSlotRenderer",
    "promotedSparklesWebRenderer",
    "promotedSparklesTextSearchRenderer",
    "promotedVideoRenderer",
    "compactPromotedVideoRenderer",
    "displayAdRenderer",
    "actionCompanionAdRenderer",
    "inFeedAdLayoutRenderer",
    "bannerPromoRenderer",
    "statementBannerRenderer",
    "primetimePromoRenderer",
    "searchPyvRenderer",
    "videoMastheadAdV3Renderer",
    "playerLegacyDesktopWatchAdsRenderer",
    "companionSlots",
    "brandVideoSingletonRenderer",
    "instreamVideoAdRenderer",
    "linearAdSequenceRenderer",
];

/// Anti-adblock modal keys stripped ONLY from `auxiliaryUi.messageRenderers`.
const YOUTUBE_ENFORCEMENT_KEYS: &[&str] = &[
    "bkaEnforcementMessageViewModel",
    "enforcementMessageViewModel",
];

/// Subtrees that the recursive pruner MUST NEVER enter or mutate.
const PROTECTED_SUBTREES: &[&str] = &[
    "streamingData",
    "videoDetails",
    "microformat",
    "playabilityStatus",
    "captions",
    "storyboards",
    "po_token",
    "serverAbrStreamingUrl",
    "liveChatRenderer",
];

/// Returns `true` ONLY for the 4 exact allowlisted YouTube API/page hosts.
pub fn is_youtube_mitm_host(host: &str) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    SELECTIVE_YOUTUBE_MITM_HOSTS.contains(&h.as_str())
}

/// Returns `true` if the path on a YouTube host is a known pure-ad/telemetry endpoint
/// safe to short-circuit with `204 No Content` without breaking video playback.
pub fn is_youtube_ad_subpath(path_and_query: &str) -> bool {
    let p = path_and_query.to_ascii_lowercase();
    p.starts_with("/pagead/")
        || p.starts_with("/api/stats/ads")
        || p.starts_with("/ptracking")
        || p.starts_with("/get_midroll_info")
        || p.starts_with("/pcs/activeview")
}

/// Returns `true` for YouTube InnerTube JSON / multipart API endpoints that deliver
/// pre-roll/mid-roll ad schedules or feed/companion/sidebar ad slots.
pub fn is_youtube_prunable_json_path(path_and_query: &str) -> bool {
    let path = path_and_query
        .split('?')
        .next()
        .unwrap_or(path_and_query)
        .to_ascii_lowercase();
    matches!(
        path.as_str(),
        "/youtubei/v1/player"
            | "/youtubei/v1/get_watch"
            | "/youtubei/v1/player/ad_break"
            | "/youtubei/v1/ad_break"
            | "/youtubei/v1/next"
            | "/youtubei/v1/browse"
            | "/youtubei/v1/search"
            | "/youtubei/v1/reel/reel_item_watch"
            | "/youtubei/v1/reel/reel_watch_sequence"
    )
}

/// Backward-compatible alias for `is_youtube_prunable_json_path`.
pub fn is_youtube_player_json_path(path_and_query: &str) -> bool {
    is_youtube_prunable_json_path(path_and_query)
}

/// Returns `true` for YouTube SSR HTML pages carrying `ytInitialPlayerResponse` and/or `ytInitialData`.
pub fn is_youtube_prunable_html_path(path_and_query: &str) -> bool {
    let path = path_and_query
        .split('?')
        .next()
        .unwrap_or(path_and_query)
        .to_ascii_lowercase();
    path == "/watch"
        || path == "/"
        || path == "/results"
        || path == "/shorts"
        || path.starts_with("/shorts/")
}

/// Backward-compatible alias for `is_youtube_prunable_html_path`.
pub fn is_youtube_watch_html_path(path_and_query: &str) -> bool {
    is_youtube_prunable_html_path(path_and_query)
}

/// Strips unsupported encodings (`br`, `zstd`) from `Accept-Encoding` ONLY on targeted
/// YouTube API/HTML requests so upstream returns clean `gzip` or uncompressed body.
pub fn sanitize_accept_encoding_for_pruning(raw: &str) -> String {
    let kept: Vec<&str> = raw
        .split(',')
        .map(str::trim)
        .filter(|tok| {
            let enc = tok
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            matches!(enc.as_str(), "gzip" | "deflate" | "identity")
        })
        .collect();
    if kept.is_empty() {
        "gzip".to_string()
    } else {
        kept.join(", ")
    }
}

/// Safely decompresses `gzip` / `deflate` / identity response bodies with a 24 MiB cap.
/// Returns `None` for unsupported encodings (e.g. `br`, `zstd`) or corrupt streams (fail-open).
pub fn decode_body_for_pruning(bytes: &[u8], content_encoding: Option<&str>) -> Option<Vec<u8>> {
    let enc = content_encoding
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();

    if enc.is_empty() || enc == "identity" {
        if bytes.len() > MAX_INSPECT_BODY_BYTES {
            return None;
        }
        return Some(bytes.to_vec());
    }

    if enc == "gzip" || enc == "x-gzip" {
        let mut decoder = GzDecoder::new(bytes).take((MAX_INSPECT_BODY_BYTES + 1) as u64);
        let mut out = Vec::new();
        decoder.read_to_end(&mut out).ok()?;
        if out.len() > MAX_INSPECT_BODY_BYTES {
            return None;
        }
        return Some(out);
    }

    if enc == "deflate" {
        let mut decoder = DeflateDecoder::new(bytes).take((MAX_INSPECT_BODY_BYTES + 1) as u64);
        let mut out = Vec::new();
        decoder.read_to_end(&mut out).ok()?;
        if out.len() > MAX_INSPECT_BODY_BYTES {
            return None;
        }
        return Some(out);
    }

    None
}

/// Outcome of pruning a YouTube API JSON/multipart or SSR HTML response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PruneResult {
    pub bytes: Vec<u8>,
    pub stripped_keys: usize,
}

fn is_protected_key(key: &str) -> bool {
    PROTECTED_SUBTREES.contains(&key)
}

fn is_ad_array_item(item: &Value) -> bool {
    let Some(obj) = item.as_object() else {
        return false;
    };

    for &ad_key in YOUTUBE_FEED_AD_WRAPPER_KEYS {
        if obj.contains_key(ad_key) {
            return true;
        }
    }

    // Home / Feed grid ad items: `{ "richItemRenderer": { "content": { "adSlotRenderer": ... } } }`
    if let Some(content) = obj
        .get("richItemRenderer")
        .and_then(Value::as_object)
        .and_then(|r| r.get("content"))
        .and_then(Value::as_object)
    {
        for &ad_key in YOUTUBE_FEED_AD_WRAPPER_KEYS {
            if content.contains_key(ad_key) {
                return true;
            }
        }
    }

    // Shorts injected ad sequence items: `{ "command": { "reelWatchEndpoint": { "adClientParams": ... } } }`
    if let Some(rwe) = obj
        .get("command")
        .and_then(Value::as_object)
        .and_then(|c| c.get("reelWatchEndpoint"))
        .and_then(Value::as_object)
    {
        if rwe.contains_key("adClientParams") {
            return true;
        }
    }

    // Watch page ad engagement panel (never touches comments / description / transcript / live chat!)
    if let Some(panel_id) = obj
        .get("engagementPanelSectionListRenderer")
        .and_then(Value::as_object)
        .and_then(|p| p.get("panelIdentifier"))
        .and_then(Value::as_str)
    {
        if panel_id == "engagement-panel-ads" {
            return true;
        }
    }

    false
}

fn strip_enforcement_in_object(obj: &mut serde_json::Map<String, Value>) -> usize {
    let mut removed = 0usize;
    if let Some(msg_renderers) = obj
        .get_mut("auxiliaryUi")
        .and_then(Value::as_object_mut)
        .and_then(|aux| aux.get_mut("messageRenderers"))
        .and_then(Value::as_object_mut)
    {
        for &ek in YOUTUBE_ENFORCEMENT_KEYS {
            if msg_renderers.remove(ek).is_some() {
                removed += 1;
            }
        }
    }
    removed
}

fn prune_value_recursive(val: &mut Value, depth: usize, visited: &mut usize) -> usize {
    if depth > MAX_PRUNE_DEPTH || *visited >= MAX_PRUNE_NODES {
        return 0;
    }
    *visited += 1;

    match val {
        Value::Object(map) => {
            let mut removed = 0usize;

            for &ad_key in YOUTUBE_AD_JSON_KEYS {
                if map.remove(ad_key).is_some() {
                    removed += 1;
                }
            }
            for &wrap_key in YOUTUBE_FEED_AD_WRAPPER_KEYS {
                if map.remove(wrap_key).is_some() {
                    removed += 1;
                }
            }
            removed += strip_enforcement_in_object(map);

            for (k, child) in map.iter_mut() {
                if is_protected_key(k) {
                    continue;
                }
                if child.is_object() || child.is_array() {
                    removed += prune_value_recursive(child, depth + 1, visited);
                }
            }
            removed
        }
        Value::Array(items) => {
            let mut removed = 0usize;
            let orig_len = items.len();
            items.retain(|item| !is_ad_array_item(item));
            removed += orig_len.saturating_sub(items.len());

            for item in items.iter_mut() {
                if *visited >= MAX_PRUNE_NODES {
                    break;
                }
                if item.is_object() || item.is_array() {
                    removed += prune_value_recursive(item, depth + 1, visited);
                }
            }
            removed
        }
        _ => 0,
    }
}

/// Parses a YouTube JSON API payload (object or array, e.g. `/player`, `/get_watch`, `/next`,
/// `/browse`, `/search`, `/player/ad_break`, `/reel/reel_item_watch`) and recursively strips ONLY
/// verified ad scheduling keys, feed/companion ad wrappers, and anti-adblock enforcement modals.
/// Returns `None` if parsing fails OR if zero ad keys were present (caller sends original bytes).
pub fn prune_youtube_player_json(json_bytes: &[u8]) -> Option<PruneResult> {
    if json_bytes.is_empty() || json_bytes.len() > MAX_INSPECT_BODY_BYTES {
        return None;
    }
    let mut val: Value = serde_json::from_slice(json_bytes).ok()?;
    if !val.is_object() && !val.is_array() {
        return None;
    }

    let mut visited = 0usize;
    let removed = prune_value_recursive(&mut val, 0, &mut visited);
    if removed == 0 {
        return None;
    }

    let out = serde_json::to_vec(&val).ok()?;
    Some(PruneResult {
        bytes: out,
        stripped_keys: removed,
    })
}

fn extract_multipart_boundary(content_type: &str) -> Option<String> {
    let ct_lower = content_type.to_ascii_lowercase();
    if !ct_lower.trim_start().starts_with("multipart/") {
        return None;
    }
    for param in content_type.split(';').skip(1) {
        let p = param.trim();
        if let Some((k, v)) = p.split_once('=') {
            if k.trim().eq_ignore_ascii_case("boundary") {
                let b = v.trim().trim_matches('"').trim();
                if !b.is_empty() && b.len() <= 128 {
                    return Some(b.to_string());
                }
            }
        }
    }
    None
}

fn find_bytes(haystack: &[u8], needle: &[u8], start: usize) -> Option<usize> {
    if needle.is_empty() || start >= haystack.len() || haystack.len() - start < needle.len() {
        return None;
    }
    haystack[start..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|pos| start + pos)
}

fn rewrite_part_headers_content_length(headers_bytes: &[u8], new_len: usize) -> Vec<u8> {
    let Ok(hdr_str) = std::str::from_utf8(headers_bytes) else {
        return headers_bytes.to_vec();
    };
    let line_sep = if hdr_str.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut changed = false;
    let lines: Vec<String> = hdr_str
        .split(line_sep)
        .map(|line| {
            if let Some((name, _)) = line.split_once(':') {
                if name.trim().eq_ignore_ascii_case("content-length") {
                    changed = true;
                    return format!("{name}: {new_len}");
                }
            }
            line.to_string()
        })
        .collect();
    if changed {
        lines.join(line_sep).into_bytes()
    } else {
        headers_bytes.to_vec()
    }
}

/// Prunes a `multipart/mixed; boundary=...` YouTube API body (used by some `/youtubei/v1/get_watch`
/// streaming responses) by pruning each JSON part and adjusting part `Content-Length` headers.
/// Fail-open: returns `None` if boundary is missing/malformed or if zero ad keys were stripped.
fn prune_youtube_multipart_body(body: &[u8], boundary: &str) -> Option<PruneResult> {
    if body.is_empty() || body.len() > MAX_INSPECT_BODY_BYTES {
        return None;
    }
    let delim = format!("--{boundary}").into_bytes();
    let mut positions = Vec::new();
    let mut search = 0usize;
    while let Some(pos) = find_bytes(body, &delim, search) {
        positions.push(pos);
        search = pos + delim.len();
    }
    if positions.len() < 2 {
        return None;
    }

    let mut out = Vec::with_capacity(body.len());
    let mut total_stripped = 0usize;
    // Copy preamble up to first boundary
    out.extend_from_slice(&body[..positions[0]]);

    for window in positions.windows(2) {
        let start = window[0];
        let next = window[1];
        let after_delim = start + delim.len();

        // Check closing marker `--`
        if body.get(after_delim..after_delim + 2) == Some(b"--") {
            out.extend_from_slice(&body[start..next]);
            continue;
        }

        // Skip CRLF or LF immediately after `--<boundary>`
        let header_start = if body.get(after_delim..after_delim + 2) == Some(b"\r\n") {
            after_delim + 2
        } else if body.get(after_delim) == Some(&b'\n') {
            after_delim + 1
        } else {
            out.extend_from_slice(&body[start..next]);
            continue;
        };

        let part_slice = &body[header_start..next];
        let (sep_pos, sep_len) = if let Some(p) = find_bytes(part_slice, b"\r\n\r\n", 0) {
            (p, 4)
        } else if let Some(p) = find_bytes(part_slice, b"\n\n", 0) {
            (p, 2)
        } else {
            out.extend_from_slice(&body[start..next]);
            continue;
        };

        let raw_part_headers = &part_slice[..sep_pos];
        let raw_part_body = &part_slice[sep_pos + sep_len..];

        // Preserve trailing CRLF/LF delimiter belonging to the next boundary
        let (json_slice, trailing_sep): (&[u8], &[u8]) = if raw_part_body.ends_with(b"\r\n") {
            (&raw_part_body[..raw_part_body.len() - 2], b"\r\n")
        } else if raw_part_body.ends_with(b"\n") {
            (&raw_part_body[..raw_part_body.len() - 1], b"\n")
        } else {
            (raw_part_body, b"")
        };

        let trimmed = json_slice
            .iter()
            .position(|b| !b.is_ascii_whitespace())
            .map(|i| &json_slice[i..])
            .unwrap_or(&[]);

        if (trimmed.starts_with(b"{") || trimmed.starts_with(b"["))
            && !trimmed.is_empty()
        {
            if let Some(pr) = prune_youtube_player_json(trimmed) {
                total_stripped += pr.stripped_keys;
                out.extend_from_slice(&body[start..header_start]);
                let rewritten_hdrs =
                    rewrite_part_headers_content_length(raw_part_headers, pr.bytes.len());
                out.extend_from_slice(&rewritten_hdrs);
                out.extend_from_slice(&part_slice[sep_pos..sep_pos + sep_len]);
                out.extend_from_slice(&pr.bytes);
                out.extend_from_slice(trailing_sep);
                continue;
            }
        }

        out.extend_from_slice(&body[start..next]);
    }

    // Copy final boundary + epilogue
    out.extend_from_slice(&body[*positions.last().unwrap()..]);

    if total_stripped == 0 {
        return None;
    }

    Some(PruneResult {
        bytes: out,
        stripped_keys: total_stripped,
    })
}

/// Entry point for pruning any YouTube InnerTube API response body (`application/json` or `multipart/mixed`).
pub fn prune_youtube_api_body(body: &[u8], content_type: Option<&str>) -> Option<PruneResult> {
    if let Some(ct) = content_type {
        if let Some(boundary) = extract_multipart_boundary(ct) {
            return prune_youtube_multipart_body(body, &boundary);
        }
    }
    prune_youtube_player_json(body)
}

/// Escapes `<`, `>`, `&`, U+2028, and U+2029 inside serialized JSON bytes so splicing
/// into `<script>var ytInitialData = ...;</script>` is 100% immune to `</script>` or `<!--` breaks.
fn escape_json_for_html_script(json_bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(json_bytes.len() + 64);
    let mut i = 0usize;
    while i < json_bytes.len() {
        let b = json_bytes[i];
        match b {
            b'<' => {
                out.extend_from_slice(br"\u003c");
                i += 1;
            }
            b'>' => {
                out.extend_from_slice(br"\u003e");
                i += 1;
            }
            b'&' => {
                out.extend_from_slice(br"\u0026");
                i += 1;
            }
            0xE2 if i + 2 < json_bytes.len() && json_bytes[i + 1] == 0x80 => {
                if json_bytes[i + 2] == 0xA8 {
                    out.extend_from_slice(br"\u2028");
                    i += 3;
                } else if json_bytes[i + 2] == 0xA9 {
                    out.extend_from_slice(br"\u2029");
                    i += 3;
                } else {
                    out.push(b);
                    i += 1;
                }
            }
            _ => {
                out.push(b);
                i += 1;
            }
        }
    }
    out
}

/// Finds the exact balanced `{ ... }` JSON object bounds starting at `open_brace_idx`,
/// respecting JSON string literals and backslash escapes.
fn find_balanced_json_object(bytes: &[u8], open_brace_idx: usize) -> Option<usize> {
    if bytes.get(open_brace_idx) != Some(&b'{') {
        return None;
    }
    let mut depth: usize = 0;
    let mut in_string = false;
    let mut escaped = false;

    for (offset, &b) in bytes[open_brace_idx..].iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(open_brace_idx + offset + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// Locates ALL balanced JSON object assignments for `marker` in HTML, supporting both
/// `var <marker> = { ... }` and `window["<marker>"] = { ... }` / `window['<marker>'] = { ... }`.
fn find_html_json_spans(html_bytes: &[u8], marker: &[u8]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut search_from = 0usize;

    while search_from < html_bytes.len() {
        let Some(rel) = html_bytes[search_from..]
            .windows(marker.len())
            .position(|w| w == marker)
        else {
            break;
        };
        let marker_end = search_from + rel + marker.len();
        search_from = marker_end;

        let mut idx = marker_end;
        // Optionally skip closing quote + bracket for `window["ytInitialData"] = {`
        if matches!(html_bytes.get(idx), Some(b'"' | b'\'')) {
            idx += 1;
            if html_bytes.get(idx) == Some(&b']') {
                idx += 1;
            }
        }
        while idx < html_bytes.len() && html_bytes[idx].is_ascii_whitespace() {
            idx += 1;
        }
        if html_bytes.get(idx) != Some(&b'=') {
            continue;
        }
        idx += 1;
        while idx < html_bytes.len() && html_bytes[idx].is_ascii_whitespace() {
            idx += 1;
        }
        if html_bytes.get(idx) != Some(&b'{') {
            continue;
        }

        if let Some(end_idx) = find_balanced_json_object(html_bytes, idx) {
            spans.push((idx, end_idx));
            search_from = end_idx;
        }
    }

    spans
}

/// Locates BOTH `ytInitialPlayerResponse = { ... }` AND `ytInitialData = { ... }` in YouTube
/// SSR HTML pages (`/watch`, `/`, `/results`, `/shorts/...`), prunes all ad keys & feed/sidebar
/// ad slots, HTML-script-escapes the clean JSON, and splices all modified blocks in a single pass.
/// Fail-open: returns `None` if markers are absent, malformed, or had 0 ad keys.
pub fn prune_youtube_watch_html(html_bytes: &[u8]) -> Option<PruneResult> {
    if html_bytes.is_empty() || html_bytes.len() > MAX_INSPECT_BODY_BYTES {
        return None;
    }

    let mut spans = find_html_json_spans(html_bytes, b"ytInitialPlayerResponse");
    spans.extend(find_html_json_spans(html_bytes, b"ytInitialData"));
    if spans.is_empty() {
        return None;
    }
    spans.sort_by_key(|&(s, _)| s);

    let mut replacements: Vec<(usize, usize, Vec<u8>)> = Vec::new();
    let mut total_stripped = 0usize;
    let mut last_end = 0usize;

    for (start, end) in spans {
        if start < last_end {
            continue;
        }
        last_end = end;
        let json_slice = &html_bytes[start..end];
        if let Some(pr) = prune_youtube_player_json(json_slice) {
            total_stripped += pr.stripped_keys;
            let safe_bytes = escape_json_for_html_script(&pr.bytes);
            replacements.push((start, end, safe_bytes));
        }
    }

    if total_stripped == 0 || replacements.is_empty() {
        return None;
    }

    let mut out = Vec::with_capacity(html_bytes.len());
    let mut cursor = 0usize;
    for (start, end, rep) in replacements {
        out.extend_from_slice(&html_bytes[cursor..start]);
        out.extend_from_slice(&rep);
        cursor = end;
    }
    out.extend_from_slice(&html_bytes[cursor..]);

    Some(PruneResult {
        bytes: out,
        stripped_keys: total_stripped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write;

    #[test]
    fn selective_mitm_host_allowlist_is_airtight() {
        assert!(is_youtube_mitm_host("www.youtube.com"));
        assert!(is_youtube_mitm_host("WWW.YOUTUBE.COM."));
        assert!(is_youtube_mitm_host("m.youtube.com"));
        assert!(is_youtube_mitm_host("music.youtube.com"));
        assert!(is_youtube_mitm_host("youtubei.googleapis.com"));

        // Must NEVER decrypt video streams, banks, wallets, auth, or general sites!
        assert!(!is_youtube_mitm_host("rr1---sn-a5mlrn7z.googlevideo.com"));
        assert!(!is_youtube_mitm_host("googlevideo.com"));
        assert!(!is_youtube_mitm_host("vietcombank.com.vn"));
        assert!(!is_youtube_mitm_host("accounts.google.com"));
        assert!(!is_youtube_mitm_host("github.com"));
        assert!(!is_youtube_mitm_host("fake-www.youtube.com.evil.com"));
    }

    #[test]
    fn prunable_paths_cover_spa_get_watch_next_browse_search_ad_break_and_ssr_pages() {
        for p in [
            "/youtubei/v1/player?prettyPrint=false",
            "/youtubei/v1/get_watch?prettyPrint=false",
            "/youtubei/v1/player/ad_break?prettyPrint=false",
            "/youtubei/v1/next?prettyPrint=false",
            "/youtubei/v1/browse?prettyPrint=false",
            "/youtubei/v1/search?prettyPrint=false",
            "/youtubei/v1/reel/reel_item_watch",
            "/youtubei/v1/reel/reel_watch_sequence",
        ] {
            assert!(is_youtube_prunable_json_path(p), "expected JSON prune for {p}");
        }
        assert!(!is_youtube_prunable_json_path("/youtubei/v1/log_event"));
        assert!(!is_youtube_prunable_json_path("/youtubei/v1/live_chat/get_live_chat"));

        for h in [
            "/watch?v=BLpYMTPi7UQ",
            "/",
            "/results?search_query=khoai",
            "/shorts/abc123",
        ] {
            assert!(is_youtube_prunable_html_path(h), "expected HTML prune for {h}");
        }
        assert!(!is_youtube_prunable_html_path("/s/desktop/1234/jsbin/desktop_polymer.js"));
    }

    #[test]
    fn prune_player_json_strips_exact_keys_and_preserves_playback_fields() {
        let input = serde_json::json!({
            "playabilityStatus": { "status": "OK" },
            "streamingData": {
                "serverAbrStreamingUrl": "https://rr1.googlevideo.com/videoplayback",
                "formats": [{ "signatureCipher": "s=abc&sp=sig" }]
            },
            "po_token": "preserved_token_123",
            "adPlacements": [{ "adPlacementRenderer": {} }],
            "adSlots": [{ "adSlotRenderer": {} }],
            "playerAds": [{ "playerLegacyDesktopWatchAdsRenderer": {} }],
            "adBreakHeartbeatParams": "hb_xyz"
        });
        let raw = serde_json::to_vec(&input).unwrap();
        let res = prune_youtube_player_json(&raw).expect("must strip 4 keys");
        assert_eq!(res.stripped_keys, 4);

        let parsed: Value = serde_json::from_slice(&res.bytes).unwrap();
        assert!(parsed.get("adPlacements").is_none());
        assert!(parsed.get("adSlots").is_none());
        assert!(parsed.get("playerAds").is_none());
        assert!(parsed.get("adBreakHeartbeatParams").is_none());
        assert_eq!(parsed["po_token"], "preserved_token_123");
        assert_eq!(
            parsed["streamingData"]["serverAbrStreamingUrl"],
            "https://rr1.googlevideo.com/videoplayback"
        );
        assert_eq!(
            parsed["streamingData"]["formats"][0]["signatureCipher"],
            "s=abc&sp=sig"
        );
    }

    #[test]
    fn prune_get_watch_array_strips_preroll_and_sidebar_companion_ads() {
        // Real 2026 Desktop SPA `/youtubei/v1/get_watch` response shape:
        // [ { playerResponse: { adPlacements, adSlots, playerAds, streamingData } },
        //   { watchNextResponse: { contents: { secondaryResults: [adSlotRenderer, realVideo] }, engagementPanels: [ads, comments] } } ]
        let input = serde_json::json!([
            {
                "responseContext": { "responseId": "abc" },
                "playerResponse": {
                    "playabilityStatus": { "status": "OK" },
                    "streamingData": { "formats": [{ "itag": 18 }] },
                    "adPlacements": [{ "adPlacementRenderer": { "adVideoId": "trhHA_939ds" } }],
                    "adSlots": [{ "adSlotRenderer": { "name": "Dubai" } }],
                    "playerAds": [{ "playerLegacyDesktopWatchAdsRenderer": {} }],
                    "adBreakHeartbeatParams": "hb_1"
                }
            },
            {
                "responseContext": { "responseId": "def" },
                "watchNextResponse": {
                    "contents": {
                        "twoColumnWatchNextResults": {
                            "secondaryResults": {
                                "secondaryResults": {
                                    "results": [
                                        { "adSlotRenderer": { "title": "Đến thăm Dubai" } },
                                        { "actionCompanionAdRenderer": { "cta": "Learn more" } },
                                        { "compactVideoRenderer": { "videoId": "REAL_VIDEO_1" } }
                                    ]
                                }
                            }
                        }
                    },
                    "engagementPanels": [
                        { "engagementPanelSectionListRenderer": { "panelIdentifier": "engagement-panel-ads" } },
                        { "engagementPanelSectionListRenderer": { "panelIdentifier": "engagement-panel-comments-section" } }
                    ]
                }
            }
        ]);

        let raw = serde_json::to_vec(&input).unwrap();
        let res = prune_youtube_api_body(&raw, Some("application/json; charset=UTF-8"))
            .expect("must prune get_watch array");
        assert!(res.stripped_keys >= 7, "stripped={}", res.stripped_keys);

        let parsed: Value = serde_json::from_slice(&res.bytes).unwrap();
        let pr = &parsed[0]["playerResponse"];
        assert!(pr.get("adPlacements").is_none());
        assert!(pr.get("adSlots").is_none());
        assert!(pr.get("playerAds").is_none());
        assert!(pr.get("adBreakHeartbeatParams").is_none());
        assert_eq!(pr["streamingData"]["formats"][0]["itag"], 18);

        let results = &parsed[1]["watchNextResponse"]["contents"]["twoColumnWatchNextResults"]
            ["secondaryResults"]["secondaryResults"]["results"];
        assert_eq!(results.as_array().unwrap().len(), 1);
        assert_eq!(results[0]["compactVideoRenderer"]["videoId"], "REAL_VIDEO_1");

        let panels = parsed[1]["watchNextResponse"]["engagementPanels"]
            .as_array()
            .unwrap();
        assert_eq!(panels.len(), 1);
        assert_eq!(
            panels[0]["engagementPanelSectionListRenderer"]["panelIdentifier"],
            "engagement-panel-comments-section"
        );
    }

    #[test]
    fn prune_get_watch_multipart_mixed_preserves_boundaries_and_updates_length() {
        let part1 = r#"{"playerResponse":{"streamingData":{"ok":true},"adPlacements":[1],"adSlots":[2]}}"#;
        let part2 = r#"{"watchNextResponse":{"items":[{"adSlotRenderer":{"id":"ad1"}},{"videoRenderer":{"id":"v1"}}]}}"#;
        let raw = format!(
            "--yt_bound\r\nContent-Type: application/json; charset=UTF-8\r\nContent-Length: {}\r\n\r\n{}\r\n--yt_bound\r\nContent-Type: application/json; charset=UTF-8\r\nContent-Length: {}\r\n\r\n{}\r\n--yt_bound--\r\n",
            part1.len(),
            part1,
            part2.len(),
            part2
        );
        let res = prune_youtube_api_body(
            raw.as_bytes(),
            Some("multipart/mixed; boundary=\"yt_bound\""),
        )
        .expect("must prune multipart/mixed");
        assert_eq!(res.stripped_keys, 3);
        let out_str = String::from_utf8(res.bytes).unwrap();
        assert!(!out_str.contains("adPlacements"));
        assert!(!out_str.contains("adSlots"));
        assert!(!out_str.contains("adSlotRenderer"));
        assert!(out_str.contains(r#""streamingData":{"ok":true}"#));
        assert!(out_str.contains(r#""videoRenderer":{"id":"v1"}"#));
        assert!(out_str.contains("--yt_bound--"));
    }

    #[test]
    fn prune_browse_and_shorts_strip_rich_item_and_reel_ads_only() {
        let input = serde_json::json!({
            "contents": [
                { "richItemRenderer": { "content": { "adSlotRenderer": { "x": 1 } } } },
                { "richItemRenderer": { "content": { "videoRenderer": { "videoId": "KEEP_ME" } } } }
            ],
            "entries": [
                { "command": { "reelWatchEndpoint": { "videoId": "AD_SHORT", "adClientParams": "xyz" } } },
                { "command": { "reelWatchEndpoint": { "videoId": "REAL_SHORT" } } }
            ],
            "auxiliaryUi": {
                "messageRenderers": {
                    "bkaEnforcementMessageViewModel": { "title": "Ad blockers violate ToS" }
                }
            }
        });
        let raw = serde_json::to_vec(&input).unwrap();
        let res = prune_youtube_player_json(&raw).expect("must prune browse/shorts/enforcement");
        assert_eq!(res.stripped_keys, 3);
        let parsed: Value = serde_json::from_slice(&res.bytes).unwrap();
        assert_eq!(parsed["contents"].as_array().unwrap().len(), 1);
        assert_eq!(
            parsed["contents"][0]["richItemRenderer"]["content"]["videoRenderer"]["videoId"],
            "KEEP_ME"
        );
        assert_eq!(parsed["entries"].as_array().unwrap().len(), 1);
        assert_eq!(
            parsed["entries"][0]["command"]["reelWatchEndpoint"]["videoId"],
            "REAL_SHORT"
        );
        assert!(parsed["auxiliaryUi"]["messageRenderers"]
            .get("bkaEnforcementMessageViewModel")
            .is_none());
    }

    #[test]
    fn prune_player_json_is_fail_open_on_malformed_or_clean_json() {
        assert!(prune_youtube_player_json(b"{not valid json").is_none());
        assert!(prune_youtube_player_json(br#"{"streamingData":{"ok":true}}"#).is_none());
    }

    #[test]
    fn prune_watch_html_splices_both_player_and_initial_data_and_escapes_script_tags() {
        let html = br#"<html><script>var ytInitialPlayerResponse = {"videoDetails":{"title":"Test </script> {brace} \"quoted\""},"streamingData":{"url":"https://gv"},"adPlacements":[1],"playerAds":[2]};</script><script>var ytInitialData = {"contents":[{"adSlotRenderer":{"name":"Dubai"}},{"videoRenderer":{"id":"v1"}}],"playerLegacyDesktopWatchAdsRenderer":{}};var other = 1;</script></html>"#;
        let res = prune_youtube_watch_html(html).expect("must prune both watch html blocks");
        assert_eq!(res.stripped_keys, 4);
        let s = String::from_utf8(res.bytes).unwrap();
        assert!(s.contains(r#""streamingData":{"url":"https://gv"}"#));
        // Must escape `</script>` inside video title so HTML parser cannot break!
        assert!(s.contains(r#"\u003c/script\u003e"#));
        assert!(!s.contains("adPlacements"));
        assert!(!s.contains("playerAds"));
        assert!(!s.contains("adSlotRenderer"));
        assert!(!s.contains("playerLegacyDesktopWatchAdsRenderer"));
        assert!(s.contains(r#""videoRenderer":{"id":"v1"}"#));
        assert!(s.ends_with(";var other = 1;</script></html>"));
    }

    #[test]
    fn gzip_decode_and_accept_encoding_sanitize() {
        assert_eq!(
            sanitize_accept_encoding_for_pruning("gzip, deflate, br, zstd"),
            "gzip, deflate"
        );
        assert_eq!(sanitize_accept_encoding_for_pruning("br, zstd"), "gzip");

        let mut enc = GzEncoder::new(Vec::new(), Compression::default());
        enc.write_all(br#"{"adSlots":[1],"ok":true}"#).unwrap();
        let gz = enc.finish().unwrap();
        let decoded = decode_body_for_pruning(&gz, Some("gzip")).unwrap();
        assert_eq!(decoded, br#"{"adSlots":[1],"ok":true}"#);
        assert!(decode_body_for_pruning(b"compressed", Some("br")).is_none());
    }
}
