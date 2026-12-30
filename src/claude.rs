//! Claude masaüstü hesaplarının kalan limiti ve son Code konuşmaları.
//! Yalnızca bilgisayardaki dosyalar okunur; giriş anahtarlarına dokunulmaz, ağa çıkılmaz.
//! Limitleri Prism (`~/.prism/usage`) yazar, konuşmaları Claude'un kendisi.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Data::Json::JsonObject;

/// Ana hesabın adı; Prism de onu böyle adlandırır.
pub const MAIN: &str = "Main";
/// Sayfada bir hesaba sığan konuşma.
pub const SESSIONS: usize = 5;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Limit {
    pub week: bool,
    /// Kullanılan yüzde.
    pub used: u8,
    /// Yenileneceği an, 1970'ten beri milisaniye.
    pub resets: u64,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Session {
    pub title: String,
    /// Çalıştığı klasörün adı.
    pub folder: String,
    pub at: u64,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Account {
    pub name: String,
    pub limits: Vec<Limit>,
    /// Limitlerin yazıldığı an; 0 ise hiç yazılmamış.
    pub at: u64,
    pub sessions: Vec<Session>,
    /// Limitleri yazan Prism bu bilgisayarda var mı.
    pub meters: bool,
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// `{"at":..,"windows":[{"name":"5 hours","used":42,"resetsAt":..}]}`
pub fn limits(text: &str) -> (u64, Vec<Limit>) {
    let Ok(json) = JsonObject::Parse(&text.into()) else { return Default::default() };
    let at = json.GetNamedNumber(&"at".into()).unwrap_or(0.0) as u64;
    let Ok(list) = json.GetNamedArray(&"windows".into()) else { return (at, Vec::new()) };
    let out = (0..list.Size().unwrap_or(0))
        .filter_map(|i| {
            let w = list.GetObjectAt(i).ok()?;
            let name = w.GetNamedString(&"name".into()).ok()?.to_string_lossy();
            Some(Limit {
                week: name.eq_ignore_ascii_case("week"),
                used: w.GetNamedNumber(&"used".into()).ok()?.clamp(0.0, 100.0) as u8,
                resets: w.GetNamedNumber(&"resetsAt".into()).unwrap_or(0.0) as u64,
            })
        })
        .take(2)
        .collect();
    (at, out)
}

/// Bir konuşma dosyası; arşivlenmiş veya adsız olan gösterilmez.
pub fn session(text: &str) -> Option<Session> {
    let json = JsonObject::Parse(&text.into()).ok()?;
    if json.GetNamedBoolean(&"isArchived".into()).unwrap_or(false) {
        return None;
    }
    let get = |k: &str| json.GetNamedString(&k.into()).map(|s| s.to_string_lossy()).unwrap_or_default();
    let title = get("title");
    if title.trim().is_empty() {
        return None;
    }
    let dir = match get("originCwd") {
        d if d.is_empty() => get("cwd"),
        d => d,
    };
    let folder = dir.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or_default();
    let at = json.GetNamedNumber(&"lastActivityAt".into()).unwrap_or(0.0) as u64;
    Some(Session { title, folder: folder.to_string(), at })
}

fn json_files(dir: &Path, depth: u32, out: &mut Vec<(SystemTime, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_dir() && depth > 0 {
            json_files(&e.path(), depth - 1, out);
        } else if kind.is_file()
            && e.file_name().to_string_lossy().starts_with("local_")
            && e.path().extension().is_some_and(|x| x == "json")
            && let Ok(m) = e.metadata()
            // Çok büyük dosya okunmaz, bar takılmasın.
            && m.len() < 4 << 20
            && let Ok(t) = m.modified()
        {
            out.push((t, e.path()));
        }
    }
}

/// En son konuşulanlar; yalnızca en yeni dosyalar açılır.
fn sessions(dirs: &[PathBuf]) -> Vec<Session> {
    let mut files = Vec::new();
    for d in dirs {
        json_files(&d.join("claude-code-sessions"), 3, &mut files);
    }
    files.sort_by(|a, b| b.0.cmp(&a.0));
    // Dosyalar büyük olabilir: yeterli sayıda konuşma bulununca okumayı bırakır.
    let mut out: Vec<Session> = files
        .iter()
        .filter_map(|f| session(&std::fs::read_to_string(&f.1).ok()?))
        .take(SESSIONS)
        .collect();
    out.sort_by(|a, b| b.at.cmp(&a.at));
    out
}

/// Ana uygulamanın veri klasörü kuruluma göre değişir.
fn main_dirs(roaming: &Path, local: &Path) -> Vec<PathBuf> {
    let children = |d: PathBuf| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path());
    let mut out = vec![roaming.join("Claude")];
    out.extend(children(local.join("Claude-Data")));
    out.extend(
        children(local.join("Packages"))
            .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("Claude_")))
            .map(|p| p.join(r"LocalCache\Roaming\Claude")),
    );
    out
}

/// Bilgisayardaki hesaplar: ana hesap ve Prism ile eklenenler.
pub fn accounts() -> Vec<Account> {
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from).unwrap_or_default();
    let (roaming, local) = (var("APPDATA"), var("LOCALAPPDATA"));
    let usage = var("USERPROFILE").join(r".prism\usage");
    let mut found = vec![(MAIN.to_string(), main_dirs(&roaming, &local))];
    let mut extra: Vec<(String, Vec<PathBuf>)> = std::fs::read_dir(&roaming)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().strip_prefix("Prism-")?.to_string();
            e.path().is_dir().then(|| (name, vec![e.path()]))
        })
        .collect();
    extra.sort();
    found.extend(extra);
    found
        .into_iter()
        .map(|(name, dirs)| {
            let text = std::fs::read_to_string(usage.join(format!("{name}.json"))).unwrap_or_default();
            let (at, limits) = limits(&text);
            let sessions = sessions(&dirs);
            Account { name, limits, at, sessions, meters: usage.parent().is_some_and(Path::is_dir) }
        })
        // Claude hiç kurulu değilse sayfa da düğmesi de görünmez.
        .filter(|a| a.name != MAIN || a.at > 0 || !a.sessions.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_usage_file() {
        let (at, l) = limits(r#"{"at":9,"windows":[{"name":"5 hours","used":42,"resetsAt":7},{"name":"Week","used":106,"resetsAt":8}]}"#);
        assert_eq!(at, 9);
        assert_eq!(l, vec![Limit { week: false, used: 42, resets: 7 }, Limit { week: true, used: 100, resets: 8 }]);
        assert_eq!(limits("bozuk"), (0, Vec::new()));
    }

    #[test]
    fn reads_session_file() {
        let s = session(r#"{"title":"Bar","cwd":"D:\\a\\wt","originCwd":"D:\\PCBar\\","lastActivityAt":5,"isArchived":false}"#);
        assert_eq!(s, Some(Session { title: "Bar".into(), folder: "PCBar".into(), at: 5 }));
        assert_eq!(session(r#"{"title":"x","isArchived":true}"#), None);
        assert_eq!(session(r#"{"cwd":"D:\\a"}"#), None);
    }

    /// Bu bilgisayardaki hesapları sayar, başlık yazdırmaz: cargo test hesaplari -- --ignored --nocapture
    #[test]
    #[ignore]
    fn hesaplari_say() {
        let t = std::time::Instant::now();
        for a in accounts() {
            println!("{}: {} limit, {} konuşma", a.name, a.limits.len(), a.sessions.len());
        }
        println!("{:?}", t.elapsed());
    }
}

/// Süreyi "2 sa 10 dk" gibi yazar.
pub mod sure {
    pub fn span(ms: u64, en: bool) -> String {
        let total_mins = ms / 60_000;
        if total_mins < 60 {
            let mins = total_mins.max(1);
            return if en {
                format!("{mins}m")
            } else {
                format!("{mins} dk")
            };
        }

        let total_hours = total_mins / 60;
        if total_hours < 24 {
            let mins = total_mins % 60;
            return match (en, mins) {
                (true, 0) => format!("{total_hours}h"),
                (true, m) => format!("{total_hours}h {m}m"),
                (false, 0) => format!("{total_hours} sa"),
                (false, m) => format!("{total_hours} sa {m} dk"),
            };
        }

        let days = total_hours / 24;
        let hours = total_hours % 24;
        match (en, hours) {
            (true, 0) => format!("{days}d"),
            (true, h) => format!("{days}d {h}h"),
            (false, 0) => format!("{days} gün"),
            (false, h) => format!("{days} gün {h} sa"),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn under_one_minute() {
            assert_eq!(span(0, false), "1 dk");
            assert_eq!(span(0, true), "1m");
            assert_eq!(span(59_999, false), "1 dk");
            assert_eq!(span(59_999, true), "1m");
        }

        #[test]
        fn under_one_hour() {
            assert_eq!(span(60_000, false), "1 dk");
            assert_eq!(span(60_000, true), "1m");
            assert_eq!(span(45 * 60_000 + 59_999, false), "45 dk");
            assert_eq!(span(45 * 60_000 + 59_999, true), "45m");
        }

        #[test]
        fn under_one_day() {
            assert_eq!(span(3 * 3_600_000, false), "3 sa");
            assert_eq!(span(3 * 3_600_000, true), "3h");
            assert_eq!(span((2 * 60 + 10) * 60_000 + 59_999, false), "2 sa 10 dk");
            assert_eq!(span((2 * 60 + 10) * 60_000 + 59_999, true), "2h 10m");
        }

        #[test]
        fn one_day_or_more() {
            assert_eq!(span(2 * 86_400_000 + 59 * 60_000, false), "2 gün");
            assert_eq!(span(2 * 86_400_000 + 59 * 60_000, true), "2d");
            assert_eq!(
                span((6 * 24 + 19) * 3_600_000 + 59 * 60_000, false),
                "6 gün 19 sa"
            );
            assert_eq!(
                span((6 * 24 + 19) * 3_600_000 + 59 * 60_000, true),
                "6d 19h"
            );
        }
    }
}
