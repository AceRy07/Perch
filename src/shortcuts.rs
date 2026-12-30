//! Kullanıcının sabitlediği programlar ve adresler: `kisayollar.txt`.

pub const MAX: usize = 18;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    pub name: String,
    pub target: String,
    pub app: bool,
}

impl Shortcut {
    /// Bu açık pencere, kısayolun programına mı ait? Öyleyse yenisi açılmaz.
    pub fn owns(&self, path: &str, title: &str) -> bool {
        let path = path.to_lowercase();
        let file = path.rsplit('\\').next().unwrap_or_default();
        let target = self.target.to_lowercase();
        if !self.app {
            return target.ends_with(".exe") && path == target;
        }
        let id = target.strip_prefix("shell:appsfolder\\").unwrap_or(&target);
        // Mağaza uygulaması: kimlik "Paket_abc!App", klasör "...\Paket_1.0_x64__abc\".
        if let Some((family, _)) = id.split_once('!') {
            let package = family.split('_').next().unwrap_or(family);
            // UWP pencereleri ortak bir sürecin içinde durur, orada yalnızca başlık vardır.
            return path.contains(&format!("\\{package}_"))
                || (file == "applicationframehost.exe" && title.to_lowercase() == self.name.to_lowercase());
        }
        if id.ends_with(".exe") {
            return id.rsplit('\\').next() == Some(file);
        }
        // Gezgin'de aynı adlı bir klasör açık olabilir.
        if file == "explorer.exe" {
            return false;
        }
        let name = self.name.to_lowercase();
        let stem = file.strip_suffix(".exe").unwrap_or(file);
        // "Visual Studio Code" code.exe, "Google Antigravity" antigravity.exe olur.
        if stem == name || name.split(' ').next_back() == Some(stem) {
            return true;
        }
        // Tarayıcı sekmesinin başlığı "... - Discord" olabilir, o Discord değildir.
        let browser = ["chrome", "msedge", "brave", "firefox", "opera", "vivaldi"].contains(&stem);
        if browser && !name.contains(stem.trim_start_matches("ms")) {
            return false;
        }
        let title = title.to_lowercase();
        title == name || title.ends_with(&format!(" - {name}"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Shortcuts(pub Vec<Shortcut>);

impl Shortcuts {
    pub fn has(&self, target: &str) -> Option<usize> {
        let target = target.to_lowercase();
        self.0.iter().position(|s| s.target.to_lowercase() == target)
    }

    pub fn parse(text: &str) -> Self {
        let mut shortcuts = Self(Vec::new());

        for raw_line in text.lines() {
            let line = raw_line.trim_end_matches('\r');
            let mut parts = line.split('\t');
            let (Some(kind), Some(name), Some(target), None) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                continue;
            };

            let app = match kind {
                "u" => true,
                "d" => false,
                _ => continue,
            };

            shortcuts.add(Shortcut {
                name: name.to_string(),
                target: target.to_string(),
                app,
            });
        }

        shortcuts
    }

    pub fn text(&self) -> String {
        self.0
            .iter()
            .map(|s| {
                let kind = if s.app { "u" } else { "d" };
                format!("{kind}\t{}\t{}", sanitize(&s.name), sanitize(&s.target))
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn add(&mut self, s: Shortcut) -> bool {
        if self.0.len() >= MAX || s.name.trim().is_empty() || s.target.trim().is_empty() {
            return false;
        }

        let target_lower = s.target.to_lowercase();
        if self
            .0
            .iter()
            .any(|existing| existing.target.to_lowercase() == target_lower)
        {
            return false;
        }

        self.0.push(s);
        true
    }

    pub fn remove(&mut self, i: usize) {
        if i < self.0.len() {
            self.0.remove(i);
        }
    }
}

pub fn from_link(input: &str) -> Option<Shortcut> {
    let raw = input.trim();
    if raw.is_empty() || raw.chars().any(char::is_whitespace) {
        return None;
    }

    let (scheme, rest) = if let Some((s, r)) = raw.split_once("://") {
        if s.eq_ignore_ascii_case("http") {
            ("http", r)
        } else if s.eq_ignore_ascii_case("https") {
            ("https", r)
        } else {
            return None;
        }
    } else {
        let prefix = raw.split(['/', '?', '#']).next().unwrap_or("");
        if let Some((before, after)) = prefix.split_once(':') {
            if !before.contains('.') || after.is_empty() || after.parse::<u16>().is_err() {
                return None;
            }
        }
        ("https", raw)
    };

    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return None;
    }

    let host = if let Some((h, port)) = authority.split_once(':') {
        if port.is_empty() || port.parse::<u16>().is_err() {
            return None;
        }
        h
    } else {
        authority
    };

    if !is_valid_host(host) {
        return None;
    }

    let name = if host.len() > 4 && host[..4].eq_ignore_ascii_case("www.") {
        &host[4..]
    } else {
        host
    };

    Some(Shortcut {
        name: name.to_string(),
        target: format!("{scheme}://{rest}"),
        app: false,
    })
}

fn sanitize(s: &str) -> String {
    s.replace("\r\n", " ").replace(['\t', '\r', '\n'], " ")
}

fn is_valid_host(host: &str) -> bool {
    if host.is_empty() || !host.contains('.') || host.starts_with('.') || host.ends_with('.') {
        return false;
    }

    host.split('.').all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_valid_and_skip_invalid() {
        let input = "\
u\tNot Defteri\tMicrosoft.WindowsNotepad_8wekyb3d8bbwe!App\r
d\tGoogle\thttps://www.google.com\r\n\
x\tBozukTur\thttps://example.com
d\tEksikAlan
d\tFazla\tAlan\tVar
d\t\thttps://bos-ad.com
d\tBosHedef\t   
d\tTekrar\tHTTPS://WWW.GOOGLE.COM
";
        let parsed = Shortcuts::parse(input);
        assert_eq!(parsed.0.len(), 2);
        assert_eq!(
            parsed.0[0],
            Shortcut {
                name: "Not Defteri".into(),
                target: "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App".into(),
                app: true,
            }
        );
        assert_eq!(
            parsed.0[1],
            Shortcut {
                name: "Google".into(),
                target: "https://www.google.com".into(),
                app: false,
            }
        );
    }

    #[test]
    fn owns_its_own_windows_only() {
        let app = |name: &str, id: &str| Shortcut { name: name.into(), target: format!("shell:AppsFolder\\{id}"), app: true };
        let claude = app("Claude", "Claude_pzs8sxrjxfjjc!Claude");
        assert!(claude.owns(r"C:\Program Files\WindowsApps\Claude_1.0_x64__pzs8sxrjxfjjc\app\claude.exe", "x"));
        let brave = app("Brave", "Brave");
        assert!(brave.owns(r"C:\x\brave.exe", "Sayfa - Brave"));
        assert!(!brave.owns(r"C:\Windows\explorer.exe", "Brave"));
        assert!(!brave.owns(r"C:\x\notepad.exe", "Brave hakkında notlar"));
        let discord = app("Discord", "com.squirrel.Discord.Discord");
        assert!(discord.owns(r"C:\x\Discord.exe", "x"));
        assert!(!discord.owns(r"C:\x\brave.exe", "Sunucu - Discord"));
        let code = app("Visual Studio Code", "Microsoft.VisualStudioCode");
        assert!(code.owns(r"C:\x\Code.exe", "main.rs"));
        let chrome = app("Google Chrome", "Chrome");
        assert!(chrome.owns(r"C:\x\chrome.exe", "Sayfa - Google Chrome"));
        let store = app("Spotify", "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify");
        assert!(!store.owns(r"C:\x\Spotify.exe", "Spotify"));
        let exe = Shortcut { name: "A".into(), target: r"D:\a\A.exe".into(), app: false };
        assert!(exe.owns(r"d:\a\a.exe", "") && !exe.owns(r"d:\b\a.exe", ""));
        let site = from_link("claude.ai").unwrap();
        assert!(!site.owns(r"C:\x\brave.exe", "claude.ai"));
    }

    #[test]
    fn parse_respects_max() {
        let lines = (0..25)
            .map(|i| format!("d\tSite{i}\thttps://site{i}.example.com"))
            .collect::<Vec<_>>()
            .join("\n");
        let parsed = Shortcuts::parse(&lines);
        assert_eq!(parsed.0.len(), MAX);
    }

    #[test]
    fn text_roundtrip_and_sanitization() {
        let list = Shortcuts(vec![
            Shortcut {
                name: "Ad\tSekme\nSatir".into(),
                target: "C:\\Dosya\r\nYolu\t1".into(),
                app: false,
            },
            Shortcut {
                name: "Uygulama".into(),
                target: "App.Id".into(),
                app: true,
            },
        ]);

        let serialized = list.text();
        assert_eq!(
            serialized,
            "d\tAd Sekme Satir\tC:\\Dosya Yolu 1\nu\tUygulama\tApp.Id"
        );

        let reparsed = Shortcuts::parse(&serialized);
        assert_eq!(reparsed.text(), serialized);
    }

    #[test]
    fn add_rejects_empty_duplicate_and_full() {
        let mut list = Shortcuts::default();

        assert!(!list.add(Shortcut {
            name: "   ".into(),
            target: "https://a.com".into(),
            app: false,
        }));
        assert!(!list.add(Shortcut {
            name: "A".into(),
            target: "".into(),
            app: false,
        }));

        assert!(list.add(Shortcut {
            name: "A".into(),
            target: "https://Example.com".into(),
            app: false,
        }));
        assert!(!list.add(Shortcut {
            name: "A2".into(),
            target: "https://example.com".into(),
            app: true,
        }));

        for i in 1..MAX {
            assert!(list.add(Shortcut {
                name: format!("Item{i}"),
                target: format!("https://item{i}.com"),
                app: false,
            }));
        }
        assert_eq!(list.0.len(), MAX);

        assert!(!list.add(Shortcut {
            name: "Fazla".into(),
            target: "https://fazla.com".into(),
            app: false,
        }));
    }

    #[test]
    fn remove_in_bounds_and_out_of_bounds() {
        let mut list = Shortcuts::parse("d\tA\thttps://a.com\nd\tB\thttps://b.com");
        list.remove(5);
        assert_eq!(list.0.len(), 2);

        list.remove(0);
        assert_eq!(list.0.len(), 1);
        assert_eq!(list.0[0].name, "B");

        list.remove(0);
        assert!(list.0.is_empty());
        list.remove(0);
        assert!(list.0.is_empty());
    }

    #[test]
    fn from_link_valid_cases() {
        assert_eq!(
            from_link("claude.ai/new"),
            Some(Shortcut {
                name: "claude.ai".into(),
                target: "https://claude.ai/new".into(),
                app: false,
            })
        );
        assert_eq!(
            from_link("https://www.google.com"),
            Some(Shortcut {
                name: "google.com".into(),
                target: "https://www.google.com".into(),
                app: false,
            })
        );
        assert_eq!(
            from_link("  http://WWW.Example.com:8080/path?q=1#top  "),
            Some(Shortcut {
                name: "Example.com".into(),
                target: "http://WWW.Example.com:8080/path?q=1#top".into(),
                app: false,
            })
        );
        assert_eq!(
            from_link("example.com:3000/test"),
            Some(Shortcut {
                name: "example.com".into(),
                target: "https://example.com:3000/test".into(),
                app: false,
            })
        );
    }

    #[test]
    fn from_link_invalid_cases() {
        for bad in [
            "",
            "   ",
            "localhost",
            "https://localhost",
            "hello world.com",
            "https://example.com/a b",
            "javascript:alert(1)",
            "file:///C:/Windows/notepad.exe",
            "file:test.txt",
            "ftp://example.com",
            "mailto:user@example.com",
            "user@example.com",
            "https://.example.com",
            "https://example.com.",
            "https://a..b.com",
            "http:example.com",
        ] {
            assert_eq!(from_link(bad), None, "expected None for {bad:?}");
        }
    }
}
