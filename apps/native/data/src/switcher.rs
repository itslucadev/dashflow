//! Switchy's window switcher core: filtering, ordering, fuzzy search, MRU tracking and the
//! hold/cycle/release session. Ports `WindowFilterResolver.swift`, `WindowOrderResolver.swift`,
//! `ApplicationRepresentativeResolver.swift`, `ExceptionMatcher.swift`, `Search.swift`,
//! `KeyRepeatTimer.swift` and the hold handling of `ATShortcut.swift`.
//!
//! The Carbon hotkey behind `@exact/global-shortcuts` is press-only, so the hold, release,
//! autorepeat and Escape handling lives here (see `session`).
pub mod actions;
pub mod exceptions;
pub mod filter;
pub mod grid;
pub mod hotkey;
pub mod preview;
pub mod screen;
pub mod search;
pub mod session;
pub mod spaces;
pub mod tracking;

use exact_runner::Value;
use objc2_foundation::{NSComparisonResult, NSString};
use std::cmp::Ordering;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    RecentlyFocused,
    RecentlyCreated,
    Alphabetical,
    Space,
}

/// Switchy's `ShowHow`: list the kind of window, drop it, or list it after everything else.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Show {
    Visible,
    Hide,
    End,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Apps {
    All,
    Active,
    NonActive,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SpaceFilter {
    All,
    Visible,
    NonVisible,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Titles {
    Window,
    App,
    Both,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Truncation {
    Start,
    Middle,
    End,
}

/// Contract `SwitcherConfig` record. Fields are read by index, so the contract shape and
/// `Config::read` change together.
#[derive(Clone, Debug)]
pub struct Config {
    pub order: Order,
    pub hidden: Show,
    pub minimized: Show,
    /// Switchy has no end bucket for fullscreen windows, so only `Show` and `Hide` occur.
    pub fullscreen: Show,
    pub windowless: Show,
    pub apps: Apps,
    pub spaces: SpaceFilter,
    pub screens_current: bool,
    pub one_per_app: bool,
    pub separate_tabs: bool,
    pub exceptions: Vec<exceptions::Exception>,
    pub titles: Titles,
    pub truncation: Truncation,
    pub title_chars: usize,
    pub screen_choice: String,
    pub space_labels: bool,
    pub status_icons: bool,
    /// Interface size multiplier for fixed tile sizes.
    pub scale: f64,
    /// `titles`, `appIcons` or `thumbnails`.
    pub style: String,
    /// The search field is open, perhaps still empty: it takes its place in the panel.
    pub searching: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            order: Order::RecentlyFocused,
            hidden: Show::Visible,
            minimized: Show::Visible,
            fullscreen: Show::Visible,
            windowless: Show::End,
            apps: Apps::All,
            spaces: SpaceFilter::All,
            screens_current: false,
            one_per_app: false,
            separate_tabs: false,
            exceptions: vec![],
            titles: Titles::Window,
            truncation: Truncation::End,
            title_chars: 40,
            screen_choice: "active".into(),
            space_labels: false,
            status_icons: true,
            scale: 1.0,
            style: "thumbnails".into(),
            searching: false,
        }
    }
}

impl Config {
    pub fn read(value: Option<&Value>) -> Result<Self, String> {
        let Some(Value::Record(fields)) = value else {
            return Err("Expected SwitcherConfig.".into());
        };
        let word = |i: usize| {
            fields
                .get(i)
                .and_then(Value::as_str)
                .ok_or_else(|| format!("Invalid SwitcherConfig field {i}"))
        };
        let flag = |i: usize| match fields.get(i) {
            Some(Value::Bool(b)) => Ok(*b),
            _ => Err(format!("Invalid SwitcherConfig flag {i}")),
        };
        let show = |i: usize| match word(i)? {
            "show" => Ok(Show::Visible),
            "hide" => Ok(Show::Hide),
            "end" => Ok(Show::End),
            _ => Err(format!("Invalid SwitcherConfig option {i}")),
        };
        let order = match word(0)? {
            "recentlyFocused" => Order::RecentlyFocused,
            "recentlyCreated" => Order::RecentlyCreated,
            "alphabetical" => Order::Alphabetical,
            "space" => Order::Space,
            _ => return Err("Invalid switcher order.".into()),
        };
        let apps = match word(5)? {
            "all" => Apps::All,
            "active" => Apps::Active,
            "nonActive" => Apps::NonActive,
            _ => return Err("Invalid apps filter.".into()),
        };
        let spaces = match word(6)? {
            "all" => SpaceFilter::All,
            "visible" => SpaceFilter::Visible,
            "nonVisible" => SpaceFilter::NonVisible,
            _ => return Err("Invalid Spaces filter.".into()),
        };
        let exceptions = match fields.get(10) {
            Some(Value::List(items)) => {
                let items: Vec<String> = items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect();
                exceptions::parse(&items)
            }
            _ => return Err("Invalid exceptions.".into()),
        };
        let titles = match word(11)? {
            "windowTitle" => Titles::Window,
            "appName" => Titles::App,
            "appNameAndWindowTitle" => Titles::Both,
            _ => return Err("Invalid title mode.".into()),
        };
        let truncation = match word(12)? {
            "start" => Truncation::Start,
            "middle" => Truncation::Middle,
            "end" => Truncation::End,
            _ => return Err("Invalid truncation.".into()),
        };
        let title_chars = match fields.get(13) {
            Some(Value::Number(n)) if n.is_finite() && *n >= 4.0 => *n as usize,
            _ => return Err("Invalid title length.".into()),
        };
        Ok(Self {
            order,
            hidden: show(1)?,
            minimized: show(2)?,
            fullscreen: show(3)?,
            windowless: show(4)?,
            apps,
            spaces,
            screens_current: word(7)? == "current",
            one_per_app: flag(8)?,
            separate_tabs: flag(9)?,
            exceptions,
            titles,
            truncation,
            title_chars,
            screen_choice: word(14)?.to_string(),
            space_labels: flag(15)?,
            status_icons: flag(16)?,
            scale: match fields.get(17) {
                Some(Value::Number(n)) if n.is_finite() => n.clamp(1.0, 1.2),
                _ => return Err("Invalid switcher scale.".into()),
            },
            style: word(18)?.to_string(),
            searching: flag(19)?,
        })
    }
}

/// One window (or one windowless app) as the filter and order resolvers see it.
pub struct Row {
    pub id: String,
    pub title: String,
    pub app: String,
    pub pid: i32,
    pub bundle: String,
    pub minimized: bool,
    /// The app is hidden (Cmd+H), as in Switchy's `app.isHidden`.
    pub hidden: bool,
    pub fullscreen: bool,
    /// An app with no open windows, listed as one tile.
    pub windowless: bool,
    /// A non-frontmost tab of a native tab group.
    pub tabbed: bool,
    /// 0 is the most recently focused window.
    pub focus_rank: usize,
    /// Larger is newer.
    pub creation: u64,
    pub space_ids: Vec<u64>,
    /// 1-based index of the first Space the window is on; 0 when unknown.
    pub space_index: usize,
    pub all_spaces: bool,
    pub frame: Option<screen::Rect>,
    /// The CGWindowID that keys thumbnails; 0 for a windowless app or an unknown window.
    pub wid: u32,
}

impl Row {
    /// The per-tile Space label: a star for All Spaces (and Spaces past 30), else the number.
    pub fn space_label(&self) -> String {
        if self.windowless {
            String::new()
        } else if self.all_spaces || self.space_index > 30 {
            "★".into()
        } else if self.space_index > 0 {
            self.space_index.to_string()
        } else {
            String::new()
        }
    }

    /// Space-separated state words the tile turns into status icons.
    pub fn status(&self) -> String {
        let mut words = vec![];
        if self.windowless {
            words.push("windowless");
        }
        if self.minimized {
            words.push("minimized");
        }
        if self.hidden {
            words.push("hidden");
        }
        if self.fullscreen {
            words.push("fullscreen");
        }
        words.join(" ")
    }

    /// The tile text for Switchy's `showTitles`, truncated to `config.title_chars`.
    pub fn label(&self, config: &Config) -> String {
        let text = match config.titles {
            Titles::App => self.app.clone(),
            Titles::Window => self.title.clone(),
            Titles::Both if self.title == self.app => self.app.clone(),
            Titles::Both => format!("{} - {}", self.app, self.title),
        };
        truncate(&text, config.title_chars, config.truncation)
    }
}

/// Shortens `text` to `limit` characters with an ellipsis where Switchy's `titleTruncation` says.
pub fn truncate(text: &str, limit: usize, how: Truncation) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= limit {
        return text.to_string();
    }
    let keep = limit.saturating_sub(1);
    let head = |n: usize| chars[..n].iter().collect::<String>();
    let tail = |n: usize| chars[chars.len() - n..].iter().collect::<String>();
    match how {
        Truncation::End => format!("{}…", head(keep)),
        Truncation::Start => format!("…{}", tail(keep)),
        Truncation::Middle => format!("{}…{}", head(keep.div_ceil(2)), tail(keep / 2)),
    }
}

fn standard_compare(a: &str, b: &str) -> Ordering {
    // Finder-style comparison, like Switchy's `localizedStandardCompare`.
    match NSString::from_str(a).localizedStandardCompare(&NSString::from_str(b)) {
        NSComparisonResult::Ascending => Ordering::Less,
        NSComparisonResult::Descending => Ordering::Greater,
        _ => Ordering::Equal,
    }
}

/// `ApplicationRepresentativeResolver`: with one window per app, each app keeps the window it
/// focused most recently (ties: the newest window).
fn one_per_app(rows: Vec<Row>) -> Vec<Row> {
    let mut best: Vec<Row> = vec![];
    for row in rows {
        match best.iter().position(|b| b.pid == row.pid) {
            None => best.push(row),
            Some(i) => {
                let held = &best[i];
                if (row.focus_rank, std::cmp::Reverse(row.creation))
                    < (held.focus_rank, std::cmp::Reverse(held.creation))
                {
                    best[i] = row;
                }
            }
        }
    }
    best
}

/// Orders like `WindowOrderResolver.swift`: while searching, matches by relevance (ties by focus
/// order); otherwise the end buckets (windowless, then hidden, then minimized), then the chosen
/// order.
/// Switchy's `SelectionResolver.initialPickIndex`, for the tile selected on summon, or `-1` for
/// the default (the window before the current one).
///
/// With a window order other than recently focused and a frontmost app, the pick is the visible
/// window with the lowest focus rank, the one being looked at (`useLastFocusedRule`). Otherwise,
/// when both of the first two tiles are minimized the pick is the first tile; anything else keeps
/// the default.
pub fn initial_pick(rows: &[Row], config: &Config, has_frontmost: bool) -> i64 {
    if has_frontmost && config.order != Order::RecentlyFocused {
        let best = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| !row.windowless)
            .min_by_key(|(_, row)| row.focus_rank);
        if let Some((index, _)) = best {
            return index as i64;
        }
    }
    if rows.len() >= 2 && rows[0].minimized && rows[1].minimized {
        return 0;
    }
    -1
}

pub fn arrange(rows: Vec<Row>, query: &str, config: &Config) -> Vec<Row> {
    let rows = if config.one_per_app {
        one_per_app(rows)
    } else {
        rows
    };
    let query = query.trim();
    if !query.is_empty() {
        let prepared = search::Prepared::new(query);
        let mut scored: Vec<(f64, Row)> = rows
            .into_iter()
            .filter_map(|row| {
                let score = search::relevance(&prepared, &row.app, &row.title);
                (score > 0.0).then_some((score, row))
            })
            .collect();
        scored.sort_by(|(a, x), (b, y)| {
            b.partial_cmp(a)
                .unwrap_or(Ordering::Equal)
                .then(x.focus_rank.cmp(&y.focus_rank))
        });
        return scored.into_iter().map(|(_, row)| row).collect();
    }
    let mut rows = rows;
    rows.sort_by(|a, b| {
        let bucket = |r: &Row| {
            (
                config.windowless == Show::End && r.windowless,
                config.hidden == Show::End && r.hidden,
                config.minimized == Show::End && r.minimized,
            )
        };
        bucket(a).cmp(&bucket(b)).then_with(|| match config.order {
            Order::RecentlyFocused => a.focus_rank.cmp(&b.focus_rank),
            Order::RecentlyCreated => b.creation.cmp(&a.creation),
            Order::Alphabetical => by_name(a, b).then(a.focus_rank.cmp(&b.focus_rank)),
            Order::Space => {
                // All-Spaces windows first, then by Space index; windows of unknown Space last.
                let place = |r: &Row| {
                    (
                        !r.all_spaces,
                        if r.space_index == 0 {
                            usize::MAX
                        } else {
                            r.space_index
                        },
                    )
                };
                place(a)
                    .cmp(&place(b))
                    .then_with(|| by_name(a, b))
                    .then(a.focus_rank.cmp(&b.focus_rank))
            }
        })
    });
    rows
}

fn by_name(a: &Row, b: &Row) -> Ordering {
    standard_compare(&a.app, &b.app).then_with(|| standard_compare(&a.title, &b.title))
}
