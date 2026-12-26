//! Telefona gönderme: dosyaları aynı ağdaki telefona küçük bir sayfadan verir.
//!
//! Yalnızca kullanıcı sayfayı açtığında çalışır ve 10 dakika boş kalınca kapanır.
//! Adresin içinde tahmin edilemez bir anahtar vardır ve ilk bağlanan cihazdan
//! başkası kabul edilmez. Dosyalar internete çıkmaz.

use crate::lang::t;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath};

const IDLE: Duration = Duration::from_secs(600);
/// Aynı anda en çok bu kadar bağlantı.
const MOST: usize = 12;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Status {
    /// Telefon sayfayı açtı.
    pub met: bool,
    pub sent: usize,
    pub got: usize,
    /// Süren aktarım: dosya adı ve yüzdesi.
    pub now: Option<(String, u8)>,
    pub over: bool,
}

pub enum Event {
    Status(Status),
    /// Telefondan gelen dosya.
    Got(String),
}

type Publish = Arc<dyn Fn(Event) + Send + Sync>;

struct Shared {
    token: String,
    files: Mutex<Vec<String>>,
    /// Sayfayı ilk açan cihaz.
    guest: Mutex<Option<IpAddr>>,
    status: Mutex<Status>,
    active: AtomicUsize,
    touched: Mutex<Instant>,
    stop: AtomicBool,
    inbox: PathBuf,
    publish: Publish,
}

pub struct Server {
    pub url: String,
    shared: Arc<Shared>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

impl Server {
    /// Bilgisayarın ev ağındaki adresinde açılır.
    pub fn start(files: Vec<String>, publish: impl Fn(Event) + Send + Sync + 'static) -> Option<Self> {
        Self::open(lan_address()?, files, inbox(), Arc::new(publish)).ok()
    }

    fn open(ip: Ipv4Addr, files: Vec<String>, inbox: PathBuf, publish: Publish) -> std::io::Result<Self> {
        let listener = TcpListener::bind(SocketAddr::from((ip, 0)))?;
        listener.set_nonblocking(true)?;
        let token = token();
        let url = format!("http://{}/{token}/", listener.local_addr()?);
        let shared = Arc::new(Shared {
            token,
            files: Mutex::new(files),
            guest: Mutex::default(),
            status: Mutex::default(),
            active: AtomicUsize::new(0),
            touched: Mutex::new(Instant::now()),
            stop: AtomicBool::new(false),
            inbox,
            publish,
        });
        let mine = shared.clone();
        std::thread::spawn(move || mine.accept(listener));
        Ok(Self { url, shared })
    }

    pub fn set_files(&self, files: Vec<String>) {
        *self.shared.files.lock().unwrap() = files;
    }
}

struct Request {
    method: String,
    path: String,
    length: u64,
    /// "bytes=a-b"
    range: Option<(u64, Option<u64>)>,
}

impl Shared {
    fn accept(self: Arc<Self>, listener: TcpListener) {
        while !self.stop.load(Ordering::Relaxed) {
            let busy = self.active.load(Ordering::Relaxed) > 0;
            if !busy && self.touched.lock().unwrap().elapsed() > IDLE {
                break;
            }
            match listener.accept() {
                Ok((stream, from)) if self.active.load(Ordering::Relaxed) < MOST => {
                    let me = self.clone();
                    me.active.fetch_add(1, Ordering::Relaxed);
                    std::thread::spawn(move || {
                        let _ = me.serve(stream, from.ip());
                        me.active.fetch_sub(1, Ordering::Relaxed);
                        *me.touched.lock().unwrap() = Instant::now();
                    });
                }
                Ok(_) => {}
                Err(_) => std::thread::sleep(Duration::from_millis(120)),
            }
        }
        // Kullanıcı kapattıysa haber yok: o sırada yeni bir sayfa açılmış olabilir.
        if !self.stop.load(Ordering::Relaxed) {
            self.change(|s| s.over = true);
        }
    }

    fn change(&self, f: impl FnOnce(&mut Status)) {
        let new = {
            let mut s = self.status.lock().unwrap();
            f(&mut s);
            s.clone()
        };
        (self.publish)(Event::Status(new));
    }

    /// İlk doğru adresle gelen cihaz konuk olur, sonrakiler reddedilir.
    fn welcome(&self, from: IpAddr) -> bool {
        let mut guest = self.guest.lock().unwrap();
        *guest.get_or_insert(from) == from
    }

    fn serve(&self, stream: TcpStream, from: IpAddr) -> std::io::Result<()> {
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(Duration::from_secs(30)))?;
        stream.set_write_timeout(Some(Duration::from_secs(60)))?;
        let mut reader = BufReader::with_capacity(64 * 1024, stream);
        let Some(q) = read_request(&mut reader) else { return Ok(()) };
        let inside = q.path.strip_prefix('/').and_then(|p| p.strip_prefix(self.token.as_str()));
        let Some(path) = inside.and_then(|p| p.strip_prefix('/')).filter(|_| self.welcome(from)) else {
            return reply(reader.get_mut(), "404 Not Found", "text/plain", b"");
        };
        if !self.status.lock().unwrap().met {
            self.change(|s| s.met = true);
        }
        match (q.method.as_str(), path) {
            ("GET", "") => {
                let page = page(&self.files.lock().unwrap());
                reply(reader.get_mut(), "200 OK", "text/html; charset=utf-8", page.as_bytes())
            }
            ("GET" | "HEAD", p) if p.starts_with("f/") => {
                let file = p[2..].parse().ok().and_then(|i: usize| self.files.lock().unwrap().get(i).cloned());
                match file {
                    Some(f) => self.send(reader.get_mut(), &f, &q),
                    None => reply(reader.get_mut(), "404 Not Found", "text/plain", b""),
                }
            }
            ("PUT", p) if p.starts_with("u/") => {
                let name = safe_name(&percent_decode(&p[2..]));
                let saved = self.receive(&mut reader, &name, q.length);
                let code = if saved.is_ok() { "200 OK" } else { "500 Internal Server Error" };
                if let Ok(path) = &saved {
                    self.change(|s| s.got += 1);
                    (self.publish)(Event::Got(path.to_string_lossy().into_owned()));
                }
                self.change(|s| s.now = None);
                reply(reader.get_mut(), code, "text/plain", b"")
            }
            _ => reply(reader.get_mut(), "404 Not Found", "text/plain", b""),
        }
    }

    fn send(&self, out: &mut TcpStream, path: &str, q: &Request) -> std::io::Result<()> {
        let Ok(mut file) = File::open(path) else {
            return reply(out, "404 Not Found", "text/plain", b"");
        };
        let size = file.metadata()?.len();
        let (from, to) = match q.range {
            Some((a, b)) if a < size => (a, b.unwrap_or(size - 1).min(size - 1)),
            _ => (0, size.saturating_sub(1)),
        };
        let part = q.range.is_some_and(|r| r.0 < size);
        let length = if size == 0 { 0 } else { to + 1 - from };
        let name = file_name(path);
        let code = if part { "206 Partial Content" } else { "200 OK" };
        let mut head = format!(
            "HTTP/1.1 {code}\r\nContent-Type: application/octet-stream\r\nContent-Length: {length}\r\n\
             Content-Disposition: attachment; filename*=UTF-8''{}\r\nAccept-Ranges: bytes\r\n{COMMON}",
            percent_encode(&name)
        );
        if part {
            head += &format!("Content-Range: bytes {from}-{to}/{size}\r\n");
        }
        out.write_all((head + "\r\n").as_bytes())?;
        if q.method == "HEAD" {
            return Ok(());
        }
        file.seek(SeekFrom::Start(from))?;
        let done = self.copy(&mut file.take(length), out, &name, from, size);
        // Son baytı veren istek dosyayı bitirmiş demektir.
        self.change(|s| {
            s.now = None;
            s.sent += (done.is_ok() && from + length == size) as usize;
        });
        done
    }

    fn receive(&self, from: &mut impl Read, name: &str, length: u64) -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(&self.inbox)?;
        let target = free_path(&self.inbox.join(name));
        let part = target.with_file_name(format!("{}.indiriliyor", file_name(&target.to_string_lossy())));
        let written = File::create(&part)
            .and_then(|mut f| self.copy(&mut from.take(length), &mut f, name, 0, length))
            .and_then(|_| if std::fs::metadata(&part)?.len() == length { Ok(()) } else { Err(cut()) })
            .and_then(|_| std::fs::rename(&part, &target));
        if written.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        written.map(|_| target)
    }

    fn copy(
        &self,
        from: &mut impl Read,
        to: &mut impl Write,
        name: &str,
        start: u64,
        size: u64,
    ) -> std::io::Result<()> {
        let mut buf = vec![0u8; 256 * 1024];
        let (mut done, mut told) = (start, None::<Instant>);
        loop {
            if self.stop.load(Ordering::Relaxed) {
                return Err(cut());
            }
            let n = from.read(&mut buf)?;
            if n == 0 {
                return to.flush();
            }
            to.write_all(&buf[..n])?;
            done += n as u64;
            if told.is_none_or(|t| t.elapsed() > Duration::from_millis(300)) {
                told = Some(Instant::now());
                let percent = (done * 100 / size.max(1)).min(100) as u8;
                self.change(|s| s.now = Some((name.to_string(), percent)));
            }
        }
    }
}

const COMMON: &str = "Connection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\
Referrer-Policy: no-referrer\r\n";

fn cut() -> std::io::Error {
    std::io::ErrorKind::UnexpectedEof.into()
}

fn reply(out: &mut TcpStream, code: &str, kind: &str, body: &[u8]) -> std::io::Result<()> {
    let head = format!("HTTP/1.1 {code}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n{COMMON}\r\n", body.len());
    out.write_all(head.as_bytes())?;
    out.write_all(body)
}

fn read_request(r: &mut impl BufRead) -> Option<Request> {
    // Uzun başlıkla bellek doldurulamasın.
    let mut r = r.take(16 * 1024);
    let mut line = String::new();
    r.read_line(&mut line).ok()?;
    let mut words = line.split_whitespace();
    let (method, path) = (words.next()?.to_string(), words.next()?.to_string());
    let mut q = Request { method, path, length: 0, range: None };
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).ok()? == 0 {
            return None;
        }
        let h = h.trim();
        if h.is_empty() {
            return Some(q);
        }
        let (name, value) = h.split_once(':')?;
        match name.to_ascii_lowercase().as_str() {
            "content-length" => q.length = value.trim().parse().ok()?,
            "range" => {
                let r = value.trim().strip_prefix("bytes=").and_then(|v| v.split_once('-'));
                q.range = r.and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok())));
            }
            _ => {}
        }
    }
}

fn token() -> String {
    const LETTERS: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789ABCDEFGHJKMNPQRSTUVWXYZ";
    let mut bytes = [0u8; 16];
    unsafe {
        let _ = BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG);
    }
    bytes.iter().map(|b| LETTERS[*b as usize % LETTERS.len()] as char).collect()
}

/// Modeme bağlı ağ kartının adresi; sanal kartlar ve VPN sona kalır.
fn lan_address() -> Option<Ipv4Addr> {
    const CABLE: u32 = 6;
    const WIFI: u32 = 71;
    let mut size = 64 * 1024u32;
    let mut buf = vec![0u64; size as usize / 8];
    let mut found: Vec<(bool, u32, Ipv4Addr)> = Vec::new();
    unsafe {
        let first = buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        if GetAdaptersAddresses(AF_INET.0 as u32, GAA_FLAG_INCLUDE_GATEWAYS, None, Some(first), &mut size) != 0 {
            return None;
        }
        let mut at = first;
        while let Some(a) = at.as_ref() {
            at = a.Next;
            let ready = a.OperStatus == IfOperStatusUp && !a.FirstGatewayAddress.is_null();
            let Some(address) = a.FirstUnicastAddress.as_ref().filter(|_| ready) else { continue };
            let socket = address.Address.lpSockaddr.cast::<SOCKADDR_IN>();
            let ip = Ipv4Addr::from((*socket).sin_addr.S_un.S_addr.to_ne_bytes());
            let name = a.Description.to_string().unwrap_or_default().to_lowercase();
            let fake = ["virtual", "vpn", "hyper-v", "tap-", "tunnel", "wintun"].iter().any(|w| name.contains(w));
            found.push((fake || ![CABLE, WIFI].contains(&a.IfType), a.Ipv4Metric, ip));
        }
    }
    found.sort();
    found.first().map(|f| f.2)
}

fn inbox() -> PathBuf {
    downloads().join("Perch")
}

pub fn downloads() -> PathBuf {
    unsafe {
        let Ok(p) = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None) else {
            return crate::settings::data_file("indirilenler");
        };
        let path = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0.cast()));
        path.into()
    }
}

pub fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_string()
}

/// Var olan dosyanın üstüne yazmaz: "resim (2).jpg".
pub fn free_path(path: &Path) -> PathBuf {
    let (stem, ext) = (path.file_stem().unwrap_or_default().to_string_lossy(), path.extension());
    let ext = ext.map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let other = |n: u32| path.with_file_name(format!("{stem} ({n}){ext}"));
    if !path.exists() {
        return path.into();
    }
    (2..).map(other).find(|p| !p.exists()).unwrap_or_else(|| path.into())
}

/// Telefonun verdiği ad klasör değiştiremesin, Windows'un kabul etmediği harfleri taşımasın.
fn safe_name(name: &str) -> String {
    let last = file_name(name);
    let clean: String = last.chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).collect();
    let clean: String = clean.trim().trim_matches('.').chars().take(150).collect();
    let stem = clean.split('.').next().unwrap_or("").to_ascii_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")));
    if clean.is_empty() || device { format!("dosya_{clean}") } else { clean }
}

fn percent_encode(s: &str) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-_.".contains(&b);
    s.bytes().map(|b| if plain(b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        let hex = b.get(i + 1..i + 3).filter(|_| b[i] == b'%').and_then(|h| std::str::from_utf8(h).ok());
        match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(v) => (out.push(v), i += 3).0,
            None => (out.push(b[i]), i += 1).0,
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn size_text(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{} KB", bytes / 1024),
        1_048_576..1_073_741_824 => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
        _ => format!("{:.2} GB", bytes as f64 / 1_073_741_824.0),
    }
}

fn page(files: &[String]) -> String {
    let row = |(i, path): (usize, &String)| {
        let size = std::fs::metadata(path).map_or(0, |m| m.len());
        let name = html(&file_name(path));
        format!(r#"<li><span><b>{name}</b><small>{}</small></span><a href="f/{i}">{}</a></li>"#, size_text(size), t("İndir"))
    };
    let list: String = files.iter().enumerate().map(row).collect();
    let list = if list.is_empty() { format!("<p>{}</p>", t("Gönderilen dosya yok.")) } else { format!("<ul>{list}</ul>") };
    include_str!("../telefon/sayfa.html")
        .replace("{LISTE}", &list)
        .replace("{BASLIK}", t("Bilgisayarından gelenler"))
        .replace("{YUKLE}", t("Bilgisayara dosya gönder"))
        .replace("{GITTI}", t("Gönderildi"))
        .replace("{OLMADI}", t("Olmadı, yeniden dene"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(server: &Server, text: &str, body: &[u8]) -> (String, Vec<u8>) {
        let host = server.url.strip_prefix("http://").unwrap().split('/').next().unwrap();
        let mut s = TcpStream::connect(host).unwrap();
        s.write_all(text.as_bytes()).unwrap();
        s.write_all(body).unwrap();
        let mut all = Vec::new();
        let _ = s.read_to_end(&mut all);
        let cut = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        (String::from_utf8(all[..cut].to_vec()).unwrap(), all[cut + 4..].to_vec())
    }

    #[test]
    fn sends_and_receives_files() {
        let dir = std::env::temp_dir().join(format!("perch-telefon-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let data: Vec<u8> = (0..700_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let file = dir.join("Çizim <1>.bin".replace(['<', '>'], ""));
        std::fs::write(&file, &data).unwrap();
        let got = Arc::new(Mutex::new((Status::default(), Vec::new())));
        let mine = got.clone();
        let publish = move |e| match e {
            Event::Status(s) => mine.lock().unwrap().0 = s,
            Event::Got(p) => mine.lock().unwrap().1.push(p),
        };
        let files = vec![file.to_string_lossy().into_owned()];
        let server = Server::open(Ipv4Addr::LOCALHOST, files, dir.join("gelen"), Arc::new(publish)).unwrap();
        let root = format!("/{}/", server.url.trim_end_matches('/').rsplit('/').next().unwrap());

        // Anahtarsız istek hiçbir şey göstermez.
        assert!(ask(&server, "GET / HTTP/1.1\r\n\r\n", b"").0.starts_with("HTTP/1.1 404"));
        assert!(!got.lock().unwrap().0.met);
        let (_, body) = ask(&server, &format!("GET {root} HTTP/1.1\r\n\r\n"), b"");
        assert!(String::from_utf8(body).unwrap().contains("Çizim 1.bin"));
        let (head, body) = ask(&server, &format!("GET {root}f/0 HTTP/1.1\r\n\r\n"), b"");
        assert!(head.contains("filename*=UTF-8''%C3%87izim%201.bin") && body == data, "{head}");
        let (head, body) = ask(&server, &format!("GET {root}f/0 HTTP/1.1\r\nRange: bytes=699990-\r\n\r\n"), b"");
        assert!(head.starts_with("HTTP/1.1 206") && head.contains("bytes 699990-699999/700000") && body == data[699_990..]);
        assert!(ask(&server, &format!("GET {root}f/9 HTTP/1.1\r\n\r\n"), b"").0.starts_with("HTTP/1.1 404"));

        let put = |name: &str, len: usize| format!("PUT {root}u/{name} HTTP/1.1\r\nContent-Length: {len}\r\n\r\n");
        for _ in 0..2 {
            assert!(ask(&server, &put("..%2F..%5Ckedi.jpg", 5), b"miyav").0.starts_with("HTTP/1.1 200"));
        }
        let names: Vec<_> = got.lock().unwrap().1.iter().map(|p| file_name(p)).collect();
        assert_eq!(names, ["kedi.jpg", "kedi (2).jpg"]);
        assert_eq!(std::fs::read(dir.join("gelen").join("kedi.jpg")).unwrap(), b"miyav");
        std::thread::sleep(Duration::from_millis(100));
        let s = got.lock().unwrap().0.clone();
        assert_eq!((s.met, s.sent, s.got, s.now), (true, 2, 2, None));
        // İkinci bir cihaz kabul edilmez.
        assert!(!server.shared.welcome("192.168.1.99".parse().unwrap()));
        drop(server);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn names_and_addresses() {
        assert_eq!(safe_name("a/b\\c:d?.txt"), "c_d_.txt");
        assert_eq!((safe_name(".."), safe_name("CON.txt")), ("dosya_".into(), "dosya_CON.txt".into()));
        assert_eq!(percent_decode("%C3%87a%2"), "Ça%2");
        assert_ne!(token(), token());
        println!("ağ adresi: {:?}", lan_address());
    }
}
