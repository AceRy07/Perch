//! Blender render takibi. Blender'daki küçük betik (blender/pcbar_takip.py)
//! durumunu dosyaya yazar, burada okunur.

use crate::lang::{percent, t};
use crate::system;
use crate::usage::fmt_secs;
use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const FOLDER: &str = r"blender\durum";
/// Kısa render'lar için bitince haber verilmez.
const WORTH: f64 = 30.0;
/// Art arda dizilmiş işlerin arasında haber verip durmasın.
const SETTLE: f64 = 5.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Running,
    Done,
    Cancelled,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Job {
    pub state: State,
    pub file: String,
    pub animated: bool,
    pub frame: i32,
    pub first: i32,
    pub last: i32,
    pub step: i32,
    /// O karenin ne kadarı bitti, 0..1.
    pub part: f32,
    pub started: f64,
}

impl Job {
    fn parse(text: &str) -> Option<Self> {
        let map: HashMap<&str, &str> = text.lines().filter_map(|l| l.split_once('=')).collect();
        let n = |k: &str| map.get(k)?.parse::<i32>().ok();
        Some(Self {
            state: match *map.get("durum")? {
                "render" => State::Running,
                "bitti" => State::Done,
                _ => State::Cancelled,
            },
            file: map.get("dosya")?.to_string(),
            animated: n("animasyon")? != 0,
            frame: n("kare")?,
            first: n("ilk")?,
            last: n("son")?,
            step: n("adim")?.max(1),
            part: map.get("parca")?.parse::<f32>().ok()?.clamp(0.0, 1.0),
            started: map.get("basladi")?.parse().ok()?,
        })
    }

    pub fn done(&self) -> f32 {
        if !self.animated {
            return self.part;
        }
        let count = ((self.last - self.first) / self.step + 1).max(1) as f32;
        let before = ((self.frame - self.first) / self.step).max(0) as f32;
        ((before + self.part) / count).clamp(0.0, 1.0)
    }

    /// Kalan süre; ilk anlarda tahmin yanıltır, o yüzden yok.
    pub fn left(&self, now: f64) -> Option<u32> {
        let (spent, done) = (now - self.started, self.done() as f64);
        (spent > 5.0 && done > 0.01).then(|| (spent / done * (1.0 - done)) as u32)
    }

    pub fn text(&self, now: f64) -> String {
        let mut out = percent((self.done() * 100.0).floor());
        if self.animated {
            out = format!("{} {}/{} · {out}", t("Kare"), self.frame, self.last);
        }
        if let Some(s) = self.left(now) {
            out += &format!(" · {} {}", fmt_secs(s), t("kaldı"));
        }
        out
    }
}

pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Status {
    pub job: Option<Job>,
    /// Bir kez gösterilecek haber.
    pub notice: Option<String>,
}

#[derive(Default)]
struct Tracker {
    running: HashMap<u32, Job>,
    /// Bitmiş ama daha haber verilmemiş iş ve bittiği an.
    ended: Option<(String, f64)>,
}

impl Tracker {
    /// `files`: süreç numarası, durumu ve o Blender hâlâ açık mı.
    fn step(&mut self, files: Vec<(u32, Job, bool)>, now: f64) -> Status {
        let mut running = HashMap::new();
        for (pid, job, alive) in files {
            let spent = now - job.started;
            let what = match job.state {
                State::Running if alive => {
                    running.insert(pid, job);
                    continue;
                }
                State::Running => t("Render yarıda kesildi"),
                State::Done => t("Render bitti"),
                // Kullanıcı kendisi durdurdu, bunu zaten biliyor.
                State::Cancelled => continue,
            };
            if spent >= WORTH {
                self.ended = Some((format!("{what}: {} · {}", job.file, fmt_secs(spent as u32)), now));
            }
        }
        self.running = running;
        let ready = self.running.is_empty() && self.ended.as_ref().is_some_and(|e| now - e.1 >= SETTLE);
        Status {
            job: self.running.values().min_by(|a, b| a.started.total_cmp(&b.started)).cloned(),
            notice: if ready { self.ended.take().map(|e| e.0) } else { None },
        }
    }
}

const SCRIPT: &str = include_str!("../blender/pcbar_takip.py");
const SCRIPT_NAME: &str = "pcbar_takip.py";

/// Bu kullanıcının Blender sürümlerinin açılışta betik yüklediği klasörler.
fn startup_folders() -> Vec<std::path::PathBuf> {
    let Some(base) = std::env::var_os("APPDATA") else { return Vec::new() };
    let base = std::path::PathBuf::from(base).join("Blender Foundation").join("Blender");
    let version = |p: &std::path::Path| {
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        name.starts_with(|c: char| c.is_ascii_digit()) && p.is_dir()
    };
    let all = std::fs::read_dir(base).into_iter().flatten().flatten().map(|e| e.path());
    all.filter(|p| version(p)).map(|p| p.join("scripts").join("startup")).collect()
}

/// Betik, bu kopyanın kayıt klasörüne yazacak şekilde hazırlanır.
fn script() -> String {
    SCRIPT.replace("{KLASOR}", &crate::settings::data_file(FOLDER).to_string_lossy().replace('\\', "/"))
}

/// Blender hiç açılmadıysa kurulacak yer de yoktur.
pub fn available() -> bool {
    !startup_folders().is_empty()
}

pub fn installed() -> bool {
    startup_folders().iter().any(|f| f.join(SCRIPT_NAME).exists())
}

/// Takip betiğini kurar veya kaldırır. Yalnızca kendi dosyasına dokunur.
pub fn install(on: bool) {
    for folder in startup_folders() {
        let file = folder.join(SCRIPT_NAME);
        if on {
            let _ = std::fs::create_dir_all(&folder);
            let _ = std::fs::write(file, script());
        } else if file.exists() {
            let _ = std::fs::remove_file(file);
        }
    }
}

/// PCBar taşındıysa veya güncellendiyse kurulu betiği yeniler.
fn refresh_script() {
    for file in startup_folders().into_iter().map(|f| f.join(SCRIPT_NAME)) {
        if std::fs::read_to_string(&file).is_ok_and(|now| now != script()) {
            let _ = std::fs::write(file, script());
        }
    }
}

pub fn start(publish: impl Fn(Status) + Send + 'static) {
    std::thread::spawn(move || {
        let folder = crate::settings::data_file(FOLDER);
        let _ = std::fs::create_dir_all(&folder);
        refresh_script();
        let (mut tracker, mut last) = (Tracker::default(), Status::default());
        loop {
            let files = read(&folder);
            let status = tracker.step(files, now());
            if status != last {
                publish(status.clone());
                last = status;
            }
            let busy = last.job.is_some() || tracker.ended.is_some();
            std::thread::sleep(Duration::from_secs(if busy { 1 } else { 3 }));
        }
    });
}

/// Biten işlerin dosyası okununca silinir.
fn read(folder: &std::path::Path) -> Vec<(u32, Job, bool)> {
    let mut out = Vec::new();
    let mut alive: Option<Vec<u32>> = None;
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        let pid = path.file_name().and_then(|n| n.to_str()?.strip_suffix(".txt")?.parse::<u32>().ok());
        let Some(pid) = pid else { continue };
        let Some(job) = std::fs::read_to_string(&path).ok().and_then(|t| Job::parse(&t)) else { continue };
        let here = alive.get_or_insert_with(|| system::pids_named("blender.exe")).contains(&pid);
        if job.state != State::Running || !here {
            let _ = std::fs::remove_file(&path);
        }
        out.push((pid, job, here));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "durum=render\ndosya=sahne=1.blend\nanimasyon=1\nparca=0.5\nbasladi=1000.5\nkare=12\nilk=1\nson=100\nadim=1\n";

    fn job(state: State, started: f64) -> Job {
        Job { state, started, ..Job::parse(TEXT).unwrap() }
    }

    #[test]
    fn progress_and_time_left() {
        let j = Job::parse(TEXT).unwrap();
        assert_eq!(j.file, "sahne=1.blend");
        assert!((j.done() - 0.115).abs() < 1e-4);
        assert_eq!(j.left(1003.0), None);
        assert_eq!(j.text(1115.5), "Kare 12/100 · %11 · 14 dk kaldı");
        let still = Job { animated: false, ..j };
        assert_eq!(still.done(), 0.5);
        assert!(Job::parse("durum=render\n").is_none());
    }

    #[test]
    fn tells_once_when_everything_is_finished() {
        let mut t = Tracker::default();
        assert!(t.step(vec![(1, job(State::Running, 0.0), true)], 60.0).job.is_some());
        assert_eq!(t.step(vec![(1, job(State::Done, 0.0), true)], 61.0).notice, None);
        // Hemen yeni iş başladı: sus, o da bitince söyle.
        assert_eq!(t.step(vec![(2, job(State::Running, 62.0), true)], 70.0).notice, None);
        assert_eq!(t.step(vec![(2, job(State::Done, 62.0), true)], 100.0).notice, None);
        let said = t.step(vec![], 106.0).notice.unwrap();
        assert!(said.starts_with("Render bitti: sahne=1.blend"), "{said}");
        assert_eq!(t.step(vec![], 120.0).notice, None);
    }

    #[test]
    fn short_cancelled_and_crashed() {
        let mut t = Tracker::default();
        t.step(vec![(1, job(State::Done, 90.0), true)], 100.0);
        t.step(vec![(1, job(State::Cancelled, 0.0), true)], 100.0);
        assert_eq!(t.step(vec![], 200.0).notice, None);
        t.step(vec![(1, job(State::Running, 0.0), false)], 300.0);
        assert!(t.step(vec![], 306.0).notice.unwrap().starts_with("Render yarıda kesildi"));
    }
}
