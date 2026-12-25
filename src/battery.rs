//! Bütün piller: alıcılı cihazlar, Bluetooth, kumanda ve dizüstü. Kendi iş
//! parçacığında, on dakikada bir sorulur.

use crate::devices::Devices;
use crate::lang::t;
use crate::logic::{Battery, BatteryKind, address_in, battery_kind};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use windows::Win32::Devices::Bluetooth::*;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::UI::Input::XboxController::*;
use windows::core::{GUID, HSTRING};

const EVERY: Duration = Duration::from_secs(600);
/// Bar açıldığında en fazla bu sıklıkta yeniden sorulur.
const FRESH: Duration = Duration::from_secs(60);

const BT_BATTERY: DEVPROPKEY =
    DEVPROPKEY { fmtid: GUID::from_u128(0x104EA319_6EE2_4701_BD47_8DDBF425BBE5), pid: 2 };
const BT_CONNECTED: DEVPROPKEY =
    DEVPROPKEY { fmtid: GUID::from_u128(0x83DA6326_97A6_4088_9453_A1923F573B29), pid: 15 };
const NAME: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0xA45C254E_DF1C_4EFD_8020_67D146A850E0), pid: 14 };

/// Dönen kanala yazmak "bar açıldı, bilgi eskiyse yenile" demektir.
pub fn start(publish: impl Fn(Vec<Battery>) + Send + 'static) -> Sender<()> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut devices = Devices::default();
        loop {
            crate::recorder::step("pil");
            let mut all = devices.read();
            // Aynı cihaz hem alıcısından hem Bluetooth'tan görünebilir.
            for b in read_bluetooth().into_iter().chain(read_controllers()).chain(read_laptop()) {
                if !all.iter().any(|a| a.name == b.name) {
                    all.push(b);
                }
            }
            publish(all);
            let read = Instant::now();
            loop {
                match rx.recv_timeout(EVERY.saturating_sub(read.elapsed())) {
                    Ok(()) if read.elapsed() < FRESH => {}
                    Ok(()) | Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        }
    });
    tx
}

fn read_laptop() -> Option<Battery> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    laptop(s.BatteryFlag, s.BatteryLifePercent, s.ACLineStatus)
}

fn laptop(flag: u8, percent: u8, plugged: u8) -> Option<Battery> {
    const NONE: u8 = 128;
    const UNKNOWN: u8 = 255;
    (flag != UNKNOWN && flag & NONE == 0 && percent <= 100).then(|| Battery {
        name: t("Bu bilgisayar").into(),
        kind: BatteryKind::Laptop,
        percent,
        charging: plugged == 1,
    })
}

/// Xbox uyumlu kablosuz kumandalar. Windows yalnızca dört kademe bildirir.
fn read_controllers() -> Vec<Battery> {
    (0..4)
        .filter_map(|i| {
            let mut info = XINPUT_BATTERY_INFORMATION::default();
            let ok = unsafe { XInputGetBatteryInformation(i, BATTERY_DEVTYPE_GAMEPAD, &mut info) } == 0;
            let wireless = matches!(info.BatteryType, BATTERY_TYPE_ALKALINE | BATTERY_TYPE_NIMH);
            (ok && wireless).then(|| Battery {
                name: if i == 0 { t("Kumanda").into() } else { format!("{} {}", t("Kumanda"), i + 1) },
                kind: BatteryKind::Gamepad,
                percent: [5, 35, 70, 100][info.BatteryLevel.0.min(3) as usize],
                charging: false,
            })
        })
        .collect()
}

/// Windows listeleri tek metinde, aralarına sıfır koyarak verir.
pub fn split(buf: &[u16]) -> Vec<String> {
    buf.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

pub(crate) fn read_bluetooth() -> Vec<Battery> {
    const BY_ENUMERATOR_PRESENT: u32 = 0x101;
    crate::recorder::step("bluetoot");
    let connected = connected();
    let mut out: Vec<Battery> = Vec::new();
    for bus in ["BTHENUM", "BTHLE", "BTHLEDevice", "BTHHFENUM"] {
        let bus = HSTRING::from(bus);
        let mut len = 0;
        let mut buf = Vec::new();
        unsafe {
            if CM_Get_Device_ID_List_SizeW(&mut len, &bus, BY_ENUMERATOR_PRESENT) == CR_SUCCESS {
                buf.resize(len as usize, 0);
                if CM_Get_Device_ID_ListW(&bus, &mut buf, BY_ENUMERATOR_PRESENT) != CR_SUCCESS {
                    buf.clear();
                }
            }
        }
        for id in split(&buf) {
            let mut node = 0;
            if unsafe { CM_Locate_DevNodeW(&mut node, &HSTRING::from(&id), CM_LOCATE_DEVNODE_NORMAL) } != CR_SUCCESS {
                continue;
            }
            let Some(&percent) = property(node, &BT_BATTERY).as_ref().and_then(|v| v.first()) else { continue };
            // Windows bağlı olmayan cihazın eski pilini de saklar, onu gösterme.
            let classic = address_in(&id).and_then(|a| connected.iter().find(|c| c.0 == a));
            if classic.is_none() && property(node, &BT_CONNECTED).is_none_or(|v| v.first() != Some(&0xFF)) {
                continue;
            }
            let name = classic.map(|c| c.1.clone()).or_else(|| property(node, &NAME).map(|v| wide(&v)));
            let name = name.unwrap_or_else(|| "Bluetooth".into());
            if percent <= 100 && !out.iter().any(|b| b.name == name) {
                out.push(Battery { kind: battery_kind(&name), name, percent, charging: false });
            }
        }
    }
    out
}

fn property(node: u32, key: &DEVPROPKEY) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; 512];
    let mut len = buf.len() as u32;
    let mut kind = Default::default();
    let r = unsafe { CM_Get_DevNode_PropertyW(node, key, &mut kind, Some(buf.as_mut_ptr()), &mut len, 0) };
    (r == CR_SUCCESS).then(|| {
        buf.truncate(len as usize);
        buf
    })
}

fn wide(bytes: &[u8]) -> String {
    let w: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&w).trim_end_matches('\0').to_string()
}

/// Şu an bağlı Bluetooth cihazlarının adresi ve adı. Çevrede arama yapmaz.
fn connected() -> Vec<(u64, String)> {
    let mut out = Vec::new();
    unsafe {
        let search = BLUETOOTH_DEVICE_SEARCH_PARAMS {
            dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
            fReturnConnected: true.into(),
            ..Default::default()
        };
        let mut info =
            BLUETOOTH_DEVICE_INFO { dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32, ..Default::default() };
        let Ok(find) = BluetoothFindFirstDevice(&search, &mut info) else { return out };
        loop {
            if info.fConnected.as_bool() {
                let n = info.szName.iter().position(|c| *c == 0).unwrap_or(info.szName.len());
                out.push((info.Address.Anonymous.ullLong, String::from_utf16_lossy(&info.szName[..n])));
            }
            if BluetoothFindNextDevice(find, &mut info).is_err() {
                break;
            }
        }
        let _ = BluetoothFindDeviceClose(find);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gerçek cihazlardan okur, hiçbir ayarı değiştirmez.
    #[test]
    fn reads_real_batteries() {
        let t = Instant::now();
        let own = Devices::default().read();
        println!("alıcılı cihazlar: {own:?} ({:?})", t.elapsed());
        println!("kumanda: {:?}, dizüstü: {:?}", read_controllers(), read_laptop());
        let t = Instant::now();
        println!("bağlı: {:?}", connected().into_iter().map(|c| c.1).collect::<Vec<_>>());
        println!("bluetooth: {:?} ({:?})", read_bluetooth(), t.elapsed());
        assert!(own.iter().all(|m| (1..=100).contains(&m.percent)));
    }

    #[test]
    fn laptop_battery() {
        assert!(laptop(128, 255, 1).is_none(), "masaüstü bilgisayar");
        assert!(laptop(255, 255, 255).is_none());
        let b = laptop(8, 64, 1).unwrap();
        assert_eq!((b.percent, b.charging), (64, true));
    }
}
