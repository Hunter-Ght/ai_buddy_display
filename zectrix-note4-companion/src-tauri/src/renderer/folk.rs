//! Folk collection: everyday Chinese paper objects whose black-and-white grain is native to e-ink.
//!
//! * `Workbook` – 田字格作业本: status written in grid cells, teacher's ✓ / × and 评语.
//! * `Couplet`  – 春联: status-aware couplet pair + 横批, 福 diamond (upside down when done:
//!   「福倒了」= 「福到了」), quotas as 红包余额.

use std::fmt::Write as _;

use super::apple::{date_cn, duration, event_ts, hero, hhmm, name, pct, refill};
use super::kit::{self, KAI, MONO};
use super::metaphor::{close, ordered_tasks, path, quotas, tl, tm, tr, GREY, INK, LIGHT, WHITE};
use crate::models::{AgentStatus, AgentTask, EInkTheme, PageKind, RenderContext};

pub fn render(ctx: &RenderContext) -> Option<String> {
    let page = ctx.page;
    Some(match ctx.theme {
        EInkTheme::Workbook => match page {
            PageKind::Timeline => workbook_register(ctx),
            PageKind::QuotaDetail => workbook_quota(ctx),
            _ => workbook(ctx),
        },
        EInkTheme::Couplet => match page {
            PageKind::Timeline => couplet_list(ctx),
            PageKind::QuotaDetail => couplet_quota(ctx),
            _ => couplet(ctx),
        },
        _ => return None,
    })
}

// ===========================================================================
// A · WORKBOOK (田字格作业本)
// ===========================================================================

const WB_PAPER: &str = "#FAF8F1";
const WB_GRID: &str = "#4C9A6A";
const WB_GUIDE: &str = "#A6D1B4";
const WB_RED: &str = "#D63031";
const WB_INK: &str = "#1C1B19";

fn grid_cell(s: &mut String, x: f32, y: f32, size: f32, ch: &str, inv: bool) {
    let (bg, fg, border, guide) = if inv {
        (WB_RED, WHITE, WB_RED, "#E88484")
    } else {
        (WHITE, WB_INK, WB_GRID, WB_GUIDE)
    };
    kit::rect(s, x, y, size, size, 0.0, bg);
    kit::rect_stroke(s, x, y, size, size, 0.0, border, 1.4);
    kit::dashed(s, x + size / 2.0, y, x + size / 2.0, y + size, guide, 0.8, "3 3");
    kit::dashed(s, x, y + size / 2.0, x + size, y + size / 2.0, guide, 0.8, "3 3");
    tm(s, x + size / 2.0, y + size * 0.76, KAI, size * 0.72, 400, fg, ch);
}

pub(super) fn check(s: &mut String, x: f32, y: f32, k: f32, sw: f32) {
    path(
        s,
        &format!("M{:.1} {:.1} L{:.1} {:.1} L{:.1} {:.1}", x, y + k * 0.5, x + k * 0.35, y + k * 0.85, x + k, y),
        "none",
        WB_RED,
        sw,
    );
}

pub(super) fn cross(s: &mut String, cx: f32, cy: f32, k: f32, sw: f32) {
    kit::line(s, cx - k, cy - k, cx + k, cy + k, WB_RED, sw);
    kit::line(s, cx - k, cy + k, cx + k, cy - k, WB_RED, sw);
}

fn pencil(s: &mut String, x: f32, y: f32) {
    let _ = write!(s, r##"<g transform="rotate(-35 {x} {y})">"##);
    kit::rect(s, x, y, 46.0, 10.0, 1.0, "#E0A42B");
    kit::rect(s, x - 8.0, y, 8.0, 10.0, 1.0, "#E88D8D");
    let _ = write!(
        s,
        r##"<polygon points="{:.1},{:.1} {:.1},{:.1} {:.1},{:.1}" fill="#F2DEC1" stroke="{INK}" stroke-width="0.8"/>"##,
        x + 46.0, y, x + 58.0, y + 5.0, x + 46.0, y + 10.0
    );
    kit::circle(s, x + 56.0, y + 5.0, 1.6, INK);
    s.push_str("</g>");
}

fn label_box(s: &mut String, x: f32, y: f32, text: &str) {
    kit::rect_stroke(s, x, y - 13.0, 36.0, 18.0, 3.0, WB_RED, 1.1);
    tm(s, x + 18.0, y + 1.0, KAI, 12.0, 400, WB_RED, text);
}

fn grade_words(st: AgentStatus) -> &'static str {
    match st {
        AgentStatus::Working => "作答中",
        AgentStatus::Waiting => "请签字",
        AgentStatus::Done => "已完成",
        AgentStatus::Error => "要订正",
        AgentStatus::Idle => "下课啦",
    }
}

fn comment(t: Option<&AgentTask>, st: AgentStatus, now: i64) -> String {
    let d = t.map(|t| duration(t, now)).unwrap_or_default();
    match (t.is_some(), st) {
        (false, _) => "今天的作业都做完了，去休息吧。".into(),
        (_, AgentStatus::Working) => format!("认真作答中，已用时 {d}。"),
        (_, AgentStatus::Waiting) => "这一步需要你确认，签字后才能继续。".into(),
        (_, AgentStatus::Done) => format!("完成得很好！用时 {d}，值得一朵小红花。"),
        (_, AgentStatus::Error) => "这道题出错了，请检查日志后订正。".into(),
        (_, AgentStatus::Idle) => "今天的作业都交了，好好休息。".into(),
    }
}

fn workbook_header(s: &mut String, ctx: &RenderContext, title: &str, who: &str, class: &str) {
    tl(s, 18.0, 30.0, KAI, 20.0, 400, INK, title);
    tl(s, 178.0, 30.0, KAI, 11.5, 400, GREY, "姓名");
    kit::line(s, 204.0, 32.0, 282.0, 32.0, INK, 0.8);
    tm(s, 243.0, 29.0, KAI, 11.0, 400, INK, &kit::fit(who, 11.0, 78.0));
    tl(s, 290.0, 30.0, KAI, 11.5, 400, GREY, "班级");
    kit::line(s, 316.0, 32.0, 386.0, 32.0, INK, 0.8);
    tm(s, 351.0, 29.0, KAI, 11.0, 400, INK, &kit::fit(class, 11.0, 70.0));
    kit::line(s, 14.0, 42.0, 386.0, 42.0, INK, 1.2);
    kit::line(s, 14.0, 45.0, 386.0, 45.0, INK, 0.5);
    let _ = ctx;
}

fn workbook(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(14_000);
    kit::svg_open(&mut s, WB_PAPER);
    let h = hero(ctx);
    let st = if h.task.is_some() { h.status } else { AgentStatus::Idle };
    let who = h.task.map(|t| t.agent.as_str()).unwrap_or("AI 同学");
    let class = h.task.map(|t| t.workspace.as_str()).filter(|w| !w.is_empty()).unwrap_or("桌面班");
    workbook_header(&mut s, ctx, "AI 作业本", who, class);

    // 田字格 status
    let inv = st == AgentStatus::Waiting;
    for (i, c) in grade_words(st).chars().enumerate() {
        grid_cell(&mut s, 18.0 + i as f32 * 58.0, 56.0, 56.0, &c.to_string(), inv);
    }

    // Teacher's mark
    match st {
        AgentStatus::Done => {
            check(&mut s, 214.0, 66.0, 50.0, 6.0);
            kit::ring(&mut s, 336.0, 84.0, 24.0, INK, 2.4);
            tm(&mut s, 336.0, 94.0, KAI, 28.0, 400, INK, "优");
        }
        AgentStatus::Error => {
            cross(&mut s, 240.0, 84.0, 18.0, 5.0);
            kit::ring(&mut s, 336.0, 84.0, 24.0, INK, 2.4);
            tm(&mut s, 336.0, 93.0, KAI, 24.0, 400, INK, "改");
        }
        AgentStatus::Working => {
            pencil(&mut s, 220.0, 100.0);
            tl(&mut s, 292.0, 90.0, KAI, 14.0, 400, INK, if ctx.anim_frame % 2 == 0 { "沙沙沙…" } else { "写呀写…" });
        }
        AgentStatus::Waiting => {
            kit::rect_stroke(&mut s, 202.0, 58.0, 184.0, 52.0, 4.0, INK, 2.4);
            tl(&mut s, 212.0, 80.0, KAI, 13.0, 400, INK, "家长签字：");
            kit::line(&mut s, 212.0, 100.0, 376.0, 100.0, INK, 1.2);
        }
        AgentStatus::Idle => {
            tl(&mut s, 214.0, 90.0, KAI, 15.0, 400, INK, "★ 今日作业已交");
        }
    }

    // 题目
    label_box(&mut s, 18.0, 140.0, "题目");
    match h.task {
        Some(t) => {
            for (i, l) in kit::wrap(&t.title, 15.0, 316.0, 2).iter().enumerate() {
                let y = 140.0 + i as f32 * 24.0;
                tl(&mut s, 66.0, y, KAI, 15.0, 400, INK, l);
                kit::dashed(&mut s, 66.0, y + 6.0, 384.0, y + 6.0, LIGHT, 0.8, "2 2");
            }
        }
        None => {
            tl(&mut s, 66.0, 140.0, KAI, 15.0, 400, GREY, "暂无新作业");
            kit::dashed(&mut s, 66.0, 146.0, 384.0, 146.0, LIGHT, 0.8, "2 2");
        }
    }

    // 评语
    label_box(&mut s, 18.0, 200.0, "评语");
    tl(&mut s, 66.0, 200.0, KAI, 13.5, 400, INK, &kit::fit(&comment(h.task, st, ctx.now_ts), 13.5, 318.0));
    kit::dashed(&mut s, 66.0, 206.0, 384.0, 206.0, LIGHT, 0.8, "2 2");

    // 练习册余量
    let qs = quotas(ctx);
    tl(&mut s, 18.0, 232.0, KAI, 12.0, 400, GREY, "练习册余量");
    if qs.is_empty() {
        tl(&mut s, 96.0, 232.0, KAI, 12.0, 400, GREY, "· 暂未检测到");
    }
    let col = 368.0 / qs.len().max(1) as f32;
    for (i, q) in qs.iter().enumerate() {
        let x = 18.0 + i as f32 * col;
        let p = pct(q);
        tl(&mut s, x, 252.0, KAI, 12.5, 400, INK, &kit::fit(name(q), 12.5, col - 50.0));
        tr(&mut s, x + col - 14.0, 252.0, KAI, 13.0, 400, INK, &format!("{p}%"));
        let cells = 10;
        let filled = (p as usize * cells + 50) / 100;
        let cw = ((col - 14.0) / cells as f32).min(11.0);
        for c in 0..cells {
            let cx = x + c as f32 * cw;
            if c < filled {
                kit::rect(&mut s, cx, 259.0, cw - 2.0, cw - 2.0, 0.0, INK);
            } else {
                kit::rect_stroke(&mut s, cx, 259.0, cw - 2.0, cw - 2.0, 0.0, "#9A9A9A", 0.8);
            }
        }
        if let Some(r) = refill(q, ctx.now_ts) {
            tl(&mut s, x, 288.0, KAI, 10.5, 400, GREY, &kit::fit(&r, 10.5, col - 14.0));
        }
    }
    close(s)
}

fn workbook_register(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, WHITE);
    workbook_header(&mut s, ctx, "作业登记表", "AI 同学", &date_cn(ctx.now_ts));
    let cols = [14.0, 50.0, 280.0, 334.0, 386.0];
    let heads = ["序号", "题目", "用时", "批改"];
    let row_h = 30.0;
    let tasks = ordered_tasks(ctx);
    let n = tasks.len().min(7);
    let top = 54.0;
    let bottom = top + 22.0 + n.max(1) as f32 * row_h;
    for x in cols {
        kit::line(&mut s, x, top, x, bottom, INK, 0.8);
    }
    kit::line(&mut s, 14.0, top, 386.0, top, INK, 0.8);
    kit::line(&mut s, 14.0, top + 22.0, 386.0, top + 22.0, INK, 0.8);
    for (i, hd) in heads.iter().enumerate() {
        tm(&mut s, (cols[i] + cols[i + 1]) / 2.0, top + 16.0, KAI, 12.0, 400, INK, hd);
    }
    if tasks.is_empty() {
        tm(&mut s, 200.0, top + 42.0, KAI, 13.0, 400, GREY, "还没有作业");
    }
    for (i, t) in tasks.iter().take(7).enumerate() {
        let y = top + 22.0 + i as f32 * row_h;
        kit::line(&mut s, 14.0, y + row_h, 386.0, y + row_h, INK, 0.5);
        let loud = t.status == AgentStatus::Waiting;
        if loud {
            kit::rect(&mut s, 334.5, y + 0.5, 51.0, row_h - 1.0, 0.0, INK);
        }
        tm(&mut s, 32.0, y + 20.0, MONO, 11.0, 400, INK, &(i + 1).to_string());
        tl(&mut s, 56.0, y + 20.0, KAI, 13.0, 400, INK, &kit::fit(&t.title, 13.0, 218.0));
        tm(&mut s, 307.0, y + 20.0, KAI, 11.0, 400, GREY, &duration(t, ctx.now_ts).replace("不到 1 分钟", "<1分"));
        let cx = 360.0;
        let cy = y + row_h / 2.0;
        match t.status {
            AgentStatus::Done => check(&mut s, cx - 10.0, cy - 8.0, 18.0, 2.6),
            AgentStatus::Error => cross(&mut s, cx, cy, 7.0, 2.6),
            AgentStatus::Waiting => tm(&mut s, cx, cy + 5.0, KAI, 12.0, 400, WHITE, "待签"),
            AgentStatus::Working => tm(&mut s, cx, cy + 5.0, KAI, 12.0, 400, INK, "作答"),
            AgentStatus::Idle => tm(&mut s, cx, cy + 5.0, KAI, 12.0, 400, GREY, "—"),
        }
    }
    close(s)
}

fn workbook_quota(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, WHITE);
    workbook_header(&mut s, ctx, "练习册余量", "AI 同学", &hhmm(ctx.now_ts));
    let qs = quotas(ctx);
    if qs.is_empty() {
        tm(&mut s, 200.0, 160.0, KAI, 15.0, 400, GREY, "暂未检测到 AI 额度");
        tm(&mut s, 200.0, 182.0, KAI, 12.0, 400, GREY, "未登录的平台会自动隐藏");
        return close(s);
    }
    for (i, q) in qs.iter().enumerate() {
        let y = 60.0 + i as f32 * 76.0;
        let p = pct(q);
        let mut title = name(q).to_string();
        if let Some(plan) = &q.plan {
            title = format!("{title} · {plan}");
        }
        tl(&mut s, 18.0, y + 14.0, KAI, 15.0, 400, INK, &kit::fit(&title, 15.0, 240.0));
        tr(&mut s, 384.0, y + 16.0, KAI, 22.0, 400, INK, &format!("{p}%"));
        let cells = 20;
        let filled = (p as usize * cells + 50) / 100;
        for c in 0..cells {
            let cx = 18.0 + c as f32 * 18.3;
            if c < filled {
                kit::rect(&mut s, cx, y + 24.0, 15.0, 15.0, 0.0, INK);
            } else {
                kit::rect_stroke(&mut s, cx, y + 24.0, 15.0, 15.0, 0.0, "#9A9A9A", 0.8);
                kit::dashed(&mut s, cx + 7.5, y + 24.0, cx + 7.5, y + 39.0, LIGHT, 0.6, "2 2");
                kit::dashed(&mut s, cx, y + 31.5, cx + 15.0, y + 31.5, LIGHT, 0.6, "2 2");
            }
        }
        let mut detail = refill(q, ctx.now_ts).unwrap_or_else(|| "余量充足".into());
        if let Some(sec) = &q.secondary {
            detail.push_str(&format!(" · {} 剩 {}%", sec.label, sec.remaining_rounded()));
        }
        tl(&mut s, 18.0, y + 58.0, KAI, 11.5, 400, GREY, &kit::fit(&detail, 11.5, 366.0));
    }
    close(s)
}

// ===========================================================================
// B · COUPLET (春联)
// ===========================================================================

const COUPLET_PAPER: &str = "#FBF6EC";
const RED: &str = "#B91C1C"; // authentic Chinese crimson rice paper
const GOLD: &str = "#F6D57A"; // warm festive gold ink
const GOLD_BORDER: &str = "#E6B84C";

/// (上联, 下联, 横批)
fn couplet_text(st: AgentStatus, has_task: bool) -> (&'static str, &'static str, &'static str) {
    match (has_task, st) {
        (true, AgentStatus::Working) => ("千行代码随心写", "万缕灵思逐梦来", "正在码字"),
        (true, AgentStatus::Waiting) => ("一键确认通大道", "两手相携启新程", "等你点头"),
        (true, AgentStatus::Done) => ("代码无虫年年顺", "需求不改月月清", "大功告成"),
        (true, AgentStatus::Error) => ("偶逢报错休烦恼", "细看日志自平安", "稍作排查"),
        _ => ("闲看庭前花开落", "漫随天外云卷舒", "安心休息"),
    }
}

fn strip(s: &mut String, x: f32, y: f32, w: f32, h: f32, text: &str, vertical: bool, size: f32) {
    kit::rect(s, x, y, w, h, 2.0, RED);
    kit::rect_stroke(s, x + 3.0, y + 3.0, w - 6.0, h - 6.0, 1.0, GOLD_BORDER, 0.9);
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len() as f32;
    for (i, c) in chars.iter().enumerate() {
        if vertical {
            let step = (h - 12.0) / n;
            tm(s, x + w / 2.0, y + 6.0 + step * (i as f32 + 0.5) + size * 0.36, KAI, size, 400, GOLD, &c.to_string());
        } else {
            let step = (w - 12.0) / n;
            tm(s, x + 6.0 + step * (i as f32 + 0.5), y + h / 2.0 + size * 0.36, KAI, size, 400, GOLD, &c.to_string());
        }
    }
}

fn fu(s: &mut String, cx: f32, cy: f32, r: f32, upside_down: bool) {
    let _ = write!(
        s,
        r##"<polygon points="{cx},{:.1} {:.1},{cy} {cx},{:.1} {:.1},{cy}" fill="{RED}"/>"##,
        cy - r, cx + r, cy + r, cx - r
    );
    let k = r - 5.0;
    let _ = write!(
        s,
        r##"<polygon points="{cx},{:.1} {:.1},{cy} {cx},{:.1} {:.1},{cy}" fill="none" stroke="{GOLD_BORDER}" stroke-width="0.9"/>"##,
        cy - k, cx + k, cy + k, cx - k
    );
    if upside_down {
        let _ = write!(s, r##"<g transform="rotate(180 {cx} {cy})">"##);
    }
    tm(s, cx, cy + r * 0.34, KAI, r * 0.95, 400, GOLD, "福");
    if upside_down {
        s.push_str("</g>");
    }
}

fn couplet(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, COUPLET_PAPER);
    let h = hero(ctx);
    let st = h.status;
    let (up, down, banner) = couplet_text(st, h.task.is_some());
    // 上联 on the right, 下联 on the left (traditional order)
    strip(&mut s, 342.0, 12.0, 46.0, 276.0, up, true, 27.0);
    strip(&mut s, 12.0, 12.0, 46.0, 276.0, down, true, 27.0);
    strip(&mut s, 118.0, 10.0, 164.0, 40.0, banner, false, 24.0);

    if st == AgentStatus::Waiting && h.task.is_some() {
        kit::rect(&mut s, 74.0, 62.0, 252.0, 88.0, 6.0, INK);
        tm(&mut s, 200.0, 104.0, KAI, 32.0, 400, WHITE, "等你确认");
        tm(&mut s, 200.0, 134.0, KAI, 12.5, 400, "#CFCFCF", "点头之后，好运继续");
    } else {
        let done = st == AgentStatus::Done && h.task.is_some();
        fu(&mut s, 200.0, 104.0, 40.0, done);
        if done {
            tm(&mut s, 200.0, 162.0, KAI, 11.0, 400, GREY, "福倒了 · 福到了");
        }
    }

    match h.task {
        Some(t) => {
            tm(&mut s, 200.0, 184.0, KAI, 14.0, 400, INK, &kit::fit(&t.title, 14.0, 260.0));
            tm(&mut s, 200.0, 202.0, KAI, 11.0, 400, GREY, &format!("{} · {}", t.agent, duration(t, ctx.now_ts)));
        }
        None => tm(&mut s, 200.0, 190.0, KAI, 14.0, 400, GREY, "辞旧迎新 · 万事顺意"),
    }

    let qs = quotas(ctx);
    if qs.is_empty() {
        tm(&mut s, 200.0, 236.0, KAI, 12.0, 400, GREY, "红包余额 · 暂未检测到");
    } else {
        tm(&mut s, 200.0, 224.0, KAI, 11.0, 400, GREY, "— 红包余额 —");
        for (i, q) in qs.iter().enumerate() {
            let line = match refill(q, ctx.now_ts) {
                Some(r) => format!("{} {}% · {}", name(q), pct(q), r),
                None => format!("{} {}%", name(q), pct(q)),
            };
            tm(&mut s, 200.0, 242.0 + i as f32 * 17.0, KAI, 12.0, 400, INK, &kit::fit(&line, 12.0, 266.0));
        }
    }
    if qs.len() < 3 {
        tm(&mut s, 200.0, 290.0, KAI, 10.5, 400, GREY, &date_cn(ctx.now_ts));
    }
    close(s)
}

fn hongbao(s: &mut String, x: f32, y: f32, w: f32, h: f32) {
    kit::rect(s, x, y, w, h, 3.0, RED);
    path(
        s,
        &format!("M{x} {:.1} Q{:.1} {:.1} {:.1} {:.1}", y + h * 0.28, x + w / 2.0, y + h * 0.62, x + w, y + h * 0.28),
        "none",
        "#8A8A8A",
        1.0,
    );
    kit::circle(s, x + w / 2.0, y + h * 0.46, w * 0.18, GOLD);
}

fn couplet_list(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, WHITE);
    strip(&mut s, 118.0, 10.0, 164.0, 40.0, "今日纪事", false, 24.0);
    let tasks = ordered_tasks(ctx);
    if tasks.is_empty() {
        tm(&mut s, 200.0, 170.0, KAI, 15.0, 400, GREY, "今日无事 · 岁月静好");
        return close(s);
    }
    for (i, t) in tasks.iter().take(6).enumerate() {
        let y = 66.0 + i as f32 * 38.0;
        let loud = t.status == AgentStatus::Waiting;
        if loud {
            kit::rect(&mut s, 16.0, y - 4.0, 368.0, 34.0, 4.0, INK);
        }
        let (fg, sub) = if loud { (WHITE, "#CFCFCF") } else { (INK, GREY) };
        // small diamond bullet
        let _ = write!(
            s,
            r##"<polygon points="30,{:.1} 37,{:.1} 30,{:.1} 23,{:.1}" fill="{}"/>"##,
            y + 6.0, y + 13.0, y + 20.0, y + 13.0, if loud { WHITE } else { RED }
        );
        tl(&mut s, 46.0, y + 13.0, KAI, 14.0, 400, fg, &kit::fit(&t.title, 14.0, 250.0));
        tl(&mut s, 46.0, y + 27.0, KAI, 10.5, 400, sub, &format!("{} · {}", t.agent, duration(t, ctx.now_ts)));
        let word = match t.status {
            AgentStatus::Working => "进行",
            AgentStatus::Waiting => "待批",
            AgentStatus::Done => "圆满",
            AgentStatus::Error => "受阻",
            AgentStatus::Idle => "歇息",
        };
        tr(&mut s, 376.0, y + 15.0, KAI, 14.0, 400, fg, word);
        tr(&mut s, 376.0, y + 28.0, MONO, 10.0, 400, sub, &hhmm(event_ts(t)));
    }
    close(s)
}

fn couplet_quota(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, WHITE);
    strip(&mut s, 118.0, 10.0, 164.0, 40.0, "红包余额", false, 24.0);
    let qs = quotas(ctx);
    if qs.is_empty() {
        tm(&mut s, 200.0, 160.0, KAI, 15.0, 400, GREY, "暂未检测到 AI 额度");
        tm(&mut s, 200.0, 182.0, KAI, 12.0, 400, GREY, "未登录的平台会自动隐藏");
        return close(s);
    }
    let col = 376.0 / qs.len() as f32;
    for (i, q) in qs.iter().enumerate() {
        let cx = 12.0 + col * (i as f32 + 0.5);
        let p = pct(q);
        hongbao(&mut s, cx - 34.0, 70.0, 68.0, 96.0);
        tm(&mut s, cx, 70.0 + 96.0 * 0.46 + 7.0, KAI, 18.0, 400, RED, "福");
        tm(&mut s, cx, 194.0, KAI, 14.0, 400, INK, &kit::fit(name(q), 14.0, col - 12.0));
        tm(&mut s, cx, 230.0, KAI, 30.0, 400, INK, &format!("{p}%"));
        if let Some(r) = refill(q, ctx.now_ts) {
            tm(&mut s, cx, 256.0, KAI, 11.0, 400, GREY, &kit::fit(&r, 11.0, col - 10.0));
        }
    }
    tm(&mut s, 200.0, 288.0, KAI, 10.5, 400, GREY, "额度如红包，省着点花");
    close(s)
}
