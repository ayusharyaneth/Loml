#!/usr/bin/env python3
"""Generate the Deryxen app icon and tray icon from simple vector shapes.

Usage: python3 scripts/make_icon.py   (needs Pillow)
Outputs: assets/icon.ico, assets/icon-256.png, assets/icon-64.png, assets/icon-32.png
"""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "assets"
ASSETS.mkdir(exist_ok=True)
S = 1024  # supersampled working canvas


def lerp(a, b, t):
    return int(round(a + (b - a) * t))


def make_base():
    # Vertical gradient in a rounded square.
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    grad = Image.new("RGBA", (S, S))
    top = (20, 38, 62)
    bottom = (8, 112, 108)
    px = grad.load()
    for y in range(S):
        t = y / (S - 1)
        # Ease the blend so the teal pools at the bottom.
        tt = t ** 1.35
        c = (lerp(top[0], bottom[0], tt), lerp(top[1], bottom[1], tt), lerp(top[2], bottom[2], tt), 255)
        for x in range(S):
            px[x, y] = c
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, S - 1, S - 1], radius=228, fill=255)
    img.paste(grad, (0, 0), mask)

    # Soft top-left highlight.
    glow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    gd = ImageDraw.Draw(glow)
    gd.ellipse([-260, -420, 760, 520], fill=(120, 200, 255, 46))
    glow = glow.filter(ImageFilter.GaussianBlur(120))
    glow.putalpha(Image.composite(glow.getchannel("A"), Image.new("L", (S, S), 0), mask))
    img.alpha_composite(glow)

    # Small mint spark in the top-right.
    spark = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    sd = ImageDraw.Draw(spark)
    sd.ellipse([742, 142, 862, 262], fill=(111, 242, 205, 255))
    sd.ellipse([770, 170, 820, 220], fill=(230, 255, 247, 255))
    img.alpha_composite(spark)

    # Glyph "D": stem plus bowl, cut cleanly from an alpha mask.
    glyph = Image.new("L", (S, S), 0)
    d = ImageDraw.Draw(glyph)
    d.rounded_rectangle([256, 246, 392, 778], radius=42, fill=255)
    d.rounded_rectangle([330, 246, 724, 778], radius=218, fill=255)
    d.rounded_rectangle([392, 354, 622, 670], radius=118, fill=0)
    # Pulse notch through the bowl: a line that reads as "system activity".
    d.line([(388, 512), (474, 512), (512, 444), (560, 580), (598, 512), (636, 512)], fill=0, width=40, joint="curve")
    for x, y in [(388, 512), (474, 512), (512, 444), (560, 580), (598, 512), (636, 512)]:
        d.ellipse([x - 20, y - 20, x + 20, y + 20], fill=0)

    white = Image.new("RGBA", (S, S), (255, 255, 255, 255))
    img.paste(white, (0, 0), glyph)

    # Subtle inner border.
    border = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    bd = ImageDraw.Draw(border)
    bd.rounded_rectangle([10, 10, S - 11, S - 11], radius=220, outline=(255, 255, 255, 40), width=10)
    img.alpha_composite(border)
    return img


def main():
    base = make_base()
    base.resize((256, 256), Image.LANCZOS).save(ASSETS / "icon-256.png")
    base.resize((64, 64), Image.LANCZOS).save(ASSETS / "icon-64.png")
    base.resize((32, 32), Image.LANCZOS).save(ASSETS / "icon-32.png")
    sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    base.save(ASSETS / "icon.ico", format="ICO", sizes=sizes)
    print("Wrote icon.ico, icon-256.png, icon-64.png, icon-32.png")


if __name__ == "__main__":
    main()
