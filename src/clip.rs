//! Pano geçmişi. Yalnızca bellekte tutulur, bar kapanınca silinir; diske
//! yalnızca sabitlenen metinler yazılır. Parola yöneticilerinin "bunu saklama"
//! işaretine uyulur.

use crate::cover::{self, Cover};
use crate::settings::data_file;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::{CF_DIB, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP, SHCreateMemStream};
use windows::core::{Result, w};

const FILE: &str = "pano.txt";
const MOST: usize = 40;
/// Görüntüler PNG olarak tutulur, yine de az sayıda.
const MOST_IMAGES: usize = 10;
const LONGEST: usize = 200_000;

#[derive(Clone, Debug)]
pub enum Data {
    Text(String),
    Files(Vec<String>),
    Image { png: Arc<Vec<u8>>, w: u32, h: u32, thumb: Arc<Cover> },
}

/// Aynı resmi iki program farklı PNG olarak verebilir; görünüşüne bakılır.
impl PartialEq for Data {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Data::Text(a), Data::Text(b)) => a == b,
            (Data::Files(a), Data::Files(b)) => a == b,
            (Data::Image { w, h, thumb, .. }, Data::Image { w: w2, h: h2, thumb: t2, .. }) => {
                (w, h) == (w2, h2) && thumb == t2
            }
            _ => false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Clip {
    pub id: u64,
    pub data: Data,
    pub pinned: bool,
    pub at: Instant,
}

#[derive(Default)]
pub struct Clips {
    pub items: Vec<Clip>,
    next: u64,
}

impl Clips {
    pub fn load() -> Self {
        let mut out = Self::default();
        let text = std::fs::read_to_string(data_file(FILE)).unwrap_or_default();
        for l in text.lines().rev().filter(|l| !l.is_empty()) {
            out.push(Data::Text(unescape(l)));
            out.items[0].pinned = true;
        }
        out
    }

    fn save(&self) {
        let pinned = self.items.iter().filter(|c| c.pinned);
        let text: String = pinned
            .filter_map(|c| if let Data::Text(t) = &c.data { Some(escape(t) + "\n") } else { None })
            .collect();
        let _ = std::fs::write(data_file(FILE), text);
    }

    /// Yenisi başa gelir. Aynı şey yeniden kopyalanırsa yeri değişir, iğnesi kalır.
    pub fn push(&mut self, data: Data) {
        let old = self.items.iter().position(|c| c.data == data).map(|i| self.items.remove(i));
        self.next += 1;
        let pinned = old.is_some_and(|o| o.pinned);
        self.items.insert(0, Clip { id: self.next, data, pinned, at: Instant::now() });
        let mut images = 0;
        let mut kept = 0;
        self.items.retain(|c| {
            images += matches!(c.data, Data::Image { .. }) as usize;
            kept += 1;
            c.pinned || (kept <= MOST && !(matches!(c.data, Data::Image { .. }) && images > MOST_IMAGES))
        });
    }

    /// Ekrandaki sıra: sabitlenenler önce.
    pub fn shown(&self) -> Vec<&Clip> {
        let (mut a, b): (Vec<_>, Vec<_>) = self.items.iter().partition(|c| c.pinned);
        a.extend(b);
        a
    }

    pub fn get(&self, id: u64) -> Option<&Clip> {
        self.items.iter().find(|c| c.id == id)
    }

    pub fn toggle_pin(&mut self, id: u64) {
        if let Some(c) = self.items.iter_mut().find(|c| c.id == id) {
            c.pinned = !c.pinned;
            self.save();
        }
    }

    pub fn remove(&mut self, id: u64) {
        self.items.retain(|c| c.id != id);
        self.save();
    }

    pub fn clear(&mut self) {
        self.items.retain(|c| c.pinned);
    }
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r")
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut c = s.chars();
    while let Some(ch) = c.next() {
        match (ch, if ch == '\\' { c.next() } else { None }) {
            ('\\', Some('n')) => out.push('\n'),
            ('\\', Some('r')) => out.push('\r'),
            ('\\', Some(x)) => out.push(x),
            _ => out.push(ch),
        }
    }
    out
}

/// Panodan okunan ham hal. Görüntünün işlenmesi ayrı iş parçacığına kalır.
pub enum Raw {
    Ready(Data),
    Bitmap(Vec<u8>),
}

struct Opened;

impl Opened {
    /// Başka program kullanıyorsa kısa süre bekler.
    fn new(hwnd: HWND) -> Option<Self> {
        (0..6).find_map(|_| {
            let ok = unsafe { OpenClipboard(Some(hwnd)) }.is_ok();
            if !ok {
                std::thread::sleep(Duration::from_millis(8));
            }
            ok.then_some(Self)
        })
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

fn bytes(format: u32) -> Option<Vec<u8>> {
    unsafe {
        let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
        let size = GlobalSize(memory);
        let p = GlobalLock(memory).cast::<u8>();
        if p.is_null() {
            return None;
        }
        let out = std::slice::from_raw_parts(p, size).to_vec();
        let _ = GlobalUnlock(memory);
        Some(out)
    }
}

/// Kopyalayan program saklanmasını istemiyor mu.
fn private() -> bool {
    unsafe {
        let has = |f: u32| IsClipboardFormatAvailable(f).is_ok();
        let history = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
        has(RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")))
            || has(RegisterClipboardFormatW(w!("Clipboard Viewer Ignore")))
            || (has(history) && bytes(history).is_some_and(|b| b.iter().all(|b| *b == 0)))
    }
}

pub fn read(hwnd: HWND) -> Option<Raw> {
    unsafe {
        // Bunu biz koyduk, geçmişte zaten var.
        if GetClipboardOwner().is_ok_and(|o| o == hwnd) {
            return None;
        }
        let _open = Opened::new(hwnd)?;
        if private() {
            return None;
        }
        if let Some(t) = text() {
            // Anahtar geçmişte durmasın.
            let fits = !t.trim().is_empty() && t.len() <= LONGEST && !crate::notion::is_key(&t) && !crate::mail::is_app_password(&t);
            return fits.then_some(Raw::Ready(Data::Text(t)));
        }
        if let Ok(h) = GetClipboardData(CF_HDROP.0 as u32) {
            return Some(Raw::Ready(Data::Files(dropped(HDROP(h.0)))));
        }
        bytes(CF_DIB.0 as u32).map(Raw::Bitmap)
    }
}

fn text() -> Option<String> {
    let b = bytes(CF_UNICODETEXT.0 as u32)?;
    let wide: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    Some(String::from_utf16_lossy(&wide))
}

/// Yazma alanına yapıştırmak için panodaki metin.
pub fn read_text(hwnd: HWND) -> String {
    Opened::new(hwnd).and_then(|_open| text()).unwrap_or_default()
}

pub fn dropped(drop: HDROP) -> Vec<String> {
    unsafe {
        (0..DragQueryFileW(drop, u32::MAX, None))
            .map(|i| {
                let mut buf = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
                let n = DragQueryFileW(drop, i, Some(&mut buf)) as usize;
                String::from_utf16_lossy(&buf[..n])
            })
            .collect()
    }
}

/// Panodaki görüntü biçimi, başlığı eksik bir BMP dosyasıdır.
fn bmp_file(dib: &[u8]) -> Option<Vec<u8>> {
    let u32_at = |i: usize| Some(u32::from_le_bytes(dib.get(i..i + 4)?.try_into().ok()?));
    let (header, bits, packing, used) = (u32_at(0)?, u32_at(12)? >> 16, u32_at(16)?, u32_at(32)?);
    let masks = if packing == 3 && header == 40 { 12 } else { 0 };
    let palette = if bits <= 8 && used == 0 { 1 << bits } else { used };
    let start = 14 + header + masks + palette * 4;
    let mut out = b"BM".to_vec();
    out.extend((14 + dib.len() as u32).to_le_bytes());
    out.extend([0; 4]);
    out.extend(start.to_le_bytes());
    out.extend_from_slice(dib);
    Some(out)
}

fn factory() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

fn decoder(wic: &IWICImagingFactory, file: &[u8]) -> Result<IWICBitmapDecoder> {
    unsafe {
        let stream = SHCreateMemStream(Some(file)).ok_or_else(windows::core::Error::from_thread)?;
        wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
    }
}

/// Görüntüyü PNG'ye çevirir ve küçük resmini çıkarır.
fn image(wic: &IWICImagingFactory, source: &IWICBitmapSource) -> Result<Data> {
    unsafe {
        let (mut w, mut h) = (0, 0);
        source.GetSize(&mut w, &mut h)?;
        let stream = SHCreateMemStream(None).ok_or_else(windows::core::Error::from_thread)?;
        let encoder = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(windows::core::Error::from_thread)?;
        frame.Initialize(None)?;
        frame.WriteSource(source, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()?;
        let mut size = 0;
        stream.Seek(0, STREAM_SEEK_END, Some(&mut size))?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut png = vec![0u8; size as usize];
        let mut got = 0;
        stream.Read(png.as_mut_ptr().cast(), png.len() as u32, Some(&mut got)).ok()?;
        png.truncate(got as usize);
        let thumb = cover::square(wic, &decoder(wic, &png)?)?;
        Ok(Data::Image { png: Arc::new(png), w, h, thumb: Arc::new(thumb) })
    }
}

/// Uzun sürebilir, arayüz iş parçacığında çağrılmamalı.
pub fn from_bitmap(dib: &[u8]) -> Option<Data> {
    let wic = factory().ok()?;
    let frame = unsafe { decoder(&wic, &bmp_file(dib)?).ok()?.GetFrame(0).ok()? };
    image(&wic, &windows::core::Interface::cast(&frame).ok()?).ok()
}

/// Ekrandan alınan BGRA noktalardan.
pub fn from_pixels(px: &[u8], w: u32, h: u32) -> Option<Data> {
    let wic = factory().ok()?;
    let b = unsafe { wic.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppBGR, w * 4, px).ok()? };
    image(&wic, &windows::core::Interface::cast(&b).ok()?).ok()
}

unsafe fn give(format: u32, data: &[u8]) {
    unsafe {
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, data.len()) else { return };
        let p = GlobalLock(memory).cast::<u8>();
        if !p.is_null() {
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            let _ = GlobalUnlock(memory);
        }
        // Başarılı olursa bellek artık Windows'undur.
        if p.is_null() || SetClipboardData(format, Some(HANDLE(memory.0))).is_err() {
            let _ = GlobalFree(Some(memory));
        }
    }
}

fn wide_bytes(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// PNG'yi her programın anladığı biçime açar.
fn dib(png: &[u8]) -> Option<Vec<u8>> {
    unsafe {
        let wic = factory().ok()?;
        let frame = decoder(&wic, png).ok()?.GetFrame(0).ok()?;
        let px = WICConvertBitmapSource(&GUID_WICPixelFormat32bppBGR, &frame).ok()?;
        let (mut w, mut h) = (0, 0);
        px.GetSize(&mut w, &mut h).ok()?;
        let row = w as usize * 4;
        let mut top_down = vec![0u8; row * h as usize];
        px.CopyPixels(std::ptr::null(), row as u32, &mut top_down).ok()?;
        let mut out = Vec::with_capacity(40 + top_down.len());
        for n in [40, w, h, 1 | 32 << 16, 0, top_down.len() as u32, 0, 0, 0, 0] {
            out.extend(n.to_le_bytes());
        }
        // Eski programlar satırları aşağıdan yukarı bekler.
        top_down.chunks_exact(row).rev().for_each(|r| out.extend_from_slice(r));
        Some(out)
    }
}

/// Kısa ömürlü gizli bir metin: hiçbir pano geçmişine ve buluta girmez.
pub fn write_secret(hwnd: HWND, text: &str) -> bool {
    unsafe {
        let Some(_open) = Opened::new(hwnd) else { return false };
        if EmptyClipboard().is_err() {
            return false;
        }
        give(CF_UNICODETEXT.0 as u32, &wide_bytes(text));
        for name in [
            w!("ExcludeClipboardContentFromMonitorProcessing"),
            w!("CanIncludeInClipboardHistory"),
            w!("CanUploadToCloudClipboard"),
        ] {
            give(RegisterClipboardFormatW(name), &0u32.to_le_bytes());
        }
        true
    }
}

pub fn write(hwnd: HWND, data: &Data) -> bool {
    let picture = if let Data::Image { png, .. } = data { dib(png) } else { None };
    unsafe {
        let Some(_open) = Opened::new(hwnd) else { return false };
        if EmptyClipboard().is_err() {
            return false;
        }
        match data {
            Data::Text(t) => give(CF_UNICODETEXT.0 as u32, &wide_bytes(t)),
            Data::Files(files) => {
                // DROPFILES: adların başladığı yer, konum, alan ve "geniş harf" işareti.
                let mut out: Vec<u8> = [20u32, 0, 0, 0, 1].into_iter().flat_map(u32::to_le_bytes).collect();
                files.iter().for_each(|f| out.extend(wide_bytes(f)));
                out.extend([0, 0]);
                give(CF_HDROP.0 as u32, &out);
            }
            Data::Image { png, .. } => {
                if let Some(d) = &picture {
                    give(CF_DIB.0 as u32, d);
                }
                give(RegisterClipboardFormatW(w!("PNG")), png);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> Data {
        Data::Text(s.into())
    }

    #[test]
    fn order_pins_and_limits() {
        let mut c = Clips::default();
        for i in 0..60 {
            c.push(text(&i.to_string()));
        }
        assert_eq!(c.items.len(), MOST);
        let id = c.items.iter().find(|c| c.data == text("30")).unwrap().id;
        c.items.iter_mut().find(|c| c.id == id).unwrap().pinned = true;
        assert_eq!(c.shown()[0].data, text("30"));
        c.push(text("30"));
        assert!(c.items[0].pinned && c.items.iter().filter(|c| c.data == text("30")).count() == 1);
        c.clear();
        assert_eq!(c.items.len(), 1);
    }

    #[test]
    fn pinned_text_keeps_its_lines() {
        for s in ["bir\niki\\n üç\r\n", "C:\\yeni", "\\"] {
            assert_eq!(unescape(&escape(s)), s);
            assert!(!escape(s).contains('\n'));
        }
    }

    #[test]
    fn images_survive_the_clipboard_format() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let px: Vec<u8> = (0..60 * 40).flat_map(|i| [(i % 60) as u8 * 4, (i / 60) as u8 * 6, 200, 255]).collect();
        let a = from_pixels(&px, 60, 40).unwrap();
        let Data::Image { png, w, h, .. } = &a else { panic!() };
        assert_eq!((*w, *h), (60, 40));
        let raw = dib(png).unwrap();
        // Son satır başta: aşağıdan yukarı.
        assert_eq!(raw[40..43], px[39 * 60 * 4..39 * 60 * 4 + 3]);
        assert!(from_bitmap(&raw).unwrap() == a, "panodan dönen görüntü aynı olmalı");
        assert!(bmp_file(&[0; 10]).is_none());
    }
}
