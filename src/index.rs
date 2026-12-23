//! Bilgisayardaki bütün dosya adları. Diskler bir kez taranır, liste dosyada
//! durur ve yalnızca arama açıkken belleğe alınır.

use crate::logic::{fold_into, score, words};
use std::path::Path;
use std::sync::{Condvar, Mutex};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::*;
use windows::core::HSTRING;

const MAGIC: u64 = 0x5043_4241_5231_0002;
const NONE: u32 = PARENT;
const DIR: u32 = 1 << 31;
/// Sistem ve önbellek klasörleri: bulunur ama sona sıralanır.
const DEEP: u32 = 1 << 30;
const PARENT: u32 = DEEP - 1;

#[derive(Default)]
pub struct Index {
    names: Vec<u8>,
    /// Her adın `names` içindeki başlangıcı, sonda toplam boy.
    starts: Vec<u32>,
    /// Üst klasörün sırası ve iki işaret.
    parents: Vec<u32>,
    /// Son arama ve uyan kayıtlar; harf eklenince yalnızca bunlara bakılır.
    last: Mutex<(String, Vec<u32>)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub path: String,
    pub dir: bool,
    pub score: i32,
}

impl Index {
    pub fn len(&self) -> usize {
        self.parents.len()
    }

    fn add(&mut self, name: &str, parent: u32, flags: u32) -> u32 {
        if self.starts.is_empty() {
            self.starts.push(0);
        }
        self.names.extend_from_slice(name.as_bytes());
        self.starts.push(self.names.len() as u32);
        self.parents.push(parent | flags);
        self.parents.len() as u32 - 1
    }

    fn name(&self, i: usize) -> &[u8] {
        &self.names[self.starts[i] as usize..self.starts[i + 1] as usize]
    }

    pub fn path(&self, i: usize) -> String {
        let mut parts = vec![i];
        let mut at = i;
        while self.parents[at] & PARENT != NONE {
            at = (self.parents[at] & PARENT) as usize;
            parts.push(at);
        }
        let names: Vec<_> = parts.iter().rev().map(|p| String::from_utf8_lossy(self.name(*p))).collect();
        names.join("\\")
    }

    fn depth(&self, i: usize) -> i32 {
        let (mut at, mut n) = (i, 0);
        while self.parents[at] & PARENT != NONE {
            at = (self.parents[at] & PARENT) as usize;
            n += 1;
        }
        n
    }

    /// Dosya bu sürümün okuyabileceği türden mi.
    pub fn usable(path: &Path) -> bool {
        use std::io::Read;
        let mut head = [0; 8];
        std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut head)).is_ok() && u64::from_le_bytes(head) == MAGIC
    }

    /// En iyi `keep` sonuç ve toplam eşleşme sayısı.
    pub fn search(&self, query: &str, keep: usize) -> (Vec<Found>, usize) {
        let words = words(query);
        if words.is_empty() || self.len() == 0 {
            return (Vec::new(), 0);
        }
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).min(8);
        let mut last = self.last.lock().unwrap();
        let narrow = !last.0.is_empty() && query.starts_with(&last.0);
        let count = if narrow { last.1.len() } else { self.len() };
        let ids = narrow.then_some(&last.1[..]);
        let chunk = count.div_ceil(threads).max(1);
        let mut best: Vec<(i32, u32)> = Vec::new();
        let mut matched: Vec<u32> = Vec::new();
        std::thread::scope(|s| {
            let jobs: Vec<_> = (0..count)
                .step_by(chunk)
                .map(|from| {
                    let words = &words;
                    s.spawn(move || self.scan(words, ids, from..(from + chunk).min(count), keep))
                })
                .collect();
            for (b, n) in jobs.into_iter().flat_map(|j| j.join()) {
                best.extend(b);
                matched.extend(n);
            }
        });
        best.sort_unstable_by(|a, b| b.cmp(a));
        best.truncate(keep);
        let found = |(score, i): (i32, u32)| Found {
            path: self.path(i as usize),
            dir: self.parents[i as usize] & DIR != 0,
            score,
        };
        let total = matched.len();
        *last = (query.to_string(), matched);
        (best.into_iter().map(found).collect(), total)
    }

    /// `ids` verilirse `range` onun içindeki sıradır, yoksa doğrudan kayıtlar.
    fn scan(
        &self,
        words: &[Vec<u8>],
        ids: Option<&[u32]>,
        range: std::ops::Range<usize>,
        keep: usize,
    ) -> (Vec<(i32, u32)>, Vec<u32>) {
        let mut best: Vec<(i32, u32)> = Vec::with_capacity(keep * 4);
        let (mut matched, mut name) = (Vec::new(), Vec::with_capacity(260));
        for at in range {
            let i = ids.map_or(at, |l| l[at] as usize);
            let raw = self.name(i);
            // Her kelime ada sığmalı; kısa adlar daha bakılmadan elenir.
            if raw.len() < words[0].len() {
                continue;
            }
            fold_into(raw, &mut name);
            let flags = self.parents[i];
            let Some(s) = score(&name, words, flags & DIR != 0, flags & DEEP != 0) else { continue };
            matched.push(i as u32);
            // Aynı adda olanlardan kısa yollu olan önce: kullanıcının kendi klasörleri.
            best.push((s - self.depth(i) * 8, i as u32));
            if best.len() == keep * 4 {
                best.sort_unstable_by(|a, b| b.cmp(a));
                best.truncate(keep);
            }
        }
        (best, matched)
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        use std::io::Write;
        let temp = path.with_extension("yeni");
        let mut f = std::io::BufWriter::new(std::fs::File::create(&temp)?);
        for n in [MAGIC, self.parents.len() as u64, self.names.len() as u64] {
            f.write_all(&n.to_le_bytes())?;
        }
        for v in self.starts.iter().chain(&self.parents) {
            f.write_all(&v.to_le_bytes())?;
        }
        f.write_all(&self.names)?;
        f.into_inner()?.sync_all()?;
        std::fs::rename(temp, path)
    }

    /// Yarım kalmış veya bozuk dosya yok sayılır, yeniden taranır.
    pub fn load(path: &Path) -> Option<Self> {
        let mut data = std::fs::read(path).ok()?;
        let word = |at: usize| Some(u64::from_le_bytes(data.get(at..at + 8)?.try_into().ok()?) as usize);
        let (n, bytes) = (word(8)?, word(16)?);
        let head = 24 + (n + 1) * 4 + n * 4;
        if word(0)? as u64 != MAGIC || data.len() != head + bytes || n == 0 {
            return None;
        }
        let read = |from: usize, count: usize| -> Vec<u32> {
            data[from..from + count * 4].chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
        };
        let (starts, parents) = (read(24, n + 1), read(24 + (n + 1) * 4, n));
        let ordered = starts.windows(2).all(|w| w[0] <= w[1]) && starts[n] as usize == bytes;
        // Üst klasör her zaman önce gelir; bu, yol kurarken sonsuz döngüyü de önler.
        let sane = parents.iter().enumerate().all(|(i, p)| p & PARENT == NONE || ((p & PARENT) as usize) < i);
        if !ordered || !sane {
            return None;
        }
        data.drain(..head);
        data.shrink_to_fit();
        Some(Self { names: data, starts, parents, last: Mutex::default() })
    }
}

/// Sabit diskler: "C:", "D:".
pub fn drives() -> Vec<String> {
    const FIXED: u32 = 3;
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| format!("{}:", (b'A' + i) as char))
        .filter(|d| unsafe { GetDriveTypeW(&HSTRING::from(format!("{d}\\"))) } == FIXED)
        .collect()
}

/// Aramada işe yaramayan, sistemin kendi kopyaları.
fn skipped(name: &str, parent: &str) -> bool {
    const ALWAYS: [&str; 3] = ["$recycle.bin", "system volume information", "winsxs"];
    let n = name.to_ascii_lowercase();
    ALWAYS.contains(&n.as_str()) || (n == "servicing" && parent.to_ascii_lowercase().ends_with(":\\windows"))
}

pub fn is_deep(name: &str) -> bool {
    const DEEP_NAMES: [&str; 18] = [
        "windows",
        "programdata",
        "appdata",
        "node_modules",
        "program files",
        "program files (x86)",
        "__pycache__",
        "site-packages",
        "target",
        "cache",
        "library",
        "packages",
        "packagecache",
        "venv",
        "dist",
        // Telefonun Windows'a bağlanan klasörü.
        "crossdevice",
        "registry",
        "$windows.~bt",
    ];
    name.starts_with('.') || DEEP_NAMES.contains(&name.to_ascii_lowercase().as_str())
}

struct Work {
    index: Index,
    /// Bakılacak klasörler: yol, sıra, derin mi.
    queue: Vec<(String, u32, u32)>,
    busy: usize,
}

/// Bütün sabit diskleri baştan tarar.
pub fn build(roots: &[String]) -> Index {
    let mut index = Index::default();
    let queue = roots.iter().map(|r| (r.clone(), index.add(r, NONE, DIR), 0)).collect();
    let work = Mutex::new(Work { index, queue, busy: 0 });
    let wake = Condvar::new();
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                // Render veya oyun gibi işlerin önüne geçme.
                unsafe {
                    let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
                }
                walk(&work, &wake);
            });
        }
    });
    let mut index = work.into_inner().unwrap().index;
    index.names.shrink_to_fit();
    index.starts.shrink_to_fit();
    index.parents.shrink_to_fit();
    index
}

fn walk(work: &Mutex<Work>, wake: &Condvar) {
    let mut lock = work.lock().unwrap();
    loop {
        let Some((path, id, deep)) = lock.queue.pop() else {
            if lock.busy == 0 {
                wake.notify_all();
                return;
            }
            lock = wake.wait(lock).unwrap();
            continue;
        };
        lock.busy += 1;
        drop(lock);
        let entries = list(&path);
        lock = work.lock().unwrap();
        lock.busy -= 1;
        for (name, dir) in entries {
            if lock.index.names.len() + name.len() > u32::MAX as usize || lock.index.len() >= NONE as usize {
                break;
            }
            let deep = if dir && is_deep(&name) { DEEP } else { deep };
            let child = lock.index.add(&name, id, deep | if dir { DIR } else { 0 });
            if dir {
                lock.queue.push((format!("{path}\\{name}"), child, deep));
            }
        }
        wake.notify_all();
    }
}

/// Bir klasörün içi. Kısayol gibi davranan klasörlere girilmez, yoksa döngüye düşer.
fn list(path: &str) -> Vec<(String, bool)> {
    const LINK: u32 = 0x2000_0000;
    let mut out = Vec::new();
    let mut e = WIN32_FIND_DATAW::default();
    let pattern = HSTRING::from(format!("\\\\?\\{path}\\*"));
    unsafe {
        let data = (&raw mut e).cast();
        let first =
            FindFirstFileExW(&pattern, FindExInfoBasic, data, FindExSearchNameMatch, None, FIND_FIRST_EX_LARGE_FETCH);
        let Ok(h) = first else { return out };
        loop {
            let n = e.cFileName.iter().position(|c| *c == 0).unwrap_or(e.cFileName.len());
            let name = String::from_utf16_lossy(&e.cFileName[..n]);
            let has = |a: FILE_FLAGS_AND_ATTRIBUTES| e.dwFileAttributes & a.0 != 0;
            let dir = has(FILE_ATTRIBUTE_DIRECTORY);
            let link = has(FILE_ATTRIBUTE_REPARSE_POINT) && e.dwReserved0 & LINK != 0;
            if name != "." && name != ".." && !(dir && (link || skipped(&name, path))) {
                out.push((name, dir));
            }
            if FindNextFileW(h, &mut e).is_err() {
                break;
            }
        }
        let _ = FindClose(h);
    }
    out
}

/// Tarama sonrası eklenen dosyalar; Windows haber verir, biz yoklamayız.
#[derive(Default)]
pub struct Fresh {
    pub paths: Vec<(String, bool)>,
    /// Klasör taşındı veya çok fazla değişiklik oldu: yeniden taramak gerek.
    pub stale: bool,
}

impl Fresh {
    fn add(&mut self, path: String, dir: bool) {
        const MOST: usize = 5000;
        if self.paths.len() >= MOST {
            self.paths.drain(..MOST / 2);
            self.stale = true;
        }
        self.paths.push((path, dir));
    }

    pub fn search(&self, query: &str) -> Vec<Found> {
        let words = words(query);
        let mut name = Vec::new();
        let mut out: Vec<Found> = Vec::new();
        for (path, dir) in self.paths.iter().rev() {
            fold_into(path.rsplit('\\').next().unwrap_or(path).as_bytes(), &mut name);
            let deep = path.split('\\').rev().skip(1).any(is_deep);
            if let Some(score) = score(&name, &words, *dir, deep)
                && !out.iter().any(|f| f.path == *path)
            {
                out.push(Found { path: path.clone(), dir: *dir, score });
            }
        }
        out
    }
}

/// Bir diskteki yeni dosyaları izler. Kendi iş parçacığında, uyuyarak bekler.
pub fn watch(drive: String, fresh: std::sync::Arc<Mutex<Fresh>>) {
    std::thread::spawn(move || unsafe {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
        let root = HSTRING::from(format!("{drive}\\"));
        let access = FILE_LIST_DIRECTORY.0;
        let Ok(h) = CreateFileW(&root, access, share, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None) else {
            return;
        };
        let mut buf = vec![0u32; 16 * 1024];
        let names = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME;
        loop {
            let mut got = 0;
            let size = buf.len() as u32 * 4;
            if ReadDirectoryChangesW(h, buf.as_mut_ptr().cast(), size, true, names, Some(&mut got), None, None).is_err() {
                break;
            }
            let mut fresh = fresh.lock().unwrap();
            if got == 0 {
                fresh.stale = true;
                continue;
            }
            let mut at = 0usize;
            loop {
                let e = buf.as_ptr().cast::<u8>().add(at).cast::<FILE_NOTIFY_INFORMATION>();
                let len = (*e).FileNameLength as usize / 2;
                let name = std::slice::from_raw_parts((&raw const (*e).FileName).cast::<u16>(), len);
                if (*e).Action == FILE_ACTION_ADDED || (*e).Action == FILE_ACTION_RENAMED_NEW_NAME {
                    note(&mut fresh, &drive, &String::from_utf16_lossy(name), (*e).Action);
                }
                if (*e).NextEntryOffset == 0 {
                    break;
                }
                at += (*e).NextEntryOffset as usize;
            }
        }
        let _ = CloseHandle(h);
    });
}

fn note(fresh: &mut Fresh, drive: &str, name: &str, action: FILE_ACTION) {
    // Programların sürekli açıp sildiği geçici dosyalar listeyi doldurmasın.
    let lower = name.to_ascii_lowercase();
    if lower.contains("\\temp\\") || lower.contains("cache") || lower.starts_with("$recycle") || lower.ends_with(".tmp") {
        return;
    }
    let path = format!("{drive}\\{name}");
    let Ok(meta) = std::fs::symlink_metadata(&path) else { return };
    // Taşınan klasörün içindekiler haber verilmez.
    if meta.is_dir() && action == FILE_ACTION_RENAMED_NEW_NAME {
        fresh.stale = true;
    }
    fresh.add(path, meta.is_dir());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn sample() -> Index {
        let mut i = Index::default();
        let c = i.add("C:", NONE, DIR);
        let docs = i.add("Belgeler", c, DIR);
        i.add("Çizim Planı.pdf", docs, 0);
        i.add("sahne.blend", docs, 0);
        let app = i.add("AppData", c, DIR | DEEP);
        i.add("sahne.blend", app, DEEP);
        i
    }

    #[test]
    fn finds_and_ranks() {
        let i = sample();
        let paths = |q: &str| i.search(q, 9).0.into_iter().map(|f| f.path).collect::<Vec<_>>();
        assert_eq!(paths("cizim plani"), [r"C:\Belgeler\Çizim Planı.pdf"]);
        assert_eq!(paths("PLANI çiz"), [r"C:\Belgeler\Çizim Planı.pdf"]);
        assert_eq!(paths("sahne"), [r"C:\Belgeler\sahne.blend", r"C:\AppData\sahne.blend"]);
        assert_eq!(paths("sahne.bl").len(), 2, "harf eklenince önceki sonuçlardan süzülür");
        assert_eq!(paths("belge"), [r"C:\Belgeler"]);
        assert!(paths("yok").is_empty() && paths(" ").is_empty());
    }

    #[test]
    fn survives_disk_and_rejects_broken_files() {
        let file = std::env::temp_dir().join(format!("pcbar-dizin-{}.bin", std::process::id()));
        sample().save(&file).unwrap();
        let back = Index::load(&file).unwrap();
        assert_eq!(back.path(2), r"C:\Belgeler\Çizim Planı.pdf");
        let mut data = std::fs::read(&file).unwrap();
        data.pop();
        std::fs::write(&file, &data).unwrap();
        assert!(Index::load(&file).is_none());
        std::fs::remove_file(&file).unwrap();
    }

    /// Bütün bilgisayarı tarar: cargo test --release tara -- --ignored --nocapture
    #[test]
    #[ignore]
    fn tara_ve_olc() {
        let t = Instant::now();
        let i = build(&drives());
        println!("{:?}: {} kayıt, {:.1} sn", drives(), i.len(), t.elapsed().as_secs_f32());
        println!("bellek {:.1} MB", (i.names.len() + i.len() * 8) as f32 / 1048576.0);
        let file = std::env::temp_dir().join("pcbar-dizin-olcum.bin");
        i.save(&file).unwrap();
        let t = Instant::now();
        let i = Index::load(&file).unwrap();
        println!("dosyadan okuma {:?}", t.elapsed());
        std::fs::remove_file(&file).unwrap();
        for q in ["bl", "ble", "blend", "pcbar", "main rs", "fotoğraf", "zzzqqq"] {
            let t = Instant::now();
            let (found, total) = i.search(q, 40);
            println!("'{q}': {total} sonuç, {:?}, ilk: {:?}", t.elapsed(), found.first().map(|f| f.score));
        }
    }
}
