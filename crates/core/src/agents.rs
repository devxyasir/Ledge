//! What coding agents are doing: T3 Code from its own records, and Claude
//! Code / Codex / OpenCode / Antigravity from the small event files their hooks leave
//! for Ledge (see `hooks`). One list, one set of phases, for the pill and
//! the panel.
use crate::config::{Agents, Alerts};
use serde_json::Value;

/// One thread the way T3 Code keeps it. What does not apply is empty.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub id: String,
    pub title: String,
    pub project: String,
    /// The thread that started this one to do a part of its work.
    pub parent: String,
    /// The last run that has begun, and how it is going.
    pub run: String,
    pub status: String,
    /// Another message is waiting for its turn.
    pub queued: bool,
    /// What kind of answer it asks for.
    pub request: String,
    /// Work that goes on after the run, as JSON.
    pub background: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Stopped by the user, or never started.
    Idle,
    Working,
    /// It has asked something.
    Question,
    /// It wants to do something it may not do by itself.
    Approval,
    Done,
    Failed,
}
impl Phase {
    /// Nothing happens until the user does something.
    pub fn waits(self) -> bool {
        matches!(self, Phase::Question | Phase::Approval)
    }
    pub fn wanted(self, by: Agents) -> bool {
        match by {
            Agents::Off => false,
            Agents::Needed => self.waits() || self == Phase::Failed,
            Agents::All => self.waits() || matches!(self, Phase::Failed | Phase::Done),
        }
    }
    /// The word written in an event file.
    pub fn id(self) -> &'static str {
        match self {
            Phase::Idle => "idle",
            Phase::Working => "working",
            Phase::Question => "question",
            Phase::Approval => "approval",
            Phase::Done => "done",
            Phase::Failed => "failed",
        }
    }
    pub fn from_id(id: &str) -> Option<Phase> {
        match id {
            "idle" => Some(Phase::Idle),
            "working" => Some(Phase::Working),
            "question" => Some(Phase::Question),
            "approval" => Some(Phase::Approval),
            "done" => Some(Phase::Done),
            "failed" => Some(Phase::Failed),
            _ => None,
        }
    }
    /// Pill order, most urgent first (design 5.5). `Idle` never shows.
    pub fn priority(self) -> u8 {
        match self {
            Phase::Approval => 0,
            Phase::Question => 1,
            Phase::Failed => 2,
            Phase::Working => 3,
            Phase::Done => 4,
            Phase::Idle => 5,
        }
    }
}

/// `Working` with no event for 30 minutes is `Idle` (design 5.4): the hook
/// process is gone or the agent died without saying so. `since` is unix
/// seconds, 0 when unknown (T3 Code rows), and then nothing ages.
pub fn aged(phase: Phase, since: i64, now: i64) -> Phase {
    if phase == Phase::Working && since > 0 && now - since > 30 * 60 {
        Phase::Idle
    } else {
        phase
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Agent {
    pub id: String,
    pub title: String,
    pub project: String,
    pub run: String,
    pub phase: Phase,
    /// Who reported it: `t3`, `claude`, `codex`, `opencode` or `antigravity`.
    pub source: String,
    /// The folder it works in, when the hook said so. Display only.
    pub cwd: String,
    /// When this phase began, unix seconds; 0 when unknown.
    pub since: i64,
    /// The window it was working in, as an HWND; 0 when none was recorded.
    pub window: i64,
}
impl Agent {
    /// The phase as it stands now, ageing a stale `Working` to `Idle`.
    pub fn phase_now(&self, now: i64) -> Phase {
        aged(self.phase, self.since, now)
    }
    /// A name for the tool that reported it.
    pub fn source_name(&self) -> &'static str {
        match self.source.as_str() {
            "claude" => "Claude Code",
            "codex" => "Codex",
            "opencode" => "OpenCode",
            "antigravity" => "Antigravity",
            _ => "T3 Code",
        }
    }
}

/// The same rules T3 Code itself goes by.
fn phase(r: &Row) -> Phase {
    match r.request.as_str() {
        "user_input" => return Phase::Question,
        "" | "auth_refresh" => {}
        _ => return Phase::Approval,
    }
    let tasks = serde_json::from_str::<Value>(&r.background).ok();
    let tasks = tasks.as_ref().and_then(Value::as_array).map_or(&[][..], |a| a);
    let is = |t: &Value, k: &str| t[k].as_bool() == Some(true);
    if tasks.iter().any(|t| is(t, "needsUserAction")) {
        return Phase::Question;
    }
    // A command left running does not keep a thread from being done, a helper does.
    let more = r.queued || tasks.iter().any(|t| is(t, "awaited") || matches!(t["kind"].as_str(), Some("subagent" | "background_task")));
    match r.status.as_str() {
        "preparing" | "starting" | "running" | "waiting" => Phase::Working,
        "completed" if more => Phase::Working,
        "completed" => Phase::Done,
        "failed" => Phase::Failed,
        _ => Phase::Idle,
    }
}

/// The threads the user has started. When a helper of one of them waits, the thread does.
pub fn agents(rows: &[Row]) -> Vec<Agent> {
    let mut out: Vec<Agent> = rows
        .iter()
        .filter(|r| r.parent.is_empty())
        .map(|r| Agent {
            id: r.id.clone(),
            title: r.title.trim().into(),
            project: r.project.clone(),
            run: r.run.clone(),
            phase: phase(r),
            source: "t3".into(),
            cwd: String::new(),
            since: 0,
            window: 0,
        })
        .collect();
    for r in rows.iter().filter(|r| !r.parent.is_empty()) {
        let asks = phase(r);
        if !asks.waits() {
            continue;
        }
        let mut top = r;
        // Helpers can have helpers. Not more often than there are rows, whatever is written there.
        for _ in 0..rows.len() {
            match rows.iter().find(|p| p.id == top.parent) {
                Some(p) => top = p,
                None => break,
            }
        }
        if let Some(a) = out.iter_mut().find(|a| a.id == top.id && a.phase == Phase::Working) {
            a.phase = asks;
        }
    }
    out
}

/// What the user may want to hear about since the last look. A thread seen for the first time is no news:
/// it has only been renamed or opened again.
pub fn news<'a>(was: &[Agent], now: &'a [Agent]) -> Vec<&'a Agent> {
    now.iter()
        .filter(|a| {
            let before = was.iter().find(|b| b.id == a.id);
            match a.phase {
                Phase::Idle | Phase::Working => false,
                Phase::Question | Phase::Approval => before.is_none_or(|b| b.phase != a.phase),
                Phase::Done | Phase::Failed => before.is_some_and(|b| b.run != a.run || b.phase == Phase::Working || b.phase.waits()),
            }
        })
        .collect()
}

/// What one hook event means (design 5.4). `status` is the small word some
/// tools add: OpenCode's session status (`busy` / `idle` / `retry`), or
/// Claude Code's notification kind. Never prompt text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventOutcome {
    Shows(Phase),
    /// The session ended: its event file goes away.
    Remove,
    /// Not an event Ledge acts on: write nothing.
    Ignore,
}

pub fn event_outcome(event: &str, status: Option<&str>) -> EventOutcome {
    use EventOutcome::*;
    match event {
        "SessionEnd" | "session.deleted" | "session.end" => Remove,
        "permission.asked" | "PermissionRequest" => Shows(Phase::Approval),
        "question.asked" => Shows(Phase::Question),
        "permission.replied" | "question.replied" => Shows(Phase::Working),
        "session.error" | "error" | "StopFailure" => Shows(Phase::Failed),
        "Stop" | "session.idle" => Shows(Phase::Done),
        "session.status" => match status {
            Some("idle") => Shows(Phase::Done),
            Some("busy" | "retry") => Shows(Phase::Working),
            _ => Ignore,
        },
        // Claude Code's Notification covers both a permission prompt and
        // sitting idle; only the kind tells them apart, so without it the
        // honest answer is to write nothing.
        "Notification" => match status {
            Some(s) if s.contains("permission") => Shows(Phase::Approval),
            Some(s) if s.contains("idle") => Shows(Phase::Done),
            _ => Ignore,
        },
        "UserPromptSubmit" | "PreInvocation" | "PostToolUse" | "PostInvocation" | "SessionStart" | "session.created" | "tool.execute.before" | "PreToolUse" => Shows(Phase::Working),
        _ => Ignore,
    }
}

/// A stable hash of a session id for its event file name: FNV-1a, 64 bit,
/// as 16 hex digits. The id itself never becomes a path, so a hostile id
/// cannot walk out of the agents folder (design section 9).
pub fn session_hash(session: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in session.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
    }
    format!("{h:016x}")
}

/// The event file name for one session: `<source>-<hash(session)>.json`.
/// A hook that names no session falls back to its folder, so two projects
/// of the same tool still get two files instead of overwriting each other.
pub fn event_file_name(source: &str, session: &str, cwd: &str) -> String {
    let key = if session.is_empty() { cwd } else { session };
    format!("{source}-{}.json", session_hash(key))
}

/// The last part of a folder path, for the project name. Both separators,
/// trailing ones ignored.
pub fn project_of(cwd: &str) -> String {
    cwd.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or("").trim().into()
}

/// Event strings are display only, and untrusted: control characters and
/// bidi overrides come out, length is capped (design section 9).
fn clean(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control() && !matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')).take(max).collect()
}

/// One event file, strictly read (design 5.3 and section 9): exactly the
/// fields Ledge writes, a known source and phase, sane times. Anything
/// else is no agent at all, never a panic. `now` is unix seconds.
pub fn parse_event(text: &str, now: i64) -> Option<Agent> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let m = v.as_object()?;
    const FIELDS: [&str; 8] = ["v", "source", "session", "project", "cwd", "phase", "since", "window"];
    if m.len() != FIELDS.len() || !FIELDS.iter().all(|f| m.contains_key(*f)) {
        return None;
    }
    if m["v"].as_i64() != Some(1) {
        return None;
    }
    let source = m["source"].as_str().filter(|s| matches!(*s, "claude" | "codex" | "opencode" | "antigravity"))?;
    let session = clean(m["session"].as_str()?, 256);
    let cwd = clean(m["cwd"].as_str()?, 1024);
    let mut project = clean(m["project"].as_str()?, 256);
    if project.is_empty() {
        project = project_of(&cwd);
    }
    let phase = Phase::from_id(m["phase"].as_str()?)?;
    let since = m["since"].as_i64().filter(|t| *t > 0 && *t <= now + 86400)?;
    let window = m["window"].as_i64().filter(|w| *w >= 0)?;
    let title = if project.is_empty() { source.to_string() } else { project.clone() };
    Some(Agent {
        id: format!("{source}:{}", session_hash(if session.is_empty() { &cwd } else { &session })),
        title,
        project,
        // Each event is its own run, so `news` can tell a fresh Done from
        // the one already told about.
        run: since.to_string(),
        phase: aged(phase, since, now),
        source: source.into(),
        cwd,
        since,
        window,
    })
}

/// What the pill shows (design 5.5): the most urgent phase present, in the
/// order needs-approval, question, failed, working (as a count), done for
/// 8 seconds. Hook agents show because connecting them was the consent;
/// T3 Code threads keep following the user's Agents setting.
pub fn pill_agents(all: &[Agent], now: i64, t3: Agents) -> Vec<&Agent> {
    let shown = |a: &Agent| {
        let phase = a.phase_now(now);
        if phase == Phase::Idle {
            return false;
        }
        if phase == Phase::Done && !(a.since > 0 && (0..=8).contains(&(now - a.since))) {
            return false;
        }
        if a.source == "t3" {
            match t3 {
                Agents::Off => false,
                Agents::Needed => phase.waits() || phase == Phase::Failed,
                Agents::All => true,
            }
        } else {
            true
        }
    };
    let mut v: Vec<&Agent> = all.iter().filter(|a| shown(a)).collect();
    let Some(best) = v.iter().map(|a| a.phase_now(now).priority()).min() else {
        return vec![];
    };
    v.retain(|a| a.phase_now(now).priority() == best);
    v.sort_by_key(|a| (a.since, a.id.clone()));
    v
}

/// Whether this agent's news raises a toast in the pill. A connected
/// tool (Claude Code, OpenCode, Antigravity) follows the per-phase
/// toggles on the Agents page, which start where the old behaviour
/// stood: approval, question and failed toast, done only shows in
/// the pill. T3 Code keeps following its own Agents setting.
pub fn toast_wanted(alerts: &Alerts, a: &Agent) -> bool {
    if a.source == "t3" {
        return a.phase.wanted(alerts.agents);
    }
    match a.phase {
        Phase::Approval => alerts.agent_approval,
        Phase::Question => alerts.agent_question,
        Phase::Failed => alerts.agent_failed,
        Phase::Done => alerts.agent_done,
        Phase::Working | Phase::Idle => false,
    }
}

/// Panel rows grouped by project: groups by their most urgent row, then
/// name; rows by urgency, then oldest first. Idle rows stay out, and a
/// hook session that finished over ten minutes ago is history, not a row:
/// its file may outlive the terminal it ran in.
pub fn grouped(all: &[Agent], now: i64) -> Vec<(String, Vec<&Agent>)> {
    let mut groups: Vec<(String, Vec<&Agent>)> = vec![];
    for a in all.iter().filter(|a| a.phase_now(now) != Phase::Idle && !(a.phase == Phase::Done && a.since > 0 && now - a.since > 600)) {
        let key = if a.project.is_empty() { a.source_name().to_string() } else { a.project.clone() };
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, rows)) => rows.push(a),
            None => groups.push((key, vec![a])),
        }
    }
    for (_, rows) in &mut groups {
        rows.sort_by_key(|a| (a.phase_now(now).priority(), a.since, a.id.clone()));
    }
    groups.sort_by_key(|(k, rows)| (rows.first().map_or(9, |a| a.phase_now(now).priority()), k.to_lowercase()));
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(id: &str, status: &str) -> Row {
        Row { id: id.into(), title: format!("{id} "), run: "1".into(), status: status.into(), ..Default::default() }
    }
    fn one(r: Row) -> Phase {
        agents(&[r])[0].phase
    }
    #[test]
    fn each_state_has_its_meaning() {
        for (s, p) in [("running", Phase::Working), ("waiting", Phase::Working), ("completed", Phase::Done), ("failed", Phase::Failed), ("interrupted", Phase::Idle), ("", Phase::Idle)] {
            assert_eq!(one(row("a", s)), p, "{s}");
        }
        assert_eq!(one(Row { request: "user_input".into(), ..row("a", "running") }), Phase::Question);
        assert_eq!(one(Row { request: "command".into(), ..row("a", "running") }), Phase::Approval);
        assert_eq!(one(Row { request: "auth_refresh".into(), ..row("a", "running") }), Phase::Working);
    }
    #[test]
    fn it_is_not_done_while_something_goes_on() {
        let with = |b: &str| one(Row { background: b.into(), ..row("a", "completed") });
        assert_eq!(one(Row { queued: true, ..row("a", "completed") }), Phase::Working);
        assert_eq!(with(r#"[{"taskId":"x","kind":"subagent"}]"#), Phase::Working);
        assert_eq!(with(r#"[{"taskId":"x","kind":"command","awaited":true}]"#), Phase::Working);
        assert_eq!(with(r#"[{"taskId":"x","kind":"command","needsUserAction":true}]"#), Phase::Question);
        for quiet in [r#"[{"taskId":"x","kind":"command"}]"#, "[]", "null", "", "{", r#"{"kind":"subagent"}"#] {
            assert_eq!(with(quiet), Phase::Done, "{quiet}");
        }
    }
    #[test]
    fn a_helper_speaks_through_its_thread() {
        let asks = Row { parent: "b".into(), request: "command".into(), ..row("c", "running") };
        let v = agents(&[row("a", "running"), Row { parent: "a".into(), ..row("b", "running") }, asks.clone()]);
        assert_eq!((v.len(), v[0].phase, v[0].title.as_str()), (1, Phase::Approval, "a"));
        // One that goes in circles.
        assert!(agents(&[Row { parent: "c".into(), ..row("b", "running") }, asks]).is_empty());
    }
    #[test]
    fn only_changes_are_news() {
        let v = |s: &str, run: &str| agents(&[Row { run: run.into(), ..row("a", s) }]);
        let phases = |was: &[Agent], now: &[Agent]| news(was, now).iter().map(|a| a.phase).collect::<Vec<_>>();
        assert_eq!(phases(&v("running", "1"), &v("completed", "1")), [Phase::Done]);
        assert_eq!(phases(&v("completed", "1"), &v("completed", "2")), [Phase::Done], "it was over before the next look");
        assert_eq!(phases(&v("completed", "1"), &v("completed", "1")), []);
        assert_eq!(phases(&[], &v("completed", "1")), []);
        assert_eq!(phases(&v("running", "1"), &v("interrupted", "1")), []);
        let asks = agents(&[Row { request: "user_input".into(), ..row("a", "running") }]);
        assert_eq!(phases(&v("running", "1"), &asks), [Phase::Question]);
        assert_eq!(phases(&asks, &asks), []);
        assert!(!Phase::Done.wanted(Agents::Needed) && Phase::Done.wanted(Agents::All) && !Phase::Question.wanted(Agents::Off));
    }

    fn hook(source: &str, phase: Phase, since: i64) -> Agent {
        Agent { id: format!("{source}:{since}"), title: "app".into(), project: "app".into(), run: since.to_string(), phase, source: source.into(), cwd: "C:/dev/app".into(), since, window: 0 }
    }

    #[test]
    fn hook_events_map_to_phases() {
        use EventOutcome::*;
        for (event, status, want) in [
            ("PreInvocation", None, Shows(Phase::Working)),
            ("PostToolUse", None, Shows(Phase::Working)),
            ("UserPromptSubmit", None, Shows(Phase::Working)),
            ("permission.asked", None, Shows(Phase::Approval)),
            ("PermissionRequest", None, Shows(Phase::Approval)),
            ("question.asked", None, Shows(Phase::Question)),
            ("permission.replied", None, Shows(Phase::Working)),
            ("session.error", None, Shows(Phase::Failed)),
            ("Stop", None, Shows(Phase::Done)),
            ("session.status", Some("busy"), Shows(Phase::Working)),
            ("session.status", Some("idle"), Shows(Phase::Done)),
            ("session.status", None, Ignore),
            ("Notification", Some("permission_prompt"), Shows(Phase::Approval)),
            ("Notification", None, Ignore),
            ("SessionEnd", None, Remove),
            ("session.deleted", None, Remove),
            ("SomethingElse", None, Ignore),
        ] {
            assert_eq!(event_outcome(event, status), want, "{event}");
        }
    }

    #[test]
    fn session_hash_is_stable_and_a_safe_name() {
        // FNV-1a of the empty string is its offset basis.
        assert_eq!(session_hash(""), "cbf29ce484222325");
        assert_eq!(session_hash("abc"), session_hash("abc"));
        assert_ne!(session_hash("abc"), session_hash("abd"));
        let name = event_file_name("opencode", "../../etc/passwd", "");
        assert!(name.starts_with("opencode-") && name.ends_with(".json") && !name.contains(['/', '\\']), "{name}");
        // No session: the folder tells two projects apart.
        assert_ne!(event_file_name("opencode", "", "C:/a"), event_file_name("opencode", "", "C:/b"));
        assert_eq!(project_of(r"C:\dev\my-app\"), "my-app");
        assert_eq!(project_of("/home/u/app"), "app");
        assert_eq!(project_of(""), "");
    }

    #[test]
    fn event_files_are_read_strictly() {
        let now = 1_800_000_000;
        let text = r#"{"v":1,"source":"opencode","session":"s1","project":"my-app","cwd":"C:\\dev\\my-app","phase":"approval","since":1799999900,"window":123456}"#;
        let a = parse_event(text, now).unwrap();
        assert_eq!((a.phase, a.project.as_str(), a.window, a.source_name()), (Phase::Approval, "my-app", 123456, "OpenCode"));
        for bad in [
            "",
            "{",
            "[]",
            // Wrong version, unknown source or phase, extra field, missing field.
            r#"{"v":2,"source":"opencode","session":"s","project":"p","cwd":"c","phase":"done","since":1,"window":0}"#,
            r#"{"v":1,"source":"evil","session":"s","project":"p","cwd":"c","phase":"done","since":1,"window":0}"#,
            r#"{"v":1,"source":"opencode","session":"s","project":"p","cwd":"c","phase":"running","since":1,"window":0}"#,
            r#"{"v":1,"source":"opencode","session":"s","project":"p","cwd":"c","phase":"done","since":1,"window":0,"prompt":"secret"}"#,
            r#"{"v":1,"source":"opencode","session":"s","project":"p","cwd":"c","phase":"done","since":1}"#,
            r#"{"v":1,"source":"opencode","session":"s","project":"p","cwd":"c","phase":"done","since":-5,"window":0}"#,
            r#"{"v":1,"source":"opencode","session":"s","project":"p","cwd":"c","phase":"done","since":9999999999,"window":0}"#,
            r#"{"v":1,"source":"opencode","session":"s","project":"p","cwd":"c","phase":"done","since":1,"window":-1}"#,
        ] {
            assert!(parse_event(bad, now).is_none(), "{bad}");
        }
        // Codex reports the same way, read-only.
        let codex = format!(r#"{{"v":1,"source":"codex","session":"s","project":"app","cwd":"C:/app","phase":"working","since":{now},"window":0}}"#);
        let a = parse_event(&codex, now).unwrap();
        assert_eq!((a.phase, a.source_name()), (Phase::Working, "Codex"));
        // Display text is cleaned of control and bidi characters.
        let sneaky = format!(r#"{{"v":1,"source":"claude","session":"s","project":"a{}b","cwd":"c","phase":"done","since":{now},"window":0}}"#, '\u{202e}');
        assert_eq!(parse_event(&sneaky, now).unwrap().project, "ab");
    }

    #[test]
    fn working_ages_to_idle_after_half_an_hour() {
        assert_eq!(aged(Phase::Working, 1000, 1000 + 1800), Phase::Working);
        assert_eq!(aged(Phase::Working, 1000, 1000 + 1801), Phase::Idle);
        assert_eq!(aged(Phase::Approval, 1000, 1000 + 99999), Phase::Approval);
        assert_eq!(aged(Phase::Working, 0, 99999), Phase::Working, "unknown start never ages");
    }

    #[test]
    fn the_pill_takes_the_most_urgent_phase() {
        let now = 10_000;
        let all = vec![hook("opencode", Phase::Working, now - 60), hook("opencode", Phase::Working, now - 30), hook("antigravity", Phase::Done, now - 3), hook("claude", Phase::Failed, now - 90)];
        let phases = |v: &[Agent]| pill_agents(v, now, Agents::Off).iter().map(|a| a.phase).collect::<Vec<_>>();
        assert_eq!(phases(&all), [Phase::Failed]);
        let mut v = all.clone();
        v.push(hook("opencode", Phase::Question, now - 10));
        assert_eq!(phases(&v), [Phase::Question]);
        v.push(hook("claude", Phase::Approval, now - 5));
        assert_eq!(phases(&v), [Phase::Approval]);
        // Working shows as a count; done only for 8 seconds after it ends.
        assert_eq!(pill_agents(&all[..2], now, Agents::Off).len(), 2);
        assert_eq!(phases(&all[2..3]), [Phase::Done]);
        assert!(pill_agents(&[hook("antigravity", Phase::Done, now - 9)], now, Agents::Off).is_empty());
        // Stale working is idle and hides.
        assert!(pill_agents(&[hook("opencode", Phase::Working, now - 3600)], now, Agents::Off).is_empty());
        // T3 Code still follows its setting; hook agents do not need it.
        let t3 = vec![hook("t3", Phase::Working, now - 10)];
        assert!(pill_agents(&t3, now, Agents::Off).is_empty());
        assert!(pill_agents(&t3, now, Agents::Needed).is_empty());
        assert_eq!(pill_agents(&t3, now, Agents::All).len(), 1);
    }

    #[test]
    fn alert_toggles_decide_which_phases_toast() {
        // Defaults are the old toasts: approval, question and failed
        // for a connected tool, done only in the pill, working never.
        let alerts = Alerts::default();
        for (phase, wanted) in [(Phase::Approval, true), (Phase::Question, true), (Phase::Failed, true), (Phase::Done, false), (Phase::Working, false), (Phase::Idle, false)] {
            assert_eq!(toast_wanted(&alerts, &hook("opencode", phase, 0)), wanted, "{phase:?}");
        }
        // Each toggle is its own: done on, failed off.
        let alerts = Alerts { agent_done: true, agent_failed: false, ..Alerts::default() };
        assert!(toast_wanted(&alerts, &hook("claude", Phase::Done, 0)));
        assert!(!toast_wanted(&alerts, &hook("claude", Phase::Failed, 0)));
        assert!(toast_wanted(&alerts, &hook("antigravity", Phase::Approval, 0)));
        // T3 Code keeps its own setting, whatever the toggles say.
        let alerts = Alerts { agents: Agents::All, agent_done: false, ..Alerts::default() };
        assert!(toast_wanted(&alerts, &hook("t3", Phase::Done, 0)));
        let alerts = Alerts { agents: Agents::Off, agent_approval: true, ..Alerts::default() };
        assert!(!toast_wanted(&alerts, &hook("t3", Phase::Approval, 0)));
    }

    #[test]
    fn panel_rows_group_by_project() {
        let now = 10_000;
        let mut b = hook("opencode", Phase::Working, now - 20);
        b.project = "beta".into();
        let mut a = hook("claude", Phase::Approval, now - 50);
        a.project = "alpha".into();
        let mut a2 = hook("antigravity", Phase::Working, now - 10);
        a2.project = "alpha".into();
        let idle = hook("opencode", Phase::Working, now - 7200);
        let all = [b, a2, a, idle];
        let g = grouped(&all, now);
        assert_eq!(g.iter().map(|(k, r)| (k.as_str(), r.len())).collect::<Vec<_>>(), [("alpha", 2), ("beta", 1)]);
        assert_eq!(g[0].1[0].phase, Phase::Approval);
        // A long-finished session is history, not a panel row.
        assert!(grouped(&[hook("opencode", Phase::Done, now - 3600)], now).is_empty());
        assert_eq!(grouped(&[hook("opencode", Phase::Done, now - 60)], now).len(), 1);
    }
}
