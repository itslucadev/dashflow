//! Per-app exceptions, ported from Switchy's `ExceptionMatcher.swift`.
//!
//! An exception applies to an app iff its bundle id prefix is non-empty and the app's bundle id
//! starts with it. Its `hide` rule then decides whether the app's windows leave the switcher; its
//! `ignore` rule decides whether the global shortcut is switched off while the app is frontmost.
//!
//! The contract persists exceptions as a `string[]`, one item per exception:
//! `bundle¦hide¦ignore¦pattern¶pattern`, because a record list cannot be persisted.

const FIELD: char = '¦';
const PATTERN: char = '¶';

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hide {
    None,
    Always,
    WhenNoOpenWindow,
    TitleContains,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ignore {
    None,
    Always,
    WhenFullscreen,
}

#[derive(Clone, Debug)]
pub struct Exception {
    pub bundle: String,
    pub hide: Hide,
    pub ignore: Ignore,
    pub patterns: Vec<String>,
}

impl Exception {
    fn parse(item: &str) -> Option<Self> {
        let mut parts = item.split(FIELD);
        let bundle = parts.next()?.trim().to_string();
        let hide = match parts.next()? {
            "always" => Hide::Always,
            "whenNoOpenWindow" => Hide::WhenNoOpenWindow,
            "windowTitleContains" => Hide::TitleContains,
            _ => Hide::None,
        };
        let ignore = match parts.next()? {
            "always" => Ignore::Always,
            "whenFullscreen" => Ignore::WhenFullscreen,
            _ => Ignore::None,
        };
        let patterns = parts
            .next()
            .unwrap_or_default()
            .split(PATTERN)
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect();
        Some(Self {
            bundle,
            hide,
            ignore,
            patterns,
        })
    }

    fn applies(&self, bundle: &str) -> bool {
        !self.bundle.is_empty() && bundle.starts_with(&self.bundle)
    }
}

pub fn parse(items: &[String]) -> Vec<Exception> {
    items.iter().filter_map(|i| Exception::parse(i)).collect()
}

/// `ExceptionMatcher.hidesWindow`. `active_override` is set by the "Active app" filter for the
/// frontmost app: asking to see that app's windows beats the blanket hide rules, while the
/// narrower title rule still fires.
pub fn hides_window(
    exceptions: &[Exception],
    bundle: &str,
    title: &str,
    windowless: bool,
    active_override: bool,
) -> bool {
    exceptions.iter().any(|e| {
        e.applies(bundle)
            && match e.hide {
                Hide::None => false,
                Hide::Always => !active_override,
                Hide::WhenNoOpenWindow => !active_override && windowless,
                Hide::TitleContains => e.patterns.iter().any(|p| title.contains(p.as_str())),
            }
    })
}

/// `ExceptionMatcher.disablesShortcuts`.
pub fn disables_shortcuts(exceptions: &[Exception], bundle: &str, fullscreen: bool) -> bool {
    exceptions.iter().any(|e| {
        e.applies(bundle)
            && (e.ignore == Ignore::Always || (e.ignore == Ignore::WhenFullscreen && fullscreen))
    })
}
