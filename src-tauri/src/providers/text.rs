//! Text helpers shared by the provider adapters.
//!
//! Gmail hands over MIME parts and base64 bodies; Microsoft Graph hands over
//! JSON. Both must end up as the same stored shape: a decoded sender name, a
//! deterministic avatar tone, a short plain-text preview, and a body with no
//! provider HTML. Keeping those conversions here means a new adapter inherits
//! the same readable output instead of re-inventing it.

use std::borrow::Cow;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};

use ammonia::Builder;
use base64::Engine;

use crate::models::{MailLink, Unsubscribe};

/// Decodes RFC 2047 encoded words (`=?UTF-8?B?...?=`) used in raw headers.
pub(crate) fn decode_header(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    let mut rest = value;

    while let Some(start) = rest.find("=?") {
        result.push_str(&decode_entities(&rest[..start]));

        let after = &rest[start + 2..];
        let Some(end) = after.find("?=") else {
            result.push_str(&decode_entities(&rest[start..]));
            return result;
        };

        let token = &after[..end];
        let parts: Vec<&str> = token.splitn(3, '?').collect();
        let decoded = if parts.len() == 3 {
            decode_word(parts[0], parts[1], parts[2])
        } else {
            None
        };

        match decoded {
            Some(text) => {
                result.push_str(&text);

                // Whitespace between adjacent encoded words is not meaningful.
                let tail = &after[end + 2..];
                let trimmed = tail.trim_start();
                if !trimmed.starts_with("=?") {
                    result.push_str(&decode_entities(&tail[..tail.len() - trimmed.len()]));
                }
                rest = trimmed;
            }
            None => {
                let raw = &rest[start..start + 2 + end + 2];
                result.push_str(&decode_entities(raw));
                rest = &after[end + 2..];
            }
        }
    }

    result.push_str(&decode_entities(rest));
    result
}

fn decode_word(charset: &str, encoding: &str, text: &str) -> Option<String> {
    let bytes = match encoding.to_ascii_uppercase().as_str() {
        "B" => base64::engine::general_purpose::STANDARD
            .decode(text)
            .ok()?,
        "Q" => decode_quoted_printable(text)?,
        _ => return None,
    };

    Some(match charset.to_ascii_lowercase().as_str() {
        "iso-8859-1" | "latin1" | "windows-1252" => {
            bytes.iter().map(|byte| *byte as char).collect()
        }
        _ => String::from_utf8_lossy(&bytes).into_owned(),
    })
}

fn decode_quoted_printable(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    let mut result = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        match bytes[index] {
            b'_' => {
                result.push(b' ');
                index += 1;
            }
            b'=' if index + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok()?;
                result.push(u8::from_str_radix(hex, 16).ok()?);
                index += 3;
            }
            byte => {
                result.push(byte);
                index += 1;
            }
        }
    }

    Some(result)
}

/// Splits `Name <address>` into the two pieces the list renders.
pub(crate) fn parse_from(value: &str) -> (String, String) {
    let value = value.trim();

    if let (Some(start), Some(end)) = (value.rfind('<'), value.rfind('>')) {
        if end > start {
            let address = value[start + 1..end].trim().to_string();
            let name = value[..start].trim().trim_matches('"').trim().to_string();

            if !name.is_empty() {
                return (name, address);
            }
            return (pretty_local(&address), address);
        }
    }

    if value.contains('@') {
        return (pretty_local(value), value.to_string());
    }

    if value.is_empty() {
        return ("Unknown sender".into(), String::new());
    }

    (value.to_string(), String::new())
}

fn pretty_local(value: &str) -> String {
    let local = value.split('@').next().unwrap_or(value);
    let mut words = Vec::new();

    for part in local.split(['.', '_', '-']) {
        if part.is_empty() {
            continue;
        }

        let mut characters = part.chars();
        if let Some(first) = characters.next() {
            words.push(format!("{}{}", first.to_uppercase(), characters.as_str()));
        }
    }

    if words.is_empty() {
        value.to_string()
    } else {
        words.join(" ")
    }
}

pub(crate) fn initials(name: &str, address: &str) -> String {
    let letters: Vec<char> = name
        .split_whitespace()
        .filter_map(|word| word.chars().find(|character| character.is_alphanumeric()))
        .take(2)
        .collect();

    if letters.is_empty() {
        return address
            .chars()
            .find(|character| character.is_alphanumeric())
            .map(|character| character.to_uppercase().to_string())
            .unwrap_or_else(|| "?".into());
    }

    letters.into_iter().collect::<String>().to_uppercase()
}

pub(crate) fn tone(address: &str) -> String {
    const TONES: [&str; 5] = ["rose", "blue", "lilac", "peach", "brand"];

    let mut hasher = DefaultHasher::new();
    address.to_ascii_lowercase().hash(&mut hasher);
    TONES[(hasher.finish() as usize) % TONES.len()].to_string()
}

pub(crate) fn preview(snippet: &str) -> String {
    let text = decode_entities(snippet)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    truncate(&text, 180)
}

fn truncate(value: &str, limit: usize) -> String {
    if value.chars().count() <= limit {
        return value.to_string();
    }

    let mut result: String = value.chars().take(limit.saturating_sub(1)).collect();
    result.push('…');
    result
}

pub(crate) fn html_to_text(html: &str) -> String {
    let html = strip_element(html, "style");
    let html = strip_element(&html, "script");

    let mut text = String::with_capacity(html.len());
    let mut characters = html.chars().peekable();

    while let Some(character) = characters.next() {
        match character {
            '<' => {
                let mut tag = String::new();
                let mut quote: Option<char> = None;

                // A `>` inside a quoted attribute value does not close the tag.
                // Marketing HTML often puts selectors or URLs in `style`, so
                // stopping at the first `>` would leak the rest as text.
                for next in characters.by_ref() {
                    match (quote, next) {
                        (Some(open), current) if current == open => {
                            quote = None;
                            tag.push(current);
                        }
                        (Some(_), _) => tag.push(next),
                        (None, '"') | (None, '\'') => {
                            quote = Some(next);
                            tag.push(next);
                        }
                        (None, '>') => break,
                        _ => tag.push(next),
                    }
                }

                let tag = tag.trim().to_ascii_lowercase();
                let breaks = tag.starts_with("br")
                    || tag.starts_with("hr")
                    || tag.starts_with("/p")
                    || tag.starts_with("/div")
                    || tag.starts_with("/tr")
                    || tag.starts_with("/td")
                    || tag.starts_with("/th")
                    || tag.starts_with("/li")
                    || tag.starts_with("/h1")
                    || tag.starts_with("/h2")
                    || tag.starts_with("/h3")
                    || tag.starts_with("/h4")
                    || tag.starts_with("/h5")
                    || tag.starts_with("/h6")
                    || tag.starts_with("/blockquote")
                    || tag.starts_with("/pre")
                    || tag.starts_with("p")
                    || tag.starts_with("div")
                    || tag.starts_with("tr");

                if breaks {
                    text.push('\n');
                }
            }
            '&' => {
                let mut entity = String::new();
                while let Some(&next) = characters.peek() {
                    if next == ';' || entity.len() >= 10 {
                        break;
                    }
                    entity.push(next);
                    characters.next();
                }

                if characters.peek() == Some(&';') {
                    characters.next();
                    text.push_str(&decode_entity(&entity));
                } else {
                    // A bare `&` in prose is not an entity; keep it and the
                    // characters that were tentatively read after it.
                    text.push('&');
                    text.push_str(&entity);
                }
            }
            _ => text.push(character),
        }
    }

    normalize_text(&text)
}

/// True when a MIME part that claimed to be plain text is really an HTML
/// document. Some senders put the whole HTML source in the `text/plain` part;
/// trusting that label is what made the reading pane show tags as text.
pub(crate) fn looks_like_html(value: &str) -> bool {
    if html_markers(value) {
        return true;
    }

    // A sender may also escape the markup (`&lt;table&gt;`), which is still
    // an HTML body rather than prose.
    let decoded = decode_entities(value);
    decoded != value && html_markers(&decoded)
}

fn html_markers(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();

    if lower.contains("<!doctype") || lower.contains("<html") || lower.contains("<body") {
        return true;
    }

    // A few known element starts are enough to tell markup from prose that
    // happens to contain a stray `<`.
    let mut tags = 0;
    for needle in [
        "<p", "<div", "<table", "<tr", "<td", "<th", "<br", "<a ", "<span", "<style", "<img",
        "<ul", "<ol", "<li",
    ] {
        tags += lower.matches(needle).count();
    }

    tags >= 2
}

/// Sanitizes provider HTML before it is stored and shown.
///
/// The reading pane may render this markup, so scripts, event handlers, forms,
/// embedded frames, and remote CSS are removed. Layout tags and inline styles
/// survive because transactional mail depends on them; CSS declarations that
/// can fetch remote resources or escape the message box are dropped.
pub(crate) fn sanitize_html(html: &str) -> String {
    if html.trim().is_empty() {
        return String::new();
    }

    let schemes: HashSet<&str> = ["http", "https", "mailto"].into_iter().collect();
    let mut builder = Builder::default();

    builder
        .add_tags(&["font", "tfoot"])
        .add_generic_attributes(&[
            "style",
            "align",
            "valign",
            "width",
            "height",
            "bgcolor",
            "color",
            "face",
            "size",
            "border",
            "cellpadding",
            "cellspacing",
            "colspan",
            "rowspan",
            "dir",
        ])
        .url_schemes(schemes)
        .link_rel(Some("noopener noreferrer"))
        .attribute_filter(|_element, attribute, value| {
            if attribute == "style" {
                return sanitize_style(value).map(Cow::Owned);
            }

            Some(Cow::Borrowed(value))
        });

    builder.clean(html).to_string()
}

/// Keeps presentational CSS but removes declarations that can load a remote
/// resource, run legacy script expressions, or move content over the app.
fn sanitize_style(value: &str) -> Option<String> {
    let mut kept = Vec::new();

    for declaration in value.split(';') {
        let declaration = declaration.trim();
        if declaration.is_empty() {
            continue;
        }

        let lower = declaration.to_ascii_lowercase();
        let property = lower.split(':').next().unwrap_or("").trim();

        if matches!(
            property,
            "position" | "z-index" | "behavior" | "-moz-binding"
        ) {
            continue;
        }

        if lower.contains("url(")
            || lower.contains("expression(")
            || lower.contains("javascript:")
            || lower.contains("@import")
        {
            continue;
        }

        kept.push(declaration);
    }

    if kept.is_empty() {
        None
    } else {
        Some(kept.join("; "))
    }
}

fn strip_element(html: &str, name: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let open = format!("<{name}");
    let close = format!("</{name}");
    let mut result = String::with_capacity(html.len());
    let mut cursor = 0;

    while let Some(offset) = lower[cursor..].find(&open) {
        let start = cursor + offset;
        result.push_str(&html[cursor..start]);

        let Some(offset) = lower[start..].find(&close) else {
            cursor = html.len();
            break;
        };
        let end = start + offset;
        cursor = lower[end..]
            .find('>')
            .map(|offset| end + offset + 1)
            .unwrap_or(html.len());
    }

    result.push_str(&html[cursor..]);
    result
}

pub(crate) fn normalize_text(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut result = String::with_capacity(text.len());
    let mut blanks = 0;

    for line in text.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            blanks += 1;
            if blanks > 1 {
                continue;
            }
        } else {
            blanks = 0;
        }

        result.push_str(line);
        result.push('\n');
    }

    result.trim().to_string()
}

pub(crate) fn decode_entities(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    let mut characters = value.chars().peekable();

    while let Some(character) = characters.next() {
        if character != '&' {
            result.push(character);
            continue;
        }

        let mut entity = String::new();
        while let Some(&next) = characters.peek() {
            if next == ';' || entity.len() >= 10 {
                break;
            }
            entity.push(next);
            characters.next();
        }

        if characters.peek() == Some(&';') {
            characters.next();
            result.push_str(&decode_entity(&entity));
        } else {
            result.push('&');
            result.push_str(&entity);
        }
    }

    result
}

fn decode_entity(entity: &str) -> String {
    match entity {
        "amp" => "&".into(),
        "lt" => "<".into(),
        "gt" => ">".into(),
        "quot" => "\"".into(),
        "apos" | "#39" => "'".into(),
        "nbsp" => " ".into(),
        "hellip" => "…".into(),
        "mdash" => "—".into(),
        "ndash" => "–".into(),
        "rsquo" => "’".into(),
        "lsquo" => "‘".into(),
        "ldquo" => "“".into(),
        "rdquo" => "”".into(),
        other => {
            let code = other
                .strip_prefix("#x")
                .or_else(|| other.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| {
                    other
                        .strip_prefix('#')
                        .and_then(|digits| digits.parse::<u32>().ok())
                });

            match code.and_then(char::from_u32) {
                Some(character) => character.to_string(),
                None => format!("&{other};"),
            }
        }
    }
}

/// The clickable parts of one message's HTML.
pub(crate) struct HtmlLinks {
    /// Buttons and action links, in the order the message shows them.
    pub links: Vec<MailLink>,
    /// The message's own unsubscribe link, when it has no `List-Unsubscribe`.
    pub unsubscribe: Option<Unsubscribe>,
}

/// Extracts the anchors a person would expect to click.
///
/// Bodies are stored as text, so without this an unsubscribe button or a "view
/// in browser" link would arrive as a dead word. Only anchors that look like
/// buttons, or whose label names a known action, are kept: a footer full of
/// inline links stays in the text where it belongs.
pub(crate) fn html_links(html: &str) -> HtmlLinks {
    // Scripts and styles can contain markup-shaped strings; they are never part
    // of what the person sees, so they must not produce buttons either.
    let html = strip_element(html, "style");
    let html = strip_element(&html, "script");

    let mut links: Vec<MailLink> = Vec::new();
    let mut unsubscribe = None;
    let lower = html.to_ascii_lowercase();
    let mut cursor = 0;

    while let Some(offset) = lower[cursor..].find("<a") {
        let start = cursor + offset;
        let after = start + 2;

        // `<article>` and `<abbr>` also begin with `<a`.
        let boundary = lower[after..].chars().next();
        let is_anchor = matches!(boundary, Some(character) if character == '>' || character == '/' || character.is_whitespace());
        if !is_anchor {
            cursor = after;
            continue;
        }

        let Some(open_end) = tag_end(&html, after) else {
            break;
        };
        let tag = &html[after..open_end];

        // An anchor without its closing tag must not hide the rest of the body.
        let Some(close_offset) = lower[open_end..].find("</a") else {
            cursor = open_end + 1;
            continue;
        };
        let close = open_end + close_offset;
        let inner = &html[open_end + 1..close];

        // Move past this anchor whatever it turns out to be.
        cursor = lower[close..]
            .find('>')
            .map(|offset| close + offset + 1)
            .unwrap_or(html.len());

        let href = attribute(tag, "href").unwrap_or_default();
        let label = anchor_label(inner);

        if !is_web_url(&href) || label.is_empty() {
            continue;
        }

        // The reading pane has one dedicated unsubscribe control, so the same
        // link must not also appear among the buttons.
        if unsubscribe.is_none() && is_unsubscribe_label(&label) {
            unsubscribe = Some(Unsubscribe {
                method: "browser".into(),
                target: href,
            });
            continue;
        }

        let button = looks_like_button(tag, inner) || is_action_label(&label);
        if !button || links.len() >= 10 {
            continue;
        }

        let link = MailLink {
            label: truncate(&label, 60),
            url: href,
            button,
        };

        if !links
            .iter()
            .any(|existing| existing.url == link.url && existing.label == link.label)
        {
            links.push(link);
        }
    }

    HtmlLinks { links, unsubscribe }
}

/// Reads a `List-Unsubscribe` header value (RFC 2369 / RFC 8058).
///
/// The value lists one or more `<url>` targets. HTTPS wins because it can be
/// unsubscribed from without leaving the app; a `mailto:` target is the
/// fallback the composer answers with.
pub(crate) fn parse_unsubscribe(value: &str, one_click: bool) -> Option<Unsubscribe> {
    let mut web = None;
    let mut mail = None;

    for target in unsubscribe_targets(value) {
        let lower = target.to_ascii_lowercase();

        if (lower.starts_with("https://") || lower.starts_with("http://")) && web.is_none() {
            web = Some(target);
        } else if lower.starts_with("mailto:") && mail.is_none() {
            let address = target[7..].split('?').next().unwrap_or("").trim();
            if address.contains('@') {
                mail = Some(address.to_string());
            }
        }
    }

    if let Some(target) = web {
        // RFC 8058 requires HTTPS, so a plain-http target can only be a page.
        let method = if one_click && target.to_ascii_lowercase().starts_with("https://") {
            "one-click"
        } else {
            "browser"
        };

        return Some(Unsubscribe {
            method: method.into(),
            target,
        });
    }

    mail.map(|target| Unsubscribe {
        method: "mailto".into(),
        target,
    })
}

/// Splits `<https://a>, <mailto:b?subject=x>` into its bare targets.
fn unsubscribe_targets(value: &str) -> Vec<String> {
    let mut targets = Vec::new();
    let mut rest = value;

    while let Some(start) = rest.find('<') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('>') else {
            break;
        };

        let target = after[..end].trim();
        if !target.is_empty() {
            targets.push(target.to_string());
        }
        rest = &after[end + 1..];
    }

    if targets.is_empty() {
        targets.extend(
            value
                .split(',')
                .map(|part| part.trim().to_string())
                .filter(|part| !part.is_empty()),
        );
    }

    targets
}

/// Finds the `>` that closes a tag, ignoring one inside a quoted attribute.
fn tag_end(html: &str, from: usize) -> Option<usize> {
    let mut quote: Option<char> = None;

    for (offset, character) in html[from..].char_indices() {
        match (quote, character) {
            (Some(open), current) if current == open => quote = None,
            (Some(_), _) => {}
            (None, '"') | (None, '\'') => quote = Some(character),
            (None, '>') => return Some(from + offset),
            _ => {}
        }
    }

    None
}

/// Reads one attribute out of a tag body (the text after `<a`).
fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut cursor = 0;

    while let Some(offset) = lower[cursor..].find(name) {
        let start = cursor + offset;

        // Only a whole attribute name counts: not `data-href` or `hrefx`.
        let before = lower[..start].chars().next_back();
        let after = lower[start + name.len()..].chars().next();
        let whole = before.is_none_or(|character| character.is_whitespace())
            && after.is_none_or(|character| character == '=' || character.is_whitespace());

        if !whole {
            cursor = start + name.len();
            continue;
        }

        let rest = tag[start + name.len()..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else {
            cursor = start + name.len();
            continue;
        };
        let rest = rest.trim_start();

        let value = match rest.chars().next() {
            Some(quote @ ('"' | '\'')) => rest[1..].split(quote).next().unwrap_or(""),
            _ => rest
                .split([' ', '>', '\t', '\n', '\r'])
                .next()
                .unwrap_or(""),
        };

        return Some(decode_entities(value.trim()).trim().to_string());
    }

    None
}

/// The visible text of an anchor, or its image's alt text.
fn anchor_label(inner: &str) -> String {
    let text = html_to_text(inner);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");

    if !text.is_empty() {
        return text;
    }

    let lower = inner.to_ascii_lowercase();
    let Some(offset) = lower.find("<img") else {
        return String::new();
    };
    let tag = &inner[offset + 4..];
    let end = tag.find('>').unwrap_or(tag.len());

    attribute(&tag[..end], "alt")
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn is_web_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();

    (lower.starts_with("https://") || lower.starts_with("http://")) && lower.len() > 8
}

fn looks_like_button(tag: &str, inner: &str) -> bool {
    let class = attribute(tag, "class")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let role = attribute(tag, "role")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let style = attribute(tag, "style")
        .unwrap_or_default()
        .to_ascii_lowercase();

    role == "button"
        || class.contains("button")
        || class.contains("btn")
        || class.contains("cta")
        || style.contains("background-color")
        || style.contains("background:")
        || inner.to_ascii_lowercase().contains("<img")
}

/// Labels that promise an action even when the markup is only a link.
const ACTION_LABELS: [&str; 12] = [
    "unsubscribe",
    "view in browser",
    "view online",
    "view this email in your browser",
    "manage preferences",
    "update preferences",
    "email preferences",
    "manage subscription",
    "opt out",
    "confirm email",
    "verify email",
    "reset password",
];

fn normalized_label(label: &str) -> String {
    label
        .trim()
        .trim_matches(|character: char| !character.is_alphanumeric() && character != ' ')
        .to_ascii_lowercase()
}

fn is_action_label(label: &str) -> bool {
    let label = normalized_label(label);

    ACTION_LABELS
        .iter()
        .any(|action| label == *action || label.starts_with(action))
}

fn is_unsubscribe_label(label: &str) -> bool {
    let label = normalized_label(label);

    label.contains("unsubscribe") || label.contains("opt out") || label.contains("opt-out")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_rfc2047_headers() {
        assert_eq!(decode_header("=?UTF-8?B?2KfZhNiz2YTYp9mF?="), "السلام");
        assert_eq!(decode_header("Plain subject"), "Plain subject");
    }

    #[test]
    fn html_becomes_readable_text() {
        let text = html_to_text("<p>Hello &amp; welcome</p><p>Line two</p>");

        assert!(text.contains("Hello & welcome"));
        assert!(text.contains("Line two"));
        assert!(!text.contains('<'));

        // A literal ampersand followed by words must not gain a semicolon.
        assert_eq!(
            html_to_text("<p>CLEANLINESS & HOUSEKEEPING</p>"),
            "CLEANLINESS & HOUSEKEEPING"
        );
    }

    #[test]
    fn recognizes_html_hidden_in_a_plain_part() {
        assert!(looks_like_html(
            "<!DOCTYPE html><html><body><table><tr><td>Notice</td></tr></table></body></html>"
        ));
        assert!(looks_like_html("<p>Hello</p><p>Again</p>"));
        assert!(looks_like_html(
            "&lt;table&gt;&lt;tr&gt;&lt;td&gt;Notice&lt;/td&gt;&lt;/tr&gt;&lt;/table&gt;"
        ));
        assert!(!looks_like_html("Meet me at 5 < 6 and bring a pen."));
    }

    #[test]
    fn sanitized_html_keeps_layout_and_drops_danger() {
        let html = sanitize_html(
            r#"<html><head><style>body { background: red }</style></head><body>
               <table border="0" cellpadding="4" cellspacing="0" width="600">
                 <tr><td style="background:#e7f4f9; padding:10px">Notice</td></tr>
               </table>
               <script>alert(1)</script>
               <a href="javascript:alert(1)" onclick="alert(1)">Bad</a>
               <a href="https://example.com/ok">Good</a>
               <div style="position:fixed; z-index:99; background:url(https://tracker.test/x)">x</div>
            </body></html>"#,
        );

        assert!(html.contains("<table"));
        assert!(html.contains("background:#e7f4f9"));
        assert!(html.contains("https://example.com/ok"));
        assert!(!html.contains("<script"));
        assert!(!html.contains("javascript:"));
        assert!(!html.contains("onclick"));
        assert!(!html.contains("position:fixed"));
        assert!(!html.contains("url("));
        assert!(!html.contains("<style"));
    }

    #[test]
    fn sanitized_html_keeps_composer_formatting() {
        // A draft is stored through this filter, so everything the composer's
        // toolbar can produce must survive a save-and-reopen round trip.
        let html = sanitize_html(
            r##"<div><b>Bold</b> <i>italic</i> <u>under</u> <s>struck</s></div>
               <font face="Georgia" size="5" color="#ff0000">Styled</font>
               <ul><li>One</li></ul>
               <blockquote>Quoted</blockquote>
               <div align="center">Centred</div>"##,
        );

        for needle in [
            "<b>",
            "<i>",
            "<u>",
            "<s>",
            "<font",
            "face=\"Georgia\"",
            "size=\"5\"",
            "color=\"#ff0000\"",
            "<ul>",
            "<li>",
            "<blockquote",
            "align=\"center\"",
        ] {
            assert!(html.contains(needle), "composer formatting lost: {needle}");
        }
    }

    #[test]
    fn splits_display_name_and_address() {
        assert_eq!(
            parse_from("Sara Ali <sara@example.com>"),
            ("Sara Ali".to_string(), "sara@example.com".to_string())
        );
        assert_eq!(
            parse_from("sara@example.com"),
            ("Sara".to_string(), "sara@example.com".to_string())
        );
    }

    #[test]
    fn initials_and_tone_are_stable() {
        assert_eq!(initials("Sara Ali", "sara@example.com"), "SA");
        assert_eq!(initials("", "sara@example.com"), "S");
        assert_eq!(tone("sara@example.com"), tone("SARA@example.com"));
    }

    #[test]
    fn keeps_button_links_and_skips_inline_ones() {
        let found = html_links(
            r#"<p>Read the <a href="https://example.com/post">full story</a>.</p>
               <a class="btn" href="https://example.com/confirm">Confirm address</a>
               <a href="https://example.com/view"><img src="x.png" alt="View in browser"></a>"#,
        );

        assert_eq!(found.links.len(), 2);
        assert_eq!(found.links[0].label, "Confirm address");
        assert!(found.links[0].button);
        assert_eq!(found.links[1].label, "View in browser");
        assert!(found.unsubscribe.is_none());
    }

    #[test]
    fn finds_the_messages_own_unsubscribe_link() {
        let found = html_links(
            r#"<a href="https://news.example.com/u/1?x=1&amp;y=2" style="background:#eee">Unsubscribe</a>"#,
        );

        assert!(found.links.is_empty());
        let unsubscribe = found.unsubscribe.expect("the link is an unsubscribe");
        assert_eq!(unsubscribe.method, "browser");
        assert_eq!(unsubscribe.target, "https://news.example.com/u/1?x=1&y=2");
    }

    #[test]
    fn reads_list_unsubscribe_headers() {
        let one_click = parse_unsubscribe(
            "<https://example.com/unsub?id=1>, <mailto:leave@example.com?subject=unsubscribe>",
            true,
        )
        .expect("a web target wins");

        assert_eq!(one_click.method, "one-click");
        assert_eq!(one_click.target, "https://example.com/unsub?id=1");

        let mail = parse_unsubscribe("<mailto:leave@example.com?subject=unsubscribe>", true)
            .expect("mailto is the fallback");

        assert_eq!(mail.method, "mailto");
        assert_eq!(mail.target, "leave@example.com");

        // RFC 8058 requires HTTPS, so plain http can only open a page.
        let plain = parse_unsubscribe("<http://example.com/unsub>", true).expect("a target");
        assert_eq!(plain.method, "browser");
    }
}
