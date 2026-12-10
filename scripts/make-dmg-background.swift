#!/usr/bin/env swift
// Draw the Finder background used by the Emerald Note DMG.
//
// Usage: swift scripts/make-dmg-background.swift <output.png>
//
// The image is drawn at 2x and given a 144 dpi size, so Finder renders it at
// 660 x 400 points on both ordinary and Retina displays.

import AppKit
import Foundation

guard CommandLine.arguments.count == 2 else {
    FileHandle.standardError.write(Data("usage: make-dmg-background.swift <output.png>\n".utf8))
    exit(2)
}

let outputURL = URL(fileURLWithPath: CommandLine.arguments[1])
let pointSize = NSSize(width: 660, height: 400)
let scale: CGFloat = 2
let pixelWidth = Int(pointSize.width * scale)
let pixelHeight = Int(pointSize.height * scale)

guard let rep = NSBitmapImageRep(
    bitmapDataPlanes: nil,
    pixelsWide: pixelWidth,
    pixelsHigh: pixelHeight,
    bitsPerSample: 8,
    samplesPerPixel: 4,
    hasAlpha: true,
    isPlanar: false,
    colorSpaceName: .deviceRGB,
    bytesPerRow: 0,
    bitsPerPixel: 0
) else {
    FileHandle.standardError.write(Data("could not create bitmap\n".utf8))
    exit(1)
}
rep.size = pointSize

guard let context = NSGraphicsContext(bitmapImageRep: rep) else {
    FileHandle.standardError.write(Data("could not create graphics context\n".utf8))
    exit(1)
}

NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = context
context.shouldAntialias = true

let bounds = NSRect(origin: .zero, size: pointSize)
let background = NSColor(
    calibratedRed: 0.958,
    green: 0.984,
    blue: 0.968,
    alpha: 1.0
)
background.setFill()
bounds.fill()

// A soft emerald wash at the top.
let top = NSColor(calibratedRed: 0.835, green: 0.945, blue: 0.875, alpha: 1.0)
let fade = NSGradient(starting: top, ending: background)
fade?.draw(in: NSRect(x: 0, y: 300, width: pointSize.width, height: 100), angle: 90)

// Faint circles behind the two icon positions keep the layout balanced.
func drawHalo(centerX: CGFloat) {
    let halo = NSBezierPath(
        ovalIn: NSRect(x: centerX - 82, y: 128, width: 164, height: 164)
    )
    NSColor(calibratedRed: 0.760, green: 0.900, blue: 0.805, alpha: 0.30).setFill()
    halo.fill()
}
drawHalo(centerX: 165)
drawHalo(centerX: 495)

func centeredText(
    _ text: String,
    centerX: CGFloat,
    baselineY: CGFloat,
    font: NSFont,
    color: NSColor
) {
    let attributes: [NSAttributedString.Key: Any] = [
        .font: font,
        .foregroundColor: color,
    ]
    let size = (text as NSString).size(withAttributes: attributes)
    (text as NSString).draw(
        at: NSPoint(x: centerX - size.width / 2, y: baselineY),
        withAttributes: attributes
    )
}

let titleColor = NSColor(calibratedRed: 0.105, green: 0.350, blue: 0.220, alpha: 1.0)
let arrowColor = NSColor(calibratedRed: 0.255, green: 0.600, blue: 0.365, alpha: 1.0)

centeredText(
    "Emerald Note",
    centerX: pointSize.width / 2,
    baselineY: 326,
    font: .systemFont(ofSize: 25, weight: .semibold),
    color: titleColor
)

// Arrow between the app and the Applications shortcut.
let arrowY: CGFloat = 205
let arrowStart = NSPoint(x: 258, y: arrowY)
let arrowEnd = NSPoint(x: 402, y: arrowY)
let arrow = NSBezierPath()
arrow.lineWidth = 5
arrow.lineCapStyle = .round
arrow.move(to: arrowStart)
arrow.line(to: arrowEnd)
arrowColor.setStroke()
arrow.stroke()

let head = NSBezierPath()
head.lineWidth = 5
head.lineCapStyle = .round
head.lineJoinStyle = .round
head.move(to: NSPoint(x: arrowEnd.x - 15, y: arrowEnd.y + 13))
head.line(to: arrowEnd)
head.line(to: NSPoint(x: arrowEnd.x - 15, y: arrowEnd.y - 13))
arrowColor.setStroke()
head.stroke()

centeredText(
    "Drag to Applications",
    centerX: pointSize.width / 2,
    baselineY: 150,
    font: .systemFont(ofSize: 15, weight: .medium),
    color: titleColor.withAlphaComponent(0.82)
)

NSGraphicsContext.restoreGraphicsState()

guard let png = rep.representation(using: .png, properties: [:]) else {
    FileHandle.standardError.write(Data("could not encode PNG\n".utf8))
    exit(1)
}

try FileManager.default.createDirectory(
    at: outputURL.deletingLastPathComponent(),
    withIntermediateDirectories: true
)
try png.write(to: outputURL)
print("background: \(outputURL.path) (\(pixelWidth)x\(pixelHeight) at 144 dpi)")
