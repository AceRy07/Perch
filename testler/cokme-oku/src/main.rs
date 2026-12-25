//! Çökme dökümündeki çağrı yığınını yazar.
//! cargo run -- <cokme.dmp> <pcbar.pdb dosyasının klasörü>
//! Bilgiler o sürümle birlikte derlenen pdb dosyasından okunur, internete çıkılmaz.

use windows::Win32::System::Diagnostics::Debug::Extensions::*;
use windows::core::{HSTRING, Interface, PCSTR, PCWSTR, Result, implement};

#[implement(IDebugOutputCallbacks)]
struct Print;

impl IDebugOutputCallbacks_Impl for Print_Impl {
    fn Output(&self, _: u32, text: &PCSTR) -> Result<()> {
        print!("{}", unsafe { text.to_string() }.unwrap_or_default());
        Ok(())
    }
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let (Some(dump), Some(symbols)) = (args.next(), args.next()) else {
        eprintln!("cokme-oku <cokme.dmp> <pdb klasoru>");
        return Ok(());
    };
    unsafe {
        let client: IDebugClient5 = DebugCreate()?;
        let control: IDebugControl4 = client.cast()?;
        let paths: IDebugSymbols3 = client.cast()?;
        paths.SetSymbolPathWide(&HSTRING::from(symbols))?;
        client.SetOutputCallbacks(&IDebugOutputCallbacks::from(Print))?;
        client.OpenDumpFileWide(PCWSTR(HSTRING::from(dump).as_ptr()), 0)?;
        control.WaitForEvent(0, u32::MAX)?;
        // Hata anındaki iş parçacığı, sonra hepsi.
        for command in [".lines -e", ".ecxr", "k 60", "~*k 12"] {
            println!("\n== {command}");
            let _ = control.ExecuteWide(DEBUG_OUTCTL_THIS_CLIENT, &HSTRING::from(command), DEBUG_EXECUTE_DEFAULT);
        }
    }
    Ok(())
}
