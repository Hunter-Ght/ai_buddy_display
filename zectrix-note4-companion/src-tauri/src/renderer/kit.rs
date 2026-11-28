//! Small SVG drawing + typesetting helpers shared by the newer themes and gift cards.

use std::fmt::Write as _;

use super::esc;

pub const SANS: &str = "Noto Sans CJK SC";
pub const MONO: &str = "JetBrains Mono, Noto Sans CJK SC";
pub const SERIF: &str = "Noto Serif SC, Noto Sans CJK SC";
pub const KAI: &str = "LXGW WenKai, Noto Sans CJK SC";
pub const SONG: &str = "Noto Serif SC, Noto Sans CJK SC";
pub const FANG: &str = "'Zhuque Fangsong (technical preview)', 'Noto Serif SC', 'Noto Sans CJK SC'";
pub const GARA: &str = "EB Garamond, Noto Serif SC";

#[derive(Clone, Copy)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

impl Anchor {
    fn attr(self) -> &'static str {
        match self {
            Anchor::Start => "start",
            Anchor::Middle => "middle",
            Anchor::End => "end",
        }
    }
}

/// Text style; build with [`TextStyle::new`] and chain modifiers.
#[derive(Clone, Copy)]
pub struct TextStyle<'a> {
    pub size: f32,
    pub weight: u16,
    pub family: &'a str,
    pub fill: &'a str,
    pub anchor: Anchor,
    pub spacing: f32,
    pub italic: bool,
}

impl<'a> TextStyle<'a> {
    pub fn new(family: &'a str, size: f32, weight: u16, fill: &'a str) -> Self {
        Self {
            size,
            weight,
            family,
            fill,
            anchor: Anchor::Start,
            spacing: 0.0,
            italic: false,
        }
    }
    pub fn italic(mut self) -> Self {
        self.italic = true;
        self
    }
    pub fn middle(mut self) -> Self {
        self.anchor = Anchor::Middle;
        self
    }
    pub fn end(mut self) -> Self {
        self.anchor = Anchor::End;
        self
    }
    pub fn spacing(mut self, ls: f32) -> Self {
        self.spacing = ls;
        self
    }
}

pub fn text(s: &mut String, x: f32, y: f32, st: TextStyle, content: &str) {
    let _ = write!(
        s,
        r##"<text x="{x:.1}" y="{y:.1}" font-family="{f}" font-weight="{w}" font-size="{sz}" fill="{fill}" text-anchor="{a}""##,
        f = st.family,
        w = st.weight,
        sz = st.size,
        fill = st.fill,
        a = st.anchor.attr()
    );
    if st.spacing != 0.0 {
        let _ = write!(s, r##" letter-spacing="{}""##, st.spacing);
    }
    if st.italic {
        s.push_str(r##" font-style="italic""##);
    }
    let _ = write!(s, ">{}</text>", esc(content));
}

pub fn rect(s: &mut String, x: f32, y: f32, w: f32, h: f32, rx: f32, fill: &str) {
    let _ = write!(
        s,
        r##"<rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" rx="{rx}" fill="{fill}"/>"##
    );
}

pub fn rect_stroke(s: &mut String, x: f32, y: f32, w: f32, h: f32, rx: f32, stroke: &str, sw: f32) {
    let _ = write!(
        s,
        r##"<rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" rx="{rx}" fill="none" stroke="{stroke}" stroke-width="{sw}"/>"##
    );
}

pub fn line(s: &mut String, x1: f32, y1: f32, x2: f32, y2: f32, stroke: &str, sw: f32) {
    let _ = write!(
        s,
        r##"<line x1="{x1:.1}" y1="{y1:.1}" x2="{x2:.1}" y2="{y2:.1}" stroke="{stroke}" stroke-width="{sw}"/>"##
    );
}

pub fn dashed(s: &mut String, x1: f32, y1: f32, x2: f32, y2: f32, stroke: &str, sw: f32, dash: &str) {
    let _ = write!(
        s,
        r##"<line x1="{x1:.1}" y1="{y1:.1}" x2="{x2:.1}" y2="{y2:.1}" stroke="{stroke}" stroke-width="{sw}" stroke-dasharray="{dash}"/>"##
    );
}

pub fn circle(s: &mut String, cx: f32, cy: f32, r: f32, fill: &str) {
    let _ = write!(
        s,
        r##"<circle cx="{cx:.1}" cy="{cy:.1}" r="{r:.1}" fill="{fill}"/>"##
    );
}

pub fn ring(s: &mut String, cx: f32, cy: f32, r: f32, stroke: &str, sw: f32) {
    let _ = write!(
        s,
        r##"<circle cx="{cx:.1}" cy="{cy:.1}" r="{r:.1}" fill="none" stroke="{stroke}" stroke-width="{sw}"/>"##
    );
}

pub fn svg_open(s: &mut String, bg: &str) {
    s.push_str(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="400" height="300" viewBox="0 0 400 300">"##,
    );
    rect(s, 0.0, 0.0, 400.0, 300.0, 0.0, bg);
}

// ---------------------------------------------------------------------------
// Typesetting
// ---------------------------------------------------------------------------

fn is_wide(c: char) -> bool {
    !c.is_ascii()
}

/// Approximate advance width of a string at `size` px (CJK = 1em, Latin ≈ 0.58em).
pub fn width(s: &str, size: f32) -> f32 {
    s.chars()
        .map(|c| if is_wide(c) { size } else { size * 0.58 })
        .sum()
}

/// Width with a custom Latin advance ratio (e.g. ≈0.45 for Garamond italic, ≈0.5 for Song/Fang).
pub fn width_r(s: &str, size: f32, latin: f32) -> f32 {
    s.chars()
        .map(|c| if is_wide(c) { size } else { size * latin })
        .sum()
}

/// Truncates to fit `max_w`, appending an ellipsis when cut.
pub fn fit(s: &str, size: f32, max_w: f32) -> String {
    if width(s, size) <= max_w {
        return s.to_string();
    }
    let ell = width("…", size);
    let mut out = String::new();
    let mut used = 0.0;
    for c in s.chars() {
        let cw = width(&c.to_string(), size);
        if used + cw + ell > max_w {
            break;
        }
        out.push(c);
        used += cw;
    }
    out.trim_end().to_string() + "…"
}

/// Punctuation that must not start a line (避头点).
fn no_line_start(c: char) -> bool {
    "，。、！？；：）」』》〉】”’…·,.!?;:)".contains(c)
}

/// Word-aware wrapping: Latin words stay intact, CJK breaks per character, closing punctuation
/// never starts a line. The last line gets an ellipsis when text is cut by `max_lines`.
pub fn wrap(text: &str, size: f32, max_w: f32, max_lines: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut truncated = false;

    'paras: for para in text.split('\n') {
        // Tokenise: Latin word (+ trailing spaces) or single wide char.
        let mut tokens: Vec<String> = Vec::new();
        let mut word = String::new();
        for c in para.chars() {
            if is_wide(c) {
                if !word.is_empty() {
                    tokens.push(std::mem::take(&mut word));
                }
                tokens.push(c.to_string());
            } else if c == ' ' {
                word.push(c);
                tokens.push(std::mem::take(&mut word));
            } else {
                word.push(c);
            }
        }
        if !word.is_empty() {
            tokens.push(word);
        }

        let mut cur = String::new();
        for tok in tokens {
            let candidate = format!("{cur}{tok}");
            let first = tok.chars().next().unwrap_or(' ');
            if width(candidate.trim_end(), size) <= max_w || cur.is_empty() {
                // Hard-split an over-long single Latin word.
                if cur.is_empty() && width(&tok, size) > max_w {
                    let mut piece = String::new();
                    for c in tok.chars() {
                        if width(&format!("{piece}{c}"), size) > max_w && !piece.is_empty() {
                            lines.push(std::mem::take(&mut piece));
                            if lines.len() >= max_lines {
                                truncated = true;
                                break 'paras;
                            }
                        }
                        piece.push(c);
                    }
                    cur = piece;
                } else {
                    cur = candidate;
                }
            } else if no_line_start(first) && tok.chars().count() == 1 {
                // Hang the punctuation on the current line instead of orphaning it.
                cur = candidate;
            } else {
                lines.push(cur.trim_end().to_string());
                if lines.len() >= max_lines {
                    truncated = true;
                    break 'paras;
                }
                cur = tok.trim_start().to_string();
            }
        }
        lines.push(cur.trim_end().to_string());
        if lines.len() >= max_lines {
            break;
        }
    }

    // Anything left unconsumed means we were cut short.
    let consumed: usize = lines.iter().map(|l| l.chars().filter(|c| !c.is_whitespace()).count()).sum();
    let total: usize = text.chars().filter(|c| !c.is_whitespace()).count();
    if truncated || consumed < total {
        if let Some(last) = lines.last_mut() {
            let with = format!("{last}…");
            *last = if width(&with, size) <= max_w {
                with
            } else {
                // Force `fit` to cut: pad beyond the limit, it re-adds the ellipsis.
                fit(&format!("{last}{}", "　".repeat(4)), size, max_w)
            };
        }
    }
    while lines.last().is_some_and(|l| l.is_empty()) && lines.len() > 1 {
        lines.pop();
    }
    lines
}

/// Deterministic 64-bit hash (FNV-1a) for decorative pseudo-randomness that is stable across
/// renders, so the e-ink content hash does not change between identical frames.
pub fn seed(text: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in text.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }
    pub fn next_f(&mut self) -> f32 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let v = self.0.wrapping_mul(0x2545F4914F6CDD1D);
        (v >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// First meaningful character of a signature, used for wax seals / name chops.
pub fn initial(sig: &str) -> String {
    let mut t = sig.trim();
    for prefix in ["From ", "from ", "FROM ", "By ", "by ", "——", "—", "-", "致"] {
        if let Some(rest) = t.strip_prefix(prefix) {
            t = rest.trim_start();
        }
    }
    t.chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "♥".into())
}

// ---------------------------------------------------------------------------
// 5×7 dot-matrix glyphs (digits, %, :, -)
// ---------------------------------------------------------------------------

fn glyph(c: char) -> Option<[u8; 7]> {
    Some(match c {
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111],
        '3' => [0b11111, 0b00010, 0b00100, 0b00010, 0b00001, 0b10001, 0b01110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        '%' => [0b11000, 0b11001, 0b00010, 0b00100, 0b01000, 0b10011, 0b00011],
        ':' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        _ => return None,
    })
}

fn glyph_cols(c: char) -> i32 {
    if c == ':' {
        3
    } else {
        5
    }
}

/// Width in px of a dot-matrix string at pixel size `px` (1 px column gap between glyphs).
pub fn dot_width(text: &str, px: f32) -> f32 {
    let cols: i32 = text.chars().map(|c| glyph_cols(c) + 1).sum::<i32>() - 1;
    cols.max(0) as f32 * px
}

/// Draws `text` as LED-style dot-matrix squares with the top-left at (x, y).
pub fn dot_text(s: &mut String, x: f32, y: f32, px: f32, fill: &str, text: &str) {
    let dot = (px - (px * 0.12).max(0.5)).max(1.0);
    let mut cx = x;
    for c in text.chars() {
        let Some(rows) = glyph(c) else {
            cx += 6.0 * px;
            continue;
        };
        let cols = glyph_cols(c);
        // ':' uses the middle three columns of the 5-wide pattern.
        let shift = if cols == 3 { 1 } else { 0 };
        for (ry, bits) in rows.iter().enumerate() {
            for col in 0..cols {
                let bit = 4 - (col + shift);
                if bits >> bit & 1 == 1 {
                    let _ = write!(
                        s,
                        r##"<rect x="{:.1}" y="{:.1}" width="{dot:.1}" height="{dot:.1}" fill="{fill}"/>"##,
                        cx + col as f32 * px,
                        y + ry as f32 * px
                    );
                }
            }
        }
        cx += (cols + 1) as f32 * px;
    }
}

/// Draws a sprite from rows of `#` (ink) / `+` (mid-gray) / `.` (empty) at pixel size `px`.
pub fn sprite(s: &mut String, x: f32, y: f32, px: f32, ink: &str, mid: &str, rows: &[&str]) {
    for (ry, row) in rows.iter().enumerate() {
        for (rx, ch) in row.chars().enumerate() {
            let fill = match ch {
                '#' => ink,
                '+' => mid,
                _ => continue,
            };
            let _ = write!(
                s,
                r##"<rect x="{:.1}" y="{:.1}" width="{px}" height="{px}" fill="{fill}"/>"##,
                x + rx as f32 * px,
                y + ry as f32 * px
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_keeps_words_and_hangs_punctuation() {
        let lines = wrap("代码跑得飞快，灵感永不枯竭。", 14.0, 14.0 * 6.0, 4);
        // "，" must not start the second line.
        assert!(lines.iter().all(|l| !l.starts_with('，')));
        let latin = wrap("every Agent finished", 10.0, 60.0, 5);
        assert!(latin.iter().any(|l| l.contains("Agent")));
    }

    #[test]
    fn wrap_marks_truncation_with_ellipsis() {
        let lines = wrap("一二三四五六七八九十一二三四五六七八九十", 10.0, 50.0, 2);
        assert_eq!(lines.len(), 2);
        assert!(lines[1].ends_with('…'));
    }

    #[test]
    fn initial_skips_common_prefixes() {
        assert_eq!(initial("From Your Friend · 2026"), "Y");
        assert_eq!(initial("—— 小林"), "小");
        assert_eq!(initial(""), "♥");
    }
}
