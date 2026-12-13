// Dựng icon dịch vụ từ logo Simple Icons (CC0): swift tools/brand-icons.swift <thư mục svg> <thư mục ra>
// Bản "gốc": nền trắng + logo màu hãng. Bản biến thể (shop/seller/business/OA): nền màu hãng + logo trắng.
import AppKit

let args = CommandLine.arguments
let src = URL(fileURLWithPath: args[1]), out = URL(fileURLWithPath: args[2])

// (file ra, slug svg, màu hãng, biến thể?)
let items: [(String, String, String, Bool)] = [
    ("discord", "discord", "5865F2", false), ("facebook", "facebook", "0866FF", false),
    ("gmail", "gmail", "EA4335", false), ("google-calendar", "googlecalendar", "4285F4", false),
    ("instagram", "instagram", "E4405F", false), ("linkedin", "linkedin", "0A66C2", false),
    ("messenger", "messenger", "0099FF", false), ("meta-business", "meta", "0467DF", true),
    ("outlook", "microsoftoutlook", "0078D4", false), ("shopee-seller", "shopee", "EE4D2D", true),
    ("slack", "slack", "4A154B", false), ("teams", "microsoftteams", "6264A7", false),
    ("telegram", "telegram", "26A5E4", false), ("threads", "threads", "000000", false),
    ("tiktok", "tiktok", "000000", false), ("tiktok-shop", "tiktok", "FE2C55", true),
    ("whatsapp", "whatsapp", "25D366", false), ("x", "x", "000000", false),
    ("youtube", "youtube", "FF0000", false), ("zalo", "zalo", "0068FF", false),
    ("zalo-oa", "zalo", "0068FF", true),
]

func color(_ hex: String) -> NSColor {
    let v = UInt32(hex, radix: 16)!
    return NSColor(srgbRed: CGFloat((v >> 16) & 255) / 255, green: CGFloat((v >> 8) & 255) / 255, blue: CGFloat(v & 255) / 255, alpha: 1)
}

for (name, slug, hex, variant) in items {
    var svg = try! String(contentsOf: src.appendingPathComponent("\(slug).svg"), encoding: .utf8)
    let fill = variant ? "FFFFFF" : hex
    svg = svg.replacingOccurrences(of: "<svg ", with: "<svg width=\"512\" height=\"512\" fill=\"#\(fill)\" ")
    svg = svg.replacingOccurrences(of: "<path ", with: "<path fill=\"#\(fill)\" ")
    guard let logo = NSImage(data: svg.data(using: .utf8)!) else { print("không đọc được \(slug)"); continue }
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 256, pixelsHigh: 256, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    (variant ? color(hex) : NSColor.white).setFill()
    NSRect(x: 0, y: 0, width: 256, height: 256).fill()
    let s: CGFloat = 148, o = (256 - s) / 2
    logo.draw(in: NSRect(x: o, y: o, width: s, height: s))
    NSGraphicsContext.restoreGraphicsState()
    try! rep.representation(using: .png, properties: [:])!.write(to: out.appendingPathComponent("service-\(name).png"))
    print("ok \(name)")
}
