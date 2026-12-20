use super::*;
use windows_sys::Win32::UI::Controls::Dialogs::*;

const BG: u32 = 0x161110;
const CARD: u32 = 0x25221f;
const BTN: u32 = 0x35312e;
const HOT: u32 = 0x48423e;
const TEXT: u32 = 0xfaf8f6;
const SUB: u32 = 0xcfc1b9;
const W: i32 = 664;
const H: i32 = 532;
const ITEMS: [Item; 9] = [Menu, Cpu, Gpu, Ram, Clock, Network, Sound, Battery, Bell];
fn title(i: Item) -> &'static str {
    match i {
        Menu => crate::i18n::menu(),
        Cpu => crate::i18n::processor(),
        Gpu => crate::i18n::graphics_card(),
        Ram => crate::i18n::ram_widget(),
        Clock => crate::i18n::date_time(),
        Network => crate::i18n::network_connections(),
        Sound => crate::i18n::sound(),
        Battery => crate::i18n::battery(),
        Bell => crate::i18n::notifications(),
        Music => crate::i18n::music(),
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Action {
    Language(crate::i18n::Language),
    Tab(usize),
    DateFormat(config::Date),
    TimeFormat(config::Time),
    Seconds,
    Weekday,
    ShowMusic,
    Transparency(i16),
    TaskbarOpacity(u8),
    TaskbarZoom(u8),
    Artist,
    Modes,
    Volume,
    BarMode(usize, bool),
    Degrees(usize),
    Step(usize, i32),
    Color(usize),
    Side(Item, usize),
    Move(Item, isize),
    Reset,
    Cancel,
    Save,
}
use Action::*;
struct Editor {
    draft: Config,
    tab: usize,
    hits: Vec<(RECT, Action)>,
    hot: Option<Action>,
    focus: Option<Action>,
}
impl Editor {
    fn new() -> Self {
        Self {
            draft: (*config()).clone(),
            tab: 0,
            hits: vec![],
            hot: None,
            focus: None,
        }
    }
    fn hit(&self, l: LPARAM) -> Option<Action> {
        let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
        self.hits
            .iter()
            .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
            .map(|p| p.1)
    }
    fn edit(&mut self, a: Action) {
        let c = &mut self.draft;
        match a {
            Language(lang) => c.language = lang,
            Tab(i) => {
                self.tab = i;
                if i == 4 {
                    temperature::request([true; 3])
                } else {
                    let active = config().temperatures;
                    temperature::request(std::array::from_fn(|i| active[i] || c.temperatures[i]))
                }
            }
            DateFormat(v) => {
                c.date = v;
                if v == config::Date::Hidden && c.time == config::Time::Hidden {
                    c.time = config::Time::H24
                }
            }
            TimeFormat(v) => {
                c.time = v;
                if v == config::Time::Hidden && c.date == config::Date::Hidden {
                    c.date = config::Date::Short
                }
            }
            Seconds => {
                c.seconds = !c.seconds;
                if c.time == config::Time::Hidden {
                    c.time = config::Time::H24
                }
            }
            TaskbarOpacity(v) => c.taskbar_transparency = v.min(100),
            TaskbarZoom(v) => c.taskbar_zoom = v.min(40),
            Transparency(step) => {
                c.music_transparency = (c.music_transparency as i16 + step).clamp(0, 60) as u8
            }
            Artist => c.music_artist = !c.music_artist,
            Modes => c.music_modes = !c.music_modes,
            Volume => c.music_volume = !c.music_volume,
            ShowMusic => c.music = !c.music,
            Weekday => c.weekday = !c.weekday,
            BarMode(i, on) => c.load_bars[i] = on,
            Degrees(i) => c.temperatures[i] = !c.temperatures[i],
            Reset => self.draft = config::parse(config::DEFAULT).unwrap(),
            Side(i, side) => {
                if side == 2 && c.left.len() + c.right.len() == 1 {
                    return;
                }
                if (side == 0 && c.left.contains(&i)) || (side == 1 && c.right.contains(&i)) {
                    return;
                }
                c.left.retain(|v| *v != i);
                c.right.retain(|v| *v != i);
                match side {
                    0 => c.left.push(i),
                    1 => c.right.push(i),
                    _ => {}
                }
            }
            Move(i, step) => {
                for items in [&mut c.left, &mut c.right] {
                    if let Some(at) = items.iter().position(|v| *v == i) {
                        if let Some(to) = at.checked_add_signed(step).filter(|to| *to < items.len())
                        {
                            items.swap(at, to)
                        }
                    }
                }
            }
            Step(i, dir) => {
                let (v, min, max, step) = number(c, i);
                let next = (v + step * dir).clamp(min, max);
                match i {
                    0 => c.height = next,
                    1 => c.font_size = next,
                    2 => c.gap = next,
                    3 => c.interval_ms = next as u64,
                    4 => c.animation_ms = next as u32,
                    5 => c.widget_animation_ms = Some(next as u32),
                    _ => c.hover_ms = Some(next as u32),
                }
            }
            _ => {}
        }
    }
}
fn number(c: &Config, i: usize) -> (i32, i32, i32, i32) {
    match i {
        0 => (c.height, 24.max(c.font_size + 6), 100, 1),
        1 => (c.font_size, 10, c.height.min(32) - 6, 1),
        2 => (c.gap, 4, 64, 1),
        3 => (c.interval_ms as i32, 500, 60000, 250),
        4 => (c.animation_ms as i32, 0, 500, 10),
        5 => (
            c.widget_animation_ms
                .or(c.inbox_animation_ms)
                .unwrap_or(c.animation_ms) as i32,
            0,
            500,
            10,
        ),
        _ => (c.hover_ms.unwrap_or(80) as i32, 0, 500, 10),
    }
}
thread_local! {
    static MODAL:Cell<bool>=const{Cell::new(false)};
    static HWND_SETTINGS:Cell<HWND>=const{Cell::new(null_mut())};
    static EDITOR:RefCell<Editor>=RefCell::new(Editor::new());
}
pub fn owns(h: HWND) -> bool {
    !h.is_null() && HWND_SETTINGS.get() == h
}
pub fn modal() -> bool {
    MODAL.get()
}
pub fn closed() {
    HWND_SETTINGS.set(null_mut());
    temperature::restore();
}
pub fn attach(h: HWND) {
    HWND_SETTINGS.set(h);
    EDITOR.replace(Editor::new());
}
pub fn size(dpi: u32, width: i32, height: i32) -> (i32, i32) {
    let scale = dpi
        .min((width * 96 / W).max(1) as u32)
        .min((height * 96 / H).max(1) as u32);
    (px(W, scale), px(H, scale))
}
unsafe fn run(h: HWND, a: Action) {
    match a {
        Cancel => {
            hide_popup(false);
            return;
        }
        Save => {
            let c = EDITOR.with_borrow(|e| e.draft.clone());
            if let Err(e) = config::save(&c) {
                MODAL.set(true);
                MessageBoxW(
                    h,
                    wide(&crate::i18n::save_error(e)).as_ptr(),
                    w!("Windbar"),
                    MB_ICONWARNING,
                );
                MODAL.set(false);
                return;
            }
            hide_popup(false);
            apply_panel(c);
            return;
        }
        Color(i) => {
            let mut custom = [0u32; 16];
            let mut dialog = CHOOSECOLORW {
                lStructSize: size_of::<CHOOSECOLORW>() as _,
                hwndOwner: h,
                rgbResult: EDITOR
                    .with_borrow(|e| [e.draft.background, e.draft.foreground, e.draft.accent][i]),
                lpCustColors: custom.as_mut_ptr(),
                Flags: CC_FULLOPEN | CC_RGBINIT,
                ..Default::default()
            };
            MODAL.set(true);
            let picked = ChooseColorW(&mut dialog) != 0;
            MODAL.set(false);
            if picked {
                EDITOR.with_borrow_mut(|e| {
                    let c = &mut e.draft;
                    *match i {
                        0 => &mut c.background,
                        1 => &mut c.foreground,
                        _ => &mut c.accent,
                    } = dialog.rgbResult;
                });
            }
        }
        _ => EDITOR.with_borrow_mut(|e| e.edit(a)),
    }
    EDITOR.with_borrow_mut(|e| {
        e.hits.clear();
        e.hot = None;
    });
    InvalidateRect(h, null(), 0);
    UpdateWindow(h);
}
pub unsafe fn message(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            let changed = EDITOR.with_borrow_mut(|e| {
                let a = if m == WM_MOUSEMOVE { e.hit(l) } else { None };
                if a == e.hot {
                    return false;
                }
                e.hot = a;
                e.focus = None;
                true
            });
            if changed {
                if m == WM_MOUSEMOVE {
                    TrackMouseEvent(&mut TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as _,
                        dwFlags: TME_LEAVE,
                        hwndTrack: h,
                        dwHoverTime: 0,
                    });
                }
                hover::changed(h);
            }
        }
        WM_SETCURSOR if EDITOR.with_borrow(|e| e.hot.is_some()) && l as u16 == HTCLIENT as u16 => {
            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            return 1;
        }
        WM_LBUTTONUP => {
            if let Some(a) = EDITOR.with_borrow(|e| e.hit(l)) {
                run(h, a)
            }
        }
        WM_KEYDOWN if w == 27 => run(h, Cancel),
        WM_KEYDOWN if w == 9 => {
            let reverse = GetKeyState(VK_SHIFT as i32) < 0;
            EDITOR.with_borrow_mut(|e| {
                let n = e.hits.len();
                if n == 0 {
                    return;
                }
                let at = e.hits.iter().position(|p| Some(p.1) == e.focus);
                let i = if reverse {
                    (at.unwrap_or(0) + n - 1) % n
                } else {
                    at.map_or(0, |v| (v + 1) % n)
                };
                e.focus = Some(e.hits[i].1);
                e.hot = None;
            });
            hover::changed(h);
        }
        WM_KEYDOWN if matches!(w, 13 | 32) => {
            if let Some(a) = EDITOR.with_borrow(|e| e.focus) {
                run(h, a)
            }
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    0
}

pub(super) unsafe fn panel(dc: HDC, r: RECT) {
    let dpi = ((r.right * 96 + W / 2) / W).max(1) as u32;
    let cv = Canvas::new(dc, dpi, 14);
    cv.fill(r, BG, 0);
    EDITOR.with_borrow_mut(|e| crate::i18n::preview(e.draft.language, || draw(&cv, e)));
}
unsafe fn draw(cv: &Canvas, e: &mut Editor) {
    let c = &e.draft;
    let p = |x| px(x, cv.dpi);
    let r = |x, y, w, h| rect(p(x), p(y), p(x + w), p(y + h));
    let small = Canvas::new(cv.dc, cv.dpi, 13);
    let bold = Canvas::weighted(cv.dc, cv.dpi, 16, 600);
    e.hits.clear();
    let mut button = |bounds: RECT, label: &str, a: Action, active: bool, icon: bool| {
        let hot = e.hot == Some(a) || e.focus == Some(a);
        let bg = match (active, hot) {
            (true, true) => 0xffcabf,
            (true, false) => 0xfaa8bc,
            (false, true) => HOT,
            _ => BTN,
        };
        cv.fill(bounds, bg, p(6));
        cv.text(
            bounds,
            label,
            if active { BG } else { TEXT },
            icon,
            DT_CENTER,
        );
        e.hits.push((bounds, a));
    };
    for (pos, (i, label)) in [
        (0, crate::i18n::style()),
        (1, crate::i18n::widgets()),
        (3, crate::i18n::clock()),
        (4, crate::i18n::metrics()),
        (2, crate::i18n::motion()),
        (5, crate::i18n::music()),
        (6, crate::i18n::taskbar()),
    ]
    .into_iter()
    .enumerate()
    {
        button(
            r(
                [20, 78, 168, 237, 330, 424, 513][pos],
                14,
                [52, 84, 63, 87, 88, 83, 131][pos],
                36,
            ),
            label,
            Tab(i),
            e.tab == i,
            false,
        );
    }
    if e.tab == 6 {
        cv.fill(r(20, 66, 624, 110), 0x554237, p(9));
        let blend = |a: i32, b: i32| (a + (b - a) * c.taskbar_transparency as i32 / 100) as u32;
        let tint = blend(16, 55) | (blend(17, 66) << 8) | (blend(22, 85) << 16);
        cv.fill(r(20, 97, 624, 48), tint, 0);
        for dx in [0, 11] {
            for dy in [0, 11] {
                cv.fill(r(234 + dx, 111 + dy, 10, 10), 0xffbf55, 0);
            }
        }
        for (i, (glyph, color)) in [
            ("\u{e721}", TEXT),
            ("\u{e8b7}", 0x6ccdff),
            ("\u{e7fc}", 0xfaa8bc),
            ("\u{e8d6}", 0x8585ff),
        ]
        .into_iter()
        .enumerate()
        {
            let size = if i == 1 {
                22 + 22 * c.taskbar_zoom as i32 / 100
            } else {
                22
            };
            Canvas::new(cv.dc, cv.dpi, size).text(
                r(266 + i as i32 * 44, 97, 44, 48),
                glyph,
                color,
                true,
                DT_CENTER,
            );
        }
        small.text(
            r(36, 68, 540, 26),
            crate::i18n::preview_on_hover(),
            TEXT,
            false,
            DT_LEFT,
        );
    } else if e.tab != 1 {
        cv.fill(r(20, 66, 624, 110), 0x302723, p(9));
        let offset = SaveDC(cv.dc);
        SetViewportOrgEx(cv.dc, p(26), p(121) - p(c.height) / 2, null_mut());
        let bounds = r(0, 0, 612, c.height);
        // Fit all configured widgets in the preview even on a narrow panel.
        let mut dpi = cv.dpi;
        let mut preview = Canvas::new(cv.dc, dpi, c.font_size);
        loop {
            let trial = preview.bar(rect(0, 0, p(4000), 0), c, sample(), None);
            let reserve = if c.music && music::CURRENT.with_borrow(Option::is_some) {
                160
            } else {
                0
            };
            let width =
                trial.iter().map(|(_, b)| b.right - b.left).sum::<i32>() + px(c.gap + reserve, dpi);
            if width <= bounds.right || dpi <= 1 {
                break;
            }
            dpi = (dpi * bounds.right as u32 / width as u32).clamp(1, dpi - 1);
            preview = Canvas::new(cv.dc, dpi, c.font_size);
        }
        preview.fill(bounds, c.background, 0);
        preview.bar(bounds, c, sample(), None);
        RestoreDC(cv.dc, offset);
    }
    if e.tab == 6 {
        for (y, label, value, max) in [
            (
                192,
                crate::i18n::background_transparency(),
                c.taskbar_transparency,
                100u8,
            ),
            (296, crate::i18n::icon_zoom_on_hover(), c.taskbar_zoom, 40u8),
        ] {
            let action = |v| {
                if max == 100 {
                    TaskbarOpacity(v)
                } else {
                    TaskbarZoom(v)
                }
            };
            cv.fill(r(20, y, 624, 96), CARD, p(7));
            cv.text(r(36, y + 6, 360, 36), label, TEXT, false, DT_LEFT);
            cv.text(
                r(486, y + 6, 108, 36),
                &format!("{value}%"),
                TEXT,
                false,
                DT_CENTER,
            );
            for (x, v, glyph) in [
                (451, value.saturating_sub(5), "\u{e738}"),
                (599, value.saturating_add(5).min(max), "\u{e710}"),
            ] {
                let b = r(x, y + 9, 32, 30);
                if v == value {
                    cv.text(b, glyph, SUB, true, DT_CENTER);
                } else {
                    button(b, glyph, action(v), false, true);
                }
            }
            for i in 0..=4 {
                let v = max / 4 * i;
                let name = match (v, max) {
                    (0, 100) => "Windows".into(),
                    (0, _) => crate::i18n::off_short().into(),
                    (100, _) => crate::i18n::transparent().into(),
                    _ => format!("{v}%"),
                };
                button(
                    r(36 + 120 * i as i32, y + 51, 112, 33),
                    &name,
                    action(v),
                    v == value,
                    false,
                );
            }
        }
        small.text(
            r(26, 398, 614, 26),
            crate::i18n::taskbar_help(),
            SUB,
            false,
            DT_LEFT,
        );
        small.text(r(26, 424, 614, 26), taskbar::status(), SUB, false, DT_LEFT);
    } else if e.tab == 5 {
        cv.fill(r(20, 192, 624, 50), CARD, p(7));
        cv.text(
            r(36, 192, 380, 50),
            crate::i18n::mini_player_transparency(),
            TEXT,
            false,
            DT_LEFT,
        );
        let v = c.music_transparency;
        cv.text(
            r(486, 192, 108, 50),
            &format!("{v}%"),
            TEXT,
            false,
            DT_CENTER,
        );
        for (x, step, glyph) in [(451, -5, "\u{e738}"), (599, 5, "\u{e710}")] {
            let b = r(x, 202, 32, 30);
            if (v == 0 && step < 0) || (v == 60 && step > 0) {
                cv.text(b, glyph, SUB, true, DT_CENTER);
            } else {
                button(b, glyph, Transparency(step), false, true);
            }
        }
        for (i, (label, a, on)) in [
            (
                crate::i18n::show_artist_on_the_bar(),
                Artist,
                c.music_artist,
            ),
            (crate::i18n::repeat_and_shuffle(), Modes, c.music_modes),
            (
                crate::i18n::app_volume_and_equalizer(),
                Volume,
                c.music_volume,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 249 + i as i32 * 57;
            cv.fill(r(20, y, 624, 50), CARD, p(7));
            cv.text(r(36, y, 380, 50), label, TEXT, false, DT_LEFT);
            button(
                r(490, y + 9, 140, 32),
                if on {
                    crate::i18n::shown()
                } else {
                    crate::i18n::hidden()
                },
                a,
                on,
                false,
            );
        }
        small.text(
            r(26, 417, 616, 30),
            crate::i18n::playback_help(),
            SUB,
            false,
            DT_LEFT,
        );
    } else if e.tab == 3 {
        use config::{Date, Time};
        for (y, title) in [
            (190, crate::i18n::date()),
            (252, crate::i18n::time()),
            (314, crate::i18n::weekday()),
            (376, crate::i18n::seconds()),
        ] {
            cv.fill(r(20, y, 624, 56), CARD, p(7));
            cv.text(r(36, y, 140, 56), title, TEXT, false, DT_LEFT);
        }
        let now = time();
        for (i, (mode, name)) in [
            (
                Date::Short,
                format!("{} {}", now.wDay, short_month(c, now.wMonth)),
            ),
            (Date::Numeric, format!("{:02}.{:02}", now.wDay, now.wMonth)),
            (
                Date::Full,
                format!("{:02}.{:02}.{}", now.wDay, now.wMonth, now.wYear),
            ),
            (
                Date::Iso,
                format!("{}-{:02}-{:02}", now.wYear, now.wMonth, now.wDay),
            ),
            (Date::Hidden, crate::i18n::hide().into()),
        ]
        .into_iter()
        .enumerate()
        {
            button(
                r(147 + i as i32 * 98, 201, 93, 34),
                &name,
                DateFormat(mode),
                c.date == mode,
                false,
            );
        }
        for (i, (mode, name)) in [
            (Time::H24, crate::i18n::format_24_hour()),
            (Time::H12, crate::i18n::format_12_hour()),
            (Time::Hidden, crate::i18n::hide()),
        ]
        .into_iter()
        .enumerate()
        {
            button(
                r(270 + i as i32 * 122, 263, 117, 34),
                name,
                TimeFormat(mode),
                c.time == mode,
                false,
            );
        }
        for (y, on, a) in [
            (325, c.weekday, Weekday),
            (387, c.seconds && c.time != Time::Hidden, Seconds),
        ] {
            button(
                r(514, y, 117, 34),
                if on {
                    crate::i18n::on()
                } else {
                    crate::i18n::off()
                },
                a,
                on,
                false,
            );
        }
    } else if e.tab == 4 {
        for (x, label) in [
            (36, crate::i18n::metric()),
            (202, crate::i18n::usage_display()),
            (484, crate::i18n::temperature()),
        ] {
            small.text(r(x, 185, 208, 27), label, SUB, false, DT_LEFT);
        }
        let sensors = temperature::values();
        for (i, label) in ["CPU", "GPU", "RAM"].into_iter().enumerate() {
            let y = 216 + i as i32 * 64;
            cv.fill(r(20, y, 624, 58), CARD, p(7));
            bold.text(r(36, y, 62, 58), label, TEXT, false, DT_LEFT);
            let reading =
                sensors[i].map_or_else(|| crate::i18n::no_data().into(), |v| format!("{v} °C"));
            small.text(r(98, y, 98, 58), &reading, SUB, false, DT_LEFT);
            button(
                r(202, y + 12, 112, 34),
                crate::i18n::percent(),
                BarMode(i, false),
                !c.load_bars[i],
                false,
            );
            button(
                r(320, y + 12, 112, 34),
                crate::i18n::bar(),
                BarMode(i, true),
                c.load_bars[i],
                false,
            );
            let on = c.temperatures[i];
            button(
                r(484, y + 12, 146, 34),
                if on {
                    crate::i18n::shown_temperature()
                } else {
                    crate::i18n::hidden_temperature()
                },
                Degrees(i),
                on,
                false,
            );
        }
        for (x, v, name) in [
            (30, 20, crate::i18n::below_60()),
            (154, 60, "60–84%"),
            (280, 85, crate::i18n::high_load()),
        ] {
            cv.fill(r(x, 420, 12, 12), load_color(v), p(6));
            small.text(r(x + 19, 412, 92, 28), name, SUB, false, DT_LEFT);
        }
        small.text(
            r(30, 440, 607, 22),
            crate::i18n::sensor_help(),
            SUB,
            false,
            DT_LEFT,
        );
    } else if e.tab != 1 {
        let (start, labels) = if e.tab == 0 {
            (
                0,
                &[
                    crate::i18n::bar_height(),
                    crate::i18n::font_size(),
                    crate::i18n::widget_spacing(),
                    crate::i18n::refresh_interval(),
                ][..],
            )
        } else {
            (
                4,
                &[
                    crate::i18n::show_details(),
                    crate::i18n::open_and_close_widgets(),
                    crate::i18n::hover_highlight(),
                ][..],
            )
        };
        let row = if e.tab == 0 { 46 } else { 60 };
        for (index, label) in labels.iter().enumerate() {
            let i = index + start;
            let y = 192 + index as i32 * row;
            let (v, min, max, _) = number(c, i);
            cv.fill(r(20, y, 624, row - 4), CARD, p(7));
            cv.text(r(36, y, 370, row - 4), label, TEXT, false, DT_LEFT);
            let unit = if i < 3 {
                crate::i18n::px()
            } else {
                crate::i18n::ms()
            };
            cv.text(
                r(486, y, 108, row - 4),
                &format!("{v} {unit}"),
                TEXT,
                false,
                DT_CENTER,
            );
            for (x, dir, glyph) in [(451, -1, "\u{e738}"), (599, 1, "\u{e710}")] {
                let b = r(x, y + (row - 34) / 2, 32, 30);
                if (v <= min && dir < 0) || (v >= max && dir > 0) {
                    cv.text(b, glyph, SUB, true, DT_CENTER);
                } else {
                    button(b, glyph, Step(i, dir), false, true)
                }
            }
        }
        if e.tab == 0 {
            for (i, (label, color)) in [
                (crate::i18n::background(), c.background),
                (crate::i18n::text(), c.foreground),
                (crate::i18n::accent(), c.accent),
            ]
            .into_iter()
            .enumerate()
            {
                let x = 20 + i as i32 * 210;
                button(r(x, 389, 204, 62), "", Color(i), false, false);
                cv.fill(r(x + 13, 402, 36, 36), color, p(9));
                cv.text(r(x + 62, 398, 123, 22), label, TEXT, false, DT_LEFT);
                small.text(
                    r(x + 62, 420, 123, 22),
                    &config::hex(color),
                    SUB,
                    false,
                    DT_LEFT,
                );
            }
        } else {
            bold.text(
                r(25, 389, 614, 27),
                crate::i18n::disable_animations(),
                TEXT,
                false,
                DT_LEFT,
            );
            cv.text(
                r(25, 419, 614, 24),
                crate::i18n::animation_help(),
                SUB,
                false,
                DT_LEFT,
            );
        }
    } else {
        small.text(
            r(24, 60, 614, 31),
            crate::i18n::widget_order_help(),
            SUB,
            false,
            DT_LEFT,
        );
        cv.fill(r(20, 93, 624, 34), CARD, p(6));
        cv.text(
            r(35, 93, 133, 34),
            crate::i18n::music(),
            TEXT,
            false,
            DT_LEFT,
        );
        small.text(
            r(168, 93, 320, 34),
            crate::i18n::centered_while_playing_or_paused(),
            SUB,
            false,
            DT_LEFT,
        );
        button(
            r(503, 96, 129, 28),
            if c.music {
                crate::i18n::enabled()
            } else {
                crate::i18n::hidden_temperature()
            },
            ShowMusic,
            c.music,
            false,
        );
        let hidden = ITEMS
            .into_iter()
            .filter(|i| !c.left.contains(i) && !c.right.contains(i));
        for (row, i) in c
            .left
            .iter()
            .chain(&c.right)
            .copied()
            .chain(hidden)
            .enumerate()
        {
            let y = 130 + row as i32 * 37;
            cv.fill(r(20, y, 624, 34), CARD, p(6));
            cv.text(r(35, y, 213, 34), title(i), TEXT, false, DT_LEFT);
            let side = if c.left.contains(&i) {
                0
            } else if c.right.contains(&i) {
                1
            } else {
                2
            };
            for (k, name) in [
                crate::i18n::left(),
                crate::i18n::right(),
                crate::i18n::hide(),
            ]
            .iter()
            .enumerate()
            {
                let b = r(259 + k as i32 * 90, y + 3, 85, 28);
                if k == 2 && side != 2 && c.left.len() + c.right.len() == 1 {
                    cv.text(b, name, SUB, false, DT_CENTER);
                } else {
                    button(b, name, Side(i, k), side == k, false)
                }
            }
            if side != 2 {
                let items = if side == 0 { &c.left } else { &c.right };
                if items.first() != Some(&i) {
                    button(r(563, y + 3, 31, 28), "\u{e70e}", Move(i, -1), false, true)
                }
                if items.last() != Some(&i) {
                    button(r(601, y + 3, 31, 28), "\u{e70d}", Move(i, 1), false, true)
                }
            }
        }
    }
    cv.fill(r(20, 469, 624, 1), BTN, 0);
    use crate::i18n::Language::{Auto, En, Ru};
    for (x, width, lang, label) in [
        (201, 66, Auto, "Auto"),
        (272, 49, En, "EN"),
        (326, 49, Ru, "RU"),
    ] {
        button(
            r(x, 483, width, 35),
            label,
            Language(lang),
            c.language == lang,
            false,
        );
    }
    button(
        r(20, 483, 169, 35),
        crate::i18n::defaults(),
        Reset,
        false,
        false,
    );
    button(
        r(387, 483, 117, 35),
        crate::i18n::cancel(),
        Cancel,
        false,
        false,
    );
    button(
        r(514, 483, 130, 35),
        crate::i18n::apply(),
        Save,
        true,
        false,
    );
}
#[test]
fn edit_layout() {
    let mut e = Editor::new();
    e.edit(Language(crate::i18n::Language::En));
    assert_eq!(e.draft.language, crate::i18n::Language::En);
    e.edit(TaskbarOpacity(100));
    e.edit(TaskbarZoom(25));
    assert_eq!(
        (e.draft.taskbar_transparency, e.draft.taskbar_zoom),
        (100, 25)
    );
    e.edit(Side(Cpu, 1));
    assert_eq!(e.draft.right.last(), Some(&Cpu));
    e.edit(Move(Cpu, -1));
    assert_eq!(e.draft.right.last(), Some(&Bell));
    for i in ITEMS {
        e.edit(Side(i, 2))
    }
    assert_eq!(e.draft.left.len() + e.draft.right.len(), 1);
    e.edit(Reset);
    assert_eq!(e.draft, config::parse(config::DEFAULT).unwrap());
}
