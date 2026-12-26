//! What is playing, from whichever app plays it.
use crate::image::{self, Pixels};
use crate::Post;
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::Instant;
use windows::core::*;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::*;
use windows::Storage::Streams::*;

type Session = GlobalSystemMediaTransportControlsSession;
type Manager = GlobalSystemMediaTransportControlsSessionManager;

#[derive(Clone, Debug)]
pub struct Track {
    pub app: String,
    /// Which session of that app this is, when an app offers more than
    /// one (two browser windows, say). Together with `app` it names
    /// the player a command is for.
    pub nth: usize,
    pub title: String,
    pub artist: String,
    pub cover: Option<Arc<Pixels>>,
    pub playing: bool,
    /// Seconds at the moment `at`.
    pub position: f64,
    pub duration: f64,
    pub at: Instant,
    pub can_next: bool,
    pub can_prev: bool,
    pub can_seek: bool,
    /// How many apps offer something to play.
    pub sources: usize,
}
impl Track {
    pub fn now(&self) -> f64 {
        let p = self.position + if self.playing { self.at.elapsed().as_secs_f64() } else { 0.0 };
        if self.duration > 0.0 {
            p.min(self.duration)
        } else {
            p
        }
    }
}
impl PartialEq for Track {
    fn eq(&self, o: &Self) -> bool {
        let same_cover = match (&self.cover, &o.cover) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        same_cover
            && (&self.app, self.nth, &self.title, &self.artist, self.playing, self.duration, self.can_next, self.can_prev, self.can_seek, self.sources)
                == (&o.app, o.nth, &o.title, &o.artist, o.playing, o.duration, o.can_next, o.can_prev, o.can_seek, o.sources)
            && (self.now() - o.now()).abs() < 1.5
    }
}

/// Every player there is, and the one the pill follows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Players {
    pub current: Option<Track>,
    /// One per session with something to play, the current one included.
    pub all: Vec<Track>,
}

/// One thing to tell a player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    Toggle,
    Next,
    Prev,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    /// Sessions came or went; look again.
    Sessions,
    /// Something about one of them changed.
    Changed,
    /// Title or cover changed somewhere; read them again.
    Song,
    /// Title or cover of one named player changed.
    SongFor(String, usize),
    Toggle,
    Next,
    Prev,
    Seek(f64),
    /// Tell this player, not whichever one the pill follows: the app,
    /// which of its sessions, and what to do. The pill follows it after.
    For(String, usize, Control),
    /// Follow the next app that has something to play.
    Other,
}

const TICKS: f64 = 1e7;

fn cover(r: &IRandomAccessStreamReference) -> Option<Pixels> {
    let s = r.OpenReadAsync().ok()?.join().ok()?;
    let n = s.Size().ok()?;
    if n == 0 || n > 20_000_000 {
        return None;
    }
    let rd = DataReader::CreateDataReader(&s.GetInputStreamAt(0).ok()?).ok()?;
    rd.LoadAsync(n as u32).ok()?.join().ok()?;
    let mut b = vec![0u8; n as usize];
    rd.ReadBytes(&mut b).ok()?;
    image::decode(&b, 400).ok()
}

struct Watch {
    session: Session,
    tokens: [i64; 3],
}
impl Watch {
    fn new(session: Session, tx: &Sender<Cmd>, app: String, nth: usize) -> Result<Watch> {
        let send = |c: Cmd| {
            let tx = tx.clone();
            move || {
                let _ = tx.send(c.clone());
                Ok(())
            }
        };
        let (a, b, c) = (send(Cmd::SongFor(app, nth)), send(Cmd::Changed), send(Cmd::Changed));
        let tokens = [
            session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| a()))?,
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| b()))?,
            session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| c()))?,
        ];
        Ok(Watch { session, tokens })
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.tokens[0]);
        let _ = self.session.RemovePlaybackInfoChanged(self.tokens[1]);
        let _ = self.session.RemoveTimelinePropertiesChanged(self.tokens[2]);
    }
}

fn read(s: &Session, song: &(String, String, Option<Arc<Pixels>>), sources: usize, nth: usize) -> Result<Track> {
    let i = s.GetPlaybackInfo()?;
    let c = i.Controls()?;
    let t = s.GetTimelineProperties()?;
    let playing = i.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let end = t.EndTime()?.Duration as f64 / TICKS - t.StartTime()?.Duration as f64 / TICKS;
    // The position is as old as its timestamp says.
    let stamp = t.LastUpdatedTime()?.UniversalTime as f64 / TICKS - 11_644_473_600.0;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let age = if playing && stamp > 1e9 { (now - stamp).clamp(0.0, 6.0 * 3600.0) } else { 0.0 };
    Ok(Track {
        app: s.SourceAppUserModelId()?.to_string(),
        nth,
        title: song.0.clone(),
        artist: song.1.clone(),
        cover: song.2.clone(),
        playing,
        position: (t.Position()?.Duration as f64 / TICKS + age).max(0.0),
        duration: end.max(0.0),
        at: Instant::now(),
        can_next: c.IsNextEnabled()?,
        can_prev: c.IsPreviousEnabled()?,
        can_seek: c.IsPlaybackPositionEnabled()? && end > 0.0,
        sources,
    })
}

pub fn start(post: Post<Players>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let own = tx.clone();
    crate::util::thread("media", move || {
        let Ok(m) = Manager::RequestAsync().and_then(|a| a.join()) else { return };
        let send = own.clone();
        let _ = m.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            let _ = send.send(Cmd::Sessions);
            Ok(())
        }));
        let send = own.clone();
        let _ = m.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            let _ = send.send(Cmd::Sessions);
            Ok(())
        }));
        type Song = (String, String, Option<Arc<Pixels>>);
        // Every session is watched, not only the followed one, so each
        // player can be shown and told what to do by name. `songs` stands
        // beside `watched`, one entry per session.
        let mut watched: Vec<Session> = vec![];
        let mut _watches: Vec<Watch> = vec![];
        let mut songs: Vec<Song> = vec![];
        let mut picked: Option<(String, usize)> = None;
        let mut last = Players::default();
        let mut cmd = Cmd::Sessions;
        loop {
            let all: Vec<Session> = m.GetSessions().map(|v| v.into_iter().collect()).unwrap_or_default();
            let name = |s: &Session| s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();
            // Which session of its app each one is, in the order Windows lists them.
            let nth = |at: usize| all[..at].iter().filter(|s| name(s) == name(&all[at])).count();
            let find = |app: &str, n: usize| (0..all.len()).find(|&i| name(&all[i]) == app && nth(i) == n);
            let mut reread: Vec<usize> = vec![];
            if all != watched {
                // Sessions came or went. Keep the songs of the ones that
                // stayed, by app and number; read the new ones.
                let old: Vec<((String, usize), Song)> = watched
                    .iter()
                    .enumerate()
                    .map(|(i, s)| {
                        (
                            (name(s), {
                                let n = watched[..i].iter().filter(|x| name(x) == name(s)).count();
                                n
                            }),
                            songs.get(i).cloned().unwrap_or_default(),
                        )
                    })
                    .collect();
                songs = (0..all.len())
                    .map(|i| match old.iter().find(|(k, _)| *k == (name(&all[i]), nth(i))) {
                        Some((_, song)) => song.clone(),
                        None => {
                            reread.push(i);
                            Song::default()
                        }
                    })
                    .collect();
                _watches = all.iter().enumerate().filter_map(|(i, s)| Watch::new(s.clone(), &own, name(s), nth(i)).ok()).collect();
                watched = all.clone();
            }
            // The player the pill follows: the picked one while it is
            // there, else the one Windows calls current.
            let mut chosen = picked.as_ref().and_then(|(app, n)| find(app, *n)).or_else(|| m.GetCurrentSession().ok().and_then(|c| all.iter().position(|s| *s == c)));
            if cmd == Cmd::Other && all.len() > 1 {
                let at = chosen.map_or(0, |i| (i + 1) % all.len());
                picked = Some((name(&all[at]), nth(at)));
                chosen = Some(at);
                reread.push(at);
            }
            let tell = |s: &Session, c: Control| {
                let _ = match c {
                    Control::Toggle => s.TryTogglePlayPauseAsync().map(|_| ()),
                    Control::Next => s.TrySkipNextAsync().map(|_| ()),
                    Control::Prev => s.TrySkipPreviousAsync().map(|_| ()),
                };
            };
            match &cmd {
                Cmd::Toggle => {
                    if let Some(s) = chosen.and_then(|i| all.get(i)) {
                        tell(s, Control::Toggle);
                    }
                }
                Cmd::Next => {
                    if let Some(s) = chosen.and_then(|i| all.get(i)) {
                        tell(s, Control::Next);
                    }
                }
                Cmd::Prev => {
                    if let Some(s) = chosen.and_then(|i| all.get(i)) {
                        tell(s, Control::Prev);
                    }
                }
                Cmd::Seek(t) => {
                    if let Some(s) = chosen.and_then(|i| all.get(i)) {
                        let _ = s.TryChangePlaybackPositionAsync((t * TICKS) as i64);
                    }
                }
                Cmd::For(app, n, c) => {
                    if let Some(i) = find(app, *n) {
                        tell(&all[i], *c);
                        // The pill follows the player that was just told.
                        picked = Some((app.clone(), *n));
                        chosen = Some(i);
                    }
                }
                Cmd::Song => reread.extend(0..all.len()),
                Cmd::SongFor(app, n) => match find(app, *n) {
                    Some(i) => reread.push(i),
                    None => reread.extend(0..all.len()),
                },
                _ => {}
            }
            reread.sort_unstable();
            reread.dedup();
            for i in reread {
                let (Some(s), Some(song)) = (all.get(i), songs.get_mut(i)) else { continue };
                if let Ok(p) = s.TryGetMediaPropertiesAsync().and_then(|a| a.join()) {
                    let title = p.Title().map(|t| t.to_string()).unwrap_or_default();
                    let artist = p.Artist().map(|t| t.to_string()).unwrap_or_default();
                    let new = p.Thumbnail().ok().and_then(|t| cover(&t));
                    // Keep the same picture object when nothing changed, so nothing is redrawn.
                    let keep = song.0 == title && song.1 == artist && song.2.as_deref() == new.as_ref();
                    if !keep {
                        *song = (title, artist, new.map(Arc::new));
                    }
                }
            }
            let tracks: Vec<Track> = all.iter().enumerate().filter_map(|(i, s)| read(s, songs.get(i)?, all.len(), nth(i)).ok()).filter(|t| !t.title.is_empty()).collect();
            let current = chosen.and_then(|i| tracks.iter().find(|t| t.app == name(&all[i]) && t.nth == nth(i)).cloned());
            let now = Players { current, all: tracks };
            if now != last {
                last = now.clone();
                post(now);
            }
            cmd = match rx.recv() {
                Ok(c) => c,
                Err(_) => break,
            };
            // Players announce every change several times over.
            while cmd == Cmd::Changed {
                match rx.try_recv() {
                    Ok(c) => cmd = c,
                    Err(_) => break,
                }
            }
        }
    });
    tx
}
