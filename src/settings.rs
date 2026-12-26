//! Kalıcı ayarlar: uygulamanın yanındaki `ayarlar.txt`.

use crate::lang;
use crate::logic::{Effect, Features, Skin, Theme, parse_effect, parse_skin, parse_theme};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU16, Ordering};

static OFF: AtomicU16 = AtomicU16::new(0);

pub fn features() -> Features {
    Features(OFF.load(Ordering::Relaxed))
}

pub fn set_features(f: Features) {
    OFF.store(f.0, Ordering::Relaxed);
}

/// Bütün kayıtlar uygulamanın yanında durur. Oraya yazılamıyorsa (örneğin
/// Program Files) kullanıcının kendi uygulama klasöründe.
fn folder() -> &'static PathBuf {
    static FOLDER: OnceLock<PathBuf> = OnceLock::new();
    FOLDER.get_or_init(|| {
        let beside = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.to_path_buf())).unwrap_or_default();
        let probe = beside.join(format!(".yazma-{}", std::process::id()));
        if std::fs::write(&probe, "").is_ok() {
            let _ = std::fs::remove_file(probe);
            return beside;
        }
        let own = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from).join("Perch");
        let _ = std::fs::create_dir_all(&own);
        own
    })
}

pub fn data_file(name: &str) -> PathBuf {
    folder().join(name)
}

pub fn load() -> (Theme, Skin, Effect) {
    let text = std::fs::read_to_string(data_file("ayarlar.txt")).unwrap_or_default();
    let chosen = text.lines().find_map(|l| l.trim().strip_prefix("dil="));
    lang::set_english(match chosen {
        Some(l) => l.trim() == "en",
        None => !lang::windows_is_turkish(),
    });
    set_features(Features::parse(&text));
    (parse_theme(&text), parse_skin(&text), parse_effect(&text))
}

/// Yazılamazsa seçim yalnızca bu oturumda geçerli olur.
pub fn save(theme: Theme, skin: Skin, effect: Effect) {
    let lang = if lang::english() { "en" } else { "tr" };
    let text = format!("renk={}\ntema={}\narka={}\ndil={lang}\n{}\n", theme.name(), skin.name(), effect.name(), features().line());
    let _ = std::fs::write(data_file("ayarlar.txt"), text);
}
