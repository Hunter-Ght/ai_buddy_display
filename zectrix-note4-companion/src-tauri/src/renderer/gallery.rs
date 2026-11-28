//! High-craft 400x300 E-Ink Photo & Diagram Gallery renderer.
//! Produces clean continuous-tone grayscale PNGs so `zectrix-sdk` performs optimal
//! device-palette quantization and Floyd–Steinberg dithering without double-dithering.

use anyhow::{Context, Result};
use base64::Engine as _;
use image::imageops::FilterType;
use image::{GrayImage, Luma, RgbImage};
use std::io::Cursor;

use crate::models::{GalleryFit, GalleryFrame, GalleryTone};
use crate::renderer::{EInkRenderer, CANVAS_H, CANVAS_W};

/// Renders an image into a 400x300 continuous-tone PNG tailored for ZECTRIX NOTE4.
pub fn render_gallery_png(
    renderer: &EInkRenderer,
    raw_image: &[u8],
    fit: GalleryFit,
    tone: GalleryTone,
    frame: GalleryFrame,
    caption: &str,
) -> Result<Vec<u8>> {
    let decoded = image::load_from_memory(raw_image).context("解码画廊图片失败")?;

    // Compute inner aperture rectangle based on chosen framing
    let (ax, ay, aw, ah) = match frame {
        GalleryFrame::Borderless => (0u32, 0u32, CANVAS_W, CANVAS_H),
        GalleryFrame::GalleryMat => {
            if caption.trim().is_empty() {
                (18, 16, 364, 268)
            } else {
                (18, 14, 364, 252)
            }
        }
        GalleryFrame::Polaroid => (22, 16, 356, 234),
    };

    // Resize / fit onto clean white aperture canvas
    let mut aperture = GrayImage::from_pixel(aw, ah, Luma([255]));
    let rgb_src = flatten_alpha_on_white(&decoded);

    match fit {
        GalleryFit::Contain => {
            let resized = image::DynamicImage::ImageRgb8(rgb_src).resize(aw, ah, FilterType::Lanczos3);
            let gray = resized.to_luma8();
            let ox = (aw.saturating_sub(gray.width())) / 2;
            let oy = (ah.saturating_sub(gray.height())) / 2;
            for (x, y, px) in gray.enumerate_pixels() {
                aperture.put_pixel(ox + x, oy + y, *px);
            }
        }
        GalleryFit::Cover => {
            let cropped = image::DynamicImage::ImageRgb8(rgb_src)
                .resize_to_fill(aw, ah, FilterType::Lanczos3)
                .to_luma8();
            aperture = cropped;
        }
    }

    // Apply E-ink tone curve tailored to either Diagrams/Docs or Fine-Art Photos
    let processed = match tone {
        GalleryTone::Document => enhance_document(&aperture),
        GalleryTone::Photo => enhance_photo(&aperture),
    };

    // Fast path for borderless with no overlay text
    if frame == GalleryFrame::Borderless {
        let mut out = Cursor::new(Vec::new());
        image::DynamicImage::ImageLuma8(processed)
            .write_to(&mut out, image::ImageFormat::Png)
            .context("编码画廊 PNG 失败")?;
        return Ok(out.into_inner());
    }

    // Encode processed aperture PNG as embedded SVG image so frames & typography are razor-sharp
    let mut ap_buf = Cursor::new(Vec::new());
    image::DynamicImage::ImageLuma8(processed)
        .write_to(&mut ap_buf, image::ImageFormat::Png)
        .context("编码裁切图失败")?;
    let uri = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(ap_buf.into_inner())
    );

    let clean_caption = caption.trim();
    let mut svg = String::with_capacity(uri.len() + 2048);
    svg.push_str(r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300" viewBox="0 0 400 300">"##);

    match frame {
        GalleryFrame::Borderless => {}
        GalleryFrame::GalleryMat => {
            svg.push_str(r##"<rect x="0" y="0" width="400" height="300" fill="#FAFAFA"/>"##);
            svg.push_str(r##"<rect x="6" y="6" width="388" height="288" fill="none" stroke="#E0E0E0" stroke-width="1"/>"##);
            svg.push_str(&format!(
                r##"<rect x="{bx}" y="{by}" width="{bw}" height="{bh}" fill="#FFFFFF" stroke="#CCCCCC" stroke-width="1"/>
                   <image x="{ax}" y="{ay}" width="{aw}" height="{ah}" preserveAspectRatio="none" href="{uri}"/>"##,
                bx = ax - 1,
                by = ay - 1,
                bw = aw + 2,
                bh = ah + 2,
            ));
            if !clean_caption.is_empty() {
                svg.push_str(&format!(
                    r##"<text x="200" y="285" text-anchor="middle" font-family="Noto Serif SC, Noto Sans CJK SC" font-weight="400" font-size="11.5" letter-spacing="0.6" fill="#333333">{}</text>"##,
                    esc_xml(&truncate_caption(clean_caption, 28))
                ));
            }
        }
        GalleryFrame::Polaroid => {
            svg.push_str(r##"<rect x="0" y="0" width="400" height="300" fill="#F2F2F2"/>"##);
            // Crisp drop-shadow + white Polaroid stationery card
            svg.push_str(r##"<rect x="13" y="9" width="376" height="284" rx="3" fill="#DCDCDC"/>"##);
            svg.push_str(r##"<rect x="10" y="6" width="376" height="284" rx="3" fill="#FFFFFF" stroke="#1E1E1E" stroke-width="1.2"/>"##);
            svg.push_str(&format!(
                r##"<image x="{ax}" y="{ay}" width="{aw}" height="{ah}" preserveAspectRatio="none" href="{uri}"/>
                   <rect x="{ax}" y="{ay}" width="{aw}" height="{ah}" fill="none" stroke="#BDBDBD" stroke-width="0.9"/>"##
            ));
            let label = if clean_caption.is_empty() {
                "NOTE 4 · GALLERY"
            } else {
                clean_caption
            };
            let font = if clean_caption.is_empty() {
                "JetBrains Mono"
            } else {
                "LXGW WenKai, Noto Serif SC, Noto Sans CJK SC"
            };
            let size = if clean_caption.is_empty() { "10" } else { "13.5" };
            let fill = if clean_caption.is_empty() { "#7A7A7A" } else { "#1C1C1C" };
            svg.push_str(&format!(
                r##"<text x="198" y="274" text-anchor="middle" font-family="{font}" font-weight="500" font-size="{size}" letter-spacing="0.8" fill="{fill}">{}</text>"##,
                esc_xml(&truncate_caption(label, 24))
            ));
        }
    }

    svg.push_str("</svg>");
    renderer.rasterize_svg(&svg)
}

/// Renders a refined placeholder frame if the Gallery page is visited with no saved images yet.
pub fn render_empty_gallery_svg() -> String {
    r##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300" viewBox="0 0 400 300">
  <rect x="0" y="0" width="400" height="300" fill="#FAFAFA"/>
  <rect x="16" y="16" width="368" height="268" rx="6" fill="#FFFFFF" stroke="#1A1A1A" stroke-width="1.2"/>
  <rect x="24" y="24" width="352" height="252" rx="3" fill="none" stroke="#D4D4D4" stroke-width="0.9"/>
  <text x="200" y="112" text-anchor="middle" font-family="JetBrains Mono" font-weight="700" font-size="10" letter-spacing="2.4" fill="#777777">NOTE4 GALLERY</text>
  <text x="200" y="150" text-anchor="middle" font-family="Noto Serif SC, Noto Sans CJK SC" font-weight="700" font-size="22" fill="#141414">你的桌面展墙</text>
  <line x1="176" y1="166" x2="224" y2="166" stroke="#141414" stroke-width="1.4"/>
  <text x="200" y="196" text-anchor="middle" font-family="Noto Sans CJK SC" font-weight="400" font-size="12" fill="#555555">在 Mac 伴侣「画廊与贺卡」按 ⌘V 粘贴截图或拖入照片</text>
  <text x="200" y="218" text-anchor="middle" font-family="Noto Sans CJK SC" font-weight="400" font-size="11.5" fill="#7A7A7A">架构图 · 流程图 · 摄影作品，一秒钉在桌边</text>
</svg>"##
        .to_string()
}

/// Composites any transparent PNG onto pure paper white before grayscale conversion.
fn flatten_alpha_on_white(img: &image::DynamicImage) -> RgbImage {
    let rgba = img.to_rgba8();
    let mut out = RgbImage::new(rgba.width(), rgba.height());
    for (x, y, p) in rgba.enumerate_pixels() {
        let a = p[3] as f32 / 255.0;
        let r = (p[0] as f32 * a + 255.0 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
        let g = (p[1] as f32 * a + 255.0 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
        let b = (p[2] as f32 * a + 255.0 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
        out.put_pixel(x, y, image::Rgb([r, g, b]));
    }
    out
}

/// Fine-art gentle S-curve for silver-gelatin E-ink photographic depth.
fn enhance_photo(src: &GrayImage) -> GrayImage {
    let mut out = GrayImage::new(src.width(), src.height());
    for (x, y, p) in src.enumerate_pixels() {
        let v = p[0] as f32 / 255.0;
        // Subtle contrast S-curve centered around 0.5
        let contrasted = ((v - 0.5) * 1.12 + 0.5).clamp(0.0, 1.0);
        // Mild highlight lift for reflective e-ink paper
        let lifted = contrasted.powf(0.95);
        out.put_pixel(x, y, Luma([(lifted * 255.0).round().clamp(0.0, 255.0) as u8]));
    }
    out
}

/// High-contrast unsharp-masked tone curve for architecture diagrams, flowcharts, and text screenshots.
fn enhance_document(src: &GrayImage) -> GrayImage {
    let (w, h) = (src.width(), src.height());
    let mut sharpened = GrayImage::new(w, h);

    // 1. Subtle 3x3 unsharp mask to keep thin lines & diagram labels razor sharp
    for y in 0..h {
        for x in 0..w {
            let center = src.get_pixel(x, y)[0] as f32;
            let mut sum = 0.0f32;
            let mut count = 0.0f32;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let nx = (x as i32 + dx).clamp(0, w as i32 - 1) as u32;
                    let ny = (y as i32 + dy).clamp(0, h as i32 - 1) as u32;
                    sum += src.get_pixel(nx, ny)[0] as f32;
                    count += 1.0;
                }
            }
            let blur = sum / count;
            let crisp = (center + 0.75 * (center - blur)).clamp(0.0, 255.0);

            // 2. Lift light gray screenshot paper to pure white & pull dark strokes deeper
            let mapped = if crisp >= 218.0 {
                255.0
            } else if crisp <= 78.0 {
                (crisp * 0.55).clamp(0.0, 255.0)
            } else {
                // Stretch mid-range cleanly between 43..255
                43.0 + (crisp - 78.0) * (212.0 / 140.0)
            };
            sharpened.put_pixel(x, y, Luma([mapped.round().clamp(0.0, 255.0) as u8]));
        }
    }
    sharpened
}

fn esc_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn truncate_caption(s: &str, max_cjk: usize) -> String {
    let max_units = max_cjk * 2;
    let mut used = 0usize;
    let mut out = String::new();
    for ch in s.chars() {
        let w = if ch.is_ascii() { 1 } else { 2 };
        if used + w > max_units {
            out.push('…');
            break;
        }
        out.push(ch);
        used += w;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_gallery_in_all_modes_and_frames_at_exact_400x300() {
        let renderer = EInkRenderer::default_with_bundled_fonts(None);
        // Synthetic diagram-like source image (light gray background with dark box & lines)
        let mut src = RgbImage::from_pixel(300, 180, image::Rgb([238, 238, 238]));
        for x in 40..260 {
            src.put_pixel(x, 40, image::Rgb([30, 30, 30]));
            src.put_pixel(x, 140, image::Rgb([30, 30, 30]));
        }
        let mut raw = Cursor::new(Vec::new());
        src.write_to(&mut raw, image::ImageFormat::Png).unwrap();
        let bytes = raw.into_inner();

        for fit in [GalleryFit::Contain, GalleryFit::Cover] {
            for tone in [GalleryTone::Photo, GalleryTone::Document] {
                for frame in [
                    GalleryFrame::Borderless,
                    GalleryFrame::GalleryMat,
                    GalleryFrame::Polaroid,
                ] {
                    let png = render_gallery_png(
                        &renderer,
                        &bytes,
                        fit,
                        tone,
                        frame,
                        "系统架构草图 v2",
                    )
                    .unwrap();
                    let out = image::load_from_memory(&png).unwrap();
                    assert_eq!(out.width(), 400);
                    assert_eq!(out.height(), 300);
                }
            }
        }
    }
}
