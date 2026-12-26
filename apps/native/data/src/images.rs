//! Small native rasters for installed-app icons, clipboard previews and window thumbnails.
use base64::{Engine, engine::general_purpose::STANDARD};
use objc2::AllocAnyThread;
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSColor, NSCompositingOperation,
    NSDeviceRGBColorSpace, NSGraphicsContext, NSImage, NSPDFImageRep, NSRectFill,
};
use objc2_foundation::{NSData, NSDictionary, NSPoint, NSRect, NSSize, NSString};

pub fn png_url(data: &[u8]) -> String {
    format!("data:image/png;base64,{}", STANDARD.encode(data))
}

/// The longest side of a clip thumbnail, as in the source app's `thumbnailData`.
pub const THUMBNAIL_SIDE: f64 = 480.0;

pub fn preview(data: &[u8], width: usize, height: usize) -> String {
    let Some(image) = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(data)) else {
        return String::new();
    };
    raster(&image, width, height)
}

/// Draws into a fresh RGBA bitmap of `width` x `height` points.
fn bitmap(
    width: usize,
    height: usize,
    draw: impl FnOnce(),
) -> Option<objc2::rc::Retained<NSBitmapImageRep>> {
    // A null planes pointer asks AppKit to allocate and own the bitmap storage.
    let bitmap = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(), std::ptr::null_mut(), width as isize, height as isize,
            8, 4, true, false, NSDeviceRGBColorSpace, 0, 0,
        )
    }?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    draw();
    NSGraphicsContext::restoreGraphicsState_class();
    Some(bitmap)
}

/// Draws into a fresh RGBA bitmap of `width` x `height` points and returns it as PNG bytes.
fn render(width: usize, height: usize, draw: impl FnOnce()) -> Option<Vec<u8>> {
    let bitmap = bitmap(width, height, draw)?;
    let png = unsafe {
        bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    };
    png.map(|d| d.to_vec())
}

/// The icon's dominant vivid color as `#rrggbb`, toned so white text stays readable on it: the
/// hue band holding most of the saturated, bright pixels, averaged. A mostly gray icon gives a
/// neutral gray, darker for a dark icon.
pub fn accent(image: &NSImage) -> Option<String> {
    const SIDE: usize = 24;
    let bitmap = bitmap(SIDE, SIDE, || {
        image.drawInRect_fromRect_operation_fraction(
            contained(image.size(), SIDE as f64, SIDE as f64),
            NSRect::ZERO,
            NSCompositingOperation::Copy,
            1.0,
        );
    })?;
    let data = bitmap.bitmapData();
    if data.is_null() {
        return None;
    }
    let row = bitmap.bytesPerRow() as usize;
    // SAFETY: the bitmap was allocated above as SIDE rows of `row` bytes and is still alive.
    let bytes = unsafe { std::slice::from_raw_parts(data, row * SIDE) };
    let mut bins = [[0f64; 4]; 24];
    let (mut gray, mut gray_weight, mut vivid) = (0f64, 0f64, 0f64);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let p = &bytes[y * row + x * 4..y * row + x * 4 + 4];
            let a = f64::from(p[3]) / 255.0;
            if a < 0.5 {
                continue;
            }
            // Premultiplied: undo it before judging the color.
            let [r, g, b] = [p[0], p[1], p[2]].map(|c| (f64::from(c) / 255.0 / a).min(1.0));
            let (max, min) = (r.max(g).max(b), r.min(g).min(b));
            let saturation = if max > 0.0 { (max - min) / max } else { 0.0 };
            gray += (r + g + b) / 3.0;
            gray_weight += 1.0;
            let weight = saturation * saturation * max;
            if saturation < 0.25 || max < 0.2 {
                continue;
            }
            let hue = hue(r, g, b, max, min);
            let bin = &mut bins[((hue * 24.0) as usize).min(23)];
            bin[0] += r * weight;
            bin[1] += g * weight;
            bin[2] += b * weight;
            bin[3] += weight;
            vivid += weight;
        }
    }
    if gray_weight == 0.0 {
        return None;
    }
    let pixels = gray_weight;
    // Neighbouring bins together, so a hue on a bin edge is not split in two.
    let best = (0..24)
        .max_by(|&a, &b| {
            let sum =
                |i: usize| bins[i][3] + 0.5 * (bins[(i + 23) % 24][3] + bins[(i + 1) % 24][3]);
            sum(a).total_cmp(&sum(b))
        })
        .unwrap_or(0);
    let picked = [best, (best + 23) % 24, (best + 1) % 24];
    let weight: f64 = picked.iter().map(|&i| bins[i][3]).sum();
    if vivid / pixels < 0.04 || weight == 0.0 {
        let level = gray / gray_weight;
        return Some(if level < 0.35 { "#3a3a3c" } else { "#8e8e93" }.into());
    }
    let channel = |c: usize| picked.iter().map(|&i| bins[i][c]).sum::<f64>() / weight;
    let (r, g, b) = (channel(0), channel(1), channel(2));
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (h, mut s, mut l) = (hue(r, g, b, max, min), 0.0, (max + min) / 2.0);
    if max > min {
        s = (max - min) / (1.0 - (2.0 * l - 1.0).abs());
    }
    // Yellow and green read as light at any lightness, so they go darker for white text.
    let ceiling = if (0.1..0.45).contains(&h) { 0.44 } else { 0.54 };
    l = l.clamp(0.36, ceiling);
    s = s.clamp(0.45, 0.9);
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let channel = |t: f64| {
        let t = t.rem_euclid(1.0);
        let v = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        (v * 255.0).round().clamp(0.0, 255.0) as u8
    };
    Some(format!(
        "#{:02x}{:02x}{:02x}",
        channel(h + 1.0 / 3.0),
        channel(h),
        channel(h - 1.0 / 3.0)
    ))
}

/// Hue in turns (0..1).
fn hue(r: f64, g: f64, b: f64, max: f64, min: f64) -> f64 {
    let d = max - min;
    if d <= 0.0 {
        return 0.0;
    }
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h / 6.0
}

/// The image of a `data:` URL, as stored for app icons and previews.
pub fn from_data_url(url: &str) -> Option<objc2::rc::Retained<NSImage>> {
    let encoded = url.split_once(";base64,")?.1;
    let bytes = STANDARD.decode(encoded).ok()?;
    NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&bytes))
}

/// `size` scaled to sit inside `width` x `height`, centered.
fn contained(size: NSSize, width: f64, height: f64) -> NSRect {
    let ratio = (width / size.width.max(1.0)).min(height / size.height.max(1.0));
    let (w, h) = (size.width * ratio, size.height * ratio);
    NSRect::new(
        NSPoint::new((width - w) / 2.0, (height - h) / 2.0),
        NSSize::new(w, h),
    )
}

pub fn raster(image: &NSImage, width: usize, height: usize) -> String {
    let png = render(width, height, || {
        image.drawInRect_fromRect_operation_fraction(
            contained(image.size(), width as f64, height as f64),
            NSRect::ZERO,
            NSCompositingOperation::Copy,
            1.0,
        );
    });
    png.map(|d| png_url(&d)).unwrap_or_default()
}

/// Pixel size of the first representation, which is what the source app shows for an image
/// (`representations.first` pixelsWide x pixelsHigh).
pub fn pixel_size(image: &NSImage) -> Option<(i64, i64)> {
    let representation = image.representations().firstObject()?;
    let (w, h) = (representation.pixelsWide(), representation.pixelsHigh());
    (w > 0 && h > 0).then_some((w as i64, h as i64))
}

/// A clip thumbnail: scaled down to at most 480 on the longest side, never up, aspect preserved.
pub fn thumbnail(image: &NSImage) -> Option<Vec<u8>> {
    let size = image.size();
    let scale = (THUMBNAIL_SIDE / size.width.max(size.height).max(1.0)).min(1.0);
    let width = ((size.width * scale).round() as usize).max(1);
    let height = ((size.height * scale).round() as usize).max(1);
    render(width, height, || {
        image.drawInRect_fromRect_operation_fraction(
            NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(width as f64, height as f64),
            ),
            NSRect::ZERO,
            NSCompositingOperation::Copy,
            1.0,
        );
    })
}

/// Page 1 of a PDF on white, fitted into 480 x 320 as the source app's `PDFPage.thumbnail`, and the
/// document's page count. `None` when the data is not a readable PDF.
pub fn pdf_thumbnail(data: &[u8]) -> Option<(Vec<u8>, usize)> {
    let document = NSPDFImageRep::imageRepWithData(&NSData::with_bytes(data))?;
    let pages = document.pageCount().max(0) as usize;
    if pages == 0 {
        return None;
    }
    document.setCurrentPage(0);
    let bounds = document.bounds();
    if bounds.size.width <= 0.0 || bounds.size.height <= 0.0 {
        return None;
    }
    let target = contained(bounds.size, THUMBNAIL_SIDE, 320.0);
    let (width, height) = (
        (target.size.width.round() as usize).max(1),
        (target.size.height.round() as usize).max(1),
    );
    let png = render(width, height, || {
        NSColor::whiteColor().set();
        NSRectFill(NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(width as f64, height as f64),
        ));
        document.drawInRect(NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(width as f64, height as f64),
        ));
    })?;
    Some((png, pages))
}

pub fn app_icon(path: &std::path::Path) -> String {
    app_icon_sized(path, 48)
}

/// An app icon rasterized at `side` pixels. The switcher's App Icons tiles draw icons at up to
/// 150pt x 1.2 interface size on a 2x display (360px), so a 48px raster would be upscaled ~7x.
pub fn app_icon_sized(path: &std::path::Path, side: usize) -> String {
    let image = objc2_app_kit::NSWorkspace::sharedWorkspace()
        .iconForFile(&NSString::from_str(&path.to_string_lossy()));
    raster(&image, side, side)
}
