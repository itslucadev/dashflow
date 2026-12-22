// Puts a small image or PDF that shows one line of text on the pasteboard, and nothing else that names the text:
//   swift tools/copy-text-fixture.swift <image|pdf> <text>
// Text recognition has to read it to find it. The image is pixels only, the PDF has a text layer.
// The extra type `app.lucabecker.dashflow.e2e` marks the copy as the test run's own.
import AppKit
let kind = CommandLine.arguments[1], text = CommandLine.arguments[2]
let line = NSAttributedString(string: text, attributes: [.font: NSFont.systemFont(ofSize: 44, weight: .medium), .foregroundColor: NSColor.black])
let size = CGSize(width: ceil(line.size().width) + 80, height: 160)
func draw(in context: CGContext) {
    NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: false)
    NSColor.white.setFill()
    NSRect(origin: .zero, size: size).fill()
    line.draw(at: NSPoint(x: 40, y: 54))
}
let data: Data, type: NSPasteboard.PasteboardType
if kind == "pdf" {
    let output = NSMutableData()
    var box = CGRect(origin: .zero, size: size)
    let context = CGContext(consumer: CGDataConsumer(data: output)!, mediaBox: &box, nil)!
    context.beginPDFPage(nil)
    draw(in: context)
    context.endPDFPage()
    context.closePDF()
    (data, type) = (output as Data, .pdf)
} else {
    let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(size.width), pixelsHigh: Int(size.height), bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    draw(in: NSGraphicsContext(bitmapImageRep: bitmap)!.cgContext)
    (data, type) = (bitmap.representation(using: .png, properties: [:])!, .png)
}
let item = NSPasteboardItem()
item.setData(data, forType: type)
item.setString("1", forType: NSPasteboard.PasteboardType("app.lucabecker.dashflow.e2e"))
NSPasteboard.general.clearContents()
guard NSPasteboard.general.writeObjects([item]) else { fatalError("the pasteboard refused the \(kind)") }
