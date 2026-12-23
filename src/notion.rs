//! Biten dersleri kullanıcının Notion'una yazar. İsteğe bağlıdır; bağlanmadıysa
//! hiçbir ağ bağlantısı kurulmaz.
//!
//! Kayıtlar önce bilgisayara yazılır, buradan sırayla gönderilir. Anahtar yalnızca
//! Windows Kimlik Bilgisi Yöneticisi'nde durur, dosyaya yazılmaz.

use crate::lang::english;
use crate::settings::data_file;
use crate::site::json;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;
use windows::Data::Json::JsonObject;
use windows::Foundation::Uri;
use windows::Storage::Streams::UnicodeEncoding;
use windows::Web::Http::Filters::HttpBaseProtocolFilter;
use windows::Web::Http::{HttpClient, HttpMethod, HttpRequestMessage, HttpStringContent};
use windows::Win32::Security::Credentials::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{HSTRING, PWSTR};

const BASE: &str = "https://api.notion.com/v1/";
const VERSION: &str = "2025-09-03";
const CONFIG: &str = "notion.txt";
const SENT: &str = "notion-gonderilen.txt";
const CREDENTIAL: &str = "PCBar/Notion";
/// İnternet yoksa bu aralıkla yeniden denenir.
const RETRY: Duration = Duration::from_secs(60);

/// Sütun adları; tablo hangi dilde kurulduysa öyle kalır.
const TR: [&str; 13] = [
    "Görev", "Ders", "Tarih", "Başlangıç", "Bitiş", "Planlanan dk", "Gerçek dk", "Durum", "Doğru", "Yanlış", "Boş", "Not",
    "Kimlik",
];
const EN: [&str; 13] = [
    "Task", "Subject", "Date", "Start", "End", "Planned min", "Actual min", "Status", "Right", "Wrong", "Blank", "Note",
    "ID",
];

/// Gönderilecek bir ders.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub day: (u16, u16, u16),
    pub start: f64,
    pub end: f64,
    pub planned: u32,
    /// Çalışılan saniye.
    pub worked: u32,
    pub quit: bool,
    pub skipped: bool,
    pub right: Option<u32>,
    pub wrong: Option<u32>,
    pub blank: Option<u32>,
    pub note: String,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Fail {
    /// İnternet yok veya Notion cevap vermiyor.
    Offline,
    Slow(u64),
    Key,
    /// Sayfa bağlantıyla paylaşılmamış.
    Access,
    /// Linkte sayfa kimliği yok.
    Link,
    Refused(String),
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Status {
    pub connected: bool,
    pub busy: bool,
    pub waiting: usize,
    pub fail: Option<Fail>,
    /// Tablonun adresi.
    pub url: String,
}

pub enum Cmd {
    Connect { key: String, link: String },
    Disconnect,
    Sync(Vec<Entry>),
}

pub fn is_key(text: &str) -> bool {
    let t = text.trim();
    (t.starts_with("ntn_") || t.starts_with("secret_")) && t.len() > 20 && !t.contains(char::is_whitespace)
}

pub fn start(publish: impl Fn(Status) + Send + 'static) -> Sender<Cmd> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut link = Link::load(BASE, data_file(CONFIG), data_file(SENT));
        link.key = read_key(CREDENTIAL);
        let mut entries: Vec<Entry> = Vec::new();
        let mut status = link.status();
        publish(status.clone());
        loop {
            let wait = match (&status.fail, status.waiting) {
                (Some(Fail::Offline), 1..) => Some(RETRY),
                (Some(Fail::Slow(s)), 1..) => Some(Duration::from_secs(*s)),
                _ => None,
            };
            let cmd = match wait {
                Some(w) => match rx.recv_timeout(w) {
                    Ok(c) => Some(c),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                },
                None => match rx.recv() {
                    Ok(c) => Some(c),
                    Err(_) => return,
                },
            };
            let mut fail = None;
            match cmd {
                Some(Cmd::Connect { key, link: page }) => {
                    publish(Status { busy: true, ..link.status() });
                    fail = link.connect(key.trim(), &page, now()).err();
                    if fail.is_none() && !write_key(CREDENTIAL, key.trim()) {
                        link.key = None;
                        fail = Some(Fail::Refused("Windows".into()));
                    }
                }
                Some(Cmd::Disconnect) => {
                    delete_key(CREDENTIAL);
                    link.key = None;
                }
                Some(Cmd::Sync(new)) => entries = new,
                None => {}
            }
            if link.key.is_some() && fail.is_none() {
                fail = link.sync(&entries).err();
            }
            status = Status { waiting: link.waiting(&entries).len(), fail, ..link.status() };
            publish(status.clone());
        }
    });
    tx
}

fn now() -> f64 {
    crate::blender::now()
}

/// Notion'daki tabloya bağ ve nelerin gönderildiği.
struct Link {
    base: String,
    key: Option<String>,
    page: String,
    source: String,
    url: String,
    names: &'static [&'static str; 13],
    /// Bağlanma anı; önceki dersler gönderilmez.
    since: f64,
    /// Ders kimliği → Notion sayfası ve gönderilen halin özeti.
    sent: HashMap<String, (String, u64)>,
    config_file: PathBuf,
    sent_file: PathBuf,
}

type Reply<T> = Result<T, Fail>;

impl Link {
    fn load(base: &str, config_file: PathBuf, sent_file: PathBuf) -> Self {
        let text = std::fs::read_to_string(&config_file).unwrap_or_default();
        let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)).unwrap_or("").trim().to_string();
        let mut sent = HashMap::new();
        for l in std::fs::read_to_string(&sent_file).unwrap_or_default().lines() {
            if let [id, page, hash] = l.split('\t').collect::<Vec<_>>()[..] {
                sent.insert(id.to_string(), (page.to_string(), hash.parse().unwrap_or(0)));
            }
        }
        Self {
            base: base.into(),
            key: None,
            page: get("sayfa="),
            source: get("tablo="),
            url: get("adres="),
            names: if get("dil=") == "en" { &EN } else { &TR },
            since: get("baslangic=").parse().unwrap_or(0.0),
            sent,
            config_file,
            sent_file,
        }
    }

    fn save(&self) {
        let lang = if self.names[0] == EN[0] { "en" } else { "tr" };
        let text = format!(
            "sayfa={}\ntablo={}\nadres={}\ndil={lang}\nbaslangic={:.0}\n",
            self.page, self.source, self.url, self.since
        );
        let _ = std::fs::write(&self.config_file, text);
    }

    fn status(&self) -> Status {
        Status { connected: self.key.is_some(), url: self.url.clone(), ..Default::default() }
    }

    fn call(&self, key: &str, method: &str, path: &str, body: &str) -> Reply<JsonObject> {
        let (code, retry, text) = send(&self.base, key, method, path, body).map_err(|_| Fail::Offline)?;
        let reply = JsonObject::Parse(&HSTRING::from(&text));
        match code {
            200..=299 => reply.map_err(|_| Fail::Offline),
            401 => Err(Fail::Key),
            403 | 404 => Err(Fail::Access),
            429 => Err(Fail::Slow(retry.clamp(1, 120))),
            409 | 500.. => Err(Fail::Offline),
            _ => {
                let why = reply.and_then(|r| r.GetNamedString(&"message".into())).map(|m| m.to_string_lossy());
                Err(Fail::Refused(why.unwrap_or_else(|_| code.to_string())))
            }
        }
    }

    /// Anahtarı ve sayfayı dener, tablo yoksa bir kez oluşturur.
    fn connect(&mut self, key: &str, page_link: &str, now: f64) -> Reply<()> {
        if !is_key(key) {
            return Err(Fail::Key);
        }
        let page = page_id(page_link).ok_or(Fail::Link)?;
        self.call(key, "GET", &format!("pages/{page}"), "")?;
        let kept = self.page == page
            && !self.source.is_empty()
            && self.call(key, "GET", &format!("data_sources/{}", self.source), "").is_ok();
        if !kept {
            self.names = if english() { &EN } else { &TR };
            let made = self.call(key, "POST", "databases", &new_table(&page, self.names))?;
            let text = |o: &JsonObject, k: &str| o.GetNamedString(&k.into()).map(|s| s.to_string_lossy());
            let source = made.GetNamedArray(&"data_sources".into()).and_then(|a| a.GetObjectAt(0));
            self.source = source.and_then(|s| text(&s, "id")).map_err(|_| Fail::Offline)?;
            self.url = text(&made, "url").unwrap_or_default();
            self.page = page;
            self.since = now;
            self.sent.clear();
            let _ = std::fs::remove_file(&self.sent_file);
            self.save();
        }
        self.key = Some(key.to_string());
        Ok(())
    }

    /// Henüz gitmemiş veya sonradan değişmiş dersler, eskisi başta.
    fn waiting<'a>(&self, entries: &'a [Entry]) -> Vec<&'a Entry> {
        if self.key.is_none() {
            return Vec::new();
        }
        let new = |e: &&Entry| {
            e.end >= self.since && self.sent.get(&e.id).is_none_or(|s| s.1 != digest(&properties(e, self.names)))
        };
        entries.iter().filter(new).collect()
    }

    fn sync(&mut self, entries: &[Entry]) -> Reply<()> {
        let key = self.key.clone().unwrap_or_default();
        for e in self.waiting(entries).into_iter().cloned().collect::<Vec<_>>() {
            let props = properties(&e, self.names);
            let page = match self.sent.get(&e.id) {
                Some(s) => Some(s.0.clone()),
                // Gönderilmiş ama cevabı bize ulaşmamış olabilir: önce sor.
                None => self.find(&key, &e.id)?,
            };
            let page = match page {
                Some(page) => {
                    let body = format!(r#"{{"properties":{props}}}"#);
                    match self.call(&key, "PATCH", &format!("pages/{page}"), &body) {
                        // Kullanıcı satırı silmişse geri getirilmez.
                        Ok(_) | Err(Fail::Access | Fail::Refused(_)) => page,
                        Err(f) => return Err(f),
                    }
                }
                None => {
                    let parent = format!(r#"{{"type":"data_source_id","data_source_id":"{}"}}"#, self.source);
                    let body = format!(r#"{{"parent":{parent},"properties":{props}}}"#);
                    let made = self.call(&key, "POST", "pages", &body)?;
                    made.GetNamedString(&"id".into()).map_err(|_| Fail::Offline)?.to_string_lossy()
                }
            };
            self.remember(&e.id, page, digest(&props));
        }
        Ok(())
    }

    fn find(&self, key: &str, id: &str) -> Reply<Option<String>> {
        let filter = format!(r#"{{"property":"{}","rich_text":{{"equals":"{}"}}}}"#, self.names[12], json(id));
        let body = format!(r#"{{"filter":{filter},"page_size":1}}"#);
        let reply = self.call(key, "POST", &format!("data_sources/{}/query", self.source), &body)?;
        let first = reply.GetNamedArray(&"results".into()).and_then(|a| a.GetObjectAt(0));
        Ok(first.and_then(|p| p.GetNamedString(&"id".into())).ok().map(|s| s.to_string_lossy()))
    }

    fn remember(&mut self, id: &str, page: String, hash: u64) {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&self.sent_file) {
            let _ = writeln!(f, "{id}\t{page}\t{hash}");
        }
        self.sent.insert(id.to_string(), (page, hash));
    }
}

/// Durum kodu, beklenecek saniye ve gövde.
fn send(base: &str, key: &str, method: &str, path: &str, body: &str) -> windows::core::Result<(i32, u64, String)> {
    let filter = HttpBaseProtocolFilter::new()?;
    // Anahtar başka bir adrese yönlendirilemesin.
    filter.SetAllowAutoRedirect(false)?;
    let client = HttpClient::Create(&filter)?;
    let uri = Uri::CreateUri(&HSTRING::from(format!("{base}{path}")))?;
    let request = HttpRequestMessage::Create(&HttpMethod::Create(&method.into())?, &uri)?;
    let headers = request.Headers()?;
    headers.TryAppendWithoutValidation(&"Authorization".into(), &HSTRING::from(format!("Bearer {key}")))?;
    headers.TryAppendWithoutValidation(&"Notion-Version".into(), &VERSION.into())?;
    if !body.is_empty() {
        let json = &"application/json".into();
        let utf8 = UnicodeEncoding::Utf8;
        request.SetContent(&HttpStringContent::CreateFromStringWithEncodingAndMediaType(&body.into(), utf8, json)?)?;
    }
    let reply = client.SendRequestAsync(&request)?.join()?;
    let retry = reply.Headers()?.Lookup(&"Retry-After".into()).ok().and_then(|v| v.to_string_lossy().parse().ok());
    let text = reply.Content()?.ReadAsStringAsync()?.join()?.to_string_lossy();
    Ok((reply.StatusCode()?.0, retry.unwrap_or(10), text))
}

/// Linkin sonundaki 32 haneli sayfa kimliği.
fn page_id(link: &str) -> Option<String> {
    let path = link.trim().split(['?', '#']).next()?;
    let last = path.trim_end_matches('/').rsplit('/').next()?;
    let hex: String = last.chars().filter(|c| *c != '-').collect();
    let id = hex.get(hex.len().checked_sub(32)?..)?;
    id.chars().all(|c| c.is_ascii_hexdigit()).then(|| id.to_lowercase())
}

fn new_table(page: &str, n: &[&str; 13]) -> String {
    let kinds = [
        "title", "select", "date", "date", "date", "number", "number", "select", "number", "number", "number", "rich_text",
        "rich_text",
    ];
    let props: Vec<String> = n.iter().zip(kinds).map(|(name, kind)| format!(r#""{name}":{{"{kind}":{{}}}}"#)).collect();
    let title = if n[0] == EN[0] { "Focus log" } else { "Odak Kayıtları" };
    format!(
        r#"{{"parent":{{"type":"page_id","page_id":"{page}"}},"title":[{{"type":"text","text":{{"content":"{title}"}}}}],"initial_data_source":{{"properties":{{{}}}}}}}"#,
        props.join(",")
    )
}

fn properties(e: &Entry, n: &[&str; 13]) -> String {
    let text = |s: &str| {
        let short: String = s.chars().take(1500).collect();
        format!(r#"[{{"type":"text","text":{{"content":"{}"}}}}]"#, json(&short))
    };
    let select = |s: &str| if s.is_empty() { "null".into() } else { format!(r#"{{"name":"{}"}}"#, json(s)) };
    let number = |v: Option<u32>| v.map_or("null".into(), |v| v.to_string());
    let date = |s: String| format!(r#"{{"start":"{s}"}}"#);
    let status = match (n[0] == EN[0], e.quit, e.skipped) {
        (false, true, _) => "Erken bırakıldı",
        (false, _, true) => "Atlandı",
        (false, ..) => "Tamamlandı",
        (true, true, _) => "Quit early",
        (true, _, true) => "Skipped",
        (true, ..) => "Finished",
    };
    let (y, m, d) = e.day;
    let values = [
        ("title", text(&e.title)),
        ("select", select(subject(&e.title))),
        ("date", date(format!("{y}-{m:02}-{d:02}"))),
        ("date", date(utc(e.start))),
        ("date", date(utc(e.end))),
        ("number", e.planned.to_string()),
        ("number", format!("{:.1}", e.worked as f64 / 60.0)),
        ("select", select(status)),
        ("number", number(e.right)),
        ("number", number(e.wrong)),
        ("number", number(e.blank)),
        ("rich_text", text(&e.note)),
        ("rich_text", text(&e.id)),
    ];
    let all: Vec<String> =
        n.iter().zip(values).map(|(name, (kind, value))| format!(r#""{name}":{{"{kind}":{value}}}"#)).collect();
    format!("{{{}}}", all.join(","))
}

/// Görev adından ders: "Matematik videosu" → "Matematik".
pub fn subject(title: &str) -> &'static str {
    const KNOWN: [(&str, &str); 16] = [
        ("matematik", "Matematik"),
        ("geometri", "Geometri"),
        ("turkce", "Türkçe"),
        ("paragraf", "Türkçe"),
        ("fizik", "Fizik"),
        ("kimya", "Kimya"),
        ("biyoloji", "Biyoloji"),
        ("tarih", "Tarih"),
        ("cografya", "Coğrafya"),
        ("felsefe", "Felsefe"),
        ("ingilizce", "İngilizce"),
        ("math", "Math"),
        ("physics", "Physics"),
        ("chemistry", "Chemistry"),
        ("biology", "Biology"),
        ("history", "History"),
    ];
    let mut folded = Vec::new();
    crate::logic::fold_into(title.as_bytes(), &mut folded);
    let folded = String::from_utf8_lossy(&folded).into_owned();
    let hit = folded.split(|c: char| !c.is_alphanumeric()).find_map(|w| KNOWN.iter().find(|k| w.starts_with(k.0)));
    hit.map_or("", |k| k.1)
}

/// Notion saati kullanıcının kendi diliminde gösterir.
fn utc(unix: f64) -> String {
    const EPOCH: i64 = 134_774;
    let s = unix as i64;
    let (y, m, d) = crate::usage::date(s.div_euclid(86_400) + EPOCH);
    let r = s.rem_euclid(86_400);
    format!("{y}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", r / 3600, r / 60 % 60, r % 60)
}

fn digest(s: &str) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

fn write_key(target: &str, key: &str) -> bool {
    let mut name: Vec<u16> = target.encode_utf16().chain([0]).collect();
    let mut blob = key.as_bytes().to_vec();
    let c = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(name.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe { CredWriteW(&c, 0).is_ok() }
}

fn read_key(target: &str) -> Option<String> {
    unsafe {
        let mut p = std::ptr::null_mut();
        CredReadW(&HSTRING::from(target), CRED_TYPE_GENERIC, None, &mut p).ok()?;
        let blob = std::slice::from_raw_parts((*p).CredentialBlob, (*p).CredentialBlobSize as usize);
        let key = String::from_utf8(blob.to_vec()).ok();
        CredFree(p.cast());
        key.filter(|k| is_key(k))
    }
}

fn delete_key(target: &str) {
    unsafe {
        let _ = CredDeleteW(&HSTRING::from(target), CRED_TYPE_GENERIC, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    const KEY: &str = "ntn_deneme0123456789abcdef";
    const PAGE: &str = "https://www.notion.so/Odak-40db0123a65a8123a0c7c4b26c30349e?pvs=4";

    /// Belgelere göre davranan küçük bir Notion.
    #[derive(Default)]
    struct Fake {
        log: Vec<String>,
        rows: Vec<(String, String)>,
        /// Sıradaki cevap yerine olacaklar.
        slow: u32,
        lose: u32,
    }

    fn serve() -> (String, Arc<Mutex<Fake>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/v1/", l.local_addr().unwrap());
        let fake = Arc::new(Mutex::new(Fake::default()));
        let state = fake.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let mut r = BufReader::new(s);
                let mut first = String::new();
                let _ = r.read_line(&mut first);
                let (mut len, mut auth, mut version) = (0, false, false);
                loop {
                    let mut h = String::new();
                    if r.read_line(&mut h).unwrap_or(0) <= 2 {
                        break;
                    }
                    let h = h.trim().to_lowercase();
                    len = h.strip_prefix("content-length:").map_or(len, |v| v.trim().parse().unwrap());
                    auth |= h == format!("authorization: bearer {KEY}");
                    version |= h == format!("notion-version: {VERSION}");
                }
                let mut body = vec![0; len];
                let _ = r.read_exact(&mut body);
                let body = String::from_utf8(body).unwrap();
                let mut f = state.lock().unwrap();
                let what = first.rsplit_once(' ').unwrap().0.to_string();
                let id_in = |b: &str| b.rsplit("\"content\":\"").next().unwrap().split('"').next().unwrap().to_string();
                let (code, reply) = if !auth || !version {
                    (401, "{}".to_string())
                } else if f.slow > 0 {
                    f.slow -= 1;
                    (429, "{}".into())
                } else if what.starts_with("GET /v1/pages/40db") || what.starts_with("GET /v1/data_sources/kaynak") {
                    (200, "{}".into())
                } else if what == "POST /v1/databases" {
                    (200, r#"{"url":"https://n/t","data_sources":[{"id":"kaynak","name":"x"}]}"#.into())
                } else if what.ends_with("/query") {
                    let id = body.split("\"equals\":\"").nth(1).unwrap().split('"').next().unwrap();
                    let hit = f.rows.iter().position(|r| r.0 == id);
                    (200, hit.map_or(r#"{"results":[]}"#.into(), |i| format!(r#"{{"results":[{{"id":"satir{i}"}}]}}"#)))
                } else if what == "POST /v1/pages" {
                    f.rows.push((id_in(&body), body.clone()));
                    (200, format!(r#"{{"id":"satir{}"}}"#, f.rows.len() - 1))
                } else if let Some(i) = what.strip_prefix("PATCH /v1/pages/satir") {
                    let i: usize = i.parse().unwrap();
                    f.rows[i].1 = body.clone();
                    (200, "{}".into())
                } else {
                    (404, "{}".into())
                };
                f.log.push(format!("{what} {code}"));
                // Kayıt yazıldı ama cevap yolda kayboldu.
                if what == "POST /v1/pages" && f.lose > 0 {
                    f.lose -= 1;
                    continue;
                }
                let head = format!("HTTP/1.1 {code} X\r\nRetry-After: 7\r\nContent-Type: application/json\r\n");
                let _ = write!(r.get_mut(), "{head}Content-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len());
            }
        });
        (base, fake)
    }

    fn entry(id: &str, end: f64) -> Entry {
        Entry {
            id: id.into(),
            title: "Matematik \"soru\"".into(),
            day: (2026, 12, 23),
            start: end - 600.0,
            end,
            planned: 40,
            worked: 600,
            ..Default::default()
        }
    }

    fn link(name: &str, base: &str) -> Link {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let file = |k: &str| std::env::temp_dir().join(format!("pcbar-notion-{name}-{k}-{}", std::process::id()));
        let _ = (std::fs::remove_file(file("a")), std::fs::remove_file(file("b")));
        Link::load(base, file("a"), file("b"))
    }

    fn clean(l: &Link) {
        let _ = (std::fs::remove_file(&l.config_file), std::fs::remove_file(&l.sent_file));
    }

    #[test]
    fn sends_once_and_updates_later() {
        let (base, fake) = serve();
        let mut l = link("bir", &base);
        assert_eq!(l.connect(KEY, PAGE, 1000.0), Ok(()));
        let mut all = vec![entry("eski", 900.0), entry("a", 1500.0), entry("b", 1600.0)];
        l.sync(&all).unwrap();
        l.sync(&all).unwrap();
        assert_eq!(fake.lock().unwrap().rows.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        // Sonuç sonradan yazılınca aynı satır güncellenir.
        all[1].right = Some(12);
        assert_eq!(l.waiting(&all).len(), 1);
        l.sync(&all).unwrap();
        {
            let f = fake.lock().unwrap();
            assert_eq!(f.rows.len(), 2);
            assert!(f.rows[0].1.contains(r#""Doğru":{"number":12}"#), "{}", f.rows[0].1);
        }
        // Bar yeniden açıldı: gönderilenler hatırlanır, tablo yeniden kurulmaz.
        let mut again = Link::load(&base, l.config_file.clone(), l.sent_file.clone());
        again.connect(KEY, PAGE, 5000.0).unwrap();
        assert!(again.waiting(&all).is_empty());
        let made = fake.lock().unwrap().log.iter().filter(|w| w.starts_with("POST /v1/databases")).count();
        assert_eq!(made, 1);
        clean(&l);
    }

    #[test]
    fn lost_reply_and_limits_never_duplicate() {
        let (base, fake) = serve();
        let mut l = link("iki", &base);
        l.connect(KEY, PAGE, 0.0).unwrap();
        let all = [entry("a", 1500.0)];
        fake.lock().unwrap().lose = 1;
        assert_eq!(l.sync(&all), Err(Fail::Offline));
        assert_eq!(l.waiting(&all).len(), 1);
        fake.lock().unwrap().slow = 1;
        assert_eq!(l.sync(&all), Err(Fail::Slow(7)));
        l.sync(&all).unwrap();
        assert_eq!(fake.lock().unwrap().rows.len(), 1, "{:?}", fake.lock().unwrap().log);
        clean(&l);
    }

    #[test]
    fn clear_reasons_when_it_cannot_connect() {
        let (base, _fake) = serve();
        let mut l = link("uc", &base);
        assert_eq!(l.connect("yanlis", PAGE, 0.0), Err(Fail::Key));
        assert_eq!(l.connect("ntn_baska_bir_anahtar_0000", PAGE, 0.0), Err(Fail::Key));
        assert_eq!(l.connect(KEY, "https://notion.so/ana-sayfa", 0.0), Err(Fail::Link));
        let other = PAGE.replace("40db", "ffff");
        assert_eq!(l.connect(KEY, &other, 0.0), Err(Fail::Access));
        // Dinleyen yok: internet kesik gibi.
        l.base = "http://127.0.0.1:9/v1/".into();
        assert_eq!(l.connect(KEY, PAGE, 0.0), Err(Fail::Offline));
        assert!(l.key.is_none() && !l.config_file.exists());
        clean(&l);
    }

    #[test]
    fn bodies_are_valid_json() {
        let parse = |s: &str| JsonObject::Parse(&HSTRING::from(s)).unwrap();
        parse(&new_table("x", &TR));
        let mut e = entry("a", 1_798_043_439.0);
        e.note = "satır\nbaşı \\ \"tırnak\"".into();
        for n in [&TR, &EN] {
            assert_eq!(parse(&properties(&e, n)).Size().unwrap(), 13);
        }
        assert_eq!(utc(1_798_043_439.0), "2026-12-23T16:30:39Z");
        assert_eq!((subject("Türkçe paragraf"), subject("Yanlışları yaz")), ("Türkçe", ""));
        assert_eq!(page_id("40db0123-a65a-8123-a0c7-c4b26c30349e").unwrap(), "40db0123a65a8123a0c7c4b26c30349e");
        assert_eq!(page_id("https://notion.so/x"), None);
    }

    #[test]
    fn key_lives_in_windows_credentials() {
        let target = format!("PCBar/test-{}", std::process::id());
        assert!(write_key(&target, KEY));
        assert_eq!(read_key(&target).as_deref(), Some(KEY));
        delete_key(&target);
        assert_eq!(read_key(&target), None);
    }
}
