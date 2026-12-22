// Keeps the person's clipboard through a scripted run, with every item and representation:
//   swift preserve-clipboard.swift save <file>
//   swift preserve-clipboard.swift watch <file> <prefix>     until killed: saves again whenever somebody
//       copies anything that is not the run's own: a text that starts with <prefix>, or an item with ownType
//   swift preserve-clipboard.swift restore <file> [<prefix>]  and removes the file; with <prefix>, a copy that is
//       not the run's own stays instead
import AppKit
// Backups hold the real clipboard (possibly secrets): create every file owner-only from the start.
umask(0o077)
let mode = CommandLine.arguments[1]
let file = URL(fileURLWithPath: CommandLine.arguments[2])
let board = NSPasteboard.general
// Marks a test copy that has no text to recognize it by, such as an image.
let ownType = NSPasteboard.PasteboardType("app.lucabecker.dashflow.e2e")
func isOwn(_ prefix: String) -> Bool {
    board.types?.contains(ownType) == true
        || (board.pasteboardItems ?? []).contains { $0.types.contains(ownType) }
        || board.string(forType: .string)?.hasPrefix(prefix) == true
}
func stored() -> [[String: String]] {
    (board.pasteboardItems ?? []).map { item in Dictionary(uniqueKeysWithValues: item.types.compactMap { type in item.data(forType: type).map { (type.rawValue, $0.base64EncodedString()) } }) }
}
func save(_ items: [[String: String]]) throws {
    try JSONSerialization.data(withJSONObject: items).write(to: file, options: .atomic)
    try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: file.path)
}
switch mode {
case "save":
    try save(stored())
case "watch":
    var seen = -1
    while true {
        let change = board.changeCount
        if change != seen {
            // An app clears the pasteboard first and then writes to it.
            usleep(50_000)
            let own = isOwn(CommandLine.arguments[3])
            let items = stored()
            if board.changeCount == change {
                if !own, !items.isEmpty { try save(items) }
                seen = change
            }
        }
        usleep(100_000)
    }
case "restore":
    let items = try JSONSerialization.jsonObject(with: Data(contentsOf: file)) as! [[String: String]]
    if CommandLine.arguments.count > 3, !isOwn(CommandLine.arguments[3]) {
        try FileManager.default.removeItem(at: file)
        break
    }
    board.clearContents()
    board.writeObjects(items.map { values in let item = NSPasteboardItem(); for (type, encoded) in values { if let data = Data(base64Encoded: encoded) { item.setData(data, forType: NSPasteboard.PasteboardType(type)) } }; return item })
    try FileManager.default.removeItem(at: file)
default:
    exit(2)
}
