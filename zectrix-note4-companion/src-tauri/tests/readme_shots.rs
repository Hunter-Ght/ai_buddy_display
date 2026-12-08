//! Renders the README's screen pictures from made-up data (see `demo.rs`), so nothing real ends
//! up in them:
//!
//! `README_SHOTS=/some/dir cargo test --test readme_shots -- --ignored`

use std::path::PathBuf;

use zectrix_note4_companion_lib::demo::{showcase_quotas, showcase_tasks};
use zectrix_note4_companion_lib::models::{
    DeviceLinkStatus, DeviceState, EInkTheme, GiftCardConfig, GiftCardFrame, PageKind, RenderContext,
};
use zectrix_note4_companion_lib::renderer::EInkRenderer;

#[test]
#[ignore]
fn render_readme_shots() {
    let dir = PathBuf::from(std::env::var("README_SHOTS").expect("README_SHOTS=<dir>"));
    std::fs::create_dir_all(&dir).unwrap();
    let r = EInkRenderer::default_with_bundled_fonts(None);
    let now = 1_796_167_800; // 15:30 in China
    let base = RenderContext {
        page: PageKind::Overview,
        theme: EInkTheme::FocusCard,
        anim_frame: 2,
        now_ts: now,
        device: DeviceState {
            status: DeviceLinkStatus::Connected,
            transport: Some("wifi".into()),
            ..Default::default()
        },
        tasks: showcase_tasks(now),
        active_quotas: showcase_quotas(now),
        gift_card: GiftCardConfig::default(),
        demo_mode: false,
    };
    for theme in EInkTheme::ALL {
        let ctx = RenderContext { theme, ..base.clone() };
        let png = r.render_png(&ctx).unwrap();
        std::fs::write(dir.join(format!("theme_{}.png", theme.key())), png).unwrap();
    }
    for page in [PageKind::Timeline, PageKind::QuotaDetail] {
        let ctx = RenderContext { page, ..base.clone() };
        let png = r.render_png(&ctx).unwrap();
        std::fs::write(dir.join(format!("page_{page:?}.png").to_lowercase()), png).unwrap();
    }
    for frame in GiftCardFrame::ALL {
        let ctx = RenderContext {
            page: PageKind::GiftCard,
            gift_card: GiftCardConfig {
                frame,
                signature: "你的朋友 · 2026".into(),
                ..GiftCardConfig::default()
            },
            ..base.clone()
        };
        let png = r.render_png(&ctx).unwrap();
        std::fs::write(dir.join(format!("gift_{}.png", frame.key())), png).unwrap();
    }
}
