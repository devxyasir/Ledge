//! The agent's API key, kept in the Windows credential store under the user's own
//! account. It is never written to the settings file and never logged.
use windows::core::*;
use windows::Win32::Security::Credentials::*;

const TARGET: &str = "Ledge/Agent";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Save the key, replacing any earlier one. An empty key removes it.
pub fn save_key(key: &str) -> Result<()> {
    if key.trim().is_empty() {
        return delete_key();
    }
    unsafe {
        let mut target = wide(TARGET);
        let mut user = wide("api-key");
        let mut blob: Vec<u8> = key.trim().bytes().collect();
        let cred = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target.as_mut_ptr()),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: PWSTR(user.as_mut_ptr()),
            ..Default::default()
        };
        CredWriteW(&cred, 0)
    }
}

pub fn key() -> Option<String> {
    unsafe {
        let target = HSTRING::from(TARGET);
        let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
        CredReadW(&target, CRED_TYPE_GENERIC, None, &mut cred).ok()?;
        if cred.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts((*cred).CredentialBlob, (*cred).CredentialBlobSize as usize);
        let out = String::from_utf8_lossy(bytes).into_owned();
        CredFree(cred as *const _);
        (!out.is_empty()).then_some(out)
    }
}

pub fn has_key() -> bool {
    key().is_some()
}

pub fn delete_key() -> Result<()> {
    unsafe {
        let target = HSTRING::from(TARGET);
        match CredDeleteW(&target, CRED_TYPE_GENERIC, None) {
            Ok(()) => Ok(()),
            // Already gone is gone.
            Err(e) if e.code() == HRESULT(0x80070490u32 as i32) => Ok(()),
            Err(e) => Err(e),
        }
    }
}
