//! Which windows the switcher lists. Ports `WindowFilterResolver.shouldShow` term for term, minus
//! the "held tab" exemption (Switchy keeps a tab it is mid-switch on visible; Dashflow has no
//! tab hand-off, so that term is always false).
use super::{Apps, Config, Row, Show, SpaceFilter, exceptions, screen::Rect};
use std::collections::HashSet;

/// The chosen panel screen, for the "current screen only" filter.
pub struct Screen {
    pub bounds: Rect,
    /// The Spaces of that screen. `Some` when displays have separate Spaces, where membership is
    /// the test; `None` falls back to comparing the window frame with the screen.
    pub spaces: Option<Vec<u64>>,
}

/// Everything about the desktop one refresh needs to judge windows.
pub struct Context {
    pub frontmost: i32,
    /// The Space shown on each display, or `None` when Space information is unavailable.
    pub visible: Option<HashSet<u64>>,
    pub screen: Option<Screen>,
}

/// Switchy's `isOnPreferredScreen`; unknown placement counts as on the screen.
fn on_screen(row: &Row, screen: &Screen) -> bool {
    if let Some(spaces) = &screen.spaces
        && !row.space_ids.is_empty()
    {
        return row.space_ids.iter().any(|s| spaces.contains(s));
    }
    row.frame.is_none_or(|f| f.intersects(&screen.bounds))
}

pub fn shows(row: &Row, config: &Config, cx: &Context) -> bool {
    let only_front = config.apps == Apps::Active;
    let exclude_front = config.apps == Apps::NonActive;
    let front = cx.frontmost == row.pid;
    if exceptions::hides_window(
        &config.exceptions,
        &row.bundle,
        &row.title,
        row.windowless,
        only_front && front,
    ) || (only_front && !front)
        || (exclude_front && front)
        || (config.hidden == Show::Hide && row.hidden)
    {
        return false;
    }
    if row.windowless {
        return config.windowless != Show::Hide;
    }
    // Unknown Space membership lets a window through both Space filters.
    let in_visible = cx
        .visible
        .as_ref()
        .filter(|_| !row.space_ids.is_empty())
        .map(|visible| row.space_ids.iter().any(|s| visible.contains(s)));
    !(config.fullscreen == Show::Hide && row.fullscreen)
        && !(config.minimized == Show::Hide && row.minimized)
        && !(config.spaces == SpaceFilter::Visible && in_visible == Some(false))
        && !(config.spaces == SpaceFilter::NonVisible && in_visible == Some(true))
        && !(config.screens_current
            && cx
                .screen
                .as_ref()
                .is_some_and(|screen| !on_screen(row, screen)))
        && (config.separate_tabs || !row.tabbed)
}
