// PCBar'ın durumunu okur. PCBar bu klasöre küçük bir dosya yazar; eklenti
// hiçbir yere bağlanmaz ve gezdiğin sayfaları kaydetmez.

const FREE = { on: false };

async function state() {
  try {
    const url = chrome.runtime.getURL("durum.json") + "?" + Date.now();
    const s = await (await fetch(url, { cache: "no-store" })).json();
    // PCBar beklenmedik şekilde kapandıysa yasak sonsuza dek sürmesin.
    return s.on && Date.now() / 1000 < s.end + 60 ? s : FREE;
  } catch {
    return FREE;
  }
}

chrome.runtime.onMessage.addListener((message, sender, reply) => {
  if (message === "durum") {
    state().then(reply);
    return true;
  }
  if (message === "kapat" && sender.tab?.id) {
    // Son sekmeyse pencere kapanmasın.
    chrome.tabs.query({ windowId: sender.tab.windowId }).then((all) =>
      all.length > 1 ? chrome.tabs.remove(sender.tab.id) : chrome.tabs.update(sender.tab.id, { url: "chrome://newtab" }),
    );
  }
  if (message?.block && sender.tab?.id) {
    const page = chrome.runtime.getURL("engel.html") + "#" + encodeURIComponent(message.block);
    chrome.tabs.update(sender.tab.id, { url: page });
  }
});
