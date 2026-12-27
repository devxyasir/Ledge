//! The program: one thread that waits, hears what happened, changes the state and repaints
//! what the change touched. Between events it sleeps.
use crate::icons::FACE;
use crate::jobs::{self, Link, Loader, Msg};
use crate::overlay::{in_the_middle, Overlay, Panel, Scene, Shown, Side, Slot};
use crate::state::*;
use crate::surface::{Place, Poke, LEAP};
use crate::update::Answer;
use crate::views::topic;
use crate::win::{self, Call, Ev};
use ledge_compose::{Bitmap, Gfx};
use ledge_core::agents::{Agent, Phase};
use ledge_core::color::Palette;
use ledge_core::config::{Agents, BrowserIcons, Config, Edge, Glass, Hide, Island, Lang, MotionSpeed, MotionStyle, Seat, Theme};
use ledge_core::edit::TextBox;
use ledge_core::i18n::tr;
use ledge_core::release::{Check, Memory, News, Version};
use ledge_core::stash::StashKind;
use ledge_core::store::{self, KeptTimer};
use ledge_core::tray_menu::{self, Foreground, MenuFocus};
use ledge_core::usage::{self, Turn};
use ledge_core::{rect, Rect};
use ledge_motion::{Motion, Speed, Style};
use ledge_platform as os;
use ledge_platform::{audio, keys, media, net, notify, power, taskbar, tray, util, wins};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Things that happen at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    Minute,
    Second,
    Stats,
    /// Something the pill shows has run out.
    Pill,
    Windows,
    /// Is anything covering a screen?
    Look,
    Cover,
    Tip,
    /// The pointer left a preview.
    Unhover,
    /// Nothing has come of what was started.
    Passing,
    /// Put what was chosen where the user was writing.
    Paste,
    /// The picture of a screenshot reaches the pill.
    Land,
    /// What is being dragged hangs straight again.
    Level,
    Reveal,
    /// The assistant's reply typing itself out.
    Typing,
    /// Is the window on the pointer still wanted there?
    Haul,
    /// Icons of what is being started hop again.
    Hop,
    Switcher,
    Apps,
    Files,
    Towns,
    Rescan,
    Weather,
    Calendars,
    Github,
    Limits,
    Agents,
    /// Is there a new version?
    Update,
    /// What an update has left behind can go.
    Clean,
    Save,
    Restyle,
    Display,
    Trim,
    /// The second click of a double click on a tray icon did not come.
    TrayClick,
    /// Give a tray app time to take focus or finish exiting.
    TrayMenu,
    /// A scrollbar arrow is being held down: step again.
    ScrollRepeat,
    /// The season looks at the date, the weather and the hour again.
    /// Five minutes apart while a season stands; never in Normal.
    Seasons,
    /// Seasons cursor touch: read the pointer without capturing
    /// clicks; cut winter snow, bend spring grass, scatter autumn
    /// leaves. Only while such a season runs; sleeps otherwise.
    SnowTrail,
    /// The computer's move in a game, and its pop animation. Only
    /// scheduled while the game hub is open and something moves.
    Game,
}

/// Change stamps for the two agent sources: T3 Code's database and the
/// hook event files.
type AgentStamps = (Option<(u64, std::time::SystemTime)>, Option<(usize, u64, std::time::SystemTime)>);

struct TrayMenu {
    window: isize,
    pid: u32,
    input: isize,
    focus: MenuFocus,
}

/// After this many failures the taskbar comes back while we keep trying.
const GIVE_BACK: u32 = 3;
/// How long a login code is offered.
const CODE: Duration = Duration::from_secs(45);
/// How often to look for a new version, in milliseconds.
const LOOK: u64 = 6 * 60 * 60_000;

/// What must be written to disk.
#[derive(Default)]
pub struct Unsaved {
    pub config: bool,
    pub todos: bool,
    pub own: bool,
    pub stash: bool,
    pub screen: bool,
}

/// Something is being started. Until its window comes, the keyboard stays where it was, and that may be
/// with us. Windows lets the new window have it only sometimes: not after the next key, and that is
/// already the release of Enter; and not if a program hands the work to a copy that is running, as browsers do.
struct Passing {
    /// Who had the keyboard at the start, and who gets it back if nothing comes.
    holder: isize,
    before: isize,
    /// The windows that were open then.
    known: Vec<isize>,
}

pub struct Services {
    pub audio: Sender<audio::Cmd>,
    pub media: Sender<media::Cmd>,
    pub net: Sender<net::Cmd>,
    pub notes: Sender<notify::Cmd>,
    pub light: Sender<power::Cmd>,
    pub stats: Sender<Option<bool>>,
    pub clips: Sender<()>,
    pub loader: Loader,
}

/// How it was started.
#[derive(Clone, Copy, Default)]
pub struct Run {
    /// Beside the Windows taskbar: no keys taken, nothing hidden.
    pub trial: bool,
    /// Never take the keyboard; for automatic checks.
    pub hands_off: bool,
    /// Only on these screens: the first is bit 0. None of them means whatever the settings say.
    pub screens: u32,
}

pub struct App {
    pub gfx: Rc<Gfx>,
    pub st: State,
    pub motion: Motion,
    pub run: Run,
    pub link: Link,
    rx: Receiver<Msg>,
    host: isize,
    pub to: Services,
    pub screens: Vec<Overlay>,
    pub shown: Shown,
    pub dirty: u32,
    timers: Vec<(Tick, Instant)>,
    pub unsaved: Unsaved,
    lister: wins::Lister,
    walls: HashMap<isize, Rc<Bitmap>>,
    /// How full each limit was at the last look: account, limit, length.
    used_up: HashMap<(String, String, i64), f32>,
    /// When T3 Code and the hook event files last changed; `None` forces a
    /// fresh read (start, or the Agents setting changed).
    agents_at: Option<AgentStamps>,
    // The pointer and the keyboard.
    pub hover: Option<(isize, Slot, Option<Place>)>,
    /// Where it is, on which input window.
    pub pointer: Option<(isize, f32, f32)>,
    /// Where the last event had it, on the desktop.
    pub last: (i32, i32),
    /// Cursor position when the switcher opened; hover selection waits until it moves.
    pub switch_cursor: Option<(i32, i32)>,
    /// Parts of a wheel step not used yet.
    pub turned: i32,
    pub grab: crate::input::Grab,
    pub focus_tray: bool,
    pub focus: Option<(isize, Slot, Place)>,
    /// What the place with the focus is called.
    pub focus_name: String,
    /// The panel was opened by pointing, so it leaves with the pointer and never takes the keyboard.
    pub soft: bool,
    /// Until when a preview panel that a card was just dragged in
    /// stays open even though the pointer has left it: the drop gets
    /// a short grace, and pointing back at the panel cancels it.
    pub preview_grace_until: Option<Instant>,
    /// Whose keyboard it was before a panel took it.
    before: isize,
    active: bool,
    tray_menu: Option<TrayMenu>,
    passing: Option<Passing>,
    // The world outside.
    /// Screens covered by something that is full screen, and those where a window reaches the bar.
    pub covered: Vec<isize>,
    reached: Vec<isize>,
    /// The screen where the pointer called the bar back.
    pub revealed: Option<isize>,
    pub game: bool,
    visible: bool,
    listening: bool,
    used: (String, i64),
    /// The last notification shown, and when.
    said: (String, Instant),
    /// How many times in a row the screens could not be set up.
    failed: u32,
    pub tray_click: Option<(usize, Instant)>,
    /// Apps being started, how many windows each had before, and how many hops are left.
    starting: Vec<(String, usize, u32)>,
    pub switch_all: Vec<isize>,
    // What was copied; see `clips`.
    pub pasting: Option<crate::clips::Pasting>,
    pub flight: Option<crate::clips::Flight>,
    pub shots: ledge_core::stash::ShotOffers,
    /// The last version of a screenshot that is being drawn on.
    pub sketch: Option<u64>,
    /// What is being dragged into another program.
    pub taking: Option<crate::clips::Taking>,
    /// Bring what is selected into view after the next painting.
    pub reveal: bool,
    apps_at: Option<Instant>,
    /// How long to wait before each further look at them, the next one last.
    apps_again: Vec<u64>,
    /// About updates, from one run to the next.
    memory: Memory,
    /// The pins the order of the apps was made for.
    pins_were: Vec<String>,
    /// The microphone, while the user has it switched on.
    pub mic: Option<os::mic::Mic>,
    /// The microphone was opened only for the Settings speech test, so it
    /// closes again when the test ends, whatever the settings say.
    pub voice_test_mic: bool,
    /// Cancels the running install; settings as they were before it, for
    /// putting back if the install or the configuring fails.
    pub setup_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    pub setup_before: Option<ledge_core::agent::AgentCfg>,
    /// The season standing now and since when (its piles grow from
    /// there), the last line written to seasons.log, and whether the
    /// battery saver is on.
    season_since: Option<(ledge_core::seasons::Season, Instant)>,
    snow_last: Option<(i32, i32, Instant)>,
    season_logged: String,
    /// When the season window's z-order was last re-asserted, how
    /// many cursor-touch wakeups have run, and when island caps
    /// last repainted: the optimisation budgets, in one place.
    season_z_at: Option<Instant>,
    season_wakeups: u64,
    cap_painted_at: Option<Instant>,
    cap_dirty: bool,
    saver: bool,
    quit: bool,
}

pub fn file(name: &str) -> PathBuf {
    util::data_dir().join(name)
}

impl App {
    pub fn new(run: Run) -> Result<App> {
        let _ = std::fs::create_dir_all(util::data_dir());
        let cfg = Config::load(&file("config.toml"));
        let look = util::system_look();
        win::register()?;
        let host = win::host()?;
        let (link, rx) = Link::new(host);
        let gfx = Gfx::new()?;
        gfx.shared.set_family(&cfg.look.font);
        let mut st = State::new(cfg, look);
        st.user = util::user_name();
        st.todos = store::load(&file("todos.json"));
        st.own = store::load(&file("events.json"));
        st.stash = store::load(&file("stash.json"));
        st.screen = store::load(&file("screen.json"));
        st.battery = power::battery();
        crate::install::refresh_detect(&mut st);
        st.autostart = crate::install::autostart();
        let to = Services {
            audio: audio::start(link.post(Msg::Sound)),
            media: media::start(link.post(Msg::Track)),
            net: net::start(link.post(Msg::Net)),
            notes: notify::start(link.post(Msg::Notes)),
            light: power::brightness(link.post(Msg::Screens)),
            stats: jobs::stats(&link),
            clips: jobs::clips(&link),
            loader: Loader::new(&link),
        };
        let mut a = App {
            gfx,
            st,
            motion: Motion::default(),
            run,
            link,
            rx,
            host,
            to,
            screens: vec![],
            shown: Shown::default(),
            dirty: topic::ALL,
            timers: vec![],
            unsaved: Unsaved::default(),
            lister: wins::Lister::default(),
            walls: HashMap::new(),
            used_up: HashMap::new(),
            agents_at: None,
            hover: None,
            pointer: None,
            last: (0, 0),
            switch_cursor: None,
            turned: 0,
            grab: crate::input::Grab::None,
            focus_tray: false,
            focus: None,
            focus_name: String::new(),
            soft: false,
            preview_grace_until: None,
            before: 0,
            passing: None,
            active: false,
            tray_menu: None,
            covered: vec![],
            reached: vec![],
            revealed: None,
            game: false,
            visible: true,
            listening: false,
            used: (String::new(), util::now()),
            said: (String::new(), Instant::now()),
            failed: 0,
            tray_click: None,
            starting: vec![],
            switch_all: vec![],
            pasting: None,
            flight: None,
            shots: Default::default(),
            sketch: None,
            taking: None,
            reveal: false,
            season_since: None,
            snow_last: None,
            season_logged: String::new(),
            season_z_at: None,
            season_wakeups: 0,
            cap_painted_at: None,
            cap_dirty: false,
            saver: power::battery_saver(),
            apps_at: None,
            apps_again: vec![],
            memory: store::load(&crate::update::memory_file()),
            pins_were: vec![],
            mic: None,
            voice_test_mic: false,
            setup_cancel: None,
            setup_before: None,
            quit: false,
        };
        a.tidy();
        a.look();
        a.windows();
        a.build()?;
        a.take_over();
        a.sync_mic();
        // Everything else arrives while the bar is already there.
        wins::watch(a.link.post(Msg::Windows));
        os::privacy::watch(a.link.post(Msg::InUse));
        os::apps::watch(a.link.post(|()| Msg::AppsChanged));
        a.refresh_apps();
        a.wallpaper();
        a.power();
        let now = Instant::now();
        for t in [Tick::Minute, Tick::Weather, Tick::Calendars, Tick::Github, Tick::Limits, Tick::Agents, Tick::Look] {
            a.at(t, now);
        }
        a.arrived();
        if !a.st.cfg.general.welcomed && !run.hands_off {
            a.open(What::Welcome(0), None, None);
        }
        Ok(a)
    }

    // Time.

    /// Do this at `when`; an earlier appointment is kept.
    pub fn at(&mut self, t: Tick, when: Instant) {
        match self.timers.iter_mut().find(|x| x.0 == t) {
            Some(x) => x.1 = x.1.min(when),
            None => self.timers.push((t, when)),
        }
    }
    pub fn after(&mut self, t: Tick, ms: u64) {
        self.at(t, Instant::now() + Duration::from_millis(ms));
    }
    /// Do this `ms` from now, however often it was asked for before.
    pub fn later(&mut self, t: Tick, ms: u64) {
        self.cancel(t);
        self.after(t, ms);
    }
    pub fn cancel(&mut self, t: Tick) {
        self.timers.retain(|x| x.0 != t);
    }
    pub fn waiting(&self, t: Tick) -> bool {
        self.timers.iter().any(|x| x.0 == t)
    }

    pub fn main_loop(&mut self) {
        while !self.quit {
            let next = self.settle();
            // The compositor sends what was changed from inside `GetMessageW`. Waiting in any
            // other way, however similar, leaves its changes lying around until something else happens.
            unsafe {
                let mut m = MSG::default();
                let due = next.is_some_and(|t| t <= Instant::now());
                if !due {
                    let ms = next.map_or(60_000, |t| t.saturating_duration_since(Instant::now()).as_millis().min(60_000) as u32 + 1);
                    SetTimer(Some(util::hwnd(self.host)), 1, ms, None);
                    if !GetMessageW(&mut m, None, 0, 0).as_bool() {
                        self.quit = true;
                    }
                    // Without this the key that wakes us up types nothing.
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    if m.message == WM_QUIT {
                        self.quit = true;
                    }
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            while let Some(e) = win::next() {
                self.event(e);
            }
            self.link.awake();
            while let Ok(m) = self.rx.try_recv() {
                self.message(m);
            }
            let now = Instant::now();
            let due: Vec<Tick> = self.timers.iter().filter(|t| t.1 <= now).map(|t| t.0).collect();
            for t in due {
                self.cancel(t);
                self.tick(t);
            }
        }
        self.leave();
    }

    /// Repaint what changed and find out when something happens next.
    fn settle(&mut self) -> Option<Instant> {
        self.sync_seasons(false);
        if self.dirty != 0 {
            self.aside();
            let dirty = std::mem::take(&mut self.dirty);
            self.refresh(dirty);
        }
        let now = Instant::now();
        let mut next = None::<Instant>;
        for s in &mut self.screens {
            if let Some(t) = s.tick(now) {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
        }
        self.timers.iter().map(|t| t.1).chain(next).min()
    }

    fn refresh(&mut self, dirty: u32) {
        let mut failed = false;
        for s in &mut self.screens {
            failed |= s.refresh(&self.st, self.motion, &self.shown, dirty).is_err();
        }
        // The graphics device can be taken away at any time: a driver update, a crash, sleep.
        if failed && self.gfx.recover() {
            self.restyle();
            for s in &mut self.screens {
                let _ = s.refresh(&self.st, self.motion, &self.shown, topic::ALL);
            }
        }
        let wanted: Vec<String> = self.st.wanted.borrow_mut().drain().collect();
        self.take_off();
        if std::mem::take(&mut self.reveal) {
            if let Some((n, slot)) = self.front() {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
                    let what = s.what.clone();
                    s.page.reveal(cx, &what)
                });
            }
        }
        if !wanted.is_empty() {
            self.thin_out();
        }
        for k in wanted {
            // Remember that it is on its way, or it would be asked for with every repaint.
            if self.st.icons.borrow_mut().insert(k.clone(), None).is_none() {
                self.to.loader.load(k);
            }
        }
        self.check_focus();
        self.demand();
        crate::uia::publish(self);
    }

    /// Start and stop whatever costs something, depending on what is on show.
    fn demand(&mut self) {
        let bar = self.visible && !self.game && self.screens.iter().any(|s| s.side == Side::Here);
        let widget = match self.shown.panel.as_ref().map(|p| &p.what) {
            Some(What::Widget(i)) => Some(*i),
            _ => None,
        };
        let measured = |i: &Island| matches!(i, Island::Memory | Island::Cpu | Island::Disk | Island::Network);
        let stats = widget.is_some_and(|i| measured(&i)) || bar && self.st.cfg.bar.order.iter().any(measured);
        if stats && !self.waiting(Tick::Stats) {
            // Real numbers as soon as possible: the processor's load needs two looks.
            self.after(
                Tick::Stats,
                if self.st.cpu.len() < 2 {
                    250
                } else if widget.is_some() {
                    1000
                } else {
                    2000
                },
            );
        } else if !stats {
            self.cancel(Tick::Stats);
        }
        // The second hand: a running timer, or a song that is being looked at.
        let home = self.shown.panel.as_ref().is_some_and(|p| matches!(p.what, What::Home | What::Calendar));
        let playing = self.st.track.as_ref().is_some_and(|t| t.playing);
        let running = self.st.timer.as_ref().filter(|t| t.paused.is_none()).map(|t| t.left());
        if let Some(left) = running {
            let ms = left.subsec_millis() as u64 + 2;
            self.after(Tick::Second, if ms > 990 || left.is_zero() { 1 } else { ms });
        } else if home && playing || self.st.stopwatch.running() || self.st.cfg.clock.show_seconds {
            self.after(Tick::Second, if self.st.stopwatch.running() { 100 } else { 1000 });
        }
        // When does what the pill shows run out?
        let now = Instant::now();
        let ends = [self.st.volume_until, self.st.toast.as_ref().map(|t| t.until), self.st.code.as_ref().map(|c| c.until), self.st.shot.map(|s| s.until)];
        if let Some(t) = ends.into_iter().flatten().filter(|t| *t > now).min() {
            self.cancel(Tick::Pill);
            self.at(Tick::Pill, t);
        }
        let dance = self.visible && !self.game && playing && !self.motion.reduced && self.screens.iter().any(|s| s.has_wave());
        if dance != self.listening {
            self.listening = dance;
            if dance {
                audio::listen(self.link.post(Msg::Levels));
            } else {
                audio::stop_listening();
                for s in &self.screens {
                    s.levels(&[0.0; 5], Duration::from_millis(250));
                }
            }
        }
    }

    fn tick(&mut self, t: Tick) {
        match t {
            Tick::Minute => {
                self.st.now = util::local_now();
                self.dirty |= topic::CLOCK | topic::AGENDA;
                self.power();
                self.screen_time();
                self.after(Tick::Minute, (60 - self.st.now.rem_euclid(60)) as u64 * 1000 + 20);
            }
            Tick::Second => {
                if self.st.timer.as_ref().is_some_and(|t| t.paused.is_none() && t.left().is_zero()) {
                    self.timer_done();
                }
                if self.st.cfg.clock.show_seconds {
                    self.st.now = util::local_now();
                    self.dirty |= topic::CLOCK;
                }
                self.dirty |= topic::TIMER | if self.shown.panel.as_ref().is_some_and(|p| p.what == What::Home) { topic::MEDIA } else { 0 };
            }
            Tick::Stats => {
                let top = match self.shown.panel.as_ref().map(|p| &p.what) {
                    Some(What::Widget(Island::Memory)) => Some(true),
                    Some(What::Widget(Island::Cpu)) => Some(false),
                    _ => None,
                };
                let _ = self.to.stats.send(top);
            }
            Tick::Pill => {
                let now = Instant::now();
                if self.st.toast.as_ref().is_some_and(|t| t.until <= now) {
                    self.st.toast = None;
                }
                if self.st.code.as_ref().is_some_and(|c| c.until <= now) {
                    self.st.code = None;
                    if self.soft && self.panel() == Some(&What::Code) {
                        self.close(false);
                    }
                }
                self.shot_expires();
                self.dirty |= topic::PILL | topic::NOTES;
            }
            Tick::Paste => self.go_on_pasting(),
            Tick::Land => self.land(),
            Tick::Level => self.level(),
            Tick::Windows => {
                self.windows();
                self.look_around();
            }
            Tick::Passing => {
                if let Some(p) = self.passing.take() {
                    let ours = self.screens.iter().any(|s| s.input == p.holder);
                    if ours && wins::foreground() == p.holder && self.shown.panel.is_none() && wins::exists(p.before) {
                        wins::activate(p.before);
                    }
                }
            }
            Tick::Haul => self.haul(),
            Tick::Look => {
                self.look_around();
                self.after(Tick::Look, 2000);
            }
            Tick::Seasons => self.sync_seasons(true),
            Tick::SnowTrail => self.snow_trail(),
            Tick::Game => self.game_tick(),
            Tick::Cover => taskbar::cover(),
            Tick::Tip => self.show_tip(),
            Tick::Unhover => {
                // Never while a preview card is being dragged: the
                // panel is pinned until the drop, which schedules the
                // grace itself. A grace still running is waited out.
                if self.st.preview_drag.is_some() || matches!(self.grab, crate::input::Grab::Preview { .. }) {
                } else if let Some(left) = self.preview_grace_until.and_then(|until| until.checked_duration_since(Instant::now())).filter(|left| !left.is_zero()) {
                    self.after(Tick::Unhover, left.as_millis() as u64);
                } else if self.soft {
                    self.close(false);
                }
            }
            Tick::Reveal => {
                if let Some(s) = self.screens.iter().find(|s| s.side != Side::Here && !self.covered.contains(&s.m.id) && self.at_edge(s)) {
                    self.revealed = Some(s.m.id);
                    self.look_around();
                }
            }
            Tick::Typing => {
                let done = match self.st.agent_reveal {
                    Some((i, started)) => {
                        self.st.chat.get(i).is_none_or(|(_, text)| ledge_core::presence::reveal(text, started.elapsed().as_millis() as u64, ledge_core::presence::DEFAULT_CHARS_PER_SEC).done)
                    }
                    None => true,
                };
                if done {
                    self.st.agent_reveal = None;
                } else {
                    self.after(Tick::Typing, 50);
                }
                self.dirty |= topic::AGENT;
            }
            Tick::Hop => self.hop(),
            Tick::Switcher => self.open_switcher(),
            Tick::Apps => {
                self.apps_at = None;
                self.refresh_apps();
                if let Some(ms) = self.apps_again.pop() {
                    self.after(Tick::Apps, ms);
                }
            }
            Tick::Files => {
                let q = self.st.draft(Field::Search).trim().to_string();
                if self.st.cfg.search.files && q.chars().count() >= 2 {
                    jobs::files(&self.link, q);
                }
            }
            Tick::Towns => {
                let q = self.st.draft(Field::Town).trim().to_string();
                if q.chars().count() >= 2 {
                    jobs::towns(&self.link, &q);
                }
            }
            Tick::Rescan => {
                if matches!(self.panel(), Some(What::Quick(Quick::Wifi | Quick::Bluetooth))) {
                    let _ = self.to.net.send(net::Cmd::Scan);
                    self.after(Tick::Rescan, 10_000);
                }
            }
            Tick::Weather => {
                if let Some(t) = &self.st.cfg.weather.town {
                    jobs::weather(&self.link, t);
                    self.after(Tick::Weather, 30 * 60_000);
                }
            }
            Tick::Calendars => {
                let urls = self.st.cfg.feeds.calendars.clone();
                if !urls.is_empty() {
                    jobs::calendars(&self.link, urls);
                    self.after(Tick::Calendars, 30 * 60_000);
                }
            }
            Tick::Github => {
                if !self.st.cfg.feeds.github.is_empty() {
                    jobs::github(&self.link, &self.st.cfg.feeds.github);
                    self.after(Tick::Github, 60 * 60_000);
                }
            }
            Tick::Limits => {
                jobs::limits(&self.link, &self.st.cfg.ai);
                self.after(Tick::Limits, if self.st.cfg.bar.order.contains(&Island::Ai) { 60_000 } else { 600_000 });
            }
            Tick::Agents => {
                // Hook agents report whether or not T3 Code alerts are on:
                // connecting them was the consent. Only the stamps are
                // asked every two seconds; the files are read on change.
                let t3 = self.st.cfg.alerts.agents != Agents::Off;
                let stamp = (t3.then(|| ledge_platform::agents::root().and_then(|r| ledge_platform::agents::stamp(&r))).flatten(), ledge_platform::agents::hook_stamp(&crate::install::agents_dir()));
                if self.agents_at.as_ref() != Some(&stamp) {
                    self.agents_at = Some(stamp);
                    jobs::agents(&self.link, t3);
                }
                // Done leaves the pill after 8 seconds and stale Working
                // ages to Idle, even when no file changes.
                if self.st.agents.iter().flatten().any(|a| matches!(a.phase, Phase::Done | Phase::Working)) {
                    self.dirty |= topic::PILL;
                    if self.panel() == Some(&What::Agent) {
                        self.dirty |= topic::AGENT;
                    }
                }
                self.after(Tick::Agents, 2000);
            }
            Tick::Update => {
                // The clock's check. It keeps its appointment even when a
                // check or an install is already running, so the rhythm
                // does not die; Off is the only thing that stops it, and
                // switching back on starts it again (see `set`).
                if self.st.cfg.general.update_mode != ledge_core::config::UpdateMode::Off {
                    self.check_for_update(false);
                    self.after(Tick::Update, LOOK);
                }
            }
            Tick::Clean if self.st.update.busy() => {}
            Tick::Clean => crate::update::clean(),
            Tick::Save => self.save(),
            Tick::Restyle => self.restyle(),
            Tick::Display => self.rebuild(),
            Tick::Trim => {
                if self.shown.panel.is_none() {
                    self.thin_out();
                    self.gfx.trim();
                    util::give_back();
                }
            }
            Tick::TrayClick => self.tray_click = None,
            Tick::TrayMenu => self.tray_foreground(true),
            Tick::ScrollRepeat => self.scroll_repeat(),
        }
    }

    // What the system says.

    fn event(&mut self, e: Ev) {
        match e {
            Ev::Active(h, on) => {
                if !self.screens.iter().any(|s| s.input == h) {
                    return;
                }
                self.active = on;
                if self.tray_menu.is_some() {
                    self.tray_foreground(false);
                    return;
                }
                // Clicking anywhere else closes what is open.
                if !on && !self.soft && self.shown.panel.is_some() && !matches!(self.panel(), Some(What::Switcher | What::Welcome(_))) {
                    self.close(false);
                } else if !on {
                    self.close_menu();
                }
            }
            Ev::Shell(code, h) => self.shell(code, h),
            Ev::Clipboard => {
                if self.st.cfg.feeds.clipboard {
                    let _ = self.to.clips.send(());
                }
            }
            Ev::Settings(what) => {
                // SPI_SETDESKWALLPAPER
                if what == 0x14 {
                    self.wallpaper();
                }
                let look = util::system_look();
                if look != self.st.look {
                    self.st.look = look;
                    self.look();
                    self.restyle();
                    self.wallpaper();
                }
                self.after(Tick::Display, 400);
            }
            Ev::Display => self.after(Tick::Display, 400),
            Ev::Resumed => {
                self.after(Tick::Display, 800);
                self.after(Tick::Minute, 0);
                for t in [Tick::Weather, Tick::Calendars, Tick::Github] {
                    self.later(t, 8000);
                }
                let _ = self.to.net.send(net::Cmd::Refresh);
            }
            Ev::Visible(on) => {
                self.screen_time();
                self.visible = on;
                self.dirty |= topic::CLOCK;
            }
            Ev::Power => self.power(),
            Ev::Explorer => {
                // A new taskbar knows nothing about the old one, nor about our strips.
                if !self.run.trial {
                    taskbar::cover_again();
                }
                for s in &mut self.screens {
                    s.forget_strip();
                }
                self.reserve();
                self.after(Tick::Cover, 1500);
            }
            Ev::Ending => {
                self.screen_time();
                self.save();
            }
            Ev::Call(Call::Quit) => self.quit(),
            Ev::Call(Call::Show) => self.open(What::Settings(Page::General), None, None),
            Ev::Drop(h, files, text) => self.dropped(h, files, text),
            Ev::Drag(h, at) => self.dragged(h, at),
            Ev::Ask(h, n, a) => self.asked(h, n, a),
            e => self.input(e),
        }
    }

    fn shell(&mut self, code: u32, h: isize) {
        const ACTIVATED: [u32; 2] = [4, 0x8004];
        const FLASH: u32 = 0x8006;
        if code == FLASH && self.pass_to(h) {
            return;
        }
        if code == FLASH {
            if h != self.st.active && self.st.attention.insert(h) {
                self.dirty |= topic::APPS;
                if let Some(id) = self.st.owner.get(&h).cloned() {
                    self.poke(&id, Poke::Hop(LEAP));
                }
            }
            return;
        }
        if ACTIVATED.contains(&code) {
            self.activated();
            for s in &self.screens {
                // A tray app's own popup must be free to appear over Quick settings.
                if !self.tray_menu.as_ref().is_some_and(|menu| menu.input == s.input) {
                    s.raise();
                }
            }
        }
        self.after(Tick::Windows, 40);
    }
    /// Something is about to be started: its window is to have the keyboard.
    pub fn expect(&mut self) {
        let known = self.st.wins.iter().filter(|w| !w.minimized).map(|w| w.hwnd).collect();
        let holder = wins::foreground();
        self.passing = Some(Passing { holder, before: self.before, known });
        // Started from the bar, the keyboard is with another program, where somebody may go on typing.
        let ours = self.screens.iter().any(|s| s.input == holder);
        self.later(Tick::Passing, if ours { 15_000 } else { 5000 });
        wins::let_forward();
    }
    /// This is the window that was started, or one that wants to come forward and may not.
    fn pass_to(&mut self, h: isize) -> bool {
        let Some(p) = self.passing.take() else { return false };
        self.cancel(Tick::Passing);
        // Somebody else has the keyboard by now, most likely the right one.
        let still = wins::foreground() == p.holder && h != p.holder;
        if still {
            wins::activate(h);
        }
        still
    }
    /// Let the icon of an app feel something, wherever it can be seen.
    /// `id` may be an app or one of its per-profile groups; an app pokes
    /// every icon it stands as.
    pub fn poke(&mut self, id: &str, p: Poke) {
        let mut keys: Vec<String> = self.st.tasks.iter().filter(|t| t.id == id || t.app == id).map(|t| t.id.clone()).collect();
        if keys.is_empty() {
            keys.push(id.into());
        }
        for s in self.screens.iter_mut().filter(|s| s.side == Side::Here) {
            for key in &keys {
                let _ = s.with(&self.st, self.motion, Slot::Bar(Island::Apps), |cx, s| s.page.poke(cx, key, p));
            }
        }
    }
    /// The icon hops until the app has a new window, or it takes too long.
    pub fn starts(&mut self, id: &str) {
        let had = self.open_windows(id);
        self.starting.retain(|s| s.0 != id);
        // An app that is open already may only come to the front.
        self.starting.push((id.into(), had, if had > 0 { 2 } else { 8 }));
        self.later(Tick::Hop, 0);
    }
    fn open_windows(&self, id: &str) -> usize {
        // An app id counts every profile icon's windows; a group key
        // counts only its own.
        match self.st.tasks.iter().find(|t| t.id == id && t.app != id) {
            Some(t) => t.windows.len(),
            None => self.st.tasks.iter().filter(|t| t.app == id).map(|t| t.windows.len()).sum(),
        }
    }
    fn hop(&mut self) {
        let mut list = std::mem::take(&mut self.starting);
        list.retain_mut(|(id, had, left)| {
            let on = *left > 0 && self.open_windows(id) <= *had;
            if on {
                *left -= 1;
                self.poke(id, Poke::Hop(LEAP));
            }
            on
        });
        self.starting = list;
        let time = self.motion.hop();
        if !self.starting.is_empty() && !time.is_zero() {
            self.after(Tick::Hop, time.as_millis() as u64 + 40);
        }
    }
    /// Another window came to the front.
    fn activated(&mut self) {
        let h = wins::root_owner(wins::foreground());
        if self.screens.iter().any(|s| s.input == h) || h == 0 {
            return;
        }
        if self.st.active != h {
            self.screen_time();
            self.st.active = h;
            self.st.attention.remove(&h);
            self.dirty |= topic::APPS;
        }
        self.used.0 = self.st.owner.get(&h).cloned().unwrap_or_default();
        self.games_auto_pause();
    }

    pub fn message(&mut self, m: Msg) {
        let st = &mut self.st;
        match m {
            Msg::Key(k) => self.key(k),
            Msg::Track(players) => {
                let t = players.current.clone();
                st.players = players.all;
                let new = t.as_ref().and_then(|t| t.cover.clone());
                match new {
                    Some(p) => {
                        if !st.cover.as_ref().is_some_and(|c| std::sync::Arc::ptr_eq(&c.0, &p)) {
                            let tint = ledge_core::color::accent(&p.rgba());
                            st.cover = Some((p.clone(), Bitmap::new(p.w, p.h, p.bgra.clone()), tint));
                        }
                    }
                    None => st.cover = None,
                }
                st.track = t;
                self.dirty |= topic::MEDIA;
            }
            Msg::Levels(v) => {
                st.levels = v;
                for s in self.screens.iter().filter(|s| s.has_wave()) {
                    s.levels(&v, Duration::from_millis(60));
                }
            }
            Msg::Sound(s) => {
                // While a slider is being dragged it knows better.
                let mine = matches!(&self.grab, crate::input::Grab::Slide(Slide::Volume | Slide::App(_), ..));
                if !mine && st.sound != s {
                    st.sound = s;
                    self.dirty |= topic::SOUND;
                }
            }
            Msg::Net(n) => {
                if st.net != n {
                    st.net = n;
                    self.dirty |= topic::NET;
                }
            }
            Msg::Screens(v) => {
                if !matches!(&self.grab, crate::input::Grab::Slide(Slide::Brightness(_), ..)) {
                    st.screens = v;
                    self.dirty |= topic::SOUND;
                }
            }
            Msg::InUse(v) => {
                st.in_use = v;
                self.dirty |= topic::PRIVACY;
            }
            Msg::Notes(e) => self.notes(e),
            Msg::Tray(e) => self.tray(e),
            Msg::Windows(wins::Change::List) => self.after(Tick::Windows, 40),
            Msg::Windows(wins::Change::Foreground) => {
                self.tray_foreground(false);
                // An overlay taking the foreground (snipping above all) ducks the bar at once.
                self.after(Tick::Look, 30);
            }
            Msg::Windows(wins::Change::Moved) => {
                self.after(Tick::Look, 60);
                if self.st.cfg.bar.apps_per_screen {
                    // A window may have crossed to another screen; the
                    // bars must trade its app button without waiting.
                    self.later(Tick::Windows, 120);
                }
            }
            Msg::Windows(wins::Change::Taskbar) => {
                if !self.run.trial {
                    taskbar::cover();
                    self.after(Tick::Cover, 300);
                }
            }
            Msg::Stats(s, top) => {
                st.cpu.push_back(s.cpu);
                st.traffic.push_back((s.down as f32, s.up as f32));
                while st.cpu.len() > 60 {
                    st.cpu.pop_front();
                }
                while st.traffic.len() > 60 {
                    st.traffic.pop_front();
                }
                st.stats = s;
                if let Some(t) = top {
                    st.top = t;
                }
                self.dirty |= topic::STATS;
            }
            Msg::Copied(c) => self.copied(c),
            Msg::Dragged => self.drag_on(),
            Msg::Taken(yes) => self.taken(yes),
            Msg::Icon(k, p) => {
                // Whatever is still in use will be asked for again.
                if st.icons.borrow().len() > 500 {
                    st.icons.borrow_mut().retain(|k, _| k.starts_with("tray:"));
                }
                st.icons.borrow_mut().insert(k, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
                self.dirty |= topic::ICONS;
            }
            Msg::Apps(v) => {
                if st.apps == v {
                    return;
                }
                let gone: Vec<String> = st.apps.iter().map(|a| a.id.clone()).filter(|id| !v.iter().any(|a| a.id == *id)).collect();
                if !gone.is_empty() {
                    let mut icons = st.icons.borrow_mut();
                    for id in &gone {
                        icons.remove(id);
                    }
                    self.dirty |= topic::ICONS;
                }
                st.apps = v;
                self.mend_pins();
                self.windows();
                self.refresh_search();
                self.dirty |= topic::APPS | topic::SEARCH;
            }
            Msg::AppsChanged => {
                self.apps_changed(1200);
            }
            Msg::Uninstalled(_, name, Err(e)) => self.say(&format!("{}: {name}", tr("That did not work")), &e),
            Msg::Uninstalled(id, name, Ok(())) => {
                st.apps.retain(|a| a.id != id);
                st.icons.borrow_mut().remove(&id);
                let start = st.cfg.bar.start_pins.clone().filter(|v| v.contains(&id));
                let bar = Some(st.pins().to_vec()).filter(|v| v.contains(&id));
                if start.is_some() || bar.is_some() {
                    let without = |v: Vec<String>| v.into_iter().filter(|p| *p != id).collect::<Vec<_>>();
                    let (start, bar) = (start.map(without), bar.map(without));
                    self.set(|c| {
                        c.bar.start_pins = start.or(c.bar.start_pins.take());
                        c.bar.pins = bar.or(c.bar.pins.take());
                    });
                }
                self.windows();
                self.refresh_search();
                self.dirty |= topic::APPS | topic::SEARCH | topic::ICONS;
                // Its shortcut may go a moment later, so rescan once it has settled.
                self.apps_changed(2000);
                self.say(&tr("{} is uninstalled").replace("{}", &name), "");
            }
            Msg::Pins(v) => {
                st.taskbar_pins = v.iter().map(|p| p.id.clone()).collect();
                st.shortcuts = v;
                self.mend_pins();
                self.windows();
            }
            Msg::Name(exe, name) => {
                st.names.insert(exe, name);
                self.dirty |= topic::APPS | topic::STATS;
            }
            Msg::Recent(v) => {
                // A look that was already on its way when the master
                // switch went off brings nothing back.
                if st.cfg.search.recent {
                    st.recent = v;
                }
                self.dirty |= topic::SEARCH;
            }
            Msg::Files(q, v) => {
                if st.draft(Field::Search).trim() == q {
                    st.results.retain(|h| !matches!(h.icon, IconRef::File(_)));
                    st.results.extend(v.iter().map(crate::search::file_hit));
                    crate::search::sort(&mut st.results);
                    self.dirty |= topic::SEARCH;
                }
            }
            Msg::Weather(w) => match w {
                Some(w) => {
                    st.weather = Some(w);
                    self.dirty |= topic::WEATHER;
                }
                // Perhaps there is no network yet.
                None => self.later(Tick::Weather, 60_000),
            },
            Msg::Towns(v) => {
                st.towns = v;
                self.dirty |= topic::VIEW;
            }
            Msg::Events(v) => {
                st.events = v;
                self.dirty |= topic::AGENDA;
            }
            Msg::Github(v) => {
                st.github = v;
                self.dirty |= topic::GITHUB;
            }
            Msg::Limits(accounts, stats, found) => {
                if st.accounts != accounts || st.agent_stats != stats || st.found != found {
                    (st.accounts, st.agent_stats, st.found) = (accounts, stats, found);
                    self.dirty |= topic::LIMITS;
                }
                self.limits();
            }
            Msg::Release(a) => self.newest(a),
            Msg::Fetched(v) => {
                if st.update.busy() {
                    st.update.stage = Stage::Fetching(v);
                    self.dirty |= topic::UPDATE;
                }
            }
            Msg::Updated(Ok(())) => {
                st.update.stage = Stage::Ready;
                self.dirty |= topic::UPDATE;
                self.keep_timer();
                self.quit();
            }
            Msg::Updated(Err(e)) => {
                // The old version keeps running. One clear message, unless
                // the failure is already on screen in the update panel or
                // in Settings > About, where "Install update" tries again.
                // The next look is an hour later, not a retry loop.
                if !matches!(self.panel(), Some(What::Update | What::Settings(Page::About))) {
                    self.say(tr("Update did not work"), &format!("{e}. {}", tr("This version keeps running; Ledge will look again later.")));
                }
                self.st.update.stage = Stage::Failed(e);
                self.dirty |= topic::UPDATE;
                if self.st.cfg.general.update_mode != ledge_core::config::UpdateMode::Off {
                    self.later(Tick::Update, 60 * 60_000);
                }
            }
            Msg::Agents(now) => {
                if st.agents.as_ref() != Some(&now) {
                    self.agents(now);
                }
            }
            Msg::Wallpaper(small, accent, blurred) => {
                st.wallpaper = Some(Bitmap::new(small.w, small.h, small.bgra));
                self.walls = blurred.into_iter().map(|(id, p)| (id, Bitmap::new(p.w, p.h, p.bgra))).collect();
                let accent = accent.unwrap_or(ledge_core::color::rgb(0x7aa2f7));
                let glass = !self.walls.is_empty();
                if accent != st.accent || glass {
                    st.accent = accent;
                    self.look();
                    self.restyle();
                }
                self.dirty |= topic::WALL;
            }
            Msg::Wallpapers(v) => {
                st.wallpapers = v;
                self.dirty |= topic::WALL;
            }
            Msg::ChosenIcon(id, path) => self.set(move |c| {
                c.bar.icons.insert(id.clone(), path.clone());
            }),
            Msg::Picked(p) => self.picked(p),
            Msg::AgentReply(out) => self.agent_reply(out),
            Msg::ScreenReply(generation, out) => self.screen_reply(generation, out),
            Msg::Voice(e) => self.voice_event(e),
            Msg::Transcript(out) => self.transcript(out),
            Msg::VoicePreview(out) => self.voice_preview_done(out),
            Msg::VoiceTestTranscript(out) => self.voice_test_done(out),
            Msg::SetupProgress(item, stage, done, total) => self.setup_progress(item, stage, done, total),
            Msg::SetupLog(line) => self.setup_log(line),
            Msg::SetupDone(item, out) => self.setup_done(item, out),
            Msg::RouterFound(found) => {
                self.st.router.checked = true;
                self.st.router.found = found;
                if self.st.router.on {
                    // Missing, blocked, consent first, or straight to
                    // starting when consent was given earlier this session.
                    let phase = ledge_core::router::phase_after_check(self.router_found_state(), self.st.router.consented);
                    self.st.router.phase = phase;
                    self.st.router.busy = false;
                    if phase == ledge_core::router::Phase::Starting {
                        self.router_start_now();
                    }
                } else {
                    self.st.router.busy = false;
                }
                self.dirty |= topic::VIEW;
            }
            Msg::RouterStarted(out) => {
                self.st.router.busy = false;
                match out {
                    Ok(started) if !self.st.router.on => {
                        // Turned off while it was starting: stop the copy
                        // Ledge just started, leave the user's own alone.
                        ledge_platform::router::stop_ours(started.pid);
                    }
                    Ok(started) => {
                        self.st.router.server_pid = started.pid;
                        self.st.router.server_running = true;
                        match started.models {
                            Ok(models) => {
                                self.st.router.chosen = models.first().cloned();
                                self.st.router.opencode_preview = match &self.st.router.chosen {
                                    Some(m) => crate::install::router_opencode_preview(m),
                                    None => Ok(String::new()),
                                };
                                self.st.router.models = models;
                                self.st.router.error.clear();
                                self.st.router.phase = ledge_core::router::phase_after_start(true);
                            }
                            Err(e) => {
                                self.st.router.error = e;
                                self.st.router.phase = ledge_core::router::phase_after_start(false);
                            }
                        }
                    }
                    Err(e) => {
                        if self.st.router.on {
                            self.st.router.server_pid = None;
                            self.st.router.server_running = false;
                            self.st.router.error = e;
                            self.st.router.phase = ledge_core::router::phase_after_start(false);
                        }
                    }
                }
                self.dirty |= topic::VIEW;
            }
            Msg::RouterModels(out) => {
                self.st.router.busy = false;
                if self.st.router.on {
                    match out {
                        Ok(models) => {
                            self.st.router.chosen = models.first().cloned();
                            self.st.router.opencode_preview = match &self.st.router.chosen {
                                Some(m) => crate::install::router_opencode_preview(m),
                                None => Ok(String::new()),
                            };
                            self.st.router.models = models;
                            self.st.router.error.clear();
                            self.st.router.phase = ledge_core::router::phase_after_start(true);
                        }
                        Err(e) => {
                            self.st.router.error = e;
                            self.st.router.phase = ledge_core::router::phase_after_start(false);
                        }
                    }
                }
                self.dirty |= topic::VIEW;
            }
        }
    }

    // The desktop around.

    /// Everything about how it looks: language, colours, motion.
    pub fn look(&mut self) {
        let (cfg, sys) = (&self.st.cfg, self.st.look);
        ledge_core::i18n::set_polish(match cfg.general.language {
            Lang::Auto => sys.polish,
            Lang::En => false,
            Lang::Pl => true,
        });
        let dark = match cfg.look.theme {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::Auto => sys.dark,
        };
        let accent = ledge_core::config::resolve_accent(&cfg.look.accent, sys.accent, self.st.accent);
        self.motion = Motion {
            style: if cfg.look.style == MotionStyle::Calm { Style::Calm } else { Style::Springy },
            speed: match cfg.look.speed {
                MotionSpeed::Relaxed => Speed::Relaxed,
                MotionSpeed::Normal => Speed::Normal,
                MotionSpeed::Snappy => Speed::Snappy,
            },
            reduced: !sys.animations,
        };
        self.st.pal = Palette::new(dark, accent, cfg.look.tint);
    }
    /// Without transparency in Windows there is nothing to blur.
    fn solid(&self) -> bool {
        !self.st.look.transparency || self.st.cfg.look.glass == Glass::Solid
    }
    fn wallpaper_glass(&self) -> bool {
        self.st.cfg.look.glass == Glass::Wallpaper || (self.st.cfg.look.glass == Glass::Live && !util::win11())
    }
    pub fn restyle(&mut self) {
        let solid = self.solid();
        let use_wall = self.wallpaper_glass();
        for s in &mut self.screens {
            let wall = self.walls.get(&s.m.id).filter(|_| use_wall);
            let _ = s.restyle(&self.st, self.motion, solid, wall);
        }
        self.dirty = topic::ALL;
    }
    pub fn wallpaper(&self) {
        let v = if self.wallpaper_glass() { self.screens.iter().map(|s| (s.m.id, s.m.x, s.m.y, s.m.w, s.m.h)).collect() } else { vec![] };
        let main = self.screens.first().map_or((0, 0), |s| (s.m.x + s.m.w / 2, s.m.y + s.m.h / 2));
        jobs::wallpaper(&self.link, main, v);
    }

    fn monitors(&self) -> Vec<util::Monitor> {
        let all = util::monitors();
        match self.run.screens {
            0 if self.st.cfg.bar.all_screens => all,
            0 => all.into_iter().take(1).collect(),
            bits => all.into_iter().enumerate().filter(|(n, _)| bits >> n & 1 == 1).map(|m| m.1).collect(),
        }
    }
    fn build(&mut self) -> Result<()> {
        self.screens.clear();
        for m in self.monitors() {
            self.screens.push(Overlay::new(&self.gfx, &self.st, &m, self.run.trial)?);
        }
        for s in &self.screens {
            crate::drop::accept(s.input);
        }
        self.st.monitor = self.screens.first().map_or(0, |s| s.m.id);
        let px = if self.screens.iter().any(|s| s.scale > 1.55) { 96 } else { 64 };
        if crate::icons::SIZE.swap(px, Relaxed) != px {
            self.st.icons.borrow_mut().retain(|k, _| k.starts_with("tray:"));
        }
        self.restyle();
        self.reserve();
        Ok(())
    }
    /// Screens came, went or changed size.
    fn rebuild(&mut self) {
        let same = {
            let now = self.monitors();
            now.len() == self.screens.len() && now.iter().zip(&self.screens).all(|(a, b)| *a == b.m)
        };
        if same {
            if self.gfx.recover() {
                self.restyle();
            }
            return;
        }
        self.start_over();
        let _ = self.to.light.send(power::Cmd::Refresh);
    }
    pub fn start_over(&mut self) {
        (self.shown, self.hover, self.pointer, self.focus, self.switch_cursor) = (Shown::default(), None, None, None, None);
        self.grab = crate::input::Grab::None;
        self.gfx.recover();
        if self.build().is_ok() {
            if self.failed >= GIVE_BACK {
                self.take_over();
            }
            self.failed = 0;
        } else {
            self.after(Tick::Display, 2000);
            self.failed += 1;
            if self.failed == GIVE_BACK && !self.run.trial {
                // Nothing to show, so nobody should have to do without the real one.
                keys::stop();
                tray::stop();
                taskbar::give_back(Duration::ZERO);
            }
        }
        self.wallpaper();
        self.look_around();
    }

    /// Hide the taskbar, take the keys: whatever the settings say.
    pub fn take_over(&mut self) {
        let g = &self.st.cfg.general;
        let on = !self.run.trial;
        keys::WIN.store(on && g.win_key, Relaxed);
        keys::ALT_TAB.store(on && g.alt_tab, Relaxed);
        keys::VOLUME.store(on && g.media_keys, Relaxed);
        // The list of Windows does the job when ours has nothing to show.
        let clips = g.clips_key && self.st.cfg.feeds.clipboard;
        keys::CLIPS.store(on && clips, Relaxed);
        if on && !self.game && (g.win_key || g.alt_tab || g.media_keys || clips) {
            keys::start(self.link.post(Msg::Key));
        } else {
            keys::stop();
        }
        if on && g.replace_taskbar {
            taskbar::hide();
            self.after(Tick::Cover, 500);
            // Better before there is a tray host of ours in between, but not at any price.
            taskbar::finish(Duration::from_millis(300));
            tray::start(self.link.post(Msg::Tray));
        } else if on {
            tray::stop();
            taskbar::give_back(Duration::ZERO);
            self.st.tray.clear();
        }
        self.reserve();
    }
    /// Keep maximised windows off the bar, or keep an eye on whether they reach it.
    fn reserve(&mut self) {
        let c = &self.st.cfg;
        wins::FOLLOW.store(c.bar.hide == Hide::Covered, Relaxed);
        let on = c.bar.reserve_space && c.bar.hide == Hide::Never && c.general.replace_taskbar && !self.run.trial;
        for s in &mut self.screens {
            s.reserve(&self.st, on);
        }
    }

    pub fn refresh_apps(&mut self) {
        if self.apps_at.is_none_or(|t| t.elapsed().as_secs() > 600) {
            self.apps_at = Some(Instant::now());
            jobs::apps(&self.link);
        }
    }
    /// Look at the apps again in `ms`, and twice more: Windows takes some seconds to put a new shortcut into its own
    /// list, or to drop one, and does not say when it has.
    fn apps_changed(&mut self, ms: u64) {
        self.apps_at = None;
        self.apps_again = vec![10_000, 4000];
        self.later(Tick::Apps, ms);
    }
    fn refresh_search(&mut self) {
        if self.panel() != Some(&What::Start) {
            return;
        }
        let q = self.st.draft(Field::Search).to_string();
        if q.trim().is_empty() {
            return;
        }
        self.st.results = crate::search::refresh(&self.st, &q, &self.st.results);
        self.st.selected = self.st.selected.min(self.st.results.len().saturating_sub(1));
    }

    /// Exchange pins that cannot be started for the apps they stand for.
    fn mend_pins(&mut self) {
        let st = &mut self.st;
        let apps: Vec<(&str, &str)> = st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        let mend = |v: &[String]| ledge_core::tasks::mend(v, &st.shortcuts, &apps);
        let (bar, start) = (st.cfg.bar.pins.as_deref().map(mend), st.cfg.bar.start_pins.as_deref().map(mend));
        st.taskbar_pins = mend(&st.taskbar_pins);
        self.set(|c| (c.bar.pins, c.bar.start_pins) = (bar, start));
    }

    /// Read the list of windows and match them with apps.
    pub fn windows(&mut self) {
        let list = self.lister.list();
        let st = &mut self.st;
        let apps: Vec<(&str, &str)> = st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        let mut owner = HashMap::new();
        for w in &list {
            let own = ledge_core::tasks::own_shortcut(&w.aumid, &st.shortcuts, &apps).map(str::to_string);
            let app = || ledge_core::tasks::match_app(&w.aumid, &w.exe, &apps).map(|i| st.apps[i].id.clone());
            let id = own.or_else(app).unwrap_or_else(|| {
                // A pinned program that is not in the app list goes by its path.
                if !w.exe.is_empty() {
                    w.exe.clone()
                } else {
                    w.aumid.clone()
                }
            });
            owner.insert(w.hwnd, id);
        }
        // Each window's app, and for a browser its profile group: the
        // known profile folder, or an empty folder when the profile
        // cannot be known honestly. Only used when icons split per profile.
        let pairs: Vec<(isize, String, Option<ledge_core::profiles::Group>)> = list
            .iter()
            .map(|w| {
                let group = match &w.profile {
                    Some(p) => Some(ledge_core::profiles::Group { browser: p.browser.clone(), dir: p.dir.clone() }),
                    None => ledge_core::profiles::profile_browser(&w.exe).map(|b| ledge_core::profiles::Group { browser: b.into(), dir: String::new() }),
                };
                (w.hwnd, owner[&w.hwnd].clone(), group)
            })
            .collect();
        let pins = st.pins().to_vec();
        if st.cfg.bar.pins.is_none() && self.pins_were != pins {
            // The taskbar's pins arrive after the first look at the windows, and again with better ids. An arrangement
            // of one's own is in the settings.
            ledge_core::tasks::pins_first(&mut st.order, &pins);
            self.pins_were.clone_from(&pins);
        }
        let per_profile = st.cfg.windows.browser_icons == BrowserIcons::PerProfile;
        let tasks = ledge_core::tasks::arrange_grouped(&mut st.order, &pins, &pairs, &st.cfg.bar.hidden_apps, per_profile);
        for id in owner.values() {
            if id.contains(":\\") && !st.apps.iter().any(|a| a.id == *id) && !st.names.contains_key(id) {
                st.names.insert(id.clone(), util::file_stem(id));
                jobs::describe(&self.link, id.clone());
            }
        }
        if tasks != st.tasks || list != st.wins {
            self.dirty |= topic::APPS;
        }
        st.attention.retain(|h| owner.contains_key(h));
        // A remembered preview order lives only while its windows do.
        st.preview_order.retain(|_, order| {
            order.retain(|h| owner.contains_key(h));
            !order.is_empty()
        });
        if st.preview_drag.as_ref().is_some_and(|d| !owner.contains_key(&d.hwnd)) {
            st.preview_drag = None;
        }
        // Recently closed apps, memory only: an app whose last window
        // just closed, while the master switch is on. One that is open
        // again leaves the list.
        if st.cfg.search.recent {
            let pairs = |m: &HashMap<isize, String>| {
                let mut v: Vec<(isize, String)> = m.iter().map(|(h, a)| (*h, a.clone())).collect();
                v.sort_unstable();
                v
            };
            let (before, after) = (pairs(&st.owner), pairs(&owner));
            for app in ledge_core::recents::newly_closed(&before, &after) {
                ledge_core::recents::note_closed(&mut st.closed_apps, &app, st.now);
            }
            let open: Vec<String> = after.into_iter().map(|(_, a)| a).collect();
            ledge_core::recents::forget_open(&mut st.closed_apps, &open);
        }
        (st.wins, st.owner, st.tasks) = (list, owner, tasks);
        self.activated();
        if let Some(p) = &self.passing {
            if let Some(h) = self.st.wins.iter().find(|w| !w.minimized && !p.known.contains(&w.hwnd)).map(|w| w.hwnd) {
                self.pass_to(h);
            }
        }
    }

    /// Step aside on screens where something covers everything; let go of the keys during games.
    pub fn look_around(&mut self) {
        let front = wins::foreground();
        let mut covered: Vec<isize> = vec![];
        self.reached.clear();
        for s in &self.screens {
            let reaches = |w: &wins::Win| !w.minimized && wins::reaches(w.hwnd, s.m.id, s.area(&self.st));
            if self.st.cfg.bar.hide == Hide::Covered && self.st.wins.iter().any(reaches) {
                self.reached.push(s.m.id);
            }
            // What is in front on that screen decides, not only what has the keyboard.
            let top = self.st.wins.iter().find(|w| w.monitor == s.m.id && !w.minimized).map(|w| w.hwnd);
            if [Some(front), top].into_iter().flatten().any(|h| wins::fullscreen(h) == Some(s.m.id)) {
                covered.push(s.m.id);
            }
        }
        // Windows' own overlays stand over everything, and the bar
        // used to stand over them: the snipping toolbar sat hidden
        // under a top bar. Where one reaches the bar's strip, that
        // screen counts as covered, so the bar ducks and the corner
        // keeps off until the overlay goes. The show and hide events
        // bring us here within a frame or two; the two-second look
        // is only the backstop for one that slipped past.
        for (monitor, rect) in wins::system_overlays() {
            if let Some(s) = self.screens.iter().find(|s| s.m.id == monitor) {
                if ledge_core::overlay::over_bar(rect, s.area(&self.st)) && !covered.contains(&monitor) {
                    covered.push(monitor);
                }
            }
        }
        let game = self.st.cfg.games.step_aside && !covered.is_empty() && {
            let exe = self.st.wins.iter().find(|w| w.hwnd == front).map(|w| w.exe.to_lowercase()).unwrap_or_default();
            let known = exe.contains("\\steamapps\\common\\") || self.st.cfg.games.exes.iter().any(|e| exe.ends_with(&e.to_lowercase())) || wins::listed_game(&exe);
            wins::fullscreen(front).is_some() && known || wins::game_running()
        };
        if game != self.game {
            self.game = game;
            if game {
                self.close(false);
                keys::stop();
            } else {
                self.take_over();
            }
            for s in &mut self.screens {
                s.vanish(&self.st, game);
            }
            self.dirty |= topic::CLOCK;
        }
        if let Some(m) = self.revealed {
            // Shown by the pointer at the edge; hidden again once the pointer is elsewhere.
            let near = !covered.contains(&m) && self.screens.iter().any(|s| s.m.id == m && self.near(s));
            let busy = self.shown.panel.is_some() || self.shown.menu.is_some() || !matches!(self.grab, crate::input::Grab::None);
            if !near && !busy {
                self.revealed = None;
            } else {
                self.after(Tick::Look, 400);
            }
        }
        self.covered = covered;
        self.aside();
        // Keep the overlay topmost over a maximised browser: activation
        // raises it, but a window activated without a shell notice (or
        // one that raises itself) would otherwise sit over the corner
        // line, which then paints but never takes the click. A tray
        // app's own popup stays free to appear over Quick settings.
        for s in &self.screens {
            // Never raise over a screen something full-screen or a
            // system overlay has claimed: that is how the snipping
            // toolbar ended up under the bar.
            if !self.covered.contains(&s.m.id) && !self.tray_menu.as_ref().is_some_and(|menu| menu.input == s.input) {
                s.raise();
            }
        }
    }
    /// Show as much of the bar on each screen as is wanted there.
    pub fn aside(&mut self) {
        for n in 0..self.screens.len() {
            let id = self.screens[n].m.id;
            let full = self.covered.contains(&id);
            self.screens[n].keep_off(&self.st, full);
            let s = &self.screens[n];
            let away = full || self.st.cfg.bar.hide == Hide::Always || self.reached.contains(&id);
            // It does not leave from under the pointer, except for something that is full screen.
            if away && !full && s.side == Side::Here && self.revealed.is_none() && self.near(s) {
                self.revealed = Some(id);
                self.after(Tick::Look, 400);
            }
            let s = &self.screens[n];
            let panel = self.shown.panel.as_ref().filter(|p| p.monitor == id).map(|p| in_the_middle(&p.what));
            let cargo = self.shown.cargo.as_ref().is_some_and(|c| s.concerns(&self.st, c)) || self.taking.as_ref().is_some_and(|t| s.touches(t.size, t.at));
            let menu = self.shown.menu.as_ref().is_some_and(|p| p.monitor == id);
            // The card of a screenshot is the pill still, and the rest of the bar stays away.
            let shot = panel.is_some() && self.panel() == Some(&What::Shot);
            // Nor does the pill, while it is pointed at.
            let pointed = s.side == Side::Pill && matches!(self.hover, Some((w, Slot::Bar(Island::Pill), _)) if w == s.input);
            let side = Side::of(Scene {
                away,
                revealed: self.revealed == Some(id),
                used: panel == Some(false) && !shot || panel.is_none() && menu,
                middle: panel == Some(true) || cargo || self.shown.picker.as_ref().is_some_and(|p| p.monitor == id),
                news: pointed || shot || self.news(full),
            });
            if s.side != side {
                let from = self.along(&self.screens[n]);
                self.screens[n].step_aside(&self.st, self.motion, side, from);
                self.dirty |= topic::CLOCK;
            }
            if pointed {
                self.after(Tick::Look, 400);
            }
        }
        // Windows have moved: the season's place among them is
        // asserted again, throttled by this look around.
        self.sync_seasons(true);
    }
    /// Bring the season on every screen in line: what Auto found,
    /// whether it may stand there, and where its window sits. Cheap
    /// when nothing changed: a comparison per screen, no touching
    /// the compositor. The weather is read only when the weather
    /// itself is set up and has a reading; a season never starts
    /// the network on its own.
    fn sync_seasons(&mut self, force_z: bool) {
        use ledge_core::seasons as sz;
        // Re-asserting z-order every look-around (2s) touched the
        // window manager for nothing; ten seconds is plenty, and a
        // rebuilt or returning pool asserts its own place anyway.
        let force_z = force_z && self.season_z_at.is_none_or(|at| at.elapsed() >= Duration::from_secs(10));
        if force_z {
            self.season_z_at = Some(Instant::now());
        }
        let cfg = self.st.cfg.seasons;
        let month = ledge_core::date::Date::of(self.st.now).m;
        let signal = match (&self.st.cfg.weather.town, &self.st.weather) {
            (Some(_), Some(w)) => Some(sz::WeatherSignal { temp_c: w.temp, wind_kmh: w.wind, sky: w.sky }),
            _ => None,
        };
        let found = sz::resolved(cfg.mode, month, cfg.hemisphere, signal.as_ref());
        if self.season_since.map(|(s, _)| s) != found.season {
            self.season_since = found.season.map(|s| (s, Instant::now()));
        }
        let elapsed = self.season_since.map_or(0.0, |(_, at)| at.elapsed().as_secs_f32());
        let hour = (self.st.now.div_euclid(3600)).rem_euclid(24) as u8;
        let evening = found.season.is_some_and(|s| sz::fireflies_on(s, hour));
        let gfx = self.gfx.clone();
        let mut on = vec![];
        let mut runs = vec![];
        for screen in &mut self.screens {
            let run = sz::decide(&sz::Conditions {
                fullscreen: self.game || self.covered.contains(&screen.m.id),
                battery_saver: self.saver,
                locked: !self.visible,
                display_off: !self.visible,
                reduced_motion: self.motion.reduced,
            });
            runs.push(run);
            let span = screen.bar.iter().map(|(_, s)| s.rect).reduce(|a, b| rect(a.x.min(b.x), a.y, a.right().max(b.right()) - a.x.min(b.x), a.h));
            let frame = crate::seasons::Frame {
                season: found.season,
                run,
                cfg,
                evening,
                elapsed,
                bar_bottom: self.st.cfg.bar.edge == Edge::Bottom,
                bar_span: span.map(|r| ((r.x / 32.0).floor() * 32.0, (r.right() / 32.0).ceil() * 32.0)),
            };
            let changed = screen.seasons.sync(&gfx, &screen.m, screen.scale, screen.ctx, &frame, force_z);
            if found.season.is_some() && run != sz::RunState::Paused {
                on.push(screen.m.id);
                if cfg.place == sz::Where::AboveAll && (force_z || changed) {
                    // Above the windows, below the bar and its panels.
                    screen.raise();
                }
            }
        }
        self.st.season_growth = sz::pile_scale(elapsed, cfg.intensity);
        let per = match (found.season, cfg.particles, self.screens.first()) {
            (Some(_), true, Some(s)) => sz::total(sz::counts_at(cfg.intensity, cfg.quality, s.m.w, s.m.h, s.scale)),
            (Some(_), true, None) => sz::total(sz::counts_at(cfg.intensity, cfg.quality, 1920, 1080, 1.0)),
            _ => 0,
        };
        let screens = self.screens.len();
        let scale = self.screens.first().map_or(1.0, |s| s.scale);
        let counts = (per, sz::POOL_CAP, if found.season.is_some() { sz::estimated_bytes(found.season, cfg.quality, scale, per, screens.max(1)) } else { 0 }, screens);
        if self.st.season != found.season || self.st.season_reason != found.reason || self.st.season_on != on || self.st.season_counts != counts {
            self.st.season = found.season;
            self.st.season_reason = found.reason;
            self.st.season_on = on;
            self.st.season_counts = counts;
            self.dirty |= topic::SEASON;
        }
        // The rare look-again: date and hour move slowly, and in
        // still mode the piles grow by it. Normal has no timer.
        if found.season.is_some() {
            if !self.waiting(Tick::Seasons) {
                self.after(Tick::Seasons, 5 * 60_000);
            }
        } else {
            self.cancel(Tick::Seasons);
        }
        // The cursor touch lives only in a running Winter, Spring
        // or Autumn (summer sand does not answer the cursor).
        if matches!(found.season, Some(sz::Season::Winter | sz::Season::Spring | sz::Season::Autumn)) && runs.contains(&sz::RunState::Run) {
            if !self.waiting(Tick::SnowTrail) {
                self.after(Tick::SnowTrail, 160);
            }
        } else {
            self.cancel(Tick::SnowTrail);
            self.snow_last = None;
            if found.season != Some(sz::Season::Winter) {
                self.st.cap_snow.clear();
            }
        }
        // One line in seasons.log whenever the standing season, its
        // shape or its counts change: start, stop, pause, resume.
        let line = format!(
            "season={:?} mode={:?} where={:?} intensity={:?} quality={:?} sprite_variants={} runs={runs:?} particles_per_screen={per} pool_cap={} estimated_bytes={} screens={screens}",
            found.season,
            cfg.mode,
            cfg.place,
            cfg.intensity,
            cfg.quality,
            cfg.quality.sprite_variants(),
            counts.1,
            counts.2
        );
        if line != self.season_logged {
            let first = self.season_logged.is_empty();
            self.season_logged = line.clone();
            if !(first && found.season.is_none()) {
                use std::io::Write;
                let path = file("seasons.log");
                let big = std::fs::metadata(&path).is_ok_and(|m| m.len() > 256 * 1024);
                let mut opts = std::fs::OpenOptions::new();
                opts.create(true);
                if big {
                    opts.write(true).truncate(true);
                } else {
                    opts.append(true);
                }
                if let Ok(mut f) = opts.open(&path) {
                    // Counters ride along on change lines only, so
                    // the log itself never becomes a wakeup source.
                    let (repaints, cuts) = self.screens.iter().map(|s| s.seasons.stats()).fold((0u64, 0u64), |(a, b), (r, c)| (a + r, b + c));
                    let _ = writeln!(f, "{} {line} touch_wakeups={} drift_repaints={repaints} drift_cuts={cuts}", self.st.now, self.season_wakeups);
                }
            }
        }
    }

    /// Seasons cursor touch. The pointer is read, never captured:
    /// the overlay stays click-through and this only looks. Far
    /// from the corners it costs one position read a few times a
    /// second; in snow, grass or leaves it acts at a gentle rate,
    /// and stops being scheduled outside a running touch season.
    fn snow_trail(&mut self) {
        use ledge_core::seasons as sz;
        self.season_wakeups += 1;
        if !matches!(self.st.season, Some(sz::Season::Winter | sz::Season::Spring | sz::Season::Autumn)) {
            self.snow_last = None;
            return;
        }
        let winter = self.st.season == Some(sz::Season::Winter);
        let cfg = self.st.cfg.seasons;
        let now = Instant::now();
        let (px, py) = self.pointer();
        let (last, dt) = match self.snow_last {
            Some((lx, ly, at)) => (Some((lx, ly)), at.elapsed().as_secs_f32().clamp(0.0, 0.5)),
            None => (None, 0.0),
        };
        self.snow_last = Some((px, py, now));
        let moved = last.is_some_and(|(lx, ly)| (px - lx).abs() + (py - ly).abs() >= 2);
        let gfx = self.gfx.clone();
        let mut busy = false;
        let mut cap_changed = false;
        // Refill island caps; repaint only while a gap is open.
        if dt > 0.0 {
            for (_, _, field) in &mut self.st.cap_snow {
                if field.open() {
                    field.refill(dt, 0.07);
                    cap_changed = true;
                    busy = busy || field.open();
                }
            }
            self.st.cap_snow.retain(|(_, _, f)| f.open());
        }
        for screen in &mut self.screens {
            if dt > 0.0 && winter && screen.seasons.refill(dt, cfg.quality) {
                busy = true;
            }
            if screen.seasons.touch_busy() {
                busy = true;
            }
            if !moved || util::monitor_at(px, py) != screen.m.id {
                continue;
            }
            let (x, y) = screen.point(px - screen.m.x, py - screen.m.y);
            let seed = (px as u32).wrapping_mul(0x9E37) ^ (py as u32).wrapping_mul(0x85EB) ^ (now.elapsed().as_nanos() as u32);
            // Corner drifts, grass and leaf piles.
            if cfg.piles && winter {
                let clumps = screen.seasons.cut_drift(&gfx, x, y, screen.ctx.w, cfg.quality, seed);
                if !clumps.is_empty() {
                    screen.seasons.throw_clumps(&gfx, &clumps, screen.ctx.h - 3.0);
                    busy = true;
                }
            }
            if cfg.piles && !winter && screen.seasons.touch_corner(&gfx, x, y, cfg.quality, seed) {
                busy = true;
            }
            // Island caps: the cursor in an island's top strip.
            if cfg.caps && winter {
                let hit = screen
                    .bar
                    .iter()
                    .find(|(_, surf)| {
                        let r = surf.rect;
                        x >= r.x && x <= r.right() && y >= r.y - 2.0 && y <= r.y + 13.0
                    })
                    .map(|(island, surf)| (*island, surf.rect));
                if let Some((island, r)) = hit {
                    let pos = self.st.cap_snow.iter().position(|(m, n, _)| *m == screen.m.id && *n == island as u8);
                    let idx = match pos {
                        Some(i) => i,
                        None => {
                            self.st.cap_snow.push((screen.m.id, island as u8, sz::SnowField::new(96)));
                            self.st.cap_snow.len() - 1
                        }
                    };
                    let taken = self.st.cap_snow[idx].2.cut((x - r.x) / r.w.max(1.0), 30.0 / r.w.max(1.0), 0.85);
                    if taken > 0.02 {
                        cap_changed = true;
                        busy = true;
                        let mut clumps = sz::clumps_for(taken, x, r.y + 6.0, seed ^ 0xCA9, cfg.quality);
                        clumps.extend(sz::crumble_for(taken, x, r.y + 6.0, seed ^ 0xC12, cfg.quality));
                        screen.seasons.throw_clumps(&gfx, &clumps, (r.bottom() + 120.0).min(screen.ctx.h - 3.0));
                    }
                }
            }
        }
        // Island caps repaint on the core budget, not every tick:
        // the field moves each tick, the bar redraws at most about
        // eight times a second while a gap settles, and once more
        // when it has closed (busy goes false with cap_changed set
        // by the closing refill, which passes the budget by then).
        self.cap_dirty |= cap_changed;
        if self.cap_dirty && self.cap_painted_at.is_none_or(|at| at.elapsed() >= Duration::from_millis(sz::CAP_REPAINT_MS)) {
            self.cap_painted_at = Some(Instant::now());
            self.cap_dirty = false;
            self.dirty |= topic::SEASON;
        }
        // Near a corner or still settling: look again soon. Else rest.
        let near_snow = self.screens.iter().any(|s| {
            if util::monitor_at(px, py) != s.m.id {
                return false;
            }
            let (_, y) = s.point(px - s.m.x, py - s.m.y);
            y > s.ctx.h - 190.0 || y < 70.0 || y > s.ctx.h - 70.0
        });
        self.after(Tick::SnowTrail, sz::touch_interval_ms(busy, near_snow));
    }

    /// Has the pill something to say that is worth coming out for? Over a video only the volume is.
    fn news(&self, full: bool) -> bool {
        let (st, now) = (&self.st, Instant::now());
        let secs = Duration::from_secs(st.cfg.alerts.seconds as u64);
        // A code is offered for longer than anyone wants the pill in the way.
        let code = st.code.as_ref().is_some_and(|c| c.until > now && (c.copied || c.until - now + secs > CODE));
        let shot = st.shot.is_some_and(|s| s.until > now);
        st.volume_until.is_some_and(|t| t > now) || !full && (shot || st.toast.as_ref().is_some_and(|t| t.until > now) || code)
    }
    /// Where the pointer is on the desktop. Automatic checks only pretend to have one.
    pub fn pointer(&self) -> (i32, i32) {
        if self.run.hands_off {
            self.last
        } else {
            util::cursor()
        }
    }
    /// How far the pointer is from the edge the bar is at, if it is on that screen.
    pub fn depth(&self, s: &Overlay) -> Option<i32> {
        let (x, y) = self.pointer();
        (util::monitor_at(x, y) == s.m.id).then_some(if self.st.cfg.bar.edge == Edge::Bottom { s.m.y + s.m.h - y } else { y - s.m.y })
    }
    /// Where along the bar the pointer is, if it is on that screen.
    fn along(&self, s: &Overlay) -> Option<f32> {
        let (x, y) = self.pointer();
        (util::monitor_at(x, y) == s.m.id).then(|| s.point(x - s.m.x, 0).0)
    }
    pub fn at_edge(&self, s: &Overlay) -> bool {
        self.depth(s).is_some_and(|d| (d as f32) <= (6.0 * s.scale).max(4.0))
    }
    fn near(&self, s: &Overlay) -> bool {
        self.depth(s).is_some_and(|d| (d as f32) < 80.0 * s.scale)
    }

    fn power(&mut self) {
        self.saver = power::battery_saver();
        let b = power::battery();
        if b != self.st.battery {
            self.st.battery = b;
            self.dirty |= topic::POWER;
        }
    }
    /// Give the time since the last look to the app that was in front, unless nobody was there.
    fn screen_time(&mut self) {
        let now = util::now();
        let secs = now - self.used.1;
        self.used.1 = now;
        if self.visible && (1..=300).contains(&secs) && util::idle_seconds() < 180 && !self.used.0.is_empty() {
            let id = self.used.0.clone();
            self.st.screen.add(self.st.today(), &id, secs);
            self.unsaved.screen = true;
            self.after(Tick::Save, 60_000);
            self.dirty |= topic::SCREEN;
        }
    }

    // Panels.

    pub fn panel(&self) -> Option<&What> {
        self.shown.panel.as_ref().map(|p| &p.what)
    }
    /// The screen to open something on when nobody said which.
    pub fn here(&self) -> isize {
        let (x, y) = util::cursor();
        let m = util::monitor_at(x, y);
        if self.screens.iter().any(|s| s.m.id == m) {
            m
        } else {
            self.st.monitor
        }
    }
    pub fn screen(&self, id: isize) -> Option<&Overlay> {
        self.screens.iter().find(|s| s.m.id == id)
    }

    /// Open a panel. `from`: what it belongs to; found out when not given.
    pub fn open(&mut self, what: What, monitor: Option<isize>, from: Option<Rect>) {
        self.clear_tray_menu();
        self.close_menu();
        self.cancel(Tick::Unhover);
        // A screen that has just lost its bar cannot show anything.
        let monitor = monitor.filter(|m| self.screen(*m).is_some()).unwrap_or_else(|| match &self.shown.panel {
            Some(p) => p.monitor,
            None => self.here(),
        });
        let island = match &what {
            What::Widget(i) => *i,
            What::Weather | What::Quick(_) | What::Seasons => Island::Status,
            What::Calendar => Island::Clock,
            What::Windows(_) => Island::Apps,
            _ => Island::Pill,
        };
        let from = from.or_else(|| {
            let s = self.screen(monitor)?;
            s.island(island).or_else(|| s.island(Island::Pill))
        });
        let fresh = self.panel() != Some(&what);
        // A settings page opened, or another one chosen: remember
        // the settings as they stand, for that page's Undo. Reopening
        // the same page after the surfaces restarted keeps the first
        // snapshot, so Undo still reaches before the change that
        // restarted them.
        match &what {
            What::Settings(page) => {
                if !self.st.settings_open || self.st.settings_snapshot.as_ref().is_none_or(|(p, _)| p != page) {
                    self.st.settings_snapshot = Some((*page, self.st.cfg.clone()));
                }
                self.st.settings_open = true;
            }
            _ => self.st.settings_open = false,
        }
        let was = std::mem::take(&mut self.soft);
        self.preview_grace_until = None;
        self.shown.panel = Some(Panel { what: what.clone(), monitor, from: from.unwrap_or(rect(0.0, 0.0, 0.0, 0.0)) });
        self.passing = None;
        self.shown.tip = None;
        self.st.monitor = monitor;
        self.focus = None;
        self.set_field(None);
        if fresh {
            self.switch_cursor = matches!(what, What::Switcher).then(|| self.pointer());
        }
        if fresh || was {
            self.prepare(&what);
        }
        self.dirty |= topic::VIEW;
        if what != What::Switcher && !self.run.hands_off {
            if let Some(h) = self.screen(monitor).map(|s| s.input) {
                let front = wins::foreground();
                if front != h {
                    if !self.screens.iter().any(|s| s.input == front) {
                        self.before = front;
                    }
                    win::focus(h);
                }
            }
        }
    }
    /// Open by pointing: no keyboard, and it leaves with the pointer.
    pub fn open_soft(&mut self, what: What, monitor: isize, from: Rect) {
        self.shown.panel = Some(Panel { what, monitor, from });
        self.shown.tip = None;
        self.soft = true;
        self.preview_grace_until = None;
        self.dirty |= topic::VIEW;
    }
    /// Have ready what a panel is going to show.
    pub(crate) fn prepare(&mut self, w: &What) {
        let watch = matches!(w, What::Quick(Quick::Main | Quick::Sound));
        let _ = self.to.audio.send(audio::Cmd::Watch(watch));
        match w {
            What::Start => {
                self.st.drafts.insert(Field::Search, TextBox::default());
                (self.st.results, self.st.selected) = (vec![], 0);
                self.set_field(Some(Field::Search));
                self.refresh_apps();
                if self.st.cfg.search.recent {
                    jobs::recent(&self.link);
                }
            }
            What::Clips => self.open_clips(),
            What::Home => {
                self.st.day = self.st.today();
                self.st.now = util::local_now();
            }
            What::Quick(q) => {
                self.st.mode = power::mode();
                self.st.plans = power::plans();
                let _ = self.to.light.send(power::Cmd::Refresh);
                match q {
                    Quick::Wifi | Quick::Bluetooth => {
                        self.forget_password();
                        self.after(Tick::Rescan, 0);
                    }
                    Quick::Main => {
                        let _ = self.to.net.send(net::Cmd::Refresh);
                    }
                    _ => {}
                }
            }
            What::Games => self.games_load(),
            What::Update if self.st.update.release.is_none() => self.look_for_update(),
            What::Widget(Island::Wallpaper) => jobs::wallpapers(&self.link),
            What::Widget(Island::Ai) => {
                crate::install::refresh_detect(&mut self.st);
                self.after(Tick::Limits, 0);
            }
            What::Widget(Island::ScreenTime) => {
                self.st.screen_day = 0;
                self.screen_time();
            }
            What::Widget(Island::Memory | Island::Cpu | Island::Disk | Island::Network) => {
                self.st.top.clear();
                self.later(Tick::Stats, 0);
            }
            What::Settings(_) => {
                let c = &self.st.cfg;
                for (f, t) in [
                    (Field::Name, &c.general.name),
                    (Field::Font, &c.look.font),
                    (Field::Github, &c.feeds.github),
                    (Field::AgentUrl, &c.agent.base_url),
                    (Field::AgentModel, &c.agent.model),
                    (Field::AgentWake, &c.agent.wake_word),
                    (Field::AgentStt, &c.agent.stt_cmd),
                    (Field::AgentTts, &c.agent.tts_cmd),
                    (Field::AgentFolders, &c.agent.folders),
                ] {
                    self.st.drafts.insert(f, TextBox::new(t));
                }
                self.st.drafts.insert(Field::World, TextBox::new(&self.st.cfg.clock.world.join(", ")));
                self.st.drafts.insert(Field::AgentKey, TextBox::default());
                self.st.agent_key_saved = os::creds::has_key();
                self.st.autostart = crate::install::autostart();
                crate::install::refresh_detect(&mut self.st);
                self.setup_refresh();
            }
            _ => {}
        }
    }
    /// Close what is open. `back`: return the keyboard to whoever had it.
    pub fn close(&mut self, back: bool) {
        self.st.settings_open = false;
        self.st.tray_pin_mode = false;
        self.st.preview_drag = None;
        self.preview_grace_until = None;
        self.clear_tray_menu();
        self.close_menu();
        self.shown.tip = None;
        if self.panel() == Some(&What::Games) {
            self.games_save();
            self.st.games.thinking = false;
        }
        let Some(p) = self.shown.panel.take() else { return };
        self.commit_field();
        self.set_field(None);
        self.forget_password();
        if matches!(p.what, What::Welcome(_)) && !self.st.cfg.general.welcomed {
            self.set(|c| c.general.welcomed = true);
        }
        let _ = self.to.audio.send(audio::Cmd::Watch(false));
        self.focus = None;
        self.soft = false;
        self.switch_cursor = None;
        self.dirty |= topic::VIEW;
        self.later(Tick::Trim, 5000);
        let mine = wins::foreground();
        if back && self.before != 0 && self.screens.iter().any(|s| s.input == mine) && wins::exists(self.before) {
            wins::activate(self.before);
        }
        self.before = 0;
    }
    pub fn forget_password(&mut self) {
        self.st.wifi_ask = None;
        self.st.wifi_show_password = false;
        self.st.wifi_properties = false;
        self.st.drafts.remove(&Field::WifiPassword);
    }
    pub fn close_menu(&mut self) {
        if self.shown.menu.take().is_some() {
            self.focus = None;
            self.dirty |= topic::VIEW;
        }
    }
    pub fn open_menu(&mut self, what: What, monitor: isize, x: f32, y: f32) {
        self.shown.tip = None;
        self.cancel(Tick::Tip);
        self.focus = None;
        self.shown.menu = Some(Panel { what, monitor, from: rect(x, y, 0.0, 0.0) });
        self.dirty |= topic::VIEW;
        if !self.run.hands_off {
            if let Some(h) = self.screen(monitor).map(|s| s.input) {
                if wins::foreground() != h {
                    self.before = wins::foreground();
                    win::focus(h);
                }
            }
        }
    }
    /// Whether this is already open, in any of its variants.
    pub fn is_open(&self, w: &What, monitor: isize) -> bool {
        self.shown.panel.as_ref().is_some_and(|p| p.monitor == monitor && (p.what == *w || matches!((&p.what, w), (What::Quick(_), What::Quick(_)))))
    }

    // Things that happen to the user.

    fn notes(&mut self, e: notify::Event) {
        match e {
            notify::Event::Denied => self.st.notes_denied = true,
            notify::Event::All(v, new) => {
                self.st.notes_denied = false;
                self.st.notes = v;
                // Pictures of people go when their messages do.
                let notes = &self.st.notes;
                self.st.icons.borrow_mut().retain(|k, _| k.strip_prefix(FACE).is_none_or(|p| notes.iter().any(|n| n.face.as_ref().is_some_and(|f| f.path == p))));
                let fresh: Vec<_> = self.st.notes.iter().filter(|n| new.contains(&n.id) && !self.st.cfg.alerts.muted.contains(&n.aumid)).cloned().collect();
                for n in fresh.into_iter().rev() {
                    self.toast(n);
                }
            }
        }
        self.dirty |= topic::NOTES;
    }
    pub fn quiet(&self) -> bool {
        self.st.cfg.alerts.do_not_disturb || self.st.timer.as_ref().is_some_and(|t| t.focus && t.paused.is_none())
    }
    /// Let the pill say something.
    pub fn toast(&mut self, n: notify::Note) {
        // The same thing said twice: by a program and by the phone, or as a balloon that Windows
        // turns into a notification.
        let text = format!("{}\n{}", n.title, n.body);
        let again = self.said.0 == text && self.said.1.elapsed() < Duration::from_secs(4);
        self.said = (text, Instant::now());
        if again || self.told_by_shot(&n.aumid) {
            return;
        }
        // The agents of T3 Code are told about by `agents`, which knows the thread.
        if self.st.cfg.alerts.agents != Agents::Off && self.st.t3().is_some_and(|a| a.id == self.st.sender(&n)) {
            return;
        }
        let secs = Duration::from_secs(self.st.cfg.alerts.seconds as u64);
        if self.st.cfg.alerts.codes {
            if let Some(d) = ledge_core::codes::find(&format!("{}\n{}", n.title, n.body)) {
                let from = if n.title.is_empty() { n.app.clone() } else { n.title.clone() };
                self.keep(StashKind::Code { code: d.clone(), from: from.clone() });
                self.st.code = Some(Code { digits: d, from, copied: false, until: Instant::now() + CODE });
                self.dirty |= topic::PILL;
                return;
            }
        }
        if self.st.cfg.alerts.in_pill && !self.quiet() {
            self.st.toast = Some(Toast { note: n, until: Instant::now() + secs, to: To::Sender });
            self.dirty |= topic::NOTES;
        }
    }
    /// A message of our own.
    pub fn say(&mut self, title: &str, body: &str) {
        let n = notify::Note { id: 0, app: ledge_core::APP.into(), aumid: String::new(), title: title.into(), body: body.into(), at: util::now(), face: None, link: None };
        self.st.toast = Some(Toast { note: n, until: Instant::now() + Duration::from_secs(self.st.cfg.alerts.seconds as u64), to: To::Sender });
        crate::uia::announce(self, &format!("{title} {body}"));
        self.dirty |= topic::NOTES;
    }
    /// A tray app can only take focus for its menu if the foreground app grants it.
    pub fn begin_tray_menu(&mut self, input: isize, window: isize, pid: u32) {
        if pid == 0 || self.run.hands_off {
            return;
        }
        if wins::foreground() != input {
            win::focus(input);
        }
        self.tray_menu = Some(TrayMenu { window, pid, input, focus: MenuFocus::Waiting });
        self.after(Tick::TrayMenu, 500);
    }

    pub fn resume_tray_input(&mut self, input: isize) {
        if !self.run.hands_off && self.tray_menu.as_ref().is_some_and(|menu| menu.input == input) && wins::foreground() != input {
            win::focus(input);
        }
    }

    fn clear_tray_menu(&mut self) {
        self.tray_menu = None;
        self.cancel(Tick::TrayMenu);
    }

    fn tray_foreground(&mut self, settled: bool) {
        let Some(menu) = &mut self.tray_menu else { return };
        let front = wins::foreground();
        let foreground = if front == menu.input {
            Foreground::Panel
        } else if wins::pid(util::hwnd(front)) == menu.pid {
            Foreground::Owner
        } else {
            Foreground::Elsewhere
        };
        match menu.focus.change(foreground, settled, wins::exists(menu.window)) {
            tray_menu::Action::KeepWaiting => {}
            tray_menu::Action::TrackOwner => {
                menu.focus = MenuFocus::App;
                self.cancel(Tick::TrayMenu);
            }
            tray_menu::Action::WaitForExit => self.later(Tick::TrayMenu, 120),
            tray_menu::Action::Clear => self.clear_tray_menu(),
            tray_menu::Action::Close => self.close(false),
            tray_menu::Action::Restore => {
                let input = menu.input;
                self.clear_tray_menu();
                win::focus(input);
            }
        }
    }

    fn tray(&mut self, e: tray::Event) {
        match e {
            tray::Event::Icons(v) => {
                let mut icons = self.st.icons.borrow_mut();
                icons.retain(|k, _| !k.starts_with("tray:"));
                for (i, t) in v.iter().enumerate() {
                    let b = t.image.as_ref().map(|p| Bitmap::new(p.w, p.h, p.bgra.clone()));
                    icons.insert(format!("tray:{i}"), b);
                }
                drop(icons);
                self.st.tray = v;
                self.dirty |= topic::TRAY;
            }
            tray::Event::Balloon { hwnd, title, body } => {
                let exe = self.st.tray.iter().find(|i| i.hwnd == hwnd).and_then(|i| util::process_path(tray::owner_pid(i))).unwrap_or_default();
                let id = self.st.apps.iter().find(|a| a.target.eq_ignore_ascii_case(&exe)).map_or(exe, |a| a.id.clone());
                if !self.st.cfg.alerts.muted.contains(&id) {
                    let app = self.st.app_name(&id);
                    self.toast(notify::Note { id: 0, app, aumid: id, title, body, at: util::now(), face: None, link: None });
                }
            }
        }
    }
    /// Say when a limit is nearly used up, and when it is back.
    fn limits(&mut self) {
        let now = util::now();
        let seats = usage::seats(&self.st.cfg.ai, &self.st.accounts);
        let mut news = vec![];
        for (p, seat) in self.st.accounts.iter().zip(seats) {
            for w in &p.windows {
                let is = w.current(now);
                let was = self.used_up.insert((p.id.clone(), w.label.clone(), w.length), is.used);
                if let Some(t) = was.and_then(|was| usage::turn(was, is.used)).filter(|_| seat != Seat::Hidden) {
                    news.push((p.name.clone(), t, is));
                }
            }
        }
        if self.st.cfg.ai.warn && !self.quiet() {
            for (name, t, w) in news {
                let what = crate::views::widgets::window_name(&w);
                let limit = |used| crate::views::bar::limit(&self.st.cfg.ai, used);
                match t {
                    Turn::NearlyOut if w.resets_at > now => {
                        self.say(&format!("{name}: {}", tr("limit nearly used up")), &format!("{what}: {}, {} {}", limit(w.used), tr("resets in"), ledge_core::date::span(w.resets_at - now)))
                    }
                    Turn::NearlyOut => self.say(&format!("{name}: {}", tr("limit nearly used up")), &format!("{what}: {}", limit(w.used))),
                    Turn::Fresh => self.say(&format!("{name}: {}", tr("limit is back")), &what),
                }
            }
        }
    }
    /// Agents have moved on. What matters most is told, unless the user is
    /// already looking at it, has do-not-disturb on, or every screen is
    /// covered by a full-screen app. Which phases toast is the Agents
    /// page's alert toggles for a connected tool (done only in the
    /// pill, until switched on there); T3 Code keeps its setting.
    fn agents(&mut self, now: Vec<Agent>) {
        let was = self.st.agents.replace(now);
        self.dirty |= topic::APPS | topic::PILL | topic::AGENT;
        let (Some(was), Some(now)) = (was, &self.st.agents) else { return };
        let mut news = ledge_core::agents::news(&was, now);
        news.retain(|a| ledge_core::agents::toast_wanted(&self.st.cfg.alerts, a));
        let Some(a) = news.into_iter().min_by_key(|a| a.phase.priority()).cloned() else { return };
        let app = self.st.t3().map_or(String::new(), |a| a.id.clone());
        let looking = (a.window != 0 && self.st.active == a.window as isize) || (a.source == "t3" && !app.is_empty() && self.st.owner.get(&self.st.active) == Some(&app));
        let covered = !self.screens.is_empty() && self.covered.len() >= self.screens.len();
        if looking || self.quiet() || covered || self.game {
            return;
        }
        let body = [crate::views::bar::doing(a.phase), a.project.as_str()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
        self.say(&a.title, &body);
        if let Some(t) = &mut self.st.toast {
            (t.note.app, t.note.aumid, t.to) = (a.source_name().into(), if a.source == "t3" { app } else { String::new() }, To::Thread(a.id));
        }
    }
    // New versions.

    /// The first moments of this copy. If it is an update, or one that had to be taken back, that is worth a word.
    fn arrived(&mut self) {
        let kept = file("timer.json");
        if kept.exists() {
            let t: KeptTimer = store::load(&kept);
            let _ = std::fs::remove_file(kept);
            if let Some(ms) = t.now(util::now()) {
                let left = Duration::from_millis(ms as u64);
                self.st.timer = Some(Timer { total: t.total, ends: Instant::now() + left, paused: t.paused.then_some(left), focus: t.focus });
            }
        }
        let was = self.memory.clone();
        let own = Version::own();
        let news = self.memory.begin(own);
        if self.memory != was {
            crate::install::refresh();
            let _ = store::save(&crate::update::memory_file(), &self.memory);
        }
        // Whoever has just updated may ask at once what is new. Otherwise there is no hurry, and maybe no network yet.
        self.after(Tick::Update, if news == Some(News::Updated) { 1000 } else { 40_000 });
        // By then the old copy has seen that this one is well.
        self.after(Tick::Clean, 40_000);
        let own = own.to_string();
        match news {
            Some(News::Updated) => self.say_update(&tr("Ledge is now {}").replace("{}", &own), tr("Click to see what is new")),
            Some(News::Failed(v)) => self.say_update(&tr("Ledge {} did not start").replace("{}", &v), &tr("So this is {} again").replace("{}", &own)),
            None => {}
        }
    }
    /// A word about a version; a click on it shows more.
    fn say_update(&mut self, title: &str, body: &str) {
        self.say(title, body);
        if let Some(t) = &mut self.st.toast {
            t.to = To::Update;
            t.until += Duration::from_secs(6);
        }
    }
    /// The user asked: the "Check for updates" button, the update panel
    /// opening with nothing known, or auto-detect switched back on. It works
    /// in every mode, Off included: Off only stops looking by itself.
    pub fn look_for_update(&mut self) {
        self.check_for_update(true);
    }
    /// One check at a time, and none while an install is running. Asking
    /// while the clock's check is in flight joins that one instead of
    /// sending a second request.
    fn check_for_update(&mut self, asked: bool) {
        if self.st.update.busy() {
            return;
        }
        if self.st.update.check.begin(asked) {
            crate::update::look(&self.link);
        }
        self.dirty |= topic::UPDATE;
    }
    fn newest(&mut self, a: Answer) {
        // Every finished check is recorded with its time, failed ones too,
        // so Settings never shows an old "up to date" after a failure. A
        // version found earlier stays on offer through a failed check.
        let (outcome, release) = match a {
            Answer::Newest(r) => (if r.version > Version::own() { Check::Found(r.version) } else { Check::UpToDate }, Some(r)),
            Answer::Nothing => (Check::Failed(tr("No usable update was found").into()), None),
            Answer::Silence => (Check::Failed(tr("GitHub does not answer").into()), None),
        };
        let failed = matches!(outcome, Check::Failed(_));
        let Some(asked) = self.st.update.check.finish(outcome, util::local_now()) else { return };
        if let Some(r) = release {
            // An install failure belonged to the version it tried; a
            // different version on offer starts clean.
            if !self.st.update.busy() && self.st.update.release.as_ref().map(|old| old.version) != Some(r.version) {
                self.st.update.stage = Stage::Rest;
            }
            self.st.update.release = Some(r);
        }
        self.dirty |= topic::UPDATE;
        if failed && self.st.cfg.general.update_mode != ledge_core::config::UpdateMode::Off {
            self.later(Tick::Update, 30 * 60_000);
        }
        if self.st.update.busy() {
            return;
        }
        // Automatic mode installs by itself, but only while nothing is
        // happening: no full-screen app, no agent task, no approval waiting,
        // no drag, no panel open. Otherwise it waits for the next look.
        if self.st.cfg.general.update_mode == ledge_core::config::UpdateMode::Auto
            && !self.game
            && self.panel().is_none()
            && !self.st.agent_busy
            && self.st.agent_pending.is_none()
            && matches!(self.grab, crate::input::Grab::None)
        {
            if let Some(r) = self.st.update.newer().cloned() {
                self.st.update.stage = Stage::Fetching(0.0);
                self.dirty |= topic::UPDATE;
                crate::update::fetch(&self.link, r, self.run.trial);
                return;
            }
        }
        // Told once for each version, and not while somebody wants quiet. A later look tells it then.
        let Some(v) = self.st.update.newer().map(|r| r.version) else { return };
        // Already looking at it, in the update panel or in Settings > About
        // where the Install button appears: no pill announcement on top.
        let looking = asked || matches!(self.panel(), Some(What::Update | What::Settings(Page::About)));
        if (looking || !self.quiet() && !self.game) && self.memory.tell(v) {
            let _ = store::save(&crate::update::memory_file(), &self.memory);
            if looking {
                return;
            }
            self.say_update(&tr("Ledge {} is here").replace("{}", &v.to_string()), tr("Click to see what is new"));
        }
    }
    /// A timer goes on in the next copy.
    fn keep_timer(&self) {
        if let Some(t) = &self.st.timer {
            let t = KeptTimer { total: t.total, left: t.left().as_millis() as i64, at: util::now(), paused: t.paused.is_some(), focus: t.focus };
            let _ = store::save(&file("timer.json"), &t);
        }
    }

    fn timer_done(&mut self) {
        let Some(t) = self.st.timer.take() else { return };
        unsafe {
            let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONASTERISK);
        }
        let len = ledge_core::date::exact(t.total);
        self.say(if t.focus { tr("Focus is over") } else { tr("Time is up") }, &len);
        self.dirty |= topic::TIMER;
    }

    // Settings and files.

    /// Change the settings and do whatever follows from the change.
    pub fn set(&mut self, f: impl FnOnce(&mut Config)) {
        let was = self.st.cfg.clone();
        f(&mut self.st.cfg);
        self.st.cfg.repair();
        let now = self.st.cfg.clone();
        if was == now {
            return;
        }
        self.unsaved.config = true;
        self.after(Tick::Save, 400);
        if was.look != now.look || was.general.language != now.general.language {
            if was.look.font != now.look.font {
                self.gfx.shared.set_family(&now.look.font);
            }
            self.look();
            if was.look.glass != now.look.glass {
                self.wallpaper();
            }
            self.after(Tick::Restyle, 25);
        }
        if was.general.size != now.general.size || was.bar.edge != now.bar.edge || was.bar.all_screens != now.bar.all_screens {
            let open = self.shown.panel.clone();
            self.start_over();
            // Stay in the settings while trying things out.
            if let Some(p) = open {
                self.open(p.what, Some(p.monitor), None);
            }
        }
        let g = |c: &Config| {
            let g = &c.general;
            (g.replace_taskbar, g.win_key, g.alt_tab, g.media_keys, g.clips_key && c.feeds.clipboard, c.bar.reserve_space, c.bar.hide)
        };
        if g(&was) != g(&now) {
            self.take_over();
            self.look_around();
        }
        if !now.alerts.shots || !now.feeds.clipboard {
            self.drop_shot();
        }
        if was.weather.town != now.weather.town {
            self.st.weather = None;
            self.st.towns.clear();
            self.later(Tick::Weather, 0);
        }
        if was.feeds.calendars != now.feeds.calendars {
            self.st.events.clear();
            self.later(Tick::Calendars, 0);
        }
        if was.alerts.agents != now.alerts.agents {
            self.agents_at = None;
            self.after(Tick::Agents, 0);
        }
        if was.search.recent != now.search.recent {
            // The master switch: off clears the recent files and the
            // closed apps and hides the agent projects (the view
            // follows the switch), and nothing new is collected while
            // it is off. Pinned files stay in the settings, hidden.
            // On collects and shows again, from empty.
            let master = ledge_core::recents::set_master(now.search.recent, &self.st.recent, &self.st.closed_apps);
            if master.clear_shortcuts {
                os::apps::clear_recent(&now.search.pinned_files);
            }
            self.st.recent = master.files;
            self.st.closed_apps = master.closed;
            if master.collect && self.panel() == Some(&What::Start) {
                jobs::recent(&self.link);
            }
        }
        if was.ai != now.ai {
            self.after(Tick::Limits, 0);
        }
        if was.agent != now.agent {
            self.sync_mic();
            // Switching the assistant or the screen agent off stops a
            // screen task at once, like the panel's Stop button.
            if (was.agent.screen_agent && !now.agent.screen_agent) || (was.agent.enabled && !now.agent.enabled) {
                self.agent_stop();
            }
        }
        // A voice-engine picker fills the command field under it: show the
        // new command at once, or the old draft would overwrite the pick
        // when the field is next left.
        if was.agent.stt_cmd != now.agent.stt_cmd {
            self.st.drafts.insert(Field::AgentStt, TextBox::new(&now.agent.stt_cmd));
        }
        if was.agent.tts_cmd != now.agent.tts_cmd {
            self.st.drafts.insert(Field::AgentTts, TextBox::new(&now.agent.tts_cmd));
        }
        if now.general.update_mode != ledge_core::config::UpdateMode::Off && was.general.update_mode == ledge_core::config::UpdateMode::Off {
            // Auto-detect back on, by the switch or the picker: check now,
            // and restart the clock's rhythm, which stopped while it was off.
            self.look_for_update();
            self.after(Tick::Update, LOOK);
        }
        if now.general.update_mode == ledge_core::config::UpdateMode::Off && was.general.update_mode != ledge_core::config::UpdateMode::Off {
            self.cancel(Tick::Update);
        }
        if was.feeds.github != now.feeds.github {
            self.st.github.clear();
            self.later(Tick::Github, 0);
        }
        if was.bar.pins != now.bar.pins || was.bar.hidden_apps != now.bar.hidden_apps || was.windows != now.windows {
            // Regroup the bar at once, so the browser-icons choice is
            // visible while the settings are still open.
            self.windows();
        }
        if was.bar.pins != now.bar.pins || was.bar.start_pins != now.bar.start_pins {
            crate::search::pins_changed(&mut self.st);
        }
        if was.bar.icons != now.bar.icons || was.bar.magnify != now.bar.magnify || was.bar.icon_size != now.bar.icon_size {
            self.after(Tick::Restyle, 0);
        }
        self.dirty = topic::ALL;
    }

    pub fn save(&mut self) {
        let u = std::mem::take(&mut self.unsaved);
        let st = &self.st;
        let mut ok = true;
        if u.config {
            ok &= st.cfg.save(&file("config.toml")).is_ok();
        }
        if u.todos {
            ok &= store::save(&file("todos.json"), &st.todos).is_ok();
        }
        if u.own {
            ok &= store::save(&file("events.json"), &st.own).is_ok();
        }
        if u.stash {
            ok &= store::save(&file("stash.json"), &st.stash).is_ok();
        }
        if u.screen {
            ok &= store::save(&file("screen.json"), &st.screen).is_ok();
        }
        if !ok {
            // The disk may be full or busy; what is not written yet is not forgotten.
            self.unsaved = u;
            self.later(Tick::Save, 30_000);
        }
    }

    pub fn quit(&mut self) {
        self.quit = true;
    }
    fn leave(&mut self) {
        self.screen_time();
        self.save();
        audio::stop_listening();
        keys::stop();
        tray::stop();
        self.screens.clear();
        if !self.run.trial {
            taskbar::give_back(Duration::from_secs(2));
        }
    }

    // For the parts of the program that live in other files.

    pub fn link_host(&self) -> isize {
        self.host
    }
    /// Whose keyboard it was before a panel took it, or 0.
    pub fn before(&self) -> isize {
        self.before
    }
}

/// Start the interface and stay in it until the end.
pub fn start(run: Run) -> Result<()> {
    unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
    // Animations need it for as long as the thread runs.
    let _queue =
        unsafe { CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })? };
    // For dragging things onto the bar.
    unsafe { windows::Win32::System::Ole::OleInitialize(None)? };
    App::new(run)?.main_loop();
    Ok(())
}
