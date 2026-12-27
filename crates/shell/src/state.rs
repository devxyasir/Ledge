//! Everything the interface can show, and everything it can ask for.
use ledge_compose::Bitmap;
use ledge_core::agents::Agent;
use ledge_core::color::{Color, Palette};
use ledge_core::config::{Config, Island};
use ledge_core::date::Date;
use ledge_core::edit::TextBox;
use ledge_core::feeds::{Town, Weather};
use ledge_core::ics::Event;
use ledge_core::release::{CheckState, Release, UpdateStatus, Version};
use ledge_core::stash::{Sort, Stash};
use ledge_core::store::{OwnEvent, ScreenTime, Todo};
use ledge_core::tasks::Task;
use ledge_core::usage::{AgentStat, Plan};
use ledge_platform as os;
use ledge_platform::image::Pixels;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Something that can be shown in a piece of glass.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Island(Island),
    Home,
    /// The clock island opened: month, events, timer, stopwatch, world clock.
    Calendar,
    Start,
    Code,
    /// What was copied, to choose from.
    Clips,
    /// The screenshot that was just taken.
    Shot,
    /// A new version, and what is new in it.
    Update,
    Switcher,
    Quick(Quick),
    Widget(Island),
    Weather,
    /// The season card: pick a season, or let the weather and date.
    Seasons,
    /// The game hub and the game open in it.
    Games,
    /// The windows of one app.
    Windows(String),
    /// One of them, taken from there by the pointer.
    Carried(isize),
    Menu(Menu),
    /// The assistant: chat, voice and approvals.
    Agent,
    Tip(String),
    Settings(Page),
    Welcome(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quick {
    Main,
    Wifi,
    Bluetooth,
    Sound,
    Power,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    App(String),
    StartApp(String),
    /// Asks first: many uninstallers do not.
    Uninstall(String),
    File(String),
    Bar,
    /// The clock island's own menu.
    Clock,
    Power,
    Stash(u64),
    /// A program that may have nothing but its icon in the notification area.
    Tray(u32),
    /// A Wi-Fi network, by SSID.
    Wifi(String),
    Bluetooth(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    General,
    Look,
    Bar,
    Seasons,
    Home,
    Windows,
    Search,
    Alerts,
    Keys,
    Agents,
    Ai,
    Feeds,
    Privacy,
    About,
}
impl Page {
    pub const ALL: [Page; 14] =
        [Page::Look, Page::Bar, Page::Seasons, Page::Home, Page::Windows, Page::Search, Page::Keys, Page::Agents, Page::Ai, Page::Feeds, Page::Alerts, Page::General, Page::Privacy, Page::About];
    /// The key the settings search catalogue and `Config::reset_page`
    /// know this page by.
    pub fn key(self) -> &'static str {
        match self {
            Page::General => "general",
            Page::Look => "look",
            Page::Bar => "bar",
            Page::Seasons => "seasons",
            Page::Home => "home",
            Page::Windows => "windows",
            Page::Search => "search",
            Page::Alerts => "alerts",
            Page::Keys => "keys",
            Page::Agents => "agents",
            Page::Ai => "ai",
            Page::Feeds => "feeds",
            Page::Privacy => "privacy",
            Page::About => "about",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Stash,
    Todo,
    Notes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Search,
    Todo,
    Agenda,
    Timer,
    WifiPassword,
    Town,
    Github,
    Calendar,
    /// A file or address with limits.
    Limits,
    Name,
    Font,
    Filter,
    /// The search in what was copied.
    Clips,
    /// A message to the assistant.
    Agent,
    AgentUrl,
    AgentModel,
    AgentKey,
    AgentWake,
    AgentStt,
    AgentTts,
    AgentFolders,
    /// The search box at the top of Settings.
    SettingsSearch,
    /// World clock cities, comma separated.
    World,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Slide {
    Volume,
    Brightness(isize),
    App(String),
    Seek,
    Tint,
    IconSize,
    HoverDelay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

/// A change to the settings.
pub type Change = Rc<dyn Fn(&mut Config)>;

/// What happens when something is clicked.
#[derive(Clone)]
pub enum Act {
    None,
    Open(What),
    Toggle(What),
    Close,
    App(String),
    Windows(String),
    Launch(String),
    Admin(String),
    NewWindow(String),
    Pin(String),
    Unpin(String),
    StartPin(String, bool),
    Uninstall(String),
    HideApp(String),
    ChooseIcon(String),
    ResetIcon(String),
    CloseApp(String),
    EndTask(String),
    EndProcess(u32),
    Window(isize),
    CloseWindow(isize),
    /// Put every window away to show the desktop, or bring back what was put away.
    ShowDesktop,
    ClearRecent,
    /// Pin or unpin a recent file in Start, by path.
    PinRecent(String),
    /// Open a recently closed app again (the app, not its old state).
    ReopenClosed(String),
    /// Open a folder, when it really is one: an agent project's
    /// folder comes from an event file, so it is checked first.
    OpenFolder(String),
    AgentSend,
    /// The mic button: push-to-talk record, or the listening switch.
    AgentMic,
    /// Preview the chosen voice, or one named Windows voice when given.
    VoicePreview(Option<String>),
    /// Record a short sample and show what speech-to-text makes of it.
    VoiceTestStart,
    VoiceTestCancel,
    /// Open the install consent row for one setup item.
    SetupAsk(ledge_core::setup::Item),
    /// Repair an installed setup item, through the same consent row.
    SetupRepair(ledge_core::setup::Item),
    SetupBack,
    /// Consent given: run the exact install the row showed.
    SetupStart(ledge_core::setup::Item),
    SetupCancel,
    /// Point the voice fields at an installed item, no download.
    SetupUse(ledge_core::setup::Item),
    SetupCheck,
    SetupOpenLog,
    SettingsSearchClear,
    AgentApprove(bool),
    /// A quick-action suggestion chip: sends this exact prompt.
    AgentQuick(String),
    /// Re-read agent detection and usage from local files now.
    LimitsRefresh,
    AgentClear,
    /// The screen agent's kill switch: stop the task now.
    AgentStop,
    AgentKeyDelete,
    Media(os::media::Cmd),
    Timer(i64),
    Focus,
    TimerPause,
    TimerStop,
    StopwatchToggle,
    StopwatchLap,
    StopwatchReset,
    Tab(Tab),
    /// Copy it and put it where the user was writing.
    Paste(u64),
    StashCopy(u64),
    StashPin(u64),
    StashDelete(u64),
    StashClear,
    Sort(Sort),
    /// Draw on a picture.
    Edit(String),
    TodoDone(usize),
    TodoDelete(usize),
    NoteOpen(u32),
    /// Show a thread of T3 Code.
    Agent(String),
    NoteDismiss(u32),
    NotesClear,
    CopyCode,
    Day(Date),
    Month,
    EventDelete(usize),
    Field(Field),
    Submit(Field),
    Slide(Slide),
    /// A scrollbar arrow: one step in this direction, -1 or 1, on the
    /// surface the action started on.
    ScrollStep(i8),
    Result(usize),
    Session(Session),
    Wifi(bool),
    Bluetooth(bool),
    /// Expand or collapse a network's detail.
    WifiOpen(String),
    /// Connect the expanded network, using the typed password if needed.
    WifiConnect(String),
    WifiAuto(bool),
    WifiShowPassword,
    WifiProperties(String),
    WifiForget(String),
    WifiRefresh,
    BtOpen(String),
    BtPair(String),
    BtConnect(String),
    BtRemove(String),
    Airplane,
    Hotspot,
    Disconnect,
    Output(String),
    Mute,
    MuteApp(String, bool),
    Mode(os::power::Mode),
    Plan(u128),
    Tray(usize),
    TrayMenu(usize),
    /// Pin or unpin this background icon on the bar.
    TrayPin(usize),
    /// Quick settings: choosing which background icons to pin, or not.
    TrayPinMode,
    Wallpaper(String),
    ScreenDay(i64),
    Url(String),
    Reveal(String),
    Copy(String),
    Town(Town),
    Set(Change),
    /// Jump from the settings search to a page and highlight its row.
    SettingsJump(Page, &'static str),
    /// Put one settings page back to its defaults.
    SettingsReset(Page),
    /// Back to the settings as they were when this page was opened.
    SettingsUndo,
    Autostart(bool),
    ClaudeSetup,
    /// Show what connecting/disconnecting a coding agent would change.
    HookPreview(&'static str, bool),
    /// Apply the change the preview showed.
    HookApply(&'static str, bool),
    HookCancel,
    /// 9Router's toggle. On: look for it, show install options when it is
    /// missing, the consent checklist the first time, then start it on
    /// 127.0.0.1 and list its models. Off: stop the server Ledge started
    /// and put back the previous OpenCode/assistant config.
    RouterToggle,
    /// Look again while on (after installing or updating it by hand).
    RouterCheck,
    /// Flip one consent confirmation: 0 password, 1 loopback, 2 tunnel.
    RouterConfirm(u8),
    /// Agree to the checklist: start the server and fetch the models.
    RouterConsent,
    /// Try starting/fetching again after a failure.
    RouterRetry,
    /// Copy the install command. Copy only: Ledge never installs it.
    RouterCopyInstall,
    RouterModel(String),
    RouterApplyOpenCode,
    RouterRestoreOpenCode,
    RouterApplyAssistant,
    RouterRestoreAssistant,
    /// Ask for a new version now.
    LookForUpdate,
    Update,
    ColorPicker,
    /// Anything inside the game hub.
    Game(GameAct),
    Quit,
    RestartExplorer,
}

/// What can be asked for inside the game hub.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameAct {
    /// Open Tic Tac Toe from the hub.
    TicTacToe,
    /// Open Sudoku from the hub.
    Sudoku,
    SudokuCell(usize),
    SudokuDigit(u8),
    SudokuNotes,
    SudokuErase,
    SudokuUndo,
    SudokuHint,
    SudokuNew(ledge_games::SudokuDifficulty),
    /// Open Runner from the hub.
    Runner,
    /// Jump, or start the run.
    RunnerJump,
    /// Open Bubble Shooter level select from the hub.
    Bubble,
    /// Start (or replay) a Bubble Shooter level, 1-based.
    BubbleLevel(u32),
    /// Continue the saved Bubble Shooter level.
    BubbleContinue,
    /// Fire the loaded bubble at the current aim.
    BubbleShoot,
    /// Swap loaded and next bubble.
    BubbleSwap,
    /// Aim step from the keyboard, milliradians.
    BubbleAim(i32),
    /// Back to Bubble Shooter level select.
    BubbleLevels,
    /// Back to the hub.
    Hub,
    /// How to play, for the open game or the hub.
    Help,
    Cell(usize),
    NewRound,
    Restart,
    Pause,
    Resume,
    Sound,
    Unlimited,
    /// Lite quality on/off.
    Lite,
    Mode(ledge_games::Mode),
    Difficulty(ledge_games::Difficulty),
    Fullscreen,
}

/// Which page of the game hub is showing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GameScreen {
    #[default]
    Hub,
    TicTacToe,
    Sudoku,
    Runner,
    /// Bubble Shooter level select.
    Bubble,
    /// A Bubble Shooter level in play.
    BubblePlay,
    Help,
}

/// The game hub's own state. The save is read when the hub first
/// opens and written back on every change; nothing here runs while
/// the hub is closed.
pub struct GamesUi {
    pub screen: GameScreen,
    pub paused: bool,
    pub fullscreen: bool,
    /// Where the window was dragged to, from the middle of the screen.
    pub offset: (f32, f32),
    /// Window size the user dragged it to, in interface units.
    pub win_size: (f32, f32),
    pub save: ledge_games::Save,
    pub loaded: bool,
    pub round: ledge_games::Round,
    /// Session score: X rounds, draws, O rounds.
    pub score: (u32, u32, u32),
    /// When the last mark landed, for its pop and the win particles.
    pub landed: Option<std::time::Instant>,
    /// The computer is about to move.
    pub thinking: bool,
    /// The Sudoku game, made when first opened.
    pub sudoku: Option<ledge_games::SudokuGame>,
    pub sudoku_selected: usize,
    /// Last mistake or hint cell, for its shake or glow: cell, when,
    /// and whether it was a mistake.
    pub sudoku_flash: Option<(usize, std::time::Instant, bool)>,
    /// When the Sudoku timer last counted, so pauses never count.
    pub sudoku_clock: Option<std::time::Instant>,
    pub sudoku_seed: u64,
    /// The Runner run; rules in ledge-games.
    pub runner: ledge_games::RunnerGame,
    /// When the last Runner frame stepped, for real elapsed time.
    pub runner_clock: Option<std::time::Instant>,
    pub runner_seed: u64,
    /// The last run beat the best score.
    pub runner_new_best: bool,
    /// The Bubble Shooter level, made when first opened.
    pub bubble: Option<ledge_games::BubbleGame>,
    /// Aim in radians from straight up; mouse and keys move it.
    pub bubble_aim: f32,
    /// When the last Bubble frame stepped, for real elapsed time.
    pub bubble_clock: Option<std::time::Instant>,
    pub bubble_seed: u64,
    /// Pop shards and falling bubbles, in board units.
    pub bubble_fx: Vec<BubbleFx>,
}

/// One Bubble Shooter effect: a shatter shard or a falling bubble.
/// Painted from its age, so no per-frame state needs storing.
#[derive(Clone, Copy, Debug)]
pub struct BubbleFx {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub colour: u8,
    /// True: a whole bubble falling. False: a pop shard.
    pub falling: bool,
    pub born: std::time::Instant,
}
impl Default for GamesUi {
    fn default() -> Self {
        GamesUi {
            screen: GameScreen::Hub,
            paused: false,
            fullscreen: false,
            offset: (0.0, 0.0),
            win_size: (880.0, 660.0),
            save: ledge_games::Save::default(),
            loaded: false,
            round: ledge_games::Round::default(),
            score: (0, 0, 0),
            landed: None,
            thinking: false,
            sudoku: None,
            sudoku_selected: 40,
            sudoku_flash: None,
            sudoku_clock: None,
            sudoku_seed: 0,
            runner: ledge_games::RunnerGame::default(),
            runner_clock: None,
            runner_seed: 0,
            runner_new_best: false,
            bubble: None,
            bubble_aim: 0.0,
            bubble_clock: None,
            bubble_seed: 0,
            bubble_fx: Vec::new(),
        }
    }
}

/// Something that can be dragged into another program: a thing from
/// the stash, or a recent file card from Start.
#[derive(Clone, Debug, PartialEq)]
pub enum Take {
    Stash(u64),
    File(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum IconRef {
    Glyph(char),
    App(String),
    File(String),
}

#[derive(Clone)]
pub struct Hit {
    pub title: String,
    pub sub: String,
    pub icon: IconRef,
    pub act: Act,
    pub kind: &'static str,
    /// Further things to do: glyph, name, action.
    pub more: Vec<(char, &'static str, Act)>,
    pub score: i32,
    /// The browser profile this result belongs to, when known honestly:
    /// a window's own profile, or an app's only profile. Shown as a chip.
    pub profile: Option<os::browsers::WindowProfile>,
}

#[derive(Clone, Debug, Default)]
pub struct Stopwatch {
    pub started: Option<Instant>,
    pub banked: Duration,
    pub laps: Vec<Duration>,
}
impl Stopwatch {
    pub fn elapsed(&self) -> Duration {
        self.banked + self.started.map_or(Duration::ZERO, |t| t.elapsed())
    }
    pub fn running(&self) -> bool {
        self.started.is_some()
    }
}

pub struct Timer {
    pub total: i64,
    pub ends: Instant,
    pub paused: Option<Duration>,
    pub focus: bool,
}
impl Timer {
    pub fn left(&self) -> Duration {
        self.paused.unwrap_or_else(|| self.ends.saturating_duration_since(Instant::now()))
    }
}

/// Something the pill says for a few seconds.
#[derive(Clone, Debug)]
pub struct Toast {
    pub note: os::notify::Note,
    pub until: Instant,
    /// Where a click leads.
    pub to: To,
}
#[derive(Clone, Debug, PartialEq)]
pub enum To {
    /// Whoever sent it.
    Sender,
    /// A thread of T3 Code.
    Thread(String),
    Update,
}

/// What is known about new versions.
#[derive(Clone, Debug, Default)]
pub struct Update {
    /// The newest one, which may be the one that is running.
    pub release: Option<Release>,
    /// The install side of it. Looking for a version is `check`, not a stage:
    /// a check can fail while a version found earlier waits to be installed.
    pub stage: Stage,
    /// The last check: running, up to date, found, or failed, and when it
    /// finished. This is what Settings > About shows.
    pub check: CheckState,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Rest,
    Fetching(f32),
    /// In place; this copy is about to end.
    Ready,
    /// The install did not work; this version keeps running.
    Failed(String),
}
impl Update {
    /// A version newer than this one.
    pub fn newer(&self) -> Option<&Release> {
        self.release.as_ref().filter(|r| r.version > Version::own())
    }
    /// An install is running.
    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Fetching(_) | Stage::Ready)
    }
    /// A check is running, asked for or by the clock.
    pub fn checking(&self) -> bool {
        self.check.checking()
    }
    /// "Install update" may run now.
    pub fn can_install(&self) -> bool {
        self.check.can_install(self.newer().is_some(), self.busy())
    }
    /// The one status line Settings shows.
    pub fn status(&self) -> UpdateStatus {
        let failed = match &self.stage {
            Stage::Failed(e) => Some(e.as_str()),
            _ => None,
        };
        self.check.status(self.newer().map(|r| r.version), self.busy(), failed)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub digits: String,
    pub from: String,
    pub copied: bool,
    pub until: Instant,
}

/// A screenshot the pill has on offer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub id: u64,
    pub until: Instant,
    /// Its picture is still on the way there.
    pub away: bool,
}

/// What the pill is showing while closed; the first that applies.
#[derive(Clone, Debug, PartialEq)]
pub enum Pill {
    /// Agents that wait or work, when there is nothing else to tell.
    Agents,
    Volume,
    Toast,
    Shot,
    Code,
    Timer,
    Media,
    Next(usize),
    Idle,
}

/// A preview card held by the pointer inside its panel.
#[derive(Clone, Debug)]
pub struct PreviewDrag {
    pub group: String,
    pub hwnd: isize,
    /// The order as it stands if the card is let go now.
    pub order: Vec<isize>,
    /// The card's left and top edges in panel coordinates, following
    /// the pointer, so it can be dragged to another row as well as
    /// sideways.
    pub x: f32,
    pub y: f32,
}

pub struct State {
    pub cfg: Config,
    pub look: os::util::SystemLook,
    pub pal: Palette,
    /// Taken from the wallpaper.
    pub accent: Color,
    /// Local time in seconds.
    pub now: i64,
    pub user: String,

    pub apps: Vec<os::apps::App>,
    pub wins: Vec<os::wins::Win>,
    /// Window → app id.
    pub owner: HashMap<isize, String>,
    pub names: HashMap<String, String>,
    pub active: isize,
    pub attention: HashSet<isize>,
    pub tasks: Vec<Task>,
    pub order: Vec<String>,
    /// The order preview cards were dragged into, per app or profile
    /// group id, remembered while those windows live. Dead windows are
    /// pruned and new ones append (see `preview_windows`).
    pub preview_order: HashMap<String, Vec<isize>>,
    /// A preview card being dragged to a new place in its panel: the
    /// order it would land in, and where its left edge stands in the
    /// panel while it follows the pointer. Nothing is remembered
    /// until it is let go.
    pub preview_drag: Option<PreviewDrag>,
    pub taskbar_pins: Vec<String>,
    /// The same pins as Windows keeps them.
    pub shortcuts: Vec<ledge_core::tasks::Shortcut>,
    pub icons: RefCell<HashMap<String, Option<Rc<Bitmap>>>>,
    pub wanted: RefCell<HashSet<String>>,

    pub track: Option<os::media::Track>,
    /// Every player there is, the followed one (`track`) among them.
    pub players: Vec<os::media::Track>,
    pub cover: Option<(Arc<Pixels>, Rc<Bitmap>, Option<Color>)>,
    pub levels: [f32; os::audio::BANDS],
    pub sound: os::audio::Sound,
    pub net: os::net::Net,
    pub battery: Option<os::power::Battery>,
    pub screens: Vec<os::power::Screen>,
    pub mode: Option<os::power::Mode>,
    pub plans: Vec<os::power::Plan>,
    pub in_use: os::privacy::InUse,

    pub stats: os::stats::Stats,
    pub cpu: VecDeque<f32>,
    pub traffic: VecDeque<(f32, f32)>,
    pub top: Vec<os::stats::Process>,

    pub notes: Vec<os::notify::Note>,
    pub notes_denied: bool,
    pub toast: Option<Toast>,
    /// The threads of T3 Code, once they are known.
    pub agents: Option<Vec<Agent>>,
    pub code: Option<Code>,
    pub shot: Option<Shot>,
    pub volume_until: Option<Instant>,
    pub tray: Vec<os::tray::Icon>,
    /// Quick settings is choosing background icons to pin to the bar:
    /// a click pins or unpins instead of telling the program.
    pub tray_pin_mode: bool,

    pub weather: Option<Weather>,
    /// The season `Auto` (or the hand) settled on, and why; `None`
    /// is Normal. Kept current by the app, read by the card, the
    /// settings page and the bar's own decoration.
    pub season: Option<ledge_core::seasons::Season>,
    pub season_reason: ledge_core::seasons::Reason,
    /// Screens the season is actually standing on right now: not
    /// paused there, so the bar islands there wear their decoration.
    pub season_on: Vec<isize>,
    /// Particles on one screen, the pool cap, the estimated bytes
    /// and how many screens: what Settings and the log report.
    pub season_counts: (usize, usize, usize, usize),
    /// How settled the season's piles and caps are, 0..1, set by
    /// the app from how long the season has stood.
    pub season_growth: f32,
    /// Snow the cursor has cut from island caps, per screen and
    /// island: the field the cap drawing reads its gaps from.
    pub cap_snow: Vec<(isize, u8, ledge_core::seasons::SnowField)>,
    pub towns: Vec<Town>,
    pub events: Vec<Event>,
    pub own: Vec<OwnEvent>,
    pub todos: Vec<Todo>,
    pub stash: Stash,
    pub screen: ScreenTime,
    pub accounts: Vec<Plan>,
    /// Claude Code / Codex / OpenCode on this PC, from their own files.
    pub agent_stats: Vec<AgentStat>,
    pub found: crate::jobs::Found,
    pub github: Vec<(Date, u8, u32)>,
    pub update: Update,
    pub wallpaper: Option<Rc<Bitmap>>,
    pub wallpapers: Vec<String>,
    pub recent: Vec<(String, String, i64)>,
    /// Apps whose last window closed a moment ago: app id and when, in
    /// local seconds, newest first. Memory only, never saved.
    pub closed_apps: Vec<(String, i64)>,
    pub timer: Option<Timer>,
    pub stopwatch: Stopwatch,

    // The interface itself.
    pub tab: Tab,
    pub day: Date,
    pub month: bool,
    pub drafts: BTreeMap<Field, TextBox>,
    pub field: Option<Field>,
    pub results: Vec<Hit>,
    /// What the list of copied things shows, and which part of them.
    pub clips: Vec<u64>,
    pub sort: Sort,
    /// Which of them, in search, in that list and in the switcher.
    pub selected: usize,
    pub screen_day: i64,
    /// The network whose detail is expanded in the Wi-Fi panel.
    pub wifi_ask: Option<String>,
    pub wifi_auto: bool,
    pub wifi_show_password: bool,
    pub wifi_properties: bool,
    pub wifi_error: Option<String>,
    pub bt_open: Option<String>,
    pub airplane: bool,
    pub switch: Vec<isize>,
    pub monitor: isize,
    /// How each coding agent stands here: not found, found, connected, or
    /// pointing at an old Ledge and needing repair (design 5.1).
    pub claude_detect: ledge_core::hooks::Detect,
    /// Codex, read-only: found, and whether a hook already calls Ledge.
    pub codex_detect: ledge_core::hooks::Detect,
    pub opencode_detect: ledge_core::hooks::Detect,
    /// OpenCode's path and version from read-only detection (files only,
    /// never executed); `None` is not detected.
    pub opencode_info: Option<ledge_core::router::OpenCodeInfo>,
    pub antigravity_detect: ledge_core::hooks::Detect,
    /// When agent detection/usage was last read (unix seconds, 0 never),
    /// and per-agent detail from that reading: version and where found.
    /// Only real local data; missing stays missing.
    pub limits_checked: i64,
    pub agent_detail: std::collections::BTreeMap<&'static str, String>,
    /// (tool id, connecting, diff text) waiting for the user's second click.
    pub hook_preview: Option<(&'static str, bool, String)>,
    pub autostart: bool,
    /// The assistant conversation: (from the user, text). Memory only.
    pub chat: Vec<(bool, String)>,
    pub agent_busy: bool,
    /// A tool call waiting for the user's yes.
    pub agent_pending: Option<ledge_core::agent::ToolCall>,
    /// What the assistant is doing, in plain words.
    pub agent_status: String,
    /// Presence: ready, listening, thinking, working, waiting, done.
    pub agent_presence: ledge_core::presence::Presence,
    /// Typing reveal of the newest reply: chat index and when it began.
    /// The full text is already in chat; only the showing streams.
    pub agent_reveal: Option<(usize, Instant)>,
    /// The screen agent's current (or last) task and its narrated plan.
    pub screen_run: Option<ledge_core::screen::ScreenRun>,
    /// Which screen task answers belong to; stopping bumps it, so a
    /// late answer from a stopped task is dropped.
    pub screen_gen: u64,
    pub agent_key_saved: bool,
    pub router: RouterUi,
    /// Last voice preview result in Settings, and whether one is speaking.
    pub voice_preview: String,
    pub voice_preview_busy: bool,
    /// The speech-to-text test in Settings.
    pub voice_test: ledge_core::agent::VoiceTest,
    /// Install state per setup item, the open consent row, the one
    /// running install, and the last install log lines.
    pub setup: std::collections::BTreeMap<ledge_core::setup::Item, ledge_core::setup::Phase>,
    pub setup_consent: Option<(ledge_core::setup::Item, bool)>,
    pub setup_running: Option<ledge_core::setup::Item>,
    pub setup_log: Vec<String>,
    /// The settings as they were when the open settings page was
    /// opened, for its Undo. One level: the page you are on.
    pub settings_snapshot: Option<(Page, Config)>,
    /// Settings is the open panel, so a reopen after a restart of the
    /// surfaces does not take a fresh snapshot over the old one.
    pub settings_open: bool,
    /// The settings row a search jump landed on, by its English
    /// label, highlighted until another page is chosen by hand.
    pub settings_highlight: Option<&'static str>,
    pub games: GamesUi,
}

/// The 9Router toggle, in memory only. Nothing runs until the user turns
/// it on: check, install options when missing, the three consent points
/// the first time, then start on 127.0.0.1 and list the models. Off
/// stops only the server Ledge started (`server_pid`) and restores the
/// previous config. `opencode_model` mirrors the file itself, so the
/// applied status and its Restore show even while the toggle is off.
#[derive(Clone, Debug)]
pub struct RouterUi {
    pub on: bool,
    pub phase: ledge_core::router::Phase,
    pub checked: bool,
    pub busy: bool,
    pub found: Option<ledge_platform::router::Found>,
    pub consent: ledge_core::router::Consent,
    /// Agreed earlier this session: turning on again starts straight away.
    pub consented: bool,
    /// The server process Ledge started, by pid. `None` while off, and
    /// `None` when the answering server is the user's own.
    pub server_pid: Option<u32>,
    /// A server is answering on 127.0.0.1:20128 (ours or the user's).
    pub server_running: bool,
    /// The install command was just copied, for the button's label.
    pub copied_install: bool,
    pub models: Vec<String>,
    pub chosen: Option<String>,
    pub error: String,
    /// The OpenCode diff preview for the chosen model, or why it is refused.
    pub opencode_preview: Result<String, String>,
    pub opencode_model: Option<String>,
}
impl Default for RouterUi {
    fn default() -> Self {
        RouterUi {
            on: false,
            phase: Default::default(),
            checked: false,
            busy: false,
            found: None,
            consent: Default::default(),
            consented: false,
            server_pid: None,
            server_running: false,
            copied_install: false,
            models: vec![],
            chosen: None,
            error: String::new(),
            opencode_preview: Ok(String::new()),
            opencode_model: None,
        }
    }
}

impl State {
    pub fn new(cfg: Config, look: os::util::SystemLook) -> State {
        let accent = ledge_core::color::rgb(0x7aa2f7);
        let now = os::util::local_now();
        State {
            pal: Palette::new(true, accent, cfg.look.tint),
            cfg,
            look,
            accent,
            now,
            user: String::new(),
            apps: vec![],
            wins: vec![],
            owner: Default::default(),
            names: Default::default(),
            active: 0,
            attention: Default::default(),
            agents: None,
            tasks: vec![],
            order: vec![],
            preview_order: Default::default(),
            preview_drag: None,
            taskbar_pins: vec![],
            shortcuts: vec![],
            icons: Default::default(),
            wanted: Default::default(),
            track: None,
            players: vec![],
            cover: None,
            levels: Default::default(),
            sound: Default::default(),
            net: Default::default(),
            battery: None,
            screens: vec![],
            mode: None,
            plans: vec![],
            in_use: Default::default(),
            stats: Default::default(),
            cpu: Default::default(),
            traffic: Default::default(),
            top: vec![],
            notes: vec![],
            notes_denied: false,
            toast: None,
            code: None,
            shot: None,
            volume_until: None,
            tray: vec![],
            tray_pin_mode: false,
            weather: None,
            season: None,
            season_reason: ledge_core::seasons::Reason::Manual,
            season_on: vec![],
            season_counts: (0, ledge_core::seasons::POOL_CAP, 0, 0),
            season_growth: 0.55,
            cap_snow: vec![],
            towns: vec![],
            events: vec![],
            own: vec![],
            todos: vec![],
            stash: Default::default(),
            screen: Default::default(),
            accounts: vec![],
            agent_stats: vec![],
            found: Default::default(),
            github: vec![],
            update: Update::default(),
            wallpaper: None,
            wallpapers: vec![],
            recent: vec![],
            closed_apps: vec![],
            timer: None,
            stopwatch: Stopwatch::default(),
            tab: Tab::Stash,
            day: Date::of(now),
            month: false,
            drafts: Default::default(),
            field: None,
            results: vec![],
            clips: vec![],
            sort: Sort::All,
            selected: 0,
            screen_day: 0,
            wifi_ask: None,
            wifi_auto: true,
            wifi_show_password: false,
            wifi_properties: false,
            wifi_error: None,
            bt_open: None,
            airplane: false,
            switch: vec![],
            monitor: 0,
            claude_detect: Default::default(),
            codex_detect: Default::default(),
            opencode_detect: Default::default(),
            opencode_info: None,
            antigravity_detect: Default::default(),
            limits_checked: 0,
            agent_detail: Default::default(),
            hook_preview: None,
            autostart: false,
            chat: vec![],
            agent_busy: false,
            agent_pending: None,
            agent_status: String::new(),
            agent_presence: Default::default(),
            agent_reveal: None,
            screen_run: None,
            screen_gen: 0,
            agent_key_saved: false,
            router: RouterUi::default(),
            voice_preview: String::new(),
            voice_preview_busy: false,
            voice_test: Default::default(),
            setup: Default::default(),
            setup_consent: None,
            setup_running: None,
            setup_log: vec![],
            settings_snapshot: None,
            settings_open: false,
            settings_highlight: None,
            games: GamesUi::default(),
        }
    }
    pub fn today(&self) -> Date {
        Date::of(self.now)
    }
    pub fn h24(&self) -> bool {
        use ledge_core::config::Clock;
        match self.cfg.general.clock {
            Clock::Auto => self.look.h24,
            Clock::H24 => true,
            Clock::H12 => false,
        }
    }
    pub fn clock(&self, minutes: i64) -> String {
        ledge_core::date::clock(minutes, self.h24())
    }
    pub fn draft(&self, f: Field) -> &str {
        self.drafts.get(&f).map_or("", |t| t.text.as_str())
    }
    /// Which of the listed clips to begin with: the one copied last. Those kept for good stand above
    /// it. In a search the best is always the first.
    pub fn newest(&self) -> usize {
        let kept = |id: &u64| self.stash.get(*id).is_some_and(|i| i.pinned);
        self.clips.iter().position(|id| !kept(id)).filter(|_| self.draft(Field::Clips).trim().is_empty()).unwrap_or(0)
    }
    /// The picture for an app or file, or nothing yet; a missing one is asked for.
    pub fn icon(&self, key: &str) -> Option<Rc<Bitmap>> {
        let icons = self.icons.borrow();
        match icons.get(key) {
            Some(i) => i.clone(),
            None => {
                self.wanted.borrow_mut().insert(key.to_string());
                None
            }
        }
    }
    /// The app behind a notification. Some programs send theirs under a name of their own.
    pub fn sender(&self, n: &os::notify::Note) -> String {
        let (id, name) = (&n.aumid, &n.app);
        let under = |a: &str| id.strip_prefix(a).is_some_and(|r| r.starts_with('.'));
        let app = self.apps.iter().find(|a| a.id == *id).or_else(|| self.apps.iter().filter(|a| under(&a.id)).max_by_key(|a| a.id.len()));
        app.or_else(|| self.apps.iter().find(|a| !name.is_empty() && a.name == *name)).map_or(id, |a| &a.id).clone()
    }
    pub fn app_name(&self, id: &str) -> String {
        if let Some(a) = self.app(id) {
            return a.name.clone();
        }
        self.names.get(id).cloned().unwrap_or_else(|| os::util::file_stem(id))
    }
    pub fn app(&self, id: &str) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.id == id)
    }
    pub fn pins(&self) -> &[String] {
        self.cfg.bar.pins.as_deref().unwrap_or(&self.taskbar_pins)
    }
    /// The app buttons one screen's bar shows, in bar order. With the
    /// per-screen filter on, an open app stands only on the screens
    /// its windows are on; pinned apps with no window stand everywhere.
    pub fn tasks_on(&self, monitor: isize) -> Vec<&Task> {
        self.tasks
            .iter()
            .filter(|t| {
                let monitors: Vec<isize> = t.windows.iter().filter_map(|h| self.wins.iter().find(|w| w.hwnd == *h).map(|w| w.monitor)).collect();
                // Windows we cannot place count as here, so an app never
                // vanishes from every bar over a stale list.
                let monitors = if monitors.is_empty() && !t.windows.is_empty() { vec![monitor] } else { monitors };
                ledge_core::tasks::shows_on_screen(self.cfg.bar.apps_per_screen, &monitors, monitor)
            })
            .collect()
    }
    /// The background icons pinned to the bar that are here now, by
    /// their place in `tray`, in pin order.
    pub fn pinned_tray(&self) -> Vec<usize> {
        let keys: Vec<String> = self.tray.iter().map(|i| i.key()).collect();
        ledge_core::tray_pins::shown(&self.cfg.bar.tray_pins, &keys).into_iter().filter(|i| !self.tray[*i].hidden && !self.tray[*i].of_windows() && self.tray[*i].image.is_some()).collect()
    }
    pub fn tray_pinned(&self, i: usize) -> bool {
        self.tray.get(i).is_some_and(|t| ledge_core::tray_pins::is_pinned(&self.cfg.bar.tray_pins, &t.key()))
    }
    /// The windows one preview panel shows, in the order its cards
    /// stand: the order they were dragged into for this app or profile
    /// group while they live, new windows appended, dead ones gone.
    /// Without a dragged order, the order the windows were opened in,
    /// not front to back: that changes with every click, so the cards
    /// would trade places between one look and the next.
    pub fn preview_windows(&self, id: &str) -> Vec<isize> {
        // `id` is a bar group: with one icon per profile, only that
        // profile's windows preview. Without a task for it, the app's.
        let mut list: Vec<isize> = match self.tasks.iter().find(|t| t.id == id) {
            Some(t) => t.windows.iter().copied().filter(|h| self.wins.iter().any(|w| w.hwnd == *h)).collect(),
            None => self.wins.iter().filter(|w| self.owner.get(&w.hwnd).is_some_and(|o| o == id)).map(|w| w.hwnd).collect(),
        };
        list.sort_unstable();
        let saved = match &self.preview_drag {
            Some(d) if d.group == id => Some(&d.order),
            _ => self.preview_order.get(id),
        };
        match saved {
            Some(saved) => ledge_core::layout::apply_order(&list, saved),
            None => list,
        }
    }
    /// The windows one preview panel shows, in the order its cards
    /// stand on screen: `preview_windows`, grouped by browser
    /// profile when that is switched on. Dragging and the keyboard
    /// move cards in this order, and it is what gets remembered.
    pub fn preview_display(&self, id: &str) -> Vec<isize> {
        let list = self.preview_windows(id);
        if !self.cfg.windows.group_by_profile {
            return list;
        }
        let keys: Vec<Option<String>> = list.iter().map(|h| self.wins.iter().find(|w| w.hwnd == *h).and_then(|w| w.profile.as_ref()).map(|p| format!("{}\0{}", p.browser, p.dir))).collect();
        ledge_core::layout::group_order(&keys).into_iter().map(|i| list[i]).collect()
    }
    /// The named profile behind a per-profile bar icon, from its windows.
    /// Nothing for a plain app icon or an unknown-profile group.
    pub fn task_profile(&self, t: &Task) -> Option<&os::browsers::WindowProfile> {
        let group = t.profile.as_ref().filter(|g| g.known())?;
        t.windows.iter().filter_map(|h| self.wins.iter().find(|w| w.hwnd == *h)).find_map(|w| w.profile.as_ref().filter(|p| p.browser == group.browser && p.dir == group.dir))
    }
    pub fn pill(&self) -> Pill {
        let now = Instant::now();
        let toast = self.toast.as_ref().map(|t| t.until).filter(|t| *t > now);
        let shot = self.shot.map(|s| s.until).filter(|t| *t > now);
        if self.volume_until.is_some_and(|t| t > now) {
            Pill::Volume
        } else if shot.is_some() && shot > toast {
            // Of these two whichever came last.
            Pill::Shot
        } else if toast.is_some() {
            Pill::Toast
        } else if self.code.as_ref().is_some_and(|c| c.until > now) {
            Pill::Code
        } else if self.timer.is_some() {
            Pill::Timer
        } else if self.track.as_ref().is_some_and(|t| t.playing) {
            Pill::Media
        } else if let Some(i) = self.next_event() {
            Pill::Next(i)
        } else if !self.busy_agents().is_empty() {
            Pill::Agents
        } else if self.track.is_some() {
            Pill::Media
        } else {
            Pill::Idle
        }
    }
    /// T3 Code, if it is installed.
    pub fn t3(&self) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.name.starts_with("T3 Code"))
    }
    /// What the pill shows: the most urgent phase present (needs approval,
    /// question, failed, working as a count, done for 8 seconds). Hook
    /// agents show on the consent of connecting them; T3 Code threads keep
    /// following the Agents setting.
    pub fn busy_agents(&self) -> Vec<&Agent> {
        match &self.agents {
            Some(all) => ledge_core::agents::pill_agents(all, os::util::now(), self.cfg.alerts.agents),
            None => vec![],
        }
    }
    /// Does a program want the user?
    pub fn alert(&self, t: &Task) -> bool {
        t.windows.iter().any(|w| self.attention.contains(w)) || !t.windows.is_empty() && self.t3().is_some_and(|a| a.id == t.app) && self.agents.iter().flatten().any(|a| a.phase.waits())
    }
    /// An event starting within the hour.
    fn next_event(&self) -> Option<usize> {
        self.events.iter().position(|e| !e.all_day && e.start >= self.now - 300 && e.start <= self.now + 3600)
    }
    /// Events of one day, own ones included, in order: start, end, title, place, index of an own event.
    pub fn agenda(&self, day: Date) -> Vec<(i64, i64, String, String, Option<usize>)> {
        let (a, b) = (day.at(0), day.add(1).at(0));
        let mut v: Vec<_> = self
            .events
            .iter()
            .filter(|e| e.start < b && e.end.max(e.start + 1) > a)
            .map(|e| (if e.all_day { a } else { e.start }, if e.all_day { b } else { e.end }, e.title.clone(), e.place.clone(), None))
            .collect();
        v.extend(self.own.iter().enumerate().filter(|(_, e)| e.start >= a && e.start < b).map(|(i, e)| (e.start, e.start, e.title.clone(), String::new(), Some(i))));
        v.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.cmp(&b.2)));
        v
    }
    pub fn unread(&self) -> usize {
        self.notes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_holiday_lasts_all_day() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false, accent: None });
        let d = Date::new(2026, 12, 24);
        st.events = vec![Event { title: "Holiday".into(), place: String::new(), start: d.at(0), end: d.add(2).at(0), all_day: true }];
        for day in [d, d.add(1)] {
            let v = st.agenda(day);
            assert_eq!((v.len(), v[0].0, v[0].1), (1, day.at(0), day.add(1).at(0)));
        }
        assert!(st.agenda(d.add(2)).is_empty());
    }
}
