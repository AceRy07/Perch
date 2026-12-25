//! Şarkının kapak görseli.

use windows::Storage::Streams::IRandomAccessStreamReference;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IStream};
use windows::Win32::System::WinRT::CreateStreamOverRandomAccessStream;
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result};

/// Kare görsel, ön çarpımlı BGRA.
#[derive(PartialEq, Debug)]
pub struct Cover {
    pub pixels: Vec<u8>,
}

pub const SIDE: u32 = 128;

/// Küçültür ve ortadan kare keser; video görselleri geniş gelir.
pub fn load(source: &IRandomAccessStreamReference) -> Result<Cover> {
    crate::recorder::step("kapak");
    unsafe {
        let stream: IStream = CreateStreamOverRandomAccessStream(&source.OpenReadAsync()?.join()?)?;
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        square(&wic, &wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?)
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
    unsafe {
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let k = SIDE as f64 / w.min(h).max(1) as f64;
        let (w, h) = (((w as f64 * k).round() as u32).max(SIDE), ((h as f64 * k).round() as u32).max(SIDE));
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&frame, w, h, WICBitmapInterpolationModeFant)?;
        let image = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &scaler)?;
        let crop = WICRect {
            X: ((w - SIDE) / 2) as i32,
            Y: ((h - SIDE) / 2) as i32,
            Width: SIDE as i32,
            Height: SIDE as i32,
        };
        let mut pixels = vec![0; (SIDE * SIDE * 4) as usize];
        image.CopyPixels(&crop, SIDE * 4, &mut pixels)?;
        Ok(Cover { pixels })
    }
}
