//! Everything written outside the data folder: starting with Windows, the installed copy, and
//! the connection to Claude Code. All of it belongs to the current user and can be undone.
use crate::win::{call, Call};
use ledge_core::i18n::tr;
use ledge_core::store::write_atomic;
use ledge_core::APP;
use ledge_platform::{apps, taskbar, util};
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use windows::core::{w, Error, HSTRING};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::WindowsAndMessaging::*;

type Done = windows::core::Result<()>;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Task Manager's switch for it.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const REMOVE: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Ledge";

fn exe() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}
fn wrong(m: impl std::fmt::Display) -> Error {
    Error::new(E_FAIL, m.to_string())
}

pub fn autostart() -> bool {
    let off = util::reg_bytes(HKEY_CURRENT_USER, APPROVED, APP).is_some_and(|b| b.first().is_some_and(|b| b & 1 != 0));
    !off && util::reg_text(HKEY_CURRENT_USER, RUN, APP).is_some()
}
pub fn set_autostart(on: bool) -> Done {
    util::reg_delete(HKEY_CURRENT_USER, APPROVED, APP);
    if on {
        util::reg_set_text(HKEY_CURRENT_USER, RUN, APP, &format!("\"{}\"", exe().display()))
    } else {
        util::reg_delete(HKEY_CURRENT_USER, RUN, APP);
        Ok(())
    }
}

fn folder(var: &str, rest: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(var).unwrap_or_default()).join(rest)
}
fn home() -> PathBuf {
    folder("LOCALAPPDATA", r"Programs\Ledge")
}
fn shortcut() -> PathBuf {
    folder("APPDATA", r"Microsoft\Windows\Start Menu\Programs\Ledge.lnk")
}

/// Ask the running copy to leave, and wait until its file is free.
fn stop(file: &Path) -> Done {
    call(Call::Quit);
    for _ in 0..60 {
        if !file.exists() || std::fs::OpenOptions::new().write(true).open(file).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(wrong(tr("Ledge is still running")))
}

/// Copy this program to the user's programs, with a shortcut and an entry in Installed apps.
pub fn install() -> Done {
    // Shortcuts are written by a COM object.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    let (from, to) = (exe(), home().join("ledge.exe"));
    if from != to {
        stop(&to)?;
        std::fs::create_dir_all(home()).map_err(wrong)?;
        std::fs::copy(&from, &to).map_err(wrong)?;
    }
    let path = to.to_string_lossy();
    apps::write_link(&shortcut(), &path, "", tr("A shell for Windows 11"))?;
    let size = to.metadata().map(|m| m.len() / 1024).unwrap_or(0) as u32;
    for (k, v) in [
        ("DisplayName", APP),
        ("DisplayVersion", env!("CARGO_PKG_VERSION")),
        ("Publisher", env!("CARGO_PKG_AUTHORS")),
        ("DisplayIcon", &path),
        ("InstallLocation", &home().to_string_lossy()),
        ("UninstallString", &format!("\"{path}\" --uninstall")),
    ] {
        util::reg_set_text(HKEY_CURRENT_USER, REMOVE, k, v)?;
    }
    for (k, v) in [("EstimatedSize", size), ("NoModify", 1), ("NoRepair", 1)] {
        util::reg_set_u32(HKEY_CURRENT_USER, REMOVE, k, v)?;
    }
    if from != to {
        // From now on Windows starts the installed copy, not the downloaded one.
        if util::reg_text(HKEY_CURRENT_USER, RUN, APP).is_some() {
            util::reg_set_text(HKEY_CURRENT_USER, RUN, APP, &format!("\"{path}\""))?;
        }
        Command::new(&to).spawn().map_err(wrong)?;
    }
    Ok(())
}

/// After an update: *Installed apps* in Windows should show the version that is there now.
pub fn refresh() {
    let to = home().join("ledge.exe");
    if exe() != to || util::reg_text(HKEY_CURRENT_USER, REMOVE, "DisplayVersion").is_none() {
        return;
    }
    let size = to.metadata().map(|m| m.len() / 1024).unwrap_or(0) as u32;
    let _ = util::reg_set_text(HKEY_CURRENT_USER, REMOVE, "DisplayVersion", env!("CARGO_PKG_VERSION"));
    let _ = util::reg_set_u32(HKEY_CURRENT_USER, REMOVE, "EstimatedSize", size);
}

/// Undo all of it. Settings and lists are deleted only when the user says so.
pub fn uninstall() -> Done {
    let ask = |text: &str, kind| unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(APP), kind | MB_SETFOREGROUND) };
    if ask(tr("Remove Ledge from this computer?"), MB_YESNO | MB_ICONQUESTION) != IDYES {
        return Ok(());
    }
    let to = home().join("ledge.exe");
    call(Call::Quit);
    std::thread::sleep(Duration::from_millis(1500));
    taskbar::restore();
    let _ = claude_undo();
    // Connected coding agents must not be left calling a deleted program.
    // Codex is read-only here: its hook, if any, was the user's own edit.
    let _ = hook_apply(Tool::OpenCode, false);
    let _ = hook_apply(Tool::Antigravity, false);
    set_autostart(false)?;
    let _ = std::fs::remove_file(shortcut());
    if exe() == to {
        crate::update::clean();
    }
    util::reg_delete_tree(HKEY_CURRENT_USER, REMOVE);
    // A folder chosen by a variable may hold more than our files.
    let ours = std::env::var_os("LEDGE_HOME").is_none() && util::data_dir().exists();
    if ours && ask(tr("Delete your settings, notes and lists too?"), MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) == IDYES {
        let _ = std::fs::remove_dir_all(util::data_dir());
    }
    ask(tr("Ledge has been removed."), MB_OK | MB_ICONINFORMATION);
    if exe() == to {
        // A running program cannot delete itself, so a command does it a moment later:
        // this one file, and its folder if nothing else is in it.
        let line = format!("/C ping -n 4 127.0.0.1 >nul & del /q \"{}\" & rmdir \"{}\"", to.display(), home().display());
        Command::new("cmd.exe").raw_arg(line).current_dir(std::env::temp_dir()).creation_flags(CREATE_NO_WINDOW.0).spawn().map_err(wrong)?;
    } else {
        let _ = std::fs::remove_file(&to);
        let _ = std::fs::remove_dir(home());
    }
    Ok(())
}

pub fn failed(e: &Error) {
    if std::env::var_os("LEDGE_TEST").is_some() {
        return eprintln!("{e}");
    }
    unsafe {
        MessageBoxW(None, &HSTRING::from(e.message()), w!("Ledge"), MB_OK | MB_ICONERROR);
    }
}

// Claude Code tells its status line command how much of the limits is used. Being that command
// is the documented way to know, and needs no access to the user's account.

const FLAG: &str = "--claude-statusline";

fn claude_settings() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|| folder("USERPROFILE", ".claude")).join("settings.json")
}
/// The status line the user had before, which keeps working.
fn earlier_line() -> PathBuf {
    util::data_dir().join("claude-line.txt")
}
fn read_settings() -> Result<serde_json::Map<String, serde_json::Value>, String> {
    let p = claude_settings();
    match std::fs::read_to_string(&p) {
        Ok(t) if t.trim().is_empty() => Ok(Default::default()),
        Ok(t) => match serde_json::from_str(t.trim_start_matches('\u{feff}')) {
            Ok(serde_json::Value::Object(m)) => Ok(m),
            // Better not to touch a file we do not understand.
            _ => Err(format!("{}: {}", tr("This file cannot be read"), p.display())),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
        Err(e) => Err(e.to_string()),
    }
}
fn write_settings(m: serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
    let text = serde_json::to_string_pretty(&serde_json::Value::Object(m)).map_err(|e| e.to_string())?;
    write_atomic(&claude_settings(), (text + "\n").as_bytes()).map_err(|e| e.to_string())
}
fn line_of(m: &serde_json::Map<String, serde_json::Value>) -> Option<&str> {
    m.get("statusLine")?.get("command")?.as_str()
}
/// Called only when the user asks for it.
pub fn claude_setup() -> Result<(), String> {
    let mut m = read_settings()?;
    let p = claude_settings();
    if !p.parent().is_some_and(|d| d.is_dir()) && !on_path(&["claude.exe", "claude.cmd"]) {
        return Err(tr("Claude Code was not found on this computer").into());
    }
    match line_of(&m) {
        Some(c) if c.contains(FLAG) => {}
        Some(c) => write_atomic(&earlier_line(), c.as_bytes()).map_err(|e| e.to_string())?,
        None => {
            let _ = std::fs::remove_file(earlier_line());
        }
    }
    let copy = p.with_extension("json.before-ledge");
    if p.exists() && !copy.exists() {
        std::fs::copy(&p, &copy).map_err(|e| e.to_string())?;
    }
    // Runs in whatever shell Claude Code uses: forward slashes work in all of them.
    let path = util::short_path(&exe()).replace('\\', "/");
    let path = if path.contains(' ') { format!("\"{path}\"") } else { path };
    let mut line = m.get("statusLine").and_then(|l| l.as_object()).cloned().unwrap_or_default();
    line.insert("type".into(), "command".into());
    line.insert("command".into(), format!("{path} {FLAG}").into());
    m.insert("statusLine".into(), line.into());
    write_settings(m)
}
fn claude_undo() -> Result<(), String> {
    let mut m = read_settings()?;
    if !line_of(&m).is_some_and(|c| c.contains(FLAG)) {
        return Ok(());
    }
    match std::fs::read_to_string(earlier_line()) {
        Ok(c) => m["statusLine"]["command"] = c.into(),
        Err(_) => {
            m.shift_remove("statusLine");
        }
    }
    write_settings(m)
}

/// Windows would look in its own folder first and find the `bash` of its Linux subsystem there.
fn git_bash() -> Option<PathBuf> {
    let windows = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into()).to_lowercase();
    let path = std::env::var_os("PATH")?;
    let told = std::env::var_os("CLAUDE_CODE_GIT_BASH_PATH").map(PathBuf::from);
    let found = std::env::split_paths(&path).filter(|d| {
        let d = d.to_string_lossy().to_lowercase();
        !d.starts_with(&windows) && !d.contains("windowsapps")
    });
    told.into_iter().chain(found.map(|d| d.join("bash.exe"))).find(|p| p.is_file())
}

/// The status line itself: remember the limits, then print what the user's own line prints.
pub fn claude_line() {
    let mut json = String::new();
    let _ = std::io::stdin().read_to_string(&mut json);
    let plan = ledge_core::usage::claude(&json, util::now());
    if plan.is_some() {
        let _ = write_atomic(&crate::jobs::claude_file(), json.as_bytes());
    }
    if let Ok(line) = std::fs::read_to_string(earlier_line()) {
        let bash = (std::env::var_os("MSYSTEM").is_some() || std::env::var_os("SHELL").is_some()).then(git_bash).flatten();
        let args = if bash.is_some() { &["-c"][..] } else { &["-NoProfile", "-Command"][..] };
        let mut c = Command::new(bash.unwrap_or("powershell.exe".into()));
        c.args(args).arg(line).stdin(Stdio::piped()).creation_flags(CREATE_NO_WINDOW.0);
        if let Ok(mut p) = c.spawn() {
            if let Some(mut i) = p.stdin.take() {
                let _ = i.write_all(json.as_bytes());
            }
            let _ = p.wait();
            return;
        }
    }
    let v: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
    let ai = ledge_core::config::Config::load(&crate::app::file("config.toml")).ai;
    let left = if ai.count == ledge_core::config::Count::Left { " left" } else { "" };
    let mut out = v.pointer("/model/display_name").and_then(|m| m.as_str()).unwrap_or("Claude").to_string();
    for w in plan.iter().flat_map(|p| &p.windows) {
        out += &format!(" · {} {:.0}%{left}", if w.length < 86400 { "5h" } else { "7d" }, ai.shown(w.used / 100.0) * 100.0);
    }
    println!("{out}");
}

// Coding-agent hooks: OpenCode and Antigravity tell Ledge what they are doing
// by running `ledge --agent-hook <tool> <event>`, which writes one small
// event file per session. Connecting is always a two-step the user
// confirms: preview the change, then apply it. The config file is backed
// up first and written atomically; disconnect removes only Ledge's own
// entries, including the old Antigravity PreToolUse registration. Claude
// Code above is untouched by all of this; its detection reads the status
// line entry, and `--agent-hook claude` works if hooks are ever registered.

use ledge_core::hooks::{self, Detect, Tool};

fn opencode_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("LEDGE_OPENCODE_HOME") {
        return p.into();
    }
    if let Some(p) = std::env::var_os("OPENCODE_CONFIG_DIR").filter(|p| !p.is_empty()) {
        return p.into();
    }
    match std::env::var_os("XDG_CONFIG_HOME") {
        Some(p) if !p.is_empty() => PathBuf::from(p).join("opencode"),
        _ => folder("USERPROFILE", r".config\opencode"),
    }
}
fn antigravity_hooks() -> PathBuf {
    if let Some(p) = std::env::var_os("LEDGE_ANTIGRAVITY_HOOKS") {
        return p.into();
    }
    folder("USERPROFILE", r".gemini\config\hooks.json")
}
fn hook_config(tool: Tool) -> PathBuf {
    match tool {
        Tool::OpenCode => opencode_dir().join("opencode.json"),
        Tool::Antigravity => antigravity_hooks(),
    }
}
fn opencode_plugin_file() -> PathBuf {
    opencode_dir().join("plugins").join("ledge.js")
}
/// Where the event files land: `%LOCALAPPDATA%\Ledge\agents\`, one
/// `<source>-<hash(session)>.json` per session (design 5.3).
pub fn agents_dir() -> PathBuf {
    util::data_dir().join("agents")
}
fn read_opt(p: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(p) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", p.display())),
    }
}
fn hook_command(tool: Tool) -> String {
    // Antigravity runs hooks through cmd.exe on Windows; forward slashes and
    // quotes around a spaced path work there.
    let path = util::short_path(&exe()).replace('\\', "/");
    let path = if path.contains(' ') { format!("\"{path}\"") } else { path };
    format!("{path} --agent-hook {}", tool.id())
}
/// The config text after connecting or disconnecting, without writing it.
fn hook_after(tool: Tool, connect: bool) -> Result<Option<String>, String> {
    let p = hook_config(tool);
    let before = read_opt(&p)?;
    let bad = |e: String| format!("{}: {e}. {}", p.display(), tr("Nothing was changed."));
    match (tool, connect) {
        (Tool::OpenCode, true) => {
            let plugin = opencode_plugin_file().to_string_lossy().replace('\\', "/");
            hooks::opencode_connect(before.as_deref(), &plugin).map(Some).map_err(bad)
        }
        (Tool::OpenCode, false) => match before {
            Some(t) => hooks::opencode_disconnect(&t).map_err(bad),
            None => Ok(None),
        },
        (Tool::Antigravity, true) => hooks::antigravity_connect(before.as_deref(), &hook_command(tool)).map(Some).map_err(bad),
        (Tool::Antigravity, false) => match before {
            Some(t) => hooks::antigravity_disconnect(&t).map_err(bad),
            None => Ok(None),
        },
    }
}

/// Is a program of one of these names on `PATH`? Existence only: detection
/// never executes a found program (design 5.1) — a malicious binary on
/// `PATH` must not run because Settings opened. This is separate from
/// 9Router detection, which only runs `--version` after the user asks.
fn on_path(names: &[&str]) -> bool {
    let Some(path) = std::env::var_os("PATH") else { return false };
    std::env::split_paths(&path).any(|dir| names.iter().any(|name| dir.join(name).is_file()))
}

/// The spellings of this copy's path a hook may hold: as written, and the
/// short form used when the path has spaces.
fn exe_spellings() -> Vec<String> {
    let long = exe().to_string_lossy().into_owned();
    let short = util::short_path(&exe());
    if short == long {
        vec![long]
    } else {
        vec![long, short]
    }
}

/// How one coding agent stands here. Read-only: files, folders and `PATH`
/// existence only. A connected or stale Ledge entry is itself proof the
/// tool was here, so `NotFound` only replaces a plain `Found`.
fn detect(found: bool, state: Detect) -> Detect {
    if !found && state == Detect::Found {
        Detect::NotFound
    } else {
        state
    }
}

pub fn claude_detect() -> Detect {
    let found = on_path(&["claude.exe", "claude.cmd"]) || claude_settings().parent().is_some_and(|d| d.is_dir());
    let text = read_opt(&claude_settings()).ok().flatten();
    let exes = exe_spellings();
    detect(found, hooks::claude_state(text.as_deref(), &exes.iter().map(String::as_str).collect::<Vec<_>>()))
}
pub fn hook_detect(tool: Tool) -> Detect {
    let exes = exe_spellings();
    let exes: Vec<&str> = exes.iter().map(String::as_str).collect();
    match tool {
        Tool::OpenCode => {
            let found = on_path(&["opencode.exe", "opencode.cmd", "opencode.bat", "opencode"]) || opencode_dir().is_dir() || opencode_info().is_some();
            let config = read_opt(&hook_config(tool)).ok().flatten();
            let plugin = std::fs::read_to_string(opencode_plugin_file()).ok();
            detect(found, hooks::opencode_state(config.as_deref(), plugin.as_deref(), &exes))
        }
        Tool::Antigravity => {
            let found = on_path(&["agy.exe", "agy.cmd", "agy.bat", "agy"]) || folder("USERPROFILE", r".gemini\antigravity-cli").is_dir() || antigravity_hooks().is_file();
            let text = read_opt(&hook_config(tool)).ok().flatten();
            detect(found, hooks::antigravity_state(text.as_deref(), &exes))
        }
    }
}

/// OpenCode, detected read-only: the program on `PATH` or in a usual
/// install place, else its config folder. The version comes from a
/// `package.json` that names OpenCode itself (the global npm packages,
/// or one beside the program) — OpenCode is never executed to ask, so a
/// found binary cannot run just because Settings opened. `None` is a
/// plain not-detected, shown with the official install link.
pub fn opencode_info() -> Option<ledge_core::router::OpenCodeInfo> {
    let mut programs: Vec<PathBuf> = vec![];
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for name in ["opencode.exe", "opencode.cmd", "opencode.bat", "opencode"] {
                programs.push(dir.join(name));
            }
        }
    }
    programs.push(folder("APPDATA", r"npm\opencode.cmd"));
    programs.push(folder("LOCALAPPDATA", r"Programs\opencode\opencode.exe"));
    programs.push(folder("USERPROFILE", r".opencode\bin\opencode.exe"));
    programs.push(folder("USERPROFILE", r"scoop\shims\opencode.exe"));
    let program = programs.into_iter().find(|p| p.is_file());
    let path = match &program {
        Some(p) => p.clone(),
        None if opencode_dir().is_dir() => opencode_dir(),
        None => return None,
    };
    // Version, from files only. The name check inside `package_version`
    // keeps a plugin's package.json from posing as OpenCode's own.
    let mut packages: Vec<PathBuf> =
        vec![folder("APPDATA", r"npm\node_modules\opencode-ai\package.json"), folder("APPDATA", r"npm\node_modules\@opencode\cli\package.json"), opencode_dir().join("package.json")];
    if let Some(dir) = program.as_ref().and_then(|p| p.parent()) {
        packages.push(dir.join("node_modules").join("opencode-ai").join("package.json"));
        packages.push(dir.join("node_modules").join("@opencode").join("cli").join("package.json"));
        packages.push(dir.join("package.json"));
    }
    let version = packages.iter().find_map(|p| {
        let text = std::fs::read_to_string(p).ok()?;
        ledge_core::router::package_version(&text, &["opencode-ai", "@opencode/cli", "opencode"])
    });
    Some(ledge_core::router::OpenCodeInfo { path: path.to_string_lossy().into_owned(), version })
}

/// Where Codex keeps its files. `CODEX_HOME` wins, as Codex itself does.
pub fn codex_home() -> PathBuf {
    std::env::var_os("CODEX_HOME").filter(|p| !p.is_empty()).map(PathBuf::from).unwrap_or_else(|| folder("USERPROFILE", ".codex"))
}

/// Codex, read-only: the program on `PATH` or its home folder, and
/// whether a hook in `hooks.json` / `config.toml` already calls this
/// copy of Ledge. Ledge never writes Codex's files and never reads
/// `auth.json`; connecting stays the user's own edit, and the panel
/// only reports how it stands.
pub fn codex_detect() -> Detect {
    let home = codex_home();
    let found = on_path(&["codex.exe", "codex.cmd", "codex.bat", "codex"]) || home.is_dir();
    let hooks = read_opt(&home.join("hooks.json")).ok().flatten();
    let config = read_opt(&home.join("config.toml")).ok().flatten();
    let exes = exe_spellings();
    let exes: Vec<&str> = exes.iter().map(String::as_str).collect();
    detect(found, hooks::codex_state(hooks.as_deref(), config.as_deref(), &exes))
}

/// Look again at all of them, for the Settings rows and the AI panel.
pub fn refresh_detect(st: &mut crate::state::State) {
    st.claude_detect = claude_detect();
    st.codex_detect = codex_detect();
    st.opencode_detect = hook_detect(Tool::OpenCode);
    st.opencode_info = opencode_info();
    st.antigravity_detect = hook_detect(Tool::Antigravity);
    st.router.opencode_model = router_opencode_model();
    st.limits_checked = util::now();
    // Detail for the AI limits hover cards: version and where found,
    // from files only (npm package.json, config folders). A tool that
    // left no version file shows no version, never a guessed one.
    let npm_version = |rel: &str, names: &[&str]| -> Option<String> {
        let text = std::fs::read_to_string(folder("APPDATA", &format!(r"npm\node_modules\{rel}\package.json"))).ok()?;
        ledge_core::router::package_version(&text, names)
    };
    let mut detail = std::collections::BTreeMap::new();
    if let Some(v) = npm_version(r"@anthropic-ai\claude-code", &["@anthropic-ai/claude-code"]) {
        detail.insert("claude", format!("{} {v}", tr("version")));
    }
    if let Some(v) = npm_version(r"@openai\codex", &["@openai/codex"]) {
        detail.insert("codex", format!("{} {v} · {}", tr("version"), codex_home().display()));
    }
    if let Some(info) = &st.opencode_info {
        let v = info.version.as_ref().map(|v| format!("{} {v} · ", tr("version"))).unwrap_or_default();
        detail.insert("opencode", format!("{v}{}", info.path));
    }
    if antigravity_hooks().is_file() {
        detail.insert("antigravity", antigravity_hooks().display().to_string());
    }
    st.agent_detail = detail;
}

/// The last thing a connected agent reported, in plain words, if anything:
/// its newest session event, ageing a stale `Working` to idle.
pub fn hook_status(tool: Tool) -> Option<String> {
    agent_status(tool.id())
}

/// The same, by source name, for Claude Code and Codex too.
pub fn agent_status(source: &str) -> Option<String> {
    let now = util::now();
    let latest = ledge_platform::agents::read_events(&agents_dir(), now).into_iter().filter(|a| a.source == source).max_by_key(|a| a.since)?;
    let word = match latest.phase_now(now) {
        ledge_core::agents::Phase::Working => tr("working"),
        ledge_core::agents::Phase::Approval | ledge_core::agents::Phase::Question => tr("needs you"),
        ledge_core::agents::Phase::Done => tr("done"),
        ledge_core::agents::Phase::Failed => tr("failed"),
        ledge_core::agents::Phase::Idle => tr("idle"),
    };
    Some(word.into())
}

/// Step one: show exactly what would change. Nothing is written.
pub fn hook_preview(tool: Tool, connect: bool) -> Result<String, String> {
    let p = hook_config(tool);
    let before = read_opt(&p)?.unwrap_or_default();
    let after = hook_after(tool, connect)?;
    let mut out = format!("{}\n{}", p.display(), hooks::diff_preview(&before, after.as_deref().unwrap_or(&before)));
    if tool == Tool::OpenCode {
        out += &format!("\n{} {}", if connect { tr("Also writes the plugin file:") } else { tr("Also removes the plugin file:") }, opencode_plugin_file().display());
    }
    out += &format!("\n{}", tr("A backup of the file is kept beside it before anything is written."));
    Ok(out)
}

fn stamp() -> String {
    let secs = util::local_now();
    let d = ledge_core::date::Date::of(secs);
    let t = secs.rem_euclid(86400);
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", d.y, d.m, d.d, t / 3600, t % 3600 / 60, t % 60)
}
/// Copy `p` to its backup name before we change it. No file, no backup.
fn back_up(p: &Path) -> Result<(), String> {
    if !p.exists() {
        return Ok(());
    }
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let to = p.with_file_name(hooks::backup_name(&name, &stamp()));
    std::fs::copy(p, &to).map_err(|e| format!("{}: {e}", to.display()))?;
    Ok(())
}

/// Step two: apply what the preview showed.
pub fn hook_apply(tool: Tool, connect: bool) -> Result<(), String> {
    let p = hook_config(tool);
    if connect {
        // Connecting a program that is not installed would only litter the
        // profile. Detection is existence only, never running it.
        let overridden = std::env::var_os("LEDGE_OPENCODE_HOME").is_some() || std::env::var_os("LEDGE_ANTIGRAVITY_HOOKS").is_some();
        if !overridden && hook_detect(tool) == Detect::NotFound {
            return Err(format!("{} {}", tool.name(), tr("was not found on this computer")));
        }
    }
    // Refuse to overwrite a plugin file that is not ours, before any write.
    let plugin = opencode_plugin_file();
    if tool == Tool::OpenCode && connect {
        if let Ok(js) = std::fs::read_to_string(&plugin) {
            if !js.contains(hooks::PLUGIN_MARKER) {
                return Err(format!("{}: {}", plugin.display(), tr("already exists and is not Ledge's, so it was left alone")));
            }
        }
    }
    let after = hook_after(tool, connect)?;
    if let Some(text) = after {
        back_up(&p)?;
        write_atomic(&p, text.as_bytes()).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    if tool == Tool::OpenCode {
        if connect {
            let exe_path = exe().to_string_lossy().into_owned();
            write_atomic(&plugin, hooks::opencode_plugin(&exe_path).as_bytes()).map_err(|e| format!("{}: {e}", plugin.display()))?;
        } else if std::fs::read_to_string(&plugin).is_ok_and(|js| js.contains(hooks::PLUGIN_MARKER)) {
            let _ = std::fs::remove_file(&plugin);
        }
    }
    // The one-file-per-tool status of earlier installs is gone for good.
    let _ = std::fs::remove_file(agents_dir().join(format!("{}.json", tool.id())));
    if !connect {
        // Its sessions stop reporting here; their event files go too, so
        // the pill does not keep a ghost.
        if let Ok(entries) = std::fs::read_dir(agents_dir()) {
            for e in entries.flatten() {
                if e.file_name().to_string_lossy().starts_with(&format!("{}-", tool.id())) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
    }
    Ok(())
}

// 9Router in OpenCode (design 6.2): provider.9router in opencode.json,
// pointing at 127.0.0.1:20128 with the key left as the {env:NINEROUTER_KEY}
// placeholder. Same rules as the hooks above: preview first, back the file
// up, write atomically, refuse a file that is not valid JSON, and restore
// removes only that provider. Claude Code is never touched here.

/// The model OpenCode currently uses through Ledge's 9Router provider,
/// read from the file itself; `None` when it is not applied.
pub fn router_opencode_model() -> Option<String> {
    let text = read_opt(&hook_config(Tool::OpenCode)).ok().flatten();
    ledge_core::router::opencode_applied(text.as_deref())
}

/// Step one: the exact change applying `model` to OpenCode would make.
/// Nothing is written; an unreadable file is an error, shown as such.
pub fn router_opencode_preview(model: &str) -> Result<String, String> {
    let p = hook_config(Tool::OpenCode);
    let before = read_opt(&p)?;
    let diff = ledge_core::router::opencode_diff(before.as_deref(), model).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(format!(
        "{}\n{diff}\n{}\n{}",
        p.display(),
        tr("A backup of the file is kept beside it before anything is written."),
        tr("The key is written only as {env:NINEROUTER_KEY}. The real key stays in your environment; Ledge never stores it.")
    ))
}

/// Step two: apply what the preview showed. Returns what provider.9router
/// was before (secrets already stripped), for Restore.
pub fn router_opencode_apply(model: &str) -> Result<ledge_core::router::OpenCodePrevious, String> {
    let p = hook_config(Tool::OpenCode);
    let before = read_opt(&p)?;
    let merged = ledge_core::router::opencode_merge(before.as_deref(), model).map_err(|e| format!("{}: {e}. {}", p.display(), tr("Nothing was changed.")))?;
    back_up(&p)?;
    write_atomic(&p, merged.text.as_bytes()).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(merged.previous)
}

/// Restore: put the previous provider.9router back, or remove Ledge's when
/// there was none. Backed up and written atomically, like applying.
pub fn router_opencode_restore(previous: Option<&ledge_core::router::OpenCodePrevious>) -> Result<(), String> {
    let p = hook_config(Tool::OpenCode);
    let before = read_opt(&p)?.ok_or_else(|| format!("{}: {}", p.display(), tr("There is no opencode.json to restore.")))?;
    let after = ledge_core::router::opencode_remove(&before, previous).map_err(|e| format!("{}: {e}. {}", p.display(), tr("Nothing was changed.")))?;
    match after {
        Some(text) => {
            back_up(&p)?;
            write_atomic(&p, text.as_bytes()).map_err(|e| format!("{}: {e}", p.display()))
        }
        None => Err(tr("OpenCode has no 9Router provider to restore.").into()),
    }
}

/// The hook itself, run by the coding agent: write this session's event
/// file (or remove it when the session ends), answer with an empty
/// decision, and always succeed. A hook must never block the agent, so
/// every failure here is silent and the exit code stays 0. Only the folder,
/// session id and phase are kept — never prompts or tool arguments.
pub fn agent_hook(source: &str, event: &str) {
    if !matches!(source, "claude" | "codex" | "opencode" | "antigravity") {
        return;
    }
    let mut input = String::new();
    let _ = std::io::stdin().take(64 * 1024).read_to_string(&mut input);
    let v: serde_json::Value = serde_json::from_str(&input).unwrap_or_default();
    let field = |names: &[&str]| names.iter().find_map(|n| v[*n].as_str()).unwrap_or("").to_string();
    let cwd = {
        let c = field(&["cwd", "directory", "workspace_path"]);
        if c.is_empty() {
            v["workspacePaths"][0].as_str().unwrap_or("").to_string()
        } else {
            c
        }
    };
    let session = field(&["session_id", "sessionId", "sessionID", "conversationId", "conversation_id", "session"]);
    let status = field(&["status", "notification_type"]);
    let file = agents_dir().join(ledge_core::agents::event_file_name(source, &session, &cwd));
    match ledge_core::agents::event_outcome(event, (!status.is_empty()).then_some(status.as_str())) {
        ledge_core::agents::EventOutcome::Remove => {
            let _ = std::fs::remove_file(&file);
        }
        ledge_core::agents::EventOutcome::Shows(_) => {
            // The window this session works in; keep the recorded one when
            // this event cannot find it, so the click target stays stable.
            let mut window = ledge_platform::agents::parent_window() as i64;
            if window == 0 {
                if let Ok(old) = std::fs::read_to_string(&file) {
                    if let Some(a) = ledge_core::agents::parse_event(&old, util::now()) {
                        window = a.window;
                    }
                }
            }
            if let Some(text) = hooks::event_json(source, event, (!status.is_empty()).then_some(status.as_str()), &cwd, &session, util::now(), window) {
                let _ = write_atomic(&file, text.as_bytes());
            }
        }
        ledge_core::agents::EventOutcome::Ignore => {}
    }
    // Antigravity reads a decision from stdout; empty means "allow".
    println!("{{}}");
}
