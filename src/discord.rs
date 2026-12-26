//! Açık Discord uygulamasıyla konuşur: ses kanalı, mikrofon, kulaklık ve gelen
//! bildirimler. İsteğe bağlıdır; bağlanmadıysa Discord'a hiç dokunulmaz.
//!
//! Konuşma bilgisayarın içindeki bir borudan geçer. İnternete yalnızca izin
//! alırken ve yenilerken çıkılır. Mesajlar bellekte durur, diske yazılmaz.

use crate::lang::t;
use crate::site::json;
use crate::vault;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use windows::Data::Json::{JsonArray, JsonObject, JsonValueType};
use windows::Foundation::Uri;
use windows::Storage::Streams::UnicodeEncoding;
use windows::Web::Http::Filters::HttpBaseProtocolFilter;
use windows::Web::Http::{HttpClient, HttpStringContent};
use windows::Win32::Foundation::{CloseHandle, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects};
use windows::core::HSTRING;

const CREDENTIAL: &str = if cfg!(debug_assertions) { "Perch/Discord-deneme" } else { "Perch/Discord" };
const TOKEN: &str = "https://discord.com/api/oauth2/token";
/// Kullanıcının kendi Discord uygulamasına yazdığı adres; açılmaz, yalnızca eşleşir.
pub const REDIRECT: &str = "http://127.0.0.1";
const SCOPES: &str = r#"["rpc","rpc.voice.read","rpc.voice.write","rpc.notifications.read"]"#;
const ANSWER: Duration = Duration::from_secs(15);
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
        let id = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        let guild = if self.guild_id.is_empty() { "@me" } else { &self.guild_id };
        (id(&self.channel_id) && (guild == "@me" || id(guild)))
            .then(|| format!("discord://-/channels/{guild}/{}", self.channel_id))
    }
}

pub enum News {
    Status(Status),
    Message(Message),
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

pub fn start(publish: impl Fn(News) + Send + 'static) -> Discord {
    let account = vault::read(CREDENTIAL).as_deref().and_then(Account::parse);
    launch(Ends::real(), account, publish)
}

fn launch(ends: Ends, account: Option<Account>, publish: impl Fn(News) + Send + 'static) -> Discord {
    let (tx, rx) = channel();
    let out = Discord(tx.clone());
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        watch(&ends, account, tx, rx, &publish);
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

fn watch(ends: &Ends, mut account: Option<Account>, tx: Sender<In>, rx: Receiver<In>, publish: &dyn Fn(News)) {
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
                let done = Session::open(ends, line, &tx, &rx).and_then(|mut s| {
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

struct Session<'a> {
    pipe: Arc<Pipe>,
    rx: &'a Receiver<In>,
    line: u32,
    buf: Vec<u8>,
    nonce: u32,
    status: Status,
    /// Ses kanalının sunucusu; adı sonradan gelebilir.
    voice_guild: String,
    guilds: HashMap<String, String>,
    channels: HashMap<String, (String, String)>,
    /// Kanalının adı sorulan mesajlar.
    waiting: Vec<Message>,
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
    fn open(ends: &Ends, line: u32, tx: &Sender<In>, rx: &'a Receiver<In>) -> Reply<Self> {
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
            guilds: HashMap::new(),
            channels: HashMap::new(),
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
            if enter(self, a)?.is_ok() {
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
            return enter(self, a)?.map(drop).map_err(|_| Stop::Lapsed);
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
        enter(self, a)?.map(drop).map_err(|why| Stop::Fail(Fail::Refused(why)))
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
                Some((id, _)) => self.ask("SELECT_VOICE_CHANNEL", &format!(r#"{{"channel_id":"{}"}}"#, json(&id)), ""),
                None => return Ok(()),
            },
            Cmd::Again => return Ok(()),
            c @ (Cmd::Connect { .. } | Cmd::Disconnect) => return Err(Stop::Cmd(c)),
        }
        .map(drop)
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
        self.status.voice = Some(Voice { id: id.clone(), name: text(c, "name"), guild: self.guild(), people });
        if fresh { self.listen("SUBSCRIBE", &id) } else { Ok(()) }
    }

    fn guild(&self) -> String {
        self.guilds.get(&self.voice_guild).cloned().unwrap_or_default()
    }

    fn handle(&mut self, f: &JsonObject, publish: &dyn Fn(News)) -> Reply<()> {
        let (cmd, evt, nonce) = (text(f, "cmd"), text(f, "evt"), text(f, "nonce"));
        let data = object(f, "data");
        if evt == "ERROR" {
            match nonce.split_once(':').map_or("", |n| n.1) {
                "NOTIFICATION_CREATE" => self.status.no_messages = true,
                "VOICE_CHANNEL_SELECT" => self.status.no_voice = true,
                // Kanal adı alınamadı; mesaj adsız da olsa gösterilir.
                _ if cmd == "GET_CHANNEL" => self.waiting.drain(..).for_each(|m| publish(News::Message(m))),
                _ => {}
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
                if let (Some(v), Some(mut p)) = (&mut self.status.voice, person(&d)) {
                    match v.people.iter_mut().find(|o| o.id == p.id) {
                        Some(o) => {
                            p.speaking = o.speaking;
                            *o = p;
                        }
                        None => v.people.push(p),
                    }
                }
            }
            ("VOICE_STATE_DELETE", Some(d)) => {
                if let (Some(v), Some(p)) = (&mut self.status.voice, person(&d)) {
                    v.people.retain(|o| o.id != p.id);
                }
            }
            ("SPEAKING_START" | "SPEAKING_STOP", Some(d)) => {
                let id = text(&d, "user_id");
                let people = self.status.voice.iter_mut().flat_map(|v| &mut v.people);
                people.filter(|p| p.id == id).for_each(|p| p.speaking = topic == "SPEAKING_START");
            }
            ("GET_GUILDS", Some(d)) => {
                self.guilds = list(&d, "guilds").iter().map(|g| (text(g, "id"), text(g, "name"))).collect();
                let guild = self.guild();
                if let Some(v) = &mut self.status.voice {
                    v.guild = guild;
                }
            }
            ("GET_CHANNEL", Some(d)) => {
                let id = text(&d, "id");
                self.channels.insert(id.clone(), (text(&d, "name"), text(&d, "guild_id")));
                let (ready, rest) = std::mem::take(&mut self.waiting).into_iter().partition(|m| m.channel_id == id);
                self.waiting = rest;
                let ready: Vec<Message> = ready;
                for m in ready {
                    self.deliver(m, publish)?;
                }
            }
            ("NOTIFICATION_CREATE", Some(d)) => {
                if let Some(m) = message(&d) {
                    self.deliver(m, publish)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Kanalın ve sunucunun adını ekleyip gönderir; bilinmiyorsa önce sorar.
    fn deliver(&mut self, mut m: Message, publish: &dyn Fn(News)) -> Reply<()> {
        let Some((name, guild)) = self.channels.get(&m.channel_id).cloned() else {
            let args = format!(r#"{{"channel_id":"{}"}}"#, json(&m.channel_id));
            self.waiting.push(m);
            return self.ask("GET_CHANNEL", &args, "").map(drop);
        };
        m.guild = self.guilds.get(&guild).cloned().unwrap_or_default();
        if m.guild.is_empty() && !guild.is_empty() {
            // Yeni girilen sunucu; adı bir sonraki mesaja yetişir.
            self.ask("GET_GUILDS", "{}", "")?;
        }
        (m.channel, m.guild_id) = (name, guild);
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

fn name_of(user: &JsonObject) -> String {
    let global = text(user, "global_name");
    if global.is_empty() { text(user, "username") } else { global }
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
    })
}

fn message(d: &JsonObject) -> Option<Message> {
    let channel_id = text(d, "channel_id");
    let m = object(d, "message").unwrap_or_else(empty);
    let author = object(&m, "author").map(|a| name_of(&a)).unwrap_or_default();
    let nick = text(&m, "nick");
    let author = [nick, author, text(d, "title")].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
    let files = list(&m, "attachments");
    let stickers = list(&m, "sticker_items").len() + list(&m, "stickers").len();
    let raw = text(&m, "content");
    let kinds = list(&m, "embeds").iter().map(|e| text(e, "type")).collect::<Vec<_>>();
    let (mut media, mut count) = match files.first() {
        Some(f) => (kind_of(&text(f, "content_type"), &text(f, "filename")), files.len()),
        None if stickers > 0 => (Media::Sticker, 1),
        None => (Media::None, 0),
    };
    let only_link = raw.trim().starts_with("http") && !raw.trim().contains(char::is_whitespace);
    let mut words = clean(&raw, &list(&m, "mentions"));
    if media == Media::None && only_link {
        let host = raw.trim().split('/').nth(2).unwrap_or("").to_lowercase();
        let gifs = ["tenor.com", "giphy.com", "klipy.com"];
        let path = raw.trim().split(['?', '#']).next().unwrap_or("").to_lowercase();
        let gif = gifs.iter().any(|g| host == *g || host.ends_with(&format!(".{g}"))) || path.ends_with(".gif");
        if gif || kinds.iter().any(|k| k == "gifv") {
            (media, count, words) = (Media::Gif, 1, String::new());
        } else if kinds.iter().any(|k| k == "image") {
            (media, count, words) = (Media::Image, 1, String::new());
        }
    }
    if words.is_empty() && media == Media::None {
        // Arama daveti gibi içeriği olmayan mesajlarda Discord'un kendi yazısı.
        words = clean(&text(d, "body"), &[]);
    }
    (!channel_id.is_empty()).then(|| Message { channel_id, author, media, count, text: words, ..Default::default() })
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

/// Discord'un iç işaretlerini okunur yapar: `<@1>` → `@Ad`, `<:gul:1>` → `:gul:`.
/// Sürprizi kaçmasın diye `||gizli||` yazılar kapatılır.
fn clean(raw: &str, mentions: &[JsonObject]) -> String {
    let mut out = String::new();
    let mut rest = raw;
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
        let tag = rest.strip_prefix('<').and_then(|r| r.split_once('>')).and_then(|(tag, after)| Some((mark(tag, mentions)?, after)));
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

fn mark(tag: &str, mentions: &[JsonObject]) -> Option<String> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if let Some(id) = tag.strip_prefix("@&") {
        return digits(id).then(|| "@rol".into());
    }
    if let Some(id) = tag.strip_prefix('@') {
        let id = id.trim_start_matches('!');
        let name = mentions.iter().find(|m| text(m, "id") == id).map(name_of);
        return digits(id).then(|| format!("@{}", name.unwrap_or_else(|| "…".into())));
    }
    if let Some(id) = tag.strip_prefix('#') {
        return digits(id).then(|| "#…".into());
    }
    let (name, id) = tag.strip_prefix("a:").or(tag.strip_prefix(':'))?.split_once(':')?;
    digits(id).then(|| format!(":{name}:"))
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
}
