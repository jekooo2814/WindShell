#![windows_subsystem = "windows"]
mod audio;
mod calendar;
mod config;
mod control_center;
mod i18n;
mod motion;
mod network;
mod picker;
mod power;
mod quick;
mod saver;
use motion::{frame_clock, hide_popup, slide_position, slide_widget};
mod desktop;
mod display;
mod metrics;
mod music;
mod notifications;
mod render;
mod taskbar;
mod temperature;
use config::{px, Config, Item};
use metrics::Sample;
use std::{
    cell::{Cell, RefCell},
    mem::size_of,
    ptr::{null, null_mut},
    rc::Rc,
    sync::{mpsc, Mutex},
    time::{Duration, Instant},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};

const WM_MOUSELEAVE: u32 = 0x02a3;
const APPBAR: u32 = WM_APP + 1;
const UPDATE: u32 = WM_APP + 2;
const REBUILD: u32 = WM_APP + 3;
const POSITION: u32 = WM_APP + 4;
const SLIDE_FRAME: u32 = WM_APP + 7;
struct Bar {
    hwnd: HWND,
    monitor: RECT,
    hover: Cell<Option<Item>>,
    hits: RefCell<Vec<(Item, RECT)>>,
    pending: Cell<bool>,
    busy: Cell<bool>,
}
struct Popup {
    hwnd: HWND,
    item: Item,
    start: Instant,
    slide: i32,
    pace: Option<mpsc::Sender<()>>,
    duration_ms: u32,
    closing: bool,
    phase: f32,
}
thread_local! {
 static ROOT:Cell<HWND>=const{Cell::new(null_mut())};
 static TASKBAR:Cell<u32>=const{Cell::new(0)};
 static BARS:RefCell<Vec<Rc<Bar>>>=const{RefCell::new(Vec::new())};
 static POP:RefCell<Option<Popup>>=const{RefCell::new(None)};
 static CONFIG:RefCell<Rc<Config>>=RefCell::new(Rc::new(config::parse(config::DEFAULT).unwrap()));
 static DATA:Cell<Sample>=Cell::new(Sample::default());
 static SETTINGS:RefCell<Option<mpsc::Sender<(u64,bool)>>>=const{RefCell::new(None)};
}
static LATEST: Mutex<Sample> = Mutex::new(Sample {
    cpu: None,
    gpu: None,
    ram: None,
    total_mb: 0,
    used_mb: 0,
});
fn config() -> Rc<Config> {
    CONFIG.with_borrow(Clone::clone)
}
fn sample() -> Sample {
    DATA.get()
}
fn bars() -> Vec<Rc<Bar>> {
    BARS.with_borrow(Clone::clone)
}
fn popup() -> Option<(HWND, Item)> {
    POP.with_borrow(|p| p.as_ref().map(|p| (p.hwnd, p.item)))
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn error(msg: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(msg).as_ptr(),
            w!("Windbar"),
            MB_ICONWARNING,
        );
    }
}
fn worker(target: isize, rx: mpsc::Receiver<(u64, bool)>) {
    let mut collector = metrics::Collector::default();
    let Ok(mut settings) = rx.recv() else { return };
    loop {
        let s = collector.sample(settings.1);
        *LATEST.lock().unwrap() = s;
        unsafe {
            PostMessageW(target as HWND, UPDATE, 0, 0);
        }
        match rx.recv_timeout(Duration::from_millis(settings.0)) {
            Ok(v) => settings = v,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(_) => {}
        }
    }
}
fn apply(c: Config) {
    i18n::set_language(c.language);
    music::enable(c.music);
    notifications::enable(c.left.contains(&Item::Bell) || c.right.contains(&Item::Bell));
    let gpu = c.left.contains(&Item::Gpu) || c.right.contains(&Item::Gpu);
    SETTINGS.with_borrow(|tx| {
        if let Some(tx) = tx {
            let _ = tx.send((c.interval_ms, gpu));
        }
    });
    CONFIG.replace(Rc::new(c));
    temperature::restore();
    unsafe {
        taskbar::apply(&config());
        schedule_clock();
    }
}
unsafe fn shell(target: &str) {
    if ShellExecuteW(
        null_mut(),
        w!("open"),
        wide(target).as_ptr(),
        null(),
        null(),
        SW_SHOWNORMAL,
    ) as usize
        <= 32
    {
        error(crate::i18n::open_failed())
    }
}
unsafe fn apply_panel(c: Config) {
    apply(c);
    for b in bars() {
        b.hover.set(None);
        b.hits.borrow_mut().clear();
        b.position();
        InvalidateRect(b.hwnd, null(), 0);
    }
}
unsafe fn menu_command(cmd: u8) {
    if cmd == 6 {
        render::launcher::toggle();
        return;
    }
    if cmd == 3 {
        let Some((menu, Item::Menu)) = popup() else {
            return;
        };
        let owner = GetWindow(menu, GW_OWNER);
        let Some(bar) = bars().into_iter().find(|b| b.hwnd == owner) else {
            return;
        };
        let mut anchor = RECT::default();
        GetWindowRect(menu, &mut anchor);
        let mut bounds = RECT::default();
        GetWindowRect(owner, &mut bounds);
        let dpi = GetDpiForWindow(owner);
        let y = bounds.bottom + px(6, dpi);
        let (width, height) = render::settings::size(
            dpi,
            bounds.right - bounds.left,
            bar.monitor.bottom - y - px(56, dpi),
        );
        let x = ((anchor.left + anchor.right - width) / 2).clamp(bounds.left, bounds.right - width);
        close_popup();
        show_popup(
            &bar,
            Item::Menu,
            render::rect(x, y, x + width, y + height),
            true,
        );
        return;
    }
    hide_popup(false);
    match cmd {
        1 => shell("taskmgr.exe"),
        2 => shell("ms-settings:"),
        4 => match config::load() {
            Ok(c) => apply_panel(c),
            Err(e) => error(&e),
        },
        5 => {
            PostMessageW(ROOT.get(), WM_CLOSE, 0, 0);
        }
        _ => {}
    }
}
unsafe fn close_popup() {
    if let Some(p) = POP.take() {
        if render::settings::owns(p.hwnd) {
            render::settings::closed();
        }
        if p.item == Item::Network {
            picker::cancel();
            quick::MODEL.with_borrow_mut(|m| {
                m.picker = None;
                m.hits.clear();
            });
        }
        if p.item == Item::Clock {
            calendar::hidden();
        }
        notifications::end_exit();
        render::release_slide();
        DestroyWindow(p.hwnd);
    }
}
unsafe fn window(title: *const u16, owner: HWND, style: u32, r: RECT) -> HWND {
    CreateWindowExW(
        WS_EX_TOOLWINDOW | style,
        w!("Windbar.Native"),
        title,
        WS_POPUP,
        r.left,
        r.top,
        r.right - r.left,
        r.bottom - r.top,
        owner,
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    )
}
unsafe fn click(b: &Bar, i: Item, r: RECT) {
    let toggle_off = motion::slides(i)
        && popup().is_some_and(|(h, item)| item == i && GetWindow(h, GW_OWNER) == b.hwnd);
    if toggle_off {
        return hide_popup(true);
    }
    close_popup();
    match i {
        i if quick::is_panel(i) => quick::opened(i),
        Item::Bell => notifications::opened(),
        _ => {}
    }
    let dpi = GetDpiForWindow(b.hwnd);
    let mut rect = RECT::default();
    GetWindowRect(b.hwnd, &mut rect);
    let width = px(
        match i {
            Item::Bell => 376,
            Item::Clock => calendar::WIDTH,
            Item::Menu => 254,
            Item::Network | Item::Sound | Item::Battery | Item::Music => 348,
            _ => 280,
        },
        dpi,
    )
    .min(rect.right - rect.left);
    let x = (rect.left + (r.left + r.right - width) / 2).clamp(rect.left, rect.right - width);
    let y = rect.bottom + px(6, dpi);
    let h = if quick::is_panel(i) {
        px(
            match i {
                Item::Music => {
                    if config().music_volume {
                        182
                    } else {
                        142
                    }
                }
                Item::Network => 394,
                Item::Sound => 466,
                Item::Menu => 254,
                _ => quick::MODEL.with_borrow(|m| m.power_state.height()),
            },
            dpi,
        )
        .min((b.monitor.bottom - y - px(56, dpi)).max(px(300, dpi)))
    } else if i == Item::Bell {
        px(514, dpi).min((b.monitor.bottom - y - px(64, dpi)).max(px(180, dpi)))
    } else {
        if i == Item::Clock {
            calendar::open(dpi, b.monitor.bottom - y - px(56, dpi))
        } else {
            px(110, dpi)
        }
    };
    show_popup(b, i, render::rect(x, y, x + width, y + h), false);
}
unsafe fn show_popup(b: &Bar, i: Item, bounds: RECT, settings: bool) {
    let title = wide(if settings {
        i18n::windbar_settings()
    } else {
        "Windbar Details"
    });
    let hwnd = window(
        title.as_ptr(),
        b.hwnd,
        WS_EX_TOPMOST | WS_EX_LAYERED,
        bounds,
    );
    if hwnd.is_null() {
        return;
    }
    let c = config();
    if settings {
        render::settings::attach(hwnd);
    }
    let duration_ms = if motion::slides(i) && c.animation_ms != 0 {
        c.widget_animation_ms
            .or(c.inbox_animation_ms)
            .unwrap_or(c.animation_ms)
    } else {
        c.animation_ms
    };
    let animate = duration_ms > 0;
    let pace = if animate { frame_clock(hwnd) } else { None };
    let timed = animate && pace.is_none() && SetTimer(hwnd, 1, 10, None) != 0;
    let moving = pace.is_some() || timed;
    POP.replace(Some(Popup {
        hwnd,
        item: i,
        start: Instant::now(),
        slide: 0,
        pace,
        duration_ms,
        closing: false,
        phase: 0.,
    }));
    if settings {
        schedule_clock();
    }
    if motion::slides(i) {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY as _,
            (&DWMNCRP_DISABLED as *const i32).cast(),
            4,
        );
        let alpha = if i == Item::Music {
            ((100 - c.music_transparency as u16) * 255 / 100) as u8
        } else {
            255
        };
        SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
        slide_widget(hwnd, if moving { 0. } else { 1. });
    } else {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as _,
            (&DWMWCP_ROUND as *const i32).cast(),
            4,
        );
        SetLayeredWindowAttributes(hwnd, 0, if moving { 0 } else { 255 }, LWA_ALPHA);
    }
    SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
    );
    if i == Item::Music {
        SetTimer(hwnd, music::TICK, 500, None);
    }
    if i == Item::Clock {
        calendar::visible();
    }
    SetForegroundWindow(hwnd);
    SetFocus(hwnd);
    if moving {
        UpdateWindow(hwnd);
        POP.with_borrow_mut(|p| {
            if let Some(p) = p {
                p.start = Instant::now();
                if let Some(tx) = &p.pace {
                    let _ = tx.send(());
                }
            }
        });
    }
}
unsafe fn message(h: HWND, cmd: u32, r: RECT) -> Option<RECT> {
    let mut data = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as _,
        hWnd: h,
        uCallbackMessage: APPBAR,
        uEdge: ABE_TOP,
        rc: r,
        ..Default::default()
    };
    (SHAppBarMessage(cmd, &mut data) != 0).then_some(data.rc)
}
fn top(mut r: RECT, height: i32) -> RECT {
    r.bottom = r.top + height;
    r
}
impl Bar {
    unsafe fn position(&self) {
        if self.busy.replace(true) {
            return;
        }
        let h = self.hwnd;
        let height = px(config().height, GetDpiForWindow(h));
        if let Some(r) = message(h, ABM_QUERYPOS, top(self.monitor, height))
            .map(|r| top(r, height))
            .filter(|r| {
                // Explorer may notify us of our own SETPOS. Avoid another resize cycle.
                let mut current = RECT::default();
                GetWindowRect(h, &mut current);
                IsWindowVisible(h) == 0 || EqualRect(&current, r) == 0
            })
            .and_then(|r| message(h, ABM_SETPOS, r))
        {
            SetWindowPos(
                h,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW,
            );
        }
        self.busy.set(false);
    }
    unsafe fn queue(&self) {
        if !self.busy.get() && !self.pending.replace(true) {
            PostMessageW(self.hwnd, POSITION, 0, 0);
        }
    }
    fn hit(&self, l: LPARAM) -> Option<(Item, RECT)> {
        let x = l as i16 as i32;
        self.hits
            .borrow()
            .iter()
            .copied()
            .find(|(_, r)| x >= r.left && x < r.right)
    }
}
unsafe extern "system" fn collect(_: HMONITOR, _: HDC, r: *mut RECT, l: LPARAM) -> i32 {
    (*(l as *mut Vec<RECT>)).push(*r);
    1
}
unsafe fn cleanup() {
    close_popup();
    for b in BARS.take() {
        message(b.hwnd, ABM_REMOVE, RECT::default());
        DestroyWindow(b.hwnd);
    }
}
unsafe fn rebuild() {
    let mut monitors: Vec<RECT> = vec![];
    EnumDisplayMonitors(
        null_mut(),
        null(),
        Some(collect),
        (&mut monitors as *mut Vec<RECT>) as _,
    );
    cleanup();
    for r in monitors {
        let h = window(
            w!("Windbar"),
            null_mut(),
            WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            top(r, 1),
        );
        if h.is_null() {
            continue;
        }
        if message(h, ABM_NEW, r).is_none() {
            DestroyWindow(h);
            continue;
        }
        let b = Rc::new(Bar {
            hwnd: h,
            monitor: r,
            hover: Cell::new(None),
            hits: RefCell::new(vec![]),
            pending: Cell::new(false),
            busy: Cell::new(false),
        });
        BARS.with_borrow_mut(|bars| bars.push(b.clone()));
        b.position();
    }
    if BARS.with_borrow(Vec::is_empty) {
        error(crate::i18n::registration_failed());
        PostQuitMessage(1);
    }
}
const CLOCK_TIMER: usize = 6;
unsafe fn schedule_clock() {
    let root = ROOT.get();
    if root.is_null() {
        return;
    }
    let t = render::time();
    let seconds = if config().seconds || popup().is_some_and(|(h, _)| render::settings::owns(h)) {
        1
    } else {
        60 - t.wSecond as u32
    };
    SetTimer(
        root,
        CLOCK_TIMER,
        seconds * 1000 - t.wMilliseconds as u32,
        None,
    );
}
unsafe fn update() {
    let next = *LATEST.lock().unwrap();
    let old = DATA.replace(next);
    let t = render::time();
    let clock = (
        t.wYear,
        t.wMonth,
        t.wDay,
        t.wHour,
        t.wMinute,
        if config().seconds { t.wSecond } else { 0 },
    );
    thread_local! {static CLOCK:Cell<(u16,u16,u16,u16,u16,u16)>=const{Cell::new((0,0,0,0,0,0))};}
    let time_changed = CLOCK.replace(clock) != clock;
    for b in bars() {
        for (i, r) in b.hits.borrow().iter() {
            if match i {
                Item::Cpu => old.cpu != next.cpu,
                Item::Gpu => old.gpu != next.gpu,
                Item::Ram => old.ram != next.ram,
                Item::Clock => time_changed,
                _ => false,
            } {
                InvalidateRect(b.hwnd, if *i == Item::Clock { null() } else { r }, 0);
            }
        }
    }
    if let Some((h, i)) = popup() {
        if (i == Item::Clock && time_changed) || (!motion::slides(i) && old != next) {
            InvalidateRect(h, null(), 0);
        }
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == render::hover::FRAME {
        render::hover::tick(h);
        return 0;
    }
    if m == WM_NCDESTROY {
        render::hover::forget(h);
    }
    if render::launcher::owns(h) {
        return render::launcher::message(h, m, w, l);
    }
    if h == ROOT.get() {
        match m {
            WM_CLOSE => PostQuitMessage(0),
            WM_HOTKEY if w == desktop::HOTKEY as usize => render::launcher::toggle(),
            desktop::READY => desktop::ready(),
            UPDATE => update(),
            WM_TIMECHANGE => {
                schedule_clock();
                update();
            }
            music::UPDATED => music::changed(),
            temperature::UPDATED => temperature::changed(),
            WM_TIMER if w == CLOCK_TIMER => {
                schedule_clock();
                update();
                if let Some((h, _)) = popup().filter(|(h, _)| render::settings::owns(*h)) {
                    InvalidateRect(h, null(), 0);
                }
            }
            picker::CHANGED => picker::changed(),
            power::UPDATED => power::changed(),
            quick::CHANGED => quick::changed(),
            WM_POWERBROADCAST => {
                quick::power();
                return 1;
            }
            notifications::CHANGED => notifications::changed(),
            notifications::WAKE => notifications::refresh(),
            REBUILD => rebuild(),
            WM_DISPLAYCHANGE => {
                SetTimer(h, 2, 350, None);
            }
            WM_TIMER if w == taskbar::TIMER => taskbar::start(),
            WM_TIMER if w == calendar::TICK => calendar::tick(),
            WM_TIMER if w == 2 => {
                KillTimer(h, 2);
                desktop::refresh();
                taskbar::apply(&config());
                rebuild()
            }
            _ if m == TASKBAR.get() && m != 0 => {
                SetTimer(h, 2, 500, None);
            }
            _ => return DefWindowProcW(h, m, w, l),
        }
        return 0;
    }
    if let Some((p, i)) = popup() {
        if p == h {
            if render::settings::owns(h) {
                if render::settings::modal() && matches!(m, WM_ACTIVATE | WM_CLOSE) {
                    return 0;
                }
                if matches!(
                    m,
                    WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONUP | WM_SETCURSOR | WM_KEYDOWN
                ) {
                    if slide_position() != 0
                        || POP.with_borrow(|p| p.as_ref().is_some_and(|p| p.closing))
                    {
                        return 0;
                    }
                    return render::settings::message(h, m, w, l);
                }
            }
            match m {
                WM_PAINT => {
                    render::paint(h, Some(i), None);
                }
                calendar::FOLD_FRAME if i == Item::Clock => calendar::fold_frame(h),
                WM_TIMER if i == Item::Music && w == music::TICK => {
                    if music::CURRENT
                        .with_borrow(|t| t.as_ref().is_some_and(|t| t.playing && t.duration > 0))
                    {
                        InvalidateRect(h, null(), 0);
                    }
                }
                WM_TIMER | SLIDE_FRAME => {
                    let progress = POP.with_borrow(|p| {
                        let popup = p.as_ref().unwrap();
                        (popup.start.elapsed().as_secs_f32() * 1000.
                            / popup.duration_ms.max(1) as f32)
                            .min(1.)
                    });
                    if i == Item::Bell && notifications::exiting() {
                        notifications::advance_exit(progress);
                        InvalidateRect(h, null(), 0);
                        UpdateWindow(h);
                    } else if motion::slides(i) {
                        let closing = POP.with_borrow(|p| p.as_ref().unwrap().closing);
                        if closing && progress >= 1. {
                            close_popup();
                            return 0;
                        }
                        slide_widget(h, if closing { 1. - progress } else { progress });
                    } else {
                        SetLayeredWindowAttributes(
                            h,
                            0,
                            (255. * (1. - (1. - progress).powi(3))) as u8,
                            LWA_ALPHA,
                        );
                    }
                    if progress >= 1. {
                        KillTimer(h, 1);
                        POP.with_borrow_mut(|p| {
                            if let Some(p) = p {
                                p.pace = None
                            }
                        });
                    } else if m == SLIDE_FRAME {
                        POP.with_borrow(|p| {
                            if let Some(tx) = p.as_ref().and_then(|p| p.pace.as_ref()) {
                                let _ = tx.send(());
                            }
                        });
                    }
                }
                WM_ACTIVATE if w & 65535 == 0 => {
                    PostMessageW(h, WM_CLOSE, 0, 0);
                }
                WM_LBUTTONUP if motion::slides(i) => {
                    if slide_position() == 0
                        && !POP.with_borrow(|p| p.as_ref().is_some_and(|p| p.pace.is_some()))
                    {
                        if i == Item::Clock {
                            calendar::click(h, l)
                        } else if quick::is_panel(i) {
                            quick::mouse(h, m, l)
                        } else {
                            notifications::click(l)
                        }
                    }
                }
                WM_MOUSEMOVE | WM_MOUSELEAVE | WM_CAPTURECHANGED | WM_LBUTTONDOWN
                    if quick::is_panel(i) =>
                {
                    quick::mouse(h, m, l)
                }
                WM_MOUSEWHEEL if i == Item::Sound || (i == Item::Network && quick::in_picker()) => {
                    quick::scroll(h, w)
                }
                WM_MOUSEMOVE | WM_MOUSELEAVE if i == Item::Bell => {
                    notifications::mouse(h, (m == WM_MOUSEMOVE).then_some(l))
                }
                WM_MOUSEMOVE if i == Item::Clock => calendar::mouse(h, Some(l)),
                WM_MOUSELEAVE if i == Item::Clock => calendar::mouse(h, None),
                WM_MOUSEWHEEL if i == Item::Clock => {
                    calendar::navigate(h, if ((w >> 16) as i16) > 0 { -1 } else { 1 })
                }
                WM_KEYDOWN if i == Item::Network && quick::in_picker() && matches!(w, 8 | 27) => {
                    quick::back(h)
                }
                WM_KEYDOWN if i == Item::Menu && w != 27 => quick::menu_key(h, w),
                WM_KEYDOWN if i == Item::Clock && w != 27 => calendar::key(h, w),
                WM_MOUSEWHEEL if i == Item::Bell => notifications::scroll(
                    -((w >> 16) as i16 as i32) * px(68, GetDpiForWindow(h)) / 120,
                ),
                WM_KEYDOWN if i == Item::Bell && (w == 38 || w == 40) => {
                    notifications::scroll(if w == 38 { -72 } else { 72 })
                }
                WM_CLOSE | WM_LBUTTONUP => hide_popup(false),
                WM_KEYDOWN if w == 27 => hide_popup(false),
                _ => return DefWindowProcW(h, m, w, l),
            }
            return 0;
        }
    }
    let Some(b) = BARS.with_borrow(|bars| bars.iter().find(|b| b.hwnd == h).cloned()) else {
        return DefWindowProcW(h, m, w, l);
    };
    match m {
        WM_CLOSE => {
            PostMessageW(ROOT.get(), WM_CLOSE, 0, 0);
        }
        WM_PAINT => {
            let hits = render::paint(h, None, b.hover.get());
            if !hits.is_empty()
                || b.hits.borrow().iter().any(|(i, _)| *i == Item::Music)
                    && music::CURRENT.with_borrow(|v| v.is_none())
            {
                b.hits.replace(hits);
            }
        }
        WM_DPICHANGED => b.queue(),
        POSITION => {
            b.pending.set(false);
            b.position();
        }
        APPBAR if w == ABN_POSCHANGED as usize => b.queue(),
        APPBAR if w == ABN_FULLSCREENAPP as usize => {
            SetWindowPos(
                h,
                if l != 0 { HWND_BOTTOM } else { HWND_TOPMOST },
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        WM_WINDOWPOSCHANGED | WM_ACTIVATE => {
            message(
                h,
                if m == WM_ACTIVATE {
                    ABM_ACTIVATE
                } else {
                    ABM_WINDOWPOSCHANGED
                },
                RECT::default(),
            );
            return DefWindowProcW(h, m, w, l);
        }
        // Keep the popup active until the bar handles the button release.
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_RBUTTONUP => {
            let x = l as i16 as i32;
            click(
                &b,
                Item::Menu,
                render::rect(x, 0, x + px(254, GetDpiForWindow(h)), 0),
            )
        }
        WM_LBUTTONUP => {
            if let Some((i, r)) = b.hit(l) {
                click(&b, i, r)
            }
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            let hover = if m == WM_MOUSEMOVE {
                b.hit(l).map(|p| p.0)
            } else {
                None
            };
            if b.hover.replace(hover) != hover {
                if hover.is_some() {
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
        WM_SETCURSOR if b.hover.get().is_some() => {
            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            return 1;
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    0
}
fn main() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let guard = CreateMutexW(null(), 0, w!("Local\\Windbar.Native.Instance"));
        if guard.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: w!("Windbar.Native"),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return;
        }
        TASKBAR.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        let h = window(w!("Windbar Controller"), null_mut(), 0, RECT::default());
        if h.is_null() {
            return;
        }
        ROOT.set(h);
        use windows::Win32::System::WinRT::*;
        let initialized = RoInitialize(RO_INIT_SINGLETHREADED).is_ok();
        let _graphics = render::Smoothing::start();
        let player = music::start(h as isize);
        let temperatures = temperature::start(h as isize);
        let devices = quick::start(h as isize);
        use windows_sys::Win32::System::{
            Power::*,
            SystemServices::{GUID_ACDC_POWER_SOURCE, GUID_BATTERY_PERCENTAGE_REMAINING},
        };
        let saver_status =
            windows_sys::core::GUID::from_u128(0x550e8400_e29b_41d4_a716_446655440000);
        let power_events = [
            GUID_BATTERY_PERCENTAGE_REMAINING,
            GUID_ACDC_POWER_SOURCE,
            saver_status,
        ]
        .map(|id| RegisterPowerSettingNotification(h, &id, DEVICE_NOTIFY_WINDOW_HANDLE));
        let notify = notifications::start(h as isize);
        let (tx, rx) = mpsc::channel();
        SETTINGS.replace(Some(tx));
        let target = h as isize;
        let thread = std::thread::spawn(move || worker(target, rx));
        let c = if std::env::args().any(|a| a == "--safe") {
            config::parse(config::DEFAULT).unwrap()
        } else {
            config::load().unwrap_or_else(|e| {
                error(&e);
                config::parse(config::DEFAULT).unwrap()
            })
        };
        apply(c);
        desktop::start(h);
        PostMessageW(h, REBUILD, 0, 0);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        desktop::restore();
        render::launcher::close();
        cleanup();
        for token in power_events {
            if token != 0 {
                UnregisterPowerSettingNotification(token);
            }
        }
        music::stop();
        let _ = player.join();
        temperature::stop();
        let _ = temperatures.join();
        quick::stop();
        for device in devices {
            let _ = device.join();
        }
        notifications::stop();
        let _ = notify.join();
        calendar::shutdown();
        if initialized {
            RoUninitialize()
        }
        SETTINGS.take();
        let _ = thread.join();
        DestroyWindow(h);
        CloseHandle(guard);
    }
}
#[test]
fn widget_slides_to_rest() {
    let offsets = [0., 0.25, 0.5, 0.75, 1.].map(|t| motion::slide_offset(771, t));
    assert_eq!(offsets[0], 770);
    assert_eq!(offsets[4], 0);
    assert!(offsets.windows(2).all(|pair| pair[0] > pair[1]));
}
#[test]
fn secondary_monitor() {
    let r = top(render::rect(-1920, -120, 0, 960), px(32, 144));
    assert_eq!((r.left, r.top, r.right, r.bottom), (-1920, -120, 0, -72));
}
