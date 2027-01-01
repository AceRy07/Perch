//! Dosya dönüştürücü. İşi FFmpeg yapar; bilgisayarda yoksa kurulumu önerilir.
//! Asıl dosyaya dokunulmaz, sonuç yanına yeni bir dosya olarak yazılır.

use crate::lang::t;
use crate::phone::{downloads, free_path};
use std::io::{BufRead, BufReader};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::*;
use windows::core::PCWSTR;

const HIDDEN_AND_POLITE: u32 = 0x0800_0000 | 0x0000_4000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Video,
    Audio,
    Image,
    Gif,
}

impl Kind {
    pub fn of(path: &str) -> Option<Self> {
        let ext = Path::new(path).extension()?.to_string_lossy().to_lowercase();
        match ext.as_str() {
            "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" | "m4v" | "flv" | "ts" | "mpg" | "mpeg" | "3gp" => {
                Some(Kind::Video)
            }
            "mp3" | "wav" | "m4a" | "aac" | "ogg" | "opus" | "flac" | "wma" => Some(Kind::Audio),
            "jpg" | "jpeg" | "png" | "webp" | "bmp" | "tif" | "tiff" | "avif" => Some(Kind::Image),
            "gif" => Some(Kind::Gif),
            _ => None,
        }
    }

    pub fn recipes(self) -> &'static [Recipe] {
        use Recipe::*;
        match self {
            Kind::Video => &[Mp3, Gif, Small, Shorts, TenMb, Mp4, Mute, Wav, Frame],
            Kind::Audio => &[Mp3, Wav, M4a, Ogg, Flac, SmallAudio],
            Kind::Image => &[Jpg, Png, Webp, Half, Ico],
            Kind::Gif => &[Mp4, HalfGif, Png],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Recipe {
    Mp4,
    Small,
    Shorts,
    /// Discord gibi yerlerin sınırı.
    TenMb,
    Mute,
    Gif,
    HalfGif,
    Frame,
    Mp3,
    Wav,
    M4a,
    Ogg,
    Flac,
    SmallAudio,
    Jpg,
    Png,
    Webp,
    Half,
    Ico,
}

impl Recipe {
    pub fn title(self) -> &'static str {
        match self {
            Recipe::Mp4 => "MP4",
            Recipe::Small => t("Küçült (720p)"),
            Recipe::Shorts => t("Shorts boyutu"),
            Recipe::TenMb => t("10 MB altı"),
            Recipe::Mute => t("Sesini kaldır"),
            Recipe::Gif => "GIF",
            Recipe::HalfGif | Recipe::Half => t("Yarı boyut"),
            Recipe::Frame => t("İlk kare (JPG)"),
            Recipe::Mp3 => "MP3",
            Recipe::Wav => "WAV",
            Recipe::M4a => "M4A",
            Recipe::Ogg => "OGG",
            Recipe::Flac => "FLAC",
            Recipe::SmallAudio => t("Küçült (96 kbps)"),
            Recipe::Jpg => "JPG",
            Recipe::Png => "PNG",
            Recipe::Webp => "WebP",
            Recipe::Ico => t("Simge (ICO)"),
        }
    }

    /// Dosya adına eklenen söz ve uzantı.
    fn output(self, kind: Kind, ext: &str) -> (&'static str, String) {
        let (word, ext) = match self {
            Recipe::Mp4 => ("", "mp4"),
            Recipe::Small => (" 720p", "mp4"),
            Recipe::Shorts => (" shorts", "mp4"),
            Recipe::TenMb => (" 10MB", "mp4"),
            Recipe::Mute => (t(" sessiz"), "mp4"),
            Recipe::Gif => ("", "gif"),
            Recipe::HalfGif => (t(" küçük"), "gif"),
            Recipe::Frame | Recipe::Jpg => ("", "jpg"),
            Recipe::Mp3 => ("", "mp3"),
            Recipe::Wav => ("", "wav"),
            Recipe::M4a => ("", "m4a"),
            Recipe::Ogg => ("", "ogg"),
            Recipe::Flac => ("", "flac"),
            Recipe::SmallAudio => (t(" küçük"), "mp3"),
            Recipe::Png => ("", "png"),
            Recipe::Webp => ("", "webp"),
            Recipe::Half if kind == Kind::Image && ["png", "webp", "jpg", "jpeg"].contains(&ext) => (t(" küçük"), ext),
            Recipe::Half => (t(" küçük"), "png"),
            Recipe::Ico => ("", "ico"),
        };
        (word, ext.to_string())
    }

    /// `secs`: dosyanın süresi, resimde 0.
    fn args(self, secs: f64) -> Vec<String> {
        const VIDEO: &str = "-c:v libx264 -preset veryfast -crf 23 -pix_fmt yuv420p -movflags +faststart";
        const AAC: &str = "-c:a aac -b:a 160k";
        let list = match self {
            // Tek sayılı boyutu H.264 kabul etmez.
            Recipe::Mp4 => format!("-vf scale=trunc(iw/2)*2:trunc(ih/2)*2 {VIDEO} {AAC}"),
            Recipe::Small => {
                format!("-vf scale='if(gt(iw,ih),-2,min(720,trunc(iw/2)*2))':'if(gt(iw,ih),min(720,trunc(ih/2)*2),-2)' {VIDEO} -crf 26 {AAC}")
            }
            Recipe::Shorts => format!(
                "-filter_complex [0:v]split[a][b];[a]scale=270:480:force_original_aspect_ratio=increase,crop=270:480,\
                 gblur=8,scale=1080:1920,setsar=1[c];[b]scale=1080:1920:force_original_aspect_ratio=decrease[d];\
                 [c][d]overlay=(W-w)/2:(H-h)/2 {VIDEO} {AAC}"
            ),
            Recipe::TenMb => {
                // Biraz pay bırakılır; ses ve paketleme de yer tutar.
                let total = 9.4 * 8.0 * 1_048_576.0 / secs.max(1.0) / 1000.0;
                let audio = if total > 400.0 { 96.0 } else { 48.0 };
                let video = (total - audio).max(40.0);
                let side = if video > 1200.0 { 1080 } else if video > 500.0 { 720 } else { 480 };
                format!(
                    "-vf scale='min(iw,{side}*16/9)':'min(ih,{side}*16/9)':force_original_aspect_ratio=decrease:force_divisible_by=2 \
                     -c:v libx264 -preset medium -b:v {video:.0}k -maxrate {video:.0}k -bufsize {:.0}k -pix_fmt yuv420p \
                     -movflags +faststart -c:a aac -b:a {audio}k",
                    video * 2.0
                )
            }
            Recipe::Mute => "-c:v copy -an -movflags +faststart".into(),
            Recipe::Gif => gif("fps=12,scale='min(480,iw)':-1:flags=lanczos"),
            Recipe::HalfGif => gif("scale=iw/2:-1:flags=lanczos"),
            Recipe::Frame | Recipe::Jpg => "-frames:v 1 -update 1 -q:v 2".into(),
            Recipe::Mp3 => "-vn -c:a libmp3lame -b:a 192k".into(),
            Recipe::Wav => "-vn -c:a pcm_s16le".into(),
            Recipe::M4a => "-vn -c:a aac -b:a 192k".into(),
            Recipe::Ogg => "-vn -c:a libvorbis -q:a 6".into(),
            Recipe::Flac => "-vn -c:a flac".into(),
            Recipe::SmallAudio => "-vn -c:a libmp3lame -b:a 96k".into(),
            Recipe::Png => "-frames:v 1 -update 1".into(),
            Recipe::Webp => "-frames:v 1 -c:v libwebp -quality 85".into(),
            Recipe::Half => "-vf scale=iw/2:-1:flags=lanczos -frames:v 1 -update 1 -q:v 2".into(),
            Recipe::Ico => {
                "-vf scale=256:256:force_original_aspect_ratio=decrease:flags=lanczos,format=rgba,pad=256:256:(ow-iw)/2:(oh-ih)/2:color=black@0 -frames:v 1".into()
            }
        };
        list.split_whitespace().map(|a| a.replace('\'', "")).map(quote_commas).collect()
    }
}

fn gif(filter: &str) -> String {
    format!("-filter_complex [0:v]{filter},split[x][y];[x]palettegen=stats_mode=diff[p];[y][p]paletteuse=dither=bayer:bayer_scale=4 -loop 0")
}

/// Süzgeç işlevlerinin içindeki virgüller ayırıcı sayılmasın: min(480,iw).
fn quote_commas(arg: String) -> String {
    let mut depth = 0;
    let mut out = String::new();
    for c in arg.chars() {
        depth += (c == '(') as i32 - (c == ')') as i32;
        if c == ',' && depth > 0 {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    /// FFmpeg kurulu değil.
    Missing,
    /// Linkten indiren yt-dlp kurulu değil.
    NoDownloader,
    /// Panoda YouTube linki yok.
    NoLink,
    Running(u8),
    Done(String),
    Failed,
    Cancelled,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Status {
    pub file: String,
    pub recipe: Recipe,
    pub state: State,
}

/// Süren iş ve durdurma isteği.
#[derive(Default)]
struct Slot {
    child: Option<Child>,
    stop: bool,
    /// İndiriciler kendi alt programlarını açar, durdururken onlar da kapatılmalı.
    tree: bool,
}

pub struct Converter {
    tx: Sender<(String, Recipe)>,
    slot: Arc<Mutex<Slot>>,
}

impl Converter {
    pub fn start(publish: impl Fn(Status) + Send + 'static) -> Self {
        let (tx, rx) = channel::<(String, Recipe)>();
        let slot = Arc::new(Mutex::new(Slot::default()));
        let mine = slot.clone();
        let job = Job::new();
        std::thread::spawn(move || {
            for (file, recipe) in rx {
                {
                    let mut s = mine.lock().unwrap();
                    s.stop = false;
                    s.tree = youtube(&file).is_some();
                }
                let tell = |state| publish(Status { file: file.clone(), recipe, state });
                tell(State::Running(0));
                let progress = |p| tell(State::Running(p));
                let end = match youtube(&file) {
                    Some(link) => download(&link, recipe, &mine, job.as_ref(), &progress),
                    None => run(&file, recipe, &mine, job.as_ref(), &progress),
                };
                tell(end);
            }
        });
        Self { tx, slot }
    }

    pub fn convert(&self, file: String, recipe: Recipe) {
        let _ = self.tx.send((file, recipe));
    }

    pub fn cancel(&self) {
        let mut slot = self.slot.lock().unwrap();
        slot.stop = true;
        let tree = slot.tree;
        if let Some(c) = slot.child.as_mut() {
            if tree {
                let id = c.id().to_string();
                let mut kill = Command::new("taskkill");
                let _ = kill.args(["/T", "/F", "/PID", &id]).creation_flags(HIDDEN_AND_POLITE).status();
            }
            let _ = c.kill();
        }
    }
}

/// Bar nasıl kapanırsa kapansın, çökse bile, içindeki FFmpeg de kapanır.
struct Job(HANDLE);

impl Job {
    fn new() -> Option<Self> {
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        unsafe {
            let job = CreateJobObjectW(None, PCWSTR::null()).ok()?;
            let size = size_of_val(&info) as u32;
            let _ = SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const info).cast(), size);
            Some(Self(job))
        }
    }

    fn add(&self, child: &Child) {
        unsafe {
            let _ = AssignProcessToJobObject(self.0, HANDLE(child.as_raw_handle()));
        }
    }
}

unsafe impl Send for Job {}

/// PATH'teki veya Perch'in yanındaki ffmpeg.exe.
pub fn ffmpeg() -> Option<PathBuf> {
    program("ffmpeg.exe")
}

fn program(name: &str) -> Option<PathBuf> {
    let beside = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.to_path_buf()));
    let paths = std::env::var_os("PATH").unwrap_or_default();
    // Yeni kurulan programı, açık olan bar eski PATH'le de bulsun.
    let winget = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join(r"Microsoft\WinGet"));
    let links = winget.as_ref().map(|w| w.join("Links"));
    // Windows kısayol kurmaya izin vermediyse program yalnızca kendi paket klasöründe durur.
    let packages = winget.and_then(|w| std::fs::read_dir(w.join("Packages")).ok()).into_iter().flatten().flatten().map(|e| e.path());
    let known = beside.into_iter().chain(std::env::split_paths(&paths)).chain(links);
    known.chain(packages).map(|d| d.join(name)).find(|p| p.is_file())
}

/// Windows'un paket yöneticisini, ne yaptığı görünsün diye kendi penceresinde açar.
pub fn install_ffmpeg() {
    winget("Gyan.FFmpeg");
}

pub fn install_downloader() {
    winget("yt-dlp.yt-dlp");
}

fn winget(id: &str) {
    const NEW_CONSOLE: u32 = 0x10;
    let args = ["install", "--id", id, "-e", "--source", "winget"];
    let _ = Command::new("winget").args(args).creation_flags(NEW_CONSOLE).spawn();
}

fn command(exe: &Path) -> Command {
    let mut c = Command::new(exe);
    c.creation_flags(HIDDEN_AND_POLITE).stdin(Stdio::null()).arg("-hide_banner");
    c
}

/// Yalnızca tek bir YouTube adresi kabul edilir: boşluksuz ve bilinen bir siteden.
pub fn youtube(text: &str) -> Option<String> {
    let link = text.trim();
    let rest = link.strip_prefix("https://").or_else(|| link.strip_prefix("http://")).unwrap_or(link);
    let (host, path) = rest.split_once('/')?;
    let host = host.to_ascii_lowercase();
    let host = host.strip_prefix("www.").or_else(|| host.strip_prefix("m.")).unwrap_or(&host);
    let known = ["youtube.com", "music.youtube.com", "youtu.be"].contains(&host);
    let clean = !path.is_empty() && !link.chars().any(|c| c.is_whitespace() || c.is_control());
    (known && clean).then(|| format!("https://{rest}"))
}

/// yt-dlp ile İndirilenler\Perch'e indirir. Yarım parçalar geçici klasörde kalır.
fn download(link: &str, recipe: Recipe, slot: &Mutex<Slot>, job: Option<&Job>, progress: &dyn Fn(u8)) -> State {
    let Some(ffmpeg) = ffmpeg() else { return State::Missing };
    let Some(exe) = program("yt-dlp.exe") else { return State::NoDownloader };
    let folder = downloads().join("Perch");
    let parts = std::env::temp_dir().join(format!("perch-indir-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&folder);
    let mut c = Command::new(exe);
    c.creation_flags(HIDDEN_AND_POLITE).stdin(Stdio::null());
    c.args(["--ignore-config", "--no-playlist", "--newline", "--progress", "--encoding", "utf-8"]);
    c.args(["--progress-template", "download:P %(progress._percent_str)s", "--print", "after_move:F %(filepath)s"]);
    c.args(["-o", "%(title).100B [%(id)s].%(ext)s"]);
    c.arg("--ffmpeg-location").arg(&ffmpeg);
    // Yeni kurulduysa barın eski PATH'inde yoktur, yeri açıkça söylenir.
    if let Some(deno) = program("deno.exe") {
        c.arg("--js-runtimes").arg(format!("deno:{}", deno.display()));
    }
    c.arg("-P").arg(&folder).arg("-P").arg(format!("temp:{}", parts.display()));
    if recipe == Recipe::Mp3 {
        c.args(["-x", "--audio-format", "mp3", "--audio-quality", "192K"]);
    } else {
        // Her yerde açılsın diye 1080p'ye kadar H.264 ve AAC seçilir.
        c.args(["-S", "res:1080,vcodec:h264,acodec:aac", "--merge-output-format", "mp4", "--remux-video", "mp4"]);
    }
    c.arg("--").arg(link);
    let end = fetch(c, slot, job, progress);
    // Kendi açtığımız geçici klasör.
    let _ = std::fs::remove_dir_all(&parts);
    end
}

fn fetch(mut c: Command, slot: &Mutex<Slot>, job: Option<&Job>, progress: &dyn Fn(u8)) -> State {
    let Ok(mut child) = c.stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { return State::Failed };
    if let Some(j) = job {
        j.add(&child);
    }
    let Some(out) = child.stdout.take() else { return State::Failed };
    {
        let mut s = slot.lock().unwrap();
        if s.stop {
            let _ = child.kill();
        }
        s.child = Some(child);
    }
    let mut file = String::new();
    let mut last = 0;
    for line in BufReader::new(out).split(b'\n').map_while(Result::ok) {
        let line = String::from_utf8_lossy(&line);
        let line = line.trim_end();
        if let Some(path) = line.strip_prefix("F ") {
            file = path.to_string();
        } else if let Some(p) = percent_of(line)
            && p != last
        {
            last = p;
            progress(p);
        }
    }
    let (ended, stopped) = {
        let mut s = slot.lock().unwrap();
        (s.child.take(), s.stop)
    };
    let ok = ended.and_then(|mut c| c.wait().ok()).is_some_and(|s| s.success());
    if stopped {
        State::Cancelled
    } else if ok && Path::new(&file).is_file() {
        State::Done(file)
    } else {
        State::Failed
    }
}

/// "P  45.2%" satırındaki yüzde; bitti demek için dosyanın kendisi beklenir.
fn percent_of(line: &str) -> Option<u8> {
    let number = line.strip_prefix("P ")?.trim().strip_suffix('%')?;
    Some(number.parse::<f32>().ok()?.clamp(0.0, 99.0) as u8)
}

/// "Duration: 00:01:02.50" satırından saniye.
fn duration(line: &str) -> Option<f64> {
    let clock = line.split("Duration: ").nth(1)?.split(',').next()?;
    Some(clock.split(':').filter_map(|p| p.trim().parse::<f64>().ok()).fold(0.0, |s, p| s * 60.0 + p))
}

/// FFmpeg'i açar ve bitmesini bekler; Durdur her an keser. Açılması birkaç
/// saniye sürebildiği için süre, ayrıca sorulmaz, aynı çalışmadan okunur.
/// Başarı, durdurulma, yazdıkları ve dosyanın süresi döner.
fn launch(
    mut c: Command,
    slot: &Mutex<Slot>,
    job: Option<&Job>,
    progress: &dyn Fn(u8),
) -> Option<(bool, bool, String, f64)> {
    let mut child = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ok()?;
    if let Some(j) = job {
        j.add(&child);
    }
    let (out, err) = (child.stdout.take()?, child.stderr.take()?);
    let secs = Arc::new(Mutex::new(0.0));
    let found = secs.clone();
    let notes = std::thread::spawn(move || {
        let mut text = String::new();
        // Dosya adları UTF-8 olmayabilir, satır bu yüzden bayt olarak okunur.
        for line in BufReader::new(err).split(b'\n').map_while(Result::ok) {
            let line = String::from_utf8_lossy(&line);
            let mut s = found.lock().unwrap();
            if *s == 0.0 {
                *s = duration(&line).unwrap_or(0.0);
            }
            text += &line;
            text.push('\n');
        }
        text
    });
    {
        let mut s = slot.lock().unwrap();
        // Başlamadan önce durdurulduysa.
        if s.stop {
            let _ = child.kill();
        }
        s.child = Some(child);
    }
    for line in BufReader::new(out).lines().map_while(Result::ok) {
        let total = *secs.lock().unwrap();
        if let Some(us) = line.strip_prefix("out_time_us=").and_then(|v| v.parse::<f64>().ok())
            && total > 0.0
        {
            progress((us / 1e6 / total * 100.0).clamp(0.0, 99.0) as u8);
        }
    }
    let (ended, stopped) = {
        let mut s = slot.lock().unwrap();
        (s.child.take(), s.stop)
    };
    let ok = ended.and_then(|mut c| c.wait().ok()).is_some_and(|s| s.success());
    let text = notes.join().unwrap_or_default();
    let secs = *secs.lock().unwrap();
    Some((ok, stopped, text, secs))
}

fn run(file: &str, recipe: Recipe, slot: &Mutex<Slot>, job: Option<&Job>, progress: &dyn Fn(u8)) -> State {
    let Some(exe) = ffmpeg() else { return State::Missing };
    let Some(kind) = Kind::of(file) else { return State::Failed };
    let source = Path::new(file);
    let ext = source.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let (word, ext) = recipe.output(kind, &ext);
    let name = format!("{}{word}.{ext}", source.file_stem().unwrap_or_default().to_string_lossy());
    // Yalnızca boyutu tutturmak için süre önceden gerekir.
    let mut secs = 0.0;
    if recipe == Recipe::TenMb {
        let mut c = command(&exe);
        c.args(["-i", file]);
        match launch(c, slot, job, &|_| {}) {
            Some((_, true, ..)) => return State::Cancelled,
            Some((_, _, _, s)) if s > 0.0 => secs = s,
            _ => return State::Failed,
        }
    }
    // Kaynağın klasörüne yazılamıyorsa İndirilenler'e.
    let beside = source.with_file_name(&name);
    for target in [free_path(&beside), free_path(&downloads().join("Perch").join(&name))] {
        let _ = target.parent().map(std::fs::create_dir_all);
        let mut c = command(&exe);
        c.args(["-n", "-nostats", "-progress", "pipe:1", "-i", file]).args(recipe.args(secs)).arg(&target);
        let Some((ok, stopped, text, _)) = launch(c, slot, job, progress) else { return State::Failed };
        if ok && target.metadata().is_ok_and(|m| m.len() > 0) {
            return State::Done(target.to_string_lossy().into_owned());
        }
        // Yarım kalan, bizim yazdığımız dosya.
        let _ = std::fs::remove_file(&target);
        if stopped {
            return State::Cancelled;
        }
        if text.contains("Permission denied") {
            continue;
        }
        return State::Failed;
    }
    State::Failed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_youtube_links_are_downloaded() {
        assert_eq!(youtube(" https://youtu.be/abc123\n"), Some("https://youtu.be/abc123".into()));
        assert_eq!(youtube("www.youtube.com/watch?v=a&t=5"), Some("https://www.youtube.com/watch?v=a&t=5".into()));
        assert!(youtube("https://music.youtube.com/watch?v=a").is_some());
        for no in ["https://example.com/youtube.com/a", "https://youtube.com.evil.io/a", "--exec calc", "youtu.be/a b", "https://youtube.com/", "merhaba"] {
            assert_eq!(youtube(no), None, "{no}");
        }
        assert_eq!((percent_of("P  45.2%"), percent_of("P 100%"), percent_of("[ffmpeg] x")), (Some(45), Some(99), None));
    }

    /// Kurulu yt-dlp'nin barın verdiği seçenekleri tanıdığını dener, hiçbir şey indirmez:
    /// cargo test araclar -- --ignored
    #[test]
    #[ignore]
    fn araclar_bulunur() {
        assert!(ffmpeg().is_some() && program("yt-dlp.exe").is_some() && program("deno.exe").is_some());
    }

    #[test]
    fn kinds_and_arguments() {
        assert_eq!(Kind::of(r"C:\a\Film.MP4"), Some(Kind::Video));
        assert_eq!((Kind::of("a.txt"), Kind::of("a")), (None, None));
        assert_eq!(quote_commas("a=min(480,iw),b=2".into()), r"a=min(480\,iw),b=2");
        assert_eq!(duration("  Duration: 00:01:02.50, start: 0.0"), Some(62.5));
        assert_eq!((duration("  Duration: N/A, bitrate"), duration("x")), (Some(0.0), None));
        let all = [Kind::Video, Kind::Audio, Kind::Image, Kind::Gif];
        assert!(all.iter().flat_map(|k| k.recipes()).all(|r| !r.args(60.0).is_empty()));
    }

    /// Bütün dönüşümleri küçük, kendi ürettiği dosyalarla dener. FFmpeg ister:
    /// cargo test donustur -- --ignored --nocapture
    #[test]
    #[ignore]
    fn donustur_hepsini() {
        let exe = ffmpeg().expect("ffmpeg yok");
        let dir = std::env::temp_dir().join(format!("perch çevir {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let make = |name: &str, args: &str| {
            let out = dir.join(name);
            let ok = command(&exe).args(["-y", "-v", "error"]).args(args.split(' ')).arg(&out).status().unwrap();
            assert!(ok.success(), "{name}");
            out.to_string_lossy().into_owned()
        };
        let sound = "-f lavfi -i sine=440:d=3";
        let files = [
            make("örnek video.mov", &format!("-f lavfi -i testsrc2=s=641x361:r=25:d=3 {sound} -pix_fmt yuv444p")),
            make("ses.wav", sound),
            make("resim.png", "-f lavfi -i testsrc2=s=301x201 -frames:v 1"),
            make("hareketli.gif", "-f lavfi -i testsrc2=s=200x100:r=10:d=2"),
        ];
        let mut bad = Vec::new();
        for file in &files {
            for recipe in Kind::of(file).unwrap().recipes() {
                let end = run(file, *recipe, &Mutex::default(), None, &|_| {});
                let State::Done(out) = &end else {
                    bad.push(format!("{file} {recipe:?} {end:?}"));
                    continue;
                };
                assert!(files.contains(file) && out != file, "asıl dosyaya dokunulmaz");
                println!("{recipe:?}: {} {}", crate::phone::file_name(out), std::fs::metadata(out).unwrap().len());
            }
        }
        // Başlamadan ve ortasında durdurma: ikisi de yarım dosya bırakmaz.
        let long = make("uzun.mp4", "-f lavfi -i testsrc2=s=1280x720:r=30:d=60 -preset ultrafast");
        for wait in [0, 60, 1500] {
            let slot = Mutex::new(Slot { child: None, stop: wait == 0, tree: false });
            let end = std::thread::scope(|s| {
                let work = s.spawn(|| run(&long, Recipe::Shorts, &slot, Job::new().as_ref(), &|_| {}));
                std::thread::sleep(std::time::Duration::from_millis(wait));
                let mut now = slot.lock().unwrap();
                now.stop = true;
                now.child.as_mut().map(|c| c.kill());
                drop(now);
                work.join().unwrap()
            });
            assert_eq!(end, State::Cancelled, "{wait}");
            assert!(!dir.join("uzun shorts.mp4").exists(), "{wait}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
