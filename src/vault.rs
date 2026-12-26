//! Windows Kimlik Bilgisi Yöneticisi. Anahtar ve şifreler yalnızca burada durur.

use windows::Win32::Security::Credentials::*;
use windows::core::{HSTRING, PWSTR};

pub fn write(target: &str, secret: &str) -> bool {
    let mut name: Vec<u16> = target.encode_utf16().chain([0]).collect();
    let mut blob = secret.as_bytes().to_vec();
    let c = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(name.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe { CredWriteW(&c, 0).is_ok() }
}

/// Uygulamanın adı eskiden PCBar'dı; o adla saklanan bir sır yeni ada taşınır.
pub fn read(target: &str) -> Option<String> {
    if let Some(secret) = read_exact(target) {
        return Some(secret);
    }
    let old = format!("PCBar/{}", target.strip_prefix("Perch/")?);
    let secret = read_exact(&old)?;
    if write(target, &secret) {
        delete(&old);
    }
    Some(secret)
}

fn read_exact(target: &str) -> Option<String> {
    unsafe {
        let mut p = std::ptr::null_mut();
        CredReadW(&HSTRING::from(target), CRED_TYPE_GENERIC, None, &mut p).ok()?;
        let blob = std::slice::from_raw_parts((*p).CredentialBlob, (*p).CredentialBlobSize as usize);
        let secret = String::from_utf8(blob.to_vec()).ok();
        CredFree(p.cast());
        secret
    }
}

pub fn delete(target: &str) {
    unsafe {
        let _ = CredDeleteW(&HSTRING::from(target), CRED_TYPE_GENERIC, None);
    }
}
