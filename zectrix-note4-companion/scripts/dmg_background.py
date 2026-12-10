#!/usr/bin/env python3
"""Draws the DMG window background (an arrow from the app to Applications, and what to do when
macOS blocks the first launch) at 1x and 2x into src-tauri/dmg/. Needs Pillow; the PNGs are
committed, so building the DMG does not.

    python3 scripts/dmg_background.py

The layout must match scripts/dmg_settings.py (window size and icon positions).
"""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "src-tauri" / "dmg"
FONT = ROOT / "src-tauri" / "assets" / "fonts" / "NotoSansCJKsc-Regular.otf"
FONT_BOLD = ROOT / "src-tauri" / "assets" / "fonts" / "NotoSansCJKsc-Bold.otf"

W, H = 560, 360          # window content size, points (dmg_settings.py)
APP_X, APPS_X, ICON_Y = 150, 410, 150
ICON = 96

BG = (247, 243, 236)
INK = (74, 60, 48)
MUTED = (140, 124, 108)
ACCENT = (178, 58, 52)
LINE = (226, 216, 202)


def draw(scale: int) -> Image.Image:
    s = scale
    im = Image.new("RGB", (W * s, H * s), BG)
    d = ImageDraw.Draw(im)
    f = lambda size, bold=False: ImageFont.truetype(str(FONT_BOLD if bold else FONT), size * s)

    # Heading
    d.text((W * s / 2, 46 * s), "把左边的 App 拖到右边的文件夹，就装好了", font=f(15, True), fill=INK, anchor="mm")

    # Arrow between the icons
    x0 = APP_X + ICON / 2 + 18
    x1 = APPS_X - ICON / 2 - 18
    y = ICON_Y
    w = 5
    d.line([(x0 * s, y * s), ((x1 - 12) * s, y * s)], fill=ACCENT, width=w * s)
    for cx in (x0,):
        r = w / 2
        d.ellipse([(cx - r) * s, (y - r) * s, (cx + r) * s, (y + r) * s], fill=ACCENT)
    d.polygon([((x1 - 20) * s, (y - 13) * s), (x1 * s, y * s), ((x1 - 20) * s, (y + 13) * s)], fill=ACCENT)
    d.text(((x0 + x1) / 2 * s, (y - 24) * s), "拖过去", font=f(13), fill=ACCENT, anchor="mm")

    # Footer: the first launch
    d.line([(32 * s, 272 * s), ((W - 32) * s, 272 * s)], fill=LINE, width=max(1, s))
    d.text((W * s / 2, 296 * s), "第一次打开时，如果提示「无法验证开发者」或「Apple 无法检查」：",
           font=f(12), fill=MUTED, anchor="mm")
    d.text((W * s / 2, 318 * s), "打开「系统设置 › 隐私与安全性」，拉到最下面，点「仍要打开」。",
           font=f(12, True), fill=INK, anchor="mm")
    return im


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    # Drawn 4x larger and scaled down: smooth edges on the arrow head.
    big = draw(8)
    big.resize((W * 2, H * 2), Image.LANCZOS).save(OUT / "background@2x.png")
    big.resize((W, H), Image.LANCZOS).save(OUT / "background.png")
    print("wrote", OUT / "background.png", OUT / "background@2x.png")


if __name__ == "__main__":
    main()
