//! Which background (tray) icons stand on the bar itself.
//!
//! An icon needs a name that survives the program restarting: its window
//! handle does not. Programs that name their icon by GUID keep that GUID;
//! the rest are known by the program file behind them and the number the
//! program gave the icon. The tooltip is the last resort, for an icon
//! whose program cannot be named at all.

/// How many pinned icons the bar shows. Past this the status island
/// would crowd the rest of the bar off a small screen.
pub const MAX_PINS: usize = 8;

/// The stable key a pinned icon is remembered by.
pub fn key(guid: u128, exe: &str, uid: u32, tip: &str) -> String {
    if guid != 0 {
        return format!("guid:{guid:032x}");
    }
    let exe = exe.trim().to_lowercase();
    if !exe.is_empty() {
        return format!("exe:{exe}#{uid}");
    }
    let tip = tip.split(['\r', '\n']).next().unwrap_or("").trim().to_lowercase();
    if !tip.is_empty() {
        return format!("tip:{tip}#{uid}");
    }
    format!("uid:{uid}")
}

/// Pin `key` if it is not pinned, unpin it if it is. Says whether it is
/// pinned now. A full list takes no more: the bar would not show them.
pub fn toggle(pins: &mut Vec<String>, key: &str) -> bool {
    if let Some(at) = pins.iter().position(|p| p == key) {
        pins.remove(at);
        return false;
    }
    if pins.len() >= MAX_PINS || key.is_empty() {
        return false;
    }
    pins.push(key.to_string());
    true
}

pub fn is_pinned(pins: &[String], key: &str) -> bool {
    pins.iter().any(|p| p == key)
}

/// The icons to show on the bar: the pinned ones that are here, in pin
/// order, each once. `keys` names every icon there is, by position.
pub fn shown(pins: &[String], keys: &[String]) -> Vec<usize> {
    let mut out = Vec::new();
    for pin in pins.iter().take(MAX_PINS) {
        if let Some(at) = keys.iter().position(|k| k == pin) {
            if !out.contains(&at) {
                out.push(at);
            }
        }
    }
    out
}

/// A short name for a pin whose icon is not here right now, for the
/// settings list: the program's file name, or the words it was known by.
pub fn describe(key: &str) -> String {
    if let Some(rest) = key.strip_prefix("exe:") {
        let path = rest.rsplit_once('#').map_or(rest, |(p, _)| p);
        let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
        return name.strip_suffix(".exe").unwrap_or(name).to_string();
    }
    if let Some(rest) = key.strip_prefix("tip:") {
        return rest.rsplit_once('#').map_or(rest, |(t, _)| t).to_string();
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_survives_a_restart() {
        // The GUID wins over everything, and is written the same way
        // whatever case the program used.
        assert_eq!(key(0xAB, r"C:\Apps\One.exe", 7, "One"), format!("guid:{:032x}", 0xAB));
        // Without one, the program file and the icon's number; the case
        // of the path does not matter.
        assert_eq!(key(0, r"C:\Apps\One.EXE", 7, "One"), key(0, r"c:\apps\one.exe", 7, "One - paused"));
        assert_ne!(key(0, r"C:\Apps\One.exe", 7, ""), key(0, r"C:\Apps\One.exe", 8, ""));
        // Nothing but words: the first line of the tooltip.
        assert_eq!(key(0, "", 3, "Sync\r\nAll done"), "tip:sync#3");
        assert_eq!(key(0, "  ", 3, ""), "uid:3");
    }

    #[test]
    fn pinning_and_unpinning() {
        let mut pins = vec![];
        assert!(toggle(&mut pins, "guid:1"));
        assert!(toggle(&mut pins, "guid:2"));
        assert!(!toggle(&mut pins, "guid:1"));
        assert_eq!(pins, ["guid:2"]);
        assert!(is_pinned(&pins, "guid:2") && !is_pinned(&pins, "guid:1"));
        // A full list refuses, and says so by staying unpinned.
        let mut pins: Vec<String> = (0..MAX_PINS).map(|i| format!("guid:{i}")).collect();
        assert!(!toggle(&mut pins, "guid:new"));
        assert_eq!(pins.len(), MAX_PINS);
        assert!(!toggle(&mut pins, ""));
    }

    #[test]
    fn the_bar_shows_pinned_icons_that_are_here_in_pin_order() {
        let pins = vec!["b".to_string(), "gone".into(), "a".into(), "b".into()];
        let keys = vec!["a".to_string(), "x".into(), "b".into()];
        assert_eq!(shown(&pins, &keys), [2, 0]);
        assert!(shown(&[], &keys).is_empty());
        assert!(shown(&pins, &[]).is_empty());
    }

    #[test]
    fn a_missing_pin_can_still_be_named() {
        assert_eq!(describe(r"exe:c:\apps\sync.exe#7"), "sync");
        assert_eq!(describe("tip:sync#3"), "sync");
        assert_eq!(describe("guid:000000000000000000000000000000ab"), "");
    }
}
