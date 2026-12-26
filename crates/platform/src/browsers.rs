//! Browser profiles on this PC: Chrome, Edge and Brave keep a "Local State"
//! file naming each profile. We read only the profile name and picture;
//! account fields are never touched. A window is matched to a profile by
//! the `--profile-directory` it was started with (read from its process,
//! every time, so a guest or second profile is never taken for the only
//! named one), then the folder its own app id names (the bare browser id
//! is the default profile, and only when a Default profile exists), then
//! being the only profile, then the profile its process's other windows
//! stand in (see `wins`). Otherwise we say nothing rather than guess,
//! and the card wears the browser's name. Every answer is written to
//! `profiles.log` in the data folder, one line per window per change,
//! so a missing chip can be diagnosed from that line alone.
use ledge_core::profiles::{bare_aumid, parse_local_state, profile_browser, profile_dir_from_aumid, profile_dir_from_cmdline, resolve, user_data_dir_from_cmdline, user_data_rel, Profile};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

/// A profile with its picture resolved to a full path, when the file exists.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowProfile {
    pub browser: String,
    pub dir: String,
    pub name: String,
    pub picture: Option<String>,
}

/// What looking a window's profile up found: the profile to show, the
/// folder the evidence named (even when no such profile is known), and
/// where the answer came from, for `profiles.log`.
#[derive(Clone, Debug, Default)]
pub struct Resolution {
    pub profile: Option<WindowProfile>,
    pub folder: Option<String>,
    pub source: &'static str,
}

fn user_data_dir(browser: &str, exe: &str) -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(local).join(user_data_rel(browser, exe)?))
}

/// All profiles in one user data folder, cached until its Local State
/// file changes. The folder is part of the key: a Beta build, or a
/// browser started with `--user-data-dir`, reads its own file.
fn profiles_in(browser: &str, dir: &Path) -> Vec<Profile> {
    static CACHE: Mutex<Option<HashMap<String, (Option<SystemTime>, Vec<Profile>)>>> = Mutex::new(None);
    let file = dir.join("Local State");
    let stamp = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
    if let Ok(mut cache) = CACHE.lock() {
        let cache = cache.get_or_insert_with(HashMap::new);
        let key = format!("{browser}\0{}", dir.display());
        if let Some((seen, ps)) = cache.get(&key) {
            if *seen == stamp && stamp.is_some() {
                return ps.clone();
            }
        }
        let ps = std::fs::read_to_string(&file).map(|json| parse_local_state(browser, &json)).unwrap_or_default();
        cache.insert(key, (stamp, ps.clone()));
        return ps;
    }
    vec![]
}

/// All profiles of the stable build of one browser.
pub fn profiles(browser: &str) -> Vec<Profile> {
    match user_data_dir(browser, "") {
        Some(dir) => profiles_in(browser, &dir),
        None => vec![],
    }
}

fn picture_path(dir: &Path, p: &Profile) -> Option<String> {
    let dir = dir.join(&p.dir);
    // The file the browser named, else the well-known saved-picture names.
    let mut names: Vec<String> = p.picture_file.clone().into_iter().collect();
    for known in ["Google Profile Picture.png", "Edge Profile Picture.png", "Brave Profile Picture.png"] {
        if !names.iter().any(|n| n == known) {
            names.push(known.into());
        }
    }
    names.into_iter().map(|n| dir.join(n)).find(|f| f.is_file()).map(|f| f.to_string_lossy().into_owned())
}

/// The browser's only profile, when it has exactly one: then an app
/// result can name it honestly. With several, nothing is guessed.
pub fn only_profile(browser: &str) -> Option<WindowProfile> {
    let dir = user_data_dir(browser, "")?;
    let all = profiles_in(browser, &dir);
    let [p] = all.as_slice() else { return None };
    Some(WindowProfile { browser: browser.into(), dir: p.dir.clone(), name: p.name.clone(), picture: picture_path(&dir, p) })
}

/// The profile a window belongs to, or nothing when it cannot be known
/// honestly. `window_aumid` is the app id the window itself carries;
/// `process_aumid` is its process's, which is only evidence when it
/// names a profile folder: the bare browser id from a process says
/// nothing about which profile this window is, so it is not taken for
/// the default profile.
pub fn window_profile(exe: &str, window_aumid: &str, process_aumid: &str, pid: u32) -> Resolution {
    let Some(browser) = profile_browser(exe) else {
        return Resolution { profile: None, folder: None, source: "not-browser" };
    };
    // The command line is always read, not only with several named
    // profiles: a guest window, a profile whose name is blank, or a
    // browser started with its own `--user-data-dir` must not be taken
    // for the one named profile in the usual folder.
    let cmdline = process_cmdline(pid);
    let hint = cmdline.as_deref().and_then(profile_dir_from_cmdline);
    let custom = cmdline.as_deref().and_then(user_data_dir_from_cmdline).map(PathBuf::from);
    let aumid = if !window_aumid.is_empty() {
        window_aumid
    } else if !bare_aumid(browser, process_aumid) {
        process_aumid
    } else {
        ""
    };
    let folder_hint = || hint.clone().or_else(|| profile_dir_from_aumid(browser, aumid));
    let Some(dir) = custom.or_else(|| user_data_dir(browser, exe)) else {
        // A build whose profile folder we do not know (an unknown
        // Beta/Canary-like path): the browser tag, never the stable
        // build's names.
        return Resolution { profile: None, folder: folder_hint(), source: "unknown-build" };
    };
    let all = profiles_in(browser, &dir);
    if all.is_empty() {
        return Resolution { profile: None, folder: folder_hint(), source: "no-profiles" };
    }
    let (found, folder, source) = resolve(browser, &all, hint.as_deref(), aumid);
    let profile = found.map(|p| WindowProfile { browser: browser.into(), dir: p.dir.clone(), name: p.name.clone(), picture: picture_path(&dir, p) });
    Resolution { profile, folder, source }
}

/// One line of `profiles.log`: the program, its app id, the profile
/// folder found and the name shown (`-` when the browser tag is shown
/// instead), and where the answer came from. No window title, no
/// account field, nothing read from Local State but the name shown.
/// Rotated to `profiles.log.old` past the cap, like `corner.log`.
pub fn log_resolution(exe: &str, aumid: &str, pid: u32, hwnd: isize, folder: Option<&str>, name: Option<&str>, source: &str) {
    const CAP: u64 = 64 * 1024;
    let clean = |v: &str| v.replace(['\r', '\n', '\t', '"'], " ");
    let line = format!("exe=\"{}\" aumid=\"{}\" pid={pid} hwnd={hwnd} folder=\"{}\" name=\"{}\" source={source}", clean(exe), clean(aumid), clean(folder.unwrap_or("-")), clean(name.unwrap_or("-")),);
    let dir = crate::util::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("profiles.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > CAP) {
        let _ = std::fs::rename(&path, dir.join("profiles.log.old"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{} {line}", crate::util::local_now());
    }
}

/// A process's command line, read from its own memory (PEB). Same user,
/// query access only; nothing is changed. 64-bit only, like Ledge itself.
fn process_cmdline(pid: u32) -> Option<String> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ};

    #[repr(C)]
    struct BasicInfo {
        _reserved1: usize,
        peb: usize,
        _reserved2: [usize; 2],
        _pid: usize,
        _reserved3: usize,
    }
    #[link(name = "ntdll")]
    extern "system" {
        fn NtQueryInformationProcess(process: HANDLE, class: i32, info: *mut BasicInfo, len: u32, returned: *mut u32) -> i32;
    }
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid).ok()?;
        let read = |addr: usize, buf: &mut [u8]| -> Option<()> {
            let mut got = 0usize;
            ReadProcessMemory(process, addr as *const _, buf.as_mut_ptr() as *mut _, buf.len(), Some(&mut got)).ok().filter(|_| got == buf.len())
        };
        let word = |addr: usize| -> Option<usize> {
            let mut b = [0u8; 8];
            read(addr, &mut b)?;
            Some(usize::from_ne_bytes(b))
        };
        let out = (|| {
            let mut info = BasicInfo { _reserved1: 0, peb: 0, _reserved2: [0; 2], _pid: 0, _reserved3: 0 };
            // ProcessBasicInformation = 0.
            if NtQueryInformationProcess(process, 0, &mut info, std::mem::size_of::<BasicInfo>() as u32, std::ptr::null_mut()) != 0 || info.peb == 0 {
                return None;
            }
            // PEB.ProcessParameters at +0x20; RTL_USER_PROCESS_PARAMETERS.CommandLine
            // (a UNICODE_STRING: length u16, capacity u16, pad, buffer) at +0x70.
            let params = word(info.peb + 0x20)?;
            let mut head = [0u8; 16];
            read(params + 0x70, &mut head)?;
            let len = u16::from_ne_bytes([head[0], head[1]]) as usize;
            let buffer = usize::from_ne_bytes(head[8..16].try_into().ok()?);
            if len == 0 || len > 32_768 || buffer == 0 {
                return None;
            }
            let mut raw = vec![0u8; len];
            read(buffer, &mut raw)?;
            let units: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_ne_bytes([c[0], c[1]])).collect();
            Some(String::from_utf16_lossy(&units))
        })();
        let _ = CloseHandle(process);
        out
    }
}
