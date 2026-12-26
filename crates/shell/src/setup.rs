//! Installing local voice models and coding tools from Settings.
//! Consent first: the row shows the exact downloads or the exact command,
//! and only the Install now press starts anything. Downloads land in a
//! staging folder, are checked by size and checksum where the source
//! publishes them, and are moved into place whole; a cancel or a failure
//! removes the partial work and puts the settings back as they were.
//! Every step is written to install.log in the data folder. No key or
//! token is ever read here, and 9Router is installed but never started:
//! its own consent flow still decides that.
use crate::app::App;
use crate::jobs::{Link, Msg};
use crate::state::Field;
use crate::views::topic;
use ledge_core::agent::AgentCfg;
use ledge_core::edit::TextBox;
use ledge_core::i18n::tr;
use ledge_core::setup::{configure, human_bytes, kokoro_command, safe_entry, whisper_command, Download, Item, Kind, Phase};
use ledge_platform as os;
use ledge_platform::util::{data_dir, sha256_file, thread};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

pub struct Outcome {
    pub detail: String,
    /// The command to put in the voice fields, for voice items.
    pub command: Option<String>,
}
pub struct Fail {
    pub error: String,
    pub next: String,
    pub cancelled: bool,
}
impl Fail {
    fn new(error: String, next: &str) -> Fail {
        Fail { error, next: next.to_string(), cancelled: false }
    }
    fn cancelled() -> Fail {
        Fail { error: tr("Cancelled. The partial download was removed.").into(), next: tr("Press Install to try again.").into(), cancelled: true }
    }
}
type Done = Result<Outcome, Fail>;

// ---------- Where managed installs live ----------

fn tools_dir() -> PathBuf {
    data_dir().join("tools")
}
fn models_dir() -> PathBuf {
    data_dir().join("models")
}
pub fn log_file() -> PathBuf {
    data_dir().join("install.log")
}
fn model_path(item: Item) -> PathBuf {
    models_dir().join(item.model_file().unwrap_or(""))
}
fn kokoro_dir() -> PathBuf {
    models_dir().join("kokoro-en-v0_19")
}
/// Find one program by name under a managed folder, a few levels deep:
/// archive layouts put it in Release/ or bin/, and the walk does not care.
fn find_program(root: &Path, name: &str, depth: u32) -> Option<PathBuf> {
    if depth == 0 {
        return None;
    }
    let entries = std::fs::read_dir(root).ok()?;
    let mut dirs = vec![];
    for e in entries.flatten() {
        let p = e.path();
        if p.is_file() && p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name)) {
            return Some(p);
        }
        if p.is_dir() {
            dirs.push(p);
        }
    }
    dirs.iter().find_map(|d| find_program(d, name, depth - 1))
}
fn whisper_program() -> Option<PathBuf> {
    find_program(&tools_dir().join("whisper"), "whisper-cli.exe", 4)
}
fn sherpa_program() -> Option<PathBuf> {
    find_program(&tools_dir().join("sherpa-onnx"), "sherpa-onnx-offline-tts.exe", 4)
}
/// Ledge's own portable runtimes, used when winget is missing. They are
/// added to PATH only for programs Ledge starts; the system PATH and
/// the user's own terminals are never changed.
pub fn runtime_dir(item: Item) -> PathBuf {
    tools_dir().join(match item {
        Item::Node => "node",
        _ => "python",
    })
}
pub fn runtime_program(item: Item) -> Option<PathBuf> {
    let name = match item {
        Item::Node => "node.exe",
        _ => "python.exe",
    };
    find_program(&runtime_dir(item), name, 3)
}
/// PATH for a child Ledge starts: portable runtimes first, then the
/// inherited PATH unchanged.
pub fn child_path() -> std::ffi::OsString {
    let mut dirs: Vec<PathBuf> = [Item::Node, Item::Python].iter().filter_map(|i| runtime_program(*i)).filter_map(|p| p.parent().map(|d| d.to_path_buf())).collect();
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    std::env::join_paths(dirs).unwrap_or_default()
}
fn kokoro_ready(dir: &Path) -> bool {
    ["model.onnx", "voices.bin", "tokens.txt"].iter().all(|f| std::fs::metadata(dir.join(f)).map(|m| m.len() > 0).unwrap_or(false)) && dir.join("espeak-ng-data").is_dir()
}
fn file_size(p: &Path) -> Option<u64> {
    std::fs::metadata(p).ok().map(|m| m.len())
}

// ---------- Detection (read-only) ----------

fn folder(var: &str, rest: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(var).unwrap_or_default()).join(rest)
}
pub(crate) fn find_on_path(names: &[&str]) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = [Item::Node, Item::Python].iter().filter_map(|i| runtime_program(*i)).filter_map(|p| p.parent().map(|d| d.to_path_buf())).collect();
    dirs.extend(std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default());
    dirs.push(folder("APPDATA", "npm"));
    dirs.push(folder("USERPROFILE", r".local\bin"));
    dirs.push(folder("USERPROFILE", r"scoop\shims"));
    dirs.iter().find_map(|d| names.iter().map(|n| d.join(n)).find(|p| p.is_file()))
}
fn package_version(item: Item) -> Option<String> {
    let package = item.package()?;
    let mut names = vec![package];
    if item == Item::OpenCode {
        names = vec!["opencode-ai", "@opencode/cli", "opencode"];
    }
    let rel = package.replace('/', "\\");
    let candidates = [folder("APPDATA", &format!(r"npm\node_modules\{rel}\package.json"))];
    candidates.iter().find_map(|p| {
        let text = std::fs::read_to_string(p).ok()?;
        ledge_core::router::package_version(&text, &names)
    })
}

/// Is this item here, and where? Files and PATH only; nothing is run.
/// 9Router is answered from its own detection, which the caller keeps
/// fresh, because reading its version may run `9router --version`.
pub fn detect(item: Item, router: Option<&os::router::Found>, router_checked: bool) -> Phase {
    match item {
        Item::WhisperTiny | Item::WhisperBase | Item::WhisperSmall => {
            let model = model_path(item);
            let want = item.downloads()[1].bytes;
            let have_model = file_size(&model).is_some_and(|n| want.is_none_or(|w| n == w));
            match (whisper_program(), have_model) {
                (Some(program), true) => Phase::Installed(format!("{} · {}", tr("Installed by Ledge"), program.display())),
                (None, true) => Phase::Missing,
                _ => Phase::Missing,
            }
        }
        Item::Kokoro => match (sherpa_program(), kokoro_ready(&kokoro_dir())) {
            (Some(program), true) => Phase::Installed(format!("{} · {}", tr("Installed by Ledge"), program.display())),
            _ => Phase::Missing,
        },
        Item::Router => match router {
            Some(found) if found.installed => {
                let version = found.version.map(ledge_core::router::version_text).unwrap_or_else(|| tr("unknown").into());
                Phase::Installed(format!("{} · {} {version}", found.path, tr("version")))
            }
            _ if router_checked => Phase::Missing,
            _ => Phase::Unknown,
        },
        Item::OpenCode | Item::Codex | Item::Claude | Item::Node | Item::Python => match runtime_program(item).or_else(|| find_on_path(item.programs())) {
            Some(program) => {
                let version = package_version(item).map(|v| format!(" · {} {v}", tr("version"))).unwrap_or_default();
                Phase::Installed(format!("{}{version}", program.display()))
            }
            None => Phase::Missing,
        },
    }
}

/// The command an installed voice item should be configured with, when
/// its program and model are both really there.
pub fn managed_command(item: Item) -> Option<String> {
    match item {
        Item::WhisperTiny | Item::WhisperBase | Item::WhisperSmall => {
            let program = whisper_program()?;
            let model = model_path(item);
            model.is_file().then(|| whisper_command(&program.to_string_lossy(), &model.to_string_lossy()))
        }
        Item::Kokoro => {
            let program = sherpa_program()?;
            kokoro_ready(&kokoro_dir()).then(|| kokoro_command(&program.to_string_lossy(), &kokoro_dir().to_string_lossy()))
        }
        _ => None,
    }
}

// ---------- The install log ----------

fn stamp() -> String {
    let secs = os::util::local_now();
    let d = ledge_core::date::Date::of(secs);
    let t = secs.rem_euclid(86400);
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", d.y, d.m, d.d, t / 3600, t % 3600 / 60, t % 60)
}
fn log(link: &Link, line: &str) {
    let line = format!("[{}] {line}", stamp());
    let file = log_file();
    if file_size(&file).is_some_and(|n| n > 1_000_000) {
        let _ = std::fs::rename(&file, data_dir().join("install.log.old"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&file) {
        let _ = writeln!(f, "{line}");
    }
    link.send(Msg::SetupLog(line));
}

// ---------- Running a fixed command, cancellable ----------

fn run_cancellable(link: &Link, item: Item, program: &Path, args: &[String], cancel: &AtomicBool, limit: Duration, stage: &str) -> Result<Vec<String>, Fail> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("PATH", child_path())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .map_err(|e| Fail::new(format!("{} {} ({e}).", tr("The program could not be started:"), program.display()), tr("Check the install log, then retry.")))?;
    let pid = child.id();
    // Both pipes are drained on their own threads, so a chatty npm can
    // never block on a full pipe while we wait.
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    for pipe in [child.stdout.take().map(|p| Box::new(p) as Box<dyn std::io::Read + Send>), child.stderr.take().map(|p| Box::new(p) as Box<dyn std::io::Read + Send>)].into_iter().flatten() {
        {
            let tx = tx.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                    let _ = tx.send(line);
                }
            });
        }
    }
    drop(tx);
    let started = Instant::now();
    let mut lines: Vec<String> = vec![];
    let status = loop {
        while let Ok(line) = rx.try_recv() {
            let line = line.trim().to_string();
            if !line.is_empty() {
                log(link, &format!("{}: {line}", item.id()));
                link.send(Msg::SetupProgress(item, format!("{stage} {}", line.chars().take(90).collect::<String>()), 0, None));
                lines.push(line);
            }
        }
        if cancel.load(SeqCst) {
            kill_tree(pid);
            let _ = child.kill();
            let _ = child.wait();
            return Err(Fail::cancelled());
        }
        if started.elapsed() > limit {
            kill_tree(pid);
            let _ = child.kill();
            let _ = child.wait();
            return Err(Fail::new(
                format!("{} {} {} {}.", stage, tr("did not finish in"), limit.as_secs() / 60, tr("minutes and was stopped")),
                tr("Check the connection and the install log, then retry."),
            ));
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(Duration::from_millis(80)),
            Err(e) => return Err(Fail::new(format!("{stage} ({e})."), tr("Check the install log, then retry."))),
        }
    };
    while let Ok(line) = rx.try_recv() {
        let line = line.trim().to_string();
        if !line.is_empty() {
            log(link, &format!("{}: {line}", item.id()));
            lines.push(line);
        }
    }
    if status.success() {
        Ok(lines)
    } else {
        let why = lines.iter().rev().find(|l| !l.trim().is_empty()).cloned().unwrap_or_default();
        Err(Fail::new(
            if why.is_empty() { format!("{stage} {}.", tr("failed")) } else { format!("{stage} {}: {}", tr("failed"), why.chars().take(220).collect::<String>()) },
            tr("Check the install log for the whole output, fix the cause, then retry."),
        ))
    }
}
fn kill_tree(pid: u32) {
    let _ = Command::new("taskkill.exe").args(["/PID", &pid.to_string(), "/T", "/F"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0).output();
}

// ---------- Downloads and archives ----------

fn already_valid(download: &Download) -> bool {
    match download.kind {
        Kind::Model => {
            let item = [Item::WhisperTiny, Item::WhisperBase, Item::WhisperSmall].into_iter().find(|i| i.model_file() == Some(download.label));
            match item {
                Some(item) => {
                    let p = model_path(item);
                    file_size(&p).is_some_and(|n| download.bytes.is_none_or(|w| n == w)) && download.sha256.is_none_or(|sum| sha256_file(&p) == sum)
                }
                None => false,
            }
        }
        Kind::WhisperRuntime => whisper_program().is_some(),
        Kind::SherpaRuntime => sherpa_program().is_some(),
        Kind::KokoroModel => kokoro_ready(&kokoro_dir()),
        Kind::NodeRuntime => runtime_program(Item::Node).is_some(),
        Kind::PythonRuntime => runtime_program(Item::Python).is_some(),
    }
}

/// Move `from` to `to` whole, keeping whatever was at `to` until the new
/// one is in place. On failure the old one goes back.
fn move_into_place(from: &Path, to: &Path) -> Result<(), Fail> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| Fail::new(format!("{} ({e}).", parent.display()), tr("Check free disk space, then retry.")))?;
    }
    let backup = to.with_extension(format!("old-{}", std::process::id()));
    let had_old = to.exists();
    if had_old {
        let _ = remove_any(&backup);
        std::fs::rename(to, &backup).map_err(|e| Fail::new(format!("{} ({e}).", to.display()), tr("Close anything using it, then retry.")))?;
    }
    match std::fs::rename(from, to) {
        Ok(()) => {
            let _ = remove_any(&backup);
            Ok(())
        }
        Err(e) => {
            if had_old {
                let _ = std::fs::rename(&backup, to);
            }
            Err(Fail::new(format!("{} ({e}).", to.display()), tr("Check free disk space, then retry.")))
        }
    }
}
fn remove_any(p: &Path) -> std::io::Result<()> {
    if p.is_dir() {
        std::fs::remove_dir_all(p)
    } else if p.exists() {
        std::fs::remove_file(p)
    } else {
        Ok(())
    }
}

fn tar_program() -> PathBuf {
    let system = folder("SystemRoot", r"System32\tar.exe");
    if system.is_file() {
        system
    } else {
        PathBuf::from("tar.exe")
    }
}

/// Unpack one archive into `into`, after listing it and refusing any
/// entry that would land outside. Windows ships tar.exe, which reads
/// both the .zip and the .tar.bz2 these projects publish.
fn extract(link: &Link, item: Item, archive: &Path, into: &Path, cancel: &AtomicBool) -> Result<(), Fail> {
    std::fs::create_dir_all(into).map_err(|e| Fail::new(format!("{} ({e}).", into.display()), tr("Check free disk space, then retry.")))?;
    let tar = tar_program();
    let listed = run_cancellable(link, item, &tar, &["-tf".into(), archive.to_string_lossy().into_owned()], cancel, Duration::from_secs(300), tr("Reading the archive"))?;
    for entry in &listed {
        if !safe_entry(entry.trim()) {
            return Err(Fail::new(format!("{} {entry}", tr("The archive holds a path Ledge will not unpack:")), tr("Nothing was installed. Retry, or get it from the official page.")));
        }
    }
    run_cancellable(link, item, &tar, &["-xf".into(), archive.to_string_lossy().into_owned(), "-C".into(), into.to_string_lossy().into_owned()], cancel, Duration::from_secs(600), tr("Unpacking"))?;
    Ok(())
}

fn install_voice(link: &Link, item: Item, cancel: &AtomicBool) -> Done {
    let staging = tools_dir().join(format!(".staging-{}-{}", item.id(), std::process::id()));
    let _ = remove_any(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| Fail::new(format!("{} ({e}).", staging.display()), tr("Check free disk space, then retry.")))?;
    let out = install_voice_inner(link, item, cancel, &staging);
    // Partial work never stays behind, whatever happened.
    let _ = remove_any(&staging);
    out
}

fn install_voice_inner(link: &Link, item: Item, cancel: &AtomicBool, staging: &Path) -> Done {
    for download in item.downloads() {
        if cancel.load(SeqCst) {
            return Err(Fail::cancelled());
        }
        if already_valid(download) {
            log(link, &format!("{}: {} already here and checked, skipped", item.id(), download.label));
            continue;
        }
        let part = staging.join(format!("{}.part", download.label.replace(' ', "-")));
        log(link, &format!("{}: downloading {} from {}", item.id(), download.label, download.url));
        let mut last_sent = 0u64;
        let stage = format!("{} {}", tr("Downloading"), download.label);
        let got = os::web::download_to_file(download.url, &part, cancel, Duration::from_secs(30 * 60), |done, total| {
            if done - last_sent >= 1_000_000 || total.is_some_and(|t| done >= t) {
                last_sent = done;
                link.send(Msg::SetupProgress(item, stage.clone(), done, total.or(download.bytes)));
            }
        });
        let got = match got {
            Ok(n) => n,
            Err(os::web::DownloadError::Cancelled) => return Err(Fail::cancelled()),
            Err(os::web::DownloadError::Failed(why)) => return Err(Fail::new(why, tr("Check the connection, then retry. Nothing was changed."))),
        };
        log(link, &format!("{}: {} downloaded, {}", item.id(), download.label, human_bytes(got)));
        if let Some(want) = download.bytes {
            if got != want {
                return Err(Fail::new(
                    format!("{} {} {} {}, {} {}.", download.label, tr("should be"), human_bytes(want), tr("but"), human_bytes(got), tr("arrived")),
                    tr("The partial file was removed. Retry; if it keeps happening, check the connection."),
                ));
            }
        }
        if let Some(sum) = download.sha256 {
            link.send(Msg::SetupProgress(item, format!("{} {}", tr("Checking"), download.label), got, Some(got)));
            let actual = sha256_file(&part);
            if actual != sum {
                return Err(Fail::new(
                    format!("{} {}.", download.label, tr("did not pass its SHA-256 check, so it was removed")),
                    tr("Retry the download. If it keeps failing, do not use the file; get it from the official page."),
                ));
            }
            log(link, &format!("{}: {} SHA-256 ok", item.id(), download.label));
        }
        match download.kind {
            Kind::Model => {
                link.send(Msg::SetupProgress(item, tr("Putting the model in place").into(), got, Some(got)));
                move_into_place(&part, &model_path(item))?;
            }
            Kind::WhisperRuntime | Kind::SherpaRuntime | Kind::KokoroModel | Kind::NodeRuntime | Kind::PythonRuntime => {
                let into = staging.join("extract");
                let _ = remove_any(&into);
                link.send(Msg::SetupProgress(item, format!("{} {}", tr("Unpacking"), download.label), got, Some(got)));
                extract(link, item, &part, &into, cancel)?;
                let _ = std::fs::remove_file(&part);
                match download.kind {
                    Kind::WhisperRuntime => {
                        if find_program(&into, "whisper-cli.exe", 4).is_none() {
                            return Err(Fail::new(tr("The whisper.cpp archive held no whisper-cli.exe, so nothing was installed.").into(), tr("Retry, or get whisper.cpp from its official page.")));
                        }
                        move_into_place(&into, &tools_dir().join("whisper"))?;
                    }
                    Kind::SherpaRuntime => {
                        if find_program(&into, "sherpa-onnx-offline-tts.exe", 4).is_none() {
                            return Err(Fail::new(
                                tr("The sherpa-onnx archive held no sherpa-onnx-offline-tts.exe, so nothing was installed.").into(),
                                tr("Retry, or get sherpa-onnx from its official page."),
                            ));
                        }
                        move_into_place(&into, &tools_dir().join("sherpa-onnx"))?;
                    }
                    _ => {
                        // The model folder is the one holding model.onnx
                        // and its companions, wherever the archive put it.
                        let found = find_model_dir(&into, 3)
                            .ok_or_else(|| Fail::new(tr("The Kokoro archive held no complete model, so nothing was installed.").into(), tr("Retry, or get Kokoro-82M from its official page.")))?;
                        move_into_place(&found, &kokoro_dir())?;
                    }
                }
            }
        }
        log(link, &format!("{}: {} in place", item.id(), download.label));
    }
    let command =
        managed_command(item).ok_or_else(|| Fail::new(tr("The files landed but the program or model is still missing.").into(), tr("Press Repair to fetch them again, and check the install log.")))?;
    let detail = match detect(item, None, false) {
        Phase::Installed(detail) => detail,
        _ => tr("Installed by Ledge").into(),
    };
    Ok(Outcome { detail, command: Some(command) })
}
fn find_model_dir(root: &Path, depth: u32) -> Option<PathBuf> {
    if kokoro_ready(root) {
        return Some(root.to_path_buf());
    }
    if depth == 0 {
        return None;
    }
    std::fs::read_dir(root).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).find_map(|d| find_model_dir(&d, depth - 1))
}

// ---------- npm tool installs ----------

fn npm_program() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = vec![folder("APPDATA", r"npm\npm.cmd"), folder("ProgramFiles", r"nodejs\npm.cmd")];
    if let Some(node) = runtime_program(Item::Node) {
        if let Some(dir) = node.parent() {
            candidates.insert(0, dir.join("npm.cmd"));
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            candidates.push(dir.join("npm.cmd"));
            candidates.push(dir.join("npm.exe"));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn install_tool(link: &Link, item: Item, cancel: &AtomicBool) -> Done {
    let command = item.command().unwrap_or_default();
    let package = item.package().unwrap_or_default();
    let Some(npm) = npm_program() else {
        return Err(Fail::new(
            tr("npm was not found on this PC, so nothing was installed.").into(),
            tr("Install Node.js LTS above in Settings, then retry. Ledge can do it with winget or a portable copy."),
        ));
    };
    log(link, &format!("{}: running {command} (npm at {})", item.id(), npm.display()));
    link.send(Msg::SetupProgress(item, format!("{} {command}", tr("Running")), 0, None));
    // Fixed arguments through cmd.exe, because npm is a .cmd shim. The
    // package name comes from the catalogue, never from typed text.
    let args = vec!["/C".to_string(), npm.to_string_lossy().into_owned(), "install".into(), "-g".into(), package.to_string()];
    run_cancellable(link, item, Path::new("cmd.exe"), &args, cancel, Duration::from_secs(15 * 60), tr("Installing"))?;
    // The command saying yes is not proof: look for the program again.
    let phase = if item == Item::Router {
        let found = os::router::detect();
        detect(item, found.as_ref(), true)
    } else {
        detect(item, None, false)
    };
    match phase {
        Phase::Installed(detail) => {
            log(link, &format!("{}: installed, {detail}", item.id()));
            Ok(Outcome { detail, command: None })
        }
        _ => Err(Fail::new(format!("{} {}, {}.", tr("The command finished but"), item.name(), tr("was still not found")), tr("Reopen Ledge so PATH is fresh, check the install log, then retry."))),
    }
}

/// Node.js / Python: winget first when it is here, portable official
/// zip into Ledge's tools folder when it is not or winget fails.
/// Either way the version is read back by running --version once,
/// with a timeout, and a failure leaves nothing half-installed.
fn install_runtime(link: &Link, item: Item, cancel: &AtomicBool) -> Done {
    let verify = |link: &Link| -> Option<String> {
        let program = runtime_program(item).or_else(|| find_on_path(item.programs()))?;
        let lines = run_cancellable(link, item, &program, &["--version".into()], cancel, Duration::from_secs(30), tr("Checking the version")).ok()?;
        ledge_core::setup::runtime_version(&lines.join(" ")).map(|v| format!("{} · {} {v}", program.display(), tr("version")))
    };
    if let Some(winget) = find_on_path(&["winget.exe"]) {
        let id = item.winget_id().unwrap_or_default();
        log(link, &format!("{}: running winget install --id {id} -e", item.id()));
        link.send(Msg::SetupProgress(item, format!("{} winget install --id {id}", tr("Running")), 0, None));
        let args: Vec<String> = ["install", "--id", id, "-e", "--silent", "--accept-package-agreements", "--accept-source-agreements"].iter().map(|a| a.to_string()).collect();
        match run_cancellable(link, item, &winget, &args, cancel, Duration::from_secs(20 * 60), tr("Installing")) {
            Ok(_) => {
                if let Some(detail) = verify(link) {
                    log(link, &format!("{}: installed by winget, {detail}", item.id()));
                    return Ok(Outcome { detail, command: None });
                }
                log(link, &format!("{}: winget finished but the program was not found; trying the portable copy", item.id()));
            }
            Err(f) if f.cancelled => return Err(f),
            Err(f) => log(link, &format!("{}: winget failed ({}); trying the portable copy", item.id(), f.error)),
        }
    } else {
        log(link, &format!("{}: winget not found; using the portable copy", item.id()));
    }
    // Portable fallback: same staging, progress and cleanup as voice.
    let staging = tools_dir().join(format!(".staging-{}-{}", item.id(), std::process::id()));
    let _ = remove_any(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| Fail::new(format!("{} ({e}).", staging.display()), tr("Check free disk space, then retry.")))?;
    let out = (|| -> Done {
        let download = item.downloads()[0];
        let part = staging.join("runtime.zip.part");
        log(link, &format!("{}: downloading {} from {}", item.id(), download.label, download.url));
        let stage = format!("{} {}", tr("Downloading"), download.label);
        let mut last_sent = 0u64;
        let got = os::web::download_to_file(download.url, &part, cancel, Duration::from_secs(30 * 60), |done, total| {
            if done - last_sent >= 1_000_000 || total.is_some_and(|t| done >= t) {
                last_sent = done;
                link.send(Msg::SetupProgress(item, stage.clone(), done, total.or(Some(download.approx))));
            }
        });
        match got {
            Ok(n) => log(link, &format!("{}: {} downloaded, {}", item.id(), download.label, human_bytes(n))),
            Err(os::web::DownloadError::Cancelled) => return Err(Fail::cancelled()),
            Err(os::web::DownloadError::Failed(why)) => return Err(Fail::new(why, tr("Check the connection, then retry. Nothing was changed."))),
        }
        let into = staging.join("extract");
        link.send(Msg::SetupProgress(item, format!("{} {}", tr("Unpacking"), download.label), 0, None));
        extract(link, item, &part, &into, cancel)?;
        let name = match item {
            Item::Node => "node.exe",
            _ => "python.exe",
        };
        if find_program(&into, name, 3).is_none() {
            return Err(Fail::new(format!("{} {name}, {}.", tr("The archive held no"), tr("so nothing was installed")), tr("Retry, or get it from the official page.")));
        }
        move_into_place(&into, &runtime_dir(item))?;
        match verify(link) {
            Some(detail) => Ok(Outcome { detail: format!("{} · {detail}", tr("Portable, in Ledge's folder")), command: None }),
            None => Err(Fail::new(tr("The files landed but the program did not answer --version.").into(), tr("Press Repair to fetch it again, and check the install log."))),
        }
    })();
    let _ = remove_any(&staging);
    out
}

pub fn install(link: &Link, item: Item, cancel: Arc<AtomicBool>) {
    let link = link.clone();
    thread("setup-install", move || {
        log(&link, &format!("{}: install started", item.id()));
        let out = if item.is_runtime() {
            install_runtime(&link, item, &cancel)
        } else if item.command().is_some() {
            install_tool(&link, item, &cancel)
        } else {
            install_voice(&link, item, &cancel)
        };
        match &out {
            Ok(outcome) => log(&link, &format!("{}: done, {}", item.id(), outcome.detail)),
            Err(fail) if fail.cancelled => log(&link, &format!("{}: cancelled, partial work removed", item.id())),
            Err(fail) => log(&link, &format!("{}: failed, {} Next: {}", item.id(), fail.error, fail.next)),
        }
        link.send(Msg::SetupDone(item, out));
    });
}

// ---------- App side: consent, start, cancel, configure, rollback ----------

impl App {
    pub fn setup_phase(&self, item: Item) -> Phase {
        self.st.setup.get(&item).cloned().unwrap_or_default()
    }
    /// Look again at everything, without disturbing a consent row, a
    /// running install, or a failure the user has not retried yet.
    pub fn setup_refresh(&mut self) {
        for item in Item::VOICE.iter().chain(Item::TOOLS.iter()).chain(Item::RUNTIMES.iter()).copied() {
            let now = self.setup_phase(item);
            if matches!(now, Phase::Unknown | Phase::Missing | Phase::Installed(_)) {
                let found = self.st.router.found.clone();
                let phase = detect(item, found.as_ref(), self.st.router.checked);
                self.st.setup.insert(item, phase);
            }
        }
    }
    pub fn setup_ask(&mut self, item: Item, repair: bool) {
        if let Some(running) = self.st.setup_running {
            if running != item {
                self.say(tr("One install at a time"), tr("Wait for it to finish, or cancel it first."));
                return;
            }
        }
        self.setup_refresh();
        let mut phase = self.setup_phase(item);
        let was_installed = matches!(phase, Phase::Installed(_));
        let asked = if repair { phase.ask_repair() } else { phase.ask() };
        if asked {
            self.st.setup.insert(item, phase);
            self.st.setup_consent = Some((item, was_installed));
            self.dirty |= topic::VIEW;
        }
    }
    pub fn setup_back(&mut self) {
        if let Some((item, was_installed)) = self.st.setup_consent.take() {
            let mut phase = self.setup_phase(item);
            phase.consent_back(was_installed);
            if was_installed {
                // The detail text went with the consent row; look again.
                let found = self.st.router.found.clone();
                phase = detect(item, found.as_ref(), self.st.router.checked);
            }
            self.st.setup.insert(item, phase);
            self.dirty |= topic::VIEW;
        }
    }
    pub fn setup_start(&mut self, item: Item) {
        if self.st.setup_running.is_some() {
            return;
        }
        let mut phase = self.setup_phase(item);
        if !phase.begin(tr("Starting…").into()) {
            return;
        }
        self.st.setup.insert(item, phase);
        self.st.setup_consent = None;
        self.st.setup_running = Some(item);
        // Settings as they are now, so a failure can put them back.
        self.setup_before = Some(self.st.cfg.agent.clone());
        let cancel = Arc::new(AtomicBool::new(false));
        self.setup_cancel = Some(cancel.clone());
        self.dirty |= topic::VIEW;
        install(&self.link, item, cancel);
    }
    pub fn setup_cancel(&mut self) {
        if let Some(cancel) = &self.setup_cancel {
            cancel.store(true, SeqCst);
        }
        if let Some(item) = self.st.setup_running {
            let mut phase = self.setup_phase(item);
            phase.progress(tr("Cancelling…").into(), 0, None);
            self.st.setup.insert(item, phase);
            self.dirty |= topic::VIEW;
        }
    }
    pub fn setup_progress(&mut self, item: Item, stage: String, done: u64, total: Option<u64>) {
        let mut phase = self.setup_phase(item);
        phase.progress(stage, done, total);
        self.st.setup.insert(item, phase);
        self.dirty |= topic::VIEW;
    }
    pub fn setup_log(&mut self, line: String) {
        self.st.setup_log.push(line);
        let keep = self.st.setup_log.len().saturating_sub(8);
        self.st.setup_log.drain(..keep);
        self.dirty |= topic::VIEW;
    }
    pub fn setup_done(&mut self, item: Item, out: Done) {
        self.st.setup_running = None;
        self.setup_cancel = None;
        let before = self.setup_before.take();
        let mut phase = self.setup_phase(item);
        match out {
            Ok(outcome) => {
                if let Some(command) = outcome.command {
                    match self.setup_configure(item, command) {
                        Ok(()) => phase.finish(outcome.detail),
                        Err(why) => {
                            // Files are in place, settings are back as
                            // they were; Use below retries the pointing.
                            if let Some(before) = before {
                                self.setup_rollback(before);
                            }
                            phase = Phase::Failed { error: why, next: tr("The files are installed. Press Use to point the voice fields at them.").into() };
                        }
                    }
                } else {
                    phase.finish(outcome.detail);
                }
                if item == Item::Router {
                    // Installed is not started: the 9Router consent flow
                    // still decides, now with something to find.
                    crate::jobs::router_detect(&self.link);
                }
                crate::install::refresh_detect(&mut self.st);
            }
            Err(fail) => {
                if let Some(before) = before {
                    self.setup_rollback(before);
                }
                if fail.cancelled {
                    phase.cancel();
                    if !phase.working() && phase != Phase::Cancelled {
                        phase = Phase::Cancelled;
                    }
                } else {
                    phase = Phase::Failed { error: fail.error, next: fail.next };
                }
                crate::install::refresh_detect(&mut self.st);
            }
        }
        self.st.setup.insert(item, phase);
        self.dirty |= topic::VIEW;
    }
    /// Point the voice fields at an installed item, backing the settings
    /// file up first. The backup failing means nothing is changed.
    fn setup_configure(&mut self, item: Item, command: String) -> Result<(), String> {
        let config = data_dir().join("config.toml");
        if config.is_file() {
            std::fs::copy(&config, data_dir().join("config.before-setup.toml"))
                .map_err(|e| format!("{} ({e}). {}", tr("The settings backup could not be written, so nothing was changed"), tr("Check free disk space, then press Use.")))?;
        }
        self.set(|c| {
            configure(&mut c.agent, item, command);
        });
        // Show the new command in the fields at once.
        self.st.drafts.insert(Field::AgentStt, TextBox::new(&self.st.cfg.agent.stt_cmd));
        self.st.drafts.insert(Field::AgentTts, TextBox::new(&self.st.cfg.agent.tts_cmd));
        Ok(())
    }
    fn setup_rollback(&mut self, before: AgentCfg) {
        if self.st.cfg.agent != before {
            self.set(|c| c.agent = before);
            self.st.drafts.insert(Field::AgentStt, TextBox::new(&self.st.cfg.agent.stt_cmd));
            self.st.drafts.insert(Field::AgentTts, TextBox::new(&self.st.cfg.agent.tts_cmd));
        }
    }
    /// Use an already installed voice item without downloading again.
    pub fn setup_use(&mut self, item: Item) {
        match managed_command(item) {
            Some(command) => {
                let before = self.st.cfg.agent.clone();
                match self.setup_configure(item, command) {
                    Ok(()) => self.say(item.name(), tr("The voice fields now point at the installed copy. Preview it above.")),
                    Err(why) => {
                        self.setup_rollback(before);
                        self.say(tr("That did not work"), &why);
                    }
                }
            }
            None => {
                self.st.setup.insert(item, Phase::Missing);
                self.say(item.name(), tr("It is not fully installed. Press Install to fetch the missing parts."));
            }
        }
        self.dirty |= topic::VIEW;
    }
    pub fn setup_open_log(&mut self) {
        let file = log_file();
        if !file.is_file() {
            let _ = std::fs::write(&file, "");
        }
        os::util::open(&file.to_string_lossy());
    }
    pub fn setup_check(&mut self) {
        crate::install::refresh_detect(&mut self.st);
        crate::jobs::router_detect(&self.link);
        self.setup_refresh();
        self.dirty |= topic::VIEW;
    }
}
