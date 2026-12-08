//! The Christmas gift card (圣诞树礼卡), 500×300 → 800×480 full-bleed.
//!
//! The same drawing is used two ways:
//! * [`full`] – the classic single picture (Mac preview, older speakers).
//! * [`layers`] – the parts the speaker animates on its own: a base picture (tree with unlit
//!   bulbs, no falling snow), the letter, the hanging tag (front and back) and its twine, and the
//!   wrapped cover with its bow, plus where the bulbs, star, tree and ground are.

use std::f32::consts::TAU;
use std::fmt::Write as _;

use serde::Serialize;

use super::gifts::{clipped_photo, photo_uri};
use super::kit::{self, TextStyle, GARA, KAI, MONO};
use crate::models::GiftCardConfig;

/// SVG units → speaker pixels.
const K: f32 = 1.6;

const CX: f32 = 122.0;
const STAR_Y: f32 = 37.0;
/// Card ribbon cross (bow centre is the crossing).
const RIB_X: f32 = 434.0;
const RIB_W: f32 = 18.0;
const RIB_Y: f32 = 34.0;
const RIB_H: f32 = 14.0;
/// The hanging tag is drawn upright then turned this much around (441, 200).
const TAG_ROT: f32 = 5.5;
const TAG_PIVOT: (f32, f32) = (441.0, 200.0);
/// Letter column.
const TX: f32 = 228.0;
const TW: f32 = 166.0;

const TIERS: [(f32, f32, f32, usize); 5] = [
    (164.0, 232.0, 82.0, 6),
    (132.0, 196.0, 69.0, 5),
    (102.0, 162.0, 56.0, 5),
    (74.0, 128.0, 42.0, 4),
    (47.0, 96.0, 28.0, 3),
];

const GARLANDS: [(f32, f32, f32, f32, f32); 4] = [
    (104.0, 82.0, 141.0, 90.0, 96.0),
    (93.0, 114.0, 152.0, 123.0, 132.0),
    (80.0, 149.0, 165.0, 159.0, 171.0),
    (65.0, 187.0, 179.0, 199.0, 212.0),
];

fn bow_center() -> (f32, f32) {
    (RIB_X + RIB_W * 0.5, RIB_Y + RIB_H * 0.5)
}

/// Positions of the fairy lights, top garland first, left to right on each.
fn bulbs() -> Vec<(f32, f32)> {
    let mut out = Vec::with_capacity(12);
    for (x0, y0, x1, y1, qy) in GARLANDS {
        let qx = (x0 + x1) * 0.5;
        for t in [0.22_f32, 0.50, 0.78] {
            let mt = 1.0 - t;
            out.push((
                mt * mt * x0 + 2.0 * mt * t * qx + t * t * x1,
                mt * mt * y0 + 2.0 * mt * t * qy + t * t * y1,
            ));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Whole card
// ---------------------------------------------------------------------------

/// The classic single-picture card.
pub(super) fn full(cfg: &GiftCardConfig) -> String {
    let mut s = String::with_capacity(28_000);
    open(&mut s);
    background(&mut s, cfg, true);
    tree(&mut s, true);
    star(&mut s, true);
    gift_boxes(&mut s);
    ribbon_and_bow(&mut s);
    twine(&mut s);
    tag_front(&mut s, cfg);
    letter(&mut s, cfg);
    s.push_str("</svg>");
    s
}

// ---------------------------------------------------------------------------
// Layers for the speaker's own animation
// ---------------------------------------------------------------------------

/// One picture of the layered card. `opaque` pictures are full-screen; the others are cropped
/// to what they draw when rasterised.
pub struct LayerSvg {
    pub name: &'static str,
    pub svg: String,
    pub opaque: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    fn svg(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x: x * K, y: y * K, w: w * K, h: h * K }
    }
}

/// Where things are, in speaker pixels (800×480).
#[derive(Serialize, Clone, Debug)]
pub struct Anchors {
    pub bulbs: Vec<[f32; 2]>,
    /// Star centre and outer radius.
    pub star: [f32; 3],
    /// Tree bounding box (taps here shake snow off it).
    pub tree: Rect,
    /// Bough tips snow falls from when the tree is shaken: [left x, right x, y] per tier.
    pub boughs: Vec<[f32; 3]>,
    /// Top of the front snow bank, sampled left to right.
    pub ground: Vec<[f32; 2]>,
    /// Title first, then each body line. `w` is the drawn width of the line.
    pub lines: Vec<Rect>,
    /// The twine and tag swing around the knot under the card's bow.
    pub knot: [f32; 2],
    /// Tag outline before it is turned (tap target), the turn and its centre.
    pub tag: Rect,
    pub tag_rot: f32,
    pub tag_rot_center: [f32; 2],
    /// Upright tag-back area kept free for the speaker's own date lines.
    pub tag_note: Rect,
    /// Bow on the cover, its size (for the untie pop) and the cover ribbon crossing.
    pub cover_bow: [f32; 3],
}

pub fn layers(cfg: &GiftCardConfig) -> (Vec<LayerSvg>, Anchors) {
    let mut base = String::with_capacity(24_000);
    open(&mut base);
    background(&mut base, cfg, false);
    tree(&mut base, false);
    star(&mut base, false);
    gift_boxes(&mut base);
    ribbon_and_bow(&mut base);
    base.push_str("</svg>");

    let piece = |draw: &dyn Fn(&mut String)| {
        let mut s = String::with_capacity(8_000);
        open(&mut s);
        draw(&mut s);
        s.push_str("</svg>");
        s
    };
    let text = piece(&|s| {
        letter(s, cfg);
    });
    let twine_svg = piece(&|s| twine(s));
    let front = piece(&|s| tag_front(s, cfg));
    let back = piece(&|s| tag_back(s));
    let cover = piece(&|s| cover_paper(s));
    let bow = piece(&|s| cover_bow(s, cfg));

    let mut lines = Vec::new();
    letter_boxes(cfg, &mut lines);

    let (bx, by) = bow_center();
    let anchors = Anchors {
        bulbs: bulbs().into_iter().map(|(x, y)| [x * K, y * K]).collect(),
        star: [CX * K, STAR_Y * K, 13.5 * K],
        tree: Rect::svg(CX - 84.0, STAR_Y - 16.0, 168.0, 262.0 - STAR_Y + 16.0),
        boughs: TIERS
            .iter()
            .map(|(_, base_y, half_w, _)| [(CX - half_w + 6.0) * K, (CX + half_w - 6.0) * K, (base_y - 2.0) * K])
            .collect(),
        ground: ground_line(),
        lines,
        knot: [(bx + 1.0) * K, (by + 7.0) * K],
        tag: Rect::svg(407.0, 143.0, 68.0, 114.0),
        tag_rot: TAG_ROT,
        tag_rot_center: [TAG_PIVOT.0 * K, TAG_PIVOT.1 * K],
        tag_note: Rect::svg(411.0, 205.0, 60.0, 45.0),
        cover_bow: [250.0 * K, 150.0 * K, 60.0 * K],
    };
    let layers = vec![
        LayerSvg { name: "base", svg: base, opaque: true },
        LayerSvg { name: "text", svg: text, opaque: false },
        LayerSvg { name: "twine", svg: twine_svg, opaque: false },
        LayerSvg { name: "tag_front", svg: front, opaque: false },
        LayerSvg { name: "tag_back", svg: back, opaque: false },
        LayerSvg { name: "cover", svg: cover, opaque: true },
        LayerSvg { name: "bow", svg: bow, opaque: false },
    ];
    (layers, anchors)
}

/// Top edge of the front snow bank: `M0 269 Q138 258 278 267 T500 262`.
fn ground_line() -> Vec<[f32; 2]> {
    let quad = |p0: (f32, f32), c: (f32, f32), p1: (f32, f32), t: f32| {
        let m = 1.0 - t;
        (
            m * m * p0.0 + 2.0 * m * t * c.0 + t * t * p1.0,
            m * m * p0.1 + 2.0 * m * t * c.1 + t * t * p1.1,
        )
    };
    let mut out = Vec::new();
    for i in 0..=14 {
        let (x, y) = quad((0.0, 269.0), (138.0, 258.0), (278.0, 267.0), i as f32 / 14.0);
        out.push([x * K, y * K]);
    }
    for i in 1..=8 {
        let (x, y) = quad((278.0, 267.0), (418.0, 276.0), (500.0, 262.0), i as f32 / 8.0);
        out.push([x * K, y * K]);
    }
    out
}

// ---------------------------------------------------------------------------
// Parts
// ---------------------------------------------------------------------------

fn open(s: &mut String) {
    s.push_str(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="500" height="300" viewBox="0 0 500 300">"##,
    );
    s.push_str(
        r##"<defs>
          <linearGradient id="xsky" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stop-color="#FCF9F2"/>
            <stop offset="68%" stop-color="#F6F0E4"/>
            <stop offset="100%" stop-color="#EFE7D8"/>
          </linearGradient>
          <radialGradient id="xtree_glow" cx="50%" cy="46%" r="52%">
            <stop offset="0%" stop-color="#FFF4CF" stop-opacity="0.72"/>
            <stop offset="55%" stop-color="#FCEBBF" stop-opacity="0.22"/>
            <stop offset="100%" stop-color="#FCEBBF" stop-opacity="0"/>
          </radialGradient>
          <radialGradient id="xstar_glow" cx="50%" cy="50%" r="50%">
            <stop offset="0%" stop-color="#FFE48A" stop-opacity="0.88"/>
            <stop offset="45%" stop-color="#F6C85F" stop-opacity="0.32"/>
            <stop offset="100%" stop-color="#F6C85F" stop-opacity="0"/>
          </radialGradient>
          <linearGradient id="xpine" x1="0" y1="0" x2="0.2" y2="1">
            <stop offset="0%" stop-color="#276342"/>
            <stop offset="55%" stop-color="#1C4E33"/>
            <stop offset="100%" stop-color="#133A25"/>
          </linearGradient>
          <linearGradient id="xrib_v" x1="0" y1="0" x2="1" y2="0">
            <stop offset="0%" stop-color="#8A1D24"/>
            <stop offset="35%" stop-color="#B02C34"/>
            <stop offset="65%" stop-color="#A1242C"/>
            <stop offset="100%" stop-color="#7B181F"/>
          </linearGradient>
          <linearGradient id="xrib_h" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stop-color="#B52F37"/>
            <stop offset="50%" stop-color="#9E222A"/>
            <stop offset="100%" stop-color="#7D181F"/>
          </linearGradient>
          <linearGradient id="xrib_loop" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0%" stop-color="#C23A42"/>
            <stop offset="55%" stop-color="#9E222A"/>
            <stop offset="100%" stop-color="#73151B"/>
          </linearGradient>
          <linearGradient id="xpaper" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0%" stop-color="#F7F1E6"/>
            <stop offset="100%" stop-color="#EDE3D2"/>
          </linearGradient>
          <radialGradient id="xcover_light" cx="50%" cy="50%" r="60%">
            <stop offset="0%" stop-color="#FFFFFF" stop-opacity="0.55"/>
            <stop offset="100%" stop-color="#FFFFFF" stop-opacity="0"/>
          </radialGradient>
        </defs>"##,
    );
}

/// Sky, candle glow, (optionally) painted snowflakes, snow hills and the shadow pool.
fn background(s: &mut String, cfg: &GiftCardConfig, painted_snow: bool) {
    kit::rect(s, 0.0, 0.0, 500.0, 300.0, 0.0, "url(#xsky)");
    let _ = write!(s, r##"<circle cx="122" cy="146" r="140" fill="url(#xtree_glow)"/>"##);

    if painted_snow {
        for (fx, fy, fr) in [
            (32.0, 38.0, 5.8),
            (76.0, 26.0, 3.6),
            (178.0, 32.0, 5.2),
            (206.0, 74.0, 4.4),
            (24.0, 126.0, 4.6),
            (198.0, 146.0, 3.8),
            (40.0, 196.0, 3.5),
            (366.0, 20.0, 3.8),
            (476.0, 108.0, 4.6),
        ] {
            draw_snowflake(s, fx, fy, fr, "#D4C9B6", 0.9);
        }
        let mut rng = kit::Rng::new(kit::seed(&cfg.title) ^ 0x5a0f);
        for _ in 0..46 {
            let x = 8.0 + rng.next_f() * 484.0;
            let y = 8.0 + rng.next_f() * 238.0;
            let r = 0.8 + rng.next_f() * 1.5;
            if (224.0..412.0).contains(&x) && (56.0..248.0).contains(&y) {
                continue;
            }
            let col = if r > 1.7 { "#DFD5C3" } else { "#E6DEC9" };
            kit::circle(s, x, y, r, col);
        }
    }

    s.push_str(
        r##"<path d="M0 242 Q115 224 248 238 T500 230 V300 H0 Z" fill="#E6ECE5"/>
            <path d="M0 256 Q105 244 226 254 T500 248 V300 H0 Z" fill="#F1ECE2"/>
            <path d="M0 269 Q138 258 278 267 T500 262 V300 H0 Z" fill="#FCFBF7"/>
            <path d="M0 269 Q138 258 278 267 T500 262" fill="none" stroke="#E0D8C9" stroke-width="0.9"/>"##,
    );
    let _ = write!(
        s,
        r##"<ellipse cx="122" cy="264" rx="82" ry="9.5" fill="#C4CEC5" opacity="0.55"/>"##
    );
}

/// Trunk, five tiers, garlands with bulbs (lit, or dark glass the speaker lights) and baubles.
fn tree(s: &mut String, lit: bool) {
    let cx = CX;
    kit::rect(s, cx - 10.5, 222.0, 21.0, 40.0, 2.0, "#5C3822");
    kit::rect(s, cx - 5.0, 224.0, 4.5, 36.0, 1.0, "#764B30");
    let _ = write!(
        s,
        r##"<ellipse cx="{cx}" cy="233" rx="16" ry="3.5" fill="#102C1C" opacity="0.45"/>"##
    );

    for (idx, (top_y, base_y, half_w, scallops)) in TIERS.iter().enumerate() {
        let sh = scalloped_bough_path(cx, top_y + 3.0, base_y + 3.5, *half_w - 1.0, *scallops);
        let _ = write!(s, r##"<path d="{sh}" fill="#0D291A" opacity="0.28"/>"##);
        let body = scalloped_bough_path(cx, *top_y, *base_y, *half_w, *scallops);
        let _ = write!(
            s,
            r##"<path d="{body}" fill="url(#xpine)" stroke="#123622" stroke-width="0.9" stroke-linejoin="round"/>"##
        );
        let hl_y0 = top_y + (base_y - top_y) * 0.25;
        let hl_y1 = base_y - 6.0;
        let _ = write!(
            s,
            r##"<path d="M{:.1} {:.1} Q{:.1} {:.1} {:.1} {:.1}" fill="none" stroke="#367A52" stroke-width="1.4" stroke-linecap="round" opacity="0.65"/>
                <path d="M{:.1} {:.1} Q{:.1} {:.1} {:.1} {:.1}" fill="none" stroke="#2F714B" stroke-width="1.1" stroke-linecap="round" opacity="0.5"/>"##,
            cx - half_w * 0.16,
            hl_y0,
            cx - half_w * 0.42,
            (hl_y0 + hl_y1) * 0.52,
            cx - half_w * 0.66,
            hl_y1,
            cx + half_w * 0.12,
            hl_y0 + 4.0,
            cx + half_w * 0.36,
            (hl_y0 + hl_y1) * 0.56,
            cx + half_w * 0.56,
            hl_y1 - 2.0
        );
        let frost_y = base_y - 3.5;
        let fw = if idx < 2 { "2.2" } else { "1.8" };
        let _ = write!(
            s,
            r##"<path d="M{:.1} {:.1} Q{:.1} {:.1} {:.1} {:.1}" fill="none" stroke="#FAF6EC" stroke-width="{fw}" stroke-linecap="round" opacity="0.88"/>
                <path d="M{:.1} {:.1} Q{:.1} {:.1} {:.1} {:.1}" fill="none" stroke="#FAF6EC" stroke-width="{fw}" stroke-linecap="round" opacity="0.82"/>"##,
            cx - half_w + 3.0,
            frost_y,
            cx - half_w + 10.0,
            frost_y + 3.8,
            cx - half_w + 17.0,
            frost_y + 1.5,
            cx + half_w - 17.0,
            frost_y + 1.5,
            cx + half_w - 10.0,
            frost_y + 3.8,
            cx + half_w - 3.0,
            frost_y,
        );
    }

    for (x0, y0, x1, y1, qy) in GARLANDS {
        let qx = (x0 + x1) * 0.5;
        let _ = write!(
            s,
            r##"<path d="M{x0:.1} {y0:.1} Q{qx:.1} {qy:.1} {x1:.1} {y1:.1}" fill="none" stroke="#DFB459" stroke-width="1.3" opacity="0.9"/>"##
        );
        if lit {
            let _ = write!(
                s,
                r##"<path d="M{x0:.1} {y0:.1} Q{qx:.1} {qy:.1} {x1:.1} {y1:.1}" fill="none" stroke="#FFF0B8" stroke-width="1.5" stroke-dasharray="1.2 6.5" stroke-linecap="round" opacity="0.85"/>"##
            );
        }
    }
    for (lx, ly) in bulbs() {
        if lit {
            let _ = write!(
                s,
                r##"<circle cx="{lx:.1}" cy="{ly:.1}" r="4.3" fill="#F8C852" opacity="0.35"/>
                    <circle cx="{lx:.1}" cy="{ly:.1}" r="1.7" fill="#FFF7D6"/>"##
            );
        } else {
            // Unlit glass bulb on its socket; the speaker lights it.
            let _ = write!(
                s,
                r##"<circle cx="{lx:.1}" cy="{ly:.1}" r="2.1" fill="#B9974C" stroke="#7E6127" stroke-width="0.5"/>
                    <circle cx="{:.1}" cy="{:.1}" r="0.7" fill="#F4E3B4" opacity="0.8"/>"##,
                lx - 0.6,
                ly - 0.7
            );
        }
    }

    let baubles: [(f32, f32, f32, &str, &str); 14] = [
        (114.0, 74.0, 3.6, "#C93238", "#8F1E22"),
        (132.0, 84.0, 3.3, "#E7B94E", "#B28020"),
        (102.0, 106.0, 4.0, "#F5EFE0", "#C5B99E"),
        (126.0, 112.0, 4.2, "#C93238", "#8F1E22"),
        (146.0, 120.0, 3.6, "#E7B94E", "#B28020"),
        (90.0, 142.0, 4.2, "#E7B94E", "#B28020"),
        (118.0, 148.0, 4.4, "#F5EFE0", "#C5B99E"),
        (152.0, 152.0, 4.2, "#C93238", "#8F1E22"),
        (78.0, 180.0, 4.5, "#C93238", "#8F1E22"),
        (110.0, 186.0, 4.2, "#E7B94E", "#B28020"),
        (142.0, 184.0, 4.5, "#F5EFE0", "#C5B99E"),
        (168.0, 188.0, 4.0, "#E7B94E", "#B28020"),
        (68.0, 218.0, 4.4, "#E7B94E", "#B28020"),
        (128.0, 220.0, 4.8, "#C93238", "#8F1E22"),
    ];
    for (bx, by, br, fill, rim) in baubles {
        let _ = write!(
            s,
            r##"<rect x="{:.1}" y="{:.1}" width="2.4" height="1.8" rx="0.5" fill="#D9A840"/>
                <circle cx="{bx:.1}" cy="{by:.1}" r="{br:.1}" fill="{fill}" stroke="{rim}" stroke-width="0.6"/>
                <circle cx="{:.1}" cy="{:.1}" r="{:.1}" fill="#FFFFFF" opacity="0.72"/>"##,
            bx - 1.2,
            by - br - 1.3,
            bx - br * 0.34,
            by - br * 0.32,
            (br * 0.28).max(1.0)
        );
    }
}

fn star(s: &mut String, glow: bool) {
    let (cx, star_y) = (CX, STAR_Y);
    if glow {
        let _ = write!(s, r##"<circle cx="{cx}" cy="{star_y}" r="22" fill="url(#xstar_glow)"/>"##);
    }
    let mut star_outer = String::new();
    let mut star_inner = String::new();
    for i in 0..10 {
        let a = -std::f32::consts::FRAC_PI_2 + i as f32 * TAU / 10.0;
        let ro = if i % 2 == 0 { 13.5 } else { 5.4 };
        let ri = if i % 2 == 0 { 7.8 } else { 3.2 };
        let _ = write!(star_outer, "{:.1},{:.1} ", cx + a.cos() * ro, star_y + a.sin() * ro);
        let _ = write!(star_inner, "{:.1},{:.1} ", cx + a.cos() * ri, star_y + a.sin() * ri);
    }
    let _ = write!(
        s,
        r##"<polygon points="{star_outer}" fill="#ECC04C" stroke="#A6721A" stroke-width="1.1" stroke-linejoin="round"/>
            <polygon points="{star_inner}" fill="#FFF3BF"/>"##
    );
}

fn gift_boxes(s: &mut String) {
    kit::rect(s, 50.0, 238.0, 32.0, 24.0, 2.0, "#B1252C");
    kit::rect(s, 48.5, 235.0, 35.0, 5.5, 1.5, "#C7323A");
    kit::rect(s, 63.5, 235.0, 5.0, 27.0, 0.0, "#F0CA6C");
    kit::rect(s, 50.0, 247.5, 32.0, 4.0, 0.0, "#F0CA6C");
    s.push_str(
        r##"<path d="M66 235 C59 229 56 234 66 235 C73 229 76 234 66 235" fill="#F0CA6C" stroke="#B68726" stroke-width="0.7"/>"##,
    );
    kit::rect(s, 86.0, 248.0, 22.0, 17.0, 1.8, "#E8C16A");
    kit::rect(s, 95.0, 248.0, 4.0, 17.0, 0.0, "#245C3E");
    kit::rect(s, 86.0, 255.0, 22.0, 3.2, 0.0, "#245C3E");
    kit::rect(s, 148.0, 235.0, 38.0, 27.0, 2.0, "#265E40");
    kit::rect(s, 146.5, 232.0, 41.0, 6.0, 1.5, "#2F724E");
    kit::rect(s, 164.5, 232.0, 5.0, 30.0, 0.0, "#C4353C");
    kit::rect(s, 148.0, 246.0, 38.0, 4.2, 0.0, "#C4353C");
    s.push_str(
        r##"<path d="M167 232 C160 225 156 231 167 232 C174 225 178 231 167 232" fill="#C4353C" stroke="#8A1C22" stroke-width="0.7"/>"##,
    );
}

/// The satin ribbon down the right edge, the band across the top and the bow where they cross.
fn ribbon_and_bow(s: &mut String) {
    kit::rect(s, RIB_X, 0.0, RIB_W, 300.0, 0.0, "url(#xrib_v)");
    kit::dashed(s, RIB_X + 2.5, 0.0, RIB_X + 2.5, 300.0, "#ECCB7E", 0.7, "3 2.2");
    kit::dashed(s, RIB_X + RIB_W - 2.5, 0.0, RIB_X + RIB_W - 2.5, 300.0, "#ECCB7E", 0.7, "3 2.2");
    let _ = write!(
        s,
        r##"<path d="M226 {RIB_Y} H500 V{yb} H226 L234 {ym} Z" fill="url(#xrib_h)"/>"##,
        yb = RIB_Y + RIB_H,
        ym = RIB_Y + RIB_H * 0.5
    );
    kit::dashed(s, 234.0, RIB_Y + 2.2, 500.0, RIB_Y + 2.2, "#ECCB7E", 0.65, "3 2.2");
    kit::dashed(s, 234.0, RIB_Y + RIB_H - 2.2, 500.0, RIB_Y + RIB_H - 2.2, "#ECCB7E", 0.65, "3 2.2");
    let (bx, by) = bow_center();
    bow(s, bx, by);
}

/// A satin bow centred on (bx, by): tails, two loops and the knot.
fn bow(s: &mut String, bx: f32, by: f32) {
    let _ = write!(
        s,
        r##"<ellipse cx="{bx}" cy="{:.1}" rx="34" ry="11" fill="#4E161A" opacity="0.09"/>"##,
        by + 5.0
    );
    let _ = write!(
        s,
        r##"<path d="M{bx} {by} Q{:.1} {:.1} {:.1} {:.1} L{:.1} {:.1} L{:.1} {:.1} Q{:.1} {:.1} {bx} {by} Z" fill="url(#xrib_loop)" stroke="#F4D992" stroke-width="0.7"/>
            <path d="M{bx} {by} Q{:.1} {:.1} {:.1} {:.1} L{:.1} {:.1} L{:.1} {:.1} Q{:.1} {:.1} {bx} {by} Z" fill="url(#xrib_loop)" stroke="#F4D992" stroke-width="0.7"/>"##,
        bx - 12.0, by + 18.0, bx - 28.0, by + 39.0, bx - 18.0, by + 36.0, bx - 14.0, by + 44.0, bx - 4.0, by + 22.0,
        bx + 12.0, by + 18.0, bx + 28.0, by + 39.0, bx + 18.0, by + 36.0, bx + 14.0, by + 44.0, bx + 4.0, by + 22.0
    );
    let _ = write!(
        s,
        r##"<path d="M{bx} {by} C{:.1} {:.1} {:.1} {:.1} {bx} {by} Z" fill="url(#xrib_loop)" stroke="#F4D992" stroke-width="0.85"/>
            <path d="M{bx} {by} C{:.1} {:.1} {:.1} {:.1} {bx} {by} Z" fill="url(#xrib_loop)" stroke="#F4D992" stroke-width="0.85"/>
            <path d="M{:.1} {:.1} Q{:.1} {:.1} {:.1} {:.1}" fill="none" stroke="#681218" stroke-width="1.15" opacity="0.55"/>
            <path d="M{:.1} {:.1} Q{:.1} {:.1} {:.1} {:.1}" fill="none" stroke="#681218" stroke-width="1.15" opacity="0.55"/>"##,
        bx - 42.0, by - 29.0, bx - 44.0, by + 19.0,
        bx + 42.0, by - 29.0, bx + 44.0, by + 19.0,
        bx - 4.0, by, bx - 18.0, by - 4.5, bx - 28.0, by - 1.0,
        bx + 4.0, by, bx + 18.0, by - 4.5, bx + 28.0, by - 1.0
    );
    kit::rect(s, bx - 6.8, by - 6.8, 13.6, 13.6, 4.2, "#8E1E25");
    kit::rect_stroke(s, bx - 6.8, by - 6.8, 13.6, 13.6, 4.2, "#F4D992", 0.9);
}

/// Golden twine from the bow's knot down to the tag's eyelet.
fn twine(s: &mut String) {
    let (bx, by) = bow_center();
    let _ = write!(
        s,
        r##"<path d="M{:.1} {:.1} C{:.1} {:.1} {:.1} {:.1} 445.0 158.0" fill="none" stroke="#C89D46" stroke-width="1.25"/>"##,
        bx + 1.0,
        by + 7.0,
        bx + 11.0,
        by + 48.0,
        bx - 8.0,
        by + 84.0
    );
}

fn tag_shape(s: &mut String) {
    s.push_str(r##"<path d="M443 146 L477 164 V257 H409 V164 Z" fill="#C9C0B0" opacity="0.48"/>"##);
    s.push_str(
        r##"<path d="M441 143 L475 161 V254 H407 V161 Z" fill="#FFFDF8" stroke="#9B232A" stroke-width="1.2" stroke-linejoin="round"/>
            <path d="M441 148 L470 163.5 V249 H412 V163.5 Z" fill="none" stroke="#E5D7C2" stroke-width="0.75" stroke-linejoin="round"/>"##,
    );
    kit::circle(s, 441.0, 158.0, 4.2, "#E8C36E");
    kit::circle(s, 441.0, 158.0, 2.3, "#FBF7EE");
}

/// "你的朋友 · 2026" → (["你的朋友"], Some("2026")): a trailing date after a middle dot gets its
/// own small line instead of being wrapped with the name.
fn split_signature(sig: &str) -> (String, Option<String>) {
    let sig = sig.trim();
    for sep in ['·', '•', '・'] {
        if let Some(i) = sig.rfind(sep) {
            let (name, rest) = sig.split_at(i);
            let tail = rest[sep.len_utf8()..].trim();
            let name = name.trim();
            if !name.is_empty() && !tail.is_empty() && tail.chars().count() <= 12 && tail.chars().any(|c| c.is_ascii_digit()) {
                return (name.to_string(), Some(tail.to_string()));
            }
        }
    }
    (sig.to_string(), None)
}

fn tag_front(s: &mut String, cfg: &GiftCardConfig) {
    let _ = write!(s, r##"<g transform="rotate({TAG_ROT} {} {})">"##, TAG_PIVOT.0, TAG_PIVOT.1);
    if let Some(uri) = photo_uri(cfg) {
        kit::rect(s, 405.0, 146.0, 76.0, 94.0, 3.0, "#D6CEC0");
        kit::rect(s, 403.0, 144.0, 76.0, 94.0, 3.0, "#FFFDF9");
        kit::rect_stroke(s, 403.0, 144.0, 76.0, 94.0, 3.0, "#9E242B", 1.1);
        clipped_photo(s, "xmas-tag-photo", &uri, 409.0, 150.0, 64.0, 64.0, 1.5, false);
        let sig = kit::fit(&cfg.signature, 9.0, 66.0);
        kit::text(s, 441.0, 229.0, TextStyle::new(KAI, 9.0, 400, "#2A221E").middle(), &sig);
    } else {
        tag_shape(s);
        kit::text(s, 441.0, 182.0, TextStyle::new(MONO, 7.5, 700, "#A07A46").middle().spacing(1.5), "FROM");
        kit::line(s, 427.0, 188.0, 455.0, 188.0, "#E4D5BC", 0.8);
        let (name, date) = split_signature(&cfg.signature);
        let max_lines = if date.is_some() { 3 } else { 4 };
        let sig_lines = kit::wrap(&name, 11.5, 56.0, max_lines);
        let n = sig_lines.len() as f32 + if date.is_some() { 0.8 } else { 0.0 };
        let mut y = 214.0 - (n - 1.0) * 7.75;
        for l in &sig_lines {
            kit::text(s, 441.0, y, TextStyle::new(KAI, 11.5, 400, "#26201D").middle(), l);
            y += 15.5;
        }
        if let Some(d) = date {
            kit::text(s, 441.0, y - 2.0, TextStyle::new(MONO, 7.0, 500, "#A07A46").middle().spacing(0.8), &d);
        }
    }
    s.push_str("</g>");
}

/// Back of the tag: greeting, holly, and a stamp frame the speaker writes the date into.
fn tag_back(s: &mut String) {
    let _ = write!(s, r##"<g transform="rotate({TAG_ROT} {} {})">"##, TAG_PIVOT.0, TAG_PIVOT.1);
    tag_shape(s);
    // Holly: two leaves and three berries.
    s.push_str(
        r##"<path d="M441 172 C433 166 428 170 425 174 C430 174 433 178 441 172 Z" fill="#2F6B47" stroke="#1E4C31" stroke-width="0.5"/>
            <path d="M441 172 C449 166 454 170 457 174 C452 174 449 178 441 172 Z" fill="#2F6B47" stroke="#1E4C31" stroke-width="0.5"/>"##,
    );
    kit::circle(s, 438.6, 172.4, 1.9, "#C0303A");
    kit::circle(s, 443.4, 172.4, 1.9, "#C0303A");
    kit::circle(s, 441.0, 169.6, 1.9, "#D23C45");
    kit::text(s, 441.0, 188.0, TextStyle::new(GARA, 10.5, 500, "#9B232A").middle().italic(), "Merry");
    kit::text(s, 441.0, 199.0, TextStyle::new(GARA, 10.5, 500, "#9B232A").middle().italic(), "Christmas");
    // Stamp frame for the speaker's lines.
    let _ = write!(
        s,
        r##"<rect x="413" y="206" width="56" height="42" rx="2.5" fill="none" stroke="#C9A45A" stroke-width="0.8" stroke-dasharray="2 1.6"/>"##
    );
    s.push_str("</g>");
}

fn letter(s: &mut String, cfg: &GiftCardConfig) {
    kit::text(s, TX, 92.0, TextStyle::new(KAI, 24.0, 400, "#1D241F"), &kit::fit(&cfg.title, 24.0, TW));
    kit::line(s, TX, 105.0, TX + 36.0, 105.0, "#A5262D", 1.8);
    let _ = write!(
        s,
        r##"<polygon points="{:.1},105 {:.1},102.2 {:.1},105 {:.1},107.8" fill="#D9A840"/>"##,
        TX + 43.0,
        TX + 45.8,
        TX + 48.6,
        TX + 45.8
    );
    for (i, l) in kit::wrap(&cfg.message, 13.5, TW, 6).iter().enumerate() {
        kit::text(s, TX, 132.0 + i as f32 * 22.0, TextStyle::new(KAI, 13.5, 400, "#313632"), l);
    }
}

fn letter_boxes(cfg: &GiftCardConfig, out: &mut Vec<Rect>) {
    let title = kit::fit(&cfg.title, 24.0, TW);
    let tw = kit::width(&title, 24.0).max(50.0);
    out.push(Rect::svg(TX - 2.0, 64.0, tw + 6.0, 47.0));
    for (i, l) in kit::wrap(&cfg.message, 13.5, TW, 6).iter().enumerate() {
        let base = 132.0 + i as f32 * 22.0;
        let w = kit::width(l, 13.5).min(TW + 4.0);
        out.push(Rect::svg(TX - 2.0, base - 15.5, w + 6.0, 21.0));
    }
}

/// Wrapping paper over the whole card, with a satin ribbon cross.
fn cover_paper(s: &mut String) {
    kit::rect(s, 0.0, 0.0, 500.0, 300.0, 0.0, "url(#xpaper)");
    // Printed pattern: small gold stars and pine sprigs on a staggered grid.
    for row in 0..8 {
        for col in 0..11 {
            let x = 18.0 + col as f32 * 46.0 + if row % 2 == 1 { 23.0 } else { 0.0 };
            let y = 16.0 + row as f32 * 38.0;
            if (row + col) % 2 == 0 {
                let mut pts = String::new();
                for i in 0..10 {
                    let a = -std::f32::consts::FRAC_PI_2 + i as f32 * TAU / 10.0;
                    let r = if i % 2 == 0 { 4.2 } else { 1.8 };
                    let _ = write!(pts, "{:.1},{:.1} ", x + a.cos() * r, y + a.sin() * r);
                }
                let _ = write!(s, r##"<polygon points="{pts}" fill="#D9B465" opacity="0.55"/>"##);
            } else {
                let _ = write!(
                    s,
                    r##"<path d="M{x:.1} {:.1} L{:.1} {:.1} L{:.1} {:.1} Z M{x:.1} {:.1} L{:.1} {:.1} L{:.1} {:.1} Z" fill="#7FA389" opacity="0.38"/>"##,
                    y - 5.0, x + 4.0, y + 1.0, x - 4.0, y + 1.0,
                    y - 2.0, x + 5.0, y + 5.0, x - 5.0, y + 5.0
                );
            }
        }
    }
    let _ = write!(s, r##"<rect x="0" y="0" width="500" height="300" fill="url(#xcover_light)"/>"##);
    // Ribbon cross through the middle.
    let (vw, hh) = (26.0, 22.0);
    let _ = write!(
        s,
        r##"<rect x="{:.1}" y="0" width="{vw}" height="300" fill="url(#xrib_v)"/>
            <rect x="0" y="{:.1}" width="500" height="{hh}" fill="url(#xrib_h)"/>"##,
        250.0 - vw / 2.0,
        150.0 - hh / 2.0
    );
    for dx in [-vw / 2.0 + 3.0, vw / 2.0 - 3.0] {
        kit::dashed(s, 250.0 + dx, 0.0, 250.0 + dx, 300.0, "#ECCB7E", 0.8, "3 2.2");
    }
    for dy in [-hh / 2.0 + 3.0, hh / 2.0 - 3.0] {
        kit::dashed(s, 0.0, 150.0 + dy, 500.0, 150.0 + dy, "#ECCB7E", 0.8, "3 2.2");
    }
}

/// The big bow on the cover, with a little name label hanging from it.
fn cover_bow(s: &mut String, cfg: &GiftCardConfig) {
    // Label first so the bow's tails lie over its string.
    let _ = write!(
        s,
        r##"<path d="M258 156 C268 170 280 176 291 178" fill="none" stroke="#C89D46" stroke-width="1.2"/>
            <g transform="rotate(-8 318 188)">
              <path d="M291 178 L301 170 H350 V198 H301 Z" fill="#C9C0B0" opacity="0.45" transform="translate(1.5 2)"/>
              <path d="M291 178 L301 170 H350 V198 H301 Z" fill="#FFFDF8" stroke="#9B232A" stroke-width="1"/>
              <circle cx="299" cy="178" r="2.2" fill="#E8C36E"/>"##
    );
    let name = kit::fit(&cfg.title, 11.0, 44.0);
    kit::text(s, 326.0, 182.0, TextStyle::new(KAI, 11.0, 400, "#26201D").middle(), &name);
    s.push_str("</g>");
    let _ = write!(s, r##"<g transform="translate(250 150) scale(1.5) translate(-250 -150)">"##);
    bow(s, 250.0, 150.0);
    s.push_str("</g>");
}

fn draw_snowflake(s: &mut String, cx: f32, cy: f32, r: f32, color: &str, sw: f32) {
    let mut d = String::with_capacity(180);
    for k in 0..3 {
        let a = k as f32 * std::f32::consts::FRAC_PI_3;
        let dx = a.cos() * r;
        let dy = a.sin() * r;
        let _ = write!(d, "M{:.1} {:.1} L{:.1} {:.1} ", cx - dx, cy - dy, cx + dx, cy + dy);
        if r >= 4.2 {
            for sign in [-1.0_f32, 1.0_f32] {
                let bx = cx + sign * dx * 0.62;
                let by = cy + sign * dy * 0.62;
                for da in [-0.75_f32, 0.75_f32] {
                    let ba = a + if sign > 0.0 { da } else { std::f32::consts::PI + da };
                    let br = r * 0.34;
                    let _ = write!(d, "M{:.1} {:.1} L{:.1} {:.1} ", bx, by, bx + ba.cos() * br, by + ba.sin() * br);
                }
            }
        }
    }
    let _ = write!(
        s,
        r##"<path d="{d}" fill="none" stroke="{color}" stroke-width="{sw}" stroke-linecap="round"/>"##
    );
}

fn scalloped_bough_path(cx: f32, top_y: f32, base_y: f32, half_w: f32, scallops: usize) -> String {
    let right_x = cx + half_w;
    let mid_y = top_y + (base_y - top_y) * 0.56;
    let mut d = format!(
        "M{cx:.1} {top_y:.1} Q{:.1} {mid_y:.1} {right_x:.1} {:.1} ",
        cx + half_w * 0.44,
        base_y - 3.0
    );
    let step = (half_w * 2.0) / scallops as f32;
    for i in 0..scallops {
        let x0 = right_x - i as f32 * step;
        let x1 = x0 - step;
        let xm = (x0 + x1) * 0.5;
        let dip = if i == 0 || i + 1 == scallops { 5.5 } else { 7.5 };
        let arch = base_y - 2.0;
        let _ = write!(d, "Q{xm:.1} {:.1} {x1:.1} {arch:.1} ", base_y + dip);
    }
    let _ = write!(d, "Q{:.1} {mid_y:.1} {cx:.1} {top_y:.1} Z", cx - half_w * 0.44);
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trailing_date_gets_its_own_line() {
        assert_eq!(split_signature("你的朋友 · 2026"), ("你的朋友".into(), Some("2026".into())));
        assert_eq!(split_signature("小关"), ("小关".into(), None));
        assert_eq!(split_signature("A · B"), ("A · B".into(), None));
    }

    #[test]
    fn layers_cover_every_part() {
        let cfg = GiftCardConfig { message: "一\n二\n三".into(), ..Default::default() };
        let (layers, a) = layers(&cfg);
        assert_eq!(layers.len(), 7);
        assert_eq!(a.bulbs.len(), 12);
        assert_eq!(a.lines.len(), 4);
        assert!(a.ground.len() > 10);
    }
}

#[cfg(test)]
mod dump {
    /// `GIFT_DUMP=/some/dir cargo test --lib dump_xmas_layers -- --ignored`
    #[test]
    #[ignore]
    fn dump_xmas_layers() {
        let dir = std::path::PathBuf::from(std::env::var("GIFT_DUMP").expect("GIFT_DUMP"));
        let r = crate::renderer::EInkRenderer::default_with_bundled_fonts(None);
        let mut cfg = crate::models::GiftCardConfig::default();
        cfg.frame = crate::models::GiftCardFrame::Christmas;
        cfg.signature = "你的朋友 · 2026".into();
        cfg.message = "插上电、连上家里 Wi-Fi，这块 4 寸小屏就会安静守在桌边，\n替你守望每一个作品完成的时刻。".into();
        let svg = super::full(&cfg);
        std::fs::write(dir.join("full.png"), r.rasterize_svg_with_bg(&svg, (0xFA, 0xF8, 0xF2)).unwrap()).unwrap();
        let (layers, anchors) = super::layers(&cfg);
        for l in layers {
            let png = r.rasterize_svg_with_bg(&l.svg, (0x80, 0x80, 0x80)).unwrap();
            std::fs::write(dir.join(format!("{}.png", l.name)), png).unwrap();
        }
        std::fs::write(dir.join("anchors.json"), serde_json::to_string_pretty(&anchors).unwrap()).unwrap();
        let bundle = r
            .render_gift_layers(&cfg, crate::models::DisplayColorMode::VividColor)
            .unwrap()
            .unwrap();
        std::fs::write(dir.join("bundle.bin"), &bundle).unwrap();
    }
}
