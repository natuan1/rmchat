#!/usr/bin/env python3
"""Sinh toàn bộ tài nguyên hình ảnh của RMChat.

Chạy: python3 tools/gen-assets.py   (từ thư mục gốc của repo)

Mọi thứ trong assets/ đều do script này vẽ ra, không lấy từ gói của bên nào
khác. Icon dịch vụ là ô màu + chữ lồng, cố ý KHÔNG mô phỏng logo của các
dịch vụ: màu thương hiệu lo phần nhận diện, chữ lồng lo phần phân biệt.

Cần: Pillow, và iconutil (có sẵn trên macOS) để đóng .icns.
"""

import pathlib
import shutil
import subprocess
import sys

from PIL import Image, ImageDraw, ImageFont

ROOT = pathlib.Path(__file__).resolve().parent.parent
ASSETS = ROOT / "assets"
SERVICES = ASSETS / "services"

SF_ROUNDED = "/System/Library/Fonts/SFNSRounded.ttf"
TILE = 256          # cạnh ảnh icon dịch vụ xuất ra
SS = 4              # hệ số siêu lấy mẫu khi vẽ


# ---------- tiện ích vẽ ----------

def font_bold(size):
    f = ImageFont.truetype(SF_ROUNDED, size)
    try:
        f.set_variation_by_name("Bold")
    except Exception:
        pass
    return f


def lighten(rgb, amount):
    return tuple(min(255, round(c + (255 - c) * amount)) for c in rgb)


def gradient(size, stops, diagonal=True):
    """Ảnh chuyển màu dọc (hoặc chéo) từ danh sách màu stops."""
    w = h = size
    img = Image.new("RGB", (1, h))
    px = img.load()
    n = len(stops) - 1
    for y in range(h):
        t = y / max(1, h - 1) * n
        i = min(int(t), n - 1)
        f = t - i
        a, b = stops[i], stops[i + 1]
        px[0, y] = tuple(round(a[k] + (b[k] - a[k]) * f) for k in range(3))
    img = img.resize((w, h), Image.BILINEAR)
    if diagonal:
        # Nghiêng nhẹ cho đỡ phẳng: xoay rồi cắt lại đúng khung.
        img = img.resize((w * 2, h * 2), Image.BICUBIC).rotate(
            -20, resample=Image.BICUBIC, expand=False
        ).crop((w // 2, h // 2, w * 2 - w // 2, h * 2 - h // 2)).resize((w, h), Image.LANCZOS)
    return img


def squircle_mask(size, inset=0.0, n=4.3):
    """Mặt nạ superellipse — dáng bo góc của macOS, mượt hơn bo tròn thường."""
    s = size * SS
    m = Image.new("L", (s, s), 0)
    d = ImageDraw.Draw(m)
    pad = s * inset
    a = (s - 2 * pad) / 2
    cx = cy = s / 2
    # Vẽ theo từng dòng quét: |x/a|^n + |y/a|^n = 1  ->  x = a*(1-|y/a|^n)^(1/n)
    for y in range(int(cy - a), int(cy + a) + 1):
        dy = abs((y - cy) / a)
        if dy > 1:
            continue
        dx = (1 - dy ** n) ** (1 / n)
        d.line([(cx - a * dx, y), (cx + a * dx, y)], fill=255)
    return m.resize((size, size), Image.LANCZOS)


def draw_text_centered(img, text, font, fill, dy=0):
    d = ImageDraw.Draw(img)
    box = d.textbbox((0, 0), text, font=font)
    x = (img.width - (box[2] - box[0])) / 2 - box[0]
    y = (img.height - (box[3] - box[1])) / 2 - box[1] + dy
    d.text((x, y), text, font=font, fill=fill)


def fit_font(text, target_w, start):
    """Lớn nhất mà vẫn nằm lọt trong target_w."""
    probe = Image.new("L", (10, 10))
    d = ImageDraw.Draw(probe)
    size = start
    while size > 8:
        f = font_bold(size)
        box = d.textbbox((0, 0), text, font=f)
        if box[2] - box[0] <= target_w:
            return f
        size -= 2
    return font_bold(size)


# ---------- icon dịch vụ ----------
# (phần đuôi tên file, chữ lồng, các điểm dừng màu nền)
SERVICES_SPEC = [
    ("discord",       "D",  [(0x5B, 0x6B, 0xF5), (0x44, 0x4E, 0xD8)]),
    ("facebook",      "F",  [(0x18, 0x77, 0xF2), (0x0A, 0x5A, 0xD4)]),
    ("gmail",         "G",  [(0xEA, 0x43, 0x35), (0xC5, 0x29, 0x1D)]),
    ("google-calendar", "C", [(0x2E, 0x85, 0xF0), (0x15, 0x63, 0xC9)]),
    ("instagram",     "Ig", [(0xF5, 0x85, 0x29), (0xDD, 0x2A, 0x7B), (0x81, 0x34, 0xAF)]),
    ("lark",          "Lk", [(0x00, 0xD6, 0xB9), (0x00, 0xA8, 0xA0)]),
    ("lazada-seller", "Lz", [(0x2B, 0x2F, 0x8E), (0x0F, 0x14, 0x6D)]),
    ("linkedin",      "Li", [(0x0A, 0x80, 0xD8), (0x07, 0x5A, 0xA8)]),
    ("messenger",     "Me", [(0x00, 0xB2, 0xFF), (0x00, 0x6A, 0xFF), (0x7A, 0x3D, 0xF5)]),
    ("meta-business", "Mb", [(0x1D, 0x7A, 0xE8), (0x06, 0x55, 0xC4)]),
    ("outlook",       "O",  [(0x2A, 0x82, 0xCE), (0x0F, 0x5B, 0x9E)]),
    ("pancake",       "P",  [(0xFF, 0x72, 0x4C), (0xF0, 0x44, 0x2E)]),
    ("shopee-seller", "Sh", [(0xFF, 0x6B, 0x3D), (0xEE, 0x4D, 0x2D)]),
    ("slack",         "Sl", [(0x6B, 0x2E, 0x6C), (0x4A, 0x15, 0x4B)]),
    ("teams",         "Tm", [(0x6B, 0x73, 0xD8), (0x46, 0x4E, 0xB8)]),
    ("telegram",      "Tg", [(0x3C, 0xBE, 0xFA), (0x00, 0x88, 0xCC)]),
    ("threads",       "Th", [(0x3A, 0x3A, 0x3C), (0x18, 0x18, 0x1A)]),
    ("tiktok-shop",   "Ts", [(0xFF, 0x4E, 0x6E), (0xE0, 0x19, 0x43)]),
    ("tiktok",        "Tt", [(0x32, 0x32, 0x36), (0x14, 0x14, 0x16)]),
    ("whatsapp",      "Wa", [(0x3B, 0xE0, 0x7B), (0x1E, 0xA8, 0x53)]),
    ("x",             "X",  [(0x34, 0x34, 0x38), (0x16, 0x18, 0x1C)]),
    ("youtube",       "Yt", [(0xFF, 0x3D, 0x3D), (0xD5, 0x00, 0x00)]),
    ("zalo-oa",       "Oa", [(0x2B, 0x7A, 0xFF), (0x00, 0x3E, 0xA8)]),
    ("zalo",          "Z",  [(0x3D, 0x92, 0xFF), (0x00, 0x68, 0xFF)]),
]


def gen_service_icons():
    SERVICES.mkdir(parents=True, exist_ok=True)
    for sid, mono, stops in SERVICES_SPEC:
        # Ảnh vuông kín khung: bo góc do CSS lo (border-radius 9px ở rail).
        img = gradient(TILE, stops).convert("RGBA")

        # Ánh sáng nhẹ từ trên xuống cho đỡ bẹt.
        gloss = Image.new("L", (1, TILE))
        gp = gloss.load()
        for y in range(TILE):
            gp[0, y] = int(26 * max(0.0, 1 - y / (TILE * 0.62)))
        sheen = Image.new("RGBA", (TILE, TILE), (255, 255, 255, 255))
        sheen.putalpha(gloss.resize((TILE, TILE), Image.BILINEAR))
        img = Image.alpha_composite(img, sheen)

        target = TILE * (0.46 if len(mono) == 1 else 0.60)
        font = fit_font(mono, target, int(TILE * (0.60 if len(mono) == 1 else 0.44)))
        draw_text_centered(img, mono, font, (255, 255, 255, 255))

        img.convert("RGB").save(SERVICES / f"service-{sid}.png")
    print(f"  {len(SERVICES_SPEC)} icon dịch vụ -> assets/services/")


# ---------- glyph dự phòng (dịch vụ lạ) ----------

GLYPH_SVG = """<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 36 36" width="36" height="36">\
<path fill="#8E8E93" d="M18 5c7.18 0 13 4.7 13 10.5S25.18 26 18 26c-1.3 0-2.56-.15-3.74-.44\
l-6.03 3.02a.6.6 0 0 1-.86-.62l.7-4.8C5.5 21.26 5 18.98 5 15.5 5 9.7 10.82 5 18 5Z"/>\
<circle fill="#fff" cx="12.4" cy="15.4" r="1.75"/>\
<circle fill="#fff" cx="18" cy="15.4" r="1.75"/>\
<circle fill="#fff" cx="23.6" cy="15.4" r="1.75"/></svg>
"""


def gen_glyph():
    (ASSETS / "menubar-glyph.svg").write_text(GLYPH_SVG, encoding="utf-8")
    print("  glyph dự phòng -> assets/menubar-glyph.svg")


# ---------- icon ứng dụng ----------

def bubble_mask(size, box, radius, tail=None):
    """Mặt nạ một bong bóng chat bo tròn, có thể kèm đuôi."""
    m = Image.new("L", (size, size), 0)
    d = ImageDraw.Draw(m)
    d.rounded_rectangle(box, radius=radius, fill=255)
    if tail:
        d.polygon(tail, fill=255)
    return m


def app_icon_image(size):
    """Icon ứng dụng: squircle gradient xanh-tím + hai bong bóng chat chồng nhau."""
    s = size * SS
    # Nền gradient, cắt theo squircle chiếm 824/1024 khung như lưới của Apple.
    bg = gradient(
        s, [(0x16, 0x8F, 0xFF), (0x0A, 0x6B, 0xF5), (0x5E, 0x5C, 0xE6)]
    ).convert("RGBA")
    body = squircle_mask(s, inset=(1 - 824 / 1024) / 2)
    tile = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    tile.paste(bg, (0, 0), body)

    # Bong bóng sau: nhỏ hơn, lệch lên phải, trắng mờ.
    back = bubble_mask(
        s,
        (s * 0.47, s * 0.235, s * 0.78, s * 0.495),
        radius=s * 0.080,
    )
    layer = Image.new("RGBA", (s, s), (255, 255, 255, 255))
    layer.putalpha(back.point(lambda v: int(v * 0.42)))
    tile = Image.alpha_composite(tile, layer)

    # Bong bóng trước: to, lệch xuống trái, có đuôi; ba chấm được khoét rỗng
    # để lộ gradient bên dưới.
    front = bubble_mask(
        s,
        (s * 0.22, s * 0.40, s * 0.62, s * 0.70),
        radius=s * 0.095,
        tail=[(s * 0.30, s * 0.685), (s * 0.30, s * 0.80), (s * 0.44, s * 0.695)],
    )
    dots = ImageDraw.Draw(front)
    for i, fx in enumerate((0.305, 0.405, 0.505)):
        cx, cy, r = s * fx, s * 0.55, s * 0.028
        dots.ellipse([cx - r, cy - r, cx + r, cy + r], fill=0)
    layer = Image.new("RGBA", (s, s), (255, 255, 255, 255))
    layer.putalpha(front)
    tile = Image.alpha_composite(tile, layer)

    return tile.resize((size, size), Image.LANCZOS)


def gen_app_icon():
    iconset = ASSETS / "AppIcon.iconset"
    if iconset.exists():
        shutil.rmtree(iconset)
    iconset.mkdir(parents=True)

    master = app_icon_image(1024)
    for base in (16, 32, 128, 256, 512):
        for scale in (1, 2):
            px = base * scale
            name = f"icon_{base}x{base}{'@2x' if scale == 2 else ''}.png"
            master.resize((px, px), Image.LANCZOS).save(iconset / name)

    out = ASSETS / "AppIcon.icns"
    subprocess.run(["iconutil", "-c", "icns", str(iconset), "-o", str(out)], check=True)
    shutil.rmtree(iconset)
    print(f"  icon ứng dụng -> assets/AppIcon.icns ({out.stat().st_size // 1024} KB)")


def main():
    if not pathlib.Path(SF_ROUNDED).exists():
        sys.exit(f"thiếu font {SF_ROUNDED}")
    print("Sinh tài nguyên RMChat:")
    gen_service_icons()
    gen_glyph()
    gen_app_icon()
    print("Xong.")


if __name__ == "__main__":
    main()
