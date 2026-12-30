//! Şarkının kapak görseli.

use windows::Storage::Streams::IRandomAccessStreamReference;
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IStream};
use windows::Win32::System::WinRT::CreateStreamOverRandomAccessStream;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result};

/// Kare görsel, ön çarpımlı BGRA.
#[derive(PartialEq, Debug)]
pub struct Cover {
    pub pixels: Vec<u8>,
}

pub const SIDE: u32 = 128;
pub const AVATAR_SIDE: u32 = 64;

/// Küçültür ve ortadan kare keser; video görselleri geniş gelir.
pub fn load(source: &IRandomAccessStreamReference) -> Result<Cover> {
    crate::recorder::step("kapak");
    unsafe {
        let stream: IStream = CreateStreamOverRandomAccessStream(&source.OpenReadAsync()?.join()?)?;
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        square(&wic, &wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?)
    }
}

/// Bellekteki görsel baytlarından (PNG, JPEG vb.) kare kapak üretir.
pub fn from_bytes(bytes: &[u8], side: u32) -> Option<Cover> {
    if bytes.is_empty() || side == 0 {
        return None;
    }
    crate::recorder::step("avatar");
    unsafe {
        let stream = SHCreateMemStream(Some(bytes))?;
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let decoder = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?;
        square_at(&wic, &decoder, side).ok()
    }
}

/// Masaüstünün duvar kağıdı.
pub fn wallpaper() -> Result<Cover> {
    crate::recorder::step("duvar");
    unsafe {
        let mut path = [0u16; 1024];
        let p = Some(path.as_mut_ptr().cast());
        SystemParametersInfoW(SPI_GETDESKWALLPAPER, 1024, p, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))?;
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let path = PCWSTR(path.as_ptr());
        let decoder = wic.CreateDecoderFromFilename(path, None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        square(&wic, &decoder)
    }
}

pub fn square(wic: &IWICImagingFactory, decoder: &IWICBitmapDecoder) -> Result<Cover> {
    square_at(wic, decoder, SIDE)
}

pub fn square_at(wic: &IWICImagingFactory, decoder: &IWICBitmapDecoder, side: u32) -> Result<Cover> {
    unsafe {
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let k = side as f64 / w.min(h).max(1) as f64;
        let (w, h) = (((w as f64 * k).round() as u32).max(side), ((h as f64 * k).round() as u32).max(side));
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&frame, w, h, WICBitmapInterpolationModeFant)?;
        let image = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &scaler)?;
        let crop = WICRect {
            X: ((w - side) / 2) as i32,
            Y: ((h - side) / 2) as i32,
            Width: side as i32,
            Height: side as i32,
        };
        let mut pixels = vec![0; (side * side * 4) as usize];
        image.CopyPixels(&crop, side * 4, &mut pixels)?;
        Ok(Cover { pixels })
    }
}
