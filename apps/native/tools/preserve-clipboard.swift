import AppKit
// Backups hold the real clipboard (possibly secrets): create every file owner-only from the start.
umask(0o077)
let file = URL(fileURLWithPath: CommandLine.arguments[2])
let board = NSPasteboard.general
if CommandLine.arguments[1] == "save" {
    let items = (board.pasteboardItems ?? []).map { item in Dictionary(uniqueKeysWithValues: item.types.compactMap { type in item.data(forType: type).map { (type.rawValue, $0.base64EncodedString()) } }) }
    try JSONSerialization.data(withJSONObject: items).write(to: file, options: .atomic)
    try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: file.path)
} else {
    let items = try JSONSerialization.jsonObject(with: Data(contentsOf: file)) as! [[String: String]]
    board.clearContents()
    board.writeObjects(items.map { values in let item = NSPasteboardItem(); for (type, encoded) in values { if let data = Data(base64Encoded: encoded) { item.setData(data, forType: NSPasteboard.PasteboardType(type)) } }; return item })
    try FileManager.default.removeItem(at: file)
}
