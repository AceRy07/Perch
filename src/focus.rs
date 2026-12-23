//! Odak modu: ders planı ve sayaç. Plan ve oturum yalnızca uygulamanın
//! klasöründe durur.

use crate::logic::fold_into;
use crate::settings::data_file;
use std::collections::HashMap;

const PLAN_FILE: &str = "odak-plan.txt";
const SESSION_FILE: &str = "odak-oturum.txt";
/// Biten görevler; gün sonu raporu buradan çıkar.
const HISTORY_FILE: &str = "odak-gecmis.txt";
/// Doğru, yanlış, boş ve notlar; aynı dersin son satırı geçerlidir.
const MARKS_FILE: &str = "odak-sonuc.txt";
/// Bundan uzun kopukluk, bilgisayarın kapalı veya uykuda olduğunu gösterir.
const AWAY: f64 = 60.0;
const SAVE_EVERY: f64 = 20.0;
const USUAL_MINUTES: u32 = 25;
const BREAK: f64 = 300.0;

#[derive(Clone, PartialEq, Debug)]
pub struct Task {
    pub title: String,
    pub minutes: u32,
    pub link: String,
    pub rest: bool,
}

/// Bitirilmiş veya geçilmiş görev.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Done {
    start: f64,
    worked: f64,
}

#[derive(Clone, PartialEq, Debug)]
struct Session {
    /// Bitenler; sıradaki görevin planda kaçıncı olduğunu da verir.
    done: Vec<Done>,
    start: f64,
    end: f64,
    /// Sayacın en son işlediği an.
    seen: f64,
    /// Araya giren kısa molanın bitişi; görev o sırada durur.
    pause: Option<f64>,
}

#[derive(PartialEq, Debug)]
pub enum Event {
    /// Biten görev ve başlayan görevin sırası.
    Next(usize, usize),
    /// Kısa mola bitti, aynı görev sürüyor.
    Back,
    Finished,
}

#[derive(Default)]
pub struct Focus {
    pub plan: Vec<Task>,
    session: Option<Session>,
    saved: f64,
    pub history: Vec<Record>,
    pub marks: HashMap<String, Marks>,
}

/// Yazılan satırdan görev: "Matematik videosu 40 https://…"
pub fn parse_task(typed: &str) -> Option<Task> {
    let mut link = String::new();
    let mut words: Vec<&str> = Vec::new();
    for w in typed.split_whitespace() {
        if is_link(w) { link = w.to_string() } else { words.push(w) }
    }
    let unit = |w: &str| ["dk", "dk.", "dakika", "min", "m"].contains(&w.to_lowercase().as_str());
    if words.len() > 2 && words.last().is_some_and(|w| unit(w)) {
        words.pop();
    }
    let number = |w: &str| {
        let digits = w.trim_end_matches(|c: char| c.is_alphabetic());
        let rest = &w[digits.len()..];
        digits.parse::<u32>().ok().filter(|n| (1..=600).contains(n) && (rest.is_empty() || unit(rest)))
    };
    let minutes = if words.len() > 1 { words.last().and_then(|w| number(w)) } else { None };
    if minutes.is_some() {
        words.pop();
    }
    let title = words.join(" ");
    (!title.is_empty()).then(|| Task { rest: is_rest(&title), title, minutes: minutes.unwrap_or(USUAL_MINUTES), link })
}

pub fn is_link(w: &str) -> bool {
    w.starts_with("https://") || w.starts_with("http://")
}

fn is_rest(title: &str) -> bool {
    let mut folded = Vec::new();
    fold_into(title.as_bytes(), &mut folded);
    ["mola", "break", "ara"].iter().any(|r| folded == r.as_bytes() || folded.starts_with(format!("{r} ").as_bytes()))
}

impl Task {
    /// Düzenleme kutusuna konan hali; `parse_task` aynen geri okur.
    pub fn typed(&self) -> String {
        let link = if self.link.is_empty() { String::new() } else { format!(" {}", self.link) };
        format!("{} {}{link}", self.title, self.minutes)
    }

    fn secs(&self) -> f64 {
        self.minutes as f64 * 60.0
    }

    fn line(&self) -> String {
        format!("{}\t{}\t{}\t{}\n", self.minutes, self.rest as u8, self.link, self.title)
    }

    fn parse(line: &str) -> Option<Self> {
        let p: Vec<&str> = line.splitn(4, '\t').collect();
        let [minutes, rest, link, title] = p[..] else { return None };
        let link = if is_link(link) { link.to_string() } else { String::new() };
        let minutes = minutes.parse().ok().filter(|m| (1..=600).contains(m))?;
        Some(Self { title: title.trim().into(), minutes, link, rest: rest == "1" }).filter(|t| !t.title.is_empty())
    }
}

impl Session {
    fn text(&self) -> String {
        let done: String = self.done.iter().map(|d| format!("{} {}\n", d.start, d.worked)).collect();
        format!("{} {} {} {}\n{done}", self.start, self.end, self.seen, self.pause.unwrap_or(0.0))
    }

    fn parse(text: &str) -> Option<Self> {
        let numbers = |l: &str| l.split(' ').map(str::parse::<f64>).collect::<Result<Vec<_>, _>>().ok();
        let mut lines = text.lines();
        // Eski sürüm molayı yazmazdı.
        let first = numbers(lines.next()?)?;
        let [start, end, seen] = *first.get(..3)? else { return None };
        let pause = first.get(3).copied().filter(|p| *p > 0.0);
        let mut done = Vec::new();
        for l in lines {
            let [start, worked] = numbers(l)?[..] else { return None };
            done.push(Done { start, worked });
        }
        Some(Self { done, start, end, seen, pause })
    }
}

impl Focus {
    pub fn load() -> Self {
        let read = |f| std::fs::read_to_string(data_file(f)).unwrap_or_default();
        let plan: Vec<Task> = read(PLAN_FILE).lines().filter_map(Task::parse).collect();
        // Plan elle değiştirildiyse artık olmayan bir görevde kalınmasın.
        let session = Session::parse(&read(SESSION_FILE)).filter(|s| s.done.len() < plan.len());
        let history = read(HISTORY_FILE).lines().filter_map(Record::parse).collect();
        let marks = read(MARKS_FILE).lines().filter_map(Marks::parse).collect();
        Self { plan, session, saved: 0.0, history, marks }
    }

    pub fn save_plan(&self) {
        let _ = std::fs::write(data_file(PLAN_FILE), self.plan.iter().map(Task::line).collect::<String>());
    }

    pub fn save_session(&self) {
        let file = data_file(SESSION_FILE);
        match &self.session {
            Some(s) => {
                // Yarım yazılmış oturum okunmasın.
                let temp = data_file("odak-oturum.yeni");
                if std::fs::write(&temp, s.text()).is_ok() {
                    let _ = std::fs::rename(temp, file);
                }
            }
            None => drop(std::fs::remove_file(file)),
        }
    }

    pub fn on(&self) -> bool {
        self.session.is_some()
    }

    /// Şu anki görevin sırası.
    pub fn current(&self) -> Option<usize> {
        self.session.as_ref().map(|s| s.done.len())
    }

    pub fn left(&self, now: f64) -> f64 {
        // Kısa molada görevin kalanı donar.
        self.session.as_ref().map_or(0.0, |s| (s.end - s.pause.unwrap_or(now)).max(0.0))
    }

    /// Ders sürüyor mu; molada yasaklar kalkar.
    pub fn working(&self) -> bool {
        self.studying() && !self.paused()
    }

    /// Şu anki görev ders mi; kısa mola bunu değiştirmez.
    fn studying(&self) -> bool {
        self.current().is_some_and(|i| !self.plan[i].rest)
    }

    pub fn paused(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.pause.is_some())
    }

    /// Dersin ortasında kısa mola; görev sonra kaldığı yerden sürer.
    pub fn take_break(&mut self, now: f64) {
        if self.working()
            && let Some(s) = &mut self.session
        {
            s.pause = Some(now + BREAK);
            s.end += BREAK;
        }
    }

    /// Ekrandaki geri sayım: kısa mola varsa onun kalanı.
    fn shown(&self, now: f64) -> f64 {
        let pause = self.session.as_ref().and_then(|s| s.pause);
        pause.map_or_else(|| self.left(now), |p| (p - now).max(0.0))
    }

    /// Süren ders görevinin bitişi ve adı.
    pub fn lesson(&self) -> Option<(f64, &str)> {
        let s = self.session.as_ref().filter(|_| self.working())?;
        Some((s.end, &self.plan[s.done.len()].title))
    }

    /// Kalanın bütüne oranı.
    pub fn share(&self, now: f64) -> f32 {
        let total = if self.paused() { BREAK } else { self.current().map_or(1.0, |i| self.plan[i].secs()) };
        (self.shown(now) / total).clamp(0.0, 1.0) as f32
    }

    pub fn clock(&self, now: f64) -> String {
        let s = self.shown(now).ceil() as u32;
        if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
    }

    /// Her görevin başlangıcı ve sonda planın bitişi. Başlamadıysa şimdi
    /// başlanmış gibi hesaplanır.
    pub fn starts(&self, now: f64) -> Vec<f64> {
        let mut out: Vec<f64> = Vec::new();
        let mut at = now;
        if let Some(s) = &self.session {
            out.extend(s.done.iter().map(|d| d.start));
            out.push(s.start);
            at = s.end.max(now);
        }
        for t in self.plan.iter().skip(out.len()) {
            out.push(at);
            at += t.secs();
        }
        out.push(at);
        out
    }

    /// Ders ve mola dakikaları.
    pub fn totals(&self) -> (u32, u32) {
        let sum = |rest| self.plan.iter().filter(|t| t.rest == rest).map(|t| t.minutes).sum();
        (sum(false), sum(true))
    }

    pub fn start(&mut self, now: f64) {
        if self.session.is_none()
            && let Some(t) = self.plan.first()
        {
            self.session = Some(Session { done: Vec::new(), start: now, end: now + t.secs(), seen: now, pause: None });
        }
    }

    /// Süren görevde şu ana kadar çalışılan saniye.
    fn worked(&self, now: f64) -> f64 {
        self.current().map_or(0.0, |i| (self.plan[i].secs() - self.left(now)).max(0.0))
    }

    /// Dersin yarısından azı mı çalışıldı.
    pub fn short(&self, now: f64) -> bool {
        self.studying() && self.current().is_some_and(|i| self.worked(now) < self.plan[i].secs() / 2.0)
    }

    /// Süren dersin adı ve şu ana kadarki süresi.
    pub fn live(&self, now: f64) -> Option<(&str, u32)> {
        let i = self.current().filter(|_| self.studying())?;
        Some((&self.plan[i].title, self.worked(now) as u32))
    }

    /// Süren görevde çalışılan ve planlanan saniye.
    pub fn progress(&self, now: f64) -> (u32, u32) {
        (self.worked(now) as u32, self.current().map_or(0, |i| self.plan[i].minutes * 60))
    }

    /// Bugün derste geçen süre, süren görev dahil.
    pub fn worked_today(&self, now: f64, today: i64) -> u32 {
        let before: u32 = self.history.iter().filter(|r| r.day == today && !r.rest).map(|r| r.worked).sum();
        before + if self.studying() { self.worked(now) as u32 } else { 0 }
    }

    pub fn set_marks(&mut self, id: &str, marks: Marks) {
        use std::io::Write;
        if !cfg!(test)
            && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(data_file(MARKS_FILE))
        {
            let _ = f.write_all(marks.line(id).as_bytes());
        }
        self.marks.insert(id.to_string(), marks);
    }

    /// Notion'a gidecek dersler; molalar ve eski biçimli kayıtlar hariç.
    pub fn entries(&self) -> Vec<crate::notion::Entry> {
        let lesson = |r: &&Record| !r.rest && r.outcome != Outcome::Old;
        let entry = |r: &Record| {
            let m = self.marks.get(&r.id()).cloned().unwrap_or_default();
            crate::notion::Entry {
                id: r.id(),
                title: r.title.clone(),
                day: crate::usage::date(r.day),
                start: r.start,
                end: r.end,
                planned: r.minutes,
                worked: r.worked,
                quit: r.outcome == Outcome::Quit,
                skipped: r.outcome == Outcome::Skip,
                right: m.right,
                wrong: m.wrong,
                blank: m.blank,
                note: m.note,
            }
        };
        self.history.iter().filter(lesson).map(entry).collect()
    }

    /// Süren görevi geçmişe ekler.
    fn note(&mut self, now: f64, outcome: Outcome) {
        let (Some(i), Some(s)) = (self.current(), &self.session) else { return };
        let task = &self.plan[i];
        let record = Record {
            day: crate::usage::today(),
            start: s.start,
            end: now,
            worked: self.worked(now).round() as u32,
            minutes: task.minutes,
            rest: task.rest,
            outcome,
            title: task.title.replace('\t', " "),
        };
        self.history.push(record);
        write_last(&self.history);
    }

    /// Şu anki görevi bitirir ve sıradakine geçer.
    pub fn next(&mut self, now: f64) -> Option<Event> {
        let from = self.current()?;
        let worked = self.worked(now);
        self.note(now, if self.short(now) { Outcome::Skip } else { Outcome::Done });
        let s = self.session.as_mut()?;
        s.done.push(Done { start: s.start, worked });
        match self.plan.get(from + 1) {
            Some(t) => {
                (s.start, s.end, s.pause) = (now, now + t.secs(), None);
                Some(Event::Next(from, from + 1))
            }
            None => {
                self.session = None;
                Some(Event::Finished)
            }
        }
    }

    /// Plan bitmeden bırakır; o ana kadarki çalışma kayda geçer.
    pub fn stop(&mut self, now: f64) {
        self.note(now, Outcome::Quit);
        self.session = None;
    }

    /// Saniyede bir çağrılır. Bilgisayar kapalıyken geçen süre sayılmaz:
    /// görev kaldığı yerden sürer.
    pub fn tick(&mut self, now: f64) -> Option<Event> {
        let s = self.session.as_mut()?;
        let gap = now - s.seen;
        // Saat geri alındıysa da kalan süre değişmesin.
        if !(-AWAY..=AWAY).contains(&gap) {
            s.end += gap;
            s.pause = s.pause.map(|p| p + gap);
        }
        s.seen = now;
        if s.pause.is_some_and(|p| now >= p) {
            s.pause = None;
            self.history.push(Record {
                day: crate::usage::today(),
                start: now - BREAK,
                end: now,
                worked: BREAK as u32,
                minutes: BREAK as u32 / 60,
                rest: true,
                outcome: Outcome::Done,
                title: crate::lang::t("Kısa mola").into(),
            });
            write_last(&self.history);
            self.save_session();
            return Some(Event::Back);
        }
        let over = now >= s.end;
        let event = if over { self.next(now) } else { None };
        if event.is_some() || (now - self.saved).abs() >= SAVE_EVERY {
            self.saved = now;
            self.save_session();
        }
        event
    }

    /// Başlamış görevler yerinde kalır, yalnızca sonrakiler değişebilir.
    pub fn free(&self, i: usize) -> bool {
        i < self.plan.len() && self.current().is_none_or(|c| i > c)
    }

    /// `at` düzenlenen görev; yoksa sona eklenir.
    pub fn put(&mut self, at: Option<usize>, task: Task) {
        match at.filter(|i| self.free(*i)) {
            Some(i) => self.plan[i] = task,
            None => self.plan.push(task),
        }
        self.save_plan();
    }

    pub fn remove(&mut self, i: usize) {
        if self.free(i) {
            self.plan.remove(i);
            self.save_plan();
        }
    }

    pub fn move_by(&mut self, i: usize, step: isize) {
        let to = i.wrapping_add_signed(step);
        if self.free(i) && self.free(to) {
            self.plan.swap(i, to);
            self.save_plan();
        }
    }

    pub fn toggle_rest(&mut self, i: usize) {
        if self.free(i) {
            self.plan[i].rest = !self.plan[i].rest;
            self.save_plan();
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Outcome {
    Done,
    /// Yarısı bile çalışılmadan geçildi.
    Skip,
    /// Plan bitmeden bırakıldı.
    Quit,
    /// Eski sürümün kaydı: nasıl bittiği bilinmiyor.
    Old,
}

/// Geçmişteki bir görev.
#[derive(Clone, PartialEq, Debug)]
pub struct Record {
    pub day: i64,
    pub start: f64,
    pub end: f64,
    /// Çalışılan saniye.
    pub worked: u32,
    pub minutes: u32,
    pub rest: bool,
    pub outcome: Outcome,
    pub title: String,
}

/// Soru çözülen derste kullanıcının yazdığı sonuç.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Marks {
    pub right: Option<u32>,
    pub wrong: Option<u32>,
    pub blank: Option<u32>,
    pub note: String,
}

impl Marks {
    fn line(&self, id: &str) -> String {
        let n = |v: Option<u32>| v.map_or(String::new(), |v| v.to_string());
        format!("{id}\t{}\t{}\t{}\t{}\n", n(self.right), n(self.wrong), n(self.blank), self.note.replace(['\t', '\n'], " "))
    }

    fn parse(line: &str) -> Option<(String, Self)> {
        let [id, right, wrong, blank, note] = line.splitn(5, '\t').collect::<Vec<_>>()[..] else { return None };
        let n = |s: &str| s.parse().ok();
        Some((id.into(), Self { right: n(right), wrong: n(wrong), blank: n(blank), note: note.into() }))
    }
}

impl Record {
    pub fn id(&self) -> String {
        format!("{:.0}-{:.0}", self.start, self.end)
    }

    fn line(&self) -> String {
        let how = match self.outcome {
            Outcome::Quit => "birakti",
            Outcome::Skip => "atladi",
            _ => "tamam",
        };
        format!(
            "v2\t{}\t{:.0}\t{:.0}\t{}\t{}\t{}\t{how}\t{}\n",
            self.day, self.start, self.end, self.worked, self.minutes, self.rest as u8, self.title
        )
    }

    fn parse(line: &str) -> Option<Self> {
        let f: Vec<&str> = line.split('\t').collect();
        // İlk sürüm: gün, başlangıç, süre, dakika, mola, link, ad.
        if f.len() == 7 {
            let (start, worked) = (f[1].parse::<f64>().ok()?, f[2].parse::<u32>().ok()?);
            return Some(Self {
                day: f[0].parse().ok()?,
                start,
                end: start + worked as f64,
                worked,
                minutes: f[3].parse().ok()?,
                rest: f[4] == "1",
                outcome: Outcome::Old,
                title: f[6].into(),
            });
        }
        let ["v2", day, start, end, worked, minutes, rest, how, title] = f[..] else { return None };
        Some(Self {
            day: day.parse().ok()?,
            start: start.parse().ok()?,
            end: end.parse().ok()?,
            worked: worked.parse().ok()?,
            minutes: minutes.parse().ok()?,
            rest: rest == "1",
            outcome: match how {
                "birakti" => Outcome::Quit,
                "atladi" => Outcome::Skip,
                _ => Outcome::Done,
            },
            title: title.into(),
        })
    }
}

/// Geçmişe son ekleneni dosyaya da ekler.
fn write_last(history: &[Record]) {
    use std::io::Write;
    if cfg!(test) {
        return;
    }
    let file = std::fs::OpenOptions::new().create(true).append(true).open(data_file(HISTORY_FILE));
    if let (Ok(mut f), Some(r)) = (file, history.last()) {
        let _ = f.write_all(r.line().as_bytes());
    }
}

#[cfg(test)]
impl Focus {
    pub fn sample(tasks: &[&str], running: Option<(usize, f64, f64)>) -> Self {
        let plan: Vec<Task> = tasks.iter().filter_map(|t| parse_task(t)).collect();
        let session = running.map(|(at, now, left)| {
            let end = now + left;
            let start = end - plan[at].secs();
            let done = (0..at).map(|i| Done { start: start - 3000.0 * (at - i) as f64, worked: 60.0 }).collect();
            Session { done, start, end, seen: now, pause: None }
        });
        Self { plan, session, saved: now_far(), ..Default::default() }
    }
}

#[cfg(test)]
fn now_far() -> f64 {
    f64::MAX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_tasks() {
        let read = |s: &str| parse_task(s).map(|t| (t.title, t.minutes, t.link, t.rest));
        let s = String::from;
        assert_eq!(read("Matematik videosu 40"), Some((s("Matematik videosu"), 40, s(""), false)));
        assert_eq!(read("Türkçe paragraf 45 dk"), Some((s("Türkçe paragraf"), 45, s(""), false)));
        assert_eq!(read("Geometri 30dk https://a.b/c?x=1"), Some((s("Geometri"), 30, s("https://a.b/c?x=1"), false)));
        assert_eq!(read("Mola 10"), Some((s("Mola"), 10, s(""), true)));
        assert_eq!(read("Deneme 2"), Some((s("Deneme"), 2, s(""), false)));
        assert_eq!(read("Tekrar"), Some((s("Tekrar"), 25, s(""), false)));
        assert_eq!(read("Molalı çalışma 9000"), Some((s("Molalı çalışma 9000"), 25, s(""), false)));
        assert_eq!((read("  "), read("https://a.b")), (None, None));
        let x = parse_task("Matematik 2 tekrar 40 https://a.b").unwrap();
        assert_eq!(parse_task(&x.typed()), Some(x.clone()));
        assert_eq!(Task::parse(x.line().trim_end_matches('\n')), Some(x));
    }

    fn day() -> Focus {
        Focus::sample(&["A 40", "Mola 10", "B 20"], None)
    }

    #[test]
    fn times_follow_the_start() {
        let mut f = day();
        assert_eq!(f.starts(0.0), [0.0, 2400.0, 3000.0, 4200.0]);
        assert_eq!(f.totals(), (60, 10));
        f.start(100.0);
        assert_eq!((f.current(), f.clock(100.0), f.share(1300.0)), (Some(0), "40:00".into(), 0.5));
        // İlk görev erken bitti: sonrakiler öne kayar.
        assert_eq!(f.next(1300.0), Some(Event::Next(0, 1)));
        assert_eq!(f.starts(1300.0), [100.0, 1300.0, 1900.0, 3100.0]);
    }

    #[test]
    fn runs_by_itself_to_the_end() {
        let mut f = day();
        f.start(0.0);
        let mut events = Vec::new();
        for s in 1..=4300 {
            events.extend(f.tick(s as f64).map(|e| (s, e)));
        }
        assert_eq!(events, [(2400, Event::Next(0, 1)), (3000, Event::Next(1, 2)), (4200, Event::Finished)]);
        assert!(!f.on());
    }

    #[test]
    fn history_keeps_how_it_ended() {
        let mut f = day();
        f.start(0.0);
        f.next(1200.0);
        f.next(1300.0);
        f.stop(1360.0);
        let seen: Vec<_> = f.history.iter().map(|r| (r.worked, r.outcome)).collect();
        assert_eq!(seen, [(1200, Outcome::Done), (100, Outcome::Done), (60, Outcome::Quit)]);
        let today = f.history[0].day;
        assert_eq!(f.worked_today(1360.0, today), 1260, "mola sayılmaz");
        f.start(2000.0);
        assert_eq!(f.worked_today(2100.0, today), 1360, "süren görev sayılır");
        let last = &f.history[2];
        assert_eq!(Record::parse(last.line().trim_end()), Some(last.clone()));
        let old = Record::parse("155584\t1798043439\t71\t40\t0\t\tMatematik").unwrap();
        assert_eq!((old.worked, old.outcome, old.title.as_str()), (71, Outcome::Old, "Matematik"));
        assert_eq!(Record::parse("bozuk"), None);
    }

    #[test]
    fn hurried_tasks_are_skipped_not_done() {
        let mut f = day();
        f.start(0.0);
        assert!(f.short(1199.0) && !f.short(1200.0));
        f.next(100.0);
        assert!(!f.short(101.0), "mola her zaman geçilebilir");
        f.next(101.0);
        f.next(101.0 + 1200.0);
        let how: Vec<_> = f.history.iter().map(|r| r.outcome).collect();
        assert_eq!(how, [Outcome::Skip, Outcome::Done, Outcome::Done]);
        assert_eq!(Record::parse(f.history[0].line().trim_end()), Some(f.history[0].clone()));
        assert!(f.entries()[0].skipped);
    }

    #[test]
    fn marks_join_their_lesson() {
        let mut f = day();
        f.start(0.0);
        f.next(1200.0);
        f.next(1300.0);
        f.stop(1360.0);
        let id = f.history[0].id();
        let m = Marks { right: Some(12), wrong: None, blank: Some(0), note: "a\tb".into() };
        let (back_id, back) = Marks::parse(m.line(&id).trim_end()).unwrap();
        assert_eq!((back_id, back.right, back.wrong, back.blank, back.note.as_str()), (id.clone(), Some(12), None, Some(0), "a b"));
        f.set_marks(&id, m);
        let e = f.entries();
        assert_eq!((e.len(), e[0].right, e[0].quit, e[1].quit), (2, Some(12), false, true), "mola gitmez");
    }

    #[test]
    fn short_break_freezes_the_task() {
        let mut f = day();
        f.start(0.0);
        f.session.as_mut().unwrap().seen = 600.0;
        f.take_break(600.0);
        assert!(!f.working() && f.paused());
        assert_eq!((f.left(700.0), f.clock(700.0).as_str(), f.share(750.0)), (1800.0, "3:20", 0.5));
        assert_eq!(f.worked_today(800.0, crate::usage::today()), 600, "molada süre artmaz");
        f.session = Session::parse(&f.session.as_ref().unwrap().text());
        f.session.as_mut().unwrap().seen = 899.0;
        assert_eq!(f.tick(900.0), Some(Event::Back));
        assert!(f.working() && f.history.last().unwrap().rest);
        assert_eq!(f.left(900.0), 1800.0);
    }

    #[test]
    fn time_away_does_not_count() {
        let mut f = day();
        f.start(0.0);
        assert_eq!(f.tick(50.0), None);
        // Kısa kopukluk (bar yeniden açıldı) sayılır, uzun olan sayılmaz.
        let saved = Session::parse(&f.session.as_ref().unwrap().text()).unwrap();
        f.session = Some(saved);
        f.tick(100.0);
        assert_eq!(f.left(100.0), 2300.0);
        assert_eq!(f.tick(8000.0), None);
        assert_eq!(f.left(8000.0), 2300.0);
        f.tick(5000.0);
        assert_eq!(f.left(5000.0), 2300.0);
        assert!(Session::parse("1 2\n").is_none() && Session::parse("").is_none());
    }

    #[test]
    fn started_tasks_are_locked() {
        let mut f = Focus::sample(&["A 40", "B 10", "C 20", "D 5"], Some((1, 0.0, 300.0)));
        let names = |f: &Focus| f.plan.iter().map(|t| t.title.as_str()).collect::<String>();
        assert_eq!([0, 1, 2, 3, 4].map(|i| f.free(i)), [false, false, true, true, false]);
        f.move_by(3, -1);
        f.move_by(2, -1);
        f.remove(0);
        assert_eq!(names(&f), "ABDC");
        f.move_by(0, -1);
        f.put(Some(2), parse_task("E 9").unwrap());
        f.put(Some(1), parse_task("F 9").unwrap());
        assert_eq!(names(&f), "ABECF");
    }
}
