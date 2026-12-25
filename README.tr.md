<div align="center">

# PCBar

**Ekranının üstünde ince bir çizgi. Üstüne gel, müziğin çıksın. Tıkla, gerisi açılsın.**

[English](README.md) · [İndir](../../releases/latest) · [MIT lisansı](LICENSE)

![Panel](docs/panel-tr.png)

</div>

Rust ile yazılmış tek bir küçük `.exe`. Kurulum yok, hesap yok. Çizgi
halindeyken ölçülebilir bir işlemci yükü yok.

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
| **Discord** | Ses kanalında kim var, kim konuşuyor; mikrofon, kulaklık ve çıkma düğmeleri. Discord'un bildirdiği mesajlar kimden, hangi kanaldan ve ne olduğuyla barda görünür. Kendi ücretsiz Discord uygulamanı açman gerekir, adımlar barda yazar. |
| **Telefona gönder** | QR kodu okut, raftaki dosyaları kendi Wi-Fi ağından indir ya da geri dosya yolla. Dosyalar ağından dışarı çıkmaz. |
| **Dönüştür** | Video, ses, resim ve GIF; bilgisayarındaki [FFmpeg](https://ffmpeg.org) ile. |
| **Blender** | Render sürerken çizgi dolar, bitince haber verir. Pencere açmadan çalışan Blender'ın (örneğin bir yapay zekâ ajanının) projesini, adımını ve süresini gösterir. |
| **Odak** | Sayaçlı ders planı, günlük rapor ve çalıştıkça büyüyen bir ada. Yasakladığın programları kapatır, bildirimleri susturur; `eklenti` klasöründeki küçük tarayıcı eklentisiyle Instagram ve YouTube Shorts da kapanır. |
| **Görünüm** | Dört tema, altı renk ve sesle oynayan arka planlar. |

## Kurulum

1. [Son sürümden](../../releases/latest) `PCBar.exe` dosyasını indir.
2. Kendine ait bir klasöre koy. Ayarlarını yanında tutar.
3. Aç. İmzalı olmadığı için Windows uyarabilir: **Ek bilgi**, sonra **Yine de çalıştır**.

Windows'la başlatmak veya kapatmak için bara sağ tıkla. Kaldırmak için
*Windows açılınca başlat* ve *Blender takibi* seçeneklerini kapat, bardan çık,
klasörü sil.

Windows 11 (x64) için yapıldı. Windows 10'da da çalışacak şekilde yazıldı ama
henüz denenmedi.

## Hangi cihazın pilini gösterir?

Pilin şarjlı ya da kalem pil olması fark etmez; cihazın pil seviyesini
bildirmesi gerekir. Gerçek cihazda denenen yalnızca **Glorious Model O
Wireless**. Logitech, Razer, Xbox kumandaları ve dizüstüler belgelere göre
yazıldı, [denersen haber ver](../../issues). Pilini hiç bildirmeyen ucuz alıcılı
cihazları hiçbir uygulama gösteremez.

## Gizlilik

PCBar internete üç şey için, onlar da sen bağlarsan çıkar: biten derslerini
kendi Notion'una yazmak, gelen kutunda doğrulama kodu beklemek ve Discord'dan izin
almak. İzinden sonra yalnızca bilgisayarındaki Discord uygulamasıyla konuşur,
mesajlar bellekte durur, kaydedilmez. Posta kutusu
salt okunur açılır, bağlantı şifrelidir ve doğrudan posta sağlayıcına gider;
mailler bellekte taranır, kaydedilmez. Anahtar ve uygulama şifresi Windows
Kimlik Bilgisi Yöneticisi'nde durur. Ayarlar, arama için dosya adları, ekran süresi, raf ve
son açtıkların yalnızca kendi klasöründe durur.
Bar çökerse nedenini aynı klasöre yazar (`cokme.txt`, `cokme.dmp`); hiçbir yere göndermez.
