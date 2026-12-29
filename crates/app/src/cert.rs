use anyhow::{Result, ensure};
use std::ptr::{null, null_mut};
use vibeview_lang::t;
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::Security::Cryptography::*;

const KINDS: u32 = X509_ASN_ENCODING | PKCS_7_ASN_ENCODING;
const UNKNOWN: u32 = CERT_TRUST_IS_UNTRUSTED_ROOT | CERT_TRUST_IS_PARTIAL_CHAIN;
const YEARS: u16 = 10;

pub struct Cert(*const CERT_CONTEXT);

unsafe impl Send for Cert {}

struct Store(HCERTSTORE);

#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub thumb: Vec<u8>,
    pub name: String,
    pub issuer: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Trust {
    Changed,
    Unreadable,
    Unknown,
    Known,
}

#[derive(Clone, Debug)]
pub struct Verdict {
    pub trust: Trust,
    pub name: String,
}

impl Drop for Cert {
    fn drop(&mut self) {
        unsafe { CertFreeCertificateContext(self.0) };
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        unsafe { CertCloseStore(self.0, 0) };
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn failed(step: &str) -> anyhow::Error {
    anyhow::anyhow!("{step}: {}", std::io::Error::last_os_error())
}

fn store() -> Result<Store> {
    let (kind, flags, name) = match std::env::var_os("VIBEVIEW_HOME") {
        Some(home) => {
            let _ = std::fs::create_dir_all(&home);
            let place = std::path::Path::new(&home).join("certs.sst");
            (CERT_STORE_PROV_FILENAME_W, CERT_FILE_STORE_COMMIT_ENABLE_FLAG, wide(&place.to_string_lossy()))
        }
        None => (CERT_STORE_PROV_SYSTEM_W, CERT_SYSTEM_STORE_CURRENT_USER, wide("MY")),
    };
    let store = unsafe { CertOpenStore(kind, KINDS, 0, flags, name.as_ptr().cast()) };
    ensure!(!store.is_null(), failed("CertOpenStore"));
    Ok(Store(store))
}

impl Cert {
    fn text(&self, issuer: bool) -> String {
        let mut out = vec![0u16; 512];
        let flags = if issuer { CERT_NAME_ISSUER_FLAG } else { 0 };
        let count = unsafe { CertGetNameStringW(self.0, CERT_NAME_SIMPLE_DISPLAY_TYPE, flags, null(), out.as_mut_ptr(), out.len() as u32) };
        String::from_utf16_lossy(&out[..(count as usize).saturating_sub(1)])
    }

    fn property(&self, id: u32) -> Option<Vec<u8>> {
        let mut count = 0;
        unsafe { CertGetCertificateContextProperty(self.0, id, null_mut(), &mut count) };
        let mut out = vec![0; count as usize];
        let read = count > 0 && unsafe { CertGetCertificateContextProperty(self.0, id, out.as_mut_ptr().cast(), &mut count) } != 0;
        read.then_some(out)
    }

    fn known(&self) -> Option<Known> {
        Some(Known { thumb: self.property(CERT_SHA1_HASH_PROP_ID)?, name: self.text(false), issuer: self.text(true) })
    }

    fn signs(&self) -> bool {
        let info = unsafe { (*self.0).pCertInfo };
        let mut usage = [0u8; 2];
        let known = unsafe { CertGetIntendedKeyUsage(X509_ASN_ENCODING, info, usage.as_mut_ptr(), 2) } != 0;
        let may = !known || usage[0] as u32 & (CERT_DIGITAL_SIGNATURE_KEY_USAGE | CERT_NON_REPUDIATION_KEY_USAGE) != 0;
        may && self.property(CERT_KEY_PROV_INFO_PROP_ID).is_some() && unsafe { CertVerifyTimeValidity(null(), info) } == 0
    }

    fn trusted(&self) -> bool {
        let mut chain = null_mut();
        let para = CERT_CHAIN_PARA { cbSize: size_of::<CERT_CHAIN_PARA>() as u32, ..unsafe { std::mem::zeroed() } };
        let read = unsafe {
            CertGetCertificateChain(null_mut(), self.0, null(), null_mut(), &para, CERT_CHAIN_CACHE_ONLY_URL_RETRIEVAL, null(), &mut chain)
        };
        if read == 0 || chain.is_null() {
            return false;
        }
        let state = unsafe { (*chain).TrustStatus.dwErrorStatus };
        unsafe { CertFreeCertificateChain(chain) };
        state & (UNKNOWN | CERT_TRUST_IS_REVOKED | CERT_TRUST_IS_NOT_SIGNATURE_VALID) == 0
    }
}

pub fn all() -> Result<Vec<Known>> {
    let store = store()?;
    let (mut out, mut last): (Vec<Known>, *mut CERT_CONTEXT) = (Vec::new(), null_mut());
    loop {
        last = unsafe { CertEnumCertificatesInStore(store.0, last) };
        if last.is_null() {
            return Ok(out);
        }
        let cert = Cert(unsafe { CertDuplicateCertificateContext(last) });
        out.extend(cert.signs().then(|| cert.known()).flatten());
    }
}

pub fn find(thumb: &[u8]) -> Result<Cert> {
    let store = store()?;
    let blob = CRYPT_INTEGER_BLOB { cbData: thumb.len() as u32, pbData: thumb.as_ptr().cast_mut() };
    let cert = unsafe { CertFindCertificateInStore(store.0, KINDS, 0, CERT_FIND_SHA1_HASH, (&raw const blob).cast(), null()) };
    ensure!(!cert.is_null(), t("This certificate is gone"));
    Ok(Cert(cert))
}

fn der(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
    let body = parts.concat();
    let long = match body.len() {
        long @ 0..=127 => vec![long as u8],
        long @ 128..=255 => vec![0x81, long as u8],
        long => vec![0x82, (long >> 8) as u8, long as u8],
    };
    [vec![tag], long, body].concat()
}

fn key(name: Option<&str>) -> Result<NCRYPT_KEY_HANDLE> {
    let (mut provider, mut key) = (0, 0);
    let (name, long) = (name.map(wide), 2048u32);
    let done = unsafe {
        [
            NCryptOpenStorageProvider(&mut provider, MS_KEY_STORAGE_PROVIDER, 0),
            NCryptCreatePersistedKey(provider, &mut key, NCRYPT_RSA_ALGORITHM, name.as_ref().map_or(null(), |name| name.as_ptr()), 0, 0),
            NCryptSetProperty(key, NCRYPT_LENGTH_PROPERTY, (&raw const long).cast(), 4, 0),
            NCryptFinalizeKey(key, NCRYPT_SILENT_FLAG),
        ]
    };
    unsafe { NCryptFreeObject(provider) };
    ensure!(done.iter().all(|code| *code == 0), "{} {done:x?}", t("Windows could not create a key"));
    Ok(key)
}

fn issue(name: &str, key: NCRYPT_KEY_HANDLE, place: Option<&str>) -> Result<Cert> {
    let common = der(0x30, &[&[0x06, 0x03, 0x55, 0x04, 0x03], &der(0x0c, &[name.as_bytes()])]);
    let subject = der(0x30, &[&der(0x31, &[&common])]);
    let blob = CRYPT_INTEGER_BLOB { cbData: subject.len() as u32, pbData: subject.as_ptr().cast_mut() };
    let mut usage = [0x03, 0x02, 0x06, 0xc0];
    let value = CRYPT_INTEGER_BLOB { cbData: 4, pbData: usage.as_mut_ptr() };
    let mut extension = CERT_EXTENSION { pszObjId: szOID_KEY_USAGE.cast_mut(), fCritical: 1, Value: value };
    let extensions = CERT_EXTENSIONS { cExtension: 1, rgExtension: &mut extension };
    let method = CRYPT_ALGORITHM_IDENTIFIER { pszObjId: szOID_RSA_SHA256RSA.cast_mut(), Parameters: unsafe { std::mem::zeroed() } };
    let mut end: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetSystemTime(&mut end) };
    (end.wYear, end.wDay) = (end.wYear + YEARS, end.wDay.min(28));
    let mut names = place.map(|place| (wide(place), wide("Microsoft Software Key Storage Provider")));
    let info = names.as_mut().map(|(place, provider)| CRYPT_KEY_PROV_INFO {
        pwszContainerName: place.as_mut_ptr(),
        pwszProvName: provider.as_mut_ptr(),
        ..unsafe { std::mem::zeroed() }
    });
    let flags = if info.is_none() { CERT_CREATE_SELFSIGN_NO_KEY_INFO } else { 0 };
    let info = info.as_ref().map_or(null(), |info| info as *const _);
    let cert = unsafe { CertCreateSelfSignCertificate(key, &blob, flags, info, &method, null(), &end, &extensions) };
    ensure!(!cert.is_null(), failed(t("Windows could not create the certificate")));
    Ok(Cert(cert))
}

pub fn create(name: &str) -> Result<Known> {
    let place = format!("VibeView {}", vibeview_core::fresh());
    let key = key(Some(&place))?;
    let cert = issue(name, key, Some(&place));
    unsafe { NCryptFreeObject(key) };
    let (cert, store) = (cert?, store()?);
    ensure!(unsafe { CertAddCertificateContextToStore(store.0, cert.0, CERT_STORE_ADD_REPLACE_EXISTING, null_mut()) } != 0, failed("CertAdd"));
    cert.known().ok_or_else(|| failed("SHA-1"))
}

fn pieces(parts: [&[u8]; 2]) -> ([*const u8; 2], [u32; 2]) {
    (parts.map(<[u8]>::as_ptr), parts.map(|part| part.len() as u32))
}

pub fn sign(cert: &Cert, parts: [&[u8]; 2]) -> Result<Vec<u8>> {
    let (starts, sizes) = pieces(parts);
    let now = jiff::ZonedDateTime::now().with_time_zone(jiff::tz::TimeZone::UTC).strftime("%y%m%d%H%M%SZ").to_string();
    let mut now = der(0x17, &[now.as_bytes()]);
    let mut value = CRYPT_INTEGER_BLOB { cbData: now.len() as u32, pbData: now.as_mut_ptr() };
    let mut when = CRYPT_ATTRIBUTE { pszObjId: szOID_RSA_signingTime.cast_mut(), cValue: 1, rgValue: &mut value };
    let mut sent = [cert.0.cast_mut()];
    let mut para: CRYPT_SIGN_MESSAGE_PARA = unsafe { std::mem::zeroed() };
    (para.cbSize, para.dwMsgEncodingType, para.pSigningCert) = (size_of::<CRYPT_SIGN_MESSAGE_PARA>() as u32, KINDS, cert.0);
    para.HashAlgorithm.pszObjId = szOID_NIST_sha256.cast_mut();
    (para.cMsgCert, para.rgpMsgCert, para.cAuthAttr, para.rgAuthAttr) = (1, sent.as_mut_ptr(), 1, &mut when);
    let mut count = 0;
    let first = unsafe { CryptSignMessage(&para, 1, 2, starts.as_ptr(), sizes.as_ptr(), null_mut(), &mut count) };
    ensure!(first != 0, failed(t("Signing did not work")));
    let mut out = vec![0; count as usize];
    let done = unsafe { CryptSignMessage(&para, 1, 2, starts.as_ptr(), sizes.as_ptr(), out.as_mut_ptr(), &mut count) };
    ensure!(done != 0, failed(t("Signing did not work")));
    out.truncate(count as usize);
    Ok(out)
}

fn bare(proof: &[u8]) -> &[u8] {
    let long = match proof {
        [0x30, long @ 0..=127, ..] => *long as usize + 2,
        [0x30, count @ 0x81..=0x84, rest @ ..] => {
            let count = (count & 0x7f) as usize;
            rest.iter().take(count).fold(0usize, |sum, byte| sum << 8 | *byte as usize) + 2 + count
        }
        _ => proof.len(),
    };
    &proof[..long.min(proof.len())]
}

pub fn verify(proof: &[u8], parts: [&[u8]; 2]) -> Verdict {
    let (proof, (starts, sizes)) = (bare(proof), pieces(parts));
    let mut para: CRYPT_VERIFY_MESSAGE_PARA = unsafe { std::mem::zeroed() };
    (para.cbSize, para.dwMsgAndCertEncodingType) = (size_of::<CRYPT_VERIFY_MESSAGE_PARA>() as u32, KINDS);
    let mut signer = null_mut();
    let done =
        unsafe { CryptVerifyDetachedMessageSignature(&para, 0, proof.as_ptr(), proof.len() as u32, 2, starts.as_ptr(), sizes.as_ptr(), &mut signer) };
    let changed = done == 0 && unsafe { windows_sys::Win32::Foundation::GetLastError() } == windows_sys::Win32::Foundation::CRYPT_E_HASH_VALUE as u32;
    let signer = (!signer.is_null()).then_some(Cert(signer));
    let trust = match (done != 0, changed, &signer) {
        (true, _, Some(cert)) if cert.trusted() => Trust::Known,
        (true, ..) => Trust::Unknown,
        (false, true, _) => Trust::Changed,
        _ => Trust::Unreadable,
    };
    Verdict { trust, name: signer.map(|cert| cert.text(false)).unwrap_or_default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_and_notices_changes_without_touching_the_store() {
        let key = key(None).unwrap();
        let cert = issue("Jürgen Prüfer", key, None).unwrap();
        let set = unsafe { CertSetCertificateContextProperty(cert.0, CERT_NCRYPT_KEY_HANDLE_PROP_ID, 0, key as *const _) };
        assert!(set != 0, "{}", std::io::Error::last_os_error());
        let proof = sign(&cert, [b"first", b"second"]).unwrap();
        let padded = [proof.clone(), vec![0; 300]].concat();
        let good = verify(&padded, [b"first", b"second"]);
        assert_eq!((good.trust, good.name.as_str()), (Trust::Unknown, "Jürgen Prüfer"));
        assert_eq!(verify(&padded, [b"first", b"sec0nd"]).trust, Trust::Changed);
        assert_eq!(verify(b"nonsense", [b"", b""]).trust, Trust::Unreadable);
        assert!(proof.len() < 24_000);
    }
}
