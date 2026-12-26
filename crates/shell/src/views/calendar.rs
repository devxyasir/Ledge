//! The calendar card the clock island opens (design 4.8): month with today
//! marked, events, timer and focus, stopwatch, world clock, notifications.
use super::home;
use crate::state::*;
use crate::ui::*;
use ledge_core::clock::{city_time, parse_cities, stopwatch, MAX_SHOWN};
use ledge_core::date::minutes;
use ledge_core::i18n::{capital, long_date, tr, weekday_short};
use ledge_core::rect;

const W: f32 = 456.0;
const PAD: f32 = 18.0;

fn world_rows(st: &State) -> usize {
    // At most two extra time zones on the card, however many parse.
    parse_cities(&st.cfg.clock.world).len().min(MAX_SHOWN)
}
fn notes_height(st: &State) -> f32 {
    if st.cfg.clock.notifications && st.cfg.home.notifications {
        34.0
    } else {
        0.0
    }
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let mut y = PAD + 56.0 + 12.0;
    y += 34.0 + 22.0 + home::weeks(st) as f32 * 40.0 + 8.0 + home::agenda_height(st) + 8.0 + 40.0;
    y += 10.0 + 52.0; // timer and focus
    if st.cfg.clock.stopwatch {
        y += 10.0 + 52.0 + if st.stopwatch.laps.is_empty() { 0.0 } else { 24.0 };
    }
    let n = world_rows(st);
    if n > 0 {
        y += 10.0 + 26.0 + n as f32 * 34.0;
    }
    y += notes_height(st) + PAD;
    (W, y.min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(56.0);
    a.cut_top(12.0);
    let set = head.cut_right(36.0);
    ui.icon_button(set.center(34.0, 34.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General)));
    let time = st.clock(minutes(st.now));
    let w = ui.p.measure(&time, 34.0, 600) + 6.0;
    ui.right(&time, head.cut_right(w), 34.0, 600, c.text);
    head.cut_right(10.0);
    ui.text(&capital(&long_date(st.today())), rect(head.x, head.y + 4.0, head.w, 24.0), 17.0, 600, c.text);
    let sub = if st.cfg.feeds.calendars.is_empty() { tr("No calendar connected yet").to_string() } else { format!("{} {}", st.agenda(st.today()).len(), tr("events today")) };
    ui.text(&sub, rect(head.x, head.y + 30.0, head.w, 18.0), 12.5, 400, c.dim);

    // Month view (today marked), events from ICS and own entries, add field.
    let cal_h = 34.0 + 22.0 + home::weeks(st) as f32 * 40.0 + 8.0 + home::agenda_height(st) + 8.0 + 40.0;
    home::calendar(ui, a.cut_top(cal_h));
    a.cut_top(10.0);
    // Timer presets, custom timer and the focus session.
    home::timer(ui, a.cut_top(52.0));
    if st.cfg.clock.stopwatch {
        a.cut_top(10.0);
        stopwatch_row(ui, a.cut_top(52.0));
        if !st.stopwatch.laps.is_empty() {
            let laps: Vec<String> = st.stopwatch.laps.iter().enumerate().map(|(i, l)| format!("{} {}", i + 1, stopwatch(l.as_millis()))).collect();
            ui.text(&format!("{}: {}", tr("Laps"), laps.join("   ")), a.cut_top(24.0).inset(6.0, 4.0), 12.0, 400, c.dim);
        }
    }
    let cities: Vec<_> = parse_cities(&st.cfg.clock.world).into_iter().take(MAX_SHOWN).collect();
    if !cities.is_empty() {
        a.cut_top(10.0);
        ui.text(tr("World clock"), a.cut_top(26.0).inset(6.0, 0.0), 13.0, 600, c.dim);
        let utc = ledge_platform::util::now();
        for city in &cities {
            let mut r = a.cut_top(34.0).inset(0.0, 2.0);
            ui.p.fill(r, 11.0, c.card);
            r = r.inset(12.0, 0.0);
            let (date, time) = city_time(utc, city, st.h24());
            let day = if date == st.today() { String::new() } else { format!("{} {}", weekday_short(date.weekday()), date.d) };
            ui.right(&time, r.cut_right(110.0), 14.0, 600, c.text);
            if !day.is_empty() {
                ui.right(&day, r.cut_right(70.0), 12.0, 400, c.faint);
            }
            ui.text(&city.name, r, 13.5, 400, c.text);
        }
    }
    if notes_height(st) > 0.0 {
        a.cut_top(6.0);
        let mut r = a.cut_top(28.0).inset(6.0, 0.0);
        ui.p.icon(g::BELL, r.cut_left(22.0), 14.0, c.dim);
        let text = if st.notes_denied {
            tr("Windows is not sharing notifications").to_string()
        } else if st.unread() == 0 {
            tr("No notifications").to_string()
        } else {
            format!("{} {}", st.unread(), tr("notifications waiting"))
        };
        ui.text(&text, r, 12.5, 400, c.dim);
        ui.spot(rect(a.x, r.y, a.w, 28.0), tr("Notifications"), 10.0, Act::Open(What::Home));
    }
}

fn stopwatch_row(ui: &mut Ui, r: ledge_core::Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.card(r);
    let mut a = r.inset(10.0, 9.0);
    let sw = &st.stopwatch;
    ui.text(&stopwatch(sw.elapsed().as_millis()), a.cut_left(110.0), 20.0, 600, c.text);
    if sw.elapsed().as_millis() > 0 {
        ui.icon_button(a.cut_right(34.0), g::CLOSE, tr("Reset stopwatch"), Act::StopwatchReset);
        a.cut_right(4.0);
    }
    if sw.running() {
        ui.button(a.cut_right(64.0), None, tr("Lap"), Kind::Normal, Act::StopwatchLap);
        a.cut_right(6.0);
    }
    let (gl, l) = if sw.running() { (g::PAUSE, tr("Pause stopwatch")) } else { (g::PLAY, tr("Start stopwatch")) };
    ui.icon_button(a.cut_right(34.0), gl, l, Act::StopwatchToggle);
    ui.text(tr("Stopwatch"), a, 12.5, 400, c.dim);
}
