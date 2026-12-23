#!/usr/bin/env swift
// Regenerate the shared Dock and bundle icon: swift scripts/render-icon.swift
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

let size = 1024
let colorSpace = CGColorSpace(name: CGColorSpace.sRGB)!
let context = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8,
                        bytesPerRow: size * 4, space: colorSpace,
                        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
context.translateBy(x: 0, y: CGFloat(size))
context.scaleBy(x: 1, y: -1)

func rgb(_ hex: UInt32, alpha: CGFloat = 1) -> CGColor {
    CGColor(srgbRed: CGFloat((hex >> 16) & 255) / 255,
            green: CGFloat((hex >> 8) & 255) / 255,
            blue: CGFloat(hex & 255) / 255, alpha: alpha)
}

func path(_ points: [(CGFloat, CGFloat)], closed: Bool = false) -> CGPath {
    let path = CGMutablePath()
    path.move(to: CGPoint(x: points[0].0, y: points[0].1))
    for (x, y) in points.dropFirst() { path.addLine(to: CGPoint(x: x, y: y)) }
    if closed { path.closeSubpath() }
    return path
}

func fill(_ points: [(CGFloat, CGFloat)], _ color: UInt32) {
    context.addPath(path(points, closed: true))
    context.setFillColor(rgb(color))
    context.fillPath()
}

func stroke(_ points: [(CGFloat, CGFloat)], _ color: UInt32, _ width: CGFloat, alpha: CGFloat = 1) {
    context.addPath(path(points))
    context.setStrokeColor(rgb(color, alpha: alpha))
    context.setLineWidth(width)
    context.strokePath()
}

let tile = CGPath(roundedRect: CGRect(x: 96, y: 96, width: 832, height: 832),
                  cornerWidth: 188, cornerHeight: 188, transform: nil)
context.saveGState()
context.setShadow(offset: CGSize(width: 0, height: 14), blur: 32, color: rgb(0x000822, alpha: 0.62))
context.addPath(tile)
context.setFillColor(rgb(0x0B1828))
context.fillPath()
context.restoreGState()
context.saveGState()
context.addPath(tile)
context.clip()
let gradient = CGGradient(colorsSpace: colorSpace, colors: [rgb(0x1B3950), rgb(0x0B1527)] as CFArray,
                          locations: [0, 1])!
context.drawLinearGradient(gradient, start: CGPoint(x: 150, y: 100), end: CGPoint(x: 840, y: 910), options: [])
context.addPath(tile)
context.setStrokeColor(rgb(0x50738A, alpha: 0.48))
context.setLineWidth(4)
context.strokePath()
context.restoreGState()

// A chamfered solid with a thin orange sketch plane underneath it.
context.setLineCap(.round)
context.setLineJoin(.round)
stroke([(265, 676), (512, 800), (759, 676)], 0xFFA959, 16)
fill([(275, 405), (512, 278), (749, 405), (512, 532)], 0x92E8FD)
fill([(275, 405), (512, 532), (512, 720), (275, 593)], 0x3C9FCC)
fill([(512, 532), (749, 405), (749, 593), (512, 720)], 0x17628C)
stroke([(275, 405), (512, 278), (749, 405), (749, 593), (512, 720), (275, 593), (275, 405)], 0x091725, 13)
stroke([(283, 409), (512, 532), (741, 409)], 0xC9F6FF, 8)
stroke([(512, 540), (512, 708)], 0x76CBEC, 8, alpha: 0.8)
fill([(371, 402), (512, 326), (653, 402), (512, 478)], 0x3279A1)
fill([(393, 402), (512, 338), (631, 402), (512, 465)], 0x173F5C)
stroke([(393, 402), (512, 465), (631, 402)], 0x58BEDC, 6)

let output = CommandLine.arguments.dropFirst().first ?? "crates/app/assets/scadence.png"
let url = URL(fileURLWithPath: output)
try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
let destination = CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil)!
CGImageDestinationAddImage(destination, context.makeImage()!, nil)
precondition(CGImageDestinationFinalize(destination), "Could not write \(output)")
