//! Pencereler, uygulamalar ve ses karıştırıcı. Kendi iş parçacığında çalışır,
//! yalnızca bar istediğinde ölçüm yapar.

use crate::desks;
use crate::lang::t;
use crate::logic::{app_name, key_of, sort_apps};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Media::Audio::*;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, GUID, HSTRING, Interface, PCWSTR, PWSTR, Result, w};

#[derive(Clone, Debug, Default)]
pub struct Win {
    pub hwnd: isize,
    pub title: String,
    pub path: String,
}

#[derive(Clone, Debug, Default)]
pub struct Desktop {
    pub id: GUID,
    pub name: String,
    pub current: bool,
    pub windows: Vec<Win>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppRow {
    pub key: u64,
    pub name: String,
    pub path: String,
    pub mem: u64,
    /// Tüm işlemcinin yüzdesi; ilk ölçümde bilinmez.
    pub cpu: Option<f32>,
    /// Penceresi varsa nazikçe kapatılır, yoksa zorla.
    pub windowed: bool,
    /// Bardan kapatıldı, yeniden açılabilir.
    pub closed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Mix {
    pub key: u64,
    pub name: String,
    pub path: String,
    pub value: f32,
    pub muted: bool,
    /// Karıştırıcıda satırı var mı; yer yetmeyenler yalnızca şarkı çubuğu için tutulur.
    pub shown: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub desktops: Vec<Desktop>,
    pub apps: Vec<AppRow>,
    pub mixer: Vec<Mix>,
}

pub enum Cmd {
    Refresh,
    MixSet(u64, f32),
    MixMute(u64, bool),
    Close { key: u64, force: bool },
    Open(u64),
    /// Pencereyi başka masaüstüne taşı; ekran olduğu yerde kalır.
    Move(isize, GUID),
}

/// Bardan kapatılan ve yeniden açılabilecek uygulama.
struct Closed {
    row: AppRow,
    /// Mağaza uygulamaları dosyasından değil bu kimlikle açılır.
    store_id: Option<String>,
}

struct Proc {
    pid: u32,
    path: String,
    mem: u64,
    cpu: Option<f32>,
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

pub fn start(publish: impl Fn(Snapshot) + Send + 'static) -> Sender<Cmd> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        Worker::default().run(&rx, &publish);
    });
    tx
}

#[derive(Default)]
struct Worker {
    times: HashMap<u32, u64>,
    measured: Option<Instant>,
    procs: Vec<Proc>,
    closed: Vec<Closed>,
}

impl Worker {
    fn run(&mut self, rx: &Receiver<Cmd>, publish: &impl Fn(Snapshot)) {
        while let Ok(first) = rx.recv() {
            let mut refresh = false;
            // Biriken istekleri işle, ölçümü bir kez yap.
            for cmd in std::iter::once(first).chain(rx.try_iter()) {
                match cmd {
                    Cmd::Refresh => refresh = true,
                    Cmd::MixSet(key, v) => for_sessions(key, |s| unsafe {
                        let _ = s.SetMasterVolume(v.clamp(0.0, 1.0), std::ptr::null());
                        let _ = s.SetMute(false, std::ptr::null());
                    }),
                    Cmd::MixMute(key, m) => for_sessions(key, |s| unsafe {
                        let _ = s.SetMute(m, std::ptr::null());
                    }),
                    Cmd::Close { key, force } => {
                        self.close(key, force);
                        refresh = true;
                    }
                    Cmd::Open(key) => self.open(key),
                    Cmd::Move(hwnd, id) => {
                        // Olmazsa liste yenilenince pencere eski yerinde görünür.
                        let _ = desks::move_window(hwnd, &id);
                        refresh = true;
                    }
                }
            }
            if refresh {
                publish(self.snapshot());
            }
        }
    }

    fn snapshot(&mut self) -> Snapshot {
        crate::recorder::step("olcum");
        self.measure();
        let windows = windows();
        let mut apps: HashMap<u64, AppRow> = HashMap::new();
        for p in self.procs.iter().filter(|p| !is_system(&p.path)) {
            let key = key_of(&p.path);
            let row = apps.entry(key).or_insert_with(|| AppRow {
                key,
                name: app_name(&p.path),
                path: p.path.clone(),
                ..Default::default()
            });
            row.mem += p.mem;
            row.cpu = p.cpu.map(|c| c + row.cpu.unwrap_or(0.0)).or(row.cpu);
        }
        for (w, _) in &windows {
            if let Some(a) = apps.get_mut(&key_of(&w.path)) {
                a.windowed = true;
            }
        }
        self.closed.retain(|c| !apps.contains_key(&c.row.key));
        let closed = self.closed.iter().map(|c| c.row.clone()).collect();
        Snapshot { desktops: desktops(windows), apps: sort_apps(apps.into_values().collect(), closed), mixer: mixer() }
    }

    fn measure(&mut self) {
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        // Uzun aradan sonraki ortalama yanıltır, o durumda yüzde gösterme.
        let span = self.measured.map(|m| m.elapsed().as_secs_f64()).filter(|s| (0.3..6.0).contains(s));
        let before = std::mem::take(&mut self.times);
        self.measured = Some(Instant::now());
        self.procs.clear();
        for pid in pids() {
            let Some(h) = open_process(pid) else { continue };
            let Some(path) = process_path(&h) else { continue };
            let time = cpu_time(&h);
            let cpu = span.zip(before.get(&pid)).map(|(s, b)| {
                (time.saturating_sub(*b) as f64 / 1e7 / s / cores * 100.0) as f32
            });
            self.times.insert(pid, time);
            self.procs.push(Proc { pid, path, mem: memory(&h), cpu });
        }
    }

    fn close(&mut self, key: u64, force: bool) {
        let group: Vec<&Proc> = self.procs.iter().filter(|p| key_of(&p.path) == key).collect();
        let Some(path) = group.first().map(|p| p.path.clone()) else { return };
        let store_id = group.iter().find_map(|p| store_id(p.pid));
        if force {
            for p in &group {
                terminate(p.pid, &path);
            }
        } else {
            for (w, _) in windows().iter().filter(|(w, _)| key_of(&w.path) == key) {
                close_window(w.hwnd);
            }
        }
        self.closed.retain(|c| c.row.key != key);
        let row = AppRow { key, name: app_name(&path), path, closed: true, ..Default::default() };
        self.closed.insert(0, Closed { row, store_id });
        self.closed.truncate(3);
    }

    fn open(&self, key: u64) {
        let Some(c) = self.closed.iter().find(|c| c.row.key == key) else { return };
        let target = match &c.store_id {
            Some(id) => format!("shell:AppsFolder\\{id}"),
            None => c.row.path.clone(),
        };
        let dir = std::path::Path::new(&c.row.path).parent().map(|p| p.to_string_lossy().into_owned());
        let dir = HSTRING::from(dir.unwrap_or_default());
        unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(target), None, &dir, SW_SHOWNORMAL) };
    }
}

/// Pencereye "kapan" der; uygulama kaydetmeyi sorabilir.
pub fn close_window(hwnd: isize) {
    unsafe {
        let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

/// Windows'un kurulu olduğu klasör, küçük harfle ve sonunda ters bölüyle.
fn windows_folder() -> &'static str {
    static FOLDER: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    FOLDER.get_or_init(|| {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        format!("{}\\", root.trim_end_matches('\\').to_ascii_lowercase())
    })
}

pub fn is_system(path: &str) -> bool {
    path.to_ascii_lowercase().starts_with(windows_folder())
        || std::env::current_exe().is_ok_and(|e| e.to_string_lossy().eq_ignore_ascii_case(path))
}

fn pids() -> Vec<u32> {
    processes(|_| true)
}

pub fn pids_named(exe: &str) -> Vec<u32> {
    processes(|name| name.eq_ignore_ascii_case(exe))
}

fn processes(wanted: impl Fn(&str) -> bool) -> Vec<u32> {
    let mut out = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map(Handle) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap.0, &mut e).is_ok();
        while more {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            if wanted(&String::from_utf16_lossy(&e.szExeFile[..n])) {
                out.push(e.th32ProcessID);
            }
            more = Process32NextW(snap.0, &mut e).is_ok();
        }
    }
    out
}

/// Bir sürecin komut satırı, çalıştığı klasör ve açıldığı an (1970'ten beri saniye).
pub struct Launch {
    pub path: String,
    pub command: String,
    pub folder: String,
    pub started: f64,
}

/// Başka bir programın belleğinden yalnızca açılış bilgilerini okur.
pub fn launch_of(pid: u32) -> Option<Launch> {
    use windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
    use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    // 64 bit Windows'ta PEB ve açılış parametrelerinin yerleri.
    const PARAMETERS: usize = 0x20;
    const FOLDER: usize = 0x38;
    const COMMAND: usize = 0x70;
    unsafe {
        let h = Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, false, pid).ok()?);
        let read = |at: usize, to: &mut [u8]| {
            ReadProcessMemory(h.0, at as *const _, to.as_mut_ptr().cast(), to.len(), None).ok()
        };
        let number = |at: usize| {
            let mut b = [0u8; 8];
            read(at, &mut b).map(|_| usize::from_le_bytes(b))
        };
        let text = |at: usize| {
            // UNICODE_STRING: ilk iki bayt uzunluk, sekizinciden sonrası adres.
            let mut b = vec![0u8; (number(at)? & 0xFFFF).min(16 * 1024)];
            read(number(at + 8)?, &mut b)?;
            let wide: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            Some(String::from_utf16_lossy(&wide))
        };
        let mut basic = [0usize; 6];
        let size = size_of_val(&basic) as u32;
        let out = basic.as_mut_ptr().cast();
        NtQueryInformationProcess(h.0, ProcessBasicInformation, out, size, std::ptr::null_mut()).ok().ok()?;
        let parameters = number(basic[1] + PARAMETERS)?;
        let mut t = [FILETIME::default(); 4];
        let [made, ended, kernel, user] = &mut t;
        GetProcessTimes(h.0, made, ended, kernel, user).ok()?;
        let ticks = ((made.dwHighDateTime as u64) << 32) | made.dwLowDateTime as u64;
        Some(Launch {
            path: process_path(&h).unwrap_or_default(),
            command: text(parameters + COMMAND)?,
            folder: text(parameters + FOLDER)?,
            started: ticks as f64 / 1e7 - 11_644_473_600.0,
        })
    }
}

fn open_process(pid: u32) -> Option<Handle> {
    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok().map(Handle) }
}

fn process_path(h: &Handle) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    unsafe { QueryFullProcessImageNameW(h.0, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).ok()? };
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

/// Çalışan programlar; Windows'un kendi parçaları hariç.
pub fn running_paths() -> std::collections::BTreeSet<String> {
    let path = |pid| open_process(pid).and_then(|h| process_path(&h));
    pids().into_iter().filter_map(path).filter(|p| !is_system(p)).collect()
}

/// Çalışan her süreç ve dosyası.
pub fn processes_with_paths() -> Vec<(u32, String)> {
    let path = |pid| Some((pid, process_path(&open_process(pid)?)?));
    pids().into_iter().filter_map(path).collect()
}

/// Herhangi bir masaüstünde penceresi olan programlar.
pub fn windowed_paths() -> std::collections::HashSet<String> {
    windows().into_iter().map(|w| w.0.path).collect()
}

pub fn window_path(h: HWND) -> Option<String> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    process_path(&open_process(pid)?)
}

/// Bir programın işlemci yükü, iki soruş arasındaki ortalama.
#[derive(Default)]
pub struct Load {
    last: Option<(Instant, u64)>,
}

impl Load {
    pub fn percent(&mut self, exe: &str) -> Option<f32> {
        let time = pids_named(exe).into_iter().filter_map(open_process).map(|h| cpu_time(&h)).sum::<u64>();
        let last = self.last.replace((Instant::now(), time));
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let (at, before) = last.filter(|_| time > 0)?;
        // Program yeniden açıldıysa toplam düşer; o aralığı sayma.
        Some((time.checked_sub(before)? as f64 / 1e7 / at.elapsed().as_secs_f64() / cores * 100.0) as f32)
    }
}

fn cpu_time(h: &Handle) -> u64 {
    let mut t = [FILETIME::default(); 4];
    let [a, b, kernel, user] = &mut t;
    unsafe {
        let _ = GetProcessTimes(h.0, a, b, kernel, user);
    }
    let n = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
    n(t[2]) + n(t[3])
}

/// Görev Yöneticisi'nin gösterdiği değer: yalnızca o işleme ait bellek.
fn memory(h: &Handle) -> u64 {
    let mut m = PROCESS_MEMORY_COUNTERS_EX2::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
    let ok = unsafe { GetProcessMemoryInfo(h.0, (&raw mut m).cast(), size).is_ok() };
    if ok { m.PrivateWorkingSetSize as u64 } else { 0 }
}

fn store_id(pid: u32) -> Option<String> {
    let h = open_process(pid)?;
    let mut buf = [0u16; 256];
    let mut len = buf.len() as u32;
    let r = unsafe { GetApplicationUserModelId(h.0, &mut len, Some(PWSTR(buf.as_mut_ptr()))) };
    (r == ERROR_SUCCESS && len > 1).then(|| String::from_utf16_lossy(&buf[..len as usize - 1]))
}

pub fn terminate(pid: u32, path: &str) {
    unsafe {
        let access = PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION;
        let Ok(h) = OpenProcess(access, false, pid).map(Handle) else { return };
        // Numara bu arada başka bir uygulamaya geçmiş olabilir.
        if process_path(&h).as_deref() == Some(path) {
            let _ = TerminateProcess(h.0, 1);
        }
    }
}

unsafe extern "system" fn collect(hwnd: HWND, out: LPARAM) -> BOOL {
    unsafe { (*(out.0 as *mut Vec<HWND>)).push(hwnd) };
    BOOL(1)
}

/// Görev çubuğunda da görünen pencereler ve bulundukları masaüstünün kimliği.
pub(crate) fn windows() -> Vec<(Win, GUID)> {
    crate::recorder::step("pencere");
    let mut all: Vec<HWND> = Vec::new();
    let mut out = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&raw mut all as isize));
        let Ok(vd) = CoCreateInstance::<_, IVirtualDesktopManager>(&VirtualDesktopManager, None, CLSCTX_ALL) else {
            return out;
        };
        for h in all {
            let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
            let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
            if !IsWindowVisible(h).as_bool()
                || ex.contains(WS_EX_TOOLWINDOW)
                || (owned && !ex.contains(WS_EX_APPWINDOW))
            {
                continue;
            }
            let Ok(desk) = vd.GetWindowDesktopId(h) else { continue };
            if desk == GUID::zeroed() {
                continue;
            }
            // Diğer masaüstündekiler de gizli sayılır; bu masaüstünde gizliyse hayalettir.
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
            if cloaked != 0 && vd.IsWindowOnCurrentVirtualDesktop(h).is_ok_and(|b| b.as_bool()) {
                continue;
            }
            let mut buf = [0u16; 256];
            let n = GetWindowTextW(h, &mut buf).max(0) as usize;
            if n == 0 {
                continue;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let path = open_process(pid).and_then(|p| process_path(&p)).unwrap_or_default();
            out.push((Win { hwnd: h.0 as isize, title: String::from_utf16_lossy(&buf[..n]), path }, desk));
        }
    }
    // Sabit sıra: liste yenilenince satırlar farenin altından kaymasın.
    out.sort_by(|a, b| (&a.0.path, a.0.hwnd).cmp(&(&b.0.path, b.0.hwnd)));
    out
}

const VD_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops";

fn registry(key: &str, value: PCWSTR, kind: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; 2048];
    let mut len = buf.len() as u32;
    let r = unsafe {
        let data = Some(buf.as_mut_ptr().cast());
        RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), value, kind, None, data, Some(&mut len))
    };
    (r == ERROR_SUCCESS).then(|| {
        buf.truncate(len as usize);
        buf
    })
}

fn guids(bytes: &[u8]) -> Vec<GUID> {
    let read = |c: &[u8]| unsafe { std::ptr::read_unaligned(c.as_ptr().cast::<GUID>()) };
    bytes.chunks_exact(16).map(read).collect()
}

fn desktops(windows: Vec<(Win, GUID)>) -> Vec<Desktop> {
    let mut ids = registry(VD_KEY, w!("VirtualDesktopIDs"), RRF_RT_REG_BINARY).map(|b| guids(&b)).unwrap_or_default();
    let current = registry(VD_KEY, w!("CurrentVirtualDesktop"), RRF_RT_REG_BINARY)
        // Windows 10 bunu oturuma özel yerde tutar.
        .or_else(|| {
            let mut session = 0;
            unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session).ok()? };
            let key = format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\SessionInfo\{session}\VirtualDesktops");
            registry(&key, w!("CurrentVirtualDesktop"), RRF_RT_REG_BINARY)
        })
        .and_then(|b| guids(&b).first().copied())
        .or(ids.first().copied());
    // Hiç ikinci masaüstü açılmadıysa kayıt boştur, pencerelerden öğren.
    for (_, d) in &windows {
        if !ids.contains(d) {
            ids.push(*d);
        }
    }
    let mut out: Vec<Desktop> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| Desktop {
            id: *id,
            name: desktop_name(id).unwrap_or_else(|| format!("{} {}", t("Masaüstü"), i + 1)),
            current: Some(*id) == current || ids.len() == 1,
            windows: Vec::new(),
        })
        .collect();
    for (w, d) in windows {
        if let Some(i) = ids.iter().position(|x| *x == d) {
            out[i].windows.push(w);
        }
    }
    out
}

/// Kullanıcı masaüstüne ad verdiyse o ad.
fn desktop_name(id: &GUID) -> Option<String> {
    let bytes = registry(&format!("{VD_KEY}\\Desktops\\{{{id:?}}}"), w!("Name"), RRF_RT_REG_SZ)?;
    let wide: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let name = String::from_utf16_lossy(&wide);
    let name = name.trim_end_matches('\0').trim();
    (!name.is_empty()).then(|| name.to_string())
}

const SYSTEM_SOUNDS: &str = "Sistem sesleri";

fn sessions() -> Result<Vec<(String, IAudioSessionControl2)>> {
    crate::recorder::step("ses");
    let mut out = Vec::new();
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let list = manager.GetSessionEnumerator()?;
        for i in 0..list.GetCount()? {
            let Ok(c) = list.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            if c.GetState() == Ok(AudioSessionStateExpired) {
                continue;
            }
            let path = if c.IsSystemSoundsSession() == S_OK {
                SYSTEM_SOUNDS.to_string()
            } else {
                let pid = c.GetProcessId().unwrap_or(0);
                match open_process(pid).and_then(|h| process_path(&h)) {
                    Some(p) => p,
                    None => continue,
                }
            };
            out.push((path, c));
        }
    }
    Ok(out)
}

/// Bir uygulamanın birden çok ses kanalı olabilir, hepsi tek satırda toplanır.
pub(crate) fn mixer() -> Vec<Mix> {
    const ROWS: usize = 5;
    let mut rows: Vec<(bool, Mix)> = Vec::new();
    for (path, c) in sessions().unwrap_or_default() {
        let Ok(v) = c.cast::<ISimpleAudioVolume>() else { continue };
        let (key, active) = (key_of(&path), unsafe { c.GetState() } == Ok(AudioSessionStateActive));
        let (value, muted) =
            unsafe { (v.GetMasterVolume().unwrap_or(1.0), v.GetMute().is_ok_and(|m| m.as_bool())) };
        if let Some(r) = rows.iter_mut().find(|r| r.1.key == key) {
            // Çubuk, ses çıkaran kanalın seviyesini göstersin.
            if active && !r.0 {
                (r.0, r.1.value, r.1.muted) = (true, value, muted);
            }
            continue;
        }
        rows.push((active, Mix { key, name: if path == SYSTEM_SOUNDS { t(SYSTEM_SOUNDS).into() } else { app_name(&path) }, path, value, muted, shown: false }));
    }
    // Yer yetmezse ses çıkaranlar kalsın; gösterilenler ada göre sabit dursun.
    rows.sort_by_key(|r| !r.0);
    rows.iter_mut().take(ROWS).for_each(|r| r.1.shown = true);
    rows.sort_by_key(|r| (r.1.path == SYSTEM_SOUNDS, r.1.name.to_lowercase()));
    rows.into_iter().map(|r| r.1).collect()
}

fn for_sessions(key: u64, f: impl Fn(&ISimpleAudioVolume)) {
    for (_, c) in sessions().unwrap_or_default().iter().filter(|(p, _)| key_of(p) == key) {
        if let Ok(v) = c.cast::<ISimpleAudioVolume>() {
            f(&v);
        }
    }
}

#[cfg(test)]
pub(crate) fn snapshot_loop(go: impl Fn() -> bool) -> usize {
    let (mut w, mut n) = (Worker::default(), 0);
    while go() {
        w.snapshot();
        n += 1;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zararsız bir uygulamayı kapatır, geri açar, zorla kapatır:
    /// PCBAR_DENEME=<exe> cargo test kapat -- --ignored
    #[test]
    #[ignore]
    fn kapat_ve_ac() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let exe = std::env::var("PCBAR_DENEME").unwrap();
        let key = key_of(&exe);
        let mut w = Worker::default();
        let wait = |w: &mut Worker, closed: bool| {
            for _ in 0..40 {
                std::thread::sleep(std::time::Duration::from_millis(150));
                let s = w.snapshot();
                if s.apps.iter().any(|a| a.key == key && a.closed == closed && a.windowed != closed) {
                    return;
                }
            }
            panic!("beklenen durum gelmedi, kapalı: {closed}");
        };
        let mut child = std::process::Command::new(&exe).spawn().unwrap();
        wait(&mut w, false);
        w.close(key, false);
        child.wait().unwrap();
        wait(&mut w, true);
        w.open(key);
        wait(&mut w, false);
        w.close(key, true);
        wait(&mut w, true);
    }

    /// Kendi penceresini ikinci masaüstüne taşıyıp geri getirir, ekran yerinde kalır:
    /// PCBAR_DENEME=<exe> cargo test tasi -- --ignored
    #[test]
    #[ignore]
    fn masaustune_tasi() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let exe = std::env::var("PCBAR_DENEME").unwrap();
        let mut child = std::process::Command::new(&exe).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1200));
        let look = || desktops(windows());
        let home = |d: &[Desktop]| d.iter().position(|d| d.windows.iter().any(|w| w.path == exe));
        let before = look();
        let from = home(&before).unwrap();
        let to = (0..before.len()).find(|i| *i != from).expect("ikinci masaüstü yok");
        let hwnd = before[from].windows.iter().find(|w| w.path == exe).unwrap().hwnd;
        let mut seen = Vec::new();
        for target in [to, from] {
            let moved = desks::move_window(hwnd, &before[target].id);
            std::thread::sleep(std::time::Duration::from_millis(400));
            let now = look();
            seen.push((moved, home(&now), now.iter().position(|d| d.current)));
        }
        let _ = child.kill();
        println!("{from} -> {to}: {seen:?}");
        let screen = before.iter().position(|d| d.current);
        assert_eq!(seen, [(Ok(()), Some(to), screen), (Ok(()), Some(from), screen)]);
    }

    /// Gerçek bilgisayardan okur, hiçbir şeyi değiştirmez.
    #[test]
    fn reads_this_computer() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut w = Worker::default();
        w.snapshot();
        std::thread::sleep(std::time::Duration::from_millis(500));
        let t = Instant::now();
        let s = w.snapshot();
        println!("ölçüm süresi: {:?}", t.elapsed());
        for d in &s.desktops {
            println!("{} (şu an: {}): {} pencere", d.name, d.current, d.windows.len());
        }
        for a in s.apps.iter().take(6) {
            println!("{} {} MB {:?} pencereli: {}", a.name, a.mem >> 20, a.cpu, a.windowed);
        }
        for m in &s.mixer {
            println!("ses {} {:.2} sessiz: {}", m.name, m.value, m.muted);
        }
        assert_eq!(s.desktops.iter().filter(|d| d.current).count(), 1);
        assert!(!s.apps.is_empty() && s.apps[0].mem > 0 && s.apps[0].cpu.is_some());
        assert!(s.apps.iter().all(|a| !is_system(&a.path)));
        assert!(s.apps.windows(2).all(|p| p[0].mem >= p[1].mem));
    }
}
