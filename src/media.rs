//! Çalan müzik. Windows haber verdikçe çalışır, kendiliğinden yoklama yapmaz.

use crate::cover::{self, Cover};
use crate::logic::{Media, Player, Track, app_name, keep_pin, pick_session};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::Result;

pub enum Cmd {
    Refresh,
    /// Şarkı bilgisi veya kapağı değişti.
    Song,
    /// Oynatıcı açıldı veya kapandı.
    Sessions,
    Toggle,
    /// Yalnızca başlatır; çalıyorsa dokunmaz.
    Play,
    Next,
    Prev,
    Seek(f64),
    /// Bu oynatıcıyı göster.
    Show(String),
}

struct Subscription {
    id: String,
    session: Session,
    tokens: [i64; 2],
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.tokens[0]);
        let _ = self.session.RemoveTimelinePropertiesChanged(self.tokens[1]);
    }
}

/// Bir oynatıcının başlayıp durmasını dinler. Gösterilmeyenler de dinlenir,
/// yoksa bar yeni çalmaya başlayan uygulamaya geçemezdi.
struct Watch {
    session: Session,
    token: i64,
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.session.RemovePlaybackInfoChanged(self.token);
    }
}

fn watch_all(manager: &Manager, tx: &Sender<Cmd>) -> Result<Vec<Watch>> {
    crate::recorder::step("oynatici");
    manager
        .GetSessions()?
        .into_iter()
        .map(|session| {
            let t = tx.clone();
            let token = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                let _ = t.send(Cmd::Refresh);
                Ok(())
            }))?;
            Ok(Watch { session, token })
        })
        .collect()
}

/// Müzik iş parçacığını başlatır. Her değişiklikte `publish` çağrılır.
pub fn start(publish: impl Fn(Media) + Send + 'static) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let events = tx.clone();
    std::thread::spawn(move || {
        // Müzik servisi açılamazsa bar müziksiz çalışmaya devam eder.
        if run(&events, &rx, &publish).is_err() {
            publish(Media::default());
        }
    });
    tx
}

fn run(tx: &Sender<Cmd>, rx: &Receiver<Cmd>, publish: &impl Fn(Media)) -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let manager = Manager::RequestAsync()?.join()?;
    let t = tx.clone();
    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        let _ = t.send(Cmd::Refresh);
        Ok(())
    }))?;

    let t = tx.clone();
    manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        let _ = t.send(Cmd::Sessions);
        Ok(())
    }))?;

    let mut current: Option<Subscription> = None;
    let mut last: Option<Media> = None;
    let mut pin: Option<String> = None;
    let mut before: Vec<(String, bool)> = Vec::new();
    let mut _watches = Vec::new();
    let mut art: Option<Arc<Cover>> = None;
    let mut cmd = Cmd::Sessions;
    loop {
        // Şarkı değişince olaylar art arda gelir; hepsini tek okumada topla.
        let mut song = false;
        while matches!(cmd, Cmd::Refresh | Cmd::Song) {
            song |= matches!(cmd, Cmd::Song);
            match rx.try_recv() {
                Ok(c) => cmd = c,
                Err(_) => break,
            }
        }
        if matches!(cmd, Cmd::Sessions) {
            _watches = watch_all(&manager, tx).unwrap_or_default();
        }
        let shown = current.as_ref().map(|c| c.id.clone());
        let (all, list) = sessions(&manager);
        if let Cmd::Show(id) = &cmd {
            pin = Some(id.clone());
        }
        pin = pin.filter(|p| keep_pin(p, &before, &list));
        let picked = match &pin {
            Some(p) => list.iter().position(|l| l.0 == *p),
            None => {
                let current = manager.GetCurrentSession().ok().map(|s| id_of(&s));
                pick_session(&list, shown.as_deref(), current.as_deref())
            }
        };
        let next = picked.map(|i| (list[i].0.clone(), all[i].clone()));
        // Aynı uygulama kapanıp açıldıysa eski oturum ölüdür, yeniden abone ol.
        if matches!(cmd, Cmd::Sessions) || next.as_ref().map(|n| &n.0) != shown.as_ref() {
            current = next.and_then(|(id, s)| subscribe(id, s, tx).ok());
            song = true;
        }
        let session = current.as_ref().map(|c| &c.session);
        if let Some(s) = session {
            // Elle seçilen oynatıcı başlatılınca diğerleri susar, iki ses üst üste binmez.
            let starts = matches!(cmd, Cmd::Toggle | Cmd::Play) && pin.is_some() && !playing(s);
            if starts {
                for other in all.iter().filter(|o| playing(o)) {
                    let _ = other.TryPauseAsync().and_then(|a| a.join());
                }
            }
            let _ = execute(s, &cmd);
        }
        if song {
            // Kapak olmayabilir; o zaman nota simgesi gösterilir.
            art = session.and_then(|s| read_cover(s).ok()).map(Arc::new);
        }
        let track = session.and_then(|s| read(s).ok()).map(|t| Track { cover: art.clone(), ..t });
        let mut players: Vec<Player> = Vec::new();
        for (id, playing) in &list {
            if !players.iter().any(|p| p.id == *id) {
                players.push(Player { id: id.clone(), name: app_name(id), playing: *playing });
            }
        }
        let media = Media { track, players, shown: current.as_ref().map(|c| c.id.clone()) };
        if last.as_ref() != Some(&media) {
            publish(media.clone());
            last = Some(media);
        }
        before = list;
        match rx.recv() {
            Ok(c) => cmd = c,
            Err(_) => return Ok(()),
        }
    }
}

fn id_of(s: &Session) -> String {
    s.SourceAppUserModelId().map(|h| h.to_string_lossy()).unwrap_or_default()
}

fn playing(s: &Session) -> bool {
    s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()) == Ok(Status::Playing)
}

/// Bütün oynatıcılar; yanında kimliği ve çalıp çalmadığı.
fn sessions(manager: &Manager) -> (Vec<Session>, Vec<(String, bool)>) {
    let all: Vec<Session> = manager.GetSessions().map(|s| s.into_iter().collect()).unwrap_or_default();
    let list = all.iter().map(|s| (id_of(s), playing(s))).collect();
    (all, list)
}

fn subscribe(id: String, session: Session, tx: &Sender<Cmd>) -> Result<Subscription> {
    let (a, b) = (tx.clone(), tx.clone());
    let tokens = [
        session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            let _ = a.send(Cmd::Song);
            Ok(())
        }))?,
        session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
            let _ = b.send(Cmd::Refresh);
            Ok(())
        }))?,
    ];
    Ok(Subscription { id, session, tokens })
}

fn execute(s: &Session, cmd: &Cmd) -> Result<()> {
    match cmd {
        Cmd::Refresh | Cmd::Song | Cmd::Sessions | Cmd::Show(_) => return Ok(()),
        Cmd::Toggle => s.TryTogglePlayPauseAsync()?.join()?,
        Cmd::Play => s.TryPlayAsync()?.join()?,
        Cmd::Next => s.TrySkipNextAsync()?.join()?,
        Cmd::Prev => s.TrySkipPreviousAsync()?.join()?,
        Cmd::Seek(secs) => s.TryChangePlaybackPositionAsync((secs * 1e7) as i64)?.join()?,
    };
    Ok(())
}

fn read_cover(s: &Session) -> Result<Cover> {
    cover::load(&s.TryGetMediaPropertiesAsync()?.join()?.Thumbnail()?)
}

fn read(s: &Session) -> Result<Track> {
    crate::recorder::step("sarki");
    let props = s.TryGetMediaPropertiesAsync()?.join()?;
    let info = s.GetPlaybackInfo()?;
    let time = s.GetTimelineProperties()?;
    let secs = |t: i64| t as f64 / 1e7;
    Ok(Track {
        title: props.Title()?.to_string_lossy(),
        artist: props.Artist()?.to_string_lossy(),
        source: app_name(&s.SourceAppUserModelId()?.to_string_lossy()),
        pos: secs(time.Position()?.duration),
        dur: secs(time.EndTime()?.duration),
        rate: info.PlaybackRate().and_then(|r| r.Value()).unwrap_or(1.0),
        playing: info.PlaybackStatus()? == Status::Playing,
        can_seek: info.Controls()?.IsPlaybackPositionEnabled()?,
        updated: time.LastUpdatedTime()?.universal_time,
        cover: None,
    })
}
