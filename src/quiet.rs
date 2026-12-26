//! Bildirimleri susturma: Windows'un kendi "Rahatsız etmeyin" ayarı.
//!
//! Windows bunun için açık bir işlev sunmuyor; Ayarlar uygulamasının kullandığı
//! arayüz çağrılır. Tanım: github.com/riverar (MIT), Telegram da bunu kullanır.
//! Yalnızca bizim açtığımız geri kapatılır: kullanıcı zaten açtıysa dokunulmaz.

use crate::settings::data_file;
use std::path::PathBuf;
use windows::Win32::System::Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::core::{GUID, HRESULT, IUnknown, PCWSTR, PWSTR, Result, interface, w};

const SETTINGS: GUID = GUID::from_u128(0xF53321FA_34F8_4B7F_B9A3_361877CB94CF);
const OFF: PCWSTR = w!("Microsoft.QuietHoursProfile.Unrestricted");
const ON: PCWSTR = w!("Microsoft.QuietHoursProfile.PriorityOnly");

/// Yalnızca ilk iki işlev yazılıdır, sonrakiler çağrılmaz.
#[interface("6BFF4732-81EC-4FFB-AE67-B6C1BC29631F")]
unsafe trait IQuietHours: IUnknown {
    unsafe fn profile(&self, id: *mut PWSTR) -> HRESULT;
    unsafe fn set_profile(&self, id: PCWSTR) -> HRESULT;
}

fn settings() -> Result<IQuietHours> {
    unsafe { CoCreateInstance(&SETTINGS, None, CLSCTX_LOCAL_SERVER) }
}

/// Bildirimler şu an susturulmuş mu.
fn silent() -> Result<bool> {
    unsafe {
        let mut id = PWSTR::null();
        settings()?.profile(&mut id).ok()?;
        let text = if id.is_null() { String::new() } else { id.to_string().unwrap_or_default() };
        CoTaskMemFree(Some(id.0.cast()));
        Ok(!text.is_empty() && text != OFF.to_string().unwrap_or_default())
    }
}

/// Susturan biz isek durur; bar çökse de sonraki açılışta geri alınır.
fn marker() -> PathBuf {
    data_file("odak-bildirim.txt")
}

/// İstenen hale getirir. COM hazır bir iş parçacığında çağrılmalı.
pub fn set(on: bool) -> Result<()> {
    if !on {
        if marker().exists() {
            unsafe { settings()?.set_profile(OFF).ok()? };
            let _ = std::fs::remove_file(marker());
        }
        return Ok(());
    }
    if silent()? {
        return Ok(());
    }
    let _ = std::fs::write(marker(), "1");
    let done = unsafe { settings().and_then(|s| s.set_profile(ON).ok()) };
    if done.is_err() {
        let _ = std::fs::remove_file(marker());
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

    /// Gerçek ayarı birkaç saniye değiştirir ve geri koyar:
    /// cargo test sustur -- --ignored --nocapture
    #[test]
    #[ignore]
    fn sustur_ve_geri_al() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let before = silent().unwrap();
        println!("önce susturulmuş mu: {before}");
        set(true).unwrap();
        assert!(silent().unwrap());
        assert_eq!(marker().exists(), !before, "zaten açıksa iz bırakılmaz");
        let secs = std::env::var("PERCH_BEKLE").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
        std::thread::sleep(std::time::Duration::from_secs(secs));
        set(false).unwrap();
        assert_eq!(silent().unwrap(), before, "kullanıcının ayarı geri gelmeli");
    }
}
