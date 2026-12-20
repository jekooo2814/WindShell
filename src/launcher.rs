use super::*;
use desktop::Entry;
use std::sync::Arc;
thread_local! {
    static MOTION:RefCell<Option<Transition>>=const{RefCell::new(None)};
    static WINDOW:Cell<HWND>=const{Cell::new(null_mut())};
    static STATE:RefCell<State>=RefCell::new(State::default());
}
struct Transition {
    clock: mpsc::Sender<()>,
    start: Instant,
    from: f32,
    phase: f32,
    closing: bool,
    duration: f32,
    frame: Option<SlideImage>,
}
fn opacity(t: f32) -> u8 {
    let t = (t / 0.85).clamp(0., 1.);
    (255. * t * t * (3. - 2. * t)).round() as u8
}
fn rise(t: f32, depth: f32, dpi: u32) -> i32 {
    let delay = 0.16 * depth;
    let u = ((t - delay) / (1. - delay)).clamp(0., 1.);
    (px(22, dpi) as f32 * (0.6 + 0.4 * depth) * (1. - u).powi(3)).round() as i32
}
unsafe fn transition(h: HWND, closing: bool) -> bool {
    let c = config();
    let ms = c.widget_animation_ms.unwrap_or(c.animation_ms);
    let mut enabled = 1i32;
    SystemParametersInfoW(
        SPI_GETCLIENTAREAANIMATION,
        0,
        (&mut enabled as *mut i32).cast(),
        0,
    );
    if c.animation_ms == 0 || ms == 0 || enabled == 0 {
        return false;
    }
    let duration = ms as f32 / 1000. * if closing { 0.78 } else { 1. };
    if MOTION.with_borrow_mut(|m| {
        let Some(a) = m else { return false };
        if a.closing != closing {
            a.from = a.phase;
            a.closing = closing;
            a.start = Instant::now();
            a.duration = duration;
        }
        true
    }) {
        return true;
    }
    let Some(clock) = frame_clock(h) else {
        return false;
    };
    hover::forget(h);
    let from = if closing { 1. } else { 0. };
    MOTION.replace(Some(Transition {
        clock,
        start: Instant::now(),
        from,
        phase: from,
        closing,
        duration,
        frame: None,
    }));
    true
}
unsafe fn begin_frames(h: HWND) {
    InvalidateRect(h, null(), 0);
    UpdateWindow(h);
    MOTION.with_borrow_mut(|m| {
        if let Some(a) = m {
            a.start = Instant::now();
            let _ = a.clock.send(());
        }
    });
}
unsafe fn dismiss(h: HWND) {
    let running = MOTION.with_borrow(Option::is_some);
    if !transition(h, true) {
        close();
    } else if !running {
        begin_frames(h);
    }
}
unsafe fn tick(h: HWND) {
    let Some((t, closing)) = MOTION.with_borrow_mut(|m| {
        let a = m.as_mut()?;
        let delta = a.start.elapsed().as_secs_f32() / a.duration;
        a.phase = (a.from + if a.closing { -delta } else { delta }).clamp(0., 1.);
        Some((a.phase, a.closing))
    }) else {
        return;
    };
    if closing && t <= 0. {
        close();
        return;
    }
    SetLayeredWindowAttributes(h, 0, opacity(t), LWA_ALPHA);
    if t >= 1. && !closing {
        MOTION.take();
    }
    InvalidateRect(h, null(), 0);
    UpdateWindow(h);
    MOTION.with_borrow(|m| {
        if let Some(a) = m {
            let _ = a.clock.send(());
        }
    });
}
fn dirty() {
    MOTION.with_borrow_mut(|m| {
        if let Some(a) = m {
            a.frame = None;
        }
    });
}
#[derive(Default)]
struct State {
    items: Vec<Arc<Entry>>,
    loaded: bool,
    query: String,
    filtered: Vec<usize>,
    selected: usize,
    cols: usize,
    rows: usize,
    stride: i32,
    hits: Vec<(RECT, usize)>,
    hot: Option<usize>,
    dark: bool,
    backdrop: Option<SlideImage>,
}
impl State {
    fn filter(&mut self) {
        let key = self.query.trim().to_lowercase();
        self.filtered = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, e)| e.key.contains(&key))
            .map(|(i, _)| i)
            .collect();
        self.selected = 0;
        self.hot = None;
        self.hits.clear();
    }
    fn hit(&self, l: LPARAM) -> Option<usize> {
        let pt = POINT {
            x: l as i16 as i32,
            y: (l >> 16) as i16 as i32,
        };
        self.hits
            .iter()
            .find(|(r, _)| unsafe { PtInRect(r, pt) != 0 })
            .map(|(_, i)| *i)
    }
    fn page(&self) -> usize {
        (self.cols * self.rows).max(1)
    }
    fn step(&mut self, delta: isize) {
        self.selected = self
            .selected
            .saturating_add_signed(delta)
            .min(self.filtered.len().saturating_sub(1));
        self.hot = None;
    }
}
pub fn owns(h: HWND) -> bool {
    !h.is_null() && WINDOW.get() == h
}
pub unsafe fn update(items: Vec<Arc<Entry>>) {
    let changed = STATE.with_borrow_mut(|s| {
        if s.loaded
            && items.len() == s.items.len()
            && items.iter().zip(&s.items).all(|(a, b)| Arc::ptr_eq(a, b))
        {
            return false;
        }
        s.loaded = true;
        let old = s.filtered.get(s.selected).map(|&i| s.items[i].clone());
        s.items = items;
        s.filter();
        if let Some(selected) = old {
            s.selected = s
                .filtered
                .iter()
                .position(|&i| s.items[i].id == selected.id)
                .unwrap_or(0);
        }
        true
    });
    let h = WINDOW.get();
    if changed && !h.is_null() {
        dirty();
        InvalidateRect(h, null(), 0);
    }
}
pub unsafe fn close() {
    MOTION.take();
    let h = WINDOW.replace(null_mut());
    if !h.is_null() {
        STATE.with_borrow_mut(|s| s.backdrop = None);
        DestroyWindow(h);
    }
}
unsafe fn theme(h: HWND) {
    dirty();
    use windows_sys::Win32::System::Registry::*;
    let mut light = 1u32;
    RegGetValueW(
        HKEY_CURRENT_USER,
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("AppsUseLightTheme"),
        RRF_RT_REG_DWORD,
        null_mut(),
        (&mut light as *mut u32).cast(),
        &mut 4u32,
    );
    let dark = (light == 0) as i32;
    DwmSetWindowAttribute(
        h,
        DWMWA_USE_IMMERSIVE_DARK_MODE as _,
        (&dark as *const i32).cast(),
        4,
    );
    STATE.with_borrow_mut(|s| {
        s.dark = dark != 0;
    });
    InvalidateRect(h, null(), 0);
}
pub unsafe fn toggle() {
    if !WINDOW.get().is_null() {
        let h = WINDOW.get();
        if MOTION.with_borrow(|m| m.as_ref().is_some_and(|a| a.closing)) {
            transition(h, false);
            SetForegroundWindow(h);
        } else {
            dismiss(h);
        }
        return;
    }
    if settings::modal() {
        return;
    }
    close_popup();
    let mut pt = POINT::default();
    GetCursorPos(&mut pt);
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    if GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut monitor) == 0 {
        return;
    }
    let h = window(
        w!("Desktop Launcher"),
        null_mut(),
        WS_EX_TOPMOST | WS_EX_LAYERED,
        monitor.rcWork,
    );
    if h.is_null() {
        return;
    }
    let backdrop = blur(monitor.rcWork, GetDpiForWindow(h));
    WINDOW.set(h);
    STATE.with_borrow_mut(|s| s.backdrop = backdrop);
    STATE.with_borrow_mut(|s| {
        s.query.clear();
        s.filter();
    });
    theme(h);
    desktop::refresh();
    SetTimer(h, desktop::REFRESH, 2000, None);
    let animated = transition(h, false);
    SetLayeredWindowAttributes(h, 0, if animated { 0 } else { 255 }, LWA_ALPHA);
    ShowWindow(h, SW_SHOW);
    SetForegroundWindow(h);
    SetFocus(h);
    begin_frames(h);
}
const EXIT: usize = usize::MAX;
const CLEAR: usize = EXIT - 1;
pub unsafe fn message(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if matches!(
        m,
        WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONUP | WM_CHAR | WM_KEYDOWN | WM_MOUSEWHEEL
    ) {
        let moving = MOTION.with_borrow(Option::is_some);
        if moving && matches!(m, WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONUP) {
            return 0;
        }
        if moving && matches!(m, WM_CHAR | WM_KEYDOWN | WM_MOUSEWHEEL) {
            dirty();
        }
    }
    match m {
        SLIDE_FRAME => tick(h),
        WM_ERASEBKGND => return 1,
        WM_PAINT => paint(h),
        WM_SETTINGCHANGE | WM_THEMECHANGED => theme(h),
        WM_TIMER if w == desktop::REFRESH => desktop::refresh(),
        WM_ACTIVATE if w & 65535 == 0 => {
            PostMessageW(h, WM_CLOSE, 0, 0);
        }
        WM_CLOSE => dismiss(h),
        WM_DISPLAYCHANGE => close(),
        WM_MOUSEMOVE => {
            let changed = STATE.with_borrow_mut(|s| {
                let a = s.hit(l);
                let change = a != s.hot;
                s.hot = a;
                change
            });
            if changed {
                TrackMouseEvent(&mut TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as _,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                });
                hover::changed(h);
            }
        }
        WM_MOUSELEAVE => {
            STATE.with_borrow_mut(|s| s.hot = None);
            hover::changed(h);
        }
        WM_SETCURSOR if STATE.with_borrow(|s| s.hot.is_some()) => {
            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
            return 1;
        }
        WM_LBUTTONUP | WM_KEYDOWN if m == WM_LBUTTONUP || w == 13 || w == 27 => {
            let index = STATE.with_borrow(|s| {
                if m == WM_LBUTTONUP {
                    s.hit(l)
                } else if w == 27 {
                    Some(EXIT)
                } else {
                    Some(s.selected)
                }
            });
            match index {
                Some(EXIT) => dismiss(h),
                Some(CLEAR) => {
                    STATE.with_borrow_mut(|s| {
                        s.query.clear();
                        s.filter()
                    });
                    InvalidateRect(h, null(), 0);
                }
                Some(i) => {
                    let entry =
                        STATE.with_borrow(|s| s.filtered.get(i).map(|&id| s.items[id].clone()));
                    if let Some(entry) = entry {
                        close();
                        desktop::open(&entry);
                    }
                }
                None => {}
            }
        }
        WM_CHAR => {
            STATE.with_borrow_mut(|s| {
                if w == 8 {
                    s.query.pop();
                } else if let Some(ch) =
                    char::from_u32(w as u32).filter(|c| !c.is_control() && s.query.len() < 256)
                {
                    s.query.push(ch);
                } else {
                    return;
                }
                s.filter();
            });
            InvalidateRect(h, null(), 0);
        }
        WM_KEYDOWN | WM_MOUSEWHEEL => {
            STATE.with_borrow_mut(|s| {
                let page = s.page() as isize;
                let step = if m == WM_MOUSEWHEEL {
                    if (w >> 16) as i16 > 0 {
                        -page
                    } else {
                        page
                    }
                } else {
                    match w {
                        37 => -1,
                        39 => 1,
                        38 => -(s.cols as isize),
                        40 => s.cols as isize,
                        33 => -page,
                        34 => page,
                        36 => -(s.selected as isize),
                        35 => s.filtered.len() as isize,
                        _ => return,
                    }
                };
                if m != WM_MOUSEWHEEL || s.filtered.len() > s.page() {
                    s.step(step);
                }
            });
            InvalidateRect(h, null(), 0);
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    0
}
unsafe fn surface(target: HDC, w: i32, h: i32) -> Option<SlideImage> {
    let bitmap = CreateCompatibleBitmap(target, w, h);
    if bitmap.is_null() {
        return None;
    }
    let dc = CreateCompatibleDC(target);
    if dc.is_null() {
        DeleteObject(bitmap);
        return None;
    }
    Some(SlideImage {
        dc,
        bitmap,
        previous: SelectObject(dc, bitmap),
    })
}
// Downsample directly into a small, memory-only bitmap before showing the window.
// Upscale once and reuse the diffuse background for the lifetime of this opening.
unsafe fn blur(r: RECT, dpi: u32) -> Option<SlideImage> {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let scale = px(24, dpi).max(1);
    let (sw, sh) = ((w / scale).max(2), (h / scale).max(2));
    let screen = GetDC(null_mut());
    if screen.is_null() {
        return None;
    }
    let small = surface(screen, sw, sh);
    let large = surface(screen, w, h);
    let ok = small.as_ref().is_some_and(|b| {
        SetStretchBltMode(b.dc, HALFTONE);
        SetBrushOrgEx(b.dc, 0, 0, null_mut());
        StretchBlt(b.dc, 0, 0, sw, sh, screen, r.left, r.top, w, h, SRCCOPY) != 0
    });
    ReleaseDC(null_mut(), screen);
    if !ok {
        return None;
    }
    let small = small?;
    let large = large?;
    SelectObject(small.dc, small.previous);
    let mut image = null_mut();
    if GdipCreateBitmapFromHBITMAP(small.bitmap, null_mut(), &mut image) != 0 {
        return None;
    }
    let mut graphics = null_mut();
    let mut drawn = false;
    if GdipCreateFromHDC(large.dc, &mut graphics) == 0 {
        GdipSetInterpolationMode(graphics, InterpolationModeHighQualityBicubic);
        drawn = GdipDrawImageRectI(
            graphics,
            image.cast(),
            -scale,
            -scale,
            w + 2 * scale,
            h + 2 * scale,
        ) == 0;
        GdipDeleteGraphics(graphics);
    }
    GdipDisposeImage(image.cast());
    drawn.then_some(large)
}
// Cache the rendered tiles once. Shift the header and successive rows with
// a slight delay, placing the joins in the empty gutters between them.
unsafe fn composite(target: HDC, r: RECT, frame: &SlideImage, t: f32, dpi: u32) {
    let p = |v| px(v, dpi);
    let (w, h) = (r.right, r.bottom);
    let top = (h / 18).min(p(70)) + p(179);
    let footer = h - p(53);
    let (rows, stride) = STATE.with_borrow(|s| (s.rows.max(1) as i32, s.stride));
    let first = rise(t, 0., dpi);
    if first > 0 {
        BitBlt(target, 0, 0, w, first, frame.dc, 0, 0, SRCCOPY);
    }
    let mut y = first;
    for row in 0..=rows {
        let depth = row as f32 / rows as f32;
        let offset = rise(t, depth, dpi);
        let bottom = if row == rows {
            h
        } else {
            (top + row * stride - 2 + rise(t, (row + 1) as f32 / rows as f32, dpi))
                .min(footer + offset)
                .min(h)
        };
        if bottom > y {
            BitBlt(
                target,
                0,
                y,
                w,
                bottom - y,
                frame.dc,
                0,
                y - offset,
                SRCCOPY,
            );
            y = bottom;
        }
    }
}
unsafe fn paint(h: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let target = BeginPaint(h, &mut ps);
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    let cached = MOTION.with_borrow(|m| {
        let Some(a) = m else { return false };
        let Some(frame) = &a.frame else { return false };
        composite(target, r, frame, a.phase, GetDpiForWindow(h));
        true
    });
    if !cached && r.right > 0 && r.bottom > 0 && !hover::paint_tick(h, target, r) {
        if let Some(image) = surface(target, r.right, r.bottom) {
            let cv = Canvas::new(image.dc, GetDpiForWindow(h), 14);
            STATE.with_borrow_mut(|s| {
                cv.fill(r, if s.dark { 0x191512 } else { 0xf6f5f4 }, 0);
                if let Some(back) = &s.backdrop {
                    GdiAlphaBlend(
                        image.dc,
                        0,
                        0,
                        r.right,
                        r.bottom,
                        back.dc,
                        0,
                        0,
                        r.right,
                        r.bottom,
                        BLENDFUNCTION {
                            SourceConstantAlpha: if s.dark { 102 } else { 78 },
                            ..Default::default()
                        },
                    );
                }
                draw(&cv, r, s);
            });
            drop(cv);
            if MOTION.with_borrow(Option::is_some) {
                MOTION.with_borrow_mut(|m| {
                    if let Some(a) = m {
                        composite(target, r, &image, a.phase, GetDpiForWindow(h));
                        a.frame = Some(image);
                    }
                });
            } else {
                hover::present(h, target, r, image);
            }
        }
    }
    EndPaint(h, &ps);
}
unsafe fn draw(cv: &Canvas, r: RECT, s: &mut State) {
    let p = |v| px(v, cv.dpi);
    let (fg, sub, card, hot, accent, active) = if s.dark {
        (0xfcfaf9, 0xcac1bc, 0x302a27, 0x423b37, 0xffbda9, 0x523d36)
    } else {
        (0x241d19, 0x615651, 0xffffff, 0xeee7e2, 0xa44734, 0xffe6de)
    };
    let small = Canvas::new(cv.dc, cv.dpi, 13);
    let header = Canvas::weighted(cv.dc, cv.dpi, 28, 600);
    let icon = Canvas::new(cv.dc, cv.dpi, 18);
    let width = (r.right - p(48)).min(p(1210)).max(1);
    let x = (r.right - width) / 2;
    let end = x + width;
    let y = (r.bottom / 18).min(p(70));
    s.hits.clear();
    header.text(
        rect(x, y, end - p(60), y + p(42)),
        "Desktop Launcher",
        fg,
        false,
        DT_LEFT | DT_END_ELLIPSIS,
    );
    let exit = rect(end - p(40), y, end, y + p(40));
    if s.hot == Some(EXIT) {
        cv.fill(exit, hot, p(10));
    }
    icon.text(exit, "\u{e8bb}", sub, true, DT_CENTER);
    s.hits.push((exit, EXIT));
    let search = rect(x, y + p(60), end, y + p(112));
    cv.fill(search, card, p(14));
    icon.text(
        rect(x + p(15), search.top, x + p(48), search.bottom),
        "\u{e721}",
        accent,
        true,
        DT_CENTER,
    );
    let empty = s.query.is_empty();
    let input = Canvas::new(cv.dc, cv.dpi, 16);
    input.text(
        rect(x + p(56), search.top, end - p(55), search.bottom),
        if empty {
            crate::i18n::launcher_search()
        } else {
            &s.query
        },
        if empty { sub } else { fg },
        false,
        DT_LEFT | DT_END_ELLIPSIS,
    );
    if !empty {
        let clear = rect(end - p(50), search.top, end, search.bottom);
        cv.text(
            clear,
            "\u{e711}",
            if s.hot == Some(CLEAR) { accent } else { sub },
            true,
            DT_CENTER,
        );
        s.hits.push((clear, CLEAR));
    }
    let top = y + p(179);
    let footer = r.bottom - p(53);
    let count = s.filtered.len();
    s.cols = (width / p(120).max(1)).max(1) as usize;
    s.rows = ((footer - top) / p(116).max(1)).max(1) as usize;
    let stride = ((footer - top) / s.rows as i32).clamp(p(110), p(135));
    s.stride = stride;
    let page = s.page();
    let start = s.selected / page * page;
    let section = Canvas::weighted(cv.dc, cv.dpi, 16, 600);
    let label = if empty {
        crate::i18n::desktop()
    } else {
        crate::i18n::search_results()
    };
    section.text(
        rect(x, top - p(46), end, top - p(13)),
        &format!("{label}   ·   {count}"),
        fg,
        false,
        DT_LEFT,
    );
    if count > page {
        cv.text(
            rect(x, top - p(46), end, top - p(13)),
            &format!("{}  /  {}", start / page + 1, count.div_ceil(page)),
            sub,
            false,
            DT_RIGHT,
        );
    }
    if count == 0 {
        input.text(
            rect(x, top, end, footer),
            if !s.loaded {
                crate::i18n::loading()
            } else if empty {
                crate::i18n::your_desktop_is_empty()
            } else {
                crate::i18n::no_results_found()
            },
            sub,
            false,
            DT_CENTER,
        );
    }
    let src = CreateCompatibleDC(cv.dc);
    for (n, i) in s.filtered.iter().skip(start).take(page).enumerate() {
        let entry = &s.items[*i];
        let col = (n % s.cols) as i32;
        let left = x + col * width / s.cols as i32;
        let right = x + (col + 1) * width / s.cols as i32;
        let cy = top + (n / s.cols) as i32 * stride;
        let tile = rect(left + p(4), cy, right - p(4), cy + stride - p(5));
        s.hits.push((tile, start + n));
        let selected = s.selected == start + n;
        let hover = s.hot == Some(start + n);
        if selected || hover {
            cv.fill(tile, if hover { hot } else { active }, p(15));
        }
        let center = (left + right) / 2;
        let size = p(48);
        let mut bm = BITMAP::default();
        if entry.icon != 0
            && GetObjectW(
                entry.icon as HBITMAP,
                size_of::<BITMAP>() as _,
                (&mut bm as *mut BITMAP).cast(),
            ) != 0
        {
            let old = SelectObject(src, entry.icon as HBITMAP);
            GdiAlphaBlend(
                cv.dc,
                center - size / 2,
                cy + p(10),
                size,
                size,
                src,
                0,
                0,
                bm.bmWidth,
                bm.bmHeight,
                BLENDFUNCTION {
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                    ..Default::default()
                },
            );
            SelectObject(src, old);
        } else {
            header.text(
                rect(left, cy, right, cy + p(70)),
                "\u{e8a5}",
                accent,
                true,
                DT_CENTER,
            );
        }
        let mut text = rect(tile.left + p(5), cy + p(64), tile.right - p(5), cy + p(106));
        let font = SelectObject(cv.dc, cv.normal);
        SetTextColor(cv.dc, fg);
        let title: Vec<u16> = entry.name.encode_utf16().collect();
        DrawTextW(
            cv.dc,
            title.as_ptr(),
            title.len() as i32,
            &mut text,
            DT_CENTER | DT_NOPREFIX | DT_WORDBREAK | DT_END_ELLIPSIS | DT_EDITCONTROL,
        );
        SelectObject(cv.dc, font);
    }
    DeleteDC(src);
    let foot = rect(x, footer, end, r.bottom - p(14));
    small.text(
        foot,
        crate::i18n::launcher_keys(),
        sub,
        false,
        DT_LEFT | DT_END_ELLIPSIS,
    );
    if width > p(600) {
        small.text(foot, desktop::shortcut(), sub, false, DT_RIGHT);
    }
}
#[test]
fn search_and_paging() {
    let mut s = State {
        cols: 2,
        rows: 1,
        ..Default::default()
    };
    for name in ["Файл", "Папка", "Другая папка"] {
        s.items.push(Arc::new(Entry {
            name: name.into(),
            key: name.to_lowercase(),
            id: vec![],
            icon: 0,
        }));
    }
    s.filter();
    s.step(s.page() as isize);
    assert_eq!(s.selected, 2);
    s.query = "ПАП".into();
    s.filter();
    assert_eq!(s.filtered, [1, 2]);
    assert_eq!(s.selected, 0);
    s.query = "no match".into();
    s.filter();
    s.step(1);
    assert_eq!(s.selected, 0);
}
#[test]
fn launcher_easing() {
    assert_eq!(opacity(0.), 0);
    assert_eq!(opacity(1.), 255);
    for dpi in [96, 120, 144, 192] {
        for step in 0..100 {
            let t = step as f32 / 100.;
            assert!(opacity(t) <= opacity(t + 0.01));
            assert!(rise(t, 1., dpi) >= rise(t, 0., dpi));
            assert!(rise(t, 1., dpi) >= rise(t + 0.01, 1., dpi));
        }
        assert_eq!(rise(1., 1., dpi), 0);
    }
}

#[cfg(test)]
#[path = "screenshots.rs"]
mod screenshots;
