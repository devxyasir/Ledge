//! Finding 9Router on this PC, and asking it for its model list.
//!
//! Detection only looks: PATH, the usual install places, and its config
//! folders. Nothing is run except `9router --version`, and the model list is
//! fetched from 127.0.0.1 only when the shell says the user consented.
//! Provider tokens are never read: config files are scanned for a port
//! number and nothing else leaves this module.
use ledge_core::router::{parse_models, parse_port, parse_version, DEFAULT_PORT};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Where the program is, or its config folder when only that exists.
    pub path: String,
    /// What `--version` printed, trimmed; empty when it could not be run.
    pub version_raw: String,
    pub version: Option<(u32, u32, u32)>,
    pub port: u16,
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

fn port_from_config() -> Option<u16> {
    for dir in config_dirs() {
        for name in ["config.json", "settings.json", "config.toml", ".env"] {
            if let Ok(text) = std::fs::read_to_string(dir.join(name)) {
                if let Some(p) = parse_port(&text) {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Run `9router --version`, giving up after three seconds. A `.cmd`/`.bat`
/// shim (npm) needs the command interpreter; a real exe runs directly.
fn version_of(program: &PathBuf) -> String {
    let shim = program.extension().is_some_and(|e| e == "cmd" || e == "bat");
    let mut cmd = if shim {
        let mut c = Command::new("cmd.exe");
        c.arg("/C").arg(program).arg("--version");
        c
    } else {
        let mut c = Command::new(program);
        c.arg("--version");
        c
    };
    let Ok(mut child) = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn() else {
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

/// Is 9Router on this PC? `None` is a plain not-found, shown as such.
pub fn detect() -> Option<Found> {
    let program = candidates().into_iter().find(|p| p.is_file());
    let config = config_dirs().into_iter().find(|d| d.is_dir());
    match (program, config) {
        (None, None) => None,
        (program, config) => {
            let (path, version_raw) = match &program {
                Some(p) => (p.to_string_lossy().into_owned(), version_of(p)),
                None => (config.map(|d| d.to_string_lossy().into_owned()).unwrap_or_default(), String::new()),
            };
            Some(Found { version: parse_version(&version_raw), path, version_raw, port: port_from_config().unwrap_or(DEFAULT_PORT) })
        }
    }
}

/// The model list from the router on this PC. Call only after consent.
/// No key is sent: if 9Router wants one of its own, its error says so and
/// the user adds it in 9Router, never here.
pub fn models(port: u16) -> Result<Vec<String>, String> {
    let url = format!("{}/models", ledge_core::router::endpoint(port));
    let body = crate::web::get_loopback(&url).map_err(|e| {
        let why = e.message();
        match parse_models(&why) {
            Err(m) if m.contains("said:") => m,
            _ => format!("9Router did not answer on 127.0.0.1:{port}. Is it running? ({})", why.chars().take(120).collect::<String>()),
        }
    })?;
    parse_models(&body)
}
