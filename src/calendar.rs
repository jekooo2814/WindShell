use super::*;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::{
    Foundation::DateTime,
    UI::Shell::{FocusSession, FocusSessionManager},
};

pub const WIDTH: i32 = 336;
pub const HEIGHT: i32 = 458;
pub const TICK: usize = 4;
pub const FOLD_FRAME: u32 = WM_APP + 8;
struct FoldMotion {
    start: Instant,
    duration: Duration,
    clock: mpsc::Sender<()>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Date {
    pub year: u16,
    pub month: u16,
    pub day: i32,
}
impl Date {
    pub fn today() -> Self {
        let t = render::time();
        Self {
            year: t.wYear,
            month: t.wMonth,
            day: t.wDay as i32,
        }
    }
    pub fn shifted(self, delta: i32) -> Self {
        let serial = (self.year as i32 * 12 + self.month as i32 - 1 + delta).clamp(12, 119999);
        let year = (serial / 12) as u16;
        let month = (serial % 12 + 1) as u16;
        Self {
            year,
            month,
            day: self.day.min(render::days(year, month)),
        }
    }
    pub fn weekday(self) -> i32 {
        let y = self.year as i32 - 1;
        let before: i32 = (1..self.month).map(|m| render::days(self.year, m)).sum();
        (365 * y + y / 4 - y / 100 + y / 400 + before + self.day - 1) % 7
    }
    pub fn cell(self, index: i32) -> Self {
        let start = Self { day: 1, ..self }.weekday();
        let day = index - start + 1;
        let count = render::days(self.year, self.month);
        if day < 1 {
            let prev = self.shifted(-1);
            Self {
                day: render::days(prev.year, prev.month) + day,
                ..prev
            }
        } else if day > count {
            Self {
                day: day - count,
                ..self.shifted(1)
            }
        } else {
            Self { day, ..self }
        }
    }
    fn add_day(self, delta: i32) -> Self {
        let index = Self { day: 1, ..self }.weekday() + self.day - 1;
        self.cell(index + delta)
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Today,
    Fold,
    Month(i32),
    Pick(Date),
    Adjust(i32),
    Focus,
}
pub struct Calendar {
    pub selected: Option<Date>,
    pub hover: Option<Action>,
    pub hits: Vec<(RECT, Action)>,
    pub folded: bool,
    fold: Option<FoldMotion>,
    expansion: f32,
    pub full: i32,
    pub minutes: i32,
    pub deadline: Option<Instant>,
    pub session: Option<FocusSession>,
}
impl Calendar {
    fn new() -> Self {
        Self {
            selected: None,
            hover: None,
            hits: vec![],
            folded: false,
            fold: None,
            expansion: 1.,
            full: 0,
            minutes: 30,
            deadline: None,
            session: None,
        }
    }
    pub fn date(&self) -> Date {
        self.selected.unwrap_or_else(Date::today)
    }
    pub fn header(&self) -> i32 {
        (self.full * 52 + HEIGHT / 2) / HEIGHT
    }
    pub fn showing_body(&self) -> bool {
        !self.folded || self.fold.is_some()
    }
    fn hit(&self, l: LPARAM) -> Option<Action> {
        let x = l as i16 as i32;
        let y = (l >> 16) as i16 as i32;
        self.hits
            .iter()
            .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
            .map(|(_, a)| *a)
    }
}
thread_local! {pub static MODEL:RefCell<Calendar>=RefCell::new(Calendar::new());}
pub fn open(dpi: u32, space: i32) -> i32 {
    MODEL.with_borrow_mut(|c| {
        c.full = px(HEIGHT, dpi).min(space.max(px(304, dpi)));
        c.selected = None;
        c.hover = None;
        c.folded = false;
        c.expansion = 1.;
        c.fold = None;
        c.hits.clear();
        c.full
    })
}
pub unsafe fn hidden() {
    MODEL.with_borrow_mut(|c| c.fold = None);
    KillTimer(ROOT.get(), TICK);
}
pub fn shutdown() {
    MODEL.with_borrow_mut(|c| c.session = None);
}
pub unsafe fn tick() {
    let Some((h, Item::Clock)) = popup() else {
        return hidden();
    };
    MODEL.with_borrow_mut(|c| {
        if c.deadline.is_some_and(|d| Instant::now() >= d) {
            c.deadline = None;
            c.session = None;
            KillTimer(ROOT.get(), TICK);
        }
    });
    InvalidateRect(h, null(), 0);
}
fn start_windows(minutes: i32) -> Option<FocusSession> {
    if !FocusSessionManager::IsSupported().ok()? {
        return None;
    }
    let manager = FocusSessionManager::GetDefault().ok()?;
    if manager.IsFocusActive().ok()? {
        return None;
    }
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs() as i64
        + 11644473600
        + minutes as i64 * 60;
    manager
        .TryStartFocusSession2(DateTime {
            UniversalTime: seconds * 10_000_000,
        })
        .ok()
}
pub unsafe fn visible() {
    if MODEL.with_borrow(|c| c.deadline.is_some()) {
        SetTimer(ROOT.get(), TICK, 1000, None);
        tick();
    }
}
pub fn folding() -> bool {
    MODEL.with_borrow(|c| c.fold.is_some())
}
pub fn body_offset() -> i32 {
    MODEL.with_borrow(|c| motion::slide_offset(c.full - c.header() + 1, c.expansion))
}
pub unsafe fn fold_frame(h: HWND) {
    let active = MODEL.with_borrow_mut(|c| {
        let Some(f) = &c.fold else { return false };
        let t = (f.start.elapsed().as_secs_f32() / f.duration.as_secs_f32()).min(1.);
        c.expansion = if c.folded { 1. - t } else { t };
        if t >= 1. {
            c.fold = None;
        }
        true
    });
    if !active {
        return;
    }
    let phase = POP.with_borrow(|p| p.as_ref().map_or(1., |p| p.phase));
    motion::slide_widget(h, phase);
    MODEL.with_borrow(|c| {
        if let Some(f) = &c.fold {
            let _ = f.clock.send(());
        }
    });
}
unsafe fn toggle_fold(h: HWND) {
    let ms = POP.with_borrow(|p| p.as_ref().map_or(0, |p| p.duration_ms));
    render::release_slide();
    MODEL.with_borrow_mut(|c| {
        c.folded = !c.folded;
        let duration = Duration::from_millis(ms as u64);
        let phase = if c.folded {
            1. - c.expansion
        } else {
            c.expansion
        };
        let start = Instant::now() - duration.mul_f32(phase);
        if let Some(f) = &mut c.fold {
            f.start = start;
            return;
        }
        if ms > 0 {
            if let Some(clock) = motion::clock_for(h, FOLD_FRAME) {
                let _ = clock.send(());
                c.fold = Some(FoldMotion {
                    start,
                    duration,
                    clock,
                });
                return;
            }
        }
        c.expansion = if c.folded { 0. } else { 1. };
    });
    motion::slide_widget(h, 1.);
}
unsafe fn act(h: HWND, a: Action) {
    if a == Action::Fold {
        return toggle_fold(h);
    }
    if folding() {
        return;
    }
    let mut focus = None;
    MODEL.with_borrow_mut(|c| match a {
        Action::Today => c.selected = None,
        Action::Month(delta) => c.selected = Some(c.date().shifted(delta)),
        Action::Pick(date) => c.selected = Some(date),
        Action::Adjust(delta) => {
            if c.deadline.is_none() {
                c.minutes = (c.minutes + delta).clamp(5, 240)
            }
        }
        Action::Fold => unreachable!(),
        Action::Focus => focus = Some((c.minutes, c.deadline.take().is_none(), c.session.take())),
    });
    if let Some((minutes, start, session)) = focus {
        if start {
            let session = start_windows(minutes);
            MODEL.with_borrow_mut(|c| {
                c.session = session;
                c.deadline = Some(Instant::now() + Duration::from_secs(minutes as u64 * 60))
            });
            visible();
        } else {
            if let Some(s) = session {
                let _ = s.End();
            }
            hidden();
        }
    }
    InvalidateRect(h, null(), 0);
}
pub unsafe fn navigate(h: HWND, delta: i32) {
    act(h, Action::Month(delta))
}
pub unsafe fn click(h: HWND, l: LPARAM) {
    if let Some(a) = MODEL.with_borrow(|c| c.hit(l)) {
        act(h, a)
    }
}
pub unsafe fn mouse(h: HWND, l: Option<LPARAM>) {
    let changed = MODEL.with_borrow_mut(|c| {
        let next = l.and_then(|m| c.hit(m));
        if next == c.hover {
            return false;
        }
        c.hover = next;
        true
    });
    if changed {
        if l.is_some() {
            TrackMouseEvent(&mut TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as _,
                dwFlags: TME_LEAVE,
                hwndTrack: h,
                dwHoverTime: 0,
            });
        }
        render::hover::changed(h);
    }
}
pub unsafe fn key(h: HWND, w: usize) {
    if slide_position() != 0 {
        return;
    }
    let a = match w {
        33 => Action::Month(-1),
        34 => Action::Month(1),
        36 => Action::Today,
        37..=40 => Action::Pick(MODEL.with_borrow(|c| c.date().add_day([-1, -7, 1, 7][w - 37]))),
        13 => Action::Fold,
        _ => return,
    };
    act(h, a);
}
#[test]
fn grid_dates() {
    let d = Date {
        year: 2026,
        month: 12,
        day: 20,
    };
    assert_eq!(d.weekday(), 6);
    assert_eq!(
        d.cell(0),
        Date {
            year: 2026,
            month: 11,
            day: 30
        }
    );
    assert_eq!(
        d.cell(41),
        Date {
            year: 2027,
            month: 1,
            day: 10
        }
    );
    assert_eq!(d.cell(20), d);
    assert_eq!(
        Date {
            year: 2024,
            month: 1,
            day: 31
        }
        .shifted(1)
        .day,
        29
    );
    assert_eq!(
        Date {
            year: 2100,
            month: 3,
            day: 1
        }
        .add_day(-1)
        .day,
        28
    );
}
