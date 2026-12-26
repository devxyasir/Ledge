//! Classifying how a coding agent stands on this PC, from evidence the
//! shell gathered read-only: files, folders and `PATH` existence, plus
//! version text it already has. Nothing here runs a found program —
//! detection that executes what it finds is how a shell gets owned.
//! `hooks` decides whether Ledge's own entries are current; this
//! module folds that answer together with installed-or-not into the
//! one state the UI shows.

/// The coding agents Ledge knows how to look for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentKind {
    Claude,
    Codex,
    OpenCode,
    Antigravity,
}
impl AgentKind {
    pub const ALL: [AgentKind; 4] = [AgentKind::Claude, AgentKind::Codex, AgentKind::OpenCode, AgentKind::Antigravity];
    pub fn id(self) -> &'static str {
        self.spec().id
    }
    pub fn name(self) -> &'static str {
        self.spec().name
    }
    pub fn from_id(id: &str) -> Option<AgentKind> {
        spec_by_id(id).map(|s| s.kind)
    }
    pub fn spec(self) -> &'static AgentSpec {
        AGENTS.iter().find(|s| s.kind == self).expect("every kind is listed")
    }
}

/// Where one agent keeps things. Paths are relative to the user's home
/// folder, with forward slashes; the shell joins them onto the real
/// home (or onto `home_env` when that variable is set, in which case
/// it replaces the home-relative folder the config lives in — see
/// each entry). These mirror what `hooks` and the shell already use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AgentSpec {
    pub kind: AgentKind,
    /// `claude`, `codex`, `opencode` or `antigravity`, as event files
    /// and `usage::AgentStat` already spell them.
    pub id: &'static str,
    pub name: &'static str,
    /// Program names to look for on `PATH`, in preference order.
    pub exe_names: &'static [&'static str],
    /// The config file whose presence means the agent has run here.
    pub config_rel: &'static str,
    /// A second config file that also counts, when the agent has one.
    pub alt_config_rel: Option<&'static str>,
    /// Folder holding session files, for counting real sessions.
    pub session_rel: &'static str,
    /// Environment variable that moves the agent's home folder, when
    /// it has one. It points at the folder `config_rel` sits in,
    /// not at the home folder itself.
    pub home_env: Option<&'static str>,
    /// npm package names whose `package.json` names this agent's
    /// version. Empty when no such package is known — the version
    /// then stays unknown rather than being guessed.
    pub package_names: &'static [&'static str],
}

pub const AGENTS: &[AgentSpec] = &[
    AgentSpec {
        kind: AgentKind::Claude,
        id: "claude",
        name: "Claude Code",
        exe_names: &["claude.exe", "claude.cmd"],
        config_rel: ".claude/settings.json",
        alt_config_rel: None,
        // One folder per project, one .jsonl per session inside.
        session_rel: ".claude/projects",
        home_env: Some("CLAUDE_CONFIG_DIR"),
        package_names: &["@anthropic-ai/claude-code"],
    },
    AgentSpec {
        kind: AgentKind::Codex,
        id: "codex",
        name: "Codex",
        exe_names: &["codex.exe", "codex.cmd", "codex.bat", "codex"],
        config_rel: ".codex/config.toml",
        alt_config_rel: Some(".codex/hooks.json"),
        // Dated folders of rollout .jsonl files.
        session_rel: ".codex/sessions",
        home_env: Some("CODEX_HOME"),
        package_names: &["@openai/codex"],
    },
    AgentSpec {
        kind: AgentKind::OpenCode,
        id: "opencode",
        name: "OpenCode",
        exe_names: &["opencode.exe", "opencode.cmd", "opencode.bat", "opencode"],
        config_rel: ".config/opencode/opencode.json",
        alt_config_rel: Some(".config/opencode/plugins/ledge.js"),
        // Older versions: one folder per session of message files.
        // Newer ones keep a database beside it (opencode.db), which
        // the shell reads for counts; this folder may not exist.
        session_rel: ".local/share/opencode/storage/message",
        home_env: Some("OPENCODE_CONFIG_DIR"),
        package_names: &["opencode-ai", "@opencode/cli", "opencode"],
    },
    AgentSpec {
        kind: AgentKind::Antigravity,
        id: "antigravity",
        name: "Antigravity",
        exe_names: &["agy.exe", "agy.cmd", "agy.bat", "agy"],
        config_rel: ".gemini/config/hooks.json",
        alt_config_rel: None,
        // The CLI's own folder. Its presence says the agent has run;
        // no session count is read from it yet, so none is shown.
        session_rel: ".gemini/antigravity-cli",
        home_env: None,
        package_names: &[],
    },
];

pub fn spec_by_id(id: &str) -> Option<&'static AgentSpec> {
    AGENTS.iter().find(|s| s.id == id)
}

/// What the shell found, read-only. Every field may be missing: a
/// tool that left nothing behind is simply not installed, and a
/// version nobody could read stays `None`, never a made-up number.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Evidence {
    /// A program of this name exists on `PATH` or in a known place.
    pub exe_found: bool,
    /// Where it was found, when the shell knows. Display only.
    pub exe_path: Option<String>,
    /// The agent's config file (or its alternate) exists.
    pub config_found: bool,
    /// Ledge's hook/status entry is present and points at this copy
    /// of Ledge (what `hooks::*_state` calls `Connected`).
    pub hooks_connected: bool,
    /// A Ledge entry is present but stale: an old `ledge.exe` path or
    /// an old event set (`hooks::Detect::NeedsRepair`).
    pub hooks_stale: bool,
    /// Session files counted under the agent's session folder.
    pub session_files: u64,
    /// Version text already read from a `package.json` or from
    /// output the user pasted — never by running the program.
    pub version: Option<String>,
}
impl Evidence {
    /// Anything at all that says this agent is, or was, on this PC.
    /// A hook entry alone does not count: that may be left behind.
    pub fn installed(&self) -> bool {
        self.exe_found || self.exe_path.as_deref().is_some_and(|p| !p.trim().is_empty()) || self.config_found || self.session_files > 0 || self.version.as_deref().is_some_and(|v| !v.trim().is_empty())
    }
}

/// How one agent stands, as the UI shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    NotInstalled,
    /// Here, but not reporting to Ledge.
    Installed,
    Connected,
    /// A Ledge entry is there but wrong; reconnecting fixes it.
    NeedsRepair,
}
impl State {
    pub fn id(self) -> &'static str {
        match self {
            State::NotInstalled => "not-installed",
            State::Installed => "installed",
            State::Connected => "connected",
            State::NeedsRepair => "needs-repair",
        }
    }
    pub fn from_id(id: &str) -> Option<State> {
        [State::NotInstalled, State::Installed, State::Connected, State::NeedsRepair].into_iter().find(|s| s.id() == id)
    }
    /// The English label, which is also its i18n key (`i18n::tr`).
    pub fn label_key(self) -> &'static str {
        match self {
            State::NotInstalled => "Not installed",
            State::Installed => "Installed",
            State::Connected => "Connected",
            State::NeedsRepair => "Needs repair",
        }
    }
}

/// A state plus why, as an English sentence that is also its i18n key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub state: State,
    pub reason_key: &'static str,
}

/// Fold evidence into one state. Stale beats connected (both set
/// means part of the wiring is old), and a hook entry with no agent
/// behind it needs repair rather than reading as connected.
pub fn classify(evidence: &Evidence) -> Verdict {
    let installed = evidence.installed();
    let verdict = |state, reason_key| Verdict { state, reason_key };
    if evidence.hooks_stale {
        return if installed { verdict(State::NeedsRepair, "Connected to an old copy of Ledge") } else { verdict(State::NeedsRepair, "A Ledge entry is left behind, but the program was not found") };
    }
    if evidence.hooks_connected {
        return if installed { verdict(State::Connected, "Connected to Ledge") } else { verdict(State::NeedsRepair, "A Ledge entry is left behind, but the program was not found") };
    }
    if !installed {
        return verdict(State::NotInstalled, "Not found on this PC");
    }
    if evidence.exe_found || evidence.exe_path.as_deref().is_some_and(|p| !p.trim().is_empty()) {
        verdict(State::Installed, "Installed, not connected to Ledge")
    } else {
        // Config, sessions or a version, but no program found: it was
        // here, or it lives somewhere PATH does not reach.
        verdict(State::Installed, "Its files are here, but the program was not found")
    }
}

/// A version worth showing: starts with a digit (a leading `v` is
/// dropped), plain version characters only, never a range or a word.
fn clean_version(raw: &str) -> Option<String> {
    let v = raw.trim().trim_start_matches(['v', 'V']);
    if !v.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        return None;
    }
    if !v.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_')) {
        return None;
    }
    Some(v.chars().take(32).collect())
}

/// The version a `package.json` names, when the package is one of
/// `names`. With no names given, any package's version is taken.
/// A `package.json` with no name proves nothing when names are
/// given: a plugin folder's file is not the agent's version.
pub fn version_from_package_json(text: &str, names: &[&str]) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    if !names.is_empty() {
        let name = value.get("name")?.as_str()?;
        if !names.iter().any(|n| name.eq_ignore_ascii_case(n)) {
            return None;
        }
    }
    clean_version(value.get("version")?.as_str()?)
}

/// [`version_from_package_json`] with the agent's own package names.
/// `None` for an agent with no known package, whatever the text says.
pub fn agent_version_from_package_json(kind: AgentKind, text: &str) -> Option<String> {
    let names = kind.spec().package_names;
    if names.is_empty() {
        return None;
    }
    version_from_package_json(text, names)
}

/// The first version-shaped token in `--version` output the user or
/// a log already produced: `claude 2.1.0 (Claude Code)`,
/// `codex-cli 0.42.0`, `v1.2`. Two or three numeric parts, with an
/// optional `-prerelease`/`+build` tail. A four-part number is an
/// address, not a version, and is passed over.
pub fn version_from_cli_output(text: &str) -> Option<String> {
    for token in text.split_whitespace() {
        let token = token.trim_matches(|c: char| matches!(c, ',' | ';' | '(' | ')' | '[' | ']' | '"' | '\''));
        if let Some(version) = parse_version_token(token) {
            return Some(version);
        }
    }
    None
}

fn parse_version_token(token: &str) -> Option<String> {
    let body = token.strip_prefix(['v', 'V']).unwrap_or(token);
    let (core, tail) = match body.find(['-', '+']) {
        Some(i) => (&body[..i], &body[i..]),
        None => (body, ""),
    };
    let parts: Vec<&str> = core.split('.').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    // Each part a plain number, and not a year-led date like 2026.12.26.
    if parts.iter().any(|p| p.is_empty() || p.len() > 5 || !p.chars().all(|c| c.is_ascii_digit())) {
        return None;
    }
    if parts[0].len() == 4 && parts[0].starts_with("20") {
        return None;
    }
    if !tail.is_empty() && !tail[1..].chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+')) {
        return None;
    }
    clean_version(token)
}

/// Usage numbers that are real, or nothing. Every field is optional
/// because every source is: a missing reading stays missing, and a
/// zero from an empty read is dropped rather than shown as a fact.
/// When nothing real remains, the whole thing is `None` and the UI
/// shows no usage line at all — never an invented zero.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Usage {
    pub sessions: Option<u64>,
    pub tokens: Option<u64>,
    pub cost_usd: Option<f64>,
    /// Last activity, Unix seconds.
    pub last_active: Option<i64>,
}

pub fn usage_or_none(sessions: Option<u64>, tokens: Option<u64>, cost_usd: Option<f64>, last_active: Option<i64>) -> Option<Usage> {
    let usage =
        Usage { sessions: sessions.filter(|n| *n > 0), tokens: tokens.filter(|n| *n > 0), cost_usd: cost_usd.filter(|n| *n > 0.0 && n.is_finite()), last_active: last_active.filter(|n| *n > 0) };
    (usage != Usage::default()).then_some(usage)
}

/// The same, from what `usage` already read off this PC. Its `last`
/// of 0 means unknown, and unknown is not a date.
pub fn usage_from_stat(stat: &crate::usage::AgentStat) -> Option<Usage> {
    usage_or_none(stat.sessions, stat.tokens, stat.cost_usd, Some(stat.last))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn evidence() -> Evidence {
        Evidence::default()
    }

    #[test]
    fn agents_are_listed_with_their_paths() {
        assert_eq!(AGENTS.len(), 4);
        for kind in AgentKind::ALL {
            let spec = kind.spec();
            assert_eq!(AgentKind::from_id(spec.id), Some(kind));
            assert_eq!(kind.id(), spec.id);
            assert!(!spec.exe_names.is_empty());
            assert!(!spec.config_rel.starts_with('/') && !spec.config_rel.contains('\\'), "{}", spec.config_rel);
            assert!(!spec.session_rel.starts_with('/') && !spec.session_rel.contains('\\'), "{}", spec.session_rel);
        }
        assert_eq!(spec_by_id("claude").unwrap().config_rel, ".claude/settings.json");
        assert_eq!(spec_by_id("codex").unwrap().session_rel, ".codex/sessions");
        assert_eq!(spec_by_id("opencode").unwrap().config_rel, ".config/opencode/opencode.json");
        assert_eq!(spec_by_id("antigravity").unwrap().config_rel, ".gemini/config/hooks.json");
        assert_eq!(spec_by_id("nope"), None);
    }

    #[test]
    fn classify_folds_the_evidence() {
        assert_eq!(classify(&evidence()).state, State::NotInstalled);

        let mut ev = evidence();
        ev.exe_found = true;
        ev.exe_path = Some("C:/Users/y/.local/bin/claude.exe".into());
        let v = classify(&ev);
        assert_eq!(v.state, State::Installed);
        assert_eq!(v.reason_key, "Installed, not connected to Ledge");

        ev.hooks_connected = true;
        assert_eq!(classify(&ev).state, State::Connected);

        // Stale beats connected: part of the wiring is old.
        ev.hooks_stale = true;
        let v = classify(&ev);
        assert_eq!(v.state, State::NeedsRepair);
        assert_eq!(v.reason_key, "Connected to an old copy of Ledge");
    }

    #[test]
    fn leftovers_and_files_without_a_program() {
        // A hook entry with no agent behind it is not "connected".
        let mut ev = evidence();
        ev.hooks_connected = true;
        assert_eq!(classify(&ev).state, State::NeedsRepair);

        // Config and sessions but no program: installed, said plainly.
        let mut ev = evidence();
        ev.config_found = true;
        ev.session_files = 12;
        let v = classify(&ev);
        assert_eq!(v.state, State::Installed);
        assert_eq!(v.reason_key, "Its files are here, but the program was not found");

        // A version alone still means it is here; an empty one does not.
        let mut ev = evidence();
        ev.version = Some("1.2.3".into());
        assert_eq!(classify(&ev).state, State::Installed);
        ev.version = Some("  ".into());
        assert_eq!(classify(&ev).state, State::NotInstalled);
    }

    #[test]
    fn version_from_package_json_needs_the_right_package() {
        let names = AgentKind::OpenCode.spec().package_names;
        assert_eq!(version_from_package_json(r#"{"name":"opencode-ai","version":"1.2.3"}"#, names).as_deref(), Some("1.2.3"));
        assert_eq!(version_from_package_json(r#"{"name":"my-plugin","version":"9.9.9"}"#, names), None);
        assert_eq!(version_from_package_json(r#"{"version":"9.9.9"}"#, names), None);
        assert_eq!(version_from_package_json(r#"{"name":"opencode-ai","version":"latest"}"#, names), None);
        assert_eq!(version_from_package_json("not json", names), None);
        // No names given: any package's version, a leading v dropped.
        assert_eq!(version_from_package_json(r#"{"name":"x","version":"v2.0.0-beta.1"}"#, &[]).as_deref(), Some("2.0.0-beta.1"));
        assert_eq!(agent_version_from_package_json(AgentKind::Claude, r#"{"name":"@anthropic-ai/claude-code","version":"2.1.0"}"#).as_deref(), Some("2.1.0"));
        // Antigravity has no known package: never guessed.
        assert_eq!(agent_version_from_package_json(AgentKind::Antigravity, r#"{"name":"agy","version":"1.0.0"}"#), None);
    }

    #[test]
    fn version_from_cli_output_finds_the_version() {
        assert_eq!(version_from_cli_output("claude 2.1.0 (Claude Code)").as_deref(), Some("2.1.0"));
        assert_eq!(version_from_cli_output("codex-cli 0.42.0").as_deref(), Some("0.42.0"));
        assert_eq!(version_from_cli_output("agy version v1.0.5\n").as_deref(), Some("1.0.5"));
        assert_eq!(version_from_cli_output("opencode 1.2.3-beta.1").as_deref(), Some("1.2.3-beta.1"));
        assert_eq!(version_from_cli_output("no version here"), None);
        assert_eq!(version_from_cli_output(""), None);
        // An address and a date are not versions.
        assert_eq!(version_from_cli_output("listening on 127.0.0.1"), None);
        assert_eq!(version_from_cli_output("built 2026.12.26"), None);
    }

    #[test]
    fn usage_is_real_or_nothing() {
        assert_eq!(usage_or_none(None, None, None, None), None);
        // Zeros from an empty read are not facts.
        assert_eq!(usage_or_none(Some(0), Some(0), Some(0.0), Some(0)), None);
        let usage = usage_or_none(Some(3), None, Some(1.25), Some(1_700_000_000)).unwrap();
        assert_eq!(usage.sessions, Some(3));
        assert_eq!(usage.tokens, None);
        assert_eq!(usage.cost_usd, Some(1.25));

        let mut stat = crate::usage::AgentStat::new("claude");
        assert_eq!(usage_from_stat(&stat), None);
        stat.sessions = Some(42);
        stat.last = 1_700_000_000;
        let usage = usage_from_stat(&stat).unwrap();
        assert_eq!(usage.sessions, Some(42));
        assert_eq!(usage.last_active, Some(1_700_000_000));
    }
}
