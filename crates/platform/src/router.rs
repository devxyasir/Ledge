//! Finding 9Router on this PC, starting it when the user turns it on, and
//! asking it for its model list.
//!
//! Detection only looks: PATH, the usual install places, and its config
//! folders. Nothing is run except `9router --version` (and only when its
//! `package.json` did not already name the version). The server itself is
//! started only when the shell says the user turned the toggle on and
//! consented to all three confirmations, bound to 127.0.0.1 on the
//! design's fixed port 20128, and the model list is fetched from there.
//! Turning the toggle off stops only the process Ledge started, tracked
//! by pid; a 9Router the user started themselves is left running. The
//! router key is read from the `NINEROUTER_KEY` environment variable at
//! fetch time, sent only in that request's Authorization header, and
//! never stored, logged or returned. Provider tokens are never read.
//! Nothing here installs anything.
use ledge_core::router::{endpoint, package_version, parse_models, parse_version, start_args, DEFAULT_PORT, KEY_ENV, KEY_MISSING};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Where the program is, or its config folder when only that exists.
    pub path: String,
    /// A program was found, not just a config folder: only then can the
    /// toggle start anything.
    pub installed: bool,
    /// What `--version` printed, trimmed; empty when it could not be run
    /// or the version came from `package.json` instead.
    pub version_raw: String,
    pub version: Option<(u32, u32, u32)>,
}

fn env(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Places 9Router is installed, in the order they are tried.
fn candidates() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = vec![];
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for name in ["9router.exe", "9router.cmd", "9router.bat", "9router"] {
                out.push(dir.join(name));
            }
        }
    }
    if let Some(appdata) = env("APPDATA") {
        out.push(appdata.join("npm").join("9router.cmd"));
        out.push(appdata.join("9router").join("9router.exe"));
    }
    if let Some(local) = env("LOCALAPPDATA") {
        out.push(local.join("Programs").join("9router").join("9router.exe"));
        out.push(local.join("9router").join("9router.exe"));
    }
    if let Some(home) = env("USERPROFILE") {
        out.push(home.join(".9router").join("9router.exe"));
        out.push(home.join("9router").join("9router.exe"));
    }
    out
}

/// Its config folders: where a port may be named.
fn config_dirs() -> Vec<PathBuf> {
    let mut out = vec![];
    if let Some(home) = env("USERPROFILE") {
        out.push(home.join(".9router"));
    }
    if let Some(appdata) = env("APPDATA") {
        out.push(appdata.join("9router"));
    }
    if let Some(local) = env("LOCALAPPDATA") {
        out.push(local.join("9router"));
    }
    out
}

/// A command for the program with `args`. A `.cmd`/`.bat` shim (npm)
/// needs the command interpreter; a real exe runs directly. No console
/// window either way.
fn command_for(program: &Path, args: &[String]) -> Command {
    let shim = program.extension().is_some_and(|e| e == "cmd" || e == "bat");
    let mut cmd = if shim {
        let mut c = Command::new("cmd.exe");
        c.arg("/C").arg(program).args(args);
        c
    } else {
        let mut c = Command::new(program);
        c.args(args);
        c
    };
    cmd.creation_flags(CREATE_NO_WINDOW.0);
    cmd
}

/// Run `9router --version`, giving up after three seconds.
fn version_of(program: &Path) -> String {
    let Ok(mut child) = command_for(program, &["--version".into()]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() else {
        return String::new();
    };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() > Duration::from_secs(3) => {
                let _ = child.kill();
                break;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => break,
        }
    }
    match child.wait_with_output() {
        Ok(o) => {
            let mut text = String::from_utf8_lossy(&o.stdout).into_owned();
            if text.trim().is_empty() {
                text = String::from_utf8_lossy(&o.stderr).into_owned();
            }
            text.trim().chars().take(200).collect()
        }
        Err(_) => String::new(),
    }
}

/// The version its npm `package.json` names, read without running
/// anything: beside the shim (`node_modules\9router`), or in the usual
/// global npm folder.
fn package_version_of(program: &Path) -> Option<(u32, u32, u32)> {
    let mut places = vec![];
    if let Some(dir) = program.parent() {
        places.push(dir.join("node_modules").join("9router").join("package.json"));
        places.push(dir.join("package.json"));
    }
    if let Some(appdata) = env("APPDATA") {
        places.push(appdata.join("npm").join("node_modules").join("9router").join("package.json"));
    }
    places.iter().find_map(|p| {
        let text = std::fs::read_to_string(p).ok()?;
        parse_version(&format!("9router {}", package_version(&text, &["9router"])?))
    })
}

/// Is 9Router on this PC? `None` is a plain not-found, shown as such. A
/// config folder without a program still returns `Some`, with
/// `installed: false`, so Settings can say what it did find while still
/// offering the install options.
pub fn detect() -> Option<Found> {
    let program = candidates().into_iter().find(|p| p.is_file());
    let config = config_dirs().into_iter().find(|d| d.is_dir());
    match (program, config) {
        (None, None) => None,
        (program, config) => {
            let (path, installed, version_raw, version) = match &program {
                Some(p) => {
                    // The package file first: no need to run anything
                    // when it already names the version.
                    let (raw, version) = match package_version_of(p) {
                        Some(v) => (String::new(), Some(v)),
                        None => {
                            let raw = version_of(p);
                            let version = parse_version(&raw);
                            (raw, version)
                        }
                    };
                    (p.to_string_lossy().into_owned(), true, raw, version)
                }
                None => (config.map(|d| d.to_string_lossy().into_owned()).unwrap_or_default(), false, String::new(), None),
            };
            Some(Found { path, installed, version_raw, version })
        }
    }
}

/// The model list from the router on this PC, at the design's fixed
/// address. Call only after consent. Without `NINEROUTER_KEY` in the
/// environment nothing is fetched at all: the user is told to set it.
pub fn models() -> Result<Vec<String>, String> {
    let key = std::env::var(KEY_ENV).ok().map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).ok_or_else(|| KEY_MISSING.to_string())?;
    let url = format!("{}/models", endpoint());
    // The key must not come back out inside an error message either.
    let scrub = |m: String| m.replace(&key, "[key]");
    let body = crate::web::get_loopback(&url, Some(&key)).map_err(|e| {
        let why = e.message();
        match parse_models(&why) {
            Err(m) if m.contains("said:") => scrub(m),
            _ => scrub(format!("9Router did not answer on 127.0.0.1:{DEFAULT_PORT}. Is it running there? ({})", why.chars().take(120).collect::<String>())),
        }
    })?;
    parse_models(&body).map_err(scrub)
}

// ---------------------------------------------------------------------------
// The server Ledge started, if any. Held here so turning the toggle off
// stops exactly that process (by pid, tree and all: an npm `.cmd` shim's
// real server is its child) and never a 9Router the user started.
// ---------------------------------------------------------------------------

static SERVER: Mutex<Option<Child>> = Mutex::new(None);

/// The pid of the server Ledge started, while it is still running.
pub fn server_pid() -> Option<u32> {
    let mut server = SERVER.lock().ok()?;
    let running = server.as_mut().is_some_and(|child| child.try_wait().ok().flatten().is_none());
    if running {
        server.as_ref().map(|child| child.id())
    } else {
        *server = None;
        None
    }
}

/// What starting (or finding) the server came to. `models` is separate:
/// the server can be up while the list cannot be fetched yet, for
/// example with no `NINEROUTER_KEY` set, and Settings shows both facts.
#[derive(Clone, Debug, PartialEq)]
pub struct Started {
    /// The pid Ledge started, or `None` when it was already running and
    /// is not Ledge's to stop.
    pub pid: Option<u32>,
    pub already_running: bool,
    pub models: Result<Vec<String>, String>,
}

fn root_url() -> String {
    format!("http://127.0.0.1:{DEFAULT_PORT}/")
}

/// Start 9Router on 127.0.0.1 (or notice it already answering there),
/// wait for it to answer, then fetch its model list. Call only after
/// consent and the version gate. Health is the root page answering at
/// all, retried for twenty seconds; a process that exits, or never
/// answers, is an error and leaves nothing of Ledge's running.
pub fn start_and_models(program: &str) -> Result<Started, String> {
    if crate::web::loopback_answered(&root_url()) {
        return Ok(Started { pid: server_pid(), already_running: true, models: models() });
    }
    // Nothing answering: a stale handle from an earlier start is done.
    if let Ok(mut server) = SERVER.lock() {
        *server = None;
    }
    let child = command_for(Path::new(program), &start_args())
        .env("HOSTNAME", "127.0.0.1")
        .env("HOST", "127.0.0.1")
        .env("PORT", DEFAULT_PORT.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("9Router could not be started ({e})."))?;
    let pid = child.id();
    if let Ok(mut server) = SERVER.lock() {
        *server = Some(child);
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if crate::web::loopback_answered(&root_url()) {
            return Ok(Started { pid: Some(pid), already_running: false, models: models() });
        }
        if server_pid().is_none() {
            return Err("9Router started and then stopped before answering on 127.0.0.1. Check it runs by itself, then try again.".into());
        }
        if Instant::now() >= deadline {
            stop_ours(Some(pid));
            return Err(format!("9Router did not answer on 127.0.0.1:{DEFAULT_PORT} within 20 seconds, so Ledge stopped the copy it started."));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Stop the server Ledge started, and only that one: `pid` must be the
/// tracked child's, still running. Returns whether anything was stopped.
/// A server the user started themselves (no tracked pid, or a different
/// one) is never touched.
pub fn stop_ours(pid: Option<u32>) -> bool {
    let Ok(mut server) = SERVER.lock() else { return false };
    let Some(child) = server.as_mut() else { return false };
    if pid != Some(child.id()) || child.try_wait().ok().flatten().is_some() {
        if child.try_wait().ok().flatten().is_some() {
            *server = None;
        }
        return false;
    }
    let pid = child.id();
    // The tree, not just the shim: `taskkill /T` takes the node server an
    // npm `.cmd` launched with it. Only this pid's tree, which Ledge
    // started and has held the handle to since.
    let killed = Command::new("taskkill.exe")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .status()
        .is_ok_and(|s| s.success());
    if !killed {
        let _ = child.kill();
    }
    let _ = child.wait();
    *server = None;
    true
}
