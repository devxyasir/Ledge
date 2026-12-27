//! The mouse and the keyboard.
use crate::acts::At;
use crate::app::{App, Tick};
use crate::overlay::{Cargo, Panel, Side, Slot};
use crate::state::*;
use crate::surface::{BarHit, Cx, Place, Poke, Surface};
use crate::ui::Role;
use crate::uia::Ask;
use crate::views::topic;
use crate::views::widgets::preview_plan;
use crate::win::{self, Button, Ev};
use ledge_core::config::Island;
use ledge_core::edit::{Move, TextBox};
use ledge_core::i18n::tr;
use ledge_core::layout::{drop_index, move_item, nearest_slot};
use ledge_core::{rect, Rect};
use ledge_platform::{audio, clipboard, keys, util, wins};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// What the held mouse button is doing. Screens are given by their input window.
pub enum Grab {
    None,
    /// Pressed on a place; it counts when released on the same one.
    Press {
        win: isize,
        slot: Slot,
        place: Place,
        label: String,
        button: Button,
        x: f32,
        y: f32,
        drag: Option<String>,
        take: Option<Take>,
    },
    /// The slider and its box, and whether it is one of the thick ones.
    Slide(Slide, Rect, bool),
    Text(Field, Slot),
    /// An app being moved along the bar.
    App(String, isize),
    /// A preview card being dragged to a new place in its panel.
    /// `x`/`y` are where it was pressed, `card` where it stood then,
    /// `from` the place it started in; all in screen units but `from`.
    Preview {
        win: isize,
        place: Place,
        hwnd: isize,
        x: f32,
        y: f32,
        from: usize,
        card: Rect,
    },
    Island(Island),
    /// A window hanging on the pointer by its picture.
    Window,
    /// Pressed on the line in the corner; letting go there shows the desktop.
    Desktop,
    /// Dragging a scrollbar thumb; `dy` is where down the thumb it was
    /// grabbed, in page units from its top.
    ScrollThumb {
        slot: Slot,
        dy: f32,
    },
    /// Holding a scrollbar arrow down; it steps again while held.
    ScrollArrow {
        win: isize,
        slot: Slot,
        dir: i8,
    },
    /// Pressed on the empty track; the page already turned.
    ScrollTrack,
}

/// Pointer travel that turns a click into a drag.
const APP_DRAG: f32 = 5.0;
const ISLAND_DRAG: f32 = 9.0;
const TAKE_DRAG: f32 = 6.0;
/// A click on a preview may be a hurried one.
const WINDOW_DRAG: f32 = 14.0;
/// How far one notch of the wheel scrolls.
const NOTCH: f32 = 92.0;

impl App {
    fn index(&self, win: isize) -> Option<usize> {
        self.screens.iter().position(|s| s.input == win)
    }

    pub fn input(&mut self, e: Ev) {
        match e {
            Ev::Move(h, x, y) => self.moved(h, x, y),
            Ev::Leave(h) => {
                // Automatic checks only pretend to have a pointer, so Windows says it is not here.
                if matches!(self.grab, Grab::None) && !self.run.hands_off {
                    if let Some(n) = self.index(h) {
                        self.point(n, None);
                    }
                }
            }
            Ev::Press(h, b, x, y) => self.press(h, b, x, y),
            Ev::Release(h, b, x, y) => self.release(h, b, x, y),
            // Letting go ourselves also reports this, perhaps after the next press.
            Ev::Lost if !win::captured() => self.let_go(),
            Ev::Wheel(h, d, x, y) => self.wheel(h, d, x, y),
            Ev::Key(k) => self.key_down(k),
            Ev::Char(c) => self.typed(c),
            _ => {}
        }
    }

    // The mouse.

    /// The pointer moved on screen `n`; if the bar is away, see whether it is being called.
    fn at_the_edge(&mut self, n: usize) {
        // What is full screen has the edge to itself: a video has buttons there, and in a game the
        // pointer goes anywhere without being seen.
        if self.screens[n].side == Side::Here || self.waiting(Tick::Reveal) || self.covered.contains(&self.screens[n].m.id) {
            return;
        }
        let x = self.screens[n].point(self.last.0 - self.screens[n].m.x, 0).0;
        self.screens[n].touched(&self.st, self.motion, x);
        self.after(Tick::Reveal, 30);
    }
    fn moved(&mut self, h: isize, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        let pos = (self.screens[n].m.x + x, self.screens[n].m.y + y);
        self.last = pos;
        if self.switch_cursor.is_some() && pointer_moved(&mut self.switch_cursor, pos) && matches!(self.hover, Some((_, Slot::Sheet, _))) {
            // Re-evaluate hover if a synthetic move already cached the spot under the still cursor.
            self.hover = None;
        }
        if matches!(self.grab, Grab::Window) {
            return self.haul();
        }
        self.at_the_edge(n);
        let (x, y) = self.screens[n].point(x, y);
        // Where the pointer is, even while a grab keeps hover from
        // following it: the preview drop's grace reads this.
        self.pointer = Some((h, x, y));
        match &self.grab {
            Grab::None => {
                self.point(n, Some((x, y)));
                self.point_clip();
            }
            Grab::Press { slot, place, x: px, y: py, take: Some(take), button: Button::Left, .. } => {
                if (x - px).hypot(y - py) > TAKE_DRAG {
                    let (take, slot, place, scale) = (take.clone(), *slot, *place, self.screens[n].scale);
                    self.grab = Grab::None;
                    self.squeeze(n, slot, false);
                    self.feel(n, slot, place, None);
                    self.point(n, None);
                    match take {
                        Take::Stash(id) => self.take_out(id, scale),
                        Take::File(path) => self.take_file_out(path, scale),
                    }
                }
            }
            Grab::Press { slot, place, x: px, y: py, drag, button, .. } => {
                let far = (x - px).hypot(y - py);
                if *button != Button::Left {
                    return;
                }
                match (slot, drag.clone()) {
                    (Slot::Bar(Island::Apps), Some(key)) if far > APP_DRAG => {
                        let place = *place;
                        self.hide_tip();
                        self.feel(n, Slot::Bar(Island::Apps), place, None);
                        self.grab = Grab::App(key, h);
                        self.drag_app(n, x);
                    }
                    (Slot::Bar(i), None) if far > ISLAND_DRAG && *i != Island::Pill && self.shown.panel.is_none() => {
                        let i = *i;
                        let place = *place;
                        self.hide_tip();
                        self.squeeze(n, Slot::Bar(i), false);
                        self.feel(n, Slot::Bar(i), place, None);
                        self.grab = Grab::Island(i);
                        self.drag_island(n, i, x);
                    }
                    (Slot::Pop, None) if far > WINDOW_DRAG && matches!(self.panel(), Some(What::Windows(_))) => {
                        let (place, px, py) = (*place, *px, *py);
                        // Only a card itself drags: its close button is
                        // another spot, and pressing that never starts one.
                        let Some((Act::Window(win), r)) = self.screens[n].spot(Slot::Pop, place).map(|(s, r)| (s.act.clone(), r)) else { return };
                        let Some(What::Windows(group)) = self.panel().cloned() else { return };
                        self.feel(n, Slot::Pop, place, None);
                        // A drag inside the panel is a new place among
                        // its siblings, down to another row as much as
                        // sideways; a sideways drag that leaves the
                        // panel still reorders, the card held at its
                        // edge. Only a drag up or down out of the
                        // panel takes the window out, as it always
                        // has. One window has nowhere to reorder to,
                        // so it is taken out either way. Crossing the
                        // threshold neither focuses the window nor
                        // closes the panel: it only takes the card.
                        let inside = self.screens[n].surface(Slot::Pop).is_some_and(|pop| {
                            let pop = pop.rect;
                            x >= pop.x && x <= pop.right() && y >= pop.y && y <= pop.bottom()
                        });
                        if (inside || (x - px).abs() >= (y - py).abs()) && self.start_preview(h, place, group, win, (px, py), r) {
                            self.drag_preview(n, x, y);
                        } else {
                            self.haul_out(n, win, px, py, r);
                        }
                    }
                    (Slot::Sheet, Some(key)) if key == "games-resize" && far > 3.0 => {
                        let (px, py) = (*px, *py);
                        let (w, h) = self.st.games.win_size;
                        self.st.games.win_size = ((w + x - px).clamp(640.0, 1400.0), (h + y - py).clamp(500.0, 1000.0));
                        if let Grab::Press { x: gx, y: gy, .. } = &mut self.grab {
                            *gx = x;
                            *gy = y;
                        }
                        self.dirty |= topic::VIEW;
                    }
                    (Slot::Sheet, Some(key)) if key == "games" && far > 3.0 => {
                        // Dragging the game window: the offset follows
                        // the pointer from where it was pressed, and
                        // the overlay keeps it on the screen.
                        let (px, py) = (*px, *py);
                        let base = self.st.games.offset;
                        self.st.games.offset = (base.0 + x - px, base.1 + y - py);
                        // Rebase so the next move adds only its own step.
                        if let Grab::Press { x: gx, y: gy, .. } = &mut self.grab {
                            *gx = x;
                            *gy = y;
                        }
                        self.dirty |= topic::VIEW;
                    }
                    _ => {}
                }
            }
            Grab::Preview { .. } => self.drag_preview(n, x, y),
            Grab::Slide(s, r, thick) => {
                let (s, r, thick) = (s.clone(), *r, *thick);
                self.slide(&s, r, thick, x);
            }
            Grab::Text(f, slot) => {
                let (f, slot) = (*f, *slot);
                self.place_caret(n, slot, f, x, true);
            }
            Grab::App(..) => self.drag_app(n, x),
            Grab::Island(i) => {
                let i = *i;
                self.drag_island(n, i, x);
            }
            Grab::ScrollThumb { slot, dy } => {
                let (slot, dy) = (*slot, *dy);
                if let Some(r) = self.screens[n].surface(slot).map(|s| s.rect) {
                    let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.drag_thumb(cx, &s.what.clone(), y - r.y - dy));
                }
            }
            Grab::Window | Grab::Desktop | Grab::ScrollArrow { .. } | Grab::ScrollTrack => {}
        }
    }

    /// The window on the pointer follows it, and where it would go is marked.
    pub fn haul(&mut self) {
        let Some(mut c) = self.shown.cargo else { return };
        // The keyboard belongs to another program, so nobody tells us about its keys.
        self.later(Tick::Haul, 60);
        if util::pressed(VK_ESCAPE) || !wins::exists(c.win) {
            win::capture(None);
            return self.let_go();
        }
        c.at = self.last;
        let (x, y) = c.at;
        let glass = |s: &crate::overlay::Overlay| {
            let (x, y) = s.point(x - s.m.x, y - s.m.y);
            s.hit(&self.st, x, y).is_some()
        };
        let back = c.home.contains(x as f32, y as f32) || self.screens.iter().any(glass);
        c.to = if back { None } else { wins::landing(c.win, x, y) };
        self.shown.cargo = Some(c);
        if self.dirty == 0 {
            // Nothing else has changed, so there is no need to look at everything.
            self.aside();
            for s in &mut self.screens {
                if s.haul(&self.st, self.motion, Some(&c), 0).is_err() {
                    self.dirty |= topic::VIEW;
                }
            }
        }
    }
    fn drop_window(&mut self) {
        self.dirty |= topic::VIEW;
        let Some((win, to)) = self.shown.cargo.take().and_then(|c| Some((c.win, c.to?))) else { return };
        if wins::move_to(win, &to) {
            if !self.run.hands_off {
                wins::front(win);
            }
            self.after(Tick::Windows, 200);
        } else {
            self.say(tr("This window stays where it is"), tr("It runs as administrator, so Windows does not let others move it."));
        }
    }

    /// Whether a preview card is being held, from the press that may
    /// become a drag to the drop: while it is, hover leaving the
    /// panel must not close it.
    fn preview_held(&self) -> bool {
        self.st.preview_drag.is_some() || matches!(self.grab, Grab::Preview { .. }) || matches!(&self.grab, Grab::Press { slot: Slot::Pop, .. }) && matches!(self.panel(), Some(What::Windows(_)))
    }
    /// The drop's short grace: the panel stays open a little after
    /// the card is let go, even with the pointer outside it, and
    /// pointing back at it (or at its app) cancels the leaving.
    fn preview_grace(&mut self) {
        if self.soft && matches!(self.panel(), Some(What::Windows(_))) {
            self.preview_grace_until = Some(Instant::now() + Duration::from_millis(600));
            self.later(Tick::Unhover, 600);
            // Where the pointer stands now decides: inside, the
            // grace is cancelled at once; outside, it runs.
            if let Some((win, x, y)) = self.pointer {
                if let Some(n) = self.index(win) {
                    self.hover = None;
                    self.point(n, Some((x, y)));
                }
            }
        }
    }
    /// Take a preview card by the pointer to move it among its
    /// siblings. `false` when there is nothing to reorder. The panel
    /// is pinned open for the whole drag: no hover-out closes it, and
    /// taking the card neither focuses its window nor closes anything.
    fn start_preview(&mut self, win: isize, place: Place, group: String, hwnd: isize, at: (f32, f32), card: Rect) -> bool {
        let plan = preview_plan(&self.st, &group);
        let order = plan.order;
        let Some(from) = order.iter().position(|h| *h == hwnd).filter(|_| order.len() > 1) else { return false };
        self.hide_tip();
        self.cancel(Tick::Unhover);
        self.preview_grace_until = None;
        let slot = plan.layout.slots[from];
        self.st.preview_drag = Some(PreviewDrag { group: group.clone(), hwnd, order, x: slot.x, y: slot.y });
        self.grab = Grab::Preview { win, place, hwnd, x: at.0, y: at.1, from, card };
        true
    }
    /// The held card follows the pointer; the others shift to the
    /// places they would take. Dragging it well out of the panel
    /// upwards or downwards takes the window out instead, as before;
    /// sideways, however far, the panel stays pinned open.
    fn drag_preview(&mut self, n: usize, x: f32, y: f32) {
        let Grab::Preview { hwnd, x: px, y: py, from, card, .. } = self.grab else { return };
        // Pinned: nothing scheduled before the drag, or by the
        // pointer leaving, may close the panel under the held card.
        self.cancel(Tick::Unhover);
        let Some(pop) = self.screens[n].surface(Slot::Pop).map(|s| s.rect) else { return };
        let (lx, ly) = (x - pop.x, y - pop.y);
        if ly < -40.0 || ly > pop.h + 40.0 {
            return self.haul_out(n, hwnd, px, py, card);
        }
        // The plan as it stands with the order the drag has reached:
        // slots follow the chosen card size and profile grouping.
        let plan = preview_plan(&self.st, &self.st.preview_drag.as_ref().map(|d| d.group.clone()).unwrap_or_default());
        let Some(d) = &mut self.st.preview_drag else { return };
        if let Some(cur) = d.order.iter().position(|h| *h == hwnd) {
            // Grouped by profile, a card only trades places inside
            // its own profile; ungrouped, every slot is allowed.
            let group = plan.group_of(cur);
            let allowed: Vec<bool> = (0..plan.layout.slots.len()).map(|n| plan.group_of(n) == group).collect();
            if let Some(to) = nearest_slot(&plan.layout.slots, &allowed, lx, ly) {
                move_item(&mut d.order, cur, to);
            }
        }
        // The card itself stays in the panel, however far the pointer goes.
        let first = plan.layout.slots.first().map_or(13.0, |r| r.x);
        let last = plan.layout.slots.iter().map(|r| r.x).fold(first, f32::max);
        let home = plan.layout.slots.get(from).map_or(first, |r| r.x);
        d.x = (home + (x - px)).clamp(first, last);
        let top = plan.layout.slots.first().map_or(13.0, |r| r.y);
        let bottom = plan.layout.slots.iter().map(|r| r.y).fold(top, f32::max);
        let home_y = plan.layout.slots.get(from).map_or(top, |r| r.y);
        d.y = (home_y + (y - py)).clamp(top, bottom);
        self.dirty |= topic::APPS;
    }
    /// Let go of a preview card: the order it stands in is remembered
    /// for this app or group while its windows live, so the position
    /// sticks, and the panel gets its short grace before hover can
    /// close it again.
    fn drop_preview(&mut self) {
        if let Some(d) = self.st.preview_drag.take() {
            self.st.preview_order.insert(d.group, d.order);
        }
        self.dirty |= topic::APPS;
        self.preview_grace();
    }
    /// Never mind: the card goes back to the order it had, and the
    /// panel stays for the same grace as after a drop.
    fn cancel_preview(&mut self) {
        if let Grab::Preview { win, place, .. } = std::mem::replace(&mut self.grab, Grab::None) {
            if let Some(n) = self.index(win) {
                self.feel(n, Slot::Pop, place, None);
            }
        }
        self.st.preview_drag = None;
        self.dirty |= topic::APPS;
        self.preview_grace();
    }
    /// Take the window out of its preview panel on the pointer, to
    /// another place on the desktop.
    fn haul_out(&mut self, n: usize, win: isize, px: f32, py: f32, card: Rect) {
        let home = self.screens[n].nest(&self.st).unwrap_or_default();
        self.st.preview_drag = None;
        self.close(false);
        self.point(n, None);
        // An earlier press does not count.
        util::pressed(VK_ESCAPE);
        self.grab = Grab::Window;
        self.shown.cargo = Some(Cargo { win, at: self.last, grip: (px - card.x, py - card.y), home, to: None });
        self.haul();
    }
    /// Left or right with a preview card focused moves the card itself
    /// one place, and the focus goes with it. `false` when the focus is
    /// not on a card of the open preview panel.
    fn move_preview_card(&mut self, by: isize) -> bool {
        let Some(What::Windows(group)) = self.panel().cloned() else { return false };
        let Some((win, slot, place)) = self.focus.filter(|f| f.1 == Slot::Pop) else { return false };
        let Some(n) = self.index(win) else { return false };
        let Some((Act::Window(hwnd), _)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.act.clone(), r)) else { return false };
        let mut order = self.st.preview_display(&group);
        let Some(from) = order.iter().position(|h| *h == hwnd) else { return false };
        let to = (from as isize + by).clamp(0, order.len() as isize - 1) as usize;
        if to != from {
            move_item(&mut order, from, to);
            self.st.preview_order.insert(group, order);
            self.dirty |= topic::APPS;
        }
        // Each card declares itself and, when it is switched on, its
        // close button, in card order, so the card's own place
        // follows from its index.
        let places = 1 + self.st.cfg.windows.close_button as usize;
        self.show_focus(Some((win, slot, Place::Chrome(to * places))));
        true
    }

    /// The pointer is at a point of screen `n`, or has left it.
    pub fn point(&mut self, n: usize, at: Option<(f32, f32)>) {
        let win = self.screens[n].input;
        let hot = at.is_some_and(|(x, y)| self.screens[n].corner_at(&self.st, x, y));
        for (i, s) in self.screens.iter_mut().enumerate() {
            s.corner_hot(&self.st, hot && i == n);
        }
        let hit = at.and_then(|(x, y)| self.screens[n].hit(&self.st, x, y)).map(|(s, p)| (win, s, p));
        // Light the part of a scrollbar under the pointer; the thumb and
        // the track are not places, so this cannot wait for hover to change.
        let slots: Vec<Slot> = [Slot::Menu, Slot::Sheet, Slot::Pop].into_iter().chain(self.screens[n].bar.iter().map(|b| Slot::Bar(b.0))).collect();
        for slot in slots {
            let local = match (hit, at) {
                (Some((_, s, _)), Some((x, y))) if s == slot => self.screens[n].surface(slot).map(|f| (x - f.rect.x, y - f.rect.y)),
                _ => None,
            };
            let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.bar_hot(cx, local));
        }
        self.pointer = at.map(|(x, y)| (win, x, y));
        // Bubble Shooter aim follows the pointer over its window.
        if let Some((x, y)) = at {
            if let Some(r) = self.screens[n].surface(Slot::Sheet).map(|f| f.rect) {
                self.bubble_pointer((x - r.x, y - r.y), (r.w, r.h));
            }
        }
        let over_apps = matches!(hit, Some((_, Slot::Bar(Island::Apps), _)));
        if hit == self.hover {
            if let (true, Some((x, _))) = (over_apps, at) {
                self.screens[n].lens_to(x);
            }
            return;
        }
        let was = std::mem::replace(&mut self.hover, hit);
        // Another surface than before: that one loses its highlight.
        if let Some((w, slot, _)) = was.filter(|w| hit.is_none_or(|h| (h.0, h.1) != (w.0, w.1))) {
            if let Some(k) = self.index(w) {
                let _ = self.screens[k].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, None));
                if let Slot::Bar(i) = slot {
                    self.screens[k].lift(&self.st, i, false, self.motion);
                }
                if slot == Slot::Bar(Island::Apps) {
                    self.screens[k].magnify(None, self.motion);
                }
            }
        }
        if let Some((_, slot, place)) = hit {
            let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, place));
            if let (Slot::Bar(i), true) = (slot, was.is_none_or(|w| (w.0, w.1) != (win, slot))) {
                self.screens[n].lift(&self.st, i, true, self.motion);
            }
            if over_apps && !matches!(was, Some((w, Slot::Bar(Island::Apps), _)) if w == win) {
                self.screens[n].magnify(at.map(|a| a.0), self.motion);
            }
        }
        let spot = hit.and_then(|(_, s, p)| self.screens[n].spot(s, p?)).map(|(s, _)| s.clone());
        win::text_cursor(spot.as_ref().is_some_and(|s| s.role == Role::Field));
        // Pointing chooses in the switcher only after the cursor has moved.
        if let (Some(What::Switcher), Some(Act::Window(w))) = (self.panel(), spot.as_ref().map(|s| &s.act)) {
            if self.switch_cursor.is_none() {
                if let Some(i) = self.st.switch.iter().position(|x| x == w).filter(|i| *i != self.st.selected) {
                    self.st.selected = i;
                    self.dirty |= topic::VIEW;
                }
            }
        }
        self.previews(hit, spot.map(|s| (s.act, s.tip)));
    }

    /// Tooltips, and pictures of an app's windows when pointing at it.
    fn previews(&mut self, hit: Option<(isize, Slot, Option<Place>)>, spot: Option<(Act, Option<String>)>) {
        self.hide_tip();
        // Whoever has just called the bar is still looking for something, not pointing at it.
        let calling = self.revealed.is_some() && self.screens.iter().any(|s| self.at_edge(s));
        // The hover delay from the Windows & previews page, for an
        // app's window previews; whoever has just called the bar
        // waits longer by the same margin as always (1000 ms at the
        // 450 ms default). Plain tooltips keep their old timing.
        let delay = self.st.cfg.windows.hover_delay() as u64;
        let rest = if calling { 1000 } else { 450 };
        let preview_rest = if calling { delay + 550 } else { delay };
        let windows = match &spot {
            Some((Act::App(id), _)) if matches!(hit, Some((_, Slot::Bar(_), _))) => self.st.tasks.iter().find(|t| t.id == *id).filter(|t| !t.windows.is_empty()).map(|t| t.id.clone()),
            _ => None,
        };
        if self.preview_held() {
            // A card is held: the panel is pinned, hover says nothing.
            self.cancel(Tick::Unhover);
            return;
        }
        if self.soft {
            let over_it = matches!(hit, Some((_, s, _)) if s == Slot::Pop || matches!(s, Slot::Bar(i) if self.shown.panel.as_ref().is_some_and(|p| crate::overlay::grows_from(&p.what) == Some(i))));
            // The grace after a drop: pointing at the panel or its
            // app cancels the leaving; pointing at another app still
            // switches to it; anywhere else, the panel leaves when
            // the grace runs out, not on the usual shorter timer.
            if let Some(until) = self.preview_grace_until {
                let same_app = matches!((&windows, self.panel()), (Some(a), Some(What::Windows(b))) if a == b);
                if over_it || same_app {
                    self.preview_grace_until = None;
                    self.cancel(Tick::Unhover);
                    return;
                }
                if windows.is_none() {
                    let left = until.checked_duration_since(Instant::now()).map_or(0, |left| left.as_millis() as u64);
                    self.later(Tick::Unhover, left);
                    return;
                }
                self.preview_grace_until = None;
            }
            match (&windows, self.panel()) {
                (Some(a), Some(What::Windows(b))) if a == b => self.cancel(Tick::Unhover),
                // From one app to the next without waiting.
                (Some(_), Some(What::Windows(_))) => {
                    self.cancel(Tick::Unhover);
                    self.after(Tick::Tip, 60);
                }
                _ if over_it => self.cancel(Tick::Unhover),
                _ => self.after(Tick::Unhover, 260),
            }
            if windows.is_none() && spot.as_ref().is_some_and(|s| s.1.is_some()) {
                self.after(Tick::Tip, rest);
            }
        } else if self.shown.panel.is_none() && matches!(spot, Some((Act::Open(What::Shot), _))) {
            // Long enough for a pointer that only passes by.
            self.after(Tick::Tip, 140);
        } else if windows.is_some() && self.shown.panel.is_none() {
            self.after(Tick::Tip, preview_rest);
        } else if windows.is_none() && spot.is_some_and(|s| s.1.is_some()) && (self.shown.panel.is_none() || matches!(self.panel(), Some(What::Widget(ledge_core::config::Island::Ai)))) {
            // Plain tooltips, and the agent stat cards inside the AI
            // limits panel, where hovering a row is the point.
            self.after(Tick::Tip, rest);
        }
    }
    fn hide_tip(&mut self) {
        self.cancel(Tick::Tip);
        if self.shown.tip.take().is_some() {
            self.dirty |= topic::VIEW;
        }
    }
    /// The pointer has rested on something long enough.
    pub fn show_tip(&mut self) {
        let Some((win, slot, Some(place))) = self.hover else { return };
        let Some(n) = self.index(win) else { return };
        if !matches!(self.grab, Grab::None) || self.shown.menu.is_some() {
            return;
        }
        let Some((s, r)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
        let mon = self.screens[n].m.id;
        if let (Act::App(id), Slot::Bar(_)) = (&s.act, slot) {
            if self.st.tasks.iter().any(|t| t.id == *id && !t.windows.is_empty()) {
                if self.soft || self.shown.panel.is_none() {
                    self.open_soft(What::Windows(id.clone()), mon, r);
                }
                return;
            }
        }
        if matches!(s.act, Act::Open(What::Shot)) && self.shown.panel.is_none() {
            return self.open_soft(What::Shot, mon, r);
        }
        if let Some(t) = s.tip.filter(|t| !t.is_empty()) {
            if self.soft {
                self.close(false);
            }
            self.shown.tip = Some(Panel { what: What::Tip(t), monitor: mon, from: r });
            self.dirty |= topic::VIEW;
        }
    }

    fn press(&mut self, h: isize, button: Button, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        if matches!(self.grab, Grab::Window) {
            // Any other button means "never mind".
            win::capture(None);
            return self.let_go();
        }
        if matches!(self.grab, Grab::Preview { .. }) {
            win::capture(None);
            return self.cancel_preview();
        }
        let (px, py) = (x, y);
        let (x, y) = self.screens[n].point(x, y);
        self.point(n, Some((x, y)));
        self.hide_tip();
        self.show_focus(None);
        // The line in the corner, before anything it might overlap: a menu
        // or panel open over it does not take this click first.
        let corner = button == Button::Left && self.screens[n].corner_at(&self.st, x, y);
        let near = self.screens[n].corner_rect(&self.st);
        if button == Button::Left && x >= self.screens[n].ctx.w - 80.0 && y >= near.y - 32.0 && y <= near.bottom() + 32.0 {
            // Near the corner, hit or miss, leave a trace: if a click on
            // the line leaves no line here at all, it never reached us
            // (in trial mode the Windows taskbar window took it).
            let (s, r, mask) = (&self.screens[n], self.screens[n].corner_rect(&self.st), self.screens[n].corner_mask(&self.st));
            let (line, frame) = (s.corner_line_rect(&self.st), s.corner_frame_rect(&self.st));
            crate::corner_log::trace(format!(
                "press px=({px},{py}) units=({x:.1},{y:.1}) edge={:?} trial={} corner_at={corner} in_strip={} in_line_frame={} corner_visible={} corner_rect=({:.1},{:.1},{:.1}x{:.1}) line_rect=({:.1},{:.1},{:.1}x{:.1}) frame_rect=({:.1},{:.1},{:.1}x{:.1}) mask_px=({},{},{},{}) scale={:.2} screen_px={}x{}",
                self.st.cfg.bar.edge,
                self.run.trial,
                r.contains(x, y),
                frame.contains(x, y),
                s.corner_visible(&self.st),
                r.x,
                r.y,
                r.w,
                r.h,
                line.x,
                line.y,
                line.w,
                line.h,
                frame.x,
                frame.y,
                frame.w,
                frame.h,
                mask.0,
                mask.1,
                mask.2,
                mask.3,
                s.scale,
                s.m.w,
                s.m.h
            ));
        }
        if corner {
            // Fire on press, like the Windows corner: waiting for release
            // loses clicks when the pointer slips off the thin strip.
            // Hold the mouse first, so the release comes back to us even
            // though everything is about to minimise under it; without
            // capture the release could land on the taskbar or desktop
            // and leave Grab::Desktop stuck, freezing hover.
            win::capture(Some(h));
            self.grab = Grab::Desktop;
            self.close_menu();
            self.act(Act::ShowDesktop, At { monitor: self.screens[n].m.id, slot: Slot::Pop, from: rect(x, y, 0.0, 0.0), x, y });
            return;
        }
        let hit = self.screens[n].hit(&self.st, x, y);
        if self.shown.menu.is_some() && !matches!(hit, Some((Slot::Menu, _))) {
            self.close_menu();
            // The menu was in the way of whatever is under it: this click only closed it.
            return;
        }
        let Some((slot, place)) = hit else { return };
        // The scrollbar acts on the press itself: an arrow steps and
        // repeats while held, the track turns a page, the thumb is
        // grabbed where it stands. What is under it never sees the click.
        if let Some(bar) = self.screens[n].surface(slot).and_then(|s| s.page.bar_at(x - s.rect.x, y - s.rect.y)) {
            if button != Button::Left {
                return;
            }
            if self.soft {
                self.keep_open(h);
            }
            win::capture(Some(h));
            self.grab = match bar {
                BarHit::Up | BarHit::Down => {
                    let dir = if bar == BarHit::Up { -1 } else { 1 };
                    let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.scroll_step(cx, &s.what.clone(), dir));
                    self.later(Tick::ScrollRepeat, 400);
                    Grab::ScrollArrow { win: h, slot, dir }
                }
                BarHit::Track(dir) => {
                    let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.scroll_page(cx, &s.what.clone(), dir));
                    Grab::ScrollTrack
                }
                BarHit::Thumb(dy) => Grab::ScrollThumb { slot, dy },
            };
            return;
        }
        let Some((spot, r)) = place.and_then(|p| self.screens[n].spot(slot, p)).map(|(s, r)| (s.clone(), r)) else {
            // On an empty part of the bar the right button still means the bar's menu.
            if self.is_island(n, slot) && button == Button::Right {
                self.open_menu(What::Menu(Menu::Bar), self.screens[n].m.id, x, y);
            } else {
                self.set_field(self.home_field());
            }
            return;
        };
        let place = place.unwrap();
        // A tray right-click hands focus over on release, after the click is confirmed.
        if button != Button::Right || !matches!(spot.alt, Act::TrayMenu(_)) {
            self.resume_tray_input(h);
        }
        // Using a panel that opened by itself makes it stay, and gives it the keyboard.
        if self.soft && button == Button::Left && matches!(spot.act, Act::Field(_)) {
            self.keep_open(h);
        }
        win::capture(Some(h));
        self.grab = match (&spot.act, button) {
            (Act::Slide(s), Button::Left) => {
                let thick = spot.r.h > 26.0;
                self.slide(s, r, thick, x);
                Grab::Slide(s.clone(), r, thick)
            }
            (Act::Field(f), Button::Left) => {
                self.set_field(Some(*f));
                self.place_caret(n, slot, *f, x, win::held(VK_SHIFT));
                Grab::Text(*f, slot)
            }
            _ => {
                if button == Button::Left && matches!(slot, Slot::Bar(_)) {
                    self.squeeze(n, slot, true);
                }
                self.feel(n, slot, place, Some((x, y)));
                Grab::Press { win: h, slot, place, label: spot.label.clone(), button, x, y, drag: spot.drag.clone(), take: spot.take.clone() }
            }
        };
    }
    /// What was pressed gives way and lights up at that point; `None` when it is let go.
    fn feel(&mut self, n: usize, slot: Slot, place: Place, at: Option<(f32, f32)>) {
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            s.page.press(cx, place, at.map(|(x, y)| (x - s.rect.x, y - s.rect.y)))?;
            match s.page.spot(place).and_then(|p| p.pic.as_ref()) {
                Some(key) => s.page.poke(cx, key, if at.is_some() { Poke::Down } else { Poke::Up }),
                None => Ok(()),
            }
        });
    }
    /// A panel that has grown out of an island takes its place, but is not the bar.
    fn is_island(&self, n: usize, slot: Slot) -> bool {
        matches!(slot, Slot::Bar(_)) && matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(_)))
    }
    /// The glass gives way a little under the finger.
    fn squeeze(&mut self, n: usize, slot: Slot, down: bool) {
        let on = if down { self.motion.feedback() } else { self.motion.bounce() };
        let island = matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(i)) if *i != Island::Apps);
        // Letting go always counts, whatever the island has become since.
        if !down || island && !self.motion.reduced {
            let _ = self.screens[n].with(&self.st, self.motion, slot, |_, s| s.glass.press(down, on));
        }
    }

    fn release(&mut self, h: isize, button: Button, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        if matches!(self.grab, Grab::Window) {
            self.moved(h, x, y);
        }
        let (x, y) = self.screens[n].point(x, y);
        self.pointer = Some((h, x, y));
        let monitor = self.screens[n].m.id;
        let grab = std::mem::replace(&mut self.grab, Grab::None);
        win::capture(None);
        match grab {
            Grab::Press { win, slot, place, label, button: b, .. } if win == h && b == button => {
                self.squeeze(n, slot, false);
                self.feel(n, slot, place, None);
                let hit = self.screens[n].hit(&self.st, x, y);
                let Some((spot, from)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
                // The page may have changed in the meantime; then this is a different button.
                if hit != Some((slot, Some(place))) || spot.label != label {
                    return;
                }
                let at = At { monitor, slot, from, x, y };
                match button {
                    Button::Left => self.act(spot.act, at),
                    Button::Right => {
                        // The menu is about this one, so the card next to the results should be too.
                        if let Act::Result(i) = spot.act {
                            self.st.selected = i;
                            self.dirty |= topic::SEARCH;
                        }
                        let act = match (&spot.alt, slot) {
                            (Act::None, _) if self.is_island(n, slot) => Act::Open(What::Menu(Menu::Bar)),
                            (Act::TrayMenu(i), _) if win::held(VK_SHIFT) => match self.st.tray.get(*i).map(ledge_platform::tray::owner_pid) {
                                Some(p) if !ledge_platform::wins::is_shell(p) => Act::Open(What::Menu(Menu::Tray(p))),
                                _ => spot.alt,
                            },
                            _ => spot.alt,
                        };
                        self.act(act, at);
                    }
                    // Middle click on a bar app: a new window, unless the
                    // switch says close the app instead. Closing means
                    // every window of it, as its menu's "Close all
                    // windows" does; the program itself is not ended,
                    // and a pinned app with no window is left alone.
                    Button::Middle => match spot.act {
                        Act::App(id) => {
                            let act = match ledge_core::config::middle_click(self.st.cfg.bar.middle_click_closes) {
                                ledge_core::config::MiddleClick::CloseApp => Act::CloseApp(id),
                                ledge_core::config::MiddleClick::NewWindow => Act::NewWindow(id),
                            };
                            self.act(act, at)
                        }
                        Act::Window(w) => self.act(Act::CloseWindow(w), at),
                        _ => {}
                    },
                }
            }
            Grab::Press { slot, place, .. } => {
                self.squeeze(n, slot, false);
                self.feel(n, slot, place, None);
            }
            Grab::Slide(s, ..) => self.slide_end(&s),
            Grab::Preview { .. } => self.drop_preview(),
            Grab::App(id, _) => self.drop_app(n, &id),
            Grab::Island(..) => {
                self.shown.held = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Window => self.drop_window(),
            Grab::ScrollArrow { .. } => self.cancel(Tick::ScrollRepeat),
            Grab::Desktop | Grab::ScrollThumb { .. } | Grab::ScrollTrack => {}
            _ => {}
        }
        // What was pressed may have taken the bar off this screen.
        if let Some(n) = self.screens.iter().position(|s| s.m.id == monitor) {
            self.point(n, Some((x, y)));
        }
    }
    /// The button was released where we could not see it.
    pub fn let_go(&mut self) {
        match std::mem::replace(&mut self.grab, Grab::None) {
            Grab::None => {}
            Grab::Press { win, slot, place, .. } => {
                if let Some(n) = self.index(win) {
                    self.squeeze(n, slot, false);
                    self.feel(n, slot, place, None);
                }
            }
            Grab::Slide(s, ..) => self.slide_end(&s),
            Grab::Preview { .. } => self.drop_preview(),
            Grab::App(id, win) => {
                if let Some(n) = self.index(win) {
                    self.drop_app(n, &id);
                }
            }
            Grab::Island(..) => {
                self.shown.held = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Window => {
                self.shown.cargo = None;
                self.dirty |= topic::VIEW;
            }
            Grab::ScrollArrow { .. } => self.cancel(Tick::ScrollRepeat),
            Grab::Text(..) | Grab::Desktop | Grab::ScrollThumb { .. } | Grab::ScrollTrack => {}
        }
    }
    /// A scrollbar arrow is still held down: step again, and keep going
    /// until it is let go.
    pub fn scroll_repeat(&mut self) {
        let Grab::ScrollArrow { win, slot, dir } = self.grab else { return };
        let Some(n) = self.index(win) else { return };
        // Slipping off the arrow pauses it; coming back resumes.
        let (x, y) = self.screens[n].point(self.last.0 - self.screens[n].m.x, self.last.1 - self.screens[n].m.y);
        let on = self.screens[n].surface(slot).and_then(|s| s.page.bar_at(x - s.rect.x, y - s.rect.y));
        if on == Some(if dir < 0 { BarHit::Up } else { BarHit::Down }) {
            let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.scroll_step(cx, &s.what.clone(), dir));
        }
        self.later(Tick::ScrollRepeat, 60);
    }

    fn slide(&mut self, s: &Slide, r: Rect, thick: bool, x: f32) {
        let v = if thick { (x - r.x - r.h / 2.0) / (r.w - r.h) } else { (x - r.x) / r.w };
        self.slide_to(s, v.clamp(0.0, 1.0));
    }
    pub fn slide_to(&mut self, s: &Slide, v: f32) {
        match s {
            Slide::Volume => {
                if self.st.sound.muted && v > 0.0 {
                    let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                }
                (self.st.sound.volume, self.st.sound.muted) = (v, false);
                let _ = self.to.audio.send(audio::Cmd::Volume(v));
                self.dirty |= topic::SOUND;
            }
            Slide::App(exe) => {
                for x in self.st.sound.sessions.iter_mut().filter(|x| x.exe == *exe) {
                    x.volume = v;
                    if v > 0.0 {
                        x.muted = false;
                    }
                }
                let _ = self.to.audio.send(audio::Cmd::Session(exe.clone(), v));
                self.dirty |= topic::SOUND;
            }
            Slide::Brightness(m) => {
                for x in self.st.screens.iter_mut().filter(|x| x.monitor == *m) {
                    x.level = v;
                }
                let _ = self.to.light.send(ledge_platform::power::Cmd::Set(*m, v));
                self.dirty |= topic::SOUND;
            }
            Slide::Seek => {
                if let Some(t) = &mut self.st.track {
                    (t.position, t.at) = (t.duration * v as f64, Instant::now());
                    self.dirty |= topic::MEDIA;
                }
            }
            Slide::Tint => self.set(|c| c.look.tint = 0.3 + 0.65 * v),
            Slide::IconSize => self.set(|c| c.bar.icon_size = 16 + (v * 16.0).round() as u32),
            // In steps of 50 ms, so the row can say a round number.
            Slide::HoverDelay => self.set(|c| c.windows.hover_delay_ms = (v * 20.0).round() as u32 * 50),
        }
    }
    fn slide_end(&mut self, s: &Slide) {
        // A song is moved once, when the finger lifts.
        if let (Slide::Seek, Some(t)) = (s, &self.st.track) {
            let _ = self.to.media.send(ledge_platform::media::Cmd::Seek(t.position));
        }
    }

    fn drag_app(&mut self, n: usize, x: f32) {
        let Grab::App(id, _) = &self.grab else { return };
        let id = id.clone();
        let scale = self.screens[n].scale;
        let _ = self.screens[n].with(&self.st, self.motion, Slot::Bar(Island::Apps), |_, s| {
            s.page.held = Some(id.clone());
            s.page.carry(&id, x - s.rect.x, scale)
        });
        // The others make room.
        let Some(s) = self.screens[n].surface(Slot::Bar(Island::Apps)) else { return };
        let centres: Vec<(String, f32)> = s.page.out.spots.iter().filter_map(|p| Some((p.drag.clone()?, p.r.cx() + s.rect.x))).collect();
        let Some(from) = centres.iter().position(|c| c.0 == id) else { return };
        let to = drop_index(&centres.iter().map(|c| c.1).collect::<Vec<_>>(), from, x);
        if to != from {
            let place = |st: &State, k: &str| st.order.iter().position(|o| o == k);
            if let (Some(a), Some(b)) = (place(&self.st, &id), place(&self.st, &centres[to].0)) {
                move_item(&mut self.st.order, a, b);
                self.windows();
            }
        }
    }
    fn drop_app(&mut self, n: usize, _id: &str) {
        let _ = self.screens[n].with(&self.st, self.motion, Slot::Bar(Island::Apps), |_, s| s.page.held = None);
        self.dirty |= topic::APPS;
        // Pins name apps; a per-profile icon in the arrangement stands
        // for its app's pin, once, where its first icon stands.
        let mut pins: Vec<String> = vec![];
        for app in self.st.order.iter().map(|o| ledge_core::profiles::app_of_group(o)) {
            if self.st.pins().iter().any(|p| p == app) && !pins.iter().any(|p| p == app) {
                pins.push(app.to_string());
            }
        }
        if pins != self.st.pins() {
            self.set(|c| c.bar.pins = Some(pins));
        }
    }
    fn drag_island(&mut self, n: usize, i: Island, x: f32) {
        self.shown.held = Some((i, x));
        self.dirty |= topic::VIEW;
        // The first island to the right of the pointer comes after it.
        let next = self.screens[n].bar.iter().filter(|b| b.0 != i && b.1.rect.cx() > x).min_by(|a, b| a.1.rect.x.total_cmp(&b.1.rect.x)).map(|b| b.0);
        let mut order = self.st.cfg.bar.order.clone();
        order.retain(|o| *o != i);
        let at = next.and_then(|k| order.iter().position(|o| *o == k)).unwrap_or(order.len());
        order.insert(at, i);
        if order != self.st.cfg.bar.order {
            self.set(|c| c.bar.order = order);
        }
    }

    fn wheel(&mut self, h: isize, delta: i32, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        let (x, y) = self.screens[n].point(x, y);
        let Some((slot, _)) = self.screens[n].hit(&self.st, x, y) else { return };
        let bar = matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(Island::Pill | Island::Status)));
        if bar {
            // Fine wheels send many small steps.
            self.turned += delta;
            let steps = self.turned / 60;
            if steps != 0 {
                self.turned -= steps * 60;
                self.volume(steps);
            }
            return;
        }
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            let what = s.what.clone();
            s.page.scroll(cx, &what, -delta as f32 / 120.0 * NOTCH)
        });
        self.hover = None;
        self.point(n, Some((x, y)));
        self.point_clip();
    }
    /// Louder or quieter, and show how much.
    pub fn volume(&mut self, steps: i32) {
        let _ = self.to.audio.send(audio::Cmd::Step(steps));
        self.st.sound.volume = (self.st.sound.volume + steps as f32 / 100.0).clamp(0.0, 1.0);
        if steps > 0 {
            self.st.sound.muted = false;
        }
        self.volume_shown();
    }
    fn volume_shown(&mut self) {
        self.st.volume_until = Some(Instant::now() + Duration::from_millis(1500));
        self.dirty |= topic::SOUND | topic::PILL;
    }

    // Text.

    /// The field that has the caret when nothing else does.
    fn home_field(&self) -> Option<Field> {
        match self.panel()? {
            What::Start => Some(Field::Search),
            What::Clips => Some(Field::Clips),
            _ => None,
        }
    }
    pub fn set_field(&mut self, f: Option<Field>) {
        if self.st.field == f {
            return;
        }
        self.commit_field();
        self.st.field = f;
        if let Some(f) = f {
            self.st.drafts.entry(f).or_default();
        }
        self.dirty |= topic::EDIT;
    }
    fn place_caret(&mut self, n: usize, slot: Slot, f: Field, x: f32, select: bool) {
        let Some((left, size)) = self.screens[n].surface(slot).and_then(|s| s.page.edit(f).map(|(r, q)| (r.x + s.rect.x, q))) else { return };
        let sh = self.gfx.shared.clone();
        let Some(t) = self.st.drafts.get_mut(&f) else { return };
        let shown = if f == Field::WifiPassword { "•".repeat(t.len()) } else { t.text.clone() };
        t.place(sh.char_at(&shown, size, 400, x - left), select);
        self.dirty |= topic::EDIT;
    }
    /// Typing into a field; `true` when it changed the text.
    fn edit_key(&mut self, f: Field, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        let host = self.link_host();
        let t = self.st.drafts.entry(f).or_default();
        let before = t.text.clone();
        match k {
            VK_LEFT => t.go(if ctrl { Move::WordLeft } else { Move::Left }, shift),
            VK_RIGHT => t.go(if ctrl { Move::WordRight } else { Move::Right }, shift),
            VK_HOME => t.go(Move::Start, shift),
            VK_END => t.go(Move::End, shift),
            VK_BACK => t.delete(if ctrl { Move::WordLeft } else { Move::Left }),
            VK_DELETE => t.delete(if ctrl { Move::WordRight } else { Move::Right }),
            VK_A if ctrl => t.select_all(),
            VK_C | VK_X | VK_INSERT if ctrl => {
                let s = t.selected();
                // A password is never copied out.
                if !s.is_empty() && f != Field::WifiPassword {
                    clipboard::write(host, &clipboard::Clip::Text(s));
                    if k == VK_X {
                        t.insert("");
                    }
                }
            }
            VK_V if ctrl => {
                if let Some(clipboard::Clip::Text(s)) = clipboard::read(host) {
                    t.insert(&s);
                }
            }
            _ => return false,
        }
        self.dirty |= topic::EDIT;
        self.st.drafts[&f].text != before
    }
    pub fn typed(&mut self, c: char) {
        if c.is_control() || win::held(VK_CONTROL) && !win::held(VK_MENU) {
            return;
        }
        if self.shown.menu.is_some() {
            return;
        }
        if self.st.field.is_none() {
            self.set_field(self.home_field());
        }
        let Some(f) = self.st.field else { return };
        self.show_focus(None);
        self.st.drafts.entry(f).or_default().insert(c.encode_utf8(&mut [0; 4]));
        self.dirty |= topic::EDIT;
        self.edited(f);
    }
    /// The text of a field is different now.
    pub fn edited(&mut self, f: Field) {
        match f {
            Field::Search => {
                (self.st.results, self.st.selected) = (crate::search::results(&self.st, self.st.draft(f)), 0);
                self.later(Tick::Files, 120);
                self.dirty |= topic::SEARCH;
            }
            Field::Town => self.later(Tick::Towns, 350),
            Field::Filter => self.filter_switcher(),
            Field::Clips => self.first_clip(),
            _ => {}
        }
    }

    // The keyboard.

    fn key_down(&mut self, k: u16) {
        let k = VIRTUAL_KEY(k);
        let (ctrl, shift) = (win::held(VK_CONTROL), win::held(VK_SHIFT));
        if self.shown.panel.is_none() && self.shown.menu.is_none() {
            return;
        }
        if k == VK_ESCAPE && matches!(self.grab, Grab::Preview { .. }) {
            win::capture(None);
            return self.cancel_preview();
        }
        let menu = self.shown.menu.is_some();
        if self.panel() == Some(&What::Games) && !menu {
            if k == VK_ESCAPE {
                if (self.st.games.screen == GameScreen::TicTacToe && !self.st.games.paused && !self.st.games.round.over())
                    || (self.st.games.screen == GameScreen::Sudoku && !self.st.games.paused && self.st.games.sudoku.as_ref().is_some_and(|g| g.state == ledge_games::SudokuState::Playing))
                    || (self.st.games.screen == GameScreen::Runner && !self.st.games.paused && self.st.games.runner.state == ledge_games::RunnerState::Running)
                    || (self.st.games.screen == GameScreen::BubblePlay && !self.st.games.paused && self.st.games.bubble.as_ref().is_some_and(|g| g.state == ledge_games::BubbleState::Playing))
                {
                    self.game_act(GameAct::Pause);
                } else {
                    self.close(true);
                }
                return;
            }
            if self.st.games.screen == GameScreen::Runner && !self.st.games.paused && matches!(k, VK_SPACE | VK_UP | VK_W) {
                self.game_act(GameAct::RunnerJump);
                return;
            }
            if self.st.games.screen == GameScreen::BubblePlay && !self.st.games.paused && self.st.games.bubble.as_ref().is_some_and(|g| g.state == ledge_games::BubbleState::Playing) {
                // Left/Right aim, Space shoots, S or Tab swaps. Tab
                // only swaps mid-level; on the win/fail card it goes
                // back to moving focus between the buttons.
                match k {
                    VK_LEFT => self.game_act(GameAct::BubbleAim(-35)),
                    VK_RIGHT => self.game_act(GameAct::BubbleAim(35)),
                    VK_SPACE => self.game_act(GameAct::BubbleShoot),
                    VK_S | VK_TAB => self.game_act(GameAct::BubbleSwap),
                    _ => return,
                }
                return;
            }
            if self.st.games.screen == GameScreen::TicTacToe && (VK_1.0..=VK_9.0).contains(&k.0) {
                self.game_act(GameAct::Cell((k.0 - VK_1.0) as usize));
                return;
            }
            if self.st.games.screen == GameScreen::Sudoku && !self.st.games.paused {
                let selected = self.st.games.sudoku_selected;
                let (row, col) = (selected / 9, selected % 9);
                match k {
                    _ if (VK_1.0..=VK_9.0).contains(&k.0) => self.game_act(GameAct::SudokuDigit((k.0 - VK_1.0 + 1) as u8)),
                    VK_LEFT => self.game_act(GameAct::SudokuCell(row * 9 + col.saturating_sub(1))),
                    VK_RIGHT => self.game_act(GameAct::SudokuCell(row * 9 + (col + 1).min(8))),
                    VK_UP => self.game_act(GameAct::SudokuCell(row.saturating_sub(1) * 9 + col)),
                    VK_DOWN => self.game_act(GameAct::SudokuCell((row + 1).min(8) * 9 + col)),
                    VK_DELETE | VK_BACK | VK_0 => self.game_act(GameAct::SudokuErase),
                    VK_N => self.game_act(GameAct::SudokuNotes),
                    VK_H => self.game_act(GameAct::SudokuHint),
                    VK_U => self.game_act(GameAct::SudokuUndo),
                    VK_Z if ctrl => self.game_act(GameAct::SudokuUndo),
                    _ => return,
                }
                return;
            }
        }
        let searching = self.panel() == Some(&What::Start) && !self.st.draft(Field::Search).trim().is_empty();
        match k {
            VK_ESCAPE if menu => return self.close_menu(),
            VK_ESCAPE => {
                match self.st.field {
                    Some(f) if !self.st.draft(f).is_empty() && matches!(f, Field::Search | Field::Filter | Field::Clips) => {
                        self.st.drafts.insert(f, TextBox::default());
                        self.dirty |= topic::EDIT;
                        self.edited(f);
                    }
                    Some(Field::WifiPassword) => {
                        self.set_field(None);
                        self.forget_password();
                        self.dirty |= topic::VIEW;
                    }
                    _ => self.close(true),
                }
                return;
            }
            _ if self.clips_key(k, ctrl) => return,
            // The long panels page and jump like the scrollbar does.
            // Home and End still belong to a text field, unless Ctrl
            // says the panel itself is meant.
            VK_PRIOR | VK_NEXT if !menu => return self.scroll_front(|cx, s| s.page.scroll_page(cx, &s.what.clone(), if k == VK_PRIOR { -1 } else { 1 })),
            VK_HOME | VK_END if !menu && (ctrl || self.st.field.is_none()) => return self.scroll_front(|cx, s| s.page.scroll_edge(cx, &s.what.clone(), k == VK_END)),
            VK_TAB => return self.step(if shift { -1 } else { 1 }),
            VK_UP | VK_DOWN if menu => return self.step(if k == VK_UP { -1 } else { 1 }),
            VK_UP | VK_DOWN if searching && self.focus.is_none() => {
                let n = self.st.results.len().min(crate::views::start::ROWS);
                if n > 0 {
                    self.st.selected = (self.st.selected + if k == VK_UP { n - 1 } else { 1 }) % n;
                    self.dirty |= topic::SEARCH;
                }
                return;
            }
            VK_RETURN if self.focus.is_none() => {
                if searching {
                    let hit = self.st.results.get(self.st.selected).cloned();
                    if let Some(h) = hit {
                        let admin = h.more.iter().find(|m| ctrl && matches!(m.2, Act::Admin(_))).map(|m| m.2.clone());
                        self.act(admin.unwrap_or(h.act), self.keyboard());
                    }
                } else if let Some(f) = self.st.field {
                    self.submit(f);
                } else if let Some(What::Welcome(n)) = self.panel() {
                    let next = if *n < 2 { Act::Open(What::Welcome(n + 1)) } else { Act::Close };
                    self.act(next, self.keyboard());
                }
                return;
            }
            VK_RETURN | VK_SPACE if self.focus.is_some() => return self.press_focus(false),
            VK_APPS | VK_F10 if (k == VK_APPS || shift) && !menu => return self.press_focus(true),
            _ => {}
        }
        if let (Some(f), None) = (self.st.field, self.focus) {
            if self.edit_key(f, k, ctrl, shift) {
                self.edited(f);
            }
            if !matches!(k, VK_UP | VK_DOWN) {
                return;
            }
        }
        match k {
            VK_LEFT | VK_RIGHT if self.move_preview_card(if k == VK_LEFT { -1 } else { 1 }) => {}
            VK_LEFT | VK_RIGHT if self.nudge(if k == VK_LEFT { -0.05 } else { 0.05 }) => {}
            VK_LEFT => self.go(-1.0, 0.0),
            VK_RIGHT => self.go(1.0, 0.0),
            VK_UP => self.go(0.0, -1.0),
            VK_DOWN => self.go(0.0, 1.0),
            _ => {}
        }
    }
    /// Scroll the open panel from the keyboard.
    fn scroll_front(&mut self, f: impl FnOnce(&Cx, &mut Surface) -> windows::core::Result<bool>) {
        let Some((n, slot)) = self.front() else { return };
        let _ = self.screens[n].with(&self.st, self.motion, slot, f);
        // The content moved under a pointer that did not.
        if let Some((_, x, y)) = self.pointer.filter(|p| p.0 == self.screens[n].input) {
            self.hover = None;
            self.point(n, Some((x, y)));
        }
    }
    /// An action started from the keyboard happens on the open panel.
    pub fn keyboard(&self) -> At {
        let monitor = self.shown.panel.as_ref().map_or(self.st.monitor, |p| p.monitor);
        let r = self.screens.iter().find(|s| s.m.id == monitor).and_then(|s| s.island(Island::Pill)).unwrap_or_default();
        At { monitor, slot: Slot::Pop, from: r, x: r.cx(), y: r.y }
    }
    /// The surface that has the keyboard.
    pub fn front(&self) -> Option<(usize, Slot)> {
        let p = self.shown.menu.as_ref().or(self.shown.panel.as_ref())?;
        let n = self.screens.iter().position(|s| s.m.id == p.monitor)?;
        let slot = [Slot::Menu, Slot::Sheet, Slot::Pop].into_iter().find(|s| self.screens[n].surface(*s).is_some());
        Some((n, slot.or_else(|| crate::overlay::grows_from(&p.what).map(Slot::Bar))?))
    }
    /// Move the focus along the reading order.
    fn step(&mut self, by: isize) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let all = s.page.order();
        if all.is_empty() {
            return;
        }
        let now = self.focus.filter(|f| f.1 == slot).and_then(|f| all.iter().position(|p| *p == f.2));
        let next = match now {
            Some(i) => (i as isize + by).rem_euclid(all.len() as isize) as usize,
            None if by < 0 => all.len() - 1,
            // From a field to what comes after it.
            None => {
                let field = self.st.field.and_then(|f| all.iter().position(|p| matches!(s.page.spot(*p).map(|s| &s.act), Some(Act::Field(g)) if *g == f)));
                field.map_or(0, |i| (i + 1) % all.len())
            }
        };
        self.focus_on(n, slot, all[next]);
    }
    /// Move the focus to the nearest place in a direction.
    fn go(&mut self, dx: f32, dy: f32) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let all: Vec<(Place, Rect)> = s.page.order().into_iter().filter_map(|p| Some((p, s.page.place(p)?))).collect();
        let here = match self.focus.filter(|f| f.1 == slot).and_then(|f| s.page.place(f.2)) {
            Some(r) => r,
            None => match self.st.field.and_then(|f| s.page.edit(f)) {
                Some((r, _)) => r,
                None => return self.step(1),
            },
        };
        let best = all
            .into_iter()
            .filter_map(|(p, r)| {
                let (ox, oy) = (r.cx() - here.cx(), r.cy() - here.cy());
                let (along, across) = if dx != 0.0 { (ox * dx, (oy.abs() - (r.h + here.h) / 2.0).max(0.0)) } else { (oy * dy, (ox.abs() - (r.w + here.w) / 2.0).max(0.0)) };
                let edge = if dx != 0.0 { along - (r.w + here.w) / 2.0 } else { along - (r.h + here.h) / 2.0 };
                (edge > -4.0 && along > 1.0).then(|| (p, edge.max(0.0) + across * 3.0 + if dx != 0.0 { oy.abs() } else { ox.abs() } * 0.2))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((p, _)) = best {
            self.focus_on(n, slot, p);
        }
    }
    fn focus_on(&mut self, n: usize, slot: Slot, p: Place) {
        let act = self.screens[n].spot(slot, p).map(|s| s.0.act.clone());
        if let Some(Act::Field(f)) = act {
            // A field shows its own caret.
            self.show_focus(None);
            self.set_field(Some(f));
            return;
        }
        if self.st.field.is_some() && self.st.field != self.home_field() {
            self.set_field(None);
        }
        self.show_focus(Some((self.screens[n].input, slot, p)));
    }
    pub fn show_focus(&mut self, f: Option<(isize, Slot, Place)>) {
        if f.is_none() && self.focus.is_none() {
            return;
        }
        if let Some((w, slot, _)) = self.focus.filter(|o| f.is_none_or(|n| (n.0, n.1) != (o.0, o.1))) {
            if let Some(n) = self.index(w) {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.focus(cx, &s.what.clone(), None));
            }
        }
        self.focus = f;
        if let Some((w, slot, p)) = f {
            if let Some(n) = self.index(w) {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.focus(cx, &s.what.clone(), Some(p)));
                self.focus_name = self.screens[n].spot(slot, p).map(|s| s.0.label.clone()).unwrap_or_default();
            }
        }
        crate::uia::focused(self);
    }
    fn press_focus(&mut self, menu: bool) {
        let Some((w, slot, p)) = self.focus else { return };
        let Some(n) = self.index(w) else { return };
        let Some((s, r)) = self.screens[n].spot(slot, p).map(|(s, r)| (s.clone(), r)) else { return };
        // Shift+F10 opens the normal menu, never the Shift+right click action (End task).
        let act = if menu { s.alt } else { s.act };
        let (x, y) = if matches!(act, Act::Tray(_) | Act::TrayMenu(_)) { r.center_point() } else { (r.x, r.bottom()) };
        self.act(act, At { monitor: self.screens[n].m.id, slot, from: r, x, y });
    }
    /// Arrow keys on a slider change it.
    fn nudge(&mut self, by: f32) -> bool {
        let Some((w, slot, p)) = self.focus else { return false };
        let Some(n) = self.index(w) else { return false };
        let Some((Act::Slide(s), v)) = self.screens[n].spot(slot, p).map(|(s, _)| (s.act.clone(), s.value)) else { return false };
        self.slide_to(&s, (v + by).clamp(0.0, 1.0));
        self.slide_end(&s);
        true
    }
    /// After repainting: places have new numbers or are gone, and pages may be new.
    pub fn check_focus(&mut self) {
        // A list changed under its chrome: a place kept by number would be another control.
        let swapped: Vec<(isize, Slot)> = self.screens.iter_mut().flat_map(|s| s.swapped().into_iter().map(move |slot| (s.input, slot))).collect();
        if let Some((w, slot, p)) = self.focus.filter(|f| swapped.contains(&(f.0, f.1))) {
            // The tab that was pressed is still there, and the keyboard goes on from it.
            let name = self.index(w).and_then(|n| self.screens[n].spot(slot, p)).map(|s| s.0.label.as_str());
            if name != Some(self.focus_name.as_str()) {
                self.show_focus(None);
            }
        }
        if self.hover.is_some_and(|h| swapped.contains(&(h.0, h.1))) {
            self.hover = None;
        }
        if std::mem::take(&mut self.focus_tray) && self.panel() == Some(&What::Quick(Quick::Main)) && self.shown.menu.is_none() {
            if let Some((n, slot)) = self.front() {
                let p = self.screens[n].surface(slot).and_then(|s| first_tray(s.page.order().into_iter().filter_map(|p| Some((p, &s.page.spot(p)?.act)))));
                if let Some(p) = p {
                    self.focus_on(n, slot, p);
                }
            }
        } else if let Some((w, slot, p)) = self.focus {
            let there = self.index(w).is_some_and(|n| self.screens[n].spot(slot, p).is_some());
            self.show_focus(there.then_some((w, slot, p)));
        }
        if let (Some((w, x, y)), Grab::None) = (self.pointer, &self.grab) {
            if let Some(n) = self.index(w) {
                let over = self.hover;
                let hit = self.screens[n].hit(&self.st, x, y).map(|(s, p)| (w, s, p));
                if hit == over {
                    if let Some((_, slot, place)) = over {
                        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, place));
                    }
                } else {
                    self.point(n, Some((x, y)));
                }
            }
        }
        if self.st.field.is_some() {
            if let Some((n, slot)) = self.front() {
                let s = &self.screens[n];
                if let Some(r) = s.surface(slot).and_then(|f| Some(f.page.caret()?.offset(f.rect.x, f.rect.y))) {
                    let r = crate::surface::px(r, s.scale);
                    win::caret(s.input, r.x as i32, r.y as i32, r.h as i32);
                }
            }
        }
    }

    // Keys pressed anywhere, from the hook.

    pub fn key(&mut self, k: keys::Key) {
        use keys::Key;
        let toggle = |a: &mut App, w: What| {
            if a.panel() == Some(&w) && !a.soft {
                a.close(true)
            } else {
                a.open(w, Some(a.here()), None)
            }
        };
        match k {
            Key::Win => {
                if self.shown.panel.is_some() && !self.soft && self.panel() != Some(&What::Start) {
                    self.close(true)
                } else {
                    toggle(self, What::Start)
                }
            }
            Key::Search => toggle(self, What::Start),
            Key::Clips => toggle(self, What::Clips),
            Key::Quick => toggle(self, What::Quick(Quick::Main)),
            Key::Tray => {
                self.open(What::Quick(Quick::Main), Some(self.here()), None);
                // The icons only have places once Quick settings has been painted.
                self.focus_tray = true;
            }
            Key::App(n, new) => {
                // The number names a button on the bar under the pointer,
                // which with the per-screen filter is that screen's list.
                if let Some(id) = self.st.tasks_on(self.here()).get(n).map(|t| t.id.clone()) {
                    self.act(if new { Act::NewWindow(id) } else { Act::App(id) }, self.keyboard());
                }
            }
            Key::VolumeUp => self.volume(2),
            Key::VolumeDown => self.volume(-2),
            Key::Mute => {
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.st.sound.muted ^= true;
                self.volume_shown();
            }
            Key::Switch(back) => {
                if self.st.switch.is_empty() {
                    self.windows();
                    self.switch_all = self.st.wins.iter().map(|w| w.hwnd).collect();
                    self.st.switch = self.switch_all.clone();
                    self.st.selected = 0;
                    self.st.drafts.remove(&Field::Filter);
                    // A quick press switches at once, without showing anything.
                    self.after(Tick::Switcher, 90);
                }
                self.choose(if back { -1 } else { 1 });
            }
            Key::SwitchKey(k) => self.switch_key(VIRTUAL_KEY(k)),
            Key::SwitchDone => {
                let to = self.st.switch.get(self.st.selected).copied();
                self.end_switch();
                if let Some(h) = to {
                    wins::activate(h);
                }
            }
        }
    }
    fn choose(&mut self, by: isize) {
        let n = self.st.switch.len();
        if n > 0 {
            self.st.selected = (self.st.selected as isize + by).rem_euclid(n as isize) as usize;
            self.dirty |= topic::VIEW;
        }
    }
    pub fn open_switcher(&mut self) {
        if keys::SWITCHING.load(Relaxed) && !self.switch_all.is_empty() {
            self.open(What::Switcher, Some(self.here()), None);
        }
    }
    pub fn end_switch(&mut self) {
        self.cancel(Tick::Switcher);
        keys::SWITCHING.store(false, Relaxed);
        self.st.switch.clear();
        self.switch_all.clear();
        if self.panel() == Some(&What::Switcher) {
            self.close(false);
        }
    }
    fn switch_key(&mut self, k: VIRTUAL_KEY) {
        let filter = !self.st.draft(Field::Filter).is_empty();
        match k {
            VK_ESCAPE => return self.end_switch(),
            VK_LEFT => return self.choose(-1),
            VK_RIGHT => return self.choose(1),
            VK_UP | VK_DOWN => return self.go_switcher(if k == VK_UP { -1.0 } else { 1.0 }),
            VK_DELETE => {
                if let Some(h) = self.st.switch.get(self.st.selected).copied() {
                    wins::close(h);
                    self.st.switch.retain(|x| *x != h);
                    self.switch_all.retain(|x| *x != h);
                    self.st.selected = self.st.selected.min(self.st.switch.len().saturating_sub(1));
                    self.dirty |= topic::VIEW;
                }
                return;
            }
            VK_RETURN => return self.key(keys::Key::SwitchDone),
            VIRTUAL_KEY(0x31..=0x39) if !filter => {
                let i = (k.0 - VK_1.0) as usize;
                if i < self.st.switch.len() {
                    self.st.selected = i;
                    self.key(keys::Key::SwitchDone);
                }
                return;
            }
            VK_BACK => self.st.drafts.entry(Field::Filter).or_default().delete(Move::Left),
            _ => {
                let c = unsafe { char::from_u32(MapVirtualKeyW(k.0 as u32, MAPVK_VK_TO_CHAR) & 0xffff) };
                let Some(c) = c.filter(|c| c.is_alphanumeric() || *c == ' ') else { return };
                self.st.drafts.entry(Field::Filter).or_default().insert(&c.to_lowercase().to_string());
            }
        }
        self.filter_switcher();
    }
    /// One row up or down.
    fn go_switcher(&mut self, dy: f32) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let Some(here) = s.page.out.spots.get(self.st.selected).map(|s| s.r) else { return };
        let best = s.page.out.spots.iter().enumerate().filter(|(_, s)| (s.r.y - here.y) * dy > 1.0).min_by(|a, b| {
            let d = |r: &Rect| (r.y - here.y).abs() * 10.0 + (r.cx() - here.cx()).abs();
            d(&a.1.r).total_cmp(&d(&b.1.r))
        });
        if let Some((i, _)) = best {
            self.st.selected = i;
            self.dirty |= topic::VIEW;
        }
    }
    fn filter_switcher(&mut self) {
        let q = self.st.draft(Field::Filter).trim().to_string();
        let st = &self.st;
        let fits = |h: &isize| {
            let Some(w) = st.wins.iter().find(|w| w.hwnd == *h) else { return false };
            let app = st.owner.get(h).map(|o| st.app_name(o)).unwrap_or_default();
            q.is_empty() || ledge_core::search::score(&q, &app).max(ledge_core::search::score(&q, &w.title)).is_some()
        };
        let v: Vec<isize> = self.switch_all.iter().filter(|h| fits(h)).copied().collect();
        self.st.switch = v;
        self.st.selected = 0;
        self.dirty |= topic::VIEW | topic::EDIT;
        if self.waiting(Tick::Switcher) {
            self.later(Tick::Switcher, 0);
        }
    }

    /// Put a panel that opened by itself under the user's control.
    fn keep_open(&mut self, h: isize) {
        self.soft = false;
        self.cancel(Tick::Unhover);
        if !self.run.hands_off {
            win::focus(h);
        }
    }

    // Dragging from other programs.

    pub fn dragged(&mut self, h: isize, at: Option<(i32, i32)>) {
        let Some(n) = self.index(h) else { return };
        match at {
            Some((x, y)) => {
                self.at_the_edge(n);
                let (x, y) = self.screens[n].point(x, y);
                let on_pill = matches!(self.screens[n].hit(&self.st, x, y), Some((Slot::Bar(Island::Pill), _)));
                if on_pill && self.shown.panel.is_none() && self.st.cfg.home.stash {
                    (self.st.tab, self.st.day) = (Tab::Stash, self.st.today());
                    if let (m, Some(r)) = (self.screens[n].m.id, self.screens[n].island(Island::Pill)) {
                        self.open_soft(What::Home, m, r);
                    }
                }
                self.cancel(Tick::Unhover);
            }
            // A held preview card pins its panel against this too.
            None if self.preview_held() => self.cancel(Tick::Unhover),
            None => self.after(Tick::Unhover, 350),
        }
    }
    pub fn dropped(&mut self, _h: isize, files: Vec<String>, text: Option<String>) {
        use ledge_core::stash::StashKind;
        if !files.is_empty() {
            self.keep(StashKind::Files(files));
        } else if let Some(t) = text.filter(|t| !t.trim().is_empty()) {
            self.keep(StashKind::Text(t));
        }
        if !self.preview_held() {
            self.after(Tick::Unhover, 1200);
        }
    }
    /// Asked for by a screen reader.
    pub fn asked(&mut self, h: isize, id: usize, what: Ask) {
        let Some((slot, place)) = crate::uia::decode(id) else { return };
        let Some(n) = self.index(h) else { return };
        let Some((s, r)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
        match (what, &s.act) {
            (Ask::Focus, _) => self.focus_on(n, slot, place),
            (Ask::Value(v), Act::Slide(x)) => {
                self.slide_to(x, v);
                self.slide_end(x);
            }
            (Ask::Text(t), Act::Field(f)) => {
                self.set_field(Some(*f));
                self.st.drafts.insert(*f, TextBox::new(&t));
                self.dirty |= topic::EDIT;
                self.edited(*f);
            }
            _ => self.act(s.act, At { monitor: self.screens[n].m.id, slot, from: r, x: r.x, y: r.bottom() }),
        }
    }

    /// Beside the pointer, far enough for its shadow not to change the colour being picked.
    pub fn cursor_tip(&mut self, text: String, x: i32, y: i32) {
        let id = util::monitor_at(x, y);
        let Some(s) = self.screens.iter().find(|s| s.m.id == id) else { return };
        let (ux, uy) = s.point(x - s.m.x, y - s.m.y);
        let side = if ux + 180.0 > s.ctx.w { -90.0 } else { 90.0 };
        self.shown.picker = Some(Panel { what: What::Tip(text), monitor: id, from: rect(ux + side - 20.0, uy + 10.0, 40.0, 20.0) });
        self.dirty |= topic::VIEW;
    }
}

fn first_tray<'a>(mut spots: impl Iterator<Item = (Place, &'a Act)>) -> Option<Place> {
    spots.find_map(|(p, a)| matches!(a, Act::Tray(_)).then_some(p))
}

fn pointer_moved(origin: &mut Option<(i32, i32)>, at: (i32, i32)) -> bool {
    match *origin {
        Some(start) if (at.0 - start.0).abs().max((at.1 - start.1).abs()) <= 4 => false,
        Some(_) => {
            *origin = None;
            true
        }
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win_b_skips_controls_and_hidden_icons() {
        let controls = [(Place::Chrome(0), &Act::Wifi(true))];
        assert_eq!(first_tray(controls.into_iter()), None);
        let icons = [(Place::Chrome(1), &Act::Tray(3)), (Place::Chrome(2), &Act::Tray(6))];
        assert_eq!(first_tray(controls.into_iter().chain(icons)), Some(Place::Chrome(1)));
    }

    #[test]
    fn switcher_ignores_still_cursor_until_it_moves() {
        let mut origin = Some((500, 300));
        assert!(!pointer_moved(&mut origin, (500, 300)));
        assert!(!pointer_moved(&mut origin, (504, 297)));
        assert_eq!(origin, Some((500, 300)));
        assert!(pointer_moved(&mut origin, (505, 300)));
        assert_eq!(origin, None);
        assert!(pointer_moved(&mut origin, (500, 300)));
    }
}
