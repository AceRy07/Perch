//! Türkçe ve İngilizce. Koddaki metinler Türkçedir, İngilizcesi buradaki
//! tablodan gelir. Yeni dil eklemek için tabloya bir sütun yeter.

use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Globalization::GetUserDefaultLocaleName;

static ENGLISH: AtomicBool = AtomicBool::new(false);

const TABLE: &[(&str, &str)] = &[
    ("7 gün", "7 days"),
    ("Açık", "Light"),
    ("Açık pencere", "Open window"),
    ("Aç", "Open"),
    ("Ağ ve internet", "Network & internet"),
    ("Arka plan", "Background"),
    ("Bildirim sesi", "Alert sound"),
    ("Damla", "Drop"),
    ("Çan", "Bell"),
    ("Kristal", "Crystal"),
    ("Yumuşak", "Soft"),
    ("Sessiz", "Silent"),
    ("Dosya seç", "Pick a file"),
    ("Windows bildirimlerinde de kullan", "Use for Windows notifications too"),
    ("Başlangıç uygulamaları", "Startup apps"),
    ("Bildirimler", "Notifications"),
    ("Bir şey bulunamadı.", "Nothing found."),
    ("Birkaç saniye sürebilir", "This can take a few seconds"),
    ("Blender takibi", "Blender progress"),
    ("Bluetooth ve cihazlar", "Bluetooth & devices"),
    ("Boş", "Empty"),
    ("Bu bilgisayar", "This PC"),
    ("Bugün", "Today"),
    ("Cam", "Glass"),
    ("Çar", "Wed"),
    ("Cmt", "Sat"),
    ("Cum", "Fri"),
    ("Depolama", "Storage"),
    ("Dil", "Language"),
    ("Dil ve bölge", "Language & region"),
    ("Diskler ilk kez taranıyor…", "Scanning your drives for the first time…"),
    ("Dosyaları ekranın üstündeki çizgiye sürükle, burada bekler.", "Drag files onto the line at the top of the screen. They wait here."),
    ("Duvar kağıdı", "Wallpaper"),
    ("Ekran", "Display"),
    ("Fare", "Mouse"),
    ("Gece ışığı", "Night light"),
    ("Gizlilik ve güvenlik", "Privacy & security"),
    ("Görev çubuğu", "Taskbar"),
    ("Güç ve pil", "Power & battery"),
    ("Hazırlanıyor…", "Getting ready…"),
    ("Hepsini sürükle", "Drag all"),
    ("Kapak rengi", "Cover colors"),
    ("Kapalı", "Off"),
    ("Kapat?", "Close?"),
    ("Kare", "Frame"),
    ("Kişiselleştirme", "Personalization"),
    ("Klavye", "Keyboard"),
    ("Kopyala", "Copy"),
    ("Koyu", "Dark"),
    ("Kumanda", "Controller"),
    ("Masaüstü", "Desktop"),
    ("Müzik çalmıyor", "Nothing playing"),
    ("Oynat'a basınca açılır", "Press play to open it"),
    ("Oyun modu", "Game Mode"),
    ("PCBar'ı kapat", "Quit PCBar"),
    ("Paz", "Sun"),
    ("Per", "Thu"),
    ("Pil bildiren cihaz yok", "No battery devices"),
    ("Pzt", "Mon"),
    ("Render bitti", "Render finished"),
    ("Render yarıda kesildi", "Render stopped early"),
    ("Sal", "Tue"),
    ("Saymaya yeni başladı. Birkaç dakika sonra burada görünür.", "Just started counting. Check back in a few minutes."),
    ("Ses", "Sound"),
    ("Ses dalgası", "Sound wave"),
    ("Ses karıştırıcı", "Volume mixer"),
    ("Sistem hakkında", "About this PC"),
    ("Sistem sesleri", "System sounds"),
    ("Son açtıkların burada görünecek.", "Things you open will show up here."),
    ("Spotify açılıyor…", "Opening Spotify…"),
    ("Spotify kapalı", "Spotify is closed"),
    ("Spotify veya tarayıcıda bir şey açınca burada görünür.", "Play something in Spotify or your browser."),
    ("Tarih ve saat", "Date & time"),
    ("Taşı", "Move"),
    ("Tema", "Theme"),
    ("Temizle", "Clear"),
    ("Tüm bilgisayar", "Whole PC"),
    ("Uygulama", "App"),
    ("Uygulama, dosya veya ayar ara", "Search apps, files and settings"),
    ("Uygulama, dosya veya ayar ara  (Alt+Boşluk)", "Search apps, files and settings  (Alt+Space)"),
    ("Uygulamalar", "Apps"),
    ("Varsayılan uygulamalar", "Default apps"),
    ("Vurgu rengi", "Accent color"),
    ("Windows Update", "Windows Update"),
    ("Windows ayarı", "Windows setting"),
    ("Windows açılınca başlat", "Start with Windows"),
    ("Wi-Fi", "Wi-Fi"),
    ("Yazıcılar", "Printers"),
    ("Yıldızlar", "Stars"),
    ("Yok", "None"),
    ("Yüklü uygulamalar", "Installed apps"),
    ("Zorla kapat?", "Force quit?"),
    ("arkada", "background"),
    ("açık", "on"),
    ("dk", "min"),
    ("dosya hazır", "files ready"),
    ("dosya rafta", "on the shelf"),
    ("İndir", "Download"),
    ("Telefona gönder", "Send to phone"),
    ("Mail kodu", "Mail codes"),
    ("son iş", "last job"),
    ("önce", "ago"),
    ("Blender 5 dakikadır boşta", "Blender idle for 5 minutes"),
    ("Kapat", "Close"),
    ("kodu", "code"),
    ("Kopyala:", "Copy:"),
    ("Kod kopyalandı", "Code copied"),
    ("Mailden doğrulama kodu", "Verification codes from mail"),
    ("Doğrulama kodu gelince barda görünür, tek tıkla kopyalanır.", "When a verification code arrives it shows on the bar, one click copies it."),
    ("Bağlı. Kod gelince burada ve barda görünür.", "Connected. New codes show here and on the bar."),
    ("İnternet yok, gelince kendiliğinden bağlanır.", "No internet, it reconnects by itself."),
    ("Bağlanılamadı. İnterneti kontrol edip yeniden dene.", "Could not connect. Check your internet and try again."),
    ("Şifre kabul edilmedi. Normal şifren değil, uygulama şifresi gerekiyor.", "Password refused. It needs an app password, not your normal one."),
    ("Adres tanınmadı. Outlook ve Hotmail bu yolla bağlanmaz.", "Unknown address. Outlook and Hotmail do not allow this."),
    ("Şifre Windows'un kasasına yazılamadı.", "The password could not be stored in the Windows vault."),
    ("1. Google hesabında 2 Adımlı Doğrulama açık olmalı.", "1. Your Google account needs 2-Step Verification."),
    ("2. Şifre sayfasını aç, ad olarak PCBar yaz, çıkan 16 harfi kopyala.", "2. Open the password page, name it PCBar, copy the 16 letters."),
    ("3. Mail adresini ve o şifreyi buraya yaz. Normal şifreni yazma.", "3. Enter your address and that password here. Not your normal password."),
    ("Şifre sayfasını aç", "Open password page"),
    ("Mail adresin", "Your mail address"),
    ("Uygulama şifresi (16 harf)", "App password (16 letters)"),
    ("Şifre Windows'un kasasında durur. Mailler okundu sayılmaz, diske yazılmaz.", "The password stays in the Windows vault. Mails are not marked read or saved."),
    ("Telefondan al", "Get from phone"),
    ("Dönüştür", "Convert"),
    ("1. Telefonunun kamerasını QR koda tut, çıkan linke dokun.", "1. Point your phone's camera at the code and tap the link."),
    ("2. Açılan sayfada İndir'e bas. Oradan bilgisayara dosya da yollayabilirsin.", "2. Tap Download on the page. You can also send files back from there."),
    ("Telefon ve bilgisayar aynı Wi-Fi'da olmalı. Windows sorarsa izin ver.", "Phone and computer must share the same Wi-Fi. If Windows asks, allow it."),
    ("Telefon bekleniyor…", "Waiting for the phone…"),
    ("Telefon bağlandı", "Phone connected"),
    ("gönderildi", "sent"),
    ("geldi", "received"),
    ("10 dakika kullanılmadığı için kapandı.", "Closed after 10 minutes without use."),
    ("Ağ bağlantısı bulunamadı.", "No network connection found."),
    ("Yeniden aç", "Open again"),
    ("Telefondan gelenler İndirilenler içindeki PCBar klasörüne kaydedilir.", "Files from the phone are saved in the PCBar folder in Downloads."),
    ("Telefondan geldi", "From your phone"),
    ("Dosya seç, sonra neye dönüşeceğine tıkla.", "Pick a file, then what it should become."),
    ("Neye dönüşsün?", "Turn it into"),
    ("Rafta dönüştürülebilir dosya yok. Video, ses, resim veya GIF bırak.", "Nothing to convert on the shelf. Drop a video, sound, picture or GIF."),
    ("Asıl dosyana dokunulmaz, yenisi yanına yazılır ve rafa eklenir.", "Your file is left alone. The new one is written next to it and added to the shelf."),
    ("Dönüştürülüyor", "Converting"),
    ("Durdur", "Stop"),
    ("Hazır", "Ready"),
    ("Durduruldu.", "Stopped."),
    ("Bu dosya dönüştürülemedi.", "This file could not be converted."),
    ("Bunun için ücretsiz FFmpeg programı gerekiyor.", "This needs the free program FFmpeg."),
    ("FFmpeg'i kur", "Install FFmpeg"),
    ("Klasörde göster", "Show in folder"),
    ("Gönderilen dosya yok.", "No files are being sent."),
    ("Bilgisayarından gelenler", "From your computer"),
    ("Bilgisayara dosya gönder", "Send files to the computer"),
    ("Gönderildi", "Sent"),
    ("Olmadı, yeniden dene", "Failed, try again"),
    ("Küçült (720p)", "Shrink (720p)"),
    ("Shorts boyutu", "Shorts size"),
    ("10 MB altı", "Under 10 MB"),
    ("Sesini kaldır", "Remove sound"),
    ("Yarı boyut", "Half size"),
    ("İlk kare (JPG)", "First frame (JPG)"),
    ("Küçült (96 kbps)", "Shrink (96 kbps)"),
    ("Simge (ICO)", "Icon (ICO)"),
    (" sessiz", " muted"),
    (" küçük", " small"),
    ("kaldı", "left"),
    ("şimdi", "now"),
    ("dosya", "files"),
    ("Pano geçmişi", "Clipboard history"),
    ("Kopyaladıkların burada listelenir. Tıklayınca yapışır.", "What you copy is listed here. Click to paste."),
    ("Zamanlayıcı", "Timer"),
    ("Süre doldu", "Time is up"),
    ("Hatırlatma", "Reminder"),
    ("Sıfırla", "Reset"),
    ("Duraklat", "Pause"),
    ("Devam et", "Resume"),
    ("Süre seç", "Pick a time"),
    ("Yakala", "Capture"),
    ("Alan seç", "Select area"),
    ("Görüntü panoya ve rafa gider", "Goes to clipboard and shelf"),
    ("Yazıyı oku", "Read text"),
    ("Ekrandaki yazıyı kopyalar", "Copies text from the screen"),
    ("Renk al", "Pick a color"),
    ("Rengin kodunu kopyalar", "Copies the color code"),
    ("Yapılacaklar", "To do"),
    ("Bugünün planı", "Today's plan"),
    ("Bitiş", "Ends"),
    ("Şimdi başlarsan bitiş", "If you start now, ends"),
    ("Planın boş. Aşağıya ilk görevini yaz.", "Your plan is empty. Type your first task below."),
    ("Görev, dakika, istersen link: Matematik 40", "Task, minutes, optional link: Math 40"),
    ("ders", "work"),
    ("mola", "break"),
    ("Yalnızca odak modu", "Just silence notifications"),
    ("Odak modunu kapat", "Turn silence off"),
    ("Bildirimler susuyor", "Notifications are silenced"),
    ("Yasaklılar kapanır, bildirimler susar", "Closes blocked apps, silences notifications"),
    ("İzinli ve yasaklı", "Allowed and blocked"),
    ("İzinli", "Allowed"),
    ("Yasaklı", "Blocked"),
    ("Açık programlar", "Open apps"),
    ("Siteler", "Sites"),
    ("Eklenti klasörünü aç", "Open extension folder"),
    ("Eklentinin klasörü açıldı, yolu kopyalandı", "Extension folder opened, its path is copied"),
    ("Geri", "Back"),
    ("Hepsi listede.", "All of them are listed."),
    ("İzin ver", "Allow"),
    ("Yasakla", "Block"),
    ("Zorla kapat", "Force quit"),
    ("Bırak", "Leave it"),
    ("listende yok, izin verilsin mi?", "is not on your lists. Allow it?"),
    ("kapanmıyor. Zorla kapatılsın mı?", "is not closing. Force quit?"),
    ("kapatıldı", "closed"),
    ("Mola: her şey serbest", "Break: nothing is blocked"),
    ("açık. Derse dön!", "is open. Back to work!"),
    ("Bildirimler susturulamadı", "Could not silence notifications"),
    ("Odağı bitir", "End focus"),
    ("Vazgeç, derse dön", "Never mind, keep going"),
    ("Bırakmak için bekle", "Wait to quit"),
    ("Eminim, bırak", "Yes, quit"),
    ("Artık bırakabilirsin", "You can quit now"),
    ("Odak", "Focus"),
    ("Rapor", "Report"),
    ("doğru", "right"),
    ("yanlış", "wrong"),
    ("boş", "blank"),
    ("Doğru", "Right"),
    ("Yanlış", "Wrong"),
    ("Boş soru", "Blank"),
    ("Not", "Note"),
    ("İstersen kısa bir not", "A short note, if you like"),
    ("Kaydet", "Save"),
    ("Geç", "Skip"),
    ("Yaz", "Write"),
    ("bitti. Doğru ve yanlışını yazar mısın?", "is done. Write your score?"),
    ("Sonucun", "Your score"),
    ("Hepsini boş geçebilirsin. Tab ile sonraki kutuya geç, Enter ile kaydet.", "You can leave any of them empty. Tab moves on, Enter saves."),
    ("Sonuç kaydedildi", "Score saved"),
    ("Notion'a bağla", "Connect Notion"),
    ("Notion bağlı", "Notion connected"),
    ("Notion'da bekleyen", "Waiting for Notion"),
    ("Notion'a aktarma", "Notion export"),
    ("Biten dersler Notion'da bir tabloya yazılır. Molalar gitmez.", "Finished lessons go to a table in your Notion. Breaks do not."),
    ("1. Bağlantı sayfasını aç, \"New connection\" ile bir tane oluştur.", "1. Open the connections page and create one with \"New connection\"."),
    ("2. Kimlik olarak \"API token\" seç, \"Configuration\" sekmesinden anahtarı kopyala.", "2. Choose \"API token\", then copy the token from the \"Configuration\" tab."),
    ("3. \"Content access\" sekmesinde yalnızca kayıtların gideceği sayfayı seç.", "3. In \"Content access\" pick only the page that should hold the log."),
    ("4. Anahtarı ve o sayfanın linkini buraya yapıştır, Bağla'ya bas.", "4. Paste the token and that page's link here, then press Connect."),
    ("Bağlantı sayfasını aç", "Open connections page"),
    ("Anahtar (ntn_ ile başlar)", "Token (starts with ntn_)"),
    ("Sayfanın linki", "Link of the page"),
    ("Bağla", "Connect"),
    ("Bağlanıyor…", "Connecting…"),
    ("Bağlı. Biten dersler kendiliğinden gönderilir.", "Connected. Finished lessons are sent by themselves."),
    ("Tabloyu aç", "Open table"),
    ("Bağlantıyı kes", "Disconnect"),
    ("Anahtar Windows'un kasasında saklanır, dosyaya yazılmaz.", "The token is kept in Windows Credential Manager, never in a file."),
    ("İnternet yok, gelince gönderilecek.", "No internet. It will be sent later."),
    ("Notion biraz beklememizi istedi, yeniden denenecek.", "Notion asked to slow down. It will retry."),
    ("Anahtar kabul edilmedi. Tamamını kopyaladığından emin ol.", "The token was refused. Make sure you copied all of it."),
    ("Bu sayfaya izin yok. 3. adımı kontrol et.", "No access to this page. Check step 3."),
    ("Linkte sayfa bulunamadı. Sayfanın linkini kopyala.", "No page in this link. Copy the page's link."),
    ("Notion kabul etmedi", "Notion refused it"),
    ("Bugün çalıştın", "Studied today"),
    ("Kısa mola", "Short break"),
    ("Mola bitti, derse dön", "Break over, back to work"),
    ("Mola ver", "Take a break"),
    ("Takvim", "Calendar"),
    ("Ada", "Island"),
    ("Canlı ada", "Your island"),
    ("ev", "houses"),
    ("ağaç", "trees"),
    ("çiçeklik", "flower beds"),
    ("Yelkenli", "Sailing boat"),
    ("Deniz feneri", "Lighthouse"),
    ("Yel değirmeni", "Windmill"),
    ("Kale", "Castle"),
    ("Fırtına var, son planı erken bıraktın. Yeni bir ders havayı açar.", "There is a storm: you quit your last plan early. A new lesson clears the sky."),
    ("Hava kapalı, son görevi atladın.", "It is cloudy: you skipped the last task."),
    ("Ders sürüyor, adan büyüyor.", "You are studying and your island is growing."),
    ("Adan boş. İlk dersinle büyümeye başlar.", "Your island is empty. It starts growing with your first lesson."),
    ("Hava açık.", "The sky is clear."),
    ("Bırakırsan adanda fırtına çıkar.", "If you quit, a storm hits your island."),
    ("Çalışma takvimi", "Study calendar"),
    ("Bir güne tıkla, raporu açılsın.", "Click a day to open its report."),
    ("Bu hafta", "This week"),
    ("Şu anki seri", "Current streak"),
    ("En uzun seri", "Longest streak"),
    ("Toplam", "Total"),
    ("gün", "days"),
    ("Az", "Less"),
    ("Çok", "More"),
    ("Dün", "Yesterday"),
    ("Ortalama", "Average"),
    ("Dünü geçtin!", "You passed yesterday!"),
    ("Ortalamanı geçtin!", "You passed your average!"),
    ("Toplam odak", "Total focus"),
    ("Tamamlanan görev", "Tasks finished"),
    ("Erken bırakma", "Quit early"),
    ("Atlanan görev", "Tasks skipped"),
    ("atlandı", "skipped"),
    ("Gerçekten bitti mi?", "Really done?"),
    ("Derse devam et", "Keep studying"),
    ("Evet, atla", "Yes, skip it"),
    ("erken bırakıldı", "quit early"),
    ("Mola", "Break"),
    ("Ders dışı", "Off task"),
    ("Raporu kopyala", "Copy report"),
    ("Rapor kopyalandı", "Report copied"),
    ("Bu gün kayıtlı ders yok.", "No study recorded on this day."),
    ("Çalıştığın süre", "You worked"),
    ("Bitti, sıradaki", "Done, next"),
    ("Linki aç", "Open link"),
    ("Sonra", "Next"),
    ("Son görev", "Last task"),
    ("Sıradaki", "Next up"),
    ("Plan bitti", "Plan finished"),
    ("Yeni ekle, örneğin: Render'a bak 18:00", "Add one, like: Check render 18:00"),
    ("Yazı kopyalandı", "Text copied"),
    ("Yazı bulunamadı", "No text found"),
    ("Renk kopyalandı", "Color copied"),
    ("Görüntü kopyalandı ve rafa kondu", "Picture copied and put on the shelf"),
    ("Görüntü alınamadı", "Could not capture the screen"),
    ("kapalı", "off"),
    ("sa", "h"),
    ("sn", "s"),
    ("sonuç", "results"),
];

pub fn t(text: &'static str) -> &'static str {
    if !english() {
        return text;
    }
    TABLE.iter().find(|p| p.0 == text).map_or(text, |p| p.1)
}

/// "DGS modunu başlat"; ada göre cümle iki dilde farklı kurulur.
pub fn start_mode(name: &str) -> String {
    match (english(), name) {
        (true, "") => "Start focus".into(),
        (false, "") => "Odağı başlat".into(),
        (true, n) => format!("Start {n} mode"),
        (false, n) => format!("{n} modunu başlat"),
    }
}

/// Sabit listelerdeki adlar için; metin tabloda olmalı.
pub fn translate(text: &'static str) -> &'static str {
    t(text)
}

/// Yüzde işareti Türkçede önde durur.
pub fn percent(n: f32) -> String {
    if english() { format!("{n:.0}%") } else { format!("%{n:.0}") }
}

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

pub fn set_english(on: bool) {
    ENGLISH.store(on, Ordering::Relaxed);
}

/// Seçim yapılmadıysa Windows'un bölge ayarına bakılır.
pub fn windows_is_turkish() -> bool {
    let mut name = [0u16; 85];
    let n = unsafe { GetUserDefaultLocaleName(&mut name) }.max(0) as usize;
    String::from_utf16_lossy(&name[..n.min(85)]).to_lowercase().starts_with("tr")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kodda `t("...")` ile geçen her metnin çevirisi olmalı.
    #[test]
    fn every_text_is_translated() {
        let mut missing = Vec::new();
        let files = ["src", "src/render"].into_iter().flat_map(|d| std::fs::read_dir(d).unwrap().flatten());
        for file in files.filter(|f| f.path().is_file()) {
            let code = std::fs::read_to_string(file.path()).unwrap();
            for part in code.split(" t(\"").skip(1).chain(code.split("(t(\"").skip(1)).chain(code.split("{t(\"").skip(1)) {
                let part = part.replace("\\\"", "\u{1}");
                let text = &part.split('"').next().unwrap().replace('\u{1}', "\"");
                if !TABLE.iter().any(|p| p.0 == *text) && *text != "..." {
                    missing.push(text.to_string());
                }
            }
        }
        for (name, ..) in crate::search::SETTINGS {
            if !TABLE.iter().any(|p| p.0 == name) {
                missing.push(name.to_string());
            }
        }
        assert!(missing.is_empty(), "çevirisi yok: {missing:?}");
    }

    #[test]
    fn no_repeats() {
        for (i, a) in TABLE.iter().enumerate() {
            assert!(TABLE[i + 1..].iter().all(|b| b.0 != a.0), "iki kez: {}", a.0);
        }
    }
}
