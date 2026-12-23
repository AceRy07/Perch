//! Odak sırasında izinli ve yasaklı programlar.

use crate::settings::data_file;
use crate::system::is_system;

const FILE: &str = "odak-kurallar.txt";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    Allow,
    Block,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Rule {
    /// Küçük harfle dosya adı: güncellenince klasörü değişse de aynı kalır.
    pub exe: String,
    /// Simgesi için son görülen yeri.
    pub path: String,
    pub verdict: Verdict,
    /// Normal yolla kapanmazsa sormadan zorla kapat.
    pub force: bool,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Rules {
    /// Modun adı: "DGS". Boşsa genel ad kullanılır.
    pub name: String,
    pub list: Vec<Rule>,
}

pub fn exe_of(path: &str) -> String {
    path.rsplit('\\').next().unwrap_or(path).to_lowercase()
}

/// Kullanıcı istese de dokunulmayacaklar: Windows, barın kendisi ve Claude.
pub fn protected(path: &str) -> bool {
    path.is_empty() || is_system(path) || exe_of(path) == "claude.exe"
}

impl Rules {
    pub fn load() -> Self {
        Self::parse(&std::fs::read_to_string(data_file(FILE)).unwrap_or_default())
    }

    fn parse(text: &str) -> Self {
        let mut out = Self::default();
        for l in text.lines() {
            let p: Vec<&str> = l.splitn(3, '\t').collect();
            let (verdict, force) = match p[0] {
                "ad" if p.len() > 1 => {
                    out.name = p[1].trim().to_string();
                    continue;
                }
                "izin" => (Verdict::Allow, false),
                "yasak" => (Verdict::Block, false),
                "zorla" => (Verdict::Block, true),
                _ => continue,
            };
            let exe = p.get(1).map(|e| e.trim().to_lowercase()).unwrap_or_default();
            if !exe.is_empty() && !out.list.iter().any(|r| r.exe == exe) {
                out.list.push(Rule { exe, path: p.get(2).unwrap_or(&"").to_string(), verdict, force });
            }
        }
        out
    }

    fn to_text(&self) -> String {
        let word = |r: &Rule| match (r.verdict, r.force) {
            (Verdict::Allow, _) => "izin",
            (_, false) => "yasak",
            (_, true) => "zorla",
        };
        let head = if self.name.is_empty() { String::new() } else { format!("ad\t{}\n", self.name) };
        self.list.iter().fold(head, |t, r| t + &format!("{}\t{}\t{}\n", word(r), r.exe, r.path))
    }

    fn save(&self) {
        let _ = std::fs::write(data_file(FILE), self.to_text());
    }

    pub fn of(&self, exe: &str) -> Option<&Rule> {
        self.list.iter().find(|r| r.exe == exe)
    }

    pub fn set(&mut self, path: &str, verdict: Verdict) {
        if verdict == Verdict::Block && protected(path) {
            return;
        }
        let exe = exe_of(path);
        match self.list.iter_mut().find(|r| r.exe == exe) {
            Some(r) => (r.verdict, r.force) = (verdict, false),
            None => self.list.push(Rule { exe, path: path.into(), verdict, force: false }),
        }
        self.save();
    }

    pub fn force(&mut self, exe: &str) {
        if let Some(r) = self.list.iter_mut().find(|r| r.exe == exe) {
            r.force = true;
            self.save();
        }
    }

    pub fn remove(&mut self, exe: &str) {
        self.list.retain(|r| r.exe != exe);
        self.save();
    }

    pub fn with(&self, verdict: Verdict) -> Vec<&Rule> {
        self.list.iter().filter(|r| r.verdict == verdict).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_survive_disk() {
        let mut r = Rules::parse("ad\tDGS\nizin\tBrave.exe\tC:\\B\\brave.exe\nyasak\tdiscord.exe\nbozuk\nyasak\n");
        assert_eq!((r.name.as_str(), r.list.len()), ("DGS", 2));
        assert_eq!(r.of("discord.exe").unwrap().verdict, Verdict::Block);
        r.list[1].force = true;
        assert_eq!(Rules::parse(&r.to_text()), r);
    }

    #[test]
    fn some_programs_are_never_touched() {
        assert!(protected(r"C:\Windows\explorer.exe") && protected(""));
        assert!(protected(r"D:\x\Claude.exe"));
        assert!(!protected(r"C:\Program Files\Discord\Discord.exe"));
        let mut r = Rules::default();
        r.set(r"C:\Windows\System32\cmd.exe", Verdict::Block);
        r.set(r"D:\x\claude.exe", Verdict::Block);
        assert!(r.list.is_empty());
        r.set(r"D:\oyun\Oyun.exe", Verdict::Block);
        r.set(r"D:\yeni\oyun.exe", Verdict::Allow);
        assert_eq!((r.list.len(), r.list[0].verdict), (1, Verdict::Allow));
    }
}
