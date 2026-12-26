//! Fetching documents, and new versions of the program. Also the one place the agent
//! talks to a model endpoint the user chose.
use std::ffi::c_void;
use windows::core::*;
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Networking::WinHttp::*;

struct Handle(*mut c_void);
impl Handle {
    fn new(p: *mut c_void) -> Result<Handle> {
        if p.is_null() {
            Err(Error::from_thread())
        } else {
            Ok(Handle(p))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

const LIMIT: usize = 8 << 20;

pub fn get(url: &str) -> Result<String> {
    fetch(url, LIMIT, |_| {}).map(|b| String::from_utf8_lossy(&b).into_owned())
}
/// GET from a program on this very computer (9Router's model list). Plain
/// http is accepted only for loopback, exactly as for model posts. `key`,
/// when given, goes in the Authorization header and nowhere else; it is
/// never logged.
pub fn get_loopback(url: &str, key: Option<&str>) -> Result<String> {
    let headers = key.filter(|k| !k.is_empty()).map(|k| format!("Authorization: Bearer {k}\r\n"));
    let out = request(&Request { url, verb: "GET", headers: headers.as_deref(), body: &[], limit: LIMIT, loopback_http: true, receive_ms: 10_000 }, &mut |_| {})?;
    Ok(String::from_utf8_lossy(&out).into_owned())
}
/// Did a program on this PC answer at all, whatever it said? Any HTTP
/// status counts: a dashboard redirect or a login page is still a live
/// server. A refused or timed-out connection does not.
pub fn loopback_answered(url: &str) -> bool {
    match get_loopback(url, None) {
        Ok(_) => true,
        // `request` reports a non-200 status as 0x8019_0000 | code.
        Err(e) => (e.code().0 as u32) & 0xffff_0000 == 0x8019_0000,
    }
}
/// The server has answered that there is no such thing.
pub fn missing(e: &Error) -> bool {
    e.code() == status(404)
}
fn status(code: u32) -> HRESULT {
    HRESULT(0x8019_0000u32 as i32 | code as i32)
}

/// Post JSON to the user's model endpoint. `key` goes in the Authorization header and
/// nowhere else; it is never logged. Plain http is accepted only on this computer,
/// for a local model or router.
pub fn post_json(url: &str, key: Option<&str>, body: &str) -> Result<String> {
    post(url, key, "application/json", body.as_bytes())
}
/// Post a multipart form, for speech transcription.
pub fn post_form(url: &str, key: Option<&str>, content_type: &str, body: &[u8]) -> Result<String> {
    post(url, key, content_type, body)
}
fn post(url: &str, key: Option<&str>, content_type: &str, body: &[u8]) -> Result<String> {
    let mut headers = format!("Content-Type: {content_type}\r\n");
    if let Some(k) = key.filter(|k| !k.is_empty()) {
        headers.push_str(&format!("Authorization: Bearer {k}\r\n"));
    }
    let out = request(&Request { url, verb: "POST", headers: Some(&headers), body, limit: LIMIT, loopback_http: true, receive_ms: 90_000 }, &mut |_| {})?;
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// Not more than about `limit` bytes. `so_far` hears how many there are.
pub fn fetch(url: &str, limit: usize, mut so_far: impl FnMut(usize)) -> Result<Vec<u8>> {
    request(&Request { url, verb: "GET", headers: None, body: &[], limit, loopback_http: false, receive_ms: 10_000 }, &mut so_far)
}

struct Request<'a> {
    url: &'a str,
    verb: &'a str,
    headers: Option<&'a str>,
    body: &'a [u8],
    limit: usize,
    loopback_http: bool,
    receive_ms: i32,
}
fn request(req: &Request, so_far: &mut dyn FnMut(usize)) -> Result<Vec<u8>> {
    let Request { url, verb, headers, body, limit, loopback_http, receive_ms } = *req;
    unsafe {
        let wide: Vec<u16> = url.encode_utf16().collect();
        let mut u = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, dwHostNameLength: u32::MAX, dwUrlPathLength: u32::MAX, ..Default::default() };
        WinHttpCrackUrl(&wide, 0, &mut u)?;
        let host = HSTRING::from_wide(std::slice::from_raw_parts(u.lpszHostName.0, u.dwHostNameLength as usize));
        // Nothing the shell fetches has a reason to travel unencrypted. A model on this
        // very computer is the one exception, and only when the caller allows it.
        let local = matches!(host.to_string_lossy().as_str(), "127.0.0.1" | "localhost" | "::1");
        let secure = match u.nScheme {
            WINHTTP_INTERNET_SCHEME_HTTPS => true,
            WINHTTP_INTERNET_SCHEME_HTTP if loopback_http && local => false,
            _ => return Err(E_INVALIDARG.into()),
        };
        let path = HSTRING::from_wide(std::slice::from_raw_parts(u.lpszUrlPath.0, wide.as_ptr_range().end.offset_from(u.lpszUrlPath.0) as usize));
        let agent = HSTRING::from(concat!("Ledge/", env!("CARGO_PKG_VERSION")));
        let s = Handle::new(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(s.0, 5000, 5000, 5000, receive_ms)?;
        // No compression: with it, reading fails on some machines, and the documents are small.
        let c = Handle::new(WinHttpConnect(s.0, &host, u.nPort, 0))?;
        let verb = HSTRING::from(verb);
        let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let r = Handle::new(WinHttpOpenRequest(c.0, &verb, &path, None, None, std::ptr::null(), flags))?;
        let head: Option<Vec<u16>> = headers.map(|h| h.encode_utf16().collect());
        WinHttpSendRequest(r.0, head.as_deref(), if body.is_empty() { None } else { Some(body.as_ptr() as *const c_void) }, body.len() as u32, body.len() as u32, 0)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut())?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut code as *mut _ as _), &mut n, std::ptr::null_mut())?;
        let mut out = vec![];
        let mut b = [0u8; 16384];
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, b.as_mut_ptr() as _, b.len() as u32, &mut n)?;
            if n == 0 || out.len() > limit {
                break;
            }
            out.extend_from_slice(&b[..n as usize]);
            so_far(out.len());
        }
        if code != 200 {
            // The body usually says why, in JSON the caller can read. Cap it: an error
            // page is not a document.
            let why = String::from_utf8_lossy(&out[..out.len().min(4096)]).into_owned();
            return Err(Error::new(status(code), if why.trim().is_empty() { format!("HTTP {code}") } else { why }));
        }
        Ok(out)
    }
}

/// Why a file download did not finish. Cancel is its own answer, so the
/// caller can say "cancelled" instead of dressing it up as a failure.
pub enum DownloadError {
    Cancelled,
    Failed(String),
}

/// Download one https file straight to `dest`, reporting bytes so far and
/// the total when the server states one. The caller passes a `.part`
/// path and renames it into place only after size and checksum checks,
/// so a half download is never mistaken for the real file. Stops when
/// `cancel` is set, when nothing arrives for 30 seconds, or when the
/// whole download passes `limit`. The partial file is left for the
/// caller to remove.
pub fn download_to_file(
    url: &str,
    dest: &std::path::Path,
    cancel: &std::sync::atomic::AtomicBool,
    limit: std::time::Duration,
    mut progress: impl FnMut(u64, Option<u64>),
) -> std::result::Result<u64, DownloadError> {
    use std::io::Write;
    use std::sync::atomic::Ordering::SeqCst;
    let failed = |why: String| DownloadError::Failed(why);
    unsafe {
        let wide: Vec<u16> = url.encode_utf16().collect();
        let mut u = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, dwHostNameLength: u32::MAX, dwUrlPathLength: u32::MAX, ..Default::default() };
        WinHttpCrackUrl(&wide, 0, &mut u).map_err(|e| failed(format!("That download address could not be read ({e}).")))?;
        if u.nScheme != WINHTTP_INTERNET_SCHEME_HTTPS {
            return Err(failed("Downloads only travel over https.".into()));
        }
        let host = HSTRING::from_wide(std::slice::from_raw_parts(u.lpszHostName.0, u.dwHostNameLength as usize));
        let path = HSTRING::from_wide(std::slice::from_raw_parts(u.lpszUrlPath.0, wide.as_ptr_range().end.offset_from(u.lpszUrlPath.0) as usize));
        let agent = HSTRING::from(concat!("Ledge/", env!("CARGO_PKG_VERSION")));
        let s = Handle::new(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0)).map_err(|e| failed(format!("The download could not start ({e}).")))?;
        // 30 seconds with nothing arriving means the connection is dead.
        let _ = WinHttpSetTimeouts(s.0, 10_000, 10_000, 10_000, 30_000);
        let c = Handle::new(WinHttpConnect(s.0, &host, u.nPort, 0)).map_err(|e| failed(format!("The download server could not be reached ({e}). Check the connection and retry.")))?;
        let verb = HSTRING::from("GET");
        let r = Handle::new(WinHttpOpenRequest(c.0, &verb, &path, None, None, std::ptr::null(), WINHTTP_FLAG_SECURE)).map_err(|e| failed(format!("The download could not start ({e}).")))?;
        WinHttpSendRequest(r.0, None, None, 0, 0, 0).map_err(|e| failed(format!("The download could not start ({e}). Check the connection and retry.")))?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).map_err(|e| failed(format!("The download server did not answer ({e}). Check the connection and retry.")))?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut code as *mut _ as _), &mut n, std::ptr::null_mut())
            .map_err(|e| failed(format!("The download server did not answer ({e}).")))?;
        if code != 200 {
            return Err(failed(format!("The download server answered HTTP {code}. Check the connection and retry.")));
        }
        // Total size, when the server states one. Redirects are followed
        // by WinHttp itself, so this is the final file's length.
        let mut total = None;
        let mut head = [0u16; 64];
        let mut head_len = (head.len() * 2) as u32;
        if WinHttpQueryHeaders(r.0, WINHTTP_QUERY_CONTENT_LENGTH, None, Some(head.as_mut_ptr() as _), &mut head_len, std::ptr::null_mut()).is_ok() {
            let text = String::from_utf16_lossy(&head[..head.iter().position(|c| *c == 0).unwrap_or(head.len())]);
            total = text.trim().parse::<u64>().ok();
        }
        let mut file = std::fs::File::create(dest).map_err(|e| failed(format!("{} could not be written ({e}). Check free disk space and retry.", dest.display())))?;
        let started = std::time::Instant::now();
        let mut done = 0u64;
        let mut b = [0u8; 64 * 1024];
        loop {
            if cancel.load(SeqCst) {
                return Err(DownloadError::Cancelled);
            }
            if started.elapsed() > limit {
                return Err(failed(format!("The download took longer than {} minutes and was stopped. Check the connection and retry.", limit.as_secs() / 60)));
            }
            let mut n = 0;
            WinHttpReadData(r.0, b.as_mut_ptr() as _, b.len() as u32, &mut n).map_err(|e| failed(format!("The download stopped part way ({e}). Check the connection and retry.")))?;
            if n == 0 {
                break;
            }
            file.write_all(&b[..n as usize]).map_err(|e| failed(format!("{} could not be written ({e}). Check free disk space and retry.", dest.display())))?;
            done += u64::from(n);
            progress(done, total);
        }
        file.sync_all().map_err(|e| failed(format!("{} could not be written ({e}). Check free disk space and retry.", dest.display())))?;
        progress(done, total.or(Some(done)));
        Ok(done)
    }
}
