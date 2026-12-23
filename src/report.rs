//! Gün sonu raporu: ne kadar çalışıldı, ne bitti, kaç kez bırakıldı.

use crate::focus::{Marks, Outcome, Record};
use std::collections::HashMap;
use crate::lang::{english, t};
use crate::usage::{date, day_name, fmt_secs};
use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Default)]
pub struct Line {
    pub title: String,
    pub worked: u32,
    pub planned: u32,
    pub done: u32,
    pub quit: u32,
    pub skipped: u32,
    /// O dersin son kaydı; sonuç buna yazılır.
    pub id: String,
    /// Doğru, yanlış, boş; hiç yazılmadıysa yok.
    pub marks: Option<[u32; 3]>,
}

#[derive(Debug, PartialEq, Default)]
pub struct Report {
    pub day: i64,
    /// Dersler; aynı ad tek satırda toplanır, ilk çalışılan başta.
    pub lines: Vec<Line>,
    pub worked: u32,
    pub rest: u32,
    pub done: u32,
    pub quits: u32,
    pub skips: u32,
    /// Ders dışında dikkat dağıtan sitelerde geçen süre.
    pub sites: Vec<(String, u32)>,
}

impl Report {
    pub fn new(records: &[Record], marks: &HashMap<String, Marks>, sites: Vec<(String, u32)>, day: i64) -> Self {
        let mut out = Self { day, sites, ..Default::default() };
        for r in records.iter().filter(|r| r.day == day) {
            out.quits += (r.outcome == Outcome::Quit) as u32;
            if r.rest {
                out.rest += r.worked;
                continue;
            }
            out.worked += r.worked;
            out.done += (r.outcome == Outcome::Done) as u32;
            let i = out.lines.iter().position(|l| l.title == r.title).unwrap_or_else(|| {
                out.lines.push(Line { title: r.title.clone(), ..Default::default() });
                out.lines.len() - 1
            });
            let line = &mut out.lines[i];
            line.worked += r.worked;
            line.planned += r.minutes * 60;
            line.done += (r.outcome == Outcome::Done) as u32;
            line.quit += (r.outcome == Outcome::Quit) as u32;
            line.skipped += (r.outcome == Outcome::Skip) as u32;
            out.skips += (r.outcome == Outcome::Skip) as u32;
            if r.outcome == Outcome::Old {
                continue;
            }
            line.id = r.id();
            if let Some(m) = marks.get(&line.id).filter(|m| m.right.or(m.wrong).or(m.blank).is_some()) {
                let sum = line.marks.get_or_insert([0; 3]);
                for (s, v) in sum.iter_mut().zip([m.right, m.wrong, m.blank]) {
                    *s += v.unwrap_or(0);
                }
            }
        }
        out
    }

    /// "12 doğru, 3 yanlış, 1 boş"
    pub fn marks_text([right, wrong, blank]: [u32; 3]) -> String {
        format!("{right} {}, {wrong} {}, {blank} {}", t("doğru"), t("yanlış"), t("boş"))
    }

    pub fn day_text(&self) -> String {
        let (y, m, d) = date(self.day);
        if english() {
            format!("{y}-{m:02}-{d:02} {}", day_name(self.day))
        } else {
            format!("{d:02}.{m:02}.{y} {}", day_name(self.day))
        }
    }

    /// Başka yere yapıştırılacak metin.
    pub fn text(&self, name: &str) -> String {
        let head = if name.is_empty() { t("Odak") } else { name };
        let mut out = format!("{head} · {}\r\n", self.day_text());
        let mut line = |a: &str, b: String| out += &format!("{a}: {b}\r\n");
        line(t("Toplam odak"), fmt_secs(self.worked));
        line(t("Tamamlanan görev"), self.done.to_string());
        line(t("Atlanan görev"), self.skips.to_string());
        line(t("Erken bırakma"), self.quits.to_string());
        line(t("Mola"), fmt_secs(self.rest));
        for l in &self.lines {
            let mut time = format!("{} / {}", fmt_secs(l.worked), fmt_secs(l.planned));
            if l.skipped > 0 {
                time += &format!(" ({})", t("atlandı"));
            }
            if l.quit > 0 {
                time += &format!(" ({})", t("erken bırakıldı"));
            }
            if let Some(m) = l.marks {
                time += &format!(" · {}", Self::marks_text(m));
            }
            line(&format!("- {}", l.title), time);
        }
        for (site, secs) in &self.sites {
            line(&format!("{} {site}", t("Ders dışı")), fmt_secs(*secs));
        }
        out
    }
}

/// Hayalet yarış: bugünkü çalışma, dünün aynı saatine karşı.
#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Race {
    /// Dün çalışılmadıysa son yedi günün ortalamasıyla yarışılır.
    pub average: bool,
    pub then: u32,
    pub now: u32,
}

impl Race {
    pub fn new(records: &[Record], worked: u32, now: f64, today: i64) -> Option<Self> {
        let by_now = |back: i64| -> u32 {
            let cut = now - back as f64 * 86_400.0;
            let part = |r: &Record| {
                let share = ((cut - r.start) / (r.end - r.start).max(1.0)).clamp(0.0, 1.0);
                (r.worked as f64 * share) as u32
            };
            records.iter().filter(|r| r.day == today - back && !r.rest).map(part).sum()
        };
        let studied = |back: i64| records.iter().any(|r| r.day == today - back && !r.rest && r.worked >= 60);
        if studied(1) {
            return Some(Self { average: false, then: by_now(1), now: worked });
        }
        let days: Vec<i64> = (2..=7).filter(|d| studied(*d)).collect();
        let sum: u32 = days.iter().map(|d| by_now(*d)).sum();
        (!days.is_empty()).then(|| Self { average: true, then: sum / days.len() as u32, now: worked })
    }

    /// Bir dakikadan az fark başa baş sayılır.
    pub fn ahead(&self) -> Option<bool> {
        (self.now.abs_diff(self.then) >= 60).then_some(self.now > self.then)
    }

    pub fn text(&self) -> String {
        let (then, gap) = (fmt_secs(self.then), fmt_secs(self.now.abs_diff(self.then)));
        let end = match (self.ahead(), english()) {
            (None, false) => "başa başsın".to_string(),
            (Some(true), false) => format!("{gap} öndesin"),
            (Some(false), false) => format!("{gap} geridesin"),
            (None, true) => "you are level".to_string(),
            (Some(true), true) => format!("you are {gap} ahead"),
            (Some(false), true) => format!("you are {gap} behind"),
        };
        match (self.average, english()) {
            (false, false) => format!("Dün bu saatte {then}, {end}"),
            (true, false) => format!("Ortalaman bu saatte {then}, {end}"),
            (false, true) => format!("Yesterday by now {then}, {end}"),
            (true, true) => format!("Usually by now {then}, {end}"),
        }
    }
}

/// Gün gün çalışma; GitHub'ın kareleri gibi.
#[derive(Debug, PartialEq, Default)]
pub struct Calendar {
    pub days: BTreeMap<i64, u32>,
    pub today: i64,
}

pub const WEEKS: i64 = 26;

impl Calendar {
    /// `worked`: bugünkü süre, süren görev dahil.
    pub fn new(records: &[Record], worked: u32, today: i64) -> Self {
        let mut days = BTreeMap::new();
        for r in records.iter().filter(|r| !r.rest) {
            *days.entry(r.day).or_insert(0) += r.worked;
        }
        days.insert(today, worked);
        days.retain(|_, s| *s >= 60);
        Self { days, today }
    }

    /// Sol üst köşedeki pazartesi.
    pub fn first(&self) -> i64 {
        self.today - self.today.rem_euclid(7) - (WEEKS - 1) * 7
    }

    pub fn on(&self, day: i64) -> u32 {
        self.days.get(&day).copied().unwrap_or(0)
    }

    /// Karenin koyuluğu, 0..=4.
    pub fn level(&self, day: i64) -> usize {
        match self.on(day) / 60 {
            0 => 0,
            1..30 => 1,
            30..60 => 2,
            60..120 => 3,
            _ => 4,
        }
    }

    /// Art arda çalışılan günler. Bugün daha başlanmadıysa seri bozulmuş sayılmaz.
    pub fn streak(&self) -> u32 {
        let from = if self.on(self.today) > 0 { self.today } else { self.today - 1 };
        (0..).take_while(|i| self.on(from - i) > 0).count() as u32
    }

    pub fn best(&self) -> u32 {
        let (mut best, mut run, mut last) = (0, 0, i64::MIN);
        for d in self.days.keys() {
            run = if last.checked_add(1) == Some(*d) { run + 1 } else { 1 };
            (best, last) = (best.max(run), *d);
        }
        best
    }

    /// Bu haftanın toplamı.
    pub fn week(&self) -> u32 {
        self.days.range(self.today - self.today.rem_euclid(7)..=self.today).map(|d| d.1).sum()
    }

    pub fn total(&self) -> u32 {
        self.days.values().sum()
    }
}

pub fn month_name(month: u16) -> &'static str {
    const TR: [&str; 12] = ["Oca", "Şub", "Mar", "Nis", "May", "Haz", "Tem", "Ağu", "Eyl", "Eki", "Kas", "Ara"];
    const EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    (if english() { EN } else { TR })[(month.clamp(1, 12) - 1) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lesson(day: i64, start: f64, worked: u32) -> Record {
        let end = start + worked as f64;
        Record { day, start, end, worked, minutes: 40, rest: false, outcome: Outcome::Done, title: "x".into() }
    }

    #[test]
    fn races_the_same_hour_of_yesterday() {
        let day = 86_400.0;
        let now = 20.0 * day + 50_000.0;
        // Dün 40 dakika çalışılmış, yarısı şu anki saatten sonra.
        let all = [lesson(19, 19.0 * day + 48_800.0, 2400)];
        let r = Race::new(&all, 480, now, 20).unwrap();
        assert_eq!((r.average, r.then, r.ahead()), (false, 1200, Some(false)));
        assert_eq!(r.text(), "Dün bu saatte 20 dk, 12 dk geridesin");
        let old = [lesson(17, 17.0 * day, 600), lesson(15, 15.0 * day, 1200)];
        let r = Race::new(&old, 930, now, 20).unwrap();
        assert_eq!((r.average, r.then, r.ahead()), (true, 900, None));
        assert_eq!(Race::new(&[], 100, now, 20), None);
    }

    #[test]
    fn calendar_streaks() {
        let all: Vec<_> = [1, 2, 3, 4, 8, 9].map(|d| lesson(d, 0.0, 1800)).to_vec();
        let c = Calendar::new(&all, 0, 10);
        assert_eq!((c.streak(), c.best(), c.level(9), c.level(5)), (2, 4, 2, 0));
        let c = Calendar::new(&all, 7300, 10);
        assert_eq!((c.streak(), c.level(10), c.total()), (3, 4, 6 * 1800 + 7300));
        assert_eq!(c.week(), 2 * 1800 + 7300, "7. gün pazartesidir");
        assert_eq!(c.first().rem_euclid(7), 0);
    }

    #[test]
    fn groups_a_day() {
        let r = |day, title: &str, worked, rest, outcome| Record {
            day,
            start: 0.0,
            end: 0.0,
            worked,
            minutes: 40,
            rest,
            outcome,
            title: title.into(),
        };
        let all = [
            r(9, "Mat", 999, false, Outcome::Done),
            r(10, "Mat", 1500, false, Outcome::Quit),
            r(10, "Mola", 600, true, Outcome::Done),
            r(10, "Mat", 2400, false, Outcome::Done),
            r(10, "Tür", 60, false, Outcome::Old),
        ];
        let mark = Marks { right: Some(12), wrong: Some(3), ..Default::default() };
        let marks = HashMap::from([("0-0".to_string(), mark)]);
        let x = Report::new(&all[..1], &marks, Vec::new(), 9);
        assert_eq!(x.lines[0].marks, Some([12, 3, 0]));
        assert!(x.text("").contains("12 doğru, 3 yanlış, 0 boş"));
        let x = Report::new(&all, &HashMap::new(), vec![("YouTube".into(), 2700)], 10);
        assert_eq!((x.worked, x.rest, x.done, x.quits, x.lines.len()), (3960, 600, 1, 1, 2));
        assert_eq!((x.lines[0].worked, x.lines[0].planned), (3900, 4800));
        let text = x.text("DGS");
        assert!(text.starts_with("DGS · ") && text.contains("- Mat: 1 sa 5 dk / 1 sa 20 dk (erken bırakıldı)"), "{text}");
        assert!(text.contains("Ders dışı YouTube: 45 dk"), "{text}");
    }
}
