//! Açık Discord uygulamasıyla konuşur: ses kanalı, mikrofon, kulaklık ve gelen
//! bildirimler. İsteğe bağlıdır; bağlanmadıysa Discord'a hiç dokunulmaz.
//!
//! Konuşma bilgisayarın içindeki bir borudan geçer. İnternete yalnızca izin
//! alırken ve yenilerken çıkılır. Mesajlar bellekte durur, diske yazılmaz.

use crate::lang::t;
use crate::site::json;
use crate::vault;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use windows::Data::Json::{JsonArray, JsonObject, JsonValueType};
use windows::Foundation::Uri;
use windows::Storage::Streams::UnicodeEncoding;
use windows::Web::Http::Filters::HttpBaseProtocolFilter;
use windows::Web::Http::{HttpClient, HttpStringContent};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, FILETIME, GENERIC_READ, GENERIC_WRITE, HANDLE, SYSTEMTIME, WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::core::HSTRING;

const CREDENTIAL: &str = if cfg!(debug_assertions) { "Perch/Discord-deneme" } else { "Perch/Discord" };
const TOKEN: &str = "https://discord.com/api/oauth2/token";
/// Kullanıcının kendi Discord uygulamasına yazdığı adres; açılmaz, yalnızca eşleşir.
pub const REDIRECT: &str = "http://127.0.0.1";
const SCOPES: &str = r#"["rpc","rpc.voice.read","rpc.voice.write","rpc.notifications.read"]"#;
const ANSWER: Duration = Duration::from_secs(15);
const LIST_AGAIN: Duration = Duration::from_secs(30);
/// Oturumda en çok bu kadar profil resmi indirilir (biri 16 KB).
const AVATARS: usize = 500;
/// Discord'daki izin penceresi bu kadar beklenir.
const CONSENT: Duration = Duration::from_secs(180);
/// Discord kapalıyken yoklama aralığı.
const CLOSED: u64 = 10;
/// Bundan büyük bir parça bozuktur.
const LARGEST: usize = 8 * 1024 * 1024;

#[derive(Clone, PartialEq, Debug)]
pub enum Fail {
    /// Discord açık değil.
    Closed,
    Offline,
    /// Uygulama kimliği tanınmadı.
    Id,
    Secret,
    /// Adres (redirect) Discord sayfasına eklenmemiş.
    Redirect,
    /// Kullanıcı izin vermedi veya pencere cevapsız kaldı.
    Denied,
    Vault,
    Refused(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Phase {
    #[default]
    Off,
    Busy,
    /// Discord'da izin penceresi açık.
    Asking,
    /// Bağlı ama Discord şu an kapalı.
    Away,
    On,
    /// İznin süresi doldu, yeniden istenmeli.
    Lapsed,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub mute: bool,
    pub deaf: bool,
    pub speaking: bool,
    /// Bu kişiyi ne kadar duyduğun: 0-200, olağanı 100. Yalnızca sende değişir.
    pub volume: u8,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Voice {
    pub id: String,
    /// Boşsa özel aramadır.
    pub name: String,
    pub guild: String,
    pub people: Vec<Person>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Guild {
    pub id: String,
    pub name: String,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Room {
    pub id: String,
    pub guild_id: String,
    pub name: String,
    pub people: usize,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Status {
    pub phase: Phase,
    pub fail: Option<Fail>,
    pub voice: Option<Voice>,
    /// Çıkılan son kanal: kimliği ve adı.
    pub last: Option<(String, String)>,
    pub mute: bool,
    pub deaf: bool,
    /// Discord bu bilgileri vermeyi reddetti.
    pub no_messages: bool,
    pub no_voice: bool,
    /// Kullanıcının üyesi olduğu sunucular.
    pub guilds: Vec<Guild>,
    /// Seçilen sunucuların ses kanalları.
    pub rooms: Vec<Room>,
    /// Senin kimliğin: kendi sesini kısamazsın.
    pub me: String,
}

impl Status {
    pub fn linked(&self) -> bool {
        matches!(self.phase, Phase::Away | Phase::On | Phase::Lapsed)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Media {
    #[default]
    None,
    Image,
    Gif,
    Video,
    Audio,
    Sticker,
    File,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Message {
    pub channel_id: String,
    pub guild_id: String,
    pub author_id: String,
    pub author: String,
    /// Boşsa özel mesajdır.
    pub channel: String,
    pub guild: String,
    pub media: Media,
    /// Ekteki dosya sayısı.
    pub count: usize,
    pub text: String,
}

impl Message {
    /// "#genel · Oyun Sunucusu"
    pub fn place(&self) -> String {
        match (self.channel.as_str(), self.guild.as_str()) {
            ("", _) => t("özel mesaj").into(),
            // Sunucusuz kanal, adı olan grup sohbetidir.
            (c, "") if self.guild_id.is_empty() => c.into(),
            (c, "") => format!("#{c}"),
            (c, g) => format!("#{c} · {g}"),
        }
    }

    /// "2 görsel · akşam böyleydi"
    pub fn line(&self) -> String {
        let kind = match self.media {
            Media::None => return self.text.clone(),
            Media::Image => t("görsel"),
            Media::Gif => "GIF",
            Media::Video => t("video"),
            Media::Audio => t("ses kaydı"),
            Media::Sticker => t("çıkartma"),
            Media::File => t("dosya"),
        };
        let kind = if self.count > 1 { format!("{} {kind}", self.count) } else { kind.to_string() };
        if self.text.is_empty() { kind } else { format!("{kind} · {}", self.text) }
    }

    /// Discord'u o kanalda açan adres. Kimlikler sayı değilse boş.
    pub fn link(&self) -> Option<String> {
        let guild = if self.guild_id.is_empty() { "@me" } else { &self.guild_id };
        (is_digits(&self.channel_id) && (guild == "@me" || is_digits(guild)))
            .then(|| format!("discord://-/channels/{guild}/{}", self.channel_id))
    }
}

pub enum News {
    Status(Status),
    Message(Message),
    Avatar(String, Arc<crate::cover::Cover>),
}

pub enum Cmd {
    Connect { id: String, secret: String },
    /// Süresi dolan izni yeniden ister.
    Again,
    Disconnect,
    Mic,
    Ears,
    Leave,
    /// Son çıkılan kanala döner.
    Back,
    /// Ses kanalları listelenecek sunucuları günceller.
    Servers(Vec<String>),
    /// Sunucuları ve seçili ses kanallarının doluluğunu yeniler.
    Refresh,
    /// Verilen kimlikteki ses kanalına geçer.
    Join(String),
    /// Sesteki bir kişiyi kısar veya açar.
    PersonVolume(String, u8),
}

enum In {
    Cmd(Cmd),
    /// Hangi bağlantıdan geldiği ve gelen; boşsa bağlantı kapandı.
    Data(u32, Vec<u8>),
}

#[derive(Clone)]
pub struct Discord(Sender<In>);

impl Discord {
    pub fn send(&self, cmd: Cmd) {
        let _ = self.0.send(In::Cmd(cmd));
    }
}

/// Discord'un verdiği gizli anahtar: 32 harf ve rakam.
pub fn is_secret(text: &str) -> bool {
    let t = text.trim();
    let has = |f: fn(&u8) -> bool| t.as_bytes().iter().any(f);
    t.len() == 32
        && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        && has(u8::is_ascii_uppercase)
        && has(u8::is_ascii_lowercase)
}

/// Uygulama kimliği 17-20 rakamdır.
pub fn is_id(text: &str) -> bool {
    let t = text.trim();
    (17..=20).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit())
}

#[derive(Clone, PartialEq, Debug, Default)]
struct Account {
    id: String,
    secret: String,
    access: String,
    refresh: String,
}

impl Account {
    fn parse(text: &str) -> Option<Self> {
        let mut l = text.split('\n').map(str::to_string);
        let mut next = || l.next().unwrap_or_default();
        let a = Self { id: next(), secret: next(), access: next(), refresh: next() };
        (is_id(&a.id) && !a.secret.is_empty()).then_some(a)
    }

    fn text(&self) -> String {
        [self.id.as_str(), &self.secret, &self.access, &self.refresh].join("\n")
    }
}

/// Borunun adı, izin adresi ve kasa; testte sahteleri kullanılır.
struct Ends {
    pipe: String,
    token: String,
    keep: Box<dyn Fn(Option<&Account>) -> bool + Send>,
}

impl Ends {
    fn real() -> Self {
        let keep = |a: Option<&Account>| match a {
            Some(a) => vault::write(CREDENTIAL, &a.text()),
            None => {
                vault::delete(CREDENTIAL);
                true
            }
        };
        let (mut pipe, mut token) = ("discord-ipc-".to_string(), TOKEN.to_string());
        // Deneme derlemesi sahte Discord'a bağlanabilir; yayında bu yol yoktur.
        if cfg!(debug_assertions)
            && let Some((p, t)) = std::env::var("PERCH_DISCORD").ok().as_deref().and_then(|v| v.split_once(';'))
        {
            (pipe, token) = (p.into(), t.into());
        }
        Self { pipe, token, keep: Box::new(keep) }
    }
}

/// Discord kapalı: bağlanılmaz, kasadaki izin olduğu gibi kalır.
pub fn off() -> Discord {
    Discord(channel().0)
}

pub fn start(servers: Vec<String>, publish: impl Fn(News) + Send + 'static) -> Discord {
    let account = vault::read(CREDENTIAL).as_deref().and_then(Account::parse);
    launch(Ends::real(), account, servers, publish)
}

fn launch(
    ends: Ends,
    account: Option<Account>,
    servers: Vec<String>,
    publish: impl Fn(News) + Send + 'static,
) -> Discord {
    let (tx, rx) = channel();
    let out = Discord(tx.clone());
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        watch(&ends, account, servers, tx, rx, &publish);
    });
    out
}

enum Stop {
    Cmd(Cmd),
    /// Boru kapandı.
    Gone,
    Fail(Fail),
    /// İzin geçersiz, kullanıcıya yeniden sorulmalı.
    Lapsed,
}

type Reply<T> = Result<T, Stop>;

fn watch(
    ends: &Ends,
    mut account: Option<Account>,
    mut servers: Vec<String>,
    tx: Sender<In>,
    rx: Receiver<In>,
    publish: &dyn Fn(News),
) {
    let mut line = 0u32;
    // Yeni yazılan bilgiler ancak bağlanınca saklanır.
    let mut trying = false;
    // İzin penceresi yalnızca kullanıcı istediğinde açılır.
    let mut ask = false;
    let mut wait = CLOSED;
    let tell = |phase, fail| publish(News::Status(Status { phase, fail, ..Default::default() }));
    if account.is_some() {
        tell(Phase::Away, None);
    }
    loop {
        let idle = || loop {
            match rx.recv() {
                Ok(In::Cmd(c)) => return Some(c),
                Ok(_) => {}
                Err(_) => return None,
            }
        };
        let cmd = match account.clone() {
            None => idle(),
            Some(a) if a.access.is_empty() && !ask => {
                tell(Phase::Lapsed, None);
                idle()
            }
            Some(mut a) => {
                line += 1;
                let mut on = false;
                let done = Session::open(ends, line, &tx, &rx, &mut servers).and_then(|mut s| {
                    s.login(ends, &mut a, ask, publish)?;
                    if !(ends.keep)(Some(&a)) {
                        return Err(Stop::Fail(Fail::Vault));
                    }
                    on = true;
                    s.run(publish)
                });
                if on {
                    (account, trying, ask, wait) = (Some(a), false, false, CLOSED);
                }
                match done.err() {
                    Some(Stop::Cmd(c)) => Some(c),
                    Some(Stop::Fail(f)) if trying => {
                        account = None;
                        ask = false;
                        tell(Phase::Off, Some(f));
                        continue;
                    }
                    Some(Stop::Gone) | None if trying => {
                        account = None;
                        ask = false;
                        tell(Phase::Off, Some(Fail::Closed));
                        continue;
                    }
                    Some(Stop::Lapsed | Stop::Fail(Fail::Id | Fail::Secret | Fail::Denied | Fail::Redirect)) => {
                        // Kendiliğinden yeniden denenmez, pencere açıp durmasın.
                        ask = false;
                        if let Some(a) = &mut account {
                            (a.access, a.refresh) = Default::default();
                            (ends.keep)(Some(a));
                        }
                        continue;
                    }
                    other => {
                        ask = false;
                        let fail = match other {
                            Some(Stop::Fail(f)) if f != Fail::Closed => Some(f),
                            _ => None,
                        };
                        tell(Phase::Away, fail);
                        let until = Instant::now() + Duration::from_secs(wait);
                        wait = (wait * 2).min(60);
                        pause(&rx, until)
                    }
                }
            }
        };
        match cmd {
            Some(Cmd::Connect { id, secret }) => {
                let (id, secret) = (id.trim().to_string(), secret.trim().to_string());
                let fail = match () {
                    _ if !is_id(&id) => Some(Fail::Id),
                    _ if secret.is_empty() || secret.contains(char::is_whitespace) => Some(Fail::Secret),
                    _ => None,
                };
                account = fail.is_none().then(|| Account { id, secret, ..Default::default() });
                (trying, ask) = (account.is_some(), account.is_some());
                tell(if trying { Phase::Busy } else { Phase::Off }, fail);
            }
            Some(Cmd::Again) => ask = account.is_some(),
            Some(Cmd::Disconnect) => {
                account = None;
                (trying, ask) = (false, false);
                (ends.keep)(None);
                tell(Phase::Off, None);
            }
            Some(Cmd::Servers(list)) => servers = list,
            // Bağlantı yokken düğmeler bir şey yapmaz; süre dolduysa yeniden denenir.
            Some(_) => {}
            None if account.is_none() => return,
            None => {}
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

/// Aynı anda hem okunup hem yazılabilen boru.
struct Pipe {
    file: HANDLE,
    /// Oturum bitince okuyanı uyandırır.
    stop: HANDLE,
}

unsafe impl Send for Pipe {}
unsafe impl Sync for Pipe {}

impl Drop for Pipe {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.file);
            let _ = CloseHandle(self.stop);
        }
    }
}

impl Pipe {
    fn open(name: &str) -> Option<Self> {
        let file = (0..10).find_map(|n| unsafe {
            let path = HSTRING::from(format!(r"\\.\pipe\{name}{n}"));
            let access = GENERIC_READ.0 | GENERIC_WRITE.0;
            // Karşıdaki, bizim adımıza işlem yapamasın.
            let flags = FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION;
            CreateFileW(&path, access, FILE_SHARE_NONE, None, OPEN_EXISTING, flags, None).ok()
        })?;
        match unsafe { CreateEventW(None, true, false, None) } {
            Ok(stop) => Some(Self { file, stop }),
            Err(_) => {
                unsafe { drop(CloseHandle(file)) };
                None
            }
        }
    }

    /// İşi başlatır; biter, süre dolar veya oturum kapanırsa döner.
    fn whole(&self, wait: u32, io: impl FnOnce(*mut OVERLAPPED) -> windows::core::Result<()>) -> Option<usize> {
        unsafe {
            let event = CreateEventW(None, true, false, None).ok()?;
            let mut o = OVERLAPPED { hEvent: event, ..Default::default() };
            let mut n = 0u32;
            let begun = match io(&mut o) {
                Ok(()) => true,
                Err(e) => e.code() == ERROR_IO_PENDING.to_hresult(),
            };
            if begun && WaitForMultipleObjects(&[event, self.stop], false, wait) != WAIT_OBJECT_0 {
                let _ = CancelIoEx(self.file, Some(&o));
            }
            // Bitmeden dönülmez, Windows hâlâ `o` ve belleğe yazıyor olabilir.
            let done = begun && GetOverlappedResult(self.file, &o, &mut n, true).is_ok();
            let _ = CloseHandle(event);
            done.then_some(n as usize)
        }
    }

    fn read(&self, buf: &mut [u8]) -> usize {
        self.whole(INFINITE, |o| unsafe { ReadFile(self.file, Some(buf), None, Some(o)) }).unwrap_or(0)
    }

    fn write(&self, bytes: &[u8]) -> bool {
        self.whole(5000, |o| unsafe { WriteFile(self.file, Some(bytes), None, Some(o)) }) == Some(bytes.len())
    }
}

struct Pending {
    channel_id: String,
    author_id: String,
    author: String,
    media: Media,
    count: usize,
    raw_body: String,
    from_embed: bool,
    embed_author: String,
    embed_title: String,
    mentions: Vec<(String, String)>,
    user_ids: Vec<String>,
    channel_ids: Vec<String>,
}

struct Session<'a> {
    pipe: Arc<Pipe>,
    rx: &'a Receiver<In>,
    line: u32,
    buf: Vec<u8>,
    nonce: u32,
    status: Status,
    /// Ses kanalının sunucusu; adı sonradan gelebilir.
    voice_guild: String,
    /// Seçili sunucu kimlikleri; yeniden bağlanınca da korunur.
    selected_guilds: &'a mut Vec<String>,
    guild_list: Vec<Guild>,
    guilds: HashMap<String, String>,
    /// Sunucu kimliği -> sırayla (ses kanalı kimliği, adı).
    room_order: HashMap<String, Vec<(String, String)>>,
    /// Ses kanalı kimliği -> kişi sayısı.
    room_counts: HashMap<String, usize>,
    channels: HashMap<String, Option<(String, String)>>,
    asking_channels: HashSet<String>,
    users: HashMap<String, Option<String>>,
    asking_users: HashSet<String>,
    avatars_asked: HashSet<String>,
    listed: Option<Instant>,
    /// Kanal veya kişi adı sorulan mesajlar.
    waiting: Vec<Pending>,
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        // Okuyan iş parçacığı uyanıp borunun ucunu bıraksın.
        unsafe {
            let _ = SetEvent(self.pipe.stop);
        }
    }
}

const HELLO: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;

impl<'a> Session<'a> {
    fn open(
        ends: &Ends,
        line: u32,
        tx: &Sender<In>,
        rx: &'a Receiver<In>,
        selected_guilds: &'a mut Vec<String>,
    ) -> Reply<Self> {
        let pipe = Arc::new(Pipe::open(&ends.pipe).ok_or(Stop::Fail(Fail::Closed))?);
        let (reader, tx) = (pipe.clone(), tx.clone());
        std::thread::spawn(move || {
            let mut bytes = vec![0u8; 16 * 1024];
            loop {
                let n = reader.read(&mut bytes);
                if tx.send(In::Data(line, bytes[..n].to_vec())).is_err() || n == 0 {
                    return;
                }
            }
        });
        Ok(Self {
            pipe,
            rx,
            line,
            buf: Vec::new(),
            nonce: 0,
            status: Status { phase: Phase::On, ..Default::default() },
            voice_guild: String::new(),
            selected_guilds,
            guild_list: Vec::new(),
            guilds: HashMap::new(),
            room_order: HashMap::new(),
            room_counts: HashMap::new(),
            channels: HashMap::new(),
            asking_channels: HashSet::new(),
            users: HashMap::new(),
            asking_users: HashSet::new(),
            avatars_asked: HashSet::new(),
            listed: None,
            waiting: Vec::new(),
        })
    }

    fn write(&self, op: u32, body: &str) -> Reply<()> {
        let mut out = Vec::with_capacity(body.len() + 8);
        out.extend(op.to_le_bytes());
        out.extend((body.len() as u32).to_le_bytes());
        out.extend(body.as_bytes());
        if self.pipe.write(&out) { Ok(()) } else { Err(Stop::Gone) }
    }

    /// `args` hazır JSON'dur. Cevabı tanımak için kullanılan numarayı döner.
    fn ask(&mut self, cmd: &str, args: &str, evt: &str) -> Reply<String> {
        self.nonce += 1;
        let nonce = format!("{}:{evt}", self.nonce);
        let evt = if evt.is_empty() { String::new() } else { format!(r#","evt":"{evt}""#) };
        self.write(FRAME, &format!(r#"{{"cmd":"{cmd}","args":{args}{evt},"nonce":"{nonce}"}}"#))?;
        Ok(nonce)
    }

    /// `evt` eklemeden yalnızca etiketli nonce ile istek gönderir.
    fn ask_tag(&mut self, cmd: &str, args: &str, tag: &str) -> Reply<String> {
        self.nonce += 1;
        let nonce = format!("{}:{tag}", self.nonce);
        self.write(FRAME, &format!(r#"{{"cmd":"{cmd}","args":{args},"nonce":"{nonce}"}}"#))?;
        Ok(nonce)
    }

    /// Sıradaki komut veya Discord'dan gelen parça. Süre dolarsa boş döner.
    fn next(&mut self, until: Option<Instant>) -> Reply<Option<Turn>> {
        loop {
            if let Some((op, body)) = frame(&mut self.buf).map_err(|_| Stop::Gone)? {
                match op {
                    PING => self.write(PONG, &body)?,
                    CLOSE => {
                        let (code, why) = JsonObject::Parse(&HSTRING::from(&body))
                            .map(|o| (o.GetNamedNumber(&"code".into()).unwrap_or(0.0), text(&o, "message")))
                            .unwrap_or_default();
                        return Err(match code as i32 {
                            4000 => Stop::Fail(Fail::Id),
                            _ if why.is_empty() => Stop::Gone,
                            _ => Stop::Fail(Fail::Refused(why)),
                        });
                    }
                    _ => {
                        if let Ok(o) = JsonObject::Parse(&HSTRING::from(&body)) {
                            return Ok(Some(Turn::Frame(o)));
                        }
                    }
                }
                continue;
            }
            let got = match until {
                Some(u) => self.rx.recv_timeout(u.saturating_duration_since(Instant::now())),
                None => self.rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match got {
                Ok(In::Cmd(c)) => return Ok(Some(Turn::Cmd(c))),
                Ok(In::Data(line, _)) if line != self.line => {}
                Ok(In::Data(_, bytes)) if bytes.is_empty() => return Err(Stop::Gone),
                Ok(In::Data(_, bytes)) => self.buf.extend(bytes),
                Err(RecvTimeoutError::Timeout) => return Ok(None),
                Err(RecvTimeoutError::Disconnected) => return Err(Stop::Gone),
            }
        }
    }

    /// Sorar ve cevabını bekler. İç hata Discord'un ret gerekçesidir.
    fn call(&mut self, cmd: &str, args: &str, wait: Duration) -> Reply<Result<JsonObject, String>> {
        let nonce = self.ask(cmd, args, "")?;
        let until = Instant::now() + wait;
        loop {
            match self.next(Some(until))? {
                Some(Turn::Frame(f)) if text(&f, "nonce") == nonce => {
                    let data = object(&f, "data").unwrap_or_else(empty);
                    return Ok(if text(&f, "evt") == "ERROR" { Err(text(&data, "message")) } else { Ok(data) });
                }
                Some(Turn::Cmd(c @ (Cmd::Connect { .. } | Cmd::Disconnect))) => return Err(Stop::Cmd(c)),
                Some(_) => {}
                None => return Err(Stop::Gone),
            }
        }
    }

    fn login(&mut self, ends: &Ends, a: &mut Account, ask: bool, publish: &dyn Fn(News)) -> Reply<()> {
        self.write(HELLO, &format!(r#"{{"v":1,"client_id":"{}"}}"#, json(&a.id)))?;
        let until = Instant::now() + ANSWER;
        loop {
            match self.next(Some(until))? {
                Some(Turn::Frame(f)) if text(&f, "evt") == "READY" => break,
                Some(Turn::Cmd(c @ (Cmd::Connect { .. } | Cmd::Disconnect))) => return Err(Stop::Cmd(c)),
                Some(_) => {}
                None => return Err(Stop::Gone),
            }
        }
        let enter = |s: &mut Self, a: &Account| {
            s.call("AUTHENTICATE", &format!(r#"{{"access_token":"{}"}}"#, json(&a.access)), ANSWER)
        };
        if !a.access.is_empty() {
            if let Ok(data) = enter(self, a)? {
                self.status.me = my_id(&data);
                return Ok(());
            }
            let form = [("grant_type", "refresh_token"), ("refresh_token", &a.refresh.clone())];
            match token(&ends.token, a, &form) {
                Ok(()) => {}
                Err(Fail::Offline) => return Err(Stop::Fail(Fail::Offline)),
                Err(_) => return Err(Stop::Lapsed),
            }
            // Eski anahtar artık geçersizdir, yenisi hemen saklanmalı.
            (ends.keep)(Some(a));
            let data = enter(self, a)?.map_err(|_| Stop::Lapsed)?;
            self.status.me = my_id(&data);
            return Ok(());
        }
        if !ask {
            return Err(Stop::Lapsed);
        }
        publish(News::Status(Status { phase: Phase::Asking, ..Default::default() }));
        let args = format!(r#"{{"client_id":"{}","scopes":{SCOPES}}}"#, json(&a.id));
        let code = match self.call("AUTHORIZE", &args, CONSENT) {
            Ok(Ok(data)) => text(&data, "code"),
            Ok(Err(why)) => return Err(Stop::Fail(refusal(&why))),
            Err(Stop::Gone) => return Err(Stop::Fail(Fail::Denied)),
            Err(s) => return Err(s),
        };
        let form = [("grant_type", "authorization_code"), ("code", code.as_str()), ("redirect_uri", REDIRECT)];
        token(&ends.token, a, &form).map_err(Stop::Fail)?;
        let data = enter(self, a)?.map_err(|why| Stop::Fail(Fail::Refused(why)))?;
        self.status.me = my_id(&data);
        Ok(())
    }

    fn run(&mut self, publish: &dyn Fn(News)) -> Reply<()> {
        self.ask("GET_GUILDS", "{}", "")?;
        self.ask("GET_VOICE_SETTINGS", "{}", "")?;
        for evt in ["VOICE_SETTINGS_UPDATE", "VOICE_CHANNEL_SELECT", "NOTIFICATION_CREATE"] {
            self.ask("SUBSCRIBE", "{}", evt)?;
        }
        self.ask("GET_SELECTED_VOICE_CHANNEL", "{}", "")?;
        let mut told = None;
        loop {
            if told.as_ref() != Some(&self.status) {
                publish(News::Status(self.status.clone()));
                told = Some(self.status.clone());
            }
            match self.next(None)? {
                Some(Turn::Cmd(c)) => self.command(c)?,
                Some(Turn::Frame(f)) => self.handle(&f, publish)?,
                None => {}
            }
        }
    }

    fn command(&mut self, cmd: Cmd) -> Reply<()> {
        let s = &self.status;
        // Kulaklık kapalıyken mikrofonu açmak ikisini de açar, Discord'daki gibi.
        let (mute, deaf) = (s.mute || s.deaf, s.deaf);
        match cmd {
            Cmd::Mic if mute => self.ask("SET_VOICE_SETTINGS", r#"{"mute":false,"deaf":false}"#, ""),
            Cmd::Mic => self.ask("SET_VOICE_SETTINGS", r#"{"mute":true}"#, ""),
            Cmd::Ears => self.ask("SET_VOICE_SETTINGS", &format!(r#"{{"deaf":{}}}"#, !deaf), ""),
            Cmd::Leave => self.ask("SELECT_VOICE_CHANNEL", r#"{"channel_id":null}"#, ""),
            Cmd::Back => match s.last.clone().filter(|_| s.voice.is_none()) {
                Some((id, _)) => self.ask(
                    "SELECT_VOICE_CHANNEL",
                    &format!(r#"{{"channel_id":"{}","force":true}}"#, json(&id)),
                    "",
                ),
                None => return Ok(()),
            },
            Cmd::Servers(list) => {
                *self.selected_guilds = list;
                self.sync_rooms();
                return self.refresh_selected();
            }
            // Sayfa her açıldığında yüzlerce istek gitmesin, Discord hız sınırı koyar.
            Cmd::Refresh if self.listed.is_some_and(|at| at.elapsed() < LIST_AGAIN) => return Ok(()),
            Cmd::Refresh => {
                self.listed = Some(Instant::now());
                self.ask("GET_GUILDS", "{}", "")
            }
            Cmd::PersonVolume(id, volume) => {
                if is_digits(&id) {
                    let args = format!(r#"{{"user_id":"{id}","volume":{}}}"#, volume.min(200));
                    self.ask("SET_USER_VOICE_SETTINGS", &args, "")?;
                }
                return Ok(());
            }
            Cmd::Join(id) => {
                if is_digits(&id) && self.status.voice.as_ref().is_none_or(|v| v.id != id) {
                    self.ask("SELECT_VOICE_CHANNEL", &format!(r#"{{"channel_id":"{id}","force":true}}"#), "")?;
                }
                return Ok(());
            }
            Cmd::Again => return Ok(()),
            c @ (Cmd::Connect { .. } | Cmd::Disconnect) => return Err(Stop::Cmd(c)),
        }
        .map(drop)
    }

    fn remember_user(&mut self, id: &str, name: &str, prefer: bool) {
        if is_digits(id)
            && !name.is_empty()
            && (prefer || !matches!(self.users.get(id), Some(Some(_))))
        {
            self.users.insert(id.to_string(), Some(name.to_string()));
        }
    }

    fn want_avatar(&mut self, id: &str) -> Reply<()> {
        if is_digits(id) && self.avatars_asked.len() < AVATARS && self.avatars_asked.insert(id.to_string()) {
            let args = format!(r#"{{"type":"user","id":"{id}","format":"png","size":64}}"#);
            self.ask_tag("GET_IMAGE", &args, &format!("img:{id}"))?;
        }
        Ok(())
    }

    fn want_channel(&mut self, id: &str) -> Reply<()> {
        if is_digits(id) && !self.channels.contains_key(id) && self.asking_channels.insert(id.to_string()) {
            let args = format!(r#"{{"channel_id":"{id}"}}"#);
            self.ask_tag("GET_CHANNEL", &args, &format!("ch:{id}"))?;
        }
        Ok(())
    }

    fn want_user(&mut self, id: &str) -> Reply<()> {
        if is_digits(id) && !self.users.contains_key(id) && self.asking_users.insert(id.to_string()) {
            let args = format!(r#"{{"id":"{id}"}}"#);
            self.ask_tag("GET_USER", &args, &format!("usr:{id}"))?;
        }
        Ok(())
    }

    fn refresh_selected(&mut self) -> Reply<()> {
        for gid in self.selected_guilds.clone() {
            if is_digits(&gid) {
                let args = format!(r#"{{"guild_id":"{gid}"}}"#);
                self.ask_tag("GET_CHANNELS", &args, &format!("chs:{gid}"))?;
            }
        }
        Ok(())
    }

    fn has_room(&self, cid: &str) -> bool {
        self.room_order.values().any(|list| list.iter().any(|(id, _)| id == cid))
    }

    fn sync_rooms(&mut self) {
        let order: Vec<String> = if self.guild_list.is_empty() {
            self.selected_guilds.clone()
        } else {
            self.guild_list
                .iter()
                .filter(|g| self.selected_guilds.iter().any(|s| s == &g.id))
                .map(|g| g.id.clone())
                .collect()
        };
        let mut rooms = Vec::new();
        for gid in order {
            if let Some(list) = self.room_order.get(&gid) {
                for (cid, cname) in list {
                    rooms.push(Room {
                        id: cid.clone(),
                        guild_id: gid.clone(),
                        name: cname.clone(),
                        people: self.room_counts.get(cid).copied().unwrap_or(0),
                    });
                }
            }
        }
        self.status.rooms = rooms;
    }

    /// Ses kanalındaki kişilerin haberlerini açar veya kapatır.
    fn listen(&mut self, cmd: &str, channel: &str) -> Reply<()> {
        let args = format!(r#"{{"channel_id":"{}"}}"#, json(channel));
        for evt in ["VOICE_STATE_CREATE", "VOICE_STATE_UPDATE", "VOICE_STATE_DELETE", "SPEAKING_START", "SPEAKING_STOP"] {
            self.ask(cmd, &args, evt)?;
        }
        Ok(())
    }

    fn enter_channel(&mut self, new: Option<&JsonObject>) -> Reply<()> {
        let old = self.status.voice.take();
        let id = new.map(|c| text(c, "id")).unwrap_or_default();
        if let Some(v) = &old
            && v.id != id
        {
            self.status.last = Some((v.id.clone(), v.name.clone()));
            self.listen("UNSUBSCRIBE", &v.id)?;
            if is_digits(&v.id) {
                self.ask_tag("GET_CHANNEL", &format!(r#"{{"channel_id":"{}"}}"#, v.id), &format!("ch:{}", v.id))?;
            }
        }
        let Some(c) = new.filter(|_| !id.is_empty()) else { return Ok(()) };
        self.voice_guild = text(c, "guild_id");
        let mut people: Vec<Person> = list(c, "voice_states").iter().filter_map(person).collect();
        let fresh = old.as_ref().is_none_or(|v| v.id != id);
        if let Some(v) = old.filter(|_| !fresh) {
            for p in &mut people {
                p.speaking = v.people.iter().any(|o| o.id == p.id && o.speaking);
            }
        }
        for p in &people {
            self.remember_user(&p.id, &p.name, true);
            self.want_avatar(&p.id)?;
        }
        self.room_counts.insert(id.clone(), people.len());
        self.status.voice = Some(Voice { id: id.clone(), name: text(c, "name"), guild: self.guild(), people });
        self.sync_rooms();
        if fresh { self.listen("SUBSCRIBE", &id) } else { Ok(()) }
    }

    fn guild(&self) -> String {
        self.guilds.get(&self.voice_guild).cloned().unwrap_or_default()
    }

    fn handle(&mut self, f: &JsonObject, publish: &dyn Fn(News)) -> Reply<()> {
        let (cmd, evt, nonce) = (text(f, "cmd"), text(f, "evt"), text(f, "nonce"));
        let tag = nonce.split_once(':').map_or("", |n| n.1);
        let data = object(f, "data");
        if evt == "ERROR" {
            if let Some(cid) = tag.strip_prefix("ch:") {
                self.asking_channels.remove(cid);
                self.channels.entry(cid.to_string()).or_insert(None);
                self.flush_waiting(publish)?;
            } else if let Some(uid) = tag.strip_prefix("usr:") {
                self.asking_users.remove(uid);
                self.users.entry(uid.to_string()).or_insert(None);
                self.flush_waiting(publish)?;
            } else {
                match tag {
                    "NOTIFICATION_CREATE" => self.status.no_messages = true,
                    "VOICE_CHANNEL_SELECT" => self.status.no_voice = true,
                    // Kanal adı alınamadı; bekleyen mesajlar eldeki bilgiyle gönderilir.
                    _ if cmd == "GET_CHANNEL" => {
                        let all = std::mem::take(&mut self.waiting);
                        for p in all {
                            self.emit_pending(p, publish)?;
                        }
                    }
                    _ => {}
                }
            }
            return Ok(());
        }
        let topic = if cmd == "DISPATCH" { evt.as_str() } else { cmd.as_str() };
        match (topic, data) {
            ("GET_SELECTED_VOICE_CHANNEL", data) => self.enter_channel(data.as_ref())?,
            ("VOICE_CHANNEL_SELECT", d) => {
                // Hızlı kanal değişiminde geç gelen cevap eskisini geri getirmesin diye hep sorulur.
                if d.is_none_or(|d| text(&d, "channel_id").is_empty()) {
                    self.enter_channel(None)?;
                } else {
                    self.ask("GET_SELECTED_VOICE_CHANNEL", "{}", "")?;
                }
            }
            ("VOICE_SETTINGS_UPDATE" | "GET_VOICE_SETTINGS" | "SET_VOICE_SETTINGS", Some(d)) => {
                let flag = |k: &str, old| d.GetNamedBoolean(&k.into()).unwrap_or(old);
                (self.status.mute, self.status.deaf) = (flag("mute", self.status.mute), flag("deaf", self.status.deaf));
            }
            ("VOICE_STATE_CREATE" | "VOICE_STATE_UPDATE", Some(d)) => {
                if let Some(mut p) = person(&d) {
                    let (pid, pname) = (p.id.clone(), p.name.clone());
                    self.remember_user(&pid, &pname, true);
                    self.want_avatar(&pid)?;
                    if let Some(v) = &mut self.status.voice {
                        match v.people.iter_mut().find(|o| o.id == p.id) {
                            Some(o) => {
                                p.speaking = o.speaking;
                                *o = p;
                            }
                            None => v.people.push(p),
                        }
                        let (vid, count) = (v.id.clone(), v.people.len());
                        self.room_counts.insert(vid, count);
                        self.sync_rooms();
                    }
                }
            }
            ("VOICE_STATE_DELETE", Some(d)) => {
                if let Some(p) = person(&d)
                    && let Some(v) = &mut self.status.voice
                {
                    v.people.retain(|o| o.id != p.id);
                    let (vid, count) = (v.id.clone(), v.people.len());
                    self.room_counts.insert(vid, count);
                    self.sync_rooms();
                }
            }
            ("SPEAKING_START" | "SPEAKING_STOP", Some(d)) => {
                let id = text(&d, "user_id");
                let people = self.status.voice.iter_mut().flat_map(|v| &mut v.people);
                people.filter(|p| p.id == id).for_each(|p| p.speaking = topic == "SPEAKING_START");
            }
            ("GET_GUILDS", Some(d)) => {
                self.guild_list = list(&d, "guilds")
                    .iter()
                    .map(|g| Guild { id: text(g, "id"), name: text(g, "name") })
                    .filter(|g| !g.id.is_empty())
                    .collect();
                self.guilds = self.guild_list.iter().map(|g| (g.id.clone(), g.name.clone())).collect();
                self.status.guilds = self.guild_list.clone();
                let guild = self.guild();
                if let Some(v) = &mut self.status.voice {
                    v.guild = guild;
                }
                self.sync_rooms();
                self.refresh_selected()?;
            }
            ("GET_CHANNELS", Some(d)) => {
                let Some(gid) = tag.strip_prefix("chs:") else { return Ok(()) };
                let mut voices: Vec<(i32, usize, String, String)> = Vec::new();
                for (idx, c) in list(&d, "channels").into_iter().enumerate() {
                    let (cid, cname) = (text(&c, "id"), text(&c, "name"));
                    if cid.is_empty() {
                        continue;
                    }
                    self.asking_channels.remove(&cid);
                    self.channels.insert(cid.clone(), Some((cname.clone(), gid.to_string())));
                    let kind = c.GetNamedNumber(&"type".into()).ok().map(|n| n as i32);
                    if matches!(kind, Some(2 | 13)) {
                        let pos = c.GetNamedNumber(&"position".into()).map(|n| n as i32).unwrap_or(idx as i32);
                        voices.push((pos, idx, cid, cname));
                    }
                }
                voices.sort_by_key(|v| (v.0, v.1));
                let voice_list: Vec<(String, String)> =
                    voices.into_iter().map(|(_, _, cid, cname)| (cid, cname)).collect();
                self.room_order.insert(gid.to_string(), voice_list.clone());
                self.sync_rooms();
                for (cid, _) in voice_list {
                    if is_digits(&cid) {
                        self.ask_tag("GET_CHANNEL", &format!(r#"{{"channel_id":"{cid}"}}"#), &format!("ch:{cid}"))?;
                    }
                }
                self.flush_waiting(publish)?;
            }
            ("GET_CHANNEL", Some(d)) => {
                let id = text(&d, "id");
                let id = if id.is_empty() { tag.strip_prefix("ch:").unwrap_or("").to_string() } else { id };
                if !id.is_empty() {
                    self.asking_channels.remove(&id);
                    let name = text(&d, "name");
                    let guild_id = text(&d, "guild_id");
                    let prev_gid = self
                        .channels
                        .get(&id)
                        .and_then(|v| v.as_ref())
                        .map(|c| c.1.clone())
                        .unwrap_or_default();
                    let gid = if guild_id.is_empty() { prev_gid } else { guild_id };
                    self.channels.insert(id.clone(), Some((name, gid)));
                    let states = list(&d, "voice_states");
                    for st in &states {
                        if let Some(p) = person(st) {
                            self.remember_user(&p.id, &p.name, true);
                        }
                    }
                    let kind = d.GetNamedNumber(&"type".into()).ok().map(|n| n as i32);
                    if matches!(kind, Some(2 | 13)) || self.room_counts.contains_key(&id) || self.has_room(&id) {
                        self.room_counts.insert(id, states.len());
                        self.sync_rooms();
                    }
                    self.flush_waiting(publish)?;
                }
            }
            ("GET_USER", Some(d)) => {
                let id = text(&d, "id");
                let id = if id.is_empty() { tag.strip_prefix("usr:").unwrap_or("").to_string() } else { id };
                if !id.is_empty() {
                    self.asking_users.remove(&id);
                    let name = name_of(&d);
                    if name.is_empty() {
                        self.users.entry(id).or_insert(None);
                    } else {
                        self.remember_user(&id, &name, false);
                    }
                    self.flush_waiting(publish)?;
                }
            }
            ("GET_IMAGE", Some(d)) => {
                if let Some(uid) = tag.strip_prefix("img:") {
                    let url = text(&d, "data_url");
                    let url = if url.is_empty() { text(&d, "data") } else { url };
                    let b64 = url.split_once(";base64,").map(|x| x.1).filter(|b| b.len() < 1 << 20);
                    if let Some(bytes) = b64.and_then(decode_base64)
                        && let Some(cover) = crate::cover::from_bytes(&bytes, crate::cover::AVATAR_SIDE)
                    {
                        publish(News::Avatar(uid.to_string(), Arc::new(cover)));
                    }
                }
            }
            ("NOTIFICATION_CREATE", Some(d)) => {
                if let Some(p) = parse_pending(&d) {
                    self.enqueue_pending(p, publish)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn enqueue_pending(&mut self, p: Pending, publish: &dyn Fn(News)) -> Reply<()> {
        if !p.author.is_empty() {
            self.remember_user(&p.author_id, &p.author, false);
        }
        for (uid, uname) in &p.mentions {
            self.remember_user(uid, uname, false);
        }
        self.want_avatar(&p.author_id)?;
        let channel_id = p.channel_id.clone();
        let extra_channels = p.channel_ids.clone();
        let missing_users: Vec<String> = p
            .user_ids
            .iter()
            .filter(|uid| !p.mentions.iter().any(|m| m.0 == **uid))
            .cloned()
            .collect();
        let need_author = p.author.is_empty() && is_digits(&p.author_id);
        let author_id = p.author_id.clone();
        self.want_channel(&channel_id)?;
        for cid in extra_channels {
            self.want_channel(&cid)?;
        }
        for uid in missing_users {
            self.want_user(&uid)?;
        }
        if need_author {
            self.want_user(&author_id)?;
        }
        self.waiting.push(p);
        while self.waiting.len() > 16 {
            let old = self.waiting.remove(0);
            self.emit_pending(old, publish)?;
        }
        self.flush_waiting(publish)
    }

    fn is_ready(&self, p: &Pending) -> bool {
        let ch_ok = !is_digits(&p.channel_id) || self.channels.contains_key(&p.channel_id);
        let extra_ch_ok = p.channel_ids.iter().all(|cid| !is_digits(cid) || self.channels.contains_key(cid));
        let users_ok = p
            .user_ids
            .iter()
            .all(|uid| !is_digits(uid) || p.mentions.iter().any(|m| m.0 == *uid) || self.users.contains_key(uid));
        let author_ok = !p.author.is_empty() || !is_digits(&p.author_id) || self.users.contains_key(&p.author_id);
        ch_ok && extra_ch_ok && users_ok && author_ok
    }

    fn flush_waiting(&mut self, publish: &dyn Fn(News)) -> Reply<()> {
        let mut i = 0;
        while i < self.waiting.len() {
            if self.is_ready(&self.waiting[i]) {
                let p = self.waiting.remove(i);
                self.emit_pending(p, publish)?;
            } else {
                i += 1;
            }
        }
        Ok(())
    }

    /// Bekleyen mesajı çözülmüş kanal, sunucu ve kullanıcı adlarıyla yayınlar.
    fn emit_pending(&mut self, p: Pending, publish: &dyn Fn(News)) -> Reply<()> {
        let m = finalize_pending(p, &self.users, &self.channels, &self.guilds);
        if m.guild.is_empty() && !m.guild_id.is_empty() {
            // Yeni girilen sunucu; adı bir sonraki mesaja yetişir.
            self.ask("GET_GUILDS", "{}", "")?;
        }
        self.want_avatar(&m.author_id)?;
        publish(News::Message(m));
        Ok(())
    }
}

enum Turn {
    Cmd(Cmd),
    Frame(JsonObject),
}

/// Tamamlanmış ilk parçayı alır: tür ve gövde.
fn frame(buf: &mut Vec<u8>) -> Result<Option<(u32, String)>, ()> {
    if buf.len() < 8 {
        return Ok(None);
    }
    let n = |i: usize| u32::from_le_bytes([buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]);
    let (op, len) = (n(0), n(4) as usize);
    if len > LARGEST {
        return Err(());
    }
    if buf.len() < 8 + len {
        return Ok(None);
    }
    let body = String::from_utf8_lossy(&buf[8..8 + len]).into_owned();
    buf.drain(..8 + len);
    Ok(Some((op, body)))
}

fn text(o: &JsonObject, key: &str) -> String {
    let v = o.GetNamedValue(&key.into());
    v.and_then(|v| v.GetString()).map(|s| s.to_string_lossy()).unwrap_or_default()
}

fn object(o: &JsonObject, key: &str) -> Option<JsonObject> {
    let v = o.GetNamedValue(&key.into()).ok()?;
    (v.ValueType().ok()? == JsonValueType::Object).then(|| v.GetObject().ok())?
}

fn empty() -> JsonObject {
    JsonObject::new().expect("JSON nesnesi")
}

fn list(o: &JsonObject, key: &str) -> Vec<JsonObject> {
    let Ok(a) = o.GetNamedArray(&key.into()) else { return Vec::new() };
    objects(&a)
}

fn objects(a: &JsonArray) -> Vec<JsonObject> {
    (0..a.Size().unwrap_or(0)).filter_map(|i| a.GetObjectAt(i).ok()).collect()
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn contains_ci(haystack: &str, needle: &str) -> bool {
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

fn name_of(user: &JsonObject) -> String {
    let member_nick = object(user, "member").map(|m| text(&m, "nick")).unwrap_or_default();
    [text(user, "nick"), member_nick, text(user, "global_name"), text(user, "username")]
        .into_iter()
        .find(|s| !s.is_empty())
        .unwrap_or_default()
}

fn person(state: &JsonObject) -> Option<Person> {
    let user = object(state, "user")?;
    let voice = object(state, "voice_state").unwrap_or_else(empty);
    let on = |k: &str| voice.GetNamedBoolean(&k.into()).unwrap_or(false);
    let nick = text(state, "nick");
    Some(Person {
        id: text(&user, "id"),
        name: if nick.is_empty() { name_of(&user) } else { nick },
        mute: on("mute") || on("self_mute") || on("suppress"),
        deaf: on("deaf") || on("self_deaf"),
        speaking: false,
        volume: voice_volume(state),
    })
}

fn my_id(data: &JsonObject) -> String {
    object(data, "user").map(|u| text(&u, "id")).unwrap_or_default()
}

/// Discord sesi kişi başına verir; vermezse olağan düzeydedir.
fn voice_volume(state: &JsonObject) -> u8 {
    state.GetNamedNumber(&"volume".into()).map_or(100, |v| v.round().clamp(0.0, 200.0) as u8)
}

/// Bildirim başlığından kanal parantezini temizler: `"Ali (#genel)"` → `"Ali"`.
fn clean_notification_title(title: &str) -> String {
    if title.ends_with(')')
        && let Some((head, _)) = title.split_once(" (#")
        && !head.trim().is_empty()
    {
        return head.trim().to_string();
    }
    title.to_string()
}

fn parse_pending(d: &JsonObject) -> Option<Pending> {
    let channel_id = text(d, "channel_id");
    if channel_id.is_empty() {
        return None;
    }
    let m = object(d, "message").unwrap_or_else(empty);
    let empty_m = text(&m, "content").is_empty()
        && list(&m, "attachments").is_empty()
        && list(&m, "embeds").is_empty()
        && list(&m, "sticker_items").is_empty()
        && list(&m, "stickers").is_empty();
    // İletilen (forwarded) mesajların içeriği `message_snapshots` altında gelir.
    let src = if empty_m {
        list(&m, "message_snapshots")
            .first()
            .and_then(|s| object(s, "message"))
            .unwrap_or_else(|| m.clone())
    } else {
        m.clone()
    };
    let author_id = [
        object(&m, "author").map(|a| text(&a, "id")).unwrap_or_default(),
        object(&m, "member").and_then(|mem| object(&mem, "user")).map(|u| text(&u, "id")).unwrap_or_default(),
        text(&m, "user_id"),
        text(d, "user_id"),
    ]
    .into_iter()
    .find(|s| !s.is_empty())
    .unwrap_or_default();
    let author = [
        text(&m, "nick"),
        object(&m, "member").map(|mem| text(&mem, "nick")).unwrap_or_default(),
        object(&m, "author").map(|a| name_of(&a)).unwrap_or_default(),
        object(&m, "member").and_then(|mem| object(&mem, "user")).map(|u| name_of(&u)).unwrap_or_default(),
        clean_notification_title(&text(d, "title")),
    ]
    .into_iter()
    .find(|s| !s.is_empty())
    .unwrap_or_default();
    let mut mentions: Vec<(String, String)> = Vec::new();
    for u in list(&m, "mentions").into_iter().chain(list(&src, "mentions")) {
        let (id, name) = (text(&u, "id"), name_of(&u));
        if !id.is_empty() && !name.is_empty() && !mentions.iter().any(|x| x.0 == id) {
            mentions.push((id, name));
        }
    }
    let files = list(&src, "attachments");
    let stickers = list(&src, "sticker_items").len() + list(&src, "stickers").len();
    let raw_content = text(&src, "content");
    let embeds = list(&src, "embeds");
    let kinds: Vec<String> = embeds.iter().map(|e| text(e, "type")).collect();
    let (mut media, mut count) = match files.first() {
        Some(f) => (kind_of(&text(f, "content_type"), &text(f, "filename")), files.len()),
        None if stickers > 0 => (Media::Sticker, 1),
        None => (Media::None, 0),
    };
    let trimmed = raw_content.trim();
    let only_link = trimmed.starts_with("http") && !trimmed.contains(char::is_whitespace);
    let mut cleared_link = false;
    if media == Media::None && only_link {
        let host = trimmed.split('/').nth(2).unwrap_or("").to_lowercase();
        let gifs = ["tenor.com", "giphy.com", "klipy.com"];
        let path = trimmed.split(['?', '#']).next().unwrap_or("").to_lowercase();
        let gif = gifs.iter().any(|g| host == *g || host.ends_with(&format!(".{g}"))) || path.ends_with(".gif");
        if gif || kinds.iter().any(|k| k == "gifv") {
            (media, count, cleared_link) = (Media::Gif, 1, true);
        } else if kinds.iter().any(|k| k == "image") {
            (media, count, cleared_link) = (Media::Image, 1, true);
        }
    }
    let first_embed = embeds.first();
    let embed_author = first_embed.and_then(|e| object(e, "author")).map(|a| text(&a, "name")).unwrap_or_default();
    let embed_title = first_embed.map(|e| text(e, "title")).unwrap_or_default();
    let embed_desc = first_embed.map(|e| text(e, "description")).unwrap_or_default();
    let embed_fields = if embed_desc.is_empty() {
        first_embed
            .map(|e| {
                list(e, "fields")
                    .iter()
                    .filter_map(|f| {
                        let (n, v) = (text(f, "name"), text(f, "value"));
                        let (n, v) = (n.trim(), v.trim());
                        match (n.is_empty(), v.is_empty()) {
                            (true, true) => None,
                            (true, false) => Some(v.to_string()),
                            (false, true) => Some(n.to_string()),
                            (false, false) => Some(format!("{n}: {v}")),
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" · ")
            })
            .unwrap_or_default()
    } else {
        String::new()
    };
    if media == Media::None && raw_content.is_empty() && embed_desc.is_empty() && embed_fields.is_empty() {
        if first_embed.and_then(|e| object(e, "image")).is_some() {
            (media, count) = (Media::Image, 1);
        } else if first_embed.and_then(|e| object(e, "video")).is_some() {
            (media, count) = (Media::Video, 1);
        }
    }
    let from_embed = !cleared_link && raw_content.is_empty();
    let raw_body = if cleared_link {
        String::new()
    } else if !raw_content.is_empty() {
        raw_content
    } else if !embed_desc.is_empty() {
        embed_desc
    } else if !embed_fields.is_empty() {
        embed_fields
    } else if media == Media::None {
        text(d, "body")
    } else {
        String::new()
    };
    let (mut user_ids, mut channel_ids) = tags_in(&raw_body);
    for extra in [&embed_title, &embed_author] {
        let (eu, ec) = tags_in(extra);
        for u in eu {
            if !user_ids.contains(&u) {
                user_ids.push(u);
            }
        }
        for c in ec {
            if !channel_ids.contains(&c) {
                channel_ids.push(c);
            }
        }
    }
    Some(Pending {
        channel_id,
        author_id,
        author,
        media,
        count,
        raw_body,
        from_embed,
        embed_author,
        embed_title,
        mentions,
        user_ids,
        channel_ids,
    })
}

fn finalize_pending(
    p: Pending,
    users: &HashMap<String, Option<String>>,
    channels: &HashMap<String, Option<(String, String)>>,
    guilds: &HashMap<String, String>,
) -> Message {
    let mut author = p.author;
    if author.is_empty()
        && let Some(Some(name)) = users.get(&p.author_id)
        && !name.is_empty()
    {
        author = name.clone();
    }
    if author.is_empty() && !p.embed_author.is_empty() {
        author = p.embed_author.clone();
    }
    let mut words = clean_with(&p.raw_body, &p.mentions, users, channels);
    if p.from_embed {
        let title = clean_with(&p.embed_title, &p.mentions, users, channels);
        if !title.is_empty() && !contains_ci(&words, &title) {
            words = if words.is_empty() { title } else { format!("{title} · {words}") };
        }
        let ea = clean_with(&p.embed_author, &p.mentions, users, channels);
        if !ea.is_empty() && !ea.eq_ignore_ascii_case(&author) && !contains_ci(&words, &ea) {
            words = if words.is_empty() { ea } else { format!("{ea} · {words}") };
        }
    }
    let (channel, guild_id) = channels.get(&p.channel_id).and_then(|v| v.clone()).unwrap_or_default();
    let guild = guilds.get(&guild_id).cloned().unwrap_or_default();
    Message {
        channel_id: p.channel_id,
        guild_id,
        author_id: p.author_id,
        author,
        channel,
        guild,
        media: p.media,
        count: p.count,
        text: words,
    }
}

#[cfg(test)]
fn message(d: &JsonObject) -> Option<Message> {
    parse_pending(d).map(|p| finalize_pending(p, &HashMap::new(), &HashMap::new(), &HashMap::new()))
}

fn kind_of(mime: &str, file: &str) -> Media {
    let ext = file.rsplit('.').next().unwrap_or("").to_lowercase();
    match (mime.split('/').next().unwrap_or(""), ext.as_str()) {
        _ if mime.starts_with("image/gif") => Media::Gif,
        (_, "gif") => Media::Gif,
        ("image", _) | (_, "png" | "jpg" | "jpeg" | "webp" | "avif" | "heic") => Media::Image,
        ("video", _) | (_, "mp4" | "mov" | "webm" | "mkv") => Media::Video,
        ("audio", _) | (_, "ogg" | "mp3" | "wav" | "m4a" | "flac") => Media::Audio,
        _ => Media::File,
    }
}

/// Metindeki `<@kimlik>`, `<@!kimlik>` ve `<#kimlik>` etiketlerini toplar.
fn tags_in(s: &str) -> (Vec<String>, Vec<String>) {
    let (mut users, mut channels) = (Vec::new(), Vec::new());
    let mut rest = s;
    while let Some(at) = rest.find('<') {
        rest = &rest[at + 1..];
        let Some((tag, after)) = rest.split_once('>') else { break };
        if let Some(id) = tag.strip_prefix('@') {
            let id = id.trim_start_matches('!');
            if is_digits(id) && !users.iter().any(|u| u == id) {
                users.push(id.to_string());
            }
            rest = after;
        } else if let Some(id) = tag.strip_prefix('#') {
            if is_digits(id) && !channels.iter().any(|c| c == id) {
                channels.push(id.to_string());
            }
            rest = after;
        }
    }
    (users, channels)
}

/// `[etiket](https://...)` markdown bağlantılarını yalnızca `etiket` olarak sadeleştirir.
fn collapse_links(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('[') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some((label, after_bracket)) = rest[1..].split_once("](")
            && !label.is_empty()
            && !label.contains(['[', ']'])
            && let Some((url, after_paren)) = after_bracket.split_once(')')
            && (url.starts_with("https://") || url.starts_with("http://"))
            && !url.contains(char::is_whitespace)
        {
            out.push_str(label);
            rest = after_paren;
            continue;
        }
        out.push('[');
        rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

/// Unix saniyesini yerel saat olarak `SS:DD` biçimine çevirir.
fn format_unix_hhmm(secs: i64) -> Option<String> {
    let ft_val = secs.checked_add(11_644_473_600)?.checked_mul(10_000_000)?;
    if ft_val < 0 {
        return None;
    }
    let ft = FILETIME { dwLowDateTime: ft_val as u32, dwHighDateTime: (ft_val as u64 >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        FileTimeToSystemTime(&ft, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).ok()?;
    }
    Some(format!("{:02}:{:02}", local.wHour, local.wMinute))
}

/// Discord'un iç işaretlerini okunur yapar: `<@1>` → `@Ad`, `<#2>` → `#kanal`, `<:gul:1>` → `:gul:`.
/// Sürprizi kaçmasın diye `||gizli||` yazılar kapatılır.
fn clean_with(
    raw: &str,
    mentions: &[(String, String)],
    users: &HashMap<String, Option<String>>,
    channels: &HashMap<String, Option<(String, String)>>,
) -> String {
    let linked = collapse_links(raw);
    let mut out = String::new();
    let mut rest = linked.as_str();
    while let Some(at) = rest.find(['<', '|']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some(inner) = rest.strip_prefix("||")
            && let Some(end) = inner.find("||")
        {
            out.push_str("▒▒▒");
            rest = &inner[end + 2..];
            continue;
        }
        let tag = rest
            .strip_prefix('<')
            .and_then(|r| r.split_once('>'))
            .and_then(|(tag, after)| Some((mark_with(tag, mentions, users, channels)?, after)));
        match tag {
            Some((shown, after)) => {
                out.push_str(&shown);
                rest = after;
            }
            None => {
                out.push_str(&rest[..1]);
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    // Tek satırda gösterilecek; çok uzunu zaten sığmaz.
    let line = out.split_whitespace().collect::<Vec<_>>().join(" ").replace("**", "").replace("```", "");
    line.trim().chars().take(300).collect()
}

#[cfg(test)]
fn clean(raw: &str, mentions: &[JsonObject]) -> String {
    let list: Vec<(String, String)> = mentions.iter().map(|m| (text(m, "id"), name_of(m))).collect();
    clean_with(raw, &list, &HashMap::new(), &HashMap::new())
}

fn mark_with(
    tag: &str,
    mentions: &[(String, String)],
    users: &HashMap<String, Option<String>>,
    channels: &HashMap<String, Option<(String, String)>>,
) -> Option<String> {
    if let Some(id) = tag.strip_prefix("@&") {
        return is_digits(id).then(|| "@rol".into());
    }
    if let Some(id) = tag.strip_prefix('@') {
        let id = id.trim_start_matches('!');
        if !is_digits(id) {
            return None;
        }
        let name = mentions
            .iter()
            .find(|m| m.0 == id)
            .map(|m| m.1.as_str())
            .or_else(|| users.get(id).and_then(|v| v.as_deref()))
            .filter(|s| !s.is_empty());
        return Some(format!("@{}", name.unwrap_or("…")));
    }
    if let Some(id) = tag.strip_prefix('#') {
        if !is_digits(id) {
            return None;
        }
        let name = channels
            .get(id)
            .and_then(|v| v.as_ref())
            .map(|c| c.0.as_str())
            .filter(|s| !s.is_empty());
        return Some(format!("#{}", name.unwrap_or("…")));
    }
    if let Some(rest) = tag.strip_prefix('/')
        && let Some((cmd, id)) = rest.split_once(':')
    {
        return (!cmd.is_empty() && is_digits(id)).then(|| format!("/{cmd}"));
    }
    if let Some(rest) = tag.strip_prefix("t:") {
        let secs = rest.split(':').next()?;
        return secs.parse::<i64>().ok().and_then(format_unix_hhmm);
    }
    let (name, id) = tag.strip_prefix("a:").or(tag.strip_prefix(':'))?.split_once(':')?;
    is_digits(id).then(|| format!(":{name}:"))
}

/// Standart veya URL uyumlu Base64 metnini ham baytlara çözer.
fn decode_base64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut buf, mut bits, mut padded) = (0u32, 0u8, false);
    for b in s.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            padded = true;
            continue;
        }
        if padded {
            return None;
        }
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        buf = (buf << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    if bits == 6 {
        return None;
    }
    Some(out)
}

fn refusal(why: &str) -> Fail {
    let w = why.to_lowercase();
    match () {
        _ if w.contains("denied") || w.contains("cancel") => Fail::Denied,
        _ if w.contains("redirect") => Fail::Redirect,
        _ => Fail::Refused(why.to_string()),
    }
}

fn encode(s: &str) -> String {
    let one = |b: u8| match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
        _ => format!("%{b:02X}"),
    };
    s.bytes().map(one).collect()
}

/// İzin kodunu veya yenileme anahtarını kullanılabilir anahtara çevirir.
fn token(url: &str, a: &mut Account, form: &[(&str, &str)]) -> Result<(), Fail> {
    let mut body = format!("client_id={}&client_secret={}", encode(&a.id), encode(&a.secret));
    for (k, v) in form {
        body += &format!("&{k}={}", encode(v));
    }
    let post = || {
        let filter = HttpBaseProtocolFilter::new()?;
        // Anahtar başka bir adrese yönlendirilemesin.
        filter.SetAllowAutoRedirect(false)?;
        let client = HttpClient::Create(&filter)?;
        let kind = &"application/x-www-form-urlencoded".into();
        let content = HttpStringContent::CreateFromStringWithEncodingAndMediaType(&HSTRING::from(&body), UnicodeEncoding::Utf8, kind)?;
        let reply = client.PostAsync(&Uri::CreateUri(&HSTRING::from(url))?, &content)?.join()?;
        let text = reply.Content()?.ReadAsStringAsync()?.join()?;
        windows::core::Result::Ok((reply.StatusCode()?.0, text))
    };
    let (code, reply) = post().map_err(|_| Fail::Offline)?;
    let reply = JsonObject::Parse(&reply).unwrap_or_else(|_| empty());
    let (access, refresh) = (text(&reply, "access_token"), text(&reply, "refresh_token"));
    match code {
        200..=299 if !access.is_empty() => {
            (a.access, a.refresh) = (access, refresh);
            Ok(())
        }
        429 | 500.. => Err(Fail::Offline),
        401 => Err(Fail::Secret),
        _ if text(&reply, "error") == "invalid_client" => Err(Fail::Secret),
        _ => {
            let why = [text(&reply, "error_description"), text(&reply, "error")].into_iter().find(|s| !s.is_empty());
            Err(refusal(&why.unwrap_or_else(|| code.to_string())))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG_1X1_B64: &str =
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==";

    fn parse(s: &str) -> JsonObject {
        JsonObject::Parse(&HSTRING::from(s)).unwrap()
    }

    #[test]
    fn frames_may_arrive_in_pieces() {
        let whole = [&1u32.to_le_bytes()[..], &2u32.to_le_bytes(), b"{}", &3u32.to_le_bytes(), &0u32.to_le_bytes()].concat();
        let mut buf = Vec::new();
        let mut got = Vec::new();
        for b in whole {
            buf.push(b);
            while let Some(f) = frame(&mut buf).unwrap() {
                got.push(f);
            }
        }
        assert_eq!(got, [(1, "{}".to_string()), (3, String::new())]);
        let mut huge = [&1u32.to_le_bytes()[..], &u32::MAX.to_le_bytes()].concat();
        assert!(frame(&mut huge).is_err());
    }

    fn read(message: &str) -> Message {
        super::message(&parse(&format!(r#"{{"channel_id":"5","title":"Baslik","body":"govde","message":{message}}}"#))).unwrap()
    }

    #[test]
    fn messages_are_described() {
        let author = r#""author":{"id":"1","username":"ali01","global_name":"Ali"}"#;
        let m = read(&format!(
            r#"{{{author},"content":"selam <@12> <@!13> bak <:gul:9> <a:dans:9> <#4>\n**kalin** 3 < 5 ||surpriz|| | a","mentions":[{{"id":"12","username":"ece"}}]}}"#
        ));
        assert_eq!(m.author, "Ali");
        assert_eq!(m.author_id, "1");
        assert_eq!(m.text, "selam @ece @… bak :gul: :dans: #… kalin 3 < 5 ▒▒▒ | a");
        let file = |name: &str, mime: &str| read(&format!(r#"{{{author},"content":"","attachments":[{{"filename":"{name}","content_type":"{mime}"}}]}}"#));
        assert_eq!(file("a.png", "image/png").line(), "görsel");
        assert_eq!(file("a.gif", "image/gif").media, Media::Gif);
        assert_eq!(file("ses.ogg", "").media, Media::Audio);
        assert_eq!(file("odev.pdf", "application/pdf").media, Media::File);
        let link = |url: &str| read(&format!(r#"{{{author},"content":"{url}"}}"#));
        assert_eq!(link("https://tenor.com/view/kedi-1").line(), "GIF");
        assert_eq!(link("https://media.tenor.com/x/y").media, Media::Gif);
        assert_eq!(link("https://site.com/a.gif?w=1").media, Media::Gif);
        assert_eq!(link("https://nottenor.com/a").line(), "https://nottenor.com/a");
        let two = read(&format!(r#"{{{author},"content":"bak","attachments":[{{"filename":"a.png"}},{{"filename":"b.png"}}]}}"#));
        assert_eq!(two.line(), "2 görsel · bak");
        assert_eq!(read(&format!(r#"{{{author},"content":"","sticker_items":[{{"id":"1"}}]}}"#)).media, Media::Sticker);
        // Yazar ve içerik yoksa Discord'un başlığı ve yazısı.
        let bare = read("{}");
        assert_eq!((bare.author.as_str(), bare.line().as_str()), ("Baslik", "govde"));
        // Yarım kalan işaretler takılmaz, çok baytlı harfler bölünmez.
        assert_eq!(clean("<<@ğ ||ş <:a:b> <", &[]), "<<@ğ ||ş <:a:b> <");
    }

    #[test]
    fn embeds_mentions_forwards_and_markdown_resolve() {
        let mut users = HashMap::new();
        users.insert("111".into(), Some("Einarr".into()));
        let mut channels = HashMap::new();
        channels.insert("222".into(), Some(("⚔️·War Room".into(), "999".into())));
        channels.insert("5".into(), Some(("logs".into(), "999".into())));
        let mut guilds = HashMap::new();
        guilds.insert("999".into(), "Klan".into());

        // ProBot ses kaydı embed'i.
        let probot = parse(
            r#"{"channel_id":"5","title":"ProBot (#logs)","message":{"author":{"id":"282859044593598464","username":"ProBot"},"content":"","embeds":[{"description":"<@111> joined voice channel <#222>"}]}}"#,
        );
        let p = parse_pending(&probot).unwrap();
        assert_eq!(p.user_ids, ["111"]);
        assert_eq!(p.channel_ids, ["222"]);
        let resolved = finalize_pending(p, &users, &channels, &guilds);
        assert_eq!(resolved.author, "ProBot");
        assert_eq!(resolved.text, "@Einarr joined voice channel #⚔️·War Room");
        assert_eq!(resolved.place(), "#logs · Klan");

        // embeds[0].author.name, markdown bağlantı, eğik çizgi komutu ve zaman damgası.
        let rich = parse(
            r#"{"channel_id":"5","message":{"author":{"id":"2","username":"Bot"},"content":"","embeds":[{"author":{"name":"Ses Kaydı"},"title":"Duyuru","description":"[Tıkla](https://example.com) </oynat:42> <t:1700000000:R>"}]}}"#,
        );
        let r = finalize_pending(parse_pending(&rich).unwrap(), &users, &channels, &guilds);
        assert!(r.text.starts_with("Ses Kaydı · Duyuru · Tıkla /oynat "), "metin: {}", r.text);
        let hhmm = r.text.split_whitespace().last().unwrap();
        assert_eq!(hhmm.len(), 5);
        assert_eq!(hhmm.as_bytes()[2], b':');

        // İletilen mesaj (message_snapshots) ve member.nick.
        let fwd = parse(
            r#"{"channel_id":"5","message":{"member":{"nick":"Sunucu Takma"},"author":{"id":"7","username":"ham"},"content":"","message_snapshots":[{"message":{"content":"iletildi <@111>"}}]}}"#,
        );
        let f = finalize_pending(parse_pending(&fwd).unwrap(), &users, &channels, &guilds);
        assert_eq!(f.author, "Sunucu Takma");
        assert_eq!(f.text, "iletildi @Einarr");

        // Yazar başlığındaki kanal parantezi temizlenir.
        assert_eq!(clean_notification_title("ProBot (#logs)"), "ProBot");
        assert_eq!(clean_notification_title("Sadece Ad"), "Sadece Ad");
    }

    #[test]
    fn base64_and_avatar_png_decode() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        assert_eq!(decode_base64("SGVsbG8=").as_deref(), Some(b"Hello".as_slice()));
        assert_eq!(decode_base64("SGVs bG8").as_deref(), Some(b"Hello".as_slice()));
        assert_eq!(decode_base64("_-_w").as_deref(), Some([0xFF, 0xEF, 0xF0].as_slice()));
        assert!(decode_base64("a").is_none());
        assert!(decode_base64("!!!").is_none());

        let bytes = decode_base64(PNG_1X1_B64).unwrap();
        let cover = crate::cover::from_bytes(&bytes, crate::cover::AVATAR_SIDE).unwrap();
        assert_eq!(cover.pixels.len(), (crate::cover::AVATAR_SIDE * crate::cover::AVATAR_SIDE * 4) as usize);
        // Ön çarpımlı BGRA: kırmızı piksel [B=0, G=0, R=255, A=255].
        assert_eq!(&cover.pixels[0..4], &[0, 0, 255, 255]);
    }

    #[test]
    fn links_only_hold_ids() {
        let m = |channel: &str, guild: &str| Message { channel_id: channel.into(), guild_id: guild.into(), ..Default::default() }.link();
        assert_eq!(m("12", "34").as_deref(), Some("discord://-/channels/34/12"));
        assert_eq!(m("12", "").as_deref(), Some("discord://-/channels/@me/12"));
        assert_eq!((m("12/..", ""), m("", "3"), m("1", "a b")), (None, None, None));
    }

    #[test]
    fn people_and_keys() {
        let p = person(&parse(r#"{"nick":"","user":{"id":"1","username":"a","global_name":null},"voice_state":{"self_mute":true,"deaf":false}}"#)).unwrap();
        assert_eq!((p.name.as_str(), p.mute, p.deaf), ("a", true, false));
        assert!(person(&parse("{}")).is_none());
        assert!(is_secret("AbcdefGhijkl0123456789_-ABCDwxyz") && !is_secret("abcdefghijkl0123456789abcdefghij") && !is_secret("Merhaba"));
        assert!(is_id(" 123456789012345678 ") && !is_id("12345") && !is_id("12345678901234567a"));
        let a = Account { id: "123456789012345678".into(), secret: "s".into(), access: "a".into(), refresh: "r".into() };
        assert_eq!(Account::parse(&a.text()), Some(a));
        assert_eq!(Account::parse("bozuk"), None);
        assert_eq!(encode("a b/ğ&"), "a%20b%2F%C4%9F%26");
        assert_eq!(refusal("Invalid \"redirect_uri\" in request."), Fail::Redirect);
        assert_eq!(refusal("OAuth2 Error: access_denied"), Fail::Denied);
    }

    #[test]
    fn ipc_pipe_guilds_channels_join_avatars_and_embeds() {
        use std::sync::mpsc::channel;
        use windows::Win32::Foundation::INVALID_HANDLE_VALUE;

        unsafe extern "system" {
            fn CreateNamedPipeW(
                name: *const u16,
                open_mode: u32,
                pipe_mode: u32,
                max_instances: u32,
                out_buf: u32,
                in_buf: u32,
                timeout: u32,
                security: *const std::ffi::c_void,
            ) -> HANDLE;
            fn ConnectNamedPipe(pipe: HANDLE, overlapped: *mut OVERLAPPED) -> i32;
        }

        fn send_frame(h: HANDLE, op: u32, body: &str) {
            let mut out = Vec::with_capacity(body.len() + 8);
            out.extend(op.to_le_bytes());
            out.extend((body.len() as u32).to_le_bytes());
            out.extend(body.as_bytes());
            let mut written = 0u32;
            unsafe {
                let _ = WriteFile(h, Some(&out), Some(&mut written), None);
            }
        }

        fn recv_frame(h: HANDLE) -> Option<(u32, JsonObject)> {
            let mut head = [0u8; 8];
            let mut got = 0usize;
            while got < 8 {
                let mut n = 0u32;
                let ok = unsafe { ReadFile(h, Some(&mut head[got..]), Some(&mut n), None) }.is_ok();
                if !ok || n == 0 {
                    return None;
                }
                got += n as usize;
            }
            let op = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
            let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
            let mut body = vec![0u8; len];
            got = 0;
            while got < len {
                let mut n = 0u32;
                let ok = unsafe { ReadFile(h, Some(&mut body[got..]), Some(&mut n), None) }.is_ok();
                if !ok || n == 0 {
                    return None;
                }
                got += n as usize;
            }
            let s = String::from_utf8_lossy(&body);
            Some((op, JsonObject::Parse(&HSTRING::from(s.as_ref())).unwrap()))
        }

        let prefix = format!("perch-test-{}-", std::process::id());
        let pipe_path: Vec<u16> = format!(r"\\.\pipe\{prefix}0").encode_utf16().chain([0]).collect();
        let server_raw = unsafe {
            CreateNamedPipeW(
                pipe_path.as_ptr(),
                3, // PIPE_ACCESS_DUPLEX
                0, // PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT
                1,
                65536,
                65536,
                0,
                std::ptr::null(),
            )
        };
        assert_ne!(server_raw, INVALID_HANDLE_VALUE);
        let server_bits = server_raw.0 as isize;
        let (joined_tx, joined_rx) = channel::<String>();

        let server = std::thread::spawn(move || {
            let h = HANDLE(server_bits as *mut _);
            unsafe {
                let _ = ConnectNamedPipe(h, std::ptr::null_mut());
            }
            let (op, _) = recv_frame(h).unwrap();
            assert_eq!(op, HELLO);
            send_frame(h, FRAME, r#"{"cmd":"DISPATCH","evt":"READY","data":{}}"#);
            let mut sent_notif = false;
            while let Some((_, req)) = recv_frame(h) {
                let cmd = text(&req, "cmd");
                let nonce = text(&req, "nonce");
                let args = object(&req, "args").unwrap_or_else(empty);
                match cmd.as_str() {
                    "AUTHENTICATE" => {
                        send_frame(h, FRAME, &format!(r#"{{"cmd":"AUTHENTICATE","nonce":"{nonce}","data":{{}}}}"#));
                    }
                    "GET_GUILDS" => {
                        send_frame(
                            h,
                            FRAME,
                            &format!(
                                r#"{{"cmd":"GET_GUILDS","nonce":"{nonce}","data":{{"guilds":[{{"id":"999","name":"Klan"}}]}}}}"#
                            ),
                        );
                    }
                    "GET_CHANNELS" => {
                        send_frame(
                            h,
                            FRAME,
                            &format!(
                                r#"{{"cmd":"GET_CHANNELS","nonce":"{nonce}","data":{{"channels":[{{"id":"200","name":"⚔️·War Room","type":2,"position":1}},{{"id":"100","name":"Sohbet","type":2,"position":0}},{{"id":"500","name":"logs","type":0,"position":0}}]}}}}"#
                            ),
                        );
                    }
                    "GET_CHANNEL" => {
                        let cid = text(&args, "channel_id");
                        let reply = match cid.as_str() {
                            "100" => format!(
                                r#"{{"cmd":"GET_CHANNEL","nonce":"{nonce}","data":{{"id":"100","name":"Sohbet","type":2,"guild_id":"999","voice_states":[{{"user":{{"id":"111","username":"einarr","global_name":"Einarr"}},"voice_state":{{}}}}]}}}}"#
                            ),
                            "200" => format!(
                                r#"{{"cmd":"GET_CHANNEL","nonce":"{nonce}","data":{{"id":"200","name":"⚔️·War Room","type":2,"guild_id":"999","voice_states":[]}}}}"#
                            ),
                            _ => format!(
                                r#"{{"cmd":"GET_CHANNEL","nonce":"{nonce}","data":{{"id":"{cid}","name":"logs","type":0,"guild_id":"999"}}}}"#
                            ),
                        };
                        send_frame(h, FRAME, &reply);
                    }
                    "GET_SELECTED_VOICE_CHANNEL" => {
                        send_frame(
                            h,
                            FRAME,
                            &format!(
                                r#"{{"cmd":"GET_SELECTED_VOICE_CHANNEL","nonce":"{nonce}","data":{{"id":"100","name":"Sohbet","guild_id":"999","voice_states":[{{"user":{{"id":"333","username":"ali","global_name":"Ali"}},"voice_state":{{}}}}]}}}}"#
                            ),
                        );
                        if !sent_notif {
                            sent_notif = true;
                            send_frame(
                                h,
                                FRAME,
                                r#"{"cmd":"DISPATCH","evt":"NOTIFICATION_CREATE","data":{"channel_id":"500","title":"ProBot (#logs)","message":{"author":{"id":"444","username":"ProBot"},"content":"","embeds":[{"description":"<@777> joined voice channel <#200>"}]}}}"#,
                            );
                        }
                    }
                    "GET_USER" => {
                        let uid = text(&args, "id");
                        send_frame(
                            h,
                            FRAME,
                            &format!(
                                r#"{{"cmd":"GET_USER","nonce":"{nonce}","data":{{"id":"{uid}","username":"einarr","global_name":"Einarr"}}}}"#
                            ),
                        );
                    }
                    "GET_IMAGE" => {
                        send_frame(
                            h,
                            FRAME,
                            &format!(
                                r#"{{"cmd":"GET_IMAGE","nonce":"{nonce}","data":{{"data_url":"data:image/png;base64,{PNG_1X1_B64}"}}}}"#
                            ),
                        );
                    }
                    "SELECT_VOICE_CHANNEL" => {
                        let cid = text(&args, "channel_id");
                        let force = args.GetNamedBoolean(&"force".into()).unwrap_or(false);
                        assert!(force, "SELECT_VOICE_CHANNEL force:true olmalı");
                        let _ = joined_tx.send(cid);
                        break;
                    }
                    _ => {}
                }
            }
            unsafe {
                let _ = CloseHandle(h);
            }
        });

        let (news_tx, news_rx) = channel();
        let ends = Ends {
            pipe: prefix,
            token: "http://127.0.0.1:1".into(),
            keep: Box::new(|_| true),
        };
        let account = Account {
            id: "123456789012345678".into(),
            secret: "AbcdefGhijkl0123456789_-ABCDwxyz".into(),
            access: "tok".into(),
            refresh: "ref".into(),
        };
        let client = launch(ends, Some(account), vec!["999".into()], move |n| {
            let _ = news_tx.send(n);
        });

        let mut got_rooms = false;
        let mut got_avatar = false;
        let mut got_msg = false;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && !(got_rooms && got_avatar && got_msg) {
            if let Ok(n) = news_rx.recv_timeout(Duration::from_millis(200)) {
                match n {
                    News::Status(s) => {
                        if s.rooms.len() == 2 && s.rooms[0].id == "100" && s.rooms[0].people == 1 && s.rooms[1].id == "200" {
                            got_rooms = true;
                        }
                    }
                    News::Avatar(uid, c) => {
                        if uid == "333" && c.pixels.len() == (crate::cover::AVATAR_SIDE * crate::cover::AVATAR_SIDE * 4) as usize {
                            got_avatar = true;
                        }
                    }
                    News::Message(m) => {
                        if m.author == "ProBot" && m.text == "@Einarr joined voice channel #⚔️·War Room" && m.place() == "#logs · Klan" {
                            got_msg = true;
                        }
                    }
                }
            }
        }
        assert!(got_rooms, "seçili sunucunun ses kanalları gelmedi");
        assert!(got_avatar, "GET_IMAGE ile avatar gelmedi");
        assert!(got_msg, "ProBot embed mesajı çözülmedi");

        client.send(Cmd::Join("200".into()));
        assert_eq!(joined_rx.recv_timeout(Duration::from_secs(3)).ok().as_deref(), Some("200"));
        client.send(Cmd::Disconnect);
        let _ = server.join();
    }
}
