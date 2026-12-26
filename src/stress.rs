//! Bellek hatası avı: arka plan işlerini binlerce kez çalıştırır.
//! PERCH_ZOR=<iş> cargo test zorla -- --ignored --nocapture

use crate::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

fn mta() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

fn sta() {
    unsafe {
        let _ = OleInitialize(None);
    }
}

#[test]
#[ignore]
fn zorla() {
    let job = std::env::var("PERCH_ZOR").unwrap();
    let until = Instant::now() + Duration::from_secs(40);
    let go = move || Instant::now() < until;
    let count = |mut f: Box<dyn FnMut()>| {
        let mut n = 0;
        while go() {
            f();
            n += 1;
        }
        n
    };
    let n: usize = std::thread::scope(|s| {
        let jobs = match job.as_str() {
            "ses" => vec![s.spawn(|| { mta(); count(Box::new(|| drop(system::mixer()))) }), s.spawn(|| { mta(); count(Box::new(|| drop(system::mixer()))) })],
            "seviye" => vec![
                s.spawn(|| { sta(); count(Box::new(|| { let v = Volume::open().unwrap(); let _ = (v.level(), v.peak()); })) }),
                s.spawn(|| { mta(); count(Box::new(|| drop(system::mixer()))) }),
            ],
            "pencere" => vec![s.spawn(|| { mta(); count(Box::new(|| drop(system::windows()))) }), s.spawn(|| { mta(); count(Box::new(|| drop(system::windowed_paths()))) })],
            "olcum" => vec![s.spawn(|| { mta(); system::snapshot_loop(go) }), s.spawn(|| { mta(); count(Box::new(|| drop(system::running_paths()))) })],
            "pil" => vec![s.spawn(|| { mta(); count(Box::new(|| drop(battery::read_bluetooth()))) }), s.spawn(|| count(Box::new(|| drop(devices::Devices::default().read()))))],
            "muzik" => vec![s.spawn(|| {
                let seen = Arc::new(std::sync::atomic::AtomicUsize::new(0));
                let c = seen.clone();
                let tx = media::start(move |m| { if m.track.is_some_and(|t| t.cover.is_some()) { c.fetch_add(1, std::sync::atomic::Ordering::Relaxed); } });
                count(Box::new(move || { let _ = tx.send(Cmd::Song); let _ = tx.send(Cmd::Sessions); std::thread::sleep(Duration::from_millis(8)); }))
            })],
            "simge" => vec![s.spawn(|| {
                sta();
                mta_paths(|p| while go() { for x in p { drop(render::file_icon(x, 32)); } });
                1
            })],
            // PERCH_DENEME: hemen kapanan zararsız bir program.
            "ac" => vec![s.spawn(|| {
                let exe = std::env::var("PERCH_DENEME").unwrap();
                count(Box::new(move || {
                    search::open(&exe);
                    std::thread::sleep(Duration::from_millis(60));
                }))
            })],
            "liste" => vec![s.spawn(|| { mta(); count(Box::new(|| assert!(!search::apps().unwrap().is_empty()))) })],
            "resim" => vec![s.spawn(|| {
                sta();
                let files: Vec<_> = std::fs::read_dir(r"C:\Windows\System32").unwrap().flatten().take(400).map(|f| f.path().to_string_lossy().into_owned()).collect();
                let mut i = 0;
                count(Box::new(move || {
                    drop(shelf::picture(&files[i % files.len()], [32, 96][i % 2]));
                    i += 1;
                }))
            })],
            "izle" => vec![s.spawn(|| {
                let fresh = Arc::new(Mutex::new(index::Fresh::default()));
                index::drives().into_iter().for_each(|d| index::watch(d, fresh.clone()));
                let folder = std::env::var("PERCH_KLASOR").unwrap();
                let mut i = 0u32;
                let n = count(Box::new(move || {
                    let f = format!("{folder}\\{}{}.txt", "uzun ad ğüş ".repeat(i as usize % 9), i % 50);
                    let _ = std::fs::write(&f, "").and_then(|_| std::fs::rename(&f, format!("{f}x")));
                    let _ = std::fs::remove_file(format!("{f}x"));
                    i += 1;
                }));
                println!("görülen {}", fresh.lock().unwrap().paths.len());
                n
            })],
            "duvar" => vec![s.spawn(|| { sta(); count(Box::new(|| drop(cover::wallpaper()))) })],
            _ => panic!("iş yok"),
        };
        jobs.into_iter().map(|j| j.join().unwrap()).sum()
    });
    println!("{job}: {n} tur");
}

fn mta_paths(f: impl FnOnce(&[String])) {
    f(&system::running_paths().into_iter().collect::<Vec<_>>());
}
