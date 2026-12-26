//! Ekran süresi: hangi uygulama ne kadar önde kaldı. Yalnızca uygulama yolu ve
//! saniye tutulur, bu bilgisayardan dışarı çıkmaz.

use crate::lang::t;
use crate::logic::app_name;
use crate::settings::data_file;
use crate::system;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::{FILETIME, HWND, SYSTEMTIME};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Power::{CallNtPowerInformation, SystemExecutionState};
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const FILE: &str = "ekran-suresi.txt";
const EVERY: u32 = 5;
/// Klavye ve fareye bu kadar dokunulmazsa kimse yok sayılır (video hariç).
const AWAY_MS: u32 = 120_000;
const KEEP_DAYS: i64 = 30;
/// Render, uygulama süresinden ayrı sayılır.
pub const RENDER: &str = "Blender render";
/// Arkada geçen süre, uygulama yolunun önünde bu işaretle tutulur.
const BACK: &str = "arka:";
/// Ders dışında dikkat dağıtan sitelerde geçen süre.
const SITE: &str = "site:";
/// Ders sürüyor mu; dersteki YouTube dikkat dağıtma sayılmaz.
pub static LESSON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub struct App {
    pub path: String,
    pub front: u32,
    pub back: u32,
}

fn in_front(key: &str) -> bool {
    key != RENDER && !key.starts_with(BACK) && !key.starts_with(SITE)
}

/// Gün sırası → uygulama yolu → saniye.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Log(BTreeMap<i64, BTreeMap<String, u32>>);

impl Log {
    pub fn add(&mut self, day: i64, app: &str, secs: u32) {
        *self.0.entry(day).or_default().entry(app.to_string()).or_default() += secs;
        self.0.retain(|d, _| *d > day - KEEP_DAYS);
    }

    /// O günkü toplam; render ve arka plan dahil değil.
    pub fn total(&self, day: i64) -> u32 {
        self.0.get(&day).map_or(0, |d| d.iter().filter(|a| in_front(a.0)).map(|a| a.1).sum())
    }

    pub fn render(&self, days: std::ops::RangeInclusive<i64>) -> u32 {
        self.0.range(days).filter_map(|d| d.1.get(RENDER)).sum()
    }

    /// O gün sitelerde geçen süre, en uzunu başta.
    pub fn sites(&self, day: i64) -> Vec<(String, u32)> {
        let all = self.0.get(&day).into_iter().flatten();
        let mut out: Vec<_> = all.filter_map(|(k, s)| Some((k.strip_prefix(SITE)?.to_string(), *s))).collect();
        out.sort_by(|a, b| b.1.cmp(&a.1));
        out
    }

    /// Son günlerde önde kullanılmış mı.
    fn knows(&self, app: &str) -> bool {
        self.0.values().any(|d| d.contains_key(app))
    }

    /// Uygulamalar, en çok kullanılan başta. Güncellenince klasörü değişenler
    /// tek satırda toplanır.
    pub fn apps(&self, days: std::ops::RangeInclusive<i64>) -> Vec<App> {
        let mut sum: BTreeMap<String, App> = BTreeMap::new();
        for (key, secs) in self.0.range(days).flat_map(|d| d.1).filter(|a| a.0 != RENDER && !a.0.starts_with(SITE)) {
            let path = key.strip_prefix(BACK).unwrap_or(key);
            let new = || App { path: String::new(), front: 0, back: 0 };
            let app = sum.entry(app_name(path)).or_insert_with(new);
            app.path = path.to_string();
            *(if in_front(key) { &mut app.front } else { &mut app.back }) += secs;
        }
        let mut out: Vec<_> = sum.into_values().collect();
        out.sort_by(|a, b| (b.front, b.back).cmp(&(a.front, a.back)).then_with(|| a.path.cmp(&b.path)));
        out
    }

    fn to_text(&self) -> String {
        let line = |d: &i64, a: &String, s: &u32| format!("{d}\t{s}\t{a}\n");
        self.0.iter().flat_map(|(d, apps)| apps.iter().map(move |(a, s)| line(d, a, s))).collect()
    }

    fn parse(text: &str) -> Self {
        let mut log = Self::default();
        for l in text.lines() {
            let mut p = l.splitn(3, '\t');
            if let (Some(Ok(day)), Some(Ok(secs)), Some(app)) =
                (p.next().map(str::parse), p.next().map(str::parse), p.next())
            {
                log.0.entry(day).or_default().insert(app.to_string(), secs);
            }
        }
        log
    }
}

/// 1601'den beri geçen gün, yerel saate göre. 0 pazartesidir.
pub fn today() -> i64 {
    unsafe {
        let now: SYSTEMTIME = GetLocalTime();
        let mut t = FILETIME::default();
        let _ = SystemTimeToFileTime(&now, &mut t);
        (((t.dwHighDateTime as i64) << 32) | t.dwLowDateTime as i64) / 864_000_000_000
    }
}

/// Günün yılı, ayı ve sayısı.
pub fn date(day: i64) -> (u16, u16, u16) {
    let n = day * 864_000_000_000;
    let t = FILETIME { dwLowDateTime: n as u32, dwHighDateTime: (n >> 32) as u32 };
    let mut s = SYSTEMTIME::default();
    unsafe {
        let _ = FileTimeToSystemTime(&t, &mut s);
    }
    (s.wYear, s.wMonth, s.wDay)
}

pub fn day_name(day: i64) -> &'static str {
    [t("Pzt"), t("Sal"), t("Çar"), t("Per"), t("Cum"), t("Cmt"), t("Paz")][day.rem_euclid(7) as usize]
}

pub fn fmt_secs(s: u32) -> String {
    match (s / 3600, s / 60 % 60) {
        (0, 0) => format!("{s} {}", t("sn")),
        (0, m) => format!("{m} {}", t("dk")),
        (h, 0) => format!("{h} {}", t("sa")),
        (h, m) => format!("{h} {} {m} {}", t("sa"), t("dk")),
    }
}

/// Ekran süresi kapatıldıysa hiçbir şey sayılmaz.
pub static OFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn start() -> Arc<Mutex<Log>> {
    let log = Log::parse(&std::fs::read_to_string(data_file(FILE)).unwrap_or_default());
    let log = Arc::new(Mutex::new(log));
    let mine = log.clone();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut blender = system::Load::default();
        let mut round = 0u32;
        let mut saved = mine.lock().unwrap().clone();
        loop {
            std::thread::sleep(Duration::from_secs(EVERY as u64));
            round = round.wrapping_add(1);
            if round % 6 == 0 {
                crate::recorder::check();
            }
            if OFF.load(std::sync::atomic::Ordering::Relaxed) {
                continue;
            }
            let here = someone_here();
            let window = front_window();
            if here
                && !LESSON.load(std::sync::atomic::Ordering::Relaxed)
                && let Some(site) = window.as_ref().and_then(|w| crate::enforce::leisure(&w.1, &w.0))
            {
                mine.lock().unwrap().add(today(), &format!("{SITE}{site}"), EVERY);
            }
            let front = window.map(|w| w.1);
            if here && let Some(app) = &front {
                mine.lock().unwrap().add(today(), app, EVERY);
            }
            // Penceresi olanlar ve son günlerde kullanılıp tepsiye inenler. Kimse
            // yokken sayılmaz, yoksa gece açık kalan her şey saatlerce birikirdi.
            if here && round % 6 == 0 {
                let front = front.as_deref().map(app_name);
                let (windowed, running) = (system::windowed_paths(), system::running_paths());
                let mut log = mine.lock().unwrap();
                let mut seen = std::collections::HashSet::new();
                for path in running.iter().filter(|p| windowed.contains(*p) || log.knows(p)).collect::<Vec<_>>() {
                    let name = app_name(path);
                    if front.as_ref() != Some(&name) && seen.insert(name) {
                        log.add(today(), &format!("{BACK}{path}"), EVERY * 6);
                    }
                }
            }
            // Render işlemciyi doldurur; arayüzde gezinmek bu kadar kullanmaz.
            if round % 6 == 0 && blender.percent("blender.exe").is_some_and(|p| p > 25.0) {
                mine.lock().unwrap().add(today(), RENDER, EVERY * 6);
            }
            if round % 12 == 0 {
                let now = mine.lock().unwrap().clone();
                if now != saved && save(&now).is_ok() {
                    saved = now;
                }
            }
        }
    });
    log
}

pub fn save(log: &Log) -> std::io::Result<()> {
    let temp = data_file("ekran-suresi.yeni");
    std::fs::write(&temp, log.to_text())?;
    std::fs::rename(temp, data_file(FILE))
}

fn someone_here() -> bool {
    unsafe {
        let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        let idle = if GetLastInputInfo(&mut last).as_bool() { GetTickCount().wrapping_sub(last.dwTime) } else { 0 };
        if idle < AWAY_MS {
            return true;
        }
        // Video oynatan uygulama ekranın kapanmasını engeller: izleyen biri var.
        const DISPLAY: u32 = 2;
        let mut state = 0u32;
        let _ = CallNtPowerInformation(SystemExecutionState, None, 0, Some((&raw mut state).cast()), 4);
        state & DISPLAY != 0
    }
}

/// Öndeki pencerenin başlığı ve programı.
pub fn front_window() -> Option<(String, String)> {
    unsafe {
        let mut h = GetForegroundWindow();
        let class = |h: HWND| {
            let mut buf = [0u16; 64];
            let n = GetClassNameW(h, &mut buf).max(0) as usize;
            String::from_utf16_lossy(&buf[..n])
        };
        let mut text = [0u16; 512];
        let n = GetWindowTextW(h, &mut text).max(0) as usize;
        let title = String::from_utf16_lossy(&text[..n]);
        let name = class(h);
        if h.is_invalid() || ["Progman", "WorkerW", "Shell_TrayWnd", "PCBar"].contains(&name.as_str()) {
            return None;
        }
        // Mağaza uygulamalarının çerçevesi başka programa aittir, asıl uygulama içindedir.
        if name == "ApplicationFrameWindow" {
            h = FindWindowExW(Some(h), None, w!("Windows.UI.Core.CoreWindow"), PCWSTR::null()).ok()?;
        }
        let path = system::window_path(h)?;
        let lower = path.to_ascii_lowercase();
        let shell = lower.contains("\\systemapps\\") || lower.ends_with("\\lockapp.exe") || lower.ends_with("\\logonui.exe");
        (!shell).then_some((title, path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_survives_disk() {
        let mut l = Log::default();
        l.add(100, r"C:\a.exe", 60);
        l.add(100, r"C:\b.exe", 5);
        l.add(101, r"C:\b.exe", 100);
        l.add(101, RENDER, 900);
        assert_eq!((l.total(100), l.total(101), l.render(100..=101)), (65, 100, 900));
        l.add(101, r"arka:C:\b.exe", 300);
        l.add(101, r"arka:C:\c.exe", 40);
        l.add(101, r"D:\yeni\b.exe", 10);
        let apps: Vec<_> = l.apps(100..=101).into_iter().map(|a| (app_name(&a.path), a.front, a.back)).collect();
        assert_eq!(apps, [("B".into(), 115, 300), ("A".into(), 60, 0), ("C".into(), 0, 40)]);
        l.add(101, "site:YouTube", 50);
        assert_eq!(l.sites(101), [("YouTube".to_string(), 50)]);
        assert_eq!(l.apps(100..=101).len(), 3, "site program sayılmaz");
        assert_eq!(l.total(101), 110, "arka plan ve siteler toplama girmez");
        assert!(l.knows(r"C:\b.exe") && !l.knows(r"C:\c.exe"));
        assert_eq!(Log::parse(&l.to_text()), l);
        assert_eq!(Log::parse("bozuk\n1\t2\n"), Log::default());
        l.add(200, "x", 1);
        assert_eq!(l.total(101), 0);
    }

    #[test]
    fn dates_and_text() {
        // 22 Aralık 2026 salıdır: 1601'in ilk gününden 155.584 gün sonra.
        assert_eq!(day_name(155_584 - 155_584 % 7), "Pzt");
        assert_eq!((fmt_secs(9), fmt_secs(200), fmt_secs(7500)), ("9 sn".into(), "3 dk".into(), "2 sa 5 dk".into()));
        assert_eq!(date(0), (1601, 1, 1));
        assert_eq!((date(155_584), day_name(155_584)), ((2026, 12, 23), "Çar"));
    }
}
