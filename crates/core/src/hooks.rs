//! Connecting coding agents (OpenCode, Antigravity) so they report what they
//! are doing, detecting Claude Code / OpenCode / Antigravity, and writing
//! the per-session event files the pill reads. Pure text in, text out: the
//! shell does the file work and never executes a found program to detect it.
//!
//! OpenCode loads local plugins from `~/.config/opencode/plugins/` and also
//! takes plugin entries in `~/.config/opencode/opencode.json` under `plugin`
//! (a string, or a `[path, options]` pair). Ledge writes its own plugin file
//! and adds one entry pointing at it; disconnect removes only that entry.
//!
//! Antigravity reads `~/.gemini/config/hooks.json`, keyed by hook name, each
//! name mapping events to command handlers. Ledge owns the `ledge` key only.
//!
//! Either way the hook runs `ledge --agent-hook <tool> <event>`, which writes
//! a small status JSON under the Ledge data folder and exits 0. No prompt
//! text, tool arguments or tokens are ever stored.
use serde_json::{json, Map, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    OpenCode,
    Antigravity,
}
impl Tool {
    pub fn id(self) -> &'static str {
        match self {
            Tool::OpenCode => "opencode",
            Tool::Antigravity => "antigravity",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Tool::OpenCode => "OpenCode",
            Tool::Antigravity => "Antigravity",
        }
    }
    pub fn from_id(id: &str) -> Option<Tool> {
        match id {
            "opencode" => Some(Tool::OpenCode),
            "antigravity" => Some(Tool::Antigravity),
            _ => None,
        }
    }
}

/// The marker inside the plugin file Ledge writes for OpenCode. A file without
/// it is somebody else's and is never overwritten or removed.
pub const PLUGIN_MARKER: &str = "ledge-agent-hook";

fn parse(text: Option<&str>) -> Result<Map<String, Value>, String> {
    match text {
        None => Ok(Map::new()),
        Some(t) if t.trim().is_empty() => Ok(Map::new()),
        Some(t) => match serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')) {
            Ok(Value::Object(m)) => Ok(m),
            Ok(_) => Err("the file is JSON but not an object".into()),
            Err(e) => Err(format!("the file is not valid JSON ({e})")),
        },
    }
}
fn render(m: &Map<String, Value>) -> String {
    serde_json::to_string_pretty(&Value::Object(m.clone())).unwrap_or_default() + "\n"
}

/// Is this `plugin` entry one of ours? Ours points at a file named
/// `ledge.js` (the plugin we write), as a string or a `[path, options]` pair.
fn ours(entry: &Value) -> bool {
    let path = match entry {
        Value::String(s) => s.as_str(),
        Value::Array(a) => a.first().and_then(Value::as_str).unwrap_or(""),
        _ => "",
    };
    let name = path.rsplit(['/', '\\']).next().unwrap_or("");
    name.eq_ignore_ascii_case("ledge.js") || name.eq_ignore_ascii_case("ledge.ts")
}

/// Add (or refresh) Ledge's plugin entry in OpenCode's config, keeping every
/// other entry and key exactly as it was.
pub fn opencode_connect(text: Option<&str>, plugin_path: &str) -> Result<String, String> {
    let mut m = parse(text)?;
    let mut list = match m.get("plugin") {
        None => vec![],
        Some(Value::Array(a)) => a.clone(),
        Some(_) => return Err("the \"plugin\" entry is not a list".into()),
    };
    list.retain(|e| !ours(e));
    list.push(Value::String(plugin_path.into()));
    m.insert("plugin".into(), Value::Array(list));
    Ok(render(&m))
}

/// Remove only Ledge's plugin entries. `None` when there was nothing of ours.
pub fn opencode_disconnect(text: &str) -> Result<Option<String>, String> {
    let mut m = parse(Some(text))?;
    let Some(Value::Array(list)) = m.get("plugin").cloned() else {
        return Ok(None);
    };
    let kept: Vec<Value> = list.into_iter().filter(|e| !ours(e)).collect();
    if kept.len() == m["plugin"].as_array().map_or(0, Vec::len) {
        return Ok(None);
    }
    if kept.is_empty() {
        m.shift_remove("plugin");
    } else {
        m.insert("plugin".into(), Value::Array(kept));
    }
    Ok(Some(render(&m)))
}

pub fn opencode_connected(text: &str) -> bool {
    parse(Some(text)).is_ok_and(|m| m.get("plugin").and_then(Value::as_array).is_some_and(|a| a.iter().any(ours)))
}

/// The plugin file itself. It only reports events; it never blocks, edits or
/// answers anything, and a failure inside it must not hurt OpenCode.
pub fn opencode_plugin(exe: &str) -> String {
    let exe = serde_json::to_string(exe).unwrap_or_else(|_| "\"ledge\"".into());
    format!(
        r#"// {PLUGIN_MARKER}: written by Ledge (Settings > AI agent). Safe to delete;
// disconnecting in Ledge removes this file and its config entry.
import {{ spawn }} from "node:child_process";

const EXE = {exe};

function report(event, directory, props) {{
  try {{
    const p = props || {{}};
    const session = p.sessionID || p.sessionId || p.session_id || "";
    const status = typeof p.status === "string" ? p.status : (p.status && p.status.type) || "";
    const child = spawn(EXE, ["--agent-hook", "opencode", String(event)], {{
      stdio: ["pipe", "ignore", "ignore"],
      windowsHide: true,
    }});
    child.on("error", () => {{}});
    child.stdin.on("error", () => {{}});
    child.stdin.end(JSON.stringify({{ cwd: directory || "", sessionID: String(session), status: String(status) }}));
  }} catch {{}}
}}

export const LedgePlugin = async ({{ directory }}) => ({{
  event: async ({{ event }}) => {{
    try {{
      const type = event && event.type;
      if (
        type === "session.status" ||
        type === "permission.asked" ||
        type === "permission.replied" ||
        type === "question.asked" ||
        type === "session.error" ||
        type === "session.deleted"
      ) {{
        report(type, directory, event.properties);
      }}
    }} catch {{}}
  }},
}});

export default LedgePlugin;
"#
    )
}

/// Antigravity events Ledge listens to (design 5.2). `PreToolUse` is
/// deliberately not registered: Antigravity runs hooks synchronously, and a
/// hook before every tool call would slow it down for no better state.
pub const ANTIGRAVITY_EVENTS: &[&str] = &["PreInvocation", "PostToolUse", "Stop"];

/// Is this handler one of ours, wherever an earlier install left it?
fn our_handler(v: &Value) -> bool {
    v.get("command").and_then(Value::as_str).is_some_and(|c| c.contains("--agent-hook antigravity"))
}

/// Drop Ledge's handlers from every hook name except `ledge` itself: an
/// earlier install registered `PreToolUse` (and more), and disconnecting or
/// reconnecting must clean those entries up too, not only the `ledge` key.
/// Other people's handlers, matcher groups and hook names stay untouched.
/// Returns whether anything was removed.
fn clean_stray_antigravity(m: &mut Map<String, Value>) -> bool {
    let mut changed = false;
    let names: Vec<String> = m.keys().filter(|k| *k != "ledge").cloned().collect();
    for name in names {
        let Some(events) = m.get_mut(&name).and_then(Value::as_object_mut) else { continue };
        let event_names: Vec<String> = events.keys().cloned().collect();
        for event in event_names {
            let Some(list) = events.get_mut(&event).and_then(Value::as_array_mut) else { continue };
            let before = list.len();
            list.retain(|entry| !our_handler(entry));
            // Matcher groups: {"matcher": "*", "hooks": [handler, …]}.
            for entry in list.iter_mut() {
                if let Some(hooks) = entry.get_mut("hooks").and_then(Value::as_array_mut) {
                    let n = hooks.len();
                    hooks.retain(|h| !our_handler(h));
                    changed |= hooks.len() != n;
                }
            }
            list.retain(|entry| entry.get("hooks").and_then(Value::as_array).is_none_or(|h| !h.is_empty()));
            changed |= list.len() != before;
            if list.is_empty() {
                events.shift_remove(&event);
            }
        }
        if events.is_empty() {
            m.shift_remove(&name);
        }
    }
    changed
}

/// Add (or refresh) the `ledge` hook in Antigravity's hooks file. Every other
/// hook name in the file is left alone, apart from Ledge's own stray entries
/// from earlier installs. `command` is the full command prefix, for example
/// `"C:/…/ledge.exe" --agent-hook antigravity`.
pub fn antigravity_connect(text: Option<&str>, command: &str) -> Result<String, String> {
    let mut m = parse(text)?;
    clean_stray_antigravity(&mut m);
    let mut ledge = Map::new();
    for event in ANTIGRAVITY_EVENTS {
        let handler = json!({ "type": "command", "command": format!("{command} {event}"), "timeout": 5 });
        ledge.insert((*event).into(), json!([handler]));
    }
    m.insert("ledge".into(), Value::Object(ledge));
    Ok(render(&m))
}

/// Remove the `ledge` hook and any stray Ledge entries an earlier install
/// left under other names (the old `PreToolUse` registration included).
/// `None` when there was nothing of ours.
pub fn antigravity_disconnect(text: &str) -> Result<Option<String>, String> {
    let mut m = parse(Some(text))?;
    let had = m.shift_remove("ledge").is_some();
    let stray = clean_stray_antigravity(&mut m);
    if !had && !stray {
        return Ok(None);
    }
    Ok(Some(render(&m)))
}

pub fn antigravity_connected(text: &str) -> bool {
    parse(Some(text)).is_ok_and(|m| m.get("ledge").is_some_and(|v| v.to_string().contains("--agent-hook antigravity")))
}

/// The event file one hook event leaves behind (design 5.3): one per
/// session, only what the pill needs — never the prompt, never tool
/// arguments. `None` when the event ends the session (the caller removes
/// the file) or is not one Ledge acts on (the caller writes nothing).
/// `window` is the recorded HWND, or 0 when none was found.
pub fn event_json(source: &str, event: &str, status: Option<&str>, cwd: &str, session: &str, since: i64, window: i64) -> Option<String> {
    let crate::agents::EventOutcome::Shows(phase) = crate::agents::event_outcome(event, status) else {
        return None;
    };
    if !matches!(source, "claude" | "codex" | "opencode" | "antigravity") {
        return None;
    }
    let v = json!({
        "v": 1,
        "source": source,
        "session": session,
        "project": crate::agents::project_of(cwd),
        "cwd": cwd,
        "phase": phase.id(),
        "since": since,
        "window": window.max(0),
    });
    Some(serde_json::to_string_pretty(&v).unwrap_or_default() + "\n")
}

/// How one coding agent stands on this computer (design 5.1). Detection is
/// read-only — files, folders and `PATH` existence, never running the
/// program — and `NeedsRepair` means a Ledge entry is there but points at
/// an old `ledge.exe` path (or an old event set), so reconnecting fixes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Detect {
    #[default]
    NotFound,
    /// Installed, not connected to Ledge.
    Found,
    Connected,
    NeedsRepair,
}

/// Paths compared the Windows way: either slash, any case, quotes ignored.
fn same_path(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.trim().trim_matches('"').replace('\\', "/").trim_end_matches('/').to_lowercase();
    !a.is_empty() && norm(a) == norm(b)
}
fn path_is_ours(path: &str, exes: &[&str]) -> bool {
    exes.iter().any(|e| same_path(path, e))
}

/// The program a hook command runs: the quoted path, or the first word.
fn command_exe(command: &str) -> &str {
    let c = command.trim();
    if let Some(rest) = c.strip_prefix('"') {
        rest.split('"').next().unwrap_or("")
    } else {
        c.split_whitespace().next().unwrap_or("")
    }
}

/// Claude Code: connected through its status line command. `exes` are the
/// acceptable spellings of this copy's path (long and short).
pub fn claude_state(settings: Option<&str>, exes: &[&str]) -> Detect {
    let Some(text) = settings else { return Detect::Found };
    let Ok(m) = parse(Some(text)) else { return Detect::Found };
    let Some(command) = m.get("statusLine").and_then(|l| l.get("command")).and_then(Value::as_str) else {
        return Detect::Found;
    };
    if !command.contains("--claude-statusline") {
        return Detect::Found;
    }
    if path_is_ours(command_exe(command), exes) {
        Detect::Connected
    } else {
        Detect::NeedsRepair
    }
}

/// Codex, read-only: Ledge never writes Codex's files. Connected means
/// a hook command in `hooks.json` (or the `[hooks]` table of
/// `config.toml`, handed over as text) already calls this copy of
/// Ledge with `--agent-hook codex`; a stale path needs repair, and no
/// Ledge entry at all is simply found. Either text may be missing.
pub fn codex_state(hooks_json: Option<&str>, config_toml: Option<&str>, exes: &[&str]) -> Detect {
    let mut ours = false;
    let mut current = false;
    // Compared the Windows way, with JSON's escaped quotes undone, so
    // `"C:/…/ledge.exe" --agent-hook codex` matches in either file.
    let norm = |s: &str| s.replace("\\\"", "\"").replace('\\', "/").to_lowercase();
    for text in [hooks_json, config_toml].into_iter().flatten() {
        ours |= text.contains("--agent-hook codex");
        let text = norm(text);
        current |= exes.iter().any(|e| {
            let e = norm(e).trim_matches('"').to_string();
            text.contains(&format!("{e} --agent-hook codex")) || text.contains(&format!("{e}\" --agent-hook codex"))
        });
    }
    match (ours, current) {
        (true, true) => Detect::Connected,
        (true, false) => Detect::NeedsRepair,
        _ => Detect::Found,
    }
}

/// The `EXE` path written into Ledge's OpenCode plugin file, if it is ours.
fn plugin_exe(js: &str) -> Option<String> {
    if !js.contains(PLUGIN_MARKER) {
        return None;
    }
    let rest = js.split("const EXE =").nth(1)?.trim_start();
    let end = rest.find(';')?;
    serde_json::from_str::<String>(rest[..end].trim()).ok()
}

/// OpenCode: connected when the config entry and our plugin file agree and
/// the plugin calls this copy of Ledge.
pub fn opencode_state(config: Option<&str>, plugin: Option<&str>, exes: &[&str]) -> Detect {
    let entry = config.is_some_and(opencode_connected);
    let exe = plugin.and_then(plugin_exe);
    match (entry, exe) {
        (true, Some(path)) if path_is_ours(&path, exes) => Detect::Connected,
        (true, _) | (false, Some(_)) => Detect::NeedsRepair,
        (false, None) => Detect::Found,
    }
}

/// Antigravity: connected when the `ledge` hook holds exactly the current
/// event set and every command calls this copy of Ledge. An old event set
/// (`PreToolUse` and friends) or a stale path needs repair.
pub fn antigravity_state(hooks: Option<&str>, exes: &[&str]) -> Detect {
    let Some(text) = hooks else { return Detect::Found };
    let Ok(mut m) = parse(Some(text)) else { return Detect::Found };
    let stray = clean_stray_antigravity(&mut m);
    let Some(ledge) = m.get("ledge").and_then(Value::as_object) else {
        return if stray { Detect::NeedsRepair } else { Detect::Found };
    };
    let exact = ledge.len() == ANTIGRAVITY_EVENTS.len() && ANTIGRAVITY_EVENTS.iter().all(|e| ledge.contains_key(*e));
    let current = exact
        && ANTIGRAVITY_EVENTS.iter().all(|event| {
            ledge[*event].as_array().is_some_and(|list| {
                list.len() == 1 && list[0].get("command").and_then(Value::as_str).is_some_and(|c| c.contains(&format!("--agent-hook antigravity {event}")) && path_is_ours(command_exe(c), exes))
            })
        });
    if current && !stray {
        Detect::Connected
    } else {
        Detect::NeedsRepair
    }
}

/// The backup name for a config file we are about to change, for example
/// `hooks.json.before-ledge-20261226-111500`. The stamp is supplied by the
/// caller so this stays pure.
pub fn backup_name(file_name: &str, stamp: &str) -> String {
    format!("{file_name}.before-ledge-{stamp}")
}

/// A small line diff for the confirm step: `-` lines leave, `+` lines arrive,
/// unchanged lines are only counted. Long diffs are cut with a count, never
/// silently.
pub fn diff_preview(before: &str, after: &str) -> String {
    let old: Vec<&str> = before.lines().collect();
    let new: Vec<&str> = after.lines().collect();
    // Longest common subsequence over lines; config files are small.
    let (n, m) = (old.len(), new.len());
    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if old[i] == new[j] { dp[i + 1][j + 1] + 1 } else { dp[i + 1][j].max(dp[i][j + 1]) };
        }
    }
    let mut out: Vec<String> = vec![];
    let (mut i, mut j, mut same) = (0, 0, 0);
    while i < n && j < m {
        if old[i] == new[j] {
            same += 1;
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push(format!("- {}", old[i].trim()));
            i += 1;
        } else {
            out.push(format!("+ {}", new[j].trim()));
            j += 1;
        }
    }
    out.extend(old[i..].iter().map(|l| format!("- {}", l.trim())));
    out.extend(new[j..].iter().map(|l| format!("+ {}", l.trim())));
    if out.is_empty() {
        return "No change.".into();
    }
    let total = out.len();
    out.truncate(14);
    if total > 14 {
        out.push(format!("… and {} more changed lines", total - 14));
    }
    if same > 0 {
        out.push(format!("({same} lines stay as they are)"));
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opencode_connect_keeps_everything_else() {
        let before = r#"{"model":"x","plugin":["other-plugin",["./mine.js",{"a":1}]]}"#;
        let after = opencode_connect(Some(before), "C:/u/.config/opencode/plugins/ledge.js").unwrap();
        let v: Value = serde_json::from_str(&after).unwrap();
        assert_eq!(v["model"], "x");
        assert_eq!(v["plugin"].as_array().unwrap().len(), 3);
        assert!(opencode_connected(&after));
        // Connecting again refreshes our entry, never duplicates it.
        let again = opencode_connect(Some(&after), "D:/ledge.js").unwrap();
        let v: Value = serde_json::from_str(&again).unwrap();
        assert_eq!(v["plugin"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn opencode_disconnect_removes_only_ours() {
        let before = r#"{"plugin":["other","C:/x/plugins/ledge.js"],"theme":"dark"}"#;
        let after = opencode_disconnect(before).unwrap().unwrap();
        let v: Value = serde_json::from_str(&after).unwrap();
        assert_eq!(v["plugin"], json!(["other"]));
        assert_eq!(v["theme"], "dark");
        assert!(!opencode_connected(&after));
        // Nothing of ours: no write at all.
        assert_eq!(opencode_disconnect(r#"{"plugin":["other"]}"#).unwrap(), None);
        // Ours was the only entry: the key goes too.
        let after = opencode_disconnect(r#"{"plugin":["ledge.js"]}"#).unwrap().unwrap();
        assert_eq!(after.trim(), "{}");
    }

    #[test]
    fn bad_files_are_refused_not_rewritten() {
        assert!(opencode_connect(Some("{nope"), "ledge.js").is_err());
        assert!(opencode_connect(Some(r#"{"plugin":"x"}"#), "ledge.js").is_err());
        assert!(antigravity_connect(Some("[1]"), "ledge").is_err());
        assert!(antigravity_disconnect("{").is_err());
        // A missing or empty file is a fresh start, not an error.
        assert!(opencode_connect(None, "ledge.js").is_ok());
        assert!(antigravity_connect(Some("  "), "ledge").is_ok());
    }

    #[test]
    fn antigravity_owns_only_the_ledge_key() {
        let before = r#"{"my-hook":{"Stop":[{"command":"./x.sh"}]}}"#;
        let after = antigravity_connect(Some(before), "\"C:/ledge.exe\" --agent-hook antigravity").unwrap();
        let v: Value = serde_json::from_str(&after).unwrap();
        assert_eq!(v["my-hook"]["Stop"][0]["command"], "./x.sh");
        assert_eq!(v["ledge"]["Stop"][0]["command"], "\"C:/ledge.exe\" --agent-hook antigravity Stop");
        // Exactly the design set: no PreToolUse, no SessionStart/PostInvocation.
        let events: Vec<&str> = v["ledge"].as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(events, ["PreInvocation", "PostToolUse", "Stop"]);
        assert!(antigravity_connected(&after));
        let back = antigravity_disconnect(&after).unwrap().unwrap();
        let v: Value = serde_json::from_str(&back).unwrap();
        assert!(v.get("ledge").is_none() && v.get("my-hook").is_some());
        assert_eq!(antigravity_disconnect(&back).unwrap(), None);
    }

    #[test]
    fn disconnect_cleans_old_pretooluse_entries() {
        // An earlier install: the old event set under `ledge`, plus a stray
        // PreToolUse matcher group under another name. Somebody else's hook
        // in the same group must survive.
        let old = r#"{
          "ledge": {
            "SessionStart": [{"type":"command","command":"\"C:/old/ledge.exe\" --agent-hook antigravity SessionStart"}],
            "PreToolUse": [{"matcher":"*","hooks":[{"type":"command","command":"\"C:/old/ledge.exe\" --agent-hook antigravity PreToolUse"}]}],
            "Stop": [{"type":"command","command":"\"C:/old/ledge.exe\" --agent-hook antigravity Stop"}]
          },
          "mine": {
            "PreToolUse": [{"matcher":"*","hooks":[
              {"type":"command","command":"\"C:/old/ledge.exe\" --agent-hook antigravity PreToolUse"},
              {"type":"command","command":"./mine.sh"}
            ]}],
            "Stop": [{"type":"command","command":"./mine.sh"}]
          }
        }"#;
        assert_eq!(antigravity_state(Some(old), &["C:/ledge.exe"]), Detect::NeedsRepair);
        let back = antigravity_disconnect(old).unwrap().unwrap();
        let v: Value = serde_json::from_str(&back).unwrap();
        assert!(v.get("ledge").is_none());
        assert_eq!(v["mine"]["PreToolUse"][0]["hooks"].as_array().unwrap().len(), 1);
        assert_eq!(v["mine"]["PreToolUse"][0]["hooks"][0]["command"], "./mine.sh");
        assert_eq!(v["mine"]["Stop"][0]["command"], "./mine.sh");
        assert!(!back.contains("--agent-hook"));
        // Reconnecting over an old install cleans the strays too.
        let after = antigravity_connect(Some(old), "\"C:/ledge.exe\" --agent-hook antigravity").unwrap();
        assert_eq!(after.matches("PreToolUse").count(), 1, "only the user's own group stays: {after}");
        assert_eq!(antigravity_state(Some(&after), &["C:/ledge.exe"]), Detect::Connected);
    }

    #[test]
    fn plugin_file_reports_and_never_blocks() {
        let js = opencode_plugin(r"C:\Program Files\Ledge\ledge.exe");
        assert!(js.contains(PLUGIN_MARKER));
        assert!(js.contains(r#""C:\\Program Files\\Ledge\\ledge.exe""#));
        for event in ["session.status", "permission.asked", "permission.replied", "question.asked", "session.error", "session.deleted"] {
            assert!(js.contains(event), "{event}");
        }
        for gone in ["session.created", "session.idle", "tool.execute.before"] {
            assert!(!js.contains(gone), "{gone}");
        }
        assert!(js.contains("catch"));
    }

    #[test]
    fn event_files_and_backup_names() {
        let s = event_json("antigravity", "Stop", None, "C:/work/app", "abc", 42, 7).unwrap();
        let v: Value = serde_json::from_str(&s).unwrap();
        assert_eq!(
            (v["v"].as_i64(), v["source"].as_str(), v["session"].as_str(), v["project"].as_str(), v["cwd"].as_str(), v["phase"].as_str(), v["since"].as_i64(), v["window"].as_i64()),
            (Some(1), Some("antigravity"), Some("abc"), Some("app"), Some("C:/work/app"), Some("done"), Some(42), Some(7))
        );
        // And it reads back through the strict parser.
        let a = crate::agents::parse_event(&s, 100).unwrap();
        assert_eq!(a.phase, crate::agents::Phase::Done);
        // Session end and unknown events write nothing.
        assert!(event_json("claude", "SessionEnd", None, "C:/x", "s", 1, 0).is_none());
        assert!(event_json("opencode", "session.deleted", None, "C:/x", "s", 1, 0).is_none());
        assert!(event_json("opencode", "whatever", None, "C:/x", "s", 1, 0).is_none());
        assert!(event_json("evil", "Stop", None, "C:/x", "s", 1, 0).is_none());
        assert_eq!(backup_name("hooks.json", "20261226-111500"), "hooks.json.before-ledge-20261226-111500");
    }

    #[test]
    fn detection_states_follow_the_hook_path() {
        let exes = ["C:/Program Files/Ledge/ledge.exe", "C:/PROGRA~1/Ledge/ledge.exe"];
        // Claude Code through its status line.
        assert_eq!(claude_state(None, &exes), Detect::Found);
        assert_eq!(claude_state(Some(r#"{"statusLine":{"command":"other --claude-statusline"}}"#), &exes), Detect::NeedsRepair);
        assert_eq!(claude_state(Some(r#"{"statusLine":{"command":"\"C:/Program Files/Ledge/ledge.exe\" --claude-statusline"}}"#), &exes), Detect::Connected);
        assert_eq!(claude_state(Some(r#"{"statusLine":{"command":"C:/PROGRA~1/Ledge/ledge.exe --claude-statusline"}}"#), &exes), Detect::Connected);
        assert_eq!(claude_state(Some(r#"{"statusLine":{"command":"mine.sh"}}"#), &exes), Detect::Found);
        // OpenCode: config entry and plugin file must agree on this copy.
        let cfg = opencode_connect(None, "C:/u/.config/opencode/plugins/ledge.js").unwrap();
        let js = opencode_plugin(r"C:\Program Files\Ledge\ledge.exe");
        assert_eq!(opencode_state(Some(&cfg), Some(&js), &exes), Detect::Connected);
        assert_eq!(opencode_state(Some(&cfg), Some(&opencode_plugin(r"D:\old\ledge.exe")), &exes), Detect::NeedsRepair);
        assert_eq!(opencode_state(Some(&cfg), None, &exes), Detect::NeedsRepair);
        assert_eq!(opencode_state(None, Some(&js), &exes), Detect::NeedsRepair);
        assert_eq!(opencode_state(None, None, &exes), Detect::Found);
        assert_eq!(opencode_state(Some("{}"), Some("// somebody else's plugin"), &exes), Detect::Found);
        // Antigravity: exact events, current path.
        let hooks = antigravity_connect(None, "\"C:/Program Files/Ledge/ledge.exe\" --agent-hook antigravity").unwrap();
        assert_eq!(antigravity_state(Some(&hooks), &exes), Detect::Connected);
        assert_eq!(antigravity_state(Some(&hooks), &["D:/ledge.exe"]), Detect::NeedsRepair);
        assert_eq!(antigravity_state(Some("{}"), &exes), Detect::Found);
        assert_eq!(antigravity_state(None, &exes), Detect::Found);
    }

    #[test]
    fn codex_hooks_are_read_never_written() {
        let exes = ["C:/Program Files/Ledge/ledge.exe"];
        assert_eq!(codex_state(None, None, &exes), Detect::Found);
        assert_eq!(codex_state(Some("{}"), Some("model = \"gpt-5\"\n"), &exes), Detect::Found);
        // As hooks.json holds it, quotes escaped; and as config.toml does.
        let json = r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"\"C:/Program Files/Ledge/ledge.exe\" --agent-hook codex Stop"}]}]}}"#;
        assert_eq!(codex_state(Some(json), None, &exes), Detect::Connected);
        let toml = "[[hooks.Stop]]\ncommand = 'C:\\Program Files\\Ledge\\ledge.exe --agent-hook codex Stop'\n";
        assert_eq!(codex_state(None, Some(toml), &exes), Detect::Connected);
        // An old Ledge path is repair, not connected.
        let stale = r#"{"command":"\"D:/old/ledge.exe\" --agent-hook codex Stop"}"#;
        assert_eq!(codex_state(Some(stale), None, &exes), Detect::NeedsRepair);
        // Somebody else's Codex hook is none of ours.
        assert_eq!(codex_state(Some(r#"{"command":"my-hook --agent-hook codex Stop"}"#), None, &exes), Detect::NeedsRepair);
    }

    #[test]
    fn diff_shows_only_the_change() {
        let d = diff_preview("{\n  \"a\": 1\n}\n", "{\n  \"a\": 1,\n  \"ledge\": {}\n}\n");
        assert!(d.contains("+ \"ledge\": {}"), "{d}");
        assert!(d.contains("stay as they are"), "{d}");
        assert_eq!(diff_preview("x\n", "x\n"), "No change.");
    }
}
