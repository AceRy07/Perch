//! Tarayıcı eklentisi: ders sırasında Instagram'ı ve YouTube Shorts'u kapatır.
//! Eklentiyle tek bağ `durum.json` dosyasıdır; ağ bağlantısı kurulmaz.

use crate::settings::data_file;
use std::path::PathBuf;

const FOLDER: &str = "eklenti";
const FILES: [(&str, &str); 5] = [
    ("manifest.json", include_str!("../tarayici/manifest.json")),
    ("arka.js", include_str!("../tarayici/arka.js")),
    ("sayfa.js", include_str!("../tarayici/sayfa.js")),
    ("engel.html", include_str!("../tarayici/engel.html")),
    ("engel.js", include_str!("../tarayici/engel.js")),
];

pub fn folder() -> PathBuf {
    data_file(FOLDER)
}

/// Eklentinin dosyalarını yazar; kullanıcı klasörü tarayıcıya bir kez gösterir.
pub fn install() -> std::io::Result<()> {
    std::fs::create_dir_all(folder())?;
    for (name, text) in FILES {
        let file = folder().join(name);
        if std::fs::read_to_string(&file).ok().as_deref() != Some(text) {
            std::fs::write(file, text)?;
        }
    }
    Ok(())
}

#[derive(Default)]
pub struct Site {
    written: Option<String>,
}

impl Site {
    /// Kurulmuşsa dosyaları bu sürüme getirir.
    pub fn load() -> Self {
        if folder().exists() {
            let _ = install();
        }
        Self::default()
    }

    /// `lesson`: süren dersin bitişi (Unix saniyesi), modun ve görevin adı.
    pub fn publish(&mut self, lesson: Option<(f64, &str, &str)>) {
        let text = state(lesson);
        if self.written.as_ref() == Some(&text) || !folder().exists() {
            return;
        }
        // Tarayıcı yarım yazılmış dosya okumasın. Olmazsa bir saniye sonra yinelenir.
        let temp = folder().join("durum.yeni");
        let done = std::fs::write(&temp, &text).and_then(|_| std::fs::rename(temp, folder().join("durum.json")));
        self.written = done.is_ok().then_some(text);
    }
}

fn state(lesson: Option<(f64, &str, &str)>) -> String {
    match lesson {
        Some((end, name, task)) => {
            format!(r#"{{"on":true,"end":{end:.0},"name":"{}","task":"{}"}}"#, json(name), json(task))
        }
        None => r#"{"on":false}"#.into(),
    }
}

/// JSON metninin içine güvenle yazılacak hali.
pub fn json(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '"' | '\\' => format!("\\{c}"),
            c if c.is_control() => " ".into(),
            c => c.into(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_is_valid_json() {
        assert_eq!(state(None), r#"{"on":false}"#);
        let s = state(Some((1700000000.4, "DGS", "a \"b\" \\ c\n")));
        assert_eq!(s, r#"{"on":true,"end":1700000000,"name":"DGS","task":"a \"b\" \\ c "}"#);
    }
}
