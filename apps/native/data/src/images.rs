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

/// The longest side of a clip thumbnail, as in Clippy's `thumbnailData`.
pub const THUMBNAIL_SIDE: f64 = 480.0;

pub fn preview(data: &[u8], width: usize, height: usize) -> String {
    let Some(image) = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(data)) else {
        return String::new();
    };
    raster(&image, width, height)
}

/// Draws into a fresh RGBA bitmap of `width` x `height` points and returns it as PNG bytes.
fn render(width: usize, height: usize, draw: impl FnOnce()) -> Option<Vec<u8>> {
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
    let png = unsafe {
        bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    };
    png.map(|d| d.to_vec())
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

/// Pixel size of the first representation, which is what Clippy shows for an image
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

/// Page 1 of a PDF on white, fitted into 480 x 320 as Clippy's `PDFPage.thumbnail`, and the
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
