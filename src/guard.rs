//! Hata avı için bellek ayırıcı: her parçanın hemen arkasına yasak bir sayfa
//! koyar. Sınırı aşan ilk yazma anında, suçlunun içinde durur.
//! Yalnızca `cargo ... --features nobetci` ile derlenir.

use std::alloc::{GlobalAlloc, Layout};
use windows::Win32::System::Diagnostics::Debug::*;
use windows::Win32::System::Memory::*;

pub struct Guard;

const PAGE: usize = 4096;

unsafe impl GlobalAlloc for Guard {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        unsafe {
            let size = l.size().next_multiple_of(l.align());
            let pages = size.div_ceil(PAGE);
            let base = VirtualAlloc(None, (pages + 1) * PAGE, MEM_RESERVE, PAGE_NOACCESS);
            if base.is_null() || VirtualAlloc(Some(base), pages * PAGE, MEM_COMMIT, PAGE_READWRITE).is_null() {
                return std::ptr::null_mut();
            }
            base.cast::<u8>().add(pages * PAGE - size)
        }
    }

    unsafe fn dealloc(&self, p: *mut u8, _: Layout) {
        unsafe {
            let base = (p as usize & !(PAGE - 1)) as *mut _;
            // Adres serbest kalmaz: bırakılmış belleğe dokunan da yakalanır.
            let mut info = MEMORY_BASIC_INFORMATION::default();
            VirtualQuery(Some(base), &mut info, size_of::<MEMORY_BASIC_INFORMATION>());
            let _ = VirtualFree(base, info.RegionSize, MEM_DECOMMIT);
        }
    }
}

/// Çökme anındaki çağrı yığınını uygulamanın yanındaki `cokme.txt`ye yazar.
pub fn install() {
    unsafe {
        AddVectoredExceptionHandler(1, Some(report));
    }
}

unsafe extern "system" fn report(info: *mut EXCEPTION_POINTERS) -> i32 {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    unsafe {
        let r = &*(*info).ExceptionRecord;
        let code = r.ExceptionCode.0 as u32;
        // Erişim hatası, bozuk yığın, hatalı bellek işlemi.
        let bad = [0xC000_0005, 0xC000_0374, 0xC000_0409].contains(&code);
        if bad && !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
            let stack = std::backtrace::Backtrace::force_capture();
            let text = format!("kod {code:#x} adres {:?} bilgi {:x?}\n{stack}", r.ExceptionAddress, &r.ExceptionInformation[..2]);
            eprintln!("{text}");
            let _ = std::fs::write(crate::settings::data_file("cokme.txt"), text);
        }
    }
    0
}
