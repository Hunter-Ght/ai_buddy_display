//! Designed gift-card ("开箱贺卡") compositions for the 400×300 e-ink canvas.
//!
//! Every card is a full composition rather than a border around the same text block:
//! * `BoardingPass`   – airline boarding pass "我 → 你" with perforated stub and barcode.
//! * `WaxSeal`        – envelope flap closed by a scalloped wax seal with the sender's initial.
//! * `PosterBold`     – Swiss typographic poster: giant inverted glyph block + editorial column.
//! * `NightSky`       – black starry night, crescent moon (or photo moon) and a constellation.
//! * `RibbonBox`      – wrapped gift box: ribbon cross, bow and a hanging name tag / photo.
//! * `VerticalLetter` – traditional vertical letter paper (竖排信笺) with a name chop.
//! * `RedEnvelope`    – 红包: envelope with flap and round seal beside the blessing.
//! * `Christmas`      – Christmas tree with star, ornaments and falling snow.

use std::f32::consts::TAU;
use std::fmt::Write as _;

use chrono::{DateTime, Local, Utc};

use super::esc;
use super::kit::{self, TextStyle, FANG, GARA, KAI, MONO, SANS, SERIF, SONG};
use crate::models::{GiftCardConfig, GiftCardFrame};

pub fn build(cfg: &GiftCardConfig, now_ts: i64) -> Option<String> {
    let now = DateTime::<Utc>::from_timestamp(now_ts, 0)
        .unwrap_or_default()
        .with_timezone(&Local);
    let svg = match cfg.frame {
        GiftCardFrame::Exhibition => exhibition(cfg, &now),
        GiftCardFrame::MaisonCard => {
            super::maison::gift_maison(&card_name(cfg), &cfg.message, &cfg.signature, now_ts)
        }
        GiftCardFrame::NoirCard => super::maison::gift_noir(
            &card_name(cfg),
            &cfg.message,
            &cfg.signature,
            photo_uri(cfg).as_deref(),
            now_ts,
        ),
        GiftCardFrame::BoardingPass => boarding_pass(cfg, &now),
        GiftCardFrame::WaxSeal => wax_seal(cfg, &now),
        GiftCardFrame::PosterBold => poster_bold(cfg, &now),
        GiftCardFrame::NightSky => night_sky(cfg),
        GiftCardFrame::RibbonBox => ribbon_box(cfg),
        GiftCardFrame::VerticalLetter => vertical_letter(cfg, &now),
        GiftCardFrame::RedEnvelope => red_envelope(cfg),
        GiftCardFrame::Christmas => christmas(cfg),
        GiftCardFrame::MinimalStamp | GiftCardFrame::BotanicalInk | GiftCardFrame::TechBlueprint => {
            return None
        }
    };
    Some(svg)
}

/// Recipient name for name-centred cards: "致 挚友" → "挚友"; otherwise the whole title.
pub(super) fn card_name(cfg: &GiftCardConfig) -> String {
    let t = cfg.title.trim();
    t.strip_prefix('致')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(if t.is_empty() { "你" } else { t })
        .to_string()
}

fn photo_uri(cfg: &GiftCardConfig) -> Option<String> {
    let raw = cfg.photo_base64.as_deref()?.trim();
    if raw.is_empty() {
        return None;
    }
    Some(if raw.starts_with("data:") {
        raw.to_string()
    } else {
        format!("data:image/png;base64,{raw}")
    })
}

/// Places an image clipped to a rounded rectangle (or circle when `circle` is true).
fn clipped_photo(s: &mut String, id: &str, uri: &str, x: f32, y: f32, w: f32, h: f32, rx: f32, circle: bool) {
    let shape = if circle {
        format!(
            r##"<circle cx="{:.1}" cy="{:.1}" r="{:.1}"/>"##,
            x + w / 2.0,
            y + h / 2.0,
            w.min(h) / 2.0
        )
    } else {
        format!(r##"<rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" rx="{rx}"/>"##)
    };
    let _ = write!(
        s,
        r##"<defs><clipPath id="{id}">{shape}</clipPath></defs><image x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" preserveAspectRatio="xMidYMid slice" clip-path="url(#{id})" href="{u}" xlink:href="{u}"/>"##,
        u = esc(uri)
    );
}

fn plane_icon(s: &mut String, x: f32, y: f32, scale: f32, fill: &str) {
    // Simple top-view airliner pointing right, ~24×20 units.
    let _ = write!(
        s,
        r##"<path transform="translate({x:.1},{y:.1}) scale({scale})" fill="{fill}" d="M23 10 C23 8.9 22 8.3 20.8 8.3 L15.4 8.3 L9.6 0 L7.2 0 L10.2 8.3 L5 8.3 L3.1 5.4 L1 5.4 L2.2 10 L1 14.6 L3.1 14.6 L5 11.7 L10.2 11.7 L7.2 20 L9.6 20 L15.4 11.7 L20.8 11.7 C22 11.7 23 11.1 23 10 Z"/>"##
    );
}

fn heart_path(cx: f32, cy: f32, r: f32) -> String {
    format!(
        "M{cx:.1} {b:.1} C{l1:.1} {m1:.1} {l2:.1} {t:.1} {cx:.1} {m2:.1} C{r2:.1} {t:.1} {r1:.1} {m1:.1} {cx:.1} {b:.1} Z",
        b = cy + r * 0.9,
        l1 = cx - r * 1.3,
        l2 = cx - r * 0.75,
        r1 = cx + r * 1.3,
        r2 = cx + r * 0.75,
        m1 = cy - r * 0.05,
        t = cy - r * 1.05,
        m2 = cy - r * 0.35
    )
}

// ===========================================================================
// Solo exhibition invitation (个展请柬)
// ===========================================================================

fn exhibition(cfg: &GiftCardConfig, now: &DateTime<Local>) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, "#FFFFFF");
    let ink = "#141414";
    let muted = "#7A7A7A";

    let title = cfg.title.trim();
    let addressed = title.strip_prefix('致').map(str::trim).filter(|n| !n.is_empty());
    let solo = addressed.is_some() || title.is_empty();
    let name = addressed.unwrap_or(if title.is_empty() { "你" } else { title });
    let name_size = if solo { 54.0 } else { 40.0 };
    let name = kit::fit(name, name_size, if solo { 230.0 } else { 330.0 });

    kit::text(&mut s, 32.0, 40.0, TextStyle::new(GARA, 13.0, 400, muted).italic(), "A Solo Exhibition");
    kit::text(&mut s, 368.0, 40.0, TextStyle::new(GARA, 13.0, 400, muted).italic().end(), &now.format("%Y").to_string());

    // Name + 个展
    kit::text(&mut s, 30.0, 112.0, TextStyle::new(SONG, name_size, 400, ink).spacing(2.0), &name);
    if solo {
        let nw = kit::width(&name, name_size) + 2.0 * name.chars().count() as f32;
        kit::text(&mut s, 34.0 + nw, 112.0, TextStyle::new(SONG, 22.0, 400, ink).spacing(4.0), "个展");
    }
    kit::line(&mut s, 32.0, 134.0, 368.0, 134.0, ink, 1.0);

    // Facts column
    let photo = photo_uri(cfg);
    let facts = [
        ("开幕", "Opening", "拆开这个盒子的那一天"),
        ("展期", "Duration", "即日起，长期展出"),
        ("地点", "Venue", "你的书桌"),
    ];
    for (i, (cn, en, val)) in facts.iter().enumerate() {
        let y = 160.0 + i as f32 * 30.0;
        kit::text(&mut s, 32.0, y, TextStyle::new(FANG, 10.0, 400, muted), cn);
        kit::text(&mut s, 56.0, y, TextStyle::new(GARA, 10.5, 400, muted).italic(), en);
        kit::text(&mut s, 32.0, y + 15.0, TextStyle::new(FANG, 12.5, 400, ink), val);
    }

    // Right column: artwork photo or curator's note
    let rx = 214.0;
    let rw = 154.0;
    if let Some(uri) = &photo {
        clipped_photo(&mut s, "ex-photo", uri, rx, 148.0, rw, 92.0, 0.0, false);
        kit::text(&mut s, rx, 254.0, TextStyle::new(GARA, 10.5, 400, muted).italic(), &format!("Untitled, {}", now.format("%Y")));
    } else {
        kit::text(&mut s, rx, 160.0, TextStyle::new(FANG, 10.0, 400, muted), "策展人语");
        for (i, l) in kit::wrap(&cfg.message, 11.5, rw, 5).iter().enumerate() {
            kit::text(&mut s, rx, 178.0 + i as f32 * 17.0, TextStyle::new(FANG, 11.5, 400, "#2A2A2A"), l);
        }
    }

    // Curator signature + seal
    kit::line(&mut s, 32.0, 262.0, 368.0, 262.0, "#CFCFCF", 0.8);
    kit::text(&mut s, 32.0, 284.0, TextStyle::new(FANG, 10.0, 400, muted), "策展人");
    kit::text(&mut s, 70.0, 284.0, TextStyle::new(GARA, 15.0, 400, ink).italic(), &kit::fit(&cfg.signature, 15.0, 240.0));
    let init = kit::initial(&cfg.signature);
    kit::rect(&mut s, 346.0, 268.0, 22.0, 22.0, 2.0, "#262626");
    kit::rect_stroke(&mut s, 348.0, 270.0, 18.0, 18.0, 1.0, "#BDBDBD", 0.6);
    if init == "♥" {
        let _ = write!(s, r##"<path d="{}" fill="#F2F2F2"/>"##, heart_path(357.0, 279.5, 5.0));
    } else {
        kit::text(&mut s, 357.0, 284.0, TextStyle::new(SONG, 13.0, 700, "#F2F2F2").middle(), &init);
    }
    s.push_str("</svg>");
    s
}

// ===========================================================================
// Boarding pass
// ===========================================================================

fn boarding_pass(cfg: &GiftCardConfig, now: &DateTime<Local>) -> String {
    let mut s = String::with_capacity(14_000);
    kit::svg_open(&mut s, "#E4E4E4");
    let ink = "#111111";
    let muted = "#707070";

    // Ticket body with two semicircle notches at the perforation (x = 292).
    s.push_str(
        r##"<path d="M20 20 H283 A9 9 0 0 0 301 20 H380 Q390 20 390 30 V270 Q390 280 380 280 H301 A9 9 0 0 0 283 280 H20 Q10 280 10 270 V30 Q10 20 20 20 Z" fill="#FFFFFF" stroke="#111111" stroke-width="1.4"/>"##,
    );
    kit::dashed(&mut s, 292.0, 32.0, 292.0, 268.0, "#8A8A8A", 1.2, "3 4");

    // Header bands
    kit::rect(&mut s, 18.0, 28.0, 260.0, 26.0, 4.0, ink);
    plane_icon(&mut s, 26.0, 33.0, 0.8, "#FFFFFF");
    kit::text(&mut s, 50.0, 45.5, TextStyle::new(MONO, 10.5, 700, "#FFFFFF").spacing(2.0), "BOARDING PASS");
    kit::text(&mut s, 270.0, 45.5, TextStyle::new(SANS, 10.0, 700, "#FFFFFF").end().spacing(2.0), "登机牌");
    kit::rect(&mut s, 306.0, 28.0, 76.0, 26.0, 4.0, ink);
    kit::text(&mut s, 344.0, 45.5, TextStyle::new(MONO, 10.0, 700, "#FFFFFF").middle().spacing(1.5), "N4 AIR");

    // FROM 我 ——✈—— TO 你
    kit::text(&mut s, 26.0, 74.0, TextStyle::new(MONO, 7.5, 700, muted).spacing(1.2), "FROM");
    kit::text(&mut s, 24.0, 110.0, TextStyle::new(SERIF, 34.0, 700, ink), "我");
    kit::text(&mut s, 270.0, 74.0, TextStyle::new(MONO, 7.5, 700, muted).end().spacing(1.2), "TO");
    kit::text(&mut s, 270.0, 110.0, TextStyle::new(SERIF, 34.0, 700, ink).end(), "你");
    kit::dashed(&mut s, 70.0, 97.0, 128.0, 97.0, ink, 1.2, "2 3");
    kit::dashed(&mut s, 162.0, 97.0, 222.0, 97.0, ink, 1.2, "2 3");
    plane_icon(&mut s, 133.0, 88.0, 1.15, ink);
    kit::text(
        &mut s,
        146.0,
        122.0,
        TextStyle::new(MONO, 7.5, 500, muted).middle().spacing(1.0),
        "NON-STOP · 心意直达",
    );

    // Title + message
    kit::line(&mut s, 24.0, 134.0, 270.0, 134.0, "#D0D0D0", 0.9);
    kit::text(&mut s, 24.0, 158.0, TextStyle::new(SERIF, 19.0, 700, ink), &kit::fit(&cfg.title, 19.0, 246.0));
    for (i, l) in kit::wrap(&cfg.message, 12.5, 246.0, 3).iter().enumerate() {
        kit::text(&mut s, 24.0, 180.0 + i as f32 * 18.0, TextStyle::new(KAI, 12.5, 400, "#2A2A2A"), l);
    }

    // Flight fields row
    kit::line(&mut s, 24.0, 236.0, 270.0, 236.0, "#D0D0D0", 0.9);
    let fields = [
        ("FLIGHT", format!("N4-{}", now.format("%m%d"))),
        ("DATE", now.format("%m.%d").to_string()),
        ("GATE", "400×300".to_string()),
        ("SEAT", "01A".to_string()),
    ];
    for (i, (label, value)) in fields.iter().enumerate() {
        let fx = 24.0 + i as f32 * 63.0;
        kit::text(&mut s, fx, 252.0, TextStyle::new(MONO, 7.0, 700, muted).spacing(1.0), label);
        kit::text(&mut s, fx, 268.0, TextStyle::new(MONO, 11.5, 700, ink), value);
    }

    // Stub
    let sx = 304.0;
    let photo = photo_uri(cfg);
    let mut barcode_top = 170.0;
    if let Some(uri) = &photo {
        clipped_photo(&mut s, "bp-photo", uri, sx, 62.0, 78.0, 78.0, 4.0, false);
        kit::rect_stroke(&mut s, sx, 62.0, 78.0, 78.0, 4.0, ink, 1.0);
        let sig = kit::wrap(&cfg.signature, 10.5, 78.0, 1);
        kit::text(&mut s, sx, 158.0, TextStyle::new(KAI, 10.5, 400, ink), sig.first().map(String::as_str).unwrap_or(""));
    } else {
        kit::text(&mut s, sx, 72.0, TextStyle::new(MONO, 7.0, 700, muted).spacing(1.0), "PASSENGER");
        for (i, l) in kit::wrap(&cfg.signature, 11.5, 78.0, 2).iter().enumerate() {
            kit::text(&mut s, sx, 89.0 + i as f32 * 15.0, TextStyle::new(KAI, 11.5, 400, ink), l);
        }
        kit::text(&mut s, sx, 132.0, TextStyle::new(MONO, 7.0, 700, muted).spacing(1.0), "SEAT");
        kit::text(&mut s, sx, 158.0, TextStyle::new(MONO, 24.0, 700, ink).spacing(-0.5), "01A");
        barcode_top = 168.0;
    }

    // Barcode (deterministic from the text so redraws are identical)
    let mut rng = kit::Rng::new(kit::seed(&format!("{}{}", cfg.title, cfg.signature)));
    let mut bx = sx;
    while bx < sx + 76.0 {
        let w = 1.0 + (rng.next_f() * 3.0).floor();
        if rng.next_f() > 0.35 {
            kit::rect(&mut s, bx, barcode_top, w, 72.0, 0.0, ink);
        }
        bx += w + 1.0 + (rng.next_f() * 1.6).floor();
    }
    kit::text(&mut s, sx + 38.0, 262.0, TextStyle::new(MONO, 7.5, 700, ink).middle().spacing(2.0), "ADMIT ONE");
    s.push_str("</svg>");
    s
}

// ===========================================================================
// Envelope + wax seal
// ===========================================================================

fn scallop_path(cx: f32, cy: f32, r: f32, bumps: usize, depth: f32) -> String {
    let mut d = String::new();
    let steps = bumps * 8;
    for i in 0..=steps {
        let a = i as f32 / steps as f32 * TAU;
        let rr = r + depth * (a * bumps as f32).cos();
        let x = cx + a.cos() * rr;
        let y = cy + a.sin() * rr;
        let _ = write!(d, "{}{x:.1} {y:.1} ", if i == 0 { "M" } else { "L" });
    }
    d.push('Z');
    d
}

fn wax_seal(cfg: &GiftCardConfig, now: &DateTime<Local>) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, "#FFFFFF");
    let ink = "#141414";

    // Envelope paper + flap
    kit::rect(&mut s, 12.0, 12.0, 376.0, 276.0, 3.0, "#F6F6F6");
    kit::rect_stroke(&mut s, 12.0, 12.0, 376.0, 276.0, 3.0, ink, 1.2);
    s.push_str(r##"<path d="M12.6 12.6 L200 100 L387.4 12.6 Z" fill="#E9E9E9" stroke="#141414" stroke-width="1.2" stroke-linejoin="round"/>"##);
    // subtle flap inner fold shadow
    s.push_str(r##"<path d="M40 13 L200 88 L360 13" fill="none" stroke="#D2D2D2" stroke-width="0.8"/>"##);

    // Postmark on the flap
    kit::ring(&mut s, 62.0, 44.0, 20.0, "#6A6A6A", 1.0);
    kit::ring(&mut s, 62.0, 44.0, 16.0, "#6A6A6A", 0.6);
    kit::text(&mut s, 62.0, 42.0, TextStyle::new(MONO, 6.5, 700, "#5A5A5A").middle().spacing(0.8), "NOTE4");
    kit::text(&mut s, 62.0, 51.0, TextStyle::new(MONO, 6.5, 500, "#5A5A5A").middle(), &now.format("%Y.%m.%d").to_string());
    for i in 0..3 {
        let y = 36.0 + i as f32 * 8.0;
        let _ = write!(
            s,
            r##"<path d="M86 {y:.1} q6 -4 12 0 t12 0 t12 0 t12 0" fill="none" stroke="#7A7A7A" stroke-width="0.9"/>"##
        );
    }

    // Wax seal at the flap tip
    let (cx, cy) = (200.0, 100.0);
    let _ = write!(
        s,
        r##"<path d="{}" fill="#2B2B2B"/>"##,
        scallop_path(cx, cy, 25.0, 11, 1.8)
    );
    kit::ring(&mut s, cx, cy, 18.5, "#8C8C8C", 1.1);
    kit::ring(&mut s, cx, cy, 15.5, "#5C5C5C", 0.6);
    let init = kit::initial(&cfg.signature);
    if init == "♥" {
        let _ = write!(s, r##"<path d="{}" fill="#EDEDED"/>"##, heart_path(cx, cy + 1.0, 9.0));
    } else {
        kit::text(&mut s, cx, cy + 7.5, TextStyle::new(SERIF, 20.0, 700, "#EDEDED").middle(), &init);
    }

    // Letter text
    kit::text(&mut s, 200.0, 160.0, TextStyle::new(KAI, 23.0, 400, ink).middle(), &kit::fit(&cfg.title, 23.0, 320.0));
    let lines = kit::wrap(&cfg.message, 14.0, 316.0, 3);
    for (i, l) in lines.iter().enumerate() {
        kit::text(&mut s, 200.0, 190.0 + i as f32 * 22.0, TextStyle::new(KAI, 14.0, 400, "#2E2E2E").middle(), l);
    }
    let sig = format!("—— {}", cfg.signature.trim());
    kit::text(&mut s, 368.0, 272.0, TextStyle::new(KAI, 12.5, 400, "#3A3A3A").end(), &kit::fit(&sig, 12.5, 300.0));
    s.push_str("</svg>");
    s
}

// ===========================================================================
// Typographic poster
// ===========================================================================

fn poster_bold(cfg: &GiftCardConfig, now: &DateTime<Local>) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, "#FFFFFF");
    let ink = "#0E0E0E";

    // Left block: photo or giant glyph
    if let Some(uri) = photo_uri(cfg) {
        clipped_photo(&mut s, "poster-photo", &uri, 0.0, 0.0, 150.0, 300.0, 0.0, false);
        kit::rect(&mut s, 0.0, 262.0, 150.0, 38.0, 0.0, ink);
        kit::text(&mut s, 12.0, 285.0, TextStyle::new(MONO, 9.0, 700, "#FFFFFF").spacing(1.5), &format!("No.{}", now.format("%m%d")));
    } else {
        kit::rect(&mut s, 0.0, 0.0, 150.0, 300.0, 0.0, ink);
        let glyph = cfg.title.trim().chars().next().map(|c| c.to_string()).unwrap_or_else(|| "礼".into());
        kit::text(&mut s, 75.0, 206.0, TextStyle::new(SERIF, 148.0, 700, "#FFFFFF").middle(), &glyph);
        kit::text(&mut s, 14.0, 26.0, TextStyle::new(MONO, 9.0, 700, "#FFFFFF").spacing(1.5), "GIFT /");
        kit::text(&mut s, 14.0, 39.0, TextStyle::new(MONO, 9.0, 500, "#9A9A9A").spacing(1.5), &format!("No.{}", now.format("%m%d")));
        let _ = write!(
            s,
            r##"<text x="138" y="288" transform="rotate(-90 138 288)" font-family="{MONO}" font-weight="500" font-size="7.5" letter-spacing="2" fill="#8A8A8A">SPECIAL EDITION · {}</text>"##,
            now.format("%Y")
        );
    }

    // Right editorial column
    let x = 170.0;
    let w = 216.0;
    kit::text(&mut s, x, 28.0, TextStyle::new(MONO, 8.0, 700, "#6A6A6A").spacing(1.6), "VOL.01 — FOR YOU");
    // registration mark
    kit::ring(&mut s, 380.0, 25.0, 4.0, ink, 0.8);
    kit::line(&mut s, 372.0, 25.0, 388.0, 25.0, ink, 0.8);
    kit::line(&mut s, 380.0, 17.0, 380.0, 33.0, ink, 0.8);
    kit::line(&mut s, x, 38.0, x + w, 38.0, ink, 2.4);

    let title_lines = kit::wrap(&cfg.title, 24.0, w, 2);
    for (i, l) in title_lines.iter().enumerate() {
        kit::text(&mut s, x, 72.0 + i as f32 * 31.0, TextStyle::new(SERIF, 24.0, 700, ink), l);
    }
    let after = 72.0 + (title_lines.len() as f32 - 1.0) * 31.0;
    kit::line(&mut s, x, after + 16.0, x + 40.0, after + 16.0, ink, 3.0);

    let max_lines = if title_lines.len() > 1 { 5 } else { 6 };
    for (i, l) in kit::wrap(&cfg.message, 12.5, w, max_lines).iter().enumerate() {
        kit::text(&mut s, x, after + 42.0 + i as f32 * 19.0, TextStyle::new(KAI, 12.5, 400, "#2A2A2A"), l);
    }

    kit::line(&mut s, x, 262.0, x + w, 262.0, ink, 0.8);
    kit::text(&mut s, x, 282.0, TextStyle::new(SANS, 10.5, 700, ink), &kit::fit(&cfg.signature, 10.5, w - 26.0));
    // arrow
    let _ = write!(
        s,
        r##"<path d="M{a:.1} 278 H{b:.1} M{c:.1} 273 L{b:.1} 278 L{c:.1} 283" fill="none" stroke="{ink}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/>"##,
        a = x + w - 20.0,
        b = x + w,
        c = x + w - 5.0
    );
    s.push_str("</svg>");
    s
}

// ===========================================================================
// Night sky
// ===========================================================================

fn sparkle(s: &mut String, x: f32, y: f32, r: f32, fill: &str) {
    let k = r * 0.22;
    let _ = write!(
        s,
        r##"<path d="M{x:.1} {t:.1} Q{xk1:.1} {yk1:.1} {rr:.1} {y:.1} Q{xk1:.1} {yk2:.1} {x:.1} {b:.1} Q{xk2:.1} {yk2:.1} {l:.1} {y:.1} Q{xk2:.1} {yk1:.1} {x:.1} {t:.1} Z" fill="{fill}"/>"##,
        t = y - r,
        b = y + r,
        l = x - r,
        rr = x + r,
        xk1 = x + k,
        xk2 = x - k,
        yk1 = y - k,
        yk2 = y + k
    );
}

fn night_sky(cfg: &GiftCardConfig) -> String {
    let mut s = String::with_capacity(16_000);
    kit::svg_open(&mut s, "#0D0D0D");

    // Star field (deterministic), keeping the text block clear.
    let mut rng = kit::Rng::new(kit::seed(&cfg.title) ^ 0x5eed);
    let mut placed = 0;
    while placed < 70 {
        let x = 6.0 + rng.next_f() * 388.0;
        let y = 6.0 + rng.next_f() * 288.0;
        let r = 0.5 + rng.next_f() * 1.1;
        let bright = rng.next_f();
        if (40.0..360.0).contains(&x) && (146.0..292.0).contains(&y) {
            continue;
        }
        if (270.0..368.0).contains(&x) && (28.0..124.0).contains(&y) {
            continue; // moon area
        }
        let fill = if bright > 0.7 { "#FFFFFF" } else if bright > 0.35 { "#BDBDBD" } else { "#7A7A7A" };
        kit::circle(&mut s, x, y, r, fill);
        placed += 1;
    }
    for (x, y, r) in [(232.0, 40.0, 5.5), (28.0, 128.0, 4.0), (382.0, 150.0, 4.5), (190.0, 120.0, 3.5)] {
        sparkle(&mut s, x, y, r, "#FFFFFF");
    }

    // Constellation
    let pts = [(34.0, 62.0), (70.0, 38.0), (104.0, 64.0), (140.0, 44.0), (168.0, 82.0)];
    let mut d = String::new();
    for (i, (x, y)) in pts.iter().enumerate() {
        let _ = write!(d, "{}{x} {y} ", if i == 0 { "M" } else { "L" });
    }
    let _ = write!(s, r##"<path d="{d}" fill="none" stroke="#8A8A8A" stroke-width="0.8" stroke-dasharray="2 2"/>"##);
    for (x, y) in pts {
        kit::circle(&mut s, x, y, 2.4, "#FFFFFF");
        kit::ring(&mut s, x, y, 4.5, "#5A5A5A", 0.7);
    }

    // Moon: photo inside a full moon, or a crescent
    let (mx, my) = (318.0, 74.0);
    if let Some(uri) = photo_uri(cfg) {
        kit::ring(&mut s, mx, my, 42.0, "#3A3A3A", 6.0);
        clipped_photo(&mut s, "moon-photo", &uri, mx - 38.0, my - 38.0, 76.0, 76.0, 0.0, true);
        kit::ring(&mut s, mx, my, 38.5, "#F2F2F2", 1.4);
    } else {
        kit::circle(&mut s, mx, my, 34.0, "#2A2A2A");
        kit::circle(&mut s, mx, my, 30.0, "#F0F0F0");
        kit::circle(&mut s, mx + 13.0, my - 9.0, 27.0, "#0D0D0D");
    }

    // Text
    kit::text(&mut s, 200.0, 182.0, TextStyle::new(KAI, 24.0, 400, "#FFFFFF").middle(), &kit::fit(&cfg.title, 24.0, 320.0));
    for (i, l) in kit::wrap(&cfg.message, 13.5, 300.0, 3).iter().enumerate() {
        kit::text(&mut s, 200.0, 210.0 + i as f32 * 20.0, TextStyle::new(KAI, 13.5, 400, "#D6D6D6").middle(), l);
    }
    kit::line(&mut s, 170.0, 268.0, 230.0, 268.0, "#5A5A5A", 0.8);
    kit::text(&mut s, 200.0, 287.0, TextStyle::new(KAI, 11.5, 400, "#A8A8A8").middle(), &kit::fit(&cfg.signature, 11.5, 300.0));
    s.push_str("</svg>");
    s
}

// ===========================================================================
// Ribbon gift box
// ===========================================================================

fn ribbon_box(cfg: &GiftCardConfig) -> String {
    let mut s = String::with_capacity(14_000);
    kit::svg_open(&mut s, "#FFFFFF");
    let ink = "#141414";
    let ribbon = "#3C3C3C";

    // Wrapping paper pattern
    s.push_str(
        r##"<defs><pattern id="wrap" width="16" height="16" patternUnits="userSpaceOnUse"><circle cx="4" cy="4" r="1.3" fill="#C9C9C9"/><circle cx="12" cy="12" r="1.3" fill="#C9C9C9"/><path d="M11 3 l2 2 M13 3 l-2 2" stroke="#D6D6D6" stroke-width="0.8"/></pattern></defs>"##,
    );
    kit::rect(&mut s, 12.0, 12.0, 376.0, 276.0, 6.0, "url(#wrap)");
    kit::rect_stroke(&mut s, 12.0, 12.0, 376.0, 276.0, 6.0, ink, 1.4);

    // Ribbons
    kit::rect(&mut s, 12.0, 54.0, 376.0, 24.0, 0.0, ribbon);
    kit::rect(&mut s, 288.0, 12.0, 24.0, 276.0, 0.0, ribbon);
    for (x1, y1, x2, y2) in [(12.0, 57.0, 388.0, 57.0), (12.0, 75.0, 388.0, 75.0), (291.0, 12.0, 291.0, 288.0), (309.0, 12.0, 309.0, 288.0)] {
        kit::dashed(&mut s, x1, y1, x2, y2, "#9A9A9A", 0.7, "3 2");
    }

    // Bow at the crossing
    let (bx, by) = (300.0, 66.0);
    let _ = write!(
        s,
        r##"<path d="M{bx} {by} C{a1} {a2} {a3} {a4} {bx} {by} Z" fill="#2A2A2A" stroke="#F2F2F2" stroke-width="1.1"/>"##,
        a1 = bx - 46.0,
        a2 = by - 34.0,
        a3 = bx - 50.0,
        a4 = by + 18.0
    );
    let _ = write!(
        s,
        r##"<path d="M{bx} {by} C{a1} {a2} {a3} {a4} {bx} {by} Z" fill="#2A2A2A" stroke="#F2F2F2" stroke-width="1.1"/>"##,
        a1 = bx + 46.0,
        a2 = by - 34.0,
        a3 = bx + 50.0,
        a4 = by + 18.0
    );
    // tails
    let _ = write!(
        s,
        r##"<path d="M{bx} {by} L{l1} {l2} L{l3} {l4} Z M{bx} {by} L{r1} {l2} L{r3} {l4} Z" fill="#2A2A2A" stroke="#F2F2F2" stroke-width="1"/>"##,
        l1 = bx - 26.0,
        l2 = by + 42.0,
        l3 = bx - 12.0,
        l4 = by + 36.0,
        r1 = bx + 26.0,
        r3 = bx + 12.0
    );
    kit::rect(&mut s, bx - 8.0, by - 8.0, 16.0, 16.0, 4.0, "#1A1A1A");
    kit::rect_stroke(&mut s, bx - 8.0, by - 8.0, 16.0, 16.0, 4.0, "#F2F2F2", 1.1);

    // Message panel
    kit::rect(&mut s, 24.0, 92.0, 252.0, 184.0, 4.0, "#FFFFFF");
    kit::rect_stroke(&mut s, 24.0, 92.0, 252.0, 184.0, 4.0, ink, 1.0);
    kit::text(&mut s, 40.0, 126.0, TextStyle::new(SERIF, 20.0, 700, ink), &kit::fit(&cfg.title, 20.0, 222.0));
    kit::line(&mut s, 40.0, 138.0, 76.0, 138.0, ink, 2.0);
    for (i, l) in kit::wrap(&cfg.message, 13.0, 220.0, 5).iter().enumerate() {
        kit::text(&mut s, 40.0, 162.0 + i as f32 * 21.0, TextStyle::new(KAI, 13.0, 400, "#2A2A2A"), l);
    }

    // Hanging tag (or photo) tied to the bow
    let _ = write!(
        s,
        r##"<path d="M{} {} Q{} {} 352 152" fill="none" stroke="{ink}" stroke-width="1"/>"##,
        bx + 6.0,
        by + 6.0,
        bx + 60.0,
        by + 40.0
    );
    if let Some(uri) = photo_uri(cfg) {
        s.push_str(r##"<g transform="rotate(7 352 210)">"##);
        kit::rect(&mut s, 318.0, 150.0, 70.0, 84.0, 2.0, "#FFFFFF");
        kit::rect_stroke(&mut s, 318.0, 150.0, 70.0, 84.0, 2.0, ink, 1.1);
        clipped_photo(&mut s, "tag-photo", &uri, 323.0, 155.0, 60.0, 60.0, 0.0, false);
        let sig = kit::fit(&cfg.signature, 8.5, 60.0);
        kit::text(&mut s, 353.0, 228.0, TextStyle::new(KAI, 8.5, 400, ink).middle(), &sig);
        s.push_str("</g>");
    } else {
        s.push_str(r##"<g transform="rotate(8 352 210)">"##);
        s.push_str(r##"<path d="M352 150 L384 166 V256 H320 V166 Z" fill="#FFFFFF" stroke="#141414" stroke-width="1.2" stroke-linejoin="round"/>"##);
        kit::ring(&mut s, 352.0, 163.0, 3.5, ink, 1.1);
        kit::text(&mut s, 352.0, 186.0, TextStyle::new(MONO, 7.0, 700, "#6A6A6A").middle().spacing(1.2), "FROM");
        for (i, l) in kit::wrap(&cfg.signature, 11.0, 56.0, 4).iter().enumerate() {
            kit::text(&mut s, 352.0, 204.0 + i as f32 * 15.0, TextStyle::new(KAI, 11.0, 400, ink).middle(), l);
        }
        s.push_str("</g>");
    }
    s.push_str("</svg>");
    s
}

// ===========================================================================
// Vertical letter paper (竖排信笺)
// ===========================================================================

/// Punctuation drawn in the upper-right of its cell in vertical text.
fn is_corner_punct(c: char) -> bool {
    "，。、．,.".contains(c)
}

/// Characters rotated 90° in vertical text (brackets, dashes, ellipsis).
fn is_rotated_punct(c: char) -> bool {
    "（）《》〈〉【】「」『』“”‘’—…~～-()[]<>".contains(c)
}

struct VCursor {
    col: usize,
    row: usize,
}

fn vertical_letter(cfg: &GiftCardConfig, now: &DateTime<Local>) -> String {
    let mut s = String::with_capacity(16_000);
    kit::svg_open(&mut s, "#F2F2F0");
    let ink = "#1A1A1A";
    let grid = "#9C9C9C";

    // Paper
    kit::rect(&mut s, 16.0, 12.0, 368.0, 276.0, 2.0, "#FFFFFF");
    kit::rect_stroke(&mut s, 16.0, 12.0, 368.0, 276.0, 2.0, "#5A5A5A", 0.8);

    // Grid: 11 columns × 11 rows of 21px cells between y = 38 and 269
    let cols = 11usize;
    let col_w = 30.0;
    let right = 365.0;
    let top = 38.0;
    let cell = 21.0;
    let rows = 11usize;
    let left = right - cols as f32 * col_w;
    kit::line(&mut s, left, top - 6.0, right, top - 6.0, grid, 1.6);
    kit::line(&mut s, left, top - 2.5, right, top - 2.5, grid, 0.6);
    kit::line(&mut s, left, top + rows as f32 * cell + 6.0, right, top + rows as f32 * cell + 6.0, grid, 1.6);
    kit::line(&mut s, left, top + rows as f32 * cell + 2.5, right, top + rows as f32 * cell + 2.5, grid, 0.6);
    for i in 0..=cols {
        let x = right - i as f32 * col_w;
        kit::line(&mut s, x, top - 2.5, x, top + rows as f32 * cell + 2.5, grid, 0.7);
    }

    let col_x = |col: usize| right - col_w * (col as f32 + 0.5);
    let row_y = |row: usize| top + cell * (row as f32 + 0.5);

    let put = |s: &mut String, c: char, col: usize, row: usize, size: f32, family: &str, weight: u16| {
        let cx = col_x(col);
        let cy = row_y(row);
        let ch = c.to_string();
        if is_corner_punct(c) {
            kit::text(s, cx + size * 0.32, cy - size * 0.05, TextStyle::new(family, size, weight, ink).middle(), &ch);
        } else if is_rotated_punct(c) || c.is_ascii_alphanumeric() {
            let _ = write!(
                s,
                r##"<text x="{cx:.1}" y="{y:.1}" transform="rotate(90 {cx:.1} {cy:.1})" font-family="{family}" font-weight="{weight}" font-size="{size}" fill="{ink}" text-anchor="middle">{}</text>"##,
                esc(&ch),
                y = cy + size * 0.36
            );
        } else {
            kit::text(s, cx, cy + size * 0.36, TextStyle::new(family, size, weight, ink).middle(), &ch);
        }
    };

    // Vertical typesetting tokens: CJK chars take one cell; Latin/digit runs of ≤ 2 chars sit
    // upright in one cell (纵中横), longer runs are rotated 90° and span several cells.
    enum Tok {
        Char(char),
        Run(String),
    }
    fn tokens(text: &str) -> Vec<Tok> {
        let mut out = Vec::new();
        let mut run = String::new();
        for c in text.chars() {
            if c.is_ascii_alphanumeric() || (c == ' ' && !run.is_empty()) {
                run.push(c);
            } else {
                if !run.trim().is_empty() {
                    out.push(Tok::Run(run.trim().to_string()));
                }
                run.clear();
                if !c.is_whitespace() {
                    out.push(Tok::Char(c));
                }
            }
        }
        if !run.trim().is_empty() {
            out.push(Tok::Run(run.trim().to_string()));
        }
        out
    }
    let run_cells = |r: &str, size: f32| -> usize {
        if r.chars().count() <= 2 {
            1
        } else {
            ((kit::width(r, size) + 4.0) / cell).ceil().max(1.0) as usize
        }
    };
    let put_run = |s: &mut String, r: &str, col: usize, row: usize, span: usize, size: f32, family: &str| {
        let cx = col_x(col);
        if span == 1 && r.chars().count() <= 2 {
            let sz = if r.chars().count() == 2 { size * 0.82 } else { size };
            kit::text(s, cx, row_y(row) + sz * 0.36, TextStyle::new(family, sz, 400, ink).middle(), r);
        } else {
            let cy = top + cell * row as f32 + cell * span as f32 / 2.0;
            let _ = write!(
                s,
                r##"<text x="{cx:.1}" y="{y:.1}" transform="rotate(90 {cx:.1} {cy:.1})" font-family="{family}" font-size="{size}" fill="{ink}" text-anchor="middle">{}</text>"##,
                esc(r),
                y = cy + size * 0.36
            );
        }
    };

    // Column 0: title, indented by one cell.
    let mut cur = VCursor { col: 0, row: 1 };
    for tok in tokens(cfg.title.trim()) {
        match tok {
            Tok::Char(c) if cur.row < rows => put(&mut s, c, cur.col, cur.row, 17.5, SERIF, 700),
            Tok::Run(r) => {
                let span = run_cells(&r, 15.0);
                if cur.row + span > rows {
                    break;
                }
                put_run(&mut s, &r, cur.col, cur.row, span, 15.0, SERIF);
                cur.row += span - 1;
            }
            _ => break,
        }
        cur.row += 1;
    }

    // Message from column 2; leave the last 2 columns for the signature.
    let msg_last_col = cols - 3;
    cur = VCursor { col: 2, row: 1 };
    'outer: for para in cfg.message.split('\n') {
        for tok in tokens(para) {
            let span = match &tok {
                Tok::Char(_) => 1,
                Tok::Run(r) => run_cells(r, 14.0).min(rows),
            };
            if cur.row + span > rows {
                // closing punctuation may hang below the last cell
                if matches!(tok, Tok::Char(c) if is_corner_punct(c)) {
                    continue;
                }
                cur.col += 1;
                cur.row = 0;
            }
            if cur.col > msg_last_col {
                break 'outer;
            }
            match tok {
                Tok::Char(c) => put(&mut s, c, cur.col, cur.row, 15.5, KAI, 400),
                Tok::Run(r) => put_run(&mut s, &r, cur.col, cur.row, span, 14.0, KAI),
            }
            cur.row += span;
        }
        cur.col += 1;
        cur.row = 1; // paragraph indent
        if cur.col > msg_last_col {
            break;
        }
    }

    // Signature: second to last column, bottom-aligned (common "From" prefixes dropped),
    // then the date in the last column.
    let mut sig_text = cfg.signature.trim();
    for prefix in ["From ", "from ", "FROM "] {
        if let Some(rest) = sig_text.strip_prefix(prefix) {
            sig_text = rest.trim_start();
        }
    }
    let sig_toks = tokens(sig_text);
    let sig_col = cols - 2;
    let spans: Vec<usize> = sig_toks
        .iter()
        .map(|t| match t {
            Tok::Char(_) => 1,
            Tok::Run(r) => run_cells(r, 12.5),
        })
        .collect();
    let mut total = 0;
    let mut keep = 0;
    for sp in &spans {
        if total + sp > rows - 2 {
            break;
        }
        total += sp;
        keep += 1;
    }
    let mut row = rows - total.max(1) - 1;
    for (tok, span) in sig_toks.into_iter().zip(spans).take(keep) {
        match tok {
            Tok::Char(c) => put(&mut s, c, sig_col, row, 14.0, KAI, 400),
            Tok::Run(r) => put_run(&mut s, &r, sig_col, row, span, 12.5, KAI),
        }
        row += span;
    }
    let date_toks = tokens(&now.format("%m月%d日").to_string().trim_start_matches('0').to_string());
    let mut row = rows - date_toks.len() - 1;
    for tok in date_toks {
        match tok {
            Tok::Char(c) => put(&mut s, c, cols - 1, row, 11.0, KAI, 400),
            Tok::Run(r) => put_run(&mut s, &r, cols - 1, row, 1, 11.0, KAI),
        }
        row += 1;
    }

    // Name chop (印章) beside the signature in authentic vermilion cinnabar ink!
    let chop_x = col_x(sig_col) - 11.0;
    let chop_y = row_y(rows - 1) - 2.0;
    kit::rect(&mut s, chop_x, chop_y, 22.0, 22.0, 2.5, "#B92B27");
    kit::rect_stroke(&mut s, chop_x + 2.0, chop_y + 2.0, 18.0, 18.0, 1.5, "#FAF5EB", 0.8);
    let init = kit::initial(&cfg.signature);
    if init == "♥" {
        let _ = write!(s, r##"<path d="{}" fill="#FAF5EB"/>"##, heart_path(chop_x + 11.0, chop_y + 11.5, 5.0));
    } else {
        kit::text(&mut s, chop_x + 11.0, chop_y + 16.5, TextStyle::new(SERIF, 13.0, 700, "#FAF5EB").middle(), &init);
    }

    // small sprig ornament bottom-left of paper
    let _ = write!(
        s,
        r##"<g stroke="#6B836E" stroke-width="0.9" fill="none" stroke-linecap="round"><path d="M28 280 Q34 262 30 246"/><path d="M31 268 q-7 -2 -9 -8 q7 1 9 8 Z" fill="#D5E3D4"/><path d="M31 258 q7 -3 9 -9 q-7 1 -9 9 Z" fill="#D5E3D4"/></g>"##
    );
    s.push_str("</svg>");
    s
}

// ===========================================================================
// Red envelope (红包) — Authentic Chinese Crimson & Warm Gold on Rice Paper
// ===========================================================================

fn red_envelope(cfg: &GiftCardConfig) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, "#FBF6EC");
    let red = "#B91C1C";
    let flap = "#991B1B";
    let gold = "#F4D078";
    let (x, y, w, h) = (36.0, 22.0, 150.0, 256.0);
    kit::rect(&mut s, x, y, w, h, 8.0, red);
    let _ = write!(
        s,
        r##"<path d="M{x} {y1} a8 8 0 0 1 8 -8 H{x2} a8 8 0 0 1 8 8 V{fy} Q{cx} {qy} {x} {fy} Z" fill="{flap}"/>"##,
        y1 = y + 8.0,
        x2 = x + w - 8.0,
        fy = y + 70.0,
        cx = x + w / 2.0,
        qy = y + 122.0,
    );
    kit::rect_stroke(&mut s, x + 6.0, y + 6.0, w - 12.0, h - 12.0, 5.0, gold, 0.9);
    let (sx, sy) = (x + w / 2.0, y + 96.0);
    kit::circle(&mut s, sx, sy, 24.0, "#F9E7B4");
    kit::ring(&mut s, sx, sy, 20.0, red, 1.1);
    kit::text(&mut s, sx, sy + 9.0, TextStyle::new(KAI, 25.0, 400, red).middle(), "福");
    kit::text(&mut s, sx, y + 178.0, TextStyle::new(KAI, 22.0, 400, gold).middle().spacing(4.0), "大吉大利");
    kit::text(&mut s, sx, y + 206.0, TextStyle::new(KAI, 12.0, 400, "#FBE5B8").middle(), &kit::fit(&format!("致 {}", card_name(cfg)), 12.0, w - 24.0));
    // tiny gold coin pattern on the lower edge
    for i in 0..5 {
        let cx = x + 27.0 + i as f32 * 24.0;
        kit::ring(&mut s, cx, y + h - 24.0, 6.0, gold, 1.0);
        kit::rect_stroke(&mut s, cx - 2.0, y + h - 26.0, 4.0, 4.0, 0.0, gold, 0.8);
    }

    let tx = 212.0;
    let tw = 172.0;
    kit::text(&mut s, tx, 72.0, TextStyle::new(KAI, 24.0, 400, "#1F1412"), &kit::fit(&cfg.title, 24.0, tw));
    kit::line(&mut s, tx, 86.0, tx + 36.0, 86.0, red, 1.8);
    for (i, l) in kit::wrap(&cfg.message, 13.5, tw, 7).iter().enumerate() {
        kit::text(&mut s, tx, 112.0 + i as f32 * 21.0, TextStyle::new(KAI, 13.5, 400, "#3A2825"), l);
    }
    kit::text(&mut s, 384.0, 270.0, TextStyle::new(KAI, 12.0, 400, "#7C5A52").end(), &kit::fit(&cfg.signature, 12.0, tw));
    s.push_str("</svg>");
    s
}

// ===========================================================================
// Winter Evergreen & Satin Ribbon (圣诞树 / 冬日松柏礼卡 — Full-Bleed 500×300 -> 800×480)
// ===========================================================================

fn draw_snowflake(s: &mut String, cx: f32, cy: f32, r: f32, color: &str, sw: f32) {
    let mut d = String::with_capacity(180);
    for k in 0..3 {
        let a = k as f32 * std::f32::consts::FRAC_PI_3;
        let dx = a.cos() * r;
        let dy = a.sin() * r;
        let _ = write!(d, "M{:.1} {:.1} L{:.1} {:.1} ", cx - dx, cy - dy, cx + dx, cy + dy);
        // tiny crystalline side-branches near tips for larger snowflakes
        if r >= 4.2 {
            for sign in [-1.0_f32, 1.0_f32] {
                let bx = cx + sign * dx * 0.62;
                let by = cy + sign * dy * 0.62;
                for da in [-0.75_f32, 0.75_f32] {
                    let ba = a + if sign > 0.0 { da } else { std::f32::consts::PI + da };
                    let br = r * 0.34;
                    let _ = write!(
                        d,
                        "M{:.1} {:.1} L{:.1} {:.1} ",
                        bx,
                        by,
                        bx + ba.cos() * br,
                        by + ba.sin() * br
                    );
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
    // Scalloped organic pine boughs along the bottom edge from right to left
    let step = (half_w * 2.0) / scallops as f32;
    for i in 0..scallops {
        let x0 = right_x - i as f32 * step;
        let x1 = x0 - step;
        let xm = (x0 + x1) * 0.5;
        let dip = if i == 0 || i + 1 == scallops { 5.5 } else { 7.5 };
        let arch = base_y - 2.0;
        let _ = write!(
            d,
            "Q{xm:.1} {:.1} {x1:.1} {arch:.1} ",
            base_y + dip
        );
    }
    let _ = write!(
        d,
        "Q{:.1} {mid_y:.1} {cx:.1} {top_y:.1} Z",
        cx - half_w * 0.44
    );
    d
}

fn christmas(cfg: &GiftCardConfig) -> String {
    let mut s = String::with_capacity(28_000);
    // Native 500x300 (exact 5:3 -> 800x480 full-bleed on LX04 with zero sidebars!)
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
        </defs>"##,
    );

    // 1. Full-bleed warm winter parchment sky + subtle radial candlelight aura behind tree
    kit::rect(&mut s, 0.0, 0.0, 500.0, 300.0, 0.0, "url(#xsky)");
    let _ = write!(
        s,
        r##"<circle cx="122" cy="146" r="140" fill="url(#xtree_glow)"/>"##
    );

    // 2. Delicate crystalline snowflakes & snow dots (keeping the letter reading zone airy)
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
        draw_snowflake(&mut s, fx, fy, fr, "#D4C9B6", 0.9);
    }
    let mut rng = kit::Rng::new(kit::seed(&cfg.title) ^ 0x5a0f);
    for _ in 0..46 {
        let x = 8.0 + rng.next_f() * 484.0;
        let y = 8.0 + rng.next_f() * 238.0;
        let r = 0.8 + rng.next_f() * 1.5;
        // Keep central reading column quiet and legible
        if (224.0..412.0).contains(&x) && (56.0..248.0).contains(&y) {
            continue;
        }
        let col = if r > 1.7 { "#DFD5C3" } else { "#E6DEC9" };
        kit::circle(&mut s, x, y, r, col);
    }

    // 3. Full-bleed edge-to-edge layered snowy winter hills (exact 500px full width!)
    s.push_str(
        r##"<path d="M0 242 Q115 224 248 238 T500 230 V300 H0 Z" fill="#E6ECE5"/>
            <path d="M0 256 Q105 244 226 254 T500 248 V300 H0 Z" fill="#F1ECE2"/>
            <path d="M0 269 Q138 258 278 267 T500 262 V300 H0 Z" fill="#FCFBF7"/>
            <path d="M0 269 Q138 258 278 267 T500 262" fill="none" stroke="#E0D8C9" stroke-width="0.9"/>"##,
    );

    // Subtle soft shadow pool under tree and gifts
    let _ = write!(
        s,
        r##"<ellipse cx="122" cy="264" rx="82" ry="9.5" fill="#C4CEC5" opacity="0.55"/>"##
    );

    // 4. Lush 5-Tier Hand-Illustrated Evergreen Tree (cx = 122)
    let cx = 122.0_f32;
    // Wooden trunk with warm bark highlight
    kit::rect(&mut s, cx - 10.5, 222.0, 21.0, 40.0, 2.0, "#5C3822");
    kit::rect(&mut s, cx - 5.0, 224.0, 4.5, 36.0, 1.0, "#764B30");
    // Tiny collar shadow under lowest bough
    let _ = write!(
        s,
        r##"<ellipse cx="{cx}" cy="233" rx="16" ry="3.5" fill="#102C1C" opacity="0.45"/>"##
    );

    // Five overlapping organic scalloped evergreen tiers (bottom -> top)
    let tiers: [(f32, f32, f32, usize); 5] = [
        (164.0, 232.0, 82.0, 6),
        (132.0, 196.0, 69.0, 5),
        (102.0, 162.0, 56.0, 5),
        (74.0, 128.0, 42.0, 4),
        (47.0, 96.0, 28.0, 3),
    ];
    for (idx, (top_y, base_y, half_w, scallops)) in tiers.iter().enumerate() {
        // Soft drop shadow cast onto tier below
        let sh = scalloped_bough_path(cx, top_y + 3.0, base_y + 3.5, *half_w - 1.0, *scallops);
        let _ = write!(s, r##"<path d="{sh}" fill="#0D291A" opacity="0.28"/>"##);

        // Main lush pine tier
        let body = scalloped_bough_path(cx, *top_y, *base_y, *half_w, *scallops);
        let _ = write!(
            s,
            r##"<path d="{body}" fill="url(#xpine)" stroke="#123622" stroke-width="0.9" stroke-linejoin="round"/>"##
        );

        // Delicate sunlit spruce bough highlight strokes on upper-left side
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

        // Gentle snow-frosting accents on outer pine tips
        let frost_y = base_y - 3.5;
        let _ = write!(
            s,
            r##"<path d="M{:.1} {:.1} Q{:.1} {:.1} {:.1} {:.1}" fill="none" stroke="#FAF6EC" stroke-width="{}" stroke-linecap="round" opacity="0.88"/>
                <path d="M{:.1} {:.1} Q{:.1} {:.1} {:.1} {:.1}" fill="none" stroke="#FAF6EC" stroke-width="{}" stroke-linecap="round" opacity="0.82"/>"##,
            cx - half_w + 3.0,
            frost_y,
            cx - half_w + 10.0,
            frost_y + 3.8,
            cx - half_w + 17.0,
            frost_y + 1.5,
            if idx < 2 { "2.2" } else { "1.8" },
            cx + half_w - 17.0,
            frost_y + 1.5,
            cx + half_w - 10.0,
            frost_y + 3.8,
            cx + half_w - 3.0,
            frost_y,
            if idx < 2 { "2.2" } else { "1.8" }
        );
    }

    // 5. Sweeping Golden Fairy-Light Garlands + Glowing Warm Bulbs (hugging inner pine boughs)
    let garlands: [(f32, f32, f32, f32, f32); 4] = [
        (104.0, 82.0, 141.0, 90.0, 96.0),
        (93.0, 114.0, 152.0, 123.0, 132.0),
        (80.0, 149.0, 165.0, 159.0, 171.0),
        (65.0, 187.0, 179.0, 199.0, 212.0),
    ];
    for (x0, y0, x1, y1, qy) in garlands {
        let qx = (x0 + x1) * 0.5;
        let _ = write!(
            s,
            r##"<path d="M{x0:.1} {y0:.1} Q{qx:.1} {qy:.1} {x1:.1} {y1:.1}" fill="none" stroke="#DFB459" stroke-width="1.3" opacity="0.9"/>
                <path d="M{x0:.1} {y0:.1} Q{qx:.1} {qy:.1} {x1:.1} {y1:.1}" fill="none" stroke="#FFF0B8" stroke-width="1.5" stroke-dasharray="1.2 6.5" stroke-linecap="round" opacity="0.85"/>"##
        );
        // Place 3 warm glowing fairy lights along each quadratic curve
        for t in [0.22_f32, 0.50_f32, 0.78_f32] {
            let mt = 1.0 - t;
            let lx = mt * mt * x0 + 2.0 * mt * t * qx + t * t * x1;
            let ly = mt * mt * y0 + 2.0 * mt * t * qy + t * t * y1;
            let _ = write!(
                s,
                r##"<circle cx="{lx:.1}" cy="{ly:.1}" r="4.3" fill="#F8C852" opacity="0.35"/>
                    <circle cx="{lx:.1}" cy="{ly:.1}" r="1.7" fill="#FFF7D6"/>"##
            );
        }
    }

    // 6. Glossy 3D Glass Bauble Ornaments (Ruby Crimson, Champagne Gold & Warm Pearl)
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
        // Tiny golden cap + glossy sphere + specular highlight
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

    // 7. Radiant Champagne-Gold Treetop Star
    let star_y = 37.0_f32;
    let _ = write!(
        s,
        r##"<circle cx="{cx}" cy="{star_y}" r="22" fill="url(#xstar_glow)"/>"##
    );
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

    // 8. Wrapped Gift Boxes Nestled Under the Tree
    // Left ruby box with gold ribbon & mini bow
    kit::rect(&mut s, 50.0, 238.0, 32.0, 24.0, 2.0, "#B1252C");
    kit::rect(&mut s, 48.5, 235.0, 35.0, 5.5, 1.5, "#C7323A");
    kit::rect(&mut s, 63.5, 235.0, 5.0, 27.0, 0.0, "#F0CA6C");
    kit::rect(&mut s, 50.0, 247.5, 32.0, 4.0, 0.0, "#F0CA6C");
    let _ = write!(
        s,
        r##"<path d="M66 235 C59 229 56 234 66 235 C73 229 76 234 66 235" fill="#F0CA6C" stroke="#B68726" stroke-width="0.7"/>"##
    );

    // Small champagne-gold box in front
    kit::rect(&mut s, 86.0, 248.0, 22.0, 17.0, 1.8, "#E8C16A");
    kit::rect(&mut s, 95.0, 248.0, 4.0, 17.0, 0.0, "#245C3E");
    kit::rect(&mut s, 86.0, 255.0, 22.0, 3.2, 0.0, "#245C3E");

    // Right pine-green gift box with burgundy ribbon & bow
    kit::rect(&mut s, 148.0, 235.0, 38.0, 27.0, 2.0, "#265E40");
    kit::rect(&mut s, 146.5, 232.0, 41.0, 6.0, 1.5, "#2F724E");
    kit::rect(&mut s, 164.5, 232.0, 5.0, 30.0, 0.0, "#C4353C");
    kit::rect(&mut s, 148.0, 246.0, 38.0, 4.2, 0.0, "#C4353C");
    let _ = write!(
        s,
        r##"<path d="M167 232 C160 225 156 231 167 232 C174 225 178 231 167 232" fill="#C4353C" stroke="#8A1C22" stroke-width="0.7"/>"##
    );

    // 9. Right-Side Satin Ribbon Architecture (Timeless — No "Merry Christmas"!)
    // Vertical crimson-burgundy satin ribbon near right edge + delicate gold stitching
    let rx_rib = 434.0_f32;
    let rw_rib = 18.0_f32;
    kit::rect(&mut s, rx_rib, 0.0, rw_rib, 300.0, 0.0, "url(#xrib_v)");
    kit::dashed(&mut s, rx_rib + 2.5, 0.0, rx_rib + 2.5, 300.0, "#ECCB7E", 0.7, "3 2.2");
    kit::dashed(&mut s, rx_rib + rw_rib - 2.5, 0.0, rx_rib + rw_rib - 2.5, 300.0, "#ECCB7E", 0.7, "3 2.2");

    // Horizontal satin ribbon band sweeping across top-right with crisp swallowtail left tip
    let ry_rib = 34.0_f32;
    let rh_rib = 14.0_f32;
    let _ = write!(
        s,
        r##"<path d="M226 {ry_rib} H500 V{yb} H226 L234 {ym} Z" fill="url(#xrib_h)"/>"##,
        yb = ry_rib + rh_rib,
        ym = ry_rib + rh_rib * 0.5
    );
    kit::dashed(&mut s, 234.0, ry_rib + 2.2, 500.0, ry_rib + 2.2, "#ECCB7E", 0.65, "3 2.2");
    kit::dashed(&mut s, 234.0, ry_rib + rh_rib - 2.2, 500.0, ry_rib + rh_rib - 2.2, "#ECCB7E", 0.65, "3 2.2");

    // Sculpted Satin Bow at the ribbon intersection (443, 41)
    let (bx, by) = (rx_rib + rw_rib * 0.5, ry_rib + rh_rib * 0.5);
    // Subtle soft shadow beneath bow
    let _ = write!(
        s,
        r##"<ellipse cx="{bx}" cy="{:.1}" rx="34" ry="11" fill="#4E161A" opacity="0.09"/>"##,
        by + 5.0
    );
    // Flowing swallowtail ribbon tails below bow
    let _ = write!(
        s,
        r##"<path d="M{bx} {by} Q{:.1} {:.1} {:.1} {:.1} L{:.1} {:.1} L{:.1} {:.1} Q{:.1} {:.1} {bx} {by} Z" fill="url(#xrib_loop)" stroke="#F4D992" stroke-width="0.7"/>
            <path d="M{bx} {by} Q{:.1} {:.1} {:.1} {:.1} L{:.1} {:.1} L{:.1} {:.1} Q{:.1} {:.1} {bx} {by} Z" fill="url(#xrib_loop)" stroke="#F4D992" stroke-width="0.7"/>"##,
        bx - 12.0, by + 18.0, bx - 28.0, by + 39.0, bx - 18.0, by + 36.0, bx - 14.0, by + 44.0, bx - 4.0, by + 22.0,
        bx + 12.0, by + 18.0, bx + 28.0, by + 39.0, bx + 18.0, by + 36.0, bx + 14.0, by + 44.0, bx + 4.0, by + 22.0
    );
    // Plush, fuller double satin loops (left & right) with inner fold crease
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
    // Satin center knot
    kit::rect(&mut s, bx - 6.8, by - 6.8, 13.6, 13.6, 4.2, "#8E1E25");
    kit::rect_stroke(&mut s, bx - 6.8, by - 6.8, 13.6, 13.6, 4.2, "#F4D992", 0.9);

    // 10. Hanging Signature Card Tied to the Bow with Golden Twine!
    // (Eyelet at (441, 158) rotated 5.5° around (441, 200) lands at ~(445.0, 158.2))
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
    if let Some(uri) = photo_uri(cfg) {
        s.push_str(r##"<g transform="rotate(5.5 441 200)">"##);
        kit::rect(&mut s, 405.0, 146.0, 76.0, 94.0, 3.0, "#D6CEC0");
        kit::rect(&mut s, 403.0, 144.0, 76.0, 94.0, 3.0, "#FFFDF9");
        kit::rect_stroke(&mut s, 403.0, 144.0, 76.0, 94.0, 3.0, "#9E242B", 1.1);
        clipped_photo(&mut s, "xmas-tag-photo", &uri, 409.0, 150.0, 64.0, 64.0, 1.5, false);
        let sig = kit::fit(&cfg.signature, 9.0, 66.0);
        kit::text(&mut s, 441.0, 229.0, TextStyle::new(KAI, 9.0, 400, "#2A221E").middle(), &sig);
        s.push_str("</g>");
    } else {
        s.push_str(r##"<g transform="rotate(5.5 441 200)">"##);
        // Soft paper drop shadow
        s.push_str(
            r##"<path d="M443 146 L477 164 V257 H409 V164 Z" fill="#C9C0B0" opacity="0.48"/>"##,
        );
        // Chamfered ivory stationery hang-tag
        s.push_str(
            r##"<path d="M441 143 L475 161 V254 H407 V161 Z" fill="#FFFDF8" stroke="#9B232A" stroke-width="1.2" stroke-linejoin="round"/>
                <path d="M441 148 L470 163.5 V249 H412 V163.5 Z" fill="none" stroke="#E5D7C2" stroke-width="0.75" stroke-linejoin="round"/>"##,
        );
        // Brass metal eyelet ring
        kit::circle(&mut s, 441.0, 158.0, 4.2, "#E8C36E");
        kit::circle(&mut s, 441.0, 158.0, 2.3, "#FBF7EE");
        // Tag contents: FROM + handwritten signature
        kit::text(
            &mut s,
            441.0,
            182.0,
            TextStyle::new(MONO, 7.5, 700, "#A07A46").middle().spacing(1.5),
            "FROM",
        );
        kit::line(&mut s, 427.0, 188.0, 455.0, 188.0, "#E4D5BC", 0.8);
        let sig_lines = kit::wrap(&cfg.signature, 11.5, 56.0, 4);
        let start_y = if sig_lines.len() <= 2 { 208.0 } else { 202.0 };
        for (i, l) in sig_lines.iter().enumerate() {
            kit::text(
                &mut s,
                441.0,
                start_y + i as f32 * 15.5,
                TextStyle::new(KAI, 11.5, 400, "#26201D").middle(),
                l,
            );
        }
        s.push_str("</g>");
    }

    // 11. Clean, Timeless Editorial Letter Column (x = 228..396) — No "Merry Christmas"
    let tx = 228.0_f32;
    let tw = 166.0_f32;
    kit::text(
        &mut s,
        tx,
        92.0,
        TextStyle::new(KAI, 24.0, 400, "#1D241F"),
        &kit::fit(&cfg.title, 24.0, tw),
    );
    // Crimson accent bar + tiny gold diamond flourish
    kit::line(&mut s, tx, 105.0, tx + 36.0, 105.0, "#A5262D", 1.8);
    let _ = write!(
        s,
        r##"<polygon points="{:.1},105 {:.1},102.2 {:.1},105 {:.1},107.8" fill="#D9A840"/>"##,
        tx + 43.0,
        tx + 45.8,
        tx + 48.6,
        tx + 45.8
    );

    for (i, l) in kit::wrap(&cfg.message, 13.5, tw, 6).iter().enumerate() {
        kit::text(
            &mut s,
            tx,
            132.0 + i as f32 * 22.0,
            TextStyle::new(KAI, 13.5, 400, "#313632"),
            l,
        );
    }

    s.push_str("</svg>");
    s
}
