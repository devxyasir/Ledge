//! Which app buttons the bar shows, and matching windows to apps.

/// The app that is also the desktop.
pub const EXPLORER: &str = "Microsoft.Windows.Explorer";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Task {
    /// The group this icon stands for: the app id, or, when browser icons
    /// are split per profile, the app id with its profile folder (see
    /// `profiles::group_key`). Unique on the bar.
    pub id: String,
    /// The app behind the icon, for its name, picture, pin and launching.
    /// The same as `id` unless the icon is one profile of a browser.
    pub app: String,
    /// The browser profile this icon stands for, only when icons are
    /// split per profile. An empty folder means the profile is unknown.
    pub profile: Option<crate::profiles::Group>,
    pub windows: Vec<isize>,
    pub pinned: bool,
}

/// `order` is the user's arrangement and survives between calls; new apps go to its end.
/// `windows` are `(window, app id)`, front to back.
pub fn arrange(order: &mut Vec<String>, pins: &[String], windows: &[(isize, String)], hidden: &[String]) -> Vec<Task> {
    let windows: Vec<(isize, String, Option<crate::profiles::Group>)> = windows.iter().map(|(h, id)| (*h, id.clone(), None)).collect();
    arrange_grouped(order, pins, &windows, hidden, false)
}

/// Like `arrange`, but a browser's windows can stand as one icon per
/// profile. `windows` are `(window, app id, profile group)`, front to
/// back; the group is `Some` for every Chrome, Edge and Brave window,
/// with an empty folder when its profile is unknown. With
/// `per_profile` off this is exactly `arrange`: one icon per app.
/// Pins and hidden apps always name apps, never profile groups: a
/// pinned browser with windows open is represented by its profile
/// icons in the pin's place, and comes back as one plain icon when its
/// last window closes.
pub fn arrange_grouped(order: &mut Vec<String>, pins: &[String], windows: &[(isize, String, Option<crate::profiles::Group>)], hidden: &[String], per_profile: bool) -> Vec<Task> {
    use crate::profiles::{app_of_group, dir_order, group_key};
    // Every group that has windows, with the app and profile behind it.
    let mut groups: Vec<(String, String, Option<crate::profiles::Group>)> = vec![];
    for (_, app, group) in windows {
        let key = group_key(app, group.as_ref(), per_profile);
        if !groups.iter().any(|g| g.0 == key) {
            groups.push((key, app.clone(), if per_profile { group.clone() } else { None }));
        }
    }
    let keys_of = |app: &str| -> Vec<String> {
        let mut mine: Vec<&(String, String, Option<crate::profiles::Group>)> = groups.iter().filter(|g| g.1 == app).collect();
        mine.sort_by_key(|g| g.2.as_ref().map_or((0, 0, String::new()), |p| dir_order(&p.dir)));
        mine.iter().map(|g| g.0.clone()).collect()
    };
    let has_windows = |app: &str| groups.iter().any(|g| g.1 == app);
    // Keep the arrangement, translating entries whose app is now shown
    // differently (the split was switched on or off, or a pinned browser
    // opened or closed): its groups take the entry's place.
    let mut kept: Vec<String> = vec![];
    for entry in order.iter() {
        if groups.iter().any(|g| &g.0 == entry) || (pins.contains(entry) && !has_windows(entry)) {
            if !kept.contains(entry) {
                kept.push(entry.clone());
            }
        } else {
            for key in keys_of(app_of_group(entry)) {
                if !kept.contains(&key) {
                    kept.push(key);
                }
            }
        }
    }
    *order = kept;
    for (i, p) in pins.iter().enumerate() {
        // A pinned app with windows is its groups; without, the pin itself.
        let entries = if has_windows(p) { keys_of(p) } else { vec![p.clone()] };
        // One of its icons already stands somewhere: a further profile
        // joins its siblings below, not the pin's place.
        if entries.iter().any(|e| order.contains(e)) {
            continue;
        }
        for entry in entries {
            // After the pin before it, so that pins keep their order when nothing was moved.
            let mut at = pins[..i].iter().rev().find_map(|q| order.iter().rposition(|o| app_of_group(o) == q.as_str())).map_or(0, |x| x + 1);
            while order.get(at).is_some_and(|o| app_of_group(o) == p.as_str()) {
                at += 1;
            }
            order.insert(at, entry);
        }
    }
    // Older windows are at the back. A new group of an app already on the
    // bar stands with its siblings, profiles in folder order.
    for (_, app, group) in windows.iter().rev() {
        let key = group_key(app, group.as_ref(), per_profile);
        if order.contains(&key) {
            continue;
        }
        let mine = dir_order(group.as_ref().map_or("", |g| g.dir.as_str()));
        let at = order
            .iter()
            .position(|o| app_of_group(o) == app.as_str() && groups.iter().find(|g| &g.0 == o).and_then(|g| g.2.as_ref()).is_some_and(|p| dir_order(&p.dir) > mine))
            .or_else(|| order.iter().rposition(|o| app_of_group(o) == app.as_str()).map(|x| x + 1));
        match at {
            Some(at) => order.insert(at, key),
            None => order.push(key),
        }
    }
    order
        .iter()
        .filter_map(|id| {
            let (app, profile) = match groups.iter().find(|g| &g.0 == id) {
                Some(g) => (g.1.clone(), g.2.clone()),
                None => (id.clone(), None),
            };
            if hidden.contains(&app) {
                return None;
            }
            let windows = windows.iter().filter(|w| group_key(&w.1, w.2.as_ref(), per_profile) == *id).map(|w| w.0).collect();
            Some(Task { id: id.clone(), pinned: pins.contains(&app), app, profile, windows })
        })
        .collect()
}

/// Whether one app button stands on the bar of `monitor`.
///
/// With the per-screen filter off, every button stands everywhere: the
/// behaviour the bar always had. With it on, an open app stands only on
/// the screens its windows are on (`window_monitors`, one per window).
/// A pinned app with no window is open nowhere, so it stays on every
/// screen, ready to be started from any of them.
pub fn shows_on_screen(per_screen: bool, window_monitors: &[isize], monitor: isize) -> bool {
    !per_screen || window_monitors.is_empty() || window_monitors.contains(&monitor)
}

/// The window of an app to bring forward when one of its messages is clicked: the one in use, or else the
/// one that was used last. `windows` are front to back.
pub fn to_show(windows: &[isize], active: isize) -> Option<isize> {
    windows.iter().find(|w| **w == active).or(windows.first()).copied()
}

/// The part of a window's title that tells its windows apart. Browsers and editors end every
/// title with their own name (`Inbox - Google Chrome`); on a small preview that ending is the
/// same on every card and pushes the part that differs out of sight, so it goes.
pub fn window_label<'a>(title: &'a str, app: &str) -> &'a str {
    let title = title.trim();
    if app.is_empty() {
        return title;
    }
    for sep in [" - ", " \u{2014} ", " \u{2013} ", " | "] {
        if title.len() > sep.len() + app.len() {
            let (Some(head), Some(tail)) = (title.get(..title.len() - app.len()), title.get(title.len() - app.len()..)) else { continue };
            if tail.eq_ignore_ascii_case(app) {
                if let Some(head) = head.strip_suffix(sep) {
                    if !head.trim().is_empty() {
                        return head.trim();
                    }
                }
            }
        }
    }
    title
}

/// Which browser a window belongs to, from its program name. Shown on the
/// preview card so four browser windows are not four identical cards.
pub fn browser_name(exe: &str) -> Option<&'static str> {
    let base = exe.rsplit(['\\', '/']).next().unwrap_or(exe).to_lowercase();
    match base.strip_suffix(".exe").unwrap_or(&base) {
        "chrome" => Some("Chrome"),
        "msedge" => Some("Edge"),
        "brave" => Some("Brave"),
        "firefox" => Some("Firefox"),
        "opera" => Some("Opera"),
        "vivaldi" => Some("Vivaldi"),
        "arc" => Some("Arc"),
        _ => None,
    }
}

/// Pins first and in their order, then the rest as it was. For when the pins become known after the open windows.
/// A per-profile group key counts as its app's pin.
pub fn pins_first(order: &mut [String], pins: &[String]) {
    order.sort_by_key(|id| pins.iter().position(|p| p == crate::profiles::app_of_group(id)).unwrap_or(pins.len()));
}

/// Finds the installed app a window belongs to. `apps` are `(id, program behind the shortcut)`.
pub fn match_app(aumid: &str, exe: &str, apps: &[(&str, &str)]) -> Option<usize> {
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    if !aumid.is_empty() {
        if let Some(i) = apps.iter().position(|a| same(a.0, aumid)) {
            return Some(i);
        }
    }
    if exe.is_empty() {
        return None;
    }
    // Folder windows do not say whose they are.
    if exe.to_lowercase().ends_with("\\explorer.exe") {
        if let Some(i) = apps.iter().position(|a| same(a.0, EXPLORER)) {
            return Some(i);
        }
    }
    if let Some(i) = apps.iter().position(|a| same(a.1, exe)) {
        return Some(i);
    }
    // Launchers that update themselves: `…\Name\Update.exe` or `…\Name\Name.exe` starts `…\Name\app-1.2\Name.exe`.
    let split = |p: &str| p.rfind('\\').map(|i| (p[..=i].to_lowercase(), p[i + 1..].to_lowercase()));
    let (dir, name) = split(exe)?;
    let same_name = apps.iter().position(|a| split(a.1).is_some_and(|(d, n)| (n == "update.exe" || n == name) && dir.starts_with(&d)));
    // Games are below the folder of Steam, but they are not Steam.
    if same_name.is_some() || dir.contains("\\steamapps\\") {
        return same_name;
    }
    // Programs that leave their windows to a helper further down: `…\Steam.exe` to `…\bin\steamwebhelper.exe`,
    // `…\Name.Launcher.exe` to `…\v1.2\Name.Client.exe`.
    apps.iter().position(|a| {
        split(a.1).is_some_and(|(d, n)| {
            let own = n.trim_end_matches(".exe").trim_end_matches("launcher").trim_end_matches(['.', '-', '_', ' ']);
            own.len() > 2 && name.starts_with(own) && dir.len() > d.len() && dir.starts_with(&d)
        })
    })
}

/// Something pinned to the Windows taskbar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shortcut {
    pub id: String,
    /// What it starts, if that is all it does. With arguments it can be anything the program does, such as a web
    /// page in a window of its own or one profile of a browser.
    pub program: String,
    /// The file of the shortcut.
    pub file: String,
}

/// The pins, with those that cannot be started exchanged for the app they stand for. That is a helper pinned
/// from its window, or a name that only the shortcut on the taskbar uses. If the program is in no list of apps, it
/// goes by its path, and if there is more to it than the program, by the shortcut. A pin that nobody recognises
/// stays as it is.
pub fn mend(pins: &[String], shortcuts: &[Shortcut], apps: &[(&str, &str)]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for p in pins {
        let known = apps.iter().any(|a| a.0 == p);
        let shortcut = shortcuts.iter().find(|s| s.id == *p);
        let exe = if p.contains(":\\") { p } else { shortcut.map_or("", |s| &s.program) };
        let app = if known { None } else { match_app("", exe, apps) };
        let id = match app {
            Some(i) => apps[i].0,
            None if known || apps.is_empty() => p,
            None if exe.is_empty() => shortcut.map_or(p, |s| &s.file),
            None => exe,
        };
        let id = id.to_string();
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// A window that names itself like a shortcut on the taskbar belongs to that one: it is how the profiles of a browser
/// stay apart. Apps in the list keep their own names.
pub fn own_shortcut<'a>(aumid: &str, shortcuts: &'a [Shortcut], apps: &[(&str, &str)]) -> Option<&'a str> {
    let s = shortcuts.iter().find(|s| !aumid.is_empty() && s.id.eq_ignore_ascii_case(aumid))?;
    (s.program.is_empty() && !s.file.is_empty() && !apps.iter().any(|a| a.0.eq_ignore_ascii_case(aumid))).then_some(&s.file)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }
    fn ids(t: &[Task]) -> String {
        t.iter().map(|t| t.id.as_str()).collect()
    }
    #[test]
    fn a_message_shows_the_window_in_use() {
        assert_eq!(to_show(&[], 7), None);
        assert_eq!(to_show(&[1, 2], 7), Some(1));
        // Already in front: that one stays, instead of the next one coming or it being put away.
        assert_eq!(to_show(&[1], 1), Some(1));
        assert_eq!(to_show(&[1, 2], 2), Some(2));
    }
    #[test]
    fn open_apps_can_belong_to_one_screen() {
        // Off: the old behaviour, everything everywhere.
        assert!(shows_on_screen(false, &[2], 1));
        assert!(shows_on_screen(false, &[], 1));
        // On: an open app only where its windows are; one window on
        // each screen puts it on both.
        assert!(shows_on_screen(true, &[1], 1));
        assert!(!shows_on_screen(true, &[2], 1));
        assert!(shows_on_screen(true, &[2, 1], 1) && shows_on_screen(true, &[2, 1], 2));
        // A pinned app with no window stays on every screen.
        assert!(shows_on_screen(true, &[], 1) && shows_on_screen(true, &[], 2));
    }
    #[test]
    fn pins_first_then_open_ones() {
        let mut o = vec![];
        let w = [(1, "x".to_string()), (2, "b".into()), (3, "y".into()), (4, "x".into())];
        let t = arrange(&mut o, &s(&["a", "b"]), &w, &[]);
        assert_eq!(ids(&t), "abxy");
        assert_eq!((t[2].windows.as_slice(), t[2].pinned, t[0].windows.len()), (&[1, 4][..], false, 0));
        // Moved by the user: the arrangement holds, a closed app leaves, a new pin finds its place.
        o = s(&["x", "a", "b", "y"]);
        let t = arrange(&mut o, &s(&["a", "c", "b"]), &w[..2], &[]);
        assert_eq!(ids(&t), "xacb");
        assert_eq!(ids(&arrange(&mut o, &s(&["a"]), &w, &s(&["x"]))), "aby");
    }
    #[test]
    fn browser_profiles_split_only_when_asked() {
        use crate::profiles::Group;
        let g = |dir: &str| Some(Group { browser: "Chrome".into(), dir: dir.into() });
        // Front to back: Personal, Work, unknown profile, Notes.
        let w = vec![(1, "chrome".to_string(), g("Profile 2")), (2, "chrome".into(), g("Default")), (3, "chrome".into(), g("")), (4, "notes".into(), None)];
        let pins = s(&["notes", "chrome", "mail"]);
        // Default: one icon per browser, exactly as before.
        let mut o = vec![];
        let t = arrange_grouped(&mut o, &pins, &w, &[], false);
        assert_eq!(t.iter().map(|t| t.app.as_str()).collect::<Vec<_>>(), ["notes", "chrome", "mail"]);
        assert_eq!((t[1].id.as_str(), &t[1].profile, t[1].windows.as_slice(), t[1].pinned), ("chrome", &None, [1, 2, 3].as_slice(), true));
        // Per profile: the pin's place holds Work, Personal, unknown, in
        // folder order; each icon knows its app and only its windows.
        let mut o = vec![];
        let t = arrange_grouped(&mut o, &pins, &w, &[], true);
        assert_eq!(t.iter().map(|t| t.app.as_str()).collect::<Vec<_>>(), ["notes", "chrome", "chrome", "chrome", "mail"]);
        let dirs: Vec<&str> = t[1..4].iter().map(|t| t.profile.as_ref().unwrap().dir.as_str()).collect();
        assert_eq!(dirs, ["Default", "Profile 2", ""]);
        assert_eq!(t[1].windows, [2]);
        assert_eq!(t[2].windows, [1]);
        assert_eq!(t[3].windows, [3]);
        assert!(t[1..4].iter().all(|t| t.pinned && t.id != t.app));
        assert_eq!((t[0].id.as_str(), t[4].windows.len()), ("notes", 0));
        // Switching back merges them where they stood, no duplicate pin.
        let t = arrange_grouped(&mut o, &pins, &w, &[], false);
        assert_eq!(t.iter().map(|t| t.app.as_str()).collect::<Vec<_>>(), ["notes", "chrome", "mail"]);
        assert_eq!(t[1].windows, [1, 2, 3]);
        // And splitting again from the merged arrangement keeps the place.
        let t = arrange_grouped(&mut o, &pins, &w, &[], true);
        assert_eq!(t.iter().map(|t| t.app.as_str()).collect::<Vec<_>>(), ["notes", "chrome", "chrome", "chrome", "mail"]);
        // The browser closing leaves its plain pinned icon in that place.
        let t = arrange_grouped(&mut o, &pins, &w[3..], &[], true);
        assert_eq!(t.iter().map(|t| t.app.as_str()).collect::<Vec<_>>(), ["notes", "chrome", "mail"]);
        assert_eq!((t[1].id.as_str(), &t[1].profile, t[1].windows.len()), ("chrome", &None, 0));
        // Hiding the app hides every profile icon.
        let mut o = vec![];
        let t = arrange_grouped(&mut o, &pins, &w, &s(&["chrome"]), true);
        assert_eq!(t.iter().map(|t| t.app.as_str()).collect::<Vec<_>>(), ["notes", "mail"]);
    }
    #[test]
    fn a_later_profile_joins_its_siblings() {
        use crate::profiles::Group;
        let g = |dir: &str| Some(Group { browser: "Edge".into(), dir: dir.into() });
        let mut o = vec![];
        let w = vec![(1, "edge".to_string(), g("Profile 2")), (2, "notes".into(), None)];
        let t = arrange_grouped(&mut o, &[], &w, &[], true);
        assert_eq!(t.iter().map(|t| t.app.as_str()).collect::<Vec<_>>(), ["notes", "edge"]);
        // The Default profile opens later: before Profile 2, not at the end.
        let w = vec![(3, "edge".to_string(), g("Default")), (1, "edge".into(), g("Profile 2")), (2, "notes".into(), None)];
        let t = arrange_grouped(&mut o, &[], &w, &[], true);
        let dirs: Vec<&str> = t.iter().filter_map(|t| t.profile.as_ref().map(|p| p.dir.as_str())).collect();
        assert_eq!(t.iter().map(|t| t.app.as_str()).collect::<Vec<_>>(), ["notes", "edge", "edge"]);
        assert_eq!(dirs, ["Default", "Profile 2"]);
        // Pins arriving late still lead, groups counting as their app.
        let mut o = t.iter().map(|t| t.id.clone()).collect::<Vec<_>>();
        pins_first(&mut o, &s(&["edge"]));
        assert_eq!(o[0], t[1].id);
        assert_eq!(o[1], t[2].id);
    }
    #[test]
    fn a_helper_belongs_to_its_app() {
        let apps = [("Steam", r"C:\Steam\steam.exe"), ("Vpn", r"C:\P\Vpn\Vpn.Launcher.exe"), ("Go", r"C:\P\go.exe")];
        assert_eq!(match_app("", r"C:\Steam\bin\cef\steamwebhelper.exe", &apps), Some(0));
        assert_eq!(match_app("", r"C:\P\Vpn\v5.1\Vpn.Client.exe", &apps), Some(1));
        assert_eq!(match_app("", r"C:\Steam\steamapps\common\World\steamworld.exe", &apps), None, "a game is not Steam");
        assert_eq!(match_app("", r"C:\Steam\steamreport.exe", &apps), None, "next to the app, not below it");
        assert_eq!(match_app("", r"C:\P\Other\gopher.exe", &apps), None, "too short a name to go by");
    }
    #[test]
    fn pins_that_cannot_be_started_are_exchanged() {
        let apps = [("Edge", r"C:\Edge\msedge.exe"), ("Steam", r"C:\Steam\steam.exe"), ("Vpn", r"C:\P\Vpn\Vpn.Launcher.exe")];
        let shortcuts = [("Vpn.Taskbar", r"C:\P\Vpn\Vpn.Launcher.exe"), ("Only.Pinned", r"D:\only.exe"), ("Edge", r"C:\old.exe")];
        let shortcuts = shortcuts.map(|(id, exe)| Shortcut { id: id.into(), program: exe.into(), file: format!(r"C:\Pins\{id}.lnk") });
        let pins = s(&["Edge", r"C:\Steam\bin\cef\steamwebhelper.exe", "Vpn.Taskbar", "Gone", r"C:\other.exe", "Steam", "Only.Pinned"]);
        let good = mend(&pins, &shortcuts, &apps);
        assert_eq!(good, s(&["Edge", "Steam", "Vpn", "Gone", r"C:\other.exe", r"D:\only.exe"]));
        assert_eq!(mend(&good, &shortcuts, &apps), good);
        assert_eq!(mend(&pins, &shortcuts, &[]), pins, "before the apps are known");
    }
    #[test]
    fn profiles_of_a_browser_stay_apart() {
        let apps = [("Browser", r"C:\B\browser.exe")];
        let own = |n: u8| Shortcut { id: format!("Browser.UserData.Profile{n}"), program: String::new(), file: format!(r"C:\Pins\{n}\Browser.lnk") };
        let shortcuts = [own(1), own(2), Shortcut { id: "Browser".into(), program: String::new(), file: r"C:\Pins\Browser.lnk".into() }];
        let pins = s(&["Browser.UserData.Profile1", "Browser", "Browser.UserData.Profile2"]);
        assert_eq!(mend(&pins, &shortcuts, &apps), s(&[r"C:\Pins\1\Browser.lnk", "Browser", r"C:\Pins\2\Browser.lnk"]));
        assert_eq!(own_shortcut("Browser.UserData.Profile2", &shortcuts, &apps), Some(r"C:\Pins\2\Browser.lnk"));
        assert_eq!(own_shortcut("Browser", &shortcuts, &apps), None, "an app of its own");
        assert_eq!(own_shortcut("", &shortcuts, &apps), None);
        assert_eq!(own_shortcut("Browser.UserData.Profile3", &shortcuts, &apps), None);
    }
    #[test]
    fn pins_that_come_late_still_lead() {
        let w = [(1, "c".to_string()), (2, "x".into()), (3, "a".into())];
        let mut o = vec![];
        arrange(&mut o, &[], &w, &[]);
        let pins = s(&["a", "b", "c"]);
        pins_first(&mut o, &pins);
        assert_eq!(ids(&arrange(&mut o, &pins, &w, &[])), "abcx");
    }
    #[test]
    fn whose_window() {
        let apps = [
            ("Brave", r"C:\Brave\brave.exe"),
            ("Discord.Discord", r"C:\L\Discord\Update.exe"),
            ("Edge", r"C:\Edge\msedge.exe"),
            ("Kit", r"C:\Windows\explorer.exe"),
            ("Microsoft.Windows.Explorer", ""),
        ];
        assert_eq!(match_app("", r"C:\Windows\Explorer.EXE", &apps), Some(4));
        assert_eq!(match_app("brave", r"C:\other.exe", &apps), Some(0));
        assert_eq!(match_app("", r"c:\edge\MSEDGE.exe", &apps), Some(2));
        assert_eq!(match_app("", r"C:\L\Discord\app-1.0\Discord.exe", &apps), Some(1));
        let apps = [("Discord.Discord", r"C:\L\Discord\Discord.exe")];
        assert_eq!(match_app("", r"C:\L\discord\app-1.0\Discord.exe", &apps), Some(0));
        assert_eq!(match_app("", r"C:\L\Discord\app-1.0\Tool.exe", &apps), None);
        assert_eq!(match_app("Unknown", r"C:\L\tool.exe", &apps), None);
        assert_eq!(match_app("", "", &[("a", "")]), None);
    }
    #[test]
    fn a_preview_is_named_by_what_differs() {
        assert_eq!(window_label("Inbox (3) - Google Chrome", "Google Chrome"), "Inbox (3)");
        assert_eq!(window_label("notes.md \u{2014} Visual Studio Code", "visual studio code"), "notes.md");
        assert_eq!(window_label("Google Chrome", "Google Chrome"), "Google Chrome", "nothing before the name: it stays");
        assert_eq!(window_label(" - Google Chrome", "Google Chrome"), "- Google Chrome", "an empty head is no label");
        assert_eq!(window_label("Quarterly report", "Word"), "Quarterly report");
        assert_eq!(window_label("Caf\u{e9} menu - Chrome", ""), "Caf\u{e9} menu - Chrome");
        assert_eq!(window_label("Stra\u{df}e - Chrome", "Chrome"), "Stra\u{df}e");
    }
}
