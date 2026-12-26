//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::agent::AgentCfg;
pub use crate::agent::{Mode as AgentMode, Provider, SttEngine, TtsEngine, Voice};
use crate::color::Color;
use crate::feeds::Town;
pub use crate::seasons::SeasonsCfg;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}

choice!(Edge { Bottom, Top });
choice!(
    /// When the bar leaves by itself.
    Hide { Never, Covered, Always }
);
choice!(
    /// Which limit of an account stands for all of them.
    Number { Fullest, Session, Week }
);
choice!(
    /// What the numbers and rings of the AI limits stand for.
    Count { Left, Used }
);
choice!(
    /// How much of the AI limits the bar shows: only rings, one inside the other, or also words.
    Detail { Rings, Numbers, Names }
);
choice!(
    /// Which news of the agents in T3 Code the pill tells: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// Where an AI account is shown.
    Seat { Bar, Panel, Hidden }
);
choice!(Glass { Live, Wallpaper, Solid });
choice!(Theme { Dark, Light, Auto });
choice!(MotionStyle { Springy, Calm });
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(Clock { Auto, H24, H12 });
choice!(
    /// How the date stands beside the time on the clock island:
    /// `Sat 26 Dec`, `26 Dec`, `2026-12-26`, or not at all.
    DateFormat { Weekday, DayMonth, Iso, Off }
);
choice!(Units { Celsius, Fahrenheit });
choice!(Lang { Auto, En, Pl });
choice!(Size { Normal, Small, Large, Larger });
choice!(Engine { Google, DuckDuckGo, Bing, Brave });
choice!(
    /// How browser windows stand on the bar: one icon for the browser,
    /// or one icon for each of its profiles.
    BrowserIcons { PerBrowser, PerProfile }
);
choice!(
    /// How big one window preview card is. Medium is the size previews
    /// have always been.
    PreviewSize { Medium, Small, Large }
);
choice!(
    /// What the disk island says beside its ring: how much room is free,
    /// or how busy the disk is (the share of time it is not idle).
    DiskShow { Free, Busy }
);

/// The accent setting that follows the Windows accent colour, instead of
/// the wallpaper (empty) or one fixed `#rrggbb` colour.
pub const WINDOWS_ACCENT: &str = "windows";

/// What a middle click on a bar app icon does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MiddleClick {
    /// Open another window of the app. The default.
    NewWindow,
    /// Close every window of the app, as "Close all windows" in its menu
    /// does. It never ends the program itself, and an app with no window
    /// open is left alone. Destructive, so it is opt-in only.
    CloseApp,
}

/// The middle-click action the switch chooses.
pub fn middle_click(closes: bool) -> MiddleClick {
    if closes {
        MiddleClick::CloseApp
    } else {
        MiddleClick::NewWindow
    }
}

/// How busy a disk is, 0-1, from the "% Idle Time" Windows reports:
/// busy is the rest of the time. Anything odd from the counter (over
/// 100, negative, not a number) is held inside 0-1.
pub fn busy_fraction(idle_percent: f64) -> f32 {
    if idle_percent.is_finite() {
        ((100.0 - idle_percent) / 100.0).clamp(0.0, 1.0) as f32
    } else {
        0.0
    }
}

/// The Windows accent colour from the DWORD Windows keeps it in:
/// `0xAABBGGRR`, alpha first and red last, so `#0078d4` is `0xffd47800`.
/// The alpha byte says nothing here and is dropped.
pub fn windows_accent(abgr: u32) -> Color {
    let [r, g, b, _] = abgr.to_le_bytes();
    Color { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }
}

/// Which accent a setting stands for: empty follows the wallpaper,
/// [`WINDOWS_ACCENT`] follows Windows (the wallpaper again when Windows
/// does not say), and a `#rrggbb` is itself.
pub fn resolve_accent(setting: &str, windows: Option<Color>, wallpaper: Color) -> Color {
    if setting.eq_ignore_ascii_case(WINDOWS_ACCENT) {
        windows.unwrap_or(wallpaper)
    } else {
        Color::parse(setting).unwrap_or(wallpaper)
    }
}

impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Normal => 1.0,
            Size::Large => 1.14,
            Size::Larger => 1.3,
        }
    }
}

impl Engine {
    pub fn url(self, q: &str) -> String {
        let base = match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", crate::search::encode(q))
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    Status,
    Clock,
    Pill,
    Apps,
    Memory,
    Cpu,
    Disk,
    Network,
    Ai,
    Github,
    ScreenTime,
    Wallpaper,
}

impl Island {
    pub const ALL: &'static [Island] =
        &[Island::Status, Island::Clock, Island::Pill, Island::Apps, Island::Memory, Island::Cpu, Island::Disk, Island::Network, Island::Ai, Island::Github, Island::ScreenTime, Island::Wallpaper];
    /// The pill, the apps and the status are the bar itself; the rest,
    /// the clock included, can be switched off.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Pill | Island::Apps | Island::Status)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub home: Home,
    pub weather: WeatherCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub games: Games,
    pub feeds: Feeds,
    pub ai: Ai,
    pub agent: AgentCfg,
    pub clock: ClockCfg,
    pub windows: WindowsCfg,
    pub seasons: SeasonsCfg,
}

/// Windows and their previews. Kept apart from `bar` on purpose: these
/// settings belong to the Windows & previews page, so the keys stay put
/// when the row moves there from the Bar page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowsCfg {
    /// One bar icon per browser (the default) or per browser profile.
    pub browser_icons: BrowserIcons,
    /// How big one preview card is. Medium, the size it has always been.
    pub preview_size: PreviewSize,
    /// How long the pointer rests on a bar app before its window
    /// previews open, in milliseconds. 450 is what it has always been.
    pub hover_delay_ms: u32,
    /// Preview cards stand grouped under their browser profile.
    /// Off is the old order: one row after another, as dragged.
    pub group_by_profile: bool,
    /// The profile picture on bar icons and preview cards.
    pub profile_badge: bool,
    /// The close button on each preview card. Middle click on a card
    /// closes its window either way.
    pub close_button: bool,
    /// More windows than this and the previews become a compact list
    /// of rows instead of cards. 0, the default, never: cards always,
    /// as before.
    pub compact_limit: u32,
}
impl Default for WindowsCfg {
    fn default() -> Self {
        Self { browser_icons: BrowserIcons::PerBrowser, preview_size: PreviewSize::Medium, hover_delay_ms: 450, group_by_profile: false, profile_badge: true, close_button: true, compact_limit: 0 }
    }
}
impl PreviewSize {
    /// One preview card, width and height. Medium is 260 by 190, the
    /// size previews have always been; the others scale it.
    pub fn card(self) -> (f32, f32) {
        match self {
            PreviewSize::Small => (204.0, 150.0),
            PreviewSize::Medium => (260.0, 190.0),
            PreviewSize::Large => (324.0, 236.0),
        }
    }
}
impl WindowsCfg {
    /// The hover delay the previews wait, held to 0-1500 ms whatever
    /// the file or a slider said.
    pub fn hover_delay(&self) -> u32 {
        self.hover_delay_ms.min(1500)
    }
    /// Whether `n` windows preview as a compact list of rows: only
    /// when a limit is set and there are more windows than it allows.
    pub fn compact(&self, n: usize) -> bool {
        self.compact_limit > 0 && n > self.compact_limit as usize
    }
}

/// How a new version is installed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdateMode {
    /// Tell the user; install only when they click. The default.
    #[default]
    Notify,
    /// Download and install by itself, but only while nothing is happening:
    /// no full-screen app, no agent task, no approval waiting, no drag.
    Auto,
    /// Never look by itself. The "Check for updates" button still works.
    Off,
}

impl UpdateMode {
    /// The "Auto-detect updates" switch: on for Notify and Auto, off for Off.
    pub fn auto_detect(self) -> bool {
        self != UpdateMode::Off
    }
    /// The switch moved to `on`. Turning it on keeps Notify or Auto as the
    /// picker left it; from Off it lands on Notify, never straight on Auto,
    /// so switching detection back on cannot start installing by itself.
    /// Turning it off is Off, whichever of the two was chosen.
    pub fn with_auto_detect(self, on: bool) -> UpdateMode {
        match (self, on) {
            (UpdateMode::Off, true) => UpdateMode::Notify,
            (_, false) => UpdateMode::Off,
            (mode, true) => mode,
        }
    }
    /// The switch flipped, whichever way it stood.
    pub fn toggled_auto_detect(self) -> UpdateMode {
        self.with_auto_detect(!self.auto_detect())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    pub language: Lang,
    pub name: String,
    pub size: Size,
    pub replace_taskbar: bool,
    pub win_key: bool,
    pub alt_tab: bool,
    pub media_keys: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    pub clock: Clock,
    pub week_starts_monday: bool,
    pub welcomed: bool,
    /// Ask GitHub for new versions by itself. The old form of the setting:
    /// kept in step with `update_mode` (see `repair`), and read when a file
    /// from before `update_mode` has only this.
    pub updates: bool,
    /// Notify and install on click, install when idle, or off.
    pub update_mode: UpdateMode,
}

/// The clock island and calendar card (design 4.8).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClockCfg {
    /// Show the date beside the time on the bar. The old form of
    /// `date_format`: kept in step with it (see `repair`), and read
    /// when a file from before `date_format` has only this.
    pub show_date: bool,
    /// How the date stands beside the time, or `Off` for no date.
    pub date_format: DateFormat,
    /// This file was written since the clock became its own island.
    /// A file without it gets the clock island next to the status one
    /// (see `migrate_clock_island`); with it, a clock left out of
    /// `bar.order` was switched off on purpose and stays off.
    pub island_seen: bool,
    /// Show seconds on the bar clock.
    pub show_seconds: bool,
    /// World clock cities, each `Name|UTC+04:00` (see crate::clock).
    pub world: Vec<String>,
    /// Stopwatch row on the calendar card.
    pub stopwatch: bool,
    /// Notifications summary on the calendar card.
    pub notifications: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub theme: Theme,
    pub glass: Glass,
    /// 0.3 (clear) – 0.95 (nearly solid).
    pub tint: f32,
    /// `#rrggbb`; empty follows the wallpaper, `windows` follows the
    /// Windows accent colour.
    pub accent: String,
    pub font: String,
    pub style: MotionStyle,
    pub speed: MotionSpeed,
    pub marquee: bool,
    pub album_colour: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub edge: Edge,
    pub order: Vec<Island>,
    pub all_screens: bool,
    pub hide: Hide,
    /// Only while the bar never hides.
    pub reserve_space: bool,
    pub magnify: bool,
    pub labels: bool,
    /// The side of a bar app icon, 16-32. The slot around it grows and
    /// shrinks with it, so the island and the room for apps follow.
    pub icon_size: u32,
    /// Middle click on a bar app icon closes the app (all its windows)
    /// instead of opening a new window. Off unless asked for: it loses
    /// work in a way a new window never does.
    pub middle_click_closes: bool,
    /// Free space or busy share on the disk island.
    pub disk_show: DiskShow,
    /// The thin line in the far corner that shows the desktop.
    pub show_desktop: bool,
    /// Each screen's bar shows only the open apps that have a window on
    /// that screen. Pinned apps with no window stay on every screen,
    /// as they are not open anywhere. Off is the old behaviour: every
    /// bar shows every app.
    pub apps_per_screen: bool,
    /// Panels float beside the bar instead of growing out of an island:
    /// the islands keep their size and place while a panel is open.
    pub floating_panels: bool,
    /// Background (tray) icons pinned to the bar, by the stable key
    /// `crate::tray_pins::key` makes for an icon, in pin order.
    pub tray_pins: Vec<String>,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    pub hidden_apps: Vec<String>,
    pub icons: BTreeMap<String, String>,
    pub start_pins: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub media: bool,
    pub timer: bool,
    pub stash: bool,
    pub todo: bool,
    pub notifications: bool,
    pub calendar: bool,
    pub focus_minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    pub files: bool,
    /// The master switch for all recents in Start: recent files,
    /// recently closed apps and agent projects. Off clears them and
    /// stops collecting; the pinned files below stay, hidden, until
    /// they are unpinned. It was only "show recent files" before the
    /// other two stood beside them, so the key keeps its name.
    pub recent: bool,
    /// Recent files pinned in Start, by path, in pin order. They
    /// survive clearing the recent files.
    pub pinned_files: Vec<String>,
    /// Every app below the pins in Start; without it the search still finds them.
    pub all_apps: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    pub in_pill: bool,
    pub codes: bool,
    pub seconds: u32,
    pub agents: Agents,
    /// Which phases of a connected coding tool (Claude Code, OpenCode,
    /// Antigravity) raise a toast in the pill. Approval, question and
    /// failed have always toasted; done has only shown in the pill.
    /// T3 Code keeps following `agents` above.
    pub agent_approval: bool,
    pub agent_question: bool,
    pub agent_failed: bool,
    pub agent_done: bool,
    /// Screenshots wait in the pill for a moment, to be dragged somewhere.
    pub shots: bool,
    pub muted: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    pub exes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    pub calendars: Vec<String>,
    pub clipboard: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// Read what T3 Code knows.
    pub t3: bool,
    pub codex: bool,
    /// Files and https addresses with numbers of one's own.
    pub sources: Vec<String>,
    pub number: Number,
    pub count: Count,
    pub detail: Detail,
    pub warn: bool,
    /// By account. For the others see `usage::seats`.
    pub accounts: BTreeMap<String, Seat>,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: Lang::Auto,
            name: String::new(),
            size: Size::Normal,
            replace_taskbar: true,
            win_key: true,
            alt_tab: true,
            media_keys: true,
            clips_key: true,
            clock: Clock::Auto,
            week_starts_monday: true,
            welcomed: false,
            updates: true,
            update_mode: UpdateMode::Notify,
        }
    }
}
impl Default for ClockCfg {
    fn default() -> Self {
        Self {
            show_date: true,
            date_format: DateFormat::Weekday,
            island_seen: true,
            show_seconds: false,
            world: vec!["Dubai|UTC+04:00".into(), "London|UTC+00:00".into()],
            stopwatch: true,
            notifications: true,
        }
    }
}
impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::Auto,
            glass: Glass::Live,
            tint: 0.62,
            accent: String::new(),
            font: String::new(),
            style: MotionStyle::Springy,
            speed: MotionSpeed::Normal,
            marquee: true,
            album_colour: true,
        }
    }
}
impl Default for Bar {
    fn default() -> Self {
        use Island::*;
        Self {
            edge: Edge::Bottom,
            order: vec![Disk, Memory, Cpu, Status, Clock, Pill, Apps, Ai],
            all_screens: true,
            hide: Hide::Never,
            reserve_space: true,
            magnify: true,
            labels: true,
            icon_size: 26,
            middle_click_closes: false,
            disk_show: DiskShow::Free,
            show_desktop: true,
            apps_per_screen: false,
            floating_panels: false,
            tray_pins: vec![],
            pins: None,
            hidden_apps: vec![],
            icons: BTreeMap::new(),
            start_pins: None,
        }
    }
}
impl Bar {
    /// The app icon side the bar draws, held to 16-32 whatever the file
    /// or a slider said.
    pub fn icon_px(&self) -> f32 {
        self.icon_size.clamp(16, 32) as f32
    }
    /// One app's place on the bar: the icon and the air around it. At
    /// the usual 26 the slot is the 42 it always was.
    pub fn slot_px(&self) -> f32 {
        self.icon_px() + 16.0
    }
}
impl Default for Home {
    fn default() -> Self {
        Self { media: true, timer: true, stash: true, todo: true, notifications: true, calendar: true, focus_minutes: 25 }
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius }
    }
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, files: true, recent: true, pinned_files: vec![], all_apps: true }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self {
            do_not_disturb: false,
            in_pill: true,
            codes: true,
            seconds: 6,
            agents: Agents::Off,
            agent_approval: true,
            agent_question: true,
            agent_failed: true,
            agent_done: false,
            shots: true,
            muted: vec![],
        }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, exes: vec![] }
    }
}
impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), calendars: vec![], clipboard: true }
    }
}

impl Default for Ai {
    fn default() -> Self {
        Self { t3: true, codex: true, sources: vec![], number: Number::Fullest, count: Count::Left, detail: Detail::Rings, warn: true, accounts: BTreeMap::new() }
    }
}
impl Ai {
    /// What to show for a limit of which this share, 0–1, is used.
    pub fn shown(&self, used: f32) -> f32 {
        match self.count {
            Count::Left => 1.0 - used,
            Count::Used => used,
        }
    }
}
/// Old clock keys move to their new homes without losing the user's choice.
/// Old forms seen in the wild: `[general] clock_24h = true`, `clock_format =
/// "24h"`, `show_date`, `show_seconds`, `world_cities = [...]`, the same keys
/// under `[home]`, and `focus = 25` for the focus length. A new key, when
/// present, always wins over an old one.
pub fn migrate_clock(t: &toml::Table, c: &mut Config) {
    let get = |sec: &str, key: &str| t.get(sec).and_then(|v| v.as_table()).and_then(|v| v.get(key));
    let has_new = |key: &str| get("clock", key).is_some();
    // 12h/24h: general.clock is the new home; clock_24h / clock_format are old.
    if get("general", "clock").is_none() {
        for sec in ["general", "home", "clock"] {
            if let Some(v) = get(sec, "clock_24h").and_then(|v| v.as_bool()) {
                c.general.clock = if v { Clock::H24 } else { Clock::H12 };
            }
            if let Some(v) = get(sec, "clock_format").and_then(|v| v.as_str()) {
                c.general.clock = match v {
                    "24h" | "24" | "h24" => Clock::H24,
                    "12h" | "12" | "h12" => Clock::H12,
                    _ => Clock::Auto,
                };
            }
            if let Some(v) = get(sec, "hour24").and_then(|v| v.as_bool()) {
                c.general.clock = if v { Clock::H24 } else { Clock::H12 };
            }
        }
    }
    for (key, slot) in [("show_date", &mut c.clock.show_date), ("show_seconds", &mut c.clock.show_seconds)] {
        if !has_new(key) {
            for sec in ["general", "home"] {
                if let Some(v) = get(sec, key).and_then(|v| v.as_bool()) {
                    *slot = v;
                }
            }
        }
    }
    if !has_new("world") {
        for sec in ["general", "home", "clock"] {
            for key in ["world_cities", "world_clock", "cities"] {
                if let Some(v) = get(sec, key).and_then(|v| v.as_array()) {
                    let list: Vec<String> = v.iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
                    if !list.is_empty() {
                        c.clock.world = list;
                    }
                }
            }
        }
    }
    // The date format is newer than the show_date switch: a file that
    // names no format but switched the date off stays dateless.
    let named = get("clock", "date_format").and_then(|v| v.as_str()).is_some_and(|f| ["weekday", "day-month", "iso", "off"].contains(&f));
    if !named && !c.clock.show_date {
        c.clock.date_format = DateFormat::Off;
    }
    if get("home", "focus_minutes").is_none() {
        if let Some(v) = get("home", "focus").and_then(|v| v.as_integer()) {
            c.home.focus_minutes = v;
        }
    }
    if get("general", "week_starts_monday").is_none() {
        if let Some(v) = get("general", "week_start").and_then(|v| v.as_str()) {
            c.general.week_starts_monday = !v.eq_ignore_ascii_case("sunday");
        }
    }
}

/// The voice pickers are newer than the command fields under them. A file
/// from before them has commands but no engine, so the engine is read off
/// the command it already has; a file that names an engine keeps it, even
/// when the command under it was edited. The language needs no migration:
/// an explicit `lang` parses as itself and a missing one defaults to Auto.
pub fn migrate_agent(t: &toml::Table, c: &mut Config) {
    let agent = t.get("agent").and_then(|v| v.as_table());
    // A value that does not parse was dropped while reading the section,
    // so it counts as missing here too.
    let has = |key: &str, known: &[&str]| agent.and_then(|a| a.get(key)).and_then(|v| v.as_str()).is_some_and(|v| known.contains(&v));
    if !has("stt_engine", &["provider", "whisper-tiny", "whisper-base", "whisper-small", "custom"]) {
        c.agent.stt_engine = SttEngine::for_cmd(&c.agent.stt_cmd);
    }
    if !has("tts_engine", &["windows", "kokoro", "custom"]) {
        c.agent.tts_engine = TtsEngine::for_cmd(&c.agent.tts_cmd);
    }
}

/// Before the three-way picker there was only `updates = true/false`. A file
/// that names no (usable) `update_mode` but switched updates off stays off;
/// a named mode always wins over the old switch.
pub fn migrate_updates(t: &toml::Table, c: &mut Config) {
    let general = t.get("general").and_then(|v| v.as_table());
    let named = general.and_then(|g| g.get("update_mode")).and_then(|v| v.as_str()).is_some_and(|m| ["Notify", "Auto", "Off"].contains(&m));
    if !named && general.and_then(|g| g.get("updates")).and_then(|v| v.as_bool()) == Some(false) {
        c.general.update_mode = UpdateMode::Off;
    }
}

/// The clock used to share the status island. A file from before it
/// had its own island gets it next to the status island, and nothing
/// else moves; a file written since then (`island_seen`) may leave it
/// out on purpose, and then it stays out. Runs after `repair`, so the
/// status island it stands beside is always there.
pub fn migrate_clock_island(t: &toml::Table, c: &mut Config) {
    let seen = t.get("clock").and_then(|v| v.as_table()).and_then(|v| v.get("island_seen")).and_then(|v| v.as_bool()) == Some(true);
    if !seen && !c.bar.order.contains(&Island::Clock) {
        let at = c.bar.order.iter().position(|i| *i == Island::Status).map_or(c.bar.order.len(), |i| i + 1);
        c.bar.order.insert(at, Island::Clock);
    }
    c.clock.island_seen = true;
}

impl Config {
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        let Ok(t) = text.parse::<toml::Table>() else { return Config::default() };
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize>(t: &toml::Table, k: &str) -> T {
            let Some(v) = t.get(k) else { return T::default() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            // Drop the keys that do not parse, keep the rest.
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let mut one = toml::Table::new();
                one.insert(key.clone(), val.clone());
                if toml::Value::Table(one).try_into::<T>().is_ok() {
                    good.insert(key.clone(), val.clone());
                }
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            general: section(&t, "general"),
            look: section(&t, "look"),
            bar: section(&t, "bar"),
            home: section(&t, "home"),
            weather: section(&t, "weather"),
            search: section(&t, "search"),
            alerts: section(&t, "alerts"),
            games: section(&t, "games"),
            feeds: section(&t, "feeds"),
            ai: section(&t, "ai"),
            agent: section(&t, "agent"),
            clock: section(&t, "clock"),
            windows: section(&t, "windows"),
            seasons: section(&t, "seasons"),
        };
        migrate_clock(&t, &mut c);
        migrate_agent(&t, &mut c);
        migrate_updates(&t, &mut c);
        c.repair();
        migrate_clock_island(&t, &mut c);
        c
    }
    pub fn repair(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.bar.order.retain(|i| seen.insert(*i));
        for (must, at) in [(Island::Pill, self.bar.order.len() / 2), (Island::Status, 0), (Island::Apps, usize::MAX)] {
            if !self.bar.order.contains(&must) {
                self.bar.order.insert(at.min(self.bar.order.len()), must);
            }
        }
        self.look.tint = if self.look.tint.is_finite() { self.look.tint.clamp(0.3, 0.95) } else { 0.62 };
        if self.look.accent.eq_ignore_ascii_case(WINDOWS_ACCENT) {
            self.look.accent = WINDOWS_ACCENT.into();
        } else if !self.look.accent.is_empty() && Color::parse(&self.look.accent).is_none() {
            self.look.accent.clear();
        }
        self.bar.icon_size = self.bar.icon_size.clamp(16, 32);
        self.windows.hover_delay_ms = self.windows.hover_delay();
        // A compact limit of 1 or 2 would turn almost every preview
        // into a list; the choices the page offers start at 4, and a
        // hand-written value is held to that range, 0 meaning never.
        if self.windows.compact_limit > 0 {
            self.windows.compact_limit = self.windows.compact_limit.clamp(4, 24);
        }
        // The old switch follows the picker, so the file never says both.
        self.general.updates = self.general.update_mode.auto_detect();
        self.clock.show_date = self.clock.date_format != DateFormat::Off;
        self.alerts.seconds = self.alerts.seconds.clamp(2, 60);
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
        self.agent.repair();
        self.clock.world = crate::clock::parse_cities(&self.clock.world).iter().map(crate::clock::format_city).collect();
        // Pins and hidden apps are app ids, never a per-profile group key:
        // if one ever lands here, it stands for its app, once.
        let apps_only = |v: &mut Vec<String>| {
            let mut seen = std::collections::HashSet::new();
            v.retain_mut(|id| {
                *id = crate::profiles::app_of_group(id).to_string();
                seen.insert(id.clone())
            });
        };
        if let Some(pins) = &mut self.bar.pins {
            apps_only(pins);
        }
        if let Some(pins) = &mut self.bar.start_pins {
            apps_only(pins);
        }
        apps_only(&mut self.bar.hidden_apps);
        // Tray pins are keys, not blanks, and each icon is pinned once.
        // More than a handful would crowd the status island off the bar,
        // so the list stops where the bar stops showing them.
        let mut seen = std::collections::HashSet::new();
        self.bar.tray_pins.retain_mut(|k| {
            *k = k.trim().to_string();
            !k.is_empty() && seen.insert(k.clone())
        });
        self.bar.tray_pins.truncate(crate::tray_pins::MAX_PINS);
        // Pinned recent files: each file once, no more than Start shows.
        crate::recents::tidy_pins(&mut self.search.pinned_files);
    }
    /// Put one settings page back to its defaults, by the page key the
    /// settings search uses. Only what that page shows is reset:
    /// things no row there owns (pins, the welcome flag, the 9Router
    /// restore points, a connected tool, a saved key) stay as they
    /// are, because resetting a page must not undo work done
    /// elsewhere. An unknown page changes nothing.
    pub fn reset_page(&mut self, page: &str) {
        let d = Config::default();
        match page {
            "general" => {
                let (welcomed, updates, update_mode) = (self.general.welcomed, self.general.updates, self.general.update_mode);
                self.general = General { welcomed, updates, update_mode, ..d.general };
                self.clock = d.clock;
                self.games.step_aside = d.games.step_aside;
            }
            "look" => self.look = d.look,
            "bar" => {
                let (pins, start_pins, icons) = (self.bar.pins.take(), self.bar.start_pins.take(), std::mem::take(&mut self.bar.icons));
                self.bar = Bar { pins, start_pins, icons, ..d.bar };
            }
            "windows" => self.windows = d.windows,
            "seasons" => self.seasons = d.seasons,
            "home" => self.home = d.home,
            "search" => {
                // Pinned files are the user's, made in Start, not a
                // row on this page: resetting it keeps them.
                let pinned_files = std::mem::take(&mut self.search.pinned_files);
                self.search = SearchCfg { pinned_files, ..d.search };
            }
            "keys" => {
                self.general.win_key = d.general.win_key;
                self.general.alt_tab = d.general.alt_tab;
                self.general.media_keys = d.general.media_keys;
                self.general.clips_key = d.general.clips_key;
            }
            "agents" => {
                self.alerts.agent_approval = d.alerts.agent_approval;
                self.alerts.agent_question = d.alerts.agent_question;
                self.alerts.agent_failed = d.alerts.agent_failed;
                self.alerts.agent_done = d.alerts.agent_done;
            }
            "ai" => {
                // The assistant, its model, voice and permissions, and
                // the AI limits under them. The 9Router restore points
                // belong to the Agents page and stay.
                let (router_on, router_prev, router_opencode_prev, router_opencode_model) =
                    (self.agent.router_on, self.agent.router_prev.take(), self.agent.router_opencode_prev.take(), std::mem::take(&mut self.agent.router_opencode_model));
                self.agent = AgentCfg { router_on, router_prev, router_opencode_prev, router_opencode_model, ..d.agent };
                self.ai = d.ai;
            }
            "feeds" => {
                self.weather = d.weather;
                let clipboard = self.feeds.clipboard;
                self.feeds = Feeds { clipboard, ..d.feeds };
            }
            "alerts" => {
                let (agent_approval, agent_question, agent_failed, agent_done) = (self.alerts.agent_approval, self.alerts.agent_question, self.alerts.agent_failed, self.alerts.agent_done);
                self.alerts = Alerts { agent_approval, agent_question, agent_failed, agent_done, ..d.alerts };
            }
            "privacy" => self.feeds.clipboard = d.feeds.clipboard,
            "about" => {
                self.general.update_mode = d.general.update_mode;
                self.general.updates = d.general.updates;
            }
            _ => return,
        }
        self.repair();
    }
    pub fn load(path: &Path) -> Config {
        let Some(t) = crate::store::read(path) else { return Config::default() };
        if t.parse::<toml::Table>().is_err() {
            // A slip made by hand would otherwise be lost for good with the next change.
            let _ = std::fs::copy(path, path.with_extension("broken.toml"));
        }
        Config::parse(&t)
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::store::write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4 });
        c.bar.pins = Some(vec!["a".into()]);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }
    #[test]
    fn browser_icons_default_to_one_per_browser() {
        assert_eq!(Config::default().windows.browser_icons, BrowserIcons::PerBrowser);
        assert_eq!(Config::parse("").windows.browser_icons, BrowserIcons::PerBrowser);
        assert_eq!(Config::parse("[windows]\nbrowser_icons = \"per-profile\"\n").windows.browser_icons, BrowserIcons::PerProfile);
        assert_eq!(Config::parse("[windows]\nbrowser_icons = \"per-browser\"\n").windows.browser_icons, BrowserIcons::PerBrowser);
        // A wrong value costs that value only, not the file.
        let c = Config::parse("[windows]\nbrowser_icons = \"per-tab\"\n[general]\nname = \"Ola\"\n");
        assert_eq!((c.windows.browser_icons, c.general.name.as_str()), (BrowserIcons::PerBrowser, "Ola"));
        // It survives being written and read back, under [windows].
        let mut c = Config::default();
        c.windows.browser_icons = BrowserIcons::PerProfile;
        let text = toml::to_string_pretty(&c).unwrap();
        assert!(text.contains("[windows]") && text.contains("browser_icons = \"per-profile\""), "{text}");
        assert_eq!(Config::parse(&text), c);
    }
    #[test]
    fn windows_previews_default_to_the_old_behaviour_and_round_trip() {
        // Medium 260x190 cards, 450 ms hover, no grouping, badge and
        // close button on, never a compact list: exactly as before.
        let c = Config::default();
        assert_eq!(c.windows, WindowsCfg::default());
        assert_eq!((c.windows.preview_size, c.windows.preview_size.card()), (PreviewSize::Medium, (260.0, 190.0)));
        assert_eq!((c.windows.hover_delay(), c.windows.group_by_profile, c.windows.profile_badge, c.windows.close_button), (450, false, true, true));
        assert!(!c.windows.compact(100));
        assert_eq!(Config::parse("").windows, WindowsCfg::default());
        // Sizes scale the card, small under medium under large.
        assert!(PreviewSize::Small.card().0 < PreviewSize::Medium.card().0 && PreviewSize::Medium.card().0 < PreviewSize::Large.card().0);
        let c = Config::parse("[windows]\npreview_size = \"large\"\nhover_delay_ms = 250\ngroup_by_profile = true\nprofile_badge = false\nclose_button = false\ncompact_limit = 8\n");
        assert_eq!(
            (c.windows.preview_size, c.windows.hover_delay(), c.windows.group_by_profile, c.windows.profile_badge, c.windows.close_button, c.windows.compact_limit),
            (PreviewSize::Large, 250, true, false, false, 8)
        );
        assert!(!c.windows.compact(8) && c.windows.compact(9));
        // Wrong values cost that value only; wild numbers are held.
        let c = Config::parse("[windows]\npreview_size = \"huge\"\nhover_delay_ms = 99999\ncompact_limit = 2\ngroup_by_profile = true\n[general]\nname = \"Ola\"\n");
        assert_eq!((c.windows.preview_size, c.windows.hover_delay(), c.windows.compact_limit, c.windows.group_by_profile, c.general.name.as_str()), (PreviewSize::Medium, 1500, 4, true, "Ola"));
        assert_eq!(Config::parse("[windows]\ncompact_limit = 99\n").windows.compact_limit, 24);
        // It survives being written and read back, under [windows].
        let c = Config {
            windows: WindowsCfg {
                browser_icons: BrowserIcons::PerProfile,
                preview_size: PreviewSize::Small,
                hover_delay_ms: 150,
                group_by_profile: true,
                profile_badge: false,
                close_button: false,
                compact_limit: 12,
            },
            ..Config::default()
        };
        let text = toml::to_string_pretty(&c).unwrap();
        assert!(text.contains("[windows]") && text.contains("preview_size = \"small\"") && text.contains("hover_delay_ms = 150") && text.contains("compact_limit = 12"), "{text}");
        assert_eq!(Config::parse(&text), c);
    }
    #[test]
    fn agent_alerts_default_to_the_old_toasts_and_reset_is_per_page() {
        // Approval, question and failed toasted; done only showed in
        // the pill. The toggles start exactly there.
        let c = Config::default();
        assert_eq!((c.alerts.agent_approval, c.alerts.agent_question, c.alerts.agent_failed, c.alerts.agent_done), (true, true, true, false));
        let c = Config::parse("[alerts]\nagent_done = true\nagent_failed = \"yes\"\n");
        assert!(c.alerts.agent_done && c.alerts.agent_failed);
        // Resetting the Windows page touches only that page.
        let mut c = Config::default();
        c.windows.preview_size = PreviewSize::Large;
        c.windows.group_by_profile = true;
        c.look.tint = 0.9;
        c.reset_page("windows");
        assert_eq!(c.windows, WindowsCfg::default());
        assert_eq!(c.look.tint, 0.9);
        // Resetting Agents resets the alert toggles, not the rest of
        // Notifications; resetting Notifications keeps the toggles.
        c.alerts.agent_done = true;
        c.alerts.do_not_disturb = true;
        c.reset_page("agents");
        assert!(!c.alerts.agent_done && c.alerts.do_not_disturb);
        c.alerts.agent_done = true;
        c.reset_page("alerts");
        assert!(c.alerts.agent_done && !c.alerts.do_not_disturb);
        // General keeps the welcome flag and the update choice, which
        // live on other pages; About resets the update choice only.
        c.general.welcomed = true;
        c.general.update_mode = UpdateMode::Auto;
        c.general.name = "Ola".into();
        c.reset_page("general");
        assert!(c.general.welcomed && c.general.update_mode == UpdateMode::Auto && c.general.name.is_empty());
        c.reset_page("about");
        assert_eq!(c.general.update_mode, UpdateMode::Notify);
        // The AI page keeps the 9Router restore points; an unknown
        // page changes nothing.
        c.agent.router_on = true;
        c.agent.router_opencode_model = "m".into();
        c.agent.enabled = true;
        let before = c.clone();
        c.reset_page("nope");
        assert_eq!(c, before);
        c.reset_page("ai");
        assert!(c.agent.router_on && c.agent.router_opencode_model == "m" && !c.agent.enabled);
    }
    #[test]
    fn agent_language_and_voice_pickers_migrate() {
        use crate::agent::Lang as AgentLang;
        // No language named: Auto. An explicit one stays exactly as it was.
        assert_eq!(Config::parse("").agent.lang, AgentLang::Auto);
        assert_eq!(Config::parse("[agent]\nenabled = true\n").agent.lang, AgentLang::Auto);
        for (text, lang) in [("Auto", AgentLang::Auto), ("English", AgentLang::English), ("RomanUrdu", AgentLang::RomanUrdu), ("Urdu", AgentLang::Urdu), ("Hindi", AgentLang::Hindi)] {
            assert_eq!(Config::parse(&format!("[agent]\nlang = \"{text}\"\n")).agent.lang, lang, "{text}");
        }
        // Engines from before the pickers are read off the command already
        // there; nothing set means provider listening, Windows speaking,
        // and the Auto voice.
        let c = Config::parse("");
        assert_eq!((c.agent.stt_engine, c.agent.tts_engine, c.agent.voice_name.as_str()), (SttEngine::Provider, TtsEngine::Windows, ""));
        let c = Config::parse("[agent]\nstt_cmd = \"whisper-cli -m ggml-small-q5_1.bin -l {lang} -f {file}\"\ntts_cmd = \"sherpa-onnx-offline-tts --text={text}\"\n");
        assert_eq!((c.agent.stt_engine, c.agent.tts_engine), (SttEngine::WhisperSmall, TtsEngine::Kokoro));
        let c = Config::parse("[agent]\nstt_cmd = \"my-stt {file}\"\ntts_cmd = \"piper {text}\"\nvoice_name = \"Microsoft Asma\"\n");
        assert_eq!((c.agent.stt_engine, c.agent.tts_engine, c.agent.voice_name.as_str()), (SttEngine::Custom, TtsEngine::Custom, "Microsoft Asma"));
        // An engine named in the file wins over the command under it, and a
        // wrong engine value costs that value only.
        let c = Config::parse("[agent]\nstt_engine = \"custom\"\nstt_cmd = \"whisper-cli -m ggml-tiny.bin -l {lang} -f {file}\"\ntts_engine = \"windows\"\ntts_cmd = \"piper {text}\"\n");
        assert_eq!((c.agent.stt_engine, c.agent.tts_engine), (SttEngine::Custom, TtsEngine::Windows));
        let c = Config::parse("[agent]\nstt_engine = \"huge\"\nstt_cmd = \"whisper-cli -m ggml-base.bin -l {lang} -f {file}\"\n");
        assert_eq!(c.agent.stt_engine, SttEngine::WhisperBase);
        // It all survives being written and read back.
        let mut c = Config::default();
        c.agent.lang = AgentLang::RomanUrdu;
        c.agent.set_stt_engine(SttEngine::WhisperTiny);
        c.agent.set_tts_engine(TtsEngine::Kokoro);
        c.agent.voice_name = "Microsoft Kalpana".into();
        let text = toml::to_string_pretty(&c).unwrap();
        assert!(text.contains("lang = \"RomanUrdu\"") && text.contains("stt_engine = \"whisper-tiny\""), "{text}");
        assert_eq!(Config::parse(&text), c);
    }
    #[test]
    fn pinned_recent_files_round_trip_and_survive_a_page_reset() {
        // On by default, nothing pinned: as before.
        let c = Config::default();
        assert!(c.search.recent && c.search.pinned_files.is_empty());
        // An old file with only the switch still reads, and the pins
        // are tidied: each file once, however the path was written.
        let c = Config::parse("[search]\nrecent = false\npinned_files = [\"C:\\\\Docs\\\\a.txt\", \"c:/docs/A.txt\", \" \"]\n");
        assert!(!c.search.recent);
        assert_eq!(c.search.pinned_files, [r"C:\Docs\a.txt"]);
        // Written and read back under [search].
        let mut c = Config::default();
        c.search.pinned_files = vec![r"C:\Docs\a.txt".into(), r"D:\b.pdf".into()];
        let text = toml::to_string_pretty(&c).unwrap();
        assert!(text.contains("[search]") && text.contains("pinned_files"), "{text}");
        assert_eq!(Config::parse(&text), c);
        // Resetting the Search page puts the switch back on and keeps
        // the pins, which were made in Start, not on that page.
        c.search.recent = false;
        c.reset_page("search");
        assert!(c.search.recent);
        assert_eq!(c.search.pinned_files, [r"C:\Docs\a.txt", r"D:\b.pdf"]);
    }
    #[test]
    fn bar_options_default_to_the_old_behaviour_and_round_trip() {
        let c = Config::default();
        assert!(!c.bar.apps_per_screen && !c.bar.floating_panels && c.bar.tray_pins.is_empty());
        let c = Config::parse("[bar]\napps_per_screen = true\nfloating_panels = true\ntray_pins = [\"guid:1\", \"guid:1\", \" \", \"exe:c:\\\\a.exe#7\"]\n");
        assert!(c.bar.apps_per_screen && c.bar.floating_panels);
        assert_eq!(c.bar.tray_pins, ["guid:1", "exe:c:\\a.exe#7"]);
        // A wrong value costs that value only.
        let c = Config::parse("[bar]\napps_per_screen = \"yes\"\nfloating_panels = true\n");
        assert!(!c.bar.apps_per_screen && c.bar.floating_panels);
        let mut c = Config::default();
        c.bar.apps_per_screen = true;
        c.bar.floating_panels = true;
        c.bar.tray_pins = vec!["guid:2".into()];
        let text = toml::to_string_pretty(&c).unwrap();
        assert!(text.contains("apps_per_screen = true") && text.contains("floating_panels = true") && text.contains("tray_pins"), "{text}");
        assert_eq!(Config::parse(&text), c);
        // The pin list is capped where the bar stops showing them.
        let mut c = Config::default();
        c.bar.tray_pins = (0..40).map(|i| format!("guid:{i}")).collect();
        c.repair();
        assert_eq!(c.bar.tray_pins.len(), crate::tray_pins::MAX_PINS);
    }
    #[test]
    fn pins_never_hold_a_profile_group_key() {
        let key = crate::profiles::group_key("ChromeApp", Some(&crate::profiles::Group { browser: "Chrome".into(), dir: "Default".into() }), true);
        let mut c = Config::default();
        c.bar.pins = Some(vec![key.clone(), "ChromeApp".into(), "Notes".into()]);
        c.bar.hidden_apps = vec![key];
        c.repair();
        assert_eq!(c.bar.pins.as_deref(), Some(["ChromeApp".to_string(), "Notes".into()].as_slice()));
        assert_eq!(c.bar.hidden_apps, ["ChromeApp"]);
    }
    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.glass, c.look.tint, c.general.name.as_str(), c.general.size), (Glass::Solid, 0.62, "Ola", Size::Normal));
        for must in [Island::Pill, Island::Apps, Island::Status] {
            assert_eq!(c.bar.order.iter().filter(|i| **i == must).count(), 1);
        }
        assert_eq!(Config::parse("not toml ["), Config::default());
    }
    #[test]
    fn limits_count_down_unless_told_otherwise() {
        let ai = |s: &str| Config::parse(s).ai;
        assert_eq!((ai("").shown(0.25), ai("[ai]\ncount = \"used\"\n").shown(0.25)), (0.75, 0.25));
    }
    #[test]
    fn a_broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("ledge-{}.toml", std::process::id()));
        std::fs::write(&p, "[look\ntint = 0.5").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        let copy = p.with_extension("broken.toml");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        let _ = (std::fs::remove_file(p), std::fs::remove_file(copy));
    }
    #[test]
    fn old_clock_keys_migrate_without_losing_the_choice() {
        // Oldest form: booleans under [general].
        let c = Config::parse("[general]\nclock_24h = false\nshow_date = false\nshow_seconds = true\n");
        assert_eq!((c.general.clock, c.clock.show_date, c.clock.show_seconds), (Clock::H12, false, true));
        // clock_format + world_cities under [home], focus length as `focus`.
        let c = Config::parse("[home]\nclock_format = \"24h\"\nworld_cities = [\"Karachi\", \"Dubai +4\"]\nfocus = 45\n");
        assert_eq!(c.general.clock, Clock::H24);
        assert_eq!(c.clock.world, vec!["Karachi|UTC+05:00".to_string(), "Dubai|UTC+04:00".to_string()]);
        assert_eq!(c.home.focus_minutes, 45);
        // week_start word form.
        assert!(!Config::parse("[general]\nweek_start = \"sunday\"\n").general.week_starts_monday);
        // New keys win over old ones.
        let c = Config::parse("[general]\nclock = \"h12\"\nclock_24h = true\n[clock]\nshow_date = true\n");
        assert_eq!((c.general.clock, c.clock.show_date), (Clock::H12, true));
        // Nothing old: defaults stand.
        let c = Config::parse("");
        assert_eq!((c.general.clock, c.clock.show_date, c.clock.world.len()), (Clock::Auto, true, 2));
    }
    #[test]
    fn the_clock_island_moves_in_next_to_status_and_can_stay_off() {
        use Island::*;
        // On by default, next to the status island.
        let c = Config::default();
        let at = c.bar.order.iter().position(|i| *i == Status).unwrap();
        assert_eq!(c.bar.order[at + 1], Clock);
        assert!(!Clock.fixed(), "the clock can be switched off");
        // An old file, from when the clock shared the status island:
        // the clock moves in beside it and nothing else moves.
        let c = Config::parse("[bar]\norder = [\"cpu\", \"status\", \"pill\", \"apps\"]\n");
        assert_eq!(c.bar.order, [Cpu, Status, Clock, Pill, Apps]);
        assert!(c.clock.island_seen);
        // Status at the end: the clock stands after it, still at the end.
        let c = Config::parse("[bar]\norder = [\"pill\", \"apps\", \"status\"]\n");
        assert_eq!(c.bar.order, [Pill, Apps, Status, Clock]);
        // No status named either: repair puts it first, the clock beside it.
        let c = Config::parse("[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!(c.bar.order.iter().filter(|i| **i == Clock).count(), 1);
        let at = c.bar.order.iter().position(|i| *i == Status).unwrap();
        assert_eq!(c.bar.order[at + 1], Clock);
        // A clock already placed by hand stays where it was put.
        let c = Config::parse("[bar]\norder = [\"clock\", \"status\", \"pill\", \"apps\"]\n");
        assert_eq!(c.bar.order, [Clock, Status, Pill, Apps]);
        // Switched off on purpose in a file written since: it stays off,
        // through being written and read back too.
        let c = Config::parse("[bar]\norder = [\"status\", \"pill\", \"apps\"]\n[clock]\nisland_seen = true\n");
        assert!(!c.bar.order.contains(&Clock));
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        // And the default survives the round trip with the clock on.
        let c = Config::default();
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }
    #[test]
    fn the_date_format_migrates_from_the_old_switch() {
        // The old switch, off, in either home: no date.
        for text in ["[general]\nshow_date = false\n", "[clock]\nshow_date = false\n"] {
            let c = Config::parse(text);
            assert_eq!((c.clock.date_format, c.clock.show_date), (DateFormat::Off, false), "{text}");
        }
        // Each format by name, and the old switch follows it.
        for (text, format, shown) in [("weekday", DateFormat::Weekday, true), ("day-month", DateFormat::DayMonth, true), ("iso", DateFormat::Iso, true), ("off", DateFormat::Off, false)] {
            let c = Config::parse(&format!("[clock]\ndate_format = \"{text}\"\nshow_date = true\n"));
            assert_eq!((c.clock.date_format, c.clock.show_date), (format, shown), "{text}");
        }
        // A format that does not parse costs that value only: the old
        // switch under it still rules.
        let c = Config::parse("[clock]\ndate_format = \"banana\"\nshow_date = false\n");
        assert_eq!(c.clock.date_format, DateFormat::Off);
        // It survives being written and read back.
        let mut c = Config::default();
        c.clock.date_format = DateFormat::Iso;
        c.repair();
        let text = toml::to_string_pretty(&c).unwrap();
        assert!(text.contains("date_format = \"iso\"") && text.contains("island_seen = true"), "{text}");
        assert_eq!(Config::parse(&text), c);
    }
    #[test]
    fn auto_detect_switch_maps_to_the_picker() {
        // On is Notify or Auto, off is Off; the picker keeps its say.
        assert!(UpdateMode::Notify.auto_detect() && UpdateMode::Auto.auto_detect() && !UpdateMode::Off.auto_detect());
        assert_eq!(UpdateMode::Notify.toggled_auto_detect(), UpdateMode::Off);
        assert_eq!(UpdateMode::Auto.toggled_auto_detect(), UpdateMode::Off);
        // Back on lands on Notify, never straight on Auto.
        assert_eq!(UpdateMode::Off.toggled_auto_detect(), UpdateMode::Notify);
        // Setting the switch to where it already stands changes nothing,
        // so Auto survives a redundant "on".
        assert_eq!(UpdateMode::Auto.with_auto_detect(true), UpdateMode::Auto);
        assert_eq!(UpdateMode::Notify.with_auto_detect(true), UpdateMode::Notify);
        assert_eq!(UpdateMode::Off.with_auto_detect(false), UpdateMode::Off);
    }
    #[test]
    fn old_updates_switch_migrates_without_losing_the_choice() {
        // Only the old switch, off: stays off, and the file agrees with itself.
        let c = Config::parse("[general]\nupdates = false\n");
        assert_eq!((c.general.update_mode, c.general.updates), (UpdateMode::Off, false));
        // Only the old switch, on, or nothing at all: the Notify default.
        assert_eq!(Config::parse("[general]\nupdates = true\n").general.update_mode, UpdateMode::Notify);
        assert_eq!(Config::parse("").general.update_mode, UpdateMode::Notify);
        // A named mode wins over the old switch, and repair re-syncs it.
        let c = Config::parse("[general]\nupdates = false\nupdate_mode = \"Auto\"\n");
        assert_eq!((c.general.update_mode, c.general.updates), (UpdateMode::Auto, true));
        let c = Config::parse("[general]\nupdates = true\nupdate_mode = \"Off\"\n");
        assert_eq!((c.general.update_mode, c.general.updates), (UpdateMode::Off, false));
        // A mode that does not parse counts as unnamed: the old switch rules.
        let c = Config::parse("[general]\nupdates = false\nupdate_mode = \"Sometimes\"\n");
        assert_eq!(c.general.update_mode, UpdateMode::Off);
        // Every mode survives being written and read back.
        for mode in [UpdateMode::Notify, UpdateMode::Auto, UpdateMode::Off] {
            let mut c = Config::default();
            c.general.update_mode = mode;
            c.repair();
            assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()).general.update_mode, mode);
        }
    }
    #[test]
    fn bar_icon_middle_click_disk_and_windows_accent() {
        // The defaults are the old behaviour: 26 icons in 42 slots, a
        // middle click opens a new window, the disk says what is free,
        // and the accent follows the wallpaper.
        let c = Config::default();
        assert_eq!((c.bar.icon_size, c.bar.icon_px(), c.bar.slot_px()), (26, 26.0, 42.0));
        assert!(!c.bar.middle_click_closes && c.bar.disk_show == DiskShow::Free && c.look.accent.is_empty());
        assert_eq!(middle_click(false), MiddleClick::NewWindow);
        assert_eq!(middle_click(true), MiddleClick::CloseApp);
        // The size is held to 16-32, and the slot follows it.
        for (text, size, slot) in [("0", 16, 32.0), ("16", 16, 32.0), ("24", 24, 40.0), ("32", 32, 48.0), ("99", 32, 48.0)] {
            let c = Config::parse(&format!("[bar]\nicon_size = {text}\n"));
            assert_eq!((c.bar.icon_size, c.bar.slot_px()), (size, slot), "{text}");
        }
        // A wrong value costs that value only.
        let c = Config::parse("[bar]\nicon_size = \"big\"\ndisk_show = \"loud\"\nmiddle_click_closes = true\n");
        assert_eq!((c.bar.icon_size, c.bar.disk_show, c.bar.middle_click_closes), (26, DiskShow::Free, true));
        let c = Config::parse("[bar]\nicon_size = 20\ndisk_show = \"busy\"\n[look]\naccent = \"Windows\"\n");
        assert_eq!((c.bar.icon_size, c.bar.disk_show, c.look.accent.as_str()), (20, DiskShow::Busy, WINDOWS_ACCENT));
        // Busy is the time the disk is not idle, held inside 0-1.
        assert_eq!((busy_fraction(100.0), busy_fraction(75.0), busy_fraction(0.0)), (0.0, 0.25, 1.0));
        assert_eq!((busy_fraction(140.0), busy_fraction(-5.0), busy_fraction(f64::NAN)), (0.0, 1.0, 0.0));
        // The Windows DWORD is alpha, blue, green, red.
        assert_eq!(windows_accent(0xffd47800).hex(), "#0078d4");
        assert_eq!(windows_accent(0x00112233).hex(), "#332211");
        // The accent setting resolves each of its three forms, and a
        // Windows that does not say leaves the wallpaper in charge.
        let (win, wall) = (windows_accent(0xffd47800), Color::parse("#7aa2f7").unwrap());
        assert_eq!(resolve_accent("", Some(win), wall), wall);
        assert_eq!(resolve_accent(WINDOWS_ACCENT, Some(win), wall), win);
        assert_eq!(resolve_accent(WINDOWS_ACCENT, None, wall), wall);
        assert_eq!(resolve_accent("#f472b6", Some(win), wall).hex(), "#f472b6");
        assert_eq!(resolve_accent("red", Some(win), wall), wall);
        // It all survives being written and read back.
        let mut c = Config::default();
        c.bar.icon_size = 32;
        c.bar.middle_click_closes = true;
        c.bar.disk_show = DiskShow::Busy;
        c.look.accent = WINDOWS_ACCENT.into();
        let text = toml::to_string_pretty(&c).unwrap();
        assert!(text.contains("icon_size = 32") && text.contains("middle_click_closes = true") && text.contains("disk_show = \"busy\"") && text.contains("accent = \"windows\""), "{text}");
        assert_eq!(Config::parse(&text), c);
    }

    #[test]
    fn seasons_default_to_normal_and_round_trip() {
        use crate::seasons::{Hemisphere, Intensity, Mode, Where};
        // An old file with no [seasons] section: Normal, as before.
        let c = Config::parse("[general]\nname = \"Ola\"\n");
        assert_eq!((c.seasons.mode, c.seasons.hemisphere), (Mode::Normal, Hemisphere::North));
        assert_eq!(Config::default().seasons, SeasonsCfg::default());
        // A named season and its switches read as written.
        let c = Config::parse("[seasons]\nmode = \"auto\"\nhemisphere = \"south\"\nintensity = \"light\"\nwhere = \"desktop\"\nsnowman = false\n");
        assert_eq!((c.seasons.mode, c.seasons.hemisphere, c.seasons.intensity, c.seasons.place, c.seasons.snowman), (Mode::Auto, Hemisphere::South, Intensity::Light, Where::Desktop, false));
        // A wrong value costs that value only.
        let c = Config::parse("[seasons]\nmode = \"monsoon\"\nintensity = \"heavy\"\n[general]\nname = \"Ola\"\n");
        assert_eq!((c.seasons.mode, c.seasons.intensity, c.general.name.as_str()), (Mode::Normal, Intensity::Heavy, "Ola"));
        // Written and read back under [seasons].
        let mut c = Config::default();
        c.seasons.mode = Mode::Winter;
        c.seasons.place = Where::Desktop;
        let text = toml::to_string_pretty(&c).unwrap();
        assert!(text.contains("[seasons]") && text.contains("mode = \"winter\"") && text.contains("where = \"desktop\""), "{text}");
        assert_eq!(Config::parse(&text), c);
        // Resetting the Seasons page touches only that page.
        c.look.tint = 0.9;
        c.reset_page("seasons");
        assert_eq!(c.seasons, SeasonsCfg::default());
        assert_eq!(c.look.tint, 0.9);
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, "", 2));
    }
}
