// Works Dashflow's menu bar panel as a person does: with the pointer, on what Accessibility says is there.
//   status-menu <pid> [open] [hover <title>] [click <title>] [drag <from> <to>] [list] [wait <seconds>] …
// `open` clicks the menu bar item, which also closes the open panel. `list` prints a line for each control of the
// panel: its value, a tab, its name, and the panel's frame as "frame x y width height".
import AppKit
import ApplicationServices

func value(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var found: CFTypeRef?
    return AXUIElementCopyAttributeValue(element, name as CFString, &found) == .success ? found : nil
}
func children(_ element: AXUIElement) -> [AXUIElement] { value(element, kAXChildrenAttribute) as? [AXUIElement] ?? [] }
func text(_ element: AXUIElement, _ name: String) -> String { value(element, name) as? String ?? "" }
func frame(_ element: AXUIElement) -> CGRect {
    var point = CGPoint.zero, size = CGSize.zero
    if let at = value(element, kAXPositionAttribute) { AXValueGetValue(at as! AXValue, .cgPoint, &point) }
    if let of = value(element, kAXSizeAttribute) { AXValueGetValue(of as! AXValue, .cgSize, &size) }
    return CGRect(origin: point, size: size)
}
func fail(_ why: String) -> Never {
    FileHandle.standardError.write((why + "\n").data(using: .utf8)!)
    exit(1)
}
func pause(_ seconds: Double) { usleep(useconds_t(seconds * 1_000_000)) }
func post(_ type: CGEventType, _ point: CGPoint) {
    CGEvent(mouseEventSource: nil, mouseType: type, mouseCursorPosition: point, mouseButton: .left)?.post(tap: .cghidEventTap)
}
func glide(to end: CGPoint) {
    let start = CGEvent(source: nil)?.location ?? end
    for step in 1...24 {
        let t = Double(step) / 24, eased = t * t * (3 - 2 * t)
        post(.mouseMoved, CGPoint(x: start.x + (end.x - start.x) * eased, y: start.y + (end.y - start.y) * eased))
        pause(0.012)
    }
    pause(0.15)
}
func click(_ point: CGPoint) {
    glide(to: point)
    post(.leftMouseDown, point)
    pause(0.06)
    post(.leftMouseUp, point)
    pause(0.35)
}

var words = Array(CommandLine.arguments.dropFirst())
guard let pid = words.first.flatMap(Int32.init) else { fail("status-menu <pid> <steps>") }
words.removeFirst()
let app = AXUIElementCreateApplication(pid)
guard let bar = value(app, "AXExtrasMenuBar"), let status = children(bar as! AXUIElement).first else { fail("no menu bar item") }

/// Every element of the open panel.
func items(_ element: AXUIElement) -> [AXUIElement] {
    children(element).flatMap { [$0] + items($0) }.filter { frame($0).width > 0 }
}
func panel() -> AXUIElement? {
    (value(app, kAXWindowsAttribute) as? [AXUIElement])?.first { items($0).contains { name($0) == "Quit Dashflow" } }
}
func name(_ item: AXUIElement) -> String {
    let title = text(item, kAXTitleAttribute)
    return title.isEmpty ? text(item, kAXDescriptionAttribute) : title
}
/// A control, not the text beside it that says the same.
func isControl(_ item: AXUIElement) -> Bool {
    [kAXButtonRole, kAXCheckBoxRole, "AXSwitch"].contains(text(item, kAXRoleAttribute))
}
/// The duration slider's box; `drag` takes its ends as parts of its width.
func slider() -> CGRect {
    guard let found = panel().flatMap({ items($0).first { text($0, kAXRoleAttribute) == kAXSliderRole } }) else { fail("no slider") }
    return frame(found)
}
func drag(from start: Double, to end: Double) {
    let box = slider()
    func at(_ part: Double) -> CGPoint { CGPoint(x: box.minX + box.width * part, y: box.midY) }
    glide(to: at(start))
    post(.leftMouseDown, at(start))
    for step in 1...50 {
        pause(0.016)
        post(.leftMouseDragged, at(start + (end - start) * Double(step) / 50))
    }
    pause(0.15)
    post(.leftMouseUp, at(end))
    pause(0.35)
}
func item(_ title: String) -> CGPoint {
    for _ in 0..<20 {
        if let found = panel().flatMap({ items($0).first { isControl($0) && name($0) == title } }) {
            let box = frame(found)
            return CGPoint(x: box.midX, y: box.midY)
        }
        pause(0.1)
    }
    fail("no control \(title) in the panel")
}
while !words.isEmpty {
    let step = words.removeFirst()
    func argument() -> String {
        if words.isEmpty { fail("\(step) needs an argument") }
        return words.removeFirst()
    }
    switch step {
    case "open":
        let box = frame(status)
        click(CGPoint(x: box.midX, y: box.midY))
    case "hover": glide(to: item(argument())); pause(0.4)
    case "click": click(item(argument()))
    case "drag":
        guard let start = Double(argument()), let end = Double(argument()) else { fail("drag needs two numbers") }
        drag(from: start, to: end)
    case "wait": pause(Double(argument()) ?? 0)
    case "list":
        guard let open = panel() else { fail("no open panel") }
        for found in items(open) where isControl(found) { print("\(value(found, kAXValueAttribute) ?? "" as CFString)\t\(name(found))") }
        let box = frame(open)
        print("frame \(Int(box.minX)) \(Int(box.minY)) \(Int(box.width)) \(Int(box.height))")
    default: fail("unknown step \(step)")
    }
}
