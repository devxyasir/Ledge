//! The panels that open above the smaller islands.
use super::bar::*;
use crate::state::*;
use crate::ui::*;
use ledge_core::agents::Phase;
use ledge_core::config::{Count, Island, Seat};
use ledge_core::date::{span, Date, DAY};
use ledge_core::hooks::Detect;
use ledge_core::i18n::{capital, plural, tr, weekday, weekday_short};
use ledge_core::usage::{seats, tokens_text, AgentStat, Plan, Window};
use ledge_core::{rect, Rect};
use ledge_platform::wins::Win;

const PAD: f32 = 18.0;
const TOP: usize = 6;
/// Preview cards in a row. One card is as big as the Windows &
/// previews page says (`PreviewSize::card`); medium, 260 by 190, is
/// what it has always been.
pub const PREVIEW_COLS: usize = 4;
/// The header row over one profile group of preview cards.
const GROUP_HEAD: f32 = 30.0;

/// How one app's window previews stand: the windows in display
/// order, their profile groups, and where each card or compact row
/// goes. The panel size, the drawing and dragging a card all read
/// the same plan, so they cannot disagree.
pub struct PreviewPlan {
    pub order: Vec<isize>,
    /// Each group: its profile (none for windows without one, or
    /// when grouping is off) and how many windows stand in it.
    pub groups: Vec<(Option<ledge_platform::browsers::WindowProfile>, usize)>,
    pub layout: ledge_core::layout::PreviewLayout,
    /// Rows instead of cards: more windows than the compact limit.
    pub compact: bool,
}
impl PreviewPlan {
    /// Which group the card at display place `n` stands in.
    pub fn group_of(&self, n: usize) -> usize {
        let mut left = n;
        for (i, (_, count)) in self.groups.iter().enumerate() {
            if left < *count {
                return i;
            }
            left -= count;
        }
        self.groups.len().saturating_sub(1)
    }
}
pub fn preview_plan(st: &State, id: &str) -> PreviewPlan {
    let order = st.preview_display(id);
    let mut groups: Vec<(Option<ledge_platform::browsers::WindowProfile>, usize)> = vec![];
    if st.cfg.windows.group_by_profile {
        for h in &order {
            let profile = st.wins.iter().find(|w| w.hwnd == *h).and_then(|w| w.profile.clone());
            match groups.last_mut() {
                Some((last, count)) if last.as_ref().map(|p| (&p.browser, &p.dir)) == profile.as_ref().map(|p| (&p.browser, &p.dir)) => *count += 1,
                _ => groups.push((profile, 1)),
            }
        }
    }
    if groups.is_empty() {
        groups.push((None, order.len()));
    }
    // No group headers when there is only one profile to name.
    let header = if st.cfg.windows.group_by_profile && groups.len() > 1 { GROUP_HEAD } else { 0.0 };
    let compact = st.cfg.windows.compact(order.len());
    let sizes: Vec<usize> = groups.iter().map(|g| g.1).collect();
    let layout = ledge_core::layout::preview_layout(&sizes, st.cfg.windows.preview_size.card(), PREVIEW_COLS, header, compact);
    PreviewPlan { order, groups, layout, compact }
}

pub fn size(st: &State, ctx: Ctx, w: &What) -> (f32, f32) {
    let max = ctx.h - 90.0;
    match w {
        What::Weather => (400.0, 376.0),
        What::Windows(id) => {
            let plan = preview_plan(st, id);
            (plan.layout.size.0, plan.layout.size.1.min(max))
        }
        What::Widget(i) => match i {
            Island::Memory | Island::Cpu => (340.0, PAD * 2.0 + 30.0 + 92.0 + 34.0 + TOP as f32 * 38.0),
            Island::Network => (340.0, PAD * 2.0 + 30.0 + 150.0 + 66.0),
            Island::Disk => (330.0, PAD * 2.0 + 34.0 + st.stats.disks.len().max(1) as f32 * 72.0 + 40.0),
            Island::Ai => (404.0, (PAD * 2.0 + 34.0 + limits_height(st) - 10.0).min(max).min(640.0)),
            Island::Github => (400.0, 260.0),
            Island::ScreenTime => (350.0, PAD * 2.0 + 40.0 + 60.0 + 118.0 + 8.0 + 6.0 * 38.0),
            Island::Wallpaper => (440.0, 460.0f32.min(max)),
            Island::Apps => {
                let n = st.tasks_on(ctx.monitor).len().saturating_sub(ctx.apps).max(1);
                (n.min(5) as f32 * 84.0 + 24.0, (n.div_ceil(5) as f32 * 86.0 + 24.0).min(max))
            }
            _ => (300.0, 200.0),
        },
        _ => (300.0, 200.0),
    }
}

fn title(ui: &mut Ui, a: &mut Rect, s: &str, right: &str) {
    let mut h = a.cut_top(24.0);
    a.cut_top(6.0);
    let w = ui.p.measure(right, 12.5, 400) + 4.0;
    ui.right(right, h.cut_right(w), 12.5, 400, ui.c.dim);
    ui.text(s, h, 15.0, 600, ui.c.text);
}

pub fn draw(ui: &mut Ui, w: &What) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let i = match w {
        What::Weather => return weather(ui, a),
        What::Windows(id) => return app_windows(ui, id),
        What::Carried(h) => {
            if let Some(w) = st.wins.iter().find(|w| w.hwnd == *h) {
                preview(ui, w, ui.p.area(), false);
            }
            return;
        }
        What::Widget(i) => *i,
        _ => return,
    };
    match i {
        Island::Memory => {
            let s = &st.stats;
            let v = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
            title(ui, &mut a, tr("Memory"), &format!("{} / {}", bytes(s.mem_used), bytes(s.mem_total)));
            big(ui, &mut a, v, tr("in use"));
            top(ui, a, true);
        }
        Island::Cpu => {
            title(ui, &mut a, tr("Processor"), "");
            let mut r = a.cut_top(80.0);
            a.cut_top(12.0);
            ui.card(r);
            r = r.inset(14.0, 12.0);
            ui.text(&percent(st.stats.cpu), r.cut_left(86.0), 26.0, 600, c.text);
            let mut h: Vec<f32> = st.cpu.iter().copied().collect();
            while h.len() < 60 {
                h.insert(0, 0.0);
            }
            ui.p.chart(r, &h, 2.0, load_color(&c, st.stats.cpu), true);
            top(ui, a, false);
        }
        Island::Network => {
            title(ui, &mut a, tr("Network"), if st.net.name.is_empty() { tr("Not connected") } else { &st.net.name });
            let r = a.cut_top(138.0);
            a.cut_top(12.0);
            ui.card(r);
            let peak = st.traffic.iter().flat_map(|t| [t.0, t.1]).fold(64.0 * 1024.0, f32::max);
            for (k, col) in [(0, c.accent), (1, c.good)] {
                let mut h: Vec<f32> = st.traffic.iter().map(|t| if k == 0 { t.0 } else { t.1 } / peak).collect();
                while h.len() < 60 {
                    h.insert(0, 0.0);
                }
                ui.p.chart(r.inset(12.0, 16.0), &h, 2.0, col, k == 0);
            }
            ui.right(&speed(peak as f64), rect(r.x, r.y + 5.0, r.w - 10.0, 14.0), 10.5, 400, c.faint);
            for (r, (l, v, col)) in a.columns(2, 10.0).into_iter().zip([(tr("Download"), st.stats.down, c.accent), (tr("Upload"), st.stats.up, c.good)]) {
                ui.card(r);
                ui.p.circle(r.x + 17.0, r.y + 21.0, 4.0, col);
                ui.text(l, rect(r.x + 28.0, r.y + 11.0, r.w - 34.0, 18.0), 12.0, 400, c.dim);
                ui.text(&speed(v), rect(r.x + 14.0, r.y + 31.0, r.w - 20.0, 22.0), 15.0, 600, c.text);
            }
        }
        Island::Disk => {
            title(ui, &mut a, tr("Disks"), "");
            a.cut_top(4.0);
            for d in &st.stats.disks {
                let r = a.cut_top(72.0).inset(0.0, 4.0);
                ui.card(r);
                let mut q = r.inset(14.0, 11.0);
                let name = if d.label.is_empty() { format!("{} {}:", tr("Disk"), d.letter) } else { format!("{} ({}:)", d.label, d.letter) };
                let mut t = q.cut_top(20.0);
                ui.right(&format!("{} {}", bytes(d.free), tr("free")), t.cut_right(110.0), 12.0, 400, c.dim);
                ui.text(&name, t, 13.0, 600, c.text);
                let b = rect(q.x, q.bottom() - 10.0, q.w, 7.0);
                let v = 1.0 - d.free as f32 / d.total.max(1) as f32;
                ui.p.fill(b, 3.5, c.track);
                ui.p.fill(rect(b.x, b.y, (b.w * v).max(7.0), b.h), 3.5, load_color(&c, v));
                ui.spot(r, &name, 16.0, Act::Url(format!("{}:\\", d.letter)));
            }
            a.cut_top(6.0);
            ui.button(a.cut_top(34.0), None, tr("Free up space"), Kind::Normal, Act::Url("ms-settings:storagesense".into()));
        }
        Island::Ai => limits(ui, a),
        Island::Github => github(ui, a),
        Island::ScreenTime => screen(ui, a),
        Island::Wallpaper => {
            title(ui, &mut a, tr("Wallpaper"), "");
            a.cut_top(4.0);
            let foot = a.cut_bottom(34.0);
            a.cut_bottom(10.0);
            ui.button(foot, None, tr("Personalisation"), Kind::Normal, Act::Url("ms-settings:personalization-background".into()));
            ui.out.body = Some((a, st.wallpapers.len().div_ceil(3) as f32 * 88.0));
        }
        Island::Apps => {
            let tasks = st.tasks_on(ui.ctx.monitor);
            let rest = &tasks[ui.ctx.apps.min(tasks.len())..];
            for (n, t) in rest.iter().enumerate() {
                let r = rect(12.0 + (n % 5) as f32 * 84.0, 12.0 + (n / 5) as f32 * 86.0, 84.0, 86.0).inset(2.0, 2.0);
                let name = st.app_name(&t.app);
                // A per-profile icon says whose it is, like on the bar.
                let profile = st.cfg.windows.profile_badge.then(|| st.task_profile(t)).flatten();
                let spoken = match profile {
                    Some(p) => format!("{name}, {} {}", p.name, tr("profile")),
                    None => name.clone(),
                };
                let s = ui.spot(r, &spoken, 14.0, Act::App(t.id.clone()));
                s.alt = Act::Open(What::Menu(Menu::App(t.id.clone())));
                s.tip = Some(match profile {
                    Some(p) => format!("{name} · {}", p.name),
                    None => name.clone(),
                });
                let icon = rect(r.cx() - 18.0, r.y + 12.0, 36.0, 36.0);
                ui.picture(&IconRef::App(t.app.clone()), icon);
                if let Some(p) = profile {
                    let badge = rect(icon.right() - 8.0, icon.bottom() - 8.0, 16.0, 16.0);
                    match p.picture.as_ref().and_then(|f| st.icon(f)) {
                        Some(b) => ui.p.image(&b, badge, 8.0, 1.0),
                        None => {
                            ui.p.fill(badge, 8.0, c.accent.alpha(0.35));
                            let initial: String = p.name.chars().take(1).collect();
                            ui.center(&initial, badge, 9.5, 700, c.text);
                        }
                    }
                }
                ui.center(&name, rect(r.x + 4.0, r.bottom() - 26.0, r.w - 8.0, 18.0), 11.5, 400, c.text);
                if !t.windows.is_empty() {
                    let col = if st.alert(t) { c.warn } else { c.accent };
                    ui.p.fill(rect(r.cx() - 3.0, r.y + 51.0, 6.0, 3.0), 1.5, col);
                }
            }
        }
        _ => {}
    }
}

fn big(ui: &mut Ui, a: &mut Rect, v: f32, what: &str) {
    let c = ui.c;
    let r = a.cut_top(80.0);
    a.cut_top(12.0);
    ui.card(r);
    let mut q = r.inset(16.0, 0.0);
    let ring = q.cut_left(56.0);
    ui.p.ring(ring.cx(), ring.cy(), 24.0, 6.0, v, load_color(&c, v), c.track);
    q.cut_left(16.0);
    ui.text(&percent(v), rect(q.x, q.cy() - 25.0, q.w, 32.0), 26.0, 600, c.text);
    ui.text(what, rect(q.x, q.cy() + 7.0, q.w, 18.0), 12.5, 400, c.dim);
}

/// Small loads with a digit after the point, or everything would be 0%.
fn share(v: f32) -> String {
    let p = v * 100.0;
    let s = if p < 9.95 { format!("{p:.1}%") } else { format!("{p:.0}%") };
    if ledge_core::i18n::polish() {
        s.replace('.', ",")
    } else {
        s
    }
}
fn top(ui: &mut Ui, mut a: Rect, memory: bool) {
    let (st, c) = (ui.st, ui.c);
    ui.text(if memory { tr("Takes the most memory") } else { tr("Works the hardest") }, a.cut_top(28.0), 12.5, 600, c.dim);
    a.cut_top(6.0);
    for p in st.top.iter().take(TOP) {
        let mut r = a.cut_top(38.0);
        ui.picture(&IconRef::App(p.exe.clone()), r.cut_left(26.0).center(24.0, 24.0));
        r.cut_left(10.0);
        ui.right(&if memory { bytes(p.memory) } else { share(p.cpu) }, r.cut_right(74.0), 12.5, 600, c.text);
        ui.text(&st.app_name(&p.exe), r, 13.0, 400, c.text);
    }
}

fn weather(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(w) = &st.weather else { return };
    let town = st.cfg.weather.town.as_ref().map_or("", |t| t.name.as_str());
    let mut h = a.cut_top(64.0);
    ui.p.text(sky_glyph(w.sky, w.day), h.cut_left(60.0), Ui::style(42.0, 400, c.text, ledge_compose::Align::Left));
    h.cut_left(8.0);
    ui.text(&degrees(st, w.temp), h.cut_left(84.0), 38.0, 600, c.text);
    ui.right(town, rect(h.x, h.y + 10.0, h.w, 22.0), 15.0, 600, c.text);
    ui.right(sky_name(w.sky), rect(h.x, h.y + 32.0, h.w, 18.0), 12.5, 400, c.dim);
    a.cut_top(8.0);
    let row = a.cut_top(24.0).columns(3, 4.0);
    for (r, (l, v)) in row.into_iter().zip([(tr("Feels like"), degrees(st, w.feels)), (tr("Wind"), format!("{:.0} km/h", w.wind)), (tr("Humidity"), format!("{:.0}%", w.humidity))]) {
        let lw = ui.p.measure(l, 12.0, 400) + 5.0;
        ui.text(l, r, 12.0, 400, c.faint);
        ui.text(&v, rect(r.x + lw, r.y, r.w - lw, r.h), 12.0, 600, c.dim);
    }
    a.cut_top(10.0);
    let hours = a.cut_top(92.0);
    ui.card(hours);
    for (r, (h, t, s, rain)) in hours.inset(8.0, 8.0).columns(7, 0.0).into_iter().zip(w.hours.iter().step_by(2)) {
        ui.center(&st.clock(*h as i64 * 60), rect(r.x, r.y, r.w, 16.0), 10.8, 400, c.faint);
        ui.p.text(sky_glyph(*s, (6..21).contains(h)), rect(r.x, r.y + 18.0, r.w, 24.0), Ui::style(17.0, 400, c.text, ledge_compose::Align::Center));
        ui.center(&degrees(st, *t), rect(r.x, r.y + 43.0, r.w, 18.0), 13.0, 600, c.text);
        ui.center(&if *rain >= 10.0 { format!("{rain:.0}%") } else { String::new() }, rect(r.x, r.y + 61.0, r.w, 14.0), 10.5, 400, c.accent);
    }
    a.cut_top(10.0);
    let (lo, hi) = w.days.iter().take(5).fold((f32::MAX, f32::MIN), |m, d| (m.0.min(d.1), m.1.max(d.2)));
    for (n, (d, l, h, s)) in w.days.iter().take(5).enumerate() {
        let mut r = a.cut_top(27.0);
        let name = if n == 0 { tr("Today").to_string() } else { capital(weekday(d.weekday())) };
        ui.text(&name, r.cut_left(108.0), 13.0, 400, c.text);
        ui.p.text(sky_glyph(*s, true), r.cut_left(34.0), Ui::style(15.0, 400, c.text, ledge_compose::Align::Center));
        ui.right(&degrees(st, *l), r.cut_left(38.0), 12.5, 400, c.dim);
        ui.right(&degrees(st, *h), r.cut_right(36.0), 12.5, 600, c.text);
        let b = rect(r.x + 10.0, r.cy() - 2.5, r.w - 14.0, 5.0);
        let k = (hi - lo).max(1.0);
        ui.p.fill(b, 2.5, c.track);
        ui.p.fill_gradient(rect(b.x + b.w * (l - lo) / k, b.y, (b.w * (h - l) / k).max(5.0), 5.0), 2.5, &[(0.0, c.accent), (1.0, c.warn)], true);
    }
}
fn sky_name(s: ledge_core::feeds::Sky) -> &'static str {
    use ledge_core::feeds::Sky::*;
    match s {
        Clear => tr("Clear"),
        Partly => tr("Partly cloudy"),
        Cloudy => tr("Cloudy"),
        Fog => tr("Fog"),
        Rain => tr("Rain"),
        Snow => tr("Snow"),
        Storm => tr("Storm"),
    }
}

/// What a limit is on, in words.
pub fn window_name(w: &Window) -> String {
    match w.length / DAY {
        _ if !w.label.is_empty() => &w.label,
        _ if w.length == 0 => tr("Limit"),
        0 | 1 => tr("Session"),
        2..=10 => tr("Week"),
        _ => tr("Month"),
    }
    .to_string()
}
/// The accounts of the panel.
fn plans(st: &State) -> impl Iterator<Item = &Plan> {
    st.accounts.iter().zip(seats(&st.cfg.ai, &st.accounts)).filter(|x| x.1 != Seat::Hidden).map(|x| x.0)
}
const HEAD: f32 = 30.0;
const LIMIT: f32 = 44.0;
const LINE: f32 = 20.0;
/// The worst that is about to happen to an account.
fn trouble(p: &Plan, now: i64) -> Option<String> {
    let soon = p.windows.iter().filter(|w| w.used < 99.5).filter_map(|w| Some((w.runs_out(now)?, w)));
    soon.min_by_key(|s| s.0).map(|(s, w)| format!("{}: {} {}", window_name(w), tr("at this pace runs out in"), span(s)))
}
fn plan_height(p: &Plan, now: i64) -> f32 {
    let lines = trouble(p, now).is_some() as u8 + (p.spare > 0) as u8;
    26.0 + HEAD + p.windows.len() as f32 * LIMIT + lines as f32 * LINE + 10.0
}
fn plans_height(st: &State) -> f32 {
    plans(st).map(|p| plan_height(p, utc(st))).sum()
}

/// One connected-agent row of the AI limits panel: Claude Code, Codex
/// and OpenCode always have a row, connected or not, so the panel
/// shows how each stands and guides the ones that are not connected
/// yet. Hovering a row shows its stat card.
struct AgentRow<'a> {
    id: &'static str,
    name: &'static str,
    detect: Detect,
    stat: Option<&'a AgentStat>,
    plan: Option<&'a Plan>,
    /// Hook sessions reporting now, most urgent phase first.
    live: Vec<Phase>,
}
const AGENT_HEAD: f32 = 28.0;
const AGENT_ROW: f32 = 58.0;
fn agent_rows(st: &State) -> Vec<AgentRow<'_>> {
    let now = utc(st);
    [("claude", "Claude Code", st.claude_detect), ("codex", "Codex", st.codex_detect), ("opencode", "OpenCode", st.opencode_detect), ("antigravity", "Antigravity", st.antigravity_detect)]
        .into_iter()
        .map(|(id, name, detect)| {
            let mut live: Vec<Phase> = st.agents.iter().flatten().filter(|a| a.source == id).map(|a| a.phase_now(now)).filter(|p| *p != Phase::Idle).collect();
            live.sort_by_key(|p| p.priority());
            AgentRow {
                id,
                name,
                detect,
                stat: st.agent_stats.iter().find(|s| s.id == id),
                // The plan of the same name: Claude/Codex by id, OpenCode by maker.
                plan: st.accounts.iter().find(|p| p.id == id || (id == "opencode" && p.maker == "OpenCode")),
                live,
            }
        })
        .collect()
}
fn agents_height() -> f32 {
    AGENT_HEAD + 4.0 * AGENT_ROW + 34.0
}
/// The whole scrolled part: agent rows, then plan cards, or the guide
/// when no plan numbers have arrived yet.
fn limits_height(st: &State) -> f32 {
    agents_height() + if plans(st).next().is_none() { 112.0 } else { plans_height(st) }
}
/// How the agent stands, in one phrase: what it is doing now wins over
/// how it is connected.
fn agent_state(row: &AgentRow) -> &'static str {
    match row.live.first() {
        Some(Phase::Approval) => tr("Needs your approval"),
        Some(Phase::Question) => tr("Has a question"),
        Some(Phase::Failed) => tr("Stopped with an error"),
        Some(Phase::Working) => tr("Working now"),
        Some(Phase::Done) => tr("Finished"),
        _ => match row.detect {
            Detect::Connected => tr("Connected"),
            Detect::NeedsRepair => tr("Needs repair"),
            Detect::Found => tr("Found, not connected"),
            Detect::NotFound => tr("Not found on this PC"),
        },
    }
}
fn ago(now: i64, at: i64) -> String {
    if at <= 0 {
        tr("unknown").into()
    } else if now - at < 90 {
        tr("just now").into()
    } else {
        format!("{} {}", span(now - at), tr("ago"))
    }
}
/// The hover stat card: state, sessions, usage, last activity, model,
/// and the way to connect when it is not connected yet.
fn agent_card(st: &State, row: &AgentRow) -> String {
    let now = utc(st);
    let stat = row.stat;
    let mut lines = vec![format!("{} · {}", row.name, agent_state(row))];
    lines.push(format!("{}: {}", tr("State"), agent_state(row)));
    if let Some(detail) = st.agent_detail.get(row.id) {
        lines.push(format!("{}: {detail}", tr("Found")));
    }
    if st.limits_checked > 0 {
        lines.push(format!("{}: {}", tr("Last checked"), ago(now, st.limits_checked)));
    }
    let reporting = row.live.len();
    let on_pc = stat.and_then(|s| s.sessions);
    let sessions = match (reporting, on_pc) {
        (0, Some(n)) => plural(n, "session on this PC", "sessions on this PC", ["sesja na tym komputerze", "sesje na tym komputerze", "sesji na tym komputerze"]),
        (r, Some(n)) => format!(
            "{} · {}",
            plural(r as u64, "session reporting now", "sessions reporting now", ["sesja zgłasza się teraz", "sesje zgłaszają się teraz", "sesji zgłasza się teraz"]),
            plural(n, "on this PC", "on this PC", ["na tym komputerze", "na tym komputerze", "na tym komputerze"])
        ),
        (r, None) if r > 0 => plural(r as u64, "session reporting now", "sessions reporting now", ["sesja zgłasza się teraz", "sesje zgłaszają się teraz", "sesji zgłasza się teraz"]),
        _ => tr("none seen yet").into(),
    };
    lines.push(format!("{}: {sessions}", tr("Sessions")));
    if let Some(plan) = row.plan {
        let usage: Vec<String> = plan.windows.iter().map(|w| format!("{} {} {}", window_name(w), percent(w.current(now).used / 100.0), tr("used"))).collect();
        if !usage.is_empty() {
            lines.push(format!("{}: {}", tr("Usage"), usage.join(" · ")));
        }
    }
    if let Some(stat) = stat {
        if let Some(tokens) = stat.tokens {
            let mut line = format!("{}: {} {}", tr("Tokens"), tokens_text(tokens), tr(stat.tokens_what));
            if let Some(cost) = stat.cost_usd {
                line += &format!(" · ${cost:.2} {}", tr("this session"));
            }
            lines.push(line);
        } else if let Some(cost) = stat.cost_usd {
            lines.push(format!("{}: ${cost:.2} {}", tr("Cost"), tr("this session")));
        }
    }
    let last = stat.map_or(0, |s| s.last).max(row.plan.map_or(0, |p| p.seen));
    lines.push(format!("{}: {}", tr("Last activity"), ago(now, last)));
    let model = stat.map_or("", |s| s.model.as_str());
    lines.push(format!("{}: {}", tr("Model"), if model.is_empty() { tr("unknown") } else { model }));
    match row.detect {
        Detect::Connected => {}
        Detect::NeedsRepair => lines.push(tr("Repair it in Settings, under Coding agents").into()),
        Detect::Found if row.id == "codex" => lines.push(tr("Limits are read from its files. Hooks are read-only: Ledge never writes Codex's files").into()),
        Detect::Found => lines.push(tr("Connect it in Settings, under Coding agents").into()),
        Detect::NotFound => lines.push(tr("Install it in Settings, under Coding agents").into()),
    }
    lines.join("\n")
}
fn agent_row(ui: &mut Ui, r: Rect, row: &AgentRow) {
    let (st, c, now) = (ui.st, ui.c, utc(ui.st));
    ui.card(r);
    // A state dot: green connected/working, amber needs you or repair,
    // red failed, faint not here.
    let dot = match row.live.first() {
        Some(Phase::Approval | Phase::Question) => c.warn,
        Some(Phase::Failed) => c.bad,
        Some(Phase::Working | Phase::Done) => c.good,
        _ => match row.detect {
            Detect::Connected => c.good,
            Detect::NeedsRepair => c.warn,
            Detect::Found => c.accent,
            Detect::NotFound => c.faint,
        },
    };
    let mut q = r.inset(14.0, 10.0);
    let icon = q.cut_left(30.0).center(28.0, 28.0);
    let app = st.apps.iter().find(|a| a.name.eq_ignore_ascii_case(row.name)).or_else(|| st.apps.iter().find(|a| a.name.starts_with(row.name.split(' ').next().unwrap_or(row.name))));
    match app {
        Some(a) => ui.picture(&IconRef::App(a.id.clone()), icon),
        None => letter(ui.p, &c, row.name, icon),
    }
    ui.p.circle(icon.right() - 2.0, icon.bottom() - 2.0, 4.5, dot);
    q.cut_left(11.0);
    // The main limit, when there is one, as the row's number.
    if let Some(w) = row.plan.and_then(|p| p.main(st.cfg.ai.number, now)) {
        let shown = st.cfg.ai.shown(w.used / 100.0);
        let text = percent(shown);
        let wdt = ui.p.measure(&text, 15.0, 600) + 6.0;
        ui.right(&text, rect(q.right() - wdt, q.y + 2.0, wdt, 22.0), 15.0, 600, if w.used > 80.0 { load_color(&c, w.used / 100.0) } else { c.text });
        q.cut_right(wdt + 4.0);
    }
    ui.text(row.name, rect(q.x, q.y, q.w, 20.0), 13.5, 600, c.text);
    let mut sub = agent_state(row).to_string();
    if let Some(stat) = row.stat {
        if !stat.model.is_empty() {
            sub += &format!(" · {}", stat.model);
        } else if let Some(tokens) = stat.tokens {
            sub += &format!(" · {} {}", tokens_text(tokens), tr("tokens"));
        }
    }
    ui.text(&sub, rect(q.x, q.y + 20.0, q.w, 18.0), 12.0, 400, c.dim);
    let spot = ui.spot(r, row.name, 16.0, Act::Open(What::Settings(Page::Agents)));
    spot.detail = agent_state(row).into();
    spot.tip = Some(agent_card(st, row));
}

fn limits(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let gear = rect(a.right() - 26.0, a.y - 3.0, 30.0, 30.0);
    let what = if st.cfg.ai.count == Count::Left { tr("what is left") } else { tr("what is used") };
    let w = ui.p.measure(tr("AI limits"), 15.0, 600) + 9.0;
    ui.text(what, rect(a.x + w, a.y + 1.0, a.w - w - 30.0, 24.0), 12.5, 400, ui.c.faint);
    title(ui, &mut a, tr("AI limits"), "");
    ui.icon_button(gear, g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Ai)));
    a.cut_top(4.0);
    ui.out.body = Some((a, limits_height(st)));
}
fn plan(ui: &mut Ui, r: Rect, p: &Plan) {
    let (st, c, now) = (ui.st, ui.c, utc(ui.st));
    ui.card(r);
    let mut q = r.inset(15.0, 13.0);
    let mut h = q.cut_top(HEAD).inset(0.0, 1.0);
    h.h = 22.0;
    // The program of that service lends its icon, if it is here.
    let app = st.apps.iter().find(|a| a.name.eq_ignore_ascii_case(&p.maker)).or_else(|| st.apps.iter().find(|a| a.name.starts_with(&p.maker)));
    let icon = h.cut_left(22.0);
    match app {
        Some(a) => ui.picture(&IconRef::App(a.id.clone()), icon),
        None => letter(ui.p, &c, &p.maker, icon),
    }
    h.cut_left(9.0);
    if now - p.seen > 1800 {
        let old = format!("{} {}", tr("Last seen"), span(now - p.seen));
        let w = ui.p.measure(&old, 11.5, 400) + 4.0;
        ui.right(&old, h.cut_right(w), 11.5, 400, c.faint);
    }
    let w = ui.p.measure(&p.name, 14.0, 600).min(h.w) + 7.0;
    ui.text(&p.name, h.cut_left(w), 14.0, 600, c.text);
    if p.name != p.maker {
        ui.text(&p.maker, h, 12.0, 400, c.faint);
    }
    for w in &p.windows {
        let mut l = q.cut_top(LIMIT);
        let w = w.current(now);
        let v = w.used / 100.0;
        let shown = st.cfg.ai.shown(v);
        let mut t = l.cut_top(20.0);
        ui.right(&percent(shown), t.cut_right(42.0), 13.0, 600, if v > 0.8 { load_color(&c, v) } else { c.text });
        let left = w.resets_at - now;
        let when = match left {
            _ if w.resets_at == 0 => String::new(),
            1.. => format!("{} {}", tr("resets in"), span(left)),
            _ => tr("just reset").into(),
        };
        let long = ui.p.measure(&when, 12.0, 400) + 6.0;
        ui.right(&when, t.cut_right(long), 12.0, 400, c.faint);
        ui.text(&window_name(&w), t, 13.0, 400, c.dim);
        let bar = rect(l.x, l.y + 5.0, l.w, 7.0);
        ui.p.fill(bar, 3.5, load_track(&c, v));
        if shown > 0.0 {
            ui.p.fill(rect(bar.x, bar.y, (bar.w * shown.min(1.0)).max(7.0), 7.0), 3.5, load_color(&c, v));
        }
        // Where an even pace would be by now.
        if let Some(g) = w.gone(now) {
            let x = bar.x + bar.w * st.cfg.ai.shown(g);
            ui.p.fill(rect(x.clamp(bar.x + 1.0, bar.right() - 3.0), bar.y - 2.0, 2.0, 11.0), 1.0, c.text.alpha(0.55));
        }
    }
    if let Some(t) = trouble(p, now) {
        ui.text(&t, q.cut_top(LINE), 12.0, 400, c.warn);
    }
    if p.spare > 0 {
        ui.text(
            &plural(p.spare as u64, "reset left to use", "resets left to use", ["reset do wykorzystania", "resety do wykorzystania", "resetów do wykorzystania"]),
            q.cut_top(LINE),
            12.0,
            400,
            c.dim,
        );
    }
}

fn github(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let user = &st.cfg.feeds.github;
    title(ui, &mut a, "GitHub", user);
    if user.is_empty() || st.github.is_empty() {
        ui.empty(rect(a.x, a.y, a.w, a.h - 46.0), g::CODE, if user.is_empty() { tr("Whose contributions?") } else { tr("Nothing to show yet") }, tr("Enter a user name in settings"));
        ui.button(a.cut_bottom(36.0), None, tr("Open settings"), Kind::Normal, Act::Open(What::Settings(Page::Feeds)));
        return;
    }
    let today = st.today();
    let sum = |n: i64| st.github.iter().filter(|d| d.0 > today.add(-n) && d.0 <= today).map(|d| d.2 as u64).sum::<u64>();
    let row = a.cut_top(56.0).columns(3, 8.0);
    for (r, (l, v)) in row.into_iter().zip([(tr("Today"), sum(1)), (tr("Week"), sum(7)), (tr("Streak"), streak(st, today))]) {
        ui.card(r);
        ui.text(&v.to_string(), rect(r.x + 13.0, r.y + 7.0, r.w - 20.0, 24.0), 18.0, 600, c.text);
        ui.text(l, rect(r.x + 13.0, r.y + 31.0, r.w - 20.0, 16.0), 11.5, 400, c.dim);
    }
    a.cut_top(12.0);
    let weeks = 24;
    let first = today.week_start(st.cfg.general.week_starts_monday).add(-(weeks - 1) * 7);
    let cell = (a.w + 3.0) / weeks as f32;
    for d in &st.github {
        let n = d.0.days() - first.days();
        if n >= 0 && d.0 <= today {
            ui.p.fill(rect(a.x + (n / 7) as f32 * cell, a.y + (n % 7) as f32 * cell, cell - 3.0, cell - 3.0), 3.4, level_color(&c, d.1));
        }
    }
    let area = rect(a.x, a.y, a.w, 7.0 * cell);
    ui.spot(area, tr("Open profile"), 6.0, Act::Url(format!("https://github.com/{user}"))).glow = None;
}
fn streak(st: &State, today: Date) -> u64 {
    let n = |d: Date| st.github.iter().find(|x| x.0 == d).map_or(0, |x| x.2);
    // Today does not break the streak until it is over.
    let start = if n(today) > 0 { 0 } else { 1 };
    (start..400i64).take_while(|i| n(today.add(-i)) > 0).count() as u64
}

fn screen(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let today = st.today();
    let day = today.add(st.screen_day);
    let mut h = a.cut_top(34.0);
    a.cut_top(6.0);
    if st.screen_day < 0 {
        ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::RIGHT, tr("Next day"), Act::ScreenDay(st.screen_day + 1));
    } else {
        h.cut_right(30.0);
    }
    ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::LEFT, tr("Previous day"), Act::ScreenDay(st.screen_day - 1));
    let name = match st.screen_day {
        0 => tr("Today").to_string(),
        -1 => tr("Yesterday").to_string(),
        _ => ledge_core::i18n::long_date(day),
    };
    ui.text(tr("Screen time"), h, 15.0, 600, c.text);
    let mut t = a.cut_top(60.0);
    ui.text(&span(st.screen.total(day)), rect(t.x, t.y, t.w, 34.0), 28.0, 600, c.text);
    ui.text(&name, rect(t.x, t.y + 35.0, t.w, 18.0), 12.5, 400, c.dim);
    t = a.cut_top(118.0);
    a.cut_top(8.0);
    let first = day.week_start(st.cfg.general.week_starts_monday);
    let week: Vec<_> = (0..7).map(|i| first.add(i)).collect();
    let max = week.iter().map(|d| st.screen.total(*d)).max().unwrap_or(0).max(3600) as f32;
    for (d, r) in week.into_iter().zip(t.columns(7, 8.0)) {
        let v = st.screen.total(d) as f32 / max;
        let bar = rect(r.x + 4.0, r.y, r.w - 8.0, r.h - 24.0);
        ui.p.fill(bar, 8.0, c.card);
        let q = rect(bar.x, bar.bottom() - (bar.h * v).max(if v > 0.0 { 8.0 } else { 0.0 }), bar.w, (bar.h * v).max(8.0));
        if v > 0.0 {
            ui.p.fill(q, 8.0, if d == day { c.accent } else { c.accent.alpha(0.38) });
        }
        ui.center(
            weekday_short(d.weekday()).trim_end_matches('.'),
            rect(r.x - 4.0, r.bottom() - 19.0, r.w + 8.0, 16.0),
            11.0,
            if d == day { 600 } else { 400 },
            if d == day { c.text } else { c.faint },
        );
        if d <= today {
            ui.spot(r, &format!("{}: {}", weekday(d.weekday()), span(st.screen.total(d))), 9.0, Act::ScreenDay(d.days() - today.days())).role = Role::Radio(d == day);
        }
    }
    let top = st.screen.top(day, 6);
    if top.is_empty() {
        ui.text(tr("Nothing recorded that day"), a.cut_top(38.0), 13.0, 400, c.faint);
    }
    for (id, s) in top {
        let mut r = a.cut_top(38.0);
        ui.picture(&IconRef::App(id.clone()), r.cut_left(26.0).center(24.0, 24.0));
        r.cut_left(10.0);
        ui.right(&span(s), r.cut_right(74.0), 12.5, 600, c.text);
        ui.text(&st.app_name(&id), r, 13.0, 400, c.text);
    }
}

/// All windows of one app, as live pictures, grouped by browser
/// profile when that is switched on, or as a compact list of rows
/// when there are more windows than the compact limit allows. A card
/// can be dragged sideways into a new place among its siblings; the
/// others shift to the places they would take, and the slot it would
/// land in is marked.
fn app_windows(ui: &mut Ui, id: &str) {
    let (st, c) = (ui.st, ui.c);
    let plan = preview_plan(st, id);
    let list: Vec<&Win> = plan.order.iter().filter_map(|h| st.wins.iter().find(|w| w.hwnd == *h)).collect();
    // One header over each profile group, when there is more than
    // one profile to tell apart.
    let mut stood = 0;
    for (head, (profile, count)) in plan.layout.headers.iter().zip(&plan.groups) {
        let mut h = *head;
        let group_windows = list.get(stood..stood + count).unwrap_or(&[]);
        stood += count;
        let name = match profile {
            Some(p) => {
                let pic = h.cut_left(22.0).center(20.0, 20.0);
                match p.picture.as_ref().and_then(|f| st.icon(f)) {
                    Some(b) => ui.p.image(&b, pic, 10.0, 1.0),
                    None => {
                        ui.p.fill(pic, 10.0, c.accent.alpha(0.35));
                        let initial: String = p.name.chars().take(1).collect();
                        ui.center(&initial, pic, 11.0, 700, c.text);
                    }
                }
                h.cut_left(8.0);
                p.name.clone()
            }
            // Windows whose profile could not be known still say
            // whose they are when they are all one browser's.
            None => {
                let mut browsers = group_windows.iter().filter_map(|w| ledge_core::tasks::browser_name(&w.exe));
                match browsers.next() {
                    Some(first) if browsers.all(|b| b == first) => first.into(),
                    _ => tr("Other windows").into(),
                }
            }
        };
        let label = format!("{name} · {}", plural(*count as u64, "window", "windows", ["okno", "okna", "okien"]));
        ui.text(&label, h, 13.0, 600, c.dim);
    }
    if plan.compact {
        let drag = st.preview_drag.as_ref().filter(|d| d.group == id);
        let order: Vec<usize> = (0..list.len()).filter(|n| drag.is_none_or(|d| list[*n].hwnd != d.hwnd)).chain((0..list.len()).filter(|n| drag.is_some_and(|d| list[*n].hwnd == d.hwnd))).collect();
        for n in order {
            let slot = plan.layout.slots[n];
            let r = match drag.filter(|d| d.hwnd == list[n].hwnd) {
                Some(d) => rect(slot.x, d.y, slot.w, slot.h),
                None => slot,
            };
            compact_row(ui, list[n], r);
        }
        return;
    }
    let drag = st.preview_drag.as_ref().filter(|d| d.group == id);
    // The held card is drawn last, over the ones it passes.
    let order: Vec<usize> = (0..list.len()).filter(|n| drag.is_none_or(|d| list[*n].hwnd != d.hwnd)).chain((0..list.len()).filter(|n| drag.is_some_and(|d| list[*n].hwnd == d.hwnd))).collect();
    for n in order {
        let w = list[n];
        let slot = plan.layout.slots[n];
        let held = drag.filter(|d| d.hwnd == w.hwnd);
        if held.is_some() {
            // Where it lands if let go now.
            ui.p.fill(slot, 15.0, c.accent.alpha(0.10));
            ui.p.stroke(slot, 15.0, 1.5, c.accent.alpha(0.65));
        }
        let r = match held {
            Some(d) => rect(d.x, d.y, slot.w, slot.h),
            None => slot,
        };
        let on = w.hwnd == st.active;
        // Every card has its own ground and edge, so four windows of one app read as four
        // things; the one in front is ringed in the accent colour and says so.
        ui.p.fill(r, 15.0, if on { c.accent.alpha(0.16) } else { c.card.alpha(0.55) });
        ui.p.stroke(r, 15.0, if on { 2.0 } else { 1.0 }, if on { c.accent } else { c.line });
        let spoken = match &w.profile {
            Some(p) if st.cfg.windows.profile_badge => format!("{}, {} {}", w.title, p.name, tr("profile")),
            _ => w.title.clone(),
        };
        let spot = ui.spot(r, &spoken, 15.0, Act::Window(w.hwnd));
        spot.role = Role::Radio(on);
        if list.len() > 1 {
            spot.detail = tr("Drag to reorder").into();
        }
        preview(ui, w, r, true);
        if on {
            let label = tr("In front");
            let wdt = ui.p.measure(label, 10.5, 600) + 16.0;
            let pill = rect(r.x + 10.0, r.bottom() - 28.0, wdt, 18.0);
            ui.p.fill(pill, 9.0, c.accent);
            ui.center(label, pill, 10.5, 600, c.on_accent);
        }
    }
}

/// The chip at the right end of a card's or row's header: the
/// window's profile (picture and name) when it is known and the
/// badge is on, else the browser's name as a tag for a browser
/// window, else nothing. Returns the width taken.
fn profile_or_browser_tag(ui: &mut Ui, mut h: Rect, w: &Win) -> f32 {
    // The chip or tag keeps a minimum of title beside it: on a small
    // card a long profile name ellipsises inside its pill instead of
    // covering the icon or leaving the title no room at all. The close
    // button was already cut from `h`, so neither can slide under it.
    let avail = (h.w - 56.0).max(0.0);
    if let Some(profile) = &w.profile {
        if ui.st.cfg.windows.profile_badge {
            return ui.profile_chip(rect(h.right() - avail, h.y, avail, h.h), profile);
        }
    }
    match ledge_core::tasks::browser_name(&w.exe) {
        Some(browser) if avail > 0.0 => {
            let tag_w = (ui.p.measure(browser, 10.5, 600) + 14.0).min(avail);
            let tag = h.cut_right(tag_w).center(tag_w, 18.0);
            ui.p.fill(tag, 9.0, ui.c.card);
            ui.center(browser, tag, 10.5, 600, ui.c.dim);
            tag_w
        }
        _ => 0.0,
    }
}

/// One window as a compact row: icon, name, profile, close. The same
/// click, middle click and close button as a card, without the
/// picture, for when there are too many windows for cards.
fn compact_row(ui: &mut Ui, w: &Win, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let on = w.hwnd == st.active;
    ui.p.fill(r, 12.0, if on { c.accent.alpha(0.16) } else { c.card.alpha(0.55) });
    ui.p.stroke(r, 12.0, if on { 2.0 } else { 1.0 }, if on { c.accent } else { c.line });
    let spoken = match &w.profile {
        Some(p) if st.cfg.windows.profile_badge => format!("{}, {} {}", w.title, p.name, tr("profile")),
        _ => w.title.clone(),
    };
    let spot = ui.spot(r, &spoken, 12.0, Act::Window(w.hwnd));
    spot.role = Role::Radio(on);
    let owner = st.owner.get(&w.hwnd).cloned();
    let app = owner.as_ref().map(|id| st.app_name(id)).unwrap_or_default();
    let mut h = r.inset(12.0, 0.0);
    if st.cfg.windows.close_button {
        let x = h.cut_right(26.0);
        ui.icon_button(x.center(24.0, 24.0), g::CLOSE, &format!("{} {}", tr("Close"), w.title), Act::CloseWindow(w.hwnd));
    }
    if let Some(id) = &owner {
        ui.picture(&IconRef::App(id.clone()), h.cut_left(26.0).center(22.0, 22.0));
        h.cut_left(9.0);
    }
    let used = profile_or_browser_tag(ui, h, w);
    if used > 0.0 {
        h.cut_right(used + 6.0);
    }
    let mut label = ledge_core::tasks::window_label(&w.title, &app).to_string();
    if w.minimized {
        label = format!("{label} · {}", tr("Minimised"));
    }
    if on {
        label = format!("{label} · {}", tr("In front"));
    }
    ui.text(&label, h, 13.0, 600, c.text);
}
/// The name of a window and what it looks like now. `closes`: with a
/// button for that, unless the Windows & previews page switched the
/// close button off.
fn preview(ui: &mut Ui, w: &Win, r: Rect, closes: bool) {
    let owner = ui.st.owner.get(&w.hwnd).cloned();
    let app = owner.as_ref().map(|id| ui.st.app_name(id)).unwrap_or_default();
    let mut h = rect(r.x + 10.0, r.y + 5.0, r.w - 16.0, 28.0);
    let x = h.cut_right(26.0);
    if closes && ui.st.cfg.windows.close_button {
        ui.icon_button(x.center(24.0, 24.0), g::CLOSE, &format!("{} {}", tr("Close"), w.title), Act::CloseWindow(w.hwnd));
    }
    // Whose window it is, then what makes this one different from its siblings: the app's
    // own name is left off the end of the title, where every card would repeat it.
    if let Some(id) = &owner {
        ui.picture(&IconRef::App(id.clone()), h.cut_left(22.0).center(19.0, 19.0));
        h.cut_left(7.0);
    }
    // The profile this window belongs to, picture and name, when the
    // badge is on; when it cannot be known honestly, or the badge is
    // off, just the browser's name. Every browser card says one or
    // the other, never neither and never a guessed name.
    let used = profile_or_browser_tag(ui, h, w);
    if used > 0.0 {
        h.cut_right(used + 6.0);
    }
    ui.text(ledge_core::tasks::window_label(&w.title, &app), h, 13.0, 600, ui.c.text);
    // A labelled card leaves a row under its picture for its label: the live picture
    // is drawn over everything painted, so a label on top of it would never be seen.
    // The "In front" pill in that row is drawn by the caller; the "Minimised" one
    // is drawn here, in the same place and shape.
    let label = ledge_core::preview::label(w.minimized, w.hwnd == ui.st.active, closes);
    let room = if label == ledge_core::preview::Label::None { 0.0 } else { 24.0 };
    let shot = rect(r.x + 8.0, r.y + 36.0, r.w - 16.0, r.h - 44.0 - room);
    ui.p.fill(shot, 9.0, ui.c.card);
    // Every window gets its picture, minimised ones too: DWM shows a
    // minimised window's last frame, so the card is current at once
    // instead of an icon standing in for a picture that never loads.
    ui.out.thumbs.push((w.hwnd, shot));
    if label == ledge_core::preview::Label::Minimised {
        let text = tr("Minimised");
        let wdt = ui.p.measure(text, 10.5, 600) + 16.0;
        let pill = rect(r.x + 10.0, r.bottom() - 28.0, wdt, 18.0);
        ui.p.fill(pill, 9.0, ui.c.card);
        ui.center(text, pill, 10.5, 600, ui.c.dim);
    }
}

pub fn body(ui: &mut Ui, w: &What) {
    let st = ui.st;
    let mut a = ui.p.area();
    if *w == What::Widget(Island::Ai) {
        // The connected agents first, each with its hover stat card;
        // the plan cards with the limit bars follow.
        let mut head = a.cut_top(AGENT_HEAD);
        let refresh = head.cut_right(92.0).center(88.0, 24.0);
        ui.button(refresh, None, tr("Refresh"), Kind::Normal, Act::LimitsRefresh);
        ui.text(tr("Connected agents"), head.inset(2.0, 4.0), 12.5, 600, ui.c.dim);
        for row in agent_rows(st) {
            let r = a.cut_top(AGENT_ROW);
            agent_row(ui, rect(r.x, r.y, r.w, r.h - 8.0), &row);
        }
        if st.limits_checked > 0 {
            let r = a.cut_top(22.0);
            ui.text(&format!("{} {}", tr("Last checked"), ago(utc(st), st.limits_checked)), r.inset(2.0, 2.0), 11.5, 400, ui.c.faint);
        } else {
            a.cut_top(22.0);
        }
        a.cut_top(2.0);
        let all: Vec<_> = plans(st).cloned().collect();
        if all.is_empty() {
            // No numbers yet: say where they come from and take the
            // user to the connect rows, instead of an empty panel.
            let mut guide = a.cut_top(104.0);
            ui.card(guide);
            guide = guide.inset(15.0, 12.0);
            ui.text(tr("No numbers yet"), guide.cut_top(20.0), 13.5, 600, ui.c.text);
            ui.para(tr("Connect Claude Code or OpenCode, or let Ledge read Codex's files, and the limits show here."), guide.cut_top(34.0), 12.5, ui.c.dim);
            ui.button(guide.cut_top(32.0), None, tr("Connect agents"), Kind::Normal, Act::Open(What::Settings(Page::Agents)));
            return;
        }
        for p in &all {
            let r = a.cut_top(plan_height(p, utc(st)));
            plan(ui, rect(r.x, r.y, r.w, r.h - 10.0), p);
        }
        return;
    }
    if *w != What::Widget(Island::Wallpaper) {
        return;
    }
    for row in st.wallpapers.chunks(3) {
        for (p, r) in row.iter().zip(a.cut_top(88.0).columns(3, 8.0)) {
            let r = rect(r.x, r.y, r.w, r.h - 8.0);
            match st.icon(&format!("wall:{p}")) {
                Some(b) => ui.p.image(&b, r, 12.0, 1.0),
                None => ui.p.fill(r, 12.0, ui.c.card),
            }
            let name = ledge_platform::util::file_stem(p);
            ui.spot(r, &name, 12.0, Act::Wallpaper(p.clone()));
        }
    }
}
