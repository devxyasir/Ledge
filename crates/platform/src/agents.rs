//! Coding agents on this computer: the threads of T3 Code from the database
//! it keeps, and the per-session event files Claude Code / OpenCode /
//! Antigravity hooks leave for Ledge. Nothing is written to T3 Code, and
//! event files are untrusted input: capped, strictly parsed, display only.
use crate::sqlite::Db;
use crate::util::{hwnd, id};
use ledge_core::agents::{parse_event, Agent, Row};
use std::collections::HashMap;
use std::ffi::CStr;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use windows::core::BOOL;
use windows::Win32::Foundation::LPARAM;
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindow, GetWindowThreadProcessId, IsWindowVisible, GW_OWNER};

/// The folder of T3 Code.
pub fn root() -> Option<PathBuf> {
    std::env::var_os("T3CODE_HOME").map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(".t3")))
}
fn database(root: &Path) -> PathBuf {
    root.join(r"userdata\statev2.sqlite")
}

/// Changes whenever something was written, and costs next to nothing to ask for. `None` when T3 Code has
/// not been used on this computer.
pub fn stamp(root: &Path) -> Option<(u64, SystemTime)> {
    let db = database(root);
    // New entries go to a second file first, which is not there while the program is closed. The time
    // in the folder lags behind, only an open file tells the real one.
    let m = File::open(db.with_extension("sqlite-wal")).or_else(|_| File::open(&db)).ok()?.metadata().ok()?;
    Some((m.len(), m.modified().ok()?))
}

/// Only what has moved in the last days, and of a conversation nothing but its title.
const THREADS: &CStr = c"
SELECT t.thread_id, t.title,
  (SELECT p.title FROM projection_projects p WHERE p.project_id = t.project_id),
  CASE json_extract(t.payload_json, '$.lineage.relationshipToParent')
    WHEN 'subagent' THEN json_extract(t.payload_json, '$.lineage.parentThreadId') END,
  r.run_id, r.status,
  EXISTS (SELECT 1 FROM orchestration_v2_projection_runs q WHERE q.thread_id = t.thread_id AND q.status = 'queued'),
  (SELECT q.kind FROM orchestration_v2_projection_runtime_requests q
    WHERE q.thread_id = t.thread_id AND q.status = 'pending' ORDER BY q.created_at DESC LIMIT 1),
  (SELECT json_extract(p.payload_json, '$.pendingBackgroundTasks') FROM orchestration_v2_projection_provider_threads p
    WHERE p.provider_thread_id = t.active_provider_thread_id)
FROM orchestration_v2_projection_threads t
LEFT JOIN orchestration_v2_projection_runs r ON r.run_id = (
  SELECT l.run_id FROM orchestration_v2_projection_runs l
  WHERE l.thread_id = t.thread_id AND l.status <> 'queued' ORDER BY l.ordinal DESC LIMIT 1)
WHERE t.updated_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-' || ?1 || ' days')
  AND t.archived_at IS NULL AND t.deleted_at IS NULL";

/// `None` when there is no such database, or one of a version this does not understand.
pub fn read(root: &Path) -> Option<Vec<Row>> {
    let rows = Db::open(&database(root))?.rows(THREADS, 2)?;
    let row = |v: Vec<String>| {
        let [id, title, project, parent, run, status, queued, request, background] = <[String; 9]>::try_from(v).ok()?;
        Some(Row { id, title, project, parent, run, status, queued: queued == "1", request, background })
    };
    rows.into_iter().map(row).collect()
}

/// The address that shows a thread in T3 Code.
pub fn link(root: &Path, thread: &str) -> Option<String> {
    let env = std::fs::read_to_string(root.join(r"userdata\environment-id")).ok()?;
    let e = ledge_core::search::encode;
    Some(format!("t3code://threads/{}/{}", e(env.trim()), e(thread)))
}

/// Event files are small by construction; anything bigger is not ours.
const EVENT_CAP: u64 = 16 * 1024;
/// At most this many sessions are read, however many files are there.
const EVENT_FILES: usize = 100;

fn event_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return vec![] };
    let mut v: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    v.sort();
    v.truncate(EVENT_FILES);
    v
}

/// Changes whenever an event file is written, removed or replaced, and
/// costs next to nothing to ask for: file count, total size, newest write.
pub fn hook_stamp(dir: &Path) -> Option<(usize, u64, SystemTime)> {
    let files = event_files(dir);
    let mut total = 0u64;
    let mut newest: Option<SystemTime> = None;
    for f in &files {
        if let Ok(m) = f.metadata() {
            total += m.len();
            if let Ok(t) = m.modified() {
                newest = Some(newest.map_or(t, |n: SystemTime| n.max(t)));
            }
        }
    }
    newest.map(|t| (files.len(), total, t))
}

/// Every hook session reporting right now. Each file is capped at 16 KB
/// before it is read and strictly parsed by the core; a bad file is simply
/// no agent. `now` is unix seconds.
pub fn read_events(dir: &Path, now: i64) -> Vec<Agent> {
    let mut out = vec![];
    for f in event_files(dir) {
        if f.metadata().map_or(true, |m| m.len() > EVENT_CAP) {
            continue;
        }
        let mut text = String::new();
        let Ok(file) = File::open(&f) else { continue };
        if file.take(EVENT_CAP + 1).read_to_string(&mut text).is_err() || text.len() as u64 > EVENT_CAP {
            continue;
        }
        if let Some(a) = parse_event(&text, now) {
            out.push(a);
        }
    }
    out
}

/// The window this hook process was started from, found by walking its
/// parent processes to the nearest ancestor that owns a visible top-level
/// window (the terminal or editor the agent runs in). 0 when there is none:
/// the panel then says so instead of guessing. For tabbed terminals this
/// reaches the window, not the tab (design 5.5).
pub fn parent_window() -> isize {
    // pid -> parent pid, from one snapshot.
    let mut parents: HashMap<u32, u32> = HashMap::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return 0 };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more {
            parents.insert(e.th32ProcessID, e.th32ParentProcessID);
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = windows::Win32::Foundation::CloseHandle(snap);
    }
    // Ancestors nearest first, ourselves left out, loops impossible.
    let mut ancestors: Vec<u32> = vec![];
    let mut pid = unsafe { GetCurrentProcessId() };
    for _ in 0..16 {
        let Some(&parent) = parents.get(&pid) else { break };
        if parent == 0 || parent == pid || ancestors.contains(&parent) {
            break;
        }
        ancestors.push(parent);
        pid = parent;
    }
    if ancestors.is_empty() {
        return 0;
    }
    unsafe extern "system" fn add(h: windows::Win32::Foundation::HWND, l: LPARAM) -> BOOL {
        unsafe { (*(l.0 as *mut Vec<isize>)).push(id(h)) };
        true.into()
    }
    let mut all: Vec<isize> = Vec::with_capacity(256);
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM(&mut all as *mut _ as isize));
    }
    // The nearest ancestor with a window wins, so a shell inside the
    // terminal does not steal the click from the terminal itself.
    for pid in ancestors {
        for h in &all {
            let w = hwnd(*h);
            let mut owner = 0u32;
            unsafe {
                GetWindowThreadProcessId(w, Some(&mut owner));
                if owner == pid && IsWindowVisible(w).as_bool() && GetWindow(w, GW_OWNER).map_or(true, |o| o.is_invalid()) {
                    return *h;
                }
            }
        }
    }
    0
}
