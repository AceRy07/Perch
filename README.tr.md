<div align="center">

# Perch

**Ekranının üstünde ince bir çizgi. Üstüne gel, müziğin çıksın. Tıkla, gerisi açılsın.**

[English](README.md) · [İndir](../../releases/latest) · [MIT lisansı](LICENSE)

![build](https://github.com/AceRy07/Perch/actions/workflows/build.yml/badge.svg)
![Windows 11](https://img.shields.io/badge/Windows-11-0078D4)
![Rust](https://img.shields.io/badge/Rust-orange)

![Panel](docs/panel-tr.png)

</div>

Rust ile yazılmış tek bir küçük `.exe`. Kurulum yok, hesap yok. Çizgi
halindeyken ölçülebilir bir işlemci yükü yok.

## Yakından bak

|  |  |
|:---:|:---:|
| ![Özellikler](docs/features-tr.png) | ![Odak modu](docs/focus-tr.png) |
| **Özellikler**<br>Yalnızca kullandığını aç. | **Odak modu**<br>Plan, sayaç ve daha az dikkat dağıtıcı. |
| ![Telefona gönder](docs/phone-tr.png) | ![Discord](docs/discord-tr.png) |
| **Telefona gönder**<br>Kodu okut, dosyanı al. | **Discord**<br>Ses kanalı, mikrofon ve mesajlar. |
| ![Araçlar](docs/tools-tr.png) | ![Ana sayfa](docs/panel-tr.png) |
| **Araçlar**<br>Zamanlayıcı, yapılacaklar, ekran yakalama. | **Ana sayfa**<br>Müzik, ses, uygulamalar ve masaüstleri. |
| ![Kısayollar](docs/shortcuts-tr.png) | ![Claude hesapları](docs/claude-tr.png) |
| **Kısayollar**<br>Programlar ve siteler tek tıkla. | **Claude**<br>Hesap başına limit ve son konuşmalar, bir de Antigravity. |

## Neler yapar

| | |
|---|---|
| **Müzik** | Kapak, şarkı adı, sarma. Ses çubuğu *yalnızca* çalan uygulamayı kısar. Kapağı kaydırınca oynatıcı değişir. |
| **Ses karıştırıcı** | Her uygulamanın kendi ses çubuğu ve susturma düğmesi. |
| **Uygulamalar** | En çok bellek kullananlar; kapatma ve yeniden açma düğmesiyle. |
| **Masaüstleri** | Hangisinde ne açık. Tıkla git, ya da pencereyi başka masaüstüne sürükle; ekranın yerinde kalır. |
| **Arama** (Alt+Boşluk) | Disklerindeki bütün dosyalar, milisaniyeler içinde. Uygulamalar, ayarlar ve açık pencereler de. |
| **Piller** | Kablosuz mouse, kulaklık, kumanda ve dizüstü. Biri azalınca çizgi turuncu olur. |
| **Ekran süresi** | Bugün ve son 7 gün, önde ve arkada. |
| **Dosya rafı** | Dosyayı çizgiye bırak, başka yerde geri al. |
| **Mail kodu** | Mailine doğrulama kodu gelince barda görünür, tek tıkla kopyalanır. Gmail, iCloud, Yahoo, Yandex ve diğer IMAP postaları, uygulama şifresiyle. |
| **Discord** | Ses kanalında kim var, kim konuşuyor; mikrofon, kulaklık ve çıkma düğmeleri. Seçtiğin sunucuların ses kanallarına bardan girebilir, sesteki bir kişiyi yalnızca kendin için kısabilirsin; profil resimleri de görünür. Discord'un bildirdiği mesajlar kimden, hangi kanaldan ve ne olduğuyla barda görünür. Kendi ücretsiz Discord uygulamanı açman gerekir, adımlar barda yazar. |
| **Kısayollar** | Sık kullandığın programlar, dosyalar ve siteler tek tıkla açılır; program zaten açıksa penceresi öne gelir. Aramada raptiyeye basarak ya da kopyaladığın adresi ekleyerek sabitlersin (en çok 18). Claude masaüstü kuruluysa **Claude** sayfası son Code konuşmalarını gösterir; Prism sayaçları açıksa her hesabın kalan 5 saatlik ve haftalık limiti de görünür. Yalnızca bilgisayardaki dosyalar okunur. Antigravity kuruluysa sayfada kendi sütununda onun kotası da görünür (`agy usage` ile). |
| **Telefona gönder** | QR kodu okut, raftaki dosyaları kendi Wi-Fi ağından indir ya da geri dosya yolla. Dosyalar ağından dışarı çıkmaz. |
| **Dönüştür** | Video, ses, resim ve GIF; bilgisayarındaki [FFmpeg](https://ffmpeg.org) ile. |
| **YouTube'dan MP3/MP4** | Linki kopyala, Dönüştür'ü aç ve düğmeye bas. [yt-dlp](https://github.com/yt-dlp/yt-dlp) ve FFmpeg kullanır. Kendi videoların ya da indirme iznin olanlar içindir. |
| **Blender** | Render sürerken çizgi dolar, bitince haber verir. Pencere açmadan çalışan Blender'ın (örneğin bir yapay zekâ ajanının) projesini, adımını ve süresini gösterir. |
| **Odak** | Sayaçlı ders planı, günlük rapor ve çalıştıkça büyüyen bir ada. Yasakladığın programları kapatır, bildirimleri susturur; `eklenti` klasöründeki küçük tarayıcı eklentisiyle Instagram ve YouTube Shorts da kapanır. |
| **Görünüm** | Dört tema, altı renk ve sesle oynayan arka planlar. |
| **Kota kartı** (Pause tuşu) | Claude ve Antigravity kotalarından kalan, tek küçük kartta. |

## Kurulum

1. [Son sürümden](../../releases/latest) `Perch.exe` dosyasını indir.
2. Kendine ait bir klasöre koy. Ayarlarını yanında tutar.
3. Aç. İmzalı olmadığı için Windows uyarabilir: **Ek bilgi**, sonra **Yine de çalıştır**.

Windows'la başlatmak veya kapatmak için bara sağ tıkla. Kaldırmak için
*Windows açılınca başlat* ve *Blender takibi* seçeneklerini kapat, bardan çık,
klasörü sil.

Windows 11 (x64) için yapıldı. Windows 10'da da çalışacak şekilde yazıldı ama
henüz denenmedi.

## Özellikleri açıp kapatma

Paneli aç, boya paletine, sonra **Özellikler**'e tıkla. Her özelliğin bir
aç/kapa anahtarı ve ne işe yaradığını, nasıl kullanıldığını, ne gerektiğini
anlatan kısa bir açıklaması var: arama, pano geçmişi, araçlar, odak modu, ekran
süresi, dosya rafı ve telefon, Discord, mail kodları. Kapattığın şey bardan
kalkar. Arama, Discord ve mail arka planda da durur (paneli kapatınca bar
kendini yeniden açar).

## Telefonla dosya alışverişi

1. Dosyayı barın üstüne sürükle.
2. **Telefona gönder**'e bas.
3. Telefonunun kamerasını QR koda tut ve çıkan linki aç.
4. **İndir**'e bas. Bilgisayara bir şey yollamak için **Bilgisayara dosya gönder**'e bas.

İki cihaz aynı Wi-Fi'da olmalı. Windows sorarsa izin ver.

## Hangi cihazın pilini gösterir?

Pilin şarjlı ya da kalem pil olması fark etmez; cihazın pil seviyesini
bildirmesi gerekir. Gerçek cihazda denenen yalnızca **Glorious Model O
Wireless**. Logitech, Razer, Xbox kumandaları ve dizüstüler belgelere göre
yazıldı, [denersen haber ver](../../issues). Pilini hiç bildirmeyen ucuz alıcılı
cihazları hiçbir uygulama gösteremez.

## Gizlilik

Perch internete kendisi üç şey için, onlar da sen bağlarsan çıkar: biten derslerini
kendi Notion'una yazmak, gelen kutunda doğrulama kodu beklemek ve Discord'dan izin
almak. İzinden sonra yalnızca bilgisayarındaki Discord uygulamasıyla konuşur,
mesajlar ve profil resimleri bellekte durur, kaydedilmez. Posta kutusu
salt okunur açılır, bağlantı şifrelidir ve doğrudan posta sağlayıcına gider;
mailler bellekte taranır, kaydedilmez. Anahtar ve uygulama şifresi Windows
Kimlik Bilgisi Yöneticisi'nde durur. Ayarlar, arama için dosya adları, ekran süresi, raf ve
son açtıkların yalnızca kendi klasöründe durur.
Antigravity kuruluysa Claude sayfasını açtığında onun `agy usage` komutu
çalıştırılır; bu komut kotayı Google'dan sorar.
Bar çökerse nedenini aynı klasöre yazar (`cokme.txt`, `cokme.dmp`); hiçbir yere göndermez.

## Klasörler

| Klasör | İçinde ne var |
|---|---|
| `src/` | uygulamanın kendisi, Rust ile |
| `tarayici/` | odakta siteleri engelleyen tarayıcı eklentisi |
| `telefon/` | telefonunda açılan sayfa |
| `blender/` | render ilerlemesini bildiren betik |
| `testler/` | deneme yardımcıları |
| `docs/` | bu sayfanın resimleri |

