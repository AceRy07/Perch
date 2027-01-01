//! Windows'a dokunmayan saf hesaplar. Testleri dosyanın sonunda.

use crate::cover::Cover;
use crate::lang::{english, t};
use crate::system::{AppRow, Mix};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

/// Barın üç hali.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Line,
    Strip,
    Panel,
    /// Yapay zeka kotalarının tek tuşla açılan küçük kartı.
    Card,
}

/// Barın ekrandaki şekli (ölçeksiz piksel). `y` üst kenardan boşluktur.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shape {
    pub w: f32,
    pub h: f32,
    pub y: f32,
    pub r: f32,
}

/// Pencerenin sabit boyutu: en büyük şekil + kenar payı.
pub const WIN_W: f32 = 800.0;
pub const WIN_H: f32 = 420.0;

/// Panelin alt yarısındaki satır sayısı. Sabittir; sığmayan listeler kayar.
pub const ROWS: usize = 6;
pub const ROW_H: f32 = 26.0;

impl Mode {
    pub fn shape(self, rows: usize) -> Shape {
        match self {
            Mode::Line => Shape { w: 160.0, h: 4.0, y: 0.0, r: 2.0 },
            Mode::Strip => Shape { w: 520.0, h: 40.0, y: 6.0, r: 20.0 },
            Mode::Panel => Shape { w: 780.0, h: 248.0 + rows as f32 * ROW_H, y: 6.0, r: 20.0 },
            Mode::Card => Shape { w: 440.0, h: 196.0, y: 6.0, r: 20.0 },
        }
    }
}

impl Shape {
    pub fn left(&self) -> f32 {
        (WIN_W - self.w) / 2.0
    }

    pub fn lerp(a: Shape, b: Shape, t: f32) -> Shape {
        let m = |x: f32, y: f32| x + (y - x) * t;
        Shape { w: m(a.w, b.w), h: m(a.h, b.h), y: m(a.y, b.y), r: m(a.r, b.r) }
    }

    /// Fare barın üstünde mi? Üstteki boşluk da bardan sayılır, yoksa fareyi
    /// en tepeye itince bar kapanırdı.
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.left() && x < self.left() + self.w && y >= 0.0 && y < self.y + self.h
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    /// Kaydırma çubuğunda 0..1 arası konum.
    pub fn fraction(&self, x: f32) -> f32 {
        ((x - self.x) / self.w).clamp(0.0, 1.0)
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub source: String,
    /// `updated` anındaki konum, saniye.
    pub pos: f64,
    pub dur: f64,
    pub rate: f64,
    pub playing: bool,
    pub can_seek: bool,
    /// Konumun ölçüldüğü an, FILETIME (100 ns).
    pub updated: i64,
    pub cover: Option<Arc<Cover>>,
}

impl Track {
    /// Oynatıcılar konumu seyrek bildirir; aradaki süreyi saatten hesaplarız.
    pub fn position_at(&self, now: i64) -> f64 {
        let mut p = self.pos;
        if self.playing && self.updated > 0 {
            p += (now - self.updated).max(0) as f64 / 1e7 * self.rate;
        }
        if self.dur > 0.0 { p.clamp(0.0, self.dur) } else { p.max(0.0) }
    }
}

pub fn fmt_time(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Hızlı başlayıp yumuşak biten geçiş.
pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify" -> "Spotify"
pub fn app_name(id: &str) -> String {
    let base = id.rsplit(['!', '\\']).next().unwrap_or(id);
    let base = base.strip_suffix(".exe").unwrap_or(base);
    let mut c = base.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// Hangi oynatıcı gösterilsin? Windows bir oynatıcı durunca hemen diğerine geçer;
/// biz başka bir şey çalmaya başlamadıkça gösterdiğimizde kalırız.
/// `sessions`: uygulama kimliği ve çalıyor mu bilgisi.
pub fn pick_session(sessions: &[(String, bool)], shown: Option<&str>, current: Option<&str>) -> Option<usize> {
    let find = |id: Option<&str>| sessions.iter().position(|s| Some(s.0.as_str()) == id);
    let playing = |i: &usize| sessions[*i].1;
    let (shown, current) = (find(shown), find(current));
    shown
        .filter(playing)
        .or(current.filter(playing))
        .or_else(|| sessions.iter().position(|s| s.1))
        .or(shown)
        .or(current)
        .or(if sessions.is_empty() { None } else { Some(0) })
}

/// Şarkıyı çalan uygulamanın karıştırıcıdaki kanalı.
pub fn song_mix<'a>(mixer: &'a [Mix], track: Option<&Track>) -> Option<&'a Mix> {
    let source = track?.source.to_lowercase();
    mixer.iter().find(|m| m.name.to_lowercase() == source)
}

/// Dosya yolundan sabit kimlik. Liste yenilense de aynı uygulamayı gösterir.
pub fn key_of(path: &str) -> u64 {
    let mut h = DefaultHasher::new();
    path.to_lowercase().hash(&mut h);
    h.finish()
}

pub fn fmt_mem(bytes: u64) -> String {
    let mb = bytes as f64 / 1048576.0;
    if mb >= 1024.0 { {
        let gb = format!("{:.1} GB", mb / 1024.0);
        if english() { gb } else { gb.replace('.', ",") }
    } } else { format!("{mb:.0} MB") }
}

/// Çalışanlar bellek kullanımına göre, ardından bardan kapatılanlar.
pub fn sort_apps(mut running: Vec<AppRow>, closed: Vec<AppRow>) -> Vec<AppRow> {
    running.sort_by(|a, b| b.mem.cmp(&a.mem).then_with(|| a.name.cmp(&b.name)));
    running.extend(closed);
    running
}

/// Panele sığan satırlar: kapatılanlar her zaman görünür ki geri açılabilsin,
/// çalışanlar üstlerinde kayar.
pub fn visible_apps(apps: &[AppRow], rows: usize, scroll: usize) -> Vec<&AppRow> {
    let closed: Vec<_> = apps.iter().filter(|a| a.closed).collect();
    let room = rows.saturating_sub(closed.len());
    let running: Vec<_> = apps.iter().filter(|a| !a.closed).collect();
    let from = scroll.min(last_scroll(running.len(), room));
    let mut out: Vec<_> = running.into_iter().skip(from).take(room).collect();
    out.extend(closed);
    out.truncate(rows);
    out
}

/// Listenin kaydırılabileceği en son yer.
pub fn last_scroll(len: usize, rows: usize) -> usize {
    len.saturating_sub(rows)
}

/// Kaydırma çubuğunun yeri ve boyu (0..1); her şey sığıyorsa yok.
pub fn scroll_thumb(len: usize, rows: usize, at: usize) -> Option<(f32, f32)> {
    let last = last_scroll(len, rows);
    (last > 0).then(|| {
        let size = (rows as f32 / len as f32).max(0.15);
        (at.min(last) as f32 / last as f32 * (1.0 - size), size)
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum BatteryKind {
    Mouse,
    Headphones,
    Keyboard,
    Gamepad,
    Laptop,
    Other,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Battery {
    pub name: String,
    pub kind: BatteryKind,
    pub percent: u8,
    pub charging: bool,
}

/// Uyarı gerektiren en düşük pil.
pub fn low_battery(all: &[Battery]) -> Option<&Battery> {
    all.iter().filter(|b| b.percent < 20 && !b.charging).min_by_key(|b| b.percent)
}

pub fn battery_kind(name: &str) -> BatteryKind {
    let n = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    if has(&["buds", "pods", "head", "ear", "kulak"]) {
        BatteryKind::Headphones
    } else if has(&["mouse", "fare", "viper", "deathadder", "basilisk", "naga", "orochi", "cobra", "mamba"]) {
        BatteryKind::Mouse
    } else if has(&["keyboard", "klavye", "blackwidow", "huntsman", "deathstalker"]) {
        BatteryKind::Keyboard
    } else if has(&["controller", "gamepad", "dualsense", "dualshock", "xbox"]) {
        BatteryKind::Gamepad
    } else {
        BatteryKind::Other
    }
}

/// Cihaz kimliğindeki 12 haneli Bluetooth adresi.
pub fn address_in(id: &str) -> Option<u64> {
    id.split(|c: char| !c.is_ascii_alphanumeric())
        .rfind(|s| s.len() == 12 && *s != "00805F9B34FB" && s.chars().all(|c| c.is_ascii_hexdigit()))
        .and_then(|s| u64::from_str_radix(s, 16).ok())
}

fn fold_char(c: char) -> char {
    match c {
        'İ' | 'I' | 'ı' | 'î' | 'Î' | 'í' => 'i',
        'ş' | 'Ş' => 's',
        'ğ' | 'Ğ' => 'g',
        'ü' | 'Ü' | 'û' | 'Û' => 'u',
        'ö' | 'Ö' | 'ô' => 'o',
        'ç' | 'Ç' => 'c',
        'â' | 'Â' | 'á' | 'à' => 'a',
        'é' | 'è' | 'ê' => 'e',
        c => c.to_lowercase().next().unwrap_or(c),
    }
}

/// Aramada büyük küçük harf ve Türkçe harf farkını kaldırır: "Çizim" = "cizim".
pub fn fold_into(name: &[u8], out: &mut Vec<u8>) {
    out.clear();
    if name.is_ascii() {
        out.extend(name.iter().map(u8::to_ascii_lowercase));
        return;
    }
    let mut buf = [0; 4];
    for c in String::from_utf8_lossy(name).chars() {
        // Bazı programlar noktayı, çengeli ayrı karakter olarak yazar.
        if !('\u{300}'..='\u{36F}').contains(&c) {
            out.extend_from_slice(fold_char(c).encode_utf8(&mut buf).as_bytes());
        }
    }
}

pub fn words(query: &str) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for w in query.split_whitespace() {
        let mut folded = Vec::new();
        fold_into(w.as_bytes(), &mut folded);
        if !folded.is_empty() {
            out.push(folded);
        }
    }
    out
}

fn find(name: &[u8], word: &[u8]) -> Option<usize> {
    let first = word[0];
    let last = name.len().checked_sub(word.len())?;
    (0..=last).find(|&i| name[i] == first && &name[i..i + word.len()] == word)
}

/// Adın aramaya uygunluğu; bütün kelimeler geçmiyorsa yok. İkisi de sadeleştirilmiş olmalı.
pub fn score(name: &[u8], words: &[Vec<u8>], dir: bool, deep: bool) -> Option<i32> {
    const JUNK: [&[u8]; 12] =
        [b"dll", b"sys", b"mui", b"pyc", b"map", b"log", b"tmp", b"cat", b"manifest", b"pdb", b"d", b"o"];
    const LIKELY: [&[u8]; 16] = [
        b"exe", b"lnk", b"pdf", b"docx", b"xlsx", b"pptx", b"txt", b"png", b"jpg", b"mp4", b"mp3", b"blend", b"zip",
        b"psd", b"wav", b"jpeg",
    ];
    let mut total = 0;
    for w in words {
        let at = find(name, w)?;
        total += match at {
            0 => 400,
            _ if !name[at - 1].is_ascii_alphanumeric() => 250,
            _ => 100,
        };
    }
    let dot = if dir { None } else { name.iter().rposition(|c| *c == b'.') };
    let (stem, ext) = dot.map_or((name, &b""[..]), |d| (&name[..d], &name[d + 1..]));
    if words.len() == 1 && (words[0] == stem || words[0] == name) {
        total += 300;
    }
    // Taşınabilir programlar Başlat menüsünde olmaz, dosyaları öne çıksın.
    total += if dir { 60 } else { 0 } + if ext == b"exe" { 330 } else { 0 } + if LIKELY.contains(&ext) { 50 } else { 0 };
    total -= if JUNK.contains(&ext) { 150 } else { 0 } + if deep { 500 } else { 0 };
    Some(total - name.len().min(100) as i32)
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Player {
    pub id: String,
    pub name: String,
    pub playing: bool,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Media {
    pub track: Option<Track>,
    pub players: Vec<Player>,
    /// Gösterilen oynatıcının kimliği.
    pub shown: Option<String>,
}

/// Sayfaların üst kısmı ile alt satır arasındaki yükseklik.
pub fn page_height(rows: usize) -> f32 {
    206.0 + rows as f32 * ROW_H
}

pub const RESULT_H: f32 = 28.0;

pub const CLIP_H: f32 = 32.0;

/// Pano sayfasına sığan satır sayısı.
pub fn clip_rows(rows: usize) -> usize {
    ((page_height(rows) - 48.0) / CLIP_H) as usize
}

pub const TASK_H: f32 = 30.0;

/// Ders planına sığan satır sayısı; altta yazma kutusu durur.
pub fn task_rows(rows: usize) -> usize {
    ((page_height(rows) - 90.0) / TASK_H) as usize
}

pub const TODO_H: f32 = 28.0;

pub fn todo_rows(rows: usize) -> usize {
    ((page_height(rows) - 78.0) / TODO_H) as usize
}

/// Panodaki metnin türü; simgesini belirler.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TextKind {
    Plain,
    Link,
    Color([f32; 3]),
}

pub fn text_kind(text: &str) -> TextKind {
    let t = text.trim();
    if let Some(h) = t.strip_prefix('#').filter(|h| h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit())) {
        let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) as f32 / 255.0;
        return TextKind::Color([c(0), c(2), c(4)]);
    }
    let link = (t.starts_with("http://") || t.starts_with("https://")) && !t.contains(char::is_whitespace);
    if link { TextKind::Link } else { TextKind::Plain }
}

/// Listede gösterilecek tek satır.
pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect()
}

pub fn ago(secs: u64) -> String {
    match secs {
        0..60 => t("şimdi").to_string(),
        60..3600 => format!("{} {}", secs / 60, t("dk")),
        _ => format!("{} {}", secs / 3600, t("sa")),
    }
}

/// Arama sayfasına sığan sonuç sayısı.
pub fn result_rows(rows: usize) -> usize {
    ((page_height(rows) - 62.0) / RESULT_H) as usize
}

/// Vurgu rengi. Gökkuşağında renk dalga boyunca değişir.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Theme {
    Blue,
    Green,
    Purple,
    Pink,
    Orange,
    Rainbow,
}

impl Theme {
    pub const ALL: [Theme; 6] =
        [Theme::Blue, Theme::Green, Theme::Purple, Theme::Pink, Theme::Orange, Theme::Rainbow];

    pub fn name(self) -> &'static str {
        match self {
            Theme::Blue => "mavi",
            Theme::Green => "yesil",
            Theme::Purple => "mor",
            Theme::Pink => "pembe",
            Theme::Orange => "turuncu",
            Theme::Rainbow => "gokkusagi",
        }
    }

    /// `at`: gökkuşağındaki yer, her tam sayıda başa döner.
    pub fn color(self, at: f32) -> [f32; 4] {
        match self {
            Theme::Blue => [0.45, 0.76, 1.0, 1.0],
            Theme::Green => [0.42, 0.87, 0.56, 1.0],
            Theme::Purple => [0.73, 0.62, 1.0, 1.0],
            Theme::Pink => [1.0, 0.56, 0.76, 1.0],
            Theme::Orange => [1.0, 0.68, 0.36, 1.0],
            Theme::Rainbow => {
                // Koyu zeminde her tonu okunur tutan yumuşak renkler.
                let c = |shift: f32| 0.70 + 0.30 * ((at + shift) * std::f32::consts::TAU).cos();
                [c(0.0), c(-1.0 / 3.0), c(-2.0 / 3.0), 1.0]
            }
        }
    }
}

pub fn parse_theme(text: &str) -> Theme {
    let name = text.lines().find_map(|l| l.trim().strip_prefix("renk=")).unwrap_or("").trim();
    Theme::ALL.into_iter().find(|t| t.name() == name).unwrap_or(Theme::Blue)
}

/// Panelin zemini.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Skin {
    Dark,
    /// Arkasındaki görüntünün buzlu hali.
    Glass,
    Light,
    /// Zemin rengini duvar kağıdından alır.
    Wallpaper,
}

impl Skin {
    pub const ALL: [Skin; 4] = [Skin::Dark, Skin::Glass, Skin::Light, Skin::Wallpaper];

    pub fn name(self) -> &'static str {
        match self {
            Skin::Dark => "koyu",
            Skin::Glass => "cam",
            Skin::Light => "acik",
            Skin::Wallpaper => "duvar",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Skin::Dark => t("Koyu"),
            Skin::Glass => t("Cam"),
            Skin::Light => t("Açık"),
            Skin::Wallpaper => t("Duvar kağıdı"),
        }
    }
}

pub fn parse_skin(text: &str) -> Skin {
    let name = text.lines().find_map(|l| l.trim().strip_prefix("tema=")).unwrap_or("").trim();
    Skin::ALL.into_iter().find(|s| s.name() == name).unwrap_or(Skin::Dark)
}

/// Görüntünün baskın rengi: canlı noktalar soluk olanlardan ağır basar. BGRA → RGB.
pub fn main_color(px: &[u8]) -> [f32; 3] {
    let (mut sum, mut weight) = ([0.0f32; 3], 0.0);
    for p in px.chunks_exact(4) {
        let c = [p[2] as f32 / 255.0, p[1] as f32 / 255.0, p[0] as f32 / 255.0];
        let (max, min) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
        let w = 0.02 + (max - min).powi(2);
        (0..3).for_each(|i| sum[i] += c[i] * w);
        weight += w;
    }
    sum.map(|s| if weight > 0.0 { s / weight } else { 0.2 })
}

/// Zeminde müzikle oynayan görüntü.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Effect {
    Off,
    /// Kapağın renkleri, sesle parlar.
    Cover,
    /// Son iki saniyenin ses yüksekliği, ortadan yanlara akar.
    Sound,
    Stars,
}

impl Effect {
    pub const ALL: [Effect; 4] = [Effect::Off, Effect::Cover, Effect::Sound, Effect::Stars];

    pub fn name(self) -> &'static str {
        match self {
            Effect::Off => "yok",
            Effect::Cover => "kapak",
            Effect::Sound => "ses",
            Effect::Stars => "yildiz",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Effect::Off => t("Yok"),
            Effect::Cover => t("Kapak rengi"),
            Effect::Sound => t("Ses dalgası"),
            Effect::Stars => t("Yıldızlar"),
        }
    }
}

pub fn parse_effect(text: &str) -> Effect {
    let name = text.lines().find_map(|l| l.trim().strip_prefix("arka=")).unwrap_or("").trim();
    Effect::ALL.into_iter().find(|e| e.name() == name).unwrap_or(Effect::Cover)
}

/// Sesi kısık uygulamada da efekt canlı dursun: yükseklik, yakın zamanın en
/// yüksek sesine oranlanır. `loud` o en yüksek sestir ve yavaşça iner.
pub fn relative_level(peak: f32, loud: &mut f32, dt: f32) -> f32 {
    *loud = (*loud * (1.0 - 0.12 * dt)).max(peak).max(0.02);
    peak / *loud
}

/// Saklanan ses yüksekliği sayısı; ortadan iki yana çizilir.
pub const LEVELS: usize = 32;

/// Kapağın üst ve alt yarısının baskın renkleri, yazıyı bastırmayacak koyulukta.
pub fn cover_tones(px: &[u8]) -> [[f32; 3]; 2] {
    let half = px.len() / 8 * 4;
    [main_color(&px[..half]), main_color(&px[half..])].map(calm)
}

pub fn calm(c: [f32; 3]) -> [f32; 3] {
    const MOST: f32 = 0.40;
    let light = 0.30 * c[0] + 0.59 * c[1] + 0.11 * c[2];
    let k = if light > MOST { MOST / light } else { 1.0 };
    c.map(|c| c * k)
}

/// Panelin sayfaları; simgeleri alt satırda durur.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Home,
    Search,
    Apps,
    Clips,
    Tools,
    Focus,
    Usage,
    Shelf,
    Discord,
    Look,
}

impl Tab {
    pub const ALL: [Tab; 10] = [
        Tab::Home,
        Tab::Search,
        Tab::Apps,
        Tab::Clips,
        Tab::Tools,
        Tab::Focus,
        Tab::Usage,
        Tab::Shelf,
        Tab::Discord,
        Tab::Look,
    ];
}

/// Kullanıcının kapatabildiği özellikler.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Feature {
    Search,
    Clips,
    Tools,
    Focus,
    Usage,
    Shelf,
    Discord,
    Mail,
    Apps,
}

impl Feature {
    pub const ALL: [Feature; 9] = [
        Feature::Search,
        Feature::Clips,
        Feature::Tools,
        Feature::Focus,
        Feature::Usage,
        Feature::Shelf,
        Feature::Discord,
        Feature::Mail,
        Feature::Apps,
    ];

    /// Ayar dosyasındaki adı.
    pub fn name(self) -> &'static str {
        match self {
            Feature::Search => "arama",
            Feature::Clips => "pano",
            Feature::Tools => "araclar",
            Feature::Focus => "odak",
            Feature::Usage => "sure",
            Feature::Shelf => "raf",
            Feature::Discord => "discord",
            Feature::Apps => "kisayol",
            Feature::Mail => "mail",
        }
    }

    /// Arkada kendi işi olan özellik; değişince bar yeniden açılır.
    pub fn runs_behind(self) -> bool {
        matches!(self, Feature::Search | Feature::Discord | Feature::Mail)
    }
}

/// Kapatılmış özellikler. Başta hepsi açıktır, sonradan eklenenler de öyle gelir.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Features(pub u16);

impl Features {
    pub fn on(self, f: Feature) -> bool {
        self.0 & (1 << f as u16) == 0
    }

    pub fn flipped(self, f: Feature) -> Features {
        Features(self.0 ^ (1 << f as u16))
    }

    /// `kapali=pano,discord` satırı.
    pub fn parse(text: &str) -> Features {
        let line = text.lines().find_map(|l| l.trim().strip_prefix("kapali=")).unwrap_or_default();
        let off = line.split(',').filter_map(|n| Feature::ALL.into_iter().find(|f| f.name() == n.trim()));
        off.fold(Features::default(), |all, f| if all.on(f) { all.flipped(f) } else { all })
    }

    pub fn line(self) -> String {
        let off: Vec<_> = Feature::ALL.into_iter().filter(|&f| !self.on(f)).map(Feature::name).collect();
        format!("kapali={}", off.join(","))
    }

    /// Alt satırda bu sayfanın simgesi durur mu?
    pub fn shows(self, tab: Tab) -> bool {
        let needs = match tab {
            Tab::Home | Tab::Look => return true,
            Tab::Search => Feature::Search,
            Tab::Clips => Feature::Clips,
            Tab::Tools => Feature::Tools,
            Tab::Focus => Feature::Focus,
            Tab::Usage => Feature::Usage,
            Tab::Shelf => Feature::Shelf,
            Tab::Discord => Feature::Discord,
            Tab::Apps => Feature::Apps,
        };
        self.on(needs)
    }

    /// Açılışta başlatılanlardan farklı bir arka plan işi istendi mi?
    pub fn needs_restart(self, started: Features) -> bool {
        Feature::ALL.into_iter().any(|f| f.runs_behind() && self.on(f) != started.on(f))
    }
}

/// Elle seçilen oynatıcı, başka biri yeni çalmaya başlayana kadar gösterilir.
pub fn keep_pin(pin: &str, before: &[(String, bool)], now: &[(String, bool)]) -> bool {
    let was_playing = |id: &str| before.iter().any(|b| b.0 == id && b.1);
    now.iter().any(|n| n.0 == pin) && !now.iter().any(|n| n.1 && n.0 != pin && !was_playing(&n.0))
}

/// Dalganın orta çizgiden sapması. `x` baştan uzaklık, `len` dalganın boyu.
/// İki uca doğru düzleşir ki çubuğun başıyla ve topuzla birleşsin.
pub fn wave_y(x: f32, len: f32, phase: f32, amp: f32) -> f32 {
    const PERIOD: f32 = 26.0;
    let edge = (x.min(len - x) / 14.0).clamp(0.0, 1.0);
    amp * edge * ((x / PERIOD) * std::f32::consts::TAU - phase).sin()
}

/// Ses gücünü yumuşatır: çabuk yükselir, yavaş iner.
pub fn smooth_level(prev: f32, peak: f32, dt: f32) -> f32 {
    let rate = if peak > prev { 14.0 } else { 4.0 };
    prev + (peak - prev) * (1.0 - (-rate * dt).exp())
}

const CAPTION: u32 = 0x00C0_0000;
const THICKFRAME: u32 = 0x0004_0000;

/// Öndeki pencere tam ekran mı? Görev çubuğu otomatik gizliyken büyütülmüş
/// pencereler de ekranı kaplar, onları çerçevelerinden ayırırız.
pub fn is_fullscreen(win: [i32; 4], mon: [i32; 4], style: u32, class: &str) -> bool {
    const SHELL: [&str; 5] = [
        "Progman",
        "WorkerW",
        "Shell_TrayWnd",
        "XamlExplorerHostIslandWindow",
        "Windows.UI.Core.CoreWindow",
    ];
    let covers = win[0] <= mon[0] && win[1] <= mon[1] && win[2] >= mon[2] && win[3] >= mon[3];
    let framed = style & CAPTION == CAPTION || style & THICKFRAME != 0;
    covers && !framed && !SHELL.contains(&class)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn features_start_open_and_survive_saving() {
        assert!(Features::parse("renk=mavi").on(Feature::Discord));
        let off = Features::default().flipped(Feature::Clips).flipped(Feature::Mail);
        assert_eq!(Features::parse(&off.line()), off);
        assert_eq!(Features::parse("kapali=pano, pano ,bilinmeyen,mail"), off);
        assert!(!off.shows(Tab::Clips) && off.shows(Tab::Home) && off.shows(Tab::Look));
        assert!(off.needs_restart(Features::default()) && !off.flipped(Feature::Mail).needs_restart(Features::default()));
    }

    #[test]
    fn time_format() {
        assert_eq!(fmt_time(0.0), "0:00");
        assert_eq!(fmt_time(225.86), "3:45");
        assert_eq!(fmt_time(3725.0), "1:02:05");
        assert_eq!(fmt_time(-3.0), "0:00");
    }

    #[test]
    fn position_runs_only_while_playing() {
        let mut t = Track { pos: 10.0, dur: 60.0, rate: 1.0, playing: true, updated: 1_000, ..Default::default() };
        assert_eq!(t.position_at(1_000 + 50_000_000), 15.0);
        assert_eq!(t.position_at(1_000 + 9_000_000_000), 60.0);
        assert_eq!(t.position_at(0), 10.0);
        t.playing = false;
        assert_eq!(t.position_at(1_000 + 50_000_000), 10.0);
    }

    #[test]
    fn source_names() {
        assert_eq!(app_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "Spotify");
        assert_eq!(app_name("Brave"), "Brave");
        assert_eq!(app_name("chrome.exe"), "Chrome");
        assert_eq!(app_name(""), "");
    }

    #[test]
    fn paused_player_stays_until_another_plays() {
        let s = |a, b| [("spotify".to_string(), a), ("brave".to_string(), b)];
        // Spotify durduruldu, Windows Brave'e geçti: Spotify'da kal.
        assert_eq!(pick_session(&s(false, false), Some("spotify"), Some("brave")), Some(0));
        assert_eq!(pick_session(&s(false, true), Some("spotify"), Some("brave")), Some(1));
        assert_eq!(pick_session(&s(true, true), Some("spotify"), Some("brave")), Some(0));
        assert_eq!(pick_session(&s(false, false), None, Some("brave")), Some(1));
        assert_eq!(pick_session(&s(false, false), Some("kapandi"), None), Some(0));
        assert_eq!(pick_session(&[], Some("spotify"), None), None);
    }

    #[test]
    fn wave_is_flat_at_ends_and_bounded() {
        for phase in [0.0, 1.0, 4.0] {
            assert_eq!(wave_y(0.0, 200.0, phase, 5.0), 0.0);
            assert_eq!(wave_y(200.0, 200.0, phase, 5.0), 0.0);
            assert!((0..200).all(|x| wave_y(x as f32, 200.0, phase, 5.0).abs() <= 5.0));
        }
        assert!((0..200).all(|x| wave_y(x as f32, 200.0, 1.0, 0.0) == 0.0));
    }

    #[test]
    fn level_rises_faster_than_it_falls() {
        let up = smooth_level(0.0, 1.0, 0.016);
        let down = 1.0 - smooth_level(1.0, 0.0, 0.016);
        assert!(up > down && up < 1.0 && down > 0.0);
    }

    #[test]
    fn theme_survives_save_and_bad_files() {
        for t in Theme::ALL {
            assert_eq!(parse_theme(&format!("renk={}\n", t.name())), t);
            assert!(t.color(0.4).iter().all(|c| (0.0..=1.0).contains(c)));
        }
        assert_eq!(parse_theme("bozuk dosya"), Theme::Blue);
        assert_eq!(parse_theme("renk=siyah"), Theme::Blue);
    }

    #[test]
    fn song_volume_belongs_to_its_app() {
        let mix = |name: &str| Mix { key: key_of(name), name: name.into(), ..Default::default() };
        let mixer = [mix("Brave"), mix("Msedge"), mix("Spotify")];
        let find = |s: &str| {
            let t = Track { source: s.into(), ..Default::default() };
            song_mix(&mixer, Some(&t)).map(|m| m.name.clone())
        };
        assert_eq!(find("Spotify").as_deref(), Some("Spotify"));
        assert_eq!(find("MSEdge").as_deref(), Some("Msedge"));
        assert_eq!(find("Bilinmeyen"), None);
        assert!(song_mix(&mixer, None).is_none());
    }

    #[test]
    fn battery_rules() {
        let b = |percent, charging| Battery { name: "x".into(), kind: BatteryKind::Other, percent, charging };
        assert!(low_battery(&[b(20, false), b(5, true)]).is_none());
        assert_eq!(low_battery(&[b(19, false), b(7, false)]).unwrap().percent, 7);
        assert_eq!(battery_kind("HUAWEI FreeBuds 6i"), BatteryKind::Headphones);
    }

    #[test]
    fn bluetooth_address_from_device_id() {
        let id = r"BTHENUM\{0000111E-0000-1000-8000-00805F9B34FB}_LOCALMFG&000A\8&33032C22&0&0123456789AB_C00000000";
        assert_eq!(address_in(id), Some(0x0123456789AB));
        assert_eq!(address_in(r"BTHENUM\{0000111E-0000-1000-8000-00805F9B34FB}"), None);
    }

    #[test]
    fn skin_and_wallpaper_color() {
        assert_eq!(parse_skin("renk=mor\ntema=cam\n"), Skin::Glass);
        assert_eq!(parse_skin("renk=mor"), Skin::Dark);
        // Üç gri nokta ve bir canlı mavi: sonuç maviye yakın.
        let c = main_color(&[90, 90, 90, 255, 90, 90, 90, 255, 90, 90, 90, 255, 240, 60, 20, 255]);
        assert!(c[2] > 0.8 && c[0] < 0.2, "{c:?}");
    }

    #[test]
    fn chosen_player_stays_until_another_starts() {
        let l = |a, b| vec![("spotify".to_string(), a), ("brave".to_string(), b)];
        assert!(keep_pin("spotify", &l(false, true), &l(false, true)), "arkada çalan Brave seçimi bozmaz");
        assert!(!keep_pin("spotify", &l(false, false), &l(false, true)), "yeni başlayan öne geçer");
        assert!(!keep_pin("vlc", &l(false, false), &l(false, false)), "kapanan oynatıcı kalmaz");
    }

    #[test]
    fn search_folds_turkish() {
        let f = |s: &str| {
            let mut out = Vec::new();
            fold_into(s.as_bytes(), &mut out);
            String::from_utf8(out).unwrap()
        };
        assert_eq!(f("ÇİZIM Ağış Öü.PDF"), "cizim agis ou.pdf");
        let s = |n: &str, q: &str| score(n.as_bytes(), &words(q), false, false);
        assert!(s("rapor.pdf", "rapor") > s("eski rapor.pdf", "rapor"));
        assert!(s("eski rapor.pdf", "rapor") > s("xrapor.pdf", "rapor"));
        assert!(s("rapor.pdf", "rapor") > s("rapor.dll", "rapor"));
        assert_eq!(s("rapor.pdf", "rapor yok"), None);
        let folder = score(b"blender", &words("blender"), true, false);
        assert!(s("blender.exe", "blender") > folder);
        assert!(s("blender.exe", "blend") > s("blend.cs", "blend"));
    }

    #[test]
    fn quiet_music_still_moves() {
        let mut loud = 0.0;
        assert_eq!(relative_level(0.1, &mut loud, 0.03), 1.0);
        assert!((relative_level(0.05, &mut loud, 0.03) - 0.5).abs() < 0.01);
        assert_eq!(relative_level(0.0, &mut loud, 0.03), 0.0);
        // Sessizlikteki hışırtı müzik sayılmaz.
        assert!(relative_level(0.001, &mut 0.0, 0.03) < 0.1);
    }

    #[test]
    fn effects_and_cover_colors() {
        assert_eq!(parse_effect("renk=mor\narka=yildiz\n"), Effect::Stars);
        assert_eq!(parse_effect("renk=mor"), Effect::Cover);
        // Üstü kırmızı, altı beyaz bir kapak: beyaz yazı okunacak kadar koyulaşır.
        let px: Vec<u8> = [[0, 0, 255, 255]; 8].into_iter().chain([[255; 4]; 8]).flatten().collect();
        let [top, bottom] = cover_tones(&px);
        assert!(top[0] > 0.9 && top[1] < 0.1, "{top:?}");
        assert!(bottom.iter().all(|c| (c - 0.40).abs() < 0.01), "{bottom:?}");
    }

    #[test]
    fn scrolling() {
        assert_eq!(scroll_thumb(6, 6, 0), None);
        let (at, size) = scroll_thumb(12, 6, 6).unwrap();
        assert!((at + size - 1.0).abs() < 1e-6 && (size - 0.5).abs() < 1e-6);
        assert_eq!(scroll_thumb(12, 6, 99), scroll_thumb(12, 6, 6));
        assert_eq!(last_scroll(3, 6), 0);
    }

    #[test]
    fn clipboard_text_kinds() {
        assert_eq!(text_kind(" #FF0000 "), TextKind::Color([1.0, 0.0, 0.0]));
        assert_eq!(text_kind("#çöğüşı"), TextKind::Plain);
        assert_eq!(text_kind("https://a.com/b"), TextKind::Link);
        assert_eq!(text_kind("https://a.com bak"), TextKind::Plain);
        assert_eq!(one_line("  bir\n\t iki "), "bir iki");
        assert_eq!((ago(5), ago(130), ago(7300)), ("şimdi".into(), "2 dk".into(), "2 sa".into()));
    }

    #[test]
    fn memory_text() {
        assert_eq!(fmt_mem(613 << 20), "613 MB");
        assert_eq!(fmt_mem(3460 << 20), "3,4 GB");
    }

    #[test]
    fn closed_apps_stay_visible() {
        let app = |name: &str, mem, closed| AppRow { name: name.into(), mem, closed, ..Default::default() };
        let all = sort_apps(vec![app("a", 1, false), app("b", 3, false), app("c", 2, false)], vec![app("d", 0, true)]);
        let names = |n| visible_apps(&all, n, 0).iter().map(|a| a.name.as_str()).collect::<String>();
        assert_eq!(names(3), "bcd");
        assert_eq!(names(9), "bcad");
        assert_eq!(names(1), "d");
        let scrolled = |at| visible_apps(&all, 3, at).iter().map(|a| a.name.as_str()).collect::<String>();
        assert_eq!((scrolled(1), scrolled(50)), ("cad".into(), "cad".into()));
    }

    #[test]
    fn keys_ignore_case_and_differ() {
        assert_eq!(key_of("C:\\A\\Brave.exe"), key_of("c:\\a\\brave.EXE"));
        assert_ne!(key_of("a"), key_of("b"));
    }

    #[test]
    fn maximized_is_not_fullscreen() {
        let mon = [0, 0, 1920, 1080];
        assert!(is_fullscreen(mon, mon, 0x9000_0000, "GHOST_WindowClass"));
        assert!(!is_fullscreen([-8, -8, 1928, 1088], mon, 0x15CF_0000, "Chrome_WidgetWin_1"));
        assert!(!is_fullscreen(mon, mon, 0x9000_0000, "WorkerW"));
        assert!(!is_fullscreen([100, 0, 1920, 1080], mon, 0x9000_0000, "x"));
    }

    #[test]
    fn shapes_fit_window_and_top_edge_counts() {
        for m in [Mode::Line, Mode::Strip, Mode::Panel] {
            let s = m.shape(ROWS);
            assert!(s.left() >= 0.0 && s.y + s.h <= WIN_H);
            assert!(s.contains(WIN_W / 2.0, 0.0));
            assert!(!s.contains(WIN_W / 2.0, s.y + s.h));
        }
    }

    #[test]
    fn slider_fraction_is_clamped() {
        let r = Rect::new(10.0, 0.0, 100.0, 4.0);
        assert_eq!(r.fraction(60.0), 0.5);
        assert_eq!(r.fraction(-5.0), 0.0);
        assert_eq!(r.fraction(500.0), 1.0);
    }
}
