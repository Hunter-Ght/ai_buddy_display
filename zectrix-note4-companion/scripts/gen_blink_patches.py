#!/usr/bin/env python3
"""Generate closed-eye "blink patches" for the LX04 character stickers.

For every open-eyed sticker we paint the eye over with the surrounding skin (OpenCV inpaint) and
draw a soft closed-lid curve. The device overlays this small patch on the sticker for ~120 ms to
blink, so the character never needs a second full-size image per state.

Output: src-tauri/assets/characters/blink/<sticker>_<n>.png and rig.json (patch placement).

    python3 -m venv /tmp/v && /tmp/v/bin/pip install opencv-python-headless numpy pillow
    /tmp/v/bin/python scripts/gen_blink_patches.py              # every sticker
    /tmp/v/bin/python scripts/gen_blink_patches.py codex_idle   # only these, keep the rest of rig.json
"""
import json
import os
import sys

import cv2
import numpy as np

ROOT = os.path.join(os.path.dirname(__file__), "..", "src-tauri", "assets", "characters")
OUT = os.path.join(ROOT, "blink")

# (cx, cy, rx, ry) in sticker pixels, lid colour (BGR), stroke width, curve sag factor.
EYES = {
    "lulu": dict(eyes=[(205, 139, 33, 30), (331, 138, 27, 29)], lid=(18, 38, 70), w=5, sag=0.30),
    "lulu_working": dict(eyes=[(206, 154, 35, 25), (333, 152, 23, 23)], lid=(18, 38, 70), w=5, sag=0.22),
    "doujie": dict(eyes=[(110, 229, 34, 24), (221, 227, 40, 26)], lid=(25, 30, 52), w=4, sag=0.28, lashes=True),
    "doujie_waiting": dict(eyes=[(110, 228, 34, 24), (221, 226, 40, 26)], lid=(25, 30, 52), w=4, sag=0.28, lashes=True),
    "doujie_working": dict(eyes=[(105, 225, 35, 20), (216, 222, 38, 22)], lid=(25, 30, 52), w=4, sag=0.24, lashes=True),
    "capy_waiting": dict(eyes=[(197, 155, 27, 27)], lid=(30, 40, 60), w=5, sag=0.25),
    "clawd_idle": dict(eyes=[(147, 109, 17, 18), (302, 109, 17, 18)], lid=(21, 33, 51), w=5, sag=0.24),
    "clawd_working": dict(eyes=[(134, 168, 17, 18), (248, 155, 17, 19)], lid=(21, 33, 51), w=5, sag=0.22),
    "clawd_waiting": dict(eyes=[(146, 111, 20, 21), (302, 106, 20, 22)], lid=(21, 33, 51), w=5, sag=0.24),
    # Codex winks with its ">" eye, so only the bead eye blinks; the closed lid uses the cobalt face colour.
    "codex_idle": dict(eyes=[(287, 205, 16, 15)], lid=(224, 58, 42), w=5, sag=0.24),
    "codex_waiting": dict(eyes=[(198, 198, 15, 15), (282, 186, 15, 15)], lid=(224, 58, 42), w=5, sag=0.24),
}


def make_patch(img, cx, cy, rx, ry, lid, w, sag, lashes=False, side=0):
    h, wd = img.shape[:2]
    pad = 16
    x0, y0 = max(0, cx - rx - pad), max(0, cy - ry - pad)
    x1, y1 = min(wd, cx + rx + pad), min(h, cy + ry + pad)
    crop = img[y0:y1, x0:x1].copy()
    bgr = np.ascontiguousarray(crop[..., :3])
    alpha = crop[..., 3]

    ccx, ccy = cx - x0, cy - y0
    hole = np.zeros(bgr.shape[:2], np.uint8)
    cv2.ellipse(hole, (ccx, ccy), (rx + 3, ry + 3), 0, 0, 360, 255, -1)
    if lashes and side == 1:
        # Outer-corner lashes stick out above the eye; cover them too.
        ox = ccx + (rx * 0.75 if side == 1 else -rx * 0.75)
        cv2.ellipse(hole, (int(ox), int(ccy - ry * 0.55)), (int(rx * 0.45), int(ry * 0.55)), 0, 0, 360, 255, -1)
    lum = bgr.astype(np.float32) @ np.array([0.114, 0.587, 0.299], np.float32)
    # The sticker's black outline must neither bleed into the fill nor be painted over.
    outline = ((lum < 60) | (alpha < 250)) & (hole == 0)
    outline = cv2.dilate(outline.astype(np.uint8) * 255, np.ones((5, 5), np.uint8))
    hole_all = cv2.bitwise_or(hole, outline)
    filled = cv2.inpaint(bgr, hole_all, 7, cv2.INPAINT_TELEA)
    # Smooth the filled skin so inpaint streaks don't show, only inside the hole.
    blur = cv2.GaussianBlur(filled, (0, 0), 3.2)
    m3 = (hole[..., None] / 255.0)
    filled = (blur * m3 + filled * (1 - m3)).astype(np.uint8)

    # Closed lid: a gentle downward curve across the eye's lower-middle, thicker in the centre.
    pts = []
    for i in range(41):
        t = i / 40.0
        x = ccx - rx * 0.92 + t * rx * 1.84
        y = ccy + ry * 0.18 + np.sin(t * np.pi) * ry * sag
        pts.append((x, y))
    layer = np.zeros_like(filled)
    lmask = np.zeros(bgr.shape[:2], np.uint8)
    for i in range(len(pts) - 1):
        t = i / 40.0
        thick = max(2, int(round(w * (0.55 + 0.45 * np.sin(t * np.pi)))))
        p0 = (int(round(pts[i][0] * 4)), int(round(pts[i][1] * 4)))
        p1 = (int(round(pts[i + 1][0] * 4)), int(round(pts[i + 1][1] * 4)))
        cv2.line(layer, p0, p1, lid, thick, cv2.LINE_AA, shift=2)
        cv2.line(lmask, p0, p1, 255, thick, cv2.LINE_AA, shift=2)
    if lashes and side == 1:
        # A few short lashes at the outer end of the lid line.
        end = pts[-1] if side == 1 else pts[0]
        direction = 1 if side == 1 else -1
        for k, (dx, dy) in enumerate([(4, -5), (8, -3), (10, 0)]):
            p0 = (int((end[0] - direction * k * 3) * 4), int((end[1] - 1) * 4))
            p1 = (int((end[0] - direction * k * 3 + direction * dx) * 4), int((end[1] - 1 + dy) * 4))
            cv2.line(layer, p0, p1, lid, 2, cv2.LINE_AA, shift=2)
            cv2.line(lmask, p0, p1, 255, 2, cv2.LINE_AA, shift=2)
    lm = cv2.GaussianBlur(lmask, (0, 0), 0.6)[..., None] / 255.0
    filled = (layer * lm + filled * (1 - lm)).astype(np.uint8)

    # Patch alpha: feathered ellipse slightly larger than the hole, clipped to the sticker.
    feather = np.zeros(bgr.shape[:2], np.uint8)
    feather = cv2.bitwise_or(feather, cv2.dilate(hole, np.ones((7, 7), np.uint8)))
    feather[outline > 0] = 0
    feather = cv2.GaussianBlur(feather, (0, 0), 2.2)
    a = (feather.astype(np.float32) / 255.0) * (alpha.astype(np.float32) / 255.0)
    out = np.dstack([filled, (a * 255).astype(np.uint8)])
    return out, (x0, y0)


def main():
    os.makedirs(OUT, exist_ok=True)
    only = sys.argv[1:]
    rig = {}
    if only:
        with open(os.path.join(ROOT, "rig.json")) as f:
            rig = json.load(f)["blink"]
    for name, spec in EYES.items():
        if only and name not in only:
            continue
        img = cv2.imread(os.path.join(ROOT, name + ".png"), cv2.IMREAD_UNCHANGED)
        patches = []
        for i, (cx, cy, rx, ry) in enumerate(spec["eyes"]):
            patch, (x, y) = make_patch(img, cx, cy, rx, ry, spec["lid"], spec["w"], spec["sag"],
                                       spec.get("lashes", False), i)
            fname = f"{name}_{i}.png"
            cv2.imwrite(os.path.join(OUT, fname), patch, [cv2.IMWRITE_PNG_COMPRESSION, 9])
            patches.append({"file": "blink/" + fname, "x": int(x), "y": int(y)})
        rig[name] = patches
    with open(os.path.join(ROOT, "rig.json"), "w") as f:
        json.dump({"blink": rig}, f, indent=1, sort_keys=True)
    print("wrote", sum(len(rig[n]) for n in (only or rig)), "patches")


if __name__ == "__main__":
    main()
