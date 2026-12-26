//! Ekrandan alan seçme, yazı okuma ve renk alma. Ekranın o anki görüntüsü
//! karartılıp üstünde seçim yapılır; görüntü bilgisayardan dışarı çıkmaz.

use std::cell::RefCell;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, SetFocus, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Want {
    Area,
    Text,
    Color,
}

pub enum Got {
    /// BGRA noktalar, genişlik, yükseklik.
    Area(Vec<u8>, u32, u32),
    Color([u8; 3]),
}

/// Bellekteki bir ekran görüntüsü.
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u8,
    w: i32,
    h: i32,
}

impl Canvas {
    fn new(w: i32, h: i32) -> Result<Self> {
        unsafe {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            SelectObject(dc, bitmap.into());
            Ok(Self { dc, bitmap, bits: bits.cast(), w, h })
        }
    }

    fn pixels(&self) -> &[u8] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts(self.bits, (self.w * self.h * 4) as usize)
        }
    }

    fn pixel(&self, x: i32, y: i32) -> [u8; 3] {
        let (x, y) = (x.clamp(0, self.w - 1), y.clamp(0, self.h - 1));
        let i = ((y * self.w + x) * 4) as usize;
        let p = &self.pixels()[i..i + 3];
        [p[2], p[1], p[0]]
    }

    fn crop(&self, r: RECT) -> (Vec<u8>, u32, u32) {
        let (w, h) = ((r.right - r.left) as usize, (r.bottom - r.top) as usize);
        let px = self.pixels();
        let mut out = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            let from = ((r.top as usize + y) * self.w as usize + r.left as usize) * 4;
            out.extend_from_slice(&px[from..from + w * 4]);
        }
        (out, w as u32, h as u32)
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

struct Overlay {
    hwnd: HWND,
    want: Want,
    done: fn(Want, Option<Got>),
    screen: Canvas,
    dim: Canvas,
    back: Canvas,
    from: Option<POINT>,
    at: POINT,
    font: HFONT,
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.font.into());
        }
    }
}

thread_local! {
    static OVERLAY: RefCell<Option<Overlay>> = const { RefCell::new(None) };
}

/// Seçim ekranını açar. Sonuç, seçim bitince veya vazgeçilince `done`a gelir.
pub fn start(want: Want, done: fn(Want, Option<Got>)) -> Result<()> {
    if OVERLAY.with(|o| o.borrow().is_some()) {
        return Ok(());
    }
    unsafe {
        let m = |i| GetSystemMetrics(i);
        let (x, y) = (m(SM_XVIRTUALSCREEN), m(SM_YVIRTUALSCREEN));
        let (w, h) = (m(SM_CXVIRTUALSCREEN), m(SM_CYVIRTUALSCREEN));
        // Barın gizlenmiş hali ekrana yansısın.
        let _ = DwmFlush();
        let _ = DwmFlush();
        let (screen, dim, back) = (Canvas::new(w, h)?, Canvas::new(w, h)?, Canvas::new(w, h)?);
        let desk = GetDC(None);
        let copied = BitBlt(screen.dc, 0, 0, w, h, Some(desk), x, y, SRCCOPY);
        ReleaseDC(None, desk);
        copied?;
        let _ = GdiFlush();
        let to = std::slice::from_raw_parts_mut(dim.bits, (w * h * 4) as usize);
        for (t, f) in to.iter_mut().zip(screen.pixels()) {
            *t = (*f as u16 * 140 / 256) as u8;
        }

        let class = w!("PerchSecim");
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        // İkinci açılışta sınıf zaten kayıtlıdır.
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_CROSS)?,
            lpszClassName: class,
            ..Default::default()
        });
        let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        let hwnd = CreateWindowExW(style, class, w!("Perch"), WS_POPUP, x, y, w, h, None, None, Some(instance), None)?;
        let font = CreateFontW(
            18,
            0,
            0,
            0,
            600,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        );
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        let _ = ScreenToClient(hwnd, &mut at);
        let new = Overlay { hwnd, want, done, screen, dim, back, from: None, at, font };
        OVERLAY.with(|o| *o.borrow_mut() = Some(new));
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
    }
    Ok(())
}

/// Sürüklenen köşelerden alan; ekranın dışına taşmaz.
fn area(a: POINT, b: POINT, w: i32, h: i32) -> RECT {
    RECT {
        left: a.x.min(b.x).clamp(0, w),
        top: a.y.min(b.y).clamp(0, h),
        right: a.x.max(b.x).clamp(0, w),
        bottom: a.y.max(b.y).clamp(0, h),
    }
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

impl Overlay {
    fn paint(&self, dc: HDC) {
        let (w, h) = (self.back.w, self.back.h);
        let b = self.back.dc;
        unsafe {
            let base = if self.want == Want::Color { &self.screen } else { &self.dim };
            let _ = BitBlt(b, 0, 0, w, h, Some(base.dc), 0, 0, SRCCOPY);
            SelectObject(b, self.font.into());
            SetBkMode(b, TRANSPARENT);
            SetTextColor(b, COLORREF(0x00FF_FFFF));
            if self.want == Want::Color {
                self.loupe(b);
            } else if let Some(from) = self.from {
                let r = area(from, self.at, w, h);
                let (rw, rh) = (r.right - r.left, r.bottom - r.top);
                let _ = BitBlt(b, r.left, r.top, rw, rh, Some(self.screen.dc), r.left, r.top, SRCCOPY);
                let edge = RECT { left: r.left - 1, top: r.top - 1, right: r.right + 1, bottom: r.bottom + 1 };
                FrameRect(b, &edge, HBRUSH(GetStockObject(WHITE_BRUSH).0));
                self.label(b, &format!("{rw} × {rh}"), r.left, if r.top > 34 { r.top - 32 } else { r.bottom + 6 });
            }
            let _ = BitBlt(dc, 0, 0, w, h, Some(b), 0, 0, SRCCOPY);
        }
    }

    fn label(&self, dc: HDC, text: &str, x: i32, y: i32) {
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut r = RECT { left: x, top: y, right: x + 12 + wide.len() as i32 * 11, bottom: y + 26 };
        unsafe {
            FillRect(dc, &r, HBRUSH(GetStockObject(BLACK_BRUSH).0));
            DrawTextW(dc, &mut wide, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }
    }

    /// Farenin altını büyüten kutu ve rengin kodu.
    fn loupe(&self, dc: HDC) {
        const CELLS: i32 = 15;
        const ZOOM: i32 = 10;
        let side = CELLS * ZOOM;
        let place = |at: i32, most: i32| if at + 24 + side + 40 < most { at + 24 } else { at - 24 - side };
        let (x, y) = (place(self.at.x, self.back.w), place(self.at.y, self.back.h));
        unsafe {
            SetStretchBltMode(dc, COLORONCOLOR);
            let (sx, sy) = (self.at.x - CELLS / 2, self.at.y - CELLS / 2);
            let _ = StretchBlt(dc, x, y, side, side, Some(self.screen.dc), sx, sy, CELLS, CELLS, SRCCOPY);
            let white = HBRUSH(GetStockObject(WHITE_BRUSH).0);
            FrameRect(dc, &RECT { left: x - 1, top: y - 1, right: x + side + 1, bottom: y + side + 1 }, white);
            let c = CELLS / 2 * ZOOM;
            FrameRect(dc, &RECT { left: x + c, top: y + c, right: x + c + ZOOM, bottom: y + c + ZOOM }, white);
        }
        self.label(dc, &hex(self.screen.pixel(self.at.x, self.at.y)), x, y + side + 4);
    }

    fn finish(&self) -> Option<Got> {
        if self.want == Want::Color {
            return Some(Got::Color(self.screen.pixel(self.at.x, self.at.y)));
        }
        let r = area(self.from?, self.at, self.screen.w, self.screen.h);
        // Yanlışlıkla tek tıklama seçim sayılmaz.
        if r.right - r.left < 4 || r.bottom - r.top < 4 {
            return None;
        }
        let (px, w, h) = self.screen.crop(r);
        Some(Got::Area(px, w, h))
    }
}

/// Kapatır ve sonucu bildirir. Ödünç alma bitmeden pencere yok edilmez.
fn close(accept: bool) {
    let Some(o) = OVERLAY.with(|o| o.borrow_mut().take()) else { return };
    let got = if accept { o.finish() } else { None };
    let (want, done, hwnd) = (o.want, o.done, o.hwnd);
    drop(o);
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
    done(want, got);
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let point = POINT { x: (lp.0 & 0xFFFF) as i16 as i32, y: ((lp.0 >> 16) & 0xFFFF) as i16 as i32 };
    let with = |f: &mut dyn FnMut(&mut Overlay)| {
        OVERLAY.with(|o| {
            if let Ok(mut o) = o.try_borrow_mut()
                && let Some(o) = o.as_mut()
            {
                f(o);
            }
        })
    };
    unsafe {
        match msg {
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut p);
                with(&mut |o| o.paint(dc));
                let _ = EndPaint(hwnd, &p);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_MOUSEMOVE => {
                with(&mut |o| o.at = point);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            WM_LBUTTONDOWN => {
                SetCapture(hwnd);
                with(&mut |o| (o.from, o.at) = (Some(point), point));
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                with(&mut |o| o.at = point);
                close(true);
            }
            WM_RBUTTONUP | WM_DISPLAYCHANGE => close(false),
            WM_KEYDOWN if wp.0 as u16 == VK_ESCAPE.0 => close(false),
            // Başka pencereye geçildiyse ekranı kapalı tutma.
            WM_KILLFOCUS => close(false),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
    LRESULT(0)
}

/// Görüntüdeki yazı, Windows'un kendi tanıma motoruyla.
pub fn read_text(px: &[u8], w: u32, h: u32) -> Result<String> {
    let (px, w, h) = enlarge(px, w, h);
    let buffer = CryptographicBuffer::CreateFromByteArray(&px)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, w as i32, h as i32)?;
    let result = OcrEngine::TryCreateFromUserProfileLanguages()?.RecognizeAsync(&bitmap)?.join()?;
    let lines: Vec<String> =
        result.Lines()?.into_iter().filter_map(|l| l.Text().ok()).map(|t| t.to_string_lossy()).collect();
    Ok(lines.join("\r\n"))
}

/// Ekran yazısı küçüktür; iki kat büyütünce daha doğru okunur.
fn enlarge(px: &[u8], w: u32, h: u32) -> (Vec<u8>, u32, u32) {
    if w > 1300 || h > 1300 {
        return (px.to_vec(), w, h);
    }
    let (w, h) = (w as usize, h as usize);
    let at = |x: usize, y: usize, c: usize| px[(y.min(h - 1) * w + x.min(w - 1)) * 4 + c] as u32;
    let mut out = vec![255u8; w * h * 16];
    for y in 0..h * 2 {
        for x in 0..w * 2 {
            let (sx, sy, dx, dy) = (x / 2, y / 2, x % 2, y % 2);
            for c in 0..3 {
                let sum = at(sx, sy, c) + at(sx + dx, sy, c) + at(sx, sy + dy, c) + at(sx + dx, sy + dy, c);
                out[(y * w * 2 + x) * 4 + c] = (sum / 4) as u8;
            }
        }
    }
    (out, w as u32 * 2, h as u32 * 2)
}

pub fn color_code(c: [u8; 3]) -> String {
    hex(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_in_any_direction() {
        let p = |x, y| POINT { x, y };
        let r = area(p(50, 40), p(10, -5), 100, 100);
        assert_eq!((r.left, r.top, r.right, r.bottom), (10, 0, 50, 40));
        assert_eq!(hex([216, 90, 48]), "#D85A30");
    }

    #[test]
    fn crop_and_pixel() {
        let c = Canvas::new(4, 3).unwrap();
        let bits = unsafe { std::slice::from_raw_parts_mut(c.bits, 48) };
        bits.iter_mut().enumerate().for_each(|(i, b)| *b = i as u8);
        assert_eq!(c.pixel(1, 1), [22, 21, 20]);
        let (px, w, h) = c.crop(RECT { left: 1, top: 1, right: 3, bottom: 3 });
        assert_eq!((w, h, px[0], px.len()), (2, 2, 20, 16));
    }

    /// GDI ile yazı çizip Windows'a okutur. Tanıma dili yoksa atlanır.
    #[test]
    fn reads_drawn_text() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_MULTITHREADED,
            );
        }
        if OcrEngine::TryCreateFromUserProfileLanguages().is_err() {
            return println!("yazı tanıma dili yok");
        }
        let c = Canvas::new(420, 60).unwrap();
        unsafe {
            let mut r = RECT { left: 0, top: 0, right: 420, bottom: 60 };
            FillRect(c.dc, &r, HBRUSH(GetStockObject(WHITE_BRUSH).0));
            let mut t: Vec<u16> = "Render finished 2026".encode_utf16().collect();
            DrawTextW(c.dc, &mut t, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }
        let text = read_text(c.pixels(), 420, 60).unwrap();
        println!("okunan: {text:?}");
        assert!(text.contains("Render") && text.contains("2026"), "{text:?}");
    }
}
