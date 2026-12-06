//! Where each job sits on a rendered picture, so the speaker can make the classic themes
//! touchable without any theme knowing about it.
//!
//! The theme's SVG is parsed (not rasterised) and every text run is read back with its exact
//! on-screen box (transforms and the 400×300 / 500×300 upscale included). A run whose words
//! belong to exactly one job — its latest sentence, its action, its title, a wrapped line of
//! any of them — marks that job; the union of a job's runs, padded a little, is its hotspot.
//! Agent names and workspaces are shared between jobs, so they never decide on their own.

use std::sync::Mutex;

use resvg::usvg::{Node, Options, Tree};
use serde_json::{json, Value};

use super::ink::board;
use super::{build_svg, EInkRenderer, RenderContext};

/// The last result, keyed by the SVG and job texts (scenes are rebuilt often, pictures rarely).
static CACHE: Mutex<Option<(u64, Value)>> = Mutex::new(None);

struct Run {
    text: String,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '…' | '"' | '“' | '”' | '「' | '」'))
        .collect::<String>()
        .trim_end_matches("...")
        .to_lowercase()
}

fn collect(group: &resvg::usvg::Group, out: &mut Vec<Run>) {
    for node in group.children() {
        match node {
            Node::Group(g) => collect(g, out),
            Node::Text(t) => {
                let text: String = t.chunks().iter().map(|c| c.text()).collect();
                let b = t.abs_bounding_box();
                out.push(Run { text, x0: b.left(), y0: b.top(), x1: b.right(), y1: b.bottom() });
            }
            _ => {}
        }
    }
}

/// `[{"id": job id, "r": [x, y, w, h]}]` in 800×480 page space for the jobs the speaker knows.
pub fn job_hotspots(renderer: &EInkRenderer, ctx: &RenderContext) -> Value {
    let b = board(ctx);
    let jobs: Vec<(&str, Vec<String>)> = b
        .jobs
        .iter()
        .take(8)
        .map(|j| {
            let fields = [j.t.headline.as_str(), j.t.action.as_str(), j.t.title.as_str(), j.t.detail.as_str(), j.title(), j.detail()]
                .iter()
                .map(|f| norm(f))
                .filter(|f| f.chars().count() >= 2)
                .collect();
            (j.t.id.as_str(), fields)
        })
        .collect();
    if jobs.is_empty() {
        return json!([]);
    }
    let svg = build_svg(ctx);
    let key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        svg.hash(&mut h);
        for (id, f) in &jobs {
            id.hash(&mut h);
            f.hash(&mut h);
        }
        h.finish()
    };
    if let Ok(c) = CACHE.lock() {
        if let Some((k, v)) = c.as_ref() {
            if *k == key {
                return v.clone();
            }
        }
    }
    let value = compute(renderer, &svg, &jobs).unwrap_or_else(|| json!([]));
    if let Ok(mut c) = CACHE.lock() {
        *c = Some((key, value.clone()));
    }
    value
}

fn compute(renderer: &EInkRenderer, svg: &str, jobs: &[(&str, Vec<String>)]) -> Option<Value> {
    let mut opt = Options::default();
    opt.fontdb = renderer.fontdb.clone();
    opt.font_family = "Noto Sans CJK SC".into();
    let tree = Tree::from_str(svg, &opt).ok()?;
    // Same placement as the rasteriser.
    let w = tree.size().width();
    let (scale, dx) = if w >= 790.0 {
        (1.0, 0.0)
    } else if w >= 490.0 {
        (1.6, 0.0)
    } else {
        (1.6, 80.0)
    };
    let mut runs = Vec::new();
    collect(tree.root(), &mut runs);

    let mut boxes: Vec<Option<[f32; 4]>> = vec![None; jobs.len()];
    let mut all: Option<[f32; 4]> = None;
    for run in &runs {
        let t = norm(&run.text);
        let n = t.chars().count();
        // A digit or two, a label like "完成": too short to say which job it is.
        if n < 3 && !(n >= 2 && t.chars().any(|c| c as u32 >= 0x3000)) {
            continue;
        }
        let mut hit = None;
        let mut hits = 0;
        for (i, (_, fields)) in jobs.iter().enumerate() {
            if fields.iter().any(|f| f.contains(&t) || (f.chars().count() >= 4 && t.contains(f.as_str()))) {
                hit = Some(i);
                hits += 1;
            }
        }
        let r = [run.x0 * scale + dx, run.y0 * scale, run.x1 * scale + dx, run.y1 * scale];
        let union = |b: Option<[f32; 4]>| {
            Some(match b {
                None => r,
                Some(o) => [o[0].min(r[0]), o[1].min(r[1]), o[2].max(r[2]), o[3].max(r[3])],
            })
        };
        if hits == 1 {
            let i = hit?;
            boxes[i] = union(boxes[i]);
        } else if hits >= 2 {
            // "重构彩屏渲染 / 整理发布说明": one line naming several jobs is the way in to all of them.
            let named = jobs
                .iter()
                .filter(|(_, fields)| fields.iter().any(|f| f.chars().count() >= 4 && t.contains(f.as_str())))
                .count();
            if named >= 2 {
                all = union(all);
            }
        }
    }
    let mut out = Vec::new();
    let ids: Vec<&str> = jobs.iter().map(|j| j.0).chain(std::iter::once("*")).collect();
    for (i, b) in boxes.into_iter().chain(std::iter::once(all)).enumerate() {
        let Some([x0, y0, x1, y1]) = b else { continue };
        let (x0, y0) = ((x0 - 10.0).max(0.0), (y0 - 8.0).max(0.0));
        let (x1, y1) = ((x1 + 10.0).min(800.0), (y1 + 8.0).min(480.0));
        let (w, h) = (x1 - x0, y1 - y0);
        // Runs of one job scattered over the whole picture: not a place, skip it.
        if w < 24.0 || h < 16.0 || w * h > 800.0 * 480.0 * 0.4 {
            continue;
        }
        out.push(json!({
            "id": ids[i],
            "r": [x0.round(), y0.round(), w.round(), h.round()],
        }));
    }
    Some(Value::Array(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AgentStatus, AgentTask, DeviceLinkStatus, DeviceState, EInkTheme, GiftCardConfig, PageKind};

    /// Every classic theme: how many of three distinct jobs get a hotspot.
    #[test]
    fn classic_themes_get_job_hotspots() {
        let renderer = EInkRenderer::default_with_bundled_fonts(None);
        let now = 1_795_876_200;
        let task = |id: &str, agent: &str, title: &str, headline: &str, status| AgentTask {
            id: id.into(),
            agent: agent.into(),
            workspace: "ai_display".into(),
            title: title.into(),
            detail: headline.into(),
            headline: headline.into(),
            status,
            started_at: now - 600,
            updated_at: now - 30,
            finished_at: if status == AgentStatus::Done { Some(now - 30) } else { None },
            source: "hook".into(),
            ..Default::default()
        };
        let mut covered = 0;
        let mut report = String::new();
        for theme in EInkTheme::ALL {
            if crate::renderer::native::hero_kind(theme) != "picture" {
                continue;
            }
            let ctx = RenderContext {
                page: PageKind::Overview,
                theme,
                anim_frame: 0,
                now_ts: now,
                device: DeviceState { status: DeviceLinkStatus::Connected, ..Default::default() },
                tasks: vec![
                    task("a", "Codex", "重构彩屏渲染", "单元测试全部通过了", AgentStatus::Working),
                    task("b", "Claude", "整理发布说明", "要不要顺便推送到主分支？", AgentStatus::Waiting),
                    task("c", "Cindy", "备份音箱固件", "备份已完成并校验", AgentStatus::Done),
                ],
                active_quotas: vec![],
                gift_card: GiftCardConfig::default(),
                demo_mode: false,
            };
            let v = job_hotspots(&renderer, &ctx);
            let n = v.as_array().map(|a| a.len()).unwrap_or(0);
            if n > 0 {
                covered += 1;
            }
            report.push_str(&format!("{:<14} {} {}\n", theme.key(), n, v));
        }
        println!("{report}covered {covered}");
        assert!(covered >= 2, "only {covered} picture themes have hotspots");
    }
}

#[cfg(test)]
mod dump {
    use super::*;
    use crate::models::{AgentStatus, AgentTask, DeviceLinkStatus, DeviceState, EInkTheme, GiftCardConfig, PageKind};

    #[test]
    #[ignore]
    fn dump_lulu_runs() {
        let renderer = EInkRenderer::default_with_bundled_fonts(None);
        let now = 1_795_876_200;
        let ctx = RenderContext {
            page: PageKind::Overview,
            theme: EInkTheme::Lulu,
            anim_frame: 0,
            now_ts: now,
            device: DeviceState { status: DeviceLinkStatus::Connected, ..Default::default() },
            tasks: vec![AgentTask { id: "a".into(), agent: "Codex".into(), workspace: "ai_display".into(),
                title: "重构彩屏渲染".into(), detail: "单元测试全部通过了".into(), headline: "单元测试全部通过了".into(),
                status: AgentStatus::Working, started_at: now - 600, updated_at: now - 30, source: "hook".into(), ..Default::default() },
                AgentTask { id: "b".into(), agent: "Claude".into(), workspace: "ai_display".into(),
                title: "整理发布说明".into(), detail: "要不要顺便推送到主分支？".into(), headline: "要不要顺便推送到主分支？".into(),
                status: AgentStatus::Waiting, started_at: now - 600, updated_at: now - 30, source: "hook".into(), ..Default::default() }],
            active_quotas: vec![],
            gift_card: GiftCardConfig::default(),
            demo_mode: false,
        };
        let svg = build_svg(&ctx);
        let mut opt = Options::default();
        opt.fontdb = renderer.fontdb.clone();
        let tree = Tree::from_str(&svg, &opt).unwrap();
        let mut runs = Vec::new();
        collect(tree.root(), &mut runs);
        for r in runs {
            println!("{:?} {:.0},{:.0}-{:.0},{:.0}", r.text, r.x0, r.y0, r.x1, r.y1);
        }
        println!("{}", job_hotspots(&renderer, &ctx));
    }
}
