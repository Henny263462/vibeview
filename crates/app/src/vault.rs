use anyhow::{Result, ensure};
use std::ptr::null_mut;
use windows_sys::Win32::Security::Credentials::*;

fn name(home: &str) -> Vec<u16> {
    format!("VibeView {home}").encode_utf16().chain([0]).collect()
}

pub fn keep(home: &str, token: &str) -> Result<()> {
    let (mut target, mut user) = (name(home), "API\0".encode_utf16().collect::<Vec<_>>());
    let mut secret = token.as_bytes().to_vec();
    let entry = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: target.as_mut_ptr(),
        UserName: user.as_mut_ptr(),
        CredentialBlobSize: secret.len() as u32,
        CredentialBlob: secret.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..unsafe { std::mem::zeroed() }
    };
    ensure!(unsafe { CredWriteW(&entry, 0) } != 0, std::io::Error::last_os_error());
    Ok(())
}

pub fn token(home: &str) -> Option<String> {
    let mut entry = null_mut();
    if unsafe { CredReadW(name(home).as_ptr(), CRED_TYPE_GENERIC, 0, &mut entry) } == 0 {
        return None;
    }
    let secret = unsafe { std::slice::from_raw_parts((*entry).CredentialBlob, (*entry).CredentialBlobSize as usize) }.to_vec();
    unsafe { CredFree(entry.cast()) };
    String::from_utf8(secret).ok()
}

pub fn forget(home: &str) {
    unsafe { CredDeleteW(name(home).as_ptr(), CRED_TYPE_GENERIC, 0) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_token_and_forgets_it() {
        let home = format!("test {}", vibeview_core::fresh());
        assert_eq!(token(&home), None);
        keep(&home, "api_ä").unwrap();
        assert_eq!(token(&home).as_deref(), Some("api_ä"));
        forget(&home);
        assert_eq!(token(&home), None);
    }
}
