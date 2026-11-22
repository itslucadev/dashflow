import AppKit
import Foundation
let root = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
for slug in ["sluice", "shuttle", "fold"] {
 for kind in ["icon", "glyph"] {
  let source = root.appendingPathComponent("\(slug)-\(kind).svg")
  guard let image = NSImage(contentsOf: source) else { fatalError("Cannot load SVG") }
  for size in [1024, 256, 64, 16] {
   let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
   NSGraphicsContext.saveGraphicsState()
   NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
   image.draw(in: NSRect(x: 0, y: 0, width: size, height: size))
   NSGraphicsContext.restoreGraphicsState()
   try rep.representation(using: .png, properties: [:])!.write(to: root.appendingPathComponent("\(slug)-\(kind)-\(size).png"))
  }
 }
}
