//! Gün sonu raporu: ne kadar çalışıldı, ne bitti, kaç kez bırakıldı.

use crate::focus::{Outcome, Record};
use crate::lang::{english, t};
use crate::usage::{date, day_name, fmt_secs};

#[derive(Debug, PartialEq, Default)]
pub struct Line {
    pub title: String,
    pub worked: u32,
    pub planned: u32,
    pub done: u32,
    pub quit: u32,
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
    /// Ders dışında dikkat dağıtan sitelerde geçen süre.
    pub sites: Vec<(String, u32)>,
}

impl Report {
    pub fn new(records: &[Record], sites: Vec<(String, u32)>, day: i64) -> Self {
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
        }
        out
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
        line(t("Erken bırakma"), self.quits.to_string());
        line(t("Mola"), fmt_secs(self.rest));
        for l in &self.lines {
            let mut time = format!("{} / {}", fmt_secs(l.worked), fmt_secs(l.planned));
            if l.quit > 0 {
                time += &format!(" ({})", t("erken bırakıldı"));
            }
            line(&format!("- {}", l.title), time);
        }
        for (site, secs) in &self.sites {
            line(&format!("{} {site}", t("Ders dışı")), fmt_secs(*secs));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let x = Report::new(&all, vec![("YouTube".into(), 2700)], 10);
        assert_eq!((x.worked, x.rest, x.done, x.quits, x.lines.len()), (3960, 600, 1, 1, 2));
        assert_eq!((x.lines[0].worked, x.lines[0].planned), (3900, 4800));
        let text = x.text("DGS");
        assert!(text.starts_with("DGS · ") && text.contains("- Mat: 1 sa 5 dk / 1 sa 20 dk (erken bırakıldı)"), "{text}");
        assert!(text.contains("Ders dışı YouTube: 45 dk"), "{text}");
    }
}
