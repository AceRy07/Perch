//! Gelen kutusunu dinler ve doğrulama kodu gelince haber verir. İsteğe bağlıdır;
//! bağlanmadıysa hiçbir ağ bağlantısı kurulmaz.
//!
//! Kutu salt okunur açılır (EXAMINE), okundu işareti değişmez. Mailler bellekte
//! taranır, hiçbir şey diske yazılmaz. Şifre yalnızca Windows'un kasasındadır.

use crate::{code, vault};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use windows::Networking::HostName;
use windows::Networking::Sockets::{SocketProtectionLevel, StreamSocket};
use windows::Storage::Streams::{DataReader, DataWriter, InputStreamOptions};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::HSTRING;

const CREDENTIAL: &str = if cfg!(debug_assertions) { "Perch/Mail-deneme" } else { "Perch/Mail" };
/// Sunucu yarım saat sessiz bağlantıyı keser; kopmuş bağlantı da böyle anlaşılır.
const RENEW: Duration = Duration::from_secs(300);
const ANSWER: Duration = Duration::from_secs(30);
/// Beklemeyi (IDLE) bilmeyen sunucuya bu aralıkla sorulur.
const POLL: Duration = Duration::from_secs(30);
/// Bundan eski mailin kodu artık işe yaramaz.
const FRESH: i64 = 600;
/// Kod mailin başındadır, ekler indirilmez.
const PART: usize = 96 * 1024;

#[derive(Clone, PartialEq, Debug)]
pub enum Fail {
    Offline,
    Password,
    /// Adres tanınmadı.
    Address,
    Vault,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Status {
    /// Bağlanan adres.
    pub address: String,
    pub busy: bool,
    pub fail: Option<Fail>,
}

pub enum News {
    Status(Status),
    Code { from: String, code: String },
}

pub enum Cmd {
    Connect { address: String, password: String },
    Disconnect,
}

enum In {
    Cmd(Cmd),
    /// Hangi bağlantıdan geldiği ve gelen; boşsa bağlantı kapandı.
    Data(u32, Vec<u8>),
}

#[derive(Clone)]
pub struct Mail(Sender<In>);

impl Mail {
    pub fn send(&self, cmd: Cmd) {
        let _ = self.0.send(In::Cmd(cmd));
    }
}

/// Google'ın uygulama şifresi: dört harflik dört grup. Pano geçmişine girmesin.
pub fn is_app_password(text: &str) -> bool {
    let t = text.trim();
    let groups: Vec<&str> = t.split_whitespace().collect();
    let letters = |s: &str| s.bytes().all(|b| b.is_ascii_lowercase());
    groups.len() == 4 && groups.iter().all(|g| g.len() == 4 && letters(g))
}

fn host(address: &str) -> Option<String> {
    let (user, domain) = address.split_once('@')?;
    let good = |c: char| c.is_ascii_alphanumeric() || ".-".contains(c);
    if user.is_empty() || !domain.contains('.') || !domain.chars().all(good) || !address.is_ascii() {
        return None;
    }
    let domain = domain.to_ascii_lowercase();
    Some(match domain.as_str() {
        "gmail.com" | "googlemail.com" => "imap.gmail.com".into(),
        "icloud.com" | "me.com" | "mac.com" => "imap.mail.me.com".into(),
        d if d.starts_with("yahoo.") || d == "ymail.com" => "imap.mail.yahoo.com".into(),
        d if d.starts_with("yandex.") => "imap.yandex.com".into(),
        d => format!("imap.{d}"),
    })
}

#[derive(Clone)]
struct Account {
    address: String,
    password: String,
    host: String,
    port: u16,
    /// Yalnızca testte kapalıdır.
    tls: bool,
}

impl Account {
    fn new(address: &str, password: &str) -> Option<Self> {
        let address = address.trim().to_string();
        let host = host(&address)?;
        // Google şifreyi boşluklu gösterir, boşluklar şifreye dahil değildir.
        let password = if is_app_password(password) { password.split_whitespace().collect() } else { password.trim().into() };
        // Deneme derlemesi bilgisayardaki sahte sunucuya bağlanabilir; yayında bu yol yoktur.
        #[cfg(debug_assertions)]
        if let Some(port) = std::env::var("PERCH_POSTA").ok().and_then(|p| p.parse().ok()) {
            return Some(Self { address, password, host: "127.0.0.1".into(), port, tls: false });
        }
        Some(Self { address, password, host, port: 993, tls: true })
    }
}

/// Mail kapalı: posta kutusuna bağlanılmaz, kayıtlı hesap olduğu gibi kalır.
pub fn off() -> Mail {
    Mail(channel().0)
}

pub fn start(publish: impl Fn(News) + Send + 'static) -> Mail {
    let (tx, rx) = channel();
    let out = Mail(tx.clone());
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let saved = vault::read(CREDENTIAL);
        let account = saved.as_deref().and_then(|s| s.split_once('\n')).and_then(|(a, p)| Account::new(a, p));
        let keep = |a: Option<&Account>| match a {
            Some(a) => vault::write(CREDENTIAL, &format!("{}\n{}", a.address, a.password)),
            None => {
                vault::delete(CREDENTIAL);
                true
            }
        };
        watch(account, tx, rx, &keep, &publish);
    });
    out
}

enum Stop {
    Cmd(Cmd),
    Offline,
    Password,
}

fn watch(
    mut account: Option<Account>,
    tx: Sender<In>,
    rx: Receiver<In>,
    keep: &dyn Fn(Option<&Account>) -> bool,
    publish: &dyn Fn(News),
) {
    let tell = |address: &str, busy: bool, fail: Option<Fail>| {
        publish(News::Status(Status { address: address.to_string(), busy, fail }));
    };
    let mut line = 0u32;
    let mut seen = Seen::default();
    // İlk kez denenen hesap ancak giriş başarılı olunca saklanır.
    let mut trying = false;
    let mut wait = 0u64;
    loop {
        let cmd = match account.clone() {
            None => match rx.recv() {
                Ok(In::Cmd(c)) => c,
                Ok(_) => continue,
                Err(_) => return,
            },
            Some(a) => {
                line += 1;
                let mut refused = false;
                let mut joined = || {
                    refused = trying && !keep(Some(&a));
                    trying = false;
                    wait = 0;
                    if !refused {
                        tell(&a.address, false, None);
                    }
                    !refused
                };
                let stop = Imap::open(&a, line, &tx, &rx).and_then(|mut i| i.watch(&a, &mut seen, &mut joined, publish));
                let Err(stop) = stop else { continue };
                match stop {
                    Stop::Cmd(c) => c,
                    _ if refused => {
                        account = None;
                        tell("", false, Some(Fail::Vault));
                        continue;
                    }
                    Stop::Password => {
                        // Yeniden denenmez, hesap kilitlenmesin.
                        account = None;
                        tell("", false, Some(Fail::Password));
                        continue;
                    }
                    Stop::Offline if trying => {
                        account = None;
                        tell("", false, Some(Fail::Offline));
                        continue;
                    }
                    Stop::Offline => {
                        // Koptuysa hemen, açılmıyorsa gittikçe seyrek denenir.
                        wait = (wait * 2).clamp(5, 300);
                        if wait > 5 {
                            tell(&a.address, false, Some(Fail::Offline));
                        }
                        let until = Instant::now() + Duration::from_secs(wait);
                        match pause(&rx, until) {
                            Some(c) => c,
                            None => continue,
                        }
                    }
                }
            }
        };
        wait = 0;
        seen = Seen::default();
        match cmd {
            Cmd::Connect { address, password } => {
                account = Account::new(&address, &password).filter(|a| !a.password.is_empty());
                trying = account.is_some();
                match &account {
                    Some(_) => tell("", true, None),
                    None if host(address.trim()).is_none() => tell("", false, Some(Fail::Address)),
                    None => tell("", false, Some(Fail::Password)),
                }
            }
            Cmd::Disconnect => {
                account = None;
                keep(None);
                tell("", false, None);
            }
        }
    }
}

/// Süre dolana dek bekler; komut gelirse onu verir.
fn pause(rx: &Receiver<In>, until: Instant) -> Option<Cmd> {
    loop {
        match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(In::Cmd(c)) => return Some(c),
            Ok(In::Data(..)) => {}
            Err(_) => return None,
        }
    }
}

/// Son görülen mail; bağlantı kopup gelince arada gelenler kaçmaz.
#[derive(Default)]
struct Seen {
    box_id: u64,
    next: u64,
}

struct Imap<'a> {
    // Bırakılınca bağlantı kapanır.
    _socket: StreamSocket,
    out: DataWriter,
    rx: &'a Receiver<In>,
    line: u32,
    buf: Vec<u8>,
    tag: u32,
    /// Sunucu yeni mail olduğunu söyledi.
    fresh: bool,
}

type Reply<T> = Result<T, Stop>;

fn lost<E>(_: E) -> Stop {
    Stop::Offline
}

impl Drop for Imap<'_> {
    fn drop(&mut self) {
        let _ = self._socket.Close();
    }
}

impl<'a> Imap<'a> {
    fn open(a: &Account, line: u32, tx: &Sender<In>, rx: &'a Receiver<In>) -> Reply<Self> {
        let level = if a.tls { SocketProtectionLevel::Tls12 } else { SocketProtectionLevel::PlainSocket };
        let make = || {
            let socket = StreamSocket::new()?;
            let name = HostName::CreateHostName(&HSTRING::from(&a.host))?;
            // Sertifikayı ve sunucu adını Windows denetler, uymazsa bağlanmaz.
            socket.ConnectWithProtectionLevelAsync(&name, &HSTRING::from(a.port.to_string()), level)?.join()?;
            let out = DataWriter::CreateDataWriter(&socket.OutputStream()?)?;
            let input = DataReader::CreateDataReader(&socket.InputStream()?)?;
            input.SetInputStreamOptions(InputStreamOptions::Partial)?;
            windows::core::Result::Ok((socket, out, input))
        };
        let (socket, out, input) = make().map_err(lost)?;
        let tx = tx.clone();
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            loop {
                let read = || {
                    let n = input.LoadAsync(32 * 1024)?.join()?;
                    let mut bytes = vec![0u8; n as usize];
                    input.ReadBytes(&mut bytes)?;
                    windows::core::Result::Ok(bytes)
                };
                let bytes = read().unwrap_or_default();
                let end = bytes.is_empty();
                if tx.send(In::Data(line, bytes)).is_err() || end {
                    return;
                }
            }
        });
        let mut me = Self { _socket: socket, out, rx, line, buf: Vec::new(), tag: 0, fresh: false };
        let hello = me.response(ANSWER)?.ok_or(Stop::Offline)?;
        if hello.starts_with(b"* OK") { Ok(me) } else { Err(Stop::Offline) }
    }

    fn write(&self, text: &str) -> Reply<()> {
        let send = || {
            self.out.WriteBytes(text.as_bytes())?;
            self.out.StoreAsync()?.join()
        };
        send().map(drop).map_err(lost)
    }

    /// Bir cevap satırı, içindeki veri bloklarıyla. Süre dolarsa boş döner.
    fn response(&mut self, wait: Duration) -> Reply<Option<Vec<u8>>> {
        let until = Instant::now() + wait;
        loop {
            if let Some(n) = complete(&self.buf) {
                let rest = self.buf.split_off(n);
                return Ok(Some(std::mem::replace(&mut self.buf, rest)));
            }
            if self.buf.len() > 8 * 1024 * 1024 {
                return Err(Stop::Offline);
            }
            match self.rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(In::Cmd(c)) => return Err(Stop::Cmd(c)),
                Ok(In::Data(line, _)) if line != self.line => {}
                Ok(In::Data(_, bytes)) if bytes.is_empty() => return Err(Stop::Offline),
                Ok(In::Data(_, bytes)) => self.buf.extend(bytes),
                Err(RecvTimeoutError::Timeout) => return Ok(None),
                Err(_) => return Err(Stop::Offline),
            }
        }
    }

    fn begin(&mut self, text: &str) -> Reply<String> {
        self.tag += 1;
        let tag = format!("p{} ", self.tag);
        self.write(&format!("{tag}{text}\r\n"))?;
        Ok(tag)
    }

    /// Komutun bitişine kadar gelenler ve sonucu ("OK …").
    fn finish(&mut self, tag: &str) -> Reply<(Vec<Vec<u8>>, String)> {
        let mut out = Vec::new();
        loop {
            let r = self.response(ANSWER)?.ok_or(Stop::Offline)?;
            if let Some(end) = r.strip_prefix(tag.as_bytes()) {
                return Ok((out, String::from_utf8_lossy(end).trim().to_string()));
            }
            self.fresh |= is_new_mail(&r);
            if r.starts_with(b"* BYE") {
                return Err(Stop::Offline);
            }
            out.push(r);
        }
    }

    fn call(&mut self, text: &str) -> Reply<(Vec<Vec<u8>>, String)> {
        let tag = self.begin(text)?;
        self.finish(&tag)
    }

    fn watch(
        &mut self,
        a: &Account,
        seen: &mut Seen,
        joined: &mut dyn FnMut() -> bool,
        publish: &dyn Fn(News),
    ) -> Reply<()> {
        if a.password.chars().any(char::is_control) || !a.password.is_ascii() {
            return Err(Stop::Password);
        }
        let quote = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
        // Şifre reddiyle sunucunun geçici sorunu karışmasın.
        match self.call(&format!("LOGIN {} {}", quote(&a.address), quote(&a.password)))?.1 {
            r if r.starts_with("OK") => {}
            r if ["UNAVAILABLE", "INUSE", "LIMIT", "SERVERBUG"].iter().any(|w| r.contains(w)) => return Err(Stop::Offline),
            _ => return Err(Stop::Password),
        }
        // Salt okunur: hiçbir mail okundu sayılmaz.
        let (lines, end) = self.call("EXAMINE INBOX")?;
        if !end.starts_with("OK") {
            return Err(Stop::Offline);
        }
        let number = |k: &str| lines.iter().find_map(|l| after_number(&String::from_utf8_lossy(l), k));
        let (box_id, next) = (number("UIDVALIDITY ").unwrap_or(0), number("UIDNEXT ").ok_or(Stop::Offline)?);
        if seen.next == 0 || seen.box_id != box_id {
            *seen = Seen { box_id, next };
        }
        if !joined() {
            return Err(Stop::Offline);
        }
        let mut idle = true;
        self.fresh = seen.next < next;
        loop {
            while std::mem::take(&mut self.fresh) {
                self.fetch(seen, publish)?;
            }
            if idle {
                idle = self.idle()?;
            } else {
                if let Some(c) = pause(self.rx, Instant::now() + POLL) {
                    return Err(Stop::Cmd(c));
                }
                self.call("NOOP")?;
            }
        }
    }

    /// Yeni mail gelene dek uyur. Sunucu bunu bilmiyorsa false.
    fn idle(&mut self) -> Reply<bool> {
        let tag = self.begin("IDLE")?;
        let mut ready = false;
        let until = Instant::now() + RENEW;
        while !self.fresh {
            let wait = if ready { until.saturating_duration_since(Instant::now()) } else { ANSWER };
            match self.response(wait)? {
                Some(r) if r.starts_with(b"+") => ready = true,
                Some(r) if r.starts_with(tag.as_bytes()) => return Ok(false),
                Some(r) if r.starts_with(b"* BYE") => return Err(Stop::Offline),
                Some(r) => self.fresh |= is_new_mail(&r),
                None if ready => break,
                None => return Err(Stop::Offline),
            }
        }
        // Onay gelmeden bitirilirse sunucu DONE'ı komut sanar.
        while !ready {
            ready = self.response(ANSWER)?.ok_or(Stop::Offline)?.starts_with(b"+");
        }
        self.write("DONE\r\n")?;
        self.finish(&tag)?;
        Ok(true)
    }

    fn fetch(&mut self, seen: &mut Seen, publish: &dyn Fn(News)) -> Reply<()> {
        let ask = format!("UID FETCH {}:* (UID INTERNALDATE BODY.PEEK[]<0.{PART}>)", seen.next);
        for r in self.call(&ask)?.0 {
            let Some((head, mail)) = literal(&r) else { continue };
            let tail = String::from_utf8_lossy(&r[head.len() + mail.len()..]).into_owned();
            let head = String::from_utf8_lossy(head).into_owned();
            let Some(uid) = after_number(&head, "UID ").or_else(|| after_number(&tail, "UID ")) else { continue };
            // Yeni mail yoksa "*" son maili verir.
            if uid < seen.next {
                continue;
            }
            seen.next = uid + 1;
            let date = [&head, &tail].into_iter().find_map(|t| t.split("INTERNALDATE \"").nth(1)).and_then(seconds);
            if date.is_some_and(|d| crate::blender::now() as i64 - d > FRESH) {
                continue;
            }
            if let Some(f) = code::find(mail) {
                publish(News::Code { from: f.from, code: f.code });
            }
        }
        Ok(())
    }
}

fn is_new_mail(r: &[u8]) -> bool {
    r.starts_with(b"* ") && r.trim_ascii_end().ends_with(b" EXISTS")
}

/// Satır sonunda "{12}" varsa ardından 12 baytlık veri gelir.
fn block(line: &[u8]) -> Option<usize> {
    let l = line.strip_suffix(b"\r\n")?.strip_suffix(b"}")?;
    let at = l.iter().rposition(|b| *b == b'{')?;
    std::str::from_utf8(&l[at + 1..]).ok()?.parse().ok()
}

fn line_end(b: &[u8], from: usize) -> Option<usize> {
    b.get(from..)?.windows(2).position(|w| w == b"\r\n").map(|p| from + p + 2)
}

/// Baştaki cevabın tamamı geldiyse uzunluğu.
fn complete(b: &[u8]) -> Option<usize> {
    let mut at = 0;
    loop {
        let end = line_end(b, at)?;
        match block(&b[at..end]) {
            Some(n) => at = end.checked_add(n).filter(|e| *e <= b.len())?,
            None => return Some(end),
        }
    }
}

/// Cevabın başı ve içindeki veri.
fn literal(r: &[u8]) -> Option<(&[u8], &[u8])> {
    let end = line_end(r, 0)?;
    let n = block(&r[..end])?;
    Some((&r[..end], r.get(end..end.checked_add(n)?)?))
}

fn after_number(s: &str, key: &str) -> Option<u64> {
    let rest = s.split(key).nth(1)?;
    rest[..rest.bytes().take_while(u8::is_ascii_digit).count()].parse().ok()
}

/// "23-Dec-2026 14:05:09 +0300" → 1970'ten beri saniye.
fn seconds(s: &str) -> Option<i64> {
    let mut bits = s.trim_start().split('"').next()?.split_whitespace();
    let (date, clock, zone) = (bits.next()?, bits.next()?, bits.next()?);
    let d: Vec<&str> = date.split('-').collect();
    let c: Vec<i64> = clock.split(':').filter_map(|x| x.parse().ok()).collect();
    let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let month = months.iter().position(|m| Some(m) == d.get(1))? as i64 + 1;
    let (day, year): (i64, i64) = (d[0].parse().ok()?, d.get(2)?.parse().ok()?);
    let z: i64 = zone.parse().ok()?;
    let [h, m, s] = c[..] else { return None };
    // Yıl marttan başlatılınca artık gün sona gelir.
    let y = if month <= 2 { year - 1 } else { year };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * ((month + 9) % 12) + 2) / 5 + day - 1 - 719_468;
    Some(days * 86_400 + h * 3600 + m * 60 + s - (z / 100 * 3600 + z % 100 * 60))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};

    #[test]
    fn small_parts() {
        assert_eq!(host("a@gmail.com").as_deref(), Some("imap.gmail.com"));
        assert_eq!(host("a@okul.edu.tr").as_deref(), Some("imap.okul.edu.tr"));
        assert_eq!((host("a"), host("@x.com"), host("a@b/c.d")), (None, None, None));
        assert!(is_app_password("abcd efgh ijkl mnop") && !is_app_password("bugün hava çok güzel") && !is_app_password("abcd"));
        assert_eq!(Account::new("a@gmail.com", " abcd efgh ijkl mnop ").unwrap().password, "abcdefghijklmnop");
        assert_eq!(seconds("01-Jan-1970 02:00:00 +0200"), Some(0));
        assert_eq!(seconds("23-Dec-2026 14:05:09 +0300"), Some(1_798_023_909));
        assert_eq!(seconds("29-Feb-2028 00:00:00 +0000\""), Some(1_835_395_200));
        let r = b"* 1 FETCH (UID 7 BODY[] {5}\r\na\r\nb)\r\n* x";
        assert_eq!(complete(r), Some(r.len() - 3));
        assert_eq!((complete(&r[..30]), complete(b"* 9 FETCH {99999999999999999999}\r\n")), (None, Some(34)));
        assert_eq!(literal(r).unwrap().1, b"a\r\nb)");
    }

    #[derive(Default)]
    struct Fake {
        log: Vec<String>,
        /// UID ve mail; birinci "eski" posta hep vardır.
        mails: Vec<(u64, String)>,
        idle: bool,
        cut: bool,
    }

    fn stamp(ago: i64) -> String {
        // Saat dilimi sıfır; gün hesabı seconds() ile tersinden bulunur.
        let t = crate::blender::now() as i64 - ago;
        let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
        let day = |t: i64| {
            (2025..2100)
                .flat_map(|y| (0..12).flat_map(move |m| (1..=31).map(move |d| format!("{d:02}-{}-{y}", months[m]))))
                .find(|d| seconds(&format!("{d} 00:00:00 +0000")).is_some_and(|s| s + 86_400 > t))
                .unwrap()
        };
        let s = t.rem_euclid(86_400);
        format!("{} {:02}:{:02}:{:02} +0000", day(t), s / 3600, s / 60 % 60, s % 60)
    }

    fn serve(l: TcpListener, fake: Arc<Mutex<Fake>>) {
        for s in l.incoming().map_while(Result::ok) {
            let fake = fake.clone();
            std::thread::spawn(move || talk(s, &fake));
        }
    }

    fn talk(mut s: TcpStream, fake: &Mutex<Fake>) -> Option<()> {
        let mut r = BufReader::new(s.try_clone().ok()?);
        s.write_all(b"* OK hazir\r\n").ok()?;
        let count = || fake.lock().unwrap().mails.len();
        loop {
            let mut line = String::new();
            if r.read_line(&mut line).ok()? == 0 {
                return None;
            }
            let (tag, cmd) = line.trim().split_once(' ')?;
            fake.lock().unwrap().log.push(cmd.to_string());
            let mut out = String::new();
            let mut end = "OK tamam";
            match cmd.split(' ').next()? {
                "LOGIN" if !cmd.ends_with("\"dogru\\\"sifre\"") => end = "NO [AUTHENTICATIONFAILED] Invalid credentials",
                "EXAMINE" => {
                    let next = fake.lock().unwrap().mails.last().map_or(1, |m| m.0) + 1;
                    out = format!("* {} EXISTS\r\n* OK [UIDVALIDITY 5] x\r\n* OK [UIDNEXT {next}] x\r\n", count());
                }
                "IDLE" if !fake.lock().unwrap().idle => end = "BAD bilmiyorum",
                "IDLE" => {
                    let had = count();
                    s.write_all(b"+ bekliyorum\r\n").ok()?;
                    while count() == had {
                        if std::mem::take(&mut fake.lock().unwrap().cut) {
                            return None;
                        }
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    s.write_all(format!("* {} EXISTS\r\n", count()).as_bytes()).ok()?;
                    let mut done = String::new();
                    r.read_line(&mut done).ok()?;
                    assert_eq!(done, "DONE\r\n");
                }
                "UID" => {
                    let from: u64 = cmd.split([' ', ':']).nth(2)?.parse().ok()?;
                    let f = fake.lock().unwrap();
                    let last = f.mails.last()?.0;
                    for (uid, m) in f.mails.iter().filter(|m| m.0 >= from || m.0 == last) {
                        let ago = if m.contains("eski") { 3600 } else { 5 };
                        out += &format!("* 1 FETCH (UID {uid} INTERNALDATE \"{}\" BODY[]<0> {{{}}}\r\n{m})\r\n", stamp(ago), m.len());
                    }
                }
                _ => {}
            }
            s.write_all(format!("{out}{tag} {end}\r\n").as_bytes()).ok()?;
        }
    }

    fn wait_for(what: &str, ok: impl Fn() -> bool) {
        let until = Instant::now() + Duration::from_secs(20);
        while !ok() {
            assert!(Instant::now() < until, "{what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn hears_codes_and_survives_a_cut() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let mail = |who: &str, text: &str| format!("From: {who} <x@y.com>\r\nSubject: Login\r\n\r\n{text}\r\n");
        let fake = Arc::new(Mutex::new(Fake { idle: true, mails: vec![(10, mail("Once", "login code: 111111"))], ..Default::default() }));
        let f = fake.clone();
        std::thread::spawn(move || serve(l, f));

        let news = Arc::new(Mutex::new((Vec::<Status>::new(), Vec::<String>::new())));
        let (tx, rx) = channel();
        let account = |p: &str| Account { address: "ben@y.com".into(), password: p.into(), host: "127.0.0.1".into(), port, tls: false };
        let run = |a: Account, tx: Sender<In>, rx: Receiver<In>| {
            let n = news.clone();
            std::thread::spawn(move || {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }
                let publish = move |x| match x {
                    News::Status(s) => n.lock().unwrap().0.push(s),
                    News::Code { from, code } => n.lock().unwrap().1.push(format!("{from} {code}")),
                };
                watch(Some(a), tx, rx, &|_| true, &publish);
            })
        };
        run(account("dogru\"sifre"), tx.clone(), rx);
        let codes = || news.lock().unwrap().1.clone();
        wait_for("bekleme", || fake.lock().unwrap().log.iter().any(|c| c == "IDLE"));
        let add = |uid, m| fake.lock().unwrap().mails.push((uid, m));
        add(11, mail("GitHub", "Your login code: 482913"));
        wait_for("ilk kod", || codes() == ["GitHub 482913"]);
        add(12, mail("Haber", "Bugun hava guzel 123456"));
        add(13, mail("eski", "Your login code: 222222"));
        std::thread::sleep(Duration::from_millis(300));
        // Bağlantı kopukken gelen kaçmaz.
        fake.lock().unwrap().cut = true;
        wait_for("kopma", || !fake.lock().unwrap().cut);
        add(14, mail("Steam", "Your login code: R4T2K"));
        wait_for("kopmadan sonra", || codes() == ["GitHub 482913", "Steam R4T2K"]);
        let log = fake.lock().unwrap().log.clone();
        assert!(log.iter().all(|c| ["LOGIN", "EXAMINE", "UID", "IDLE"].contains(&c.split(' ').next().unwrap())), "{log:?}");
        assert!(log.iter().filter(|c| c.starts_with("UID")).all(|c| c.contains("BODY.PEEK[]")), "okundu yapmaz");
        tx.send(In::Cmd(Cmd::Disconnect)).unwrap();
        wait_for("ayrilma", || news.lock().unwrap().0.last() == Some(&Status::default()));

        // Yanlış şifre bir kez denenir.
        let before = fake.lock().unwrap().log.len();
        let (tx, rx) = channel();
        run(account("yanlis"), tx, rx);
        wait_for("ret", || news.lock().unwrap().0.last().is_some_and(|s| s.fail == Some(Fail::Password)));
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(fake.lock().unwrap().log.len(), before + 1);
    }

    /// Gerçek sunucuyla şifreli bağlantı; giriş yapılmaz, hesap gerekmez.
    /// cargo test gercek_sunucu -- --ignored
    #[test]
    #[ignore]
    fn gercek_sunucu_sifreli_konusur() {
        let (tx, rx) = channel();
        let a = Account::new("ornek@gmail.com", "x").unwrap();
        assert!(Imap::open(&a, 1, &tx, &rx).is_ok_and(|mut i| i.call("NOOP").is_ok_and(|r| r.1.starts_with("OK"))));
        // Sertifikası başka ada ait sunucuya bağlanılmaz.
        let wrong = Account { host: "wrong.host.badssl.com".into(), port: 443, ..a };
        assert!(Imap::open(&wrong, 2, &tx, &rx).is_err());
    }
}
