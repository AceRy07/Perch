//! Kablosuz mouse, klavye ve kulaklıkların kendi alıcısından pil okuma.
//! Windows bunları bilmez, her markaya kendi diliyle sorulur.
//!
//! Buradaki her soru yalnızca okur, cihazda hiçbir ayarı değiştirmez. Yeni marka
//! eklemek için `DRIVERS` listesine bir işlev eklemek yeter.
//!
//! Kaynaklar: Glorious, github.com/korkje/mxw. Logitech HID++, Linux çekirdeği
//! hid-logitech-hidpp. Razer, github.com/openrazer/openrazer.

use crate::logic::{Battery, BatteryKind};
use std::time::Duration;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::{CancelIo, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::{HSTRING, PCWSTR};

/// Bilgisayara bağlı bir HID arabirimi.
#[derive(Clone, Debug)]
struct Port {
    path: String,
    vendor: u16,
    product: u16,
}

/// Cihaz takılı ama cevap vermedi (uyuyor olabilir) veya pilini söyledi.
struct Answer {
    id: String,
    battery: Option<Battery>,
}

type Driver = fn(&[Port]) -> Vec<Answer>;
const DRIVERS: [Driver; 3] = [glorious, logitech, razer];

/// Son bilinen değerler; uyuyan cihazın pili ekrandan kaybolmasın.
#[derive(Default)]
pub struct Devices {
    known: Vec<(String, Battery)>,
}

impl Devices {
    pub fn read(&mut self) -> Vec<Battery> {
        let ports = ports();
        let answers = DRIVERS.iter().flat_map(|d| d(&ports)).collect();
        self.merge(answers)
    }

    fn merge(&mut self, answers: Vec<Answer>) -> Vec<Battery> {
        let mut now = Vec::new();
        for a in answers {
            let before = || self.known.iter().find(|k| k.0 == a.id).map(|k| k.1.clone());
            if let Some(b) = a.battery.or_else(before) {
                now.push((a.id, b));
            }
        }
        self.known = now;
        self.known.iter().map(|k| k.1.clone()).collect()
    }
}

fn ports() -> Vec<Port> {
    let paths = unsafe {
        let (guid, mut len) = (HidD_GetHidGuid(), 0);
        let present = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
        if CM_Get_Device_Interface_List_SizeW(&mut len, &guid, PCWSTR::null(), present) != CR_SUCCESS {
            return Vec::new();
        }
        let mut buf = vec![0u16; len as usize];
        if CM_Get_Device_Interface_ListW(&guid, PCWSTR::null(), &mut buf, present) != CR_SUCCESS {
            return Vec::new();
        }
        crate::battery::split(&buf)
    };
    paths.into_iter().filter_map(port).collect()
}

fn port(path: String) -> Option<Port> {
    let lower = path.to_ascii_lowercase();
    let hex = |key: &str| u16::from_str_radix(lower.split(key).nth(1)?.get(..4)?, 16).ok();
    Some(Port { vendor: hex("vid_")?, product: hex("pid_")?, path: lower })
}

struct File(HANDLE);

impl Drop for File {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn open(path: &str, access: u32, flags: FILE_FLAGS_AND_ATTRIBUTES) -> Option<File> {
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
    unsafe { CreateFileW(&HSTRING::from(path), access, share, None, OPEN_EXISTING, flags, None).ok().map(File) }
}

fn caps(f: &File) -> Option<HIDP_CAPS> {
    unsafe {
        let mut data = PHIDP_PREPARSED_DATA::default();
        if HidD_GetPreparsedData(f.0, &mut data) == 0 {
            return None;
        }
        let mut caps = HIDP_CAPS::default();
        let ok = HidP_GetCaps(data, &mut caps) == HIDP_STATUS_SUCCESS;
        let _ = HidD_FreePreparsedData(data);
        ok.then_some(caps)
    }
}

/// Soruyu yollar, cevabı okur. `r[0]` rapor numarasıdır.
fn feature<const N: usize>(f: &File, ask: &[u8; N], wait: u64) -> Option<[u8; N]> {
    let mut reply = [0u8; N];
    unsafe {
        if HidD_SetFeature(f.0, ask.as_ptr().cast(), N as u32) == 0 {
            return None;
        }
        std::thread::sleep(Duration::from_millis(wait));
        (HidD_GetFeature(f.0, reply.as_mut_ptr().cast(), N as u32) != 0).then_some(reply)
    }
}

// ---------------------------------------------------------------- Glorious

/// Kablo ve alıcı kimlikleri.
const GLORIOUS: [(u16, u16, &str); 4] = [
    (0x2011, 0x2022, "Model O"),
    (0x2013, 0x2024, "Model O-"),
    (0x2012, 0x2023, "Model D"),
    (0x2014, 0x2025, "Model D-"),
];

fn glorious(ports: &[Port]) -> Vec<Answer> {
    let mut out = Vec::new();
    for (cable, dongle, name) in GLORIOUS {
        let find = |id| ports.iter().find(|p| p.vendor == 0x258A && p.product == id && p.path.contains("&mi_02"));
        let Some((port, charging)) = find(cable).map(|p| (p, true)).or(find(dongle).map(|p| (p, false))) else {
            continue;
        };
        let percent = open(&port.path, GENERIC_READ.0 | GENERIC_WRITE.0, FILE_FLAGS_AND_ATTRIBUTES(0)).and_then(|f| {
            let mut ask = [0u8; 65];
            (ask[3], ask[4], ask[6]) = (0x02, 0x02, 0x83);
            // Uyanmakta olan mouse ilk soruda cevap vermeyebilir.
            (0..3).find_map(|_| {
                let got = feature(&f, &ask, 50).as_ref().and_then(glorious_reply);
                if got.is_none() {
                    std::thread::sleep(Duration::from_millis(100));
                }
                got
            })
        });
        let battery = percent.map(|percent| Battery { name: name.into(), kind: BatteryKind::Mouse, percent, charging });
        out.push(Answer { id: format!("glorious {name}"), battery });
    }
    out
}

/// Uyuyorsa veya cevap başka soruya aitse yok. Neredeyse biten pil 0 gelir.
fn glorious_reply(r: &[u8; 65]) -> Option<u8> {
    (r[1] == 0xA1 && r[6] == 0x83 && r[8] <= 100).then_some(r[8].max(1))
}

// ---------------------------------------------------------------- Logitech

/// HID++ 2.0 mesajı: rapor, cihaz sırası, özellik, işlev, 16 bayt veri.
type Long = [u8; 20];
const LONG: u8 = 0x11;
/// Cevabın bize ait olduğunu gösteren imza.
const SIGN: u8 = 0x0B;

trait Link {
    fn ask(&mut self, message: &Long) -> Option<Long>;
}

struct Hidpp {
    file: File,
}

impl Hidpp {
    /// Başlayan okuma ya da yazma en çok `ms` bekler.
    fn finish(&self, o: &mut OVERLAPPED, ms: u32) -> bool {
        unsafe {
            let mut n = 0;
            if WaitForSingleObject(o.hEvent, ms) != WAIT_OBJECT_0 {
                let _ = CancelIo(self.file.0);
                // İptal bitmeden bellek geri verilirse Windows oraya yazabilir.
                let _ = GetOverlappedResult(self.file.0, o, &mut n, true);
                return false;
            }
            GetOverlappedResult(self.file.0, o, &mut n, false).is_ok() && n > 0
        }
    }
}

impl Link for Hidpp {
    fn ask(&mut self, message: &Long) -> Option<Long> {
        unsafe {
            let event = CreateEventW(None, true, false, None).ok().map(File)?;
            let mut o = OVERLAPPED { hEvent: event.0, ..Default::default() };
            let started = WriteFile(self.file.0, Some(message), None, Some(&mut o));
            if started.is_err() && GetLastError() != ERROR_IO_PENDING || !self.finish(&mut o, 200) {
                return None;
            }
            // Araya mouse'un kendi bildirimleri girebilir, birkaç mesaj oku.
            for _ in 0..6 {
                let mut reply: Long = [0; 20];
                let mut o = OVERLAPPED { hEvent: event.0, ..Default::default() };
                let started = ReadFile(self.file.0, Some(&mut reply), None, Some(&mut o));
                if started.is_err() && GetLastError() != ERROR_IO_PENDING || !self.finish(&mut o, 250) {
                    return None;
                }
                let failed = reply[1] == message[1] && reply[2] == 0xFF && reply[4] == message[3];
                if failed {
                    return None;
                }
                if reply[..4] == message[..4] {
                    return Some(reply);
                }
            }
            None
        }
    }
}

/// Bir işlevi çağırır, 16 baytlık cevabı döner.
fn call(link: &mut dyn Link, device: u8, feature: u8, function: u8, data: [u8; 3]) -> Option<[u8; 16]> {
    let mut m: Long = [0; 20];
    m[..4].copy_from_slice(&[LONG, device, feature, function << 4 | SIGN]);
    m[4..7].copy_from_slice(&data);
    link.ask(&m)?[4..].try_into().ok()
}

/// Özelliğin bu cihazdaki sırası; yoksa desteklenmiyor.
fn feature_index(link: &mut dyn Link, device: u8, id: u16) -> Option<u8> {
    let [hi, lo] = id.to_be_bytes();
    call(link, device, 0, 0, [hi, lo, 0]).map(|r| r[0]).filter(|i| *i != 0)
}

fn hidpp_battery(link: &mut dyn Link, device: u8) -> Option<Battery> {
    const UNIFIED: u16 = 0x1004;
    const LEVEL: u16 = 0x1000;
    let (percent, charging) = if let Some(i) = feature_index(link, device, UNIFIED) {
        let r = call(link, device, i, 1, [0; 3])?;
        (r[0], matches!(r[2], 1..=3))
    } else {
        let i = feature_index(link, device, LEVEL)?;
        let r = call(link, device, i, 0, [0; 3])?;
        // Şarj olurken eski cihazlar yüzdeyi 0 bildirir; dolduysa 100'dür.
        if r[2] == 3 { (100, true) } else { (r[0], matches!(r[2], 1 | 2 | 4)) }
    };
    if !(1..=100).contains(&percent) {
        return None;
    }
    let (mut name, mut kind) = (String::new(), BatteryKind::Other);
    if let Some(i) = feature_index(link, device, 0x0005) {
        let len = call(link, device, i, 0, [0; 3]).map_or(0, |r| r[0] as usize).min(64);
        while name.len() < len {
            let Some(r) = call(link, device, i, 1, [name.len() as u8, 0, 0]) else { break };
            name.extend(r.iter().take(len - name.len()).map(|c| *c as char));
        }
        kind = match call(link, device, i, 2, [0; 3]).map(|r| r[0]) {
            Some(0) => BatteryKind::Keyboard,
            Some(3..=5) => BatteryKind::Mouse,
            Some(8) => BatteryKind::Headphones,
            _ => BatteryKind::Other,
        };
    }
    let name = name.trim_matches(['\0', ' ']).replace("Wireless ", "").replace(" Wireless", "");
    let name = if name.is_empty() { "Logitech".into() } else { name };
    Some(Battery { name, kind, percent, charging })
}

fn logitech(ports: &[Port]) -> Vec<Answer> {
    let mut out = Vec::new();
    for port in ports.iter().filter(|p| p.vendor == 0x046D) {
        let access = GENERIC_READ.0 | GENERIC_WRITE.0;
        let Some(file) = open(&port.path, access, FILE_FLAG_OVERLAPPED) else { continue };
        // HID++ yalnızca üreticiye ayrılmış, 20 baytlık kanalda konuşulur.
        if !caps(&file).is_some_and(|c| c.UsagePage >= 0xFF00 && c.OutputReportByteLength == 20) {
            continue;
        }
        let mut link = Hidpp { file };
        // 0xFF doğrudan bağlı cihazdır; alıcıda cihazlar 1'den 6'ya sıralanır.
        let mut found = false;
        for device in std::iter::once(0xFF).chain(1..=6) {
            if let Some(b) = hidpp_battery(&mut link, device) {
                found = true;
                out.push(Answer { id: format!("{} {device}", port.path), battery: Some(b) });
                if device == 0xFF {
                    break;
                }
            }
        }
        if !found {
            // Uyuyan cihazlar: bu alıcıdan bilinenler listede kalsın.
            out.extend((1..=6).chain([0xFF]).map(|d| Answer { id: format!("{} {d}", port.path), battery: None }));
        }
    }
    out
}

// ---------------------------------------------------------------- Razer

/// Rapor numarası + 90 bayt.
type Report = [u8; 91];
const RAZER_POWER: u8 = 0x07;

fn razer_ask(transaction: u8, command: u8) -> Report {
    let mut r = [0u8; 91];
    r[2] = transaction;
    r[6] = 2;
    r[7] = RAZER_POWER;
    r[8] = command;
    r[89] = r[3..89].iter().fold(0, |a, b| a ^ b);
    r
}

fn razer_reply(r: &Report, command: u8) -> Option<u8> {
    const OK: u8 = 2;
    (r[1] == OK && r[7] == RAZER_POWER && r[8] == command).then_some(r[10])
}

fn razer(ports: &[Port]) -> Vec<Answer> {
    const LEVEL: u8 = 0x80;
    const CHARGING: u8 = 0x84;
    let mut out: Vec<Answer> = Vec::new();
    for port in ports.iter().filter(|p| p.vendor == 0x1532) {
        let id = format!("razer {:04x}", port.product);
        if out.iter().any(|a| a.id == id) {
            continue;
        }
        // Mouse kanalı Windows'a kilitlidir; erişim istemeden açmak yeter.
        let Some(f) = open(&port.path, 0, FILE_FLAGS_AND_ATTRIBUTES(0)) else { continue };
        if !caps(&f).is_some_and(|c| c.FeatureReportByteLength == 91) {
            continue;
        }
        let ask = |transaction, command| {
            (0..2).find_map(|_| feature(&f, &razer_ask(transaction, command), 60).and_then(|r| razer_reply(&r, command)))
        };
        // Her nesil başka numara kullanır; yanlış numaraya cihaz cevap vermez.
        let level = [0x1F, 0x3F, 0xFF, 0x9F].into_iter().find_map(|t| ask(t, LEVEL).map(|l| (t, l)));
        // Kablolu cihazlar da cevap verir ama pilleri hep 0'dır.
        let battery = level.filter(|l| l.1 > 0).map(|(t, l)| {
            let name = product_name(&f).unwrap_or_else(|| "Razer".into());
            Battery {
                kind: crate::logic::battery_kind(&name),
                name: name.replace("Razer ", ""),
                percent: (l as f32 / 2.55).round().clamp(1.0, 100.0) as u8,
                charging: ask(t, CHARGING) == Some(1),
            }
        });
        out.push(Answer { id, battery });
    }
    out
}

fn product_name(f: &File) -> Option<String> {
    let mut buf = [0u16; 128];
    let ok = unsafe { HidD_GetProductString(f.0, buf.as_mut_ptr().cast(), 256) } != 0;
    let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    (ok && n > 0).then(|| String::from_utf16_lossy(&buf[..n]).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_ids() {
        let p = port(r"\\?\hid#vid_046d&pid_c539&mi_02&col02#7&1&0&0001#{4d1e}".into()).unwrap();
        assert_eq!((p.vendor, p.product), (0x046D, 0xC539));
        assert!(port(r"\\?\hid#{00001124-0000-1000-8000-00805f9b34fb}_x".into()).is_none());
    }

    #[test]
    fn glorious_answers() {
        // Gerçek mouse'tan alınan cevap.
        let mut r = [0u8; 65];
        r[..9].copy_from_slice(&[0, 0xA1, 0, 2, 2, 0, 0x83, 0, 0x5D]);
        assert_eq!(glorious_reply(&r), Some(93));
        r[1] = 0xA4;
        assert_eq!(glorious_reply(&r), None);
    }

    /// Belgelere göre davranan sahte Logitech mouse.
    struct Fake {
        unified: bool,
    }

    impl Link for Fake {
        fn ask(&mut self, m: &Long) -> Option<Long> {
            assert_eq!((m[0], m[3] & 0x0F), (LONG, SIGN));
            if m[1] != 1 {
                return None;
            }
            let mut r = *m;
            r[4..].fill(0);
            match (m[2], m[3] >> 4) {
                (0, 0) => {
                    r[4] = match u16::from_be_bytes([m[4], m[5]]) {
                        0x1004 if self.unified => 6,
                        0x1000 if !self.unified => 4,
                        0x0005 => 3,
                        _ => 0,
                    }
                }
                (6, 1) => r[4..8].copy_from_slice(&[77, 8, 1, 1]),
                (4, 0) => r[4..7].copy_from_slice(&[50, 30, 0]),
                (3, 0) => r[4] = 21,
                (3, 1) => {
                    let name = b"G Pro Wireless Superl";
                    let rest = &name[m[4] as usize..];
                    let n = rest.len().min(16);
                    r[4..4 + n].copy_from_slice(&rest[..n]);
                }
                (3, 2) => r[4] = 3,
                other => panic!("beklenmeyen soru {other:?}"),
            }
            Some(r)
        }
    }

    #[test]
    fn logitech_new_and_old() {
        let b = hidpp_battery(&mut Fake { unified: true }, 1).unwrap();
        assert_eq!((b.name.as_str(), b.percent, b.charging), ("G Pro Superl", 77, true));
        assert_eq!(b.kind, BatteryKind::Mouse);
        let b = hidpp_battery(&mut Fake { unified: false }, 1).unwrap();
        assert_eq!((b.percent, b.charging), (50, false));
        assert!(hidpp_battery(&mut Fake { unified: true }, 2).is_none());
    }

    #[test]
    fn razer_messages() {
        let ask = razer_ask(0x1F, 0x80);
        assert_eq!(ask[..9], [0, 0, 0x1F, 0, 0, 0, 2, 7, 0x80]);
        assert_eq!(ask[89], 2 ^ 7 ^ 0x80);
        let mut r = ask;
        (r[1], r[10]) = (2, 191);
        assert_eq!(razer_reply(&r, 0x80), Some(191));
        assert_eq!(razer_reply(&r, 0x84), None);
        r[1] = 5;
        assert_eq!(razer_reply(&r, 0x80), None);
    }

    #[test]
    fn sleeping_device_keeps_last_value() {
        let b = Battery { name: "x".into(), kind: BatteryKind::Mouse, percent: 40, charging: false };
        let mut d = Devices::default();
        let answer = |battery| vec![Answer { id: "a".into(), battery }];
        assert_eq!(d.merge(answer(Some(b.clone()))).len(), 1);
        assert_eq!(d.merge(answer(None)), [b]);
        assert!(d.merge(Vec::new()).is_empty(), "çıkarılan cihaz kaybolur");
        assert!(d.merge(answer(None)).is_empty());
    }
}
