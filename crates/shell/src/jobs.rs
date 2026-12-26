//! Work done away from the interface: files, network, pictures. Each job sends its result back.
use ledge_core::agents::Agent;
use ledge_core::color::Color;
use ledge_core::date::{self, Date};
use ledge_core::feeds::{self, Town, Weather};
use ledge_core::i18n::tr;
use ledge_core::ics::{self, Event};
use ledge_core::removal::Remove;
use ledge_core::stash::{is_shot, Picture, StashKind};
use ledge_core::usage::{self, AgentStat, Plan};
use ledge_platform as os;
use ledge_platform::image::Pixels;
use ledge_platform::util::{data_dir, hwnd, thread, to_local};
use ledge_platform::Post;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Everything that arrives from other threads.
pub enum Msg {
    Key(os::keys::Key),
    Track(os::media::Players),
    Levels([f32; os::audio::BANDS]),
    Sound(os::audio::Sound),
    Net(os::net::Net),
    Screens(Vec<os::power::Screen>),
    InUse(os::privacy::InUse),
    Notes(os::notify::Event),
    Tray(os::tray::Event),
    Windows(os::wins::Change),
    Stats(os::stats::Stats, Option<Vec<os::stats::Process>>),
    Copied(Copied),
    /// The pointer moves with something dragged out of the stash.
    Dragged,
    /// It has been let go; `true` when somebody took it.
    Taken(bool),
    Icon(String, Option<Pixels>),
    /// The id and the name of an app that is gone, or what went wrong.
    Uninstalled(String, String, Result<(), String>),
    Apps(Vec<os::apps::App>),
    /// Installed apps changed on this computer.
    AppsChanged,
    /// What is pinned to the Windows taskbar.
    Pins(Vec<ledge_core::tasks::Shortcut>),
    Name(String, String),
    Recent(Vec<(String, String, i64)>),
    Files(String, Vec<os::files::Hit>),
    Weather(Option<Weather>),
    Towns(Vec<Town>),
    Events(Vec<Event>),
    Github(Vec<(Date, u8, u32)>),
    Limits(Vec<Plan>, Vec<AgentStat>, Found),
    Release(crate::update::Answer),
    /// How much of the new version is here, 0–1.
    Fetched(f32),
    /// It is in place, or what went wrong.
    Updated(Result<(), String>),
    /// Every coding agent reporting: T3 Code threads (when wanted) merged
    /// with the hook event files of Claude Code / OpenCode / Antigravity.
    Agents(Vec<Agent>),
    /// A small picture of the desktop, its colour, and blurred ones for glass, by screen.
    Wallpaper(Pixels, Option<Color>, Vec<(isize, Pixels)>),
    Wallpapers(Vec<String>),
    ChosenIcon(String, String),
    /// Colour under the pointer while picking; `true` when it was clicked.
    Picked(Option<(Color, i32, i32, bool)>),
    /// The assistant's answer, or why there is none.
    AgentReply(Result<ledge_core::agent::Reply, String>),
    /// One screen-agent look answered. The generation says which task it
    /// belongs to, so a stopped task's late answer is dropped unseen.
    ScreenReply(u64, Result<ScreenAnswer, String>),
    Voice(os::mic::Event),
    Transcript(Result<String, String>),
    /// A voice preview from Settings finished: who spoke, or why not.
    VoicePreview(Result<String, String>),
    /// The speech-to-text test in Settings: what was heard, or why not.
    VoiceTestTranscript(Result<String, String>),
    /// An install moved: stage words, bytes done, total when known.
    SetupProgress(ledge_core::setup::Item, String, u64, Option<u64>),
    SetupLog(String),
    SetupDone(ledge_core::setup::Item, Result<crate::setup::Outcome, crate::setup::Fail>),
    /// 9Router detection finished: where it is, or not found.
    RouterFound(Option<os::router::Found>),
    /// Starting 9Router (or finding it already running) and fetching its
    /// models finished, or why it could not be started.
    RouterStarted(Result<os::router::Started, String>),
    /// 9Router's model list, fetched after consent, or why not.
    RouterModels(Result<Vec<String>, String>),
}

/// A way back to the interface's thread, which it wakes up.
#[derive(Clone)]
pub struct Link {
    tx: Sender<Msg>,
    host: isize,
    woken: Arc<AtomicBool>,
}
impl Link {
    pub fn new(host: isize) -> (Link, Receiver<Msg>) {
        let (tx, rx) = channel();
        (Link { tx, host, woken: Default::default() }, rx)
    }
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        // One wake-up is enough for any number of messages.
        if !self.woken.swap(true, SeqCst) {
            unsafe {
                let _ = PostMessageW(Some(hwnd(self.host)), crate::win::WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
    /// Call before reading the messages.
    pub fn awake(&self) {
        self.woken.store(false, SeqCst);
    }
    pub fn post<T: 'static>(&self, wrap: fn(T) -> Msg) -> Post<T> {
        let me = Mutex::new(self.clone());
        Arc::new(move |v| me.lock().unwrap().send(wrap(v)))
    }
}

/// Loads pictures. Windows takes some 35 ms for one icon of a store app, hence several threads.
pub struct Loader(Sender<String>);
impl Loader {
    pub fn new(link: &Link) -> Loader {
        let (tx, rx) = channel::<String>();
        let rx = Arc::new(Mutex::new(rx));
        for _ in 0..4 {
            let (rx, link) = (rx.clone(), link.clone());
            thread("pictures", move || loop {
                let Ok(key) = rx.lock().unwrap().recv() else { return };
                let p = crate::icons::load(&key);
                link.send(Msg::Icon(key, p));
            });
        }
        Loader(tx)
    }
    pub fn load(&self, key: String) {
        let _ = self.0.send(key);
    }
}

pub struct Copied {
    pub kind: StashKind,
    pub picture: Option<Picture>,
    /// A small version of a screenshot, to show at once.
    pub small: Option<Pixels>,
}

/// Reads what was copied, when told that something was. Programs may take their time to hand it over,
/// and a big picture takes a while to save.
pub fn clips(link: &Link) -> Sender<()> {
    let (tx, rx) = channel::<()>();
    let link = link.clone();
    thread("clipboard", move || {
        let mut sequence = 0;
        while rx.recv().is_ok() {
            // Of several in a row only the last is still there.
            while rx.try_recv().is_ok() {}
            // What we copied ourselves is already where it belongs.
            if os::clipboard::owner() == link.host {
                continue;
            }
            // Asked first: the program may be gone once its picture has been read.
            let from = os::clipboard::owner_program().unwrap_or_default();
            let plain = |kind| Some(Copied { kind, picture: None, small: None });
            let c = os::clipboard::read_changed(0, &mut sequence).and_then(|c| match c {
                os::clipboard::Clip::Text(t) => plain(StashKind::Text(t)),
                os::clipboard::Clip::Files(f) => plain(StashKind::Files(f)),
                os::clipboard::Clip::Image(p) => keep_picture(&p, None, &from),
                os::clipboard::Clip::Png(b) => keep_picture(&os::image::decode(&b, 0).ok()?, Some(&b), &from),
            });
            if let Some(c) = c {
                link.send(Msg::Copied(c));
            }
        }
    });
    tx
}
/// The longer side of a picture that is looked at closely.
pub const BIG: u32 = 720;
/// Save a picture that was copied. It gets a name that says something wherever it is dragged to, in a
/// folder of its own.
fn keep_picture(p: &Pixels, png: Option<&[u8]>, from: &str) -> Option<Copied> {
    let shot = is_shot(from, os::keys::since_snip());
    let dir = data_dir().join("stash");
    // The same picture gets the same name, so copying it twice keeps it once.
    let sum = p.bgra.as_chunks::<8>().0.iter().fold(p.w as u64 * 31 + p.h as u64, |h, c| (h.rotate_left(5) ^ u64::from_le_bytes(*c)).wrapping_mul(0x517c_c1b7_2722_0a95));
    let own = dir.join(format!("{sum:016x}"));
    // Versions before 0.4 had no folders.
    let old = own.with_extension("png");
    let there = || std::fs::read_dir(&own).ok()?.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "png"));
    let path = match Some(old).filter(|o| o.exists()).or_else(there) {
        Some(p) => p,
        None => {
            std::fs::create_dir_all(&own).ok()?;
            let what = if shot { tr("Screenshot") } else { tr("Picture") };
            let path = own.join(format!("{what} {}.png", date::stamp(os::util::local_now())));
            match png {
                Some(b) => ledge_core::store::write_atomic(&path, b).ok()?,
                None => os::image::save_png(&path, p).ok()?,
            }
            path
        }
    };
    let k = (BIG as f32 / p.w.max(p.h) as f32).min(1.0);
    Some(Copied {
        picture: Some(Picture { w: p.w, h: p.h, bytes: path.metadata().map_or(0, |m| m.len()), shot }),
        small: shot.then(|| p.shrink((p.w as f32 * k) as u32, (p.h as f32 * k) as u32)),
        kind: StashKind::Image(path.to_string_lossy().into_owned()),
    })
}

/// Measures the computer when asked: `Some(true)` also lists what takes the most memory, `Some(false)` processor.
pub fn stats(link: &Link) -> Sender<Option<bool>> {
    let (tx, rx) = channel::<Option<bool>>();
    let link = link.clone();
    thread("stats", move || {
        let mut s = os::stats::Sampler::default();
        while let Ok(mut top) = rx.recv() {
            while let Ok(t) = rx.try_recv() {
                top = t;
            }
            let now = s.sample();
            link.send(Msg::Stats(now, top.map(|m| s.top(6, m))));
        }
    });
    tx
}

static APPS: AtomicU64 = AtomicU64::new(0);
pub fn apps(link: &Link) {
    let link = link.clone();
    let turn = APPS.fetch_add(1, SeqCst) + 1;
    thread("apps", move || {
        // Quick to read, so the bar does not wait for the list of apps to have its pins.
        link.send(Msg::Pins(os::apps::taskbar_pins()));
        let mut v = os::apps::installed();
        for g in os::apps::steam() {
            // Steam puts shortcuts of its own into the Start menu.
            if !v.iter().any(|a| a.name == g.name) {
                v.push(g);
            }
        }
        v.sort_by_key(|a| a.name.chars().flat_map(|c| ledge_core::search::fold(c).to_lowercase()).collect::<String>());
        // A newer scan has started in the meantime.
        if APPS.load(SeqCst) == turn {
            link.send(Msg::Apps(v));
        }
    });
}
/// Remove an app, and tell when it is gone. An uninstaller asks questions and starts others to do the
/// work, so what counts is the list of Windows. After ten minutes nobody waits any more.
pub fn uninstall(link: &Link, a: os::apps::App) {
    let link = link.clone();
    thread("uninstall", move || {
        let there = || match &a.remove {
            Remove::Entry(e) => os::apps::listed(e),
            Remove::Steam(_) => os::apps::steam().iter().any(|g| g.id == a.id),
            _ => false,
        };
        let done = match os::apps::uninstall(&a.remove) {
            Ok(false) => return,
            Ok(true) => {
                let mut turns = 0;
                while there() {
                    turns += 1;
                    if turns > 300 {
                        return;
                    }
                    std::thread::sleep(Duration::from_secs(2));
                }
                Ok(())
            }
            Err(e) => Err(e),
        };
        link.send(Msg::Uninstalled(a.id, a.name, done));
    });
}
pub fn describe(link: &Link, exe: String) {
    let link = link.clone();
    thread("name", move || {
        let name = os::wins::describe(&exe);
        link.send(Msg::Name(exe, name));
    });
}
pub fn recent(link: &Link) {
    let link = link.clone();
    thread("recent", move || link.send(Msg::Recent(os::apps::recent(12))));
}
pub fn wallpapers(link: &Link) {
    let link = link.clone();
    thread("wallpapers", move || link.send(Msg::Wallpapers(os::wallpaper::choices(60))));
}

static QUERY: AtomicU64 = AtomicU64::new(0);
pub fn files(link: &Link, query: String) {
    let link = link.clone();
    let turn = QUERY.fetch_add(1, SeqCst) + 1;
    thread("files", move || {
        const MAX: usize = 8;
        // Something else may be typed in the meantime.
        let current = || QUERY.load(SeqCst) == turn;
        let mut hits = os::files::search(&query, MAX).unwrap_or_default();
        if current() {
            link.send(Msg::Files(query.clone(), hits.clone()));
        }
        if hits.len() < MAX && current() {
            let more = os::files::elsewhere(&query, MAX - hits.len());
            if !more.is_empty() && current() {
                hits.extend(more);
                link.send(Msg::Files(query, hits));
            }
        }
    });
}

pub fn weather(link: &Link, t: &Town) {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.3}&longitude={:.3}&current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day&hourly=temperature_2m,weather_code,precipitation_probability&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=7",
        t.lat, t.lon
    );
    let link = link.clone();
    thread("weather", move || link.send(Msg::Weather(os::web::get(&url).ok().and_then(|j| feeds::weather(&j)))));
}
pub fn towns(link: &Link, name: &str) {
    let lang = if ledge_core::i18n::polish() { "pl" } else { "en" };
    let url = format!("https://geocoding-api.open-meteo.com/v1/search?count=6&language={lang}&name={}", ledge_core::search::encode(name));
    let link = link.clone();
    thread("towns", move || link.send(Msg::Towns(os::web::get(&url).map(|j| feeds::towns(&j)).unwrap_or_default())));
}
/// Calendars from last year to next year; a calendar that cannot be fetched keeps its last copy.
pub fn calendars(link: &Link, urls: Vec<String>) {
    let link = link.clone();
    thread("calendars", move || {
        let today = Date::of(os::util::local_now());
        let dir = data_dir().join("calendars");
        let _ = std::fs::create_dir_all(&dir);
        let mut all = vec![];
        for u in &urls {
            let copy = dir.join(format!("{:016x}.ics", hash(u)));
            let text = match os::web::get(u) {
                Ok(t) if t.contains("BEGIN:VCALENDAR") => {
                    let _ = ledge_core::store::write_atomic(&copy, t.as_bytes());
                    t
                }
                _ => std::fs::read_to_string(&copy).unwrap_or_default(),
            };
            all.extend(ics::events(&text, today.add(-60), today.add(370), &to_local));
        }
        all.sort_by_key(|e| e.start);
        link.send(Msg::Events(all));
    });
}
fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}
pub fn github(link: &Link, user: &str) {
    if user.is_empty() || !user.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return;
    }
    let url = format!("https://github.com/users/{user}/contributions");
    let link = link.clone();
    thread("github", move || {
        if let Ok(t) = os::web::get(&url) {
            link.send(Msg::Github(feeds::contributions(&t)));
        }
    });
}

/// Where the status line command leaves what Claude Code told it.
pub fn claude_file() -> PathBuf {
    data_dir().join("claude.json")
}
fn age(p: &std::path::Path) -> Option<i64> {
    Some(p.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64)
}
/// What the search for limits came upon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// Accounts T3 Code knows; `None` when it is not on this PC.
    pub t3: Option<usize>,
    /// Accounts in each source of one's own.
    pub own: Vec<usize>,
}

/// Where T3 Code keeps the state of its providers, one file for each.
fn t3_files() -> Option<Vec<PathBuf>> {
    let dir = std::fs::read_dir(os::agents::root()?.join("caches")).ok()?;
    let mut v: Vec<_> = dir.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    v.sort();
    Some(v)
}
pub fn agents(link: &Link, t3: bool) {
    let link = link.clone();
    thread("agents", move || {
        let mut all = os::agents::read_events(&crate::install::agents_dir(), os::util::now());
        if t3 {
            if let Some(rows) = os::agents::root().and_then(|r| os::agents::read(&r)) {
                all.extend(ledge_core::agents::agents(&rows));
            }
        }
        link.send(Msg::Agents(all));
    });
}
/// Reads the limits the tools left on this computer, and whatever else the settings name.
pub fn limits(link: &Link, cfg: &ledge_core::config::Ai) {
    let (link, cfg) = (link.clone(), cfg.clone());
    thread("limits", move || {
        let f = claude_file();
        let claude_json = std::fs::read_to_string(&f).unwrap_or_default();
        let mut all: Vec<Plan> = usage::claude(&claude_json, age(&f).unwrap_or(0)).into_iter().collect();
        // The connected agents' own numbers for the panel rows and
        // hover cards, from the same files. Counts, times and model
        // names only; credentials files are never opened.
        let mut stats = vec![claude_stat(&claude_json, age(&f).unwrap_or(0))];
        if cfg.codex {
            let (plan, stat) = codex_read();
            all.extend(plan);
            stats.push(stat);
        } else {
            stats.push(AgentStat::new("codex"));
        }
        stats.push(opencode_stat());
        let files = t3_files();
        let mut t3: Vec<Plan> = files.iter().flatten().filter_map(|f| usage::t3(&std::fs::read_to_string(f).ok()?)).collect();
        // It reads all accounts together, so one that stayed behind was removed there.
        let newest = t3.iter().map(|p| p.seen).max().unwrap_or(0);
        t3.retain(|p| p.seen > newest - 86400);
        let mut found = Found { t3: files.map(|_| t3.len()), own: vec![] };
        if cfg.t3 {
            all.extend(t3);
        }
        for s in &cfg.sources {
            let own = match s.starts_with("https://") {
                true => usage::own(&fetched(s), s, os::util::now()),
                false => std::fs::read_to_string(s).map(|t| usage::own(&t, s, age(s.as_ref()).unwrap_or(0))).unwrap_or_default(),
            };
            found.own.push(own.len());
            all.extend(own);
        }
        all = usage::merge(all);
        // Claude and Codex first, accounts of one service together.
        let maker: Vec<String> = all.iter().map(|p| p.maker.clone()).collect();
        all.sort_by_key(|p| match p.id.as_str() {
            "claude" => 0,
            "codex" => 1,
            _ => 2 + maker.iter().position(|m| *m == p.maker).unwrap_or(0),
        });
        link.send(Msg::Limits(all, stats, found));
    });
}
/// A page, asked for at most every five minutes.
fn fetched(url: &str) -> String {
    static KEPT: Mutex<Vec<(String, Instant, String)>> = Mutex::new(vec![]);
    let mut kept = KEPT.lock().unwrap();
    if let Some(k) = kept.iter().find(|k| k.0 == url && k.1.elapsed().as_secs() < 290) {
        return k.2.clone();
    }
    let text = os::web::get(url).unwrap_or_default();
    kept.retain(|k| k.0 != url);
    kept.push((url.into(), Instant::now(), text.clone()));
    text
}
/// Session files under a folder, counted and newest first, bounded so
/// a huge history cannot slow the panel down. Names and times only.
fn session_files(root: &std::path::Path, depth: usize, ext: &str) -> Vec<(i64, PathBuf)> {
    let mut out = vec![];
    let mut stack = vec![(root.to_path_buf(), depth)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            if out.len() >= 10_000 {
                break;
            }
            let p = e.path();
            if p.is_dir() && depth > 0 {
                stack.push((p, depth - 1));
            } else if p.extension().is_some_and(|x| x == ext) {
                if let Some(at) = age(&p) {
                    out.push((at, p));
                }
            }
        }
    }
    out.sort_by_key(|f| std::cmp::Reverse(f.0));
    out
}

/// The end of a session file: limits and token counts repeat all the
/// time, so the tail is enough and a huge transcript is never read whole.
fn tail(f: &std::path::Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(f).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(512 << 10))).ok()?;
    let mut b = vec![];
    f.read_to_end(&mut b).ok()?;
    Some(String::from_utf8_lossy(&b).into_owned())
}

fn claude_stat(status_json: &str, seen: i64) -> AgentStat {
    let mut st = usage::claude_stat(status_json, seen);
    let home = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).or_else(|| std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".claude")));
    if let Some(home) = home {
        // The model its settings name, when the status line has not
        // said yet. Only the `model` key is read.
        if st.model.is_empty() {
            if let Ok(text) = std::fs::read_to_string(home.join("settings.json")) {
                st.model = usage::settings_model(&text);
            }
        }
        let files = session_files(&home.join("projects"), 2, "jsonl");
        if !files.is_empty() {
            st.sessions = Some(files.len() as u64);
            st.last = st.last.max(files[0].0);
        }
    }
    st
}

/// Codex's limits and its hover-card numbers, from the same newest
/// session files. `auth.json` is never opened.
fn codex_read() -> (Option<Plan>, AgentStat) {
    let mut st = AgentStat::new("codex");
    let home = crate::install::codex_home();
    // The config's model is only the fallback: the newest session's own
    // model, read below, is what was last used.
    let config_model = std::fs::read_to_string(home.join("config.toml")).map(|t| usage::codex_config_model(&t)).unwrap_or_default();
    let files = session_files(&home.join("sessions"), 3, "jsonl");
    if files.is_empty() {
        st.model = config_model;
        return (None, st);
    }
    st.sessions = Some(files.len() as u64);
    st.last = files[0].0;
    let mut plan = None;
    for (at, f) in files.iter().take(5) {
        let Some(text) = tail(f) else { continue };
        if plan.is_none() {
            plan = usage::codex(&text, *at);
        }
        let one = usage::codex_stat(&text, *at);
        // The newest session's tokens and model win; older files only
        // fill gaps.
        if st.tokens.is_none() && one.tokens.is_some() {
            st.tokens = one.tokens;
            st.tokens_what = one.tokens_what;
        }
        if st.model.is_empty() {
            st.model = one.model;
        }
        if plan.is_some() && st.tokens.is_some() && !st.model.is_empty() {
            break;
        }
    }
    if st.model.is_empty() {
        st.model = config_model;
    }
    (plan, st)
}

/// OpenCode's numbers: its database read-only when it has one (session
/// count, newest activity, tokens and model from the newest replies),
/// else the message files older versions leave. The config's model is
/// the fallback. Nothing is written and no key is read: the queries
/// name only counts, times, tokens and the model.
fn opencode_stat() -> AgentStat {
    let mut st = AgentStat::new("opencode");
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    if let Some(home) = &home {
        let data = home.join(r".local\share\opencode");
        if let Some(db) = os::sqlite::Db::open(&data.join("opencode.db")) {
            if let Some(rows) = db.rows(c"SELECT COUNT(*), COALESCE(MAX(time_updated), 0) FROM session", 0) {
                if let Some(row) = rows.first() {
                    st.sessions = row.first().and_then(|n| n.parse().ok()).filter(|n| *n > 0);
                    st.last = row.get(1).and_then(|n| n.parse::<i64>().ok()).map(|ms| if ms > 10_000_000_000 { ms / 1000 } else { ms }).unwrap_or(0);
                }
            }
            // The newest 200 replies: tokens added up, newest model.
            let q = c"SELECT json_extract(data, '$.modelID'), COALESCE(json_extract(data, '$.tokens.input'), 0) + COALESCE(json_extract(data, '$.tokens.output'), 0) + COALESCE(json_extract(data, '$.tokens.reasoning'), 0) FROM message WHERE json_extract(data, '$.role') = 'assistant' ORDER BY time_created DESC LIMIT 200";
            if let Some(rows) = db.rows(q, 0) {
                let tokens: u64 = rows.iter().filter_map(|r| r.get(1)).filter_map(|n| n.parse::<u64>().ok()).sum();
                if tokens > 0 {
                    st.tokens = Some(tokens);
                    st.tokens_what = "tokens in recent replies";
                }
                if let Some(model) = rows.first().and_then(|r| r.first()) {
                    st.model = model.clone();
                }
            }
        }
        if st.sessions.is_none() {
            // Older OpenCode: one folder per session, one file per message.
            let messages = session_files(&data.join(r"storage\message"), 2, "json");
            if !messages.is_empty() {
                let mut sessions: Vec<PathBuf> = messages.iter().filter_map(|(_, f)| f.parent().map(|p| p.to_path_buf())).collect();
                sessions.sort();
                sessions.dedup();
                st.sessions = Some(sessions.len() as u64);
                st.last = st.last.max(messages[0].0);
                let mut tokens = 0u64;
                for (_, f) in messages.iter().take(200) {
                    if let Ok(text) = std::fs::read_to_string(f) {
                        if let Some(one) = usage::opencode_message(&text) {
                            tokens += one.tokens.unwrap_or(0);
                            if st.model.is_empty() {
                                st.model = one.model;
                            }
                            st.last = st.last.max(one.last);
                        }
                    }
                }
                if tokens > 0 {
                    st.tokens = Some(tokens);
                    st.tokens_what = "tokens in recent replies";
                }
            }
        }
    }
    if st.model.is_empty() {
        // The model its config names, e.g. `anthropic/claude-sonnet-4`.
        let config = std::env::var_os("OPENCODE_CONFIG_DIR").filter(|p| !p.is_empty()).map(PathBuf::from).or_else(|| home.as_ref().map(|h| h.join(r".config\opencode")));
        if let Some(dir) = config {
            if let Ok(text) = std::fs::read_to_string(dir.join("opencode.json")) {
                st.model = usage::settings_model(&text);
            }
        }
    }
    st
}

/// `screens`: the ones that need a blurred picture, as id, x, y, width, height.
pub fn wallpaper(link: &Link, main: (i32, i32), screens: Vec<(isize, i32, i32, i32, i32)>) {
    let link = link.clone();
    thread("wallpaper", move || {
        let small = os::wallpaper::pixels(&os::wallpaper::current(main.0, main.1), 320, 180);
        let accent = ledge_core::color::accent(&small.rgba());
        let blurred = screens
            .into_iter()
            .map(|(id, x, y, w, h)| {
                let mut p = os::wallpaper::pixels(&os::wallpaper::current(x + w / 2, y + h / 2), (w / 8).max(1) as u32, (h / 8).max(1) as u32);
                p.blur(9);
                (id, p)
            })
            .collect();
        link.send(Msg::Wallpaper(small, accent, blurred));
    });
}

/// Let the user choose a picture for an app.
pub fn choose_icon(link: &Link, id: String) {
    let link = link.clone();
    thread("icon", move || {
        if let Some(p) = crate::pick::file() {
            link.send(Msg::ChosenIcon(id, p));
        }
    });
}

/// The key for the model: the Windows credential store first, then the environment
/// variable the user named. It is read on this worker thread and goes no further
/// than the Authorization header.
fn agent_key(cfg: &ledge_core::agent::AgentCfg) -> Option<String> {
    if cfg.router_on {
        // Through 9Router the only key is the router's own, read from the
        // environment at request time and never stored. The saved provider
        // key must never be sent to the router.
        return std::env::var(ledge_core::router::KEY_ENV).ok().map(|k| k.trim().to_string()).filter(|k| !k.is_empty());
    }
    os::creds::key().or_else(|| {
        let name = cfg.key_env.trim();
        (!name.is_empty()).then(|| std::env::var(name).ok()).flatten()
    })
}

/// Ask a connected coding agent headlessly. Consent was checked in
/// `problem`; here the program is found on this PC, run once with the
/// prompt as one argument in an empty Ledge folder (so no project of
/// the user's is its context), stopped after the timeout, and its
/// answer read back labelled. Its sign-in stays inside it: no
/// credential is read, passed or stored, and no API key is sent.
fn agent_chat_cli(cfg: &ledge_core::agent::AgentCfg, history: &[(bool, String)]) -> Result<ledge_core::agent::Reply, String> {
    let provider = cfg.provider;
    let Some(program) = crate::setup::find_on_path(provider.programs()) else {
        return Err(format!(
            "{} {} {}",
            provider.label(),
            tr("was not found on this PC. Install it in Settings, under Coding agents, sign in there, then try again."),
            tr("Nothing was sent anywhere.")
        ));
    };
    let dir = data_dir().join("agent-brain");
    let _ = std::fs::create_dir_all(&dir);
    let prompt = ledge_core::agent::cli_prompt(cfg, history);
    let args = ledge_core::agent::cli_args(provider, &cfg.model, &prompt);
    let out = run_timed_in(&program.to_string_lossy(), &args, Duration::from_secs(ledge_core::agent::CLI_TIMEOUT_SECS), Some(&dir)).map_err(|e| format!("{}: {e}", provider.label()))?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    match ledge_core::agent::cli_reply(provider, &stdout) {
        Ok(reply) => Ok(reply),
        Err(e) => {
            // The tool's own last words say why, e.g. not signed in.
            let stderr = String::from_utf8_lossy(&out.stderr);
            let why = stderr.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim().chars().take(180).collect::<String>();
            Err(if why.is_empty() || e.contains(&why) { e } else { format!("{e} ({why})") })
        }
    }
}

/// One chat-format call to the chosen endpoint, key and all. Shared by
/// plain chat and the screen agent, so both fail in the same words.
fn model_reply(cfg: &ledge_core::agent::AgentCfg, body: String) -> Result<ledge_core::agent::Reply, String> {
    let key = agent_key(cfg);
    if key.is_none() && cfg.router_on {
        return Err(tr("Set the NINEROUTER_KEY environment variable to your 9Router key, then try again. Ledge reads it only for this request and never stores it.").to_string());
    }
    if key.is_none() && cfg.provider != ledge_core::agent::Provider::Ollama {
        return Err(tr("No API key yet. Add one in Settings, under AI agent.").to_string());
    }
    let url = format!("{}/chat/completions", cfg.url());
    match os::web::post_json(&url, key.as_deref(), &body) {
        Ok(text) => ledge_core::agent::reply(&text),
        Err(e) => {
            let why = e.message();
            match ledge_core::agent::reply(&why) {
                Err(m) if m.contains("said:") => Err(m),
                _ => Err(format!("{} ({})", tr("The model could not be reached"), why.chars().take(160).collect::<String>())),
            }
        }
    }
}

pub fn agent_chat(link: &Link, cfg: ledge_core::agent::AgentCfg, history: Vec<(bool, String)>) {
    let link = link.clone();
    thread("agent", move || {
        let out = (|| {
            if let Some(p) = cfg.problem() {
                return Err(tr(p).to_string());
            }
            if cfg.provider.is_cli() {
                return agent_chat_cli(&cfg, &history);
            }
            model_reply(&cfg, ledge_core::agent::request(&cfg, &history).to_string())
        })();
        link.send(Msg::AgentReply(out));
    });
}

/// One screen-agent look: the model's answer, whether it actually saw
/// the screen, and a plain note when it did not (a `tr` key).
pub struct ScreenAnswer {
    pub reply: ledge_core::agent::Reply,
    pub saw: bool,
    pub note: Option<&'static str>,
}

/// One look of the screen agent, on a worker thread: capture the screen
/// when the model can see images, shrink it, and ask for the next step.
/// The picture goes only to the endpoint the user chose, in this one
/// request; it is never written to disk. A model that cannot see, a
/// connected coding agent, or a failed capture all fall back to words
/// (the task, the open windows, what happened so far) and say so.
pub fn agent_screen(link: &Link, generation: u64, cfg: ledge_core::agent::AgentCfg, run: ledge_core::screen::ScreenRun, windows: Vec<String>) {
    let link = link.clone();
    thread("screen-agent", move || {
        // After a step, give the app a moment to open or move before
        // looking again, or the picture shows the moment before.
        if run.taken > 0 {
            std::thread::sleep(Duration::from_millis(700));
        }
        let out = (|| {
            if let Some(p) = cfg.problem() {
                return Err(tr(p).to_string());
            }
            if cfg.provider.is_cli() {
                let mut history = vec![(true, format!("Task: {}", run.intent))];
                if !windows.is_empty() {
                    history.push((true, format!("Open windows: {}", windows.join("; "))));
                }
                for line in &run.observations {
                    history.push((true, format!("What happened: {line}")));
                }
                let reply = agent_chat_cli(&cfg, &history)?;
                return Ok(ScreenAnswer {
                    reply,
                    saw: false,
                    note: Some("A connected agent is asked with words only, so I cannot see the screen. I am working from your words and the open windows."),
                });
            }
            let (image, note) = if ledge_core::screen::sees_images(&cfg) {
                match screenshot_data_url() {
                    Some(url) => (Some(url), None),
                    None => (None, Some("I could not take a screenshot, so I am working from your words and the open windows.")),
                }
            } else {
                (None, Some("This model cannot see images, so I am working from your words and the open windows."))
            };
            let saw = image.is_some();
            let body = ledge_core::screen::screen_request(&cfg, &run, &windows, image.as_deref()).to_string();
            let reply = model_reply(&cfg, body)?;
            Ok(ScreenAnswer { reply, saw, note })
        })();
        link.send(Msg::ScreenReply(generation, out));
    });
}

/// The screen as a PNG data URL, longest side at most 1280: clear enough
/// to read window titles and buttons, small enough to send each step.
fn screenshot_data_url() -> Option<String> {
    let shot = os::screen::capture()?;
    let longest = shot.w.max(shot.h);
    let shot = if longest > 1280 {
        let k = 1280.0 / longest as f32;
        shot.shrink(((shot.w as f32 * k) as u32).max(1), ((shot.h as f32 * k) as u32).max(1))
    } else {
        shot
    };
    let png = os::image::encode_png(&shot).ok()?;
    Some(format!("data:image/png;base64,{}", ledge_core::screen::base64(&png)))
}

/// Speech to text at the same endpoint, when the provider offers it.
pub fn transcribe(link: &Link, cfg: ledge_core::agent::AgentCfg, wav: Vec<u8>) {
    transcribe_as(link, cfg, wav, false);
}

/// The Settings test transcribes through the same engine and endpoint as
/// real voice, but its result is shown in Settings and never sent as a
/// command.
pub fn transcribe_test(link: &Link, cfg: ledge_core::agent::AgentCfg, wav: Vec<u8>) {
    transcribe_as(link, cfg, wav, true);
}

fn transcribe_as(link: &Link, cfg: ledge_core::agent::AgentCfg, wav: Vec<u8>, test: bool) {
    let link = link.clone();
    thread("transcribe", move || {
        let out = (|| {
            // A local engine with a command runs here; the provider engine
            // (and a custom one with nothing typed yet) goes to the endpoint.
            if ledge_core::voice::local_listener(&cfg) {
                match local_stt(&cfg, &wav) {
                    Ok(text) => return Ok(text),
                    Err(why) => {
                        voice_log("stt fallback", &why);
                        if cfg.provider.is_cli() || !cfg.provider.hears() {
                            return Err(format!("{why} {}", tr("Details are in voice.log, in Ledge's folder.")));
                        }
                        // The provider hears it instead; the test says
                        // so, a real command just gets its words.
                        return provider_stt(&cfg, &wav).map(|text| if test { format!("{text} ({})", tr("the local program failed, so the provider heard this")) } else { text });
                    }
                }
            }
            provider_stt(&cfg, &wav)
        })();
        link.send(if test { Msg::VoiceTestTranscript(out) } else { Msg::Transcript(out) });
    });
}

/// The provider turns speech into text, for the Provider engine and
/// as the fallback when a local program fails.
fn provider_stt(cfg: &ledge_core::agent::AgentCfg, wav: &[u8]) -> Result<String, String> {
    if cfg.provider.is_cli() {
        return Err(tr("A connected agent does not turn speech into text. Install a Whisper model below for voice on this PC, or type instead.").to_string());
    }
    if !cfg.provider.hears() {
        return Err(tr("This provider does not turn speech into text. Use OpenAI or a custom endpoint for voice, or type instead.").to_string());
    }
    let key = agent_key(&cfg);
    let boundary = "ledge-voice-boundary";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\nwhisper-1\r\n").as_bytes());
    // Auto names no language: the provider detects it.
    if let Some(code) = cfg.lang.provider_code() {
        body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"language\"\r\n\r\n{code}\r\n").as_bytes());
    }
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"voice.wav\"\r\nContent-Type: audio/wav\r\n\r\n").as_bytes());
    body.extend_from_slice(wav);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let url = format!("{}/audio/transcriptions", cfg.url());
    let text = os::web::post_form(&url, key.as_deref(), &format!("multipart/form-data; boundary={boundary}"), &body)
        .map_err(|e| format!("{} ({})", tr("Speech could not be turned into text"), e.message().chars().take(160).collect::<String>()))?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|_| tr("Speech could not be turned into text").to_string())?;
    v.get("text").and_then(|t| t.as_str()).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).ok_or_else(|| tr("I did not catch that").to_string())
}

/// Local speech-to-text, whisper.cpp small by recommendation: the recording
/// goes to a temp file, the program prints the words, the file is deleted.
/// The voice never leaves this PC.
fn local_stt(cfg: &ledge_core::agent::AgentCfg, wav: &[u8]) -> Result<String, String> {
    let file = std::env::temp_dir().join(format!("ledge-voice-{}.wav", std::process::id()));
    std::fs::write(&file, wav).map_err(|e| e.to_string())?;
    // {lang} is "auto" when the language setting is Auto: whisper.cpp
    // detects the spoken language itself with `-l auto`.
    if let ledge_core::voice::Health::Missing(missing) = ledge_core::voice::health(&cfg.stt_cmd, |f| std::path::Path::new(f).exists()) {
        let _ = std::fs::remove_file(&file);
        return Err(format!("{} {}", tr("A voice file is missing:"), missing.join(", ")));
    }
    let parts = ledge_core::voice::expand(&cfg.stt_cmd, &[("file", &file.to_string_lossy()), ("lang", cfg.lang.code())]);
    let Some((prog, args)) = parts.split_first() else {
        let _ = std::fs::remove_file(&file);
        return Err(tr("The local speech program did not run. Check its path in Settings, under AI agent.").to_string());
    };
    let out = run_timed(prog, args, Duration::from_secs(180));
    let _ = std::fs::remove_file(&file);
    let out = out?;
    // whisper.cpp prints lines like "[00:00:00.000 --> 00:00:02.000]  words";
    // keep the words, drop the times.
    let text: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| match l.rfind(']') {
            Some(i) if l.trim_start().starts_with('[') => l[i + 1..].trim().to_string(),
            _ => l.trim().to_string(),
        })
        .filter(|l| !l.is_empty())
        .collect();
    let text = text.join(" ");
    if !out.status.success() && text.is_empty() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        voice_log("stt stderr", &stderr);
        let why = ledge_core::voice::short_reason(&stderr);
        return Err(if why.is_empty() {
            tr("The local speech program failed. Check its path and model file in Settings, under AI agent.").to_string()
        } else {
            format!("{} {why}", tr("The local speech program failed:"))
        });
    }
    if text.is_empty() {
        Err(tr("I did not catch that").to_string())
    } else {
        Ok(text)
    }
}

/// Run a local program with a hard time limit, no console window, and its
/// output captured. A program that will not finish is killed, so a stuck
/// voice model cannot hang Settings or a reply for ever.
pub fn run_timed(prog: &str, args: &[String], limit: Duration) -> Result<std::process::Output, String> {
    run_timed_in(prog, args, limit, None)
}

/// The same, in a folder of Ledge's choosing when one is named.
pub fn run_timed_in(prog: &str, args: &[String], limit: Duration, dir: Option<&std::path::Path>) -> Result<std::process::Output, String> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use windows::Win32::System::Threading::CREATE_NO_WINDOW;
    let mut cmd = std::process::Command::new(prog);
    cmd.args(args);
    if let Some(dir) = dir {
        cmd.current_dir(dir);
    }
    let mut child = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .map_err(|e| format!("{} {prog} ({e}). {}", tr("The local program could not be started:"), tr("Check its path in Settings, or install it below.")))?;
    let mut out_pipe = child.stdout.take();
    let mut err_pipe = child.stderr.take();
    let out_thread = std::thread::spawn(move || {
        let mut b = vec![];
        if let Some(p) = out_pipe.as_mut() {
            let _ = p.read_to_end(&mut b);
        }
        b
    });
    let err_thread = std::thread::spawn(move || {
        let mut b = vec![];
        if let Some(p) = err_pipe.as_mut() {
            let _ = p.read_to_end(&mut b);
        }
        b
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{} {prog} {} {} {}. {}",
                    tr("The local program"),
                    tr("did not finish in"),
                    limit.as_secs(),
                    tr("seconds and was stopped."),
                    tr("Try a smaller model, or check the command in Settings.")
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(format!("{} {prog} ({e}).", tr("The local program could not be started:"))),
        }
    };
    Ok(std::process::Output { status, stdout: out_thread.join().unwrap_or_default(), stderr: err_thread.join().unwrap_or_default() })
}

/// Speak a reply: local Kokoro/Piper program if that engine is chosen,
/// else the Windows voice. With Auto the reply's own language decides
/// which voice and which {lang} the local program gets.
pub fn speak(cfg: &ledge_core::agent::AgentCfg, text: String) {
    if !cfg.speak_replies || text.trim().is_empty() {
        return;
    }
    let cfg = cfg.clone();
    thread("speak", move || {
        let lang = cfg.reply_lang(&text).code();
        let _ = speak_text(&cfg, &text, lang, None);
    });
}

/// Speak one screen-agent narration line aloud. The caller checks the
/// narrate-aloud setting; this speaks even when spoken replies are off,
/// because that toggle is its own consent.
pub fn narrate(cfg: &ledge_core::agent::AgentCfg, text: String) {
    if text.trim().is_empty() {
        return;
    }
    let cfg = cfg.clone();
    thread("narrate", move || {
        let lang = cfg.reply_lang(&text).code();
        let _ = speak_text(&cfg, &text, lang, None);
    });
}

/// The voice preview in Settings: speak the sample in the selected
/// language through the chosen engine, even when spoken replies are off,
/// because the click itself is the consent. `voice` names one Windows
/// voice to prove; `None` uses the saved selection.
pub fn preview_voice(link: &Link, cfg: ledge_core::agent::AgentCfg, voice: Option<String>) {
    let link = link.clone();
    thread("voice-preview", move || {
        let text = cfg.preview_text().to_string();
        let lang = cfg.lang.preview_code();
        link.send(Msg::VoicePreview(speak_text(&cfg, &text, lang, voice.as_deref())));
    });
}

/// Append to `%LOCALAPPDATA%\Ledge\voice.log`: the full stderr of a
/// failed local voice program, so a short message in Settings never
/// has to carry the whole story. No spoken words are written.
fn voice_log(what: &str, detail: &str) {
    use std::io::Write;
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(data_dir().join("voice.log")) {
        let _ = writeln!(f, "{at} {what}: {}", detail.trim());
    }
}

/// Speak with the Windows voice and say who spoke.
fn speak_windows(cfg: &ledge_core::agent::AgentCfg, text: &str, lang: &str, voice: Option<&str>) -> Result<String, String> {
    let name = voice.unwrap_or(&cfg.voice_name);
    // A named preview must prove that voice, not a silent stand-in.
    let used = os::tts::speak_now(text, lang, name, voice.is_some_and(|v| !v.trim().is_empty()))?;
    Ok(if used.is_empty() { tr("Spoke with the Windows voice.").to_string() } else { format!("{} {used}.", tr("Spoke with")) })
}

/// Speak `text` now on this thread through the chosen engine, and say who
/// spoke or why nobody did. A local command may use {text}, {lang} and
/// {output}: with {output}, Ledge hands it a WAV path and plays the file
/// it writes, which is how Kokoro through sherpa-onnx works.
fn speak_text(cfg: &ledge_core::agent::AgentCfg, text: &str, lang: &str, voice: Option<&str>) -> Result<String, String> {
    use ledge_core::agent::TtsEngine;
    use ledge_core::voice::{health, speaker, Health, Speaker};
    // The chosen engine decides, and a named Windows voice is a
    // Windows choice even when Kokoro is installed.
    if speaker(cfg, voice) == Speaker::Windows {
        return speak_windows(cfg, text, lang, voice);
    }
    let local = (|| -> Result<String, String> {
        if cfg.tts_engine == TtsEngine::Kokoro && lang != "en" {
            return Err(tr("Kokoro-82M here speaks English only.").to_string());
        }
        // Health first: a half-finished install fails here with the
        // missing file named, not inside the program as a cryptic
        // "Error in generating audio".
        if let Health::Missing(missing) = health(&cfg.tts_cmd, |f| std::path::Path::new(f).exists()) {
            return Err(format!("{} {}", tr("A voice file is missing:"), missing.join(", ")));
        }
        let output = std::env::temp_dir().join(format!("ledge-voice-out-{}.wav", std::process::id()));
        let _ = std::fs::remove_file(&output);
        let parts = ledge_core::voice::expand(&cfg.tts_cmd, &[("text", text), ("lang", lang), ("output", &output.to_string_lossy())]);
        let Some((prog, args)) = parts.split_first() else {
            return Err(tr("The local voice command is empty. Install Kokoro below, or type a command.").to_string());
        };
        let out = run_timed(prog, args, Duration::from_secs(120)).inspect_err(|e| voice_log("tts start", e))?;
        if !out.status.success() {
            let _ = std::fs::remove_file(&output);
            let stderr = String::from_utf8_lossy(&out.stderr);
            voice_log("tts stderr", &stderr);
            let why = ledge_core::voice::short_reason(&stderr);
            return Err(if why.is_empty() {
                tr("The local voice program failed. Check its path and model files in Settings, under AI agent.").to_string()
            } else {
                format!("{} {why}", tr("The local voice program failed:"))
            });
        }
        if cfg.tts_cmd.contains("{output}") {
            let ready = std::fs::metadata(&output).map(|m| m.len() > 44).unwrap_or(false);
            if !ready {
                let _ = std::fs::remove_file(&output);
                return Err(tr("The local voice program wrote no sound file. Check the {output} part of its command in Settings.").to_string());
            }
            let played = os::tts::play_file_now(&output);
            let _ = std::fs::remove_file(&output);
            played?;
        }
        Ok(match cfg.tts_engine {
            TtsEngine::Kokoro => tr("Spoke with Kokoro-82M on this PC.").to_string(),
            _ => tr("Spoke with the local voice program.").to_string(),
        })
    })();
    match local {
        Ok(done) => Ok(done),
        // Fail protection: the words still get spoken, by the
        // selected Windows voice, and the message says exactly that.
        Err(why) => {
            voice_log("tts fallback", &why);
            match speak_windows(cfg, text, lang, None) {
                Ok(spoke) => Ok(format!("{why} {spoke} {}", tr("Details are in voice.log, in Ledge's folder."))),
                Err(win) => Err(format!("{why} {win}")),
            }
        }
    }
}

/// Look for 9Router on this PC. Runs `9router --version` when found; the
/// model list is a separate job, only after the user consents.
pub fn router_detect(link: &Link) {
    let link = link.clone();
    thread("9router", move || link.send(Msg::RouterFound(os::router::detect())));
}

/// Start 9Router on 127.0.0.1:20128 (or notice it already answering),
/// wait for it, and fetch its models. Consent and the version gate happen
/// before this is called; the key is read from the environment at fetch
/// time and never stored.
pub fn router_start(link: &Link, program: String) {
    let link = link.clone();
    thread("9router-start", move || link.send(Msg::RouterStarted(os::router::start_and_models(&program))));
}

/// Fetch the model list from 127.0.0.1:20128, with the key read from the
/// environment at fetch time. Consent happens before this is called.
pub fn router_models(link: &Link) {
    let link = link.clone();
    thread("9router-models", move || link.send(Msg::RouterModels(os::router::models())));
}
