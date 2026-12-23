//! Zamanlayıcı ve yapılacaklar.

use crate::settings::data_file;
use windows::Win32::System::SystemInformation::GetLocalTime;

const TIMER_FILE: &str = "zamanlayici.txt";
const TODO_FILE: &str = "yapilacaklar.txt";

/// Bitiş anı tutulur; bar kapanıp açılsa da geri sayım doğru sürer.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Timer {
    total: f64,
    end: f64,
    /// Duraklatıldıysa kalan saniye.
    held: Option<f64>,
}

impl Timer {
    pub fn load() -> Self {
        let text = std::fs::read_to_string(data_file(TIMER_FILE)).unwrap_or_default();
        Self::parse(&text).unwrap_or_default()
    }

    fn parse(text: &str) -> Option<Self> {
        let n: Vec<f64> = text.split_whitespace().filter_map(|w| w.parse().ok()).collect();
        let [total, end, held] = n[..] else { return None };
        Some(Self { total, end, held: (held >= 0.0).then_some(held) })
    }

    fn save(&self) {
        let text = format!("{} {} {}", self.total, self.end, self.held.unwrap_or(-1.0));
        let _ = std::fs::write(data_file(TIMER_FILE), text);
    }

    pub fn on(&self) -> bool {
        self.total > 0.0
    }

    pub fn paused(&self) -> bool {
        self.held.is_some()
    }

    pub fn start(&mut self, secs: f64, now: f64) {
        *self = Self { total: secs, end: now + secs, held: None };
        self.save();
    }

    pub fn toggle(&mut self, now: f64) {
        match self.held.take() {
            Some(left) => self.end = now + left,
            None => self.held = Some(self.left(now)),
        }
        self.save();
    }

    /// Tekerlekle dakika ekleyip çıkarma.
    pub fn adjust(&mut self, secs: f64, now: f64) {
        let left = (self.left(now) + secs).max(60.0);
        self.total = self.total.max(left);
        if self.held.is_some() { self.held = Some(left) } else { self.end = now + left }
        self.save();
    }

    pub fn stop(&mut self) {
        *self = Self::default();
        self.save();
    }

    pub fn left(&self, now: f64) -> f64 {
        self.held.unwrap_or(self.end - now).clamp(0.0, self.total)
    }

    /// Kalanın bütüne oranı.
    pub fn share(&self, now: f64) -> f32 {
        if self.on() { (self.left(now) / self.total) as f32 } else { 0.0 }
    }

    /// Süre dolduysa sıfırlar ve ne kadarlık olduğunu bir kez söyler.
    pub fn finished(&mut self, now: f64) -> Option<u32> {
        let over = self.on() && !self.paused() && self.left(now) <= 0.0;
        over.then(|| {
            let total = self.total as u32;
            self.stop();
            total
        })
    }

    pub fn text(&self, now: f64) -> String {
        let s = self.left(now).ceil() as u32;
        if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Todo {
    pub text: String,
    pub done: bool,
    /// Hatırlatma anı ve "18:00" yazısı.
    pub at: Option<(f64, String)>,
    told: bool,
}

#[derive(Default)]
pub struct Todos(pub Vec<Todo>);

impl Todos {
    pub fn load() -> Self {
        Self::parse(&std::fs::read_to_string(data_file(TODO_FILE)).unwrap_or_default())
    }

    fn parse(text: &str) -> Self {
        let item = |l: &str| {
            let p: Vec<&str> = l.splitn(5, '\t').collect();
            let [done, told, at, clock, text] = p[..] else { return None };
            let at = at.parse().ok().filter(|_| !clock.is_empty()).map(|a| (a, clock.to_string()));
            Some(Todo { text: text.into(), done: done == "1", at, told: told == "1" })
        };
        Self(text.lines().filter_map(item).collect())
    }

    fn to_text(&self) -> String {
        let line = |t: &Todo| {
            let (at, clock) = t.at.clone().unwrap_or((0.0, String::new()));
            format!("{}\t{}\t{at}\t{clock}\t{}\n", t.done as u8, t.told as u8, t.text)
        };
        self.0.iter().map(line).collect()
    }

    pub fn save(&self) {
        let _ = std::fs::write(data_file(TODO_FILE), self.to_text());
    }

    pub fn add(&mut self, typed: &str, now: f64, second_of_day: u32) {
        let (text, clock) = split_time(typed);
        if text.is_empty() {
            return;
        }
        let at = clock.map(|(h, m)| {
            let target = h * 3600 + m * 60;
            // Saati geçtiyse yarın demektir.
            let wait = (target + 86_400 - second_of_day - 1) % 86_400 + 1;
            (now + wait as f64, format!("{h:02}:{m:02}"))
        });
        self.0.insert(0, Todo { text, done: false, at, told: false });
        self.0.truncate(100);
        self.save();
    }

    /// Zamanı gelenler, her biri bir kez.
    pub fn due(&mut self, now: f64) -> Option<String> {
        let i = self.0.iter().position(|t| !t.done && !t.told && t.at.as_ref().is_some_and(|a| a.0 <= now))?;
        self.0[i].told = true;
        self.save();
        Some(self.0[i].text.clone())
    }
}

/// "Render'a bak 18:00" → metin ve saat. Saat başta veya sonda olabilir.
fn split_time(typed: &str) -> (String, Option<(u32, u32)>) {
    let words: Vec<&str> = typed.split_whitespace().collect();
    let clock = |w: &str| {
        let (h, m) = w.split_once([':', '.'])?;
        let ok = (1..=2).contains(&h.len()) && m.len() == 2;
        let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
        (ok && h < 24 && m < 60).then_some((h, m))
    };
    if words.len() > 1 {
        if let Some(c) = clock(words[words.len() - 1]) {
            return (words[..words.len() - 1].join(" "), Some(c));
        }
        if let Some(c) = clock(words[0]) {
            return (words[1..].join(" "), Some(c));
        }
    }
    (words.join(" "), None)
}

pub fn second_of_day() -> u32 {
    let t = unsafe { GetLocalTime() };
    t.wHour as u32 * 3600 + t.wMinute as u32 * 60 + t.wSecond as u32
}

#[cfg(test)]
impl Timer {
    pub fn sample(total: f64, end: f64) -> Self {
        Self { total, end, held: None }
    }
}

#[cfg(test)]
impl Todo {
    pub fn samples(english: bool) -> Vec<Self> {
        let list = if english {
            [("Check render", "18:00", false), ("Upload the video", "", false), ("Finish the thumbnail", "", true)]
        } else {
            [("Render'a bak", "18:00", false), ("Videoyu yükle", "", false), ("Kapak resmini bitir", "", true)]
        };
        let at = |c: &str| (!c.is_empty()).then(|| (0.0, c.to_string()));
        list.map(|(text, c, done)| Self { text: text.into(), done, at: at(c), told: false }).to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_counts_pauses_and_ends_once() {
        let mut t = Timer { total: 300.0, end: 1300.0, held: None };
        assert_eq!((t.text(1000.0), t.share(1150.0)), ("5:00".into(), 0.5));
        t.held = Some(t.left(1100.0));
        assert_eq!(t.left(5000.0), 200.0);
        assert_eq!(Timer { total: 7200.0, end: 7200.0, held: None }.text(0.0), "2:00:00");
        let t = Timer { total: 60.0, end: 60.0, held: None };
        assert!(t.on() && t.left(61.0) <= 0.0);
        let text = format!("{} {} {}", t.total, t.end, -1.0);
        assert_eq!(Timer::parse(&text), Some(t));
        assert_eq!(Timer::parse("bozuk"), None);
    }

    #[test]
    fn reminder_times() {
        assert_eq!(split_time("Render'a bak 18:00"), ("Render'a bak".into(), Some((18, 0))));
        assert_eq!(split_time("9.30 toplantı"), ("toplantı".into(), Some((9, 30))));
        assert_eq!(split_time("sürüm 1.10 çıkar"), ("sürüm 1.10 çıkar".into(), None));
        assert_eq!(split_time("25:00 x").1, None);
        assert_eq!(split_time("18:00"), ("18:00".into(), None));
    }

    #[test]
    fn todos_remind_once_and_survive_disk() {
        let at = |s: &str, now: u32| {
            let mut t = Todos::default();
            let (text, clock) = split_time(s);
            let (h, m) = clock.unwrap();
            let wait = (h * 3600 + m * 60 + 86_400 - now - 1) % 86_400 + 1;
            t.0.push(Todo { text, done: false, at: Some((wait as f64, "x".into())), told: false });
            t
        };
        assert_eq!(at("a 18:00", 17 * 3600).0[0].at.as_ref().unwrap().0, 3600.0);
        assert_eq!(at("a 08:00", 9 * 3600).0[0].at.as_ref().unwrap().0, 23.0 * 3600.0);
        let t = at("çay\u{2009}iç 18:00", 0);
        assert_eq!(Todos::parse(&t.to_text()).0, t.0);
        assert!(Todos::parse("bozuk satır\n").0.is_empty());
    }
}
