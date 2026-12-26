//! Recents in Start: recent files grouped the way people remember them
//! (Pinned, then Today, Yesterday, Earlier), apps closed a moment ago,
//! and the projects coding agents work in. Times are local seconds (see
//! `date`), so the boundary is the user's own midnight, not UTC's.
//!
//! One switch rules all of it (`search.recent` in the settings): off
//! clears the lists and stops collecting, on starts again. Pinned files
//! are the one thing that survives a clear: they stay in the settings,
//! hidden while the switch is off, until they are unpinned.
use crate::agents::Agent;
use crate::date::Date;

/// Pinned files shown in Start, and kept in the settings.
pub const MAX_PINNED: usize = 8;
/// Recently closed apps remembered, in memory only. Never written down:
/// what somebody closed is not the program's to keep.
pub const MAX_CLOSED: usize = 8;
/// Agent projects shown in Start.
pub const MAX_PROJECTS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RecentGroup {
    Pinned,
    Today,
    Yesterday,
    Earlier,
}

impl RecentGroup {
    pub fn label(self) -> &'static str {
        match self {
            RecentGroup::Pinned => "Pinned",
            RecentGroup::Today => "Today",
            RecentGroup::Yesterday => "Yesterday",
            RecentGroup::Earlier => "Earlier",
        }
    }
}

/// The same file, however the path was written: Windows does not care
/// about case or which way the slashes lean, and neither do we.
pub fn same_path(a: &str, b: &str) -> bool {
    let norm = |p: &str| p.trim().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let (a, b) = (norm(a), norm(b));
    !a.is_empty() && a == b
}

pub fn is_pinned(pins: &[String], path: &str) -> bool {
    pins.iter().any(|p| same_path(p, path))
}

/// Pin or unpin one file, in pin order. `Some(true)` now pinned,
/// `Some(false)` now unpinned, `None` when the pinned list is already
/// full and nothing changed.
pub fn toggle_pin(pins: &mut Vec<String>, path: &str) -> Option<bool> {
    if let Some(at) = pins.iter().position(|p| same_path(p, path)) {
        pins.remove(at);
        return Some(false);
    }
    if path.trim().is_empty() || pins.len() >= MAX_PINNED {
        return None;
    }
    pins.push(path.to_string());
    Some(true)
}

/// The pinned list as it may stand in the settings: no blanks, no file
/// twice, no more than fits in Start.
pub fn tidy_pins(pins: &mut Vec<String>) {
    let mut kept: Vec<String> = Vec::new();
    for p in pins.drain(..) {
        let p = p.trim().to_string();
        if !p.is_empty() && !is_pinned(&kept, &p) {
            kept.push(p);
        }
    }
    kept.truncate(MAX_PINNED);
    *pins = kept;
}

/// One recent file card: its name, its path, and whether it is pinned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentFile {
    pub name: String,
    pub path: String,
    pub pinned: bool,
}

fn file_name(path: &str) -> String {
    path.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(path).to_string()
}

/// Recent files as Start shows them: the pinned ones first, in pin
/// order, then the rest newest first under Today, Yesterday and
/// Earlier. A pinned file stands only in its own group, and it stands
/// there even when Windows no longer lists it as recent (after a
/// clear, say): the pin in the settings is enough. At most `max`
/// cards across all groups.
pub fn arrange(recent: &[(String, String, i64)], pins: &[String], now: i64, max: usize) -> Vec<(RecentGroup, Vec<RecentFile>)> {
    let mut out: Vec<(RecentGroup, Vec<RecentFile>)> = Vec::new();
    let mut shown = 0;
    let mut pinned: Vec<RecentFile> = Vec::new();
    for pin in pins {
        if shown >= max {
            break;
        }
        if pinned.iter().any(|f| same_path(&f.path, pin)) {
            continue;
        }
        let name = recent.iter().find(|(_, p, _)| same_path(p, pin)).map_or_else(|| file_name(pin), |(n, _, _)| n.clone());
        pinned.push(RecentFile { name, path: pin.clone(), pinned: true });
        shown += 1;
    }
    if !pinned.is_empty() {
        out.push((RecentGroup::Pinned, pinned));
    }
    let rest: Vec<(RecentFile, i64)> = recent.iter().filter(|(_, p, _)| !is_pinned(pins, p)).map(|(n, p, t)| (RecentFile { name: n.clone(), path: p.clone(), pinned: false }, *t)).collect();
    out.extend(grouped(&rest, now, max.saturating_sub(shown)));
    out
}

/// Which group a file last opened at `local` (local seconds) falls in,
/// seen from `now` (local seconds). A time in the future (clock skew, a
/// shortcut written ahead) counts as Today rather than vanishing.
pub fn group_of(local: i64, now: i64) -> RecentGroup {
    let day = Date::of(local).days();
    let today = Date::of(now).days();
    match today - day {
        i64::MIN..=0 => RecentGroup::Today,
        1 => RecentGroup::Yesterday,
        _ => RecentGroup::Earlier,
    }
}

/// Split newest-first `(name, path, local seconds)` entries into the three
/// groups, keeping the order inside each group and dropping empty groups.
/// At most `max` entries are shown across all groups.
pub fn grouped<T: Clone>(items: &[(T, i64)], now: i64, max: usize) -> Vec<(RecentGroup, Vec<T>)> {
    let mut out: Vec<(RecentGroup, Vec<T>)> = Vec::new();
    for (item, local) in items.iter().take(max) {
        let g = group_of(*local, now);
        match out.iter_mut().find(|(k, _)| *k == g) {
            Some((_, v)) => v.push(item.clone()),
            None => out.push((g, vec![item.clone()])),
        }
    }
    out.sort_by_key(|(g, _)| *g);
    out
}

/// Height the grouped section needs: a heading per group plus card rows.
pub fn section_height(groups: &[(RecentGroup, usize)], heading: f32, row: f32, per_row: usize) -> f32 {
    groups.iter().map(|(_, n)| heading + n.div_ceil(per_row.max(1)) as f32 * row).sum()
}

/// Apps whose last window just closed, from the window-to-app lists
/// before and after: a window that is gone, whose app has no window
/// left. A window that only changed its app id (the app list arriving,
/// a profile splitting) is still there, so nothing is reported.
/// Explorer is the desktop itself, not an app to reopen.
pub fn newly_closed(before: &[(isize, String)], after: &[(isize, String)]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (hwnd, app) in before {
        if app.is_empty() || app.eq_ignore_ascii_case(crate::tasks::EXPLORER) {
            continue;
        }
        if after.iter().any(|(h, _)| h == hwnd) || after.iter().any(|(_, a)| a == app) {
            continue;
        }
        if !out.contains(app) {
            out.push(app.clone());
        }
    }
    out
}

/// Remember one closed app, newest first. Closing it again moves it to
/// the front rather than listing it twice, and the list stops at
/// [`MAX_CLOSED`]. Memory only: the caller never writes this down.
pub fn note_closed(closed: &mut Vec<(String, i64)>, app: &str, at: i64) {
    if app.is_empty() {
        return;
    }
    closed.retain(|(a, _)| a != app);
    closed.insert(0, (app.to_string(), at));
    closed.truncate(MAX_CLOSED);
}

/// An app that is open again is not recently closed any more.
pub fn forget_open(closed: &mut Vec<(String, i64)>, open: &[String]) {
    closed.retain(|(a, _)| !open.contains(a));
}

/// One agent project in Start: what it is called, the folder it works
/// in, who reported it, and when that session last said anything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub name: String,
    pub cwd: String,
    pub source: &'static str,
    pub since: i64,
}

/// Agent sessions as recent projects, newest first: one card per
/// folder, however many sessions work in it, and only sessions that
/// named a folder (the hook agents do; T3 Code rows do not). A session
/// that is done or idle still counts: it is a recent project, and its
/// folder is what "Open folder" opens. The folder is display text from
/// an event file until the user clicks, and the caller opens it only
/// when it really is a folder.
pub fn projects(agents: &[Agent], max: usize) -> Vec<Project> {
    let mut out: Vec<Project> = Vec::new();
    for a in agents {
        let cwd = a.cwd.trim();
        if cwd.is_empty() {
            continue;
        }
        let name = if a.project.trim().is_empty() { crate::agents::project_of(cwd) } else { a.project.trim().to_string() };
        let name = if name.is_empty() { a.source_name().to_string() } else { name };
        match out.iter_mut().find(|p| same_path(&p.cwd, cwd)) {
            Some(p) if a.since > p.since => *p = Project { name, cwd: cwd.to_string(), source: a.source_name(), since: a.since },
            Some(_) => {}
            None => out.push(Project { name, cwd: cwd.to_string(), source: a.source_name(), since: a.since }),
        }
    }
    out.sort_by(|a, b| b.since.cmp(&a.since).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    out.truncate(max);
    out
}

/// What the master switch leaves behind. Turning it off clears the
/// recent files and the closed apps, hides the agent projects and
/// stops collecting all of it; the pinned files stay in the settings,
/// hidden, until they are unpinned. Turning it on collects and shows
/// again, from empty.
#[derive(Clone, Debug, PartialEq)]
pub struct Master {
    pub files: Vec<(String, String, i64)>,
    pub closed: Vec<(String, i64)>,
    /// Agent projects stand in Start.
    pub projects_shown: bool,
    /// New recents may be collected.
    pub collect: bool,
    /// The shortcuts Windows keeps should be removed too, the pinned
    /// files' apart.
    pub clear_shortcuts: bool,
}

pub fn set_master(on: bool, files: &[(String, String, i64)], closed: &[(String, i64)]) -> Master {
    if on {
        Master { files: files.to_vec(), closed: closed.to_vec(), projects_shown: true, collect: true, clear_shortcuts: false }
    } else {
        Master { files: vec![], closed: vec![], projects_shown: false, collect: false, clear_shortcuts: true }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date::DAY;

    fn at(y: i32, m: u8, d: u8, secs: i64) -> i64 {
        Date::new(y, m, d).days() * DAY + secs
    }

    #[test]
    fn midnight_is_the_boundary() {
        // Half a minute past midnight: just before it is Yesterday,
        // exactly on it is Today.
        let now = at(2026, 12, 26, 30);
        assert_eq!(group_of(at(2026, 12, 25, DAY - 1), now), RecentGroup::Yesterday);
        assert_eq!(group_of(at(2026, 12, 26, 0), now), RecentGroup::Today);
        assert_eq!(group_of(now, now), RecentGroup::Today);
    }

    #[test]
    fn yesterday_and_older() {
        let now = at(2026, 12, 26, 12 * 3600);
        assert_eq!(group_of(at(2026, 12, 25, 0), now), RecentGroup::Yesterday);
        assert_eq!(group_of(at(2026, 12, 25, DAY - 1), now), RecentGroup::Yesterday);
        assert_eq!(group_of(at(2026, 12, 24, DAY - 1), now), RecentGroup::Earlier);
        assert_eq!(group_of(at(2025, 1, 1, 0), now), RecentGroup::Earlier);
        // Month and year boundaries are just days.
        let jan1 = at(2027, 1, 1, 60);
        assert_eq!(group_of(at(2026, 12, 31, DAY - 60), jan1), RecentGroup::Yesterday);
        assert_eq!(group_of(at(2026, 12, 30, 0), jan1), RecentGroup::Earlier);
    }

    #[test]
    fn a_future_time_is_today_not_missing() {
        let now = at(2026, 12, 26, 3600);
        assert_eq!(group_of(now + DAY, now), RecentGroup::Today);
    }

    #[test]
    fn grouping_keeps_order_caps_and_drops_empty() {
        let now = at(2026, 12, 26, 12 * 3600);
        let items: Vec<(&str, i64)> = vec![("a", at(2026, 12, 26, 11 * 3600)), ("b", at(2026, 12, 26, 9 * 3600)), ("c", at(2026, 12, 20, 9 * 3600)), ("d", at(2026, 12, 19, 9 * 3600))];
        let g = grouped(&items, now, 8);
        assert_eq!(g.len(), 2, "no Yesterday entries, no empty heading");
        assert_eq!(g[0], (RecentGroup::Today, vec!["a", "b"]));
        assert_eq!(g[1], (RecentGroup::Earlier, vec!["c", "d"]));
        // The cap is across groups, newest first.
        let g = grouped(&items, now, 3);
        assert_eq!(g.iter().map(|(_, v)| v.len()).sum::<usize>(), 3);
        assert_eq!(g[1].1, vec!["c"]);
        assert!(grouped::<&str>(&[], now, 8).is_empty());
    }

    #[test]
    fn section_height_counts_headings_and_rows() {
        let groups = [(RecentGroup::Today, 3), (RecentGroup::Earlier, 2)];
        assert_eq!(section_height(&groups, 26.0, 52.0, 2), 26.0 + 2.0 * 52.0 + 26.0 + 52.0);
        assert_eq!(section_height(&[], 26.0, 52.0, 2), 0.0);
    }

    fn file(name: &str, path: &str, t: i64) -> (String, String, i64) {
        (name.into(), path.into(), t)
    }

    #[test]
    fn pinned_stand_first_in_pin_order_and_only_once() {
        let now = at(2026, 12, 26, 12 * 3600);
        let recent = vec![
            file("new.txt", r"C:\Docs\new.txt", at(2026, 12, 26, 11 * 3600)),
            file("old.txt", r"C:\Docs\old.txt", at(2026, 12, 20, 9 * 3600)),
            file("mid.txt", r"C:\Docs\mid.txt", at(2026, 12, 25, 9 * 3600)),
        ];
        // Pinned in this order, the older pin first, however recent
        // the files are; case and slashes do not make another file.
        let pins = vec![r"c:/docs/OLD.txt".to_string(), r"C:\Docs\new.txt".to_string()];
        let g = arrange(&recent, &pins, now, 8);
        assert_eq!(g[0].0, RecentGroup::Pinned);
        assert_eq!(g[0].1.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["old.txt", "new.txt"]);
        assert!(g[0].1.iter().all(|f| f.pinned));
        // The pinned files do not stand again under their day.
        assert_eq!(g[1], (RecentGroup::Yesterday, vec![RecentFile { name: "mid.txt".into(), path: r"C:\Docs\mid.txt".into(), pinned: false }]));
        assert_eq!(g.len(), 2);
        // The cap is across groups, pinned first.
        let g = arrange(&recent, &pins, now, 2);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].1.len(), 2);
    }

    #[test]
    fn a_pinned_file_survives_a_clear() {
        let now = at(2026, 12, 26, 12 * 3600);
        // Windows lists nothing any more; the pin alone is enough,
        // named by its file name.
        let pins = vec![r"C:\Docs\kept.txt".to_string()];
        let g = arrange(&[], &pins, now, 8);
        assert_eq!(g, [(RecentGroup::Pinned, vec![RecentFile { name: "kept.txt".into(), path: r"C:\Docs\kept.txt".into(), pinned: true }])]);
        // Unpinning is the only way it goes.
        let mut pins = pins;
        assert_eq!(toggle_pin(&mut pins, r"c:\docs\KEPT.txt"), Some(false));
        assert!(pins.is_empty() && arrange(&[], &pins, now, 8).is_empty());
    }

    #[test]
    fn pinning_toggles_caps_and_tidies() {
        let mut pins: Vec<String> = vec![];
        assert_eq!(toggle_pin(&mut pins, r"C:\a.txt"), Some(true));
        assert_eq!(toggle_pin(&mut pins, r"C:\b.txt"), Some(true));
        assert_eq!(pins, [r"C:\a.txt", r"C:\b.txt"], "pin order is kept");
        assert_eq!(toggle_pin(&mut pins, "  "), None);
        let mut full: Vec<String> = (0..MAX_PINNED).map(|i| format!(r"C:\{i}.txt")).collect();
        assert_eq!(toggle_pin(&mut full, r"C:\more.txt"), None, "a full list refuses, unchanged");
        assert_eq!(full.len(), MAX_PINNED);
        assert_eq!(toggle_pin(&mut full, r"C:\0.txt"), Some(false), "unpinning always works");
        let mut messy = vec![" ".into(), r"C:\a.txt".into(), r"c:/A.txt".into(), r" C:\b.txt ".into()];
        tidy_pins(&mut messy);
        assert_eq!(messy, [r"C:\a.txt", r"C:\b.txt"]);
        let mut many: Vec<String> = (0..20).map(|i| format!(r"C:\{i}.txt")).collect();
        tidy_pins(&mut many);
        assert_eq!(many.len(), MAX_PINNED);
    }

    #[test]
    fn only_the_last_window_closing_counts() {
        let w = |v: &[(isize, &str)]| v.iter().map(|(h, a)| (*h, a.to_string())).collect::<Vec<_>>();
        let before = w(&[(1, "notes"), (2, "notes"), (3, "mail"), (4, "chat")]);
        // One notes window closed, the other stands: nothing. Mail's
        // only window closed: mail. Chat's window changed its app id:
        // still there, nothing.
        assert_eq!(newly_closed(&before, &w(&[(2, "notes"), (4, "chat2")])), ["mail"]);
        // Both notes windows at once: the app once.
        assert_eq!(newly_closed(&before, &w(&[(3, "mail"), (4, "chat")])), ["notes"]);
        // Nothing before, nothing closed; Explorer never counts.
        assert!(newly_closed(&[], &before).is_empty());
        assert!(newly_closed(&w(&[(9, crate::tasks::EXPLORER), (10, "")]), &[]).is_empty());
    }

    #[test]
    fn closed_apps_dedupe_and_cap() {
        let mut closed: Vec<(String, i64)> = vec![];
        for i in 0..12 {
            note_closed(&mut closed, &format!("app{i}"), 100 + i);
        }
        assert_eq!(closed.len(), MAX_CLOSED);
        assert_eq!(closed[0], ("app11".to_string(), 111), "newest first");
        assert_eq!(closed.last().unwrap().0, "app4", "the oldest fell off");
        // Closing again moves it to the front, once, with the new time.
        note_closed(&mut closed, "app7", 500);
        assert_eq!(closed[0], ("app7".to_string(), 500));
        assert_eq!(closed.iter().filter(|(a, _)| a == "app7").count(), 1);
        note_closed(&mut closed, "", 600);
        assert_eq!(closed[0].0, "app7");
        // Open again: no longer recently closed.
        forget_open(&mut closed, &["app7".into(), "app11".into()]);
        assert!(!closed.iter().any(|(a, _)| a == "app7" || a == "app11"));
    }

    fn agent(source: &str, project: &str, cwd: &str, since: i64) -> Agent {
        Agent {
            id: format!("{source}:{since}"),
            title: project.into(),
            project: project.into(),
            run: since.to_string(),
            phase: crate::agents::Phase::Done,
            source: source.into(),
            cwd: cwd.into(),
            since,
            window: 0,
        }
    }

    #[test]
    fn agent_sessions_become_one_project_per_folder() {
        let all = vec![
            agent("claude", "alpha", r"C:\dev\alpha", 100),
            agent("opencode", "alpha", r"c:/dev/ALPHA", 300),
            agent("antigravity", "", r"C:\dev\beta", 200),
            agent("t3", "gamma", "", 400),
            agent("claude", "delta", r"C:\dev\delta", 50),
        ];
        let p = projects(&all, MAX_PROJECTS);
        // Newest first, one per folder, the newest session naming it;
        // no folder, no card; an unnamed project takes its folder's name.
        assert_eq!(p.iter().map(|p| (p.name.as_str(), p.source, p.since)).collect::<Vec<_>>(), [("alpha", "OpenCode", 300), ("beta", "Antigravity", 200), ("delta", "Claude Code", 50)]);
        assert_eq!(projects(&all, 2).len(), 2);
        assert!(projects(&[], MAX_PROJECTS).is_empty());
    }

    #[test]
    fn the_master_switch_clears_and_stops_then_starts_again() {
        let files = vec![file("a.txt", r"C:\a.txt", 10)];
        let closed = vec![("notes".to_string(), 20)];
        let off = set_master(false, &files, &closed);
        assert!(off.files.is_empty() && off.closed.is_empty(), "both lists cleared");
        assert!(!off.projects_shown && !off.collect && off.clear_shortcuts);
        // On again: collecting and showing resume, nothing is cleared.
        let on = set_master(true, &off.files, &off.closed);
        assert!(on.files.is_empty() && on.closed.is_empty(), "from empty, as it was cleared");
        assert!(on.projects_shown && on.collect && !on.clear_shortcuts);
        let on = set_master(true, &files, &closed);
        assert_eq!((on.files, on.closed), (files, closed));
    }
}
