//! High-craft 800x480 IPS Color & Monochrome Photo/Diagram Gallery renderer
//! tailored for Xiaomi XiaoAi Touchscreen Speaker LX04.

use anyhow::{Context, Result};
use base64::Engine as _;
use image::imageops::FilterType;
use image::{GrayImage, Luma, Rgb, RgbImage};
use std::io::Cursor;

use crate::models::{GalleryFit, GalleryFrame, GalleryTone};
use crate::renderer::{EInkRenderer, CANVAS_H, CANVAS_W};

/// Renders an image into a razor-sharp 800x480 PNG tailored for LX04's 4.0" IPS screen.
pub fn render_gallery_png(
    renderer: &EInkRenderer,
    raw_image: &[u8],
    fit: GalleryFit,
    tone: GalleryTone,
    frame: GalleryFrame,
    caption: &str,
) -> Result<Vec<u8>> {
    let decoded = image::load_from_memory(raw_image).context("解码画廊图片失败")?;

    // Compute inner aperture rectangle on 800x480 canvas based on chosen framing
    let (ax, ay, aw, ah) = match frame {
        GalleryFrame::Borderless => (0u32, 0u32, CANVAS_W, CANVAS_H),
        GalleryFrame::GalleryMat => {
            if caption.trim().is_empty() {
                (34, 26, 732, 428)
            } else {
                (34, 22, 732, 398)
            }
        }
        GalleryFrame::Polaroid => (44, 26, 712, 376),
    };

    let bg_rgb = match frame {
        GalleryFrame::Borderless if tone == GalleryTone::Color => Rgb([13, 17, 27]),
        _ => Rgb([255, 255, 255]),
    };
    let rgb_src = flatten_alpha_on_color(&decoded, bg_rgb);

    // Resize / fit onto aperture canvas in full RGB
    let mut color_aperture = RgbImage::from_pixel(aw, ah, bg_rgb);
    match fit {
        GalleryFit::Contain => {
            let resized =
                image::DynamicImage::ImageRgb8(rgb_src).resize(aw, ah, FilterType::Lanczos3);
            let rgb = resized.to_rgb8();
            let ox = aw.saturating_sub(rgb.width()) / 2;
            let oy = ah.saturating_sub(rgb.height()) / 2;
            for (x, y, px) in rgb.enumerate_pixels() {
                color_aperture.put_pixel(ox + x, oy + y, *px);
            }
        }
        GalleryFit::Cover => {
            color_aperture = image::DynamicImage::ImageRgb8(rgb_src)
                .resize_to_fill(aw, ah, FilterType::Lanczos3)
                .to_rgb8();
        }
    }

    // Apply tone mode: Full Color, Silver-Gelatin Monochrome, or Document Sharpen
    let final_dyn = match tone {
        GalleryTone::Color => image::DynamicImage::ImageRgb8(color_aperture),
        GalleryTone::Photo => {
            let gray = image::DynamicImage::ImageRgb8(color_aperture).to_luma8();
            image::DynamicImage::ImageLuma8(enhance_photo(&gray))
        }
        GalleryTone::Document => {
            let gray = image::DynamicImage::ImageRgb8(color_aperture).to_luma8();
            image::DynamicImage::ImageLuma8(enhance_document(&gray))
        }
    };

    // Fast path for borderless with no frame overlay
    if frame == GalleryFrame::Borderless {
        let mut out = Cursor::new(Vec::new());
        final_dyn
            .write_to(&mut out, image::ImageFormat::Png)
            .context("编码画廊 PNG 失败")?;
        return Ok(out.into_inner());
    }

    // Encode processed aperture PNG as embedded SVG image so frames & typography are razor-sharp
    let mut ap_buf = Cursor::new(Vec::new());
    final_dyn
        .write_to(&mut ap_buf, image::ImageFormat::Png)
        .context("编码裁切图失败")?;
    let uri = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(ap_buf.into_inner())
    );

    let clean_caption = caption.trim();
    let mut svg = String::with_capacity(uri.len() + 2048);
    svg.push_str(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="800" height="480" viewBox="0 0 800 480">"##,
    );

    match frame {
        GalleryFrame::Borderless => {}
        GalleryFrame::GalleryMat => {
            svg.push_str(r##"<rect x="0" y="0" width="800" height="480" fill="#FBF9F6"/>"##);
            svg.push_str(r##"<rect x="12" y="12" width="776" height="456" fill="none" stroke="#E4DFD7" stroke-width="1.5"/>"##);
            svg.push_str(&format!(
                r##"<rect x="{bx}" y="{by}" width="{bw}" height="{bh}" fill="#FFFFFF" stroke="#CFC9BF" stroke-width="1.5"/>
                   <image x="{ax}" y="{ay}" width="{aw}" height="{ah}" preserveAspectRatio="none" href="{uri}"/>"##,
                bx = ax - 2,
                by = ay - 2,
                bw = aw + 4,
                bh = ah + 4,
            ));
            if !clean_caption.is_empty() {
                svg.push_str(&format!(
                    r##"<text x="400" y="454" text-anchor="middle" font-family="Noto Serif SC, Noto Sans CJK SC" font-weight="400" font-size="18" letter-spacing="1.0" fill="#2F2B26">{}</text>"##,
                    esc_xml(&truncate_caption(clean_caption, 32))
                ));
            }
        }
        GalleryFrame::Polaroid => {
            svg.push_str(r##"<rect x="0" y="0" width="800" height="480" fill="#ECEAE5"/>"##);
            svg.push_str(r##"<rect x="26" y="16" width="752" height="452" rx="6" fill="#D5D1C9"/>"##);
            svg.push_str(r##"<rect x="20" y="10" width="752" height="452" rx="6" fill="#FFFFFF" stroke="#222222" stroke-width="1.8"/>"##);
            svg.push_str(&format!(
                r##"<image x="{ax}" y="{ay}" width="{aw}" height="{ah}" preserveAspectRatio="none" href="{uri}"/>
                   <rect x="{ax}" y="{ay}" width="{aw}" height="{ah}" fill="none" stroke="#C5C1B9" stroke-width="1.2"/>"##
            ));
            let label = if clean_caption.is_empty() {
                "LX04 · DESK GALLERY"
            } else {
                clean_caption
            };
            let font = if clean_caption.is_empty() {
                "JetBrains Mono"
            } else {
                "LXGW WenKai, Noto Serif SC, Noto Sans CJK SC"
            };
            let size = if clean_caption.is_empty() { "15" } else { "21" };
            let fill = if clean_caption.is_empty() {
                "#7A766E"
            } else {
                "#1C1A17"
            };
            svg.push_str(&format!(
                r##"<text x="396" y="438" text-anchor="middle" font-family="{font}" font-weight="500" font-size="{size}" letter-spacing="1.2" fill="{fill}">{}</text>"##,
                esc_xml(&truncate_caption(label, 28))
            ));
        }
    }

    svg.push_str("</svg>");
    renderer.rasterize_native_800x480_svg(&svg)
}

/// Renders a refined 800x480 placeholder frame if the Gallery page is visited with no saved images yet.
pub fn render_empty_gallery_svg() -> String {
    r##"<svg xmlns="http://www.w3.org/2000/svg" width="800" height="480" viewBox="0 0 800 480">
  <rect x="0" y="0" width="800" height="480" fill="#0D111B"/>
  <rect x="32" y="28" width="736" height="424" rx="18" fill="#141C2E" stroke="#253352" stroke-width="1.5"/>
  <rect x="48" y="44" width="704" height="392" rx="12" fill="none" stroke="#1E2B45" stroke-width="1"/>
  <text x="400" y="176" text-anchor="middle" font-family="JetBrains Mono" font-weight="700" font-size="14" letter-spacing="3.5" fill="#38BDF8">LX04 COLOR GALLERY</text>
  <text x="400" y="238" text-anchor="middle" font-family="Noto Serif SC, Noto Sans CJK SC" font-weight="700" font-size="38" fill="#F8FAFC">你的全彩桌面展墙</text>
  <line x1="352" y1="264" x2="448" y2="264" stroke="#38BDF8" stroke-width="2.5"/>
  <text x="400" y="314" text-anchor="middle" font-family="Noto Sans CJK SC" font-weight="400" font-size="19" fill="#CBD5E1">在 Mac 伴侣「画廊与送礼」按 ⌘V 粘贴截图或拖入彩色照片</text>
  <text x="400" y="348" text-anchor="middle" font-family="Noto Sans CJK SC" font-weight="400" font-size="17" fill="#64748B">架构图 · 设计稿 · 摄影作品，800×480 原彩点亮桌边</text>
</svg>"##
        .to_string()
}

fn flatten_alpha_on_color(img: &image::DynamicImage, bg: Rgb<u8>) -> RgbImage {
    let rgba = img.to_rgba8();
    let mut out = RgbImage::new(rgba.width(), rgba.height());
    for (x, y, p) in rgba.enumerate_pixels() {
        let a = p[3] as f32 / 255.0;
        let r = (p[0] as f32 * a + bg[0] as f32 * (1.0 - a))
            .round()
            .clamp(0.0, 255.0) as u8;
        let g = (p[1] as f32 * a + bg[1] as f32 * (1.0 - a))
            .round()
            .clamp(0.0, 255.0) as u8;
        let b = (p[2] as f32 * a + bg[2] as f32 * (1.0 - a))
            .round()
            .clamp(0.0, 255.0) as u8;
        out.put_pixel(x, y, Rgb([r, g, b]));
    }
    out
}

fn enhance_photo(src: &GrayImage) -> GrayImage {
    let mut out = GrayImage::new(src.width(), src.height());
    for (x, y, p) in src.enumerate_pixels() {
        let v = p[0] as f32 / 255.0;
        let contrasted = ((v - 0.5) * 1.12 + 0.5).clamp(0.0, 1.0);
        let lifted = contrasted.powf(0.95);
        out.put_pixel(x, y, Luma([(lifted * 255.0).round().clamp(0.0, 255.0) as u8]));
    }
    out
}

fn enhance_document(src: &GrayImage) -> GrayImage {
    let (w, h) = (src.width(), src.height());
    let mut sharpened = GrayImage::new(w, h);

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
            let mapped = if crisp >= 218.0 {
                255.0
            } else if crisp <= 78.0 {
                (crisp * 0.55).clamp(0.0, 255.0)
            } else {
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
    fn renders_gallery_in_all_modes_and_frames_at_exact_800x480() {
        let renderer = EInkRenderer::default_with_bundled_fonts(None);
        let mut src = RgbImage::from_pixel(300, 180, Rgb([238, 120, 90]));
        for x in 40..260 {
            src.put_pixel(x, 40, Rgb([30, 30, 30]));
            src.put_pixel(x, 140, Rgb([30, 30, 30]));
        }
        let mut raw = Cursor::new(Vec::new());
        src.write_to(&mut raw, image::ImageFormat::Png).unwrap();
        let bytes = raw.into_inner();

        for fit in [GalleryFit::Contain, GalleryFit::Cover] {
            for tone in [GalleryTone::Color, GalleryTone::Photo, GalleryTone::Document] {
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
                    assert_eq!(out.width(), 800);
                    assert_eq!(out.height(), 480);
                }
            }
        }
    }
}
