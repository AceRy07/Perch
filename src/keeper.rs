//! Bekçi: barı ayrı bir süreç olarak açar ve uyuyarak bekler. Bar çökerse not
//! düşer ve yeniden açar. Kullanıcı kapatırsa kendisi de kapanır.

use crate::recorder::{self, Recorder};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::{Duration, Instant};

pub const BAR: &str = "--bar";
/// Bar bu kodla kapanırsa bir ayar değişmiştir, hemen yeniden açılır.
pub const AGAIN: u32 = 42;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Bu süre içinde üçüncü kez çökerse ısrar etmez.
const WINDOW: Duration = Duration::from_secs(300);

/// Windows'un hata kodları 0xC ile başlar. Görev Yöneticisi'nden sonlandırma
/// bunlardan değildir, kullanıcının kararına uyulur.
fn crashed(code: Option<i32>) -> bool {
    code.is_some_and(|c| c as u32 >> 28 == 0xC)
}

pub fn run() {
    let Ok(exe) = std::env::current_exe() else { return };
    let mut crashes: Vec<Instant> = Vec::new();
    for round in 0.. {
        let started = Instant::now();
        let box_ = Recorder::new(round);
        let mut bar = Command::new(&exe);
        bar.arg(BAR).creation_flags(CREATE_NO_WINDOW);
        if let Some(b) = &box_ {
            bar.env(recorder::NAME, &b.id);
        }
        let Ok(mut child) = bar.spawn() else { return };
        if let Some(b) = &box_ {
            b.watch(&child);
        }
        let Ok(status) = child.wait() else { return };
        if status.code() == Some(AGAIN as i32) {
            continue;
        }
        if !crashed(status.code()) {
            return;
        }
        note(status.code().unwrap_or(0) as u32, started.elapsed());
        crashes.retain(|c| c.elapsed() < WINDOW);
        crashes.push(Instant::now());
        if crashes.len() >= 3 {
            return;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn note(code: u32, alive: Duration) {
    recorder::note(&format!("kod {code:#x}  {} sn açıktı", alive.as_secs()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_crashes_restart() {
        assert!(crashed(Some(0xC000_0374u32 as i32)) && crashed(Some(0xC000_0005u32 as i32)));
        assert!(!crashed(Some(0)) && !crashed(Some(1)) && !crashed(Some(-1)) && !crashed(None));
    }
}
