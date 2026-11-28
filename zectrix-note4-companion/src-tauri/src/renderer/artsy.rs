//! Literary / art-world themes. Each one treats the e-ink screen as a printed object rather than
//! a dashboard and renders all three pages (overview, journal, allowance) in its own language:
//!
//! * `GalleryLabel` (展签)   – museum wall label; finished work gets the gallery "red dot".
//! * `InkLandscape` (数据山水) – generated ink-wash mountains whose heights are the AI allowances;
//!   a boat drifts while an agent works, the moon rises when it finishes.
//! * `PoetryPage` (诗页)     – a classical line for the current solar term, status as a footnote.
//! * `Almanac` (月令)        – tear-off calendar with status-aware 宜 / 忌.

use std::fmt::Write as _;

use chrono::{DateTime, Datelike, Local, NaiveDate, Timelike, Utc};

use super::esc;
use super::kit::{self, TextStyle, FANG, GARA, SONG};
use super::select_primary_and_active_tasks;
use crate::models::{AgentStatus, AgentTask, EInkTheme, PageKind, ProviderQuota, RenderContext};

const INK: &str = "#161616";
const SOFT: &str = "#474747";
const MUTED: &str = "#808080";
const FAINT: &str = "#CFCFCF";

pub fn render(ctx: &RenderContext) -> Option<String> {
    if !matches!(
        ctx.theme,
        EInkTheme::GalleryLabel | EInkTheme::InkLandscape | EInkTheme::PoetryPage | EInkTheme::Almanac
    ) {
        return None;
    }
    Some(match ctx.page {
        PageKind::Timeline => journal_page(ctx),
        PageKind::QuotaDetail => allowance_page(ctx),
        _ => match ctx.theme {
            EInkTheme::GalleryLabel => gallery_label(ctx),
            EInkTheme::InkLandscape => ink_landscape(ctx),
            EInkTheme::PoetryPage => poetry_page(ctx),
            _ => almanac(ctx),
        },
    })
}

// ===========================================================================
// Chinese calendar & wording helpers
// ===========================================================================

fn local(ts: i64) -> DateTime<Local> {
    DateTime::<Utc>::from_timestamp(ts, 0)
        .unwrap_or_default()
        .with_timezone(&Local)
}

const DIGITS: [&str; 10] = ["〇", "一", "二", "三", "四", "五", "六", "七", "八", "九"];

/// 0..=99 → 一、十二、二十八 …
pub fn cn_num(n: u32) -> String {
    match n {
        0..=9 => DIGITS[n as usize].into(),
        10 => "十".into(),
        11..=19 => format!("十{}", DIGITS[(n % 10) as usize]),
        _ if n % 10 == 0 => format!("{}十", DIGITS[(n / 10 % 10) as usize]),
        _ => format!("{}十{}", DIGITS[(n / 10 % 10) as usize], DIGITS[(n % 10) as usize]),
    }
}

/// 2026 → 二〇二六
fn cn_year(y: i32) -> String {
    y.to_string()
        .chars()
        .map(|c| DIGITS[c.to_digit(10).unwrap_or(0) as usize])
        .collect()
}

/// Remaining percentage as 成: 84 → 八成四, 80 → 八成, 100 → 满.
pub fn cn_pct(p: u8) -> String {
    match p {
        100 => "满".into(),
        0 => "罄".into(),
        1..=9 => "不足一成".into(),
        _ => {
            let (c, r) = (p / 10, p % 10);
            if r == 0 {
                format!("{}成", DIGITS[c as usize])
            } else {
                format!("{}成{}", DIGITS[c as usize], DIGITS[r as usize])
            }
        }
    }
}

fn cn_clock(ts: i64) -> String {
    let t = local(ts);
    if t.minute() == 0 {
        format!("{}时整", cn_num(t.hour()))
    } else {
        format!("{}时{}分", cn_num(t.hour()), cn_num(t.minute()))
    }
}

fn cn_duration(secs: i64) -> String {
    let secs = secs.max(0);
    if secs < 60 {
        "片刻".into()
    } else if secs < 3600 {
        format!("{}分钟", cn_num((secs / 60) as u32))
    } else {
        let h = (secs / 3600) as u32;
        let m = ((secs % 3600) / 60) as u32;
        if m == 0 {
            format!("{}小时", cn_num(h.min(99)))
        } else {
            format!("{}小时{}分", cn_num(h.min(99)), cn_num(m))
        }
    }
}

fn gw(s: &str, size: f32) -> f32 {
    kit::width_r(s, size, 0.45)
}

fn fw(s: &str, size: f32) -> f32 {
    kit::width_r(s, size, 0.52)
}

/// Count word: 2 → 两, otherwise Chinese numeral.
fn cn_count(n: usize) -> String {
    if n == 2 {
        "两".into()
    } else {
        cn_num(n as u32)
    }
}

fn task_duration(t: &AgentTask, now: i64) -> String {
    cn_duration(t.finished_at.unwrap_or(now) - t.started_at)
}

fn refill_text(q: &ProviderQuota, now: i64) -> String {
    let Some(reset) = q.primary.as_ref().or(q.secondary.as_ref()).and_then(|w| w.resets_at) else {
        return "随用随有".into();
    };
    let d = reset - now;
    if d <= 0 {
        return "即将复满".into();
    }
    let (h, m) = (d / 3600, (d % 3600) / 60);
    if h >= 24 {
        format!("{} 日后复满", h / 24)
    } else if h > 0 {
        format!("{} 时 {} 分后复满", h, m)
    } else {
        format!("{} 分后复满", m.max(1))
    }
}

const WEEK_CN: [&str; 7] = ["星期一", "星期二", "星期三", "星期四", "星期五", "星期六", "星期日"];
const WEEK_EN: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const MONTH_EN: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September",
    "October", "November", "December",
];

/// (month, name, english, C) — 21st-century solar-term constants (寿星通用公式).
const TERMS: [(u32, &str, &str, f64); 24] = [
    (1, "小寒", "Minor Cold", 5.4055),
    (1, "大寒", "Major Cold", 20.12),
    (2, "立春", "Start of Spring", 3.87),
    (2, "雨水", "Rain Water", 18.73),
    (3, "惊蛰", "Awakening of Insects", 5.63),
    (3, "春分", "Spring Equinox", 20.646),
    (4, "清明", "Clear and Bright", 4.81),
    (4, "谷雨", "Grain Rain", 20.1),
    (5, "立夏", "Start of Summer", 5.52),
    (5, "小满", "Grain Buds", 21.04),
    (6, "芒种", "Grain in Ear", 5.678),
    (6, "夏至", "Summer Solstice", 21.37),
    (7, "小暑", "Minor Heat", 7.108),
    (7, "大暑", "Major Heat", 22.83),
    (8, "立秋", "Start of Autumn", 7.5),
    (8, "处暑", "End of Heat", 23.13),
    (9, "白露", "White Dew", 7.646),
    (9, "秋分", "Autumn Equinox", 23.042),
    (10, "寒露", "Cold Dew", 8.318),
    (10, "霜降", "Frost's Descent", 23.438),
    (11, "立冬", "Start of Winter", 7.438),
    (11, "小雪", "Minor Snow", 22.36),
    (12, "大雪", "Major Snow", 7.18),
    (12, "冬至", "Winter Solstice", 21.94),
];

/// (line, source) for each solar term, same order as `TERMS`.
const POEMS: [(&str, &str); 24] = [
    ("墙角数枝梅，凌寒独自开。", "王安石《梅花》"),
    ("旧雪未及消，新雪又拥户。", "邵雍《大寒吟》"),
    ("律回岁晚冰霜少，春到人间草木知。", "张栻《立春偶成》"),
    ("好雨知时节，当春乃发生。", "杜甫《春夜喜雨》"),
    ("微雨众卉新，一雷惊蛰始。", "韦应物《观田家》"),
    ("南园春半踏青时，风和闻马嘶。", "欧阳修《阮郎归》"),
    ("清明时节雨纷纷，路上行人欲断魂。", "杜牧《清明》"),
    ("春色恼人眠不得，月移花影上栏杆。", "王安石《夜直》"),
    ("绿树阴浓夏日长，楼台倒影入池塘。", "高骈《山亭夏日》"),
    ("夜来南风起，小麦覆陇黄。", "白居易《观刈麦》"),
    ("梅子黄时日日晴，小溪泛尽却山行。", "曾几《三衢道中》"),
    ("接天莲叶无穷碧，映日荷花别样红。", "杨万里《晓出净慈寺送林子方》"),
    ("小荷才露尖尖角，早有蜻蜓立上头。", "杨万里《小池》"),
    ("黑云翻墨未遮山，白雨跳珠乱入船。", "苏轼《六月二十七日望湖楼醉书》"),
    ("睡起秋声无觅处，满阶梧叶月明中。", "刘翰《立秋》"),
    ("空山新雨后，天气晚来秋。", "王维《山居秋暝》"),
    ("露从今夜白，月是故乡明。", "杜甫《月夜忆舍弟》"),
    ("金气秋分，风清露冷秋期半。", "谢逸《点绛唇》"),
    ("袅袅凉风动，凄凄寒露零。", "白居易《池上》"),
    ("停车坐爱枫林晚，霜叶红于二月花。", "杜牧《山行》"),
    ("细雨生寒未有霜，庭前木叶半青黄。", "仇远《立冬即事》"),
    ("晚来天欲雪，能饮一杯无。", "白居易《问刘十九》"),
    ("孤舟蓑笠翁，独钓寒江雪。", "柳宗元《江雪》"),
    ("天时人事日相催，冬至阳生春又来。", "杜甫《小至》"),
];

fn term_date(year: i32, idx: usize) -> Option<NaiveDate> {
    let (month, _, _, c) = TERMS[idx];
    let y = (year % 100) as f64;
    let leap_base = if month <= 2 && idx < 4 { y - 1.0 } else { y };
    let day = (y * 0.2422 + c).floor() - (leap_base / 4.0).floor();
    NaiveDate::from_ymd_opt(year, month, day as u32)
}

pub struct SolarTerm {
    pub idx: usize,
    pub day: i64, // 1-based day within the term
}

pub fn solar_term(date: NaiveDate) -> SolarTerm {
    let mut best: Option<(NaiveDate, usize)> = None;
    for year in [date.year() - 1, date.year()] {
        for idx in 0..24 {
            if let Some(d) = term_date(year, idx) {
                if d <= date && best.is_none_or(|(b, _)| d > b) {
                    best = Some((d, idx));
                }
            }
        }
    }
    let (d, idx) = best.unwrap_or((date, 0));
    SolarTerm {
        idx,
        day: (date - d).num_days() + 1,
    }
}

fn term_line(ts: i64) -> (String, String) {
    let t = local(ts);
    let st = solar_term(t.date_naive());
    let (_, name, en, _) = TERMS[st.idx];
    (
        format!("{name} · 第{}日", cn_num(st.day as u32)),
        format!("{en}, day {}", st.day),
    )
}

/// Recipient name from the gift card title ("致 挚友" → "挚友"), used for gentle personalisation.
pub fn recipient(ctx: &RenderContext) -> Option<String> {
    let t = ctx.gift_card.title.trim();
    let name = t.strip_prefix('致')?.trim();
    if name.is_empty() || name.chars().count() > 6 {
        None
    } else {
        Some(name.to_string())
    }
}

struct Hero<'a> {
    status: AgentStatus,
    task: Option<&'a AgentTask>,
    active: Vec<&'a AgentTask>,
    fresh_done: bool,
}

fn hero(ctx: &RenderContext) -> Hero<'_> {
    let (active, task) = select_primary_and_active_tasks(&ctx.tasks);
    let status = task.map(|t| t.status).unwrap_or(AgentStatus::Idle);
    Hero {
        status,
        task,
        active,
        fresh_done: status == AgentStatus::Done && task.is_some_and(|t| !t.acknowledged),
    }
}

fn pct(q: &ProviderQuota) -> u8 {
    q.primary
        .as_ref()
        .or(q.secondary.as_ref())
        .map(|w| w.remaining_rounded())
        .unwrap_or(0)
}

fn status_char(s: AgentStatus) -> &'static str {
    match s {
        AgentStatus::Working => "行",
        AgentStatus::Waiting => "待",
        AgentStatus::Done => "成",
        AgentStatus::Error => "断",
        AgentStatus::Idle => "闲",
    }
}

/// Small trailing note shown only when it matters (demo / low battery).
fn quiet_notes(ctx: &RenderContext) -> String {
    let mut parts = Vec::new();
    if ctx.demo_mode {
        parts.push("演示".to_string());
    }
    if let Some(b) = ctx.device.battery_percent {
        if b < 20 {
            parts.push(format!("电量 {b}%"));
        }
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(" · {}", parts.join(" · "))
    }
}

/// Hairline "allowance" meter: 1.5px rule, ink up to the remaining share.
fn hair_meter(s: &mut String, x: f32, y: f32, w: f32, p: u8) {
    kit::rect(s, x, y, w, 1.4, 0.0, FAINT);
    let fw = (w * p.min(100) as f32 / 100.0).max(1.0);
    kit::rect(s, x, y - 0.6, fw, 2.6, 0.0, INK);
}

fn seal(s: &mut String, x: f32, y: f32, size: f32, ch: &str) {
    kit::rect(s, x, y, size, size, 2.0, "#262626");
    kit::rect_stroke(s, x + 2.0, y + 2.0, size - 4.0, size - 4.0, 1.0, "#BDBDBD", 0.6);
    kit::text(
        s,
        x + size / 2.0,
        y + size * 0.73,
        TextStyle::new(SONG, size * 0.62, 700, "#F2F2F2").middle(),
        ch,
    );
}

/// Vertical text (top → bottom). Latin runs are rotated 90°. Returns the height used.
fn vtext(s: &mut String, cx: f32, top: f32, size: f32, family: &str, fill: &str, text: &str, max_h: f32) -> f32 {
    let step = size * 1.12;
    let mut y = top;
    let mut run = String::new();
    let flush = |s: &mut String, run: &mut String, y: &mut f32| -> bool {
        if run.trim().is_empty() {
            run.clear();
            return true;
        }
        let r = run.trim().to_string();
        let h = kit::width(&r, size * 0.9) + size * 0.3;
        if *y + h > top + max_h {
            run.clear();
            return false;
        }
        let cy = *y + h / 2.0;
        let _ = write!(
            s,
            r##"<text x="{cx:.1}" y="{:.1}" transform="rotate(90 {cx:.1} {cy:.1})" font-family="{family}" font-size="{:.1}" fill="{fill}" text-anchor="middle">{}</text>"##,
            cy + size * 0.32,
            size * 0.9,
            esc(&r)
        );
        *y += h;
        run.clear();
        true
    };
    for c in text.chars() {
        if c.is_ascii() {
            run.push(c);
            continue;
        }
        if !flush(s, &mut run, &mut y) {
            break;
        }
        if "，。、；：！？".contains(c) {
            continue; // inscriptions traditionally omit punctuation
        }
        if y + step > top + max_h {
            break;
        }
        kit::text(s, cx, y + size * 0.88, TextStyle::new(family, size, 400, fill).middle(), &c.to_string());
        y += step;
    }
    flush(s, &mut run, &mut y);
    y - top
}

// ===========================================================================
// 1. 展签 Gallery Label
// ===========================================================================

fn gallery_label(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(12_000);
    kit::svg_open(&mut s, "#FFFFFF");
    let h = hero(ctx);
    let now = local(ctx.now_ts);

    // Header: studio + date line
    let studio = recipient(ctx)
        .map(|n| format!("{n}的工作室"))
        .unwrap_or_else(|| "工作室".into());
    kit::text(&mut s, 32.0, 34.0, TextStyle::new(SONG, 11.5, 400, INK), &studio);
    kit::text(
        &mut s,
        32.0 + fw(&studio, 11.5) + 6.0,
        34.0,
        TextStyle::new(GARA, 12.0, 400, MUTED).italic(),
        "Studio",
    );
    kit::text(
        &mut s,
        368.0,
        34.0,
        TextStyle::new(GARA, 12.0, 400, MUTED).italic().end(),
        &format!(
            "{} {} {} · {}{}",
            now.day(),
            MONTH_EN[now.month0() as usize],
            now.year(),
            now.format("%H:%M"),
            quiet_notes(ctx)
        ),
    );

    // Exhibit number: works finished today (+1 for the one in progress), as a large faint numeral.
    let today = now.date_naive();
    let done_today = ctx
        .tasks
        .iter()
        .filter(|t| t.status == AgentStatus::Done && t.finished_at.is_some_and(|f| local(f).date_naive() == today))
        .count();
    let no = done_today + usize::from(!h.active.is_empty());
    if no > 0 {
        kit::text(&mut s, 372.0, 236.0, TextStyle::new(GARA, 104.0, 400, "#E9E9E9").italic().end(), &format!("{no:02}"));
        kit::text(&mut s, 300.0, 168.0, TextStyle::new(GARA, 12.0, 400, "#A8A8A8").italic().end(), "No.");
    }

    let x = 44.0;
    // Status line
    let (cn, en) = match h.status {
        _ if h.active.len() > 1 => ("群展创作中", "Group show, in progress"),
        AgentStatus::Working => ("展出中 · 创作仍在进行", "In progress"),
        AgentStatus::Waiting => ("待你审阅", "Awaiting your eyes"),
        AgentStatus::Done if h.fresh_done => ("新作完成", "Just completed"),
        AgentStatus::Done => ("已完成", "Completed"),
        AgentStatus::Error => ("创作中断", "Interrupted"),
        AgentStatus::Idle => ("空展厅", "Quiet room"),
    };
    kit::text(&mut s, x, 84.0, TextStyle::new(FANG, 12.0, 400, SOFT), cn);
    kit::text(
        &mut s,
        x + fw(cn, 12.0) + 8.0,
        84.0,
        TextStyle::new(GARA, 12.5, 400, MUTED).italic(),
        en,
    );
    if h.status == AgentStatus::Working && h.active.len() <= 1 {
        // three dots breathing with the animation frame
        let ex = x + fw(cn, 12.0) + 8.0 + gw(en, 12.5) + 8.0;
        for i in 0..3 {
            let lit = i <= ctx.anim_frame % 3;
            kit::circle(&mut s, ex + i as f32 * 6.0, 80.5, 1.4, if lit { INK } else { FAINT });
        }
    }

    // Title (the "work")
    let title_lines: Vec<String> = if h.active.len() > 1 {
        vec![format!("{}件作品，同时在画", cn_count(h.active.len()))]
    } else {
        match h.task {
            Some(t) if h.status != AgentStatus::Idle => kit::wrap(&t.title, 22.0, 290.0, 2),
            _ => vec!["下一件作品，静候开幕".into()],
        }
    };
    for (i, l) in title_lines.iter().enumerate() {
        kit::text(&mut s, x, 122.0 + i as f32 * 30.0, TextStyle::new(SONG, 22.0, 400, INK), l);
    }
    // gallery "red dot": filled = new & unseen, ring = awaiting you
    match h.status {
        AgentStatus::Done if h.fresh_done => kit::circle(&mut s, x - 14.0, 114.0, 5.0, INK),
        AgentStatus::Waiting => kit::ring(&mut s, x - 14.0, 114.0, 4.5, INK, 1.4),
        _ => {}
    }
    let mut y = 122.0 + (title_lines.len() as f32 - 1.0) * 30.0 + 30.0;

    if h.active.len() > 1 {
        for t in h.active.iter().take(3) {
            kit::text(&mut s, x, y, TextStyle::new(GARA, 13.0, 400, INK).italic(), &t.agent);
            kit::text(
                &mut s,
                x + gw(&t.agent, 13.0) + 10.0,
                y,
                TextStyle::new(FANG, 11.5, 400, SOFT),
                &kit::fit(&format!("{} · {}", t.title, task_duration(t, ctx.now_ts)), 11.5, 240.0),
            );
            y += 20.0;
        }
    } else if let Some(t) = h.task.filter(|_| h.status != AgentStatus::Idle) {
        // Artist line: agent & recipient as co-authors
        let co = recipient(ctx).map(|n| format!(" 与 {n}")).unwrap_or_default();
        kit::text(&mut s, x, y, TextStyle::new(GARA, 15.0, 400, INK).italic(), &t.agent);
        kit::text(
            &mut s,
            x + gw(&t.agent, 15.0) + 4.0,
            y,
            TextStyle::new(FANG, 12.0, 400, SOFT),
            &format!("{co}（{}）", now.year()),
        );
        y += 21.0;
        let medium = match h.status {
            AgentStatus::Working => format!("项目 {} · 已历{}", t.workspace, task_duration(t, ctx.now_ts)),
            _ => format!("项目 {} · 历时{}", t.workspace, task_duration(t, ctx.now_ts)),
        };
        kit::text(&mut s, x, y, TextStyle::new(FANG, 11.0, 400, MUTED), &kit::fit(&medium, 11.0, 300.0));
        y += 18.0;
        let wall = match h.status {
            AgentStatus::Done if h.fresh_done => format!("完成于{}。按下确认键，标记已阅。", cn_clock(t.finished_at.unwrap_or(t.updated_at))),
            AgentStatus::Done => format!("完成于{}。", cn_clock(t.finished_at.unwrap_or(t.updated_at))),
            AgentStatus::Waiting => "作品需要你的一个决定，请回到电脑。".into(),
            AgentStatus::Error => format!("于{}中断，请查看终端。", cn_clock(t.updated_at)),
            _ => "创作仍在进行，完成时会轻声告诉你。".into(),
        };
        kit::text(&mut s, x, y, TextStyle::new(FANG, 11.0, 400, MUTED), &kit::fit(&wall, 11.0, 300.0));
    } else {
        kit::text(&mut s, x, y, TextStyle::new(FANG, 11.5, 400, MUTED), "启动 Codex 或 Claude Code，作品即刻入展。");
    }

    // Collection: allowances
    let quotas = &ctx.active_quotas;
    if !quotas.is_empty() {
        kit::text(&mut s, x, 252.0, TextStyle::new(FANG, 9.5, 400, MUTED), "余量");
        kit::text(&mut s, x + 22.0, 252.0, TextStyle::new(GARA, 10.5, 400, MUTED).italic(), "Allowance");
        let n = quotas.len().min(3);
        let col = 316.0 / n as f32;
        for (i, q) in quotas.iter().take(3).enumerate() {
            let cx = x + i as f32 * col;
            let p = pct(q);
            let ns = if n == 3 { 11.0 } else { 12.0 };
            kit::text(&mut s, cx, 271.0, TextStyle::new(GARA, ns, 400, INK).italic(), &kit::fit(&q.name, ns * 0.75, col - 46.0));
            kit::text(&mut s, cx + col - 14.0, 271.0, TextStyle::new(FANG, 11.0, 400, SOFT).end(), &cn_pct(p));
            hair_meter(&mut s, cx, 280.0, col - 14.0, p);
        }
    }
    s.push_str("</svg>");
    s
}

// ===========================================================================
// 2. 数据山水 Ink Landscape
// ===========================================================================

/// Smooth ridge height profile in 0..1 from a few seeded sine octaves and a peak envelope.
/// Mountain silhouette height in 0..1: a main peak and a secondary peak (sharp-ish envelopes),
/// broad seeded undulation, plus ridged high-frequency detail for brush-like crags.
fn ridge_profile(seed: u64, x: f32, peak_x: f32) -> f32 {
    let mut rng = kit::Rng::new(seed);
    let p2 = (peak_x + 120.0 + rng.next_f() * 120.0) % 420.0;
    let main = (-((x - peak_x).abs() / 85.0).powf(1.5)).exp();
    let second = 0.62 * (-((x - p2).abs() / 60.0).powf(1.4)).exp();
    let mut broad = 0.0;
    for oct in 0..2 {
        let f = 0.009 * (2.1f32).powi(oct);
        broad += ((x * f + rng.next_f() * 6.28).sin() * 0.5 + 0.5) / (oct + 1) as f32;
    }
    let mut crag = 0.0;
    for oct in 0..3 {
        let f = 0.045 * (2.0f32).powi(oct);
        let r = 1.0 - (x * f + rng.next_f() * 6.28).sin().abs();
        crag += r * r / (2.0f32).powi(oct);
    }
    (main.max(second) * 0.62 + broad / 1.5 * 0.22 + crag / 1.75 * 0.16).min(1.0)
}

fn ink_landscape(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(28_000);
    kit::svg_open(&mut s, "#FFFFFF");
    let h = hero(ctx);
    let day_seed = kit::seed(&local(ctx.now_ts).format("%Y-%m-%d").to_string());

    // Error: fine slanted rain in the sky (drawn first so mountains sit in front)
    if h.status == AgentStatus::Error {
        let mut rng = kit::Rng::new(day_seed ^ 0xbeef);
        for _ in 0..46 {
            let x = rng.next_f() * 400.0;
            let y = 20.0 + rng.next_f() * 190.0;
            kit::line(&mut s, x, y, x - 5.0, y + 14.0, "#B5B5B5", 0.9);
        }
    }

    // Moon (done) — upper left, away from the inscription
    if h.status == AgentStatus::Done {
        if h.fresh_done {
            kit::circle(&mut s, 92.0, 70.0, 19.0, "#3C3C3C");
        } else {
            kit::circle(&mut s, 92.0, 70.0, 19.0, "#E2E2E2");
            kit::ring(&mut s, 92.0, 70.0, 19.0, "#BDBDBD", 0.8);
        }
    }
    // Waiting: two returning geese
    if h.status == AgentStatus::Waiting {
        for (bx, by, sc) in [(118.0, 66.0, 1.0), (140.0, 78.0, 0.75)] {
            let _ = write!(
                s,
                r##"<path d="M{:.1} {:.1} q{:.1} {:.1} {:.1} {:.1} q{:.1} {:.1} {:.1} {:.1}" fill="none" stroke="#333" stroke-width="1.6" stroke-linecap="round"/>"##,
                bx - 9.0 * sc,
                by - 3.0 * sc,
                5.0 * sc,
                0.0,
                9.0 * sc,
                4.0 * sc,
                4.0 * sc,
                -4.0 * sc,
                9.0 * sc,
                -4.0 * sc
            );
        }
    }

    // Mountains: far → near. Each quota becomes one ridge, its height = remaining share.
    let layers = [
        ("#C9C9C9", 205.0, 150.0, 0.0),
        ("#8A8A8A", 232.0, 260.0, 0.35),
        ("#383838", 258.0, 90.0, 0.65),
    ];
    let quotas = &ctx.active_quotas;
    s.push_str("<defs>");
    for (i, (color, _, _, _)) in layers.iter().enumerate() {
        let _ = write!(
            s,
            r##"<linearGradient id="mist{i}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{color}"/><stop offset="0.55" stop-color="{color}" stop-opacity="0.55"/><stop offset="1" stop-color="#FFFFFF" stop-opacity="0"/></linearGradient>"##
        );
    }
    s.push_str("</defs>");
    for (i, (color, base, peak_x, _)) in layers.iter().enumerate() {
        let real = i < quotas.len();
        let p = if real { pct(&quotas[i]) } else { [55u8, 70, 40][i] };
        let faint_only = !real && !quotas.is_empty();
        let amp = 22.0 + p as f32 * 1.05;
        let seed = day_seed.wrapping_add(i as u64 * 7919);
        let mut d = format!("M-6 {:.1} ", base + 50.0);
        let mut top_pts = Vec::new();
        let mut x = -6.0;
        while x <= 406.0 {
            let y = base - amp * ridge_profile(seed, x, *peak_x);
            top_pts.push((x, y));
            let _ = write!(d, "L{x:.1} {y:.1} ");
            x += 4.0;
        }
        let _ = write!(d, "L406 {:.1} Z", base + 50.0);
        if faint_only {
            // Not a data layer: keep the painting complete with a whisper of mist.
            let _ = write!(s, r##"<path d="{d}" fill="url(#mist{i})" opacity="0.28"/>"##);
            continue;
        }
        let _ = write!(s, r##"<path d="{d}" fill="url(#mist{i})"/>"##);
        // ink ridge line (皴笔) slightly darker than the wash
        let mut ridge = String::new();
        for (j, (x, y)) in top_pts.iter().enumerate() {
            let _ = write!(ridge, "{}{x:.1} {y:.1} ", if j == 0 { "M" } else { "L" });
        }
        let stroke = ["#9A9A9A", "#555555", "#111111"][i];
        let _ = write!(s, r##"<path d="{ridge}" fill="none" stroke="{stroke}" stroke-width="{}" stroke-linejoin="round"/>"##, [0.8, 1.0, 1.4][i]);
        let _ = color;
    }

    // Water ripples
    let mut rng = kit::Rng::new(day_seed ^ 0x77);
    for _ in 0..14 {
        let x = 20.0 + rng.next_f() * 340.0;
        let y = 272.0 + rng.next_f() * 12.0;
        let w = 10.0 + rng.next_f() * 26.0;
        kit::line(&mut s, x, y, x + w, y, "#BDBDBD", 0.8);
    }

    // Boat drifting while working
    if h.status == AgentStatus::Working {
        let bx = 46.0 + (ctx.anim_frame % 6) as f32 * 46.0;
        let by = 268.0;
        let _ = write!(
            s,
            r##"<path d="M{a:.1} {by} Q{bx:.1} {c:.1} {b:.1} {by} Z" fill="#1A1A1A"/><line x1="{bx:.1}" y1="{by}" x2="{m:.1}" y2="{t:.1}" stroke="#1A1A1A" stroke-width="1"/><circle cx="{f:.1}" cy="{fy:.1}" r="2" fill="#1A1A1A"/>"##,
            a = bx - 15.0,
            b = bx + 15.0,
            c = by + 6.0,
            m = bx + 2.0,
            t = by - 16.0,
            f = bx - 5.0,
            fy = by - 4.0
        );
        kit::line(&mut s, bx - 20.0, by + 7.0, bx + 22.0, by + 7.0, "#9A9A9A", 0.7);
    }

    // Inscription (题款), vertical, top-right
    let phrase = match h.status {
        _ if h.active.len() > 1 => "众舟同行",
        AgentStatus::Working => "舟行中",
        AgentStatus::Waiting => "待君归",
        AgentStatus::Done if h.fresh_done => "月已升",
        AgentStatus::Done => "月明",
        AgentStatus::Error => "风雨骤",
        AgentStatus::Idle => "山空",
    };
    let used = vtext(&mut s, 370.0, 22.0, 17.0, FANG, INK, phrase, 120.0);
    let second = match h.task {
        Some(t) if h.status != AgentStatus::Idle => t.title.clone(),
        _ => term_line(ctx.now_ts).0,
    };
    let used2 = vtext(&mut s, 346.0, 26.0, 12.0, FANG, SOFT, &second, 150.0);
    let third = match h.task {
        Some(t) if h.status == AgentStatus::Done => format!("{}成", cn_clock(t.finished_at.unwrap_or(t.updated_at))),
        Some(t) if h.status != AgentStatus::Idle => format!("{} {}", t.agent, task_duration(t, ctx.now_ts)),
        _ => cn_clock(ctx.now_ts),
    };
    let used3 = vtext(&mut s, 326.0, 26.0, 10.0, FANG, MUTED, &third, 130.0);
    let seal_y = 22.0 + used.max(used2 + 4.0).max(used3 + 4.0) + 8.0;
    seal(&mut s, 359.0, seal_y.min(176.0), 22.0, status_char(h.status));

    // Top-left small date
    kit::text(
        &mut s,
        28.0,
        32.0,
        TextStyle::new(FANG, 10.5, 400, MUTED),
        &format!("{} · {}{}", term_line(ctx.now_ts).0, local(ctx.now_ts).format("%H:%M"), quiet_notes(ctx)),
    );

    // Legend over the water
    if !quotas.is_empty() {
        let names = ["远山", "中山", "近山"];
        let legend: Vec<String> = quotas
            .iter()
            .take(3)
            .enumerate()
            .map(|(i, q)| format!("{} {} {}", names[i], q.name, cn_pct(pct(q))))
            .collect();
        kit::text(&mut s, 28.0, 294.0, TextStyle::new(FANG, 9.0, 400, MUTED), &kit::fit(&legend.join(" · "), 9.0, 344.0));
    }
    s.push_str("</svg>");
    s
}

// ===========================================================================
// 3. 诗页 Poetry Page
// ===========================================================================

fn poetry_page(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(10_000);
    kit::svg_open(&mut s, "#FFFFFF");
    let h = hero(ctx);
    let now = local(ctx.now_ts);
    let st = solar_term(now.date_naive());
    let (_, name, en, _) = TERMS[st.idx];

    let date = format!(
        "{}年{}月{}日 · {}{}",
        cn_year(now.year()),
        cn_num(now.month()),
        cn_num(now.day()),
        WEEK_CN[now.weekday().num_days_from_monday() as usize],
        quiet_notes(ctx)
    );
    kit::text(&mut s, 200.0, 30.0, TextStyle::new(FANG, 10.0, 400, MUTED).middle(), &date);
    let spaced: String = name.chars().map(|c| c.to_string()).collect::<Vec<_>>().join(" ");
    kit::text(&mut s, 200.0, 54.0, TextStyle::new(SONG, 15.0, 400, INK).middle().spacing(4.0), &spaced);
    kit::text(
        &mut s,
        200.0,
        70.0,
        TextStyle::new(GARA, 11.0, 400, MUTED).middle().italic(),
        &format!("{en} · the {} day", ordinal(st.day)),
    );

    // Poem: split at the comma, no punctuation, generous spacing
    let (poem, src) = POEMS[st.idx];
    let halves: Vec<String> = poem
        .split(['，', '。'])
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    let size = if halves.iter().any(|l| l.chars().count() > 7) { 20.0 } else { 23.0 };
    for (i, l) in halves.iter().take(2).enumerate() {
        kit::text(&mut s, 200.0, 120.0 + i as f32 * 34.0, TextStyle::new(SONG, size, 400, INK).middle().spacing(3.0), l);
    }
    kit::text(&mut s, 200.0, 190.0, TextStyle::new(FANG, 10.5, 400, MUTED).middle(), &format!("—— {src}"));
    kit::line(&mut s, 190.0, 208.0, 210.0, 208.0, "#9A9A9A", 1.0);

    // Footnote: agent status in one sentence
    let foot = match (h.status, h.task) {
        _ if h.active.len() > 1 => format!(
            "{} 正一同忙碌",
            h.active.iter().map(|t| t.agent.as_str()).collect::<Vec<_>>().join("、")
        ),
        (AgentStatus::Working, Some(t)) => format!("{} 正在 {} 里慢慢写着，已{}", t.agent, t.workspace, task_duration(t, ctx.now_ts)),
        (AgentStatus::Waiting, Some(t)) => format!("{} 在等你点头", t.agent),
        (AgentStatus::Done, Some(t)) => format!("{} 于{}写完了「{}」", t.agent, cn_clock(t.finished_at.unwrap_or(t.updated_at)), kit::fit(&t.title, 11.5, 120.0)),
        (AgentStatus::Error, Some(t)) => format!("{} 停在了半途，回来看看吧", t.agent),
        _ => "此刻无事，宜读诗".into(),
    };
    let foot = kit::fit(&foot, 11.5, 320.0);
    let fwid = fw(&foot, 11.5);
    let fx = 200.0 - fwid / 2.0;
    kit::text(&mut s, 200.0, 238.0, TextStyle::new(FANG, 11.5, 400, if h.fresh_done || h.status == AgentStatus::Waiting { INK } else { SOFT }).middle(), &foot);
    if h.fresh_done || h.status == AgentStatus::Waiting {
        kit::circle(&mut s, fx - 10.0, 234.0, 2.6, INK);
    }
    if h.status == AgentStatus::Working && h.active.len() <= 1 {
        for i in 0..3 {
            let lit = i <= ctx.anim_frame % 3;
            kit::circle(&mut s, fx + fwid + 6.0 + i as f32 * 5.0, 234.5, 1.2, if lit { INK } else { FAINT });
        }
    }
    let quotas = &ctx.active_quotas;
    if !quotas.is_empty() {
        let q: Vec<String> = quotas.iter().take(3).map(|q| format!("{} {}", q.name, pct(q))).collect();
        kit::text(&mut s, 200.0, 260.0, TextStyle::new(GARA, 11.0, 400, MUTED).middle().italic(), &format!("allowance — {}", q.join(" · ")));
    }
    kit::text(&mut s, 200.0, 288.0, TextStyle::new(GARA, 11.0, 400, MUTED).middle().italic(), "— i —");
    s.push_str("</svg>");
    s
}

fn ordinal(n: i64) -> String {
    let suffix = match (n % 10, n % 100) {
        (1, r) if r != 11 => "st",
        (2, r) if r != 12 => "nd",
        (3, r) if r != 13 => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

// ===========================================================================
// 4. 月令 Almanac
// ===========================================================================

fn almanac(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(10_000);
    kit::svg_open(&mut s, "#FFFFFF");
    let h = hero(ctx);
    let now = local(ctx.now_ts);

    // Left: the date
    kit::text(&mut s, 28.0, 42.0, TextStyle::new(SONG, 13.0, 400, INK), &format!("{}月", cn_num(now.month())));
    kit::text(&mut s, 60.0 + if now.month() > 10 { 13.0 } else { 0.0 }, 42.0, TextStyle::new(GARA, 13.0, 400, MUTED).italic(), MONTH_EN[now.month0() as usize]);
    kit::text(&mut s, 18.0, 168.0, TextStyle::new(GARA, 128.0, 400, INK).spacing(-4.0), &now.day().to_string());
    let wd = now.weekday().num_days_from_monday() as usize;
    kit::text(&mut s, 28.0, 200.0, TextStyle::new(FANG, 13.0, 400, INK), WEEK_CN[wd]);
    kit::text(&mut s, 76.0, 200.0, TextStyle::new(GARA, 13.0, 400, MUTED).italic(), WEEK_EN[wd]);
    kit::text(&mut s, 28.0, 224.0, TextStyle::new(FANG, 11.5, 400, SOFT), &term_line(ctx.now_ts).0);
    let stems = ["甲", "乙", "丙", "丁", "戊", "己", "庚", "辛", "壬", "癸"];
    let branches = ["子", "丑", "寅", "卯", "辰", "巳", "午", "未", "申", "酉", "戌", "亥"];
    let gz = format!(
        "{}{}年 · {}",
        stems[((now.year() - 4).rem_euclid(10)) as usize],
        branches[((now.year() - 4).rem_euclid(12)) as usize],
        cn_clock(ctx.now_ts)
    );
    kit::text(&mut s, 28.0, 244.0, TextStyle::new(FANG, 10.5, 400, MUTED), &format!("{gz}{}", quiet_notes(ctx)));
    kit::text(&mut s, 28.0, 284.0, TextStyle::new(GARA, 11.0, 400, MUTED).italic(), "— i —");

    kit::line(&mut s, 204.0, 34.0, 204.0, 280.0, FAINT, 1.0);

    // Right: 宜 / 忌
    let day_seed = kit::seed(&now.format("%Y%m%d").to_string());
    let (yi, ji): (Vec<String>, Vec<String>) = match h.status {
        _ if h.active.len() > 1 => (vec!["泡一壶茶".into(), "静候佳音".into()], vec!["来回切窗口".into()]),
        AgentStatus::Working => (vec!["泡一壶茶".into(), "看看窗外".into()], vec!["频频催促".into()]),
        AgentStatus::Waiting => (vec!["回到电脑".into(), "点个头".into()], vec!["让它久等".into()]),
        AgentStatus::Done if h.fresh_done => (vec!["验收作品".into(), "派下一件".into()], vec!["拖延".into()]),
        AgentStatus::Error => (vec!["看看日志".into(), "深呼吸".into()], vec!["慌张".into()]),
        _ => {
            let yi_pool = ["画画", "发呆", "散步", "读诗", "整理桌面", "喝热茶", "听唱片", "去美术馆", "写生", "晒太阳"];
            let ji_pool = ["内耗", "熬夜", "比较", "改需求", "赶 DDL", "删稿"];
            let mut rng = kit::Rng::new(day_seed);
            let a = (rng.next_f() * yi_pool.len() as f32) as usize % yi_pool.len();
            let mut b = (rng.next_f() * yi_pool.len() as f32) as usize % yi_pool.len();
            if b == a {
                b = (a + 3) % yi_pool.len();
            }
            let j = (rng.next_f() * ji_pool.len() as f32) as usize % ji_pool.len();
            (vec![yi_pool[a].into(), yi_pool[b].into()], vec![ji_pool[j].into()])
        }
    };
    let rx = 222.0;
    kit::rect(&mut s, rx, 30.0, 24.0, 24.0, 1.0, "#1C1C1C");
    kit::text(&mut s, rx + 12.0, 48.0, TextStyle::new(SONG, 16.0, 700, "#FFFFFF").middle(), "宜");
    kit::text(&mut s, rx + 34.0, 48.0, TextStyle::new(FANG, 14.5, 400, INK), &yi.join("  "));
    kit::rect_stroke(&mut s, rx + 0.5, 66.5, 23.0, 23.0, 1.0, "#1C1C1C", 1.0);
    kit::text(&mut s, rx + 12.0, 84.0, TextStyle::new(SONG, 16.0, 700, INK).middle(), "忌");
    kit::text(&mut s, rx + 34.0, 84.0, TextStyle::new(FANG, 14.5, 400, SOFT), &ji.join("  "));

    kit::line(&mut s, rx, 110.0, 376.0, 110.0, FAINT, 1.0);

    // Today's agent entry
    let (agent, verb, sub) = match (h.status, h.task) {
        _ if h.active.len() > 1 => (
            String::new(),
            format!("{}位协作者在忙", cn_count(h.active.len())),
            h.active.iter().map(|t| t.agent.clone()).collect::<Vec<_>>().join("、"),
        ),
        (AgentStatus::Working, Some(t)) => (t.agent.clone(), "在写".into(), format!("已{} · {}", task_duration(t, ctx.now_ts), t.workspace)),
        (AgentStatus::Waiting, Some(t)) => (t.agent.clone(), "等你回话".into(), t.workspace.clone()),
        (AgentStatus::Done, Some(t)) => (t.agent.clone(), "写完了".into(), format!("{} · 历时{}", cn_clock(t.finished_at.unwrap_or(t.updated_at)), task_duration(t, ctx.now_ts))),
        (AgentStatus::Error, Some(t)) => (t.agent.clone(), "停下了".into(), "回来看看终端".into()),
        _ => (String::new(), "今日无事".into(), "启动 Agent 即自动记下".into()),
    };
    let mut hx = rx;
    if h.fresh_done || h.status == AgentStatus::Waiting {
        kit::circle(&mut s, rx + 3.0, 131.0, 3.0, INK);
        hx += 12.0;
    }
    if !agent.is_empty() {
        kit::text(&mut s, hx, 136.0, TextStyle::new(GARA, 15.5, 400, INK).italic(), &agent);
        hx += gw(&agent, 15.5) + 6.0;
    }
    kit::text(&mut s, hx, 136.0, TextStyle::new(SONG, 14.5, 400, INK), &kit::fit(&verb, 14.5, 376.0 - hx));
    if let Some(t) = h.task.filter(|_| h.status != AgentStatus::Idle && h.active.len() <= 1) {
        kit::text(&mut s, rx, 158.0, TextStyle::new(FANG, 11.5, 400, SOFT), &kit::fit(&format!("「{}」", t.title), 11.5, 154.0));
        kit::text(&mut s, rx, 177.0, TextStyle::new(FANG, 10.5, 400, MUTED), &kit::fit(&sub, 10.5, 154.0));
    } else {
        kit::text(&mut s, rx, 158.0, TextStyle::new(FANG, 11.0, 400, MUTED), &kit::fit(&sub, 11.0, 154.0));
    }

    // Allowances
    let quotas = &ctx.active_quotas;
    if !quotas.is_empty() {
        kit::text(&mut s, rx, 208.0, TextStyle::new(FANG, 9.5, 400, MUTED), "余量");
        kit::text(&mut s, rx + 22.0, 208.0, TextStyle::new(GARA, 10.5, 400, MUTED).italic(), "Allowance");
        for (i, q) in quotas.iter().take(3).enumerate() {
            let y = 228.0 + i as f32 * 21.0;
            let p = pct(q);
            kit::text(&mut s, rx, y, TextStyle::new(GARA, 12.0, 400, INK).italic(), &kit::fit(&q.name, 12.0, 96.0));
            kit::text(&mut s, 376.0, y, TextStyle::new(FANG, 11.0, 400, SOFT).end(), &cn_pct(p));
            hair_meter(&mut s, rx, y + 6.0, 154.0, p);
        }
    }
    s.push_str("</svg>");
    s
}

// ===========================================================================
// Shared literary pages: 记事 Journal & 余量 Allowance
// ===========================================================================

fn page_header(s: &mut String, ctx: &RenderContext, cn: &str, en: &str, roman: &str) {
    kit::text(s, 32.0, 44.0, TextStyle::new(SONG, 18.0, 400, INK).spacing(2.0), cn);
    kit::text(s, 32.0 + kit::width(cn, 18.0) + 10.0, 44.0, TextStyle::new(GARA, 14.0, 400, MUTED).italic(), en);
    let now = local(ctx.now_ts);
    kit::text(
        s,
        368.0,
        44.0,
        TextStyle::new(FANG, 10.5, 400, MUTED).end(),
        &format!("{}月{}日 · {}{}", cn_num(now.month()), cn_num(now.day()), now.format("%H:%M"), quiet_notes(ctx)),
    );
    kit::line(s, 32.0, 56.0, 368.0, 56.0, INK, 0.8);
    kit::text(s, 200.0, 290.0, TextStyle::new(GARA, 11.0, 400, MUTED).middle().italic(), &format!("— {roman} —"));
}

fn journal_page(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(10_000);
    kit::svg_open(&mut s, "#FFFFFF");
    page_header(&mut s, ctx, "记事", "Journal", "ii");
    if ctx.tasks.is_empty() {
        kit::text(&mut s, 200.0, 160.0, TextStyle::new(SONG, 16.0, 400, INK).middle(), "尚无记事");
        kit::text(&mut s, 200.0, 184.0, TextStyle::new(FANG, 11.0, 400, MUTED).middle(), "Agent 开始工作后，这里会逐条记下");
        s.push_str("</svg>");
        return s;
    }
    for (i, t) in ctx.tasks.iter().take(5).enumerate() {
        let y = 82.0 + i as f32 * 40.0;
        let ts = if t.status.is_terminal() { t.finished_at.unwrap_or(t.updated_at) } else { t.started_at };
        kit::text(&mut s, 32.0, y + 4.0, TextStyle::new(GARA, 16.0, 400, INK).italic(), &local(ts).format("%H:%M").to_string());
        let active = matches!(t.status, AgentStatus::Working | AgentStatus::Waiting);
        if active || (t.status == AgentStatus::Done && !t.acknowledged) {
            kit::circle(&mut s, 92.0, y - 1.0, 9.0, "#1C1C1C");
            kit::text(&mut s, 92.0, y + 3.5, TextStyle::new(SONG, 11.0, 700, "#FFFFFF").middle(), status_char(t.status));
        } else {
            kit::ring(&mut s, 92.0, y - 1.0, 8.5, "#9A9A9A", 0.9);
            kit::text(&mut s, 92.0, y + 3.5, TextStyle::new(SONG, 11.0, 400, SOFT).middle(), status_char(t.status));
        }
        kit::text(&mut s, 112.0, y + 1.0, TextStyle::new(SONG, 14.0, 400, INK), &kit::fit(&t.title, 14.0, 256.0));
        kit::text(
            &mut s,
            112.0,
            y + 18.0,
            TextStyle::new(FANG, 10.0, 400, MUTED),
            &kit::fit(&format!("{} · {} · {}", t.agent, t.workspace, task_duration(t, ctx.now_ts)), 10.0, 256.0),
        );
        if i < ctx.tasks.len().min(5) - 1 {
            kit::dashed(&mut s, 112.0, y + 27.0, 368.0, y + 27.0, "#D6D6D6", 0.8, "1 3");
        }
    }
    s.push_str("</svg>");
    s
}

fn allowance_page(ctx: &RenderContext) -> String {
    let mut s = String::with_capacity(10_000);
    kit::svg_open(&mut s, "#FFFFFF");
    page_header(&mut s, ctx, "余量", "Allowance", "iii");
    let quotas = &ctx.active_quotas;
    if quotas.is_empty() {
        kit::text(&mut s, 200.0, 160.0, TextStyle::new(SONG, 16.0, 400, INK).middle(), "暂无可显示的余量");
        kit::text(&mut s, 200.0, 184.0, TextStyle::new(FANG, 11.0, 400, MUTED).middle(), "未登录的平台会自动隐藏");
        s.push_str("</svg>");
        return s;
    }
    let n = quotas.len().min(3);
    let block = 206.0 / n as f32;
    for (i, q) in quotas.iter().take(3).enumerate() {
        let y = 66.0 + i as f32 * block;
        let p = pct(q);
        let compact = n == 3;
        kit::text(&mut s, 32.0, y + 24.0, TextStyle::new(GARA, if compact { 17.0 } else { 20.0 }, 400, INK).italic(), &q.name);
        if let Some(plan) = &q.plan {
            kit::text(
                &mut s,
                32.0 + gw(&q.name, if compact { 17.0 } else { 20.0 }) + 10.0,
                y + 24.0,
                TextStyle::new(GARA, 10.0, 400, MUTED).spacing(1.2),
                &plan.to_uppercase(),
            );
        }
        kit::text(&mut s, 368.0, y + 25.0, TextStyle::new(SONG, if compact { 19.0 } else { 22.0 }, 400, INK).end(), &cn_pct(p));
        hair_meter(&mut s, 32.0, y + 36.0, 336.0, p);
        let primary_label = q.primary.as_ref().map(|w| w.label.clone()).unwrap_or_default();
        let mut line = format!("{} · {}", primary_label, refill_text(q, ctx.now_ts));
        if let Some(sec) = &q.secondary {
            line.push_str(&format!("　　{} 余 {}", sec.label, cn_pct(sec.remaining_rounded())));
        }
        kit::text(&mut s, 32.0, y + 53.0, TextStyle::new(FANG, 10.5, 400, MUTED), &kit::fit(&line, 10.5, 336.0));
    }
    s.push_str("</svg>");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chinese_wording() {
        assert_eq!(cn_num(28), "二十八");
        assert_eq!(cn_num(11), "十一");
        assert_eq!(cn_pct(84), "八成四");
        assert_eq!(cn_pct(80), "八成");
        assert_eq!(cn_pct(100), "满");
        assert_eq!(cn_year(2026), "二〇二六");
    }

    #[test]
    fn solar_terms_match_known_dates() {
        // 2026: 小雪 Nov 22, 冬至 Dec 22, 立春 Feb 4, 清明 Apr 5
        let st = solar_term(NaiveDate::from_ymd_opt(2026, 11, 28).unwrap());
        assert_eq!(TERMS[st.idx].1, "小雪");
        assert_eq!(st.day, 7);
        assert_eq!(term_date(2026, 23), NaiveDate::from_ymd_opt(2026, 12, 22));
        assert_eq!(term_date(2026, 2), NaiveDate::from_ymd_opt(2026, 2, 4));
        assert_eq!(term_date(2026, 6), NaiveDate::from_ymd_opt(2026, 4, 5));
        // early January belongs to the previous year's 冬至 until 小寒
        let jan = solar_term(NaiveDate::from_ymd_opt(2027, 1, 2).unwrap());
        assert_eq!(TERMS[jan.idx].1, "冬至");
    }
}
