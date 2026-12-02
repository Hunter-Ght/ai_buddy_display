//! Utility collection: the same data shaped for a different *use*, not a different look.
//!
//! * `Glance`       – readable from two metres away: one giant word, one number.
//! * `MultiSession` – 2×2 control-room grid when several agents run in parallel.
//! * `DailyRecap`   – end-of-day summary: counts, time spent, 24-hour activity heatmap.

use chrono::Timelike;

use super::apple::{self, date_cn, duration, event_ts, hero, hhmm, local, name, pct, refill, status_icon, verb};
use super::kit::{self, TextStyle, MONO, SANS};
use super::metaphor::{close, ordered_tasks, quota_strip, quotas, short_refill, short_status, tl, tm, tr, CARD, GREY, INK, LIGHT, WHITE};
use crate::models::{AgentStatus, AgentTask, EInkTheme, PageKind, RenderContext};

const UI: &str = "Inter, 'Noto Sans CJK SC'";

pub fn render(ctx: &RenderContext) -> Option<String> {
    let page = ctx.page;
    Some(match ctx.theme {
        EInkTheme::Glance => match page {
            PageKind::Timeline => glance_list(ctx),
            PageKind::QuotaDetail => glance_quota(ctx),
            _ => glance(ctx),
        },
        EInkTheme::MultiSession => match page {
            PageKind::Timeline => apple::journal(ctx),
            PageKind::QuotaDetail => apple::allowance(ctx),
            _ => multi(ctx),
        },
        EInkTheme::DailyRecap => match page {
            PageKind::Timeline => recap_timeline(ctx),
            PageKind::QuotaDetail => recap_usage(ctx),
            _ => recap(ctx),
        },
        _ => return None,
    })
}

// ===========================================================================
// A · GLANCE (远看)
// ===========================================================================

fn glance(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(6_000);
    let h = hero(ctx);
    let status = if h.task.is_some() { h.status } else { AgentStatus::Idle };
    let loud = status == AgentStatus::Waiting;
    kit::svg_open(&mut s, if loud { INK } else { WHITE });
    let (fg, sub) = if loud { (WHITE, "#CFCFCF") } else { (INK, GREY) };

    match status {
        AgentStatus::Waiting => tm(&mut s, 200.0, 148.0, SANS, 76.0, 900, fg, "等你确认"),
        AgentStatus::Working => {
            tm(&mut s, 200.0, 146.0, SANS, 88.0, 900, fg, "进行中");
            for i in 0..3 {
                let lit = i == ctx.anim_frame % 3;
                kit::circle(&mut s, 180.0 + i as f32 * 20.0, 172.0, 5.0, if lit { INK } else { LIGHT });
            }
        }
        AgentStatus::Done => tm(&mut s, 200.0, 156.0, SANS, 120.0, 900, fg, "完成"),
        AgentStatus::Error => {
            kit::rect_stroke(&mut s, 8.0, 8.0, 384.0, 284.0, 0.0, INK, 8.0);
            tm(&mut s, 200.0, 156.0, SANS, 120.0, 900, fg, "出错");
        }
        AgentStatus::Idle => {
            tm(&mut s, 200.0, 150.0, UI, 108.0, 700, fg, &hhmm(ctx.now_ts));
        }
    }

    // One line of context
    let line = match (status, h.task) {
        (AgentStatus::Idle, _) => date_cn(ctx.now_ts),
        (AgentStatus::Working, Some(t)) => format!("{} · {}", t.agent, duration(t, ctx.now_ts)),
        (_, Some(t)) => t.title.clone(),
        _ => String::new(),
    };
    tm(&mut s, 200.0, 208.0, SANS, 18.0, 500, sub, &kit::fit(&line, 18.0, 360.0));

    // One number: the scarcest quota
    if let Some(q) = ctx.active_quotas.iter().min_by_key(|q| pct(q)) {
        if !loud {
            kit::line(&mut s, 120.0, 236.0, 280.0, 236.0, LIGHT, 1.5);
        }
        tm(&mut s, 200.0, 272.0, SANS, 22.0, 700, fg, &format!("{} 剩 {}%", name(q), pct(q)));
    }
    close(s)
}

fn glance_list(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(6_000);
    kit::svg_open(&mut s, WHITE);
    let tasks = ordered_tasks(ctx);
    if tasks.is_empty() {
        tm(&mut s, 200.0, 164.0, SANS, 28.0, 700, GREY, "暂无任务");
        return close(s);
    }
    for (i, t) in tasks.iter().take(3).enumerate() {
        let y = 10.0 + i as f32 * 96.0;
        let loud = t.status == AgentStatus::Waiting;
        if loud {
            kit::rect(&mut s, 8.0, y, 384.0, 88.0, 12.0, INK);
        } else if i > 0 {
            kit::line(&mut s, 20.0, y - 4.0, 380.0, y - 4.0, LIGHT, 1.5);
        }
        let (fg, sub) = if loud { (WHITE, "#CFCFCF") } else { (INK, GREY) };
        tl(&mut s, 22.0, y + 42.0, SANS, 32.0, 900, fg, short_status(t.status));
        tl(&mut s, 22.0, y + 74.0, SANS, 18.0, 500, sub, &kit::fit(&t.title, 18.0, 350.0));
        tr(&mut s, 378.0, y + 40.0, MONO, 18.0, 700, sub, &hhmm(event_ts(t)));
    }
    close(s)
}

fn glance_quota(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(6_000);
    kit::svg_open(&mut s, WHITE);
    let qs = quotas(ctx);
    if qs.is_empty() {
        tm(&mut s, 200.0, 150.0, SANS, 26.0, 700, GREY, "未检测到额度");
        return close(s);
    }
    let col = 400.0 / qs.len() as f32;
    for (i, q) in qs.iter().enumerate() {
        let cx = col * (i as f32 + 0.5);
        if i > 0 {
            kit::line(&mut s, col * i as f32, 40.0, col * i as f32, 260.0, LIGHT, 1.5);
        }
        tm(&mut s, cx, 90.0, SANS, 18.0, 700, INK, &kit::fit(name(q), 18.0, col - 16.0));
        let size = if qs.len() == 1 { 120.0 } else { 60.0 };
        tm(&mut s, cx, 120.0 + size * 0.6, UI, size, 700, INK, &pct(q).to_string());
        tm(&mut s, cx, 222.0, SANS, 16.0, 500, GREY, "% 剩余");
        if let Some(r) = short_refill(q, ctx.now_ts) {
            tm(&mut s, cx, 252.0, SANS, 13.0, 400, GREY, &format!("{r} 后回满"));
        }
    }
    close(s)
}

// ===========================================================================
// B · MULTI SESSION (多会话)
// ===========================================================================

fn multi(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, WHITE);
    let tasks = ordered_tasks(ctx);
    let count = |st: AgentStatus| ctx.tasks.iter().filter(|t| t.status == st).count();
    let shown: Vec<&AgentTask> = tasks.iter().take(4).copied().collect();

    tl(&mut s, 16.0, 23.0, SANS, 15.0, 700, INK, &format!("{} 个会话", ctx.tasks.len()));
    let mut parts = Vec::new();
    for (st, label) in [(AgentStatus::Working, "运行"), (AgentStatus::Waiting, "待确认"), (AgentStatus::Done, "完成"), (AgentStatus::Error, "出错")] {
        let n = count(st);
        if n > 0 {
            parts.push(format!("{n} {label}"));
        }
    }
    tr(&mut s, 384.0, 23.0, SANS, 10.5, 400, GREY, &if parts.is_empty() { hhmm(ctx.now_ts) } else { format!("{} · {}", parts.join(" · "), hhmm(ctx.now_ts)) });

    // 1–2 sessions: two tall cards; 3+: 2×2 grid.
    let slots = if shown.len() <= 2 { 2 } else { 4 };
    let tall = slots == 2;
    for i in 0..slots {
        let (col, row) = (i % 2, i / 2);
        let (x, y, w, hh) = if tall {
            (12.0 + col as f32 * 190.0, 34.0, 186.0, 206.0)
        } else {
            (12.0 + col as f32 * 190.0, 34.0 + row as f32 * 106.0, 186.0, 100.0)
        };
        let Some(t) = shown.get(i) else {
            kit::dashed(&mut s, x, y, x + w, y, LIGHT, 1.2, "4 3");
            kit::dashed(&mut s, x, y + hh, x + w, y + hh, LIGHT, 1.2, "4 3");
            kit::dashed(&mut s, x, y, x, y + hh, LIGHT, 1.2, "4 3");
            kit::dashed(&mut s, x + w, y, x + w, y + hh, LIGHT, 1.2, "4 3");
            tm(&mut s, x + w / 2.0, y + hh / 2.0 + 4.0, SANS, 11.0, 400, GREY, "空闲槽位");
            continue;
        };
        let loud = t.status == AgentStatus::Waiting;
        let bg = if loud { INK } else { CARD };
        let (fg, sub) = if loud { (WHITE, "#CFCFCF") } else { (INK, GREY) };
        kit::rect(&mut s, x, y, w, hh, 10.0, bg);
        status_icon(&mut s, x + 18.0, y + 19.0, 8.5, t.status, ctx.anim_frame, fg, bg);
        tl(&mut s, x + 33.0, y + 23.0, SANS, 11.0, 700, fg, &kit::fit(&t.agent, 11.0, 96.0));
        tr(&mut s, x + w - 10.0, y + 23.0, SANS, 10.0, 400, sub, &duration(t, ctx.now_ts));
        if tall {
            tl(&mut s, x + 12.0, y + 70.0, SANS, 24.0, 900, fg, verb(t.status));
            for (k, l) in kit::wrap(&t.title, 13.0, w - 24.0, 3).iter().enumerate() {
                tl(&mut s, x + 12.0, y + 100.0 + k as f32 * 19.0, SANS, 13.0, 500, fg, l);
            }
            let since = format!("{} 开始", hhmm(t.started_at));
            tl(&mut s, x + 12.0, y + hh - 14.0, SANS, 10.5, 400, sub, &since);
        } else {
            tl(&mut s, x + 12.0, y + 52.0, SANS, 17.0, 900, fg, verb(t.status));
            for (k, l) in kit::wrap(&t.title, 11.0, w - 24.0, 2).iter().enumerate() {
                tl(&mut s, x + 12.0, y + 72.0 + k as f32 * 15.0, SANS, 11.0, 400, sub, l);
            }
        }
    }
    quota_strip(&mut s, ctx, 248.0, SANS);
    close(s)
}

// ===========================================================================
// C · DAILY RECAP (日终总结)
// ===========================================================================

struct Day<'a> {
    tasks: Vec<&'a AgentTask>,
    done: usize,
    errors: usize,
    minutes: i64,
    hours: [i64; 24],
    busiest: Option<usize>,
    longest: Option<&'a AgentTask>,
}

fn day(ctx: &RenderContext) -> Day<'_> {
    let today = local(ctx.now_ts).date_naive();
    let tasks: Vec<&AgentTask> = ctx
        .tasks
        .iter()
        .filter(|t| local(event_ts(t)).date_naive() == today || local(t.started_at).date_naive() == today)
        .collect();
    let mut hours = [0i64; 24];
    let mut minutes = 0;
    let day_start = local(ctx.now_ts)
        .with_hour(0)
        .and_then(|d| d.with_minute(0))
        .and_then(|d| d.with_second(0))
        .map(|d| d.timestamp())
        .unwrap_or(ctx.now_ts - 86_400);
    for t in &tasks {
        let start = t.started_at.max(day_start);
        let end = t.finished_at.unwrap_or(ctx.now_ts).max(start);
        minutes += (end - start) / 60;
        let mut cur = start;
        while cur < end {
            let hour = ((cur - day_start) / 3_600).clamp(0, 23) as usize;
            let hour_end = day_start + (hour as i64 + 1) * 3_600;
            let seg = end.min(hour_end) - cur;
            hours[hour] += seg.max(0);
            cur = hour_end;
        }
    }
    for v in hours.iter_mut() {
        *v /= 60; // seconds → minutes
    }
    let busiest = hours.iter().enumerate().filter(|(_, m)| **m > 0).max_by_key(|(_, m)| **m).map(|(i, _)| i);
    let longest = tasks.iter().copied().max_by_key(|t| t.finished_at.unwrap_or(ctx.now_ts) - t.started_at);
    Day {
        done: tasks.iter().filter(|t| t.status == AgentStatus::Done).count(),
        errors: tasks.iter().filter(|t| t.status == AgentStatus::Error).count(),
        tasks,
        minutes,
        hours,
        busiest,
        longest,
    }
}

fn stat(s: &mut String, x: f32, value: &str, unit: &str, label: &str) {
    tl(s, x, 98.0, UI, 30.0, 700, INK, value);
    let vw = kit::width_r(value, 30.0, 0.6);
    tl(s, x + vw + 3.0, 98.0, SANS, 11.0, 500, INK, unit);
    tl(s, x, 116.0, SANS, 10.5, 400, GREY, label);
}

fn recap(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(14_000);
    kit::svg_open(&mut s, WHITE);
    let d = day(ctx);
    let h = hero(ctx);

    tl(&mut s, 18.0, 32.0, SANS, 22.0, 700, INK, "今日小结");
    tr(&mut s, 382.0, 32.0, SANS, 11.0, 400, GREY, &date_cn(ctx.now_ts));
    tl(&mut s, 18.0, 50.0, SANS, 10.5, 400, GREY, &format!("截至 {} · 共 {} 个任务", hhmm(ctx.now_ts), d.tasks.len()));

    // Stats
    let (tv, tu) = if d.minutes >= 60 {
        (format!("{:.1}", d.minutes as f32 / 60.0), "小时")
    } else {
        (d.minutes.to_string(), "分钟")
    };
    stat(&mut s, 18.0, &d.done.to_string(), "件", if d.errors > 0 { "完成（另有出错）" } else { "完成" });
    stat(&mut s, 142.0, &tv, tu, "Agent 工作时长");
    match d.busiest {
        Some(b) => stat(&mut s, 266.0, &b.to_string(), "点", "最忙的时段"),
        None => stat(&mut s, 266.0, "—", "", "最忙的时段"),
    }

    // Heatmap
    tl(&mut s, 18.0, 140.0, SANS, 10.5, 600, GREY, "24 小时活跃度");
    let now_h = local(ctx.now_ts).hour() as usize;
    let cw = 364.0 / 24.0;
    for (i, m) in d.hours.iter().enumerate() {
        let fill = match *m {
            0 => "#EDEDED",
            1..=10 => "#BDBDBD",
            11..=30 => "#7A7A7A",
            _ => INK,
        };
        let x = 18.0 + i as f32 * cw;
        kit::rect(&mut s, x, 148.0, cw - 1.6, 24.0, 2.0, fill);
        if i == now_h {
            kit::rect_stroke(&mut s, x - 1.5, 146.5, cw + 1.4, 27.0, 3.0, INK, 1.5);
        }
    }
    for hr in [0, 6, 12, 18] {
        tl(&mut s, 18.0 + hr as f32 * cw, 186.0, MONO, 10.0, 400, GREY, &hr.to_string());
    }
    tr(&mut s, 382.0, 186.0, MONO, 10.0, 400, GREY, "24");

    // Longest + now
    if let Some(t) = d.longest {
        tl(&mut s, 18.0, 208.0, SANS, 11.5, 400, INK, &kit::fit(&format!("最久的一件：{} · {}", t.title, duration(t, ctx.now_ts)), 11.5, 364.0));
    } else {
        tl(&mut s, 18.0, 208.0, SANS, 11.5, 400, GREY, "今天还没有任务，喝杯水吧");
    }
    if h.task.is_some() && !h.status.is_terminal() {
        let loud = h.status == AgentStatus::Waiting;
        let label = format!("现在：{} · {}", verb(h.status), h.task.map(|t| t.title.as_str()).unwrap_or(""));
        if loud {
            kit::rect(&mut s, 14.0, 215.0, 372.0, 22.0, 6.0, INK);
            tl(&mut s, 24.0, 230.5, SANS, 11.5, 700, WHITE, &kit::fit(&label, 11.5, 350.0));
        } else {
            status_icon(&mut s, 25.0, 226.0, 7.0, h.status, ctx.anim_frame, INK, WHITE);
            tl(&mut s, 38.0, 230.0, SANS, 11.0, 500, INK, &kit::fit(&label, 11.0, 340.0));
        }
    }
    kit::line(&mut s, 16.0, 244.0, 384.0, 244.0, LIGHT, 1.0);
    quota_strip(&mut s, ctx, 252.0, SANS);
    close(s)
}

fn recap_title(s: &mut String, ctx: &RenderContext, title: &str) {
    tl(s, 18.0, 32.0, SANS, 20.0, 700, INK, title);
    tr(s, 382.0, 32.0, SANS, 11.0, 400, GREY, &date_cn(ctx.now_ts));
    kit::line(s, 16.0, 44.0, 384.0, 44.0, LIGHT, 1.0);
}

fn recap_timeline(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, WHITE);
    recap_title(&mut s, ctx, "今日时间线");
    let mut tasks: Vec<&AgentTask> = day(ctx).tasks;
    tasks.sort_by_key(|t| t.started_at);
    if tasks.is_empty() {
        tm(&mut s, 200.0, 170.0, SANS, 12.0, 400, GREY, "今天还没有任务");
        return close(s);
    }
    let shown: Vec<&AgentTask> = tasks.iter().rev().take(6).rev().copied().collect();
    let n = shown.len();
    kit::line(&mut s, 70.0, 64.0, 70.0, 64.0 + (n as f32 - 1.0) * 38.0, LIGHT, 2.0);
    for (i, t) in shown.iter().enumerate() {
        let y = 64.0 + i as f32 * 38.0;
        tr(&mut s, 56.0, y + 4.0, MONO, 11.0, 700, INK, &hhmm(t.started_at));
        let loud = t.status == AgentStatus::Waiting;
        status_icon(&mut s, 70.0, y, 7.5, t.status, ctx.anim_frame, INK, WHITE);
        if loud {
            kit::rect(&mut s, 86.0, y - 13.0, 300.0, 30.0, 6.0, INK);
        }
        let (fg, sub) = if loud { (WHITE, "#CFCFCF") } else { (INK, GREY) };
        tl(&mut s, 94.0, y + 1.0, SANS, 12.0, 600, fg, &kit::fit(&t.title, 12.0, 280.0));
        tl(&mut s, 94.0, y + 14.0, SANS, 10.0, 400, sub, &format!("{} · {} · {}", t.agent, short_status(t.status), duration(t, ctx.now_ts)));
    }
    close(s)
}

fn recap_usage(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, WHITE);
    recap_title(&mut s, ctx, "额度消耗");
    let qs = quotas(ctx);
    if qs.is_empty() {
        tm(&mut s, 200.0, 160.0, SANS, 13.0, 400, GREY, "暂未检测到 AI 额度");
        tm(&mut s, 200.0, 180.0, SANS, 11.0, 400, GREY, "未登录的平台会自动隐藏");
        return close(s);
    }
    for (i, q) in qs.iter().enumerate() {
        let y = 62.0 + i as f32 * 74.0;
        let p = pct(q);
        let used = 100 - p.min(100);
        let mut title = name(q).to_string();
        if let Some(plan) = &q.plan {
            title = format!("{title} · {plan}");
        }
        tl(&mut s, 18.0, y + 10.0, SANS, 13.0, 700, INK, &kit::fit(&title, 13.0, 200.0));
        tr(&mut s, 382.0, y + 10.0, SANS, 11.0, 400, GREY, &format!("已用 {used}% · 剩 {p}%"));
        // used (dark) + remaining (light) stacked bar
        let w = 364.0;
        kit::rect(&mut s, 18.0, y + 20.0, w, 16.0, 4.0, LIGHT);
        if used > 0 {
            kit::rect(&mut s, 18.0, y + 20.0, (w * used as f32 / 100.0).max(8.0), 16.0, 4.0, INK);
        }
        let mut detail = refill(q, ctx.now_ts).unwrap_or_else(|| "额度充足".into());
        if let Some(sec) = &q.secondary {
            detail.push_str(&format!(" · {} 剩 {}%", sec.label, sec.remaining_rounded()));
        }
        kit::text(&mut s, 18.0, y + 54.0, TextStyle::new(SANS, 10.5, 400, GREY), &kit::fit(&detail, 10.5, 364.0));
    }
    close(s)
}
