//! Arama: uygulamalar, Windows ayarları ve bütün diskler. Kendi iş
//! parçacığında çalışır, internete hiçbir şey göndermez.

use crate::index::{self, Fresh, Index};
use crate::lang::t;
use crate::logic::{app_name, fold_into, score, words};
use crate::settings::data_file;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, PWSTR, Result, w};

const INDEX: &str = "dizin.bin";
const RECENT: &str = "son-acilan.txt";
const RECENTS: usize = 10;
const KEEP: usize = 40;
/// Arama kapandıktan sonra liste bu kadar bellekte kalır.
const LINGER: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Kind {
    #[default]
    File,
    Folder,
    App,
    Setting,
    /// Açık pencere; yalnızca pencere listesinden gelir.
    Window(isize),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Item {
    pub kind: Kind,
    pub name: String,
    /// Dosyanın yolu, uygulamanın kimliği veya ayarın adresi.
    pub target: String,
}

#[derive(Clone, Debug, Default)]
pub struct Results {
    pub query: String,
    pub items: Vec<Item>,
    pub total: usize,
    /// Listedeki dosya sayısı; ilk tarama bitmediyse yok.
    pub files: Option<usize>,
    pub millis: f32,
    /// Arama iş parçacığı cevap verdi mi.
    pub ready: bool,
}

pub enum Cmd {
    Open,
    Query(String),
    Close,
    /// `folder`: dosyanın kendisini değil, klasörünü aç.
    Launch { item: Item, folder: bool },
    Scanned,
}

pub(crate) struct App {
    item: Item,
    folded: Vec<u8>,
}

/// Ayar sayfaları ve onları bulduran sözcükler.
pub const SETTINGS: [(&str, &str, &str); 24] = [
    ("Bluetooth ve cihazlar", "ms-settings:bluetooth", "bluetooth kulaklik mouse fare cihaz"),
    ("Wi-Fi", "ms-settings:network-wifi", "wifi internet kablosuz ag"),
    ("Ağ ve internet", "ms-settings:network", "ag internet network ethernet vpn"),
    ("Ses", "ms-settings:sound", "ses sound mikrofon hoparlor"),
    ("Ekran", "ms-settings:display", "ekran display cozunurluk parlaklik monitor"),
    ("Gece ışığı", "ms-settings:nightlight", "gece isigi night light"),
    ("Windows Update", "ms-settings:windowsupdate", "windows update guncelleme guncelle"),
    ("Yüklü uygulamalar", "ms-settings:appsfeatures", "yuklu uygulamalar kaldir program apps uninstall"),
    ("Başlangıç uygulamaları", "ms-settings:startupapps", "baslangic uygulamalari startup acilis"),
    ("Varsayılan uygulamalar", "ms-settings:defaultapps", "varsayilan uygulamalar default"),
    ("Depolama", "ms-settings:storagesense", "depolama storage disk yer temizlik"),
    ("Bildirimler", "ms-settings:notifications", "bildirimler notifications"),
    ("Güç ve pil", "ms-settings:powersleep", "guc pil uyku power sleep"),
    ("Kişiselleştirme", "ms-settings:personalization", "kisisellestirme tema personalization"),
    ("Arka plan", "ms-settings:personalization-background", "arka plan duvar kagidi wallpaper background"),
    ("Görev çubuğu", "ms-settings:taskbar", "gorev cubugu taskbar"),
    ("Fare", "ms-settings:mousetouchpad", "fare mouse hassasiyet"),
    ("Klavye", "ms-settings:keyboard", "klavye keyboard"),
    ("Dil ve bölge", "ms-settings:regionlanguage", "dil bolge language region"),
    ("Tarih ve saat", "ms-settings:dateandtime", "tarih saat date time"),
    ("Yazıcılar", "ms-settings:printers", "yazici yazicilar printer tarayici"),
    ("Oyun modu", "ms-settings:gaming-gamemode", "oyun modu game"),
    ("Gizlilik ve güvenlik", "ms-settings:privacy", "gizlilik guvenlik privacy security"),
    ("Sistem hakkında", "ms-settings:about", "sistem hakkinda about bilgisayar adi ozellik"),
];

/// Arama kapalı: dizin okunmaz, klasörler izlenmez; gönderilen her şey boşa gider.
pub fn off() -> Sender<Cmd> {
    channel().0
}

pub fn start(publish: impl Fn(Results) + Send + 'static) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let me = tx.clone();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut w = Worker {
            tx: me,
            index: None,
            files: None,
            apps: Vec::new(),
            apps_at: None,
            fresh: Arc::default(),
            scanning: false,
            scanned_at: Instant::now(),
            query: String::new(),
            open: false,
            recent: load_recent(),
        };
        for d in index::drives() {
            index::watch(d, w.fresh.clone());
        }
        // Bar açıkken yeni dosyaları Windows haber verir. Kapalıyken eklenenler
        // için liste yarım günden eskiyse bilgisayar açılıp sakinleşince taranır.
        w.load_apps();
        let file = Some(data_file(INDEX)).filter(|f| Index::usable(f));
        let changed = file.and_then(|f| std::fs::metadata(f).ok()).and_then(|m| m.modified().ok());
        let age = changed.map(|t| t.elapsed().unwrap_or_default());
        match age {
            None => w.scan(Duration::ZERO),
            Some(a) if a > Duration::from_secs(12 * 3600) => w.scan(Duration::from_secs(60)),
            Some(_) => {}
        }
        w.run(&rx, &publish);
    });
    tx
}

struct Worker {
    tx: Sender<Cmd>,
    index: Option<Index>,
    files: Option<usize>,
    apps: Vec<App>,
    apps_at: Option<Instant>,
    fresh: Arc<Mutex<Fresh>>,
    scanning: bool,
    scanned_at: Instant,
    query: String,
    open: bool,
    recent: Vec<Item>,
}

impl Worker {
    fn run(&mut self, rx: &Receiver<Cmd>, publish: &impl Fn(Results)) {
        loop {
            let first = if self.index.is_some() && !self.open {
                match rx.recv_timeout(LINGER) {
                    Ok(c) => c,
                    Err(RecvTimeoutError::Timeout) => {
                        self.index = None;
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else {
                match rx.recv() {
                    Ok(c) => c,
                    Err(_) => return,
                }
            };
            // Hızlı yazarken yalnızca son hali ara.
            let mut answer = false;
            for cmd in std::iter::once(first).chain(rx.try_iter().collect::<Vec<_>>()) {
                match cmd {
                    Cmd::Open => {
                        self.open = true;
                        self.query.clear();
                        self.prepare();
                        answer = true;
                    }
                    Cmd::Query(q) => {
                        self.query = q;
                        answer = true;
                    }
                    Cmd::Close => {
                        self.open = false;
                        // Yeni kurulan programlar bir sonraki açılışa hazır olsun.
                        if self.apps_at.is_none_or(|t| t.elapsed() > Duration::from_secs(300)) {
                            self.load_apps();
                        }
                    }
                    Cmd::Launch { item, folder } => {
                        launch(&item, folder);
                        self.remember(item);
                    }
                    Cmd::Scanned => {
                        self.scanning = false;
                        self.scanned_at = Instant::now();
                        self.index = None;
                        if self.open {
                            self.prepare();
                            answer = true;
                        }
                    }
                }
            }
            if answer {
                publish(self.results());
            }
        }
    }

    /// Arama açılırken: liste belleğe, uygulamalar güncel hale.
    fn prepare(&mut self) {
        if self.index.is_none() {
            self.index = Index::load(&data_file(INDEX));
            self.files = self.index.as_ref().map(Index::len);
        }
        let old = self.scanned_at.elapsed() > Duration::from_secs(120);
        if old && self.fresh.lock().unwrap().stale {
            self.scan(Duration::ZERO);
        }
    }

    fn load_apps(&mut self) {
        self.apps = apps().unwrap_or_default();
        self.apps_at = Some(Instant::now());
    }

    fn scan(&mut self, wait: Duration) {
        if self.scanning {
            return;
        }
        self.scanning = true;
        let (tx, fresh) = (self.tx.clone(), self.fresh.clone());
        std::thread::spawn(move || {
            std::thread::sleep(wait);
            let before = {
                let mut f = fresh.lock().unwrap();
                f.stale = false;
                f.paths.len()
            };
            let saved = index::build(&index::drives()).save(&data_file(INDEX)).is_ok();
            if saved {
                // Taramadan önce eklenenler artık listede var.
                let mut f = fresh.lock().unwrap();
                let n = before.min(f.paths.len());
                f.paths.drain(..n);
            }
            let _ = tx.send(Cmd::Scanned);
        });
    }

    fn results(&self) -> Results {
        let started = Instant::now();
        let mut out = Results { query: self.query.clone(), files: self.files, ready: true, ..Default::default() };
        let words = words(&self.query);
        if words.is_empty() {
            out.items = self.recent.clone();
            return out;
        }
        let mut all: Vec<(i32, Item)> = Vec::new();
        for a in &self.apps {
            if let Some(s) = score(&a.folded, &words, false, false) {
                all.push((s + 500, a.item.clone()));
            }
        }
        let mut folded = Vec::new();
        for (name, target, keys) in SETTINGS {
            let name = t(name);
            fold_into(name.as_bytes(), &mut folded);
            if let Some(s) = score(&folded, &words, false, false).or_else(|| score(keys.as_bytes(), &words, false, false)) {
                all.push((s + 200, Item { kind: Kind::Setting, name: name.into(), target: target.into() }));
            }
        }
        let extra = all.len();
        // Tek harf milyonlarca dosyaya uyar; dosyalara ikinci harfte bakılır.
        let long = words.iter().any(|w| w.len() > 1);
        let index = self.index.as_ref().filter(|_| long);
        let (mut found, mut total) = index.map(|i| i.search(&self.query, KEEP * 2)).unwrap_or_default();
        for f in self.fresh.lock().unwrap().search(&self.query) {
            if !found.iter().any(|o| o.path == f.path) {
                total += 1;
                found.push(f);
            }
        }
        found.sort_by(|a, b| b.score.cmp(&a.score));
        let mut files = 0;
        let mut same: HashMap<String, i32> = HashMap::new();
        for f in found {
            // Silinmiş olanlar listede kalabilir, gösterme. Başlat menüsü kısayolu
            // zaten uygulama olarak var.
            let shortcut = extra > 0 && f.path.contains("\\Start Menu\\");
            if files < KEEP && !shortcut && std::fs::symlink_metadata(&f.path).is_ok() {
                files += 1;
                let name = f.path.rsplit('\\').next().unwrap_or(&f.path).to_string();
                // Aynı addan üçü yeter, kalanı sona gitsin.
                let n = same.entry(name.to_lowercase()).or_default();
                *n += 1;
                let score = if *n > 3 { f.score - 400 } else { f.score };
                all.push((score, Item { kind: if f.dir { Kind::Folder } else { Kind::File }, name, target: f.path }));
            }
        }
        all.sort_by(|a, b| b.0.cmp(&a.0));
        all.truncate(KEEP);
        out.items = all.into_iter().map(|i| i.1).collect();
        out.total = total + extra;
        out.millis = started.elapsed().as_secs_f32() * 1000.0;
        out
    }

    fn remember(&mut self, item: Item) {
        self.recent.retain(|r| r.target != item.target);
        self.recent.insert(0, item);
        self.recent.truncate(RECENTS);
        let line = |i: &Item| {
            let kind = match i.kind {
                Kind::Folder => "klasor",
                Kind::App => "uygulama",
                Kind::Setting => "ayar",
                _ => "dosya",
            };
            format!("{kind}\t{}\t{}\n", i.name, i.target)
        };
        let _ = std::fs::write(data_file(RECENT), self.recent.iter().map(line).collect::<String>());
    }
}

fn load_recent() -> Vec<Item> {
    let text = std::fs::read_to_string(data_file(RECENT)).unwrap_or_default();
    let item = |l: &str| {
        let mut p = l.splitn(3, '\t');
        let kind = match p.next()? {
            "klasor" => Kind::Folder,
            "uygulama" => Kind::App,
            "ayar" => Kind::Setting,
            _ => Kind::File,
        };
        Some(Item { kind, name: p.next()?.into(), target: p.next()?.into() })
    };
    text.lines().filter_map(item).take(RECENTS).collect()
}

/// Spotify gibi adresle açılan uygulamalar için; barı bekletmez.
pub fn open(target: &str) {
    crate::recorder::step("ac");
    let target = target.to_string();
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let target = HSTRING::from(target);
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            // Mağaza uygulamaları arka planda açılır; beklenmezse iş parçacığı
            // bitince açma işi de yarıda kalır.
            fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpVerb: w!("open"),
            lpFile: PCWSTR(target.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        let _ = ShellExecuteExW(&mut info);
    });
}

/// Arama kapalıyken de çalışsın diye kendi iş parçacığında açar.
pub fn start_item(item: Item) {
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        launch(&item, false);
    });
}

fn launch(item: &Item, folder: bool) {
    crate::recorder::step("baslat");
    unsafe {
        if folder && matches!(item.kind, Kind::File | Kind::Folder) {
            let mut id: *mut ITEMIDLIST = std::ptr::null_mut();
            if SHParseDisplayName(&HSTRING::from(&item.target), None, &mut id, 0, None).is_ok() {
                let _ = SHOpenFolderAndSelectItems(id, None, 0);
                ILFree(Some(id));
            }
            return;
        }
        // Programlar kendi klasöründe başlasın, yanlarındaki dosyaları bulsunlar.
        let dir = match item.kind {
            Kind::File => item.target.rsplit_once('\\').map_or("", |d| d.0),
            _ => "",
        };
        let target = HSTRING::from(&item.target);
        ShellExecuteW(None, w!("open"), &target, None, &HSTRING::from(dir), SW_SHOWNORMAL);
    }
}

/// Başlat menüsündeki her şey, mağaza uygulamaları dahil.
pub(crate) fn apps() -> Result<Vec<App>> {
    crate::recorder::step("liste");
    let mut out = Vec::new();
    unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None)?;
        let list: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut one = [None];
            let mut got = 0;
            if list.Next(&mut one, Some(&mut got)).is_err() || got == 0 {
                break;
            }
            let Some(item) = one[0].take() else { break };
            let (Ok(name), Ok(id)) =
                (item.GetDisplayName(SIGDN_NORMALDISPLAY), item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING))
            else {
                continue;
            };
            let (name, id) = (take(name), take(id));
            let mut folded = Vec::new();
            fold_into(name.as_bytes(), &mut folded);
            let item = Item { kind: Kind::App, name, target: format!("shell:AppsFolder\\{id}") };
            out.push(App { item, folded });
        }
    }
    Ok(out)
}

unsafe fn take(p: PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0.cast()));
        s
    }
}

/// Açık pencerelerden aramaya uyanlar, en uygunu başta.
pub fn windows_matching(desktops: &[crate::system::Desktop], query: &str) -> Vec<Item> {
    let words = words(query);
    if words.is_empty() {
        return Vec::new();
    }
    let mut name = Vec::new();
    let mut out = Vec::new();
    for w in desktops.iter().flat_map(|d| &d.windows) {
        fold_into(format!("{} {}", app_name(&w.path), w.title).as_bytes(), &mut name);
        if let Some(s) = score(&name, &words, false, false) {
            out.push((s, Item { kind: Kind::Window(w.hwnd), name: w.title.clone(), target: w.path.clone() }));
        }
    }
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out.into_iter().take(3).map(|i| i.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gerçek uygulama listesini okur, hiçbir şey açmaz.
    #[test]
    fn lists_installed_apps() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let t = Instant::now();
        let all = apps().unwrap();
        println!("{} uygulama, {:?}", all.len(), t.elapsed());
        assert!(all.len() > 10 && all.iter().all(|a| !a.item.name.is_empty()));
    }

    /// Hesap makinesini açar: cargo test adresle -- --ignored
    #[test]
    #[ignore]
    fn adresle_ac() {
        open("calculator:");
        std::thread::sleep(Duration::from_secs(4));
    }

    #[test]
    fn open_windows_are_found() {
        let win = |h, t: &str| crate::system::Win { hwnd: h, title: t.into(), path: r"C:\b\blender.exe".into() };
        let d = crate::system::Desktop { windows: vec![win(1, "Notlar"), win(2, "sahne")], ..Default::default() };
        let hit = windows_matching(std::slice::from_ref(&d), "blender sah");
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].kind, Kind::Window(2));
        assert!(windows_matching(&[d], "").is_empty());
    }
}
