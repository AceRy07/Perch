// Instagram ve YouTube sayfalarında çalışır.

const instagram = location.hostname.endsWith("instagram.com");
const banned = () => instagram || /^\/shorts(\/|$)/.test(location.pathname);

// Ders sırasında YouTube'da Shorts rafları ve düğmeleri de görünmesin.
const HIDE = `
  ytd-reel-shelf-renderer, ytd-rich-shelf-renderer[is-shorts], grid-shelf-view-model,
  ytd-guide-entry-renderer:has(a[title="Shorts"]), ytd-mini-guide-entry-renderer[aria-label="Shorts"],
  ytd-video-renderer:has(a[href^="/shorts/"]), ytd-rich-item-renderer:has(a[href^="/shorts/"]),
  ytd-compact-video-renderer:has(a[href^="/shorts/"]), yt-tab-shape[tab-title="Shorts"] { display: none !important; }`;

const hidden = document.createElement("style");
const cover = document.createElement("style");
hidden.textContent = HIDE;
cover.textContent = "html { visibility: hidden !important; }";

let sent = false;

async function check() {
  let state = { on: false };
  try {
    state = (await chrome.runtime.sendMessage("durum")) ?? state;
  } catch {
    // Eklenti yenilendi veya kaldırıldı: bu sekmede artık yapacak iş yok.
    clearInterval(timer);
  }
  if (state.on && banned()) {
    if (!sent) {
      sent = true;
      document.querySelectorAll("video, audio").forEach((m) => m.pause());
      chrome.runtime.sendMessage({ block: location.href });
    }
    return;
  }
  sent = false;
  cover.remove();
  if (state.on) document.documentElement.append(hidden);
  else hidden.remove();
}

// Cevap gelene kadar yasak sayfa bir an bile görünmesin.
if (banned()) document.documentElement.append(cover);
// YouTube sayfa yenilemeden Shorts'a geçebilir.
document.addEventListener("yt-navigate-start", check, true);
document.addEventListener("yt-navigate-finish", check, true);
const timer = setInterval(check, 1500);
check();
