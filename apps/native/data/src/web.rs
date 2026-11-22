//! Text helpers for clipboard URLs and HTML: percent-decoding, the pieces of a URL a clip card
//! shows, and the plain text of an HTML fragment.
use regex::Regex;
use std::sync::OnceLock;

macro_rules! re {
    ($source:expr) => {{
        static CELL: OnceLock<Regex> = OnceLock::new();
        CELL.get_or_init(|| Regex::new($source).expect("static pattern"))
    }};
}

pub fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && index + 2 < bytes.len()
            && let Some(byte) = std::str::from_utf8(&bytes[index + 1..index + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(byte);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The path of a `file://` URL.
pub fn file_path(url: &str) -> Option<std::path::PathBuf> {
    let rest = url.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    rest.starts_with('/')
        .then(|| std::path::PathBuf::from(percent_decode(rest)))
}

/// The last path component of a URL, decoded (`lastPathComponent`).
pub fn last_component(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let path = path.trim_end_matches('/');
    let name = path.rsplit('/').next().unwrap_or(path);
    percent_decode(name)
}

/// The path extension of a single URL (`URL(string:)?.pathExtension`); `None` for text that is
/// not one URL, such as a list of file URLs.
pub fn extension(url: &str) -> Option<String> {
    if url.is_empty() || url.chars().any(char::is_whitespace) {
        return None;
    }
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let name = path.rsplit('/').next().unwrap_or(path);
    let (stem, extension) = name.rsplit_once('.')?;
    (!stem.is_empty() && !extension.is_empty()).then(|| extension.to_string())
}

/// The host of an absolute URL (`URL.host()`).
pub fn host(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let host = if let Some(inner) = authority.strip_prefix('[') {
        inner.split(']').next().unwrap_or(inner)
    } else {
        authority.split(':').next().unwrap_or(authority)
    };
    (!host.is_empty()).then(|| host.to_string())
}

fn entity(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        return char::from_u32(code);
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "copy" => '\u{a9}',
        "reg" => '\u{ae}',
        "hellip" => '\u{2026}',
        "mdash" => '\u{2014}',
        "ndash" => '\u{2013}',
        "lsquo" => '\u{2018}',
        "rsquo" => '\u{2019}',
        "ldquo" => '\u{201c}',
        "rdquo" => '\u{201d}',
        "bull" => '\u{2022}',
        "middot" => '\u{b7}',
        _ => return None,
    })
}

/// The visible text of an HTML fragment: blocks become lines, tags and scripts disappear and
/// entities are decoded. The system HTML importer is main-thread only, so clip capture does this
/// itself.
pub fn html_text(html: &str) -> String {
    let text = re!(r"(?is)<!--.*?-->|<(script|style|head)\b.*?</(?:script|style|head)\s*>")
        .replace_all(html, "");
    let text =
        re!(r"(?i)<br\s*/?>|</(?:p|div|li|tr|h[1-6]|ul|ol|table|section|article|blockquote)\s*>")
            .replace_all(&text, "\n");
    let text = re!(r"(?s)<[^>]*>").replace_all(&text, "");
    let text = re!(r"&(#?[A-Za-z0-9]+);").replace_all(&text, |caps: &regex::Captures| {
        entity(&caps[1]).map_or_else(|| caps[0].to_string(), |c| c.to_string())
    });
    let text = re!(r"[ \t\u{a0}]+").replace_all(&text, " ");
    let text = re!(r" ?\n ?").replace_all(&text, "\n");
    let text = re!(r"\n{3,}").replace_all(&text, "\n\n");
    text.trim().to_string()
}
