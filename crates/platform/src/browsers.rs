//! Browser profiles on this PC: Chrome, Edge and Brave keep a "Local State"
//! file naming each profile. We read only the profile name and picture;
//! account fields are never touched. A window is matched to a profile by
//! the `--profile-directory` it was started with, then its app id, then
//! being the only profile. Otherwise we say nothing rather than guess.
use ledge_core::profiles::{parse_local_state, pick, profile_browser, profile_dir_from_cmdline, Profile};
use std::collections::HashMap;
use std::path::PathBuf;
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

fn user_data_dir(browser: &str) -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    let rel = match browser {
        "Chrome" => r"Google\Chrome\User Data",
        "Edge" => r"Microsoft\Edge\User Data",
        "Brave" => r"BraveSoftware\Brave-Browser\User Data",
        _ => return None,
    };
    Some(PathBuf::from(local).join(rel))
}

/// All profiles of one browser, cached until its Local State file changes.
pub fn profiles(browser: &str) -> Vec<Profile> {
    static CACHE: Mutex<Option<HashMap<String, (Option<SystemTime>, Vec<Profile>)>>> = Mutex::new(None);
    let Some(dir) = user_data_dir(browser) else { return vec![] };
    let file = dir.join("Local State");
    let stamp = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
    if let Ok(mut cache) = CACHE.lock() {
        let cache = cache.get_or_insert_with(HashMap::new);
        if let Some((seen, ps)) = cache.get(browser) {
            if *seen == stamp && stamp.is_some() {
                return ps.clone();
            }
        }
        let ps = std::fs::read_to_string(&file).map(|json| parse_local_state(browser, &json)).unwrap_or_default();
        cache.insert(browser.to_string(), (stamp, ps.clone()));
        return ps;
    }
    vec![]
}

fn picture_path(browser: &str, p: &Profile) -> Option<String> {
    let dir = user_data_dir(browser)?.join(&p.dir);
    // The file the browser named, else the well-known saved-picture names.
    let mut names: Vec<String> = p.picture_file.clone().into_iter().collect();
    for known in ["Google Profile Picture.png", "Edge Profile Picture.png", "Brave Profile Picture.png"] {
        if !names.iter().any(|n| n == known) {
            names.push(known.into());
        }
    }
    names.into_iter().map(|n| dir.join(n)).find(|f| f.is_file()).map(|f| f.to_string_lossy().into_owned())
}

/// The profile a window belongs to, or nothing when it cannot be known
/// honestly. `exe`/`aumid`/`pid` are the window owner's.
pub fn window_profile(exe: &str, aumid: &str, pid: u32) -> Option<WindowProfile> {
    let browser = profile_browser(exe)?;
    let all = profiles(browser);
    if all.is_empty() {
        return None;
    }
    let hint = if all.len() > 1 { process_cmdline(pid).and_then(|c| profile_dir_from_cmdline(&c)) } else { None };
    let p = pick(&all, hint.as_deref(), aumid)?;
    Some(WindowProfile { browser: browser.into(), dir: p.dir.clone(), name: p.name.clone(), picture: picture_path(browser, p) })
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
