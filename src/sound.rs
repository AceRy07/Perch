//! Bildirim sesi. Sesler burada hesaplanıp dosyaya yazılır; istenirse Windows'un
//! kendi bildirimlerinde de kullanılır ve eski ses hatırlanıp geri konur.

use crate::lang::t;
use crate::settings::data_file;
use std::f32::consts::TAU;
use std::path::Path;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::MB_ICONASTERISK;
use windows::core::{HSTRING, PCWSTR, w};

const FILE: &str = "ses.txt";
const FOLDER: &str = "sesler";
const RATE: f32 = 44_100.0;
/// Windows'un varsayılan bildirim sesi burada yazılıdır.
const WINDOWS_KEY: PCWSTR = w!(r"AppEvents\Schemes\Apps\.Default\Notification.Default\.Current");

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Choice {
    #[default]
    Windows,
    Drop,
    Bell,
    Crystal,
    Soft,
    Silent,
    /// Kullanıcının kendi WAV dosyası.
    Own,
}

impl Choice {
    pub const ALL: [Choice; 7] =
        [Choice::Windows, Choice::Drop, Choice::Bell, Choice::Crystal, Choice::Soft, Choice::Silent, Choice::Own];

    fn name(self) -> &'static str {
        match self {
            Choice::Windows => "windows",
            Choice::Drop => "damla",
            Choice::Bell => "can",
            Choice::Crystal => "kristal",
            Choice::Soft => "yumusak",
            Choice::Silent => "sessiz",
            Choice::Own => "dosya",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Choice::Windows => "Windows",
            Choice::Drop => t("Damla"),
            Choice::Bell => t("Çan"),
            Choice::Crystal => t("Kristal"),
            Choice::Soft => t("Yumuşak"),
            Choice::Silent => t("Sessiz"),
            Choice::Own => t("Dosya seç"),
        }
    }

    /// Frekans (başta, sonda), başlangıç, sönme süresi, yükseklik.
    fn notes(self) -> &'static [([f32; 2], f32, f32, f32)] {
        match self {
            Choice::Drop => &[([620.0, 1150.0], 0.0, 0.07, 1.0), ([760.0, 1420.0], 0.13, 0.08, 0.8)],
            Choice::Bell => &[
                ([880.0, 880.0], 0.0, 0.55, 1.0),
                ([2428.0, 2428.0], 0.0, 0.22, 0.35),
                ([4752.0, 4752.0], 0.0, 0.09, 0.15),
            ],
            Choice::Crystal => &[
                ([1046.5, 1046.5], 0.0, 0.22, 0.8),
                ([1318.5, 1318.5], 0.08, 0.22, 0.8),
                ([1568.0, 1568.0], 0.16, 0.24, 0.8),
                ([2093.0, 2093.0], 0.24, 0.34, 0.9),
            ],
            Choice::Soft => &[
                ([523.3, 523.3], 0.0, 0.42, 0.9),
                ([659.3, 659.3], 0.05, 0.42, 0.7),
                ([784.0, 784.0], 0.10, 0.46, 0.6),
            ],
            _ => &[],
        }
    }
}

/// Ayarın bütünü.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Sound {
    pub choice: Choice,
    /// Windows bildirimlerinde de kullan.
    pub everywhere: bool,
    /// Kullanıcının dosyası.
    own: String,
    /// Değiştirmeden önce Windows'ta yazan ses.
    before: Option<String>,
}

impl Sound {
    pub fn load() -> Self {
        let text = std::fs::read_to_string(data_file(FILE)).unwrap_or_default();
        let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)).map(str::to_string);
        let name = get("ses=").unwrap_or_default();
        Self {
            choice: Choice::ALL.into_iter().find(|c| c.name() == name).unwrap_or_default(),
            everywhere: get("windows=").is_some_and(|v| v == "1"),
            own: get("dosya=").unwrap_or_default(),
            before: get("eski="),
        }
    }

    fn save(&self) {
        let mut text = format!("ses={}\nwindows={}\ndosya={}\n", self.choice.name(), self.everywhere as u8, self.own);
        if let Some(b) = &self.before {
            text += &format!("eski={b}\n");
        }
        let _ = std::fs::write(data_file(FILE), text);
    }

    /// Çalınacak dosya. Windows'un sesi ve sessizlik için yok.
    fn path(&self) -> Option<String> {
        match self.choice {
            Choice::Windows | Choice::Silent => None,
            Choice::Own => Some(self.own.clone()).filter(|p| Path::new(p).exists()),
            c => {
                let file = data_file(FOLDER).join(format!("{}.wav", c.name()));
                if !file.exists() {
                    std::fs::create_dir_all(data_file(FOLDER)).ok()?;
                    std::fs::write(&file, wav(c.notes())).ok()?;
                }
                Some(file.to_string_lossy().into_owned())
            }
        }
    }

    pub fn play(&self) {
        unsafe {
            match self.path() {
                Some(p) => {
                    let _ = PlaySoundW(&HSTRING::from(p), None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT);
                }
                None if self.choice == Choice::Silent => {}
                None => {
                    let _ = MessageBeep(MB_ICONASTERISK);
                }
            }
        }
    }

    pub fn choose(&mut self, choice: Choice) {
        self.choice = choice;
        self.apply();
        self.play();
    }

    pub fn choose_file(&mut self, path: String) {
        self.own = path;
        self.choose(Choice::Own);
    }

    pub fn toggle_everywhere(&mut self) {
        self.everywhere = !self.everywhere;
        self.apply();
    }

    /// Windows'un sesini seçime uydurur; vazgeçilince eskisini geri koyar.
    fn apply(&mut self) {
        let wanted = match self.choice {
            _ if !self.everywhere => None,
            Choice::Windows => None,
            Choice::Silent => Some(String::new()),
            _ => self.path(),
        };
        match wanted {
            Some(new) => {
                if self.before.is_none() {
                    self.before = read_windows();
                }
                // Eskisi bilinmiyorsa geri konamaz, o zaman hiç dokunma.
                if self.before.is_some() {
                    write_windows(&new);
                }
            }
            None => {
                if let Some(old) = self.before.take() {
                    write_windows(&old);
                }
            }
        }
        self.save();
    }
}

fn read_windows() -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = size_of_val(&buf) as u32;
    let kinds = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    let data = Some(buf.as_mut_ptr().cast());
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, WINDOWS_KEY, None, kinds, None, data, Some(&mut len)) };
    r.is_ok().then(|| String::from_utf16_lossy(&buf[..len as usize / 2]).trim_end_matches('\0').to_string())
}

fn write_windows(path: &str) {
    let text = HSTRING::from(path);
    let bytes = (text.len() as u32 + 1) * 2;
    // Eski değer %SystemRoot% içerebilir.
    let kind = if path.contains('%') { REG_EXPAND_SZ } else { REG_SZ };
    unsafe {
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, WINDOWS_KEY, None, kind.0, Some(PCWSTR(text.as_ptr()).0.cast()), bytes);
    }
}

/// 16 bit tek kanal WAV.
fn wav(notes: &[([f32; 2], f32, f32, f32)]) -> Vec<u8> {
    let long = notes.iter().map(|n| n.1 + n.2 * 5.0).fold(0.1, f32::max);
    let mut mix = vec![0.0f32; (long * RATE) as usize];
    for ([from, to], start, decay, gain) in notes {
        let mut phase = 0.0;
        for (i, out) in mix.iter_mut().enumerate().skip((start * RATE) as usize) {
            let at = i as f32 / RATE - start;
            // Damla sesi hızla tizleşir, diğerleri sabittir.
            let freq = to + (from - to) * (-at / 0.03).exp();
            phase = (phase + TAU * freq / RATE) % TAU;
            // Yumuşak başlangıç: çıt sesi olmasın.
            *out += phase.sin() * gain * (-at / decay).exp() * (at / 0.006).min(1.0);
        }
    }
    let peak = mix.iter().fold(0.01f32, |p, v| p.max(v.abs()));
    let data: Vec<u8> = mix.iter().flat_map(|v| ((v / peak * 0.45 * i16::MAX as f32) as i16).to_le_bytes()).collect();
    let mut out = b"RIFF".to_vec();
    out.extend((36 + data.len() as u32).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend((RATE as u32).to_le_bytes());
    out.extend((RATE as u32 * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    out
}
