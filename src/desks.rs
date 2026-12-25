//! Pencereyi başka sanal masaüstüne taşır; ekrandaki masaüstü değişmez.
//!
//! Windows başka uygulamaların pencereleri için açık bir işlev sunmuyor.
//! Arayüzün tanımı github.com/MScholtes/VirtualDesktop projesinden (Windows 10 ve 11).
//! Windows bunu değiştirirse kimlikler tutmaz ve işlem hata döner, çökmez.
#![allow(non_snake_case)]

use std::ffi::c_void;
use windows::Win32::Foundation::{E_ACCESSDENIED, E_NOTIMPL, E_POINTER, HWND};
use windows::Win32::System::Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance, IServiceProvider};
use windows::Win32::UI::Shell::Common::IObjectArray;
use windows::core::{GUID, HRESULT, IUnknown, Interface, Result, interface};

const SHELL: GUID = GUID::from_u128(0xC2F03A33_21F5_47FA_B4BB_156362A2F239);
const MANAGER: GUID = GUID::from_u128(0xC5E0CDCA_7B6E_41B2_9FC4_D93975CC467B);

#[interface("1841C6D7-4F9D-42C0-AF41-8747538F10E5")]
unsafe trait IViews: IUnknown {
    unsafe fn GetViews(&self, out: *mut *mut c_void) -> HRESULT;
    unsafe fn GetViewsByZOrder(&self, out: *mut *mut c_void) -> HRESULT;
    unsafe fn GetViewsByAppUserModelId(&self, id: *const u16, out: *mut *mut c_void) -> HRESULT;
    unsafe fn GetViewForHwnd(&self, hwnd: HWND, out: *mut *mut c_void) -> HRESULT;
}

/// Yalnızca bütün sürümlerde aynı sırada duran işlevler yazılıdır. Sonrakiler
/// Windows 11 23H2 ile 24H2 arasında kaydı ama kimlik aynı kaldı: onları
/// çağırmak eski sürümde yanlış işleve gider ve programı çökertirdi.
macro_rules! manager {
    ($name:ident, $id:literal) => {
        #[interface($id)]
        unsafe trait $name: IUnknown {
            unsafe fn GetCount(&self, out: *mut u32) -> HRESULT;
            unsafe fn MoveViewToDesktop(&self, view: *mut c_void, desktop: *mut c_void) -> HRESULT;
            unsafe fn CanViewMoveDesktops(&self, view: *mut c_void, out: *mut i32) -> HRESULT;
            unsafe fn GetCurrentDesktop(&self, out: *mut *mut c_void) -> HRESULT;
            unsafe fn GetDesktops(&self, out: *mut *mut c_void) -> HRESULT;
        }
    };
}
manager!(IDesks11, "53F5CA0B-158F-4124-900C-057158060B27");
manager!(IDesks10, "F31574D6-B682-4CDC-BD56-1827860ABEC6");

macro_rules! desktop {
    ($name:ident, $id:literal) => {
        #[interface($id)]
        unsafe trait $name: IUnknown {
            unsafe fn IsViewVisible(&self, view: *mut c_void, out: *mut i32) -> HRESULT;
            unsafe fn GetId(&self, out: *mut GUID) -> HRESULT;
        }
    };
}
desktop!(IDesktop11, "3F07F4BE-B107-441A-AF0F-39D82529072C");
desktop!(IDesktop10, "FF72FFDD-BE7E-43FC-9C03-AD81681E88E4");

pub fn move_window(hwnd: isize, desktop: &GUID) -> Result<()> {
    crate::recorder::step("tasi");
    unsafe {
        let shell: IServiceProvider = CoCreateInstance(&SHELL, None, CLSCTX_LOCAL_SERVER)?;
        let views: IViews = shell.QueryService(&IViews::IID)?;
        let mut view = std::ptr::null_mut();
        views.GetViewForHwnd(HWND(hwnd as *mut _), &mut view).ok()?;
        let view = owned(view)?;
        macro_rules! go {
            ($manager:ident, $desktop:ident) => {
                if let Ok(desks) = shell.QueryService::<$manager>(&MANAGER) {
                    let mut can = 0;
                    desks.CanViewMoveDesktops(view.as_raw(), &mut can).ok()?;
                    let mut list = std::ptr::null_mut();
                    desks.GetDesktops(&mut list).ok()?;
                    let list: IObjectArray = owned(list)?.cast()?;
                    for i in 0..list.GetCount()? {
                        let d: $desktop = list.GetAt(i)?;
                        let mut id = GUID::zeroed();
                        d.GetId(&mut id).ok()?;
                        if can != 0 && id == *desktop {
                            return desks.MoveViewToDesktop(view.as_raw(), d.as_raw()).ok();
                        }
                    }
                    return Err(E_ACCESSDENIED.into());
                }
            };
        }
        go!(IDesks11, IDesktop11);
        go!(IDesks10, IDesktop10);
        Err(E_NOTIMPL.into())
    }
}

/// Verilen nesnenin sahipliğini alır, işi bitince bırakılır.
unsafe fn owned(p: *mut c_void) -> Result<IUnknown> {
    if p.is_null() { Err(E_POINTER.into()) } else { Ok(unsafe { IUnknown::from_raw(p) }) }
}
