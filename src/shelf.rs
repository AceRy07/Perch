//! Dosya rafı: üstüne bırakılan dosyalar yeniden sürüklenene kadar burada
//! bekler. Yalnızca yerleri tutulur, dosyalar yerinden oynamaz.

use crate::settings::data_file;
use windows::Win32::Foundation::{HWND, POINTL};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::core::{HSTRING, Ref, Result, implement};

const FILE: &str = "raf.txt";
/// Panele sığan kadar.
pub const MOST: usize = 15;

#[derive(Default)]
pub struct Shelf {
    pub items: Vec<String>,
}

impl Shelf {
    pub fn load() -> Self {
        let text = std::fs::read_to_string(data_file(FILE)).unwrap_or_default();
        Self { items: text.lines().filter(|l| !l.is_empty()).take(MOST).map(Into::into).collect() }
    }

    pub fn save(&self) {
        let _ = std::fs::write(data_file(FILE), self.items.join("\n"));
    }

    /// Yeniler başa gelir, aynı dosya iki kez durmaz.
    pub fn add(&mut self, paths: Vec<String>) {
        for p in paths.into_iter().rev() {
            self.items.retain(|i| !i.eq_ignore_ascii_case(&p));
            self.items.insert(0, p);
        }
        self.items.truncate(MOST);
    }

    /// Silinen veya başka yere taşınan dosyalar raftan düşer.
    pub fn forget_missing(&mut self) -> bool {
        let before = self.items.len();
        self.items.retain(|p| std::fs::symlink_metadata(p).is_ok());
        self.items.len() != before
    }
}

pub enum Event {
    /// Dosya barın üstüne geldi.
    Over,
    Left,
    Dropped(Vec<String>),
}

#[implement(IDropTarget)]
pub struct Target {
    pub on: fn(Event),
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let files = data.as_ref().is_some_and(|d| unsafe { d.QueryGetData(&format()).is_ok() });
        if files {
            (self.on)(Event::Over);
        }
        unsafe { *effect = if files { keep(*effect) } else { DROPEFFECT_NONE } };
        Ok(())
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe { *effect = keep(*effect) };
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        (self.on)(Event::Left);
        Ok(())
    }

    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        unsafe { *effect = keep(*effect) };
        if let Some(d) = data.as_ref() {
            (self.on)(Event::Dropped(files(d)));
        }
        Ok(())
    }
}

/// Asla "taşındı" denmez, yoksa kaynak program dosyayı siler.
fn keep(allowed: DROPEFFECT) -> DROPEFFECT {
    [DROPEFFECT_LINK, DROPEFFECT_COPY].into_iter().find(|e| allowed.0 & e.0 != 0).unwrap_or(DROPEFFECT_NONE)
}

fn format() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

fn files(data: &IDataObject) -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let Ok(mut medium) = data.GetData(&format()) else { return out };
        let drop = HDROP(medium.u.hGlobal.0);
        for i in 0..DragQueryFileW(drop, u32::MAX, None) {
            let mut buf = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
            let n = DragQueryFileW(drop, i, Some(&mut buf)) as usize;
            out.push(String::from_utf16_lossy(&buf[..n]));
        }
        ReleaseStgMedium(&mut medium);
    }
    out
}

/// Dosyaları sürüklemeye başlar, bırakılana kadar bekler.
/// `moving`: bırakıldığı yere taşınır; değilse kopyalanır.
pub fn drag(hwnd: HWND, paths: &[String], moving: bool) -> Result<()> {
    let Some(data) = data_object(paths) else { return Ok(()) };
    let effect = if moving { DROPEFFECT_MOVE } else { DROPEFFECT_COPY | DROPEFFECT_LINK };
    unsafe { SHDoDragDrop(Some(hwnd), &data, None, effect).map(drop) }
}

fn data_object(paths: &[String]) -> Option<IDataObject> {
    unsafe {
        let mut ids: Vec<*const ITEMIDLIST> = Vec::new();
        for p in paths {
            let mut id = std::ptr::null_mut();
            if SHParseDisplayName(&HSTRING::from(p), None, &mut id, 0, None).is_ok() {
                ids.push(id);
            }
        }
        let array = (!ids.is_empty()).then(|| SHCreateShellItemArrayFromIDLists(&ids).ok()).flatten();
        ids.iter().for_each(|id| ILFree(Some(*id)));
        array?.BindToHandler(None, &BHID_DataObject).ok()
    }
}

/// Dosyanın küçük resmi veya simgesi: kare, ön çarpımlı BGRA.
pub fn picture(path: &str, side: i32) -> Option<Vec<u8>> {
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let size = windows::Win32::Foundation::SIZE { cx: side, cy: side };
        let bitmap = item.GetImage(size, SIIGBF_RESIZETOFIT).ok()?;
        let mut info = BITMAP::default();
        GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some((&raw mut info).cast()));
        let (w, h) = (info.bmWidth.min(side), info.bmHeight.abs().min(side));
        let mut head = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: info.bmWidth,
                biHeight: -info.bmHeight.abs(),
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut px = vec![0u8; (info.bmWidth * info.bmHeight.abs() * 4) as usize];
        let dc = CreateCompatibleDC(None);
        let lines = info.bmHeight.unsigned_abs();
        let read = GetDIBits(dc, bitmap, 0, lines, Some(px.as_mut_ptr().cast()), &mut head, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bitmap.into());
        if read == 0 {
            return None;
        }
        if px.chunks(4).all(|p| p[3] == 0) {
            px.chunks_mut(4).for_each(|p| p[3] = 255);
        }
        // Geniş resimler karenin ortasına.
        let mut out = vec![0u8; (side * side * 4) as usize];
        let (left, top) = ((side - w) / 2, (side - h) / 2);
        for y in 0..h {
            let from = (y * info.bmWidth * 4) as usize;
            let to = (((y + top) * side + left) * 4) as usize;
            let n = (w * 4) as usize;
            out[to..to + n].copy_from_slice(&px[from..from + n]);
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_without_repeats() {
        let mut s = Shelf::default();
        s.add(vec!["a".into(), "b".into()]);
        s.add(vec!["c".into(), "A".into()]);
        assert_eq!(s.items, ["c", "A", "b"]);
        s.add((0..50).map(|i| i.to_string()).collect());
        assert_eq!(s.items.len(), MOST);
        assert!(s.forget_missing() && s.items.is_empty());
    }

    #[test]
    fn never_asks_the_source_to_delete() {
        assert_eq!(keep(DROPEFFECT_MOVE), DROPEFFECT_NONE);
        assert_eq!(keep(DROPEFFECT_COPY | DROPEFFECT_MOVE), DROPEFFECT_COPY);
    }

    /// Rafa konan dosyaların sürüklenince aynen çıktığını gösterir.
    #[test]
    fn files_survive_a_round_trip() {
        unsafe {
            let _ = OleInitialize(None);
        }
        let paths = vec![r"C:\Windows\notepad.exe".to_string(), r"C:\Windows\win.ini".to_string()];
        assert_eq!(files(&data_object(&paths).unwrap()), paths);
        let px = picture(&paths[0], 64).unwrap();
        assert!(px.len() == 64 * 64 * 4 && px.iter().any(|p| *p > 0));
    }
}
