//! Çizim. Direct2D'nin yazılım modu kullanılır: ekran kartı sürücüsünü belleğe
//! yüklemez, bu boyuttaki bir bar için yeterince hızlıdır.

use crate::blender::{Job, Work};
use crate::capture::{self, Want};
use crate::claude;
use crate::clip::{Clip, Data};
use crate::convert::{self, Recipe};
use crate::cover::{self, Cover};
use crate::discord;
use crate::focus::Focus;
use crate::island::Island;
use crate::lang::{self, english, percent, t};
use crate::settings;
use crate::logic::*;
use crate::notion::{Fail, Status};
use crate::mail;
use crate::phone;
use crate::quota;
use crate::plan::{Timer, Todo};
use crate::report::{Calendar, Race, Report, WEEKS, month_name};
use crate::rules::{Rules, Verdict, exe_of};
use crate::search::{Item, Kind, Results};
use crate::shortcuts::{self, Shortcut};
use crate::shelf;
use crate::sound::{Choice, Sound};
use crate::system::{AppRow, Snapshot, Win};
use crate::usage::{self, Log};
use crate::volume::Level;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};
use windows::Win32::UI::WindowsAndMessaging::{
    DI_NORMAL, DestroyIcon, DrawIconEx, ULW_ALPHA, UPDATELAYEREDWINDOWINFO, UpdateLayeredWindowIndirect,
};
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

mod island;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    /// Özellik listesini açar veya kapatır.
    Features,
    FeaturePick(Feature),
    /// Özelliği açar veya kapatır.
    Feature(Feature),
    Toggle,
    Next,
    Prev,
    Mute,
    Seek,
    Volume,
    Color(Theme),
    /// Şarkıyı çalan uygulamanın sesi.
    SongVolume(u64),
    SongMute(u64),
    /// Ses karıştırıcıda bir uygulama.
    MixVolume(u64),
    MixMute(u64),
    /// Pencereye git / pencereyi kapat.
    Go(isize),
    CloseWindow(isize),
    Desktop(usize),
    CloseApp(u64),
    OpenApp(u64),
    Tab(Tab),
    /// Kapak ve şarkı adı: yana kaydırınca oynatıcı değişir.
    Swipe,
    Player(usize),
    Result(usize),
    ResultFolder(usize),
    Week(bool),
    ShelfItem(usize),
    ShelfRemove(usize),
    ShelfAll,
    ShelfClear,
    ShelfMove(bool),
    MailPage,
    MailSite,
    MailConnect,
    MailLeave,
    /// Son gelen doğrulama kodunu kopyalar.
    MailCopy,
    DiscordSite,
    /// Yönlendirme adresini kopyalar.
    DiscordAddress,
    DiscordConnect,
    DiscordAgain,
    DiscordUnlink,
    DiscordMic,
    DiscordEars,
    /// Ses kanalından çıkar.
    DiscordLeave,
    DiscordBack,
    /// Ses kanalları listesini açar veya kapatır.
    DiscordChannels,
    /// Sunucu seçme alt sayfasını açar veya kapatır.
    DiscordServersPage,
    /// Listedeki sunucuyu seçer veya kaldırır.
    DiscordServer(usize),
    /// Kısayolu açar; programı açıksa öne getirir.
    AppOpen(usize),
    AppRemove(usize),
    /// Panodaki adresi kısayol yapar.
    AppPaste,
    /// Claude hesaplarının sayfasını açar veya kapatır.
    ClaudePage,
    /// Hesabın Claude uygulamasını açar.
    ClaudeOpen(usize),
    /// Arama sonucunu kısayollara ekler veya çıkarır.
    ResultPin(usize),
    /// Seçili ses kanalına geçer.
    DiscordJoin(usize),
    /// Sesteki kişiyi ne kadar duyduğun.
    PersonVolume(usize),
    /// Mesajın kanalını Discord'da açar.
    DiscordMessage(usize),
    DiscordClear,
    /// Gelen mesaj şeritte görünsün mü.
    DiscordPopups,
    PhonePage,
    PhoneOpen,
    /// Dosyayı gönderilenlere ekle veya çıkar.
    PhoneToggle(usize),
    ConvertPage,
    ConvertPick(usize),
    Convert(Recipe),
    ConvertStop,
    /// Panodaki YouTube linkini indirir.
    FromLink(Recipe),
    /// Link kutusu: tıklanınca panodaki adres içine yazılır.
    LinkBox,
    DownloaderInstall,
    ConvertShow,
    FfmpegInstall,
    Skin(Skin),
    Sound(Choice),
    /// Seçilen ses Windows bildirimlerinde de çalsın.
    SoundEverywhere,
    Effect(Effect),
    English(bool),
    /// Panodan seçilen, önceki pencereye yapışır.
    ClipPaste(u64),
    ClipPin(u64),
    ClipRemove(u64),
    ClipClear,
    Capture(Want),
    PickedColor(usize),
    /// Dakika.
    TimerStart(u32),
    TimerToggle,
    TimerStop,
    TodoField,
    FocusStart,
    /// Bırakmak ister: bekleme başlar.
    FocusEnd,
    FocusStay,
    /// Bekleme bitti, gerçekten bırakır.
    FocusQuit,
    FocusNext,
    /// Yarısı çalışılmamış görev için onay.
    SkipYes,
    SkipNo,
    ReportPage,
    ReportCopy,
    CalendarPage,
    IslandPage,
    /// Rapordaki dersin sonucunu yaz.
    ReportRow(usize),
    /// Açık formun kutusu.
    FormField(usize),
    MarksSave,
    MarksSkip,
    NotionPage,
    NotionSite,
    NotionConnect,
    NotionTable,
    NotionLeave,
    CalendarDay(i64),
    /// Önceki (-1) veya sonraki (1) gün.
    ReportDay(i8),
    /// O görevin linkini açar.
    TaskLink(usize),
    TaskField,
    /// Yalnızca bildirimleri susturan mod.
    QuietMode,
    RulesPage,
    /// Tarayıcı eklentisini hazırla ve klasörünü aç.
    Extension,
    /// Listedeki programı öbür tarafa geçir / listeden çıkar.
    RuleSwap(Verdict, usize),
    RuleRemove(Verdict, usize),
    /// Açık programı listeye al.
    RuleAdd(Verdict, usize),
    Answer(bool),
    TaskEdit(usize),
    TaskUp(usize),
    TaskDown(usize),
    TaskRemove(usize),
    /// Ders ↔ mola.
    TaskRest(usize),
    TodoDone(usize),
    TodoRemove(usize),
    /// Blender takip betiğini kur veya kaldır.
    BlenderTrack,
    Autostart,
}

/// Raf sekmesinin sayfaları.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ShelfPage {
    #[default]
    Files,
    Phone,
    Convert,
}

/// Başka masaüstüne taşınmak için tutulan pencere.
#[derive(Clone, Copy)]
pub struct Carry<'a> {
    pub win: &'a Win,
    pub at: (f32, f32),
    pub over: Option<usize>,
}

/// Temanın renkleri.
#[derive(Clone, Copy)]
struct Look {
    bg: [f32; 4],
    text: [f32; 4],
    muted: [f32; 4],
    rail: [f32; 4],
    faint: [f32; 4],
    edge: [f32; 4],
    /// Vurgu renginin parlaklığı; açık zeminde koyulaşır.
    accent: f32,
}

impl Look {
    const DARK: Look = Look {
        bg: [0.075, 0.075, 0.085, 0.97],
        text: [0.96, 0.96, 0.97, 1.0],
        muted: [0.70, 0.70, 0.74, 1.0],
        rail: [1.0, 1.0, 1.0, 0.18],
        faint: [1.0, 1.0, 1.0, 0.08],
        edge: [1.0, 1.0, 1.0, 0.16],
        accent: 1.0,
    };

    fn of(skin: Skin, paper: [f32; 3]) -> Self {
        match skin {
            Skin::Dark => Self::DARK,
            Skin::Glass => {
                Self { bg: [0.06, 0.06, 0.08, 0.66], muted: [0.80, 0.80, 0.84, 1.0], ..Self::DARK }
            }
            Skin::Light => Self {
                bg: [0.965, 0.965, 0.975, 0.98],
                text: [0.10, 0.10, 0.12, 1.0],
                muted: [0.36, 0.36, 0.41, 1.0],
                rail: [0.0, 0.0, 0.0, 0.17],
                faint: [0.0, 0.0, 0.0, 0.07],
                edge: [0.0, 0.0, 0.0, 0.16],
                accent: 0.68,
            },
            Skin::Wallpaper => {
                let c = paper.map(|c| 0.045 + c * 0.20);
                Self { bg: [c[0], c[1], c[2], 0.97], muted: [0.77, 0.77, 0.81, 1.0], ..Self::DARK }
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct Hit {
    /// Tıklanabilir alan.
    pub area: Rect,
    /// Kaydırma çubuklarında gerçek çizgi.
    pub track: Rect,
    pub action: Action,
}

pub struct View<'a> {
    pub shape: Shape,
    pub mode: Mode,
    /// İçeriğin görünürlüğü, 0..1.
    pub fade: f32,
    pub track: Option<&'a Track>,
    pub pos: f64,
    pub volume: Level,
    pub hover: Option<Action>,
    pub theme: Theme,
    /// Dalganın ilerleyişi, radyan.
    pub phase: f32,
    /// Dalganın gücü, 0..1. Müzik durunca 0 olur ve çizgi düzleşir.
    pub energy: f32,
    pub system: &'a Snapshot,
    /// Kapatma onayı bekleyen uygulama.
    pub confirm: Option<u64>,
    pub rows: usize,
    pub batteries: &'a [Battery],
    pub tab: Tab,
    pub skin: Skin,
    /// Duvar kağıdının baskın rengi.
    pub paper: [f32; 3],
    pub players: &'a [Player],
    pub shown: Option<&'a str>,
    /// Oynatıcı değiştirirken şarkı bilgisinin kayması.
    pub swipe: f32,
    pub carry: Option<Carry<'a>>,
    pub query: &'a str,
    pub items: &'a [Item],
    pub results: &'a Results,
    pub selected: usize,
    pub scroll: usize,
    /// Arama kısayolu alınabildi mi.
    pub hotkey: bool,
    pub usage: &'a Log,
    pub today: i64,
    pub week: bool,
    pub shelf: &'a [String],
    pub shelf_page: ShelfPage,
    pub mail: &'a mail::Status,
    pub mail_open: bool,
    pub discord: &'a discord::Status,
    /// Discord kullanıcı avatarları (kimlik -> 64×64 kare kapak).
    pub discord_avatars: &'a HashMap<String, Arc<Cover>>,
    /// Ses kanalları gösterilen sunucu kimlikleri.
    pub discord_servers: &'a [String],
    /// Ses kanalındayken kanal listesi mi gösteriliyor.
    pub discord_channels: bool,
    /// Sunucu seçme alt sayfası açık mı.
    pub discord_servers_open: bool,
    /// Kanal veya sunucu listesinin kaydırması.
    pub discord_scroll: usize,
    /// Son mesajlar ve günün kaçıncı saniyesinde geldikleri.
    pub messages: &'a [(discord::Message, u32)],
    pub unread: bool,
    pub message_popups: bool,
    /// Son gelen doğrulama kodu.
    pub code: Option<&'a str>,
    /// Telefon sayfasının adresi; ağ yoksa boş.
    pub phone_url: &'a str,
    pub phone: &'a phone::Status,
    /// Gönderilmeyecek dosyalar.
    pub phone_skip: &'a [String],
    pub convert_pick: &'a str,
    /// Dönüştür sayfasındaki kutuya yapıştırılan YouTube linki.
    pub link: &'a str,
    pub convert: Option<&'a convert::Status>,
    pub moving: bool,
    pub drop_over: bool,
    pub clips: &'a [&'a Clip],
    pub timer: &'a Timer,
    pub picked: &'a [[u8; 3]],
    pub todos: &'a [Todo],
    pub typed: &'a str,
    pub typing: bool,
    pub focus: &'a Focus,
    pub rules: &'a Rules,
    pub rules_open: bool,
    /// Listelerde olmayan açık programların yolları.
    pub unlisted: &'a [String],
    pub quiet_mode: bool,
    /// Bırakmak için kalan bekleme; 0 ise onay beklenir.
    pub quitting: Option<u32>,
    /// "Gerçekten bitti mi?" soruluyor.
    pub skipping: bool,
    pub report: Option<&'a Report>,
    pub calendar: Option<&'a Calendar>,
    pub island: Option<&'a Island>,
    pub race: Option<Race>,
    /// Sonucu yazılan dersin adı.
    pub marking: Option<&'a str>,
    pub notion: &'a Status,
    pub notion_open: bool,
    /// Açık formun kutuları ve yazılanı.
    pub form: &'a [String; 4],
    pub form_at: usize,
    pub worked_today: u32,
    /// Bugün ders dışında en çok vakit alan site.
    pub top_site: Option<(&'a str, u32)>,
    /// Odak sırasında kapatılan son program ve kaç kez kapatıldığı.
    pub blocked: Option<&'a str>,
    pub shortcuts: &'a [Shortcut],
    pub claude: &'a [claude::Account],
    pub claude_open: bool,
    /// Antigravity kotası; kurulu değilse boş.
    pub quota: &'a [quota::Quota],
    /// Şeritte cevap bekleyen soru ve iki düğmesi.
    pub ask: Option<(&'a str, &'a str, &'a str)>,
    /// Şeritteki gelen mesajın yazarı (kimlik, ad).
    pub ask_face: Option<(&'a str, &'a str)>,
    /// Ders planının yazma kutusu ve düzenlenen görev.
    pub draft: &'a str,
    pub editing: Option<usize>,
    /// Günün saniyesi; saatler buna göre yazılır.
    pub clock: u32,
    /// Uygulamalar ve ilk dört masaüstünün kaydırması.
    pub scrolls: [usize; 5],
    pub blender_on: Option<bool>,
    pub autostart: bool,
    /// Ayarlarda özellik listesi mi açık, hangisi anlatılıyor, yeniden açılış bekliyor mu.
    pub features_page: bool,
    pub feature_at: Feature,
    pub restart: bool,
    pub sound: &'a Sound,
    pub effect: Effect,
    /// Kapağın iki rengi; şarkı değişince yavaşça geçer.
    pub tones: [[f32; 3]; 2],
    /// Son ses yükseklikleri, yenisi başta.
    pub levels: &'a [f32; LEVELS],
    pub render: Option<&'a Job>,
    /// Arka planda çalışan Blender.
    pub work: Option<&'a Work>,
    pub now: f64,
    /// Şeritte kısa süre gösterilen haber.
    pub notice: Option<&'a str>,
}

/// Dalga oynarken yalnızca bu alan yeniden çizilir (şarkı bölümü).
const MUSIC: Rect = Rect::new(10.0, 6.0, 432.0, 166.0);

/// Pil azalınca çizginin ve yüzdenin rengi.
const LOW: [f32; 4] = [1.0, 0.60, 0.22, 1.0];
const LINE: [f32; 4] = [0.075, 0.075, 0.085, 0.70];

const PLAY: &str = "\u{E768}";
const PAUSE: &str = "\u{E769}";
const PREV: &str = "\u{E892}";
const NEXT: &str = "\u{E893}";
/// Buzlu zemin için küçültülmüş görüntünün boyutu.
const FROST: (i32, i32) = (100, 65);

const MIC: &str = "\u{E720}";
const EARS: &str = "\u{E7F6}";
const CHAT: &str = "\u{E8BD}";
const HANGUP: &str = "\u{E778}";
const GRID: &str = "\u{E71D}";
const UNPIN: &str = "\u{E77A}";
const GLOBE: &str = "\u{E774}";
const PLUS: &str = "\u{E710}";
/// Discord sayfasında sığan mesaj, kişi, kanal ve sunucu satırları.
pub const MESSAGE_ROWS: usize = 6;
pub const CHANNEL_ROWS: usize = 9;
pub const SERVER_ROWS: usize = 9;
const PEOPLE_ROWS: usize = 7;
/// Konuşan kişinin rengi.
const TALK: [f32; 4] = [0.20, 0.78, 0.45, 1.0];

const BACKWARD: &str = "\u{E76B}";
const FORWARD: &str = "\u{E76C}";
const SWAP: &str = "\u{E8AB}";
const BAN: &str = "\u{F140}";
const FLAG: &str = "\u{E7C1}";
const CUP: &str = "\u{EC32}";
const BOOK: &str = "\u{E82D}";
const UP: &str = "\u{E70E}";
const DOWN: &str = "\u{E70D}";
const PASTE: &str = "\u{E77F}";
const WRENCH: &str = "\u{E90F}";
const PIN: &str = "\u{E718}";
const PINNED: &str = "\u{E841}";
const LINK: &str = "\u{E71B}";
const LETTERS: &str = "\u{E8D2}";
const CROP: &str = "\u{E7A8}";
const DROPPER: &str = "\u{EF3C}";
const CHECK: &str = "\u{E73E}";
const HOUSE: &str = "\u{E80F}";
const LENS: &str = "\u{E721}";
const CLOCK: &str = "\u{E916}";
const BOX: &str = "\u{E7B8}";
const PAINT: &str = "\u{E790}";
const FOLDER: &str = "\u{E838}";
const PAGE: &str = "\u{E8A5}";
const GEAR: &str = "\u{E713}";
/// Işık lekelerinin küçük görüntüsü.
const GLOW: (usize, usize) = (96, 48);
const BELL: &str = "\u{E930}";
const NOTE: &str = "\u{E8D6}";
const SPEAKER: &str = "\u{E767}";
const SILENT: &str = "\u{E74F}";
const BOLT: &str = "\u{E945}";
const CROSS: &str = "\u{E711}";
const DANGER: [f32; 4] = [1.0, 0.50, 0.47, 1.0];
/// Genel ses ve beş uygulama ayırıcı çizginin üstüne sığar.
const MIX_H: f32 = 22.0;

struct Fonts {
    small: IDWriteTextFormat,
    /// Satır atlayan açıklama yazısı.
    note: IDWriteTextFormat,
    small_right: IDWriteTextFormat,
    body: IDWriteTextFormat,
    title: IDWriteTextFormat,
    icon: IDWriteTextFormat,
    icon_small: IDWriteTextFormat,
    header: IDWriteTextFormat,
    huge: IDWriteTextFormat,
    tiny: IDWriteTextFormat,
    total: IDWriteTextFormat,
    now: IDWriteTextFormat,
    center: IDWriteTextFormat,
    /// Uzun adlar için gittikçe küçülen, satıra bölünen yazılar.
    fit: Vec<IDWriteTextFormat>,
    fit_strip: Vec<IDWriteTextFormat>,
}

pub struct Renderer {
    pub scale: f32,
    dc: HDC,
    bitmap: HBITMAP,
    #[cfg_attr(not(test), allow(dead_code))]
    bits: *mut u8,
    size: SIZE,
    target: ID2D1DCRenderTarget,
    /// Panelin değişmeyen kısmı; efekt oynarken yeniden çizilmez.
    layer: ID2D1BitmapRenderTarget,
    /// Şu an çizilen yer: ekran veya saklanan katman.
    canvas: RefCell<ID2D1RenderTarget>,
    glow: ID2D1Bitmap,
    brush: ID2D1SolidColorBrush,
    round: ID2D1StrokeStyle,
    fonts: Fonts,
    write: IDWriteFactory,
    icons: RefCell<HashMap<String, Option<ID2D1Bitmap>>>,
    cover: RefCell<Option<(Arc<Cover>, ID2D1Bitmap)>>,
    avatars: RefCell<HashMap<String, (Arc<Cover>, ID2D1Bitmap)>>,
    look: Cell<Look>,
    backdrop: RefCell<Option<ID2D1Bitmap>>,
}

impl Drop for Renderer {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

fn color(c: [f32; 4], alpha: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c[0], g: c[1], b: c[2], a: c[3] * alpha }
}

fn d2d(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F { left: r.x, top: r.y, right: r.x + r.w, bottom: r.y + r.h }
}

impl Renderer {
    pub fn new(scale: f32) -> Result<Self> {
        unsafe {
            let size = SIZE { cx: (WIN_W * scale).ceil() as i32, cy: (WIN_H * scale).ceil() as i32 };
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size.cx,
                    biHeight: -size.cy,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            SelectObject(dc, bitmap.into());

            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0 * scale,
                dpiY: 96.0 * scale,
                ..Default::default()
            })?;
            target.BindDC(dc, &RECT { left: 0, top: 0, right: size.cx, bottom: size.cy })?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = target.CreateSolidColorBrush(&color([1.0; 4], 1.0), None)?;
            let caps = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                miterLimit: 10.0,
                ..Default::default()
            };
            let round = factory.CreateStrokeStyle(&caps, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let layer =
                target.CreateCompatibleRenderTarget(None, None, None, D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE)?;
            layer.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let glow = target.CreateBitmap(
                D2D_SIZE_U { width: GLOW.0 as u32, height: GLOW.1 as u32 },
                None,
                0,
                &D2D1_BITMAP_PROPERTIES {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                },
            )?;
            Ok(Self {
                layer,
                canvas: RefCell::new(target.cast()?),
                glow,
                scale,
                dc,
                bitmap,
                bits: bits.cast(),
                size,
                target,
                brush,
                round,
                fonts: fonts(&write)?,
                write,
                icons: RefCell::default(),
                cover: RefCell::default(),
                avatars: RefCell::default(),
                look: Cell::new(Look::DARK),
                backdrop: RefCell::default(),
            })
        }
    }

    fn canvas(&self) -> ID2D1RenderTarget {
        self.canvas.borrow().clone()
    }

    pub fn draw(&self, v: &View) -> Result<Vec<Hit>> {
        self.look.set(Look::of(v.skin, v.paper));
        let mut hits = Vec::new();
        if v.mode == Mode::Panel {
            self.draw_layer(v, &mut hits)?;
        }
        unsafe {
            self.canvas().BeginDraw();
            self.canvas().Clear(None);
            self.body(v);
            if v.fade > 0.0 {
                self.canvas().PushAxisAlignedClip(&d2d(area(v)), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                match v.mode {
                    Mode::Line => {}
                    Mode::Strip => self.strip(v, &mut hits),
                    Mode::Card => self.card(v),
                    Mode::Panel => {
                        self.canvas().DrawBitmap(
                            &self.layer.GetBitmap()?,
                            None,
                            1.0,
                            D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                            None,
                        );
                        if v.tab == Tab::Home {
                            self.music(v, &mut hits);
                        }
                        self.carry(v);
                    }
                }
                self.canvas().PopAxisAlignedClip();
            }
            self.canvas().EndDraw(None, None)?;
        }
        Ok(hits)
    }

    /// Şarkı bölümü dışındaki her şeyi saydam bir katmana çizer.
    fn draw_layer(&self, v: &View, hits: &mut Vec<Hit>) -> Result<()> {
        *self.canvas.borrow_mut() = self.layer.cast()?;
        unsafe {
            self.canvas().BeginDraw();
            self.canvas().Clear(None);
            self.canvas().PushAxisAlignedClip(&d2d(area(v)), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
        match v.tab {
            Tab::Home => {
                self.mixer(v, hits);
                self.apps(v, hits);
                self.desktops(v, hits);
            }
            Tab::Search => self.search(v, hits),
            Tab::Clips => self.clips(v, hits),
            Tab::Tools => self.tools(v, hits),
            Tab::Focus => self.focus(v, hits),
            Tab::Usage => self.usage(v, hits),
            Tab::Shelf => self.shelf(v, hits),
            Tab::Discord => self.discord(v, hits),
            Tab::Apps if v.claude_open => self.claude_page(v, hits),
            Tab::Apps => self.shortcut_page(v, hits),
            Tab::Look => self.looks(v, hits),
        }
        self.batteries(v);
        self.tabs(v, hits);
        let done = unsafe {
            self.canvas().PopAxisAlignedClip();
            self.canvas().EndDraw(None, None)
        };
        *self.canvas.borrow_mut() = self.target.cast()?;
        done
    }

    /// Müzik çalarken bir kare: dalga ve efekt. Efektler yavaş aktığı için bütün
    /// panel birkaç karede bir, şarkı bölümü her karede yenilenir. Bütün panelin
    /// değişip değişmediğini söyler.
    pub fn animate(&self, v: &View, frame: u32) -> Result<bool> {
        self.look.set(Look::of(v.skin, v.paper));
        let whole = match v.effect {
            Effect::Off => false,
            Effect::Sound => frame % 2 == 0,
            Effect::Cover | Effect::Stars => frame % 3 == 0,
        };
        unsafe {
            let c = self.canvas();
            c.BeginDraw();
            let clip = if whole { Rect::new(0.0, 0.0, WIN_W, WIN_H) } else { MUSIC };
            c.PushAxisAlignedClip(&d2d(clip), D2D1_ANTIALIAS_MODE_ALIASED);
            c.Clear(None);
            self.body(v);
            if whole {
                let mode = D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR;
                c.DrawBitmap(&self.layer.GetBitmap()?, None, 1.0, mode, None);
            }
            self.music(v, &mut Vec::new());
            c.PopAxisAlignedClip();
            c.EndDraw(None, None)?;
        }
        Ok(whole)
    }

    fn effect(&self, v: &View, body: Rect, radius: f32) {
        let k = v.fade * if v.skin == Skin::Light { 0.55 } else { 1.0 };
        let t = v.phase / 4.5;
        let e = v.energy;
        match v.effect {
            Effect::Off => {}
            Effect::Cover => {
                let [a, b] = v.tones;
                let blobs = [
                    (0.16 + 0.07 * (t * 0.5).sin(), 0.25, 0.42 + 0.22 * e, a, 0.50 + 0.35 * e),
                    (0.82 + 0.06 * (t * 0.37).cos(), 0.80, 0.46 + 0.10 * e, b, 0.40 + 0.25 * e),
                    (0.55 + 0.10 * (t * 0.29).sin(), 0.05, 0.30, a, 0.20 + 0.25 * e),
                ];
                self.glow(&blobs, body, radius, k);
            }
            Effect::Sound => {
                let n = LEVELS * 2 - 1;
                let step = (body.w - 28.0) / n as f32;
                for i in 0..n {
                    let level = v.levels[i.abs_diff(LEVELS - 1)];
                    let sway = 0.72 + 0.28 * (i as f32 * 1.7 + v.phase * 0.8).sin();
                    let h = (body.h * 0.62 * level * sway).max(2.0);
                    let r = Rect::new(body.x + 14.0 + i as f32 * step, body.y + body.h - h - 1.0, step - 4.0, h);
                    let mut c = self.accent(v, i as f32 / n as f32);
                    c[3] = 0.17;
                    self.fill(r, 2.0, c, k);
                }
            }
            Effect::Stars => {
                let c = self.accent(v, 0.3);
                let blob = (0.78, 0.10, 0.45, calm([c[0], c[1], c[2]]), 0.22 + 0.40 * e);
                self.glow(&[blob], body, radius, k);
                for i in 0..70u32 {
                    // Sabit ama dağınık yerler: her yıldız kendi hızında kayar.
                    let h = |salt: u32| {
                        let mut n = (i * 7 + salt + 1).wrapping_mul(2_654_435_761);
                        n = (n ^ (n >> 15)).wrapping_mul(0x85EB_CA6B);
                        (n ^ (n >> 13)) % 1000
                    };
                    let size = 0.5 + h(1) as f32 / 1000.0 * 0.9;
                    let x = (h(2) as f32 / 1000.0 * body.w + t * size * 7.0) % body.w;
                    let y = h(3) as f32 / 1000.0 * body.h;
                    let p = (body.x + x, body.y + y);
                    if !inside(p, body, radius) {
                        continue;
                    }
                    let shine = 0.25 + 0.35 * (t * 1.3 + i as f32).sin().abs() + 0.30 * e;
                    let r = Rect::new(p.0 - size, p.1 - size, size * 2.0, size * 2.0);
                    // Bu boyda kare ile daire ayırt edilmez, kare çok daha ucuz.
                    self.set(self.look.get().text, k * shine.min(0.9));
                    unsafe { self.canvas().FillRectangle(&d2d(r), &self.brush) };
                }
            }
        }
    }

    /// Yumuşak ışık lekeleri. Küçük çizilip büyütülür: hem ucuz hem pürüzsüz.
    /// Her leke: yeri (0..1), yarıçapı, rengi, gücü.
    fn glow(&self, blobs: &[(f32, f32, f32, [f32; 3], f32)], body: Rect, radius: f32, alpha: f32) {
        let (w, h) = GLOW;
        let shape = body.h / body.w;
        let mut px = vec![0u8; w * h * 4];
        for (i, p) in px.chunks_exact_mut(4).enumerate() {
            let (x, y) = ((i % w) as f32 / (w - 1) as f32, (i / w) as f32 / (h - 1) as f32);
            let mut out = [0.0f32; 4];
            for (bx, by, r, c, power) in blobs {
                let d2 = (x - bx).powi(2) + ((y - by) * shape).powi(2);
                let a = (1.0 - d2 / (r * r)).max(0.0).powi(2) * power;
                (0..3).for_each(|k| out[k] = out[k] * (1.0 - a) + c[k] * a);
                out[3] = out[3] * (1.0 - a) + a;
            }
            for (to, from) in p.iter_mut().zip([out[2], out[1], out[0], out[3]]) {
                *to = (from * 255.0 + 0.5) as u8;
            }
        }
        unsafe {
            let _ = self.glow.CopyFromMemory(None, px.as_ptr().cast(), w as u32 * 4);
            if let Ok(brush) = self.canvas().CreateBitmapBrush(&self.glow, None, None) {
                let (kx, ky) = (body.w / w as f32, body.h / h as f32);
                brush.SetTransform(&Matrix3x2 { m11: kx, m12: 0.0, m21: 0.0, m22: ky, m31: body.x, m32: body.y });
                brush.SetOpacity(alpha);
                self.canvas().FillRoundedRectangle(&rounded(body, radius), &brush);
            }
        }
    }

    fn body(&self, v: &View) {
        let s = v.shape;
        let body = Rect::new(s.left(), s.y, s.w, s.h);
        let color = match v.mode {
            Mode::Line if low_battery(v.batteries).is_some() => LOW,
            Mode::Line => LINE,
            _ => self.look.get().bg,
        };
        if v.skin == Skin::Glass
            && v.mode != Mode::Line
            && let Some(b) = self.backdrop.borrow().as_ref()
        {
            let _ = self.frosted(b, body, s.r);
        }
        self.fill(body, s.r, color, 1.0);
        // Odak ve zamanlayıcı geri sayarken çizgi kısalır, render ilerledikçe dolar.
        let part = if v.focus.on() {
            Some(v.focus.share(v.now))
        } else if v.timer.on() {
            Some(v.timer.share(v.now))
        } else {
            v.render.map(|j| j.done())
        };
        if let (Mode::Line, Some(part)) = (v.mode, part) {
            let w = (body.w * part).max(4.0);
            self.fill(Rect { w, ..body }, s.r, self.accent(v, 0.55), 1.0);
        }
        if v.mode != Mode::Line {
            self.effect(v, body, s.r);
            // Ekranın üst kenarıyla bar arasındaki boşluk da bizim: fare en üstteyken
            // tıklama ve bırakılan dosya alttaki pencereye gitmesin. Gözle görünmez.
            self.fill(Rect::new(body.x, 0.0, body.w, s.y), 0.0, [0.0, 0.0, 0.0, 2.0 / 255.0], 1.0);
        }
        // Açık renkli pencerelerin üstünde de koyu olanların üstünde de seçilsin.
        let edge = Rect::new(body.x + 0.5, body.y + 0.5, body.w - 1.0, body.h - 1.0);
        self.set(self.look.get().edge, 1.0);
        unsafe { self.canvas().DrawRoundedRectangle(&rounded(edge, s.r), &self.brush, 1.0, None) };
    }

    /// Çizilen kareyi ekrana verir. Saydam noktalar tıklamayı alttaki pencereye bırakır.
    pub fn present(&self, hwnd: HWND, music_only: bool) -> Result<()> {
        let blend = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: 1 };
        let k = self.scale;
        let dirty = RECT {
            left: (MUSIC.x * k).floor() as i32,
            top: (MUSIC.y * k).floor() as i32,
            right: ((MUSIC.x + MUSIC.w) * k).ceil() as i32,
            bottom: ((MUSIC.y + MUSIC.h) * k).ceil() as i32,
        };
        let origin = POINT::default();
        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            hdcDst: HDC::default(),
            pptDst: std::ptr::null(),
            psize: &self.size,
            hdcSrc: self.dc,
            pptSrc: &origin,
            crKey: COLORREF(0),
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: if music_only { &dirty } else { std::ptr::null() },
        };
        unsafe { UpdateLayeredWindowIndirect(hwnd, &info).ok() }
    }

    fn accent(&self, v: &View, at: f32) -> [f32; 4] {
        let (c, k) = (v.theme.color(at), self.look.get().accent);
        [c[0] * k, c[1] * k, c[2] * k, 1.0]
    }

    fn frosted(&self, b: &ID2D1Bitmap, r: Rect, radius: f32) -> Result<()> {
        unsafe {
            let brush = self.canvas().CreateBitmapBrush(b, None, None)?;
            let (kx, ky) = (WIN_W / FROST.0 as f32, WIN_H / FROST.1 as f32);
            brush.SetTransform(&Matrix3x2 { m11: kx, m12: 0.0, m21: 0.0, m22: ky, m31: 0.0, m32: 0.0 });
            self.canvas().FillRoundedRectangle(&rounded(r, radius), &brush);
        }
        Ok(())
    }

    /// Barın arkasındaki görüntüyü küçültüp bulanıklaştırır. Yalnızca açılırken
    /// bir kez çekilir, saklanmaz.
    pub fn capture_backdrop(&self, x: i32, y: i32) {
        let (w, h) = FROST;
        let mut px = vec![0u8; (w * h * 4) as usize];
        unsafe {
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let bitmap = CreateCompatibleBitmap(screen, w, h);
            let old = SelectObject(dc, bitmap.into());
            SetStretchBltMode(dc, HALFTONE);
            let _ = StretchBlt(dc, 0, 0, w, h, Some(screen), x, y, self.size.cx, self.size.cy, SRCCOPY);
            SelectObject(dc, old);
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            GetDIBits(dc, bitmap, 0, h as u32, Some(px.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
            let _ = DeleteDC(dc);
            let _ = DeleteObject(bitmap.into());
            ReleaseDC(None, screen);
        }
        for _ in 0..3 {
            px = blur(&px, w as usize, h as usize);
        }
        *self.backdrop.borrow_mut() = self.bitmap(&px, w as u32, h as u32).ok();
    }

    pub fn drop_backdrop(&self) {
        self.backdrop.borrow_mut().take();
    }

    fn strip(&self, v: &View, hits: &mut Vec<Hit>) {
        let x = Mode::Strip.shape(0).left();
        let y = v.shape.y;
        let f = v.fade;
        if let Some((text, yes, no)) = v.ask {
            let look = self.look.get();
            // İki satırlı olan gelen mesajdır: üstte kimden, altta ne yazdığı.
            let lines = text.split_once('\n');
            if let (Some(_), Some((uid, name))) = (lines, v.ask_face)
                && v.discord_avatars.contains_key(uid)
            {
                self.avatar(uid, name, Rect::new(x + 10.0, y + 6.0, 28.0, 28.0), false, v);
            } else {
                let glyph = if lines.is_some() { CHAT } else { FLAG };
                self.text(glyph, &self.fonts.icon, Rect::new(x + 10.0, y, 28.0, 40.0), self.accent(v, 0.55), f);
            }
            if let Some((who, what)) = lines {
                self.text(who, &self.fonts.tiny, Rect::new(x + 46.0, y + 3.0, 280.0, 15.0), look.muted, f);
                self.text(what, &self.fonts.body, Rect::new(x + 46.0, y + 17.0, 280.0, 20.0), look.text, f);
            } else {
                self.fitted(text, &self.fonts.fit_strip, Rect::new(x + 46.0, y + 2.0, 280.0, 36.0), look.text, f);
            }
            self.pill(yes, Action::Answer(true), true, Rect::new(x + 334.0, y + 6.0, 88.0, 28.0), v, hits);
            self.pill(no, Action::Answer(false), false, Rect::new(x + 428.0, y + 6.0, 80.0, 28.0), v, hits);
            return;
        }
        if let Some(text) = v.notice {
            self.text(BELL, &self.fonts.icon, Rect::new(x + 10.0, y, 28.0, 40.0), self.accent(v, 0.55), f);
            self.fitted(text, &self.fonts.fit_strip, Rect::new(x + 48.0, y + 2.0, 456.0, 36.0), self.look.get().text, f);
            return;
        }
        // Pil azaldıysa sürenin yerinde o görünür; çizginin neden turuncu olduğu belli olur.
        let low = low_battery(v.batteries);
        if let Some(b) = low {
            let at = x + if v.track.is_some() { 364.0 } else { 452.0 };
            self.text(device(b.kind), &self.fonts.icon_small, Rect::new(at, y, 16.0, 40.0), LOW, f);
            self.text(&percent(b.percent as f32), &self.fonts.small_right, Rect::new(at + 12.0, y, 36.0, 40.0), LOW, f);
        }
        let voice = v.discord.voice.as_ref();
        if let (None, Some(voice)) = (v.track, voice) {
            let name = Rect::new(x + 42.0, y, 300.0, 40.0);
            self.text(CHAT, &self.fonts.icon, Rect::new(x + 10.0, y, 28.0, 40.0), self.accent(v, 0.55), f);
            let line = format!("{} · {} {}", room(voice), voice.people.len(), t("kişi"));
            self.text(&line, &self.fonts.body, name, self.look.get().text, f);
            self.talk(v, x + if low.is_some() { 370.0 } else { 440.0 }, y + 4.0, 32.0, hits);
            return;
        }
        let Some(t) = v.track else {
            self.text(NOTE, &self.fonts.icon, Rect::new(x + 10.0, y, 28.0, 40.0), self.accent(v, 0.55), f);
            self.text(lang::t("Müzik çalmıyor"), &self.fonts.body, Rect::new(x + 42.0, y, 340.0, 40.0), self.look.get().muted, f);
            return;
        };
        self.cover(v, t, Rect::new(x + 10.0, y + 6.0, 28.0, 28.0), 6.0);
        let mut left = x + 48.0;
        if v.energy > 0.01 {
            self.bars(v, left, y + 20.0);
            left += 28.0;
        }
        // Ders ve zamanlayıcı saati daha önemlidir, o sırada düğmeler panelde kalır.
        let talking = voice.is_some() && low.is_none() && !v.focus.on() && !v.timer.on();
        let name = Rect::new(left, y + 2.0, x + if talking { 350.0 } else { 364.0 } - left, 36.0);
        self.fitted(&heading(t), &self.fonts.fit_strip, name, self.look.get().text, f);
        if talking {
            self.talk(v, x + 354.0, y + 4.0, 31.0, hits);
        } else if low.is_none() && (v.focus.on() || v.timer.on()) {
            let r = Rect::new(x + 356.0, y, 56.0, 40.0);
            let left = if v.focus.on() { v.focus.clock(v.now) } else { v.timer.text(v.now) };
            self.text(&left, &self.fonts.small_right, r, self.accent(v, 0.55), f);
        } else if let (None, Some(job)) = (low, v.render) {
            self.blender_icon(v, x + 366.0, y + 12.0);
            let done = percent((job.done() * 100.0).floor());
            let r = Rect::new(x + 378.0, y, 34.0, 40.0);
            self.text(&done, &self.fonts.small_right, r, self.accent(v, 0.55), f);
        } else if let (None, Some(work)) = (low, v.work.filter(|w| w.ended.is_none())) {
            self.blender_icon(v, x + 362.0, y + 12.0);
            let r = Rect::new(x + 376.0, y, 36.0, 40.0);
            self.text(&work.clock(v.now), &self.fonts.small_right, r, self.accent(v, 0.55), f);
        } else if low.is_none() {
            self.text(&fmt_time(v.pos), &self.fonts.small_right, Rect::new(x + 364.0, y, 48.0, 40.0), self.look.get().muted, f);
        }
        self.transport(v, t, x + 416.0, y + 4.0, hits);
    }

    fn music(&self, v: &View, hits: &mut Vec<Hit>) {
        let (x, y, w, f) = (30.0, v.shape.y, 400.0, v.fade);
        if let Some(t) = v.track {
            let head = Rect::new(x, y + 10.0, w, 74.0);
            if v.players.len() > 1 {
                hits.push(Hit { area: head, track: head, action: Action::Swipe });
            }
            let f = f * (1.0 - (v.swipe.abs() / 160.0).min(0.8));
            self.shift(v.swipe, head);
            self.cover(v, t, Rect::new(x, y + 16.0, 64.0, 64.0), 10.0);
            let (tx, tw) = (x + 78.0, w - 78.0);
            let title = if t.title.is_empty() { &t.source } else { &t.title };
            self.fitted(title, &self.fonts.fit, Rect::new(tx, y + 12.0, tw, 48.0), self.look.get().text, f);
            let by = match t.artist.as_str() {
                "" => t.source.clone(),
                a => format!("{a} · {}", t.source),
            };
            self.text(&by, &self.fonts.body, Rect::new(tx, y + 60.0, tw, 22.0), self.look.get().muted, f);
            self.unshift();
            let f = v.fade;
            let rail = Rect::new(x + 52.0, y + 98.0, w - 104.0, 4.0);
            let done = if t.dur > 0.0 { (v.pos / t.dur) as f32 } else { 0.0 };
            self.text(&fmt_time(v.pos), &self.fonts.small, Rect::new(x, y + 88.0, 50.0, 24.0), self.look.get().muted, f);
            self.wave(rail, done, t.can_seek, v);
            self.text(&fmt_time(t.dur), &self.fonts.small_right, Rect::new(x + w - 50.0, y + 88.0, 50.0, 24.0), self.look.get().muted, f);
            if t.can_seek && t.dur > 0.0 {
                hits.push(slider_hit(rail, Action::Seek));
            }
            self.transport(v, t, x - 8.0, y + 124.0, hits);
            self.players(v, x + 94.0, y + 128.0, hits);
        } else {
            self.text(lang::t("Müzik çalmıyor"), &self.fonts.title, Rect::new(x, y + 14.0, w, 28.0), self.look.get().text, f);
            let hint = lang::t("Spotify veya tarayıcıda bir şey açınca burada görünür.");
            self.text(hint, &self.fonts.body, Rect::new(x, y + 42.0, w, 22.0), self.look.get().muted, f);
        }
        // Yalnızca çalan uygulamanın sesi; bilgisayarın geneli karıştırıcıda.
        if let Some(m) = song_mix(&v.system.mixer, v.track) {
            let speaker = if m.muted { SILENT } else { SPEAKER };
            self.button(speaker, Action::SongMute(m.key), x + 170.0, y + 124.0, v, self.look.get().text, hits);
            let rail = Rect::new(x + 214.0, y + 138.0, w - 254.0, 4.0);
            let level = if m.muted { 0.0 } else { m.value };
            let slide = Action::SongVolume(m.key);
            self.slider(rail, level, v.hover == Some(slide), v);
            hits.push(slider_hit(rail, slide));
            let percent = format!("{}", (level * 100.0).round());
            self.text(&percent, &self.fonts.small_right, Rect::new(x + w - 34.0, y + 128.0, 34.0, 24.0), self.look.get().muted, f);
        }
    }

    fn shift(&self, dx: f32, clip: Rect) {
        unsafe {
            self.canvas().PushAxisAlignedClip(&d2d(clip), D2D1_ANTIALIAS_MODE_ALIASED);
            self.canvas().SetTransform(&Matrix3x2 { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: dx, m32: 0.0 });
        }
    }

    fn unshift(&self) {
        unsafe {
            self.canvas().SetTransform(&Matrix3x2 { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: 0.0, m32: 0.0 });
            self.canvas().PopAxisAlignedClip();
        }
    }

    /// Açık oynatıcıların simgeleri; gösterilenin altı çizili.
    fn players(&self, v: &View, x: f32, y: f32, hits: &mut Vec<Hit>) {
        const SHOWN: usize = 3;
        if v.players.len() < 2 {
            return;
        }
        let at = v.players.iter().position(|p| Some(p.id.as_str()) == v.shown).unwrap_or(0);
        let first = at.saturating_sub(SHOWN - 1);
        for (i, p) in v.players.iter().enumerate().skip(first).take(SHOWN) {
            let area = Rect::new(x + (i - first) as f32 * 24.0, y, 24.0, 24.0);
            let action = Action::Player(i);
            if v.hover == Some(action) {
                self.fill(area, 7.0, self.look.get().rail, v.fade);
            }
            let alpha = if i == at { v.fade } else { v.fade * 0.55 };
            let r = Rect::new(area.x + 4.0, y + 3.0, 16.0, 16.0);
            match v.system.apps.iter().find(|a| a.name.eq_ignore_ascii_case(&p.name)) {
                Some(a) => self.icon(&a.path, r.x, r.y, alpha),
                None => {
                    self.fill(r, 8.0, self.look.get().rail, alpha);
                    let letter: String = p.name.chars().take(1).collect();
                    self.text(&letter, &self.fonts.fit_strip[2], r, self.look.get().text, alpha);
                }
            }
            if i == at {
                self.fill(Rect::new(area.x + 7.0, y + 21.0, 10.0, 2.0), 1.0, self.accent(v, 0.55), v.fade);
            }
            hits.push(Hit { area, track: area, action });
        }
    }

    fn mixer(&self, v: &View, hits: &mut Vec<Hit>) {
        let (x, y, w, f) = (458.0, v.shape.y, 312.0, v.fade);
        self.text(t("Ses karıştırıcı"), &self.fonts.header, Rect::new(x, y + 12.0, 150.0, 24.0), self.look.get().muted, f);
        self.palette(v, x + w, y + 24.0, hits);
        let top = y + 38.0;
        self.text(SPEAKER, &self.fonts.icon_small, Rect::new(x, top + 3.0, 16.0, 16.0), self.look.get().text, f);
        self.channel(t("Tüm bilgisayar"), v.volume, [Action::Mute, Action::Volume], top, v, hits);
        for (i, m) in v.system.mixer.iter().filter(|m| m.shown).enumerate() {
            let top = top + (i + 1) as f32 * MIX_H;
            self.icon(&m.path, x, top + 3.0, f);
            let level = Level { value: m.value, muted: m.muted };
            self.channel(&m.name, level, [Action::MixMute(m.key), Action::MixVolume(m.key)], top, v, hits);
        }
    }

    fn channel(&self, name: &str, l: Level, [mute, slide]: [Action; 2], top: f32, v: &View, hits: &mut Vec<Hit>) {
        let (x, w, f) = (458.0, 312.0, v.fade);
        self.text(name, &self.fonts.body, Rect::new(x + 24.0, top, 98.0, MIX_H), self.look.get().text, f);
        let area = Rect::new(x + 124.0, top, 22.0, MIX_H);
        if v.hover == Some(mute) {
            self.fill(area, 11.0, self.look.get().rail, f);
        }
        let glyph = if l.muted { SILENT } else { SPEAKER };
        self.text(glyph, &self.fonts.icon_small, area, if l.muted { self.look.get().muted } else { self.look.get().text }, f);
        hits.push(Hit { area, track: area, action: mute });
        let rail = Rect::new(x + 158.0, top + 9.0, 110.0, 4.0);
        let level = if l.muted { 0.0 } else { l.value };
        self.slider(rail, level, v.hover == Some(slide), v);
        let area = Rect::new(rail.x - 8.0, top, rail.w + 16.0, MIX_H);
        hits.push(Hit { area, track: rail, action: slide });
        let percent = format!("{}", (level * 100.0).round());
        self.text(&percent, &self.fonts.small_right, Rect::new(x + w - 34.0, top, 34.0, MIX_H), self.look.get().muted, f);
    }

    fn apps(&self, v: &View, hits: &mut Vec<Hit>) {
        let (x, y, w, f) = (30.0, v.shape.y + 180.0, 264.0, v.fade);
        self.fill(Rect::new(30.0, y - 5.0, 740.0, 1.0), 0.0, self.look.get().faint, f);
        self.text(t("Uygulamalar"), &self.fonts.header, Rect::new(x, y, w, 24.0), self.look.get().muted, f);
        for (i, a) in visible_apps(&v.system.apps, v.rows, v.scrolls[0]).into_iter().enumerate() {
            self.app(a, Rect::new(x, y + 26.0 + i as f32 * ROW_H, w, ROW_H), v, hits);
        }
        let closed = v.system.apps.iter().filter(|a| a.closed).count();
        let room = v.rows.saturating_sub(closed);
        self.scrollbar(v.system.apps.len() - closed, room, v.scrolls[0], x + w + 5.0, y + 26.0, v);
    }

    /// Liste sığmıyorsa sağında ince bir çubuk nerede olunduğunu gösterir.
    fn scrollbar(&self, len: usize, rows: usize, at: usize, x: f32, y: f32, v: &View) {
        self.bar(len, rows, at, x, y, ROW_H, v);
    }

    #[allow(clippy::too_many_arguments)]
    fn bar(&self, len: usize, rows: usize, at: usize, x: f32, y: f32, row: f32, v: &View) {
        let Some((top, size)) = scroll_thumb(len, rows, at) else { return };
        let track = Rect::new(x, y + 2.0, 3.0, rows as f32 * row - 4.0);
        self.fill(track, 1.5, self.look.get().faint, v.fade);
        let thumb = Rect { y: track.y + track.h * top, h: track.h * size, ..track };
        self.fill(thumb, 1.5, self.look.get().muted, v.fade * 0.6);
    }

    fn app(&self, a: &AppRow, r: Rect, v: &View, hits: &mut Vec<Hit>) {
        let f = v.fade;
        self.icon(&a.path, r.x, r.y + 5.0, if a.closed { f * 0.45 } else { f });
        let asking = v.confirm == Some(a.key);
        let (label, action) = match (a.closed, asking, a.windowed) {
            (true, ..) => (t("Aç"), Action::OpenApp(a.key)),
            (_, true, true) => (t("Kapat?"), Action::CloseApp(a.key)),
            (_, true, false) => (t("Zorla kapat?"), Action::CloseApp(a.key)),
            _ => ("", Action::CloseApp(a.key)),
        };
        let bw = match (label, asking && !a.windowed) {
            ("", _) => 24.0,
            (_, true) => 86.0,
            _ => 52.0,
        };
        let area = Rect::new(r.x + r.w - bw, r.y + 2.0, bw, 22.0);
        let end = if asking { r.w - bw - 30.0 } else { 96.0 };
        self.text(&a.name, &self.fonts.body, Rect::new(r.x + 24.0, r.y, end, r.h), if a.closed { self.look.get().muted } else { self.look.get().text }, f);
        if !asking && !a.closed {
            let usage = match a.cpu {
                Some(c) => format!("{}   {}", percent(c), fmt_mem(a.mem)),
                None => fmt_mem(a.mem),
            };
            self.text(&usage, &self.fonts.small_right, Rect::new(r.x + 120.0, r.y, r.w - 150.0, r.h), self.look.get().muted, f);
        }
        let hover = v.hover == Some(action);
        if hover || !label.is_empty() {
            self.fill(area, 11.0, if hover { self.look.get().rail } else { self.look.get().faint }, f);
        }
        if label.is_empty() {
            self.text(CROSS, &self.fonts.icon_small, area, if hover { self.look.get().text } else { self.look.get().muted }, f);
        } else {
            let c = if asking { DANGER } else { self.accent(v, 0.55) };
            self.text(label, &self.fonts.fit_strip[2], area, c, f);
        }
        hits.push(Hit { area, track: area, action });
    }

    fn desktops(&self, v: &View, hits: &mut Vec<Hit>) {
        const SHOWN: usize = 4;
        const GAP: f32 = 10.0;
        let (x, y, f) = (314.0, v.shape.y + 180.0, v.fade);
        let list = &v.system.desktops;
        let n = list.len().clamp(1, SHOWN) as f32;
        let w = (456.0 - GAP * (n - 1.0)) / n;
        for (i, d) in list.iter().take(SHOWN).enumerate() {
            let left = x + i as f32 * (w + GAP);
            let head = Rect::new(left, y, w, 24.0);
            let action = Action::Desktop(i);
            if v.carry.is_some_and(|c| c.over == Some(i)) {
                let column = Rect::new(left, y, w, 26.0 + v.rows as f32 * ROW_H);
                self.fill(column, 10.0, self.look.get().rail, f);
            }
            if v.hover == Some(action) {
                self.fill(head, 8.0, self.look.get().rail, f);
            }
            let c = if d.current { self.accent(v, 0.55) } else { self.look.get().muted };
            self.text(&d.name, &self.fonts.header, Rect::new(left + 6.0, y, w - 12.0, 24.0), c, f);
            hits.push(Hit { area: head, track: head, action });
            if d.windows.is_empty() {
                self.text(t("Boş"), &self.fonts.small, Rect::new(left + 6.0, y + 26.0, w - 12.0, ROW_H), self.look.get().muted, f);
            }
            let from = v.scrolls[i + 1].min(last_scroll(d.windows.len(), v.rows));
            self.scrollbar(d.windows.len(), v.rows, from, left + w + 2.0, y + 26.0, v);
            for (j, win) in d.windows.iter().skip(from).take(v.rows).enumerate() {
                let row = Rect::new(left, y + 26.0 + j as f32 * ROW_H, w, ROW_H);
                let (go, close) = (Action::Go(win.hwnd), Action::CloseWindow(win.hwnd));
                let hover = v.hover == Some(go) || v.hover == Some(close);
                if hover {
                    self.fill(row, 8.0, self.look.get().faint, f);
                }
                self.icon(&win.path, left + 6.0, row.y + 5.0, f);
                let tail = if hover { 54.0 } else { 34.0 };
                self.text(&win.title, &self.fonts.small, Rect::new(left + 28.0, row.y, w - tail, ROW_H), self.look.get().text, f);
                hits.push(Hit { area: row, track: row, action: go });
                let x_area = Rect::new(left + w - 24.0, row.y + 2.0, 22.0, 22.0);
                if hover {
                    let on = v.hover == Some(close);
                    self.text(CROSS, &self.fonts.icon_small, x_area, if on { DANGER } else { self.look.get().muted }, f);
                }
                hits.push(Hit { area: x_area, track: x_area, action: close });
            }
        }
    }

    fn batteries(&self, v: &View) {
        let (x, f) = (30.0, v.fade);
        let y = v.shape.y + 212.0 + v.rows as f32 * ROW_H;
        self.fill(Rect::new(x, y - 1.0, 740.0, 1.0), 0.0, self.look.get().faint, f);
        if v.batteries.is_empty() {
            self.text(t("Pil bildiren cihaz yok"), &self.fonts.small, Rect::new(x, y + 3.0, 300.0, 24.0), self.look.get().muted, f);
        }
        // Yer daralınca adlar gizlenir, simge ve yüzde kalır.
        let busy = v.render.is_some() || v.work.is_some();
        let tight = v.batteries.len() > 2 || (busy && v.batteries.len() > 1);
        let step = if tight { 112.0 } else { 250.0 };
        let shown = v.batteries.len().min(if busy { 2 } else { 4 });
        for (i, b) in v.batteries.iter().take(shown).enumerate() {
            let left = x + i as f32 * step;
            let low = low_battery(std::slice::from_ref(b)).is_some();
            let c = if low { LOW } else { self.accent(v, 0.55) };
            let look = self.look.get();
            self.text(device(b.kind), &self.fonts.icon_small, Rect::new(left, y + 3.0, 16.0, 24.0), look.text, f);
            if !tight {
                self.text(&b.name, &self.fonts.small, Rect::new(left + 24.0, y + 3.0, 116.0, 24.0), look.text, f);
            }
            let rail = Rect::new(left + if tight { 22.0 } else { 146.0 }, y + 12.0, 34.0, 6.0);
            self.fill(rail, 3.0, look.rail, f);
            self.fill(Rect { w: (rail.w * b.percent as f32 / 100.0).max(6.0), ..rail }, 3.0, c, f);
            let place = Rect::new(rail.x + 36.0, y + 3.0, 38.0, 24.0);
            self.text(&percent(b.percent as f32), &self.fonts.small_right, place, if low { LOW } else { look.muted }, f);
            if b.charging && !tight {
                self.text(BOLT, &self.fonts.icon_small, Rect::new(left + 222.0, y + 3.0, 16.0, 24.0), c, f);
            }
        }
        if let Some(job) = v.render {
            let left = x + if shown == 0 { 170.0 } else { shown as f32 * step };
            self.blender_icon(v, left, y + 7.0);
            let rail = Rect::new(left + 24.0, y + 12.0, 60.0, 6.0);
            self.fill(rail, 3.0, self.look.get().rail, f);
            self.fill(Rect { w: (rail.w * job.done()).max(6.0), ..rail }, 3.0, self.accent(v, 0.55), f);
            let text = Rect::new(left + 94.0, y + 3.0, 516.0 - left - 94.0, 24.0);
            self.text(&job.text(v.now), &self.fonts.small, text, self.look.get().muted, f);
        } else if let Some(work) = v.work {
            let left = x + if shown == 0 { 170.0 } else { shown as f32 * step };
            self.blender_icon(v, left, y + 7.0);
            let c = if work.ended.is_none() { self.accent(v, 0.55) } else { self.look.get().muted };
            let text = Rect::new(left + 24.0, y + 3.0, 516.0 - left - 24.0, 24.0);
            self.text(&work.text(v.now), &self.fonts.small, text, c, f);
        }
    }

    fn blender_icon(&self, v: &View, x: f32, y: f32) {
        let app = v.system.apps.iter().find(|a| a.name.eq_ignore_ascii_case("blender")).map(|a| a.path.as_str());
        // Arka plandaki iş bitince uygulama listeden düşer, simgesi kalsın.
        let path = v.work.map(|w| w.path.as_str()).filter(|p| !p.is_empty()).or(app).unwrap_or("\\");
        self.icon(path, x, y, v.fade);
    }

    /// Sayfa simgeleri, pillerin sağındaki boşlukta.
    fn tabs(&self, v: &View, hits: &mut Vec<Hit>) {
        const CELL: f32 = 26.0;
        let y = v.shape.y + 212.0 + v.rows as f32 * ROW_H;
        let shown: Vec<Tab> = Tab::ALL.into_iter().filter(|&tab| settings::features().shows(tab)).collect();
        let left = 770.0 - CELL * shown.len() as f32;
        for (i, tab) in shown.into_iter().enumerate() {
            let area = Rect::new(left + i as f32 * CELL, y + 2.0, CELL, 26.0);
            let action = Action::Tab(tab);
            let on = tab == v.tab;
            if on || v.hover == Some(action) {
                self.fill(area, 8.0, if on { self.look.get().rail } else { self.look.get().faint }, v.fade);
            }
            let glyph = match tab {
                Tab::Home => HOUSE,
                Tab::Search => LENS,
                Tab::Clips => PASTE,
                Tab::Tools => WRENCH,
                Tab::Focus => FLAG,
                Tab::Usage => CLOCK,
                Tab::Shelf => BOX,
                Tab::Discord => CHAT,
                Tab::Apps => GRID,
                Tab::Look => PAINT,
            };
            let c = if on { self.accent(v, 0.55) } else { self.look.get().muted };
            self.text(glyph, &self.fonts.icon, area, c, v.fade);
            if tab == Tab::Discord && v.unread {
                self.fill(Rect::new(area.x + CELL - 8.0, area.y + 4.0, 6.0, 6.0), 3.0, DANGER, v.fade);
            }
            hits.push(Hit { area, track: area, action });
        }
    }

    /// Mikrofon ve kulaklık düğmesi; kapalı olan kırmızı ve üstü çizilidir.
    fn talk(&self, v: &View, x: f32, y: f32, step: f32, hits: &mut Vec<Hit>) {
        let d = v.discord;
        let look = self.look.get();
        for (i, (glyph, action, off)) in
            [(MIC, Action::DiscordMic, d.mute || d.deaf), (EARS, Action::DiscordEars, d.deaf)].into_iter().enumerate()
        {
            let left = x + i as f32 * step;
            self.button(glyph, action, left, y, v, if off { DANGER } else { look.text }, hits);
            if off {
                self.strike(left + 16.0, y + 16.0, 8.0, v.fade);
            }
        }
    }

    fn strike(&self, x: f32, y: f32, half: f32, alpha: f32) {
        self.set(DANGER, alpha);
        let (a, b) = (Vector2 { x: x - half, y: y + half }, Vector2 { x: x + half, y: y - half });
        unsafe { self.canvas().DrawLine(a, b, &self.brush, 1.6, &self.round) };
    }

    fn discord(&self, v: &View, hits: &mut Vec<Hit>) {
        use discord::Phase;
        match v.discord.phase {
            Phase::Off | Phase::Busy => self.discord_form(v, hits),
            Phase::Asking => {
                let (x, y, f) = (30.0, v.shape.y + 14.0, v.fade);
                let look = self.look.get();
                self.text("Discord", &self.fonts.header, Rect::new(x, y, 300.0, 26.0), look.muted, f);
                let r = Rect::new(x, y + 112.0, 740.0, 28.0);
                self.text(t("Discord'da açılan pencerede izin ver"), &self.fonts.now, r, self.accent(v, 0.55), f);
                let more = t("Pencere üç dakika bekler. İzin verince burası kendiliğinden açılır.");
                self.text(more, &self.fonts.center, Rect { y: r.y + 34.0, h: 22.0, ..r }, look.muted, f);
            }
            Phase::On if v.discord_servers_open => self.discord_servers(v, hits),
            Phase::Away | Phase::On | Phase::Lapsed => {
                if showing_discord_channels(v.discord, v.discord_servers, v.discord_channels) {
                    self.voice_channels(v, hits);
                } else {
                    self.voice(v, hits);
                }
                self.messages(v, hits);
            }
        }
    }

    fn voice(&self, v: &View, hits: &mut Vec<Hit>) {
        use discord::Phase;
        let (x, y, w, f) = (30.0, v.shape.y + 14.0, 340.0, v.fade);
        let (look, d) = (self.look.get(), v.discord);
        let unlink = Rect::new(x + w - 98.0, y, 98.0, 26.0);
        self.pill(t("Bağlantıyı kes"), Action::DiscordUnlink, false, unlink, v, hits);
        let title_w = if d.phase == Phase::On && !d.no_voice {
            let extra = Rect::new(unlink.x - 82.0, y, 76.0, 26.0);
            if d.voice.is_some() {
                self.pill(t("Kanallar"), Action::DiscordChannels, false, extra, v, hits);
            } else {
                self.pill(t("Sunucular"), Action::DiscordServersPage, false, extra, v, hits);
            }
            extra.x - x - 6.0
        } else {
            unlink.x - x - 6.0
        };
        self.text(t("Ses kanalı"), &self.fonts.header, Rect::new(x, y, title_w, 26.0), look.muted, f);
        let middle = Rect::new(x, y + 112.0, w, 24.0);
        let say = |s: &str| self.text(s, &self.fonts.center, middle, look.muted, f);
        match d.phase {
            Phase::Lapsed => {
                say(t("Discord izninin süresi doldu."));
                let r = Rect::new(x + 90.0, y + 148.0, 160.0, 34.0);
                return self.pill(t("Yeniden izin ver"), Action::DiscordAgain, true, r, v, hits);
            }
            Phase::Away if d.fail == Some(discord::Fail::Offline) => {
                return say(t("İnternet yok, gelince kendiliğinden bağlanır."));
            }
            Phase::Away => return say(t("Discord kapalı. Açılınca kendiliğinden bağlanır.")),
            _ => {}
        }
        let buttons = y + 284.0;
        let Some(voice) = &d.voice else {
            say(if d.no_voice { t("Discord ses bilgisini vermedi.") } else { t("Şu an bir ses kanalında değilsin.") });
            let mut next_y = y + 146.0;
            if let Some((_, name)) = &d.last {
                let name = if name.is_empty() { t("Özel arama") } else { name };
                let r = Rect::new(x + 60.0, next_y, 220.0, 32.0);
                self.pill(&format!("{} {name}", t("Geri dön:")), Action::DiscordBack, true, r, v, hits);
                next_y += 40.0;
            }
            if !d.no_voice {
                let r = Rect::new(x + 90.0, next_y, 160.0, 32.0);
                self.pill(t("Sunucu seç"), Action::DiscordServersPage, d.last.is_none(), r, v, hits);
            }
            return self.talk(v, x + 136.0, buttons, 36.0, hits);
        };
        self.text(&room(voice), &self.fonts.title, Rect::new(x, y + 32.0, w - 60.0, 26.0), look.text, f);
        self.text(&voice.guild, &self.fonts.tiny, Rect::new(x, y + 55.0, w - 60.0, 16.0), look.muted, f);
        let count = format!("{} {}", voice.people.len(), t("kişi"));
        self.text(&count, &self.fonts.small_right, Rect::new(x + w - 60.0, y + 32.0, 60.0, 26.0), look.muted, f);
        // Sığmayan varsa son satır kaç kişi kaldığını söyler.
        let many = voice.people.len() > PEOPLE_ROWS;
        let shown = if many { PEOPLE_ROWS - 1 } else { PEOPLE_ROWS };
        for (i, p) in voice.people.iter().take(shown).enumerate() {
            let top = y + 78.0 + i as f32 * 28.0;
            let face = Rect::new(x + 2.0, top + 2.0, 24.0, 24.0);
            self.avatar(&p.id, &p.name, face, p.speaking, v);
            let quiet = p.mute || p.deaf;
            let c = if quiet && !p.speaking { look.muted } else { look.text };
            self.text(&p.name, &self.fonts.body, Rect::new(x + 36.0, top, 146.0, 28.0), c, f);
            let action = Action::PersonVolume(i);
            let rail = Rect::new(x + 192.0, top + 12.0, 84.0, 4.0);
            let mine = p.id == v.discord.me;
            let near = !mine && v.hover == Some(action);
            if !mine {
                self.slider(rail, p.volume as f32 / 200.0, near, v);
                let area = Rect::new(rail.x - 8.0, top, rail.w + 16.0, 28.0);
                hits.push(Hit { area, track: rail, action });
            }
            if near {
                let percent = format!("%{}", p.volume);
                let r = Rect::new(rail.x + rail.w + 2.0, top, 34.0, 28.0);
                self.text(&percent, &self.fonts.small_right, r, look.muted, f);
            }
            for (glyph, left) in [(MIC, 44.0), (EARS, 22.0)] {
                if !near && ((glyph == MIC && quiet) || (glyph == EARS && p.deaf)) {
                    let r = Rect::new(x + w - left, top, 20.0, 28.0);
                    self.text(glyph, &self.fonts.icon_small, r, DANGER, f);
                    self.strike(r.x + 10.0, top + 14.0, 6.0, f);
                }
            }
        }
        if many {
            let r = Rect::new(x + 36.0, y + 78.0 + shown as f32 * 28.0, w - 36.0, 28.0);
            self.text(&format!("+{} {}", voice.people.len() - shown, t("kişi")), &self.fonts.small, r, look.muted, f);
        }
        self.talk(v, x + 100.0, buttons, 36.0, hits);
        self.button(HANGUP, Action::DiscordLeave, x + 208.0, buttons, v, DANGER, hits);
    }

    fn voice_channels(&self, v: &View, hits: &mut Vec<Hit>) {
        let (x, y, w, f) = (30.0, v.shape.y + 14.0, 340.0, v.fade);
        let (look, d) = (self.look.get(), v.discord);
        let unlink = Rect::new(x + w - 98.0, y, 98.0, 26.0);
        let servers = Rect::new(unlink.x - 82.0, y, 76.0, 26.0);
        self.pill(t("Bağlantıyı kes"), Action::DiscordUnlink, false, unlink, v, hits);
        self.pill(t("Sunucular"), Action::DiscordServersPage, false, servers, v, hits);
        let title_w = if d.voice.is_some() {
            let back = Rect::new(servers.x - 58.0, y, 52.0, 26.0);
            self.pill(t("Geri"), Action::DiscordChannels, false, back, v, hits);
            back.x - x - 6.0
        } else {
            servers.x - x - 6.0
        };
        self.text(t("Kanallar"), &self.fonts.header, Rect::new(x, y, title_w, 26.0), look.muted, f);

        let buttons = y + 284.0;
        if v.discord_servers.is_empty() {
            let note = Rect::new(x + 6.0, y + 104.0, w - 12.0, 38.0);
            self.fitted(t("Seçtiğin sunucuların ses kanalları solda listelenir."), &self.fonts.fit_strip, note, look.muted, f);
            let r = Rect::new(x + 90.0, y + 154.0, 160.0, 32.0);
            self.pill(t("Sunucu seç"), Action::DiscordServersPage, true, r, v, hits);
        } else {
            let rows = channel_rows(d);
            if rows.is_empty() {
                let msg = if d.guilds.is_empty() { t("Hazırlanıyor…") } else { t("Ses kanalı bulunamadı.") };
                self.text(msg, &self.fonts.center, Rect::new(x, y + 118.0, w, 24.0), look.muted, f);
            } else {
                const ROW: f32 = 26.0;
                let top = y + 36.0;
                let from = v.discord_scroll.min(last_scroll(rows.len(), CHANNEL_ROWS));
                self.bar(rows.len(), CHANNEL_ROWS, from, x + w - 3.0, top, ROW, v);
                for (n, item) in rows.iter().skip(from).take(CHANNEL_ROWS).enumerate() {
                    let r = Rect::new(x, top + n as f32 * ROW, w - 8.0, ROW - 2.0);
                    match item {
                        ChannelRow::Guild(name) => {
                            self.text(name, &self.fonts.tiny, Rect::new(r.x + 4.0, r.y + 4.0, r.w - 8.0, 18.0), look.muted, f);
                        }
                        ChannelRow::Room(idx, rm) => {
                            let action = Action::DiscordJoin(*idx);
                            let here = d.voice.as_ref().is_some_and(|vc| vc.id == rm.id);
                            if here || v.hover == Some(action) {
                                self.fill(r, 7.0, if here { look.rail } else { look.faint }, f);
                            }
                            let icon_c = if here { self.accent(v, 0.55) } else { look.muted };
                            self.text(SPEAKER, &self.fonts.icon_small, Rect::new(r.x + 4.0, r.y, 20.0, r.h), icon_c, f);
                            let name_w = if rm.people > 0 { r.w - 88.0 } else { r.w - 32.0 };
                            let name_c = if here { self.accent(v, 0.55) } else { look.text };
                            self.text(&rm.name, &self.fonts.body, Rect::new(r.x + 26.0, r.y, name_w, r.h), name_c, f);
                            if rm.people > 0 {
                                let count = format!("{} {}", rm.people, t("kişi"));
                                let cr = Rect::new(r.x + r.w - 60.0, r.y, 54.0, r.h);
                                self.text(&count, &self.fonts.small_right, cr, icon_c, f);
                            }
                            hits.push(Hit { area: r, track: r, action });
                        }
                    }
                }
            }
        }

        if d.voice.is_some() {
            self.talk(v, x + 100.0, buttons, 36.0, hits);
            self.button(HANGUP, Action::DiscordLeave, x + 208.0, buttons, v, DANGER, hits);
        } else if let Some((_, name)) = &d.last {
            let name = if name.is_empty() { t("Özel arama") } else { name };
            self.talk(v, x + 8.0, buttons, 36.0, hits);
            let r = Rect::new(x + 92.0, buttons + 2.0, w - 92.0, 28.0);
            self.pill(&format!("{} {name}", t("Geri dön:")), Action::DiscordBack, true, r, v, hits);
        } else {
            self.talk(v, x + 136.0, buttons, 36.0, hits);
        }
    }

    fn discord_servers(&self, v: &View, hits: &mut Vec<Hit>) {
        let (x, y, w, f) = (30.0, v.shape.y + 14.0, 740.0, v.fade);
        let look = self.look.get();
        self.text(t("Sunucular"), &self.fonts.header, Rect::new(x, y, 220.0, 26.0), look.muted, f);
        self.pill(t("Geri"), Action::DiscordServersPage, false, Rect::new(x + w - 70.0, y, 70.0, 26.0), v, hits);
        let hint = t("Seçtiğin sunucuların ses kanalları solda listelenir.");
        self.text(hint, &self.fonts.small, Rect::new(x, y + 30.0, w, 20.0), look.muted, f);
        if v.discord.guilds.is_empty() {
            self.text(t("Henüz sunucu bilgisi gelmedi."), &self.fonts.center, Rect::new(x, y + 140.0, w, 24.0), look.muted, f);
            return;
        }
        const ROW: f32 = 28.0;
        let top = y + 58.0;
        let total_rows = v.discord.guilds.len().div_ceil(2);
        let from = v.discord_scroll.min(last_scroll(total_rows, SERVER_ROWS));
        let col_w = 358.0;
        self.bar(total_rows, SERVER_ROWS, from, x + w - 3.0, top, ROW, v);
        for r_idx in 0..SERVER_ROWS {
            for col in 0..2 {
                let idx = (from + r_idx) * 2 + col;
                let Some(g) = v.discord.guilds.get(idx) else { continue };
                let row = Rect::new(x + col as f32 * (col_w + 12.0), top + r_idx as f32 * ROW, col_w, ROW - 3.0);
                let action = Action::DiscordServer(idx);
                let on = v.discord_servers.iter().any(|id| id == &g.id);
                self.fill(row, 8.0, if v.hover == Some(action) { look.rail } else { look.faint }, f);
                let check = Rect::new(row.x + 9.0, row.y + 5.5, 14.0, 14.0);
                if on {
                    self.fill(check, 4.0, self.accent(v, 0.55), f);
                    self.text(CHECK, &self.fonts.icon_small, check, look.bg, f);
                } else {
                    self.set(look.muted, f);
                    unsafe { self.canvas().DrawRoundedRectangle(&rounded(check, 4.0), &self.brush, 1.2, None) };
                }
                let c = if on { look.text } else { look.muted };
                self.text(&g.name, &self.fonts.body, Rect::new(row.x + 32.0, row.y, row.w - 42.0, row.h), c, f);
                hits.push(Hit { area: row, track: row, action });
            }
        }
    }

    fn messages(&self, v: &View, hits: &mut Vec<Hit>) {
        let (x, y, w, f) = (400.0, v.shape.y + 14.0, 370.0, v.fade);
        let look = self.look.get();
        self.fill(Rect::new(x - 15.0, y + 4.0, 1.0, 316.0), 0.0, look.faint, f);
        self.text(t("Son mesajlar"), &self.fonts.header, Rect::new(x, y, 120.0, 26.0), look.muted, f);
        self.switch(t("Barda göster"), Action::DiscordPopups, v.message_popups, x + w - 144.0, y, 86.0, v, hits);
        if v.messages.is_empty() {
            let r = Rect::new(x, y + 118.0, w, 24.0);
            if v.discord.no_messages {
                self.text(t("Discord mesaj bildirimlerini vermedi."), &self.fonts.center, r, DANGER, f);
            } else {
                self.text(t("Discord'un sana bildirdiği mesajlar burada görünür."), &self.fonts.center, r, look.muted, f);
                let r = Rect { y: r.y + 24.0, ..r };
                self.text(t("Etiketler, özel mesajlar ve bildirimi açık kanallar."), &self.fonts.center, r, look.muted, f);
            }
            return;
        }
        self.pill(t("Temizle"), Action::DiscordClear, false, Rect::new(x + w - 226.0, y, 72.0, 26.0), v, hits);
        let from = v.scroll.min(last_scroll(v.messages.len(), MESSAGE_ROWS));
        for (i, (m, at)) in v.messages.iter().enumerate().skip(from).take(MESSAGE_ROWS) {
            let r = Rect::new(x - 6.0, y + 34.0 + (i - from) as f32 * 48.0, w, 45.0);
            let action = Action::DiscordMessage(i);
            if v.hover == Some(action) {
                self.fill(r, 8.0, look.faint, f);
            }
            self.avatar(&m.author_id, &m.author, Rect::new(x, r.y + 8.0, 28.0, 28.0), false, v);
            let (tx, tw) = (x + 36.0, w - 36.0);
            let author = self.width(&m.author, &self.fonts.header).min(130.0) + 2.0;
            self.text(&m.author, &self.fonts.header, Rect::new(tx, r.y + 4.0, author, 18.0), look.text, f);
            let place = Rect::new(tx + author + 6.0, r.y + 4.0, (tw - author - 58.0).max(0.0), 18.0);
            self.text(&m.place(), &self.fonts.tiny, place, look.muted, f);
            let clock = format!("{:02}:{:02}", at / 3600, at / 60 % 60);
            self.text(&clock, &self.fonts.small_right, Rect::new(x + w - 50.0, r.y + 4.0, 36.0, 18.0), look.muted, f);
            let c = if m.media == discord::Media::None { look.text } else { self.accent(v, 0.55) };
            self.text(&m.line(), &self.fonts.small, Rect::new(tx, r.y + 22.0, tw - 16.0, 20.0), c, f);
            hits.push(Hit { area: r, track: r, action });
        }
        self.bar(v.messages.len(), MESSAGE_ROWS, from, x + w - 3.0, y + 34.0, 48.0, v);
    }

    fn discord_form(&self, v: &View, hits: &mut Vec<Hit>) {
        use discord::Fail;
        let (x, y, w, f) = (30.0, v.shape.y + 14.0, 740.0, v.fade);
        let look = self.look.get();
        self.text("Discord", &self.fonts.header, Rect::new(x, y, 300.0, 26.0), look.muted, f);
        let about = t("Ses kanalındakiler, mikrofon, kulaklık ve gelen mesajlar barda görünür.");
        self.text(about, &self.fonts.body, Rect::new(x, y + 30.0, w, 24.0), look.text, f);
        let steps = [
            t("1. Discord sayfasını aç, \"New Application\" ile Perch adında bir uygulama oluştur."),
            t("2. \"OAuth2\" sayfasında \"Redirects\" bölümüne http://127.0.0.1 ekle ve kaydet."),
            t("3. Aynı sayfadan \"Client ID\" ve \"Client Secret\" değerlerini kopyala, buraya yapıştır."),
            t("4. Discord açıkken Bağla'ya bas, çıkan pencerede izin ver."),
        ];
        for (i, step) in steps.into_iter().enumerate() {
            let r = Rect::new(x, y + 64.0 + i as f32 * 26.0, w - 180.0, 22.0);
            self.text(step, &self.fonts.small, r, look.muted, f);
        }
        let r = Rect::new(x + w - 166.0, y + 61.0, 166.0, 26.0);
        self.pill(t("Discord sayfasını aç"), Action::DiscordSite, false, r, v, hits);
        self.pill(t("Adresi kopyala"), Action::DiscordAddress, false, Rect { y: r.y + 30.0, ..r }, v, hits);
        let half = Rect::new(x, y + 180.0, 362.0, 36.0);
        self.form_field(0, half, "Client ID", false, v, hits);
        self.form_field(1, Rect { x: x + 378.0, ..half }, "Client Secret", true, v, hits);
        let r = Rect::new(x + 270.0, y + 230.0, 200.0, 34.0);
        if v.discord.phase == discord::Phase::Busy {
            self.text(t("Bağlanıyor…"), &self.fonts.center, r, look.text, f);
        } else {
            self.pill(t("Bağla"), Action::DiscordConnect, true, r, v, hits);
            let problem = v.discord.fail.as_ref().map(|p| match p {
                Fail::Closed => t("Discord açık değil. Açıp yeniden dene.").to_string(),
                Fail::Offline => t("Bağlanılamadı. İnterneti kontrol edip yeniden dene.").to_string(),
                Fail::Id => t("Client ID tanınmadı. Yalnızca rakamlardan oluşur.").to_string(),
                Fail::Secret => t("Client Secret kabul edilmedi. Tamamını kopyaladığından emin ol.").to_string(),
                Fail::Redirect => t("Adres eksik: 2. adımdaki http://127.0.0.1 kayıtlı değil.").to_string(),
                Fail::Denied => t("İzin verilmedi. Yeniden Bağla'ya basıp izin ver.").to_string(),
                Fail::Vault => t("Şifre Windows'un kasasına yazılamadı.").to_string(),
                Fail::Refused(why) => format!("{}: {why}", t("Discord kabul etmedi")),
            });
            if let Some(p) = problem {
                self.text(&p, &self.fonts.center, Rect::new(x, y + 272.0, w, 22.0), DANGER, f);
            }
        }
        let safe = t("Anahtar Windows'un kasasında durur. Mesajlar diske yazılmaz.");
        self.text(safe, &self.fonts.center, Rect::new(x, y + 306.0, w, 22.0), look.muted, f);
    }

    /// Tutulan pencere farenin ucunda taşınır.
    fn carry(&self, v: &View) {
        let Some(c) = v.carry else { return };
        let r = Rect::new((c.at.0 + 10.0).min(612.0), c.at.1 + 6.0, 170.0, 28.0);
        let mut bg = self.look.get().bg;
        bg[3] = 1.0;
        self.fill(r, 8.0, bg, 1.0);
        self.fill(r, 8.0, self.look.get().rail, 1.0);
        self.icon(&c.win.path, r.x + 8.0, r.y + 6.0, 1.0);
        let name = Rect::new(r.x + 30.0, r.y, r.w - 38.0, r.h);
        self.text(&c.win.title, &self.fonts.small, name, self.look.get().text, 1.0);
    }

    fn search(&self, v: &View, hits: &mut Vec<Hit>) {
        let (x, y, w, f) = (30.0, v.shape.y + 14.0, 740.0, v.fade);
        let look = self.look.get();
        self.fill(Rect::new(x, y, w, 34.0), 10.0, look.faint, f);
        self.text(LENS, &self.fonts.icon, Rect::new(x + 8.0, y, 24.0, 34.0), look.muted, f);
        let field = Rect::new(x + 40.0, y, w - 260.0, 34.0);
        if v.query.is_empty() {
            let key = if v.hotkey {
                t("Uygulama, dosya veya ayar ara  (Alt+Boşluk)")
            } else {
                t("Uygulama, dosya veya ayar ara")
            };
            self.text(key, &self.fonts.body, field, look.muted, f);
        } else {
            self.text(v.query, &self.fonts.body, field, look.text, f);
        }
        let end = field.x + self.width(v.query, &self.fonts.body).min(field.w) + 1.0;
        self.fill(Rect::new(end, y + 9.0, 1.5, 16.0), 0.5, self.accent(v, 0.55), f);
        let status = match (v.results.files, v.query.trim().is_empty()) {
            _ if !v.results.ready => t("Hazırlanıyor…").to_string(),
            (None, _) => t("Diskler ilk kez taranıyor…").to_string(),
            (Some(n), true) => format!("{} {}", thousands(n), t("dosya hazır")),
            (_, false) => {
                format!("{} {} · {:.0} ms", thousands(v.results.total), t("sonuç"), v.results.millis)
            },
        };
        self.text(&status, &self.fonts.small_right, Rect::new(x + w - 210.0, y, 200.0, 34.0), look.muted, f);

        let top = y + 42.0;
        if v.items.is_empty() {
            let hint = if v.query.trim().is_empty() {
                t("Son açtıkların burada görünecek.")
            } else {
                t("Bir şey bulunamadı.")
            };
            self.text(hint, &self.fonts.body, Rect::new(x + 8.0, top, w, RESULT_H), look.muted, f);
        }
        for (i, item) in v.items.iter().enumerate().skip(v.scroll).take(result_rows(v.rows)) {
            let row = Rect::new(x, top + (i - v.scroll) as f32 * RESULT_H, w, RESULT_H);
            let (open, folder) = (Action::Result(i), Action::ResultFolder(i));
            let pin = Action::ResultPin(i);
            let hover = v.hover == Some(open) || v.hover == Some(folder) || v.hover == Some(pin);
            if i == v.selected {
                self.fill(row, 8.0, look.rail, f);
            } else if hover {
                self.fill(row, 8.0, look.faint, f);
            }
            match item.kind {
                Kind::Setting => {
                    let r = Rect::new(row.x + 10.0, row.y + 6.0, 16.0, 16.0);
                    self.text(GEAR, &self.fonts.icon_small, r, look.muted, f);
                }
                _ => self.icon(&item.target, row.x + 10.0, row.y + 6.0, f),
            }
            self.text(&item.name, &self.fonts.body, Rect::new(x + 36.0, row.y, 310.0, RESULT_H), look.text, f);
            let place = match item.kind {
                Kind::File | Kind::Folder => item.target.rsplit_once('\\').map_or("", |p| p.0),
                Kind::App => t("Uygulama"),
                Kind::Setting => t("Windows ayarı"),
                Kind::Window(_) => t("Açık pencere"),
            };
            self.text(place, &self.fonts.small, Rect::new(x + 358.0, row.y, 340.0, RESULT_H), look.muted, f);
            hits.push(Hit { area: row, track: row, action: open });
            if matches!(item.kind, Kind::File | Kind::Folder) && (hover || i == v.selected) {
                let area = Rect::new(x + w - 34.0, row.y + 2.0, 26.0, 24.0);
                let c = if v.hover == Some(folder) { look.text } else { look.muted };
                self.text(FOLDER, &self.fonts.icon_small, area, c, f);
                hits.push(Hit { area, track: area, action: folder });
            }
            let pinnable = !matches!(item.kind, Kind::Window(_)) && settings::features().shows(Tab::Apps);
            if pinnable && (hover || i == v.selected) {
                let right = if matches!(item.kind, Kind::File | Kind::Folder) { 64.0 } else { 34.0 };
                let area = Rect::new(x + w - right, row.y + 2.0, 26.0, 24.0);
                let pinned = v.shortcuts.iter().any(|s| s.target.eq_ignore_ascii_case(&item.target));
                let c = if v.hover == Some(pin) { look.text } else { look.muted };
                self.text(if pinned { UNPIN } else { PIN }, &self.fonts.icon_small, area, c, f);
                hits.push(Hit { area, track: area, action: pin });
            }
        }
    }

    fn shortcut_page(&self, v: &View, hits: &mut Vec<Hit>) {
        const COLS: usize = 6;
        const CELL_W: f32 = 740.0 / COLS as f32;
        const CELL_H: f32 = 84.0;
        let (x, y, w, f) = (30.0, v.shape.y + 14.0, 740.0, v.fade);
        let look = self.look.get();
        self.text(t("Kısayollar"), &self.fonts.header, Rect::new(x, y, 200.0, 26.0), look.muted, f);
        let paste = Rect::new(x + w - 180.0, y, 180.0, 26.0);
        self.pill(t("Panodaki adresi ekle"), Action::AppPaste, false, paste, v, hits);
        if !v.claude.is_empty() {
            let r = Rect::new(paste.x - 86.0, y, 80.0, 26.0);
            self.pill("Claude", Action::ClaudePage, false, r, v, hits);
        }
        let search = settings::features().shows(Tab::Search);
        let add = search && v.shortcuts.len() < shortcuts::MAX;
        let cell = |i: usize| {
            let (col, row) = ((i % COLS) as f32, (i / COLS) as f32);
            Rect::new(x + col * CELL_W + 2.0, y + 36.0 + row * CELL_H, CELL_W - 4.0, CELL_H - 4.0)
        };
        // Kısa adlar ortalanır, uzunlar kutuya sığacak kadar küçülür.
        let label = |name: &str, r: Rect, c| {
            let r = Rect::new(r.x + 4.0, r.y + 54.0, r.w - 8.0, 20.0);
            let w = self.width(name, &self.fonts.small);
            if w <= r.w {
                self.text(name, &self.fonts.small, Rect::new(r.x + (r.w - w) / 2.0, r.y, w + 1.0, r.h), c, f);
            } else {
                self.fitted(name, &self.fonts.fit_strip, r, c, f);
            }
        };
        for (i, s) in v.shortcuts.iter().enumerate().take(shortcuts::MAX) {
            let r = cell(i);
            let (open, remove) = (Action::AppOpen(i), Action::AppRemove(i));
            let hover = v.hover == Some(open) || v.hover == Some(remove);
            if hover {
                self.fill(r, 10.0, look.faint, f);
            }
            self.shortcut_icon(&s.target, Rect::new(r.x + r.w / 2.0 - 20.0, r.y + 10.0, 40.0, 40.0), v);
            label(&s.name, r, look.text);
            hits.push(Hit { area: r, track: r, action: open });
            if hover {
                let area = Rect::new(r.x + r.w - 24.0, r.y + 2.0, 22.0, 22.0);
                if v.hover == Some(remove) {
                    self.fill(area, 11.0, look.rail, f);
                }
                self.text(CROSS, &self.fonts.icon_small, area, look.muted, f);
                hits.push(Hit { area, track: area, action: remove });
            }
        }
        if add {
            let r = cell(v.shortcuts.len());
            let action = Action::Tab(Tab::Search);
            self.fill(r, 10.0, if v.hover == Some(action) { look.rail } else { look.faint }, f);
            let mark = Rect::new(r.x, r.y + 10.0, r.w, 40.0);
            self.text(PLUS, &self.fonts.icon, mark, look.muted, f);
            label(t("Ekle"), r, look.muted);
            hits.push(Hit { area: r, track: r, action });
        }
        if v.shortcuts.is_empty() {
            let hint = if search {
                t("Ekle'ye bas, programı ara ve yanındaki raptiyeye tıkla.")
            } else {
                t("Program eklemek için Arama özelliğini aç.")
            };
            self.text(hint, &self.fonts.center, Rect::new(x, y + 160.0, w, 24.0), look.muted, f);
        }
    }

    /// Her Claude hesabı bir sütun: kalan limit ve son Code konuşmaları.
    /// Küçük kota kartı: her satırda bir hesap, kalan 5 saatlik ve haftalık yüzde.
    fn card(&self, v: &View) {
        let s = v.shape;
        let (x, y, f) = (s.left() + 20.0, s.y + 10.0, v.fade);
        let look = self.look.get();
        let now = claude::now_ms();
        const COLS: [f32; 2] = [116.0, 264.0];
        self.text(t("Kota"), &self.fonts.header, Rect::new(x, y, 100.0, 22.0), look.muted, f);
        for (at, label) in COLS.iter().zip([t("5 saatlik"), t("Haftalık")]) {
            self.text(label, &self.fonts.tiny, Rect::new(x + at, y + 3.0, 100.0, 16.0), look.muted, f);
        }
        // Satır: ad, [5 saatlik, haftalık]; her biri kalan yüzde ve yenilenme anı.
        let mut rows: Vec<(String, [Option<(u8, u64)>; 2])> = Vec::new();
        for a in v.claude.iter().take(3) {
            let name = if a.name == claude::MAIN { "Claude".into() } else { format!("Claude {}", a.name) };
            let find = |week| {
                let l = a.limits.iter().find(|l| l.week == week)?;
                // Yenilenme anı geçtiyse dosyadaki yüzde eskidir.
                Some((if l.resets <= now { 100 } else { 100 - l.used.min(100) }, l.resets))
            };
            rows.push((name, [find(false), find(true)]));
        }
        for (gemini, name) in [(true, "Gemini"), (false, "Claude/GPT")] {
            let find = |week| {
                let q = v.quota.iter().find(|q| q.gemini == gemini && q.week == week)?;
                Some((q.left.min(100), q.resets))
            };
            let both = [find(false), find(true)];
            if both.iter().any(Option::is_some) {
                rows.push((name.into(), both));
            }
        }
        if rows.is_empty() {
            let r = Rect::new(x, y + 40.0, s.w - 40.0, 20.0);
            self.text(t("Okunuyor…"), &self.fonts.note, r, look.muted, f);
        }
        for (i, (name, cells)) in rows.iter().enumerate().take(5) {
            let top = y + 30.0 + i as f32 * 31.0;
            self.text(name, &self.fonts.small, Rect::new(x, top, 112.0, 18.0), look.text, f);
            for (at, cell) in COLS.iter().zip(cells) {
                let cx = x + at;
                let Some((left, resets)) = *cell else {
                    self.text("–", &self.fonts.small, Rect::new(cx, top, 40.0, 18.0), look.muted, f);
                    continue;
                };
                self.text(&percent(f32::from(left)), &self.fonts.small, Rect::new(cx, top, 44.0, 18.0), look.text, f);
                if resets > now {
                    let when = claude::sure::span(resets - now, english());
                    self.text(&when, &self.fonts.tiny, Rect::new(cx + 44.0, top + 1.0, 92.0, 16.0), look.muted, f);
                }
                let rail = Rect::new(cx, top + 20.0, 130.0, 4.0);
                self.fill(rail, 2.0, look.rail, f);
                let c = if left <= 15 { DANGER } else { self.accent(v, 0.55) };
                self.fill(Rect { w: rail.w * f32::from(left) / 100.0, ..rail }, 2.0, c, f);
            }
        }
    }

    fn claude_page(&self, v: &View, hits: &mut Vec<Hit>) {
        let (x, y, f) = (30.0, v.shape.y + 14.0, v.fade);
        let look = self.look.get();
        let now = claude::now_ms();
        self.pill(t("Geri"), Action::ClaudePage, false, Rect::new(x + 680.0, y, 60.0, 26.0), v, hits);
        // Antigravity kurulu ise ana hesabın yanında kendi sütununda durur.
        let extra = usize::from(!v.quota.is_empty());
        let shown = v.claude.len().min(4 - extra);
        let col = 740.0 / (shown + extra).max(3) as f32;
        if extra == 1 {
            self.quota_column(v, x + col, y, col - 16.0);
        }
        for (i, a) in v.claude.iter().enumerate().take(shown) {
            let cx = x + (i + if i > 0 { extra } else { 0 }) as f32 * col;
            let w = col - 16.0;
            let action = Action::ClaudeOpen(i);
            let name = if a.name == claude::MAIN { "Claude".into() } else { format!("Claude {}", a.name) };
            self.pill(&name, action, false, Rect::new(cx, y, 120.0, 26.0), v, hits);
            let mut top = y + 36.0;
            if a.limits.is_empty() {
                let r = Rect::new(cx, top, w, 80.0);
                let why = if a.meters {
                    t("Limit bilgisi yok. Bu hesapta Code konuşması açınca gelir.")
                } else {
                    t("Kalan limiti göstermek için Prism sayaçları gerekir.")
                };
                self.text(why, &self.fonts.note, r, look.muted, f);
                top += 92.0;
            }
            for l in &a.limits {
                let label = if l.week { t("Haftalık") } else { t("5 saatlik") };
                // Yenilenme anı geçtiyse dosyadaki yüzde eskidir.
                let fresh = l.resets <= now;
                let used = if fresh { 0 } else { l.used };
                let left = format!("{} {}", percent(f32::from(100 - used)), t("kaldı"));
                self.text(label, &self.fonts.small, Rect::new(cx, top, 100.0, 18.0), look.text, f);
                self.text(&left, &self.fonts.small_right, Rect::new(cx + w - 130.0, top, 130.0, 18.0), look.text, f);
                let rail = Rect::new(cx, top + 21.0, w, 4.0);
                self.fill(rail, 2.0, look.rail, f);
                let part = f32::from(100 - used) / 100.0;
                let c = if used >= 85 { DANGER } else { self.accent(v, 0.55) };
                self.fill(Rect::new(rail.x, rail.y, rail.w * part, rail.h), 2.0, c, f);
                let when = if fresh {
                    t("yenilendi").to_string()
                } else {
                    format!("{} {}", t("yenilenmeye"), claude::sure::span(l.resets - now, english()))
                };
                self.text(&when, &self.fonts.tiny, Rect::new(cx, top + 27.0, w, 16.0), look.muted, f);
                top += 46.0;
            }
            if a.limits.len() == 1 {
                top += 46.0;
            }
            self.fill(Rect::new(cx, top, w, 1.0), 0.0, look.faint, f);
            top += 6.0;
            if a.sessions.is_empty() {
                let r = Rect::new(cx, top + 4.0, w, 40.0);
                self.text(t("Code konuşması yok."), &self.fonts.note, r, look.muted, f);
            }
            for (n, s) in a.sessions.iter().enumerate().take(claude::SESSIONS) {
                let r = Rect::new(cx, top + n as f32 * 34.0, w, 33.0);
                self.text(&s.title, &self.fonts.small, Rect::new(r.x, r.y + 1.0, w, 17.0), look.text, f);
                let ago = claude::sure::span(now.saturating_sub(s.at), english());
                let under = format!("{} · {ago}", s.folder);
                self.text(&under, &self.fonts.tiny, Rect::new(r.x, r.y + 17.0, w, 15.0), look.muted, f);
                hits.push(Hit { area: r, track: r, action });
            }
        }
    }

    /// Antigravity'nin dört kotası alt alta: kalan yüzde ve yenilenme süresi.
    fn quota_column(&self, v: &View, x: f32, y: f32, w: f32) {
        let f = v.fade;
        let look = self.look.get();
        let now = claude::now_ms();
        self.text("Antigravity", &self.fonts.header, Rect::new(x, y, w.min(100.0), 26.0), look.muted, f);
        for (i, q) in v.quota.iter().enumerate().take(4) {
            let top = y + 36.0 + i as f32 * 46.0;
            let who = if q.gemini { "Gemini" } else { "Claude/GPT" };
            let span = if q.week { t("hafta") } else { t("5 sa") };
            self.text(&format!("{who} {span}"), &self.fonts.small, Rect::new(x, top, w - 40.0, 18.0), look.text, f);
            let left = percent(f32::from(q.left));
            self.text(&left, &self.fonts.small_right, Rect::new(x + w - 40.0, top, 40.0, 18.0), look.text, f);
            let rail = Rect::new(x, top + 21.0, w, 4.0);
            self.fill(rail, 2.0, look.rail, f);
            let c = if q.left <= 15 { DANGER } else { self.accent(v, 0.55) };
            self.fill(Rect::new(rail.x, rail.y, rail.w * f32::from(q.left) / 100.0, rail.h), 2.0, c, f);
            if q.resets == 0 {
                continue;
            }
            let when = claude::sure::span(q.resets.saturating_sub(now), english());
            let when = format!("{} {when}", t("yenilenmeye"));
            self.text(&when, &self.fonts.tiny, Rect::new(x, top + 27.0, w, 16.0), look.muted, f);
        }
    }

    /// Kısayolun büyük simgesi; adreslerde küre, Windows ayarında dişli.
    fn shortcut_icon(&self, target: &str, r: Rect, v: &View) {
        const SIDE: i32 = 64;
        let glyph = if target.starts_with("http") {
            GLOBE
        } else if target.starts_with("ms-") {
            GEAR
        } else {
            let mut cache = self.icons.borrow_mut();
            let b = cache.entry(format!("kisa:{target}")).or_insert_with(|| {
                shelf::picture(target, SIDE).and_then(|px| self.bitmap(&px, SIDE as u32, SIDE as u32).ok())
            });
            if let Some(b) = b {
                let _ = self.picture(b, SIDE as f32, r, 0.0, v.fade);
                return;
            }
            PAGE
        };
        self.text(glyph, &self.fonts.icon, r, self.accent(v, 0.55), v.fade);
    }

    fn pill(&self, label: &str, action: Action, on: bool, r: Rect, v: &View, hits: &mut Vec<Hit>) {
        let look = self.look.get();
        let bg = if on || v.hover == Some(action) { look.rail } else { look.faint };
        self.fill(r, r.h / 2.0, bg, v.fade);
        let c = if on { self.accent(v, 0.55) } else { look.text };
        self.text(label, &self.fonts.fit_strip[2], r, c, v.fade);
        hits.push(Hit { area: r, track: r, action });
    }

    #[allow(clippy::too_many_arguments)]
    fn switch(&self, name: &str, action: Action, on: bool, x: f32, y: f32, w: f32, v: &View, hits: &mut Vec<Hit>) {
        self.text(name, &self.fonts.header, Rect::new(x, y, w, 26.0), self.look.get().muted, v.fade);
        let label = if on { t("açık") } else { t("kapalı") };
        self.pill(label, action, on, Rect::new(x + w, y, 58.0, 26.0), v, hits);
    }

    fn usage(&self, v: &View, hits: &mut Vec<Hit>) {
        let (x, y, f) = (30.0, v.shape.y + 14.0, v.fade);
        let look = self.look.get();
        let height = page_height(v.rows);
        self.pill(t("Bugün"), Action::Week(false), !v.week, Rect::new(x, y, 70.0, 26.0), v, hits);
        self.pill(t("7 gün"), Action::Week(true), v.week, Rect::new(x + 76.0, y, 70.0, 26.0), v, hits);
        let days = if v.week { v.today - 6..=v.today } else { v.today..=v.today };
        let total: u32 = days.clone().map(|d| v.usage.total(d)).sum();
        self.text(&usage::fmt_secs(total), &self.fonts.title, Rect::new(x, y + 34.0, 250.0, 30.0), look.text, f);
        let render = v.usage.render(days.clone());
        let line = if render > 0 { format!("Blender render: {}", usage::fmt_secs(render)) } else { String::new() };
        self.text(&line, &self.fonts.small, Rect::new(x, y + 62.0, 250.0, 20.0), look.muted, f);

        // Son yedi gün.
        let (top, bottom) = (y + 92.0, y + height - 46.0);
        let most = (v.today - 6..=v.today).map(|d| v.usage.total(d)).max().unwrap_or(0).max(1) as f32;
        for (i, day) in (v.today - 6..=v.today).enumerate() {
            let left = x + i as f32 * 36.0;
            let h = ((bottom - top) * v.usage.total(day) as f32 / most).max(3.0);
            let c = if v.week || day == v.today { self.accent(v, i as f32 / 7.0) } else { look.rail };
            self.fill(Rect::new(left + 5.0, bottom - h, 20.0, h), 5.0, c, f);
            let r = Rect::new(left, bottom + 4.0, 30.0, 18.0);
            self.text(usage::day_name(day), &self.fonts.fit_strip[2], r, look.muted, f);
        }

        let (lx, lw) = (x + 290.0, 450.0);
        let apps = v.usage.apps(days);
        if apps.is_empty() {
            let hint = t("Saymaya yeni başladı. Birkaç dakika sonra burada görünür.");
            self.text(hint, &self.fonts.body, Rect::new(lx, y, lw, 26.0), look.muted, f);
        }
        // Uzunluklar tek ölçekte: koyu renk önde, soluk renk arkada.
        let most = apps.iter().map(|a| a.front.max(a.back)).max().unwrap_or(1).max(1) as f32;
        const ROW: f32 = 36.0;
        for (i, a) in apps.iter().take(((height - 14.0) / ROW) as usize).enumerate() {
            let top = y + i as f32 * ROW;
            self.icon(&a.path, lx, top + 8.0, f);
            self.text(&app_name(&a.path), &self.fonts.body, Rect::new(lx + 26.0, top, 130.0, 32.0), look.text, f);
            let rail = Rect::new(lx + 164.0, top + 8.0, 150.0, 6.0);
            self.fill(rail, 3.0, look.faint, f);
            if a.front > 0 {
                let w = (rail.w * a.front as f32 / most).max(6.0);
                self.fill(Rect { w, ..rail }, 3.0, self.accent(v, 0.55), f);
            }
            if a.back > 0 {
                let w = (rail.w * a.back as f32 / most).max(4.0);
                self.fill(Rect { y: top + 19.0, w, h: 4.0, ..rail }, 2.0, look.rail, f);
                let r = Rect::new(lx + lw - 130.0, top + 14.0, 130.0, 16.0);
                self.text(&format!("{} {}", t("arkada"), usage::fmt_secs(a.back)), &self.fonts.small_right, r, look.muted, f);
            }
            let r = Rect::new(lx + lw - 90.0, top + if a.back > 0 { 0.0 } else { 3.0 }, 90.0, 16.0);
            let front = if a.front > 0 { usage::fmt_secs(a.front) } else { "—".into() };
            self.text(&front, &self.fonts.small_right, r, look.text, f);
        }
    }

    fn clips(&self, v: &View, hits: &mut Vec<Hit>) {
        let (x, y, w, f) = (30.0, v.shape.y + 14.0, 740.0, v.fade);
        let look = self.look.get();
        if v.mail_open {
            return self.mail(v, hits);
        }
        self.text(t("Pano geçmişi"), &self.fonts.header, Rect::new(x, y, 300.0, 26.0), look.muted, f);
        let right = x + w - if v.clips.is_empty() { 0.0 } else { 82.0 };
        self.pill(t("Mail kodu"), Action::MailPage, false, Rect::new(right - 92.0, y, 92.0, 26.0), v, hits);
        if let Some(code) = v.code {
            let r = Rect::new(right - 262.0, y, 162.0, 26.0);
            self.pill(&format!("{} {code}", t("Kopyala:")), Action::MailCopy, true, r, v, hits);
        }
        if v.clips.is_empty() {
            let hint = t("Kopyaladıkların burada listelenir. Tıklayınca yapışır.");
            let mid = v.shape.y + page_height(v.rows) / 2.0;
            self.text(PASTE, &self.fonts.icon, Rect::new(x, mid - 34.0, w, 30.0), self.accent(v, 0.55), f);
            self.text(hint, &self.fonts.center, Rect::new(x, mid, w, 24.0), look.muted, f);
            return;
        }
        self.pill(t("Temizle"), Action::ClipClear, false, Rect::new(x + w - 74.0, y, 74.0, 26.0), v, hits);
        let (top, rows) = (y + 34.0, clip_rows(v.rows));
        let from = v.scroll.min(last_scroll(v.clips.len(), rows));
        self.bar(v.clips.len(), rows, from, x + w + 4.0, top, CLIP_H, v);
        for (i, c) in v.clips.iter().skip(from).take(rows).enumerate() {
            let row = Rect::new(x, top + i as f32 * CLIP_H, w, CLIP_H - 2.0);
            let (paste, pin, remove) = (Action::ClipPaste(c.id), Action::ClipPin(c.id), Action::ClipRemove(c.id));
            let hover = [paste, pin, remove].iter().any(|a| v.hover == Some(*a));
            if hover {
                self.fill(row, 8.0, look.faint, f);
            }
            let icon = Rect::new(x + 8.0, row.y + 5.0, 20.0, 20.0);
            let mut label = String::new();
            match &c.data {
                Data::Text(s) => {
                    label = one_line(s);
                    match text_kind(s) {
                        TextKind::Color([a, b, c]) => self.fill(icon, 5.0, [a, b, c, 1.0], f),
                        TextKind::Link => self.text(LINK, &self.fonts.icon, icon, look.muted, f),
                        TextKind::Plain => self.text(LETTERS, &self.fonts.icon, icon, look.muted, f),
                    }
                }
                Data::Files(files) => {
                    let first = files.first().map_or("", |p| p.as_str());
                    self.icon(first, x + 10.0, row.y + 7.0, f);
                    label += first.rsplit('\\').next().unwrap_or(first);
                    if files.len() > 1 {
                        label += &format!("  +{} {}", files.len() - 1, t("dosya"));
                    }
                }
                Data::Image { w, h, thumb, .. } => {
                    let mut cache = self.icons.borrow_mut();
                    let b = cache.entry(format!("pano:{}", c.id)).or_insert_with(|| {
                        self.bitmap(&thumb.pixels, cover::SIDE, cover::SIDE).ok()
                    });
                    if let Some(b) = b {
                        let r = Rect::new(x + 5.0, row.y + 2.0, 26.0, 26.0);
                        let _ = self.picture(b, cover::SIDE as f32, r, 5.0, f);
                    }
                    label += &format!("{w} × {h}");
                }
            }
            self.text(&label, &self.fonts.body, Rect::new(x + 40.0, row.y, w - 170.0, row.h), look.text, f);
            let age = ago(c.at.elapsed().as_secs());
            self.text(&age, &self.fonts.small_right, Rect::new(x + w - 120.0, row.y, 52.0, row.h), look.muted, f);
            hits.push(Hit { area: row, track: row, action: paste });
            for (n, (glyph, action, show)) in
                [(if c.pinned { PINNED } else { PIN }, pin, hover || c.pinned), (CROSS, remove, hover)].into_iter().enumerate()
            {
                let area = Rect::new(x + w - 60.0 + n as f32 * 28.0, row.y + 2.0, 26.0, 26.0);
                if show {
                    let on = v.hover == Some(action) || (n == 0 && c.pinned);
                    let color = if on { self.accent(v, 0.55) } else { look.muted };
                    self.text(glyph, &self.fonts.icon_small, area, color, f);
                }
                hits.push(Hit { area, track: area, action });
            }
        }
    }

    fn tools(&self, v: &View, hits: &mut Vec<Hit>) {
        let (y, f) = (v.shape.y + 14.0, v.fade);
        let look = self.look.get();
        let tall = page_height(v.rows) - 24.0;
        for x in [276.0, 506.0] {
            self.fill(Rect::new(x, y, 1.0, tall), 0.0, look.faint, f);
        }

        // Zamanlayıcı
        let (x, w) = (30.0, 230.0);
        self.text(t("Zamanlayıcı"), &self.fonts.header, Rect::new(x, y, w, 26.0), look.muted, f);
        let on = v.timer.on();
        let c = if on { look.text } else { look.rail };
        let time = if on { v.timer.text(v.now) } else { "0:00".into() };
        self.text(&time, &self.fonts.huge, Rect::new(x, y + 36.0, w, 56.0), c, f);
        let rail = Rect::new(x + 10.0, y + 104.0, w - 20.0, 5.0);
        self.fill(rail, 2.5, look.faint, f);
        if on {
            let part = Rect { w: (rail.w * v.timer.share(v.now)).max(5.0), ..rail };
            self.fill(part, 2.5, self.accent(v, 0.55), f);
            let label = if v.timer.paused() { t("Devam et") } else { t("Duraklat") };
            self.pill(label, Action::TimerToggle, false, Rect::new(x + 10.0, y + 126.0, 100.0, 28.0), v, hits);
            self.pill(t("Sıfırla"), Action::TimerStop, false, Rect::new(x + 120.0, y + 126.0, 100.0, 28.0), v, hits);
        } else {
            self.text(t("Süre seç"), &self.fonts.center, Rect::new(x, y + 126.0, w, 28.0), look.muted, f);
        }
        for (i, m) in [1u32, 5, 10, 15, 25, 60].into_iter().enumerate() {
            let r = Rect::new(x + 10.0 + (i % 3) as f32 * 72.0, y + 172.0 + (i / 3) as f32 * 36.0, 66.0, 28.0);
            let name = if m == 60 { format!("1 {}", t("sa")) } else { format!("{m} {}", t("dk")) };
            self.pill(&name, Action::TimerStart(m), false, r, v, hits);
        }

        // Yakala
        let (x, w) = (292.0, 200.0);
        self.text(t("Yakala"), &self.fonts.header, Rect::new(x, y, w, 26.0), look.muted, f);
        for (i, (want, glyph, name, hint)) in [
            (Want::Area, CROP, t("Alan seç"), t("Görüntü panoya ve rafa gider")),
            (Want::Text, LETTERS, t("Yazıyı oku"), t("Ekrandaki yazıyı kopyalar")),
            (Want::Color, DROPPER, t("Renk al"), t("Rengin kodunu kopyalar")),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::new(x, y + 34.0 + i as f32 * 64.0, w, 56.0);
            let action = Action::Capture(want);
            self.fill(r, 12.0, if v.hover == Some(action) { look.rail } else { look.faint }, f);
            self.text(glyph, &self.fonts.icon, Rect::new(r.x + 6.0, r.y, 36.0, r.h), self.accent(v, 0.55), f);
            self.text(name, &self.fonts.body, Rect::new(r.x + 46.0, r.y + 8.0, w - 52.0, 20.0), look.text, f);
            self.text(hint, &self.fonts.tiny, Rect::new(r.x + 46.0, r.y + 28.0, w - 50.0, 18.0), look.muted, f);
            hits.push(Hit { area: r, track: r, action });
        }
        for (i, c) in v.picked.iter().take(6).enumerate() {
            let r = Rect::new(x + i as f32 * 34.0, y + 236.0, 28.0, 28.0);
            let action = Action::PickedColor(i);
            self.fill(r, 8.0, [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, 1.0], f);
            self.set(if v.hover == Some(action) { look.text } else { look.rail }, f);
            unsafe { self.canvas().DrawRoundedRectangle(&rounded(r, 8.0), &self.brush, 1.0, None) };
            hits.push(Hit { area: r, track: r, action });
        }
        let shown = if let Some(Action::PickedColor(i)) = v.hover { i } else { 0 };
        if let Some(c) = v.picked.get(shown) {
            let code = capture::color_code(*c);
            self.text(&code, &self.fonts.small, Rect::new(x, y + 268.0, w, 20.0), look.muted, f);
        }

        // Yapılacaklar
        let (x, w) = (522.0, 248.0);
        self.text(t("Yapılacaklar"), &self.fonts.header, Rect::new(x, y, w, 26.0), look.muted, f);
        let field = Rect::new(x, y + 32.0, w, 30.0);
        self.field(field, v.typed, t("Yeni ekle, örneğin: Render'a bak 18:00"), v.typing, v);
        hits.push(Hit { area: field, track: field, action: Action::TodoField });
        let (top, rows) = (y + 68.0, todo_rows(v.rows));
        let from = v.scroll.min(last_scroll(v.todos.len(), rows));
        self.bar(v.todos.len(), rows, from, x + w + 4.0, top, TODO_H, v);
        for (i, item) in v.todos.iter().enumerate().skip(from).take(rows) {
            let row = Rect::new(x, top + (i - from) as f32 * TODO_H, w, TODO_H - 2.0);
            let (done, remove) = (Action::TodoDone(i), Action::TodoRemove(i));
            let hover = v.hover == Some(done) || v.hover == Some(remove);
            if hover {
                self.fill(row, 7.0, look.faint, f);
            }
            let check = Rect::new(x + 6.0, row.y + 6.0, 14.0, 14.0);
            if item.done {
                self.fill(check, 4.0, self.accent(v, 0.55), f);
                self.text(CHECK, &self.fonts.icon_small, check, look.bg, f);
            } else {
                self.set(look.muted, f);
                unsafe { self.canvas().DrawRoundedRectangle(&rounded(check, 4.0), &self.brush, 1.2, None) };
            }
            let clock = item.at.as_ref().map_or("", |a| a.1.as_str());
            let room = if hover { 26.0 } else { 0.0 } + if clock.is_empty() { 0.0 } else { 40.0 };
            let name = Rect::new(x + 28.0, row.y, w - 32.0 - room, row.h);
            self.text(&item.text, &self.fonts.small, name, if item.done { look.muted } else { look.text }, f);
            if item.done {
                let line = self.width(&item.text, &self.fonts.small).min(name.w);
                self.fill(Rect::new(name.x, row.y + row.h / 2.0, line, 1.0), 0.0, look.muted, f);
            }
            let right = x + w - 4.0 - if hover { 26.0 } else { 0.0 };
            self.text(clock, &self.fonts.small_right, Rect::new(right - 40.0, row.y, 40.0, row.h), self.accent(v, 0.55), f);
            hits.push(Hit { area: row, track: row, action: done });
            let area = Rect::new(x + w - 26.0, row.y + 2.0, 22.0, 22.0);
            if hover {
                let c = if v.hover == Some(remove) { DANGER } else { look.muted };
                self.text(CROSS, &self.fonts.icon_small, area, c, f);
            }
            hits.push(Hit { area, track: area, action: remove });
        }
    }

    /// Yazma kutusu. Uzun metinde son yazılan taraf görünür.
    fn field(&self, r: Rect, typed: &str, hint: &str, typing: bool, v: &View) {
        let (look, f) = (self.look.get(), v.fade);
        self.fill(r, 9.0, if typing { look.rail } else { look.faint }, f);
        let inner = Rect::new(r.x + 10.0, r.y, r.w - 20.0, r.h);
        let long = self.width(typed, &self.fonts.small);
        let over = (long - inner.w + 2.0).max(0.0);
        if typed.is_empty() {
            // İmleç yazının üstüne binmesin.
            let shift = if typing { 5.0 } else { 0.0 };
            self.text(hint, &self.fonts.tiny, Rect { x: inner.x + shift, ..inner }, look.muted, f);
        } else {
            unsafe { self.canvas().PushAxisAlignedClip(&d2d(inner), D2D1_ANTIALIAS_MODE_ALIASED) };
            let whole = Rect { x: inner.x - over, w: long + 4.0, ..inner };
            self.text(typed, &self.fonts.small, whole, look.text, f);
            unsafe { self.canvas().PopAxisAlignedClip() };
        }
        if typing {
            let end = inner.x + long - over + 1.0;
            let bar = Rect::new(end, r.y + (r.h - 16.0) / 2.0, 1.5, 16.0);
            self.fill(bar, 0.5, self.accent(v, 0.55), f);
        }
    }

    fn island(&self, island: &Island, v: &View, hits: &mut Vec<Hit>) {
        let (x, y, w, f) = (30.0, v.shape.y + 14.0, 740.0, v.fade);
        let look = self.look.get();
        self.text(t("Canlı ada"), &self.fonts.header, Rect::new(x, y, 200.0, 26.0), look.muted, f);
        let total = format!("{} {}", t("Toplam"), usage::fmt_secs(island.total));
        self.text(&total, &self.fonts.small_right, Rect::new(x + w - 290.0, y, 204.0, 26.0), look.muted, f);
        self.pill(t("Geri"), Action::IslandPage, false, Rect::new(x + w - 70.0, y, 70.0, 26.0), v, hits);
        self.scene(island, Rect::new(x, y + 34.0, w, 250.0), v);
        let r = Rect::new(x + 4.0, y + 290.0, w - 8.0, 22.0);
        self.text(island.weather_text(), &self.fonts.body, r, look.text, f);
        let low = Rect { y: r.y + 23.0, ..r };
        self.text(&island.count_text(), &self.fonts.small, low, look.muted, f);
        self.text(&island.next_text(), &self.fonts.small_right, low, look.muted, f);
    }

    /// Soru dersinden sonra doğru, yanlış, boş ve not.
    fn marking(&self, title: &str, v: &View, hits: &mut Vec<Hit>) {
        let (x, y, w, f) = (190.0, v.shape.y + 14.0, 420.0, v.fade);
        let look = self.look.get();
        self.text(t("Sonucun"), &self.fonts.center, Rect::new(x, y + 14.0, w, 22.0), look.muted, f);
        self.text(title, &self.fonts.now, Rect::new(x, y + 38.0, w, 28.0), look.text, f);
        let names = [t("Doğru"), t("Yanlış"), t("Boş soru")];
        for (i, name) in names.into_iter().enumerate() {
            let r = Rect::new(x + i as f32 * 143.0, y + 88.0, 134.0, 22.0);
            self.text(name, &self.fonts.small, Rect { x: r.x + 4.0, ..r }, look.muted, f);
            self.form_field(i, Rect { y: r.y + 24.0, h: 36.0, ..r }, "0", false, v, hits);
        }
        self.text(t("Not"), &self.fonts.small, Rect::new(x + 4.0, y + 162.0, w, 22.0), look.muted, f);
        self.form_field(3, Rect::new(x, y + 186.0, w, 36.0), t("İstersen kısa bir not"), false, v, hits);
        let hint = t("Hepsini boş geçebilirsin. Tab ile sonraki kutuya geç, Enter ile kaydet.");
        self.text(hint, &self.fonts.center, Rect::new(x - 60.0, y + 232.0, w + 120.0, 22.0), look.muted, f);
        self.pill(t("Kaydet"), Action::MarksSave, true, Rect::new(x, y + 268.0, 276.0, 36.0), v, hits);
        self.pill(t("Geç"), Action::MarksSkip, false, Rect::new(x + 286.0, y + 268.0, 134.0, 36.0), v, hits);
    }

    #[allow(clippy::too_many_arguments)]
    fn form_field(&self, i: usize, r: Rect, hint: &str, secret: bool, v: &View, hits: &mut Vec<Hit>) {
        let hidden = "•".repeat(v.form[i].chars().count().min(40));
        let shown = if secret { &hidden } else { &v.form[i] };
        self.field(r, shown, hint, v.typing && v.form_at == i, v);
        hits.push(Hit { area: r, track: r, action: Action::FormField(i) });
    }

    fn notion(&self, v: &View, hits: &mut Vec<Hit>) {
        let (x, y, w, f) = (30.0, v.shape.y + 14.0, 740.0, v.fade);
        let look = self.look.get();
        self.text(t("Notion'a aktarma"), &self.fonts.header, Rect::new(x, y, 300.0, 26.0), look.muted, f);
        self.pill(t("Geri"), Action::NotionPage, false, Rect::new(x + w - 70.0, y, 70.0, 26.0), v, hits);
        let about = t("Biten dersler Notion'da bir tabloya yazılır. Molalar gitmez.");
        self.text(about, &self.fonts.body, Rect::new(x, y + 34.0, w, 24.0), look.text, f);
        let problem = v.notion.fail.as_ref().map(|fail| match fail {
            Fail::Offline => t("İnternet yok, gelince gönderilecek.").to_string(),
            Fail::Slow(_) => t("Notion biraz beklememizi istedi, yeniden denenecek.").to_string(),
            Fail::Key => t("Anahtar kabul edilmedi. Tamamını kopyaladığından emin ol.").to_string(),
            Fail::Access => t("Bu sayfaya izin yok. 3. adımı kontrol et.").to_string(),
            Fail::Link => t("Linkte sayfa bulunamadı. Sayfanın linkini kopyala.").to_string(),
            Fail::Refused(why) => format!("{}: {why}", t("Notion kabul etmedi")),
        });
        if v.notion.connected {
            let r = Rect::new(x, y + 92.0, w, 28.0);
            let good = t("Bağlı. Biten dersler kendiliğinden gönderilir.");
            self.text(good, &self.fonts.now, r, self.accent(v, 0.55), f);
            let line = match (&problem, v.notion.waiting) {
                (Some(p), n) => format!("{p} ({}: {n})", t("Notion'da bekleyen")),
                (None, n) => format!("{}: {n}", t("Notion'da bekleyen")),
            };
            self.text(&line, &self.fonts.center, Rect { y: r.y + 34.0, h: 22.0, ..r }, look.muted, f);
            let r = Rect::new(x + 180.0, y + 172.0, 184.0, 34.0);
            self.pill(t("Tabloyu aç"), Action::NotionTable, true, r, v, hits);
            self.pill(t("Bağlantıyı kes"), Action::NotionLeave, false, Rect { x: r.x + 196.0, ..r }, v, hits);
        } else {
            let steps = [
                t("1. Bağlantı sayfasını aç, \"New connection\" ile bir tane oluştur."),
                t("2. Kimlik olarak \"API token\" seç, \"Configuration\" sekmesinden anahtarı kopyala."),
                t("3. \"Content access\" sekmesinde yalnızca kayıtların gideceği sayfayı seç."),
                t("4. Anahtarı ve o sayfanın linkini buraya yapıştır, Bağla'ya bas."),
            ];
            for (i, step) in steps.into_iter().enumerate() {
                let r = Rect::new(x, y + 70.0 + i as f32 * 24.0, w - 190.0, 22.0);
                self.text(step, &self.fonts.small, r, look.muted, f);
            }
            let r = Rect::new(x + w - 176.0, y + 68.0, 176.0, 28.0);
            self.pill(t("Bağlantı sayfasını aç"), Action::NotionSite, false, r, v, hits);
            let half = Rect::new(x, y + 180.0, 362.0, 36.0);
            self.form_field(0, half, t("Anahtar (ntn_ ile başlar)"), true, v, hits);
            self.form_field(1, Rect { x: x + 378.0, ..half }, t("Sayfanın linki"), false, v, hits);
            let r = Rect::new(x + 270.0, y + 230.0, 200.0, 34.0);
            if v.notion.busy {
                self.text(t("Bağlanıyor…"), &self.fonts.center, r, look.text, f);
            } else {
                self.pill(t("Bağla"), Action::NotionConnect, true, r, v, hits);
            }
            if let Some(p) = problem.filter(|_| !v.notion.busy) {
                self.text(&p, &self.fonts.center, Rect::new(x, y + 272.0, w, 22.0), DANGER, f);
            }
        }
        let safe = t("Anahtar Windows'un kasasında saklanır, dosyaya yazılmaz.");
        self.text(safe, &self.fonts.center, Rect::new(x, y + 306.0, w, 22.0), look.muted, f);
    }

    fn mail(&self, v: &View, hits: &mut Vec<Hit>) {
        let (x, y, w, f) = (30.0, v.shape.y + 14.0, 740.0, v.fade);
        let look = self.look.get();
        self.text(t("Mailden doğrulama kodu"), &self.fonts.header, Rect::new(x, y, 300.0, 26.0), look.muted, f);
        self.pill(t("Geri"), Action::MailPage, false, Rect::new(x + w - 70.0, y, 70.0, 26.0), v, hits);
        let about = t("Doğrulama kodu gelince barda görünür, tek tıkla kopyalanır.");
        self.text(about, &self.fonts.body, Rect::new(x, y + 34.0, w, 24.0), look.text, f);
        let on = !v.mail.address.is_empty();
        let problem = v.mail.fail.as_ref().map(|p| match p {
            mail::Fail::Offline if on => t("İnternet yok, gelince kendiliğinden bağlanır."),
            mail::Fail::Offline => t("Bağlanılamadı. İnterneti kontrol edip yeniden dene."),
            mail::Fail::Password => t("Şifre kabul edilmedi. Normal şifren değil, uygulama şifresi gerekiyor."),
            mail::Fail::Address => t("Adres tanınmadı. Outlook ve Hotmail bu yolla bağlanmaz."),
            mail::Fail::Vault => t("Şifre Windows'un kasasına yazılamadı."),
        });
        if on {
            let r = Rect::new(x, y + 92.0, w, 28.0);
            let state = problem.unwrap_or(t("Bağlı. Kod gelince burada ve barda görünür."));
            self.text(state, &self.fonts.now, r, self.accent(v, 0.55), f);
            self.text(&v.mail.address, &self.fonts.center, Rect { y: r.y + 34.0, h: 22.0, ..r }, look.muted, f);
            if let Some(code) = v.code {
                let r = Rect::new(x + 270.0, y + 164.0, 200.0, 34.0);
                self.pill(&format!("{} {code}", t("Kopyala:")), Action::MailCopy, true, r, v, hits);
            }
            let r = Rect::new(x + 278.0, y + 214.0, 184.0, 34.0);
            self.pill(t("Bağlantıyı kes"), Action::MailLeave, false, r, v, hits);
        } else {
            let steps = [
                t("1. Google hesabında 2 Adımlı Doğrulama açık olmalı."),
                t("2. Şifre sayfasını aç, ad olarak Perch yaz, çıkan 16 harfi kopyala."),
                t("3. Mail adresini ve o şifreyi buraya yaz. Normal şifreni yazma."),
            ];
            for (i, step) in steps.into_iter().enumerate() {
                let r = Rect::new(x, y + 72.0 + i as f32 * 26.0, w - 190.0, 22.0);
                self.text(step, &self.fonts.small, r, look.muted, f);
            }
            let r = Rect::new(x + w - 176.0, y + 70.0, 176.0, 28.0);
            self.pill(t("Şifre sayfasını aç"), Action::MailSite, false, r, v, hits);
            let half = Rect::new(x, y + 172.0, 362.0, 36.0);
            self.form_field(0, half, t("Mail adresin"), false, v, hits);
            self.form_field(1, Rect { x: x + 378.0, ..half }, t("Uygulama şifresi (16 harf)"), true, v, hits);
            let r = Rect::new(x + 270.0, y + 224.0, 200.0, 34.0);
            if v.mail.busy {
                self.text(t("Bağlanıyor…"), &self.fonts.center, r, look.text, f);
            } else {
                self.pill(t("Bağla"), Action::MailConnect, true, r, v, hits);
            }
            if let Some(p) = problem.filter(|_| !v.mail.busy) {
                self.text(p, &self.fonts.center, Rect::new(x, y + 268.0, w, 22.0), DANGER, f);
            }
        }
        let safe = t("Şifre Windows'un kasasında durur. Mailler okundu sayılmaz, diske yazılmaz.");
        self.text(safe, &self.fonts.center, Rect::new(x, y + 306.0, w, 22.0), look.muted, f);
    }

    /// Bugünün özeti: ne kadar ders, ne kadar ders dışı. Tıklayınca rapor açılır.
    fn today(&self, x: f32, y: f32, w: f32, v: &View, hits: &mut Vec<Hit>) {
        let (look, f) = (self.look.get(), v.fade);
        let card = Rect::new(x, y, w, 42.0);
        let on = v.hover == Some(Action::ReportPage);
        self.fill(card, 12.0, if on { look.rail } else { look.faint }, f);
        let mut cells = vec![(t("Bugün çalıştın").to_string(), v.worked_today, self.accent(v, 0.55))];
        if let Some((site, secs)) = v.top_site {
            cells.push((format!("{} {site}", t("Ders dışı")), secs, look.text));
        }
        let cell = (w - 28.0) / cells.len() as f32;
        for (i, (label, secs, color)) in cells.iter().enumerate() {
            let r = Rect::new(x + 14.0 + i as f32 * cell, y + 4.0, cell - 6.0, 17.0);
            self.text(label, &self.fonts.tiny, r, look.muted, f);
            let r = Rect { y: y + 19.0, h: 20.0, ..r };
            self.text(&usage::fmt_secs(*secs), &self.fonts.header, r, *color, f);
        }
        self.text(FORWARD, &self.fonts.icon_small, Rect::new(x + w - 22.0, y, 16.0, 42.0), look.muted, f);
        hits.push(Hit { area: card, track: card, action: Action::ReportPage });
    }

    fn calendar(&self, c: &Calendar, v: &View, hits: &mut Vec<Hit>) {
        const STEP: f32 = 26.0;
        const CELL: f32 = 21.0;
        let (x, y, w, f) = (30.0, v.shape.y + 14.0, 740.0, v.fade);
        let look = self.look.get();
        self.text(t("Çalışma takvimi"), &self.fonts.header, Rect::new(x, y, 300.0, 26.0), look.muted, f);
        self.pill(t("Geri"), Action::CalendarPage, false, Rect::new(x + w - 70.0, y, 70.0, 26.0), v, hits);
        let shade = |level: usize| {
            let mut a = self.accent(v, 0.55);
            a[3] = [0.0, 0.28, 0.50, 0.74, 1.0][level];
            if level == 0 { look.faint } else { a }
        };
        let (left, top) = (x + 40.0, y + 54.0);
        for (row, day) in [(0, 0), (2, 2), (4, 4), (6, 6)] {
            let r = Rect::new(x, top + row as f32 * STEP, 36.0, CELL);
            self.text(usage::day_name(day), &self.fonts.tiny, r, look.muted, f);
        }
        let first = c.first();
        let mut month = 0;
        for week in 0..WEEKS {
            let cx = left + week as f32 * STEP;
            let m = usage::date(first + week * 7).1;
            // Son iki sütunda ad sığmaz.
            if m != month && week < WEEKS - 1 {
                self.text(month_name(m), &self.fonts.tiny, Rect::new(cx, y + 34.0, 40.0, 16.0), look.muted, f);
            }
            month = m;
            for d in 0..7 {
                let day = first + week * 7 + d;
                if day > c.today {
                    break;
                }
                let area = Rect::new(cx, top + d as f32 * STEP, CELL, CELL);
                let action = Action::CalendarDay(day);
                self.fill(area, 5.0, shade(c.level(day)), f);
                if day == c.today || v.hover == Some(action) {
                    self.set(look.text, f);
                    unsafe { self.canvas().DrawRoundedRectangle(&rounded(area, 5.0), &self.brush, 1.2, None) };
                }
                hits.push(Hit { area, track: area, action });
            }
        }
        let low = top + 7.0 * STEP + 6.0;
        let info = match v.hover {
            Some(Action::CalendarDay(day)) => {
                let name = Report { day, ..Default::default() }.day_text();
                format!("{name} · {}", usage::fmt_secs(c.on(day)))
            }
            _ => t("Bir güne tıkla, raporu açılsın.").to_string(),
        };
        self.text(&info, &self.fonts.small, Rect::new(left, low, 420.0, 20.0), look.muted, f);
        let right = left + WEEKS as f32 * STEP - 5.0;
        self.text(t("Az"), &self.fonts.small_right, Rect::new(right - 186.0, low, 40.0, 20.0), look.muted, f);
        for i in 0..5 {
            self.fill(Rect::new(right - 138.0 + i as f32 * 19.0, low + 3.0, 14.0, 14.0), 4.0, shade(i), f);
        }
        self.text(t("Çok"), &self.fonts.small, Rect::new(right - 38.0, low, 40.0, 20.0), look.muted, f);
        let days = |n: u32| format!("{n} {}", t("gün"));
        let facts = [
            (t("Bu hafta"), usage::fmt_secs(c.week())),
            (t("Şu anki seri"), days(c.streak())),
            (t("En uzun seri"), days(c.best())),
            (t("Toplam"), usage::fmt_secs(c.total())),
        ];
        for (i, (name, value)) in facts.into_iter().enumerate() {
            let r = Rect::new(x + i as f32 * 185.0, low + 34.0, 185.0, 24.0);
            self.text(&value, &self.fonts.now, r, look.text, f);
            self.text(name, &self.fonts.center, Rect { y: r.y + 23.0, h: 20.0, ..r }, look.muted, f);
        }
    }

    fn report(&self, r: &Report, v: &View, hits: &mut Vec<Hit>) {
        let (y, f) = (v.shape.y + 14.0, v.fade);
        let look = self.look.get();
        let tall = page_height(v.rows) - 24.0;

        // Dersler
        let (x, w) = (30.0, 420.0);
        self.fill(Rect::new(466.0, y, 1.0, tall), 0.0, look.faint, f);
        self.text(t("Rapor"), &self.fonts.header, Rect::new(x, y, 80.0, 26.0), look.muted, f);
        self.pill(t("Takvim"), Action::CalendarPage, false, Rect::new(x + 84.0, y, 84.0, 26.0), v, hits);
        self.text(&r.day_text(), &self.fonts.center, Rect::new(x + w - 166.0, y, 136.0, 26.0), look.text, f);
        for (glyph, step, at) in [(BACKWARD, -1, w - 194.0), (FORWARD, 1, w - 28.0)] {
            if step > 0 && r.day >= v.today {
                continue;
            }
            let (area, action) = (Rect::new(x + at, y, 28.0, 26.0), Action::ReportDay(step));
            let c = if v.hover == Some(action) { self.accent(v, 0.55) } else { look.muted };
            self.text(glyph, &self.fonts.icon_small, area, c, f);
            hits.push(Hit { area, track: area, action });
        }
        if r.lines.is_empty() {
            let hint = t("Bu gün kayıtlı ders yok.");
            self.text(hint, &self.fonts.center, Rect::new(x, y + tall / 2.0 - 12.0, w, 24.0), look.muted, f);
        }
        let (top, rows) = (y + 32.0, task_rows(v.rows));
        let from = v.scroll.min(last_scroll(r.lines.len(), rows));
        self.bar(r.lines.len(), rows, from, x + w + 4.0, top, TASK_H, v);
        for (i, l) in r.lines.iter().enumerate().skip(from).take(rows) {
            let row = Rect::new(x, top + (i - from) as f32 * TASK_H, w, TASK_H - 2.0);
            self.fill(row, 8.0, look.faint, f);
            // Arkada, planın ne kadarının çalışıldığı.
            let share = (l.worked as f32 / l.planned.max(1) as f32).clamp(0.0, 1.0);
            let mut c = self.accent(v, 0.55);
            c[3] = 0.22;
            self.fill(Rect { w: (row.w * share).max(8.0), ..row }, 8.0, c, f);
            let (glyph, c) = match (l.quit + l.skipped, l.done) {
                (1.., _) => (CROSS, LOW),
                (_, 1..) => (CHECK, self.accent(v, 0.55)),
                _ => (BOOK, look.muted),
            };
            self.text(glyph, &self.fonts.icon_small, Rect::new(x + 6.0, row.y + 2.0, 24.0, 24.0), c, f);
            let name = match l.marks {
                Some([a, b, c]) if english() => format!("{}  ·  {a}R {b}W {c}B", l.title),
                Some([a, b, c]) => format!("{}  ·  {a}D {b}Y {c}B", l.title),
                None => l.title.clone(),
            };
            self.text(&name, &self.fonts.body, Rect::new(x + 36.0, row.y, w - 190.0, row.h), look.text, f);
            if !l.id.is_empty() {
                let action = Action::ReportRow(i);
                if v.hover == Some(action) {
                    self.set(look.rail, f);
                    unsafe { self.canvas().DrawRoundedRectangle(&rounded(row, 8.0), &self.brush, 1.5, None) };
                }
                hits.push(Hit { area: row, track: row, action });
            }
            let time = format!("{} / {}", usage::fmt_secs(l.worked), usage::fmt_secs(l.planned));
            self.text(&time, &self.fonts.small_right, Rect::new(x + w - 150.0, row.y, 140.0, row.h), look.muted, f);
        }

        // Özet
        let (x, w) = (484.0, 286.0);
        self.text(t("Toplam odak"), &self.fonts.center, Rect::new(x, y + 4.0, w, 22.0), look.muted, f);
        self.text(&usage::fmt_secs(r.worked), &self.fonts.total, Rect::new(x, y + 28.0, w, 44.0), look.text, f);
        let mut facts = vec![
            (t("Tamamlanan görev").to_string(), r.done.to_string()),
            (t("Erken bırakma").to_string(), r.quits.to_string()),
            (t("Mola").to_string(), usage::fmt_secs(r.rest)),
        ];
        if r.skips > 0 {
            facts.insert(1, (t("Atlanan görev").to_string(), r.skips.to_string()));
        }
        for (site, secs) in r.sites.iter().take(if r.skips > 0 { 2 } else { 3 }) {
            facts.push((format!("{} {site}", t("Ders dışı")), usage::fmt_secs(*secs)));
        }
        for (i, (name, value)) in facts.iter().enumerate() {
            let line = Rect::new(x + 20.0, y + 88.0 + i as f32 * 26.0, w - 40.0, 24.0);
            self.text(name, &self.fonts.small, line, look.muted, f);
            self.text(value, &self.fonts.small_right, line, look.text, f);
        }
        // Yarış yalnızca bugünün raporunda ve yer varsa.
        if let Some(race) = v.race.filter(|_| r.day == v.today && facts.len() <= 4) {
            let most = race.then.max(race.now).max(1) as f32;
            let past = if race.average { t("Ortalama") } else { t("Dün") };
            for (i, (name, secs, mine)) in [(past, race.then, false), (t("Bugün"), race.now, true)].into_iter().enumerate() {
                let line = Rect::new(x + 20.0, y + 202.0 + i as f32 * 24.0, w - 40.0, 22.0);
                self.text(name, &self.fonts.small, line, look.muted, f);
                let rail = Rect::new(line.x + 62.0, line.y + 7.0, 114.0, 8.0);
                self.fill(rail, 4.0, look.faint, f);
                let c = if mine { self.accent(v, 0.55) } else { look.muted };
                self.fill(Rect { w: (rail.w * secs as f32 / most).max(8.0), ..rail }, 4.0, c, f);
                self.text(&usage::fmt_secs(secs), &self.fonts.small_right, line, look.text, f);
            }
        }
        let wide = Rect::new(x + 20.0, y + 262.0, w - 40.0, 32.0);
        self.pill(t("Raporu kopyala"), Action::ReportCopy, true, wide, v, hits);
        let notion = match (v.notion.connected, v.notion.waiting) {
            (false, _) => t("Notion'a bağla").to_string(),
            (_, 0) => t("Notion bağlı").to_string(),
            (_, n) => format!("{}: {n}", t("Notion'da bekleyen")),
        };
        let low = Rect { y: y + 302.0, ..wide };
        self.pill(&notion, Action::NotionPage, false, Rect { w: low.w - 78.0, ..low }, v, hits);
        self.pill(t("Geri"), Action::ReportPage, false, Rect { x: low.x + low.w - 70.0, w: 70.0, ..low }, v, hits);
    }

    /// İzinli ve yasaklı programlar; yanında listede olmayan açık programlar.
    fn rules(&self, v: &View, hits: &mut Vec<Hit>) {
        let (y, f) = (v.shape.y + 14.0, v.fade);
        let look = self.look.get();
        let rows = task_rows(v.rows);
        let icon_of = |path: &str| {
            let app = v.system.apps.iter().find(|a| exe_of(&a.path) == exe_of(path));
            app.map_or_else(|| path.to_string(), |a| a.path.clone())
        };
        for (n, verdict) in [Verdict::Allow, Verdict::Block].into_iter().enumerate() {
            let (x, w) = (30.0 + n as f32 * 250.0, 236.0);
            let name = if verdict == Verdict::Allow { t("İzinli") } else { t("Yasaklı") };
            self.text(name, &self.fonts.header, Rect::new(x, y, w, 26.0), look.muted, f);
            let list = v.rules.with(verdict);
            let from = v.scroll.min(last_scroll(list.len(), rows));
            self.bar(list.len(), rows, from, x + w + 4.0, y + 32.0, TASK_H, v);
            for (i, rule) in list.iter().enumerate().skip(from).take(rows) {
                let row = Rect::new(x, y + 32.0 + (i - from) as f32 * TASK_H, w, TASK_H - 2.0);
                let (swap, remove) = (Action::RuleSwap(verdict, i), Action::RuleRemove(verdict, i));
                self.fill(row, 8.0, look.faint, f);
                let path = if rule.path.is_empty() { &rule.exe } else { &rule.path };
                self.icon(&icon_of(path), x + 8.0, row.y + 6.0, f);
                self.text(&app_name(&rule.exe), &self.fonts.body, Rect::new(x + 32.0, row.y, w - 88.0, row.h), look.text, f);
                for (k, (glyph, action)) in [(SWAP, swap), (CROSS, remove)].into_iter().enumerate() {
                    let area = Rect::new(x + w - 54.0 + k as f32 * 26.0, row.y + 2.0, 24.0, 24.0);
                    let on = v.hover == Some(action);
                    let c = if on { self.accent(v, 0.55) } else { look.muted };
                    self.text(glyph, &self.fonts.icon_small, area, c, f);
                    hits.push(Hit { area, track: area, action });
                }
            }
        }
        let (x, w) = (530.0, 240.0);
        self.fill(Rect::new(x - 12.0, y, 1.0, page_height(v.rows) - 24.0), 0.0, look.faint, f);
        self.text(t("Açık programlar"), &self.fonts.header, Rect::new(x, y, w - 80.0, 26.0), look.muted, f);
        self.pill(t("Geri"), Action::RulesPage, false, Rect::new(x + w - 70.0, y, 70.0, 26.0), v, hits);
        if v.unlisted.is_empty() {
            let r = Rect::new(x, y + 32.0, w, TASK_H);
            self.text(t("Hepsi listede."), &self.fonts.small, r, look.muted, f);
        }
        let low = y + 254.0;
        self.fill(Rect::new(x, low - 8.0, w, 1.0), 0.0, look.faint, f);
        self.text(t("Siteler"), &self.fonts.header, Rect::new(x, low, w, 22.0), look.muted, f);
        let r = Rect::new(x, low + 22.0, w, 22.0);
        self.text("Instagram · YouTube Shorts", &self.fonts.body, r, look.text, f);
        let r = Rect::new(x, low + 50.0, w, 28.0);
        self.pill(t("Eklenti klasörünü aç"), Action::Extension, false, r, v, hits);
        for (i, path) in v.unlisted.iter().take(7).enumerate() {
            let row = Rect::new(x, y + 32.0 + i as f32 * TASK_H, w, TASK_H - 2.0);
            self.icon(path, x + 4.0, row.y + 6.0, f);
            self.text(&app_name(path), &self.fonts.body, Rect::new(x + 28.0, row.y, w - 88.0, row.h), look.text, f);
            for (k, (glyph, verdict)) in [(CHECK, Verdict::Allow), (BAN, Verdict::Block)].into_iter().enumerate() {
                let action = Action::RuleAdd(verdict, i);
                let area = Rect::new(x + w - 54.0 + k as f32 * 28.0, row.y + 1.0, 26.0, 26.0);
                let on = v.hover == Some(action);
                self.fill(area, 8.0, if on { look.rail } else { look.faint }, f);
                let c = if on && k == 1 { DANGER } else { look.text };
                self.text(glyph, &self.fonts.icon_small, area, c, f);
                hits.push(Hit { area, track: area, action });
            }
        }
    }

    fn focus(&self, v: &View, hits: &mut Vec<Hit>) {
        if v.rules_open {
            return self.rules(v, hits);
        }
        if let Some(title) = v.marking {
            return self.marking(title, v, hits);
        }
        if v.notion_open {
            return self.notion(v, hits);
        }
        if let Some(island) = v.island {
            return self.island(island, v, hits);
        }
        if let Some(calendar) = v.calendar {
            return self.calendar(calendar, v, hits);
        }
        if let Some(report) = v.report {
            return self.report(report, v, hits);
        }
        let (y, f) = (v.shape.y + 14.0, v.fade);
        let look = self.look.get();
        let tall = page_height(v.rows) - 24.0;
        let time = |at: f64| {
            let s = (v.clock as f64 + at - v.now).rem_euclid(86_400.0) as u32;
            format!("{:02}:{:02}", s / 3600, s / 60 % 60)
        };
        let starts = v.focus.starts(v.now);
        let current = v.focus.current();

        // Plan
        let (x, w) = (30.0, 420.0);
        self.fill(Rect::new(466.0, y, 1.0, tall), 0.0, look.faint, f);
        self.text(t("Bugünün planı"), &self.fonts.header, Rect::new(x, y, 150.0, 26.0), look.muted, f);
        if let Some(end) = starts.last().filter(|_| !v.focus.plan.is_empty()) {
            let label = if current.is_some() { t("Bitiş") } else { t("Şimdi başlarsan bitiş") };
            let r = Rect::new(x + 150.0, y, w - 156.0, 26.0);
            self.text(&format!("{label} {}", time(*end)), &self.fonts.small_right, r, look.muted, f);
        } else {
            let hint = t("Planın boş. Aşağıya ilk görevini yaz.");
            self.text(hint, &self.fonts.center, Rect::new(x, y + tall / 2.0 - 24.0, w, 24.0), look.muted, f);
        }
        let (top, rows) = (y + 32.0, task_rows(v.rows));
        let from = v.scroll.min(last_scroll(v.focus.plan.len(), rows));
        self.bar(v.focus.plan.len(), rows, from, x + w + 4.0, top, TASK_H, v);
        for (i, task) in v.focus.plan.iter().enumerate().skip(from).take(rows) {
            let row = Rect::new(x, top + (i - from) as f32 * TASK_H, w, TASK_H - 2.0);
            let (now, over) = (current == Some(i), current.is_some_and(|c| i < c));
            let free = v.focus.free(i);
            let buttons = [
                (UP, Action::TaskUp(i), i > 0 && v.focus.free(i - 1)),
                (DOWN, Action::TaskDown(i), v.focus.free(i + 1)),
                (CROSS, Action::TaskRemove(i), true),
            ];
            let mine = [Action::TaskEdit(i), Action::TaskRest(i), Action::TaskLink(i)];
            let hover = v.hover.is_some_and(|h| mine.contains(&h) || buttons.iter().any(|b| b.1 == h));
            if now || v.editing == Some(i) {
                self.fill(row, 8.0, look.rail, f);
            } else if hover {
                self.fill(row, 8.0, look.faint, f);
            }
            if free {
                hits.push(Hit { area: row, track: row, action: Action::TaskEdit(i) });
            }
            let color = if over { look.muted } else { look.text };
            let icon = Rect::new(x + 4.0, row.y + 2.0, 24.0, 24.0);
            let (glyph, tint) = match (over, task.rest) {
                (true, _) => (CHECK, self.accent(v, 0.55)),
                (_, true) => (CUP, if now { self.accent(v, 0.55) } else { look.muted }),
                (_, false) => (BOOK, if now { self.accent(v, 0.55) } else { look.muted }),
            };
            self.text(glyph, &self.fonts.icon, icon, tint, f);
            if free {
                hits.push(Hit { area: icon, track: icon, action: Action::TaskRest(i) });
            }
            self.text(&time(starts[i]), &self.fonts.small, Rect::new(x + 34.0, row.y, 40.0, row.h), look.muted, f);
            let tools = if hover && free { 78.0 } else { 0.0 };
            let mut right = x + w - 6.0 - tools;
            let minutes = format!("{} {}", task.minutes, t("dk"));
            self.text(&minutes, &self.fonts.small_right, Rect::new(right - 50.0, row.y, 50.0, row.h), look.muted, f);
            right -= 54.0;
            if !task.link.is_empty() {
                let area = Rect::new(right - 24.0, row.y + 2.0, 24.0, 24.0);
                let on = v.hover == Some(Action::TaskLink(i));
                let c = if on { self.accent(v, 0.55) } else { look.muted };
                self.text(LINK, &self.fonts.icon_small, area, c, f);
                hits.push(Hit { area, track: area, action: Action::TaskLink(i) });
                right -= 26.0;
            }
            let name = Rect::new(x + 78.0, row.y, right - x - 82.0, row.h);
            self.text(&task.title, &self.fonts.body, name, color, f);
            for (n, (glyph, action, can)) in buttons.into_iter().enumerate() {
                if !(hover && free && can) {
                    continue;
                }
                let area = Rect::new(x + w - 82.0 + n as f32 * 26.0, row.y + 2.0, 24.0, 24.0);
                let c = match v.hover == Some(action) {
                    true if glyph == CROSS => DANGER,
                    true => self.accent(v, 0.55),
                    false => look.muted,
                };
                self.text(glyph, &self.fonts.icon_small, area, c, f);
                hits.push(Hit { area, track: area, action });
            }
        }
        let field = Rect::new(x, v.shape.y + page_height(v.rows) - 38.0, w - 78.0, 30.0);
        let r = Rect { x: x + w - 70.0, w: 70.0, ..field };
        self.pill(t("Ada"), Action::IslandPage, false, r, v, hits);
        self.field(field, v.draft, t("Görev, dakika, istersen link: Matematik 40"), v.typing, v);
        hits.push(Hit { area: field, track: field, action: Action::TaskField });

        // Sayaç
        let (x, w) = (484.0, 286.0);
        let wide = Rect::new(x + 20.0, 0.0, w - 40.0, 34.0);
        let Some(i) = current else {
            let (work, rest) = v.focus.totals();
            let total = usage::fmt_secs((work + rest) * 60);
            self.text(&total, &self.fonts.total, Rect::new(x, y + 36.0, w, 44.0), look.text, f);
            let parts = format!(
                "{} {} · {} {}",
                usage::fmt_secs(work * 60),
                t("ders"),
                usage::fmt_secs(rest * 60),
                t("mola")
            );
            if work + rest > 0 {
                self.text(&parts, &self.fonts.center, Rect::new(x, y + 84.0, w, 22.0), look.muted, f);
                let name = lang::start_mode(&v.rules.name);
                self.pill(&name, Action::FocusStart, true, Rect { y: y + 122.0, ..wide }, v, hits);
                let hint = t("Yasaklılar kapanır, bildirimler susar");
                self.text(hint, &self.fonts.center, Rect::new(x, y + 158.0, w, 20.0), look.muted, f);
            }
            let (label, on) = match v.quiet_mode {
                true => (t("Odak modunu kapat"), true),
                false => (t("Yalnızca odak modu"), false),
            };
            self.pill(label, Action::QuietMode, on, Rect { y: y + 196.0, ..wide }, v, hits);
            let r = Rect::new(x, y + 232.0, w, 20.0);
            if on {
                self.text(t("Bildirimler susuyor"), &self.fonts.center, r, self.accent(v, 0.55), f);
            } else if let Some(race) = v.race {
                self.text(&race.text(), &self.fonts.center, r, look.muted, f);
            }
            let low = Rect { y: y + 258.0, h: 30.0, ..wide };
            self.pill(t("İzinli ve yasaklı"), Action::RulesPage, false, low, v, hits);
            self.today(x + 20.0, y + 296.0, w - 40.0, v, hits);
            return;
        };
        let task = &v.focus.plan[i];
        let count = format!("{} / {}", i + 1, v.focus.plan.len());
        self.text(&count, &self.fonts.center, Rect::new(x, y + 6.0, w, 22.0), look.muted, f);
        let title = if v.focus.paused() { t("Kısa mola") } else { &task.title };
        self.text(title, &self.fonts.now, Rect::new(x + 6.0, y + 30.0, w - 12.0, 26.0), look.text, f);
        self.text(&v.focus.clock(v.now), &self.fonts.huge, Rect::new(x, y + 62.0, w, 56.0), look.text, f);
        let rail = Rect::new(x + 20.0, y + 128.0, w - 40.0, 6.0);
        self.fill(rail, 3.0, look.faint, f);
        let done = Rect { w: (rail.w * (1.0 - v.focus.share(v.now))).max(6.0), ..rail };
        self.fill(done, 3.0, self.accent(v, 0.55), f);
        let after = match v.focus.plan.get(i + 1) {
            _ if v.quitting.is_some() => t("Bırakırsan adanda fırtına çıkar.").to_string(),
            _ if v.skipping => {
                let (worked, planned) = v.focus.progress(v.now);
                format!("{} {} / {}", t("Gerçekten bitti mi?"), usage::fmt_secs(worked), usage::fmt_secs(planned))
            }
            _ if v.focus.paused() => format!("{}: {}", t("Sonra"), task.title),
            Some(n) => format!("{}: {} · {} {}", t("Sonra"), n.title, n.minutes, t("dk")),
            None => t("Son görev").to_string(),
        };
        self.text(&after, &self.fonts.center, Rect::new(x + 6.0, y + 142.0, w - 12.0, 22.0), look.muted, f);
        let (first, second) = (Rect { y: y + 172.0, h: 32.0, ..wide }, Rect { y: y + 208.0, h: 32.0, ..wide });
        match v.quitting {
            None if v.skipping => {
                self.pill(t("Derse devam et"), Action::SkipNo, true, first, v, hits);
                self.pill(t("Evet, atla"), Action::SkipYes, false, second, v, hits);
            }
            None => {
                self.pill(t("Bitti, sıradaki"), Action::FocusNext, true, first, v, hits);
                self.pill(t("Odağı bitir"), Action::FocusEnd, false, second, v, hits);
            }
            Some(left) => {
                self.pill(t("Vazgeç, derse dön"), Action::FocusStay, true, first, v, hits);
                if left > 0 {
                    let wait = format!("{} 0:{left:02}", t("Bırakmak için bekle"));
                    self.text(&wait, &self.fonts.center, second, look.muted, f);
                } else {
                    self.pill(t("Eminim, bırak"), Action::FocusQuit, false, second, v, hits);
                }
            }
        }
        let half = (wide.w - 8.0) / 2.0;
        let low = Rect { y: y + 244.0, h: 28.0, ..wide };
        if task.link.is_empty() {
            self.pill(t("İzinli ve yasaklı"), Action::RulesPage, false, low, v, hits);
        } else {
            self.pill(t("Linki aç"), Action::TaskLink(i), false, Rect { w: half, ..low }, v, hits);
            let r = Rect { x: low.x + half + 8.0, w: half, ..low };
            self.pill(t("İzinli ve yasaklı"), Action::RulesPage, false, r, v, hits);
        }
        // Kapatılan program ile yarışın durumu sırayla görünür.
        let race = v.race.map(|r| r.text());
        let turn = v.now as u64 / 6 % 2 == 0;
        let news = match (v.focus.working(), v.blocked, race.as_deref()) {
            (false, ..) => Some(t("Mola: her şey serbest")),
            (_, Some(b), Some(r)) => Some(if turn { b } else { r }),
            (_, b, r) => b.or(r),
        };
        if let Some(text) = news {
            self.text(text, &self.fonts.center, Rect::new(x, y + 274.0, w, 20.0), look.muted, f);
        }
        self.today(x + 20.0, y + 296.0, w - 40.0, v, hits);
    }

    fn shelf(&self, v: &View, hits: &mut Vec<Hit>) {
        let (x, y, w, f) = (30.0, v.shape.y + 14.0, 740.0, v.fade);
        let look = self.look.get();
        match v.shelf_page {
            ShelfPage::Files => {}
            ShelfPage::Phone => return self.phone(v, hits),
            ShelfPage::Convert => return self.converter(v, hits),
        }
        let page = Rect::new(x, y + 36.0, w, page_height(v.rows) - 56.0);
        if v.drop_over {
            self.fill(page, 12.0, look.rail, f);
        }
        if v.shelf.is_empty() {
            self.set(look.rail, f);
            unsafe { self.canvas().DrawRoundedRectangle(&rounded(page, 12.0), &self.brush, 1.5, None) };
            let mid = page.y + page.h / 2.0;
            self.text(BOX, &self.fonts.icon, Rect::new(x, mid - 34.0, w, 30.0), self.accent(v, 0.55), f);
            let hint = t("Dosyaları ekranın üstündeki çizgiye sürükle, burada bekler.");
            self.text(hint, &self.fonts.center, Rect::new(x, mid, w, 24.0), look.muted, f);
            let r = Rect::new(x + w / 2.0 - 148.0, mid + 36.0, 140.0, 28.0);
            self.pill(t("Telefondan al"), Action::PhonePage, false, r, v, hits);
            // Rafta dosya yokken de linkten indirilebilsin.
            self.pill(t("Linkten indir"), Action::ConvertPage, false, Rect { x: r.x + 156.0, ..r }, v, hits);
            return;
        }
        let title = format!("{} {}", v.shelf.len(), t("dosya rafta"));
        self.text(&title, &self.fonts.header, Rect::new(x, y, 160.0, 26.0), look.muted, f);
        let mut at = x + w;
        for (label, action, on, pw) in [
            (t("Temizle"), Action::ShelfClear, false, 74.0),
            (t("Hepsini sürükle"), Action::ShelfAll, false, 118.0),
            (t("Taşı"), Action::ShelfMove(true), v.moving, 58.0),
            (t("Kopyala"), Action::ShelfMove(false), !v.moving, 74.0),
            (t("Dönüştür"), Action::ConvertPage, false, 84.0),
            (t("Telefona gönder"), Action::PhonePage, false, 122.0),
        ] {
            at -= pw;
            self.pill(label, action, on, Rect::new(at, y, pw, 26.0), v, hits);
            at -= 8.0;
        }
        const COLS: usize = 5;
        let (tw, th) = ((w - 8.0 * (COLS - 1) as f32) / COLS as f32, 88.0);
        for (i, path) in v.shelf.iter().enumerate() {
            let (col, row) = ((i % COLS) as f32, (i / COLS) as f32);
            let r = Rect::new(x + col * (tw + 8.0), y + 38.0 + row * (th + 8.0), tw, th);
            let (item, remove) = (Action::ShelfItem(i), Action::ShelfRemove(i));
            let hover = v.hover == Some(item) || v.hover == Some(remove);
            self.fill(r, 10.0, if hover { look.rail } else { look.faint }, f);
            self.thumb(path, Rect::new(r.x + tw / 2.0 - 24.0, r.y + 8.0, 48.0, 48.0), f);
            let name = path.rsplit('\\').next().unwrap_or(path);
            self.text(name, &self.fonts.center, Rect::new(r.x + 8.0, r.y + 60.0, tw - 16.0, 22.0), look.text, f);
            hits.push(Hit { area: r, track: r, action: item });
            if hover {
                let area = Rect::new(r.x + tw - 26.0, r.y + 4.0, 22.0, 22.0);
                let c = if v.hover == Some(remove) { DANGER } else { look.muted };
                self.text(CROSS, &self.fonts.icon_small, area, c, f);
                hits.push(Hit { area, track: area, action: remove });
            }
        }
    }

    /// QR kodu; kareler tam piksele oturur ki kamera net görsün.
    fn qr(&self, text: &str, r: Rect, f: f32) {
        let Ok(code) = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium) else { return };
        let n = code.size();
        let cell = (r.w / (n + 8) as f32).floor();
        let edge = ((r.w - cell * n as f32) / 2.0).floor();
        self.fill(r, 14.0, [1.0; 4], f);
        self.set([0.0, 0.0, 0.0, 1.0], f);
        for y in 0..n {
            for x in (0..n).filter(|x| code.get_module(*x, y)) {
                let at = Rect::new(r.x + edge + x as f32 * cell, r.y + edge + y as f32 * cell, cell, cell);
                unsafe { self.canvas().FillRectangle(&d2d(at), &self.brush) };
            }
        }
    }

    fn phone(&self, v: &View, hits: &mut Vec<Hit>) {
        let (x, y, w, f) = (30.0, v.shape.y + 14.0, 740.0, v.fade);
        let look = self.look.get();
        self.text(t("Telefona gönder"), &self.fonts.header, Rect::new(x, y, 300.0, 26.0), look.muted, f);
        self.pill(t("Geri"), Action::PhonePage, false, Rect::new(x + w - 70.0, y, 70.0, 26.0), v, hits);
        let code = Rect::new(x, y + 40.0, 240.0, 240.0);
        let off = v.phone.over || v.phone_url.is_empty();
        if off {
            self.fill(code, 14.0, look.faint, f);
            let r = Rect::new(code.x + 60.0, code.y + 104.0, 120.0, 32.0);
            self.pill(t("Yeniden aç"), Action::PhoneOpen, true, r, v, hits);
        } else {
            self.qr(v.phone_url, code, f);
            let r = Rect::new(x, y + 286.0, 240.0, 18.0);
            self.text(v.phone_url.trim_start_matches("http://"), &self.fonts.tiny, r, look.muted, f);
        }
        let (x, w) = (298.0, 472.0);
        for (i, line) in [
            t("1. Telefonunun kamerasını QR koda tut, çıkan linke dokun."),
            t("2. Açılan sayfada İndir'e bas. Oradan bilgisayara dosya da yollayabilirsin."),
            t("Telefon ve bilgisayar aynı Wi-Fi'da olmalı. Windows sorarsa izin ver."),
        ]
        .into_iter()
        .enumerate()
        {
            let c = if i < 2 { look.text } else { look.muted };
            self.text(line, &self.fonts.small, Rect::new(x, y + 38.0 + i as f32 * 22.0, w, 20.0), c, f);
        }
        let s = v.phone;
        let mut state = if v.phone_url.is_empty() {
            t("Ağ bağlantısı bulunamadı.").to_string()
        } else if s.over {
            t("10 dakika kullanılmadığı için kapandı.").to_string()
        } else if let Some((name, p)) = &s.now {
            format!("{}  {name}", percent(*p as f32))
        } else if s.met {
            t("Telefon bağlandı").to_string()
        } else {
            t("Telefon bekleniyor…").to_string()
        };
        for (n, word) in [(s.sent, t("gönderildi")), (s.got, t("geldi"))] {
            if n > 0 {
                state += &format!("  ·  {n} {word}");
            }
        }
        self.text(&state, &self.fonts.header, Rect::new(x, y + 112.0, w, 22.0), self.accent(v, 0.55), f);
        const ROWS: usize = 5;
        let from = v.scroll.min(last_scroll(v.shelf.len(), ROWS));
        self.bar(v.shelf.len(), ROWS, from, x + w + 4.0, y + 142.0, TASK_H, v);
        for (i, path) in v.shelf.iter().enumerate().skip(from).take(ROWS) {
            let row = Rect::new(x, y + 142.0 + (i - from) as f32 * TASK_H, w, TASK_H - 2.0);
            let action = Action::PhoneToggle(i);
            // Klasör gönderilemez.
            let on = !v.phone_skip.contains(path) && !std::path::Path::new(path).is_dir();
            self.fill(row, 8.0, if v.hover == Some(action) { look.rail } else { look.faint }, f);
            let check = Rect::new(x + 9.0, row.y + 7.0, 14.0, 14.0);
            if on {
                self.fill(check, 4.0, self.accent(v, 0.55), f);
                self.text(CHECK, &self.fonts.icon_small, check, look.bg, f);
            } else {
                self.set(look.muted, f);
                unsafe { self.canvas().DrawRoundedRectangle(&rounded(check, 4.0), &self.brush, 1.2, None) };
            }
            self.icon(path, x + 32.0, row.y + 6.0, f);
            let c = if on { look.text } else { look.muted };
            let name = phone::file_name(path);
            self.text(&name, &self.fonts.small, Rect::new(x + 56.0, row.y, w - 66.0, row.h), c, f);
            hits.push(Hit { area: row, track: row, action });
        }
        let note = t("Telefondan gelenler İndirilenler içindeki Perch klasörüne kaydedilir.");
        self.text(note, &self.fonts.small, Rect::new(x, y + 304.0, w, 20.0), look.muted, f);
    }

    fn converter(&self, v: &View, hits: &mut Vec<Hit>) {
        let (x, y, w, f) = (30.0, v.shape.y + 14.0, 740.0, v.fade);
        let look = self.look.get();
        self.text(t("Dönüştür"), &self.fonts.header, Rect::new(x, y, 120.0, 26.0), look.muted, f);
        self.pill(t("Geri"), Action::ConvertPage, false, Rect::new(x + w - 70.0, y, 70.0, 26.0), v, hits);
        for (i, (label, recipe)) in [("MP3", Recipe::Mp3), ("MP4", Recipe::Mp4)].into_iter().enumerate() {
            let r = Rect::new(x + 478.0 + i as f32 * 96.0, y, 90.0, 26.0);
            self.pill(label, Action::FromLink(recipe), false, r, v, hits);
        }
        let area = Rect::new(x + 92.0, y, 378.0, 26.0);
        self.fill(area, 8.0, if v.hover == Some(Action::LinkBox) { look.rail } else { look.faint }, f);
        let (text, colour) = if v.link.is_empty() {
            (t("YouTube linkini kopyala, yapıştırmak için buraya tıkla"), look.muted)
        } else {
            (v.link.trim_start_matches("https://"), look.text)
        };
        let inside = Rect::new(area.x + 10.0, area.y, area.w - 20.0, area.h);
        self.text(text, &self.fonts.small, inside, colour, f);
        hits.push(Hit { area, track: area, action: Action::LinkBox });
        let files: Vec<(usize, &String)> =
            v.shelf.iter().enumerate().filter(|p| convert::Kind::of(p.1).is_some()).collect();
        let note = Rect::new(x, y + 304.0, w, 20.0);
        self.text(
            t("Asıl dosyana dokunulmaz, yenisi yanına yazılır ve rafa eklenir."),
            &self.fonts.center,
            note,
            look.muted,
            f,
        );
        if files.is_empty() {
            let hint = t("Rafta dönüştürülebilir dosya yok. Video, ses, resim veya GIF bırak.");
            self.text(hint, &self.fonts.center, Rect::new(x, y + 100.0, w, 24.0), look.muted, f);
            let hint = t("YouTube'dan indirmek için linki yukarıdaki kutuya yapıştır, MP3 ya da MP4'e bas.");
            self.text(hint, &self.fonts.center, Rect::new(x, y + 130.0, w, 24.0), look.muted, f);
            if v.convert.is_none() {
                return;
            }
        }
        const ROWS: usize = 8;
        let from = v.scroll.min(last_scroll(files.len(), ROWS));
        self.bar(files.len(), ROWS, from, x + 334.0, y + 38.0, TASK_H, v);
        for (n, (i, path)) in files.iter().skip(from).take(ROWS).enumerate() {
            let row = Rect::new(x, y + 38.0 + n as f32 * TASK_H, 330.0, TASK_H - 2.0);
            let action = Action::ConvertPick(*i);
            let picked = *path == v.convert_pick;
            self.fill(row, 8.0, if picked || v.hover == Some(action) { look.rail } else { look.faint }, f);
            self.icon(path, x + 8.0, row.y + 6.0, f);
            let c = if picked { self.accent(v, 0.55) } else { look.text };
            let name = phone::file_name(path);
            self.text(&name, &self.fonts.small, Rect::new(x + 32.0, row.y, 290.0, row.h), c, f);
            hits.push(Hit { area: row, track: row, action });
        }

        let (x, w) = (384.0, 386.0);
        if !files.is_empty() {
            self.text(t("Neye dönüşsün?"), &self.fonts.header, Rect::new(x, y + 34.0, w, 24.0), look.muted, f);
        }
        match convert::Kind::of(v.convert_pick).filter(|_| !files.is_empty()) {
            Some(kind) => {
                for (i, recipe) in kind.recipes().iter().enumerate() {
                    let at = ((i % 3) as f32, (i / 3) as f32);
                    let r = Rect::new(x + at.0 * 131.0, y + 64.0 + at.1 * 40.0, 124.0, 32.0);
                    self.pill(recipe.title(), Action::Convert(*recipe), false, r, v, hits);
                }
            }
            None if files.is_empty() => {}
            None => {
                let hint = t("Dosya seç, sonra neye dönüşeceğine tıkla.");
                self.text(hint, &self.fonts.small, Rect::new(x, y + 64.0, w, 24.0), look.muted, f);
            }
        }
        let Some(s) = v.convert else { return };
        let card = Rect::new(x, y + 194.0, w, 86.0);
        self.fill(card, 12.0, look.faint, f);
        let line = Rect::new(x + 14.0, card.y + 8.0, w - 28.0, 22.0);
        let low = Rect::new(x + 14.0, card.y + 46.0, 150.0, 28.0);
        let linked = convert::youtube(&s.file).is_some();
        let from = if linked { "YouTube".to_string() } else { phone::file_name(&s.file) };
        let what = format!("{from} → {}", s.recipe.title());
        use convert::State;
        match &s.state {
            State::Running(p) => {
                let doing = if linked { t("İndiriliyor") } else { t("Dönüştürülüyor") };
                self.text(&format!("{doing}: {what}"), &self.fonts.small, line, look.text, f);
                let rail = Rect::new(line.x, card.y + 36.0, line.w, 5.0);
                self.fill(rail, 2.5, look.rail, f);
                self.fill(Rect { w: (rail.w * *p as f32 / 100.0).max(6.0), ..rail }, 2.5, self.accent(v, 0.55), f);
                self.text(&percent(*p as f32), &self.fonts.small, Rect { y: low.y + 2.0, ..low }, look.muted, f);
                let r = Rect { x: line.x + line.w - 90.0, w: 90.0, ..low };
                self.pill(t("Durdur"), Action::ConvertStop, false, r, v, hits);
            }
            State::Done(path) => {
                let size = std::fs::metadata(path).map_or(0, |m| m.len());
                let text = format!("{}: {} ({})", t("Hazır"), phone::file_name(path), phone::size_text(size));
                self.text(&text, &self.fonts.small, line, self.accent(v, 0.55), f);
                self.pill(t("Klasörde göster"), Action::ConvertShow, false, low, v, hits);
            }
            State::NoLink => {
                let text = t("Panoda YouTube linki yok. Önce linki kopyala.");
                self.text(text, &self.fonts.small, line, look.text, f);
            }
            State::NoDownloader => {
                let text = t("Bunun için ücretsiz yt-dlp programı gerekiyor.");
                self.text(text, &self.fonts.small, line, look.text, f);
                self.pill(t("yt-dlp kur"), Action::DownloaderInstall, false, low, v, hits);
            }
            State::Missing => {
                let text = t("Bunun için ücretsiz FFmpeg programı gerekiyor.");
                self.text(text, &self.fonts.small, line, look.text, f);
                self.pill(t("FFmpeg'i kur"), Action::FfmpegInstall, true, low, v, hits);
            }
            State::Failed | State::Cancelled => {
                let bad = s.state == State::Failed;
                let text = if bad { t("Bu dosya dönüştürülemedi.") } else { t("Durduruldu.") };
                self.text(text, &self.fonts.small, line, if bad { DANGER } else { look.muted }, f);
                self.text(&what, &self.fonts.small, Rect { y: line.y + 24.0, ..line }, look.muted, f);
            }
        }
    }

    fn looks(&self, v: &View, hits: &mut Vec<Hit>) {
        let (x, y, f) = (30.0, v.shape.y + 14.0, v.fade);
        let look = self.look.get();
        if v.features_page {
            return self.features(v, hits);
        }
        self.pill(t("Özellikler"), Action::Features, false, Rect::new(x + 640.0, y - 4.0, 100.0, 24.0), v, hits);
        self.text(t("Tema"), &self.fonts.header, Rect::new(x, y, 200.0, 24.0), look.muted, f);
        for (i, skin) in Skin::ALL.into_iter().enumerate() {
            let r = Rect::new(x + i as f32 * 187.0, y + 30.0, 179.0, 130.0);
            let action = Action::Skin(skin);
            self.fill(r, 12.0, if v.hover == Some(action) { look.rail } else { look.faint }, f);
            // Küçük önizleme temanın kendi renkleriyle çizilir.
            let p = Look::of(skin, v.paper);
            let mini = Rect::new(r.x + 12.0, r.y + 12.0, r.w - 24.0, 76.0);
            let mut bg = p.bg;
            bg[3] = if skin == Skin::Glass { 0.45 } else { 1.0 };
            self.fill(mini, 10.0, bg, f);
            self.set(look.rail, f);
            unsafe { self.canvas().DrawRoundedRectangle(&rounded(mini, 10.0), &self.brush, 1.0, None) };
            self.fill(Rect::new(mini.x + 10.0, mini.y + 12.0, 26.0, 26.0), 6.0, p.rail, f);
            self.fill(Rect::new(mini.x + 44.0, mini.y + 16.0, 70.0, 6.0), 3.0, p.text, f);
            self.fill(Rect::new(mini.x + 44.0, mini.y + 28.0, 44.0, 5.0), 2.5, p.muted, f);
            let c = v.theme.color(0.55).map(|c| c * p.accent);
            self.fill(Rect::new(mini.x + 10.0, mini.y + 54.0, 90.0, 5.0), 2.5, [c[0], c[1], c[2], 1.0], f);
            let name = Rect::new(r.x, r.y + 96.0, r.w, 24.0);
            let on = skin == v.skin;
            self.text(skin.title(), &self.fonts.center, name, if on { self.accent(v, 0.55) } else { look.text }, f);
            if on {
                self.set(self.accent(v, 0.55), f);
                unsafe { self.canvas().DrawRoundedRectangle(&rounded(r, 12.0), &self.brush, 2.0, None) };
            }
            hits.push(Hit { area: r, track: r, action });
        }
        self.text(t("Vurgu rengi"), &self.fonts.header, Rect::new(x, y + 168.0, 200.0, 24.0), look.muted, f);
        self.palette(v, x + 120.0, y + 206.0, hits);
        self.text(t("Arka plan"), &self.fonts.header, Rect::new(x + 290.0, y + 168.0, 200.0, 24.0), look.muted, f);
        let mut at = x + 290.0;
        for e in Effect::ALL {
            let w = if e == Effect::Off { 56.0 } else { 100.0 };
            self.pill(e.title(), Action::Effect(e), e == v.effect, Rect::new(at, y + 193.0, w, 26.0), v, hits);
            at += w + 8.0;
        }
        let row = y + 236.0;
        self.text(t("Dil"), &self.fonts.header, Rect::new(x, row, 60.0, 26.0), look.muted, f);
        self.pill("Türkçe", Action::English(false), !english(), Rect::new(x + 84.0, row, 70.0, 26.0), v, hits);
        self.pill("English", Action::English(true), english(), Rect::new(x + 162.0, row, 70.0, 26.0), v, hits);
        self.switch(t("Windows açılınca başlat"), Action::Autostart, v.autostart, x + 290.0, row, 176.0, v, hits);
        if let Some(on) = v.blender_on {
            self.switch(t("Blender takibi"), Action::BlenderTrack, on, x + 540.0, row, 120.0, v, hits);
        }
        let row = row + 38.0;
        self.text(t("Bildirim sesi"), &self.fonts.header, Rect::new(x, row, 110.0, 26.0), look.muted, f);
        for (i, c) in Choice::ALL.into_iter().enumerate() {
            let r = Rect::new(x + 116.0 + i as f32 * 89.0, row, 83.0, 26.0);
            self.pill(c.title(), Action::Sound(c), c == v.sound.choice, r, v, hits);
        }
        let everywhere = t("Windows bildirimlerinde de kullan");
        self.switch(everywhere, Action::SoundEverywhere, v.sound.everywhere, x + 116.0, row + 32.0, 236.0, v, hits);
    }

    /// Hangi özellik açık; seçilenin ne yaptığı, nasıl kullanıldığı, ne istediği.
    fn features(&self, v: &View, hits: &mut Vec<Hit>) {
        let (x, y, f) = (30.0, v.shape.y + 14.0, v.fade);
        let look = self.look.get();
        let on = settings::features();
        self.text(t("Özellikler"), &self.fonts.header, Rect::new(x, y, 200.0, 24.0), look.muted, f);
        self.pill(t("Geri"), Action::Features, false, Rect::new(x + 670.0, y - 4.0, 70.0, 24.0), v, hits);
        for (i, feature) in Feature::ALL.into_iter().enumerate() {
            let row = Rect::new(x, y + 28.0 + i as f32 * 30.0, 250.0, 28.0);
            let pick = Action::FeaturePick(feature);
            if feature == v.feature_at || v.hover == Some(pick) {
                self.fill(row, 8.0, if feature == v.feature_at { look.rail } else { look.faint }, f);
            }
            let name = Rect::new(row.x + 10.0, row.y + 4.0, 170.0, 20.0);
            self.text(about(feature)[0], &self.fonts.body, name, if on.on(feature) { look.text } else { look.muted }, f);
            hits.push(Hit { area: Rect { w: 180.0, ..row }, track: row, action: pick });
            let label = if on.on(feature) { t("açık") } else { t("kapalı") };
            let r = Rect::new(row.x + 186.0, row.y + 2.0, 58.0, 24.0);
            self.pill(label, Action::Feature(feature), on.on(feature), r, v, hits);
        }
        let [name, what, how, needs] = about(v.feature_at);
        let (x, w) = (310.0, 460.0);
        self.text(name, &self.fonts.title, Rect::new(x, y + 28.0, w, 28.0), look.text, f);
        let mut top = y + 60.0;
        for (head, body, h) in [(t("Ne işe yarar"), what, 36.0), (t("Nasıl kullanılır"), how, 90.0), (t("Ne gerekir"), needs, 36.0)] {
            self.text(head, &self.fonts.header, Rect::new(x, top, w, 18.0), self.accent(v, 0.55), f);
            self.text(body, &self.fonts.note, Rect::new(x, top + 20.0, w, h), look.text, f);
            top += h + 30.0;
        }
        if v.restart {
            let line = Rect::new(30.0, y + 308.0, 270.0, 36.0);
            self.text(t("Panel kapanınca bar kendini yeniden açacak."), &self.fonts.note, line, look.muted, f);
        }
    }

    fn transport(&self, v: &View, t: &Track, x: f32, y: f32, hits: &mut Vec<Hit>) {
        self.button(PREV, Action::Prev, x, y, v, self.look.get().text, hits);
        self.button(if t.playing { PAUSE } else { PLAY }, Action::Toggle, x + 32.0, y, v, self.look.get().text, hits);
        self.button(NEXT, Action::Next, x + 64.0, y, v, self.look.get().text, hits);
    }

    /// Şarkının kapağı; yoksa nota simgesi.
    fn cover(&self, v: &View, t: &Track, r: Rect, radius: f32) {
        if let Some(c) = &t.cover {
            let mut cache = self.cover.borrow_mut();
            if cache.as_ref().is_none_or(|(old, _)| !Arc::ptr_eq(old, c)) {
                *cache = self.bitmap(&c.pixels, cover::SIDE, cover::SIDE).ok().map(|b| (c.clone(), b));
            }
            if let Some((_, b)) = cache.as_ref()
                && self.picture(b, cover::SIDE as f32, r, radius, v.fade).is_ok()
            {
                return;
            }
        }
        self.fill(r, radius, self.look.get().faint, v.fade);
        self.text(NOTE, &self.fonts.icon, r, self.accent(v, 0.55), v.fade);
    }

    /// Discord kullanıcı profil resmi; yoksa renkli daire içinde baş harf.
    fn avatar(&self, id: &str, name: &str, r: Rect, speaking: bool, v: &View) {
        let f = v.fade;
        let radius = r.w / 2.0;
        if speaking {
            let ring = Rect::new(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0);
            self.fill(ring, radius + 2.0, TALK, f);
        }
        if let Some(c) = v.discord_avatars.get(id) {
            let mut cache = self.avatars.borrow_mut();
            if cache.len() > 200 {
                cache.clear();
            }
            let need = cache.get(id).is_none_or(|(old, _)| !Arc::ptr_eq(old, c));
            if need && let Ok(b) = self.bitmap(&c.pixels, cover::AVATAR_SIDE, cover::AVATAR_SIDE) {
                cache.insert(id.to_string(), (c.clone(), b));
            }
            if let Some((_, b)) = cache.get(id) {
                // Saydam PNG avatarlarda arkadaki yeşil konuşma halkası sızmasın.
                let mut bg = self.look.get().bg;
                bg[3] = 1.0;
                self.fill(r, radius, bg, f);
                if self.picture(b, cover::AVATAR_SIDE as f32, r, radius, f).is_ok() {
                    return;
                }
            }
        }
        self.fill(r, radius, face_color(id), f);
        let first: String = name.chars().next().into_iter().flat_map(char::to_uppercase).collect();
        self.text(&first, &self.fonts.center, r, [1.0; 4], f);
    }

    /// 16 piksellik uygulama simgesi. Dosyadan bir kez okunur.
    fn icon(&self, path: &str, x: f32, y: f32, alpha: f32) {
        const SIDE: i32 = 32;
        let mut cache = self.icons.borrow_mut();
        // Uzun aramalardan sonra bellekte yüzlerce simge kalmasın.
        if cache.len() > 300 {
            cache.clear();
        }
        let icon = cache
            .entry(path.to_string())
            .or_insert_with(|| {
                // Mağaza uygulamalarının dosya simgesi yoktur, simgeyi Başlat menüsü verir.
                let store = path.starts_with("shell:");
                let px = if store { shelf::picture(path, SIDE) } else { file_icon(path, SIDE) };
                px.and_then(|px| self.bitmap(&px, SIDE as u32, SIDE as u32).ok())
            });
        let r = Rect::new(x, y, 16.0, 16.0);
        match icon {
            Some(b) => drop(self.picture(b, SIDE as f32, r, 0.0, alpha)),
            None => {
                let glyph = if path.contains('\\') { PAGE } else { SPEAKER };
                self.text(glyph, &self.fonts.icon_small, r, self.look.get().muted, alpha);
            }
        }
    }

    /// Raftaki dosyanın küçük resmi.
    fn thumb(&self, path: &str, r: Rect, alpha: f32) {
        const SIDE: i32 = 96;
        let mut cache = self.icons.borrow_mut();
        let b = cache.entry(format!("raf:{path}")).or_insert_with(|| {
            shelf::picture(path, SIDE).and_then(|px| self.bitmap(&px, SIDE as u32, SIDE as u32).ok())
        });
        if let Some(b) = b {
            let _ = self.picture(b, SIDE as f32, r, 4.0, alpha);
        }
    }

    fn bitmap(&self, pixels: &[u8], w: u32, h: u32) -> Result<ID2D1Bitmap> {
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        let size = D2D_SIZE_U { width: w, height: h };
        unsafe { self.canvas().CreateBitmap(size, Some(pixels.as_ptr().cast()), w * 4, &props) }
    }

    fn picture(&self, b: &ID2D1Bitmap, side: f32, r: Rect, radius: f32, alpha: f32) -> Result<()> {
        unsafe {
            let brush = self.canvas().CreateBitmapBrush(b, None, None)?;
            let k = r.w / side;
            brush.SetTransform(&Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: r.x, m32: r.y });
            brush.SetOpacity(alpha);
            self.canvas().FillRoundedRectangle(&rounded(r, radius), &brush);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn button(&self, icon: &str, action: Action, x: f32, y: f32, v: &View, c: [f32; 4], hits: &mut Vec<Hit>) {
        let area = Rect::new(x, y, 32.0, 32.0);
        if v.hover == Some(action) {
            self.fill(area, 16.0, self.look.get().rail, v.fade);
        }
        self.text(icon, &self.fonts.icon, area, c, v.fade);
        hits.push(Hit { area, track: area, action });
    }

    fn slider(&self, r: Rect, value: f32, hover: bool, v: &View) {
        let value = value.clamp(0.0, 1.0);
        self.fill(r, 2.0, self.look.get().rail, v.fade);
        self.fill(Rect::new(r.x, r.y, r.w * value, r.h), 2.0, self.accent(v, 0.55), v.fade);
        self.knob(r, value, hover, v.fade);
    }

    fn knob(&self, r: Rect, value: f32, hover: bool, alpha: f32) {
        let k = if hover { 7.0 } else { 5.0 };
        let (cx, cy) = (r.x + r.w * value, r.y + r.h / 2.0);
        self.fill(Rect::new(cx - k, cy - k, k * 2.0, k * 2.0), k, self.look.get().text, alpha);
    }

    /// Şarkı çubuğu: çalınan kısım dalga, kalan kısım düz çizgi.
    fn wave(&self, r: Rect, value: f32, enabled: bool, v: &View) {
        const STEP: f32 = 2.5;
        let len = r.w * value.clamp(0.0, 1.0);
        let mid = r.y + r.h / 2.0;
        self.fill(Rect::new(r.x + len, r.y, r.w - len, r.h), 2.0, self.look.get().rail, v.fade);
        let amp = 6.5 * v.energy;
        let at = |x: f32| Vector2 { x: r.x + x, y: mid + wave_y(x, len, v.phase, amp) };
        let mut x = 0.0;
        while x < len {
            let next = (x + STEP).min(len);
            self.set(self.accent(v, x / r.w * 1.5 - v.phase * 0.03), v.fade);
            unsafe { self.canvas().DrawLine(at(x), at(next), &self.brush, 3.0, &self.round) };
            x = next;
        }
        if enabled {
            self.knob(r, value.clamp(0.0, 1.0), v.hover == Some(Action::Seek), v.fade);
        }
    }

    /// Şeritteki küçük ses çubukları.
    fn bars(&self, v: &View, x: f32, mid: f32) {
        for i in 0..4 {
            let i = i as f32;
            let swing = 0.5 + 0.5 * (v.phase * (0.9 + i * 0.23) + i * 1.7).sin();
            let h = 3.0 + 13.0 * v.energy * swing;
            let bar = Rect::new(x + i * 5.0, mid - h / 2.0, 3.0, h);
            self.fill(bar, 1.5, self.accent(v, i * 0.18 - v.phase * 0.03), v.fade);
        }
    }

    /// Renk noktaları; `right` sağ kenar, `mid` orta çizgi.
    fn palette(&self, v: &View, right: f32, mid: f32, hits: &mut Vec<Hit>) {
        const CELL: f32 = 20.0;
        let left = right - CELL * Theme::ALL.len() as f32 + 5.0;
        for (i, theme) in Theme::ALL.into_iter().enumerate() {
            let area = Rect::new(left + i as f32 * CELL, mid - CELL / 2.0, CELL, CELL);
            let action = Action::Color(theme);
            let (cx, on) = (area.x + CELL / 2.0, v.hover == Some(action));
            if theme == v.theme {
                self.set(self.look.get().text, v.fade);
                let ring = Rect::new(cx - 7.5, mid - 7.5, 15.0, 15.0);
                unsafe { self.canvas().DrawRoundedRectangle(&rounded(ring, 7.5), &self.brush, 1.5, None) };
            }
            let k = if on { 6.0 } else { 4.5 };
            if theme == Theme::Rainbow {
                // Dilimler: gökkuşağı olduğu bir bakışta anlaşılsın.
                let n = 9;
                for s in 0..n {
                    let t = (s as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                    let half = (1.0 - t * t).sqrt() * k;
                    self.set(theme.color(s as f32 / n as f32), v.fade);
                    let px = cx + t * k;
                    let (a, b) = (Vector2 { x: px, y: mid - half }, Vector2 { x: px, y: mid + half });
                    unsafe { self.canvas().DrawLine(a, b, &self.brush, 2.0 * k / n as f32 + 0.3, None) };
                }
            } else {
                self.fill(Rect::new(cx - k, mid - k, k * 2.0, k * 2.0), k, theme.color(0.0), v.fade);
            }
            hits.push(Hit { area, track: area, action });
        }
    }

    fn set(&self, c: [f32; 4], alpha: f32) {
        unsafe { self.brush.SetColor(&color(c, alpha)) }
    }

    fn fill(&self, r: Rect, radius: f32, c: [f32; 4], alpha: f32) {
        self.set(c, alpha);
        unsafe { self.canvas().FillRoundedRectangle(&rounded(r, radius), &self.brush) }
    }

    fn width(&self, s: &str, font: &IDWriteTextFormat) -> f32 {
        let wide: Vec<u16> = s.encode_utf16().collect();
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe {
            let _ = self.write.CreateTextLayout(&wide, font, 1e5, 1e5).and_then(|l| l.GetMetrics(&mut m));
        }
        m.widthIncludingTrailingWhitespace
    }

    /// Sığan en büyük yazıyla yazar; uzun adlar küçülüp satırlara bölünür.
    fn fitted(&self, s: &str, fonts: &[IDWriteTextFormat], r: Rect, c: [f32; 4], alpha: f32) {
        let wide: Vec<u16> = s.encode_utf16().collect();
        let fits = |f: &&IDWriteTextFormat| unsafe {
            let one_line = f.GetWordWrapping() == DWRITE_WORD_WRAPPING_NO_WRAP;
            let mut m = DWRITE_TEXT_METRICS::default();
            self.write
                .CreateTextLayout(&wide, *f, if one_line { 1e5 } else { r.w }, 1e5)
                .and_then(|l| l.GetMetrics(&mut m))
                .is_ok_and(|_| m.width <= r.w && m.height <= r.h)
        };
        if let Some(f) = fonts.iter().find(fits).or(fonts.last()) {
            self.text(s, f, r, c, alpha);
        }
    }

    fn text(&self, s: &str, font: &IDWriteTextFormat, r: Rect, c: [f32; 4], alpha: f32) {
        let wide: Vec<u16> = s.encode_utf16().collect();
        self.set(c, alpha);
        unsafe {
            self.canvas().DrawText(
                &wide,
                font,
                &d2d(r),
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            )
        }
    }
}

/// Komşu noktaların ortalaması. Sonuç mat olur.
fn blur(px: &[u8], w: usize, h: usize) -> Vec<u8> {
    const R: isize = 2;
    let mut out = vec![255u8; px.len()];
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0u32; 3];
            for dy in -R..=R {
                for dx in -R..=R {
                    let sx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
                    let sy = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                    (0..3).for_each(|c| sum[c] += px[(sy * w + sx) * 4 + c] as u32);
                }
            }
            (0..3).for_each(|c| out[(y * w + x) * 4 + c] = (sum[c] / 25) as u8);
        }
    }
    out
}

enum ChannelRow<'a> {
    Guild(&'a str),
    Room(usize, &'a discord::Room),
}

fn channel_rows(d: &discord::Status) -> Vec<ChannelRow<'_>> {
    let mut out = Vec::new();
    let mut last_gid = "";
    for (i, rm) in d.rooms.iter().enumerate() {
        if rm.guild_id != last_gid {
            let name = d.guilds.iter().find(|g| g.id == rm.guild_id).map_or("", |g| g.name.as_str());
            if !name.is_empty() {
                out.push(ChannelRow::Guild(name));
            }
            last_gid = &rm.guild_id;
        }
        out.push(ChannelRow::Room(i, rm));
    }
    out
}

/// Soldaki sütunda ses kanalları listesi mi görünüyor?
pub fn showing_discord_channels(d: &discord::Status, servers: &[String], open: bool) -> bool {
    d.phase == discord::Phase::On && !d.no_voice && (open || (d.voice.is_none() && !servers.is_empty()))
}

pub fn discord_channel_len(d: &discord::Status, _servers: &[String]) -> usize {
    channel_rows(d).len()
}

/// 2613051 -> "2.613.051"
/// Kanalın adı; özel aramanın adı yoktur.
fn room(voice: &discord::Voice) -> String {
    if voice.name.is_empty() { t("Özel arama").into() } else { voice.name.clone() }
}

/// Kişinin dairesi hep aynı renkte olur.
fn face_color(id: &str) -> [f32; 4] {
    const COLORS: [[f32; 3]; 6] =
        [[0.35, 0.40, 0.95], [0.80, 0.35, 0.55], [0.85, 0.50, 0.20], [0.20, 0.55, 0.65], [0.55, 0.35, 0.80], [0.35, 0.55, 0.30]];
    let c = COLORS[id.bytes().map(usize::from).sum::<usize>() % COLORS.len()];
    [c[0], c[1], c[2], 1.0]
}

fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(if english() { ',' } else { '.' });
        }
        out.push(c);
    }
    out
}

fn heading(t: &Track) -> String {
    match (t.title.is_empty(), t.artist.is_empty()) {
        (true, _) => t.source.clone(),
        (_, true) => t.title.clone(),
        _ => format!("{} · {}", t.title, t.artist),
    }
}

/// İnce çizgiyi tutmak kolay olsun diye tıklama alanı daha yüksektir.
fn device(kind: BatteryKind) -> &'static str {
    match kind {
        BatteryKind::Mouse => "\u{E962}",
        BatteryKind::Headphones => "\u{E7F6}",
        BatteryKind::Keyboard => "\u{E92E}",
        BatteryKind::Gamepad => "\u{E7FC}",
        BatteryKind::Laptop => "\u{E7F8}",
        BatteryKind::Other => "\u{E702}",
    }
}

fn area(v: &View) -> Rect {
    Rect::new(v.shape.left(), v.shape.y, v.shape.w, v.shape.h)
}

/// Nokta yuvarlak köşeli alanın içinde mi, kenardan biraz pay bırakarak.
fn inside(p: (f32, f32), r: Rect, radius: f32) -> bool {
    let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    let dx = ((p.0 - cx).abs() - (r.w / 2.0 - radius)).max(0.0);
    let dy = ((p.1 - cy).abs() - (r.h / 2.0 - radius)).max(0.0);
    dx.hypot(dy) < radius - 3.0
}

fn slider_hit(rail: Rect, action: Action) -> Hit {
    Hit { area: Rect::new(rail.x - 8.0, rail.y - 10.0, rail.w + 16.0, rail.h + 20.0), track: rail, action }
}

fn rounded(r: Rect, radius: f32) -> D2D1_ROUNDED_RECT {
    let radius = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    D2D1_ROUNDED_RECT { rect: d2d(r), radiusX: radius, radiusY: radius }
}

/// Dosyanın simgesi, ön çarpımlı BGRA.
pub(crate) fn file_icon(path: &str, side: i32) -> Option<Vec<u8>> {
    crate::recorder::step("simge");
    unsafe {
        let mut info = SHFILEINFOW::default();
        let size = size_of::<SHFILEINFOW>() as u32;
        let flags = SHGFI_ICON | SHGFI_LARGEICON;
        let found = SHGetFileInfoW(&HSTRING::from(path), FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut info), size, flags);
        if found == 0 || info.hIcon.is_invalid() {
            return None;
        }
        let header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: side,
                biHeight: -side,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &header, DIB_RGB_COLORS, &mut bits, None, 0);
        let pixels = bitmap.ok().and_then(|bitmap| {
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, bitmap.into());
            let drawn = DrawIconEx(dc, 0, 0, info.hIcon, side, side, 0, None, DI_NORMAL).is_ok();
            let _ = GdiFlush();
            let mut px = std::slice::from_raw_parts(bits.cast::<u8>(), (side * side * 4) as usize).to_vec();
            SelectObject(dc, old);
            let _ = DeleteDC(dc);
            let _ = DeleteObject(bitmap.into());
            // Eski tür simgelerde saydamlık bilgisi yoktur.
            if px.chunks(4).all(|p| p[3] == 0) {
                px.chunks_mut(4).filter(|p| p[..3] != [0; 3]).for_each(|p| p[3] = 255);
            }
            drawn.then_some(px)
        });
        let _ = DestroyIcon(info.hIcon);
        pixels
    }
}

fn fonts(factory: &IDWriteFactory) -> Result<Fonts> {
    unsafe {
        let make = |family: PCWSTR, weight, size, align| -> Result<IDWriteTextFormat> {
            let f = factory.CreateTextFormat(
                family,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("tr-TR"),
            )?;
            f.SetTextAlignment(align)?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let dots = factory.CreateEllipsisTrimmingSign(&f)?;
            let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
            f.SetTrimming(&trim, &dots)?;
            Ok(f)
        };
        // Windows 10'da yeni yazı tipleri yoktur, eskileri aynı simgeleri taşır.
        let mut all = None;
        factory.GetSystemFontCollection(&mut all, false)?;
        let has = |name: PCWSTR| {
            let (mut at, mut found) = (0, Default::default());
            all.as_ref().is_some_and(|a| a.FindFamilyName(name, &mut at, &mut found).is_ok() && found.as_bool())
        };
        let pick = |new: PCWSTR, old: PCWSTR| if has(new) { new } else { old };
        let ui = pick(w!("Segoe UI Variable Text"), w!("Segoe UI"));
        let glyphs = pick(w!("Segoe Fluent Icons"), w!("Segoe MDL2 Assets"));
        let (left, right, center) =
            (DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_ALIGNMENT_CENTER);
        let (normal, semi) = (DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD);
        let wrapped = |weight, size| -> Result<IDWriteTextFormat> {
            let f = make(ui, weight, size, left)?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            Ok(f)
        };
        Ok(Fonts {
            small: make(ui, normal, 12.0, left)?,
            note: wrapped(normal, 12.0)?,
            small_right: make(ui, normal, 12.0, right)?,
            body: make(ui, normal, 13.0, left)?,
            title: make(ui, DWRITE_FONT_WEIGHT_SEMI_BOLD, 18.0, left)?,
            icon: make(glyphs, normal, 14.0, center)?,
            icon_small: make(glyphs, normal, 11.0, center)?,
            header: make(ui, semi, 12.0, left)?,
            center: make(ui, normal, 12.0, center)?,
            huge: make(ui, semi, 38.0, center)?,
            tiny: make(ui, normal, 11.0, left)?,
            total: make(ui, semi, 28.0, center)?,
            now: make(ui, semi, 16.0, center)?,
            fit: vec![make(ui, semi, 18.0, left)?, wrapped(semi, 15.0)?, wrapped(semi, 12.0)?],
            fit_strip: vec![make(ui, normal, 13.0, left)?, wrapped(normal, 11.0)?, make(ui, normal, 12.0, center)?],
        })
    }
}

/// Ad, ne işe yaradığı, nasıl kullanıldığı, ne gerektiği.
fn about(f: Feature) -> [&'static str; 4] {
    match f {
        Feature::Search => [
            t("Arama"),
            t("Program, dosya, klasör ve Windows ayarını yazarak bulur."),
            t("Alt + Boşluk'a bas veya büyüteç simgesine tıkla, yazmaya başla, Enter ile aç."),
            t("Bir şey gerekmez."),
        ],
        Feature::Clips => [
            t("Pano geçmişi"),
            t("Kopyaladığın yazı ve görüntüleri saklar."),
            t("Pano simgesine tıkla, istediğin satıra bas: kullandığın pencereye yapışır."),
            t("Bir şey gerekmez. Kayıt yalnızca bu bilgisayarda durur."),
        ],
        Feature::Tools => [
            t("Araçlar"),
            t("Zamanlayıcı, yapılacaklar, ekran görüntüsü, ekrandan yazı okuma, renk seçme."),
            t("Anahtar simgesine tıkla. Kapatsan da kurulu zamanlayıcı ve hatırlatmalar çalışır."),
            t("Yazı okumak için Windows'un dil paketi."),
        ],
        Feature::Focus => [
            t("Odak modu"),
            t("Ders süresince seçtiğin program ve siteleri kapatır, sonunda rapor verir."),
            t("Bayrak simgesine tıkla, görevi yaz, süreyi seç, başlat. Yasakları Kurallar'dan düzenle."),
            t("Site engeli için tarayıcı eklentisi. Notion isteğe bağlı."),
        ],
        Feature::Usage => [
            t("Ekran süresi"),
            t("Hangi programda ne kadar kaldığını sayar."),
            t("Saat simgesine tıkla; Bugün veya 7 gün seç. Kapatınca sayım durur."),
            t("Bir şey gerekmez. Kayıt yalnızca bu bilgisayarda durur."),
        ],
        Feature::Shelf => [
            t("Dosya rafı ve telefon"),
            t("Dosyaları elinin altında tutar, telefonla alıp verir, dönüştürür."),
            t("Dosyayı barın üstüne sürükle. Telefona: Telefona gönder, sonra telefonun kamerasıyla QR kodu okut. Açılan sayfada İndir'e bas; bilgisayara dosya yollamak için Bilgisayara dosya gönder'e bas."),
            t("Telefon ve bilgisayar aynı Wi-Fi'da olmalı. Dönüştürmek için FFmpeg."),
        ],
        Feature::Discord => [
            t("Discord"),
            t("Ses kanalındakiler, mikrofon, kulaklık ve gelen mesajlar barda görünür."),
            t("Konuşma simgesine tıkla, sayfadaki dört adımı bir kez yap, Bağla'ya bas."),
            t("Discord masaüstü uygulaması ve kendi Discord uygulamanın kimliği."),
        ],
        Feature::Apps => [
            t("Kısayollar"),
            t("Sık kullandığın programlar ve siteler tek tıkla açılır; açık olan öne gelir."),
            t("Aramada programın yanındaki raptiyeye tıkla."),
            t("Bir şey gerekmez."),
        ],
        Feature::Mail => [
            t("Mail kodları"),
            t("Maile gelen doğrulama kodunu barda gösterir, tek tıkla kopyalar."),
            t("Pano sayfasında Mail'e tıkla, adresini ve uygulama şifreni yaz."),
            t("IMAP açık bir mail hesabı ve uygulama şifresi."),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::{Desktop, Mix, Win};

    fn sample() -> Snapshot {
        let brave = r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe";
        let edge = r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe";
        let explorer = r"C:\Windows\explorer.exe";
        let notepad = r"C:\Windows\notepad.exe";
        // Tanıtım resimlerinde gerçek simge istenirse yeri dışarıdan verilir.
        let blender = std::env::var("PERCH_BLENDER").unwrap_or_else(|_| explorer.into());
        let blender = blender.as_str();
        let app = |name: &str, path: &str, mb: u64, cpu, windowed, closed| AppRow {
            key: key_of(name),
            name: name.into(),
            path: path.into(),
            mem: mb << 20,
            cpu: Some(cpu),
            windowed,
            closed,
        };
        let win = |n, title: &str, path: &str| Win { hwnd: n, title: title.into(), path: path.into() };
        let mix = |name: &str, path: &str, value, muted| {
            Mix { key: key_of(name), name: name.into(), path: path.into(), value, muted, shown: true }
        };
        Snapshot {
            desktops: vec![
                Desktop {
                    name: format!("{} 1", t("Masaüstü")),
                    current: true,
                    windows: vec![win(1, if english() { "Night Drive - Brave" } else { "Gece Yolu - Brave" }, brave), win(2, "Inbox - Edge", edge)],
                    ..Default::default()
                },
                Desktop { name: "Blender".into(), windows: vec![win(3, if english() { "scene.blend" } else { "sahne.blend" }, blender)], ..Default::default() },
                Desktop { name: format!("{} 3", t("Masaüstü")), windows: vec![], ..Default::default() },
            ],
            apps: vec![
                app("Edge", edge, 3460, 2.0, true, false),
                app("Blender", blender, 2155, 67.0, true, false),
                app("Brave", brave, 2095, 4.0, true, false),
                app("Explorer", explorer, 613, 1.0, false, false),
                app("Notepad", notepad, 0, 0.0, false, true),
            ],
            mixer: vec![
                mix("Brave", brave, 0.8, false),
                mix("Edge", edge, 0.5, true),
                mix(t("Sistem sesleri"), "Sistem sesleri", 1.0, false),
            ],
        }
    }

    /// Bütün halleri ekran açmadan çizer ve bakılabilsin diye target/goruntu içine yazar.
    #[test]
    fn renders_every_mode() {
        // Tanıtım resimleri için: PERCH_DIL=en cargo test renders
        lang::set_english(std::env::var("PERCH_DIL").is_ok_and(|l| l == "en"));
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, Default::default());
        }
        let side = cover::SIDE as usize;
        let pixels = (0..side * side).flat_map(|i| [(i / side * 2) as u8, 70, (i % side * 2) as u8, 255]).collect();
        let track = Track {
            title: if english() { "Night Drive" } else { "Gece Yolu" }.into(),
            artist: if english() { "Sample Artist" } else { "Örnek Sanatçı" }.into(),
            source: "Brave".into(),
            dur: 225.0,
            playing: true,
            can_seek: true,
            cover: Some(Arc::new(Cover { pixels })),
            ..Default::default()
        };
        // YouTube başlıklarının üst sınırı 100 karakter.
        let title = "Çok uzun bir şarkı adı ğüşiöç İstanbul'da bir gece daha (Resmi Video) [4K] ft. Konuk Sanatçı, Canlı!";
        let long = Track { title: title.into(), cover: None, ..track.clone() };
        let (full, empty) = (sample(), Snapshot::default());
        let mut crowded = sample();
        for i in 0..14 {
            let w = Win { hwnd: 100 + i, title: format!("Pencere {i}"), path: String::new() };
            crowded.desktops[1].windows.push(w);
        }
        std::fs::create_dir_all("target/goruntu").unwrap();
        let (blue, calm, loud) = (Theme::Blue, 0.0, 0.8);
        let cases = [
            ("1-cizgi", Mode::Line, Some(&track), &full, blue, calm, None),
            ("2-serit", Mode::Strip, Some(&track), &full, Theme::Green, loud, None),
            ("3-panel", Mode::Panel, Some(&track), &full, blue, loud, None),
            ("4-uzun", Mode::Panel, Some(&long), &full, Theme::Rainbow, loud, Some("Explorer")),
            ("5-serit-uzun", Mode::Strip, Some(&long), &full, Theme::Pink, loud, None),
            ("6-bos", Mode::Panel, None, &empty, Theme::Orange, calm, None),
            ("7-kalabalik", Mode::Panel, Some(&track), &crowded, Theme::Purple, loud, Some("Brave")),
            ("8-ara", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("9-sure", Mode::Panel, Some(&track), &full, Theme::Blue, loud, None),
            ("10-raf", Mode::Panel, Some(&track), &full, Theme::Green, loud, None),
            ("11-raf-bos", Mode::Panel, Some(&track), &full, Theme::Pink, loud, None),
            ("12-tema", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("13-acik", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("14-duvar", Mode::Panel, Some(&track), &full, Theme::Orange, loud, None),
            ("15-tasima", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("17-render", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("45-ajan", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("46-serit-ajan", Mode::Strip, Some(&track), &full, Theme::Purple, loud, None),
            ("18-serit-render", Mode::Strip, Some(&track), &full, Theme::Orange, loud, None),
            ("19-haber", Mode::Strip, Some(&track), &full, Theme::Green, calm, None),
            ("22-cizgi-sure", Mode::Line, Some(&track), &full, Theme::Green, calm, None),
            ("23-odak-plan", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("24-odak", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("29-rapor", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("31-takvim", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("32-sonuc", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("33-notion", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("34-notion-bagli", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("36-ada", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("37-ada-gece", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("38-ada-firtina", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("39-ada-ilk", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("42-mail", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("43-mail-bagli", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("44-kod", Mode::Strip, Some(&track), &full, Theme::Purple, loud, None),
            ("47-discord", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("48-discord-izin", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("49-discord-ses", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("50-discord-bos", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("54-discord-kanallar", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("55-discord-sunucular", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("57-claude", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("58-kart", Mode::Card, Some(&track), &full, Theme::Purple, loud, None),
            ("56-kisayollar", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("51-ozellikler", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("51-serit-ses", Mode::Strip, Some(&track), &full, Theme::Purple, loud, None),
            ("52-serit-ses-muziksiz", Mode::Strip, None, &full, Theme::Purple, calm, None),
            ("53-mesaj", Mode::Strip, Some(&track), &full, Theme::Purple, loud, None),
            ("40-telefon", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("41-donustur", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("35-atla", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("30-birakma", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("27-kurallar", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("28-soru", Mode::Strip, Some(&track), &full, Theme::Purple, calm, None),
            ("25-cizgi-odak", Mode::Line, Some(&track), &full, Theme::Purple, calm, None),
            ("26-serit-odak", Mode::Strip, Some(&track), &full, Theme::Purple, loud, None),
            ("20-pano", Mode::Panel, Some(&track), &full, Theme::Purple, loud, None),
            ("21-araclar", Mode::Panel, Some(&track), &full, Theme::Green, loud, None),
            ("16-cam", Mode::Panel, Some(&track), &full, Theme::Blue, loud, None),
        ];
        let bat = |name: &str, kind, percent, charging| Battery { name: name.into(), kind, percent, charging };
        let full_batteries = [
            bat(if english() { "Mouse" } else { "Fare" }, BatteryKind::Mouse, 93, true),
            bat(if english() { "Headphones" } else { "Kulaklık" }, BatteryKind::Headphones, 100, false),
        ];
        let low = [bat(if english() { "Mouse" } else { "Fare" }, BatteryKind::Mouse, 12, false), full_batteries[1].clone()];
        let player = |id: &str, playing| Player { id: id.into(), name: app_name(id), playing };
        let players = [player("Brave", true), player("Spotify.exe", false)];
        let item = |kind, name: &str, target: &str| Item { kind, name: name.into(), target: target.into() };
        let (file, folder) = if english() { ("scene.blend", "Projects") } else { ("sahne.blend", "Projeler") };
        let blender_exe = std::env::var("PERCH_BLENDER").unwrap_or_else(|_| r"C:\Windows\explorer.exe".into());
        let items = [
            item(Kind::Window(5), file, blender_exe.as_str()),
            item(Kind::File, file, &format!(r"D:\{folder}\{file}")),
            item(Kind::Folder, folder, &format!(r"D:\{folder}")),
            item(Kind::Setting, t("Ses"), "ms-settings:sound"),
        ];
        let levels = std::array::from_fn(|i| 0.85 - 0.6 * ((i as f32 * 0.5).sin() * 0.5 + 0.5) - i as f32 * 0.006);
        let job = Job {
            state: crate::blender::State::Running,
            file: "sahne.blend".into(),
            animated: true,
            frame: 105,
            first: 1,
            last: 250,
            step: 1,
            part: 0.4,
            started: 1000.0,
        };
        let agent = Work { path: r"C:\Windows\explorer.exe".into(), project: "gemi".into(), step: "build.py".into(), started: 1628.0, ended: None };
        let results = Results { total: 1510, files: Some(2_613_051), millis: 31.0, ready: true, ..Default::default() };
        let mut history = crate::clip::Clips::default();
        let px: Vec<u8> = (0..64 * 36).flat_map(|i| [(i % 64) as u8 * 3, 90, (i / 64) as u8 * 6, 255]).collect();
        history.push(Data::Files(vec![r"C:\\Windows\\notepad.exe".into(), "b".into()]));
        history.push(crate::clip::from_pixels(&px, 64, 36).unwrap());
        for s in ["#D85A30", "https://github.com/AceRy07/Perch", "cargo build --release"] {
            history.push(Data::Text(s.into()));
        }
        history.items[1].pinned = true;
        let clips = history.shown();
        let (off, running) = (Timer::default(), Timer::sample(1500.0, 1700.0 + 1093.0));
        let todos = crate::plan::Todos(Todo::samples(english()));
        let lessons: [&str; 6] = if english() {
            ["Math video 40 https://a.b", "Break 10", "Math problems 40", "Break 10", "Reading 45", "Write down mistakes 15"]
        } else {
            ["Matematik videosu 40 https://a.b", "Mola 10", "Matematik soru 40", "Mola 10", "Paragraf 45", "Yanlışları yaz 15"]
        };
        let (no_plan, planned) = (Focus::default(), Focus::sample(&lessons, None));
        let studying = Focus::sample(&lessons, Some((2, 1700.0, 1634.0)));
        let mut rules = Rules { name: if english() { "Study" } else { "Ders" }.into(), ..Default::default() };
        for (exe, verdict) in [("brave.exe", Verdict::Allow), ("explorer.exe", Verdict::Allow), ("notepad.exe", Verdict::Block)] {
            let path = [r"C:\\Windows\\", exe].concat();
            rules.list.push(crate::rules::Rule { exe: exe.into(), path, verdict, force: false });
        }
        let unlisted = [r"C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe".to_string()];
        let line = |title: &str, worked: u32, planned: u32, quit: u32| crate::report::Line {
            title: title.into(),
            worked: worked * 60,
            planned: planned * 60,
            done: 1 - quit,
            quit,
            skipped: 0,
            id: "x".into(),
            marks: (quit == 1).then_some([28, 6, 2]),
        };
        let marks_form = ["28", "6", "", ""].map(String::from);
        let notion_form = ["ntn_ornek_anahtar_000000000", "https://www.notion.so/Odak-Kayitlari-1234", "", ""].map(String::from);
        let unlinked = Status { fail: Some(Fail::Access), ..Default::default() };
        let linked = Status { connected: true, waiting: 2, fail: Some(Fail::Offline), ..Default::default() };
        let studied = |hours: &[(&str, u32)], outcome| -> Vec<crate::focus::Record> {
            let record = |(title, minutes): &(&str, u32)| crate::focus::Record {
                day: 1,
                start: 0.0,
                end: 0.0,
                worked: minutes * 60,
                minutes: *minutes,
                rest: false,
                outcome,
                title: title.to_string(),
            };
            hours.iter().map(record).collect()
        };
        use crate::focus::Outcome;
        let mixed = |n: usize| {
            [("Matematik", 40), ("Türkçe", 40), ("Matematik", 25), ("Fizik", 20), ("Türkçe", 20)].repeat(n)
        };
        let islands = [
            Island::new(&studied(&mixed(3), Outcome::Done), Some(("Matematik", 700))),
            Island::new(&studied(&mixed(18), Outcome::Done), None),
            Island::new(&studied(&mixed(2), Outcome::Quit), None),
            Island::new(&studied(&[("Matematik", 8)], Outcome::Done), None),
        ];
        let mailed = mail::Status { address: "ornek@gmail.com".into(), ..Default::default() };
        let unmailed = mail::Status { fail: Some(mail::Fail::Password), ..Default::default() };
        let english = english();
        let pick = |tr: &str, en: &str| if english { en } else { tr }.to_string();
        let someone = |id: &str, name: String, mute, deaf, speaking| discord::Person { id: id.into(), name, mute, deaf, speaking, volume: 100 };
        let mut people = vec![
            someone("1", pick("Örnek Ali", "Sample Alex"), false, false, true),
            someone("2", pick("Örnek Ece", "Sample Erin"), true, false, false),
            someone("3", pick("Örnek Can", "Sample Chris"), true, true, false),
        ];
        people.extend((4..10).map(|i| someone(&i.to_string(), format!("{} {i}", pick("Kişi", "Person")), false, false, false)));
        let guilds = vec![
            discord::Guild { id: "8".into(), name: pick("Örnek Sunucu", "Sample Server") },
            discord::Guild { id: "9".into(), name: pick("Oyun Klanı", "Gaming Clan") },
            discord::Guild { id: "10".into(), name: pick("Tasarım Ekibi", "Design Team") },
            discord::Guild { id: "11".into(), name: pick("Ders Çalışma", "Study Group") },
        ];
        let rooms = vec![
            discord::Room { id: "5".into(), guild_id: "8".into(), name: pick("Sohbet", "Lounge"), people: 3 },
            discord::Room { id: "6".into(), guild_id: "8".into(), name: pick("Oyun Odası", "Game Room"), people: 0 },
            discord::Room { id: "12".into(), guild_id: "9".into(), name: "⚔️·Arena".into(), people: 5 },
            discord::Room { id: "13".into(), guild_id: "9".into(), name: "AFK".into(), people: 1 },
        ];
        let voice = discord::Voice { id: "5".into(), name: pick("Sohbet", "Lounge"), guild: pick("Örnek Sunucu", "Sample Server"), people };
        let talking = discord::Status {
            phase: discord::Phase::On,
            voice: Some(voice),
            mute: true,
            guilds: guilds.clone(),
            rooms: rooms.clone(),
            ..Default::default()
        };
        let alone = discord::Status {
            phase: discord::Phase::On,
            last: Some(("5".into(), "Sohbet".into())),
            guilds: guilds.clone(),
            rooms,
            ..Default::default()
        };
        let refused = discord::Status { fail: Some(discord::Fail::Redirect), ..Default::default() };
        let asking = discord::Status { phase: discord::Phase::Asking, ..Default::default() };
        let mail_of = |media, count, text: &str| discord::Message {
            channel_id: "7".into(),
            guild_id: "8".into(),
            author_id: "2".into(),
            author: pick("Örnek Ece", "Sample Erin"),
            channel: pick("genel", "general"),
            guild: pick("Örnek Sunucu", "Sample Server"),
            media,
            count,
            text: text.into(),
        };
        let avatar_of = |r0: u8, g0: u8, b0: u8| {
            let s = cover::AVATAR_SIDE as usize;
            let pixels = (0..s * s)
                .flat_map(|i| {
                    let (x, y) = (i % s, i / s);
                    [b0.saturating_add((x * 2) as u8), g0.saturating_add((y * 2) as u8), r0, 255]
                })
                .collect();
            Arc::new(Cover { pixels })
        };
        let pin = |name: &str, target: &str| Shortcut { name: name.into(), target: target.into(), app: false };
        let windir = std::env::var("WINDIR").unwrap_or_default();
        let pins = [
            pin("Notepad", &format!(r"{windir}\notepad.exe")),
            pin("Explorer", &format!(r"{windir}\explorer.exe")),
            pin("claude.ai", "https://claude.ai"),
            pin(&pick("Ses ayarları", "Sound settings"), "ms-settings:sound"),
            pin("github.com", "https://github.com"),
        ];
        let now = claude::now_ms();
        let limit = |week, used, hours: u64| claude::Limit { week, used, resets: now + hours * 3_600_000 + 600_000 };
        let talk = |title: String, folder: &str, mins: u64| claude::Session { title, folder: folder.into(), at: now - mins * 60_000 };
        let accounts = [
            claude::Account {
                name: claude::MAIN.into(),
                limits: vec![limit(false, 42, 1), limit(true, 6, 163)],
                at: now,
                meters: true,
                sessions: (1..6).map(|i| talk(format!("{} {i}", pick("Örnek konuşma, oldukça uzun bir başlık", "Sample chat with a rather long title")), "Project", i * 47)).collect(),
            },
            claude::Account {
                name: "Work".into(),
                limits: vec![limit(false, 91, 3), limit(true, 70, 40)],
                at: now,
                meters: true,
                sessions: vec![talk(pick("Rapor taslağı", "Report draft"), "docs", 1500)],
            },
            claude::Account { name: "Side".into(), ..Default::default() },
        ];
        let quotas = [(true, false, 77), (true, true, 38), (false, false, 9), (false, true, 77)]
            .map(|(gemini, week, left)| quota::Quota { gemini, week, left, resets: now + 5_000_000 });
        let mut discord_avatars = HashMap::new();
        discord_avatars.insert("1".to_string(), avatar_of(220, 80, 90));
        discord_avatars.insert("2".to_string(), avatar_of(70, 140, 220));
        let empty_avatars: HashMap<String, Arc<Cover>> = HashMap::new();
        let selected_servers = vec!["8".to_string(), "9".to_string()];
        let messages: Vec<(discord::Message, u32)> = [
            mail_of(discord::Media::None, 0, &pick("akşam oyuna geliyor musun, saat dokuz gibi toplanırız diye düşündük hepimiz", "game tonight? we were thinking of meeting around nine if you are up for it")),
            mail_of(discord::Media::Image, 3, &pick("böyle oldu", "here is how it went")),
            mail_of(discord::Media::Gif, 1, ""),
            discord::Message { channel: String::new(), guild: String::new(), guild_id: String::new(), ..mail_of(discord::Media::Audio, 1, "") },
        ]
        .into_iter()
        .cycle()
        .take(9)
        .zip((0..).map(|i| 61_200 - i * 340))
        .collect();
        let popup = format!("{} · {}\n{}", messages[0].0.author, messages[0].0.place(), messages[0].0.line());
        let on_phone = phone::Status { met: true, sent: 1, now: Some((pick("tatil videosu.mp4", "holiday.mp4").into(), 42)), ..Default::default() };
        let converting = convert::Status {
            file: pick(r"D:\Videolar\tatil videosu.mp4", r"D:\Videos\holiday.mp4").into(),
            recipe: Recipe::Shorts,
            state: convert::State::Running(64),
        };
        let mut calendar = Calendar { today: 155_506, ..Default::default() };
        for i in 0..150i64 {
            let n = (i * i * 7 + i * 13) % 11;
            if n > 3 {
                calendar.days.insert(155_506 - i, (n as u32 - 3) * 1100);
            }
        }
        let report = Report {
            day: 155_506,
            lines: vec![line("Matematik videosu", 40, 40, 0), line("Matematik soru", 31, 40, 1), line("Paragraf", 45, 45, 0)],
            worked: 116 * 60,
            rest: 1200,
            done: 2,
            quits: 1,
            skips: 0,
            sites: vec![("YouTube".into(), 2700), ("Instagram".into(), 540)],
        };
        let question = format!("Edge {}", t("listende yok, izin verilsin mi?"));
        let mut log = Log::default();
        for i in 0..7 {
            log.add(155_500 + i, r"C:\Program Files\Blender\blender.exe", 2000 + 1500 * i as u32);
            log.add(155_500 + i, r"C:\Windows\explorer.exe", 900 + 300 * (i as u32 % 3));
            log.add(155_500 + i, usage::RENDER, 1800);
            log.add(155_500 + i, r"arka:C:\Windows\explorer.exe", 14_000);
            log.add(155_500 + i, r"arka:C:\Windows\notepad.exe", 5000);
        }
        let mut shelf: Vec<String> = [r"C:\Windows\notepad.exe", r"C:\Windows\win.ini", r"C:\Windows\Web"].map(Into::into).to_vec();
        shelf.push(pick(r"D:\Videolar\tatil videosu.mp4", r"D:\Videos\holiday.mp4"));
        shelf.push(pick(r"D:\Ses\kayıt.wav", r"D:\Audio\recording.wav"));
        for (name, mode, track, system, theme, energy, confirm) in cases {
            let rows = ROWS;
            let r = Renderer::new(2.0).unwrap();
            let s = mode.shape(rows);
            let v = View {
                shape: s,
                mode,
                fade: 1.0,
                track,
                pos: 142.0,
                volume: Level { value: 0.6, muted: false },
                hover: Some(Action::Go(1)),
                theme,
                phase: 2.0,
                energy,
                system,
                confirm: confirm.map(key_of),
                rows,
                batteries: match name {
                    "6-bos" => &[],
                    "1-cizgi" | "4-uzun" | "5-serit-uzun" => &low,
                    _ => &full_batteries,
                },
                tab: match name {
                    "8-ara" => Tab::Search,
                    "9-sure" => Tab::Usage,
                    "20-pano" | "42-mail" | "43-mail-bagli" => Tab::Clips,
                    "21-araclar" => Tab::Tools,
                    "23-odak-plan" | "24-odak" | "27-kurallar" | "29-rapor" | "30-birakma" | "31-takvim" | "32-sonuc" | "33-notion" | "34-notion-bagli" | "35-atla" | "36-ada" | "37-ada-gece" | "38-ada-firtina" | "39-ada-ilk" => Tab::Focus,
                    "10-raf" | "11-raf-bos" | "40-telefon" | "41-donustur" => Tab::Shelf,
                    "56-kisayollar" | "57-claude" | "58-kart" => Tab::Apps,
                    "47-discord" | "48-discord-izin" | "49-discord-ses" | "50-discord-bos" | "54-discord-kanallar" | "55-discord-sunucular" => Tab::Discord,
                    "12-tema" | "51-ozellikler" => Tab::Look,
                    _ => Tab::Home,
                },
                skin: match name {
                    "13-acik" => Skin::Light,
                    "14-duvar" => Skin::Wallpaper,
                    "16-cam" => Skin::Glass,
                    _ => Skin::Dark,
                },
                paper: [0.25, 0.30, 0.85],
                players: &players,
                shown: Some("Brave"),
                swipe: 0.0,
                carry: (name == "15-tasima").then(|| Carry {
                    win: &full.desktops[0].windows[0],
                    at: (560.0, 260.0),
                    over: Some(1),
                }),
                query: if name == "8-ara" { &file[..5] } else { "" },
                items: &items,
                results: &results,
                selected: 1,
                scroll: 0,
                hotkey: true,
                usage: &log,
                today: 155_506,
                week: false,
                shelf: if ["10-raf", "40-telefon", "41-donustur"].contains(&name) { &shelf } else { &[] },
                shelf_page: match name {
                    "40-telefon" => ShelfPage::Phone,
                    "41-donustur" => ShelfPage::Convert,
                    _ => ShelfPage::Files,
                },
                mail: if name == "43-mail-bagli" { &mailed } else { &unmailed },
                mail_open: name.contains("-mail"),
                discord: match name {
                    "48-discord-izin" => &asking,
                    "49-discord-ses" | "51-serit-ses" | "52-serit-ses-muziksiz" | "55-discord-sunucular" => &talking,
                    "50-discord-bos" | "54-discord-kanallar" => &alone,
                    _ => &refused,
                },
                discord_avatars: if ["49-discord-ses", "53-mesaj", "54-discord-kanallar"].contains(&name) {
                    &discord_avatars
                } else {
                    &empty_avatars
                },
                discord_servers: if ["54-discord-kanallar", "55-discord-sunucular"].contains(&name) {
                    &selected_servers
                } else {
                    &[]
                },
                discord_channels: false,
                discord_servers_open: name == "55-discord-sunucular",
                discord_scroll: 0,
                messages: if ["49-discord-ses", "54-discord-kanallar"].contains(&name) { &messages } else { &[] },
                unread: name == "3-panel",
                shortcuts: if name == "56-kisayollar" { &pins } else { &[] },
                claude: if name.starts_with("56-") || ["57-claude", "58-kart"].contains(&name) { &accounts } else { &[] },
                claude_open: name == "57-claude",
                quota: if ["57-claude", "58-kart"].contains(&name) { &quotas } else { &[] },
                message_popups: name != "50-discord-bos",
                code: (name == "43-mail-bagli").then_some("482913"),
                phone_url: "http://192.168.1.34:51877/kX7mQ2vR9tBnW4sL/",
                phone: &on_phone,
                phone_skip: &shelf[1..2],
                link: if name == "41-donustur" { "https://youtu.be/aqz-KE-bpKQ" } else { "" },
                convert_pick: &pick("D:\\Videolar\\tatil videosu.mp4", "D:\\Videos\\holiday.mp4"),
                convert: Some(&converting),
                moving: false,
                drop_over: false,
                clips: &clips,
                timer: if ["21-araclar", "22-cizgi-sure"].contains(&name) { &running } else { &off },
                picked: &[[216, 90, 48], [122, 90, 220], [40, 170, 140]],
                todos: &todos.0,
                typed: "",
                typing: ["21-araclar", "32-sonuc"].contains(&name),
                rules: &rules,
                rules_open: name == "27-kurallar",
                unlisted: &unlisted,
                quiet_mode: name == "23-odak-plan",
                skipping: name == "35-atla",
                quitting: (name == "30-birakma").then_some(43),
                report: (name == "29-rapor").then_some(&report),
                marking: (name == "32-sonuc").then_some("Matematik soru"),
                notion: if name == "34-notion-bagli" { &linked } else { &unlinked },
                notion_open: name.contains("-notion"),
                form: if name == "32-sonuc" { &marks_form } else { &notion_form },
                form_at: 1,
                island: match name {
                    "36-ada" => Some(&islands[0]),
                    "37-ada-gece" => Some(&islands[1]),
                    "38-ada-firtina" => Some(&islands[2]),
                    "39-ada-ilk" => Some(&islands[3]),
                    _ => None,
                },
                calendar: (name == "31-takvim").then_some(&calendar),
                race: Some(Race { average: false, then: 2400, now: 1680 }),
                worked_today: 1680,
                top_site: Some(("YouTube", 2700)),
                blocked: Some("Discord · 2"),
                ask: match name {
                    "28-soru" => Some((question.as_str(), t("İzin ver"), t("Yasakla"))),
                    "53-mesaj" => Some((popup.as_str(), t("Aç"), t("Kapat"))),
                    "44-kod" => Some(("GitHub kodu: 048213", t("Kopyala"), t("Kapat"))),
                    _ => None,
                },
                ask_face: (name == "53-mesaj").then_some((messages[0].0.author_id.as_str(), messages[0].0.author.as_str())),
                focus: match name {
                    "24-odak" | "35-atla" | "30-birakma" | "27-kurallar" | "25-cizgi-odak" | "26-serit-odak" => &studying,
                    "23-odak-plan" => &planned,
                    _ => &no_plan,
                },
                draft: if name == "23-odak-plan" { "Geometri 30 https://www.youtube.com/playlist?list=ornek-liste-adresi-uzun" } else { "" },
                editing: (name == "23-odak-plan").then_some(3),
                clock: if name == "37-ada-gece" { 22 } else { 13 } * 3600,
                scrolls: if name == "7-kalabalik" { [0, 0, 5, 0, 0] } else { [0; 5] },
                blender_on: Some(true),
                autostart: false,
                features_page: name == "51-ozellikler",
                feature_at: Feature::Shelf,
                restart: name == "51-ozellikler",
                sound: &Sound::default(),
                effect: match name {
                    "2-serit" | "3-panel" | "13-acik" => Effect::Cover,
                    "7-kalabalik" | "14-duvar" => Effect::Sound,
                    "9-sure" | "17-render" => Effect::Stars,
                    _ => Effect::Off,
                },
                tones: [[0.62, 0.26, 0.12], [0.35, 0.12, 0.30]],
                levels: &levels,
                work: ["45-ajan", "46-serit-ajan"].contains(&name).then_some(&agent),
                render: ["1-cizgi", "17-render", "18-serit-render"].contains(&name).then_some(&job),
                now: 1700.0,
                notice: (name == "19-haber").then_some("Render bitti: sahne.blend · 12 dk"),
            };
            let home = v.tab == Tab::Home;
            let hits = r.draw(&v).unwrap();
            for h in &hits {
                assert!(h.area.x >= s.left() && h.area.x + h.area.w <= s.left() + s.w, "{name} {:?}", h.action);
                assert!(h.area.y >= s.y && h.area.y + h.area.h <= s.y + s.h, "{name} {:?}", h.action);
            }
            let has = |a: Action| hits.iter().any(|h| h.action == a);
            let told = v.notice.is_some() || v.ask.is_some();
            assert_eq!(has(Action::Answer(false)), ["28-soru", "44-kod", "53-mesaj"].contains(&name), "{name}");
            assert_eq!(has(Action::DiscordConnect), name == "47-discord", "{name}");
            assert_eq!(has(Action::AppOpen(4)) && has(Action::AppPaste), name == "56-kisayollar", "{name}");
            assert_eq!(has(Action::ClaudeOpen(2)), name == "57-claude", "{name}");
            assert_eq!(has(Action::DiscordLeave) && has(Action::DiscordMessage(5)), name == "49-discord-ses", "{name}");
            assert_eq!(has(Action::DiscordChannels), name == "49-discord-ses", "{name}");
            assert_eq!(has(Action::PersonVolume(0)), name == "49-discord-ses", "{name}");
            assert_eq!(has(Action::DiscordJoin(0)), name == "54-discord-kanallar", "{name}");
            assert_eq!(has(Action::DiscordServer(0)), name == "55-discord-sunucular", "{name}");
            assert_eq!(has(Action::DiscordServersPage), ["50-discord-bos", "54-discord-kanallar", "55-discord-sunucular"].contains(&name), "{name}");
            assert_eq!(has(Action::DiscordMic), ["49-discord-ses", "50-discord-bos", "54-discord-kanallar", "51-serit-ses", "52-serit-ses-muziksiz"].contains(&name), "{name}");
            assert_eq!(has(Action::DiscordBack), ["50-discord-bos", "54-discord-kanallar"].contains(&name), "{name}");
            assert_eq!(has(Action::CalendarDay(155_506)), name == "31-takvim", "{name}");
            assert_eq!(has(Action::IslandPage), v.island.is_some() || ["23-odak-plan", "24-odak", "30-birakma", "35-atla"].contains(&name), "{name}");
            assert_eq!((has(Action::MailConnect), has(Action::MailCopy)), (name == "42-mail", name == "43-mail-bagli"), "{name}");
            assert_eq!(has(Action::PhoneToggle(1)), name == "40-telefon", "{name}");
            if name == "11-raf-bos" {
                assert!(has(Action::ConvertPage), "boş raftan da linkten indirilebilmeli");
            }
            assert_eq!((has(Action::Convert(Recipe::Mp3)), has(Action::ConvertStop)), (name == "41-donustur", name == "41-donustur"), "{name}");
            assert_eq!(has(Action::SkipYes), name == "35-atla", "{name}");
            assert_eq!(has(Action::MarksSave), name == "32-sonuc", "{name}");
            assert_eq!(has(Action::NotionConnect), name == "33-notion", "{name}");
            assert_eq!(has(Action::ReportRow(1)), name == "29-rapor", "{name}");
            assert_eq!(has(Action::ReportCopy), name == "29-rapor", "{name}");
            assert_eq!((has(Action::FocusStay), has(Action::FocusQuit)), (name == "30-birakma", false), "{name}");
            assert_eq!(has(Action::Extension), name == "27-kurallar", "{name}");
            assert_eq!(has(Action::RuleAdd(Verdict::Block, 0)), name == "27-kurallar", "{name}");
            assert_eq!(has(Action::Toggle), track.is_some() && mode != Mode::Line && home && !told, "{name}");
            let song = Action::SongVolume(key_of("Brave"));
            assert_eq!(has(song), track.is_some() && mode == Mode::Panel && home, "{name}");
            assert_eq!(has(Action::Tab(Tab::Look)), mode == Mode::Panel, "{name}");
            assert_eq!(has(Action::ResultFolder(1)), name == "8-ara", "{name}");
            assert_eq!((has(Action::FocusStart), has(Action::FocusNext)), (name == "23-odak-plan", name == "24-odak"), "{name}");
            assert_eq!(has(Action::TaskEdit(1)), name == "23-odak-plan", "{name}: başlamış görev kilitli");
            assert_eq!(has(Action::ClipClear), name == "20-pano", "{name}");
            assert_eq!(has(Action::TimerStop) && has(Action::TodoDone(2)), name == "21-araclar", "{name}");
            assert_eq!(has(Action::ShelfItem(2)), name == "10-raf", "{name}");
            if mode == Mode::Panel && home && !system.apps.is_empty() {
                assert!(has(Action::OpenApp(key_of("Notepad"))) && has(Action::Desktop(2)));
                // Kaydırılan masaüstünde baştakiler görünmez, sonrakiler görünür.
                let scrolled = name == "7-kalabalik";
                assert_eq!((has(Action::Go(3)), has(Action::Go(105))), (!scrolled, scrolled), "{name}");
                // Kapatma düğmesi satırın üstünde kalmalı, yoksa tıklama pencereye gider.
                let at = |a: Action| hits.iter().position(|h| h.action == a).unwrap();
                assert!(at(Action::CloseWindow(1)) > at(Action::Go(1)));
            }
            if mode == Mode::Panel && home {
                let copy = || unsafe {
                    std::slice::from_raw_parts(r.bits, (r.size.cx * r.size.cy * 4) as usize).to_vec()
                };
                let before = copy();
                r.animate(&v, 0).unwrap();
                r.animate(&v, 1).unwrap();
                assert!(before == copy(), "{name}: hareketli kare tam çizimle aynı olmalı");
            }
            let len = (r.size.cx * r.size.cy * 4) as usize;
            let px = unsafe { std::slice::from_raw_parts(r.bits, len) };
            assert_eq!(px[3], 0, "köşe saydam olmalı ki tıklama alta geçsin");
            assert!(px.iter().skip(3).step_by(4).any(|a| *a > 150), "{name} boş çizildi");
            write_bmp(&format!("target/goruntu/{name}.bmp"), px, r.size);
        }
    }

    fn write_bmp(path: &str, px: &[u8], size: SIZE) {
        let mut out = b"BM".to_vec();
        out.extend((54 + px.len() as u32).to_le_bytes());
        out.extend([0; 4]);
        out.extend(54u32.to_le_bytes());
        out.extend(40u32.to_le_bytes());
        out.extend(size.cx.to_le_bytes());
        out.extend((-size.cy).to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(32u16.to_le_bytes());
        out.extend([0; 24]);
        // Açık gri zemin üstüne bindir.
        for p in px.chunks(4) {
            let k = (255 - p[3] as u32) * 200 / 255;
            out.extend([p[0], p[1], p[2]].map(|c| (c as u32 + k).min(255) as u8));
            out.push(255);
        }
        std::fs::write(path, out).unwrap();
    }
}
