#!/usr/bin/env python3
"""Ghép icon ứng dụng thật (Dashboard Icons, PNG màu nền trong suốt) vào ô 256x256.

    python3 tools/app-icons.py <thư mục png> assets/services

Chỉ ghi đè các dịch vụ có trong bảng; shopee-seller, tiktok-shop, zalo-oa, lazada-seller và
pancake giữ nguyên (xem README "Ghi chú tài nguyên"). Cần Pillow.
"""
import sys
from pathlib import Path
from PIL import Image

src, out = Path(sys.argv[1]), Path(sys.argv[2])
# (file ra, file nguồn, tỉ lệ so với ô). Logo đã là ô bo góc thì phủ gần kín.
ITEMS = [
    ("discord", "discord", .74), ("facebook", "facebook", .80), ("gmail", "gmail", .72),
    ("google-calendar", "google-calendar", .80), ("instagram", "instagram", 1.0),
    ("lark", "lark", .74), ("linkedin", "linkedin", 1.0), ("messenger", "facebook-messenger", .80),
    ("meta-business", "meta", .74), ("outlook", "microsoft-outlook", .76), ("slack", "slack", .72),
    ("teams", "microsoft-teams", .76), ("telegram", "telegram", .80), ("threads", "threads", .66),
    ("tiktok", "tiktok", .66), ("whatsapp", "whatsapp", .80), ("x", "x", .80),
    ("youtube", "youtube", .78), ("zalo", "zalo", 1.0),
]
for name, file, scale in ITEMS:
    logo = Image.open(src / f"{file}.png").convert("RGBA")
    size = round(256 * scale)
    logo.thumbnail((size, size), Image.LANCZOS)
    tile = Image.new("RGBA", (256, 256), (255, 255, 255, 255))
    tile.alpha_composite(logo, ((256 - logo.width) // 2, (256 - logo.height) // 2))
    tile.convert("RGB").save(out / f"service-{name}.png")
    print("ok", name)
