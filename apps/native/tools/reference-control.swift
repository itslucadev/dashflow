// Click a real Tinycast settings sidebar row, including rows below its viewport. An optional third
// argument limits the match to one AX role, e.g. AXCheckBox for a pane control named like a row.
import AppKit
import ApplicationServices
let pid = Int32(CommandLine.arguments[1])!
let label = CommandLine.arguments[2]
let role = CommandLine.arguments.count > 3 ? CommandLine.arguments[3] : nil
let app = AXUIElementCreateApplication(pid)
func attr(_ e: AXUIElement, _ key: String) -> CFTypeRef? { var v: CFTypeRef?; AXUIElementCopyAttributeValue(e,key as CFString,&v); return v }
func find(_ e: AXUIElement, path: [AXUIElement] = []) -> [AXUIElement]? {
    if role == nil || attr(e,kAXRoleAttribute) as? String == role, [kAXTitleAttribute,kAXDescriptionAttribute,kAXValueAttribute].contains(where: { attr(e,$0) as? String == label }) { return path + [e] }
    for child in attr(e,kAXChildrenAttribute) as? [AXUIElement] ?? [] { if let found = find(child,path:path+[e]) { return found } }
    return nil
}
NSRunningApplication(processIdentifier: pid)?.activate(options: [])
Thread.sleep(forTimeInterval: 0.15)
for window in attr(app,kAXWindowsAttribute) as? [AXUIElement] ?? [] {
    if attr(window,kAXTitleAttribute) as? String == label { exit(0) }
    guard let chain=find(window), let scroll=chain.first(where: { attr($0,kAXRoleAttribute) as? String == kAXScrollAreaRole }) else { continue }
    for _ in 0..<5 { AXUIElementPerformAction(scroll,"AXScrollUpByPage" as CFString) }
    Thread.sleep(forTimeInterval: 0.15)
    for _ in 0..<6 {
        if let control=find(window)?.last, let p=attr(control,kAXPositionAttribute), let s=attr(control,kAXSizeAttribute) {
            var point=CGPoint.zero, size=CGSize.zero
            AXValueGetValue(p as! AXValue,.cgPoint,&point);AXValueGetValue(s as! AXValue,.cgSize,&size)
            if size.width>0 && size.height>0 {
                point.x += size.width/2;point.y += size.height/2
                for type: CGEventType in [.mouseMoved,.leftMouseDown,.leftMouseUp] {
                    CGEvent(mouseEventSource:nil,mouseType:type,mouseCursorPosition:point,mouseButton:.left)?.post(tap:.cghidEventTap)
                    Thread.sleep(forTimeInterval: 0.08)
                }
                Thread.sleep(forTimeInterval: 0.2)
                exit(0)
            }
        }
        AXUIElementPerformAction(scroll,"AXScrollDownByPage" as CFString)
        Thread.sleep(forTimeInterval:0.15)
    }
}
fputs("No visible Tinycast sidebar row: \(label)\n",stderr);exit(1)
