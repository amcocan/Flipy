#!/usr/bin/env swift
// Renders Flipy's artwork from assets/Flipy02.svg:
//
//   packaging/AppIcon.icns   app icon: Finder, Login Items, Accessibility list
//   assets/icon.png          512 px PNG of the app icon
//   assets/social-card.png   1280×640 README banner and GitHub social preview
//
// Run from the repo root:  swift scripts/make-art.swift   (macOS 13+)
//
// The menu-bar icon in src/icon.rs reads the same SVG.

import AppKit

let root = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)

func rgb(_ r: CGFloat, _ g: CGFloat, _ b: CGFloat, _ a: CGFloat = 1) -> NSColor {
    NSColor(srgbRed: r / 255, green: g / 255, blue: b / 255, alpha: a)
}

let accent = rgb(255, 0, 47)
let paper = rgb(246, 244, 238)

/// The penguin: black and white on transparency, in a 1080-unit square.
let penguinURL = root.appendingPathComponent("assets/Flipy02.svg")
guard let penguin = NSImage(contentsOf: penguinURL), penguin.isValid else {
    fatalError("Can't load \(penguinURL.path). Run this from the repo root.")
}

/// The penguin with its black parts in the accent red.
let redPenguin: NSImage = {
    let black = ".cls-1{fill:#000000}"
    guard let svg = try? String(contentsOf: penguinURL, encoding: .utf8), svg.contains(black),
        let image = NSImage(data: Data(svg.replacingOccurrences(of: black, with: ".cls-1{fill:#ff002f}").utf8))
    else {
        fatalError("Can't recolor \(penguinURL.path): expected the style \(black)")
    }
    return image
}()

/// The app icon on Apple's 1024-point grid: an 824-point rounded square
/// with a 100-point margin for the shadow.
func drawIcon(_ ctx: CGContext) {
    let tile = CGRect(x: 100, y: 100, width: 824, height: 824)
    let shape = CGPath(roundedRect: tile, cornerWidth: 185, cornerHeight: 185, transform: nil)

    ctx.saveGState()
    // Shadows ignore the context's transform, so scale them by hand.
    let scale = ctx.ctm.a
    ctx.setShadow(offset: CGSize(width: 0, height: -10 * scale), blur: 24 * scale, color: NSColor(white: 0, alpha: 0.35).cgColor)
    ctx.setFillColor(NSColor.white.cgColor)
    ctx.addPath(shape)
    ctx.fillPath()
    ctx.restoreGState()

    // A hairline edge keeps the white tile visible on light backgrounds.
    ctx.setStrokeColor(NSColor(white: 0, alpha: 0.14).cgColor)
    ctx.setLineWidth(4)
    ctx.addPath(CGPath(roundedRect: tile.insetBy(dx: 2, dy: 2), cornerWidth: 183, cornerHeight: 183, transform: nil))
    ctx.strokePath()

    let side: CGFloat = 1080 * 0.62
    penguin.draw(in: CGRect(x: 512 - side / 2, y: 512 - side / 2, width: side, height: side))
}

func render(width: Int, height: Int, to url: URL, _ draw: (CGContext) -> Void) {
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: width, pixelsHigh: height,
        bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
        colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    rep.size = NSSize(width: width, height: height)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    NSGraphicsContext.current!.imageInterpolation = .high
    draw(NSGraphicsContext.current!.cgContext)
    NSGraphicsContext.restoreGraphicsState()
    try! rep.representation(using: .png, properties: [:])!.write(to: url)
}

func renderIcon(pixels: Int, to url: URL) {
    render(width: pixels, height: pixels, to: url) { ctx in
        ctx.scaleBy(x: CGFloat(pixels) / 1024, y: CGFloat(pixels) / 1024)
        drawIcon(ctx)
    }
}

/// Draws one line of text with its baseline starting at `point`.
func drawText(
    _ ctx: CGContext, _ text: String, at point: CGPoint, size: CGFloat, weight: NSFont.Weight,
    color: NSColor, kern: CGFloat = 0
) {
    let attrs: [NSAttributedString.Key: Any] = [
        .font: NSFont.systemFont(ofSize: size, weight: weight),
        .foregroundColor: color,
        .kern: kern,
    ]
    ctx.textPosition = point
    CTLineDraw(CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: attrs)), ctx)
}

/// The name beside a colony of penguins, one of them red and upside down.
func drawSocialCard(_ ctx: CGContext) {
    ctx.setFillColor(paper.cgColor)
    ctx.fill(CGRect(x: 0, y: 0, width: 1280, height: 640))

    let side: CGFloat = 104, spacing: CGFloat = 124
    let square = CGRect(x: -side / 2, y: -side / 2, width: side, height: side)
    for row in 0..<5 {
        for column in 0..<5 {
            let flipped = row == 2 && column == 1
            ctx.saveGState()
            ctx.translateBy(x: 700 + CGFloat(column) * spacing, y: 568 - CGFloat(row) * spacing)
            if flipped { ctx.scaleBy(x: 1, y: -1) }
            (flipped ? redPenguin : penguin).draw(in: square)
            ctx.restoreGState()
        }
    }

    drawText(ctx, "Flipy", at: CGPoint(x: 72, y: 330), size: 170, weight: .heavy, color: .black, kern: -5)
    drawText(ctx, "Reverse scrolling", at: CGPoint(x: 80, y: 242), size: 48, weight: .semibold, color: .black)
    drawText(ctx, "for mice only.", at: CGPoint(x: 80, y: 182), size: 48, weight: .semibold, color: accent)
}

let fm = FileManager.default
let assets = root.appendingPathComponent("assets")
try! fm.createDirectory(at: assets, withIntermediateDirectories: true)

// Each size is drawn from vectors rather than downscaled, so 16 px stays crisp.
let iconset = fm.temporaryDirectory.appendingPathComponent("Flipy-\(getpid()).iconset")
try! fm.createDirectory(at: iconset, withIntermediateDirectories: true)
for points in [16, 32, 128, 256, 512] {
    renderIcon(pixels: points, to: iconset.appendingPathComponent("icon_\(points)x\(points).png"))
    renderIcon(pixels: points * 2, to: iconset.appendingPathComponent("icon_\(points)x\(points)@2x.png"))
}
let icns = root.appendingPathComponent("packaging/AppIcon.icns")
let iconutil = Process()
iconutil.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
iconutil.arguments = ["-c", "icns", "-o", icns.path, iconset.path]
try! iconutil.run()
iconutil.waitUntilExit()
try? fm.removeItem(at: iconset)
guard iconutil.terminationStatus == 0 else { fatalError("iconutil failed") }

renderIcon(pixels: 512, to: assets.appendingPathComponent("icon.png"))
render(width: 1280, height: 640, to: assets.appendingPathComponent("social-card.png"), drawSocialCard)

print("Wrote packaging/AppIcon.icns, assets/icon.png, assets/social-card.png")
