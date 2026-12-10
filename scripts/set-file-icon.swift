// Give a DMG (or any file) the same custom icon as the app.
//
// Usage: swift scripts/set-file-icon.swift <icon.icns> <target-file>
//
// macOS normally shows a generic disk-image icon for a .dmg. This stores the
// app icon on the file itself, so Finder shows it before the image is mounted.

import AppKit

let arguments = CommandLine.arguments
guard arguments.count == 3 else {
    FileHandle.standardError.write("usage: set-file-icon.swift <icon.icns> <target-file>\n".data(using: .utf8)!)
    exit(1)
}

let iconPath = arguments[1]
let targetPath = arguments[2]

guard let icon = NSImage(contentsOfFile: iconPath) else {
    FileHandle.standardError.write("error: cannot read \(iconPath)\n".data(using: .utf8)!)
    exit(1)
}

if !NSWorkspace.shared.setIcon(icon, forFile: targetPath, options: []) {
    FileHandle.standardError.write("error: could not set icon on \(targetPath)\n".data(using: .utf8)!)
    exit(1)
}
