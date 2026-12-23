const el = (id) => document.getElementById(id);
const tr = !navigator.language || navigator.language.startsWith("tr");
let from = null;
try {
  from = new URL(decodeURIComponent(location.hash.slice(1)));
  if (!/(^|\.)(instagram|youtube)\.com$/.test(from.hostname)) from = null;
} catch {}

const name = !from ? "" : from.hostname.endsWith("instagram.com") ? "Instagram" : "YouTube Shorts";
let state = { on: true, end: 0, name: "", task: "" };

function draw() {
  const left = Math.max(0, Math.ceil(state.end - Date.now() / 1000));
  const mode = state.name ? `${state.name} ${tr ? "modu" : "mode"}` : tr ? "Odak modu" : "Focus mode";
  el("site").textContent = state.on ? (tr ? `${name} şu an kapalı` : `${name} is closed for now`) : "";
  el("title").textContent = state.on ? mode : tr ? "Şimdi serbest" : "You are free now";
  el("time").textContent = state.on && state.end ? `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}` : "";
  el("task").textContent = state.on ? state.task : "";
  el("go").textContent = state.on ? (tr ? "Derse dön" : "Back to work") : tr ? `${name} sayfasını aç` : `Open ${name}`;
  el("go").hidden = !state.on && !from;
}

async function refresh() {
  state = (await chrome.runtime.sendMessage("durum").catch(() => null)) ?? state;
  draw();
}

el("go").onclick = () => {
  if (!state.on && from) location.href = from.href;
  else chrome.runtime.sendMessage("kapat");
};
refresh();
setInterval(refresh, 3000);
setInterval(draw, 1000);
