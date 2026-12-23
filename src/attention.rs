//! Dikkat dedektörü: ders sırasında programdan programa atlamayı fark eder.

const WINDOW: f64 = 300.0;
const LIMIT: usize = 9;
/// Bir kez sorduktan sonra bu kadar susar.
const QUIET: f64 = 1200.0;

#[derive(Default)]
pub struct Attention {
    /// Son iki program. Video ile not arasında gidip gelmek atlama sayılmaz.
    recent: [String; 2],
    switches: Vec<f64>,
    asked: Option<f64>,
}

impl Attention {
    pub fn reset(&mut self) {
        self.recent = Default::default();
        self.switches.clear();
    }

    /// Öne gelen program. Dağınıklık sınırı aşılırsa atlama sayısını döner.
    pub fn seen(&mut self, app: &str, now: f64) -> Option<usize> {
        if self.recent[0] == app {
            return None;
        }
        if !self.recent[1].is_empty() && self.recent[1] != app {
            self.switches.push(now);
        }
        self.recent.swap(0, 1);
        self.recent[0] = app.to_string();
        self.switches.retain(|t| now - t < WINDOW);
        let quiet = self.asked.is_some_and(|t| now - t < QUIET);
        (self.switches.len() >= LIMIT && !quiet).then(|| {
            self.asked = Some(now);
            std::mem::take(&mut self.switches).len()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_and_forth_is_fine_but_wandering_is_not() {
        let mut a = Attention::default();
        for i in 0..60 {
            assert_eq!(a.seen(["brave", "notion"][i % 2], i as f64), None);
        }
        a.reset();
        let wander = |a: &mut Attention, from: f64, gap: f64| {
            (0..12).filter_map(|i| a.seen(["brave", "notion", "spotify"][i % 3], from + i as f64 * gap)).collect::<Vec<_>>()
        };
        assert_eq!(wander(&mut a, 100.0, 10.0), [9]);
        a.reset();
        assert!(wander(&mut a, 400.0, 10.0).is_empty(), "20 dakika sormaz");
        a.reset();
        assert_eq!(wander(&mut a, 2000.0, 10.0), [9]);
        a.reset();
        assert!(wander(&mut a, 9000.0, 60.0).is_empty(), "yavaş geçiş sayılmaz");
    }
}
