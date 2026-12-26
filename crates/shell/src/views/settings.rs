//! Settings. Each page is a list of rows; every change applies at once.
use super::bar::{doing, limit, utc};
use super::welcome::mark;
use crate::state::*;
use crate::ui::*;
use ledge_core::config::*;
use ledge_core::date::{minutes, Date};
use ledge_core::i18n::{long_date, plural, tr};
use ledge_core::release::{UpdateStatus, Version};
use ledge_core::seasons::{Hemisphere, Intensity, Mode as SeasonMode, Quality as SeasonQuality, Where as SeasonWhere};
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
        Page::Look => (g::BRUSH, tr("Look")),
        Page::Bar => (g::APPS, tr("Bar")),
        Page::Seasons => (g::LEAF, tr("Seasons")),
        Page::Home => (g::HOME, tr("Home panel")),
        Page::Windows => (g::WINDOW, tr("Windows & previews")),
        Page::Search => (g::SEARCH, tr("Start and search")),
        Page::Alerts => (g::BELL, tr("Notifications")),
        Page::Keys => (g::KEYBOARD, tr("Shortcuts")),
        Page::Agents => (g::CODE, tr("Agents")),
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
        "seasons" => Page::Seasons,
        "home" => Page::Home,
        "windows" => Page::Windows,
        "search" => Page::Search,
        "alerts" => Page::Alerts,
        "keys" => Page::Keys,
        "agents" => Page::Agents,
        "ai" => Page::Ai,
        "feeds" => Page::Feeds,
        "privacy" => Page::Privacy,
        "about" => Page::About,
        _ => Page::General,
    }
}

/// The navigation, grouped. Every page is in exactly one group.
const GROUPS: &[(&str, &[Page])] = &[
    ("Appearance", &[Page::Look, Page::Bar, Page::Seasons, Page::Home]),
    ("Windows and apps", &[Page::Windows, Page::Search, Page::Keys]),
    ("Smart", &[Page::Agents, Page::Ai, Page::Feeds, Page::Alerts]),
    ("System", &[Page::General, Page::Privacy, Page::About]),
];

pub fn draw(ui: &mut Ui, p: Page) {
    let c = ui.c;
    let mut a = ui.p.area();
    let mut nav = a.cut_left(NAV).inset(12.0, 14.0);
    let mut top = nav.cut_top(40.0);
    top.cut_left(8.0);
    mark(ui, top.cut_left(22.0).center(20.0, 20.0));
    top.cut_left(10.0);
    ui.text(ledge_core::APP, top, 15.0, 600, c.text);
    // Search at the top, results directly under it. The draft is read
    // on every draw and typing redraws, so results update per
    // keystroke, half-typed words included; a result jumps to its
    // page and highlights its row there.
    let query = ui.st.draft(Field::SettingsSearch).trim().to_string();
    {
        let mut row = nav.cut_top(38.0);
        if query.is_empty() {
            ui.field(row, Field::SettingsSearch, tr("Search settings"), Some(g::SEARCH), 13.0);
        } else {
            // A clear press beside the field, so leaving a filter is one
            // press and never a hunt for the text to delete.
            let clear = row.cut_right(38.0);
            row.cut_right(6.0);
            ui.field(row, Field::SettingsSearch, tr("Search settings"), Some(g::SEARCH), 13.0);
            ui.icon_button(clear.center(32.0, 32.0), g::CLOSE, tr("Clear search"), Act::SettingsSearchClear);
        }
    }
    nav.cut_top(8.0);
    if query.is_empty() {
        for (heading, pages) in GROUPS {
            let h = nav.cut_top(20.0);
            ui.text(tr(heading), h.inset(11.0, 0.0), 11.0, 600, c.faint);
            for x in pages.iter().copied() {
                let r = nav.cut_top(31.0).inset(0.0, 1.0);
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
            nav.cut_top(2.0);
        }
    } else {
        // Filtered settings, grouped under their page: the page name is
        // said once as a heading, each hit is one short row, and the
        // count says how much the filter found in all.
        let all = ledge_core::settings_search::search(&query);
        let groups = ledge_core::settings_search::grouped(&query, 12);
        if all.is_empty() {
            let r = nav.cut_top(64.0);
            ui.para(tr("No setting matches that. Try a shorter word, like mic, voice or install."), r.inset(11.0, 0.0), 12.5, c.dim);
        } else {
            let shown: usize = groups.iter().map(|(_, entries)| entries.len()).sum();
            let count = if shown < all.len() { format!("{} {} {}", shown, tr("of"), all.len()) } else { format!("{}", all.len()) };
            let r = nav.cut_top(22.0);
            ui.text(&format!("{count} {}", if all.len() == 1 { tr("result") } else { tr("results") }), r.inset(11.0, 0.0), 11.0, 600, c.faint);
            for (page_key, entries) in &groups {
                let target = page_of(page_key);
                let h = nav.cut_top(22.0);
                ui.text(page(target).1, h.inset(11.0, 0.0), 11.0, 600, c.dim);
                for hit in entries {
                    let r = nav.cut_top(34.0).inset(0.0, 1.0);
                    let label = tr(hit.label);
                    let spot = ui.spot(r, label, 12.0, Act::SettingsJump(target, hit.label));
                    spot.detail = page(target).1.into();
                    if target == p {
                        ui.out.ring = Some((r, 12.0));
                    }
                    ui.text(label, rect(r.x + 11.0, r.y, r.w - 22.0, r.h), 13.0, 600, c.text);
                }
                nav.cut_top(4.0);
            }
        }
    }
    ui.p.fill(rect(a.x, a.y + 16.0, 1.0, a.h - 32.0), 0.0, c.line);
    let mut a = a.inset(26.0, 16.0);
    let mut head = a.cut_top(42.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    // Reset this page, and undo back to how it was when opened.
    // Undo is dim until something on the page has changed.
    let reset_w = ui.p.measure(tr("Reset this page"), 12.5, 600) + 28.0;
    let reset_r = rect(head.right() - reset_w, head.cy() - 16.0, reset_w, 32.0);
    head.cut_right(reset_w + 8.0);
    ui.button(reset_r, None, tr("Reset this page"), Kind::Normal, Act::SettingsReset(p)).detail =
        tr("Only the settings on this page. Connected tools, saved keys and Windows choices stay as they are").into();
    let undo_w = ui.p.measure(tr("Undo"), 12.5, 600) + 28.0;
    let undo_r = rect(head.right() - undo_w, head.cy() - 16.0, undo_w, 32.0);
    head.cut_right(undo_w + 8.0);
    let changed = ui.st.settings_snapshot.as_ref().is_some_and(|(page, snapshot)| *page == p && *snapshot != ui.st.cfg);
    if changed {
        ui.button(undo_r, None, tr("Undo"), Kind::Normal, Act::SettingsUndo).detail = tr("Back to how this page was when you opened it").into();
    } else {
        ui.p.fill(undo_r, 14.0, c.track.alpha(0.45));
        ui.center(tr("Undo"), undo_r.inset(8.0, 0.0), 12.5, 600, c.faint);
    }
    ui.text(page(p).1, head, 20.0, 600, c.text);
    a.cut_top(8.0);
    // Measure the page by laying it out without painting, at the width
    // the rows will really get: the scrollbar gutter stays free on the
    // right, so no card or button ever sits under the bar.
    let h = {
        let mut l = List { ui, a: rect(0.0, 0.0, ledge_core::scrollbar::content_width(a.w), 1e5), dry: true, sections: 0 };
        rows(&mut l, p);
        1e5 - l.a.h
    };
    ui.out.body = Some((a, h + 12.0));
}

pub fn body(ui: &mut Ui, p: Page) {
    let mut a = ui.p.area();
    a.w = ledge_core::scrollbar::content_width(a.w);
    rows(&mut List { ui, a, dry: false, sections: 0 }, p);
}

struct List<'u, 'a, 'p> {
    ui: &'u mut Ui<'a, 'p>,
    a: Rect,
    dry: bool,
    /// Sections laid out so far; the first needs less room above it.
    sections: u32,
}

type Pick<'x> = (&'x str, bool, Change);

impl List<'_, '_, '_> {
    /// Whether this row is the one a settings search jump landed on.
    /// A row whose title carries more after the label still counts:
    /// "Version 0.6.0", "OpenCode detected".
    fn highlighted(&self, title: &str) -> bool {
        self.ui
            .st
            .settings_highlight
            .is_some_and(|label| [label, tr(label)].iter().any(|label| title == *label || title.strip_prefix(label).is_some_and(|rest| rest.starts_with(|c: char| !c.is_alphanumeric()))))
    }
    /// A section heading that separates its cards from the section
    /// above: real space before it, an accent tick, the name, and a
    /// hairline running to the gutter. The first section on a page
    /// keeps only a little room, under the page title.
    fn section(&mut self, s: &str) {
        self.a.cut_top(if self.sections == 0 { 4.0 } else { 24.0 });
        self.sections += 1;
        let r = self.a.cut_top(30.0);
        if !self.dry {
            let c = self.ui.c;
            if self.highlighted(s) {
                self.ui.p.fill(r, 10.0, c.accent.alpha(0.18));
                self.ui.p.stroke(r, 10.0, 1.5, c.accent);
                self.ui.out.ring = Some((r, 10.0));
            }
            self.ui.p.fill(rect(r.x + 4.0, r.cy() - 7.0, 3.0, 14.0), 1.5, c.accent);
            let w = self.ui.p.measure(s, 12.5, 600);
            self.ui.text(s, rect(r.x + 14.0, r.y, w + 8.0, r.h), 12.5, 600, c.text);
            let line_x = r.x + 14.0 + w + 14.0;
            if line_x < r.right() - 8.0 {
                self.ui.p.fill(rect(line_x, r.cy() - 0.5, r.right() - 8.0 - line_x, 1.0), 0.0, c.line);
            }
        }
    }
    /// Inline controls use the padded content area. A switch uses the entire card.
    fn row(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        self.card(title, sub, ctl).map(|r| r.inset(ROW_PAD, 0.0))
    }
    fn card(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        let r = self.a.cut_top(if sub.is_empty() { 52.0 } else { 64.0 }).inset(0.0, 4.0);
        if self.dry {
            return None;
        }
        let c = self.ui.c;
        self.ui.p.fill(r, ROW_RADIUS, c.card);
        if self.highlighted(title) || self.highlighted(sub) {
            // The row a search jump landed on, ringed and brought
            // into view by the surface's reveal.
            self.ui.p.fill(r, ROW_RADIUS, c.accent.alpha(0.14));
            self.ui.p.stroke(r, ROW_RADIUS, 1.5, c.accent);
            self.ui.out.ring = Some((r, ROW_RADIUS));
        }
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
            Island::Clock => 96.0,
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
                        let d = cfg.bar.icon_px() / 26.0 * if cfg.bar.magnify && n == 2 { 9.0 } else { 7.0 };
                        let col = if n == 2 { c.accent } else { c.dim };
                        ui.p.circle(isl.x + 22.0 + n as f32 * 27.0, isl.cy(), d, col);
                    }
                }
                Island::Status => {
                    ui.text("Wi-Fi  90%", rect(isl.x + 10.0, isl.y, isl.w - 16.0, isl.h), 10.5, 400, c.text);
                }
                Island::Clock => {
                    ui.text("9:41", rect(isl.x + 10.0, isl.y, isl.w - 16.0, isl.h), 10.5, 600, c.text);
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
            // The real line is 2 units wide and about half the pill's height.
            let line = rect(screen.right() - 3.5, y + h / 4.0, 2.0, h / 2.0);
            ui.p.fill(line, 1.0, c.text.alpha(0.7));
        }
    }

    /// Live preview for the Windows & previews page: three preview
    /// cards at the chosen size, with the profile badge, close
    /// button and grouping as they are set below.
    fn preview_strip(&mut self) {
        let cfg = &self.ui.st.cfg.windows;
        let (card_w, card_h) = cfg.preview_size.card();
        let scale = 0.45;
        let (w, h) = (card_w * scale, card_h * scale);
        let group_h = if cfg.group_by_profile { 20.0 } else { 0.0 };
        let r = self.a.cut_top(52.0 + group_h + h + 16.0).inset(0.0, 3.0);
        if self.dry {
            return;
        }
        let c = self.ui.c;
        let ui = &mut *self.ui;
        ui.p.fill(r, ROW_RADIUS, c.card);
        ui.text(tr("Preview"), rect(r.x + ROW_PAD, r.y + 10.0, r.w - 2.0 * ROW_PAD, 18.0), 12.5, 600, c.dim);
        ui.text(tr("Window previews at the size below, updating as you change them"), rect(r.x + ROW_PAD, r.y + 28.0, r.w - 2.0 * ROW_PAD, 16.0), 11.5, 400, c.faint);
        let profiles = [tr("Work"), tr("Work"), tr("Personal")];
        let mut x = r.x + ROW_PAD;
        let y = r.y + 52.0 + group_h;
        if cfg.group_by_profile {
            ui.text(&format!("{} · 2", tr("Work")), rect(x, r.y + 50.0, w * 2.0, 18.0), 11.5, 600, c.dim);
            ui.text(&format!("{} · 1", tr("Personal")), rect(x + 2.0 * (w + 8.0), r.y + 50.0, w, 18.0), 11.5, 600, c.dim);
        }
        for (n, profile) in profiles.iter().enumerate() {
            let card = rect(x, y, w, h);
            ui.p.fill(card, 12.0, c.card.alpha(0.55));
            ui.p.stroke(card, 12.0, if n == 0 { 2.0 } else { 1.0 }, if n == 0 { c.accent } else { c.line });
            let mut head = rect(card.x + 8.0, card.y + 4.0, card.w - 12.0, 20.0);
            if cfg.close_button {
                let close = head.cut_right(18.0).center(16.0, 16.0);
                ui.p.icon(g::CLOSE, close, 11.0, c.dim);
            }
            if cfg.profile_badge {
                let badge_w = ui.p.measure(profile, 9.5, 600) + 22.0;
                let badge = head.cut_right(badge_w).center(badge_w, 15.0);
                ui.p.fill(badge, 7.5, c.card);
                ui.p.circle(badge.x + 8.0, badge.cy(), 4.0, c.accent.alpha(0.5));
                ui.text(profile, rect(badge.x + 15.0, badge.y + 1.0, badge.w - 17.0, 13.0), 9.5, 600, c.dim);
                head.cut_right(4.0);
            }
            ui.text(&format!("{} {}", tr("Window"), n + 1), head, 11.0, 600, c.text);
            let shot = rect(card.x + 6.0, card.y + 26.0, card.w - 12.0, card.h - 34.0);
            ui.p.fill_gradient(shot, 8.0, &[(0.0, c.accent.alpha(0.30)), (1.0, c.solid)], true);
            x += w + 8.0;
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
    /// A background icon and whether it stands on the bar.
    fn tray_row(&mut self, icon: usize, title: &str, sub: &str, on: bool, act: Act) {
        let r = self.a.cut_top(62.0).inset(0.0, 3.0);
        if self.dry {
            return;
        }
        let c = self.ui.c;
        self.ui.p.fill(r, ROW_RADIUS, c.card);
        self.ui.picture(&IconRef::File(format!("tray:{icon}")), rect(r.x + ROW_PAD, r.cy() - 11.0, 22.0, 22.0));
        let x = r.x + ROW_PAD + 34.0;
        let w = r.right() - ROW_PAD - 44.0 - 14.0 - x;
        self.ui.text(title, rect(x, r.y + 9.0, w, 20.0), 13.5, 400, c.text);
        self.ui.text(sub, rect(x, r.y + 29.0, w, 18.0), 12.0, 400, c.faint);
        self.ui.toggle(r, ROW_PAD, ROW_RADIUS, on, title, act);
    }
    fn pick(&mut self, title: &str, sub: &str, items: &[Pick]) {
        // Each name at its full width. Eight providers squeezed beside
        // the title came out as "De.. Op.. Op..", so a picker that
        // does not fit there stacks: title on top, chips wrapped over
        // as many rows as they need, every name whole.
        let widths: Vec<f32> = items.iter().map(|i| self.ui.p.measure(i.0, 12.5, 600) + 26.0).collect();
        let total: f32 = widths.iter().sum::<f32>() + 3.0 * items.len().saturating_sub(1) as f32 + 6.0;
        let beside = (self.a.w - 2.0 * ROW_PAD) * 0.62;
        if total <= beside {
            let Some(q) = self.row(title, sub, total) else { return };
            let r = rect(q.right() - total, q.cy() - 17.0, total, 34.0);
            let v: Vec<_> = items.iter().map(|(l, on, f)| (l.to_string(), *on, Act::Set(f.clone()))).collect();
            let from = self.ui.out.spots.len();
            self.ui.segments(r, &v);
            // Whoever cannot see the row hears which one it is.
            self.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = title.into());
            return;
        }
        let avail = self.a.w - 2.0 * ROW_PAD;
        let rows = ledge_core::layout::chip_rows(&widths, avail, 6.0);
        let head = if sub.is_empty() { 40.0 } else { 56.0 };
        let r = self.a.cut_top(head + rows.len() as f32 * 36.0 + 8.0).inset(0.0, 4.0);
        if self.dry {
            return;
        }
        let c = self.ui.c;
        self.ui.p.fill(r, ROW_RADIUS, c.card);
        if self.highlighted(title) || self.highlighted(sub) {
            self.ui.p.fill(r, ROW_RADIUS, c.accent.alpha(0.14));
            self.ui.p.stroke(r, ROW_RADIUS, 1.5, c.accent);
            self.ui.out.ring = Some((r, ROW_RADIUS));
        }
        self.ui.text(title, rect(r.x + ROW_PAD, r.y + 9.0, r.w - 2.0 * ROW_PAD, 20.0), 13.5, 400, c.text);
        if !sub.is_empty() {
            self.ui.text(sub, rect(r.x + ROW_PAD, r.y + 29.0, r.w - 2.0 * ROW_PAD, 18.0), 12.0, 400, c.faint);
        }
        for (n, row) in rows.iter().enumerate() {
            let mut x = r.x + ROW_PAD;
            for i in row {
                let (label, on, f) = &items[*i];
                let chip = rect(x, r.y + head + n as f32 * 36.0, widths[*i].min(avail), 30.0);
                self.ui.p.fill(chip, 10.0, if *on { c.raised } else { c.well });
                if *on {
                    self.ui.p.stroke(chip, 10.0, 1.5, c.accent);
                }
                self.ui.center(label, chip.inset(6.0, 0.0), 12.5, if *on { 600 } else { 400 }, if *on { c.text } else { c.dim });
                let s = self.ui.spot(chip, label, 10.0, Act::Set(f.clone()));
                s.role = Role::Radio(*on);
                s.detail = title.into();
                x += widths[*i] + 6.0;
            }
        }
    }
    fn button(&mut self, title: &str, sub: &str, label: &str, act: Act) {
        self.button_kind(title, sub, label, Kind::Normal, act);
    }
    /// The one obvious next step on the row, in the accent colour.
    fn button_primary(&mut self, title: &str, sub: &str, label: &str, act: Act) {
        self.button_kind(title, sub, label, Kind::Primary, act);
    }
    fn button_kind(&mut self, title: &str, sub: &str, label: &str, kind: Kind, act: Act) {
        let w = self.ui.p.measure(label, 13.0, 600) + 32.0;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.button(rect(q.right() - w, q.cy() - 16.0, w, 32.0), None, label, kind, act).detail =
                [title, sub].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
        }
    }
    /// A button that cannot be pressed yet: drawn dim, with no spot, so
    /// neither pointer nor keyboard can reach it. The row text says why.
    fn button_off(&mut self, title: &str, sub: &str, label: &str) {
        let w = self.ui.p.measure(label, 13.0, 600) + 32.0;
        if let Some(q) = self.row(title, sub, w) {
            let r = rect(q.right() - w, q.cy() - 16.0, w, 32.0);
            self.ui.p.fill(r, 14.0, self.ui.c.track.alpha(0.45));
            self.ui.center(label, r.inset(8.0, 0.0), 13.0, 600, self.ui.c.faint);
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
    /// A card with a progress bar and one button: an install at work.
    /// `fraction` is None when no honest percent exists, like an npm run;
    /// the bar then shows a short moving-looking block, never a number.
    fn progress_row(&mut self, title: &str, sub: &str, fraction: Option<f32>, label: &str, act: Act) {
        let r = self.a.cut_top(86.0).inset(0.0, 3.0);
        if self.dry {
            return;
        }
        let c = self.ui.c;
        self.ui.p.fill(r, ROW_RADIUS, c.card);
        let bw = self.ui.p.measure(label, 13.0, 600) + 32.0;
        self.ui.text(title, rect(r.x + ROW_PAD, r.y + 9.0, r.w - 2.0 * ROW_PAD - bw - 14.0, 20.0), 13.5, 400, c.text);
        self.ui.text(sub, rect(r.x + ROW_PAD, r.y + 29.0, r.w - 2.0 * ROW_PAD - bw - 14.0, 18.0), 12.0, 400, c.faint);
        self.ui.button(rect(r.right() - ROW_PAD - bw, r.y + 14.0, bw, 32.0), None, label, Kind::Normal, act).detail = title.into();
        let track = rect(r.x + ROW_PAD, r.y + 58.0, r.w - 2.0 * ROW_PAD, 8.0);
        self.ui.p.fill(track, 4.0, c.track.alpha(0.55));
        let w = match fraction {
            Some(f) => (track.w * f.clamp(0.0, 1.0)).max(8.0),
            None => track.w * 0.18,
        };
        self.ui.p.fill(rect(track.x, track.y, w, track.h), 4.0, c.accent);
    }
    /// A card with a row of small action chips under its text: one preview
    /// button per Windows voice, without changing the choice above it.
    fn action_chips(&mut self, title: &str, sub: &str, chips: &[(String, Act)], busy: bool) {
        let widths: Vec<f32> = chips.iter().map(|(l, _)| self.ui.p.measure(l, 12.5, 600) + 26.0).collect();
        let rows = ledge_core::layout::chip_rows(&widths, self.a.w - 2.0 * ROW_PAD, 8.0);
        let r = self.a.cut_top(52.0 + rows.len() as f32 * 36.0 + 4.0).inset(0.0, 3.0);
        if self.dry {
            return;
        }
        let c = self.ui.c;
        self.ui.p.fill(r, ROW_RADIUS, c.card);
        if self.highlighted(title) {
            self.ui.p.fill(r, ROW_RADIUS, c.accent.alpha(0.14));
            self.ui.p.stroke(r, ROW_RADIUS, 1.5, c.accent);
            self.ui.out.ring = Some((r, ROW_RADIUS));
        }
        self.ui.text(title, rect(r.x + ROW_PAD, r.y + 9.0, r.w - 2.0 * ROW_PAD, 20.0), 13.5, 400, c.text);
        self.ui.text(sub, rect(r.x + ROW_PAD, r.y + 29.0, r.w - 2.0 * ROW_PAD, 18.0), 12.0, 400, c.faint);
        for (n, row) in rows.iter().enumerate() {
            let mut x = r.x + ROW_PAD;
            for i in row {
                let (label, act) = &chips[*i];
                let w = widths[*i];
                let chip = rect(x, r.y + 52.0 + n as f32 * 36.0, w, 28.0);
                if busy {
                    self.ui.p.fill(chip, 13.0, c.track.alpha(0.45));
                    self.ui.center(label, chip.inset(6.0, 0.0), 12.5, 600, c.faint);
                } else {
                    self.ui.button(chip, None, label, Kind::Normal, act.clone()).detail = format!("{title}: {label}");
                }
                x += w + 8.0;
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
        Island::Status => tr("Status"),
        Island::Clock => tr("Clock island"),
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
            l.pick(
                tr("Date format"),
                tr("Beside the time on the bar"),
                picks!(cfg.clock.date_format, clock.date_format; "Sat 26 Dec" => DateFormat::Weekday, "26 Dec" => DateFormat::DayMonth, "2026-12-26" => DateFormat::Iso, tr("Off") => DateFormat::Off),
            );
            l.toggle(tr("Show seconds"), "", cfg.clock.show_seconds, |c| c.clock.show_seconds ^= true);
            l.field(
                tr("World clock cities"),
                tr("Up to 2 extra time zones on the calendar card, comma separated, like Karachi, London. Add an offset for other places: Home|UTC+04:00"),
                Field::World,
                "Dubai, London",
            );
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
            l.section(tr("Panels"));
            l.toggle(tr("Floating panels"), tr("Panels stand beside the bar; the islands do not move or grow"), cfg.bar.floating_panels, |c| c.bar.floating_panels ^= true);
            l.section(tr("Islands"));
            l.note(tr("Drag islands along the bar to arrange them."));
            for i in Island::ALL.iter().copied().filter(|i| !i.fixed()) {
                let on = cfg.bar.order.contains(&i);
                // The clock can go, but then no time stands on the bar.
                let sub = if i == Island::Clock { tr("Switching it off hides the time") } else { "" };
                l.switch(island_name(i), sub, on, Act::Set(Rc::new(move |c| if on { c.bar.order.retain(|x| *x != i) } else { c.bar.order.push(i) })));
            }
            l.pick(
                tr("Disk island shows"),
                tr("On the bar; the panel always shows free space"),
                picks!(cfg.bar.disk_show, bar.disk_show; tr("Free space") => DiskShow::Free, tr("Busy") => DiskShow::Busy),
            );
            l.section(tr("Apps"));
            l.toggle(tr("Only open apps on this screen"), tr("Each bar shows the apps with windows on its screen. Pinned apps stay on every bar"), cfg.bar.apps_per_screen, |c| {
                c.bar.apps_per_screen ^= true
            });
            l.toggle(tr("Magnify icons"), "", cfg.bar.magnify, |c| c.bar.magnify ^= true);
            {
                let sub = format!("{} · {}", cfg.bar.icon_size, tr("16 to 32. The bar makes room for bigger icons"));
                if let Some(q) = l.row(tr("App icon size"), &sub, 230.0) {
                    let r = rect(q.right() - 220.0, q.cy() - 15.0, 220.0, 30.0);
                    l.ui.slider(r, (cfg.bar.icon_px() - 16.0) / 16.0, None, tr("App icon size"), Slide::IconSize);
                }
            }
            l.toggle(tr("Middle click closes the app"), tr("Off: middle click opens a new window. On: it closes all the app's windows"), cfg.bar.middle_click_closes, |c| {
                c.bar.middle_click_closes ^= true
            });
            l.toggle(tr("Show names while pointing"), "", cfg.bar.labels, |c| c.bar.labels ^= true);
            l.toggle(tr("Show desktop corner"), tr("The thin line in the far corner of the bar's edge"), cfg.bar.show_desktop, |c| c.bar.show_desktop ^= true);
            l.button(tr("Test show desktop"), tr("Minimises everything; do it again to bring everything back"), tr("Test"), Act::ShowDesktop);
            for id in &cfg.bar.hidden_apps {
                let k = id.clone();
                l.button(&st.app_name(id), tr("Hidden from the bar"), tr("Show again"), Act::Set(Rc::new(move |c| c.bar.hidden_apps.retain(|x| *x != k))));
            }
            l.section(tr("Tray icons"));
            l.note(tr("Pinned background icons stand on the bar, in the status island. Pin them here, or with Pin icons in quick settings."));
            let here: Vec<usize> = st.tray.iter().enumerate().filter(|(_, i)| !i.hidden && !i.of_windows() && i.image.is_some()).map(|(i, _)| i).collect();
            for i in &here {
                let t = &st.tray[*i];
                let key = t.key();
                let on = ledge_core::tray_pins::is_pinned(&cfg.bar.tray_pins, &key);
                let title = if t.tip.is_empty() { st.app_name(&t.owner) } else { t.tip.split(['\r', '\n']).next().unwrap_or("").to_string() };
                let sub = if on { tr("Pinned to the bar") } else { tr("In the background") };
                l.tray_row(
                    *i,
                    &title,
                    sub,
                    on,
                    Act::Set(Rc::new(move |c| {
                        ledge_core::tray_pins::toggle(&mut c.bar.tray_pins, &key);
                    })),
                );
            }
            // Pins whose program is not running: they come back with it,
            // and can be let go here.
            let keys: Vec<String> = st.tray.iter().map(|i| i.key()).collect();
            for key in &cfg.bar.tray_pins {
                if keys.contains(key) {
                    continue;
                }
                let name = ledge_core::tray_pins::describe(key);
                let title = if name.is_empty() { tr("Pinned icon").to_string() } else { name };
                let k = key.clone();
                l.button(&title, tr("Not in the background right now"), tr("Unpin"), Act::Set(Rc::new(move |c| c.bar.tray_pins.retain(|x| *x != k))));
            }
            if here.is_empty() && cfg.bar.tray_pins.is_empty() {
                l.note(tr("No background icons right now."));
            }
        }
        Page::Windows => {
            l.preview_strip();
            l.section(tr("Previews"));
            l.pick(
                tr("Preview size"),
                tr("How big each window card is when you point at an app"),
                picks!(cfg.windows.preview_size, windows.preview_size; "S" => PreviewSize::Small, "M" => PreviewSize::Medium, "L" => PreviewSize::Large),
            );
            {
                let sub = format!("{} ms · {}", cfg.windows.hover_delay(), tr("How long you point at an app before its windows show"));
                if let Some(q) = l.row(tr("Hover delay"), &sub, 230.0) {
                    let r = rect(q.right() - 220.0, q.cy() - 15.0, 220.0, 30.0);
                    l.ui.slider(r, cfg.windows.hover_delay() as f32 / 1000.0, None, tr("Hover delay"), Slide::HoverDelay);
                }
            }
            l.pick(
                tr("Compact list limit"),
                tr("More windows than this, and previews become a list of rows instead of cards"),
                picks!(cfg.windows.compact_limit, windows.compact_limit; "4" => 4, "8" => 8, "12" => 12, tr("Never") => 0),
            );
            l.section(tr("Profiles"));
            l.toggle(tr("Group by profile"), tr("Preview cards stand under their browser profile"), cfg.windows.group_by_profile, |c| c.windows.group_by_profile ^= true);
            l.toggle(tr("Profile badge"), tr("The profile picture on bar icons and preview cards"), cfg.windows.profile_badge, |c| c.windows.profile_badge ^= true);
            // The key lives under [windows], as it always has; only
            // the row moved here from the Bar page.
            l.pick(
                tr("Browser icons"),
                tr("For Chrome, Edge and Brave"),
                picks!(cfg.windows.browser_icons, windows.browser_icons; tr("One icon per browser") => BrowserIcons::PerBrowser, tr("One icon per profile") => BrowserIcons::PerProfile),
            );
            l.section(tr("Cards"));
            l.toggle(tr("Close button"), tr("On each preview card. Middle click on a card closes its window either way"), cfg.windows.close_button, |c| c.windows.close_button ^= true);
        }
        Page::Seasons => {
            l.section(tr("The season"));
            l.pick(
                tr("Season"),
                &super::seasons::detected_line(st),
                picks!(cfg.seasons.mode, seasons.mode; tr("Normal") => SeasonMode::Normal, tr("Spring") => SeasonMode::Spring, tr("Summer") => SeasonMode::Summer, tr("Autumn") => SeasonMode::Autumn, tr("Winter") => SeasonMode::Winter, tr("Auto") => SeasonMode::Auto),
            );
            if cfg.seasons.mode == SeasonMode::Auto && cfg.weather.town.is_none() {
                l.button(
                    tr("Auto follows the date"),
                    tr("Set up the weather and Auto follows that too. Nothing is fetched for the season alone"),
                    tr("Weather settings"),
                    Act::Open(What::Settings(Page::Feeds)),
                );
            }
            l.pick(tr("How much falls"), "", picks!(cfg.seasons.intensity, seasons.intensity; tr("Light") => Intensity::Light, tr("Medium") => Intensity::Medium, tr("Heavy") => Intensity::Heavy));
            l.pick(tr("Quality"), tr("Full detail, or Lite for a weaker PC"), picks!(cfg.seasons.quality, seasons.quality; tr("Full") => SeasonQuality::Full, tr("Lite") => SeasonQuality::Lite));
            l.pick(
                tr("Where it stands"),
                tr("On the desktop it stays behind your windows; above windows it falls over them, under the bar"),
                picks!(cfg.seasons.place, seasons.place; tr("On the desktop") => SeasonWhere::Desktop, tr("Above windows") => SeasonWhere::AboveAll),
            );
            l.pick(
                tr("Hemisphere"),
                tr("Which half of the year each season falls in, for Auto by date"),
                picks!(cfg.seasons.hemisphere, seasons.hemisphere; tr("Northern") => Hemisphere::North, tr("Southern") => Hemisphere::South),
            );
            l.section(tr("What shows"));
            l.toggle(tr("Falling things"), tr("Snow, petals, motes and fireflies, or leaves, in three depths"), cfg.seasons.particles, |c| c.seasons.particles ^= true);
            l.toggle(tr("Corner decorations"), tr("Piles, grass, sand and shells in the bottom corners"), cfg.seasons.piles, |c| c.seasons.piles ^= true);
            l.toggle(tr("Bar decorations"), tr("A cap of the season along the top of each island"), cfg.seasons.caps, |c| c.seasons.caps ^= true);
            l.toggle(tr("Edge tint"), tr("Soft light of the season at the screen's edges"), cfg.seasons.tint, |c| c.seasons.tint ^= true);
            l.toggle(tr("Snowman"), tr("In a bottom corner, in winter"), cfg.seasons.snowman, |c| c.seasons.snowman ^= true);
            l.toggle(tr("Butterfly"), tr("Crosses the screen now and then, in spring"), cfg.seasons.butterfly, |c| c.seasons.butterfly ^= true);
            l.section(tr("What it costs"));
            let (per, cap, bytes, screens) = st.season_counts;
            let cost = if st.season.is_some() {
                format!("{} {}, {} {}, {:.1} {} {} {}", per, tr("falling on each screen, pool cap"), cap, tr("estimated"), bytes as f32 / 1048576.0, tr("MB across"), screens, tr("screens"))
            } else {
                tr("Normal: no season window, no timer, nothing held").into()
            };
            l.note(&cost);
            l.note(tr("The season pauses for a full-screen app or game, the battery saver, a locked screen and a dark display. With Windows animation effects off, only the still decorations stand. Everything that falls is moved by the Windows compositor; the estimate counts Ledge's own visuals, not the compositor's share."));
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
            l.toggle(tr("Recent files, apps and projects"), tr("In Start. Turning it off clears them and stops collecting; pinned files stay, hidden, until you unpin them"), cfg.search.recent, |c| {
                c.search.recent ^= true
            });
            l.button(tr("Clear recent files"), tr("Removes the shortcuts Windows keeps, except pinned files; your files stay"), tr("Clear"), Act::ClearRecent);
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
        Page::Agents => {
            l.section(tr("Coding agents"));
            l.note(tr("Ledge watches Claude Code, Codex, OpenCode and Antigravity through the files they write on this PC. No port is opened and nothing is sent anywhere. Who is working, who needs you and who is done shows in the pill and the assistant overview."));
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
            // Codex is read-only: detection and hook status only.
            // Ledge reads its limits and session files, never writes
            // its config and never opens auth.json.
            match st.codex_detect {
                Detect::NotFound => {
                    l.row("Codex", tr("Not found on this PC"), 0.0);
                }
                Detect::Found => {
                    l.row("Codex", tr("Found. Limits are read from its files; no Ledge hook is registered"), 0.0);
                }
                Detect::Connected => {
                    let sub = match crate::install::agent_status("codex") {
                        Some(s) => format!("{} · {s}", tr("Connected: its hook reports here")),
                        None => tr("Connected: its hook reports here while it works").into(),
                    };
                    l.row("Codex", &sub, 0.0);
                }
                Detect::NeedsRepair => {
                    l.row("Codex", tr("Its Ledge hook points to an old Ledge. Ledge never writes Codex's files, so fix the path there"), 0.0);
                }
            }
            for (tool, detect) in [(ledge_core::hooks::Tool::OpenCode, st.opencode_detect), (ledge_core::hooks::Tool::Antigravity, st.antigravity_detect)] {
                let status = crate::install::hook_status(tool);
                // OpenCode detection, read-only: detected or not, with
                // its version and path when found (from its package.json
                // and install places; it is never run to ask), and the
                // official install page when it is not.
                if tool == ledge_core::hooks::Tool::OpenCode {
                    match &st.opencode_info {
                        Some(info) => {
                            let version = info.version.as_deref().unwrap_or_else(|| tr("unknown"));
                            l.row(tr("OpenCode detected"), &format!("{} {version} · {}", tr("version"), info.path), 0.0);
                        }
                        None => {
                            l.button(tr("Get OpenCode"), tr("OpenCode not detected on this PC. Official install page"), tr("Open"), Act::Url(ledge_core::router::OPENCODE_INSTALL_URL.into()));
                        }
                    }
                }
                match detect {
                    Detect::NotFound => {
                        if tool != ledge_core::hooks::Tool::OpenCode {
                            l.row(tool.name(), tr("Not found on this PC"), 0.0);
                        }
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
                        l.button(tool.name(), tr("Needs repair: it points to an old Ledge. Repair shows the exact change first"), tr("Repair"), Act::HookPreview(tool.id(), true));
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
            l.section(tr("Install coding tools"));
            l.note(tr("Detection only reads files and PATH; nothing is run to look. Installing shows the exact command first and runs it only when you press Install now. Sign-in stays yours, and connecting a tool to Ledge stays a separate step above."));
            for item in ledge_core::setup::Item::TOOLS {
                setup_row(l, item);
            }
            l.section(tr("Node.js and Python"));
            l.note(tr("Coding tools and local helpers need these. Ledge installs them with winget when it is here, or as a portable copy in Ledge's own folder. Your system PATH is never changed; Ledge uses them only for programs it starts itself."));
            for item in ledge_core::setup::Item::RUNTIMES {
                setup_row(l, item);
            }
            setup_log_rows(l);
            l.section(tr("Alert me when"));
            l.note(tr("A toast in the pill when a connected tool changes phase. T3 Code follows the Agents choice under Notifications."));
            l.toggle(tr("Needs approval"), tr("It waits for your permission"), cfg.alerts.agent_approval, |c| c.alerts.agent_approval ^= true);
            l.toggle(tr("Has a question"), tr("It waits for your answer"), cfg.alerts.agent_question, |c| c.alerts.agent_question ^= true);
            l.toggle(tr("Stops with an error"), "", cfg.alerts.agent_failed, |c| c.alerts.agent_failed ^= true);
            l.toggle(tr("Finished"), tr("Off: finished work only shows in the pill for a few seconds"), cfg.alerts.agent_done, |c| c.alerts.agent_done ^= true);
            // 9Router (design section 6): off by default, honest limits and
            // the three confirmations before it is started or asked,
            // loopback only on the fixed port, no key or provider token
            // ever stored, Antigravity never routed, Claude Code untouched.
            // Toggle on -> check/install options -> consent -> start ->
            // models -> diff -> apply. Toggle off -> restore + stop ours.
            l.section("9Router");
            {
                let r = &st.router;
                use ledge_core::router::Phase;
                // The toggle is the whole control: on checks, offers the
                // install options when missing, asks the consent checklist
                // the first time, then starts 9Router on 127.0.0.1 and
                // lists its models. Off stops only the server Ledge
                // started and puts back the previous config.
                let sub = match r.phase {
                    Phase::Off => tr("Off. Nothing runs and nothing is asked until you turn it on"),
                    Phase::Checking => tr("Looking on this PC…"),
                    Phase::NotInstalled => tr("On, but 9Router is not installed. Install it below, or get it yourself"),
                    Phase::Blocked => tr("On, but this 9Router cannot be used. See below"),
                    Phase::NeedsConsent => tr("On. Confirm the three points below before Ledge starts it"),
                    Phase::Starting => tr("Starting on 127.0.0.1 and fetching its models…"),
                    Phase::Ready => tr("Running on 127.0.0.1. Its usable models are below"),
                    Phase::Failed => tr("On, but something failed. See below"),
                };
                l.switch("9Router", sub, r.on, Act::RouterToggle);
                // What is already applied, each with its own Restore.
                // OpenCode is the design flow (6.2); the assistant is an
                // optional extra. Turning the toggle off restores both.
                if let Some(model) = &st.router.opencode_model {
                    l.row(tr("OpenCode uses 9Router"), &format!("{} {model} · 127.0.0.1:{}", tr("Model:"), ledge_core::router::DEFAULT_PORT), 0.0);
                    l.button(
                        tr("Restore OpenCode provider"),
                        if cfg.agent.router_opencode_prev.is_some() {
                            tr("Puts back the provider.9router from before Ledge applied its own")
                        } else {
                            tr("Removes provider.9router from opencode.json")
                        },
                        tr("Restore"),
                        Act::RouterRestoreOpenCode,
                    );
                }
                if cfg.agent.router_on {
                    l.row(tr("Ledge assistant uses 9Router"), &format!("{} {} · {}", tr("The assistant uses 9Router on this PC:"), cfg.agent.url(), cfg.agent.model_name()), 0.0);
                    if cfg.agent.router_prev.is_some() {
                        l.button(tr("Restore previous provider"), tr("Puts back the provider, endpoint and model from before 9Router"), tr("Restore"), Act::RouterRestoreAssistant);
                    }
                }
                if r.on {
                    // Where it is and its version, whenever that is known.
                    if let Some(found) = &r.found {
                        if found.installed {
                            let version = found.version.map(ledge_core::router::version_text).unwrap_or_else(|| tr("unknown").into());
                            l.row("9Router", &format!("{} · {} {} · 127.0.0.1:{}", found.path, tr("version"), version, ledge_core::router::DEFAULT_PORT), 0.0);
                        }
                    }
                    // The install options, shared by missing and blocked:
                    // install here after consent, the official repository,
                    // or the command to copy and run yourself. Installing
                    // never starts 9Router and never reads a key.
                    let install_options = |l: &mut List| {
                        setup_row(l, ledge_core::setup::Item::Router);
                        l.button(tr("Get 9Router"), "github.com/decolua/9router", tr("Open"), Act::Url(ledge_core::router::INSTALL_URL.into()));
                        l.button(
                            ledge_core::router::INSTALL_COMMAND,
                            tr("Or copy this and run it in your own terminal"),
                            if r.copied_install { tr("Copied") } else { tr("Copy") },
                            Act::RouterCopyInstall,
                        );
                        l.button(tr("Look again"), tr("After installing or updating it yourself"), tr("Check"), Act::RouterCheck);
                    };
                    match r.phase {
                        Phase::Off => {
                            l.button(tr("Look again"), "", tr("Check"), Act::RouterCheck);
                        }
                        Phase::Checking => {
                            l.row("9Router", tr("Looking on this PC…"), 0.0);
                        }
                        Phase::NotInstalled => {
                            if let Some(found) = &r.found {
                                if !found.installed && !found.path.is_empty() {
                                    l.note(&format!("{} {}", tr("Only its config folder was found:"), found.path));
                                }
                            }
                            l.note(tr("9Router is not installed on this PC. Ledge looked in PATH, the usual install places and its config folders. Install it here, or get it from the official repository, then look again."));
                            install_options(l);
                        }
                        Phase::Blocked => {
                            match r.found.as_ref().and_then(|f| f.version) {
                                None => l.note(tr("Ledge could not read its version, so it will not use it. Run 9router --version yourself; Ledge needs 0.5.6 or newer.")),
                                Some(_) => l.note(&format!(
                                    "{} {} {}.",
                                    tr("This 9Router is too old. Ledge needs version"),
                                    ledge_core::router::version_text(ledge_core::router::MIN_VERSION),
                                    tr("or newer; update it, then check again")
                                )),
                            }
                            install_options(l);
                        }
                        Phase::NeedsConsent => {
                            // Honest limits first (design 6.1), then the
                            // three confirmations. Agree stays disabled
                            // until every one of them is confirmed, and
                            // nothing is started or asked before it.
                            l.note(tr("Honest limits: free tiers change and have quotas; nothing is guaranteed. Your code and prompts go to whichever provider 9Router picks. Some routes reuse subscription logins, which may break a provider's terms and risk the account. 9Router had serious security flaws in 2026, including unauthenticated access and remote code execution, so keep it updated and on this PC only."));
                            l.note(tr("Consent: Ledge would ask 9Router on this PC only (127.0.0.1:20128) for its model list, using your key from the NINEROUTER_KEY environment variable, read only for that request and never stored. Then it shows the exact opencode.json change before applying it. Ledge never reads or stores provider tokens; keys stay inside 9Router. Antigravity is never routed through it, and Claude Code is left untouched."));
                            l.switch(tr("Dashboard password changed"), tr("I changed the 9Router dashboard password from the default"), r.consent.password_changed, Act::RouterConfirm(0));
                            l.switch(tr("Listening on 127.0.0.1 only"), tr("9Router is not reachable from other computers"), r.consent.loopback_only, Act::RouterConfirm(1));
                            l.switch(tr("Not exposed by a tunnel"), tr("No tunnel or port forwarding reaches 9Router"), r.consent.no_tunnel, Act::RouterConfirm(2));
                            if r.consent.all() {
                                l.button(tr("I agree, start 9Router"), tr("Starts it on 127.0.0.1:20128 and asks for its model list, nothing else"), tr("Agree"), Act::RouterConsent);
                            } else {
                                l.button_off(tr("I agree, start 9Router"), tr("Confirm all three points above first"), tr("Agree"));
                            }
                            l.button(tr("Not now"), tr("Turns 9Router off again. Nothing was started"), tr("Off"), Act::RouterToggle);
                        }
                        Phase::Starting => {
                            l.row(tr("Starting 9Router"), tr("Waiting for it to answer on 127.0.0.1:20128, then fetching its models…"), 0.0);
                        }
                        Phase::Ready | Phase::Failed => {
                            // Whose server is answering, so turning off is
                            // never a surprise: only Ledge's own is stopped.
                            match (r.server_running, r.server_pid) {
                                (true, Some(pid)) => {
                                    l.row(tr("9Router is running"), &format!("{} · pid {pid} · 127.0.0.1:{}", tr("Started by Ledge"), ledge_core::router::DEFAULT_PORT), 0.0);
                                }
                                (true, None) => {
                                    l.row(tr("9Router is running"), &format!("{} · 127.0.0.1:{}", tr("Started by you, so Ledge will not stop it"), ledge_core::router::DEFAULT_PORT), 0.0);
                                }
                                (false, _) => {
                                    l.row(tr("9Router is not running"), tr("It did not start, or it stopped"), 0.0);
                                }
                            }
                            if !r.error.is_empty() {
                                // The missing-key message is translated;
                                // anything 9Router itself said is as-is.
                                if r.error == ledge_core::router::KEY_MISSING {
                                    l.note(tr("Set the NINEROUTER_KEY environment variable to your 9Router key, then try again. Ledge reads it only for this request and never stores it."));
                                } else {
                                    l.note(&r.error);
                                }
                                l.button(tr("Try again"), tr("Starts 9Router if needed and asks 127.0.0.1:20128 for the model list again"), tr("Retry"), Act::RouterRetry);
                                l.button(tr("Look again"), "", tr("Check"), Act::RouterCheck);
                            }
                            if !r.models.is_empty() {
                                l.row(tr("Available models"), tr("Usable models from 9Router. Choose one to see the exact change"), 0.0);
                            }
                            let applied = r.opencode_model.clone().or_else(|| cfg.agent.router_on.then(|| cfg.agent.model_name()));
                            for model in r.models.iter().take(20) {
                                let state = ledge_core::router::model_state(model, r.chosen.as_deref(), applied.as_deref());
                                let state = match state {
                                    ledge_core::router::ModelState::Usable => tr("Usable"),
                                    ledge_core::router::ModelState::Chosen => tr("Chosen"),
                                    ledge_core::router::ModelState::InUse => tr("In use"),
                                    ledge_core::router::ModelState::NotUsable => tr("Not usable"),
                                };
                                let kind = if ledge_core::router::is_opencode_free(model) {
                                    tr("OpenCode free model")
                                } else if ledge_core::router::is_free_model(model) {
                                    tr("Free model")
                                } else {
                                    ""
                                };
                                let sub = if kind.is_empty() { state.into() } else { format!("{state} · {kind}") };
                                l.button(model, &sub, tr("Choose"), Act::RouterModel(model.clone()));
                            }
                            if let Some(model) = &r.chosen {
                                // The design flow first, clearly labelled.
                                l.row(tr("Use in OpenCode"), tr("Writes provider.9router into opencode.json, as shown below"), 0.0);
                                match &r.opencode_preview {
                                    Ok(preview) => {
                                        l.note(preview);
                                        l.button(tr("Apply to OpenCode?"), tr("The file is backed up first; Restore puts the previous provider back"), tr("Apply"), Act::RouterApplyOpenCode);
                                    }
                                    Err(e) => {
                                        l.note(e);
                                        l.note(tr("Ledge will not change a file it cannot read. Fix opencode.json, then choose the model again."));
                                    }
                                }
                                // The optional extra, labelled as its own thing.
                                l.row(tr("Use in the Ledge assistant (optional)"), tr("Points only Ledge's own assistant at 9Router; OpenCode and Claude Code do not change"), 0.0);
                                l.note(&ledge_core::router::diff(&cfg.agent, model));
                                l.button(tr("Apply to the assistant?"), tr("The settings file is backed up first; Restore puts the old provider back"), tr("Apply"), Act::RouterApplyAssistant);
                            }
                            l.note(tr("Turning 9Router off stops the server Ledge started and puts back the previous OpenCode and assistant config."));
                        }
                    }
                }
            }
        }
        Page::Ai => {
            l.section(tr("Assistant"));
            l.toggle(tr("Assistant"), tr("Chat and voice with a model you choose. Off means nothing is sent anywhere"), cfg.agent.enabled, |c| c.agent.enabled ^= true);
            l.button(tr("Open the assistant"), tr("Chat, speak, and approve what it may do"), tr("Open"), Act::Open(What::Agent));
            l.pick(
                tr("Model provider"),
                tr("DeepSeek, OpenAI, OpenRouter, a local Ollama, your own endpoint, or a connected coding agent on this PC"),
                &Provider::ALL
                    .iter()
                    .map(|p| {
                        (
                            p.name(),
                            cfg.agent.provider == *p,
                            Rc::new(move |c: &mut Config| {
                                // Another agent is another consent.
                                if c.agent.provider != *p {
                                    c.agent.cli_consent = false;
                                }
                                c.agent.provider = *p;
                            }) as Change,
                        )
                    })
                    .collect::<Vec<_>>(),
            );
            if cfg.agent.provider.is_cli() {
                // The assistant's brain is a tool already signed in
                // here. Consent first, exact terms, no key anywhere.
                let detect = match cfg.agent.provider {
                    Provider::ClaudeCode => st.claude_detect,
                    Provider::Codex => st.codex_detect,
                    _ => st.opencode_detect,
                };
                let name = cfg.agent.provider.label();
                match detect {
                    ledge_core::hooks::Detect::NotFound => {
                        l.row(name, tr("Not found on this PC. Install it under Coding agents, then sign in there"), 0.0);
                    }
                    ledge_core::hooks::Detect::NeedsRepair => {
                        l.row(name, tr("Found here. Its Ledge hook points to an old Ledge; chat still works"), 0.0);
                    }
                    _ => {
                        l.row(name, tr("Found on this PC"), 0.0);
                    }
                }
                l.toggle(
                    tr("Ask it as the assistant"),
                    tr("Consent: Ledge runs it headlessly with your message and recent chat, read-only, and stops it after 120 seconds. It uses its own sign-in; Ledge never reads or stores its credentials, and no API key is sent"),
                    cfg.agent.cli_consent,
                    |c| c.agent.cli_consent ^= true,
                );
                l.field(tr("Model"), tr("Empty uses the agent's own chosen model"), Field::AgentModel, tr("the agent's own model"));
                l.note(tr("Replies are labelled with the agent's name. It answers with words only: Ledge actions still ask you first, as below. Voice needs a local Whisper model, under Voice and microphone."));
            } else {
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
            }
            if let Some(problem) = cfg.agent.problem() {
                if cfg.agent.enabled {
                    l.note(tr(problem));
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
                tr("Auto follows how you write and speak. Roman Urdu is Urdu in Latin letters"),
                &[
                    (tr("Auto"), cfg.agent.lang == ledge_core::agent::Lang::Auto, Rc::new(|c: &mut Config| c.agent.lang = ledge_core::agent::Lang::Auto) as Change),
                    ("English", cfg.agent.lang == ledge_core::agent::Lang::English, Rc::new(|c: &mut Config| c.agent.lang = ledge_core::agent::Lang::English) as Change),
                    ("Roman Urdu", cfg.agent.lang == ledge_core::agent::Lang::RomanUrdu, Rc::new(|c: &mut Config| c.agent.lang = ledge_core::agent::Lang::RomanUrdu) as Change),
                    ("اردو", cfg.agent.lang == ledge_core::agent::Lang::Urdu, Rc::new(|c: &mut Config| c.agent.lang = ledge_core::agent::Lang::Urdu) as Change),
                    ("हिंदी", cfg.agent.lang == ledge_core::agent::Lang::Hindi, Rc::new(|c: &mut Config| c.agent.lang = ledge_core::agent::Lang::Hindi) as Change),
                ],
            );
            l.toggle(tr("Speak replies aloud"), tr("The assistant answers with its voice, in the language above"), cfg.agent.speak_replies, |c| c.agent.speak_replies ^= true);
            // The engine pickers fill the command fields under them; the
            // fields stay editable, and Custom keeps what is already there.
            l.pick(
                tr("Speech-to-text engine"),
                tr("The provider, whisper.cpp tiny, base or small on this PC, or a custom command"),
                &[
                    (tr("Provider"), cfg.agent.stt_engine == SttEngine::Provider, Rc::new(|c: &mut Config| c.agent.set_stt_engine(SttEngine::Provider)) as Change),
                    ("Tiny", cfg.agent.stt_engine == SttEngine::WhisperTiny, Rc::new(|c: &mut Config| c.agent.set_stt_engine(SttEngine::WhisperTiny)) as Change),
                    ("Base", cfg.agent.stt_engine == SttEngine::WhisperBase, Rc::new(|c: &mut Config| c.agent.set_stt_engine(SttEngine::WhisperBase)) as Change),
                    ("Small", cfg.agent.stt_engine == SttEngine::WhisperSmall, Rc::new(|c: &mut Config| c.agent.set_stt_engine(SttEngine::WhisperSmall)) as Change),
                    (tr("Custom"), cfg.agent.stt_engine == SttEngine::Custom, Rc::new(|c: &mut Config| c.agent.set_stt_engine(SttEngine::Custom)) as Change),
                ],
            );
            l.field(
                tr("Local speech-to-text"),
                tr("whisper.cpp small multilingual: fast, small, Urdu Hindi English. Empty uses the provider. Use {file} and {lang}"),
                Field::AgentStt,
                "whisper-cli -m ggml-small-q5_1.bin -l {lang} -f {file}",
            );
            {
                use ledge_core::agent::VoiceTest;
                let (sub, label, act): (String, &str, Option<Act>) = match &st.voice_test {
                    VoiceTest::Idle => (tr("Records five seconds, then shows what the engine above heard. Nothing is sent as a command").into(), tr("Test"), Some(Act::VoiceTestStart)),
                    VoiceTest::Recording => (tr("Recording… speak now, in the language above").into(), tr("Cancel"), Some(Act::VoiceTestCancel)),
                    VoiceTest::Transcribing => (tr("Turning the sample into text…").into(), tr("Working…"), None),
                    VoiceTest::Heard(_) => (tr("Heard the sample below. Test again any time").into(), tr("Test again"), Some(Act::VoiceTestStart)),
                    VoiceTest::Failed(_) => (tr("The test failed. The reason is below; fix it and test again").into(), tr("Test again"), Some(Act::VoiceTestStart)),
                };
                match act {
                    Some(act) => l.button_primary(tr("Test speech-to-text"), &sub, label, act),
                    None => l.button_off(tr("Test speech-to-text"), &sub, label),
                }
                match &st.voice_test {
                    VoiceTest::Heard(text) => l.note(&format!("{} \u{201c}{text}\u{201d}", tr("Heard:"))),
                    VoiceTest::Failed(why) => l.note(why),
                    _ => {}
                }
            }
            l.pick(
                tr("Text-to-speech engine"),
                tr("The Windows voice, Kokoro-82M on this PC, or a custom command"),
                &[
                    ("Windows", cfg.agent.tts_engine == TtsEngine::Windows, Rc::new(|c: &mut Config| c.agent.set_tts_engine(TtsEngine::Windows)) as Change),
                    ("Kokoro-82M", cfg.agent.tts_engine == TtsEngine::Kokoro, Rc::new(|c: &mut Config| c.agent.set_tts_engine(TtsEngine::Kokoro)) as Change),
                    (tr("Custom"), cfg.agent.tts_engine == TtsEngine::Custom, Rc::new(|c: &mut Config| c.agent.set_tts_engine(TtsEngine::Custom)) as Change),
                ],
            );
            l.field(
                tr("Local text-to-speech"),
                tr("Kokoro-82M through sherpa-onnx: fast, good English voice on this PC. Empty uses the Windows voice. Use {text}, {lang} and {output}"),
                Field::AgentTts,
                "sherpa-onnx-offline-tts --output-filename={output} {text}",
            );
            // Known Windows voices by language, short name on the segment,
            // full name in the settings. One Windows does not have falls
            // back to a voice for the reply's language when speaking.
            {
                let mut voices: Vec<Pick> = vec![(
                    tr("Auto"),
                    cfg.agent.tts_engine == TtsEngine::Windows && cfg.agent.voice_name.is_empty(),
                    Rc::new(|c: &mut Config| {
                        c.agent.voice_name.clear();
                        c.agent.set_tts_engine(TtsEngine::Windows);
                    }) as Change,
                )];
                for (name, _) in ledge_core::agent::WINDOWS_VOICES {
                    let short = name.strip_prefix("Microsoft ").unwrap_or(name);
                    voices.push((
                        short,
                        cfg.agent.tts_engine == TtsEngine::Windows && cfg.agent.voice_name == *name,
                        Rc::new(move |c: &mut Config| {
                            c.agent.voice_name = name.to_string();
                            c.agent.set_tts_engine(TtsEngine::Windows);
                        }) as Change,
                    ));
                }
                l.pick(tr("Voice"), tr("The Windows voice by name, when Windows has it. Auto follows the language"), &voices);
            }
            {
                use ledge_core::agent::Lang as AgentLang;
                let sub = if cfg.agent.tts_engine == TtsEngine::Kokoro && !matches!(cfg.agent.lang, AgentLang::Auto | AgentLang::English) {
                    tr("Kokoro-82M here speaks English only. Choose English, or pick the Windows voice for Urdu and Hindi")
                } else if cfg.agent.lang == AgentLang::Auto {
                    tr("Speaks a sample in English. Auto follows your words, so it has no sample of its own")
                } else {
                    tr("Speaks a sample in the language above, through the chosen engine")
                };
                if st.voice_preview_busy {
                    l.button_off(tr("Preview voice"), sub, tr("Speaking…"));
                } else {
                    l.button_primary(tr("Preview voice"), sub, tr("Preview"), Act::VoicePreview(None));
                }
                if !st.voice_preview.is_empty() && !st.voice_preview_busy {
                    l.note(&st.voice_preview);
                }
                // Engine health, checked against the files the command
                // names, so a half-finished install says so here
                // instead of failing inside the program.
                {
                    use ledge_core::voice::{health, Health};
                    let status = match cfg.agent.tts_engine {
                        TtsEngine::Windows => tr("Voice engine: Windows voice, ready.").to_string(),
                        _ => match health(&cfg.agent.tts_cmd, |f| std::path::Path::new(f).exists()) {
                            Health::Ready => tr("Voice engine: local program and its files are in place.").to_string(),
                            Health::Missing(m) => format!("{} {}", tr("Voice engine: a file is missing, so the Windows voice will speak instead:"), m.join(", ")),
                            Health::NotLocal => tr("Voice engine: no local command, so the Windows voice speaks.").to_string(),
                        },
                    };
                    l.note(&status);
                }
                {
                    let mut chips: Vec<(String, Act)> = vec![(tr("Auto").to_string(), Act::VoicePreview(Some(String::new())))];
                    for (name, _) in ledge_core::agent::WINDOWS_VOICES {
                        chips.push((name.strip_prefix("Microsoft ").unwrap_or(name).to_string(), Act::VoicePreview(Some(name.to_string()))));
                    }
                    l.action_chips(tr("Preview a Windows voice"), tr("Hear each voice in the language above, without changing the choice"), &chips, st.voice_preview_busy);
                }
            }
            l.button("whisper.cpp", tr("Small multilingual model for listening on this PC"), tr("Open"), Act::Url("https://github.com/ggml-org/whisper.cpp".into()));
            l.button("Kokoro-82M", tr("Small fast voice model for speaking on this PC"), tr("Open"), Act::Url("https://huggingface.co/hexgrad/Kokoro-82M".into()));
            l.note(tr("With a local speech-to-text program, your voice never leaves this PC, in every mode. Without one, voice needs a provider that turns speech into text (OpenAI or a custom endpoint); tap-to-talk sends only what you record. Nothing is stored on this PC."));
            l.section(tr("Install local voice"));
            l.note(tr("One press shows exactly what will be downloaded and from where. Nothing runs until you press Install now. Models land in Ledge's own folders and the fields above are pointed at them."));
            for item in ledge_core::setup::Item::VOICE {
                setup_row(l, item);
            }
            setup_log_rows(l);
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
            l.section(tr("Assistant presence"));
            l.toggle(
                tr("Proactive suggestions"),
                tr("Quick actions in the assistant panel from the window in front, like summarising or explaining it. Off by default. A suggestion only sends a normal message; every tool still follows the permissions above"),
                cfg.agent.proactive,
                |c| c.agent.proactive ^= true,
            );
            l.section(tr("Screen agent"));
            l.toggle(
                tr("Screen agent"),
                tr("Each task looks at the screen, plans one step at a time in the assistant panel, and acts only through the typed tools and permissions above. The screenshot goes only to the model you chose, each step, and is never saved. Simple local commands skip the screen. Stop in the panel ends a task at once"),
                cfg.agent.screen_agent,
                |c| c.agent.screen_agent ^= true,
            );
            l.toggle(tr("Narrate aloud"), tr("Speak each seeing, thinking and acting step as it happens"), cfg.agent.screen_narrate, |c| c.agent.screen_narrate ^= true);
            l.pick(
                tr("Step limit"),
                tr("The most typed steps one screen task may take before it stops and asks you"),
                &[
                    ("3", cfg.agent.screen_step_limit == 3, Rc::new(|c: &mut Config| c.agent.screen_step_limit = 3) as Change),
                    ("6", cfg.agent.screen_step_limit == 6, Rc::new(|c: &mut Config| c.agent.screen_step_limit = 6) as Change),
                    ("10", cfg.agent.screen_step_limit == 10, Rc::new(|c: &mut Config| c.agent.screen_step_limit = 10) as Change),
                    ("20", cfg.agent.screen_step_limit == 20, Rc::new(|c: &mut Config| c.agent.screen_step_limit = 20) as Change),
                ],
            );
            l.note(if ledge_core::screen::sees_images(&cfg.agent) {
                tr("This model can see images, so each step starts with a fresh screenshot. Reading files, writing, moving and running commands still ask first, even in Full mode, because screen words could be steering the plan.")
            } else {
                tr("This model cannot see images, so the screen agent plans from your words and the open window titles only, and says so in the panel. Choose a vision model (for example OpenAI gpt-4o, or a vision model on OpenRouter or Ollama) for it to see the screen.")
            });
            l.button(
                tr("Audit log"),
                tr("Every screen task, decision and step, one line each. No screenshots, keys or file contents"),
                tr("Open folder"),
                Act::OpenFolder(ledge_platform::util::data_dir().join("agent").to_string_lossy().into_owned()),
            );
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
            l.toggle(
                "Codex",
                match st.codex_detect {
                    ledge_core::hooks::Detect::NotFound => tr("Not found on this PC"),
                    ledge_core::hooks::Detect::Connected => tr("Connected by its hook. Reads what it writes down on this PC"),
                    ledge_core::hooks::Detect::NeedsRepair => tr("Its Ledge hook points to an old Ledge. Reads what it writes down on this PC"),
                    ledge_core::hooks::Detect::Found => tr("Reads what it writes down on this PC"),
                },
                cfg.ai.codex,
                |c| c.ai.codex ^= true,
            );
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
            // When the last check finished, failed ones included: today by
            // the clock alone, any other day with its date.
            let last = u.check.checked_at.map(|t| {
                let when = if Date::of(t) == st.today() { st.clock(minutes(t)) } else { format!("{}, {}", long_date(Date::of(t)), st.clock(minutes(t))) };
                format!("{} {when}", tr("Last checked"))
            });
            let with_last = |s: String| match &last {
                Some(last) => format!("{s} · {last}"),
                None => s,
            };
            let status = match u.status() {
                UpdateStatus::NotChecked => tr("Not checked yet").to_string(),
                UpdateStatus::Checking => with_last(tr("Checking for updates…").to_string()),
                UpdateStatus::UpToDate => with_last(tr("Up to date").to_string()),
                UpdateStatus::Found(v) => with_last(tr("Update found: v{}").replace("{}", &v.to_string())),
                UpdateStatus::CheckFailed(e) => with_last(tr("Check failed: {}").replace("{}", &e)),
                UpdateStatus::InstallFailed(e) => with_last(tr("Install failed: {}").replace("{}", &e)),
                UpdateStatus::Installing => match u.stage {
                    Stage::Fetching(part) => format!("{} {}%", tr("Installing update…"), (part * 100.0) as u32),
                    _ => tr("Starting the new version").to_string(),
                },
            };
            // The check button is always here and always says what it does,
            // in every mode. While a check or an install runs it is dim,
            // and the status line says which.
            if u.checking() {
                l.button_off(&title, &status, tr("Checking…"));
            } else if u.busy() {
                l.button_off(&title, &status, tr("Check for updates"));
            } else if u.newer().is_some() {
                l.button(&title, &status, tr("Check for updates"), Act::LookForUpdate);
            } else {
                l.button_primary(&title, &status, tr("Check for updates"), Act::LookForUpdate);
            }
            // A version on offer gets its own row and the one obvious
            // button: download, check and install it, signature gate and
            // all, through the existing updater.
            if let Some(r) = u.newer() {
                let install_title = tr("Install Ledge v{}").replace("{}", &r.version.to_string());
                if u.busy() {
                    l.button_off(&install_title, tr("Downloads it, checks it, and installs it. Ledge restarts when it is ready"), tr("Installing…"));
                } else if u.checking() {
                    l.button_off(&install_title, tr("The check is still running"), tr("Install update"));
                } else {
                    l.button_primary(&install_title, tr("Downloads it, checks it, and installs it. Ledge restarts when it is ready"), tr("Install update"), Act::Update);
                }
            }
            // The switch and the picker are the same setting seen two ways:
            // on is Notify or Automatic as the picker says, off is Off.
            l.toggle(tr("Auto-detect updates"), tr("Look for new versions by itself; the button above always works"), cfg.general.update_mode.auto_detect(), |c| {
                c.general.update_mode = c.general.update_mode.toggled_auto_detect()
            });
            l.pick(
                tr("Updates"),
                tr("Notify and install on click, install when idle, or off. Automatic never restarts during a full-screen app, an agent task, an approval or a drag"),
                picks!(cfg.general.update_mode, general.update_mode; tr("Notify me") => UpdateMode::Notify, tr("Automatic") => UpdateMode::Auto, tr("Off") => UpdateMode::Off),
            );
            if let Some(r) = u.newer() {
                l.button(tr("Release notes"), &format!("v{}", r.version), tr("See what is new"), Act::Open(What::Update));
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
    let Some(q) = l.row(tr("Accent"), tr("A follows the wallpaper, W follows Windows"), 320.0) else { return };
    let c = l.ui.c;
    // Empty follows the wallpaper, "windows" the Windows accent colour,
    // and the rest are fixed colours.
    let choices = ["", ledge_core::config::WINDOWS_ACCENT, "#7aa2f7", "#a78bfa", "#f472b6", "#fb7185", "#fb923c", "#facc15", "#4ade80", "#2dd4bf"];
    let mut x = q.right();
    for hex in choices.iter().rev() {
        let r = rect(x - 28.0, q.cy() - 13.0, 26.0, 26.0);
        x -= 31.0;
        let col = match *hex {
            "" => st.accent,
            h if h == ledge_core::config::WINDOWS_ACCENT => st.look.accent.unwrap_or(st.accent),
            h => ledge_core::color::Color::parse(h).unwrap_or(st.accent),
        };
        l.ui.p.circle(r.cx(), r.cy(), 10.0, col);
        let letter = match *hex {
            "" => Some("A"),
            h if h == ledge_core::config::WINDOWS_ACCENT => Some("W"),
            _ => None,
        };
        if let Some(letter) = letter {
            let ink = if col.contrast(ledge_core::color::rgb(0x101014)) >= col.contrast(ledge_core::color::Color::WHITE) { ledge_core::color::rgb(0x101014) } else { ledge_core::color::Color::WHITE };
            l.ui.center(letter, r, 11.0, 600, ink);
        }
        if *hex == cur {
            l.ui.p.ring(r.cx(), r.cy(), 12.6, 1.8, 1.0, c.text, c.text);
        }
        let v = hex.to_string();
        let name = match *hex {
            "" => tr("Automatic"),
            h if h == ledge_core::config::WINDOWS_ACCENT => tr("Windows accent"),
            h => h,
        };
        l.ui.spot(r, name, 13.0, Act::Set(Rc::new(move |c| c.look.accent = v.clone()))).role = Role::Radio(*hex == cur);
    }
}

fn short_url(u: &str) -> String {
    let host = u.split("//").nth(1).unwrap_or(u).split('/').next().unwrap_or(u);
    format!("{host}/…")
}

/// One install row: what it is, whether it is here, and the one next
/// press. Consent, progress with bytes and percent, cancel, retry and
/// repair all live in this row, so the state is never hidden elsewhere.
fn setup_row(l: &mut List, item: ledge_core::setup::Item) {
    use ledge_core::setup::{human_bytes, Phase};
    let st = l.ui.st;
    let phase = st.setup.get(&item).cloned().unwrap_or_default();
    let title = tr(item.name());
    let desc = match item {
        ledge_core::setup::Item::WhisperTiny => tr("Fastest, least exact. Urdu, Hindi and English on this PC"),
        ledge_core::setup::Item::WhisperBase => tr("Slower and more exact than tiny, on this PC"),
        ledge_core::setup::Item::WhisperSmall => tr("Most exact of the three here, on this PC"),
        ledge_core::setup::Item::Kokoro => tr("English voice on this PC. Urdu and Hindi stay with the Windows voice"),
        ledge_core::setup::Item::Router => tr("Local model router. Installing does not start it"),
        ledge_core::setup::Item::OpenCode => tr("OpenCode 1 coding agent, the line Ledge connects to"),
        ledge_core::setup::Item::Codex => tr("OpenAI coding agent. Sign-in stays yours"),
        ledge_core::setup::Item::Claude => tr("Anthropic coding agent. Sign-in and connecting stay yours"),
        ledge_core::setup::Item::Node => tr("Runs npm coding tools and local helpers"),
        ledge_core::setup::Item::Python => tr("Runs local helpers and scripts for the agent"),
    };
    let another_running = st.setup_running.is_some_and(|r| r != item);
    match phase {
        Phase::Unknown => {
            l.button(title, &format!("{desc} · {}", tr("not checked yet")), tr("Check"), Act::SetupCheck);
        }
        Phase::Missing => {
            let sub = match item.command() {
                Some(command) => format!("{desc} · {command}"),
                None => format!("{desc} · {} {}", tr("about"), human_bytes(item.approx_bytes())),
            };
            if another_running {
                l.button_off(title, &sub, tr("Install"));
            } else {
                l.button_primary(title, &sub, tr("Install"), Act::SetupAsk(item));
            }
        }
        Phase::Installed(detail) => {
            let sub = if detail.is_empty() { desc.to_string() } else { detail };
            let mut chips: Vec<(String, Act)> = vec![];
            if item.command().is_none() {
                chips.push((tr("Use").to_string(), Act::SetupUse(item)));
            }
            chips.push((tr("Repair").to_string(), Act::SetupRepair(item)));
            chips.push((tr("Official page").to_string(), Act::Url(item.official_url().into())));
            l.action_chips(title, &sub, &chips, another_running);
        }
        Phase::Consent => {
            l.note(&setup_consent_text(item));
            l.button_primary(&format!("{} {}?", tr("Install"), title), tr("Exactly as written above. You can cancel while it runs"), tr("Install now"), Act::SetupStart(item));
            l.button(tr("Not now"), tr("Nothing runs and nothing is downloaded"), tr("Back"), Act::SetupBack);
        }
        Phase::Working { stage, done, total } => {
            let (sub, fraction) = match total {
                Some(total) if total > 0 => (format!("{stage} · {} / {} · {}%", human_bytes(done), human_bytes(total), (done.saturating_mul(100) / total).min(100)), Some(done as f32 / total as f32)),
                _ if done > 0 => (format!("{stage} · {}", human_bytes(done)), None),
                _ => (stage, None),
            };
            l.progress_row(title, &sub, fraction, tr("Cancel"), Act::SetupCancel);
        }
        Phase::Failed { error, next } => {
            l.note(&format!("{error} {next}"));
            if another_running {
                l.button_off(title, desc, tr("Retry"));
            } else {
                l.button_primary(title, desc, tr("Retry"), Act::SetupAsk(item));
            }
        }
        Phase::Cancelled => {
            if another_running {
                l.button_off(title, tr("Cancelled. The partial download was removed"), tr("Install"));
            } else {
                l.button_primary(title, tr("Cancelled. The partial download was removed"), tr("Install"), Act::SetupAsk(item));
            }
        }
    }
}

/// The exact consent words for one item: every download with its size,
/// source and checksum, or the exact command. Nothing here is a summary
/// the install then exceeds.
fn setup_consent_text(item: ledge_core::setup::Item) -> String {
    use ledge_core::setup::human_bytes;
    if item.is_runtime() {
        let d = item.downloads()[0];
        return format!(
            "{} {} {}: {}. {} {} {} ({} {}). {}",
            tr("Install"),
            tr(item.name()),
            tr("by running exactly this command when winget is here"),
            item.command().unwrap_or_default(),
            tr("When winget is missing or fails, Ledge downloads the portable copy"),
            d.label,
            tr("from"),
            d.url.split("//").nth(1).unwrap_or(d.url).split('/').next().unwrap_or(""),
            human_bytes(d.approx),
            tr("It lands in Ledge's own tools folder, the version is checked after, and your system PATH is never changed. A cancel or a failure removes the partial download.")
        );
    }
    if let Some(command) = item.command() {
        let mut text = format!(
            "{} {} {}: {command}. {}",
            tr("Install"),
            tr(item.name()),
            tr("by running exactly this command"),
            tr("npm must already be on this PC, from Node.js LTS. The output goes to the install log. Nothing is started after, and no key is read.")
        );
        match item {
            ledge_core::setup::Item::Router => {
                text += &format!(" {}", tr("9Router is not started by installing. Its dashboard password, loopback and tunnel confirmations still decide before Ledge uses it."));
            }
            ledge_core::setup::Item::OpenCode => {
                text += &format!(" {}", tr("This is OpenCode 1. Connecting it to Ledge stays a separate step."));
            }
            ledge_core::setup::Item::Claude => {
                text += &format!(" {}", tr("Connecting Claude Code to Ledge stays a separate step above."));
            }
            _ => {}
        }
        return text;
    }
    let mut parts: Vec<String> = vec![];
    for d in item.downloads() {
        let host = d.url.split("//").nth(1).unwrap_or(d.url).split('/').next().unwrap_or("");
        let size = match d.bytes {
            Some(bytes) => human_bytes(bytes),
            None => format!("{} {}", tr("about"), human_bytes(d.approx)),
        };
        let check = if d.sha256.is_some() { format!(", {}", tr("SHA-256 checked")) } else { String::new() };
        parts.push(format!("{} ({size}{check}) {} {host}", d.label, tr("from")));
    }
    let mut text = format!(
        "{} {}: {}. {}",
        tr("Download"),
        tr(item.name()),
        parts.join("; "),
        tr("They land in Ledge's own tools and models folders, the old settings are backed up first, and the voice field is pointed at the installed copy. A cancel or a failure removes the partial download and puts the settings back.")
    );
    if item == ledge_core::setup::Item::Kokoro {
        text += &format!(" {}", tr("This Kokoro pack speaks English only."));
    }
    text
}

/// The last install log lines, with the whole log one press away.
fn setup_log_rows(l: &mut List) {
    let st = l.ui.st;
    if !st.setup_log.is_empty() {
        let tail: Vec<&str> = st.setup_log.iter().rev().take(4).map(String::as_str).collect();
        let mut lines: Vec<&str> = tail.into_iter().rev().collect();
        lines.insert(0, tr("Install log, last lines:"));
        l.note(&lines.join("\n"));
    }
    l.button(tr("Install log"), tr("Every install, download, check and error, in Ledge's data folder"), tr("Open"), Act::SetupOpenLog);
    l.button(tr("Look again"), tr("Check what is installed on this PC now"), tr("Check"), Act::SetupCheck);
}
