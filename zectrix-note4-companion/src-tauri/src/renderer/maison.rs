//! Luxury-poster gift cards (MAISON / NOIR frames): tracked uppercase wordmarks, Didone display
//! type and a lot of white (or black) space.

use std::fmt::Write as _;

use chrono::{DateTime, Datelike, Local, Utc};

use super::esc;
use super::kit::{self, TextStyle};

pub const DIDONE: &str = "'Bodoni Moda', 'Noto Serif SC'";
/// Small-optical-size cut with sturdier hairlines; e-ink loses the display cut's hairlines < ~50px.
pub const DIDONE_T: &str = "'Bodoni Moda Text', 'Noto Serif SC'";
pub const GROT: &str = "Inter, 'Noto Sans SC Light', 'Noto Sans CJK SC'";
pub const HEI: &str = "'Noto Sans SC Light', 'Noto Sans CJK SC'";

const INK: &str = "#111111";
const SOFT: &str = "#4A4A4A";
const MUTED: &str = "#8A8A8A";
const HAIR: &str = "#CFCFCF";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn local(ts: i64) -> DateTime<Local> {
    DateTime::<Utc>::from_timestamp(ts, 0)
        .unwrap_or_default()
        .with_timezone(&Local)
}

#[derive(Clone, Copy, PartialEq)]
enum Al {
    L,
    C,
    R,
}

/// Tracked text. SVG letter-spacing also trails the last glyph, so centred / right-aligned
/// runs are nudged by the trailing space to sit optically where intended.
#[allow(clippy::too_many_arguments)]
fn tt(s: &mut String, x: f32, y: f32, size: f32, weight: u16, family: &str, fill: &str, ls: f32, al: Al, text: &str) {
    let (anchor, dx) = match al {
        Al::L => ("start", 0.0),
        Al::C => ("middle", ls / 2.0),
        Al::R => ("end", ls),
    };
    let _ = write!(
        s,
        r##"<text x="{:.1}" y="{y:.1}" font-family="{family}" font-weight="{weight}" font-size="{size}" fill="{fill}" text-anchor="{anchor}" letter-spacing="{ls}">{}</text>"##,
        x + dx,
        esc(text)
    );
}

fn italic(s: &mut String, x: f32, y: f32, size: f32, family: &str, fill: &str, al: Al, text: &str) {
    let st = TextStyle::new(family, size, 400, fill).italic();
    let st = match al {
        Al::L => st,
        Al::C => st.middle(),
        Al::R => st.end(),
    };
    kit::text(s, x, y, st, text);
}

fn date_en(ts: i64) -> String {
    let d = local(ts);
    format!("{:02}.{:02}.{}", d.day(), d.month(), d.year())
}

// ===========================================================================
// 1. MAISON — centred fragrance-poster composition
// ===========================================================================

// ===========================================================================
// 2. NOIR — black campaign block + white detail panel
// ===========================================================================

// ===========================================================================
// 3. COVER — fashion-magazine cover
// ===========================================================================

// ===========================================================================
// 4. STUDIO — product-page minimalism
// ===========================================================================

// ===========================================================================
// Shared pages
// ===========================================================================

// ===========================================================================
// Gift cards in the same language
// ===========================================================================

/// "Maison" card: centred like a perfume box / invitation.
pub fn gift_maison(name: &str, message: &str, signature: &str, now_ts: i64) -> String {
    let mut s = String::with_capacity(8_000);
    kit::svg_open(&mut s, "#FFFFFF");
    kit::rect_stroke(&mut s, 14.0, 14.0, 372.0, 272.0, 0.0, INK, 0.8);
    kit::rect_stroke(&mut s, 19.0, 19.0, 362.0, 262.0, 0.0, HAIR, 0.6);
    tt(&mut s, 200.0, 48.0, 7.5, 600, GROT, INK, 5.0, Al::C, "MAISON  —  N°1");
    italic(&mut s, 200.0, 92.0, 22.0, DIDONE_T, SOFT, Al::C, "pour");
    let spaced: String = name.chars().map(|c| c.to_string()).collect::<Vec<_>>().join(" ");
    tt(&mut s, 200.0, 142.0, 40.0, 400, HEI, INK, 6.0, Al::C, &kit::fit(&spaced, 40.0, 330.0));
    kit::rect(&mut s, 186.0, 162.0, 28.0, 0.8, 0.0, INK);
    for (i, l) in kit::wrap(message, 11.5, 290.0, 3).iter().enumerate() {
        tt(&mut s, 200.0, 186.0 + i as f32 * 17.0, 10.5, 400, HEI, SOFT, 1.2, Al::C, l);
    }
    tt(&mut s, 200.0, 256.0, 7.5, 600, GROT, INK, 4.5, Al::C, &signature.to_uppercase());
    let d = local(now_ts);
    let roman = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII"][d.month0() as usize];
    tt(&mut s, 200.0, 271.0, 9.0, 400, DIDONE_T, MUTED, 2.0, Al::C, &format!("{} · {} · {}", d.day(), roman, d.year()));
    s.push_str("</svg>");
    s
}

/// "Noir" card: black campaign page; optional photo bleeds off the right edge.
pub fn gift_noir(name: &str, message: &str, signature: &str, photo: Option<&str>, now_ts: i64) -> String {
    let mut s = String::with_capacity(8_000);
    kit::svg_open(&mut s, "#0B0B0B");
    let text_w = if let Some(uri) = photo {
        let _ = write!(
            s,
            r##"<defs><clipPath id="noir-photo"><rect x="210" y="0" width="190" height="300"/></clipPath></defs><image x="210" y="0" width="190" height="300" preserveAspectRatio="xMidYMid slice" clip-path="url(#noir-photo)" href="{u}" xlink:href="{u}"/>"##,
            u = esc(uri)
        );
        170.0
    } else {
        italic(&mut s, 380.0, 262.0, 120.0, DIDONE, "#242424", Al::R, "N°1");
        340.0
    };
    tt(&mut s, 26.0, 40.0, 7.5, 600, GROT, "#FFFFFF", 4.5, Al::L, "FOR");
    let spaced: String = name.chars().map(|c| c.to_string()).collect::<Vec<_>>().join(" ");
    tt(&mut s, 24.0, 98.0, 42.0, 400, HEI, "#FFFFFF", 4.0, Al::L, &kit::fit(&spaced, 42.0, text_w + 10.0));
    kit::rect(&mut s, 26.0, 118.0, 26.0, 1.2, 0.0, "#FFFFFF");
    // 1px tracking per glyph: wrap against a narrower measure so lines never touch the photo.
    for (i, l) in kit::wrap(message, 11.5, text_w, 5).iter().enumerate() {
        tt(&mut s, 26.0, 146.0 + i as f32 * 18.0, 10.5, 400, HEI, "#D0D0D0", 1.0, Al::L, l);
    }
    tt(&mut s, 26.0, 272.0, 7.5, 600, GROT, "#FFFFFF", 4.0, Al::L, &signature.to_uppercase());
    tt(&mut s, 26.0, 285.0, 6.5, 400, GROT, "#9A9A9A", 2.4, Al::L, &date_en(now_ts));
    s.push_str("</svg>");
    s
}
