mod volume;
mod yandex;
use super::*;
use std::sync::Arc;
pub use volume::Change;
use windows::Media::MediaPlaybackAutoRepeatMode as RepeatMode;
use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Win32::System::WinRT::*,
};

pub const UPDATED: u32 = WM_APP + 14;
pub const TICK: usize = 7;
pub const SIDE: i32 = 192;
#[derive(Clone, Copy, PartialEq)]
pub enum Control {
    Equalizer,
    Previous,
    Toggle,
    Next,
    Repeat,
    Shuffle,
    Seek(u8),
}
enum Command {
    Enable(bool),
    Refresh,
    Metadata,
    Press(Control),
    Mix(String, Change),
    RefreshMixer,
    Stop,
}
#[derive(Clone, Default, PartialEq)]
pub struct Track {
    pub title: String,
    pub source: String,
    pub equalizer: bool,
    pub audio: Option<(u8, bool)>,
    pub artist: String,
    pub cover: Option<Arc<[u8]>>,
    pub playing: bool,
    pub controls: [bool; 3],
    pub repeat: Option<RepeatMode>,
    pub shuffle: Option<bool>,
    pub seek: bool,
    pub duration: i64,
    position: i64,
    stamp: i64,
    rate: f64,
}
fn now() -> i64 {
    let mut time = FILETIME::default();
    unsafe { windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime(&mut time) };
    ((time.dwHighDateTime as i64) << 32) | time.dwLowDateTime as i64
}
impl Track {
    pub fn position(&self) -> i64 {
        let elapsed = if self.playing && self.stamp > 0 {
            ((now() - self.stamp).max(0) as f64 * self.rate) as i64
        } else {
            0
        };
        self.position
            .saturating_add(elapsed)
            .clamp(0, self.duration)
    }
    pub fn label(&self) -> String {
        if self.artist.is_empty() {
            self.title.clone()
        } else {
            format!("{}  ·  {}", self.title, self.artist)
        }
    }
}
thread_local! {
    pub static CURRENT:RefCell<Option<Track>>=const{RefCell::new(None)};
    static TX:RefCell<Option<mpsc::Sender<Command>>>=const{RefCell::new(None)};
}
static MAIL: Mutex<Option<Track>> = Mutex::new(None);
fn send(c: Command) {
    TX.with_borrow(|tx| {
        if let Some(tx) = tx {
            let _ = tx.send(c);
        }
    })
}
pub fn mix(source: String, c: Change) {
    send(Command::Mix(source, c))
}
pub fn refresh_mixer() {
    send(Command::RefreshMixer)
}
pub fn press(c: Control) {
    send(Command::Press(c))
}
pub fn enable(on: bool) {
    send(Command::Enable(on))
}
pub fn stop() {
    send(Command::Stop);
    TX.take();
}
pub unsafe fn changed() {
    let next = MAIL.lock().unwrap().clone();
    let empty = next.is_none();
    let old = CURRENT.replace(next);
    if CURRENT.with_borrow(|current| {
        current.as_ref().map(|t| (&t.title, &t.artist, t.playing))
            != old.as_ref().map(|t| (&t.title, &t.artist, t.playing))
    }) {
        for b in bars() {
            InvalidateRect(b.hwnd, null(), 0);
        }
    }
    if let Some((h, Item::Music)) = popup() {
        if empty {
            hide_popup(false)
        } else {
            InvalidateRect(h, null(), 0);
        }
    }
}
fn priority(status: Status) -> u8 {
    match status {
        Status::Playing => 2,
        Status::Paused => 1,
        _ => 0,
    }
}
fn choose(manager: &Manager) -> Option<Session> {
    let mut best = None;
    let mut rank = 0;
    for session in manager
        .GetCurrentSession()
        .ok()
        .into_iter()
        .chain(manager.GetSessions().ok().into_iter().flatten())
    {
        let Ok(status) = session.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()) else {
            continue;
        };
        if priority(status) > rank {
            rank = priority(status);
            best = Some(session);
            if rank == 2 {
                break;
            }
        }
    }
    best
}
struct Watch {
    session: Session,
    playback: Option<i64>,
    media: Option<i64>,
    timeline: Option<i64>,
}
impl Watch {
    fn new(session: Session, tx: &mpsc::Sender<Command>) -> Self {
        let sender = tx.clone();
        let playback = session
            .PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                let _ = sender.send(Command::Refresh);
                Ok(())
            }))
            .ok();
        let sender = tx.clone();
        let media = session
            .MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                let _ = sender.send(Command::Metadata);
                Ok(())
            }))
            .ok();
        let sender = tx.clone();
        let timeline = session
            .TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                let _ = sender.send(Command::Refresh);
                Ok(())
            }))
            .ok();
        Self {
            session,
            playback,
            media,
            timeline,
        }
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(t) = self.playback {
            let _ = self.session.RemovePlaybackInfoChanged(t);
        }
        if let Some(t) = self.media {
            let _ = self.session.RemoveMediaPropertiesChanged(t);
        }
        if let Some(t) = self.timeline {
            let _ = self.session.RemoveTimelinePropertiesChanged(t);
        }
    }
}
fn read(session: &Session, previous: Option<&Track>, metadata: bool) -> Option<Track> {
    let info = session.GetPlaybackInfo().ok()?;
    let status = info.PlaybackStatus().ok()?;
    if priority(status) == 0 {
        return None;
    }
    let mut t = previous.cloned().unwrap_or_default();
    if metadata || t.title.is_empty() {
        if let Ok(props) = session
            .TryGetMediaPropertiesAsync()
            .and_then(|op| op.join())
        {
            let title = props.Title().unwrap_or_default().to_string_lossy();
            let artist = props.Artist().unwrap_or_default().to_string_lossy();
            if !title.trim().is_empty() {
                t.title = title;
                t.artist = artist;
                t.cover = props
                    .Thumbnail()
                    .and_then(|v| v.OpenReadAsync())
                    .and_then(|op| op.join())
                    .and_then(|stream| notifications::decode(&stream, SIDE))
                    .ok()
                    .flatten();
            }
        }
        if t.title.is_empty() {
            return None;
        }
    }
    t.source = session
        .SourceAppUserModelId()
        .unwrap_or_default()
        .to_string_lossy();
    t.playing = status == Status::Playing;
    t.rate = info.PlaybackRate().and_then(|r| r.Value()).unwrap_or(1.);
    t.equalizer = false;
    t.repeat = None;
    t.shuffle = None;
    t.seek = false;
    if let Ok(c) = info.Controls() {
        if c.IsRepeatEnabled().unwrap_or(false) {
            t.repeat = Some(
                info.AutoRepeatMode()
                    .and_then(|v| v.Value())
                    .unwrap_or(RepeatMode::None),
            );
        }
        if c.IsShuffleEnabled().unwrap_or(false) {
            t.shuffle = Some(
                info.IsShuffleActive()
                    .and_then(|v| v.Value())
                    .unwrap_or(false),
            );
        }
        t.seek = c.IsPlaybackPositionEnabled().unwrap_or(false);
        let play = if t.playing {
            c.IsPauseEnabled()
        } else {
            c.IsPlayEnabled()
        };
        t.controls = [
            c.IsPreviousEnabled().unwrap_or(false),
            play.unwrap_or(false) || c.IsPlayPauseToggleEnabled().unwrap_or(false),
            c.IsNextEnabled().unwrap_or(false),
        ];
    }
    t.duration = 0;
    if let Ok(line) = session.GetTimelineProperties() {
        let start = line.StartTime().unwrap_or_default().Duration;
        t.duration = line
            .EndTime()
            .unwrap_or_default()
            .Duration
            .saturating_sub(start)
            .max(0);
        t.position = line
            .Position()
            .unwrap_or_default()
            .Duration
            .saturating_sub(start);
        t.stamp = line.LastUpdatedTime().unwrap_or_default().UniversalTime;
    }
    Some(t)
}
fn next_repeat(mode: RepeatMode) -> RepeatMode {
    match mode {
        RepeatMode::None => RepeatMode::List,
        RepeatMode::List => RepeatMode::Track,
        _ => RepeatMode::None,
    }
}
fn seek_time(start: i64, end: i64, percent: u8) -> Option<i64> {
    (end > start).then(|| {
        (start as i128 + (end as i128 - start as i128) * percent.min(100) as i128 / 100) as i64
    })
}
fn command(session: &Session, c: Control) {
    let Ok(i) = session.GetPlaybackInfo() else {
        return;
    };
    let op = match c {
        Control::Equalizer => return,
        Control::Repeat => session.TryChangeAutoRepeatModeAsync(next_repeat(
            i.AutoRepeatMode()
                .and_then(|v| v.Value())
                .unwrap_or(RepeatMode::None),
        )),
        Control::Shuffle => session.TryChangeShuffleActiveAsync(
            !i.IsShuffleActive().and_then(|v| v.Value()).unwrap_or(false),
        ),
        Control::Seek(percent) => {
            let Ok(line) = session.GetTimelineProperties() else {
                return;
            };
            let (Ok(start), Ok(end)) = (line.StartTime(), line.EndTime()) else {
                return;
            };
            let Some(mut time) = seek_time(start.Duration, end.Duration, percent) else {
                return;
            };
            if let (Ok(min), Ok(max)) = (line.MinSeekTime(), line.MaxSeekTime()) {
                if min.Duration < max.Duration {
                    time = time.clamp(min.Duration, max.Duration);
                }
            }
            session.TryChangePlaybackPositionAsync(time)
        }
        Control::Next => session.TrySkipNextAsync(),
        Control::Previous => session.TrySkipPreviousAsync(),
        Control::Toggle
            if i.Controls()
                .and_then(|c| c.IsPlayPauseToggleEnabled())
                .unwrap_or(false) =>
        {
            session.TryTogglePlayPauseAsync()
        }
        Control::Toggle if i.PlaybackStatus() == Ok(Status::Playing) => session.TryPauseAsync(),
        Control::Toggle => session.TryPlayAsync(),
    };
    let _ = op.and_then(|v| v.join());
}
// Some players publish the new title before updating their thumbnail.
// Hold back the previous bitmap until a fresh read confirms a shared album cover.
#[derive(Default)]
struct Artwork {
    pending: Option<(Instant, Option<Arc<[u8]>>)>,
}
impl Artwork {
    fn filter(&mut self, old: Option<&Track>, t: &mut Track, now: Instant, metadata: bool) {
        if old.is_none_or(|o| o.title != t.title || o.artist != t.artist) {
            let previous = old
                .and_then(|o| o.cover.clone())
                .or_else(|| self.pending.take().and_then(|(_, art)| art));
            self.pending = Some((now + Duration::from_millis(1000), previous));
        }
        if let Some((deadline, previous)) = &self.pending {
            if metadata && now >= *deadline {
                self.pending = None;
            } else if *previous == t.cover {
                t.cover = None;
            }
        }
    }
}
fn worker(root: isize, tx: mpsc::Sender<Command>, rx: mpsc::Receiver<Command>) {
    let Ok(manager) = Manager::RequestAsync().and_then(|op| op.join()) else {
        return;
    };
    let sender = tx.clone();
    let current = manager
        .CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            let _ = sender.send(Command::Refresh);
            Ok(())
        }))
        .ok();
    let sender = tx.clone();
    let sessions = manager
        .SessionsChanged(&TypedEventHandler::new(move |_, _| {
            let _ = sender.send(Command::Refresh);
            Ok(())
        }))
        .ok();
    let mut adapter = None::<yandex::Player>;
    let mut enabled = false;
    let mut watch: Option<Watch> = None;
    let mut last: Option<Track> = None;
    let mut mixer = None::<volume::Mixer>;
    let mut artwork = Artwork::default();
    loop {
        let mut metadata = false;
        let cmd = if enabled {
            let delay = artwork.pending.as_ref().map_or_else(
                || Duration::from_secs(if watch.is_some() { 4 } else { 15 }),
                |(deadline, _)| deadline.saturating_duration_since(Instant::now()),
            );
            rx.recv_timeout(delay).unwrap_or(Command::Metadata)
        } else {
            rx.recv().unwrap_or(Command::Stop)
        };
        let refresh_mixer = matches!(cmd, Command::RefreshMixer);
        match cmd {
            Command::RefreshMixer => {}
            Command::Mix(source, c) => {
                if let (Some(m), Some(t)) = (&mixer, &mut last) {
                    if t.source == source {
                        m.change(&source, c);
                        t.audio = m.read();
                        *MAIL.lock().unwrap() = last.clone();
                        unsafe {
                            PostMessageW(root as HWND, UPDATED, 0, 0);
                        }
                    }
                }
                continue;
            }
            Command::Stop => break,
            Command::Enable(v) => enabled = v,
            Command::Metadata => metadata = true,
            Command::Press(c) => {
                if let Some(w) = &watch {
                    if !adapter
                        .as_ref()
                        .zip(last.as_ref())
                        .is_some_and(|(p, t)| p.press(t, c))
                    {
                        command(&w.session, c)
                    }
                }
            }
            Command::Refresh => {}
        }
        let started = Instant::now();
        metadata |= artwork
            .pending
            .as_ref()
            .is_some_and(|(deadline, _)| started >= *deadline);
        let selected = if enabled { choose(&manager) } else { None };
        let same = watch.as_ref().map(|w| &w.session) == selected.as_ref();
        if !same {
            adapter = None;
            mixer = None;
            watch = selected.map(|s| Watch::new(s, &tx));
        }
        let next = watch.as_ref().and_then(|w| {
            let mut t = read(
                &w.session,
                if same { last.as_ref() } else { None },
                metadata,
            )?;
            if !same
                || refresh_mixer
                || metadata
                || last
                    .as_ref()
                    .is_none_or(|old| old.source != t.source || old.playing != t.playing)
            {
                mixer = volume::Mixer::find(&t.source);
            }
            t.audio = mixer.as_ref().and_then(volume::Mixer::read);
            artwork.filter(last.as_ref(), &mut t, started, metadata);
            yandex::supplement(&mut adapter, &w.session, &mut t);
            Some(t)
        });
        if next.is_none() {
            artwork.pending = None;
        }
        if next != last {
            last = next;
            *MAIL.lock().unwrap() = last.clone();
            unsafe {
                PostMessageW(root as HWND, UPDATED, 0, 0);
            }
        }
    }
    if let Some(t) = sessions {
        let _ = manager.RemoveSessionsChanged(t);
    }
    if let Some(t) = current {
        let _ = manager.RemoveCurrentSessionChanged(t);
    }
}
pub fn start(root: isize) -> std::thread::JoinHandle<()> {
    let (tx, rx) = mpsc::channel();
    TX.replace(Some(tx.clone()));
    std::thread::spawn(move || unsafe {
        if RoInitialize(RO_INIT_MULTITHREADED).is_ok() {
            worker(root, tx, rx);
            RoUninitialize();
        }
    })
}
#[test]
fn keep_paused() {
    assert!(priority(Status::Playing) > priority(Status::Paused));
    assert_ne!(priority(Status::Paused), 0);
    assert_eq!(priority(Status::Stopped), 0);
    assert_eq!(priority(Status::Closed), 0);
    let t = Track {
        duration: 900_000_000,
        position: 30_000_000,
        stamp: 1,
        rate: 1.,
        ..Default::default()
    };
    assert_eq!(t.position(), 30_000_000);
}
#[test]
#[ignore = "Read-only Windows media session check"]
fn live_music() {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED).unwrap() };
    let manager = Manager::RequestAsync().unwrap().join().unwrap();
    let track = choose(&manager).and_then(|s| read(&s, None, true));
    eprintln!(
        "sessions={} track={} playing={} cover={}",
        manager.GetSessions().unwrap().Size().unwrap(),
        track.is_some(),
        track.as_ref().is_some_and(|t| t.playing),
        track.as_ref().is_some_and(|t| t.cover.is_some())
    );
    if let Some(t) = track {
        eprintln!(
            "player mixer={:?}",
            volume::Mixer::find(&t.source).and_then(|v| v.read())
        );
        eprintln!(
            "repeat={} shuffle={} seek={} duration={} controls={:?}",
            t.repeat.is_some(),
            t.shuffle.is_some(),
            t.seek,
            t.duration > 0,
            t.controls
        );
    }
    drop(manager);
    unsafe { RoUninitialize() };
}
#[test]
fn transport() {
    assert_eq!(
        next_repeat(next_repeat(next_repeat(RepeatMode::None))),
        RepeatMode::None
    );
    assert_eq!(seek_time(10, 110, 30), Some(40));
    assert_eq!(seek_time(10, 10, 50), None);
}
#[test]
fn late_artwork() {
    let now = Instant::now();
    let mut art = Artwork::default();
    let old = Track {
        title: "Old".into(),
        cover: Some(Arc::from([1u8])),
        ..Default::default()
    };
    let mut next = Track {
        title: "New".into(),
        ..old.clone()
    };
    art.filter(Some(&old), &mut next, now, true);
    assert!(next.cover.is_none());
    let mut fresh = Track {
        cover: Some(Arc::from([2u8])),
        ..next.clone()
    };
    art.filter(Some(&next), &mut fresh, now, true);
    assert_eq!(fresh.cover.as_deref(), Some([2u8].as_slice()));
    let mut shared = Track {
        cover: old.cover.clone(),
        ..next.clone()
    };
    art.filter(Some(&next), &mut shared, now + Duration::from_secs(1), true);
    assert_eq!(shared.cover, old.cover);
}
