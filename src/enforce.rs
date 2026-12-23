//! Odak kurallarını uygular: bildirimleri susturur, yasaklı programları kapatır,
//! tanımadığını bildirir. Kendi iş parçacığında çalışır, odak kapalıyken uyur.

use crate::logic::app_name;
use crate::rules::{Rules, Verdict, exe_of, protected};
use crate::{quiet, system, usage};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

const STEP: Duration = Duration::from_secs(1);
/// Normal kapanma için tanınan süre; sonra "zorla kapatayım mı" sorulur.
const PATIENCE: Duration = Duration::from_secs(10);
/// "Kaydedilsin mi" penceresi açık kalabilir, aynı pencere sık sık dürtülmez.
const AGAIN: Duration = Duration::from_secs(40);
/// Cevapsız kalan soru ve site uyarısı bu kadar sonra yinelenir.
const REPEAT: Duration = Duration::from_secs(90);

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Order {
    pub quiet: bool,
    /// Yasaklar yürürlükteyse kurallar.
    pub rules: Option<Rules>,
    /// Render sürerken Blender kapatılmaz.
    pub rendering: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Event {
    Closed(String),
    /// Normal yolla kapanmadı.
    Stuck { exe: String, name: String },
    /// Listede yok.
    Unknown { path: String, name: String },
    /// Dikkat dağıtan site açık.
    Site(&'static str),
    /// Windows bildirimleri susturmaya izin vermedi.
    NotQuiet,
}

pub fn start(publish: impl Fn(Event) + Send + 'static) -> Sender<Order> {
    let (tx, rx) = channel::<Order>();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut order = Order::default();
        let mut quiet_now = None;
        let mut w = Watcher::default();
        loop {
            let next = if order.rules.is_some() { rx.recv_timeout(STEP) } else { rx.recv().map_err(Into::into) };
            match next {
                Ok(o) => order = rx.try_iter().last().unwrap_or(o),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => return,
            }
            if quiet_now != Some(order.quiet) {
                quiet_now = Some(order.quiet);
                if quiet::set(order.quiet).is_err() && order.quiet {
                    publish(Event::NotQuiet);
                }
            }
            match &order.rules {
                Some(rules) => w.step(rules, order.rendering, &publish),
                None => w = Watcher::default(),
            }
        }
    });
    tx
}

/// Kapatılmakta olan program.
struct Closing {
    since: Instant,
    /// Kapanması istenen pencereler ve ne zaman istendiği.
    asked: HashMap<isize, Instant>,
    /// Zorla kapatma bir kez sorulur.
    stuck: bool,
}

#[derive(Default)]
struct Watcher {
    closing: HashMap<String, Closing>,
    told: HashMap<String, Instant>,
}

impl Watcher {
    /// Aynı şeyi sık sık söylememek için.
    fn fresh(&mut self, key: &str) -> bool {
        let old = self.told.get(key).is_none_or(|t| t.elapsed() >= REPEAT);
        if old {
            self.told.insert(key.to_string(), Instant::now());
        }
        old
    }

    fn step(&mut self, rules: &Rules, rendering: bool, publish: &impl Fn(Event)) {
        let safe = |path: &str| protected(path) || (rendering && exe_of(path) == "blender.exe");
        let blocked = |path: &str| !safe(path) && rules.of(&exe_of(path)).is_some_and(|r| r.verdict == Verdict::Block);
        let running: Vec<(u32, String)> = system::processes_with_paths().into_iter().filter(|p| blocked(&p.1)).collect();
        let windows: Vec<system::Win> = system::windows().into_iter().map(|w| w.0).collect();

        let alive: HashSet<String> = running.iter().map(|p| exe_of(&p.1)).collect();
        self.closing.retain(|exe, _| alive.contains(exe));
        for exe in &alive {
            let path = &running.iter().find(|p| exe_of(&p.1) == *exe).unwrap().1;
            let mine: Vec<isize> = windows.iter().filter(|w| exe_of(&w.path) == *exe).map(|w| w.hwnd).collect();
            let new = || Closing { since: Instant::now(), asked: HashMap::new(), stuck: false };
            let first = !self.closing.contains_key(exe);
            let c = self.closing.entry(exe.clone()).or_insert_with(new);
            // Saklanan pencere yeniden açılırsa yeni sayılır.
            c.asked.retain(|h, _| mine.contains(h));
            let mut closed = first;
            for h in mine.iter().copied() {
                if c.asked.get(&h).is_none_or(|t| t.elapsed() >= AGAIN) {
                    closed |= !c.asked.contains_key(&h);
                    system::close_window(h);
                    c.asked.insert(h, Instant::now());
                }
            }
            if closed {
                publish(Event::Closed(app_name(path)));
            }
            if c.since.elapsed() < PATIENCE {
                continue;
            }
            if rules.of(exe).is_some_and(|r| r.force) {
                running.iter().filter(|p| exe_of(&p.1) == *exe).for_each(|p| system::terminate(p.0, &p.1));
            } else if !c.stuck {
                c.stuck = true;
                publish(Event::Stuck { exe: exe.clone(), name: app_name(path) });
            }
        }

        let Some((title, path)) = usage::front_window() else { return };
        // Görev çubuğunda yeri olmayan pencereler (sürücü, tepsi) sorulmaz.
        let ordinary = windows.iter().any(|w| exe_of(&w.path) == exe_of(&path));
        if ordinary && !safe(&path) && rules.of(&exe_of(&path)).is_none() && self.fresh(&path) {
            publish(Event::Unknown { name: app_name(&path), path: path.clone() });
        }
        if let Some(site) = site(&exe_of(&path), &title)
            && self.fresh(site)
        {
            publish(Event::Site(site));
        }
    }
}

/// Tarayıcının başlığından dikkat dağıtan site. Tam engel eklentiyle gelecek.
fn site(exe: &str, title: &str) -> Option<&'static str> {
    const BROWSERS: [&str; 6] = ["brave.exe", "chrome.exe", "msedge.exe", "firefox.exe", "opera.exe", "vivaldi.exe"];
    if !BROWSERS.contains(&exe) {
        return None;
    }
    // Başlığın sonundaki tarayıcı adı ve baştaki "(3) " bildirim sayısı atılır.
    let page = title.rsplit_once(" - ").map_or(title, |p| p.0).trim();
    let page = match page.strip_prefix('(').and_then(|p| p.split_once(") ")) {
        Some((n, rest)) if n.chars().all(|c| c.is_ascii_digit() || c == '+') => rest,
        _ => page,
    };
    let last = page.rsplit(['•', '|', '-', '/']).next().unwrap_or(page).trim();
    match (page, last) {
        // Ders videoları açık kalmalı: yalnızca ana sayfanın adı çıplak "YouTube"dur.
        ("YouTube", _) => Some("YouTube"),
        (_, l) if l.starts_with("Instagram") => Some("Instagram"),
        (_, "TikTok") => Some("TikTok"),
        (_, "X") => Some("X"),
        _ => None,
    }
}

/// Ders dışı süresi sayılan siteler; burada YouTube'un her sayfası sayılır.
pub fn leisure(path: &str, title: &str) -> Option<&'static str> {
    let exe = exe_of(path);
    site(&exe, title).or_else(|| {
        let page = title.rsplit_once(" - ")?.0.trim();
        // Tarayıcı olduğunu `site` ile aynı listeden anla.
        (site(&exe, "YouTube - x").is_some() && page.ends_with("- YouTube")).then_some("YouTube")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distracting_sites() {
        let b = |t: &str| site("brave.exe", t);
        assert_eq!(b("(3) Instagram - Brave"), Some("Instagram"));
        assert_eq!(b("Ayşe (@ayse) • Instagram photos and videos - Brave"), Some("Instagram"));
        assert_eq!(b("Mesajlar • Instagram - Brave"), Some("Instagram"));
        assert_eq!(b("(20) YouTube - Brave"), Some("YouTube"));
        assert_eq!(b("Üslü Sayılar 1 - YouTube - Brave"), None);
        assert_eq!(b("Ana Sayfa / X - Brave"), Some("X"));
        let l = |t: &str| leisure(r"C:\b\brave.exe", t);
        assert_eq!(l("Üslü Sayılar 1 - YouTube - Brave"), Some("YouTube"));
        assert_eq!((l("Instagram - Brave"), l("Gmail - Brave")), (Some("Instagram"), None));
        assert_eq!(leisure("notepad.exe", "a - YouTube - Not Defteri"), None);
        assert_eq!(site("notepad.exe", "Instagram - Not Defteri"), None);
    }

    /// Kendi küçük penceremizi yasaklar: kapanmalı, yeniden açılınca yine kapanmalı.
    /// PCBAR_DENEME=<exe> cargo test yasakla -- --ignored --nocapture
    #[test]
    #[ignore]
    fn yasakla_ve_kapat() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let exe = std::env::var("PCBAR_DENEME").unwrap();
        let mut rules = Rules::default();
        rules.set(&exe, Verdict::Block);
        let events = std::cell::RefCell::new(Vec::new());
        let mut w = Watcher::default();
        for round in 0..2 {
            let mut child = std::process::Command::new(&exe).spawn().unwrap();
            std::thread::sleep(Duration::from_millis(900));
            for _ in 0..4 {
                w.step(&rules, false, &|e| events.borrow_mut().push(e));
                std::thread::sleep(Duration::from_millis(400));
            }
            let over = child.try_wait().unwrap().is_some();
            let _ = child.kill();
            assert!(over, "{round}. tur: pencere kapanmadı");
        }
        let closed = events.borrow().iter().filter(|e| matches!(e, Event::Closed(_))).count();
        println!("{:?}", events.borrow());
        assert_eq!(closed, 2);
    }
}
