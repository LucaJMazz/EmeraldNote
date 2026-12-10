// Normalise an app icon to the macOS template: 1024 x 1024 transparent
// canvas, 824 x 824 artwork centred, soft drop shadow in the margin.
//
// Usage: swift scripts/make-app-icon.swift <source.png> <output-1024.png>
//
// The source is not stretched or recoloured. Only the already-rounded artwork
// is cropped out of any extra canvas, scaled uniformly, and centred.

import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

func fail(_ message: String) -> Never {
    FileHandle.standardError.write((message + "\n").data(using: .utf8)!)
    exit(1)
}

let arguments = CommandLine.arguments
guard arguments.count == 3 else {
    fail("usage: make-app-icon.swift <source.png> <output-1024.png>")
}

let sourceURL = URL(fileURLWithPath: arguments[1])
let outputURL = URL(fileURLWithPath: arguments[2])

guard let source = CGImageSourceCreateWithURL(sourceURL as CFURL, nil),
      let image = CGImageSourceCreateImageAtIndex(source, 0, nil)
else {
    fail("error: cannot read \(sourceURL.path)")
}

let width = image.width
let height = image.height

// Draw with a top-left origin so the crop rectangle and the alpha scan use the
// same coordinate system.
var pixels = [UInt8](repeating: 0, count: width * height * 4)
guard let scan = CGContext(
    data: &pixels,
    width: width,
    height: height,
    bitsPerComponent: 8,
    bytesPerRow: width * 4,
    space: CGColorSpaceCreateDeviceRGB(),
    bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
) else {
    fail("error: cannot create scan context")
}
scan.translateBy(x: 0, y: CGFloat(height))
scan.scaleBy(x: 1, y: -1)
scan.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))

func alpha(_ x: Int, _ y: Int) -> UInt8 {
    pixels[(y * width + x) * 4 + 3]
}

// Find the solid artwork. A threshold of 128 ignores the soft outer shadow.
var minX = width
var minY = height
var maxX = -1
var maxY = -1
for y in 0..<height {
    for x in 0..<width where alpha(x, y) > 128 {
        if x < minX { minX = x }
        if x > maxX { maxX = x }
        if y < minY { minY = y }
        if y > maxY { maxY = y }
    }
}
guard maxX >= minX, maxY >= minY else {
    fail("error: \(sourceURL.path) has no visible artwork")
}

// The source icon may carry a shadow to one side, which makes the solid
// bounding box wider than it is tall. Use the shorter side so the actual
// rounded square is cropped, not the shadow.
let side = min(maxX - minX + 1, maxY - minY + 1)
let crop = CGRect(x: minX, y: minY, width: side, height: side)
guard let artwork = image.cropping(to: crop) else {
    fail("error: cannot crop artwork")
}

let canvas = 1024
let artworkSide = 824
let margin = (canvas - artworkSide) / 2

guard let context = CGContext(
    data: nil,
    width: canvas,
    height: canvas,
    bitsPerComponent: 8,
    bytesPerRow: 0,
    space: CGColorSpaceCreateDeviceRGB(),
    bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
) else {
    fail("error: cannot create output context")
}

context.interpolationQuality = .high
context.clear(CGRect(x: 0, y: 0, width: canvas, height: canvas))

// The shadow stays inside the 100 px transparent margin.
context.setShadow(
    offset: CGSize(width: 0, height: -8),
    blur: 18,
    color: CGColor(red: 0, green: 0, blue: 0, alpha: 0.28)
)
context.draw(
    artwork,
    in: CGRect(x: margin, y: margin, width: artworkSide, height: artworkSide)
)

guard let output = context.makeImage() else {
    fail("error: cannot create output image")
}
guard let destination = CGImageDestinationCreateWithURL(
    outputURL as CFURL,
    UTType.png.identifier as CFString,
    1,
    nil
) else {
    fail("error: cannot create \(outputURL.path)")
}
CGImageDestinationAddImage(destination, output, nil)
guard CGImageDestinationFinalize(destination) else {
    fail("error: cannot write \(outputURL.path)")
}

print("icon: \(outputURL.path) (\(canvas)x\(canvas), artwork \(artworkSide)x\(artworkSide), source \(width)x\(height))")
