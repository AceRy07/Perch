<div align="center">

# Perch

**A thin line at the top of your Windows screen. Point at it for your music, click it for everything else.**

[Türkçe](README.tr.md) · [Download](../../releases/latest) · [MIT licence](LICENSE)

![build](https://github.com/AceRy07/Perch/actions/workflows/build.yml/badge.svg)
![Windows 11](https://img.shields.io/badge/Windows-11-0078D4)
![Rust](https://img.shields.io/badge/Rust-orange)

![The panel](docs/panel.png)

</div>

One small `.exe`, written in Rust. No installer, no account, no web view.
While it is a line it uses no measurable processor time.

![The closed strip](docs/strip.png)

## A closer look

|  |  |
|:---:|:---:|
| ![Features](docs/features.png) | ![Focus mode](docs/focus.png) |
| **Features**<br>Switch on only what you use. | **Focus mode**<br>A plan, a clock and fewer distractions. |
| ![Send to phone](docs/phone.png) | ![Discord](docs/discord.png) |
| **Send to phone**<br>Scan the code, take your files. | **Discord**<br>Voice channel, mic and messages. |
| ![Tools](docs/tools.png) | ![Home](docs/panel.png) |
| **Tools**<br>Timer, to-do list, screen capture. | **Home**<br>Music, volume, apps and desktops. |
| ![Shortcuts](docs/shortcuts.png) | ![Claude accounts](docs/claude.png) |
| **Shortcuts**<br>Apps and sites one click away. | **Claude**<br>Limits and recent chats per account, plus Antigravity. |

## What it does

| | |
|---|---|
| **Music** | Cover, title, seek, and the volume of *only* the app that is playing. Swipe the cover to switch between players. |
| **Volume mixer** | Every app has its own slider and mute button. |
| **Apps** | What uses the most memory, with a button to close and reopen it. |
| **Virtual desktops** | What is open on each one. Click to go there, or drag a window to another desktop while you stay where you are. |
| **Search** (Alt+Space) | Every file on your drives by name, in milliseconds. Also apps, settings and open windows. |
| **Batteries** | Wireless mice, headphones, controllers and your laptop. The line turns orange when one is low. |
| **Screen time** | Today and the last 7 days, in front and in the background. |
| **File shelf** | Drop files on the line, drag them out somewhere else. |
| **Mail codes** | A verification code lands in your inbox, the bar shows it, one click copies it. Gmail, iCloud, Yahoo, Yandex and other IMAP mail, with an app password. |
| **Discord** | Who is in your voice channel and who is talking, with mic, headphone and leave buttons. Join voice channels of the servers you pick straight from the bar, turn one person down just for you, and see profile pictures. Messages Discord notifies you about show up with sender, channel and kind. Needs your own free Discord application, the bar walks you through it. |
| **Shortcuts** | Your favourite apps, files and sites one click away; a running app comes to the front instead of starting again. Pin from Search or add a copied link (up to 18). With Claude desktop installed, a **Claude** page lists recent Code chats; with Prism meters on, it also shows each account's remaining 5-hour and weekly limit. Only files on your PC are read. With Antigravity installed, its quota shows in its own column (via `agy usage`). |
| **Send to phone** | Scan a QR code and download the files on the shelf over your own Wi-Fi, or send files back. Nothing leaves your network. |
| **Convert** | Video, sound, pictures and GIFs, using [FFmpeg](https://ffmpeg.org) if you have it. |
| **YouTube to MP3/MP4** | Copy a link, open Convert and press a button. Uses [yt-dlp](https://github.com/yt-dlp/yt-dlp) and FFmpeg. For your own videos or ones you are allowed to download. |
| **Blender** | The line fills up while a render runs, and tells you when it is done. Blender running without a window, for example from an AI agent, shows its project, step and time. |
| **Focus** | A study plan with a clock, a daily report, and a small island that grows as you study. Closes the apps you block, silences notifications, and with the small browser extension in the `eklenti` folder also closes Instagram and YouTube Shorts. |
| **Looks** | Four themes, six colours, and backgrounds that move with the sound. |
| **Limit card** (Pause key) | What is left of your Claude and Antigravity limits in one small card. |

![Backgrounds](docs/looks.png)

## Install

1. Download `Perch.exe` from the [latest release](../../releases/latest).
2. Put it in a folder of its own. It keeps its settings next to itself.
3. Open it. Windows may say it does not know the app, because it is not signed: **More info**, then **Run anyway**.

Right-click the bar to start it with Windows or to quit. To remove it, turn off
*Start with Windows* and *Blender progress*, quit, and delete the folder.

Made for Windows 11 on x64. It is written to run on Windows 10 as well, but
that has not been tried yet: please [tell us](../../issues) how it goes.

## Turn things on and off

Open the panel, click the paint palette, then **Features**. Each feature has an
on/off switch with a short note on what it does, how to use it and what it
needs: search, clipboard history, tools, focus mode, screen time, file shelf and
phone, Discord, mail codes. What you turn off disappears from the bar. Search,
Discord and mail also stop working in the background (the bar restarts itself
when you close the panel).

## Send files to and from your phone

1. Drag a file onto the bar.
2. Press **Send to phone**.
3. Point your phone's camera at the QR code and open the link.
4. Tap **Download**. To send something back, tap **Send a file to the computer**.

Both devices must be on the same Wi-Fi. Allow it if Windows asks.

## Which batteries can it show?

It does not matter if the battery is rechargeable or not, only whether the
device reports its level.

| Device | Tested |
|---|---|
| Bluetooth headphones, mice and keyboards that report to Windows | reading works, more models welcome |
| Glorious Model O, O-, D and D- Wireless | Model O |
| Logitech with a Lightspeed, Unifying or Bolt receiver (HID++ 2.0) | not yet |
| Razer wireless mice and keyboards | not yet |
| Xbox compatible wireless controllers, in four steps | not yet |
| Laptops | not yet |

*Not yet* means it was written from public documentation and tested against a
simulated device, not on real hardware. If you own one, an
[issue](../../issues) saying whether it works helps a lot.

Some cheap 2.4 GHz devices never report a level, so no app can show it. Adding
a brand is one function in [`src/devices.rs`](src/devices.rs).

## Privacy

Perch itself goes online for three things only, and only if you set them up: sending your
finished lessons to your own Notion, watching your inbox for verification
codes, and getting permission from Discord. After that it only talks to the
Discord app on your PC, and messages and profile pictures stay in memory, never saved. The inbox is opened read-only over an encrypted connection straight to
your mail provider, mails are checked in memory and never saved. The token and
the app password are kept in Windows Credential Manager. What it keeps stays in its own folder: settings, the
list of file names for search, screen time, the shelf, and the last things you
opened. If the bar crashes it notes the cause there too (`cokme.txt`, `cokme.dmp`)
and sends it nowhere. Delete the folder and it is all gone.
With Antigravity installed, opening the Claude page runs its own `agy usage`
command, which asks Google for your quota.

## Good to know

- Moving windows between desktops uses a part of Windows that is not
  documented. If an update changes it, only that feature stops.
- Files added while Perch was closed show up in search after its next scan.
- An app must show its music to Windows to appear. Spotify and browsers do.

## Build it

You need [Rust](https://rustup.rs) with the Visual Studio C++ build tools.

```powershell
cargo test
cargo build --release
```

`target\release\perch.exe` is the app. The code comments are in Turkish. The
words on screen are in [`src/lang.rs`](src/lang.rs).

## Folders

| Folder | What is in it |
|---|---|
| `src/` | the app, written in Rust |
| `tarayici/` | the browser extension that blocks sites during focus |
| `telefon/` | the page your phone opens |
| `blender/` | the script that reports render progress |
| `testler/` | test helpers |
| `docs/` | pictures for this page |

## Thanks

[qrcodegen](https://www.nayuki.io/page/qr-code-generator-library) draws the QR codes.
[mxw](https://github.com/korkje/mxw), [OpenRazer](https://github.com/openrazer/openrazer)
and the Linux HID++ driver for documenting how these devices talk, and
[VirtualDesktop](https://github.com/MScholtes/VirtualDesktop) for the desktop
interfaces. Perch is not connected to any of the brands named here.
