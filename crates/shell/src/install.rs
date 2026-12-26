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
pub fn claude_ready() -> bool {
    read_settings().is_ok_and(|m| line_of(&m).is_some_and(|c| c.contains(FLAG)))
}
/// Called only when the user asks for it.
pub fn claude_setup() -> Result<(), String> {
    let mut m = read_settings()?;
    let p = claude_settings();
    if !p.parent().is_some_and(|d| d.is_dir()) {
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
// by running `ledge --agent-hook <tool> <event>`. Connecting is always a
// two-step the user confirms: preview the change, then apply it. The config
// file is backed up first and written atomically; disconnect removes only
// Ledge's own entry. Claude Code above is untouched by all of this.

use ledge_core::hooks::{self, Tool};

fn opencode_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("LEDGE_OPENCODE_HOME") {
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
/// Where the status files land: `%LOCALAPPDATA%\Ledge\agents\<tool>.json`.
fn agent_status_file(tool: Tool) -> PathBuf {
    util::data_dir().join("agents").join(format!("{}.json", tool.id()))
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

pub fn hook_connected(tool: Tool) -> bool {
    let Ok(Some(text)) = read_opt(&hook_config(tool)) else { return false };
    match tool {
        Tool::OpenCode => hooks::opencode_connected(&text) && std::fs::read_to_string(opencode_plugin_file()).is_ok_and(|js| js.contains(hooks::PLUGIN_MARKER)),
        Tool::Antigravity => hooks::antigravity_connected(&text),
    }
}

/// The last thing a connected agent reported, in plain words, if anything.
pub fn hook_status(tool: Tool) -> Option<String> {
    let text = std::fs::read_to_string(agent_status_file(tool)).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let phase = v["phase"].as_str()?;
    let word = match phase {
        "working" => tr("working"),
        "needs-you" => tr("needs you"),
        "done" => tr("done"),
        "failed" => tr("failed"),
        _ => phase,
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
        // The tool's own folder must exist: connecting a program that is not
        // installed would only litter the profile.
        let home = match tool {
            Tool::OpenCode => opencode_dir(),
            Tool::Antigravity => folder("USERPROFILE", ".gemini"),
        };
        if std::env::var_os("LEDGE_OPENCODE_HOME").is_none() && std::env::var_os("LEDGE_ANTIGRAVITY_HOOKS").is_none() && !home.is_dir() {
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
    Ok(())
}

/// The hook itself, run by the coding agent: remember the state, answer with
/// an empty decision, and always succeed. A hook must never block the agent,
/// so every failure here is silent and the exit code stays 0.
pub fn agent_hook(tool_id: &str, event: &str) {
    let Some(tool) = Tool::from_id(tool_id) else { return };
    let mut input = String::new();
    let _ = std::io::stdin().take(64 * 1024).read_to_string(&mut input);
    let v: serde_json::Value = serde_json::from_str(&input).unwrap_or_default();
    let cwd = v["cwd"].as_str().or_else(|| v["workspacePaths"][0].as_str()).unwrap_or("").to_string();
    let session = v["conversationId"].as_str().or_else(|| v["sessionID"].as_str()).unwrap_or("").to_string();
    let text = hooks::status_json(tool, event, &cwd, &session, util::now());
    let _ = write_atomic(&agent_status_file(tool), text.as_bytes());
    // Antigravity reads a decision from stdout; empty means "allow".
    println!("{{}}");
}
