//! Kara kutu: bar çökerse neyin yapıldığını bekçi kaydeder.
//!
//! Son işler bar ile bekçinin ortak belleğinde durur. Hata anında bar yalnızca
//! haber verip bekler; dökümü bekçi alır, çünkü bozuk bellekle dosya yazılamaz.
//! Döküm yalnızca çağrı yığınlarını taşır ve bilgisayardan çıkmaz.

use crate::settings::data_file;
use std::io::Write;
use std::os::windows::io::AsRawHandle;
use std::process::Child;
use std::sync::atomic::{AtomicPtr, AtomicU32, AtomicU64, Ordering::Relaxed, Ordering::SeqCst};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Diagnostics::Debug::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::*;
use windows::core::{BOOL, HSTRING};

/// Bekçinin verdiği ad; bar ortak belleği bununla bulur.
pub const NAME: &str = "PCBAR_KUTU";
const HEAP: u32 = 0xC000_0374;
const DUMP: &str = "cokme.dmp";
const KEPT: usize = 48;

#[repr(C)]
struct Step {
    /// En çok 8 harflik ad.
    name: AtomicU64,
    tick: AtomicU32,
    thread: AtomicU32,
}

#[repr(C)]
struct Shared {
    /// Çökmenin kodu; 0 ise yok.
    code: AtomicU32,
    thread: AtomicU32,
    /// Hata bilgisinin bardaki adresi; bellek denetimi bulduysa 0.
    pointers: AtomicU64,
    next: AtomicU32,
    steps: [Step; KEPT],
}

static SHARED: AtomicPtr<Shared> = AtomicPtr::new(std::ptr::null_mut());
static EVENTS: [AtomicPtr<core::ffi::c_void>; 2] = [const { AtomicPtr::new(std::ptr::null_mut()) }; 2];

fn pack(name: &str) -> u64 {
    let mut b = [0u8; 8];
    name.bytes().take(8).enumerate().for_each(|(i, c)| b[i] = c);
    u64::from_le_bytes(b)
}

fn unpack(name: u64) -> String {
    name.to_le_bytes().iter().take_while(|b| **b != 0).map(|b| *b as char).collect()
}

/// Bir işe başlandığını not eder. Bellek ayırmaz, çok ucuzdur.
pub fn step(name: &'static str) {
    let p = SHARED.load(Relaxed);
    if p.is_null() {
        return;
    }
    let s = unsafe { &*p };
    let at = &s.steps[s.next.fetch_add(1, Relaxed) as usize % KEPT];
    at.name.store(pack(name), Relaxed);
    at.tick.store(unsafe { GetTickCount() }, Relaxed);
    at.thread.store(unsafe { GetCurrentThreadId() }, Relaxed);
}

/// Adlar: ortak bellek, "hata var" ve "kaydettim".
fn names(id: &str) -> [HSTRING; 3] {
    ["Bellek", "Hata", "Tamam"].map(|k| HSTRING::from(format!("Local\\PCBar.{id}.{k}")))
}

/// Barın içinde, en başta çağrılır.
pub fn install() {
    let Ok(id) = std::env::var(NAME) else { return };
    let [memory, bad, done] = names(&id);
    unsafe {
        let Ok(map) = OpenFileMappingW(FILE_MAP_WRITE.0, false, &memory) else { return };
        let view = MapViewOfFile(map, FILE_MAP_WRITE, 0, 0, size_of::<Shared>());
        let (Ok(bad), Ok(done)) =
            (OpenEventW(EVENT_MODIFY_STATE, false, &bad), OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, &done))
        else {
            return;
        };
        if view.Value.is_null() {
            return;
        }
        EVENTS[0].store(bad.0, SeqCst);
        EVENTS[1].store(done.0, SeqCst);
        SHARED.store(view.Value.cast(), SeqCst);
        // Bozuk yığın hatası yalnızca ilkinden, diğerleri ikincisinden geçer.
        AddVectoredExceptionHandler(1, Some(first));
        SetUnhandledExceptionFilter(Some(last));
    }
    std::panic::set_hook(Box::new(|why| {
        // Panik mesajı kullanıcı verisi taşıyabilir, yalnızca yeri yazılır.
        let place = why.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        note(&format!("panik {place}"));
        report(0xC000_0409, std::ptr::null());
    }));
}

unsafe extern "system" fn first(info: *mut EXCEPTION_POINTERS) -> i32 {
    let code = unsafe { (*(*info).ExceptionRecord).ExceptionCode.0 as u32 };
    if code == HEAP {
        report(code, info);
    }
    0
}

unsafe extern "system" fn last(info: *const EXCEPTION_POINTERS) -> i32 {
    report(unsafe { (*(*info).ExceptionRecord).ExceptionCode.0 as u32 }, info);
    0
}

/// Bekçiye haber verir ve kaydını bekler. Burada bellek ayrılmaz.
fn report(code: u32, info: *const EXCEPTION_POINTERS) {
    let p = SHARED.load(SeqCst);
    if p.is_null() {
        return;
    }
    unsafe {
        let s = &*p;
        // Yalnızca ilk hata anlatır, sonrakiler onun sonucudur.
        if s.code.compare_exchange(0, code, SeqCst, SeqCst).is_err() {
            return;
        }
        s.thread.store(GetCurrentThreadId(), SeqCst);
        s.pointers.store(info as u64, SeqCst);
        let _ = SetEvent(HANDLE(EVENTS[0].load(SeqCst)));
        WaitForSingleObject(HANDLE(EVENTS[1].load(SeqCst)), 10_000);
    }
}

/// Belleğin sağlam olup olmadığına bakar; bozulma çökmeden önce de görülsün.
pub fn check() {
    unsafe {
        let Ok(heap) = GetProcessHeap() else { return };
        if !SHARED.load(Relaxed).is_null() && HeapValidate(heap, HEAP_FLAGS(0), None) == BOOL(0) {
            report(HEAP, std::ptr::null());
        }
    }
}

/// Bekçinin elindeki uçlar.
pub struct Recorder {
    map: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    bad: HANDLE,
    done: HANDLE,
    pub id: String,
}

impl Drop for Recorder {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(self.view);
            [self.map, self.bad, self.done].into_iter().for_each(|h| drop(CloseHandle(h)));
        }
    }
}

impl Recorder {
    /// `round`: kaçıncı açılış; her barın kaydı ayrıdır.
    pub fn new(round: u32) -> Option<Self> {
        let id = format!("{}.{round}", std::process::id());
        let [memory, bad, done] = names(&id);
        unsafe {
            let bad = CreateEventW(None, true, false, &bad).ok()?;
            let done = CreateEventW(None, true, false, &done).ok()?;
            let size = size_of::<Shared>();
            let map = CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, 0, size as u32, &memory).ok()?;
            let view = MapViewOfFile(map, FILE_MAP_WRITE, 0, 0, size);
            (!view.Value.is_null()).then_some(Self { map, view, bad, done, id })
        }
    }

    /// Bar kapanana kadar uyur; arada hata haberi gelirse kaydeder.
    pub fn watch(&self, child: &Child) {
        let process = HANDLE(child.as_raw_handle());
        unsafe {
            if WaitForMultipleObjects(&[process, self.bad], false, INFINITE).0 == WAIT_OBJECT_0.0 + 1 {
                self.save(child, process);
                let _ = SetEvent(self.done);
            }
        }
    }

    fn save(&self, child: &Child, process: HANDLE) {
        let s = unsafe { &*self.view.Value.cast::<Shared>() };
        let pointers = s.pointers.load(SeqCst);
        let mut text = format!("hata {:#x}, iş parçacığı {}; son işler:", s.code.load(SeqCst), s.thread.load(SeqCst));
        let now = unsafe { GetTickCount() };
        let next = s.next.load(SeqCst);
        for i in (0..next).rev().take(KEPT) {
            let e = &s.steps[i as usize % KEPT];
            let ago = Duration::from_millis(now.wrapping_sub(e.tick.load(Relaxed)) as u64);
            text += &format!(" {}@{}-{:.1}sn", unpack(e.name.load(Relaxed)), e.thread.load(Relaxed), ago.as_secs_f32());
        }
        note(&text);
        unsafe {
            let path = HSTRING::from(data_file(DUMP).as_os_str());
            let Ok(file) = CreateFileW(&path, GENERIC_WRITE.0, FILE_SHARE_NONE, None, CREATE_ALWAYS, Default::default(), None)
            else {
                return;
            };
            let e = MINIDUMP_EXCEPTION_INFORMATION {
                ThreadId: s.thread.load(SeqCst),
                ExceptionPointers: pointers as *mut _,
                ClientPointers: true.into(),
            };
            let kind = MiniDumpWithThreadInfo | MiniDumpWithUnloadedModules;
            let e = (pointers != 0).then_some(&raw const e);
            let _ = MiniDumpWriteDump(process, child.id(), file, kind, e, None, None);
            let _ = CloseHandle(file);
        }
    }
}

/// `cokme.txt` dosyasına bir satır ekler.
pub fn note(text: &str) {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let file = std::fs::OpenOptions::new().create(true).append(true).open(data_file("cokme.txt"));
    if let Ok(mut f) = file {
        let when = format!("{}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
        let _ = writeln!(f, "{when}  {text}");
    }
}

/// Yalnızca deneme derlemesinde: `PCBAR_BOZ` verilirse belleği bilerek bozar.
#[cfg(debug_assertions)]
pub fn break_on_purpose() {
    let Ok(how) = std::env::var("PCBAR_BOZ") else { return };
    std::thread::spawn(move || unsafe {
        std::thread::sleep(Duration::from_secs(4));
        step("boz");
        let heap = GetProcessHeap().unwrap();
        match how.as_str() {
            "panik" => panic!("deneme"),
            "adres" => std::ptr::write_volatile(std::ptr::without_provenance_mut(8), 1u8),
            "cift" => {
                let p = HeapAlloc(heap, HEAP_FLAGS(0), 4000);
                let _ = HeapFree(heap, HEAP_FLAGS(0), Some(p));
                let _ = HeapFree(heap, HEAP_FLAGS(0), Some(p));
            }
            // Taşma: bellek denetimi çökmeden önce bulmalı.
            _ => {
                let p = HeapAlloc(heap, HEAP_FLAGS(0), 60_000).cast::<u8>();
                (60_000..60_032).for_each(|i| std::ptr::write_volatile(p.add(i), 0x41));
                check();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_fit_in_eight_letters() {
        assert_eq!(unpack(pack("kapak")), "kapak");
        assert_eq!(unpack(pack("cok-uzun-ad")), "cok-uzun");
        assert_eq!(unpack(pack("")), "");
    }
}
