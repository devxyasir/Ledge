//! New versions: what GitHub says about the newest one, and what is remembered from one run to the next.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fmt;

/// Where releases come from.
pub const REPO: &str = "devxyasir/Ledge";
/// The file of a release that is the program.
pub const FILE: &str = "ledge.exe";
/// The minisign signature of that file, next to it in the same release.
pub const SIG_FILE: &str = "ledge.exe.minisig";
/// The public key releases are signed with: the base64 second line of the
/// minisign public key file (see docs/SIGNING.md). Empty means signing is
/// not switched on yet, and the updater checks only the SHA-256 sum GitHub
/// keeps. Once a key is pasted here, every update must carry a valid
/// signature from that key or it is refused and the old version stays.
pub const MINISIGN_PUBLIC_KEY: &str = "";
/// Nothing this program has a reason to be bigger than.
pub const LARGEST: u64 = 64 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);
impl Version {
    /// `0.2.0`, also with a `v` in front. A beta has more after that and is not for everybody, so it is none.
    pub fn parse(s: &str) -> Option<Version> {
        let mut n = s.trim().trim_start_matches('v').split('.').map(|p| p.parse::<u32>().ok().filter(|_| p.bytes().all(|b| b.is_ascii_digit())));
        let v = Version(n.next()??, n.next()??, n.next()??);
        n.next().is_none().then_some(v)
    }
    /// The one that is running.
    pub fn own() -> Version {
        Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or_default()
    }
}
impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    Head(String),
    Item(String),
    Text(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: Version,
    pub notes: Vec<Note>,
    /// Where the program can be fetched, and the same for somebody who has signed in.
    pub url: String,
    pub api: String,
    pub size: u64,
    /// SHA-256 in small hexadecimal letters.
    pub sum: String,
    pub page: String,
    /// Where the signature can be fetched; empty when the release has none.
    pub sig_url: String,
    pub sig_api: String,
}

/// What the last look for a new version came to. One check at a time, asked
/// for with the button or by the clock; Settings shows this, so a check that
/// failed says so there instead of looking like "up to date".
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Check {
    #[default]
    NotChecked,
    Checking,
    UpToDate,
    Found(Version),
    Failed(String),
}

/// The check state Settings reads: the outcome above, when the last check
/// finished (local seconds, failed ones included), and whether the check in
/// flight is one the user asked for. That last bit matters when it finishes:
/// a failed check the user asked for is shown, and a version found by a check
/// the user asked for is not also announced in the pill.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheckState {
    pub check: Check,
    pub checked_at: Option<i64>,
    pub asked: bool,
}

/// What Settings says about updates, once the install side is folded in.
#[derive(Clone, Debug, PartialEq)]
pub enum UpdateStatus {
    NotChecked,
    Checking,
    UpToDate,
    Found(Version),
    /// The last check failed; the words say why.
    CheckFailed(String),
    /// Installing the version on offer failed; it can be tried again.
    InstallFailed(String),
    Installing,
}

impl CheckState {
    pub fn checking(&self) -> bool {
        self.check == Check::Checking
    }
    /// Start a check. False when one is already running: no second request
    /// goes out, but a user asking joins the one in flight, so its answer
    /// is treated as asked for.
    pub fn begin(&mut self, asked: bool) -> bool {
        if self.checking() {
            self.asked |= asked;
            return false;
        }
        self.check = Check::Checking;
        self.asked = asked;
        true
    }
    /// A check finished, one way or the other, at local time `at`. Gives
    /// back whether the user asked for it, or nothing when no check was
    /// running and this answer is a stray to ignore.
    pub fn finish(&mut self, check: Check, at: i64) -> Option<bool> {
        if !self.checking() || matches!(check, Check::Checking | Check::NotChecked) {
            return None;
        }
        self.check = check;
        self.checked_at = Some(at);
        Some(std::mem::take(&mut self.asked))
    }
    /// Whether "Install update" may run: a newer version is known, no
    /// install is already running, and no check is in flight whose answer
    /// would land in the middle of installing.
    pub fn can_install(&self, newer: bool, installing: bool) -> bool {
        newer && !installing && !self.checking()
    }
    /// The one status line, in the order it matters: installing, then
    /// checking, then a failed install of the version still on offer, then
    /// a failed check, then the version found, then up to date. A failed
    /// check does not hide a version already found: it stays installable,
    /// the status just says the last check failed.
    pub fn status(&self, newer: Option<Version>, installing: bool, install_failed: Option<&str>) -> UpdateStatus {
        if installing {
            UpdateStatus::Installing
        } else if self.checking() {
            UpdateStatus::Checking
        } else if let (Some(e), Some(_)) = (install_failed, newer) {
            UpdateStatus::InstallFailed(e.to_string())
        } else if let Check::Failed(e) = &self.check {
            UpdateStatus::CheckFailed(e.clone())
        } else if let Some(v) = newer {
            UpdateStatus::Found(v)
        } else if matches!(self.check, Check::UpToDate | Check::Found(_)) {
            UpdateStatus::UpToDate
        } else {
            UpdateStatus::NotChecked
        }
    }
}

/// The answer of `/repos/…/releases/latest`. A release that lacks anything needed to check the file is none.
pub fn read(json: &str) -> Option<Release> {
    let v: Value = serde_json::from_str(json).ok()?;
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    if ["draft", "prerelease"].iter().any(|k| v.get(k).and_then(Value::as_bool).unwrap_or(false)) {
        return None;
    }
    let assets = v.get("assets")?.as_array()?;
    let file = assets.iter().find(|a| text(a, "name") == FILE)?;
    let sig = assets.iter().find(|a| text(a, "name") == SIG_FILE);
    let digest = text(file, "digest").to_lowercase();
    let r = Release {
        version: Version::parse(&text(&v, "tag_name"))?,
        notes: notes(&text(&v, "body")),
        url: text(file, "browser_download_url"),
        api: text(file, "url"),
        size: file.get("size")?.as_u64()?,
        sum: digest.strip_prefix("sha256:")?.into(),
        page: text(&v, "html_url"),
        sig_url: sig.map_or_else(String::new, |a| text(a, "browser_download_url")),
        sig_api: sig.map_or_else(String::new, |a| text(a, "url")),
    };
    let ours = r.url.starts_with(&format!("https://github.com/{REPO}/releases/download/"))
        && r.api.starts_with(&format!("https://api.github.com/repos/{REPO}/releases/assets/"))
        && r.page.starts_with(&format!("https://github.com/{REPO}/releases/"))
        && (r.sig_url.is_empty() || r.sig_url.starts_with(&format!("https://github.com/{REPO}/releases/download/")))
        && (r.sig_api.is_empty() || r.sig_api.starts_with(&format!("https://api.github.com/repos/{REPO}/releases/assets/")));
    let whole = r.sum.len() == 64 && r.sum.bytes().all(|b| b.is_ascii_hexdigit()) && (1..=LARGEST).contains(&r.size);
    (ours && whole).then_some(r)
}

/// The Markdown of a release as plain lines.
fn notes(md: &str) -> Vec<Note> {
    let mut v: Vec<Note> = vec![];
    // Whether the next line still belongs to the last one.
    let mut on = false;
    for l in md.lines().map(str::trim) {
        if l.is_empty() || l.starts_with("<!--") {
            on = false;
        } else if l.starts_with('#') {
            v.push(Note::Head(plain(l.trim_start_matches('#'))));
            on = false;
        } else if let Some(t) = l.strip_prefix("- ").or(l.strip_prefix("* ")) {
            v.push(Note::Item(plain(t)));
            on = true;
        } else if let (true, Some(Note::Item(t) | Note::Text(t))) = (on, v.last_mut()) {
            *t = format!("{t} {}", plain(l));
        } else {
            v.push(Note::Text(plain(l)));
            on = true;
        }
    }
    v.retain(|n| !matches!(n, Note::Head(t) | Note::Item(t) | Note::Text(t) if t.is_empty()));
    v.truncate(60);
    v
}
/// Without the signs that make words bold, and with links reduced to their words.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find('[') {
        let Some((b, c)) = rest[a..].find("](").and_then(|b| Some((a + b, a + b + rest[a + b..].find(')')?))) else { break };
        out += &rest[..a];
        out += &rest[a + 1..b];
        rest = &rest[c + 1..];
    }
    out += rest;
    out.replace("**", "").replace('`', "").trim().chars().take(400).collect()
}

/// Whether signed releases are required yet.
pub fn signing_on() -> bool {
    !MINISIGN_PUBLIC_KEY.trim().is_empty()
}

/// The signature gate for a downloaded program. With no key embedded this
/// passes, as before. With a key, a missing or wrong signature fails and
/// the caller keeps the old version.
pub fn check_signature(bytes: &[u8], signature: Option<&str>) -> bool {
    !signing_on() || signature.is_some_and(|sig| verify_minisign(MINISIGN_PUBLIC_KEY, bytes, sig))
}

/// Verify a minisign signature file against a public key and the file bytes.
/// `public_key` is the base64 second line of a minisign public key file, or
/// that whole file. Both signature kinds are accepted: `ED` (the signature
/// is over the BLAKE2b-512 sum of the file, what minisign makes by default)
/// and legacy `Ed` (over the file itself). The global signature over the
/// signature and the trusted comment is checked too, and the key id in the
/// signature must be the key id of the public key.
pub fn verify_minisign(public_key: &str, bytes: &[u8], signature: &str) -> bool {
    use blake2::{Blake2b512, Digest};
    use ed25519_dalek::{Signature, Verifier, VerifyingKey};

    // The key: "Ed" || key id || 32 public bytes.
    let Some(key_line) = public_key.lines().rev().map(str::trim).find(|l| !l.is_empty() && !l.starts_with("untrusted comment:")) else { return false };
    let Some(key) = base64(key_line) else { return false };
    if key.len() != 42 || &key[..2] != b"Ed" {
        return false;
    }
    let (key_id, key_bytes) = key[2..].split_at(8);
    let Ok(key_bytes) = key_bytes.try_into() else { return false };
    let Ok(key) = VerifyingKey::from_bytes(&key_bytes) else { return false };

    // The signature file: comment, signature, trusted comment, global signature.
    let mut lines = signature.lines();
    let Some(untrusted) = lines.next() else { return false };
    if !untrusted.starts_with("untrusted comment:") {
        return false;
    }
    let Some(body) = lines.next().and_then(|l| base64(l.trim())) else { return false };
    if body.len() != 74 || &body[2..10] != key_id {
        return false;
    }
    let Some(trusted) = lines.next().and_then(|l| l.strip_prefix("trusted comment: ")) else { return false };
    let Some(global) = lines.next().and_then(|l| base64(l.trim())) else { return false };
    if global.len() != 64 || lines.any(|l| !l.trim().is_empty()) {
        return false;
    }

    let Ok(sig_bytes) = body[10..].try_into() else { return false };
    let sig = Signature::from_bytes(&sig_bytes);
    let signed: Vec<u8> = match &body[..2] {
        b"ED" => Blake2b512::digest(bytes).to_vec(),
        b"Ed" => bytes.to_vec(),
        _ => return false,
    };
    if key.verify(&signed, &sig).is_err() {
        return false;
    }
    // The trusted comment is signed together with the signature itself.
    let mut covered = body[10..].to_vec();
    covered.extend_from_slice(trusted.as_bytes());
    let Ok(global_bytes) = global.as_slice().try_into() else { return false };
    key.verify(&covered, &Signature::from_bytes(&global_bytes)).is_ok()
}

/// Plain base64, as minisign writes it. Anything else is refused.
fn base64(text: &str) -> Option<Vec<u8>> {
    fn value(b: u8) -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let bytes = text.as_bytes();
    if bytes.is_empty() || bytes.len() % 4 != 0 {
        return None;
    }
    let pad = bytes.iter().rev().take_while(|&&b| b == b'=').count();
    if pad > 2 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, &b) in chunk.iter().enumerate() {
            n |= if b == b'=' { 0 } else { value(b)? } << (18 - 6 * i);
        }
        out.extend_from_slice(&n.to_be_bytes()[1..]);
    }
    out.truncate(out.len() - pad);
    Some(out)
}

/// Kept in `update.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    /// The version that ran last.
    pub ran: String,
    /// The newest one the user was told about.
    pub told: String,
    /// One that did not start and was taken back.
    pub failed: String,
}
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Updated,
    Failed(String),
}
impl Memory {
    /// Called once at every start: is there something to say about the version now running?
    pub fn begin(&mut self, own: Version) -> Option<News> {
        let was = Version::parse(&std::mem::replace(&mut self.ran, own.to_string()));
        match std::mem::take(&mut self.failed) {
            f if !f.is_empty() => Some(News::Failed(f)),
            _ => was.filter(|w| *w < own).map(|_| News::Updated),
        }
    }
    /// Whether this version is still news. It is only once.
    pub fn tell(&mut self, v: Version) -> bool {
        let new = Version::parse(&self.told).is_none_or(|t| t < v);
        if new {
            self.told = v.to_string();
        }
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(change: impl Fn(&mut Value)) -> Option<Release> {
        let mut v = serde_json::json!({
            "tag_name": "v0.3.0", "draft": false, "prerelease": false, "html_url": "https://github.com/devxyasir/Ledge/releases/tag/v0.3.0",
            "body": "## New\r\n\r\n- **Updates** from the [program](https://x.y/z) itself,\r\n  with `notes`\r\n* Second\r\n\r\nThanks!\r\n",
            "assets": [{
                "name": "ledge.exe", "size": 3000000, "digest": "sha256:BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD",
                "url": "https://api.github.com/repos/devxyasir/Ledge/releases/assets/1",
                "browser_download_url": "https://github.com/devxyasir/Ledge/releases/download/v0.3.0/ledge.exe",
            }],
        });
        change(&mut v);
        read(&v.to_string())
    }

    #[test]
    fn versions() {
        let v = |s| Version::parse(s);
        assert_eq!(v("v0.2.10"), Some(Version(0, 2, 10)));
        assert!(v("0.2.10") > v("0.2.9") && v("1.0.0") > v("0.99.99"));
        for bad in ["", "v", "1.2", "1.2.3.4", "0.3.0-beta", "1.+2.3", "1.2.99999999999"] {
            assert_eq!(v(bad), None, "{bad}");
        }
        assert_eq!(Version::own().to_string(), env!("CARGO_PKG_VERSION"));
    }
    #[test]
    fn a_release() {
        let r = answer(|_| {}).unwrap();
        assert_eq!((r.version, r.size), (Version(0, 3, 0), 3_000_000));
        assert!(r.sum.starts_with("ba7816bf"));
        assert_eq!(r.notes, [Note::Head("New".into()), Note::Item("Updates from the program itself, with notes".into()), Note::Item("Second".into()), Note::Text("Thanks!".into())]);
    }
    /// Whatever cannot be checked, or comes from somewhere else, is not offered.
    #[test]
    fn not_a_release() {
        assert_eq!(answer(|v| v["prerelease"] = true.into()), None);
        assert_eq!(answer(|v| v["assets"][0]["name"] = "ledge-arm64.exe".into()), None);
        assert_eq!(answer(|v| v["assets"][0]["digest"] = Value::Null), None);
        assert_eq!(answer(|v| v["assets"][0]["digest"] = "sha256:12".into()), None);
        assert_eq!(answer(|v| v["assets"][0]["size"] = (1u64 << 40).into()), None);
        // Another repository, including the original upstream one, is not ours.
        assert_eq!(answer(|v| v["assets"][0]["browser_download_url"] = "https://github.com/someone/else/releases/download/v0.3.0/ledge.exe".into()), None);
        assert_eq!(answer(|v| v["assets"][0]["browser_download_url"] = "https://github.com/devxyasir/Ledge-fork/releases/download/v0.3.0/ledge.exe".into()), None);
        assert_eq!(answer(|v| v["assets"][0]["browser_download_url"] = "http://github.com/devxyasir/Ledge/releases/download/v0.3.0/ledge.exe".into()), None);
        // The old asset name is not accepted either; ledge.exe never changes.
        assert_eq!(answer(|v| v["assets"][0]["name"] = concat!("smo", "oth.exe").into()), None);
        assert_eq!(read(r#"{"message": "Not Found"}"#), None);
    }

    // A test-only key pair, made for these tests. It signs nothing real.
    const TEST_KEY: &str = "RWRMRURHRQAAAepKbGPinFIKvvVQexMuxfmVR3auvr57kkIe6mkURtIs";
    const TEST_MSG: &[u8] = b"Ledge test program bytes";
    const TEST_SIG_ED: &str = "untrusted comment: signature from minisign secret key\nRURMRURHRQAAAdZICQlVNqxc7aKs6TdLKfmGfgs8fr3AJvdaRz0ngQnNDraVpxauJHiLPmYWKcAOCuSbUa2j0DdafVr7eTdrRAE=\ntrusted comment: timestamp:1767225600\tfile:ledge.exe\nx7nSsWRaaBJVITR0k0/ExwpU+KPJWwqidWk+e8rqgOP78n9mwzG2v7fhjXnSwpNVSsBGZZNItMak//uzrK3kBQ==\n";
    const TEST_SIG_LEGACY: &str = "untrusted comment: signature from minisign secret key\nRWRMRURHRQAAAcCjou/sQTIv6OIjJClIxTW7sQlYcKUbije8zWmDeogctTWlb/DK8FjiWeBCy5olpb0l61dOMNaq5QFFjhMuSgo=\ntrusted comment: timestamp:1767225600\tfile:ledge.exe\njCsYeSEpLH+rcV3moXYQ6ubwPoD7Sl6lmwxnpdUZUiVnpiG7zjujgWg8/95gunkANGQBdNrcdlfRk8iCqmImCA==\n";

    #[test]
    fn signed_releases_verify() {
        // Prehashed (what minisign makes by default) and legacy both pass.
        assert!(verify_minisign(TEST_KEY, TEST_MSG, TEST_SIG_ED));
        assert!(verify_minisign(TEST_KEY, TEST_MSG, TEST_SIG_LEGACY));
        // The whole public key file is accepted too.
        let file = format!("untrusted comment: minisign public key LEDGE\n{TEST_KEY}\n");
        assert!(verify_minisign(&file, TEST_MSG, TEST_SIG_ED));
    }
    #[test]
    fn wrong_signatures_are_refused() {
        // Changed program bytes.
        assert!(!verify_minisign(TEST_KEY, b"other bytes", TEST_SIG_ED));
        // A different key with the same key id.
        let other = "RWRMRURHRQAAAf0XJDhaoMdbZPt4zWAvodmR/ev3axPFjtcC6sg16fYY";
        assert!(!verify_minisign(other, TEST_MSG, TEST_SIG_ED));
        // Tampered trusted comment: the global signature no longer covers it.
        let tampered = TEST_SIG_ED.replace("file:ledge.exe", "file:other.exe");
        assert!(!verify_minisign(TEST_KEY, TEST_MSG, &tampered));
        // Missing pieces and nonsense.
        for bad in ["", "untrusted comment: x\n", "hello", &TEST_SIG_ED.replace("RURM", "!!!!")] {
            assert!(!verify_minisign(TEST_KEY, TEST_MSG, bad), "{bad:?}");
        }
        assert!(!verify_minisign("not a key", TEST_MSG, TEST_SIG_ED));
        assert!(!verify_minisign("", TEST_MSG, TEST_SIG_ED));
    }
    #[test]
    fn the_gate_follows_the_embedded_key() {
        // Signing is off until a real public key is pasted in: no signature
        // is asked for, and the SHA-256 check is the one that runs.
        assert!(!signing_on());
        assert!(check_signature(TEST_MSG, None));
    }
    #[test]
    fn a_signature_asset_is_read() {
        let r = answer(|v| {
            v["assets"].as_array_mut().unwrap().push(serde_json::json!({
                "name": "ledge.exe.minisig", "size": 300,
                "url": "https://api.github.com/repos/devxyasir/Ledge/releases/assets/2",
                "browser_download_url": "https://github.com/devxyasir/Ledge/releases/download/v0.3.0/ledge.exe.minisig",
            }));
        })
        .unwrap();
        assert!(r.sig_url.ends_with("ledge.exe.minisig") && r.sig_api.ends_with("/2"));
        // Without one, the fields are empty; the updater refuses it once
        // signing is on, with a message, instead of hiding the release.
        let r = answer(|_| {}).unwrap();
        assert!(r.sig_url.is_empty() && r.sig_api.is_empty());
        // A signature pointing at another repository is not ours.
        assert_eq!(
            answer(|v| {
                v["assets"].as_array_mut().unwrap().push(serde_json::json!({
                    "name": "ledge.exe.minisig", "size": 300,
                    "url": "https://api.github.com/repos/someone/else/releases/assets/2",
                    "browser_download_url": "https://github.com/someone/else/releases/download/v0.3.0/ledge.exe.minisig",
                }));
            }),
            None
        );
    }
    #[test]
    fn a_check_runs_once_and_remembers_when_it_finished() {
        let mut s = CheckState::default();
        assert_eq!(s.status(None, false, None), UpdateStatus::NotChecked);
        assert_eq!(s.checked_at, None);
        // The clock starts one; the button joins it instead of doubling it,
        // and the answer then counts as asked for.
        assert!(s.begin(false));
        assert!(s.checking());
        assert!(!s.begin(true));
        assert_eq!(s.status(None, false, None), UpdateStatus::Checking);
        assert_eq!(s.finish(Check::UpToDate, 100), Some(true));
        assert_eq!((s.check.clone(), s.checked_at, s.asked), (Check::UpToDate, Some(100), false));
        assert_eq!(s.status(None, false, None), UpdateStatus::UpToDate);
        // A stray answer with nothing running changes nothing.
        assert_eq!(s.finish(Check::Found(Version(9, 9, 9)), 200), None);
        assert_eq!((s.check.clone(), s.checked_at), (Check::UpToDate, Some(100)));
        // A check that never really finished is not an outcome either.
        assert!(s.begin(true));
        assert_eq!(s.finish(Check::Checking, 300), None);
        assert!(s.checking());
        // Failure is recorded with its time, not dressed as up to date.
        assert_eq!(s.finish(Check::Failed("GitHub does not answer".into()), 400), Some(true));
        assert_eq!(s.checked_at, Some(400));
        assert_eq!(s.status(None, false, None), UpdateStatus::CheckFailed("GitHub does not answer".into()));
    }
    #[test]
    fn found_failed_and_installing_statuses() {
        let v = Version(0, 6, 0);
        let mut s = CheckState::default();
        assert!(s.begin(true));
        assert_eq!(s.finish(Check::Found(v), 100), Some(true));
        assert_eq!(s.status(Some(v), false, None), UpdateStatus::Found(v));
        assert!(s.can_install(true, false));
        // The next check fails: the status says so, the version found before
        // is still there to install, and the time is the failed check's.
        assert!(s.begin(false));
        assert!(!s.can_install(true, false), "not while a check is in flight");
        assert_eq!(s.finish(Check::Failed("no answer".into()), 200), Some(false));
        assert_eq!(s.status(Some(v), false, None), UpdateStatus::CheckFailed("no answer".into()));
        assert_eq!(s.checked_at, Some(200));
        assert!(s.can_install(true, false));
        // Installing outranks the failed check; a failed install of the
        // version on offer outranks it too, but only while it is on offer.
        assert_eq!(s.status(Some(v), true, None), UpdateStatus::Installing);
        assert!(!s.can_install(true, true));
        assert_eq!(s.status(Some(v), false, Some("not signed")), UpdateStatus::InstallFailed("not signed".into()));
        assert_eq!(s.status(None, false, Some("not signed")), UpdateStatus::CheckFailed("no answer".into()));
        // Nothing newer any more and the last word was a find: up to date.
        let mut s = CheckState::default();
        assert!(s.begin(false));
        assert_eq!(s.finish(Check::Found(v), 100), Some(false));
        assert_eq!(s.status(None, false, None), UpdateStatus::UpToDate);
        assert!(!s.can_install(false, false));
    }
    #[test]
    fn told_once() {
        let mut m = Memory::default();
        assert!(m.tell(Version(0, 3, 0)) && !m.tell(Version(0, 3, 0)) && !m.tell(Version(0, 2, 9)) && m.tell(Version(0, 3, 1)));
    }
    #[test]
    fn after_an_update() {
        let mut m = Memory::default();
        // The very first start is no update.
        assert_eq!(m.begin(Version(0, 2, 0)), None);
        assert_eq!(m.begin(Version(0, 3, 0)), Some(News::Updated));
        assert_eq!(m.begin(Version(0, 3, 0)), None);
        // Back to an old one by hand.
        assert_eq!(m.begin(Version(0, 2, 0)), None);
        m.failed = "0.3.1".into();
        assert_eq!(m.begin(Version(0, 2, 0)), Some(News::Failed("0.3.1".into())));
        assert_eq!(m.begin(Version(0, 2, 0)), None);
    }
}
