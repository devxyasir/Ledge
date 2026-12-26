//! Browser profiles (Chrome, Edge, Brave): which person a window belongs to.
//! Only the profile name and picture file are read from the browser's
//! "Local State" file. Account fields such as email are never touched.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    /// "Chrome", "Edge" or "Brave".
    pub browser: String,
    /// The profile folder name, such as "Default" or "Profile 2".
    pub dir: String,
    /// The name the user gave the profile, such as "Work".
    pub name: String,
    /// Picture file inside the profile folder, if the browser saved one.
    pub picture_file: Option<String>,
}

/// How a profile chip fits a header: (pill width, name width inside it).
/// `measured` is the name's drawn width, `available` the room the header
/// can give the chip after the close button, the browser tag and a
/// minimum of title are kept. The pill never exceeds `available`, so it
/// cannot slide over the app icon or the close button on a narrow card;
/// a long name ellipsises inside the pill instead. Two spare pixels are
/// kept around the measured name, because a text layout exactly as wide
/// as its measure can trim its last letter. A known profile always gets
/// a pill when there is any room at all, even if only its picture and
/// the start of the name fit.
pub fn chip_layout(measured: f32, available: f32) -> (f32, f32) {
    // Picture (3 + 12), gap (5) and right padding (9).
    const OVERHEAD: f32 = 29.0;
    if available <= 0.0 {
        return (0.0, 0.0);
    }
    let desired = (measured.max(0.0) + 2.0).min(112.0) + OVERHEAD;
    let pill = desired.min(available);
    (pill, (pill - OVERHEAD).max(0.0))
}

/// The browsers whose profiles we know how to read, by program name.
pub fn profile_browser(exe: &str) -> Option<&'static str> {
    match crate::tasks::browser_name(exe) {
        Some(b @ ("Chrome" | "Edge" | "Brave")) => Some(b),
        _ => None,
    }
}

/// Parse a Chromium "Local State" file: `profile.info_cache` maps each
/// profile folder to its details. Only `name` and the picture file name
/// are taken; everything else in the file is ignored.
pub fn parse_local_state(browser: &str, json: &str) -> Vec<Profile> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return vec![] };
    let Some(cache) = v.get("profile").and_then(|p| p.get("info_cache")).and_then(|c| c.as_object()) else { return vec![] };
    let mut out: Vec<Profile> = cache
        .iter()
        .filter_map(|(dir, info)| {
            // Guest and system folders are not a person: never a profile.
            if guest_dir(dir) {
                return None;
            }
            // A profile with no name of its own still is a profile:
            // its folder ("Default", "Profile 2") is shown instead, so
            // the window gets a truthful chip and the folder counts
            // when deciding whether another window is the only profile.
            let name = info.get("name").and_then(|n| n.as_str()).unwrap_or("").trim().to_string();
            let name = if name.is_empty() { dir.clone() } else { name };
            // The saved account picture, when there is one. The built-in
            // avatar (avatar_icon) is a theme resource, not a file.
            let picture_file = info.get("gaia_picture_file_name").and_then(|n| n.as_str()).map(str::trim).filter(|n| !n.is_empty() && !n.contains(['\\', '/'])).map(str::to_string);
            Some(Profile { browser: browser.into(), dir: dir.clone(), name, picture_file })
        })
        .collect();
    // "Default" first, then "Profile 1", "Profile 2", ... in number order.
    out.sort_by_key(|p| profile_order(&p.dir));
    out
}

fn profile_order(dir: &str) -> (u8, u32, String) {
    if dir.eq_ignore_ascii_case("Default") {
        (0, 0, String::new())
    } else if let Some(n) = dir.strip_prefix("Profile ").and_then(|n| n.trim().parse::<u32>().ok()) {
        (1, n, String::new())
    } else if dir.is_empty() {
        // The profile could not be known honestly; it stands last.
        (3, 0, String::new())
    } else {
        (2, 0, dir.to_lowercase())
    }
}

/// Where a profile folder stands among its browser's profiles:
/// "Default", then "Profile 1", "Profile 2", ..., unknown last.
pub fn dir_order(dir: &str) -> (u8, u32, String) {
    profile_order(dir)
}

/// Which profile a group of bar windows belongs to. An empty `dir` is a
/// browser window whose profile could not be known honestly: it gets its
/// own group when icons are split per profile, but no name or badge.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Group {
    pub browser: String,
    pub dir: String,
}

impl Group {
    pub fn known(&self) -> bool {
        !self.dir.is_empty()
    }
}

/// Separates the app id from the profile in a group key. It cannot occur
/// in an app id or a path, so the app can always be read back.
const GROUP_SEP: char = '\u{1f}';

/// The key one bar icon stands for. With one icon per browser (the
/// default), and for every non-browser app, it is the app id itself, so
/// nothing changes. With one icon per profile, a browser window's key
/// also carries its browser and profile folder, so each profile is its
/// own icon; a window of unknown profile is its own group too, never
/// merged into a named person's icon.
pub fn group_key(app: &str, group: Option<&Group>, per_profile: bool) -> String {
    match group {
        Some(g) if per_profile => format!("{app}{GROUP_SEP}profile{GROUP_SEP}{}{GROUP_SEP}{}", g.browser, g.dir),
        _ => app.to_string(),
    }
}

/// The app id inside a group key: the key itself when it is not split.
pub fn app_of_group(key: &str) -> &str {
    key.split(GROUP_SEP).next().unwrap_or(key)
}

/// The value of a `--switch=value`, `--switch="value"` or
/// `--switch value` switch on a browser command line, if present. The
/// switch must stand on its own (after whitespace), so a page address
/// or another switch's value naming it does not count.
pub fn switch_value(cmdline: &str, switch: &str) -> Option<String> {
    let mut rest = cmdline;
    while let Some(i) = rest.find(switch) {
        let before_ok = i == 0 || rest[..i].ends_with(char::is_whitespace);
        let after = &rest[i + switch.len()..];
        if before_ok {
            let value = match after.strip_prefix('=') {
                Some(v) => Some(v.trim_start()),
                // The space form: `--profile-directory "Profile 2"`.
                None if after.starts_with(char::is_whitespace) => Some(after.trim_start()),
                None => None,
            };
            if let Some(value) = value {
                if let Some(quoted) = value.strip_prefix('"') {
                    if let Some(end) = quoted.find('"') {
                        if end > 0 {
                            return Some(quoted[..end].to_string());
                        }
                    }
                } else {
                    let end = value.find(char::is_whitespace).unwrap_or(value.len());
                    if end > 0 && !value.starts_with("--") {
                        return Some(value[..end].trim_end_matches('"').to_string());
                    }
                }
            }
        }
        rest = &rest[i + 1..];
    }
    None
}

/// The `--profile-directory` value from a browser command line, if present.
pub fn profile_dir_from_cmdline(cmdline: &str) -> Option<String> {
    switch_value(cmdline, "--profile-directory")
}

/// The `--user-data-dir` value from a browser command line, if present:
/// a browser started with its own data folder keeps its profiles there,
/// not in the usual place.
pub fn user_data_dir_from_cmdline(cmdline: &str) -> Option<String> {
    switch_value(cmdline, "--user-data-dir")
}

/// Where a browser keeps its profiles, relative to the local app data
/// folder, from where its program stands. Beta, Dev, Canary and Nightly
/// builds are the same program name in another folder and keep their
/// profiles apart from the stable build's; reading the stable folder
/// for one of them would name the wrong person. A program path that
/// says it is such a build but is not one we know gives nothing, and
/// the window wears the browser tag instead. A bare program name, with
/// no folder to judge by, is taken as the stable build.
pub fn user_data_rel(browser: &str, exe: &str) -> Option<&'static str> {
    let path = exe.replace('/', "\\").to_lowercase();
    let known: &[(&str, &str)] = match browser {
        "Chrome" => &[
            ("\\chrome beta\\", r"Google\Chrome Beta\User Data"),
            ("\\chrome dev\\", r"Google\Chrome Dev\User Data"),
            ("\\chrome sxs\\", r"Google\Chrome SxS\User Data"),
            ("\\chrome\\", r"Google\Chrome\User Data"),
        ],
        "Edge" => &[
            ("\\edge beta\\", r"Microsoft\Edge Beta\User Data"),
            ("\\edge dev\\", r"Microsoft\Edge Dev\User Data"),
            ("\\edge sxs\\", r"Microsoft\Edge SxS\User Data"),
            ("\\edge\\", r"Microsoft\Edge\User Data"),
        ],
        "Brave" => &[
            ("brave-browser-beta", r"BraveSoftware\Brave-Browser-Beta\User Data"),
            ("brave-browser-nightly", r"BraveSoftware\Brave-Browser-Nightly\User Data"),
            ("brave-browser", r"BraveSoftware\Brave-Browser\User Data"),
        ],
        _ => return None,
    };
    if let Some((_, rel)) = known.iter().find(|(mark, _)| path.contains(mark)) {
        return Some(rel);
    }
    // No known folder in the path. Words that mark another build mean
    // its profiles live somewhere we do not know; anything else (a
    // bare name, a portable copy) is read as the stable build.
    if ["beta", "dev", "sxs", "canary", "nightly"].iter().any(|w| path.contains(w)) {
        return None;
    }
    known.last().map(|(_, rel)| *rel)
}

/// A folder that is not a person: guest, system, incognito and private
/// windows belong to no named profile and must never wear one's name.
fn guest_dir(dir: &str) -> bool {
    let flat: String = dir.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase();
    matches!(flat.as_str(), "guest" | "guestprofile" | "systemprofile" | "incognito" | "private" | "inprivate")
}

/// The app-id prefixes each browser gives its windows. The default
/// profile's window carries the bare prefix ("Chrome", "MSEdge",
/// "Brave"); another profile's carries its folder, as in
/// "Chrome.UserData.Profile1".
fn aumid_prefixes(browser: &str) -> &'static [&'static str] {
    match browser {
        "Chrome" => &["chrome"],
        "Edge" => &["msedge", "edge"],
        "Brave" => &["brave"],
        _ => &[],
    }
}

/// The raw profile folder an app id names, when it is this browser's:
/// the bare prefix is the default profile, "….UserData.<folder>" names
/// its folder (a custom folder name included, as the marker says what
/// follows is a folder), and a bare "….Profile1" folder segment does
/// too. Anything else names no folder: never guessed beyond the app id.
fn aumid_folder(browser: &str, aumid: &str) -> Option<String> {
    let prefixes = aumid_prefixes(browser);
    let mut parts = aumid.trim().split('.');
    let head = parts.next()?.to_lowercase();
    if !prefixes.contains(&head.as_str()) {
        return None;
    }
    let rest: Vec<&str> = parts.collect();
    match rest.as_slice() {
        // "Chrome", and the doubled "Brave.Brave" form of the bare id.
        [] => Some("Default".into()),
        [only] if prefixes.contains(&only.to_lowercase().as_str()) => Some("Default".into()),
        [mark, folder, ..] if mark.eq_ignore_ascii_case("UserData") && !folder.is_empty() => Some(folder.to_string()),
        // The doubled bare id with a folder after it: "Brave.Brave.UserData.Profile1".
        [dup, mark, folder, ..] if prefixes.contains(&dup.to_lowercase().as_str()) && mark.eq_ignore_ascii_case("UserData") && !folder.is_empty() => Some(folder.to_string()),
        [folder, ..] if is_folder_segment(folder) => Some(folder.to_string()),
        _ => None,
    }
}

/// A segment that can only be a profile folder, not an app's own name.
fn is_folder_segment(s: &str) -> bool {
    guest_dir(s) || normalise_dir(s).is_some()
}

/// "Profile1" and "Profile 1" are the folder "Profile 1"; "Default" is
/// itself. Other names are left to the caller.
fn normalise_dir(dir: &str) -> Option<String> {
    let dir = dir.trim();
    if dir.eq_ignore_ascii_case("Default") {
        return Some("Default".into());
    }
    let n = dir.to_lowercase();
    let n = n.strip_prefix("profile")?.trim();
    n.parse::<u32>().ok().map(|n| format!("Profile {n}"))
}

/// The profile folder a window's app id stands for, if it names one:
/// "Chrome.UserData.Profile1" is "Profile 1", "Chrome.UserData.Default"
/// and the bare "Chrome" are "Default", and likewise "MSEdge…" and
/// "Brave…". Guest and system folders give nothing.
pub fn profile_dir_from_aumid(browser: &str, aumid: &str) -> Option<String> {
    let folder = aumid_folder(browser, aumid)?;
    if guest_dir(&folder) {
        return None;
    }
    Some(normalise_dir(&folder).unwrap_or(folder))
}

/// Whether an app id is the browser's bare id ("Chrome", "MSEdge",
/// "Brave.Brave"), which names no folder beyond the default profile.
/// Such an id read from the process rather than the window is not
/// evidence about this window: every profile's process can carry it.
pub fn bare_aumid(browser: &str, aumid: &str) -> bool {
    let prefixes = aumid_prefixes(browser);
    let parts: Vec<String> = aumid.trim().split('.').map(|p| p.to_lowercase()).collect();
    match parts.as_slice() {
        [only] => prefixes.contains(&only.as_str()),
        [head, dup] => prefixes.contains(&head.as_str()) && prefixes.contains(&dup.as_str()),
        _ => false,
    }
}

/// Whether a window's title says it is a guest or private window, which
/// wears no profile name even though it runs in a profile's process.
/// The browser puts the word at the very end of the title; a page that
/// happens to end the same way only loses its chip, never gains a
/// wrong one.
pub fn private_title(browser: &str, title: &str) -> bool {
    if aumid_prefixes(browser).is_empty() {
        return false;
    }
    let title = title.trim().to_lowercase();
    ["(incognito)", "(inprivate)", "(private)", "(guest)"].iter().any(|m| title.ends_with(m))
}

/// Which profile a window belongs to, the folder the evidence named
/// (whether or not that folder is a known profile), and where the
/// answer came from: "cmdline", "aumid", "only-profile", "guest" or
/// "none". The last two are for the profile log, so a missing chip can
/// be told apart from a wrong one. Honest order: the profile folder
/// the process was started with, then the folder its app id names
/// (the bare browser id is the default profile, and only counts when
/// a Default profile exists), then the only profile there is. A guest
/// or system folder is nobody's, however few profiles exist. With
/// several profiles and no evidence, returns nothing rather than
/// guessing the wrong person.
pub fn resolve<'a>(browser: &str, profiles: &'a [Profile], dir_hint: Option<&str>, aumid: &str) -> (Option<&'a Profile>, Option<String>, &'static str) {
    let hint = dir_hint.map(str::trim).filter(|d| !d.is_empty());
    let aumid_dir = profile_dir_from_aumid(browser, aumid);
    if hint.is_some_and(guest_dir) || aumid_folder(browser, aumid).is_some_and(|f| guest_dir(&f)) {
        return (None, hint.map(str::to_string).or(aumid_dir), "guest");
    }
    if let Some(dir) = hint {
        // Evidence naming a folder we do not know is still evidence:
        // it is not the only profile, and no other name is shown.
        let found = profiles.iter().find(|p| p.dir.eq_ignore_ascii_case(dir));
        return (found, Some(dir.to_string()), "cmdline");
    }
    if let Some(dir) = aumid_dir {
        let found = profiles.iter().find(|p| p.dir.eq_ignore_ascii_case(&dir));
        return (found, Some(dir), "aumid");
    }
    if profiles.len() == 1 {
        let only = &profiles[0];
        return (Some(only), Some(only.dir.clone()), "only-profile");
    }
    (None, None, "none")
}

/// Which profile a window belongs to; see `resolve`.
pub fn pick<'a>(browser: &str, profiles: &'a [Profile], dir_hint: Option<&str>, aumid: &str) -> Option<&'a Profile> {
    resolve(browser, profiles, dir_hint, aumid).0
}

/// The profile other windows of the same browser process stand in,
/// when they all agree on one. A Chromium profile has its own browser
/// process, so a window whose own evidence failed (its app id unread,
/// its command line unread) is still that process's profile. Windows
/// of another process, another program, or disagreeing profiles say
/// nothing: the browser tag is shown instead of a guessed name.
/// `windows` are `(process id, program, known profile group)`.
pub fn inherit_from_process<'a>(pid: u32, exe: &str, windows: &[(u32, &str, Option<&'a Group>)]) -> Option<&'a Group> {
    if pid == 0 || exe.is_empty() {
        return None;
    }
    let mut found: Option<&Group> = None;
    for (p, e, group) in windows {
        if *p != pid || !e.eq_ignore_ascii_case(exe) {
            continue;
        }
        if let Some(group) = group.filter(|g| g.known()) {
            match found {
                None => found = Some(group),
                Some(f) if f.browser == group.browser && f.dir.eq_ignore_ascii_case(&group.dir) => {}
                Some(_) => return None,
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCAL_STATE: &str = r#"{
      "profile": {
        "info_cache": {
          "Profile 2": {"name": "Personal", "avatar_icon": "chrome://theme/IDR_PROFILE_AVATAR_26",
                        "user_name": "someone@example.com", "gaia_name": "Someone"},
          "Default": {"name": "Work", "gaia_picture_file_name": "Google Profile Picture.png",
                      "user_name": "work@example.com"},
          "Profile 10": {"name": "Shop"},
          "Profile 3": {"name": "  "}
        },
        "last_used": "Profile 2"
      }
    }"#;

    #[test]
    fn parses_names_and_picture_only() {
        let ps = parse_local_state("Chrome", LOCAL_STATE);
        let names: Vec<(&str, &str)> = ps.iter().map(|p| (p.dir.as_str(), p.name.as_str())).collect();
        // A profile with no name of its own is shown by its folder.
        assert_eq!(names, [("Default", "Work"), ("Profile 2", "Personal"), ("Profile 3", "Profile 3"), ("Profile 10", "Shop")]);
        assert_eq!(ps[0].picture_file.as_deref(), Some("Google Profile Picture.png"));
        assert_eq!(ps[1].picture_file, None);
        // No account data is carried anywhere in the result.
        assert!(!format!("{ps:?}").contains("example.com"));
    }

    #[test]
    fn broken_files_give_no_profiles() {
        assert!(parse_local_state("Edge", "not json").is_empty());
        assert!(parse_local_state("Edge", "{}").is_empty());
        assert!(parse_local_state("Brave", r#"{"profile":{"info_cache":[]}}"#).is_empty());
    }

    #[test]
    fn cmdline_profile_directory() {
        assert_eq!(profile_dir_from_cmdline(r#""C:\chrome.exe" --profile-directory="Profile 2" --restore"#).as_deref(), Some("Profile 2"));
        assert_eq!(profile_dir_from_cmdline("chrome.exe --profile-directory=Default").as_deref(), Some("Default"));
        assert_eq!(profile_dir_from_cmdline("chrome.exe --no-first-run"), None);
        assert_eq!(profile_dir_from_cmdline("chrome.exe --profile-directory"), None);
    }

    #[test]
    fn cmdline_switch_forms_and_user_data_dir() {
        // The space form, quoted and bare, beside the equals form.
        assert_eq!(profile_dir_from_cmdline(r#"chrome.exe --profile-directory "Profile 2""#).as_deref(), Some("Profile 2"));
        assert_eq!(profile_dir_from_cmdline("chrome.exe --profile-directory Default --restore").as_deref(), Some("Default"));
        assert_eq!(profile_dir_from_cmdline("chrome.exe --profile-directory --restore"), None);
        // A switch named inside another value is not a switch.
        assert_eq!(profile_dir_from_cmdline("chrome.exe --app=https://x.test/--profile-directory=Profile2"), None);
        assert_eq!(user_data_dir_from_cmdline(r#"chrome.exe --user-data-dir="D:\Chrome Work" --profile-directory=Default"#).as_deref(), Some(r"D:\Chrome Work"));
        assert_eq!(user_data_dir_from_cmdline(r#"chrome.exe --user-data-dir "D:\Chrome Work""#).as_deref(), Some(r"D:\Chrome Work"));
        assert_eq!(user_data_dir_from_cmdline("chrome.exe"), None);
    }

    #[test]
    fn user_data_folder_follows_the_build() {
        let rel = |b, e| user_data_rel(b, e);
        assert_eq!(rel("Chrome", r"C:\Program Files\Google\Chrome\Application\chrome.exe"), Some(r"Google\Chrome\User Data"));
        assert_eq!(rel("Chrome", r"C:\Program Files\Google\Chrome Beta\Application\chrome.exe"), Some(r"Google\Chrome Beta\User Data"));
        assert_eq!(rel("Chrome", r"C:\Users\x\AppData\Local\Google\Chrome SxS\Application\chrome.exe"), Some(r"Google\Chrome SxS\User Data"));
        assert_eq!(rel("Edge", r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"), Some(r"Microsoft\Edge\User Data"));
        assert_eq!(rel("Edge", r"C:\Program Files (x86)\Microsoft\Edge Dev\Application\msedge.exe"), Some(r"Microsoft\Edge Dev\User Data"));
        assert_eq!(rel("Brave", r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe"), Some(r"BraveSoftware\Brave-Browser\User Data"));
        assert_eq!(rel("Brave", r"C:\Program Files\BraveSoftware\Brave-Browser-Nightly\Application\brave.exe"), Some(r"BraveSoftware\Brave-Browser-Nightly\User Data"));
        // A bare name is the stable build; an unknown other build is
        // not read as stable, so its windows wear the browser tag.
        assert_eq!(rel("Chrome", "chrome.exe"), Some(r"Google\Chrome\User Data"));
        assert_eq!(rel("Chrome", r"D:\Chrome Canary\chrome.exe"), None);
        assert_eq!(rel("Firefox", "firefox.exe"), None);
    }

    #[test]
    fn resolve_says_where_the_answer_came_from() {
        let ps = parse_local_state("Chrome", LOCAL_STATE);
        let (p, folder, source) = resolve("Chrome", &ps, Some("Profile 2"), "Chrome");
        assert_eq!((p.unwrap().name.as_str(), folder.as_deref(), source), ("Personal", Some("Profile 2"), "cmdline"));
        // The plain id is Default only because a Default profile exists.
        let (p, folder, source) = resolve("Chrome", &ps, None, "Chrome");
        assert_eq!((p.unwrap().name.as_str(), folder.as_deref(), source), ("Work", Some("Default"), "aumid"));
        let no_default: Vec<Profile> = ps.iter().filter(|p| p.dir != "Default").cloned().collect();
        let (p, folder, source) = resolve("Chrome", &no_default, None, "Chrome");
        assert_eq!((p, folder.as_deref(), source), (None, Some("Default"), "aumid"));
        // A folder the evidence names but Local State does not know.
        let (p, folder, source) = resolve("Chrome", &ps, None, "Chrome.UserData.Profile99");
        assert_eq!((p, folder.as_deref(), source), (None, Some("Profile 99"), "aumid"));
        let (p, folder, source) = resolve("Chrome", &ps[..1], None, "");
        assert_eq!((p.unwrap().name.as_str(), folder.as_deref(), source), ("Work", Some("Default"), "only-profile"));
        let (p, folder, source) = resolve("Chrome", &ps, None, "");
        assert_eq!((p, folder, source), (None, None, "none"));
        let (p, _, source) = resolve("Chrome", &ps, Some("Guest Profile"), "");
        assert_eq!((p, source), (None, "guest"));
        assert!(bare_aumid("Chrome", "Chrome") && bare_aumid("Brave", "Brave.Brave") && bare_aumid("Edge", "MSEdge"));
        assert!(!bare_aumid("Chrome", "Chrome.UserData.Default") && !bare_aumid("Chrome", "") && !bare_aumid("Chrome", "MSEdge"));
    }

    #[test]
    fn same_process_windows_share_one_profile() {
        let work = Group { browser: "Chrome".into(), dir: "Default".into() };
        let home = Group { browser: "Chrome".into(), dir: "Profile 2".into() };
        let unknown = Group { browser: "Chrome".into(), dir: String::new() };
        let exe = r"C:\Chrome\chrome.exe";
        let windows = [(7, exe, Some(&work)), (7, exe, None), (9, exe, Some(&home))];
        assert_eq!(inherit_from_process(7, exe, &windows), Some(&work));
        assert_eq!(inherit_from_process(9, exe, &windows), Some(&home));
        // Another process, another program, or no process: nothing.
        assert_eq!(inherit_from_process(11, exe, &windows), None);
        assert_eq!(inherit_from_process(7, r"C:\Edge\msedge.exe", &windows), None);
        assert_eq!(inherit_from_process(0, exe, &windows), None);
        // Disagreement inside one process, or only unknown windows.
        let mixed = [(7, exe, Some(&work)), (7, exe, Some(&home))];
        assert_eq!(inherit_from_process(7, exe, &mixed), None);
        let blank = [(7, exe, Some(&unknown)), (7, exe, None)];
        assert_eq!(inherit_from_process(7, exe, &blank), None);
    }

    #[test]
    fn pick_never_guesses_between_people() {
        let ps = parse_local_state("Chrome", LOCAL_STATE);
        assert_eq!(pick("Chrome", &ps, Some("Profile 2"), "").unwrap().name, "Personal");
        assert_eq!(pick("Chrome", &ps, Some("profile 10"), "").unwrap().name, "Shop");
        assert_eq!(pick("Chrome", &ps, None, "Chrome.Profile2").unwrap().name, "Personal");
        // The folder the app id names decides, even among several.
        assert_eq!(pick("Chrome", &ps, None, "Chrome.UserData.Profile2").unwrap().name, "Personal");
        assert_eq!(pick("Chrome", &ps, None, "Chrome.UserData.Default").unwrap().name, "Work");
        // The bare browser id is the default profile's own id.
        assert_eq!(pick("Chrome", &ps, None, "Chrome").unwrap().name, "Work");
        // Several profiles, no evidence: no answer, not a guess.
        assert!(pick("Chrome", &ps, None, "").is_none());
        assert!(pick("Chrome", &ps, None, "Chrome.UserData.Profile99").is_none());
        assert!(pick("Chrome", &ps, Some("Profile 99"), "").is_none());
        // Another browser's app id says nothing about this one's profiles.
        assert!(pick("Chrome", &ps, None, "MSEdge.UserData.Profile2").is_none());
        // One profile only: that is the answer.
        assert_eq!(pick("Chrome", &ps[..1], None, "").unwrap().name, "Work");
        // Evidence for a folder that is not listed never falls back to
        // the only named profile: that window is someone else's.
        assert!(pick("Chrome", &ps[..1], Some("Profile 9"), "").is_none());
        assert!(pick("Chrome", &ps[..1], None, "Chrome.UserData.Profile9").is_none());
        // Guest and system windows are nobody's, even with one profile.
        assert!(pick("Chrome", &ps[..1], Some("Guest Profile"), "").is_none());
        assert!(pick("Chrome", &ps[..1], None, "Chrome.UserData.GuestProfile").is_none());
        assert!(pick("Chrome", &ps, None, "Chrome.UserData.SystemProfile").is_none());
    }

    #[test]
    fn aumid_names_its_profile_folder() {
        let dir = |b, a| profile_dir_from_aumid(b, a);
        assert_eq!(dir("Chrome", "Chrome.UserData.Profile1").as_deref(), Some("Profile 1"));
        assert_eq!(dir("Chrome", "Chrome.UserData.Profile 12").as_deref(), Some("Profile 12"));
        assert_eq!(dir("Chrome", "Chrome.UserData.Default").as_deref(), Some("Default"));
        assert_eq!(dir("Chrome", "Chrome").as_deref(), Some("Default"));
        assert_eq!(dir("Edge", "MSEdge.UserData.Profile1").as_deref(), Some("Profile 1"));
        assert_eq!(dir("Edge", "MSEdge").as_deref(), Some("Default"));
        assert_eq!(dir("Brave", "Brave.UserData.Profile3").as_deref(), Some("Profile 3"));
        assert_eq!(dir("Brave", "Brave").as_deref(), Some("Default"));
        assert_eq!(dir("Brave", "Brave.Brave").as_deref(), Some("Default"));
        assert_eq!(dir("Brave", "Brave.Brave.UserData.Profile1").as_deref(), Some("Profile 1"));
        // A custom folder name behind the UserData marker is taken as-is.
        assert_eq!(dir("Chrome", "Chrome.UserData.Work").as_deref(), Some("Work"));
        // Nothing beyond the app id is guessed.
        assert_eq!(dir("Chrome", ""), None);
        assert_eq!(dir("Chrome", "Chrome.SomeApp"), None);
        assert_eq!(dir("Chrome", "Chrome.UserData"), None);
        assert_eq!(dir("Chrome", "MSEdge.UserData.Profile1"), None);
        assert_eq!(dir("Firefox", "Firefox"), None);
        // Guest and system folders name no person.
        assert_eq!(dir("Chrome", "Chrome.UserData.GuestProfile"), None);
        assert_eq!(dir("Edge", "MSEdge.UserData.SystemProfile"), None);
    }

    #[test]
    fn guest_and_private_windows_wear_no_name() {
        let state = r#"{"profile":{"info_cache":{
            "Default":{"name":"Work"},
            "Guest Profile":{"name":"Guest"},
            "System Profile":{"name":"System"}}}}"#;
        let ps = parse_local_state("Chrome", state);
        assert_eq!(ps.len(), 1);
        assert_eq!(ps[0].name, "Work");
        assert!(private_title("Chrome", "News - Google Chrome (Incognito)"));
        assert!(private_title("Edge", "News - Microsoft Edge (InPrivate)"));
        assert!(private_title("Brave", "News - Brave (Private)"));
        assert!(private_title("Chrome", "News - Google Chrome (Guest)"));
        assert!(!private_title("Chrome", "News - Google Chrome"));
        assert!(!private_title("Chrome", "Incognito mode explained - Google Chrome"));
        assert!(!private_title("Firefox", "News (Private)"));
    }

    #[test]
    fn group_keys_split_only_when_asked() {
        let work = Group { browser: "Chrome".into(), dir: "Default".into() };
        let home = Group { browser: "Chrome".into(), dir: "Profile 2".into() };
        let unknown = Group { browser: "Chrome".into(), dir: String::new() };
        // One icon per browser: every window keeps the plain app id.
        for g in [&work, &home, &unknown] {
            assert_eq!(group_key("ChromeApp", Some(g), false), "ChromeApp");
        }
        // One icon per profile: folder decides, unknown stands apart from
        // every named profile and from the plain app icon.
        let keys: Vec<String> = [&work, &home, &unknown].iter().map(|g| group_key("ChromeApp", Some(g), true)).collect();
        assert!(keys[0] != keys[1] && keys[1] != keys[2] && keys[0] != keys[2]);
        assert!(keys.iter().all(|k| k != "ChromeApp" && app_of_group(k) == "ChromeApp"));
        assert_eq!(group_key("ChromeApp", Some(&work), true), keys[0], "same profile, same key");
        // The same folder in another browser is another icon.
        let edge = Group { browser: "Edge".into(), dir: "Default".into() };
        assert_ne!(group_key("ChromeApp", Some(&edge), true), keys[0]);
        // A non-browser app never splits, and a plain id reads back as itself.
        assert_eq!(group_key("Notepad", None, true), "Notepad");
        assert_eq!(app_of_group("Notepad"), "Notepad");
        assert!(!unknown.known() && work.known());
        // Default first, numbered in order, unknown last.
        let mut dirs = ["", "Profile 10", "Profile 2", "Default"];
        dirs.sort_by_key(|d| dir_order(d));
        assert_eq!(dirs, ["Default", "Profile 2", "Profile 10", ""]);
    }

    #[test]
    fn a_profile_chip_fits_its_header_and_never_vanishes() {
        // "Muhammad Yasir" at the chip's size measures about 84 wide.
        // A medium preview card gives it room: the whole name shows,
        // with padding, so nothing is trimmed.
        let (pill, name) = chip_layout(84.0, 133.0);
        assert_eq!((pill, name), (115.0, 86.0));
        assert!(name > 84.0, "spare room around the measured name");
        // A small card (204 wide) leaves about 77 after close, icon and
        // a minimum of title: the pill takes exactly that, no more, and
        // the name ellipsises inside it rather than over the icon.
        let (pill, name) = chip_layout(84.0, 77.0);
        assert_eq!((pill, name), (77.0, 48.0));
        // A very long name is capped even with room to spare.
        assert_eq!(chip_layout(300.0, 400.0), (141.0, 112.0));
        // Tight but not empty: the chip still shows.
        let (pill, name) = chip_layout(84.0, 40.0);
        assert_eq!((pill, name), (40.0, 11.0));
        // No room at all is the only way there is no chip.
        assert_eq!(chip_layout(84.0, 0.0), (0.0, 0.0));
        assert_eq!(chip_layout(84.0, -10.0), (0.0, 0.0));
    }

    #[test]
    fn only_chromium_trio_has_profiles() {
        assert_eq!(profile_browser(r"C:\Program Files\Google\Chrome\Application\chrome.exe"), Some("Chrome"));
        assert_eq!(profile_browser("msedge.exe"), Some("Edge"));
        assert_eq!(profile_browser("brave.exe"), Some("Brave"));
        assert_eq!(profile_browser("firefox.exe"), None);
        assert_eq!(profile_browser("notepad.exe"), None);
    }
}
