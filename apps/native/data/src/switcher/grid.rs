//! Tile geometry of AltTab's thumbnails and app-icons styles (`Appearance.swift`,
//! `TileView.swift`, `TilesPanel.swift`, `TilesView.swift`, `TileGridLayout.swift`, macOS 26
//! values). Fixed sizes scale with the interface size; screen fractions do not.

/// One tile's input: the window size in points (none for a windowless app) and whether the app
/// has no window.
pub struct Item {
    pub size: Option<(f64, f64)>,
    pub windowless: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Tile {
    pub width: f64,
    pub thumb_width: f64,
    pub thumb_height: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub icon: f64,
    pub font: f64,
    pub tile_height: f64,
    pub tiles: Vec<Tile>,
    /// Width of the tile area inside the panel padding.
    pub grid_width: f64,
    /// Height of the tile area inside the panel padding, capped to the screen allowance.
    pub grid_height: f64,
    /// The panel, padding and search row included.
    pub width: f64,
    pub height: f64,
    /// Whether every row fits without scrolling.
    pub fits: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Thumbnails,
    AppIcons,
}

const INTER: f64 = 1.0;

/// AltTab's label line height for the system font (SF ascender minus descender, rounded up).
fn line(font: f64) -> f64 {
    (font * 1.2).ceil()
}

/// `screen` is the full display size in points.
pub fn layout(style: Style, items: &[Item], screen: (f64, f64), searching: bool, s: f64) -> Layout {
    let r = |v: f64| (v * s).round();
    match style {
        Style::Thumbnails => {
            let horizontal = screen.0 >= screen.1;
            // Auto size: large, then medium, then small, the first that fits without scrolling.
            let sizes = [
                (3.0, 6.0, 28.0, 16.0),
                (4.0, 7.0, 26.0, 14.0),
                (5.0, 8.0, 16.0, 13.0),
            ];
            let mut last = Layout::default();
            for (wide, tall, icon, font) in sizes {
                let rows = if horizontal { wide } else { tall };
                last = thumbnails(items, screen, searching, rows, r(icon), r(font), s);
                if last.fits {
                    break;
                }
            }
            last
        }
        Style::AppIcons => app_icons(items, screen, searching, s),
    }
}

/// Greedy rows as in `TileGridLayout`: a tile wraps once the row would pass `limit`.
fn wrap(widths: impl Iterator<Item = f64>, limit: f64) -> usize {
    let mut rows = 0;
    let mut x = 0.0;
    for w in widths {
        if rows == 0 {
            rows = 1;
            x = w;
        } else if x + INTER + w > limit + 0.5 {
            rows += 1;
            x = w;
        } else {
            x += INTER + w;
        }
    }
    rows
}

/// Widest row after the greedy wrap.
fn widest(widths: &[f64], limit: f64) -> f64 {
    let mut best: f64 = 0.0;
    let mut x: Option<f64> = None;
    for &w in widths {
        x = Some(match x {
            Some(at) if at + INTER + w <= limit + 0.5 => at + INTER + w,
            _ => w,
        });
        best = best.max(x.unwrap_or(0.0));
    }
    best
}

struct Frame {
    width_max: f64,
    height_max: f64,
    padding: f64,
    search: f64,
}

fn frame(screen: (f64, f64), searching: bool, padding: f64, s: f64) -> Frame {
    Frame {
        width_max: (screen.0 * 0.9 - padding * 2.0).max(1.0),
        height_max: (screen.1 * 0.8 - padding * 2.0).round().max(1.0),
        padding,
        // The search field (28pt + 10pt gap) shows once something is typed.
        search: if searching {
            (28.0 * s).round() + (10.0 * s).round()
        } else {
            0.0
        },
    }
}

/// Panel size from the widest row and the row count, as `TilesView.layoutParentViews`.
fn finish(mut layout: Layout, f: &Frame, s: f64) -> Layout {
    let widths: Vec<f64> = layout.tiles.iter().map(|t| t.width).collect();
    let rows = wrap(widths.iter().copied(), f.width_max);
    let max_x = widest(&widths, f.width_max);
    let max_y = rows as f64 * (layout.tile_height + INTER) - INTER;
    let empty = layout.tiles.is_empty();
    let grid_width = if empty || f.search > 0.0 {
        max_x
            .min(f.width_max)
            .max((320.0 * s).round().min(f.width_max))
    } else {
        max_x.min(f.width_max)
    };
    let grid_height = if empty {
        (38.0 * s).round()
    } else {
        max_y.min(f.height_max)
    };
    layout.fits = max_y <= f.height_max;
    layout.grid_width = grid_width;
    layout.grid_height = grid_height;
    layout.width = grid_width + f.padding * 2.0;
    layout.height = grid_height + f.padding * 2.0 + f.search;
    layout
}

fn thumbnails(
    items: &[Item],
    screen: (f64, f64),
    searching: bool,
    rows: f64,
    icon: f64,
    font: f64,
    s: f64,
) -> Layout {
    let r = |v: f64| (v * s).round();
    let f = frame(screen, searching, r(28.0), s);
    let edge = r(12.0);
    let intra = r(5.0);
    // `Appearance.thumbnailsSize`: the per-tile width band follows the panel's aspect ratio.
    let ratio = (screen.0 * 0.9) / (screen.1 * 0.8);
    let (min_ratio, max_ratio) = if ratio >= 1.0 {
        (0.7 / (ratio * rows), 1.5 / (ratio * rows))
    } else {
        (1.3 / rows, 2.1 / rows)
    };
    let min_ratio = min_ratio.max(0.09);
    let max_ratio = max_ratio.min(0.30);
    let max_tile_w = f.width_max * max_ratio - INTER * 2.0;
    let min_tile_w = f.width_max * min_ratio - INTER * 2.0;
    let tile_h = ((f.height_max - INTER) / rows - INTER).round();
    let h_max = tile_h - edge * 2.0 - intra - icon;
    let w_max = max_tile_w - edge * 2.0;
    let tiles = items
        .iter()
        .map(|item| {
            let (img, windowless) = match item.size {
                Some(size) if !item.windowless && size.0 > 0.0 && size.1 > 0.0 => (size, false),
                // Windowless apps draw their icon, upscaled to the thumbnail height.
                _ => ((1024.0, 1024.0), true),
            };
            let (w, h) = thumbnail_size(img, windowless, w_max, h_max);
            Tile {
                width: (w + edge * 2.0).round().max(min_tile_w).round(),
                thumb_width: w,
                thumb_height: h,
            }
        })
        .collect();
    finish(
        Layout {
            icon,
            font,
            tile_height: tile_h,
            tiles,
            ..Layout::default()
        },
        &f,
        s,
    )
}

/// `TileView.thumbnailSize`.
fn thumbnail_size(img: (f64, f64), windowless: bool, w_max: f64, h_max: f64) -> (f64, f64) {
    let (iw, ih) = img;
    if !windowless && iw < w_max && ih < h_max {
        return (iw.round(), ih.round());
    }
    let th = ih.min(h_max);
    let tw = iw.min(w_max);
    let image_ratio = iw / ih;
    let thumb_ratio = tw / th;
    let (w, h) = if thumb_ratio > image_ratio {
        (iw * th / ih, th)
    } else if thumb_ratio < image_ratio {
        (tw, ih * tw / iw)
    } else {
        (h_max / ih * iw, h_max)
    };
    (w.round().max(1.0), h.round().max(1.0))
}

fn app_icons(items: &[Item], screen: (f64, f64), searching: bool, s: f64) -> Layout {
    let r = |v: f64| (v * s).round();
    // Auto resolves to large: 150pt icons, 16pt labels, 28pt panel padding.
    let icon = r(150.0);
    let font = r(16.0);
    let f = frame(screen, searching, r(28.0), s);
    let edge = r(6.0);
    let intra = r(5.0);
    let min_tile_w = f.width_max * 0.04 - INTER * 2.0;
    let width = (icon + edge * 2.0).max(min_tile_w).round();
    let tile_h = icon + edge * 2.0 + intra * 2.0 + line(font);
    let mut layout = finish(
        Layout {
            icon: width - edge * 2.0,
            font,
            tile_height: tile_h,
            tiles: items
                .iter()
                .map(|_| Tile {
                    width,
                    thumb_width: 0.0,
                    thumb_height: 0.0,
                })
                .collect(),
            ..Layout::default()
        },
        &f,
        s,
    );
    // AltTab (`TilesView.layoutParentViews`): the last row's label hangs into the bottom padding.
    if !layout.tiles.is_empty() {
        layout.height -= intra + line(font);
    }
    layout
}
