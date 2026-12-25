//! The agent's policy: what may run, what must ask, and what never runs.
//!
//! The model proposes a typed tool call; only this module and the user decide.
//! It is pure logic with no Windows and no network, so every rule is tested.
//! Section 7.4 to 7.6 of the engineering design is the specification.

use std::collections::{BTreeMap, HashSet};

/// How much the agent may do without asking (7.5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Every tool call asks first, with the exact program, arguments and folder.
    #[default]
    Ask,
    /// Enabled tools run inside approved folders. Expires back to `Ask`:
    /// `until` is a Unix time, 30 minutes after the user switched it on.
    Full { until: i64 },
}

impl Mode {
    /// Full mode lasts 30 minutes, then it is Ask again.
    pub fn full_from(now: i64) -> Mode {
        Mode::Full { until: now + 30 * 60 }
    }
    pub fn is_full(self, now: i64) -> bool {
        matches!(self, Mode::Full { until } if now < until)
    }
    /// Seconds of Full left, for the red dot and its countdown; 0 in Ask mode.
    pub fn full_left(self, now: i64) -> i64 {
        match self {
            Mode::Full { until } => (until - now).max(0),
            Mode::Ask => 0,
        }
    }
}

/// How dangerous a tool is (7.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Risk {
    Read,
    Low,
    Private,
    Change,
}

/// The typed tools of 7.4, and only those. There is no free shell, and no
/// desktop-driving tool: that part of the design is not being built.
pub const TOOLS: &[(&str, Risk)] = &[
    ("list_windows", Risk::Read),
    ("system_info", Risk::Read),
    ("search_file_names", Risk::Read),
    ("open_app", Risk::Low),
    ("focus_window", Risk::Low),
    ("open_folder", Risk::Low),
    ("open_link", Risk::Low),
    ("set_volume", Risk::Low),
    ("set_brightness", Risk::Low),
    ("timer", Risk::Low),
    ("todo", Risk::Low),
    ("read_file", Risk::Private),
    ("read_clipboard", Risk::Private),
    ("write_file", Risk::Change),
    ("move_file", Risk::Change),
    ("run_command", Risk::Change),
];

pub fn risk(tool: &str) -> Option<Risk> {
    TOOLS.iter().find(|(n, _)| *n == tool).map(|(_, r)| *r)
}

/// Each tool has its own switch, off until enabled, except read and low ones (7.4).
pub fn default_enabled(tool: &str) -> bool {
    matches!(risk(tool), Some(Risk::Read | Risk::Low))
}

/// One proposed tool call. `arg` is the main target: a path, an address, an app
/// name, or for `run_command` the program; `argv` is its argument list, never a
/// shell string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub tool: String,
    pub arg: String,
    pub argv: Vec<String>,
}

impl Call {
    pub fn new(tool: &str, arg: &str) -> Call {
        Call { tool: tool.into(), arg: arg.into(), argv: vec![] }
    }
    pub fn command(program: &str, argv: &[&str]) -> Call {
        Call { tool: "run_command".into(), arg: program.into(), argv: argv.iter().map(|s| s.to_string()).collect() }
    }
    /// The exact thing an approval card shows, and what a session grant covers.
    pub fn exact(&self) -> String {
        if self.argv.is_empty() {
            format!("{} {}", self.tool, self.arg)
        } else {
            format!("{} {} {}", self.tool, self.arg, self.argv.join(" "))
        }
    }
}

/// The user's switches and approved folders.
#[derive(Clone, Debug, Default)]
pub struct Policy {
    /// Per-tool switches. A tool not named here uses `default_enabled`.
    pub enabled: BTreeMap<String, bool>,
    /// Folders file tools may work in without asking in Full mode.
    pub approved_folders: Vec<String>,
}

impl Policy {
    pub fn is_enabled(&self, tool: &str) -> bool {
        self.enabled.get(tool).copied().unwrap_or_else(|| default_enabled(tool))
    }
}

/// "Allow this exact command for this session" grants (7.5). In memory only;
/// they die with the session and the agent cannot add to them itself.
#[derive(Clone, Debug, Default)]
pub struct Grants {
    exact: HashSet<String>,
}

impl Grants {
    pub fn allow_exact(&mut self, call: &Call) {
        self.exact.insert(call.exact());
    }
    pub fn covers(&self, call: &Call) -> bool {
        self.exact.contains(&call.exact())
    }
    pub fn clear(&mut self) {
        self.exact.clear();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Ask,
    Deny,
}

/// Decide one call. `tainted` is true once the agent has read text from a web
/// page, file, screen or clipboard in this task: such text is data, never an
/// instruction, so changing tools ask again even in Full mode (7.6).
/// The reason is for the approval card and the history log.
pub fn decide(call: &Call, mode: Mode, policy: &Policy, grants: &Grants, now: i64, tainted: bool) -> (Decision, &'static str) {
    // The agent can never change its own mode, grants, policy or log (7.6),
    // and destructive things are not tools at all in this version (7.5):
    // delete, send, pay, install and administrator rights are denied outright.
    if is_forbidden(&call.tool) {
        return (Decision::Deny, "never allowed");
    }
    let Some(risk) = risk(&call.tool) else {
        return (Decision::Deny, "unknown tool");
    };
    if !valid(call) {
        return (Decision::Deny, "the arguments are not safe");
    }
    if !policy.is_enabled(&call.tool) {
        return (Decision::Deny, "this tool is switched off");
    }
    if tainted && risk == Risk::Change {
        return (Decision::Ask, "something read from outside could be steering this");
    }
    if grants.covers(call) {
        return (Decision::Allow, "you allowed this exact command for this session");
    }
    // Scripts and shells can do anything, so they ask in both modes (7.5).
    if call.tool == "run_command" && is_shell(&call.arg) {
        return (Decision::Ask, "a shell or script can do anything");
    }
    if !mode.is_full(now) {
        return (Decision::Ask, "Ask mode: every action waits for your yes");
    }
    // Full mode: enabled tools run, inside approved folders (7.5).
    if needs_folder(&call.tool) && !policy.approved_folders.iter().any(|f| inside(&call.arg, f)) {
        return (Decision::Ask, "outside the approved folders");
    }
    (Decision::Allow, "Full mode, enabled tool")
}

/// Tools that must never exist, however the model names them.
fn is_forbidden(tool: &str) -> bool {
    let t = tool.to_lowercase();
    const WORDS: &[&str] = &["delete", "remove_file", "send", "pay", "install", "admin", "elevate", "set_mode", "grant", "policy", "log", "credential", "password"];
    WORDS.iter().any(|w| t == *w || t.starts_with(&format!("{w}_")) || t.ends_with(&format!("_{w}")))
}

/// Argument shapes that are refused before any asking.
fn valid(call: &Call) -> bool {
    match call.tool.as_str() {
        "open_link" => call.arg.starts_with("https://") && call.arg.len() > 8,
        "run_command" => !call.arg.trim().is_empty() && !call.arg.contains(['\n', '\r', ';', '&', '|', '>', '<', '`']),
        "timer" => call.arg.parse::<i64>().is_ok_and(|m| (1..=600).contains(&m)),
        "set_volume" | "set_brightness" => call.arg.parse::<i64>().is_ok_and(|v| (0..=100).contains(&v)),
        "read_file" | "write_file" | "move_file" | "open_folder" | "search_file_names" => is_absolute(&call.arg),
        _ => true,
    }
}

fn needs_folder(tool: &str) -> bool {
    matches!(tool, "read_file" | "write_file" | "move_file" | "search_file_names")
}

pub fn is_shell(program: &str) -> bool {
    let base = program.rsplit(['\\', '/']).next().unwrap_or(program).to_lowercase();
    let base = base.strip_suffix(".exe").unwrap_or(&base);
    matches!(base, "powershell" | "pwsh" | "cmd" | "python" | "python3" | "py" | "node" | "wscript" | "cscript" | "mshta" | "rundll32" | "regsvr32" | "bash" | "sh")
}

fn is_absolute(path: &str) -> bool {
    let p = path.replace('/', "\\");
    (p.len() > 2 && p.as_bytes()[1] == b':' && p.as_bytes()[2] == b'\\') || p.starts_with("\\\\")
}

/// Is `path` inside `folder`, after resolving `.` and `..` on paper?
/// `C:\Users\Yasir\Documents\..\secret` is not inside Documents.
pub fn inside_any(folders: &[String], path: &str) -> bool {
    folders.iter().any(|f| inside(path, f))
}

pub fn inside(path: &str, folder: &str) -> bool {
    let (Some(p), Some(f)) = (normalise(path), normalise(folder)) else { return false };
    p == f || p.starts_with(&format!("{f}\\"))
}

fn normalise(path: &str) -> Option<String> {
    if !is_absolute(path) {
        return None;
    }
    let mut parts: Vec<String> = vec![];
    for part in path.replace('/', "\\").split('\\') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p.to_lowercase()),
        }
    }
    Some(parts.join("\\"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> Policy {
        Policy { enabled: BTreeMap::new(), approved_folders: vec!["C:\\Users\\Yasir\\Documents".into()] }
    }
    fn full() -> Mode {
        Mode::full_from(1_000)
    }
    fn decide_at(call: &Call, mode: Mode, policy: &Policy) -> Decision {
        decide(call, mode, policy, &Grants::default(), 1_000, false).0
    }

    #[test]
    fn ask_is_the_default_and_asks_for_everything() {
        assert_eq!(Mode::default(), Mode::Ask);
        for (tool, arg) in [("list_windows", ""), ("open_app", "Chrome"), ("timer", "10")] {
            assert_eq!(decide_at(&Call::new(tool, arg), Mode::Ask, &policy()), Decision::Ask, "{tool}");
        }
        // Even a read tool asks in Ask mode, once it is enabled.
        let mut p = policy();
        p.enabled.insert("read_file".into(), true);
        assert_eq!(decide_at(&Call::new("read_file", "C:\\Users\\Yasir\\Documents\\a.txt"), Mode::Ask, &p), Decision::Ask);
    }

    #[test]
    fn full_runs_enabled_tools_and_expires() {
        assert_eq!(decide_at(&Call::new("open_app", "Chrome"), full(), &policy()), Decision::Allow);
        assert_eq!(decide_at(&Call::new("list_windows", ""), full(), &policy()), Decision::Allow);
        // 30 minutes later it is Ask again.
        let later = decide(&Call::new("open_app", "Chrome"), full(), &policy(), &Grants::default(), 1_000 + 30 * 60, false).0;
        assert_eq!(later, Decision::Ask);
        assert_eq!(full().full_left(1_000), 30 * 60);
        assert_eq!(Mode::Ask.full_left(1_000), 0);
    }

    #[test]
    fn switched_off_and_unknown_tools_are_denied() {
        // Private and change tools are off until enabled, in both modes.
        for mode in [Mode::Ask, full()] {
            assert_eq!(decide_at(&Call::new("read_clipboard", ""), mode, &policy()), Decision::Deny);
            assert_eq!(decide_at(&Call::command("git", &["status"]), mode, &policy()), Decision::Deny);
            assert_eq!(decide_at(&Call::new("fly_to_moon", ""), mode, &policy()), Decision::Deny);
        }
        let mut p = policy();
        p.enabled.insert("open_app".into(), false);
        assert_eq!(decide_at(&Call::new("open_app", "Chrome"), full(), &p), Decision::Deny);
    }

    #[test]
    fn destructive_and_self_changing_tools_never_run() {
        let mut p = policy();
        for tool in ["delete_file", "send_email", "pay", "install_app", "run_as_admin", "set_mode", "edit_policy", "clear_log", "read_password"] {
            p.enabled.insert(tool.into(), true);
            assert_eq!(decide_at(&Call::new(tool, "x"), full(), &p), Decision::Deny, "{tool}");
        }
    }

    #[test]
    fn shells_ask_in_both_modes() {
        let mut p = policy();
        p.enabled.insert("run_command".into(), true);
        for program in ["powershell", "C:\\Windows\\System32\\cmd.exe", "python", "node.exe", "pwsh"] {
            assert_eq!(decide_at(&Call::command(program, &["-c", "dir"]), full(), &p), Decision::Ask, "{program}");
        }
        assert_eq!(decide_at(&Call::command("git", &["status"]), full(), &p), Decision::Allow);
        // A shell string is not a program.
        assert_eq!(decide_at(&Call::command("git status; rm -rf .", &[]), full(), &p), Decision::Deny);
    }

    #[test]
    fn file_tools_stay_in_approved_folders_in_full_mode() {
        let mut p = policy();
        p.enabled.insert("write_file".into(), true);
        p.enabled.insert("read_file".into(), true);
        assert_eq!(decide_at(&Call::new("write_file", "C:\\Users\\Yasir\\Documents\\notes.txt"), full(), &p), Decision::Allow);
        assert_eq!(decide_at(&Call::new("write_file", "C:\\Windows\\system32\\x.dll"), full(), &p), Decision::Ask);
        assert_eq!(decide_at(&Call::new("read_file", "C:\\Users\\Yasir\\Documents\\..\\secret.txt"), full(), &p), Decision::Ask, ".. must not escape");
        assert_eq!(decide_at(&Call::new("read_file", "relative\\path.txt"), full(), &p), Decision::Deny);
        assert!(inside("c:/users/yasir/documents/a/b.txt", "C:\\Users\\Yasir\\Documents"));
        assert!(!inside("C:\\Users\\Yasir\\Documents2\\a.txt", "C:\\Users\\Yasir\\Documents"), "a shared prefix is not inside");
    }

    #[test]
    fn session_grants_cover_the_exact_command_only() {
        let mut grants = Grants::default();
        let call = Call::command("git", &["status"]);
        let mut p = policy();
        p.enabled.insert("run_command".into(), true);
        assert_eq!(decide(&call, Mode::Ask, &p, &grants, 1_000, false).0, Decision::Ask);
        grants.allow_exact(&call);
        assert_eq!(decide(&call, Mode::Ask, &p, &grants, 1_000, false).0, Decision::Allow);
        // Another argument is another command.
        assert_eq!(decide(&Call::command("git", &["push"]), Mode::Ask, &p, &grants, 1_000, false).0, Decision::Ask);
        grants.clear();
        assert_eq!(decide(&call, Mode::Ask, &p, &grants, 1_000, false).0, Decision::Ask);
    }

    #[test]
    fn outside_text_makes_changing_tools_ask_again() {
        let mut p = policy();
        p.enabled.insert("write_file".into(), true);
        let call = Call::new("write_file", "C:\\Users\\Yasir\\Documents\\a.txt");
        assert_eq!(decide(&call, full(), &p, &Grants::default(), 1_000, true).0, Decision::Ask);
        // Reading is still fine; it changes nothing.
        assert_eq!(decide(&Call::new("list_windows", ""), full(), &p, &Grants::default(), 1_000, true).0, Decision::Allow);
    }

    #[test]
    fn argument_shapes_are_checked() {
        assert_eq!(decide_at(&Call::new("open_link", "https://example.com"), full(), &policy()), Decision::Allow);
        assert_eq!(decide_at(&Call::new("open_link", "http://example.com"), full(), &policy()), Decision::Deny);
        assert_eq!(decide_at(&Call::new("open_link", "file:///C:/secret"), full(), &policy()), Decision::Deny);
        assert_eq!(decide_at(&Call::new("timer", "10"), full(), &policy()), Decision::Allow);
        assert_eq!(decide_at(&Call::new("timer", "0"), full(), &policy()), Decision::Deny);
        assert_eq!(decide_at(&Call::new("set_volume", "50"), full(), &policy()), Decision::Allow);
        assert_eq!(decide_at(&Call::new("set_volume", "500"), full(), &policy()), Decision::Deny);
    }
}
