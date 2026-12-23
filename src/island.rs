//! Canlı ada: ders kayıtlarından büyür. Ayrı bir puan tutulmaz, ada her
//! seferinde geçmişten yeniden kurulur.

use crate::focus::{Outcome, Record};
use crate::lang::{english, t};
use crate::usage::fmt_secs;

/// Bir ev, ağaç veya çiçeklik bu kadar çalışmayla biter.
const STEP: u32 = 20 * 60;
/// Yer dolunca yeni şey dikilmez, baştan başlayarak eskiler büyür.
pub const SLOTS: usize = 36;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    House,
    Tree,
    Flowers,
}

impl Kind {
    const ALL: [Kind; 3] = [Kind::House, Kind::Tree, Kind::Flowers];

    fn of(title: &str) -> Self {
        match crate::notion::subject(title) {
            "Matematik" | "Geometri" | "Math" => Kind::House,
            "Türkçe" => Kind::Tree,
            _ => Kind::Flowers,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Kind::House => t("ev"),
            Kind::Tree => t("ağaç"),
            Kind::Flowers => t("çiçeklik"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Item {
    pub kind: Kind,
    /// 1..=3; yer dolduktan sonra artar.
    pub level: u8,
    /// Büyümesi sürüyorsa 1'den küçük.
    pub grown: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Weather {
    Clear,
    /// Son görev atlandı.
    Cloudy,
    /// Son plan erken bırakıldı; yeni ders havayı açar.
    Storm,
}

/// Toplam çalışmayla gelen büyük yapılar: saniye ve adı.
const LANDMARKS: [(u32, &str); 4] =
    [(3600, "Yelkenli"), (5 * 3600, "Deniz feneri"), (15 * 3600, "Yel değirmeni"), (40 * 3600, "Kale")];

#[derive(Debug, PartialEq)]
pub struct Island {
    pub items: Vec<Item>,
    pub weather: Weather,
    pub total: u32,
    /// Şu an ders sürüyor.
    pub working: bool,
    /// Büyümekte olan şey ve kalan süresi.
    growing: Option<(Kind, u32)>,
}

impl Island {
    /// `live`: süren dersin adı ve şu ana kadarki süresi.
    pub fn new(records: &[Record], live: Option<(&str, u32)>) -> Self {
        let mut done: Vec<Kind> = Vec::new();
        let mut left = [0u32; 3];
        let mut total = 0;
        let mut last = None;
        let past = records.iter().filter(|r| !r.rest).map(|r| (r.title.as_str(), r.worked));
        for (title, secs) in past.chain(live) {
            let kind = Kind::of(title);
            total += secs;
            left[kind as usize] += secs;
            while left[kind as usize] >= STEP {
                left[kind as usize] -= STEP;
                done.push(kind);
            }
            last = Some(kind);
        }
        // Süren ders varsa onun, yoksa bitmeye en yakın olanın kalanı yazılır.
        let half = |k: &Kind| left[*k as usize] >= 60;
        let near = Kind::ALL.into_iter().filter(half).max_by_key(|k| left[*k as usize]);
        let growing = live.and(last).or(near).or(last).map(|k| (k, STEP - left[k as usize]));
        let mut items: Vec<Item> = Vec::new();
        for (i, kind) in done.iter().enumerate() {
            match items.get_mut(i % SLOTS).filter(|_| i >= SLOTS) {
                Some(old) => old.level = (old.level + 1).min(3),
                None => items.push(Item { kind: *kind, level: 1, grown: 1.0 }),
            }
        }
        for kind in Kind::ALL.into_iter().filter(half) {
            if items.len() < SLOTS {
                items.push(Item { kind, level: 1, grown: left[kind as usize] as f32 / STEP as f32 });
            }
        }
        let weather = match records.last().map(|r| r.outcome) {
            _ if live.is_some() => Weather::Clear,
            Some(Outcome::Quit) => Weather::Storm,
            Some(Outcome::Skip) => Weather::Cloudy,
            _ => Weather::Clear,
        };
        Self { items, weather, total, working: live.is_some(), growing }
    }

    /// Yapı adaya geldi mi. Sıra: yelkenli, fener, değirmen, kale.
    pub fn has(&self, landmark: usize) -> bool {
        self.total >= LANDMARKS[landmark].0
    }

    pub fn weather_text(&self) -> &'static str {
        match self.weather {
            Weather::Storm => t("Fırtına var, son planı erken bıraktın. Yeni bir ders havayı açar."),
            Weather::Cloudy => t("Hava kapalı, son görevi atladın."),
            Weather::Clear if self.working => t("Ders sürüyor, adan büyüyor."),
            Weather::Clear if self.total == 0 => t("Adan boş. İlk dersinle büyümeye başlar."),
            Weather::Clear => t("Hava açık."),
        }
    }

    /// "7 ev, 4 ağaç"
    pub fn count_text(&self) -> String {
        let count = |k: Kind| self.items.iter().filter(|i| i.kind == k && i.grown >= 1.0).count();
        let part = |k: Kind| match count(k) {
            0 => None,
            n => Some(format!("{n} {}", k.name())),
        };
        Kind::ALL.into_iter().filter_map(part).collect::<Vec<_>>().join(", ")
    }

    pub fn next_text(&self) -> String {
        let small = self.growing.map(|(k, wait)| match english() {
            true => format!("Next {}: {}", k.name(), fmt_secs(wait)),
            false => format!("Sıradaki {}: {}", k.name(), fmt_secs(wait)),
        });
        let big = LANDMARKS.iter().find(|l| l.0 > self.total).map(|(need, name)| {
            let name = crate::lang::translate(name);
            format!("{name}: {}", fmt_secs(need - self.total))
        });
        [small, big].into_iter().flatten().collect::<Vec<_>>().join("  ·  ")
    }
}

/// Ada merkezine göre yer. Büyüdükçe eskiler yerinde kalır, yeniler dışa eklenir.
pub fn place(i: usize) -> (f32, f32) {
    let r = 44.0 * (i as f32 + 0.35).sqrt();
    let a = i as f32 * 2.399_963 + 0.6;
    (r * a.cos(), r * a.sin() * 0.28)
}

/// Adanın yarı genişliği.
pub fn radius(items: usize) -> f32 {
    46.0 + 44.0 * (items as f32).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(title: &str, minutes: u32, outcome: Outcome) -> Record {
        Record {
            day: 1,
            start: 0.0,
            end: 0.0,
            worked: minutes * 60,
            minutes,
            rest: title == "Mola",
            outcome,
            title: title.into(),
        }
    }

    #[test]
    fn grows_from_lessons() {
        let all = [
            r("Matematik soru", 50, Outcome::Done),
            r("Mola", 60, Outcome::Done),
            r("Türkçe paragraf", 25, Outcome::Done),
        ];
        let i = Island::new(&all, None);
        let kinds: Vec<_> = i.items.iter().map(|x| (x.kind, x.grown)).collect();
        assert_eq!(kinds, [(Kind::House, 1.0), (Kind::House, 1.0), (Kind::Tree, 1.0), (Kind::House, 0.5), (Kind::Tree, 0.25)]);
        assert_eq!((i.total, i.has(0), i.has(1)), (75 * 60, true, false));
        assert_eq!(i.count_text(), "2 ev, 1 ağaç");
        assert_eq!(i.next_text(), "Sıradaki ev: 10 dk  ·  Deniz feneri: 3 sa 45 dk");
        // Süren ders anında eklenir.
        let live = Island::new(&all, Some(("Türkçe", 600)));
        assert_eq!((live.items.len(), live.items[4].grown), (5, 0.75));
        assert!(live.next_text().starts_with("Sıradaki ağaç: 5 dk"));
        assert!(Island::new(&[], None).items.is_empty());
    }

    #[test]
    fn weather_follows_the_last_lesson() {
        let quit = [r("Matematik", 5, Outcome::Quit)];
        assert_eq!(Island::new(&quit, None).weather, Weather::Storm);
        assert_eq!(Island::new(&quit, Some(("Matematik", 1))).weather, Weather::Clear);
        assert_eq!(Island::new(&[quit[0].clone(), r("Fizik", 20, Outcome::Done)], None).weather, Weather::Clear);
        assert_eq!(Island::new(&[r("Fizik", 1, Outcome::Skip)], None).weather, Weather::Cloudy);
    }

    #[test]
    fn full_island_grows_upwards() {
        let i = Island::new(&[r("Matematik", 20 * 40, Outcome::Done)], None);
        assert_eq!((i.items.len(), i.items[0].level, i.items[4].level), (SLOTS, 2, 1));
        for n in 0..SLOTS {
            let (x, y) = place(n);
            let r = radius(n + 1);
            assert!((x / r).powi(2) + (y / (r * 0.3)).powi(2) < 1.0, "{n} adanın dışında");
        }
        assert!(radius(SLOTS) < 340.0);
    }
}
