//! Blender render takibi. Blender'daki küçük betik (blender/perch_takip.py)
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
    /// Pencere açmadan çalıştırılan Blender; örneğin bir yapay zekâ ajanının.
    pub work: Option<Work>,
    /// Bir kez gösterilecek haber.
    pub notice: Option<String>,
}

/// Arka planda çalışan Blender işi. Ne kadar kaldığını bilmenin yolu yoktur.
#[derive(Clone, PartialEq, Debug)]
pub struct Work {
    /// Simgesi için programın yolu.
    pub path: String,
    /// Çalıştığı klasör.
    pub project: String,
    /// Çalıştırdığı betik veya sahne.
    pub step: String,
    pub started: f64,
    /// Bittiyse ne zaman; ardından yenisi gelebilir.
    pub ended: Option<f64>,
}

impl Work {
    fn parse(l: &system::Launch) -> Option<Self> {
        let args = split_args(&l.command);
        let flag = |names: [&str; 2]| args.iter().position(|a| names.contains(&a.as_str()));
        flag(["-b", "--background"])?;
        let name = |p: &str| p.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or("").to_string();
        let scene = args.iter().skip(1).find(|a| a.to_lowercase().ends_with(".blend"));
        let script = flag(["-P", "--python"]).and_then(|i| args.get(i + 1));
        let step = script.or(scene).map(|p| name(p)).unwrap_or_default();
        // Ajanların geçici klasörünün ve sürücünün adı bir şey anlatmaz.
        let folder = name(&l.folder);
        let plain = folder.ends_with(':') || ["scratchpad", "temp", "tmp", "program"].contains(&folder.to_lowercase().as_str());
        let project = if plain { String::new() } else { folder };
        Some(Self { path: l.path.clone(), project, step, started: l.started, ended: None })
    }

    fn name(&self) -> String {
        let parts: Vec<&str> = [&self.project, &self.step].into_iter().map(|s| s.as_str()).filter(|s| !s.is_empty()).collect();
        if parts.is_empty() { "Blender".into() } else { parts.join(" · ") }
    }

    pub fn text(&self, now: f64) -> String {
        match self.ended {
            None => format!("{} · {}", self.name(), fmt_secs((now - self.started).max(0.0) as u32)),
            Some(at) => {
                let who = if self.project.is_empty() { "Blender" } else { &self.project };
                format!("{who} · {} {} {}", t("son iş"), fmt_secs((now - at).max(0.0) as u32), t("önce"))
            }
        }
    }

    pub fn clock(&self, now: f64) -> String {
        let s = (now - self.started).max(0.0) as u32;
        if s < 3600 { format!("{}:{:02}", s / 60, s % 60) } else { format!("{} {}", s / 3600, t("sa")) }
    }
}

/// Tırnaklı parçaları bölmeden komut satırını ayırır.
fn split_args(line: &str) -> Vec<String> {
    let (mut out, mut word, mut quoted) = (Vec::new(), String::new(), false);
    for c in line.chars().chain([' ']) {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                }
            }
            c => word.push(c),
        }
    }
    out
}

/// Art arda gelen kısa işleri tek çalışma sayar.
#[derive(Default)]
struct Watcher {
    /// Görülen süreçler; pencereli açılanlar boş tutulur, bir daha bakılmaz.
    seen: HashMap<u32, Option<Work>>,
    now: Option<Work>,
    since: f64,
}

impl Watcher {
    /// Bu kadar yeni iş gelmezse ajan bitirmiş ya da soru sormuştur.
    const QUIET: f64 = 300.0;

    fn step(&mut self, pids: &[u32], look: impl Fn(u32) -> Option<Work>, now: f64) -> Option<String> {
        self.seen.retain(|p, _| pids.contains(p));
        for p in pids {
            self.seen.entry(*p).or_insert_with(|| look(*p));
        }
        if let Some(w) = self.seen.values().flatten().max_by(|a, b| a.started.total_cmp(&b.started)) {
            if self.now.is_none() {
                self.since = w.started;
            }
            self.now = Some(w.clone());
            return None;
        }
        let w = self.now.as_mut()?;
        let ended = *w.ended.get_or_insert(now);
        if now - ended < Self::QUIET {
            return None;
        }
        let long = ended - self.since >= WORTH;
        let name = self.now.take()?.name();
        long.then(|| format!("{}: {name}", t("Blender 5 dakikadır boşta")))
    }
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
            work: None,
        }
    }
}

const SCRIPT: &str = include_str!("../blender/perch_takip.py");
const SCRIPT_NAME: &str = "perch_takip.py";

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

/// Perch taşındıysa veya güncellendiyse kurulu betiği yeniler.
fn refresh_script() {
    // Eski adıyla (PCBar) kurulmuş betik yenisiyle değiştirilir.
    for folder in startup_folders() {
        let old = folder.join("pcbar_takip.py");
        if old.exists() && std::fs::write(folder.join(SCRIPT_NAME), script()).is_ok() {
            let _ = std::fs::remove_file(old);
        }
    }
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
        let (mut tracker, mut watcher, mut last) = (Tracker::default(), Watcher::default(), Status::default());
        loop {
            let files = read(&folder);
            let mut status = tracker.step(files, now());
            // Takip kapalıysa süreçlere de bakılmaz.
            if installed() {
                // Kendi render haberini veren Blender burada ikinci kez sayılmaz.
                let mut pids = system::pids_named("blender.exe");
                pids.retain(|p| !tracker.running.contains_key(p));
                let quiet = watcher.step(&pids, |p| system::launch_of(p).and_then(|l| Work::parse(&l)), now());
                status.notice = status.notice.or(quiet);
                status.work = watcher.now.clone();
            } else {
                watcher = Watcher::default();
            }
            if status != last {
                publish(status.clone());
                last = status;
            }
            let busy = last.job.is_some() || last.work.is_some() || tracker.ended.is_some();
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

    fn launch(command: &str, folder: &str) -> system::Launch {
        system::Launch { path: String::new(), command: command.into(), folder: folder.into(), started: 100.0 }
    }

    #[test]
    fn background_work_is_named_and_followed() {
        let line = r#""D:\Blender 5\blender.exe" -b --factory-startup --python-exit-code 1 -P build.py"#;
        let w = Work::parse(&launch(line, r"C:\a\scratchpad\gemi\")).unwrap();
        assert_eq!(w.text(112.0), "gemi · build.py · 12 sn");
        assert_eq!(w.clock(175.0), "1:15");
        let scene = Work::parse(&launch(r#"blender -b "D:\my work\ev.blend" -f 1"#, r"D:\")).unwrap();
        assert_eq!(scene.text(101.0), "ev.blend · 1 sn");
        assert!(Work::parse(&launch(r"blender D:\ev.blend", r"D:\x")).is_none(), "pencereli Blender iş sayılmaz");

        let mut t = Watcher::default();
        assert_eq!(t.step(&[1], |_| Some(w.clone()), 112.0), None);
        t.step(&[], |_| None, 130.0);
        assert_eq!(t.now.as_ref().unwrap().text(250.0), "gemi · son iş 2 dk önce");
        let next = Work { step: "clay.py".into(), started: 260.0, ..w.clone() };
        t.step(&[2], |_| Some(next.clone()), 262.0);
        assert_eq!(t.now.as_ref().unwrap().step, "clay.py");
        t.step(&[], |_| None, 270.0);
        assert_eq!(t.step(&[], |_| None, 569.0), None);
        assert_eq!(t.step(&[], |_| None, 570.0).unwrap(), "Blender 5 dakikadır boşta: gemi · clay.py");
        assert!(t.now.is_none() && t.step(&[], |_| None, 900.0).is_none());
        // Tek kısa iş için haber verilmez.
        t.step(&[3], |_| Some(Work { started: 1000.0, ..w.clone() }), 1001.0);
        t.step(&[], |_| None, 1005.0);
        assert_eq!(t.step(&[], |_| None, 1400.0), None);
    }

    #[test]
    fn reads_how_a_process_was_started() {
        let dir = std::env::temp_dir();
        let mut c = std::process::Command::new("ping").args(["-n", "5", "127.0.0.1"]).current_dir(&dir).stdout(std::process::Stdio::null()).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(400));
        let l = system::launch_of(c.id());
        let _ = c.kill();
        let _ = c.wait();
        let l = l.unwrap();
        assert!(l.command.contains("-n 5 127.0.0.1"), "{}", l.command);
        assert_eq!(l.folder.trim_end_matches('\\').to_lowercase(), dir.to_string_lossy().trim_end_matches('\\').to_lowercase());
        assert!((now() - l.started).abs() < 5.0, "{}", l.started);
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
