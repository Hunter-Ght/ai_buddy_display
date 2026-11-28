use anyhow::{bail, Context, Result};
use base64::Engine as _;
use chrono::Utc;
use image::imageops::FilterType;
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use uuid::Uuid;

use crate::models::{
    GalleryFit, GalleryFrame, GalleryItem, GalleryItemView, GalleryTone, Settings,
};

const MAX_STORED_EDGE: u32 = 800;
const THUMB_W: u32 = 200;
const THUMB_H: u32 = 150;

pub struct GalleryStore {
    root: PathBuf,
}

impl GalleryStore {
    pub fn default_system() -> Self {
        Self {
            root: Settings::storage_dir().join("gallery"),
        }
    }

    pub fn with_root(root: PathBuf) -> Self {
        Self { root }
    }

    fn index_path(&self) -> PathBuf {
        self.root.join("index.json")
    }

    pub fn image_path(&self, filename: &str) -> PathBuf {
        self.root.join(filename)
    }

    pub fn load_items(&self) -> Vec<GalleryItem> {
        let Ok(raw) = fs::read_to_string(self.index_path()) else {
            return Vec::new();
        };
        let mut items: Vec<GalleryItem> = serde_json::from_str(&raw).unwrap_or_default();
        // Keep only entries whose image file still exists on disk.
        items.retain(|it| self.image_path(&it.filename).is_file());
        items
    }

    fn save_items(&self, items: &[GalleryItem]) -> Result<()> {
        fs::create_dir_all(&self.root)?;
        let path = self.index_path();
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(items)?)?;
        fs::rename(tmp, path)?;
        Ok(())
    }

    pub fn list_views(&self) -> Vec<GalleryItemView> {
        self.load_items()
            .into_iter()
            .map(|it| self.to_view(&it))
            .collect()
    }

    fn to_view(&self, it: &GalleryItem) -> GalleryItemView {
        let thumb_path = self.root.join(format!("{}.thumb.jpg", it.id));
        let thumb_bytes = fs::read(&thumb_path)
            .or_else(|_| {
                let raw = fs::read(self.image_path(&it.filename))?;
                let thumb = make_thumbnail(&raw).unwrap_or(raw);
                let _ = fs::write(&thumb_path, &thumb);
                Ok::<Vec<u8>, std::io::Error>(thumb)
            })
            .unwrap_or_default();

        GalleryItemView {
            id: it.id.clone(),
            title: it.title.clone(),
            caption: it.caption.clone(),
            fit: it.fit,
            tone: it.tone,
            frame: it.frame,
            created_at: it.created_at,
            thumb_base64: base64::engine::general_purpose::STANDARD.encode(&thumb_bytes),
        }
    }

    pub fn load_image_bytes(&self, id: &str) -> Result<(GalleryItem, Vec<u8>)> {
        let items = self.load_items();
        let item = items
            .into_iter()
            .find(|it| it.id == id)
            .with_context(|| format!("图片不存在：{id}"))?;
        let bytes = fs::read(self.image_path(&item.filename))
            .with_context(|| format!("无法读取图片文件：{}", item.filename))?;
        Ok((item, bytes))
    }

    pub fn add_from_base64(
        &self,
        data_url_or_b64: &str,
        title: Option<String>,
        caption: Option<String>,
        fit: GalleryFit,
        tone: GalleryTone,
        frame: GalleryFrame,
    ) -> Result<GalleryItemView> {
        let b64 = strip_data_url_prefix(data_url_or_b64);
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(b64.trim())
            .context("无法解码图片数据")?;
        if decoded.is_empty() {
            bail!("图片内容为空");
        }

        let img = image::load_from_memory(&decoded)
            .context("不支持的图片格式（支持 PNG / JPG / WebP）")?;

        // Resize huge screenshots/photos down to a crisp max edge so disk + rendering stay instant
        let (w, h) = (img.width(), img.height());
        let normalized = if w > MAX_STORED_EDGE || h > MAX_STORED_EDGE {
            img.resize(MAX_STORED_EDGE, MAX_STORED_EDGE, FilterType::Lanczos3)
        } else {
            img
        };

        fs::create_dir_all(&self.root)?;
        let id = Uuid::new_v4().to_string();
        let filename = format!("{id}.png");
        let mut png_buf = Cursor::new(Vec::new());
        normalized
            .write_to(&mut png_buf, image::ImageFormat::Png)
            .context("保存 PNG 失败")?;
        let png_bytes = png_buf.into_inner();
        fs::write(self.image_path(&filename), &png_bytes)?;

        if let Ok(thumb) = make_thumbnail(&png_bytes) {
            let _ = fs::write(self.root.join(format!("{id}.thumb.jpg")), thumb);
        }

        let now = Utc::now().timestamp();
        let default_title = format!("贴图 {}", crate::models::format_hhmm(now));
        let clean_title = title
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or(default_title);

        let item = GalleryItem {
            id,
            title: clean_title,
            caption: caption.unwrap_or_default().trim().to_string(),
            filename,
            fit,
            tone,
            frame,
            created_at: now,
        };

        let mut items = self.load_items();
        items.insert(0, item.clone());
        items.truncate(60);
        self.save_items(&items)?;

        Ok(self.to_view(&item))
    }

    pub fn update_item(
        &self,
        id: &str,
        title: Option<String>,
        caption: Option<String>,
        fit: GalleryFit,
        tone: GalleryTone,
        frame: GalleryFrame,
    ) -> Result<GalleryItemView> {
        let mut items = self.load_items();
        let target = items
            .iter_mut()
            .find(|it| it.id == id)
            .with_context(|| format!("找不到要更新的图片：{id}"))?;
        if let Some(t) = title {
            let trimmed = t.trim();
            if !trimmed.is_empty() {
                target.title = trimmed.to_string();
            }
        }
        if let Some(c) = caption {
            target.caption = c.trim().to_string();
        }
        target.fit = fit;
        target.tone = tone;
        target.frame = frame;
        let updated = target.clone();
        self.save_items(&items)?;
        Ok(self.to_view(&updated))
    }

    pub fn delete_item(&self, id: &str) -> Result<Vec<GalleryItemView>> {
        let mut items = self.load_items();
        if let Some(pos) = items.iter().position(|it| it.id == id) {
            let removed = items.remove(pos);
            let _ = fs::remove_file(self.image_path(&removed.filename));
            let _ = fs::remove_file(self.root.join(format!("{}.thumb.jpg", removed.id)));
            self.save_items(&items)?;
        }
        Ok(items.into_iter().map(|it| self.to_view(&it)).collect())
    }

    pub fn step_active_id(&self, current: Option<&str>, direction: i32) -> Option<String> {
        let items = self.load_items();
        if items.is_empty() {
            return None;
        }
        let idx = current
            .and_then(|cid| items.iter().position(|it| it.id == cid))
            .unwrap_or(0);
        let next = if direction >= 0 {
            (idx + 1) % items.len()
        } else {
            (idx + items.len() - 1) % items.len()
        };
        Some(items[next].id.clone())
    }
}

fn strip_data_url_prefix(s: &str) -> &str {
    if let Some(idx) = s.find(";base64,") {
        &s[idx + 8..]
    } else {
        s
    }
}

fn make_thumbnail(img_bytes: &[u8]) -> Result<Vec<u8>> {
    let img = image::load_from_memory(img_bytes)?;
    let thumb = img.resize_to_fill(THUMB_W, THUMB_H, FilterType::Triangle);
    let mut out = Cursor::new(Vec::new());
    thumb.to_rgb8().write_to(&mut out, image::ImageFormat::Jpeg)?;
    Ok(out.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn sample_png_base64() -> String {
        let img = image::RgbImage::from_pixel(120, 80, image::Rgb([40, 120, 200]));
        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(buf.into_inner())
        )
    }

    #[test]
    fn gallery_store_crud_and_stepping_work() {
        let dir = tempdir().unwrap();
        let store = GalleryStore::with_root(dir.path().join("gallery"));

        let item1 = store
            .add_from_base64(
                &sample_png_base64(),
                Some("系统架构图".into()),
                Some("v2.0 微服务".into()),
                GalleryFit::Contain,
                GalleryTone::Document,
                GalleryFrame::GalleryMat,
            )
            .unwrap();
        let item2 = store
            .add_from_base64(
                &sample_png_base64(),
                Some("京都红叶".into()),
                None,
                GalleryFit::Cover,
                GalleryTone::Photo,
                GalleryFrame::Polaroid,
            )
            .unwrap();

        assert_eq!(store.load_items().len(), 2);
        let next = store.step_active_id(Some(&item2.id), 1).unwrap();
        assert_eq!(next, item1.id);

        let updated = store
            .update_item(
                &item1.id,
                Some("核心架构图".into()),
                Some("更新备注".into()),
                GalleryFit::Cover,
                GalleryTone::Photo,
                GalleryFrame::Borderless,
            )
            .unwrap();
        assert_eq!(updated.title, "核心架构图");
        assert_eq!(updated.caption, "更新备注");

        let remaining = store.delete_item(&item1.id).unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, item2.id);
    }
}
