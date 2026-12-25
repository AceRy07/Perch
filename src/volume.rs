//! Windows'un ana ses seviyesi.

use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::core::Result;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Level {
    pub value: f32,
    pub muted: bool,
}

pub struct Volume {
    endpoint: IAudioEndpointVolume,
    meter: IAudioMeterInformation,
}

impl Volume {
    /// O an kullanılan hoparlör veya kulaklığa bağlanır.
    pub fn open() -> Result<Self> {
        crate::recorder::step("seviye");
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            Ok(Self { endpoint: device.Activate(CLSCTX_ALL, None)?, meter: device.Activate(CLSCTX_ALL, None)? })
        }
    }

    pub fn level(&self) -> Result<Level> {
        unsafe {
            Ok(Level {
                value: self.endpoint.GetMasterVolumeLevelScalar()?,
                muted: self.endpoint.GetMute()?.as_bool(),
            })
        }
    }

    /// O an çıkan sesin gücü, 0..1. Ses kaydı değil, tek bir sayıdır.
    pub fn peak(&self) -> f32 {
        unsafe { self.meter.GetPeakValue().unwrap_or(0.0) }
    }

    pub fn set(&self, value: f32) -> Result<()> {
        unsafe {
            self.endpoint.SetMasterVolumeLevelScalar(value.clamp(0.0, 1.0), std::ptr::null())?;
            self.endpoint.SetMute(false, std::ptr::null())
        }
    }

    pub fn set_muted(&self, muted: bool) -> Result<()> {
        unsafe { self.endpoint.SetMute(muted, std::ptr::null()) }
    }
}
