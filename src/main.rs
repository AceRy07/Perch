//! Perch: ekranın üst ortasında duran ince çizgi. Üstüne gelince şerit,
//! tıklayınca panel olur.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod claude;
mod quota;
mod attention;
mod battery;
mod blender;
mod capture;
mod clip;
mod code;
mod convert;
mod cover;
mod desks;
mod devices;
mod discord;
mod enforce;
#[cfg(feature = "nobetci")]
mod guard;
mod focus;
mod index;
mod island;
mod keeper;
mod lang;
mod logic;
mod mail;
mod media;
mod notion;
mod phone;
mod plan;
mod quiet;
mod recorder;
mod render;
mod report;
mod rules;
mod search;
mod settings;
mod shortcuts;
mod shelf;
mod site;
mod sound;
#[cfg(test)]
mod stress;
mod system;
mod usage;
mod vault;
mod volume;

use logic::*;
use media::Cmd;
use render::{MESSAGE_ROWS, Action, Carry, Hit, Renderer, ShelfPage, View};
use search::{Item, Kind, Results};
use shelf::Shelf;
use capture::{Got, Want};
use clip::{Clips, Data, Raw};
use enforce::Order;
use focus::Focus;
use report::{Calendar, Race, Report};
use rules::{Rules, Verdict};
use plan::{Timer, Todos};
use shortcuts::Shortcuts;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use system::Snapshot;
use volume::{Level, Volume};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::DataExchange::AddClipboardFormatListener;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{IDropTarget, OleInitialize, RegisterDragDrop, RevokeDragDrop};
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTimeAsFileTime};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, TerminateProcess};
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PWSTR, Result, w};

#[cfg(feature = "nobetci")]
#[global_allocator]
static GUARD: guard::Guard = guard::Guard;

const WM_TRACK: u32 = WM_APP + 1;
const WM_FOREGROUND: u32 = WM_APP + 2;
const WM_SYSTEM: u32 = WM_APP + 3;
const WM_BATTERY: u32 = WM_APP + 4;
const WM_SEARCH: u32 = WM_APP + 5;
const WM_DRAGOUT: u32 = WM_APP + 6;
const WM_RENDER: u32 = WM_APP + 7;
const WM_CLIP: u32 = WM_APP + 8;
const WM_CAPTURE: u32 = WM_APP + 9;
/// Erken bırakmadan önce beklenen süre ve onay için tanınan süre.
const QUIT_WAIT: u64 = 60;
const QUIT_FOR: u64 = 300;
const WM_FOCUS: u32 = WM_APP + 10;
const WM_NOTION: u32 = WM_APP + 11;
const WM_SOUND_FILE: u32 = WM_APP + 12;
const WM_SHELF: u32 = WM_APP + 13;
const WM_MAIL: u32 = WM_APP + 14;
const WM_DISCORD: u32 = WM_APP + 15;
const WM_CLAUDE: u32 = WM_APP + 16;
const DISCORD_SITE: &str = "https://discord.com/developers/applications";
/// Varsa Discord mesajları şeritte görünmez.
const DISCORD_FILE: &str = "discord-sessiz.txt";
/// Ses kanalları listelenecek Discord sunucularının kimlikleri.
const DISCORD_SERVERS_FILE: &str = "discord-sunucular.txt";
/// Sabitlenen programlar ve adresler.
const SHORTCUT_FILE: &str = "kisayollar.txt";
/// Panelde tutulan son mesajlar.
const MESSAGES: usize = 30;
/// Discord sayfası açıldıktan sonra kopyalanan gizli anahtar bu süre geçmişe alınmaz.
const SECRET_FOR: Duration = Duration::from_secs(1800);
const APP_PASSWORDS: &str = "https://myaccount.google.com/apppasswords";
/// Doğrulama kodları genelde bu kadar geçerlidir.
const CODE_FOR: Duration = Duration::from_secs(600);
const NOTION_SITE: &str = "https://app.notion.com/developers/connections";
/// Cevaplanmayan soru şeritte bu kadar kalır, sonra yeniden sorulur.
const ASK_FOR: Duration = Duration::from_secs(25);
const MESSAGE_FOR: Duration = Duration::from_secs(8);

const T_DWELL: usize = 1;
const T_POINTER: usize = 2;
const T_SECOND: usize = 3;
const T_WAVE: usize = 4;

const DWELL_MS: u32 = 120;
const POINTER_MS: u32 = 50;
/// Dalganın kare aralığı. 240 Hz'e gerek yok, akıcı görünmesi yeterli.
const WAVE_MS: u32 = 31;
/// Fare şeritten çıktıktan sonra kapanmadan önce beklenen yoklama sayısı.
const LEAVE_TICKS: u32 = 5;
/// Fare üstünde değilken kota kartı 8 saniye açık kalır.
const CARD_TICKS: u32 = 8000 / POINTER_MS;
const ANIM_SECS: f32 = 0.18;
const HOTKEY_ESC: i32 = 1;
const HOTKEY_SEARCH: i32 = 2;
const HOTKEY_QUOTA: i32 = 3;
const WM_AGAIN: u32 = WM_APP + 40;
/// Tıklama ile sürüklemeyi ayıran mesafe.
const DRAG_FROM: f32 = 7.0;
/// Oynatıcı değiştirmek için gereken kaydırma.
const SWIPE_FROM: f32 = 45.0;
/// Kurulu ama henüz açılmamış Spotify, listede bu kimlikle durur.
const SPOTIFY: &str = "spotify:";
/// Kapatma onayı bu süre içinde verilmezse geri alınır.
const CONFIRM_FOR: Duration = Duration::from_secs(4);
/// Açılan Spotify bu süre içinde hazır olmazsa beklemekten vazgeçilir.
const LAUNCH_FOR: Duration = Duration::from_secs(40);
/// Render haberi şeritte bu kadar kalır.
const NOTICE_FOR: Duration = Duration::from_secs(8);
/// Odak modu açıkken durur; bar yeniden açılınca sürsün diye.
const QUIET_FILE: &str = "odak-sessiz.txt";
const MENU_QUIT: usize = 1;
const MENU_AUTOSTART: usize = 2;

/// Raf sayfalarının arka plan işlerinden gelen haber.
enum ShelfNews {
    Phone(phone::Event),
    Convert(convert::Status),
}

/// Odak sırasında kullanıcıya sorulan şey.
enum Ask {
    Unknown { path: String, name: String },
    Stuck { exe: String, name: String },
    /// Beş dakikada bu kadar program değiştirildi.
    Distracted(usize),
    /// Biten dersin sonucu.
    Marks { id: String, title: String },
    /// Mailden gelen doğrulama kodu.
    Code { from: String, code: String },
    /// Discord'dan gelen mesaj ve ondan önce okunmadan geçenlerin sayısı.
    Message(discord::Message, usize),
}

impl Ask {
    fn lasts(&self) -> Duration {
        if matches!(self, Ask::Message(..)) { MESSAGE_FOR } else { ASK_FOR }
    }

    fn text(&self) -> String {
        match self {
            Ask::Unknown { name, .. } => format!("{name} {}", lang::t("listende yok, izin verilsin mi?")),
            Ask::Stuck { name, .. } => format!("{name} {}", lang::t("kapanmıyor. Zorla kapatılsın mı?")),
            Ask::Marks { title, .. } => format!("{title} {}", lang::t("bitti. Doğru ve yanlışını yazar mısın?")),
            Ask::Code { from, code } => format!("{from} {}: {code}", lang::t("kodu")),
            Ask::Message(m, more) => {
                let more = if *more > 0 { format!("  +{more}") } else { String::new() };
                format!("{} · {}{more}\n{}", m.author, m.place(), m.line())
            }
            Ask::Distracted(n) if lang::english() => format!("You switched apps {n} times in 5 minutes. Need a break?"),
            Ask::Distracted(n) => format!("5 dakikada {n} kez program değiştirdin, mola mı lazım?"),
        }
    }

    fn buttons(&self) -> (&'static str, &'static str) {
        match self {
            Ask::Unknown { .. } => (lang::t("İzin ver"), lang::t("Yasakla")),
            Ask::Stuck { .. } => (lang::t("Zorla kapat"), lang::t("Bırak")),
            Ask::Distracted(_) => (lang::t("Mola ver"), lang::t("Devam et")),
            Ask::Marks { .. } => (lang::t("Yaz"), lang::t("Geç")),
            Ask::Code { .. } => (lang::t("Kopyala"), lang::t("Kapat")),
            Ask::Message(..) => (lang::t("Aç"), lang::t("Kapat")),
        }
    }
}

/// Başka iş parçacığında hazırlanıp pencereye gelen sonuç.
enum Arrived {
    /// Kullanıcı kopyaladı, geçmişe eklenir.
    Copied(Data),
    /// Biz yakaladık: panoya konur, dosyası rafa gider.
    Captured(Option<(Data, String)>),
    Text(Option<String>),
}

struct Anim {
    from: Shape,
    start: Instant,
}

struct App {
    hwnd: HWND,
    renderer: Renderer,
    monitor: HMONITOR,
    mon_rect: RECT,
    mode: Mode,
    shape: Shape,
    anim: Option<Anim>,
    hits: Vec<Hit>,
    hover: Option<Action>,
    pressed: Option<Action>,
    seek_preview: Option<f64>,
    outside: u32,
    hidden: bool,
    track: Option<Track>,
    players: Vec<Player>,
    shown: Option<String>,
    /// Spotify kurulu mu; açık değilken de listede sunulur.
    has_spotify: bool,
    /// Spotify bardan açıldıysa ne zaman.
    launched: Option<Instant>,
    was_playing: bool,
    shared: Arc<Mutex<Media>>,
    media: Sender<Cmd>,
    volume: Option<Volume>,
    level: Level,
    theme: Theme,
    phase: f32,
    energy: f32,
    wave_at: Option<Instant>,
    system: Snapshot,
    system_shared: Arc<Mutex<Option<Snapshot>>>,
    system_tx: Sender<system::Cmd>,
    confirm: Option<(u64, Instant)>,
    rows: usize,
    scrolls: [usize; 5],
    blender_on: Option<bool>,
    autostart: bool,
    /// Açılışta hangi özellikler açıktı.
    started: Features,
    features_page: bool,
    feature_at: Feature,
    sound: sound::Sound,
    ticks: u32,
    /// Dalga için çizilen kare sayısı.
    frames: u32,
    batteries: Vec<Battery>,
    batteries_shared: Arc<Mutex<Vec<Battery>>>,
    battery_tx: Sender<()>,
    tab: Tab,
    skin: Skin,
    paper: [f32; 3],
    down: (f32, f32),
    swipe: f32,
    swiped_at: Instant,
    /// Sürüklenen pencere ve farenin yeri.
    carry: Option<(system::Win, (f32, f32))>,
    query: String,
    items: Vec<Item>,
    results: Results,
    results_shared: Arc<Mutex<Results>>,
    search_tx: Sender<search::Cmd>,
    selected: usize,
    scroll: usize,
    hotkey: bool,
    /// Arama açılmadan önce kullanılan pencere; Esc ile ona dönülür.
    back_to: HWND,
    usage: Arc<Mutex<usage::Log>>,
    week: bool,
    shelf: Shelf,
    moving: bool,
    shelf_page: ShelfPage,
    shelf_news: Arc<Mutex<Vec<ShelfNews>>>,
    server: Option<phone::Server>,
    phone: phone::Status,
    phone_skip: Vec<String>,
    converter: convert::Converter,
    convert_pick: String,
    link: String,
    convert: Option<convert::Status>,
    drop_over: bool,
    clips: Clips,
    /// Arka planda hazırlanan görüntüler ve hazır haberler.
    arrived: Arc<Mutex<Vec<Arrived>>>,
    timer: Timer,
    todos: Todos,
    picked: Vec<[u8; 3]>,
    typed: String,
    typing: bool,
    focus: Focus,
    draft: String,
    editing: Option<usize>,
    rules: Rules,
    rules_open: bool,
    site: site::Site,
    /// Bırakma isteğinin anı ve "artık bırakabilirsin" denip denmediği.
    quitting: Option<(Instant, bool)>,
    skipping: bool,
    /// Açık raporun günü.
    report_day: Option<i64>,
    calendar_open: bool,
    island_open: bool,
    notion: notion::Status,
    notion_shared: Arc<Mutex<notion::Status>>,
    notion_tx: Sender<notion::Cmd>,
    notion_open: bool,
    mail: mail::Mail,
    mail_status: mail::Status,
    mail_news: Arc<Mutex<Vec<mail::News>>>,
    mail_open: bool,
    code: Option<(String, Instant)>,
    discord: discord::Discord,
    discord_status: discord::Status,
    discord_news: Arc<Mutex<Vec<discord::News>>>,
    /// Kullanıcı profil resimleri, yalnızca bellekte.
    discord_avatars: HashMap<String, Arc<cover::Cover>>,
    /// Ses kanalları gösterilen sunucu kimlikleri.
    discord_servers: Vec<String>,
    /// Ses kanalındayken kanal listesi mi açık.
    discord_channels: bool,
    /// Sunucu seçme alt sayfası açık mı.
    discord_servers_open: bool,
    /// Kanal veya sunucu listesinin kaydırma konumu.
    discord_scroll: usize,
    /// Son mesajlar ve geldikleri saat; yenisi başta, yalnızca bellekte.
    messages: Vec<(discord::Message, u32)>,
    unread: bool,
    shortcuts: Shortcuts,
    claude: Vec<claude::Account>,
    claude_news: Arc<Mutex<Option<Vec<claude::Account>>>>,
    claude_open: bool,
    quota: Vec<quota::Quota>,
    quota_news: Arc<Mutex<Option<Vec<quota::Quota>>>>,
    quota_asked: Option<Instant>,
    message_popups: bool,
    /// Yarım kalan formdaki uygulama kimliği; panel kapanınca silinmesin.
    discord_id: String,
    discord_site: Option<Instant>,
    /// Sonucu yazılan ders: kimliği ve adı.
    marking: Option<(String, String)>,
    form: [String; 4],
    form_at: usize,
    attention: attention::Attention,
    /// Yarışta geride miydi; öne geçince bir kez kutlanır.
    behind: bool,
    quiet_mode: bool,
    order: Order,
    order_tx: Sender<Order>,
    enforced: Arc<Mutex<Vec<enforce::Event>>>,
    /// Bekleyen sorular; ilki şeritte, göründüğü an yanında.
    asks: Vec<(Ask, Option<Instant>)>,
    /// Son kapatılan program ve bu oturumda kaç kez kapatıldığı.
    blocked: Vec<(String, u32)>,
    effect: Effect,
    tones: [[f32; 3]; 2],
    tones_to: [[f32; 3]; 2],
    levels: [f32; LEVELS],
    loud: f32,
    render: blender::Status,
    render_shared: Arc<Mutex<Vec<blender::Status>>>,
    /// Haber ve ne zamandan beri göründüğü; tam ekran açıkken bekler.
    notice: Option<(String, Option<Instant>)>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Windows, biz bir çağrının ortasındayken de mesaj gönderebilir; o durumda atlarız.
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

fn now() -> i64 {
    let t = unsafe { GetSystemTimeAsFileTime() };
    ((t.dwHighDateTime as i64) << 32) | t.dwLowDateTime as i64
}

fn animations_enabled() -> bool {
    let mut on = BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    on.as_bool()
}

fn primary_monitor() -> (HMONITOR, RECT, f32) {
    unsafe {
        let m = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(m, &mut info);
        let (mut x, mut y) = (96, 96);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        (m, info.rcMonitor, x as f32 / 96.0)
    }
}

impl App {
    fn redraw(&mut self) {
        self.paint(false);
    }

    fn paint(&mut self, music_only: bool) {
        let fade = match &self.anim {
            Some(a) => ((a.start.elapsed().as_secs_f32() / ANIM_SECS - 0.35) / 0.65).clamp(0.0, 1.0),
            None => 1.0,
        };
        let pos = self.seek_preview.or(self.track.as_ref().map(|t| t.position_at(now()))).unwrap_or(0.0);
        let usage = self.usage.lock().unwrap();
        let report = self.report_day.map(|day| Report::new(&self.focus.history, &self.focus.marks, usage.sites(day), day));
        let (now, today) = (blender::now(), usage::today());
        let focus = self.tab == Tab::Focus;
        let worked_today = if focus { self.focus.worked_today(now, today) } else { 0 };
        let race = if focus { Race::new(&self.focus.history, worked_today, now, today) } else { None };
        let sites = if focus { usage.sites(today) } else { Vec::new() };
        let island = self.island_open.then(|| island::Island::new(&self.focus.history, self.focus.live(now)));
        let calendar = self.calendar_open.then(|| Calendar::new(&self.focus.history, worked_today, today));
        let unlisted = if self.rules_open { self.unlisted() } else { Vec::new() };
        let shown = self.asks.first().filter(|a| a.1.is_some());
        let ask = shown.map(|a| (a.0.text(), a.0.buttons()));
        let ask_face = shown.and_then(|a| match &a.0 {
            Ask::Message(m, _) => Some((m.author_id.as_str(), m.author.as_str())),
            _ => None,
        });
        let blocked = self.blocked.first().map(|(name, n)| format!("{name} {} · {n}", lang::t("kapatıldı")));
        let clips = if self.tab == Tab::Clips { self.clips.shown() } else { Vec::new() };
        let view = View {
            shape: self.shape,
            mode: self.mode,
            fade,
            track: self.track.as_ref(),
            pos,
            volume: self.level,
            hover: self.hover,
            theme: self.theme,
            phase: self.phase,
            energy: self.energy,
            system: &self.system,
            confirm: self.confirm.map(|c| c.0),
            rows: self.rows,
            scrolls: self.scrolls,
            blender_on: self.blender_on,
            autostart: self.autostart,
            features_page: self.features_page,
            feature_at: self.feature_at,
            restart: settings::features().needs_restart(self.started),
            sound: &self.sound,
            batteries: &self.batteries,
            tab: self.tab,
            skin: self.skin,
            paper: self.paper,
            players: &self.players,
            shown: self.shown.as_deref(),
            swipe: self.swipe,
            carry: self.carry.as_ref().map(|(win, at)| Carry { win, at: *at, over: self.column_at(at.0, at.1) }),
            query: &self.query,
            items: &self.items,
            results: &self.results,
            selected: self.selected,
            scroll: self.scroll,
            hotkey: self.hotkey,
            usage: &usage,
            today: usage::today(),
            week: self.week,
            shelf: &self.shelf.items,
            moving: self.moving,
            shelf_page: self.shelf_page,
            phone_url: self.server.as_ref().map_or("", |s| s.url.as_str()),
            phone: &self.phone,
            phone_skip: &self.phone_skip,
            convert_pick: &self.convert_pick,
            link: &self.link,
            convert: self.convert.as_ref(),
            drop_over: self.drop_over,
            clips: &clips,
            timer: &self.timer,
            picked: &self.picked,
            todos: &self.todos.0,
            typed: &self.typed,
            typing: self.typing,
            focus: &self.focus,
            draft: &self.draft,
            editing: self.editing,
            rules: &self.rules,
            rules_open: self.rules_open,
            unlisted: &unlisted,
            quiet_mode: self.quiet_mode,
            skipping: self.skipping,
            quitting: self.quitting.map(|q| QUIT_WAIT.saturating_sub(q.0.elapsed().as_secs()) as u32),
            report: report.as_ref(),
            marking: self.marking.as_ref().map(|m| m.1.as_str()),
            notion: &self.notion,
            notion_open: self.notion_open,
            mail: &self.mail_status,
            mail_open: self.mail_open,
            code: self.code.as_ref().filter(|c| c.1.elapsed() < CODE_FOR).map(|c| c.0.as_str()),
            discord: &self.discord_status,
            discord_avatars: &self.discord_avatars,
            discord_servers: &self.discord_servers,
            discord_channels: self.discord_channels,
            discord_servers_open: self.discord_servers_open,
            discord_scroll: self.discord_scroll,
            messages: &self.messages,
            unread: self.unread,
            shortcuts: &self.shortcuts.0,
            claude: &self.claude,
            claude_open: self.claude_open,
            quota: &self.quota,
            message_popups: self.message_popups,
            form: &self.form,
            form_at: self.form_at,
            calendar: calendar.as_ref(),
            island: island.as_ref(),
            race,
            worked_today,
            top_site: sites.first().filter(|s| s.1 >= 60).map(|s| (s.0.as_str(), s.1)),
            blocked: blocked.as_deref(),
            ask: ask.as_ref().map(|(text, (yes, no))| (text.as_str(), *yes, *no)),
            ask_face,
            clock: plan::second_of_day(),
            effect: self.effect,
            tones: self.tones,
            levels: &self.levels,
            render: self.render.job.as_ref(),
            work: self.render.work.as_ref(),
            now: blender::now(),
            notice: self.notice.as_ref().filter(|n| n.1.is_some()).map(|n| n.0.as_str()),
        };
        if music_only {
            if let Ok(whole) = self.renderer.animate(&view, self.frames) {
                let _ = self.renderer.present(self.hwnd, !whole);
            }
        } else if let Ok(hits) = self.renderer.draw(&view) {
            self.hits = hits;
            let _ = self.renderer.present(self.hwnd, false);
        }
    }

    /// Animasyonun bir karesi.
    fn frame(&mut self) {
        let Some(a) = &self.anim else { return };
        let t = a.start.elapsed().as_secs_f32() / ANIM_SECS;
        self.shape = Shape::lerp(a.from, self.mode.shape(self.rows), ease_out(t));
        if t >= 1.0 {
            self.anim = None;
        }
        self.step_wave();
        self.redraw();
    }

    /// Dalga yalnızca bar açıkken ve müzik çalarken zamanlayıcı kullanır.
    fn update_wave(&mut self) {
        let playing = self.track.as_ref().is_some_and(|t| t.playing);
        let seen = self.mode == Mode::Strip || (self.mode == Mode::Panel && self.tab == Tab::Home);
        // Ada açıkken müzik çalmasa da deniz ve bulutlar oynar.
        let run = (seen || self.island_open) && animations_enabled() && (playing || self.energy > 0.01 || self.island_open);
        if run == self.wave_at.is_some() {
            return;
        }
        unsafe {
            if run {
                self.wave_at = Some(Instant::now());
                SetTimer(Some(self.hwnd), T_WAVE, WAVE_MS, None);
            } else {
                self.wave_at = None;
                self.energy = 0.0;
                self.levels = [0.0; LEVELS];
                self.tones = self.tones_to;
                let _ = KillTimer(Some(self.hwnd), T_WAVE);
            }
        }
    }

    fn step_wave(&mut self) {
        let Some(last) = self.wave_at else { return };
        // Bilgisayar takılırsa dalga sıçramasın.
        let dt = last.elapsed().as_secs_f32().min(0.1);
        self.wave_at = Some(Instant::now());
        let target = if self.track.as_ref().is_some_and(|t| t.playing) {
            // Alt sınır: sessiz geçişlerde de çaldığı belli olsun.
            let peak = self.volume.as_ref().map_or(0.0, |v| v.peak());
            0.18 + 0.82 * relative_level(peak, &mut self.loud, dt)
        } else {
            0.0
        };
        self.energy = smooth_level(self.energy, target, dt);
        self.frames = self.frames.wrapping_add(1);
        self.levels.rotate_right(1);
        self.levels[0] = self.energy;
        for (now, to) in self.tones.iter_mut().flatten().zip(self.tones_to.iter().flatten()) {
            *now += (to - *now) * (dt * 2.5).min(1.0);
        }
        self.phase = (self.phase + dt * 4.5) % (std::f32::consts::TAU * 1000.0);
        self.update_wave();
    }

    fn go(&mut self, mode: Mode) {
        if mode == self.mode {
            return;
        }
        unsafe {
            let esc = |m: Mode| matches!(m, Mode::Panel | Mode::Card);
            if esc(mode) && !esc(self.mode) {
                let _ = RegisterHotKey(Some(self.hwnd), HOTKEY_ESC, HOT_KEY_MODIFIERS(0), VK_ESCAPE.0 as u32);
            } else if !esc(mode) && esc(self.mode) {
                let _ = UnregisterHotKey(Some(self.hwnd), HOTKEY_ESC);
            }
            if mode == Mode::Line {
                let _ = KillTimer(Some(self.hwnd), T_POINTER);
                self.volume = None;
                self.pressed = None;
                self.seek_preview = None;
            } else {
                SetTimer(Some(self.hwnd), T_POINTER, POINTER_MS, None);
            }
        }
        if self.mode == Mode::Line {
            self.renderer.drop_backdrop();
            let mut r = RECT::default();
            if self.skin == Skin::Glass && unsafe { GetWindowRect(self.hwnd, &mut r) }.is_ok() {
                self.renderer.capture_backdrop(r.left, r.top);
            }
        }
        if self.mode == Mode::Panel {
            self.leave_search();
            self.close_pages();
            self.tab = Tab::Home;
        }
        // Panel kapanırken: ayar değiştiyse bar kendini yeniden açar.
        if mode == Mode::Line && settings::features().needs_restart(self.started) {
            unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_AGAIN, WPARAM(0), LPARAM(0));
            }
        }
        self.carry = None;
        self.swipe = 0.0;
        self.mode = mode;
        self.hover = None;
        self.outside = 0;
        self.confirm = None;
        self.scrolls = [0; 5];
        if mode != Mode::Line {
            // Şeritteyken iste ki panel açılınca liste hazır olsun.
            let _ = self.system_tx.send(system::Cmd::Refresh);
            let _ = self.battery_tx.send(());
            // Kulaklık takılıp çıkarılmış olabilir, her açılışta yeniden bağlan.
            self.volume = Volume::open().ok();
            self.read_volume();
        }
        self.update_wave();
        self.morph();
    }

    fn set_tab(&mut self, tab: Tab) {
        if !settings::features().shows(tab) {
            return;
        }
        if self.mode != Mode::Panel {
            self.go(Mode::Panel);
        }
        if self.tab == tab {
            return;
        }
        self.leave_search();
        self.close_pages();
        self.tab = tab;
        self.scroll = 0;
        self.hover = None;
        match tab {
            Tab::Discord => {
                self.unread = false;
                self.form[0] = self.discord_id.clone();
                self.discord.send(discord::Cmd::Refresh);
            }
            Tab::Apps => self.read_claude(),
            Tab::Search => {
                self.query.clear();
                self.items.clear();
                self.results = Results::default();
                (self.selected, self.scroll) = (0, 0);
                let _ = self.search_tx.send(search::Cmd::Open);
                self.take_keyboard();
            }
            Tab::Shelf if self.shelf.forget_missing() => self.shelf.save(),
            Tab::Look => {
                self.blender_on = blender::available().then(blender::installed);
                self.autostart = starts_with_windows();
            }
            _ => {}
        }
        self.update_wave();
        if self.anim.is_none() {
            self.redraw();
        }
    }

    /// Yazabilmek için klavye bara geçer; iş bitince eski pencereye döner.
    fn take_keyboard(&mut self) {
        unsafe {
            self.back_to = GetForegroundWindow();
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(Some(self.hwnd));
        }
    }

    fn give_keyboard_back(&mut self) {
        unsafe {
            if GetForegroundWindow() == self.hwnd && !self.back_to.is_invalid() {
                let _ = SetForegroundWindow(self.back_to);
            }
        }
        self.back_to = HWND::default();
    }

    fn leave_search(&mut self) {
        if self.tab == Tab::Search {
            let _ = self.search_tx.send(search::Cmd::Close);
            self.give_keyboard_back();
        } else if std::mem::take(&mut self.typing) {
            self.give_keyboard_back();
        }
        self.stop_editing();
    }

    /// Görevlerin sırası değişince düzenleme yanlış göreve yazmasın.
    fn stop_editing(&mut self) {
        if self.editing.take().is_some() {
            self.draft.clear();
        }
    }

    /// Yazılan metin: arama kutusu veya yapılacaklar.
    fn field(&mut self) -> Option<&mut String> {
        match self.tab {
            Tab::Search => Some(&mut self.query),
            Tab::Tools if self.typing => Some(&mut self.typed),
            Tab::Focus | Tab::Clips | Tab::Discord if self.typing && self.form_open() => Some(&mut self.form[self.form_at]),
            Tab::Focus if self.typing => Some(&mut self.draft),
            _ => None,
        }
    }

    fn on_arrived(&mut self) {
        recorder::step("pano");
        let arrived = std::mem::take(&mut *self.arrived.lock().unwrap());
        for a in arrived {
            match a {
                Arrived::Copied(data) => self.clips.push(data),
                Arrived::Captured(Some((data, path))) => {
                    clip::write(self.hwnd, &data);
                    self.clips.push(data);
                    self.shelf.add(vec![path]);
                    self.shelf.save();
                    self.tell(lang::t("Görüntü kopyalandı ve rafa kondu").into());
                }
                Arrived::Captured(None) => self.tell(lang::t("Görüntü alınamadı").into()),
                Arrived::Text(Some(text)) => {
                    let short = one_line(&text);
                    self.copy_text(text);
                    self.tell(format!("{}: {short}", lang::t("Yazı kopyalandı")));
                }
                Arrived::Text(None) => self.tell(lang::t("Yazı bulunamadı").into()),
            }
        }
        if self.tab == Tab::Clips && self.anim.is_none() {
            self.redraw();
        }
    }

    fn copy_text(&mut self, text: String) {
        let data = Data::Text(text);
        clip::write(self.hwnd, &data);
        self.clips.push(data);
    }

    fn tell(&mut self, text: String) {
        self.notice = Some((text, None));
        self.show_notice();
    }

    fn on_clipboard(&mut self) {
        if !settings::features().on(Feature::Clips) {
            return;
        }
        recorder::step("pano-oku");
        match clip::read(self.hwnd) {
            Some(Raw::Ready(data)) => {
                let site = self.discord_site.is_some_and(|at| at.elapsed() < SECRET_FOR);
                if site && matches!(&data, Data::Text(t) if discord::is_secret(t)) {
                    return;
                }
                self.clips.push(data);
                if self.tab == Tab::Clips && self.anim.is_none() {
                    self.redraw();
                }
            }
            Some(Raw::Bitmap(dib)) => self.later(move || clip::from_bitmap(&dib).map(Arrived::Copied)),
            None => {}
        }
    }

    /// İşi ayrı iş parçacığında yapar, sonucu pencereye getirir.
    fn later(&self, work: impl FnOnce() -> Option<Arrived> + Send + 'static) {
        let (slot, target) = (self.arrived.clone(), self.hwnd.0 as isize);
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            if let Some(a) = work() {
                slot.lock().unwrap().push(a);
                let _ = PostMessageW(Some(HWND(target as *mut _)), WM_CLIP, WPARAM(0), LPARAM(0));
            }
        });
    }

    fn on_captured(&mut self, want: Want, got: Option<Got>) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        match got {
            Some(Got::Color(c)) => {
                self.picked.retain(|p| *p != c);
                self.picked.insert(0, c);
                self.picked.truncate(6);
                self.copy_text(capture::color_code(c));
                self.tell(format!("{}: {}", lang::t("Renk kopyalandı"), capture::color_code(c)));
            }
            Some(Got::Area(px, w, h)) if want == Want::Text => self.later(move || {
                let text = capture::read_text(&px, w, h).ok().filter(|t| !t.trim().is_empty());
                Some(Arrived::Text(text))
            }),
            Some(Got::Area(px, w, h)) => self.later(move || Some(Arrived::Captured(save_capture(&px, w, h)))),
            None => {}
        }
    }

    /// Seçileni panoya koyar ve kullanıcının penceresine yapıştırır.
    fn paste(&mut self, id: u64) {
        let Some(data) = self.clips.get(id).map(|c| c.data.clone()) else { return };
        if clip::write(self.hwnd, &data) {
            self.clips.push(data);
            self.go(Mode::Line);
            press_paste();
        }
    }

    fn report_on(&self, day: i64) -> Report {
        Report::new(&self.focus.history, &self.focus.marks, self.usage.lock().unwrap().sites(day), day)
    }

    /// Telefona açık olan dosyalar.
    fn phone_files(&self) -> Vec<String> {
        let sent = |p: &&String| !self.phone_skip.contains(p) && std::path::Path::new(p).is_file();
        self.shelf.items.iter().filter(sent).cloned().collect()
    }

    fn open_phone(&mut self) {
        let (slot, target) = (self.shelf_news.clone(), self.hwnd.0 as isize);
        self.phone = Default::default();
        self.server = phone::Server::start(self.phone_files(), move |event| {
            slot.lock().unwrap().push(ShelfNews::Phone(event));
            unsafe {
                let _ = PostMessageW(Some(HWND(target as *mut _)), WM_SHELF, WPARAM(0), LPARAM(0));
            }
        });
    }

    fn on_shelf_news(&mut self) {
        let news = std::mem::take(&mut *self.shelf_news.lock().unwrap());
        for n in news {
            match n {
                // Kapatılan sunucunun son haberi yenisini etkilemesin.
                ShelfNews::Phone(phone::Event::Status(s)) if self.server.is_some() => {
                    if s.over {
                        self.server = None;
                    }
                    self.phone = s;
                }
                ShelfNews::Phone(phone::Event::Status(_)) => {}
                ShelfNews::Phone(phone::Event::Got(path)) => {
                    self.tell(format!("{}: {}", lang::t("Telefondan geldi"), phone::file_name(&path)));
                    // Az önce telefondan gelen geri gönderilenlere girmesin.
                    self.phone_skip.push(path.clone());
                    self.keep_on_shelf(path);
                }
                ShelfNews::Convert(s) => {
                    if let convert::State::Done(path) = &s.state {
                        self.tell(format!("{}: {}", lang::t("Hazır"), phone::file_name(path)));
                        self.keep_on_shelf(path.clone());
                    }
                    self.convert = Some(s);
                }
            }
        }
        if self.tab == Tab::Shelf && self.anim.is_none() {
            self.redraw();
        }
    }

    fn keep_on_shelf(&mut self, path: String) {
        self.shelf.add(vec![path]);
        self.shelf.save();
        self.share_shelf();
    }

    fn share_shelf(&self) {
        if let Some(s) = &self.server {
            s.set_files(self.phone_files());
        }
    }

    /// Odak sekmesinin alt sayfaları. Yazılanlar, anahtar dahil, silinir.
    fn close_pages(&mut self) {
        self.skipping = false;
        self.rules_open = false;
        self.report_day = None;
        self.calendar_open = false;
        self.island_open = false;
        self.features_page = false;
        self.discord_channels = false;
        self.discord_servers_open = false;
        self.discord_scroll = 0;
        self.claude_open = false;
        // Telefon aktarımı panel kapansa da sürer, yalnızca sayfadan çıkılır.
        self.shelf_page = ShelfPage::Files;
        self.close_form();
    }

    fn close_form(&mut self) {
        if self.tab == Tab::Discord && self.form_open() {
            self.discord_id = std::mem::take(&mut self.form[0]);
        }
        self.notion_open = false;
        self.mail_open = false;
        self.marking = None;
        self.form = Default::default();
        self.form_at = 0;
    }

    fn form_open(&self) -> bool {
        match self.tab {
            Tab::Focus => self.marking.is_some() || (self.notion_open && !self.notion.connected),
            Tab::Clips => self.mail_open && self.mail_status.address.is_empty(),
            Tab::Discord => !self.discord_status.linked(),
            _ => false,
        }
    }

    fn open_marks(&mut self, id: String, title: String) {
        self.set_tab(Tab::Focus);
        self.close_form();
        let m = self.focus.marks.get(&id).cloned().unwrap_or_default();
        let n = |v: Option<u32>| v.map_or(String::new(), |v| v.to_string());
        self.form = [n(m.right), n(m.wrong), n(m.blank), m.note];
        self.marking = Some((id, title));
        self.write_form(0);
        if self.anim.is_none() {
            self.redraw();
        }
    }

    /// Klavyeyi formun kutusuna verir.
    fn write_form(&mut self, i: usize) {
        self.form_at = i;
        if !std::mem::replace(&mut self.typing, true) {
            self.take_keyboard();
        }
    }

    fn save_marks(&mut self) {
        let Some((id, _)) = self.marking.clone() else { return };
        let n = |s: &String| s.trim().parse::<u32>().ok().filter(|n| *n < 10_000);
        let [a, b, c, note] = &self.form;
        let marks = focus::Marks { right: n(a), wrong: n(b), blank: n(c), note: note.trim().to_string() };
        self.focus.set_marks(&id, marks);
        self.send_to_notion();
        self.leave_search();
        self.close_form();
        self.go(Mode::Line);
        self.tell(lang::t("Sonuç kaydedildi").into());
    }

    fn connect_notion(&mut self) {
        let [key, link, ..] = self.form.clone();
        self.notion = notion::Status { busy: true, ..Default::default() };
        let _ = self.notion_tx.send(notion::Cmd::Connect { key, link });
        self.redraw();
    }

    fn connect_mail(&mut self) {
        let [address, password, ..] = self.form.clone();
        self.mail_status = mail::Status { busy: true, ..Default::default() };
        self.mail.send(mail::Cmd::Connect { address, password });
        self.redraw();
    }

    fn on_mail(&mut self) {
        let news = std::mem::take(&mut *self.mail_news.lock().unwrap());
        for n in news {
            match n {
                mail::News::Status(s) => {
                    if !s.address.is_empty() && self.mail_open && self.mail_status.address.is_empty() {
                        // Şifre artık kasada, ekrandaki kopyası gitsin.
                        self.leave_search();
                        self.form = Default::default();
                    }
                    if s == mail::Status::default() {
                        self.code = None;
                    }
                    self.mail_status = s;
                }
                mail::News::Code { from, code } => {
                    self.code = Some((code.clone(), Instant::now()));
                    // Yenisi eskisini geçersiz kılar.
                    self.asks.retain(|a| !matches!(a.0, Ask::Code { .. }));
                    self.asks.insert(0, (Ask::Code { from, code }, None));
                    self.show_ask();
                }
            }
        }
        if self.tab == Tab::Clips && self.anim.is_none() {
            self.redraw();
        }
    }

    fn connect_discord(&mut self) {
        let [id, secret, ..] = self.form.clone();
        self.discord_status = discord::Status { phase: discord::Phase::Busy, ..Default::default() };
        self.discord.send(discord::Cmd::Connect { id, secret });
        self.redraw();
    }

    fn on_discord(&mut self) {
        use discord::Phase;
        let news = std::mem::take(&mut *self.discord_news.lock().unwrap());
        for n in news {
            match n {
                discord::News::Status(s) => {
                    let was = std::mem::replace(&mut self.discord_status, s);
                    let s = &self.discord_status;
                    let trying = matches!(was.phase, Phase::Busy | Phase::Asking);
                    if s.linked() && !was.linked() {
                        // Gizli anahtar artık kasada, ekrandaki kopyası gitsin.
                        self.discord_id.clear();
                        if self.tab == Tab::Discord {
                            self.leave_search();
                            self.form = Default::default();
                        }
                    }
                    if self.discord_status.phase == Phase::Off {
                        self.messages.clear();
                        self.unread = false;
                        self.discord_avatars.clear();
                        self.discord_channels = false;
                        self.discord_servers_open = false;
                        self.discord_scroll = 0;
                    }
                    // İzin Discord penceresinde verilir; o sırada panel kapanmış olur.
                    if trying && self.mode != Mode::Panel {
                        match self.discord_status.phase {
                            Phase::On => self.tell(lang::t("Discord bağlandı").into()),
                            Phase::Off | Phase::Lapsed => self.tell(lang::t("Discord bağlanamadı, nedeni Discord sayfasında").into()),
                            _ => {}
                        }
                    }
                }
                discord::News::Message(m) => self.on_message(m),
                discord::News::Avatar(id, cover) => {
                    self.discord_avatars.insert(id, cover);
                }
            }
        }
        if self.anim.is_none() && (self.mode == Mode::Strip || (self.mode == Mode::Panel && self.tab == Tab::Discord)) {
            self.redraw();
        }
    }

    fn on_message(&mut self, m: discord::Message) {
        self.messages.insert(0, (m.clone(), plan::second_of_day()));
        self.messages.truncate(MESSAGES);
        let reading = self.mode == Mode::Panel && self.tab == Tab::Discord;
        if reading && self.scroll > 0 {
            // Okunan satır yerinde kalsın.
            self.scroll = (self.scroll + 1).min(last_scroll(self.messages.len(), MESSAGE_ROWS));
        }
        self.unread |= !reading;
        let quiet = self.focus.working() || self.quiet_mode || !self.message_popups;
        // Derste, tam ekranda ve bar kullanılırken yalnızca listeye girer.
        if quiet || self.hidden || self.mode == Mode::Panel {
            return;
        }
        let more = match self.asks.first() {
            Some((Ask::Message(old, n), _)) if old.channel_id == m.channel_id => n + 1,
            Some((Ask::Message(..), _)) | None => 0,
            // Cevap bekleyen bir soru var, önüne geçilmez.
            Some(_) => return,
        };
        self.asks.retain(|a| !matches!(a.0, Ask::Message(..)));
        self.asks.push((Ask::Message(m, more), None));
        self.show_ask();
    }

    fn open_message(&mut self, m: &discord::Message) {
        if let Some(link) = m.link() {
            search::open(&link);
        }
    }

    fn copy_code(&mut self) {
        let Some((code, _)) = self.code.clone().filter(|c| c.1.elapsed() < CODE_FOR) else { return };
        clip::write_secret(self.hwnd, &code);
        self.tell(lang::t("Kod kopyalandı").into());
    }

    /// Bağlı değilse yalnızca elde tutulur, hiçbir yere gitmez.
    fn send_to_notion(&self) {
        let _ = self.notion_tx.send(notion::Cmd::Sync(self.focus.entries()));
    }

    fn on_notion(&mut self) {
        let new = self.notion_shared.lock().unwrap().clone();
        if new.connected && !self.notion.connected && self.notion_open {
            // Anahtar artık kasada, ekrandaki kopyası gitsin.
            self.leave_search();
            self.form = Default::default();
        }
        self.notion = new;
        if self.tab == Tab::Focus && self.anim.is_none() {
            self.redraw();
        }
    }

    /// Biten derste soru çözüldüyse sonucunu sorar; video dersinde sormaz.
    fn ask_marks(&mut self) {
        let Some(r) = self.focus.history.last() else { return };
        let video = r.title.to_lowercase().contains("video");
        if !r.rest && !video && r.outcome == focus::Outcome::Done && r.worked >= 60 {
            self.asks.push((Ask::Marks { id: r.id(), title: r.title.clone() }, None));
        }
    }

    /// Ders sırasında geriden gelip öne geçince haber verir.
    fn check_race(&mut self) {
        let (now, today) = (blender::now(), usage::today());
        if !self.focus.working() {
            return;
        }
        let worked = self.focus.worked_today(now, today);
        let Some(race) = Race::new(&self.focus.history, worked, now, today) else { return };
        match race.ahead() {
            Some(false) => self.behind = true,
            Some(true) if std::mem::take(&mut self.behind) => {
                let text = if race.average { lang::t("Ortalamanı geçtin!") } else { lang::t("Dünü geçtin!") };
                self.tell(text.into());
            }
            _ => {}
        }
    }

    /// Öne başka bir program geldi.
    fn on_switch(&mut self) {
        if !self.focus.working() {
            return self.attention.reset();
        }
        let Some((_, path)) = usage::front_window() else { return };
        if let Some(n) = self.attention.seen(&rules::exe_of(&path), blender::now()) {
            self.asks.push((Ask::Distracted(n), None));
            self.show_ask();
        }
    }

    /// Bekleme bitince haber verir; onay uzun süre gelmezse istek düşer.
    fn check_quitting(&mut self) {
        let Some((at, told)) = self.quitting else { return };
        let waited = at.elapsed().as_secs();
        if !self.focus.on() || waited > QUIT_WAIT + QUIT_FOR {
            self.quitting = None;
        } else if waited >= QUIT_WAIT && !told {
            self.quitting = Some((at, true));
            if self.mode != Mode::Panel {
                self.tell(lang::t("Artık bırakabilirsin").into());
            }
        }
    }

    /// Açık olup hiçbir listede olmayan programlar.
    fn unlisted(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for w in self.system.desktops.iter().flat_map(|d| &d.windows) {
            let exe = rules::exe_of(&w.path);
            let known = self.rules.of(&exe).is_some() || out.iter().any(|p| rules::exe_of(p) == exe);
            if !known && !rules::protected(&w.path) {
                out.push(w.path.clone());
            }
        }
        out
    }

    /// Şu anki duruma göre ne yasak, bildirimler susacak mı.
    fn sync_order(&mut self) {
        let working = self.focus.working();
        let order = Order {
            quiet: working || self.quiet_mode,
            rules: working.then(|| self.rules.clone()),
            rendering: self.render.job.is_some() || self.render.work.as_ref().is_some_and(|w| w.ended.is_none()),
        };
        if !working {
            self.asks.retain(|a| matches!(a.0, Ask::Marks { .. } | Ask::Code { .. } | Ask::Message(..)));
        }
        usage::LESSON.store(working, std::sync::atomic::Ordering::Relaxed);
        self.site.publish(self.focus.lesson().map(|(end, task)| (end, self.rules.name.as_str(), task)));
        if order != self.order {
            self.order = order.clone();
            let _ = self.order_tx.send(order);
        }
    }

    fn on_enforced(&mut self) {
        let events = std::mem::take(&mut *self.enforced.lock().unwrap());
        for e in events {
            // Bitişten hemen önce yola çıkmış haberler geçersizdir.
            if !self.focus.working() && e != enforce::Event::NotQuiet {
                continue;
            }
            match e {
                enforce::Event::Closed(name) => {
                    let n = self.blocked.iter().position(|b| b.0 == name).map_or(0, |i| self.blocked.remove(i).1);
                    self.tell(format!("{name} {}", lang::t("kapatıldı")));
                    self.blocked.insert(0, (name, n + 1));
                }
                enforce::Event::Stuck { exe, name } => self.asks.push((Ask::Stuck { exe, name }, None)),
                enforce::Event::Unknown { path, name } => {
                    let same = |a: &(Ask, _)| matches!(&a.0, Ask::Unknown { path: p, .. } if *p == path);
                    if !self.asks.iter().any(same) {
                        self.asks.push((Ask::Unknown { path, name }, None));
                    }
                }
                enforce::Event::Site(site) => self.tell(format!("{site} {}", lang::t("açık. Derse dön!"))),
                enforce::Event::NotQuiet => self.tell(lang::t("Bildirimler susturulamadı").into()),
            }
        }
        self.show_ask();
        if self.anim.is_none() {
            self.redraw();
        }
    }

    /// Sıradaki soruyu şeritte açar; tam ekran oyunda bile görünür.
    fn show_ask(&mut self) {
        if let Some((ask, Some(at))) = self.asks.first()
            && at.elapsed() > ask.lasts()
        {
            self.asks.remove(0);
        }
        let busy = self.notice.is_some();
        let Some((ask, at @ None)) = self.asks.first_mut() else { return };
        // Sonuç sorusu acele değildir, "sıradaki" haberi okunduktan sonra gelir.
        if self.mode == Mode::Panel || (busy && matches!(ask, Ask::Marks { .. })) {
            return;
        }
        *at = Some(Instant::now());
        // Mesajın sesini Discord zaten çalar.
        let silent = matches!(ask, Ask::Message(..));
        self.check_fullscreen();
        if !silent {
            self.sound.play();
        }
        if self.mode == Mode::Line {
            self.go(Mode::Strip);
        }
        self.redraw();
    }

    fn answer(&mut self, yes: bool) {
        if self.asks.is_empty() {
            return;
        }
        match (self.asks.remove(0).0, yes) {
            (Ask::Unknown { path, .. }, _) => {
                self.rules.set(&path, if yes { Verdict::Allow } else { Verdict::Block });
            }
            (Ask::Stuck { exe, .. }, true) => self.rules.force(&exe),
            (Ask::Distracted(_), true) => {
                self.focus.take_break(blender::now());
                self.focus.save_session();
            }
            (Ask::Marks { id, title }, true) => return self.open_marks(id, title),
            (Ask::Code { .. }, true) => self.copy_code(),
            (Ask::Message(m, _), true) => {
                self.unread = false;
                self.open_message(&m);
            }
            (Ask::Message(..), false) => {}
            (Ask::Stuck { .. } | Ask::Distracted(_) | Ask::Marks { .. } | Ask::Code { .. }, false) => {}
        }
        self.sync_order();
        self.show_ask();
    }

    fn on_focus(&mut self, event: Option<focus::Event>) {
        self.skipping = false;
        self.check_quitting();
        self.check_race();
        self.sync_order();
        self.focus.save_session();
        if matches!(event, Some(focus::Event::Next(..) | focus::Event::Finished)) {
            self.ask_marks();
        }
        self.send_to_notion();
        if self.editing.is_some_and(|i| !self.focus.free(i)) {
            self.stop_editing();
        }
        match event {
            Some(focus::Event::Next(_, to)) => {
                let task = &self.focus.plan[to];
                let text = format!("{}: {} · {} {}", lang::t("Sıradaki"), task.title, task.minutes, lang::t("dk"));
                self.open_task(to);
                self.tell(text);
            }
            Some(focus::Event::Back) => self.tell(lang::t("Mola bitti, derse dön").into()),
            Some(focus::Event::Finished) => {
                let worked = usage::fmt_secs(self.focus.worked_today(blender::now(), usage::today()));
                self.tell(format!("{} · {}: {worked}", lang::t("Plan bitti"), lang::t("Çalıştığın süre")));
            }
            None => {}
        }
        self.redraw();
    }

    fn open_task(&self, i: usize) {
        if let Some(task) = self.focus.plan.get(i).filter(|t| focus::is_link(&t.link)) {
            search::open(&task.link);
        }
    }

    fn write_task(&mut self, editing: Option<usize>) {
        if let Some(i) = editing {
            self.draft = self.focus.plan[i].typed();
        } else if self.editing.is_some() {
            self.draft.clear();
        }
        self.editing = editing;
        if !std::mem::replace(&mut self.typing, true) {
            self.take_keyboard();
        }
    }

    fn check_plans(&mut self) {
        let now = blender::now();
        self.show_ask();
        // Odak kapalıyken planlanmış ders de başlamaz; süren ders sonuna kadar gider.
        let lessons = settings::features().on(Feature::Focus) || self.focus.on();
        if lessons && let Some(event) = self.focus.tick(now) {
            self.sound.play();
            self.on_focus(Some(event));
        }
        self.check_quitting();
        self.check_race();
        self.sync_order();
        if let Some(total) = self.timer.finished(now) {
            self.sound.play();
            self.tell(format!("{}: {}", lang::t("Süre doldu"), usage::fmt_secs(total)));
        }
        if let Some(text) = self.todos.due(now) {
            self.tell(format!("{}: {text}", lang::t("Hatırlatma")));
        }
        if (self.timer.on() || self.focus.on()) && self.mode == Mode::Line && self.anim.is_none() {
            self.redraw();
        }
    }

    fn on_results(&mut self) {
        let new = self.results_shared.lock().unwrap().clone();
        if self.tab != Tab::Search || new.query != self.query {
            return;
        }
        self.items = search::windows_matching(&self.system.desktops, &self.query);
        self.items.extend(new.items.iter().cloned());
        self.results = new;
        (self.selected, self.scroll) = (0, 0);
        if self.anim.is_none() {
            self.redraw();
        }
    }

    fn on_char(&mut self, c: u32) {
        const BACKSPACE: u32 = 8;
        const PASTE: u32 = 22;
        const CTRL_BACKSPACE: u32 = 127;
        let pasted = if c == PASTE { clip::read_text(self.hwnd) } else { String::new() };
        let Some(field) = self.field() else { return };
        match c {
            BACKSPACE => drop(field.pop()),
            CTRL_BACKSPACE => {
                let kept = field.trim_end().rfind(' ').map_or(0, |i| i + 1);
                field.truncate(kept);
            }
            PASTE => field.push_str(pasted.lines().next().unwrap_or("").trim()),
            _ => match char::from_u32(c).filter(|c| !c.is_control()) {
                Some(c) => field.push(c),
                None => return,
            },
        }
        *field = field.chars().take(200).collect();
        if self.tab == Tab::Search {
            let _ = self.search_tx.send(search::Cmd::Query(self.query.clone()));
        }
        self.redraw();
    }

    fn on_key(&mut self, key: VIRTUAL_KEY) {
        if self.typing && self.form_open() {
            match key {
                VK_TAB => {
                    let count = if self.marking.is_some() { 4 } else { 2 };
                    self.form_at = (self.form_at + 1) % count;
                    self.redraw();
                }
                VK_RETURN if self.marking.is_some() => self.save_marks(),
                VK_RETURN if self.mail_open => self.connect_mail(),
                VK_RETURN if self.tab == Tab::Discord => self.connect_discord(),
                VK_RETURN => self.connect_notion(),
                _ => {}
            }
            return;
        }
        if self.typing && key == VK_RETURN && self.tab == Tab::Focus {
            // Anlaşılmayan yazı kutuda kalır, kaybolmaz.
            if let Some(task) = focus::parse_task(&self.draft) {
                self.focus.put(self.editing.take(), task);
                self.draft.clear();
                self.scroll = last_scroll(self.focus.plan.len(), task_rows(self.rows));
            }
            return self.redraw();
        }
        if self.typing && key == VK_RETURN {
            let typed = std::mem::take(&mut self.typed);
            self.todos.add(&typed, blender::now(), plan::second_of_day());
            return self.redraw();
        }
        if self.tab != Tab::Search || self.items.is_empty() {
            return;
        }
        match key {
            VK_DOWN => self.selected = (self.selected + 1).min(self.items.len() - 1),
            VK_UP => self.selected = self.selected.saturating_sub(1),
            VK_RETURN => {
                let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
                return self.open_result(self.selected, ctrl);
            }
            _ => return,
        }
        let rows = result_rows(self.rows);
        self.scroll = self.scroll.clamp((self.selected + 1).saturating_sub(rows), self.selected);
        self.redraw();
    }

    fn open_result(&mut self, i: usize, folder: bool) {
        let Some(item) = self.items.get(i).cloned() else { return };
        // Açılan şey öne geçecek, eski pencereye dönülmesin.
        self.back_to = HWND::default();
        match item.kind {
            Kind::Window(hwnd) => go_to_window(HWND(hwnd as *mut _)),
            _ => drop(self.search_tx.send(search::Cmd::Launch { item, folder })),
        }
        self.go(Mode::Line);
    }

    fn on_media(&mut self) {
        let new = self.shared.lock().unwrap().clone();
        let offered = self.shown.as_deref() == Some(SPOTIFY);
        self.players = new.players;
        let running = self.players.iter().find(|p| p.name.eq_ignore_ascii_case("spotify")).map(|p| p.id.clone());
        if self.has_spotify && running.is_none() {
            self.players.push(Player { id: SPOTIFY.into(), name: "Spotify".into(), playing: false });
        }
        let playing = new.track.as_ref().is_some_and(|t| t.playing);
        let started = playing && !std::mem::replace(&mut self.was_playing, playing);
        match running {
            // Bardan açılan Spotify hazır: onu göster ve çal.
            Some(id) if offered || self.launched.is_some() => {
                if self.launched.is_some() && self.players.iter().any(|p| p.id == id && p.playing) {
                    self.launched = None;
                } else if offered {
                    let _ = self.media.send(Cmd::Show(id));
                    self.play_launched();
                }
            }
            // Seçim, başka bir şey yeni çalmaya başlayana kadar durur. Hiçbir
            // oynatıcı yoksa da boş ekran yerine Spotify önerilir.
            None if self.has_spotify && ((offered && !started) || new.track.is_none()) => return self.offer_spotify(),
            _ => {}
        }
        self.track = new.track;
        self.shown = new.shown;
        self.read_tones();
        self.update_wave();
        if self.mode != Mode::Line && self.anim.is_none() {
            self.redraw();
        }
    }

    /// Yeni açılan Spotify ilk komutu kaçırabilir; çalana kadar saniyede bir denenir.
    fn play_launched(&mut self) {
        let Some(at) = self.launched else { return };
        if at.elapsed() > LAUNCH_FOR {
            self.launched = None;
            if self.shown.as_deref() == Some(SPOTIFY) {
                self.offer_spotify();
            }
        } else if self.players.iter().any(|p| p.id != SPOTIFY && p.name.eq_ignore_ascii_case("spotify")) {
            let _ = self.media.send(Cmd::Play);
        }
    }

    fn offer_spotify(&mut self) {
        self.shown = Some(SPOTIFY.into());
        self.track = Some(Track {
            title: if self.launched.is_some() { lang::t("Spotify açılıyor…") } else { lang::t("Spotify kapalı") }.into(),
            artist: if self.launched.is_some() {
                lang::t("Birkaç saniye sürebilir")
            } else {
                lang::t("Oynat'a basınca açılır")
            }.into(),
            source: "Spotify".into(),
            ..Default::default()
        });
        self.update_wave();
        self.redraw();
    }

    fn show_player(&mut self, i: usize) {
        let Some(p) = self.players.get(i) else { return };
        if p.id == SPOTIFY {
            return self.offer_spotify();
        }
        let id = p.id.clone();
        // Aynı oynatıcı yeniden seçilirse yeni bilgi gelmez, eldekini kullan.
        let _ = self.media.send(Cmd::Show(id.clone()));
        let known = self.shared.lock().unwrap().clone();
        if known.shown.as_ref() == Some(&id) {
            (self.track, self.shown) = (known.track, known.shown);
        }
        self.redraw();
    }

    fn step_player(&mut self, step: i32) {
        let n = self.players.len() as i32;
        if n < 2 {
            return;
        }
        let at = self.players.iter().position(|p| Some(&p.id) == self.shown.as_ref()).unwrap_or(0) as i32;
        self.show_player((at + step).rem_euclid(n) as usize);
    }

    /// Verilen noktadaki masaüstü sütunu.
    fn column_at(&self, x: f32, y: f32) -> Option<usize> {
        self.hits.iter().find_map(|h| match h.action {
            Action::Desktop(i) => {
                let a = h.area;
                (x >= a.x && x < a.x + a.w && y >= a.y && y < self.shape.y + self.shape.h - 36.0).then_some(i)
            }
            _ => None,
        })
    }

    fn drop_window(&mut self, win: &system::Win, x: f32, y: f32) {
        let Some(to) = self.column_at(x, y) else { return };
        let list = &mut self.system.desktops;
        let Some(from) = list.iter().position(|d| d.windows.iter().any(|w| w.hwnd == win.hwnd)) else { return };
        if from == to || to >= list.len() {
            return;
        }
        // Beklemeden yerini değiştir; Windows'un cevabı listeyi zaten yeniler.
        list[from].windows.retain(|w| w.hwnd != win.hwnd);
        list[to].windows.push(win.clone());
        let _ = self.system_tx.send(system::Cmd::Move(win.hwnd, list[to].id));
    }

    fn on_drop(&mut self, e: shelf::Event) {
        if !settings::features().on(Feature::Shelf) {
            return;
        }
        match e {
            shelf::Event::Over => {
                self.drop_over = true;
                self.set_tab(Tab::Shelf);
            }
            shelf::Event::Left => self.drop_over = false,
            shelf::Event::Dropped(paths) => {
                self.drop_over = false;
                self.shelf.add(paths);
                self.shelf.save();
                self.share_shelf();
            }
        }
        if self.anim.is_none() {
            self.redraw();
        }
    }

    /// Bulunduğu şekilden olması gereken şekle geçer.
    fn morph(&mut self) {
        if animations_enabled() {
            self.anim = Some(Anim { from: self.shape, start: Instant::now() });
        } else {
            self.anim = None;
            self.shape = self.mode.shape(self.rows);
            self.redraw();
        }
    }

    fn on_system(&mut self) {
        let Some(mut new) = self.system_shared.lock().unwrap().take() else { return };
        // Çubuk sürüklenirken eski ses değeri topuzu geri çekmesin.
        if matches!(self.pressed, Some(Action::MixVolume(_) | Action::SongVolume(_) | Action::PersonVolume(_))) {
            new.mixer = std::mem::take(&mut self.system.mixer);
        }
        self.system = new;
        if self.mode != Mode::Panel {
            return;
        }
        if self.anim.is_none() {
            self.redraw();
        }
    }

    fn set_mix(&mut self, key: u64, value: f32) {
        let value = value.clamp(0.0, 1.0);
        if let Some(m) = self.system.mixer.iter_mut().find(|m| m.key == key) {
            (m.value, m.muted) = (value, false);
            let _ = self.system_tx.send(system::Cmd::MixSet(key, value));
        }
        self.redraw();
    }

    fn close_app(&mut self, key: u64) {
        let Some(a) = self.system.apps.iter().find(|a| a.key == key) else { return };
        let force = !a.windowed;
        if self.confirm.take().is_some_and(|c| c.0 == key) {
            let _ = self.system_tx.send(system::Cmd::Close { key, force });
        } else {
            self.confirm = Some((key, Instant::now()));
        }
    }

    /// Fare uygulamaların veya bir masaüstünün üstündeyse o listeyi kaydırır.
    fn scroll_list(&mut self, steps: f32, (x, y): (f32, f32)) -> bool {
        // Uygulamalar ve masaüstleri ayırıcı çizginin altındadır.
        if self.mode != Mode::Panel || y < self.shape.y + 176.0 {
            return false;
        }
        let closed = self.system.apps.iter().filter(|a| a.closed).count();
        let (list, len, rows) = match self.column_at(x, y) {
            Some(i) => (i + 1, self.system.desktops.get(i).map_or(0, |d| d.windows.len()), self.rows),
            None if x < 304.0 => (0, self.system.apps.len() - closed, self.rows.saturating_sub(closed)),
            None => return false,
        };
        let last = last_scroll(len, rows) as i32;
        let at = self.scrolls[list].min(last as usize) as i32;
        self.scrolls[list] = (at - steps.signum() as i32 * 2).clamp(0, last) as usize;
        self.redraw();
        true
    }

    fn on_wheel(&mut self, steps: f32, at: (f32, f32)) {
        if self.mode == Mode::Panel && self.tab == Tab::Search {
            let most = self.items.len().saturating_sub(result_rows(self.rows)) as i32;
            self.scroll = (self.scroll as i32 - steps.signum() as i32 * 2).clamp(0, most) as usize;
            return self.redraw();
        }
        if self.mode == Mode::Panel && self.tab != Tab::Home {
            // Araçlarda sol sütun zamanlayıcıdır: tekerlek dakika ekler, çıkarır.
            if self.tab == Tab::Tools && at.0 < 276.0 {
                if self.timer.on() {
                    self.timer.adjust(steps.signum() as f64 * 60.0, blender::now());
                }
                return self.redraw();
            }
            if self.tab == Tab::Discord {
                if let Some(Action::PersonVolume(i)) = self.hover
                    && let Some(p) = self.discord_status.voice.as_ref().and_then(|v| v.people.get(i))
                {
                    return self.set_person(i, p.volume as f32 + steps.signum() * 10.0);
                }
                if self.discord_servers_open && self.discord_status.phase == discord::Phase::On {
                    let rows = self.discord_status.guilds.len().div_ceil(2);
                    let last = last_scroll(rows, render::SERVER_ROWS) as i32;
                    self.discord_scroll = (self.discord_scroll as i32 - steps.signum() as i32 * 2).clamp(0, last) as usize;
                    return self.redraw();
                }
                if at.0 < 385.0
                    && render::showing_discord_channels(&self.discord_status, &self.discord_servers, self.discord_channels)
                {
                    let len = render::discord_channel_len(&self.discord_status, &self.discord_servers);
                    let last = last_scroll(len, render::CHANNEL_ROWS) as i32;
                    self.discord_scroll = (self.discord_scroll as i32 - steps.signum() as i32 * 2).clamp(0, last) as usize;
                    return self.redraw();
                }
            }
            let last = match self.tab {
                Tab::Clips => last_scroll(self.clips.items.len(), clip_rows(self.rows)),
                Tab::Discord => last_scroll(self.messages.len(), MESSAGE_ROWS),
                Tab::Tools => last_scroll(self.todos.0.len(), todo_rows(self.rows)),
                Tab::Shelf if self.shelf_page != ShelfPage::Files => self.shelf.items.len().saturating_sub(5),
                Tab::Focus if self.rules_open => {
                    let most = |v| self.rules.with(v).len();
                    last_scroll(most(Verdict::Allow).max(most(Verdict::Block)), task_rows(self.rows))
                }
                Tab::Focus => {
                    let lines = self.report_day.map(|day| self.report_on(day).lines.len());
                    last_scroll(lines.unwrap_or(self.focus.plan.len()), task_rows(self.rows))
                }
                _ => return,
            } as i32;
            self.scroll = (self.scroll as i32 - steps.signum() as i32 * 2).clamp(0, last) as usize;
            return self.redraw();
        }
        if self.scroll_list(steps, at) {
            return;
        }
        match self.hover {
            Some(Action::Swipe | Action::Player(_)) => {
                // Hızlı çevirince oynatıcılar uçup gitmesin.
                if self.swiped_at.elapsed() > Duration::from_millis(250) {
                    self.swiped_at = Instant::now();
                    self.step_player(if steps > 0.0 { -1 } else { 1 });
                }
            }
            Some(Action::MixVolume(key) | Action::MixMute(key)) => {
                if let Some(m) = self.system.mixer.iter().find(|m| m.key == key) {
                    self.set_mix(key, m.value + steps * 0.02);
                }
            }
            Some(Action::Volume | Action::Mute) => self.set_volume(self.level.value + steps * 0.02),
            // Boş yerde tekerlek çalan uygulamayı kısar, bilgisayarın geneline dokunmaz.
            _ => {
                if let Some((key, v)) = song_mix(&self.system.mixer, self.track.as_ref()).map(|m| (m.key, m.value)) {
                    self.set_mix(key, v + steps * 0.02);
                }
            }
        }
    }

    /// Sesteki bir kişiyi yalnızca senin duyduğun kadarıyla ayarlar.
    fn set_person(&mut self, i: usize, value: f32) {
        let value = value.round().clamp(0.0, 200.0) as u8;
        let Some(p) = self.discord_status.voice.as_mut().and_then(|v| v.people.get_mut(i)) else { return };
        if p.volume.abs_diff(value) >= 2 || (value != p.volume && (value == 0 || value == 200)) {
            p.volume = value;
            self.discord.send(discord::Cmd::PersonVolume(p.id.clone(), value));
            self.redraw();
        }
    }

    /// Konuşma dosyaları büyük olabilir, arka planda okunur.
    fn read_claude(&self) {
        let slot = self.claude_news.clone();
        let target = self.hwnd.0 as isize;
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            *slot.lock().unwrap() = Some(claude::accounts());
            let _ = PostMessageW(Some(HWND(target as *mut _)), WM_CLAUDE, WPARAM(0), LPARAM(0));
        });
    }

    /// `agy usage` birkaç saniye sürer; dakikada bir defadan sık sorulmaz.
    fn read_quota(&mut self) {
        if self.quota_asked.is_some_and(|at| at.elapsed() < Duration::from_secs(60)) {
            return;
        }
        self.quota_asked = Some(Instant::now());
        let slot = self.quota_news.clone();
        let target = self.hwnd.0 as isize;
        std::thread::spawn(move || unsafe {
            *slot.lock().unwrap() = Some(quota::read());
            let _ = PostMessageW(Some(HWND(target as *mut _)), WM_CLAUDE, WPARAM(0), LPARAM(0));
        });
    }

    fn on_claude(&mut self) {
        if let Some(new) = self.quota_news.lock().unwrap().take() {
            self.quota = new;
        }
        if let Some(new) = self.claude_news.lock().unwrap().take() {
            self.claude = new;
        }
        let shown = self.mode == Mode::Card || (self.mode == Mode::Panel && self.tab == Tab::Apps);
        if self.anim.is_none() && shown {
            self.redraw();
        }
    }

    /// Kota kartını açar, açıksa kapatır.
    fn toggle_card(&mut self) {
        if self.mode == Mode::Card {
            return self.go(Mode::Line);
        }
        self.read_claude();
        self.read_quota();
        // Karttan önceki bir tıklama "dışarı tıklandı" sayılıp kartı hemen kapatmasın.
        for k in [VK_LBUTTON, VK_RBUTTON] {
            unsafe { GetAsyncKeyState(k.0 as i32) };
        }
        self.go(Mode::Card);
    }

    /// Panodaki YouTube linkini kutuya koyar; yoksa söyler.
    fn paste_link(&mut self, recipe: convert::Recipe) {
        match convert::youtube(&clip::read_text(self.hwnd)) {
            Some(link) => self.link = link,
            // Süren bir işin durumu ezilmesin.
            None if !matches!(self.convert, Some(convert::Status { state: convert::State::Running(_), .. })) => {
                self.convert = Some(convert::Status { file: String::new(), recipe, state: convert::State::NoLink });
            }
            None => {}
        }
    }

    fn open_claude(&mut self, i: usize) {
        let Some(name) = self.claude.get(i).map(|a| a.name.clone()) else { return };
        if name != claude::MAIN {
            let target = format!("shell:AppsFolder\\Prism.Claude.{name}");
            search::start_item(Item { kind: Kind::App, name, target });
        } else if let Some(at) = self.shortcuts.0.iter().position(|s| s.name == "Claude") {
            return self.open_shortcut(at);
        } else {
            search::open("claude://");
        }
        self.go(Mode::Line)
    }

    fn save_shortcuts(&self) {
        let _ = std::fs::write(settings::data_file(SHORTCUT_FILE), self.shortcuts.text());
    }

    fn open_shortcut(&mut self, i: usize) {
        let Some(s) = self.shortcuts.0.get(i).cloned() else { return };
        let open = self.system.desktops.iter().flat_map(|d| &d.windows).find(|w| s.owns(&w.path, &w.title));
        match open.map(|w| w.hwnd) {
            Some(hwnd) => go_to_window(HWND(hwnd as *mut _)),
            None => {
                let kind = if s.app { Kind::App } else { Kind::File };
                search::start_item(Item { kind, name: s.name, target: s.target });
            }
        }
        self.go(Mode::Line)
    }

    fn read_volume(&mut self) {
        if let Some(l) = self.volume.as_ref().and_then(|v| v.level().ok()) {
            self.level = l;
        }
    }

    fn set_volume(&mut self, value: f32) {
        if let Some(v) = &self.volume {
            let _ = v.set(value);
        }
        self.read_volume();
        self.redraw();
    }

    /// Farenin yeri, ölçeksiz ve pencereye göre.
    fn pointer(&self) -> (f32, f32) {
        let mut p = POINT::default();
        let mut r = RECT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
            let _ = GetWindowRect(self.hwnd, &mut r);
        }
        ((p.x - r.left) as f32 / self.renderer.scale, (p.y - r.top) as f32 / self.renderer.scale)
    }

    fn pointer_inside(&self) -> bool {
        let (x, y) = self.pointer();
        self.shape.contains(x, y)
    }

    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        self.hits.iter().rev().find(|h| h.area.contains(x, y)).copied()
    }

    fn drag(&mut self, x: f32, y: f32) {
        let far = (x - self.down.0).abs().max((y - self.down.1).abs()) > DRAG_FROM;
        match self.pressed {
            Some(Action::Swipe) => {
                self.swipe = x - self.down.0;
                return self.paint(true);
            }
            Some(Action::Go(hwnd)) if far || self.carry.is_some() => {
                let win = self.system.desktops.iter().flat_map(|d| &d.windows).find(|w| w.hwnd == hwnd);
                self.carry = win.map(|w| (w.clone(), (x, y)));
                return self.redraw();
            }
            Some(a @ (Action::ShelfItem(_) | Action::ShelfAll)) if far => {
                self.pressed = None;
                let i = if let Action::ShelfItem(i) = a { i } else { usize::MAX };
                unsafe {
                    let _ = ReleaseCapture();
                    let _ = PostMessageW(Some(self.hwnd), WM_DRAGOUT, WPARAM(i), LPARAM(0));
                }
                return;
            }
            _ => {}
        }
        let Some(h) = self.hits.iter().find(|h| Some(h.action) == self.pressed).copied() else { return };
        match h.action {
            Action::Volume => self.set_volume(h.track.fraction(x)),
            Action::MixVolume(key) | Action::SongVolume(key) => self.set_mix(key, h.track.fraction(x)),
            Action::PersonVolume(i) => self.set_person(i, h.track.fraction(x) * 200.0),
            Action::Seek => {
                let dur = self.track.as_ref().map_or(0.0, |t| t.dur);
                self.seek_preview = Some(h.track.fraction(x) as f64 * dur);
                self.redraw();
            }
            _ => {}
        }
    }

    fn on_move(&mut self, x: f32, y: f32) {
        if self.mode == Mode::Line {
            unsafe { SetTimer(Some(self.hwnd), T_DWELL, DWELL_MS, None) };
            return;
        }
        if self.pressed.is_some() {
            return self.drag(x, y);
        }
        let hover = self.hit(x, y).map(|h| h.action);
        if hover != self.hover {
            self.hover = hover;
            self.redraw();
        }
    }

    fn on_down(&mut self, x: f32, y: f32) {
        self.pressed = self.hit(x, y).map(|h| h.action);
        if self.pressed.is_some() {
            unsafe { SetCapture(self.hwnd) };
            self.down = (x, y);
            self.drag(x, y);
        } else if self.mode == Mode::Card {
            // Karta tıklamak ayrıntılı sayfayı açar.
            self.set_tab(Tab::Apps);
            if self.tab == Tab::Apps {
                self.claude_open = true;
                self.redraw();
            }
        } else if self.mode != Mode::Panel {
            self.go(Mode::Panel);
        }
    }

    fn on_up(&mut self, x: f32, y: f32) {
        let Some(action) = self.pressed.take() else { return };
        recorder::step("tik");
        unsafe {
            let _ = ReleaseCapture();
        }
        if let Some((win, _)) = self.carry.take() {
            self.drop_window(&win, x, y);
            return self.redraw();
        }
        let swiped = std::mem::take(&mut self.swipe);
        if action == Action::Swipe && swiped.abs() > SWIPE_FROM {
            self.step_player(if swiped < 0.0 { 1 } else { -1 });
            return self.redraw();
        }
        let same = self.hit(x, y).map(|h| h.action) == Some(action);
        match action {
            Action::Seek => {
                if let Some(p) = self.seek_preview.take() {
                    if let Some(t) = &mut self.track {
                        t.pos = p;
                        t.updated = now();
                    }
                    let _ = self.media.send(Cmd::Seek(p));
                }
            }
            Action::Volume | Action::MixVolume(_) | Action::SongVolume(_) | Action::PersonVolume(_) => {}
            Action::Color(theme) if same => {
                self.theme = theme;
                settings::save(theme, self.skin, self.effect);
                self.read_tones();
            }
            _ if !same => {}
            Action::Color(_) => {}
            Action::MixMute(key) | Action::SongMute(key) => {
                if let Some(m) = self.system.mixer.iter_mut().find(|m| m.key == key) {
                    m.muted = !m.muted;
                    let _ = self.system_tx.send(system::Cmd::MixMute(key, m.muted));
                }
            }
            Action::Go(hwnd) => {
                go_to_window(HWND(hwnd as *mut _));
                return self.go(Mode::Line);
            }
            Action::CloseWindow(hwnd) => {
                system::close_window(hwnd);
                let _ = self.system_tx.send(system::Cmd::Refresh);
            }
            Action::Desktop(i) => {
                let from = self.system.desktops.iter().position(|d| d.current).unwrap_or(0);
                switch_desktop(i as i32 - from as i32);
                return self.go(Mode::Line);
            }
            Action::CloseApp(key) => self.close_app(key),
            Action::OpenApp(key) => drop(self.system_tx.send(system::Cmd::Open(key))),
            Action::Tab(tab) => self.set_tab(tab),
            Action::Swipe | Action::ShelfAll => {}
            Action::Player(i) => self.show_player(i),
            Action::Result(i) => return self.open_result(i, false),
            Action::ResultFolder(i) => return self.open_result(i, true),
            Action::Week(week) => self.week = week,
            Action::ShelfItem(i) => {
                if let Some(path) = self.shelf.items.get(i) {
                    let name = path.rsplit('\\').next().unwrap_or(path).to_string();
                    let item = Item { kind: Kind::File, name, target: path.clone() };
                    let _ = self.search_tx.send(search::Cmd::Launch { item, folder: false });
                    return self.go(Mode::Line);
                }
            }
            Action::ShelfRemove(i) => {
                if i < self.shelf.items.len() {
                    self.shelf.items.remove(i);
                    self.shelf.save();
                }
            }
            Action::ShelfClear => {
                self.shelf.items.clear();
                self.shelf.save();
            }
            Action::ShelfMove(moving) => self.moving = moving,
            Action::PhonePage if self.shelf_page == ShelfPage::Phone => {
                self.server = None;
                self.shelf_page = ShelfPage::Files;
            }
            Action::PhonePage => {
                self.shelf_page = ShelfPage::Phone;
                self.scroll = 0;
                if self.server.is_none() {
                    self.phone_skip.clear();
                    self.open_phone();
                }
            }
            Action::PhoneOpen => self.open_phone(),
            Action::PhoneToggle(i) => {
                if let Some(path) = self.shelf.items.get(i).cloned() {
                    match self.phone_skip.iter().position(|p| *p == path) {
                        Some(n) => drop(self.phone_skip.remove(n)),
                        None => self.phone_skip.push(path),
                    }
                    self.share_shelf();
                }
            }
            Action::ConvertPage => {
                let open = self.shelf_page != ShelfPage::Convert;
                // Link zaten kopyalandıysa sayfa dolu kutuyla açılır.
                if open && let Some(link) = convert::youtube(&clip::read_text(self.hwnd)) {
                    self.link = link;
                }
                self.shelf_page = if open { ShelfPage::Convert } else { ShelfPage::Files };
                self.scroll = 0;
                let first = self.shelf.items.iter().find(|p| convert::Kind::of(p).is_some());
                if open && !self.shelf.items.contains(&self.convert_pick) {
                    self.convert_pick = first.cloned().unwrap_or_default();
                }
            }
            Action::ConvertPick(i) => self.convert_pick = self.shelf.items.get(i).cloned().unwrap_or_default(),
            Action::Convert(recipe) => self.converter.convert(self.convert_pick.clone(), recipe),
            Action::ConvertStop => self.converter.cancel(),
            Action::LinkBox => self.paste_link(convert::Recipe::Mp3),
            Action::FromLink(recipe) => {
                if self.link.is_empty() {
                    self.paste_link(recipe);
                }
                if !self.link.is_empty() {
                    self.converter.convert(self.link.clone(), recipe);
                }
            }
            Action::DownloaderInstall => convert::install_downloader(),
            Action::ConvertShow => {
                if let Some(convert::Status { state: convert::State::Done(path), .. }) = &self.convert {
                    let item = Item { kind: Kind::File, name: phone::file_name(path), target: path.clone() };
                    let _ = self.search_tx.send(search::Cmd::Launch { item, folder: true });
                    return self.go(Mode::Line);
                }
            }
            Action::FfmpegInstall => convert::install_ffmpeg(),
            Action::ClipPaste(id) => return self.paste(id),
            Action::ClipPin(id) => self.clips.toggle_pin(id),
            Action::ClipRemove(id) => self.clips.remove(id),
            Action::ClipClear => self.clips.clear(),
            Action::Capture(want) => unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_CAPTURE, WPARAM(want as usize), LPARAM(0));
            },
            Action::PickedColor(i) => {
                if let Some(c) = self.picked.get(i).copied() {
                    self.copy_text(capture::color_code(c));
                }
            }
            Action::TimerStart(minutes) => self.timer.start(minutes as f64 * 60.0, blender::now()),
            Action::TimerToggle => self.timer.toggle(blender::now()),
            Action::TimerStop => self.timer.stop(),
            Action::FocusStart => {
                self.blocked.clear();
                self.focus.start(blender::now());
                self.on_focus(None);
                self.open_task(0);
            }
            Action::SkipNo => self.skipping = false,
            Action::FocusNext if self.focus.short(blender::now()) => self.skipping = true,
            Action::FocusNext | Action::SkipYes => {
                let event = self.focus.next(blender::now());
                self.on_focus(event);
            }
            Action::FocusEnd => self.quitting = Some((Instant::now(), false)),
            Action::FocusStay => self.quitting = None,
            Action::FocusQuit => {
                if self.quitting.is_some_and(|q| q.0.elapsed().as_secs() >= QUIT_WAIT) {
                    self.focus.stop(blender::now());
                    self.on_focus(None);
                }
            }
            Action::ReportPage => {
                self.leave_search();
                self.report_day = if self.report_day.is_some() { None } else { Some(usage::today()) };
                self.scroll = 0;
            }
            Action::ReportCopy => {
                if let Some(day) = self.report_day {
                    self.copy_text(self.report_on(day).text(&self.rules.name));
                    self.go(Mode::Line);
                    self.tell(lang::t("Rapor kopyalandı").into());
                    return;
                }
            }
            Action::ReportRow(i) => {
                let lines = self.report_day.map(|day| self.report_on(day).lines).unwrap_or_default();
                if let Some(l) = lines.into_iter().nth(i) {
                    return self.open_marks(l.id, l.title);
                }
            }
            Action::FormField(i) => self.write_form(i),
            Action::MarksSave => return self.save_marks(),
            Action::MarksSkip => {
                self.leave_search();
                self.close_form();
            }
            Action::NotionPage => {
                self.leave_search();
                let open = !self.notion_open;
                self.close_form();
                self.notion_open = open;
            }
            Action::NotionSite => search::open(NOTION_SITE),
            Action::NotionConnect => self.connect_notion(),
            Action::NotionTable => {
                if focus::is_link(&self.notion.url) {
                    search::open(&self.notion.url);
                }
            }
            Action::NotionLeave => drop(self.notion_tx.send(notion::Cmd::Disconnect)),
            Action::MailPage => {
                self.leave_search();
                let open = !self.mail_open;
                self.close_form();
                self.mail_open = open;
            }
            Action::MailSite => search::open(APP_PASSWORDS),
            Action::MailConnect => self.connect_mail(),
            Action::MailLeave => self.mail.send(mail::Cmd::Disconnect),
            Action::MailCopy => {
                self.copy_code();
                return self.go(Mode::Line);
            }
            Action::DiscordSite => {
                self.discord_site = Some(Instant::now());
                search::open(DISCORD_SITE);
            }
            Action::DiscordAddress => {
                self.copy_text(discord::REDIRECT.into());
                self.tell(format!("{}: {}", lang::t("Yazı kopyalandı"), discord::REDIRECT));
            }
            Action::DiscordConnect => self.connect_discord(),
            Action::DiscordAgain => self.discord.send(discord::Cmd::Again),
            Action::DiscordUnlink => self.discord.send(discord::Cmd::Disconnect),
            Action::DiscordMic => self.discord.send(discord::Cmd::Mic),
            Action::DiscordEars => self.discord.send(discord::Cmd::Ears),
            Action::DiscordLeave => self.discord.send(discord::Cmd::Leave),
            Action::DiscordBack => self.discord.send(discord::Cmd::Back),
            Action::DiscordChannels => {
                self.discord_channels = !self.discord_channels;
                self.discord_scroll = 0;
            }
            Action::DiscordServersPage => {
                self.discord_servers_open = !self.discord_servers_open;
                self.discord_scroll = 0;
                if self.discord_servers_open {
                    self.discord.send(discord::Cmd::Refresh);
                }
            }
            Action::DiscordServer(i) => {
                if let Some(g) = self.discord_status.guilds.get(i) {
                    let id = g.id.clone();
                    match self.discord_servers.iter().position(|x| x == &id) {
                        Some(pos) => drop(self.discord_servers.remove(pos)),
                        None => self.discord_servers.push(id),
                    }
                    save_discord_servers(&self.discord_servers);
                    self.discord.send(discord::Cmd::Servers(self.discord_servers.clone()));
                }
            }
            Action::DiscordJoin(i) => {
                if let Some(room) = self.discord_status.rooms.get(i) {
                    self.discord.send(discord::Cmd::Join(room.id.clone()));
                    self.discord_channels = false;
                    self.discord_scroll = 0;
                }
            }
            Action::DiscordClear => self.messages.clear(),
            Action::AppOpen(i) => return self.open_shortcut(i),
            Action::AppRemove(i) => {
                self.shortcuts.remove(i);
                self.save_shortcuts();
            }
            Action::ClaudePage => {
                self.claude_open = !self.claude_open;
                if self.claude_open {
                    self.read_claude();
                    self.read_quota();
                }
            }
            Action::ClaudeOpen(i) => return self.open_claude(i),
            Action::AppPaste => {
                if let Some(s) = shortcuts::from_link(&clip::read_text(self.hwnd))
                    && self.shortcuts.add(s)
                {
                    self.save_shortcuts();
                }
            }
            Action::ResultPin(i) => {
                if let Some(item) = self.items.get(i) {
                    match self.shortcuts.has(&item.target) {
                        Some(at) => self.shortcuts.remove(at),
                        None => drop(self.shortcuts.add(shortcuts::Shortcut {
                            name: item.name.clone(),
                            target: item.target.clone(),
                            app: item.kind == Kind::App,
                        })),
                    }
                    self.save_shortcuts();
                }
            }
            Action::DiscordPopups => {
                self.message_popups = !self.message_popups;
                let file = settings::data_file(DISCORD_FILE);
                let _ = if self.message_popups { std::fs::remove_file(file) } else { std::fs::write(file, "1") };
            }
            Action::DiscordMessage(i) => {
                if let Some((m, _)) = self.messages.get(i).cloned() {
                    self.open_message(&m);
                    return self.go(Mode::Line);
                }
            }
            Action::IslandPage => {
                self.leave_search();
                self.island_open = !self.island_open;
                self.update_wave();
            }
            Action::CalendarPage => {
                self.calendar_open = !self.calendar_open;
                self.scroll = 0;
            }
            Action::CalendarDay(day) => {
                self.calendar_open = false;
                self.report_day = Some(day);
            }
            Action::ReportDay(step) => {
                self.report_day = self.report_day.map(|d| (d + step as i64).min(usage::today()));
                self.scroll = 0;
            }
            Action::QuietMode => {
                self.quiet_mode = !self.quiet_mode;
                let file = settings::data_file(QUIET_FILE);
                let _ = if self.quiet_mode { std::fs::write(file, "1") } else { std::fs::remove_file(file) };
                self.sync_order();
            }
            Action::RulesPage => {
                self.leave_search();
                self.rules_open = !self.rules_open;
                self.scroll = 0;
            }
            Action::Extension => {
                if site::install().is_ok() {
                    let path = site::folder().to_string_lossy().into_owned();
                    search::open(&path);
                    self.copy_text(path);
                    self.go(Mode::Line);
                    self.tell(lang::t("Eklentinin klasörü açıldı, yolu kopyalandı").into());
                }
                return;
            }
            Action::RuleSwap(from, i) => {
                let rule = self.rules.with(from).get(i).map(|r| (r.exe.clone(), r.path.clone()));
                if let Some((exe, path)) = rule {
                    let to = if from == Verdict::Allow { Verdict::Block } else { Verdict::Allow };
                    self.rules.set(if path.is_empty() { &exe } else { &path }, to);
                }
            }
            Action::RuleRemove(from, i) => {
                if let Some(exe) = self.rules.with(from).get(i).map(|r| r.exe.clone()) {
                    self.rules.remove(&exe);
                }
            }
            Action::RuleAdd(verdict, i) => {
                if let Some(path) = self.unlisted().get(i) {
                    self.rules.set(path, verdict);
                }
            }
            Action::Answer(yes) => self.answer(yes),
            Action::TaskLink(i) => self.open_task(i),
            Action::TaskField if !self.typing => self.write_task(None),
            Action::TaskField => {}
            Action::TaskEdit(i) => self.write_task(Some(i)),
            Action::TaskUp(i) => {
                self.focus.move_by(i, -1);
                self.stop_editing();
            }
            Action::TaskDown(i) => {
                self.focus.move_by(i, 1);
                self.stop_editing();
            }
            Action::TaskRemove(i) => {
                self.focus.remove(i);
                self.stop_editing();
            }
            Action::TaskRest(i) => self.focus.toggle_rest(i),
            Action::TodoField if !self.typing => {
                self.typing = true;
                self.take_keyboard();
            }
            Action::TodoField => {}
            Action::TodoDone(i) => {
                if let Some(t) = self.todos.0.get_mut(i) {
                    t.done = !t.done;
                    self.todos.save();
                }
            }
            Action::TodoRemove(i) => {
                if i < self.todos.0.len() {
                    self.todos.0.remove(i);
                    self.todos.save();
                }
            }
            Action::English(on) => {
                lang::set_english(on);
                settings::save(self.theme, self.skin, self.effect);
                let _ = self.system_tx.send(system::Cmd::Refresh);
            }
            Action::Features => self.features_page = !self.features_page,
            Action::FeaturePick(f) => self.feature_at = f,
            Action::Feature(f) => {
                // Ders sürerken odağı kapatmak kuralları delmek olurdu.
                if f == Feature::Focus && self.focus.on() {
                    self.tell(lang::t("Ders sürerken odak kapatılamaz").into());
                    return;
                }
                self.feature_at = f;
                let now = settings::features().flipped(f);
                settings::set_features(now);
                settings::save(self.theme, self.skin, self.effect);
                match f {
                    Feature::Usage => usage::OFF.store(!now.on(f), std::sync::atomic::Ordering::Relaxed),
                    Feature::Search if !now.on(f) => unsafe {
                        let _ = UnregisterHotKey(Some(self.hwnd), HOTKEY_SEARCH);
                        self.hotkey = false;
                    },
                    _ => {}
                }
            }
            Action::BlenderTrack => {
                blender::install(self.blender_on != Some(true));
                self.blender_on = blender::available().then(blender::installed);
            }
            Action::Autostart => {
                start_with_windows(!self.autostart);
                self.autostart = starts_with_windows();
            }
            Action::Sound(sound::Choice::Own) => unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_SOUND_FILE, WPARAM(0), LPARAM(0));
            },
            Action::Sound(choice) => self.sound.choose(choice),
            Action::SoundEverywhere => self.sound.toggle_everywhere(),
            Action::Effect(effect) => {
                self.effect = effect;
                settings::save(self.theme, self.skin, effect);
            }
            Action::Skin(skin) => {
                self.skin = skin;
                settings::save(self.theme, skin, self.effect);
                self.read_paper();
                let mut r = RECT::default();
                if skin == Skin::Glass && unsafe { GetWindowRect(self.hwnd, &mut r) }.is_ok() {
                    // Barın kendisi görüntüye girmesin diye bir an gizlenir.
                    unsafe {
                        let _ = ShowWindow(self.hwnd, SW_HIDE);
                        let _ = DwmFlush();
                        self.renderer.capture_backdrop(r.left, r.top);
                        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                    }
                }
            }
            Action::Toggle if self.shown.as_deref() == Some(SPOTIFY) => {
                search::open(SPOTIFY);
                self.launched = Some(Instant::now());
                self.offer_spotify();
            }
            Action::Toggle => drop(self.media.send(Cmd::Toggle)),
            Action::Next => drop(self.media.send(Cmd::Next)),
            Action::Prev => drop(self.media.send(Cmd::Prev)),
            Action::Mute => {
                if let Some(v) = &self.volume {
                    let _ = v.set_muted(!self.level.muted);
                }
                self.read_volume();
            }
        }
        self.redraw();
    }

    fn read_tones(&mut self) {
        let c = self.theme.color(0.55);
        let cover = self.track.as_ref().and_then(|t| t.cover.as_ref());
        self.tones_to = cover.map_or([calm([c[0], c[1], c[2]]); 2], |c| cover_tones(&c.pixels));
        // Oynayan bir şey yoksa geçiş de olmaz, rengi hemen al.
        if self.wave_at.is_none() {
            self.tones = self.tones_to;
        }
    }

    fn on_render(&mut self) {
        for new in std::mem::take(&mut *self.render_shared.lock().unwrap()) {
            if let Some(text) = &new.notice {
                self.notice = Some((text.clone(), None));
            }
            self.render = new;
        }
        self.show_notice();
        if self.anim.is_none() {
            self.redraw();
        }
    }

    /// Haber gelince şerit kendiliğinden açılır, birkaç saniye sonra kapanır.
    fn show_notice(&mut self) {
        match &mut self.notice {
            Some((_, at @ None)) if !self.hidden && self.mode != Mode::Panel => {
                *at = Some(Instant::now());
                self.sound.play();
                if self.mode == Mode::Line {
                    self.go(Mode::Strip);
                }
            }
            Some((_, Some(at))) if at.elapsed() > NOTICE_FOR => {
                self.notice = None;
                self.redraw();
            }
            _ => {}
        }
    }

    fn read_paper(&mut self) {
        if let Ok(c) = cover::wallpaper() {
            self.paper = main_color(&c.pixels);
        }
    }

    /// Bar açıkken fareyi izler: dışarı çıkınca şerit, dışarı tıklayınca panel kapanır.
    fn on_pointer_tick(&mut self) {
        let clicked = [VK_LBUTTON, VK_RBUTTON]
            .iter()
            .fold(false, |c, k| unsafe { GetAsyncKeyState(k.0 as i32) } != 0 || c);
        let asking = self.asks.first().is_some_and(|a| a.1.is_some());
        let telling = self.mode == Mode::Strip && (asking || self.notice.as_ref().is_some_and(|n| n.1.is_some()));
        if self.pressed.is_some() || telling || self.pointer_inside() {
            self.outside = 0;
            return;
        }
        if self.hover.take().is_some() {
            self.redraw();
        }
        self.outside += 1;
        let left = match self.mode {
            Mode::Strip => self.outside >= LEAVE_TICKS,
            Mode::Card => self.outside >= CARD_TICKS,
            _ => false,
        };
        if clicked || left {
            self.go(Mode::Line);
        }
    }

    fn check_fullscreen(&mut self) {
        let full = unsafe {
            let fg = GetForegroundWindow();
            let mut r = RECT::default();
            let mut class = [0u16; 64];
            let n = GetClassNameW(fg, &mut class).max(0) as usize;
            let m = self.mon_rect;
            !fg.is_invalid()
                && fg != self.hwnd
                && MonitorFromWindow(fg, MONITOR_DEFAULTTONULL) == self.monitor
                && GetWindowRect(fg, &mut r).is_ok()
                && is_fullscreen(
                    [r.left, r.top, r.right, r.bottom],
                    [m.left, m.top, m.right, m.bottom],
                    GetWindowLongPtrW(fg, GWL_STYLE) as u32,
                    &String::from_utf16_lossy(&class[..n]),
                )
        };
        // Tanınmayan bir oyun tam ekran açılırsa soru yine görünmeli.
        let full = full && !self.asks.first().is_some_and(|a| a.1.is_some() && !matches!(a.0, Ask::Message(..)));
        if full != self.hidden {
            self.hidden = full;
            if full {
                self.go(Mode::Line);
            }
            unsafe {
                let _ = ShowWindow(self.hwnd, if full { SW_HIDE } else { SW_SHOWNOACTIVATE });
            }
        }
    }

    /// Ekran veya ölçek değişince yerini ve çizim boyutunu yeniler.
    fn place(&mut self) {
        recorder::step("ekran");
        let (monitor, rect, scale) = primary_monitor();
        self.monitor = monitor;
        self.mon_rect = rect;
        if scale != self.renderer.scale
            && let Ok(r) = Renderer::new(scale)
        {
            self.renderer = r;
        }
        let x = (rect.left + rect.right - (WIN_W * scale) as i32) / 2;
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, rect.top, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        }
        self.redraw();
    }
}

/// Pencereyi öne getirir; başka masaüstündeyse Windows oraya kendisi geçer.
fn go_to_window(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindowAsync(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Masaüstleri arasında Ctrl+Win+ok ile geçer; Windows bunun için açık bir işlev sunmuyor.
fn switch_desktop(steps: i32) {
    let arrow = if steps > 0 { VK_RIGHT } else { VK_LEFT };
    let key = |vk: VIRTUAL_KEY, up: bool| {
        let extended = if vk == VK_LCONTROL { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_EXTENDEDKEY };
        let flags = if up { extended | KEYEVENTF_KEYUP } else { extended };
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: flags, ..Default::default() } } }
    };
    if steps == 0 {
        return;
    }
    let mut keys = vec![key(VK_LCONTROL, false), key(VK_LWIN, false)];
    for _ in 0..steps.abs() {
        keys.extend([key(arrow, false), key(arrow, true)]);
    }
    keys.extend([key(VK_LWIN, true), key(VK_LCONTROL, true)]);
    unsafe { SendInput(&keys, size_of::<INPUT>() as i32) };
}

fn point(l: LPARAM) -> (i32, i32) {
    ((l.0 & 0xFFFF) as i16 as i32, ((l.0 >> 16) & 0xFFFF) as i16 as i32)
}

/// Dosya penceresi kapanana kadar döner, o yüzden uygulama kilitli değilken açılır.
fn pick_sound(hwnd: HWND) {
    let mut path = [0u16; 1024];
    let mut ask = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: w!("WAV\0*.wav\0"),
        lpstrFile: PWSTR(path.as_mut_ptr()),
        nMaxFile: path.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    if unsafe { GetOpenFileNameW(&mut ask) }.as_bool() {
        let n = path.iter().position(|c| *c == 0).unwrap_or(path.len());
        let path = String::from_utf16_lossy(&path[..n]);
        with_app(|a| {
            a.sound.choose_file(path);
            a.redraw();
        });
    }
}

/// Ctrl+V; odak kullanıcının penceresinde olduğu için oraya yapışır.
fn press_paste() {
    let key = |vk: VIRTUAL_KEY, up: bool| {
        let flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: flags, ..Default::default() } } }
    };
    let v = VIRTUAL_KEY(b'V' as u16);
    let keys = [key(VK_LCONTROL, false), key(v, false), key(v, true), key(VK_LCONTROL, true)];
    unsafe { SendInput(&keys, size_of::<INPUT>() as i32) };
}

/// PNG olarak uygulamanın klasörüne yazar.
fn save_capture(px: &[u8], w: u32, h: u32) -> Option<(Data, String)> {
    let data = clip::from_pixels(px, w, h)?;
    let Data::Image { png, .. } = &data else { return None };
    let t = unsafe { GetLocalTime() };
    let folder = settings::data_file("ekran");
    std::fs::create_dir_all(&folder).ok()?;
    let name = format!(
        "Perch {}-{:02}-{:02} {:02}.{:02}.{:02}.png",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    );
    let path = folder.join(name);
    std::fs::write(&path, png.as_slice()).ok()?;
    Some((data, path.to_string_lossy().into_owned()))
}

/// Seçim ekranı uygulama kilitli değilken açılır; bar görüntüye girmez.
fn start_capture(hwnd: HWND, want: Want) {
    with_app(|a| {
        a.go(Mode::Line);
        a.anim = None;
        a.shape = Mode::Line.shape(a.rows);
        a.redraw();
    });
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
    let done = |want, got| {
        with_app(|a| a.on_captured(want, got));
    };
    if capture::start(want, done).is_err() {
        done(want, None);
    }
}

/// Sürükleme bitene kadar döner, o yüzden uygulama kilitli değilken çağrılır.
fn drag_out(hwnd: HWND, i: usize) {
    let job = with_app(|a| {
        let one = a.shelf.items.get(i).map(|p| vec![p.clone()]);
        (one.unwrap_or_else(|| a.shelf.items.clone()), a.moving)
    });
    let Some((paths, moving)) = job else { return };
    let _ = shelf::drag(hwnd, &paths, moving);
    with_app(|a| {
        if a.shelf.forget_missing() {
            a.shelf.save();
        }
        a.redraw();
    });
}

/// Kaydeder ve hemen çıkar. Müzik, ses ve disk işleri o sırada başka iş
/// parçacıklarında sürer; parçaları sırayla sökmeye çalışmak onların altından
/// belleği çeker ve program çökerdi. Kalanı Windows temizler.
fn quit(hwnd: HWND, restore: bool, code: u32) -> ! {
    with_app(|a| {
        let _ = usage::save(&a.usage.lock().unwrap());
        a.focus.save_session();
        a.site.publish(None);
        a.converter.cancel();
    });
    // Bar yokken bildirimler susturulmuş kalmasın. Bilgisayar kapanırken bu iş
    // bir sonraki açılışa kalır.
    if restore {
        let _ = quiet::set(false);
    }
    unsafe {
        let _ = RevokeDragDrop(hwnd);
        let _ = TerminateProcess(GetCurrentProcess(), code);
    }
    std::process::abort()
}

/// Ses kanalları gösterilecek Discord sunucularını diskten okur.
fn load_discord_servers() -> Vec<String> {
    let text = std::fs::read_to_string(settings::data_file(DISCORD_SERVERS_FILE)).unwrap_or_default();
    let mut out = Vec::new();
    for line in text.lines() {
        let id = line.trim();
        if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) && !out.iter().any(|x| x == id) {
            out.push(id.to_string());
        }
    }
    out
}

fn save_discord_servers(list: &[String]) {
    let _ = std::fs::write(settings::data_file(DISCORD_SERVERS_FILE), list.join("\n"));
}

/// Eski adıyla (PCBar) açılışa eklenmişse kaydı yeni ada taşır.
fn carry_autostart() {
    let run = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
    unsafe {
        if RegGetValueW(HKEY_CURRENT_USER, run, w!("PCBar"), RRF_RT_ANY, None, None, None) == ERROR_SUCCESS {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, run, w!("PCBar"));
            start_with_windows(true);
        }
    }
}

/// Kendini Windows'la birlikte açılanlara ekler veya çıkarır.
fn start_with_windows(on: bool) {
    let run = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
    unsafe {
        if on {
            let Ok(exe) = std::env::current_exe() else { return };
            let line = windows::core::HSTRING::from(format!("\"{}\"", exe.display()));
            let bytes = (line.len() as u32 + 1) * 2;
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, run, w!("Perch"), REG_SZ.0, Some(line.as_ptr().cast()), bytes);
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, run, w!("Perch"));
        }
    }
}

fn starts_with_windows() -> bool {
    let run = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
    unsafe { RegGetValueW(HKEY_CURRENT_USER, run, w!("Perch"), RRF_RT_ANY, None, None, None) == ERROR_SUCCESS }
}

fn show_menu(hwnd: HWND) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let auto = starts_with_windows();
        let check = if auto { MF_STRING | MF_CHECKED } else { MF_STRING };
        let _ = AppendMenuW(menu, check, MENU_AUTOSTART, &HSTRING::from(lang::t("Windows açılınca başlat")));
        let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT, &HSTRING::from(lang::t("Perch'i kapat")));
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(hwnd);
        let choice = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY, p.x, p.y, None, hwnd, None);
        let _ = DestroyMenu(menu);
        match choice.0 as usize {
            MENU_QUIT => drop(DestroyWindow(hwnd)),
            MENU_AUTOSTART => start_with_windows(!auto),
            _ => {}
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled = match msg {
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP => with_app(|a| {
            let (x, y) = point(lp);
            let (x, y) = (x as f32 / a.renderer.scale, y as f32 / a.renderer.scale);
            match msg {
                WM_MOUSEMOVE => a.on_move(x, y),
                WM_LBUTTONDOWN => a.on_down(x, y),
                _ => a.on_up(x, y),
            }
        }),
        WM_RBUTTONUP => {
            show_menu(hwnd);
            Some(())
        }
        WM_MOUSEWHEEL => with_app(|a| {
            if a.mode != Mode::Line {
                let steps = (wp.0 >> 16) as i16 as f32 / WHEEL_DELTA as f32;
                // Tekerlek mesajı yeri ekrana göre verir.
                let mut p = POINT { x: point(lp).0, y: point(lp).1 };
                unsafe {
                    let _ = ScreenToClient(hwnd, &mut p);
                }
                a.on_wheel(steps, (p.x as f32 / a.renderer.scale, p.y as f32 / a.renderer.scale));
            }
        }),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_CAPTURECHANGED => with_app(|a| {
            a.pressed = None;
            a.seek_preview = None;
            a.swipe = 0.0;
            a.carry = None;
        }),
        WM_HOTKEY => with_app(|a| match wp.0 as i32 {
            HOTKEY_SEARCH if a.hidden => {}
            HOTKEY_SEARCH if a.tab != Tab::Search => a.set_tab(Tab::Search),
            HOTKEY_QUOTA if a.hidden => {}
            HOTKEY_QUOTA => a.toggle_card(),
            _ => a.go(Mode::Line),
        }),
        WM_CHAR => with_app(|a| a.on_char(wp.0 as u32)),
        WM_KEYDOWN => with_app(|a| a.on_key(VIRTUAL_KEY(wp.0 as u16))),
        // Alt bırakılınca Windows menü aramasın, sonraki harf kaybolur.
        WM_SYSKEYUP | WM_SYSCHAR => Some(()),
        // Arama açıkken başka pencereye geçildi.
        WM_KILLFOCUS => with_app(|a| {
            if a.mode == Mode::Panel && a.tab == Tab::Search {
                a.back_to = HWND::default();
                a.go(Mode::Line);
            } else if std::mem::take(&mut a.typing) {
                a.back_to = HWND::default();
                a.redraw();
            }
        }),
        WM_SEARCH => with_app(App::on_results),
        WM_RENDER => with_app(App::on_render),
        WM_FOCUS => with_app(App::on_enforced),
        WM_NOTION => with_app(App::on_notion),
        WM_MAIL => with_app(App::on_mail),
        WM_DISCORD => with_app(App::on_discord),
        WM_CLAUDE => with_app(App::on_claude),
        WM_SHELF => with_app(App::on_shelf_news),
        WM_CLIPBOARDUPDATE => with_app(App::on_clipboard),
        WM_CLIP => with_app(App::on_arrived),
        WM_SOUND_FILE => {
            pick_sound(hwnd);
            Some(())
        }
        WM_CAPTURE => {
            start_capture(hwnd, [Want::Area, Want::Text, Want::Color][wp.0.min(2)]);
            Some(())
        }
        WM_DRAGOUT => {
            drag_out(hwnd, wp.0);
            Some(())
        }
        WM_TIMER => with_app(|a| match wp.0 {
            T_DWELL => {
                unsafe {
                    let _ = KillTimer(Some(hwnd), T_DWELL);
                }
                if a.mode == Mode::Line && a.pointer_inside() {
                    a.go(Mode::Strip);
                }
            }
            T_POINTER => a.on_pointer_tick(),
            T_WAVE => {
                if a.anim.is_none() {
                    a.step_wave();
                    if a.island_open {
                        // Yavaş hareketlere saniyede on beş kare yeter.
                        if a.frames % 2 == 0 {
                            a.redraw();
                        }
                        return;
                    }
                    let quiet = a.mode == Mode::Panel && a.carry.is_none();
                    a.paint(quiet);
                }
            }
            T_SECOND => {
                a.check_fullscreen();
                a.play_launched();
                a.check_plans();
                a.show_notice();
                if a.mode != Mode::Line && a.anim.is_none() {
                    a.read_volume();
                    if a.confirm.is_some_and(|c| c.1.elapsed() > CONFIRM_FOR) {
                        a.confirm = None;
                    }
                    a.ticks += 1;
                    if a.mode == Mode::Panel && a.ticks % 2 == 0 {
                        let _ = a.system_tx.send(system::Cmd::Refresh);
                    }
                    a.redraw();
                }
            }
            _ => {}
        }),
        WM_TRACK => with_app(App::on_media),
        WM_SYSTEM => with_app(App::on_system),
        WM_BATTERY => with_app(|a| {
            let new = a.batteries_shared.lock().unwrap().clone();
            if new != a.batteries {
                a.batteries = new;
                if a.anim.is_none() {
                    a.redraw();
                }
            }
        }),
        WM_FOREGROUND => with_app(|a| {
            a.on_switch();
            a.check_fullscreen();
            unsafe {
                let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            }
        }),
        WM_DISPLAYCHANGE | WM_DPICHANGED => with_app(|a| a.place()),
        WM_DESTROY => {
            quit(hwnd, true, 0)
        }
        // Arka plan işi olan bir özellik açıldı ya da kapandı.
        WM_AGAIN => quit(hwnd, true, keeper::AGAIN),
        // Bilgisayar kapanıyor: son dakikaların ekran süresi kaybolmasın.
        WM_ENDSESSION if wp.0 != 0 => quit(hwnd, false, 0),
        _ => None,
    };
    match handled {
        Some(()) => LRESULT(0),
        None => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

unsafe extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    with_app(|a| unsafe {
        let _ = PostMessageW(Some(a.hwnd), WM_FOREGROUND, WPARAM(0), LPARAM(0));
    });
}

fn main() -> Result<()> {
    if !std::env::args().any(|a| a == keeper::BAR) {
        keeper::run();
        return Ok(());
    }
    #[cfg(feature = "nobetci")]
    guard::install();
    recorder::install();
    #[cfg(debug_assertions)]
    recorder::break_on_purpose();
    unsafe {
        let _instance = CreateMutexW(None, true, w!("Perch.TekKopya"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        OleInitialize(None)?;

        let class = w!("Perch");
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class,
            ..Default::default()
        });
        let style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let hwnd =
            CreateWindowExW(style, class, w!("Perch"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None)?;

        let shared = Arc::new(Mutex::new(Media::default()));
        // Hangi arka plan işlerinin başlayacağını ayarlar söyler.
        let (theme, skin, effect) = settings::load();
        let started = settings::features();
        usage::OFF.store(!started.on(Feature::Usage), std::sync::atomic::Ordering::Relaxed);
        let (slot, target) = (shared.clone(), hwnd.0 as isize);
        let media = media::start(move |track| {
            *slot.lock().unwrap() = track;
            let _ = PostMessageW(Some(HWND(target as *mut _)), WM_TRACK, WPARAM(0), LPARAM(0));
        });

        let system_shared = Arc::new(Mutex::new(None));
        let slot = system_shared.clone();
        let system_tx = system::start(move |snapshot| {
            *slot.lock().unwrap() = Some(snapshot);
            let _ = PostMessageW(Some(HWND(target as *mut _)), WM_SYSTEM, WPARAM(0), LPARAM(0));
        });

        let results_shared = Arc::new(Mutex::new(Results::default()));
        let slot = results_shared.clone();
        let found = move |results| {
            *slot.lock().unwrap() = results;
            let _ = PostMessageW(Some(HWND(target as *mut _)), WM_SEARCH, WPARAM(0), LPARAM(0));
        };
        let search_tx = if started.on(Feature::Search) { search::start(found) } else { search::off() };

        let render_shared = Arc::new(Mutex::new(Vec::new()));
        let slot = render_shared.clone();
        blender::start(move |status| {
            slot.lock().unwrap().push(status);
            let _ = PostMessageW(Some(HWND(target as *mut _)), WM_RENDER, WPARAM(0), LPARAM(0));
        });

        let notion_shared = Arc::new(Mutex::new(notion::Status::default()));
        let slot = notion_shared.clone();
        let notion_tx = notion::start(move |status| {
            *slot.lock().unwrap() = status;
            let _ = PostMessageW(Some(HWND(target as *mut _)), WM_NOTION, WPARAM(0), LPARAM(0));
        });

        let mail_news = Arc::new(Mutex::new(Vec::new()));
        let slot = mail_news.clone();
        let heard = move |news| {
            slot.lock().unwrap().push(news);
            let _ = PostMessageW(Some(HWND(target as *mut _)), WM_MAIL, WPARAM(0), LPARAM(0));
        };
        let mail = if started.on(Feature::Mail) { mail::start(heard) } else { mail::off() };

        let discord_servers = load_discord_servers();
        let discord_news = Arc::new(Mutex::new(Vec::new()));
        let slot = discord_news.clone();
        let told = move |news| {
            slot.lock().unwrap().push(news);
            let _ = PostMessageW(Some(HWND(target as *mut _)), WM_DISCORD, WPARAM(0), LPARAM(0));
        };
        let discord = if started.on(Feature::Discord) {
            discord::start(discord_servers.clone(), told)
        } else {
            discord::off()
        };

        let shelf_news = Arc::new(Mutex::new(Vec::new()));
        let slot = shelf_news.clone();
        let converter = convert::Converter::start(move |status| {
            slot.lock().unwrap().push(ShelfNews::Convert(status));
            let _ = PostMessageW(Some(HWND(target as *mut _)), WM_SHELF, WPARAM(0), LPARAM(0));
        });

        let enforced = Arc::new(Mutex::new(Vec::new()));
        let slot = enforced.clone();
        let order_tx = enforce::start(move |event| {
            slot.lock().unwrap().push(event);
            let _ = PostMessageW(Some(HWND(target as *mut _)), WM_FOCUS, WPARAM(0), LPARAM(0));
        });

        let batteries_shared = Arc::new(Mutex::new(Vec::new()));
        let slot = batteries_shared.clone();
        let battery_tx = battery::start(move |all| {
            *slot.lock().unwrap() = all;
            let _ = PostMessageW(Some(HWND(target as *mut _)), WM_BATTERY, WPARAM(0), LPARAM(0));
        });

        let (monitor, mon_rect, scale) = primary_monitor();
        let spotify = RegGetValueW(HKEY_CLASSES_ROOT, w!("spotify"), None, RRF_RT_ANY, None, None, None);
        let search_key = started.on(Feature::Search)
            && RegisterHotKey(Some(hwnd), HOTKEY_SEARCH, MOD_ALT | MOD_NOREPEAT, VK_SPACE.0 as u32).is_ok();
        // Kota kartı Pause tuşunda; başka program aldıysa sessizce geçilir.
        let _ = RegisterHotKey(Some(hwnd), HOTKEY_QUOTA, MOD_NOREPEAT, VK_PAUSE.0 as u32);
        let mut app = App {
            hwnd,
            renderer: Renderer::new(scale)?,
            monitor,
            mon_rect,
            mode: Mode::Line,
            shape: Mode::Line.shape(ROWS),
            anim: None,
            hits: Vec::new(),
            hover: None,
            pressed: None,
            seek_preview: None,
            outside: 0,
            hidden: false,
            track: None,
            players: Vec::new(),
            shown: None,
            has_spotify: spotify == ERROR_SUCCESS,
            launched: None,
            was_playing: false,
            shared,
            media,
            volume: None,
            level: Level::default(),
            theme,
            phase: 0.0,
            energy: 0.0,
            wave_at: None,
            system: Snapshot::default(),
            system_shared,
            system_tx,
            confirm: None,
            rows: ROWS,
            scrolls: [0; 5],
            blender_on: None,
            autostart: false,
            sound: sound::Sound::load(),
            ticks: 0,
            frames: 0,
            batteries: Vec::new(),
            batteries_shared,
            battery_tx,
            tab: Tab::Home,
            skin,
            paper: [0.3; 3],
            down: (0.0, 0.0),
            swipe: 0.0,
            swiped_at: Instant::now(),
            carry: None,
            query: String::new(),
            items: Vec::new(),
            results: Results::default(),
            results_shared,
            search_tx,
            selected: 0,
            scroll: 0,
            hotkey: search_key,
            started,
            features_page: false,
            feature_at: Feature::Search,
            back_to: HWND::default(),
            usage: usage::start(),
            week: false,
            shelf: Shelf::load(),
            moving: false,
            shelf_page: ShelfPage::Files,
            shelf_news,
            server: None,
            phone: Default::default(),
            phone_skip: Vec::new(),
            converter,
            convert_pick: String::new(),
            link: String::new(),
            convert: None,
            drop_over: false,
            clips: Clips::load(),
            arrived: Arc::default(),
            timer: Timer::load(),
            todos: Todos::load(),
            picked: Vec::new(),
            typed: String::new(),
            typing: false,
            focus: Focus::load(),
            draft: String::new(),
            editing: None,
            rules: Rules::load(),
            rules_open: false,
            site: site::Site::load(),
            quitting: None,
            skipping: false,
            report_day: None,
            calendar_open: false,
            island_open: false,
            notion: Default::default(),
            notion_shared,
            notion_tx,
            notion_open: false,
            mail,
            mail_status: Default::default(),
            mail_news,
            mail_open: false,
            discord,
            discord_status: Default::default(),
            discord_news,
            discord_avatars: HashMap::new(),
            discord_servers,
            discord_channels: false,
            discord_servers_open: false,
            discord_scroll: 0,
            messages: Vec::new(),
            unread: false,
            claude: Vec::new(),
            claude_news: Arc::default(),
            claude_open: false,
            quota: Vec::new(),
            quota_news: Arc::default(),
            quota_asked: None,
            shortcuts: Shortcuts::parse(&std::fs::read_to_string(settings::data_file(SHORTCUT_FILE)).unwrap_or_default()),
            message_popups: !settings::data_file(DISCORD_FILE).exists(),
            discord_id: String::new(),
            discord_site: None,
            code: None,
            marking: None,
            form: Default::default(),
            form_at: 0,
            attention: Default::default(),
            behind: false,
            quiet_mode: settings::data_file(QUIET_FILE).exists(),
            order: Order::default(),
            order_tx,
            enforced,
            asks: Vec::new(),
            blocked: Vec::new(),
            effect,
            tones: [[0.2; 3]; 2],
            tones_to: [[0.2; 3]; 2],
            levels: [0.0; LEVELS],
            loud: 0.0,
            render: blender::Status::default(),
            render_shared,
            notice: None,
        };
        app.read_tones();
        app.send_to_notion();
        app.read_paper();
        app.place();
        APP.with(|a| *a.borrow_mut() = Some(app));
        carry_autostart();
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let target: IDropTarget = shelf::Target { on: |e| { with_app(|a| a.on_drop(e)); } }.into();
        RegisterDragDrop(hwnd, &target)?;
        let _ = AddClipboardFormatListener(hwnd);
        SetTimer(Some(hwnd), T_SECOND, 1000, None);
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );

        let mut msg = MSG::default();
        loop {
            if with_app(|a| a.anim.is_some()) == Some(true) {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        return Ok(());
                    }
                    let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
                }
                with_app(App::frame);
                // Ekranın bir sonraki yenilemesini bekle: fazladan kare çizme.
                let _ = DwmFlush();
            } else if GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            } else {
                return Ok(());
            }
        }
    }
}
