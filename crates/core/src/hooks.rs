//! Connecting coding agents (OpenCode, Antigravity) so they report what they
//! are doing. Pure text in, text out: the shell does the file work.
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

function report(event, directory) {{
  try {{
    const child = spawn(EXE, ["--agent-hook", "opencode", String(event)], {{
      stdio: ["pipe", "ignore", "ignore"],
      windowsHide: true,
    }});
    child.on("error", () => {{}});
    child.stdin.end(JSON.stringify({{ cwd: directory || "" }}));
  }} catch {{}}
}}

export const LedgePlugin = async ({{ directory }}) => ({{
  event: async ({{ event }}) => {{
    const type = event && event.type;
    if (
      type === "session.created" ||
      type === "session.status" ||
      type === "session.idle" ||
      type === "session.error" ||
      type === "permission.asked" ||
      type === "tool.execute.before"
    ) {{
      report(type, directory);
    }}
  }},
}});

export default LedgePlugin;
"#
    )
}

/// Antigravity events Ledge listens to, and what each one means for the pill.
pub const ANTIGRAVITY_EVENTS: &[&str] = &["SessionStart", "PreInvocation", "PreToolUse", "PostInvocation", "Stop"];

/// Add (or refresh) the `ledge` hook in Antigravity's hooks file. Every other
/// hook name in the file is left alone. `command` is the full command prefix,
/// for example `"C:/…/ledge.exe" --agent-hook antigravity`.
pub fn antigravity_connect(text: Option<&str>, command: &str) -> Result<String, String> {
    let mut m = parse(text)?;
    let handler = |event: &str| json!({ "type": "command", "command": format!("{command} {event}"), "timeout": 5 });
    let mut ledge = Map::new();
    for event in ANTIGRAVITY_EVENTS {
        // Tool events take matcher groups; the rest take handlers directly.
        let value = if *event == "PreToolUse" { json!([{ "matcher": "*", "hooks": [handler(event)] }]) } else { json!([handler(event)]) };
        ledge.insert((*event).into(), value);
    }
    m.insert("ledge".into(), Value::Object(ledge));
    Ok(render(&m))
}

/// Remove only the `ledge` hook. `None` when there was nothing of ours.
pub fn antigravity_disconnect(text: &str) -> Result<Option<String>, String> {
    let mut m = parse(Some(text))?;
    if m.shift_remove("ledge").is_none() {
        return Ok(None);
    }
    Ok(Some(render(&m)))
}

pub fn antigravity_connected(text: &str) -> bool {
    parse(Some(text)).is_ok_and(|m| m.get("ledge").is_some_and(|v| v.to_string().contains("--agent-hook antigravity")))
}

/// What a hook event says about the agent, in one word for the status file.
pub fn phase(tool: Tool, event: &str) -> &'static str {
    match (tool, event) {
        (_, "Stop") | (_, "session.idle") => "done",
        (_, "session.error") => "failed",
        (_, "permission.asked") => "needs-you",
        _ => "working",
    }
}

/// The status file a hook leaves behind. Only what the pill needs: never the
/// prompt, never tool arguments.
pub fn status_json(tool: Tool, event: &str, cwd: &str, session: &str, at: i64) -> String {
    let v = json!({
        "tool": tool.id(),
        "event": event,
        "phase": phase(tool, event),
        "cwd": cwd,
        "session": session,
        "at": at,
    });
    serde_json::to_string_pretty(&v).unwrap_or_default() + "\n"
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
        assert_eq!(v["ledge"]["PreToolUse"][0]["matcher"], "*");
        assert_eq!(v["ledge"]["PreToolUse"][0]["hooks"][0]["timeout"], 5);
        assert!(antigravity_connected(&after));
        let back = antigravity_disconnect(&after).unwrap().unwrap();
        let v: Value = serde_json::from_str(&back).unwrap();
        assert!(v.get("ledge").is_none() && v.get("my-hook").is_some());
        assert_eq!(antigravity_disconnect(&back).unwrap(), None);
    }

    #[test]
    fn plugin_file_reports_and_never_blocks() {
        let js = opencode_plugin(r"C:\Program Files\Ledge\ledge.exe");
        assert!(js.contains(PLUGIN_MARKER));
        assert!(js.contains(r#""C:\\Program Files\\Ledge\\ledge.exe""#));
        assert!(js.contains("session.idle") && js.contains("permission.asked"));
        assert!(js.contains("catch"));
    }

    #[test]
    fn status_and_backup_names() {
        let s = status_json(Tool::Antigravity, "Stop", "C:/work", "abc", 42);
        let v: Value = serde_json::from_str(&s).unwrap();
        assert_eq!((v["tool"].as_str(), v["phase"].as_str(), v["at"].as_i64()), (Some("antigravity"), Some("done"), Some(42)));
        assert_eq!(phase(Tool::OpenCode, "permission.asked"), "needs-you");
        assert_eq!(phase(Tool::OpenCode, "session.error"), "failed");
        assert_eq!(backup_name("hooks.json", "20261226-111500"), "hooks.json.before-ledge-20261226-111500");
    }

    #[test]
    fn diff_shows_only_the_change() {
        let d = diff_preview("{\n  \"a\": 1\n}\n", "{\n  \"a\": 1,\n  \"ledge\": {}\n}\n");
        assert!(d.contains("+ \"ledge\": {}"), "{d}");
        assert!(d.contains("stay as they are"), "{d}");
        assert_eq!(diff_preview("x\n", "x\n"), "No change.");
    }
}
