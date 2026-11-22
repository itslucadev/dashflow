// A local, empty native paste target and neutral recording backdrop. No personal documents.
import AppKit
let app = NSApplication.shared
app.setActivationPolicy(.regular)
let output = URL(fileURLWithPath: CommandLine.arguments[1])
final class Observer: NSObject, NSTextViewDelegate {
    let output: URL
    init(_ output: URL) { self.output = output }
    func textDidChange(_ notification: Notification) {
        guard let view = notification.object as? NSTextView else { return }
        try? view.string.write(to: output, atomically: true, encoding: .utf8)
    }
}
let observer = Observer(output)
let frame = NSScreen.main!.frame
final class PadWindow: NSWindow { override var canBecomeKey: Bool { true }; override var canBecomeMain: Bool { true } }
let menu = NSMenu(); let applicationItem = NSMenuItem(); let applicationMenu = NSMenu(); applicationMenu.addItem(withTitle: "Quit ParityPad", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q"); applicationItem.submenu = applicationMenu; menu.addItem(applicationItem); let editItem = NSMenuItem(); let edit = NSMenu(title: "Edit"); let pasteItem = NSMenuItem(title: "Paste", action: #selector(NSText.paste(_:)), keyEquivalent: "v"); edit.addItem(pasteItem); edit.addItem(withTitle: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a"); editItem.submenu = edit; menu.addItem(editItem); app.mainMenu = menu
let window = PadWindow(contentRect: frame, styleMask: [.titled, .closable, .resizable], backing: .buffered, defer: false)
window.backgroundColor = NSColor(calibratedRed: 0.84, green: 0.87, blue: 0.91, alpha: 1)
let editor = NSTextView(frame: NSRect(x: 32, y: 32, width: 900, height: 120))
editor.isRichText = false
editor.drawsBackground = false
editor.font = .systemFont(ofSize: 24)
editor.delegate = observer
pasteItem.target = editor
window.contentView!.addSubview(editor)
window.makeKeyAndOrderFront(nil)
window.makeMain()
window.makeFirstResponder(editor)
app.activate(ignoringOtherApps: true)
try? "".write(to: output, atomically: true, encoding: .utf8)
app.run()
