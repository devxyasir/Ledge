//! Settings. Each page is a list of rows; every change applies at once.
use super::bar::{doing, limit, utc};
use super::welcome::mark;
use crate::state::*;
use crate::ui::*;
use ledge_core::config::*;
use ledge_core::date::minutes;
use ledge_core::i18n::{plural, tr};
use ledge_core::release::Version;
use ledge_core::usage::seats;
use ledge_core::{rect, Rect};
use std::rc::Rc;

pub const W: f32 = 880.0;
pub const H: f32 = 620.0;
const NAV: f32 = 216.0;
const ROW_PAD: f32 = 16.0;
const ROW_RADIUS: f32 = 14.0;

fn page(p: Page) -> (char, &'static str) {
    match p {
        Page::General => (g::SETTINGS, tr("General")),
        Page::Look => (g::BRUSH, tr("Appearance")),
        Page::Bar => (g::APPS, tr("Bar")),
        Page::Home => (g::HOME, tr("Home panel")),
        Page::Search => (g::SEARCH, tr("Start and search")),
        Page::Alerts => (g::BELL, tr("Notifications")),
        Page::Keys => (g::KEYBOARD, tr("Shortcuts")),
        Page::Ai => (g::BOLT, tr("AI agent")),
        Page::Feeds => (g::GLOBE, tr("Weather and accounts")),
        Page::Privacy => (g::SHIELD, tr("Privacy")),
        Page::About => (g::INFO, tr("About")),
    }
}

/// The page a settings-search catalogue key belongs to.
pub fn page_of(key: &str) -> Page {
    match key {
        "look" => Page::Look,
        "bar" => Page::Bar,
        "home" => Page::Home,
        "search" => Page::Search,
        "alerts" => Page::Alerts,
        "keys" => Page::Keys,
        "ai" => Page::Ai,
        "feeds" => Page::Feeds,
        "privacy" => Page::Privacy,
        "about" => Page::About,
        _ => Page::General,
    }
}

/// The navigation, grouped. Every page is in exactly one group.
const GROUPS: &[(&str, &[Page])] = &[
    ("Bar and look", &[Page::Look, Page::Bar, Page::Home]),
    ("Apps and alerts", &[Page::Search, Page::Alerts, Page::Keys]),
    ("Assistant", &[Page::Ai]),
    ("System", &[Page::General, Page::Feeds, Page::Privacy, Page::About]),
];

pub fn draw(ui: &mut Ui, p: Page) {
    let c = ui.c;
    let mut a = ui.p.area();
    let mut nav = a.cut_left(NAV).inset(12.0, 14.0);
    let mut top = nav.cut_top(46.0);
    top.cut_left(8.0);
    mark(ui, top.cut_left(22.0).center(20.0, 20.0));
    top.cut_left(10.0);
    ui.text(ledge_core::APP, top, 15.0, 600, c.text);
    // Search: typing filters the catalogue; a result jumps to its page.
    let query = ui.st.draft(Field::SettingsSearch).trim().to_string();
    ui.field(nav.cut_top(38.0), Field::SettingsSearch, tr("Search settings"), Some(g::SEARCH), 13.0);
    nav.cut_top(10.0);
    if query.is_empty() {
        for (heading, pages) in GROUPS {
            let h = nav.cut_top(22.0);
            ui.text(tr(heading), h.inset(11.0, 0.0), 11.0, 600, c.faint);
            for x in pages.iter().copied() {
                let r = nav.cut_top(34.0).inset(0.0, 1.0);
                let on = x == p;
                let (gl, name) = page(x);
                if on {
                    ui.out.ring = Some((r, 12.0));
                }
                ui.spot(r, name, 12.0, Act::Open(What::Settings(x))).role = Role::Radio(on);
                let mut q = r.inset(11.0, 0.0);
                ui.p.icon(gl, q.cut_left(18.0), 15.0, if on { c.accent } else { c.dim });
                q.cut_left(11.0);
                ui.text(name, q, 13.0, if on { 600 } else { 400 }, c.text);
                if x == Page::About && ui.st.update.newer().is_some() {
                    ui.p.circle(r.right() - 14.0, r.cy(), 3.5, c.accent);
                }
            }
            nav.cut_top(4.0);
        }
    } else {
        let hits = ledge_core::settings_search::search(&query);
        if hits.is_empty() {
            let r = nav.cut_top(44.0);
            ui.para(tr("No setting matches that"), r.inset(11.0, 0.0), 12.5, c.dim);
        }
        for hit in hits.iter().take(9) {
            let target = page_of(hit.page);
            let r = nav.cut_top(46.0).inset(0.0, 1.5);
            let label = tr(hit.label);
            let spot = ui.spot(r, label, 12.0, Act::Open(What::Settings(target)));
            spot.detail = page(target).1.into();
            if target == p {
                ui.out.ring = Some((r, 12.0));
            }
            ui.text(label, rect(r.x + 11.0, r.y + 5.0, r.w - 22.0, 19.0), 13.0, 600, c.text);
            ui.text(page(target).1, rect(r.x + 11.0, r.y + 24.0, r.w - 22.0, 16.0), 11.5, 400, c.faint);
        }
    }
    ui.p.fill(rect(a.x, a.y + 16.0, 1.0, a.h - 32.0), 0.0, c.line);
    let mut a = a.inset(26.0, 16.0);
    let mut head = a.cut_top(42.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    ui.text(page(p).1, head, 20.0, 600, c.text);
    a.cut_top(8.0);
    // Measure the page by laying it out without painting.
    let h = {
        let mut l = List { ui, a: rect(0.0, 0.0, a.w, 1e5), dry: true };
        rows(&mut l, p);
        1e5 - l.a.h
    };
    ui.out.body = Some((a, h + 12.0));
}

pub fn body(ui: &mut Ui, p: Page) {
    let a = ui.p.area();
    rows(&mut List { ui, a, dry: false }, p);
}

struct List<'u, 'a, 'p> {
    ui: &'u mut Ui<'a, 'p>,
    a: Rect,
    dry: bool,
}

type Pick<'x> = (&'x str, bool, Change);

impl List<'_, '_, '_> {
    fn section(&mut self, s: &str) {
        self.a.cut_top(8.0);
        let r = self.a.cut_top(28.0);
        if !self.dry {
            self.ui.text(s, r.inset(4.0, 0.0), 12.5, 600, self.ui.c.dim);
        }
    }
    /// Inline controls use the padded content area. A switch uses the entire card.
    fn row(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        self.card(title, sub, ctl).map(|r| r.inset(ROW_PAD, 0.0))
    }
    fn card(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        let r = self.a.cut_top(if sub.is_empty() { 50.0 } else { 62.0 }).inset(0.0, 3.0);
        if self.dry {
            return None;
        }
        let c = self.ui.c;
        self.ui.p.fill(r, ROW_RADIUS, c.card);
        let q = r.inset(ROW_PAD, 0.0);
        let w = q.w - ctl - 14.0;
        if sub.is_empty() {
            self.ui.text(title, rect(q.x, q.y, w, q.h), 13.5, 400, c.text);
        } else {
            self.ui.text(title, rect(q.x, q.y + 9.0, w, 20.0), 13.5, 400, c.text);
            self.ui.text(sub, rect(q.x, q.y + 29.0, w, 18.0), 12.0, 400, c.faint);
        }
        Some(r)
    }
    /// A small developer card: who made Ledge, and where to find him.
    /// Small on purpose: a mark, a name, a line, three small buttons.
    fn developer_card(&mut self) {
        let r = self.a.cut_top(92.0).inset(0.0, 3.0);
        if self.dry {
            return;
        }
        let c = self.ui.c;
        let ui = &mut *self.ui;
        ui.p.fill(r, ROW_RADIUS, c.card);
        let orb = rect(r.x + 16.0, r.y + 16.0, 44.0, 44.0);
        ui.p.fill(orb, 22.0, c.accent);
        ui.center("Y", orb, 19.0, 600, c.on_accent);
        ui.text("Yasir · devxyasir", rect(r.x + 72.0, r.y + 14.0, r.w - 88.0, 22.0), 14.5, 600, c.text);
        ui.text(tr("AI Engineer | AI Security Researcher"), rect(r.x + 72.0, r.y + 37.0, r.w - 88.0, 18.0), 12.0, 400, c.dim);
        let mut x = r.x + 72.0;
        for (label, url) in [("GitHub", "https://github.com/devxyasir"), (tr("Portfolio"), "https://devxyasir.com"), (tr("Contact"), "https://devxyasir.com")] {
            let w = ui.p.measure(label, 12.5, 600) + 26.0;
            ui.button(rect(x, r.y + 60.0, w, 26.0), None, label, Kind::Normal, Act::Url(url.into()));
            x += w + 8.0;
        }
    }

    /// Live preview: a miniature of the bar as the current settings make it.
    /// Theme and accent come from the palette, so they are already live;
    /// edge, size, glass, tint, islands and the desktop corner read cfg.
    fn preview(&mut self) {
        let r = self.a.cut_top(118.0).inset(0.0, 3.0);
        if self.dry {
            return;
        }
        let cfg = &self.ui.st.cfg;
        let c = self.ui.c;
        let ui = &mut *self.ui;
        ui.p.fill(r, ROW_RADIUS, c.card);
        ui.text(tr("Preview"), rect(r.x + ROW_PAD, r.y + 10.0, r.w - 2.0 * ROW_PAD, 18.0), 12.5, 600, c.dim);
        ui.text(tr("This is your bar with the settings above, updating as you change them"), rect(r.x + ROW_PAD, r.y + 28.0, r.w - 2.0 * ROW_PAD, 16.0), 11.5, 400, c.faint);
        // The little screen the bar sits on.
        let screen = rect(r.x + ROW_PAD, r.y + 50.0, r.w - 2.0 * ROW_PAD, 56.0);
        ui.p.fill_gradient(screen, 10.0, &[(0.0, c.accent.alpha(0.35)), (1.0, c.solid)], true);
        let glass = match cfg.look.glass {
            Glass::Solid => c.solid,
            Glass::Wallpaper => c.tint.0.alpha((cfg.look.tint + 0.25).min(0.97)),
            Glass::Live => c.tint.0.alpha(cfg.look.tint),
        };
        let h = 30.0 * cfg.general.size.factor();
        let y = if cfg.bar.edge == Edge::Bottom { screen.bottom() - h - 6.0 } else { screen.y + 6.0 };
        // Islands in their real order; fixed ones are always there.
        let mut islands: Vec<Island> = cfg.bar.order.clone();
        for fixed in [Island::Pill, Island::Apps, Island::Status] {
            if !islands.contains(&fixed) {
                islands.push(fixed);
            }
        }
        let width = |i: Island| match i {
            Island::Apps => 150.0,
            Island::Status => 110.0,
            Island::Pill => 84.0,
            _ => 52.0,
        };
        let total: f32 = islands.iter().map(|i| width(*i) + 8.0).sum::<f32>() - 8.0;
        let mut x = screen.cx() - total.min(screen.w - 24.0) / 2.0;
        for i in islands {
            let w = width(i);
            if x + w > screen.right() - 10.0 {
                break;
            }
            let isl = rect(x, y, w, h);
            ui.p.fill(isl, h / 2.0, glass);
            ui.p.stroke(isl, h / 2.0, 1.0, c.rim);
            match i {
                Island::Pill => {
                    ui.p.circle(isl.x + 16.0, isl.cy(), 6.0, c.accent);
                    ui.text("9:41", rect(isl.x + 28.0, isl.y, isl.w - 32.0, isl.h), 11.0, 600, c.text);
                }
                Island::Apps => {
                    for n in 0..5 {
                        let d = if cfg.bar.magnify && n == 2 { 9.0 } else { 7.0 };
                        let col = if n == 2 { c.accent } else { c.dim };
                        ui.p.circle(isl.x + 22.0 + n as f32 * 27.0, isl.cy(), d, col);
                    }
                }
                Island::Status => {
                    ui.text("Wi-Fi  90%", rect(isl.x + 10.0, isl.y, isl.w - 16.0, isl.h), 10.5, 400, c.text);
                }
                Island::Ai => {
                    ui.p.circle(isl.cx(), isl.cy(), 7.0, c.accent);
                }
                _ => {
                    ui.p.circle(isl.cx(), isl.cy(), 5.0, c.dim);
                }
            }
            x += w + 8.0;
        }
        if cfg.bar.show_desktop {
            let line = rect(screen.right() - 4.0, y + 3.0, 2.5, h - 6.0);
            ui.p.fill(line, 1.0, c.text.alpha(0.7));
        }
    }

    fn toggle(&mut self, title: &str, sub: &str, on: bool, f: fn(&mut Config)) {
        self.switch(title, sub, on, Act::Set(Rc::new(f)));
    }
    fn switch(&mut self, title: &str, sub: &str, on: bool, act: Act) {
        if let Some(r) = self.card(title, sub, 44.0) {
            self.ui.toggle(r, ROW_PAD, ROW_RADIUS, on, title, act);
        }
    }
    fn pick(&mut self, title: &str, sub: &str, items: &[Pick]) {
        let w = items.iter().map(|i| self.ui.p.measure(i.0, 12.5, 600)).fold(0.0, f32::max) + 26.0;
        let w = (w * items.len() as f32).min((self.a.w - 2.0 * ROW_PAD) * 0.62);
        let Some(q) = self.row(title, sub, w) else { return };
        let r = rect(q.right() - w, q.cy() - 17.0, w, 34.0);
        let v: Vec<_> = items.iter().map(|(l, on, f)| (l.to_string(), *on, Act::Set(f.clone()))).collect();
        let from = self.ui.out.spots.len();
        self.ui.segments(r, &v);
        // Whoever cannot see the row hears which one it is.
        self.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = title.into());
    }
    fn button(&mut self, title: &str, sub: &str, label: &str, act: Act) {
        let w = self.ui.p.measure(label, 13.0, 600) + 32.0;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.button(rect(q.right() - w, q.cy() - 16.0, w, 32.0), None, label, Kind::Normal, act).detail =
                [title, sub].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
        }
    }
    fn field(&mut self, title: &str, sub: &str, f: Field, hint: &str) {
        let w = (self.a.w - 2.0 * ROW_PAD) * 0.36;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.field(rect(q.right() - w, q.cy() - 17.0, w, 34.0), f, hint, None, 13.0);
            if let Some(s) = self.ui.out.spots.last_mut() {
                s.detail = title.into();
            }
        }
    }
    fn note(&mut self, s: &str) {
        let w = self.a.w - 8.0;
        let h = self.ui.p.shared().measure(s, 12.5, 400, Some(w)).1;
        let r = self.a.cut_top(h + 12.0);
        if !self.dry {
            self.ui.para(s, rect(r.x + 4.0, r.y + 4.0, w, h), 12.5, self.ui.c.dim);
        }
    }
}

macro_rules! picks {
    ($cur:expr, $a:ident . $b:ident; $($label:expr => $val:expr),+ $(,)?) => {
        &[$(($label, $cur == $val, Rc::new(|c: &mut Config| c.$a.$b = $val) as Change)),+]
    };
}

pub fn island_name(i: Island) -> &'static str {
    match i {
        Island::Status => tr("Clock and status"),
        Island::Pill => tr("Pill"),
        Island::Apps => tr("Apps"),
        Island::Memory => tr("Memory"),
        Island::Cpu => tr("Processor"),
        Island::Disk => tr("Disks"),
        Island::Network => tr("Network"),
        Island::Ai => tr("AI limits"),
        Island::Github => "GitHub",
        Island::ScreenTime => tr("Screen time"),
        Island::Wallpaper => tr("Wallpaper"),
    }
}

fn rows(l: &mut List, p: Page) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    match p {
        Page::General => {
            l.section(tr("Basics"));
            l.pick(tr("Language"), "", picks!(cfg.general.language, general.language; tr("Automatic") => Lang::Auto, "English" => Lang::En, "Polski" => Lang::Pl));
            l.field(tr("What to call you"), "", Field::Name, st.user.split(' ').next().unwrap_or(""));
            l.pick(tr("Size"), "", picks!(cfg.general.size, general.size; tr("Small") => Size::Small, tr("Normal") => Size::Normal, tr("Large") => Size::Large, tr("Larger") => Size::Larger));
            l.pick(tr("Clock"), "", picks!(cfg.general.clock, general.clock; tr("Automatic") => Clock::Auto, "24 h" => Clock::H24, "12 h" => Clock::H12));
            l.toggle(tr("Week starts on Monday"), "", cfg.general.week_starts_monday, |c| c.general.week_starts_monday ^= true);
            l.section(tr("Clock island"));
            l.toggle(tr("Show the date"), tr("Beside the time on the bar"), cfg.clock.show_date, |c| c.clock.show_date ^= true);
            l.toggle(tr("Show seconds"), "", cfg.clock.show_seconds, |c| c.clock.show_seconds ^= true);
            l.field(tr("World clock cities"), tr("Comma separated, like Dubai, London, New York. Add an offset for other places: Home|UTC+04:00"), Field::World, "Dubai, London");
            l.toggle(tr("Stopwatch"), tr("On the calendar card"), cfg.clock.stopwatch, |c| c.clock.stopwatch ^= true);
            l.toggle(tr("Notifications summary"), tr("On the calendar card"), cfg.clock.notifications, |c| c.clock.notifications ^= true);
            l.section("Windows");
            l.switch(tr("Start with Windows"), "", st.autostart, Act::Autostart(!st.autostart));
            l.toggle(tr("Replace the taskbar"), tr("The Windows taskbar hides while this runs"), cfg.general.replace_taskbar, |c| c.general.replace_taskbar ^= true);
            l.toggle(tr("Step aside for games"), tr("Hides everything and lets go of the keyboard while a game is full screen"), cfg.games.step_aside, |c| c.games.step_aside ^= true);
        }
        Page::Look => {
            l.preview();
            l.section(tr("Glass"));
            l.pick(tr("Theme"), "", picks!(cfg.look.theme, look.theme; tr("Dark") => Theme::Dark, tr("Light") => Theme::Light, tr("Like Windows") => Theme::Auto));
            l.pick(
                tr("Background"),
                tr("Live blurs what is behind; wallpaper costs less"),
                picks!(cfg.look.glass, look.glass; tr("Live") => Glass::Live, tr("Wallpaper") => Glass::Wallpaper, tr("Solid") => Glass::Solid),
            );
            if let Some(q) = l.row(tr("Tint"), tr("How strongly the glass is coloured"), 230.0) {
                let r = rect(q.right() - 220.0, q.cy() - 15.0, 220.0, 30.0);
                l.ui.slider(r, (cfg.look.tint - 0.3) / 0.65, None, tr("Tint"), Slide::Tint);
            }
            accent(l);
            l.field(tr("Typeface"), tr("Name of an installed font; empty for the system one"), Field::Font, "Segoe UI");
            l.section(tr("Motion"));
            l.pick(tr("Character"), "", picks!(cfg.look.style, look.style; tr("Springy") => MotionStyle::Springy, tr("Calm") => MotionStyle::Calm));
            l.pick(tr("Speed"), "", picks!(cfg.look.speed, look.speed; tr("Relaxed") => MotionSpeed::Relaxed, tr("Normal") => MotionSpeed::Normal, tr("Snappy") => MotionSpeed::Snappy));
            l.toggle(tr("Scroll long titles"), "", cfg.look.marquee, |c| c.look.marquee ^= true);
            l.toggle(tr("Colour from the album cover"), "", cfg.look.album_colour, |c| c.look.album_colour ^= true);
            if !st.look.animations {
                l.note(tr("Animation effects are switched off in Windows, so everything appears at once here too."));
            }
        }
        Page::Bar => {
            l.preview();
            l.section(tr("Position"));
            l.pick(tr("Place on the screen"), "", picks!(cfg.bar.edge, bar.edge; tr("Bottom") => Edge::Bottom, tr("Top") => Edge::Top));
            l.toggle(tr("On every screen"), "", cfg.bar.all_screens, |c| c.bar.all_screens ^= true);
            l.pick(
                tr("Hide by itself"),
                tr("Touch the edge of the screen to bring it back"),
                picks!(cfg.bar.hide, bar.hide; tr("Never") => Hide::Never, tr("When in the way") => Hide::Covered, tr("Always") => Hide::Always),
            );
            match cfg.bar.hide {
                Hide::Never => l.toggle(tr("Keep space for the bar"), tr("Maximised windows end above it"), cfg.bar.reserve_space, |c| c.bar.reserve_space ^= true),
                Hide::Covered => l.note(tr("The bar leaves while a window reaches it. The pill still comes out for notifications, codes and the volume.")),
                Hide::Always => l.note(tr("The pill still comes out for notifications, codes and the volume.")),
            }
            l.section(tr("Islands"));
            l.note(tr("Drag islands along the bar to arrange them."));
            for i in Island::ALL.iter().copied().filter(|i| !i.fixed()) {
                let on = cfg.bar.order.contains(&i);
                l.switch(island_name(i), "", on, Act::Set(Rc::new(move |c| if on { c.bar.order.retain(|x| *x != i) } else { c.bar.order.push(i) })));
            }
            l.section(tr("Apps"));
            l.toggle(tr("Magnify icons"), "", cfg.bar.magnify, |c| c.bar.magnify ^= true);
            l.toggle(tr("Show names while pointing"), "", cfg.bar.labels, |c| c.bar.labels ^= true);
            l.toggle(tr("Show desktop corner"), tr("The thin line in the far corner of the bar's edge"), cfg.bar.show_desktop, |c| c.bar.show_desktop ^= true);
            for id in &cfg.bar.hidden_apps {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Hidden from the bar"), tr("Show again"), Act::Set(Rc::new(move |c| c.bar.hidden_apps.retain(|x| *x != k))));
            }
        }
        Page::Home => {
            l.section(tr("What the pill opens"));
            l.toggle(tr("Music"), "", cfg.home.media, |c| c.home.media ^= true);
            l.toggle(tr("Timer and focus"), "", cfg.home.timer, |c| c.home.timer ^= true);
            l.toggle(tr("Stash"), tr("Remembers what you copied"), cfg.home.stash, |c| c.home.stash ^= true);
            l.toggle(tr("To do"), "", cfg.home.todo, |c| c.home.todo ^= true);
            l.toggle(tr("Notifications"), "", cfg.home.notifications, |c| c.home.notifications ^= true);
            l.toggle(tr("Calendar"), "", cfg.home.calendar, |c| c.home.calendar ^= true);
            l.section(tr("Focus"));
            l.pick(tr("Length"), "", picks!(cfg.home.focus_minutes, home.focus_minutes; "15" => 15, "25" => 25, "45" => 45, "60" => 60, "90" => 90));
        }
        Page::Search => {
            l.section(tr("Search"));
            l.pick(
                tr("Search the web with"),
                "",
                picks!(cfg.search.engine, search.engine; "Google" => Engine::Google, "DuckDuckGo" => Engine::DuckDuckGo, "Bing" => Engine::Bing, "Brave" => Engine::Brave),
            );
            l.toggle(tr("Find files"), tr("Uses the index Windows already keeps"), cfg.search.files, |c| c.search.files ^= true);
            l.section(tr("Start"));
            l.toggle(tr("Show recent files"), "", cfg.search.recent, |c| c.search.recent ^= true);
            l.button(tr("Clear recent files"), tr("Removes the shortcuts Windows keeps; your files stay"), tr("Clear"), Act::ClearRecent);
            l.toggle(tr("Show all apps"), tr("Without them only the pinned ones; search still finds everything"), cfg.search.all_apps, |c| c.search.all_apps ^= true);
            l.section(tr("Good to know"));
            l.note(tr("Type a sum to calculate it, “timer 10” to start a timer, “yt”, “gh”, “wiki” or “maps” and a few words to search there."));
        }
        Page::Alerts => {
            l.section(tr("Notifications"));
            l.toggle(tr("Do not disturb"), tr("New ones wait quietly in the home panel"), cfg.alerts.do_not_disturb, |c| c.alerts.do_not_disturb ^= true);
            l.toggle(tr("Show in the pill"), "", cfg.alerts.in_pill, |c| c.alerts.in_pill ^= true);
            l.pick(tr("For how long"), "", picks!(cfg.alerts.seconds, alerts.seconds; "4 s" => 4, "6 s" => 6, "10 s" => 10, "20 s" => 20));
            l.toggle(tr("Offer login codes"), tr("A code from a message is one click from the clipboard"), cfg.alerts.codes, |c| c.alerts.codes ^= true);
            l.toggle(tr("Screenshots"), tr("They wait in the pill for a moment, to be dragged where you need them"), cfg.alerts.shots, |c| c.alerts.shots ^= true);
            l.section("T3 Code");
            l.pick(
                tr("Agents"),
                if st.found.t3.is_some() { tr("The pill tells, a click opens the thread") } else { tr("T3 Code is not on this computer") },
                picks!(cfg.alerts.agents, alerts.agents; tr("Off") => Agents::Off, tr("When needed") => Agents::Needed, tr("Also when done") => Agents::All),
            );
            l.section(tr("From other programs"));
            for id in &cfg.alerts.muted {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Muted"), tr("Unmute"), Act::Set(Rc::new(move |c| c.alerts.muted.retain(|x| *x != k))));
            }
            if st.notes_denied {
                l.button(tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"), tr("Open settings"), Act::Url("ms-settings:privacy-notifications".into()));
            }
            l.button(tr("Windows shows its own banners too"), tr("You can switch them off there"), tr("Open settings"), Act::Url("ms-settings:notifications".into()));
        }
        Page::Keys => {
            l.section(tr("Taken over from Windows"));
            l.toggle(tr("Windows key"), tr("Start, Win+1–9, Win+A, Win+B, Win+S"), cfg.general.win_key, |c| c.general.win_key ^= true);
            l.toggle("Alt+Tab", tr("Live window switcher; type to filter, Del closes"), cfg.general.alt_tab, |c| c.general.alt_tab ^= true);
            l.toggle(tr("Volume keys"), tr("The pill shows the volume instead of the Windows bubble"), cfg.general.media_keys, |c| c.general.media_keys ^= true);
            l.toggle(
                "Win+V",
                if cfg.feeds.clipboard { tr("What you copied, with pictures and a search") } else { tr("Needs “Remember what I copy”, under Privacy") },
                cfg.general.clips_key,
                |c| c.general.clips_key ^= true,
            );
            l.section(tr("All shortcuts"));
            for (k, t) in [
                ("Win", tr("Start and search")),
                ("Win + 1…9", tr("Open or switch to an app on the bar")),
                ("Win + Shift + 1…9", tr("New window of that app")),
                ("Win + A", tr("Quick settings")),
                ("Win + B", tr("Apps in the background")),
                ("Win + V", tr("What you copied")),
                ("Alt + Tab", tr("Switch windows")),
                ("Ctrl + ↵", tr("Open a result as administrator")),
                ("Esc", tr("Close")),
            ] {
                if let Some(q) = l.row(t, "", 190.0) {
                    let w = l.ui.p.measure(k, 12.5, 600) + 20.0;
                    let r = rect(q.right() - w, q.cy() - 13.0, w, 26.0);
                    l.ui.p.fill(r, 8.0, l.ui.c.track);
                    l.ui.center(k, r, 12.5, 600, l.ui.c.dim);
                }
            }
            l.note(tr("While a window that runs as administrator is in front, Windows keeps these keys to itself."));
        }
        Page::Ai => {
            l.section(tr("Assistant"));
            l.toggle(tr("Assistant"), tr("Chat and voice with a model you choose. Off means nothing is sent anywhere"), cfg.agent.enabled, |c| c.agent.enabled ^= true);
            l.button(tr("Open the assistant"), tr("Chat, speak, and approve what it may do"), tr("Open"), Act::Open(What::Agent));
            l.pick(
                tr("Model provider"),
                tr("DeepSeek, OpenAI, OpenRouter, a local Ollama, or your own endpoint"),
                &Provider::ALL.iter().map(|p| (p.name(), cfg.agent.provider == *p, Rc::new(move |c: &mut Config| c.agent.provider = *p) as Change)).collect::<Vec<_>>(),
            );
            l.field(tr("Endpoint"), tr("Empty uses the provider address. https://, or http:// on this PC only"), Field::AgentUrl, cfg.agent.provider.base_url());
            l.field(tr("Model"), tr("Empty uses the provider's usual model"), Field::AgentModel, cfg.agent.provider.model());
            l.field(
                tr("API key"),
                if st.agent_key_saved { tr("Saved in the Windows credential store. Type a new one to replace it") } else { tr("Kept in the Windows credential store, never in the settings file") },
                Field::AgentKey,
                if st.agent_key_saved { "\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}" } else { "sk-\u{2026}" },
            );
            if st.agent_key_saved {
                l.button(tr("Saved API key"), "", tr("Remove"), Act::AgentKeyDelete);
            }
            if let Some(problem) = cfg.agent.problem() {
                if cfg.agent.enabled {
                    l.note(problem);
                }
            }
            l.section(tr("Voice and microphone"));
            l.pick(
                tr("When to listen"),
                tr("Off, tap to talk, wake word, or always listening"),
                &[
                    (tr("Off"), cfg.agent.voice == Voice::Off, Rc::new(|c: &mut Config| c.agent.voice = Voice::Off) as Change),
                    (tr("Tap to talk"), cfg.agent.voice == Voice::PushToTalk, Rc::new(|c: &mut Config| c.agent.voice = Voice::PushToTalk) as Change),
                    (tr("Wake word"), cfg.agent.voice == Voice::WakeWord, Rc::new(|c: &mut Config| c.agent.voice = Voice::WakeWord) as Change),
                    (tr("Always"), cfg.agent.voice == Voice::Always, Rc::new(|c: &mut Config| c.agent.voice = Voice::Always) as Change),
                ],
            );
            l.toggle(tr("Microphone"), tr("Off closes the microphone at once, whatever the mode above says"), cfg.agent.mic_on, |c| c.agent.mic_on ^= true);
            l.field(tr("Wake word"), tr("A command must begin with this word"), Field::AgentWake, "Ledge");
            l.pick(
                tr("Voice sensitivity"),
                tr("How clear speech must be before it counts"),
                &[
                    (tr("Low"), cfg.agent.sensitivity < 0.34, Rc::new(|c: &mut Config| c.agent.sensitivity = 0.2) as Change),
                    (tr("Normal"), (0.34..0.67).contains(&cfg.agent.sensitivity), Rc::new(|c: &mut Config| c.agent.sensitivity = 0.5) as Change),
                    (tr("High"), cfg.agent.sensitivity >= 0.67, Rc::new(|c: &mut Config| c.agent.sensitivity = 0.85) as Change),
                ],
            );
            l.pick(
                tr("End of a command"),
                tr("How long a pause may be before the command is sent"),
                &[
                    ("0.6 s", cfg.agent.silence_ms <= 700, Rc::new(|c: &mut Config| c.agent.silence_ms = 600) as Change),
                    ("0.9 s", (701..=1100).contains(&cfg.agent.silence_ms), Rc::new(|c: &mut Config| c.agent.silence_ms = 900) as Change),
                    ("1.4 s", cfg.agent.silence_ms > 1100, Rc::new(|c: &mut Config| c.agent.silence_ms = 1400) as Change),
                ],
            );
            l.pick(
                tr("Language"),
                tr("For listening and replies. Roman Urdu is Urdu in Latin letters"),
                &[
                    ("English", cfg.agent.lang == ledge_core::agent::Lang::English, Rc::new(|c: &mut Config| c.agent.lang = ledge_core::agent::Lang::English) as Change),
                    ("Roman Urdu", cfg.agent.lang == ledge_core::agent::Lang::RomanUrdu, Rc::new(|c: &mut Config| c.agent.lang = ledge_core::agent::Lang::RomanUrdu) as Change),
                    ("اردو", cfg.agent.lang == ledge_core::agent::Lang::Urdu, Rc::new(|c: &mut Config| c.agent.lang = ledge_core::agent::Lang::Urdu) as Change),
                    ("हिंदी", cfg.agent.lang == ledge_core::agent::Lang::Hindi, Rc::new(|c: &mut Config| c.agent.lang = ledge_core::agent::Lang::Hindi) as Change),
                ],
            );
            l.toggle(tr("Speak replies aloud"), tr("The assistant answers with its voice, in the language above"), cfg.agent.speak_replies, |c| c.agent.speak_replies ^= true);
            l.field(
                tr("Local speech-to-text"),
                tr("whisper.cpp small multilingual: fast, small, Urdu Hindi English. Empty uses the provider. Use {file} and {lang}"),
                Field::AgentStt,
                "whisper-cli -m ggml-small-q5_1.bin -l {lang} -f {file}",
            );
            l.field(
                tr("Local text-to-speech"),
                tr("Kokoro-82M through sherpa-onnx: fast, good voice, Hindi and English. Empty uses the Windows voice. Use {text} and {lang}"),
                Field::AgentTts,
                "sherpa-onnx-offline-tts --text={text}",
            );
            l.button("whisper.cpp", tr("Small multilingual model for listening on this PC"), tr("Open"), Act::Url("https://github.com/ggml-org/whisper.cpp".into()));
            l.button("Kokoro-82M", tr("Small fast voice model for speaking on this PC"), tr("Open"), Act::Url("https://huggingface.co/hexgrad/Kokoro-82M".into()));
            l.note(tr("With a local speech-to-text program, your voice never leaves this PC, in every mode. Without one, voice needs a provider that turns speech into text (OpenAI or a custom endpoint); tap-to-talk sends only what you record. Nothing is stored on this PC."));
            l.section(tr("Permissions"));
            l.pick(
                tr("Mode"),
                tr("Ask: every action waits for your yes. Full: enabled tools run, destructive things still never do"),
                &[
                    (tr("Ask first"), cfg.agent.mode == AgentMode::Ask, Rc::new(|c: &mut Config| c.agent.mode = AgentMode::Ask) as Change),
                    (tr("Full"), cfg.agent.mode == AgentMode::Full, Rc::new(|c: &mut Config| c.agent.mode = AgentMode::Full) as Change),
                ],
            );
            l.toggle(tr("May open apps"), "", cfg.agent.allow_open_app, |c| c.agent.allow_open_app ^= true);
            l.toggle(tr("May bring windows to the front"), "", cfg.agent.allow_focus, |c| c.agent.allow_focus ^= true);
            l.toggle(tr("May open https links"), "", cfg.agent.allow_link, |c| c.agent.allow_link ^= true);
            l.toggle(tr("May start timers"), "", cfg.agent.allow_timer, |c| c.agent.allow_timer ^= true);
            l.toggle(tr("May use files"), tr("Read, write and move files, only inside the approved folders"), cfg.agent.allow_files, |c| c.agent.allow_files ^= true);
            l.field(tr("Approved folders"), tr("Separated by ; Empty means Documents, Desktop and Downloads"), Field::AgentFolders, "C:\\Users\\You\\Documents");
            l.toggle(tr("May run commands"), tr("One program with arguments, never a shell string. Shells ask in both modes"), cfg.agent.allow_commands, |c| c.agent.allow_commands ^= true);
            l.note(tr("Deleting, sending, paying and installing are never allowed, in either mode. The agent is part of Ledge itself; there is no separate program."));
            l.section(tr("Coding agents"));
            l.note(tr("Ledge watches Claude Code, OpenCode and Antigravity through the files they write on this PC. No port is opened and nothing is sent anywhere. Who is working, who needs you and who is done shows in the pill and the assistant overview."));
            // Who is doing what, grouped by project, with how long the
            // current phase has lasted.
            {
                let now = ledge_platform::util::now();
                let groups = st.agents.as_deref().map(|v| ledge_core::agents::grouped(v, now)).unwrap_or_default();
                if groups.is_empty() {
                    l.row(tr("No coding agent working now"), "", 0.0);
                } else {
                    let mut shown = 0;
                    for (project, rows) in &groups {
                        if shown >= 6 {
                            break;
                        }
                        l.row(project, "", 0.0);
                        for a in rows {
                            if shown >= 6 {
                                break;
                            }
                            shown += 1;
                            let elapsed = if a.since > 0 { format!(" · {}", ledge_core::date::span(now - a.since)) } else { String::new() };
                            l.row(&format!("{} · {}", a.source_name(), a.title), &format!("{}{elapsed}", doing(a.phase_now(now))), 0.0);
                        }
                    }
                }
            }
            // Detection is read-only: files, folders and PATH existence,
            // never running the program. Needs repair means a Ledge entry
            // points at an old ledge.exe; reconnecting rewrites it.
            use ledge_core::hooks::Detect;
            match st.claude_detect {
                Detect::NotFound => {
                    l.row("Claude Code", tr("Not found on this PC"), 0.0);
                }
                Detect::Found => {
                    l.button("Claude Code", tr("Found, not connected. Reads your limits from its status line, never your account"), tr("Connect"), Act::ClaudeSetup);
                }
                Detect::Connected => {
                    l.row("Claude Code", tr("Connected: limits update while you use it"), 0.0);
                }
                Detect::NeedsRepair => {
                    l.button("Claude Code", tr("Needs repair: it points to an old Ledge. Repair connects this copy"), tr("Repair"), Act::ClaudeSetup);
                }
            }
            for (tool, detect) in [(ledge_core::hooks::Tool::OpenCode, st.opencode_detect), (ledge_core::hooks::Tool::Antigravity, st.antigravity_detect)] {
                let status = crate::install::hook_status(tool);
                match detect {
                    Detect::NotFound => {
                        l.row(tool.name(), tr("Not found on this PC"), 0.0);
                    }
                    Detect::Found => {
                        l.button(tool.name(), tr("Found, not connected. Connect shows the exact change first"), tr("Connect"), Act::HookPreview(tool.id(), true));
                    }
                    Detect::Connected => {
                        let sub = match &status {
                            Some(s) => format!("{} · {}", tr("Connected"), s),
                            None => tr("Connected: it reports here while it works").into(),
                        };
                        l.button(tool.name(), &sub, tr("Disconnect"), Act::HookPreview(tool.id(), false));
                    }
                    Detect::NeedsRepair => {
                        l.button(
                            tool.name(),
                            tr("Needs repair: it points to an old Ledge. Repair shows the exact change first"),
                            tr("Repair"),
                            Act::HookPreview(tool.id(), true),
                        );
                    }
                }
                if let Some((id, connect, diff)) = &st.hook_preview {
                    if *id == tool.id() {
                        l.note(diff);
                        l.button(
                            if *connect { tr("Apply this change?") } else { tr("Remove Ledge's entry?") },
                            tr("The file is backed up first. Nothing else in it changes"),
                            tr("Apply"),
                            Act::HookApply(tool.id(), *connect),
                        );
                        l.button(tr("Keep it as it is"), "", tr("Cancel"), Act::HookCancel);
                    }
                }
            }
            // 9Router (design section 6): off by default, consent first,
            // loopback only, no provider token ever stored, Antigravity
            // never routed. Check -> consent -> models -> diff -> apply.
            l.section("9Router");
            if cfg.agent.router_on {
                l.row("9Router", &format!("{} {} · {}", tr("The assistant uses 9Router on this PC:"), cfg.agent.url(), cfg.agent.model_name()), 0.0);
                if cfg.agent.router_prev.is_some() {
                    l.button(tr("Restore previous provider"), tr("Puts back the provider, endpoint and model from before 9Router"), tr("Restore"), Act::RouterRestore);
                }
            }
            {
                let r = &st.router;
                if r.busy {
                    l.row("9Router", tr("Looking on this PC…"), 0.0);
                } else if !r.checked {
                    l.button("9Router", tr("Optional local router. Off by default; nothing runs until you ask"), tr("Check"), Act::RouterCheck);
                } else if r.found.is_none() {
                    l.row("9Router", tr("Not found on this PC. Ledge looked in PATH, the usual install places and its config folders"), 0.0);
                    l.button(tr("Get 9Router"), "github.com/decolua/9router", tr("Open"), Act::Url(ledge_core::router::INSTALL_URL.into()));
                    l.button(tr("Look again"), "", tr("Check"), Act::RouterCheck);
                } else if let Some(found) = &r.found {
                    let version = found.version.map(ledge_core::router::version_text).unwrap_or_else(|| tr("unknown").into());
                    l.row("9Router", &format!("{} · {} {} · 127.0.0.1:{}", found.path, tr("version"), version, found.port), 0.0);
                    match found.version {
                        None => {
                            l.note(tr("Ledge could not read its version, so it will not use it. Run 9router --version yourself; Ledge needs 0.5.6 or newer."));
                            l.button(tr("Look again"), "", tr("Check"), Act::RouterCheck);
                        }
                        Some(v) if !ledge_core::router::version_ok(v) => {
                            l.note(&format!(
                                "{} {} {}.",
                                tr("This 9Router is too old. Ledge needs version"),
                                ledge_core::router::version_text(ledge_core::router::MIN_VERSION),
                                tr("or newer; update it, then check again")
                            ));
                            l.button(tr("Get 9Router"), "github.com/decolua/9router", tr("Open"), Act::Url(ledge_core::router::INSTALL_URL.into()));
                            l.button(tr("Look again"), "", tr("Check"), Act::RouterCheck);
                        }
                        Some(_) if !r.consented => {
                            l.note(tr("Consent: Ledge would ask 9Router on this PC only (127.0.0.1) for its model list, then show the exact settings change before applying it. Ledge never reads or stores provider tokens; keys stay inside 9Router. Antigravity is never routed through it. Warning: 9Router itself can send your prompts to the providers you connected in it, under your accounts there."));
                            l.button(tr("I agree, show the models"), tr("Asks 127.0.0.1 for the model list, nothing else"), tr("Agree"), Act::RouterConsent);
                            l.button(tr("Not now"), "", tr("Cancel"), Act::RouterCancel);
                        }
                        Some(_) => {
                            if !r.error.is_empty() {
                                l.note(&r.error);
                                l.button(tr("Try again"), tr("Asks 127.0.0.1 for the model list again"), tr("Retry"), Act::RouterConsent);
                            }
                            for model in r.models.iter().take(12) {
                                let chosen = r.chosen.as_deref() == Some(model.as_str());
                                l.button(model, if chosen { tr("Chosen") } else { "" }, tr("Choose"), Act::RouterModel(model.clone()));
                            }
                            if let Some(model) = &r.chosen {
                                l.note(&ledge_core::router::diff(&cfg.agent, found.port, model));
                                l.button(tr("Apply this change?"), tr("The settings file is backed up first; Restore puts the old provider back"), tr("Apply"), Act::RouterApply);
                            }
                            l.button(tr("Keep it as it is"), "", tr("Cancel"), Act::RouterCancel);
                        }
                    }
                }
            }
            l.section(tr("AI limits"));
            l.section(tr("Where the numbers come from"));
            match st.found.t3 {
                Some(n) => {
                    let sub = format!("{} {}", tr("Found:"), plural(n as u64, "account with limits", "accounts with limits", ["konto z limitami", "konta z limitami", "kont z limitami"]));
                    l.toggle("T3 Code", &sub, cfg.ai.t3, |c| c.ai.t3 ^= true)
                }
                None => {
                    l.row("T3 Code", tr("Not on this PC. It knows the limits of all accounts you use in it"), 0.0);
                }
            }
            match st.claude_detect {
                ledge_core::hooks::Detect::Connected => {
                    l.row("Claude Code", tr("Connected: limits update while you use it"), 0.0);
                }
                ledge_core::hooks::Detect::NeedsRepair => {
                    l.button("Claude Code", tr("Needs repair: it points to an old Ledge. Repair connects this copy"), tr("Repair"), Act::ClaudeSetup);
                }
                ledge_core::hooks::Detect::NotFound => {
                    l.row("Claude Code", tr("Not found on this PC"), 0.0);
                }
                ledge_core::hooks::Detect::Found => {
                    l.button("Claude Code", tr("Reads your limits from its status line, never your account"), tr("Connect"), Act::ClaudeSetup);
                }
            }
            l.toggle("Codex", tr("Reads what it writes down on this PC"), cfg.ai.codex, |c| c.ai.codex ^= true);
            for (i, s) in cfg.ai.sources.iter().enumerate() {
                let name = if s.starts_with("https://") { short_url(s) } else { ledge_platform::util::file_stem(s) };
                let sub = match st.found.own.get(i) {
                    Some(0) => tr("No limits in there").to_string(),
                    Some(n) => plural(*n as u64, "account with limits", "accounts with limits", ["konto z limitami", "konta z limitami", "kont z limitami"]),
                    None => String::new(),
                };
                let gone = s.clone();
                l.button(&name, &sub, tr("Remove"), Act::Set(Rc::new(move |c| c.ai.sources.retain(|x| *x != gone))));
            }
            l.field(tr("Something else"), tr("A JSON file or an https:// address"), Field::Limits, "C:\\…\\limits.json");
            l.button(tr("Example of such a file"), tr("Any program or script can write one"), tr("Copy"), Act::Copy(EXAMPLE.into()));
            if !st.accounts.is_empty() {
                l.section(tr("Accounts"));
                for (p, seat) in st.accounts.iter().zip(seats(&cfg.ai, &st.accounts)) {
                    let used = p.main(cfg.ai.number, utc(st)).map_or(String::new(), |w| limit(&cfg.ai, w.used));
                    let sub = if p.maker == p.name { used } else { format!("{}, {used}", p.maker) };
                    let to = |s: Seat| -> Change {
                        let id = p.id.clone();
                        Rc::new(move |c: &mut Config| {
                            c.ai.accounts.insert(id.clone(), s);
                        })
                    };
                    l.pick(&p.name, &sub, &[(tr("On the bar"), Seat::Bar), (tr("In the panel"), Seat::Panel), (tr("Hidden"), Seat::Hidden)].map(|(n, s)| (n, seat == s, to(s))));
                }
            }
            l.section(tr("On the bar"));
            l.pick(
                tr("How much to show"),
                tr("A click always shows everything"),
                picks!(cfg.ai.detail, ai.detail; tr("Only rings") => Detail::Rings, tr("Numbers") => Detail::Numbers, tr("Names too") => Detail::Names),
            );
            l.pick(tr("Numbers and rings show"), "", picks!(cfg.ai.count, ai.count; tr("What is left") => Count::Left, tr("What is used") => Count::Used));
            l.pick(tr("Which limit"), "", picks!(cfg.ai.number, ai.number; tr("The most used") => Number::Fullest, tr("Session") => Number::Session, tr("Week") => Number::Week));
            let on = cfg.bar.order.contains(&Island::Ai);
            l.switch(tr("Show this island"), "", on, Act::Set(Rc::new(move |c| if on { c.bar.order.retain(|x| *x != Island::Ai) } else { c.bar.order.push(Island::Ai) })));
            l.section(tr("Notifications"));
            l.toggle(tr("Tell me about my limits"), tr("When one is nearly used up, and when it is back"), cfg.ai.warn, |c| c.ai.warn ^= true);
        }
        Page::Feeds => {
            l.section(tr("Weather"));
            match &cfg.weather.town {
                Some(t) => l.button(&t.name, &t.region, tr("Remove"), Act::Set(Rc::new(|c| c.weather.town = None))),
                None => {
                    l.field(tr("Town"), tr("Weather comes from Open-Meteo once you choose one"), Field::Town, tr("Search for a town"));
                    for t in st.towns.iter().take(6) {
                        l.button(&t.name, &t.region, tr("Choose"), Act::Town(t.clone()));
                    }
                }
            }
            l.pick(tr("Units"), "", picks!(cfg.weather.units, weather.units; "°C" => Units::Celsius, "°F" => Units::Fahrenheit));
            l.section(tr("Calendars"));
            for (i, u) in cfg.feeds.calendars.iter().enumerate() {
                l.button(
                    &short_url(u),
                    tr("Refreshes every half hour"),
                    tr("Remove"),
                    Act::Set(Rc::new(move |c| {
                        if i < c.feeds.calendars.len() {
                            c.feeds.calendars.remove(i);
                        }
                    })),
                );
            }
            l.field(tr("Add a calendar"), tr("Private .ics address from Google, Outlook or Apple"), Field::Calendar, "https://…");
            l.section(tr("Accounts"));
            l.field("GitHub", tr("Shows public contributions of this user"), Field::Github, tr("User name"));
        }
        Page::Privacy => {
            l.section(tr("What stays here"));
            l.note(tr("There is no account and no tracking. Notes, codes, clipboard and screen time live in one folder on this PC and are never sent anywhere."));
            l.toggle(tr("Remember what I copy"), tr("Passwords from password managers are always skipped"), cfg.feeds.clipboard, |c| c.feeds.clipboard ^= true);
            l.section(tr("What goes online"));
            l.note(tr("GitHub is asked for new versions, unless you switch that off. The rest only if you switch it on: weather (Open-Meteo), calendars at the addresses you add, public contributions from GitHub. Web searches open in your browser."));
            l.button(tr("Your data"), "", tr("Open folder"), Act::Url(ledge_platform::util::data_dir().to_string_lossy().into_owned()));
        }
        Page::About => {
            l.section(ledge_core::APP);
            let u = &st.update;
            let title = format!("{} {}", tr("Version"), Version::own());
            let last = || u.looked.map_or(String::new(), |t| format!("{} {}", tr("looked at"), st.clock(minutes(t))));
            match (&u.stage, u.newer()) {
                (Stage::Fetching(_) | Stage::Ready, _) => drop(l.row(&title, tr("Fetching the new version"), 0.0)),
                (_, Some(r)) => l.button(&title, &tr("Ledge {} is here").replace("{}", &r.version.to_string()), tr("See what is new"), Act::Open(What::Update)),
                (Stage::Looking, _) => drop(l.row(&title, tr("Looking for a new version…"), 0.0)),
                (Stage::Failed(e), _) => l.button(&title, e, tr("Look again"), Act::LookForUpdate),
                (Stage::Rest, None) if u.looked.is_some() => l.button(&title, &format!("{} · {}", tr("This is the newest version"), last()), tr("Look again"), Act::LookForUpdate),
                (Stage::Rest, None) => l.button(&title, "", tr("Look for a new one"), Act::LookForUpdate),
            }
            l.pick(
                tr("Updates"),
                tr("Notify and install on click, install when idle, or off. Automatic never restarts during a full-screen app, an agent task, an approval or a drag"),
                picks!(cfg.general.update_mode, general.update_mode; tr("Notify me") => UpdateMode::Notify, tr("Automatic") => UpdateMode::Auto, tr("Off") => UpdateMode::Off),
            );
            if let Some(r) = u.newer() {
                l.button(tr("Release notes"), &r.version.to_string(), tr("See what is new"), Act::Open(What::Update));
            }
            l.button(tr("All releases"), "github.com/devxyasir/Ledge", tr("Open"), Act::Url("https://github.com/devxyasir/Ledge/releases".into()));
            l.section(tr("Developer"));
            l.developer_card();
            l.button(tr("Source code"), "github.com/devxyasir/Ledge", tr("Open"), Act::Url("https://github.com/devxyasir/Ledge".into()));
            l.note(tr("Free software under the GPL 3.0 licence. An independent project, not connected with Microsoft."));
            l.button(tr("Quit"), tr("The Windows taskbar comes back at once"), tr("Quit"), Act::Quit);
        }
    }
}

/// Limits from anywhere, in the format of `usage::own`.
const EXAMPLE: &str = r#"{"name": "Budget", "windows": [{"label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200}]}"#;

fn accent(l: &mut List) {
    let st = l.ui.st;
    let cur = st.cfg.look.accent.clone();
    let Some(q) = l.row(tr("Accent"), tr("Automatic follows the wallpaper"), 290.0) else { return };
    let c = l.ui.c;
    let choices = ["", "#7aa2f7", "#a78bfa", "#f472b6", "#fb7185", "#fb923c", "#facc15", "#4ade80", "#2dd4bf"];
    let mut x = q.right();
    for hex in choices.iter().rev() {
        let r = rect(x - 28.0, q.cy() - 13.0, 26.0, 26.0);
        x -= 31.0;
        let col = ledge_core::color::Color::parse(hex).unwrap_or(st.accent);
        l.ui.p.circle(r.cx(), r.cy(), 10.0, col);
        if hex.is_empty() {
            l.ui.center("A", r, 11.0, 600, ledge_core::color::rgb(0x101014));
        }
        if *hex == cur {
            l.ui.p.ring(r.cx(), r.cy(), 12.6, 1.8, 1.0, c.text, c.text);
        }
        let v = hex.to_string();
        let name = if hex.is_empty() { tr("Automatic") } else { hex };
        l.ui.spot(r, name, 13.0, Act::Set(Rc::new(move |c| c.look.accent = v.clone()))).role = Role::Radio(*hex == cur);
    }
}

fn short_url(u: &str) -> String {
    let host = u.split("//").nth(1).unwrap_or(u).split('/').next().unwrap_or(u);
    format!("{host}/…")
}
