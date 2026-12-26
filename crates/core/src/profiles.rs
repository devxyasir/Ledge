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
            let name = info.get("name").and_then(|n| n.as_str()).unwrap_or("").trim().to_string();
            if name.is_empty() {
                return None;
            }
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
    } else {
        (2, 0, dir.to_lowercase())
    }
}

/// The `--profile-directory` value from a browser command line, if present.
pub fn profile_dir_from_cmdline(cmdline: &str) -> Option<String> {
    let mut rest = cmdline;
    while let Some(i) = rest.find("--profile-directory") {
        let after = &rest[i + "--profile-directory".len()..];
        if let Some(value) = after.strip_prefix('=') {
            let value = value.trim_start();
            if let Some(quoted) = value.strip_prefix('"') {
                if let Some(end) = quoted.find('"') {
                    return Some(quoted[..end].to_string());
                }
            } else {
                let end = value.find(char::is_whitespace).unwrap_or(value.len());
                if end > 0 {
                    return Some(value[..end].to_string());
                }
            }
        }
        rest = &rest[i + 1..];
    }
    None
}

/// Which profile a window belongs to. Honest order: the profile folder the
/// process was started with, then a profile folder named in the app id,
/// then the only profile there is. With several profiles and no evidence,
/// returns nothing rather than guessing the wrong person.
pub fn pick<'a>(profiles: &'a [Profile], dir_hint: Option<&str>, aumid: &str) -> Option<&'a Profile> {
    if let Some(dir) = dir_hint {
        if let Some(p) = profiles.iter().find(|p| p.dir.eq_ignore_ascii_case(dir.trim())) {
            return Some(p);
        }
    }
    if !aumid.is_empty() {
        let tokens: Vec<String> = aumid.split(['.', '_', '-', ' ']).map(|t| t.to_lowercase()).collect();
        if let Some(p) = profiles.iter().find(|p| tokens.iter().any(|t| *t == p.dir.to_lowercase().replace(' ', ""))) {
            return Some(p);
        }
    }
    if profiles.len() == 1 {
        return profiles.first();
    }
    None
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
        assert_eq!(names, [("Default", "Work"), ("Profile 2", "Personal"), ("Profile 10", "Shop")]);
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
    fn pick_never_guesses_between_people() {
        let ps = parse_local_state("Chrome", LOCAL_STATE);
        assert_eq!(pick(&ps, Some("Profile 2"), "").unwrap().name, "Personal");
        assert_eq!(pick(&ps, Some("profile 10"), "").unwrap().name, "Shop");
        assert_eq!(pick(&ps, None, "Chrome.Profile2").unwrap().name, "Personal");
        // Several profiles, no evidence: no answer, not a guess.
        assert!(pick(&ps, None, "Chrome").is_none());
        assert!(pick(&ps, Some("Profile 99"), "").is_none());
        // One profile only: that is the answer.
        assert_eq!(pick(&ps[..1], None, "").unwrap().name, "Work");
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
