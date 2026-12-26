//! A trace of the show-desktop corner, for when a click does nothing.
//!
//! One line per press near the corner and per show-desktop action, in
//! `%LOCALAPPDATA%\Ledge\corner.log` (the data folder). Coordinates and
//! results only, nothing personal. The file is rotated to `corner.log.old`
//! once it passes the cap, so it never grows without bound. A click that
//! never reaches Ledge at all (the Windows taskbar window took it) leaves
//! no line, which is itself the answer.

use ledge_platform::util;
use std::io::Write;

/// Rotate past this size: a few hundred clicks of history.
const CAP: u64 = 64 * 1024;

pub fn trace(line: String) {
    let dir = util::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("corner.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > CAP) {
        let _ = std::fs::rename(&path, dir.join("corner.log.old"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{} {line}", util::local_now());
    }
}
