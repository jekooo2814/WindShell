use super::*;
use Item::*;
#[path = "calendar_view.rs"]
mod calendar_view;
#[path = "hover.rs"]
pub mod hover;
#[path = "launcher.rs"]
pub mod launcher;
#[path = "quick_view.rs"]
mod quick_view;
#[path = "settings.rs"]
pub mod settings;
use windows_sys::Win32::Graphics::GdiPlus::*;
pub struct Smoothing(usize);
impl Smoothing {
    pub unsafe fn start() -> Self {
        let mut token = 0;
        GdiplusStartup(
            &mut token,
            &GdiplusStartupInput {
                GdiplusVersion: 1,
                ..Default::default()
            },
            null_mut(),
        );
        Self(token)
    }
}
impl Drop for Smoothing {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe { GdiplusShutdown(self.0) }
        }
    }
}

pub fn time() -> SYSTEMTIME {
    let mut t = SYSTEMTIME::default();
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    t
}
const MONTH: [&str; 12] = [
    "янв.",
    "февр.",
    "мар.",
    "апр.",
    "мая",
    "июн.",
    "июл.",
    "авг.",
    "сент.",
    "окт.",
    "нояб.",
    "дек.",
];
fn short_month(c: &Config, month: u16) -> &'static str {
    let months = if c.language.is_ru() {
        MONTH
    } else {
        [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ]
    };
    months[month as usize - 1]
}
fn percent(n: Option<u32>) -> String {
    n.map_or_else(|| "—".into(), |v| format!("{v}%"))
}
fn clock_text(c: &Config, t: SYSTEMTIME) -> String {
    use config::{Date, Time};
    let mut parts = vec![];
    if c.weekday {
        let days = if c.language.is_ru() {
            ["вс", "пн", "вт", "ср", "чт", "пт", "сб"]
        } else {
            ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
        };
        parts.push(days[t.wDayOfWeek as usize].to_string())
    }
    let (d, m, y) = (t.wDay, t.wMonth, t.wYear);
    match c.date {
        Date::Short => parts.push(format!("{d} {}", short_month(c, m))),
        Date::Numeric => parts.push(format!("{d:02}.{m:02}")),
        Date::Full => parts.push(format!("{d:02}.{m:02}.{y}")),
        Date::Iso => parts.push(format!("{y}-{m:02}-{d:02}")),
        Date::Hidden => {}
    }
    if c.time != Time::Hidden {
        let hour = if c.time == Time::H12 {
            (t.wHour + 11) % 12 + 1
        } else {
            t.wHour
        };
        let mut time = format!("{hour:02}:{:02}", t.wMinute);
        if c.seconds {
            time.push_str(&format!(":{:02}", t.wSecond))
        }
        if c.time == Time::H12 {
            time.push_str(if t.wHour < 12 { " AM" } else { " PM" })
        }
        parts.push(time)
    }
    parts.join(" ")
}
fn load_color(v: u32) -> u32 {
    match v {
        0..=59 => 0xaedc70,
        60..=84 => 0x60bafa,
        _ => 0x8181ff,
    }
}
fn label(i: Item, s: Sample, t: SYSTEMTIME, c: &Config) -> String {
    match i {
        Cpu => format!("CPU {}", percent(s.cpu)),
        Gpu => format!("GPU {}", percent(s.gpu)),
        Ram => format!("RAM {}", percent(s.ram)),
        Clock => clock_text(c, t),
        Menu => "\u{e712}".into(),
        Network => quick::MODEL.with_borrow(|m| quick::wifi(&m.net).into()),
        Sound => quick::MODEL.with_borrow(|m| {
            let v = &m.audio.channels[0];
            quick::speaker(v.level, v.muted).into()
        }),
        Battery => {
            quick::MODEL.with_borrow(|m| percent(m.battery.and_then(|b| b.percent).map(u32::from)))
        }
        Bell => "\u{ea8f}".into(),
        Music => String::new(),
    }
}
pub fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT {
        left,
        top,
        right,
        bottom,
    }
}
struct Canvas {
    dc: HDC,
    dpi: u32,
    normal: HFONT,
    icon: HFONT,
}
impl Canvas {
    unsafe fn new(dc: HDC, dpi: u32, size: i32) -> Self {
        Self::weighted(dc, dpi, size, FW_NORMAL as i32)
    }
    unsafe fn weighted(dc: HDC, dpi: u32, size: i32, weight: i32) -> Self {
        let font = |face, height| {
            CreateFontW(
                -px(height, dpi),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as _,
                0,
                0,
                CLEARTYPE_QUALITY as _,
                0,
                face,
            )
        };
        SetBkMode(dc, TRANSPARENT as _);
        Self {
            dc,
            dpi,
            normal: font(w!("Segoe UI"), size),
            icon: font(w!("Segoe Fluent Icons"), size),
        }
    }
    // Shared vector mark in a 20 × 12 grid. Keep the bolt inside the cell.
    unsafe fn battery(&self, r: RECT, b: network::Battery, ink: u32) {
        let unit = ((r.right - r.left) as f32 / 20.).min((r.bottom - r.top) as f32 / 12.);
        if unit <= 0. {
            return;
        }
        let mut g = null_mut();
        if GdipCreateFromHDC(self.dc, &mut g) != 0 {
            return;
        }
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias8x8);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        GdipTranslateWorldTransform(
            g,
            (r.left + r.right) as f32 / 2. - 10. * unit,
            (r.top + r.bottom) as f32 / 2. - 6. * unit,
            MatrixOrderPrepend,
        );
        GdipScaleWorldTransform(g, unit, unit, MatrixOrderPrepend);
        let mut path = null_mut();
        let mut brush = null_mut();
        if GdipCreatePath(FillModeWinding, &mut path) == 0 {
            if GdipCreateSolidFill(0xff000000 | (ink.swap_bytes() >> 8), &mut brush) == 0 {
                let rounded = |x: f32, y: f32, w: f32, h: f32, d: f32| {
                    GdipResetPath(path);
                    for (left, top, angle) in [
                        (x, y, 180.),
                        (x + w - d, y, 270.),
                        (x + w - d, y + h - d, 0.),
                        (x, y + h - d, 90.),
                    ] {
                        GdipAddPathArc(path, left, top, d, d, angle, 90.);
                    }
                    GdipClosePathFigure(path);
                    GdipFillPath(g, brush.cast(), path);
                };
                rounded(18.5, 4., 1.5, 4., 1.5);
                rounded(0., 0.5, 17.4, 11., 5.6);
                GdipSetSolidFillColor(brush, 0xff23242b);
                rounded(1.25, 1.75, 14.9, 8.5, 3.3);
                let pct = b.percent.unwrap_or(0).min(100);
                if pct > 0 {
                    let width = (13.4 * pct as f32 / 100.).max(1.);
                    let fill = if !b.plugged && pct <= 15 {
                        0xffff8787
                    } else {
                        0xff000000 | (ink.swap_bytes() >> 8)
                    };
                    GdipSetSolidFillColor(brush, fill);
                    rounded(2., 2.5, width, 7., 2f32.min(width));
                }
                if b.plugged {
                    let bolt = |scale: f32, color| {
                        let pts = [
                            (10.3, 1.6),
                            (5.4, 6.6),
                            (8.3, 6.6),
                            (7.2, 10.4),
                            (12., 5.1),
                            (9.2, 5.1),
                        ]
                        .map(|(x, y)| PointF {
                            X: 8.7 + (x - 8.7) * scale,
                            Y: 6. + (y - 6.) * scale,
                        });
                        GdipSetSolidFillColor(brush, color);
                        GdipFillPolygon2(g, brush.cast(), pts.as_ptr(), pts.len() as i32);
                    };
                    if pct < 80 {
                        bolt(1.26, 0xff17181e);
                        bolt(1., 0xfffafaff)
                    } else {
                        bolt(1., 0xff17181e)
                    }
                }
                GdipDeleteBrush(brush.cast());
            }
            GdipDeletePath(path);
        }
        GdipDeleteGraphics(g);
    }
    unsafe fn fill(&self, r: RECT, color: u32, radius: i32) {
        let side = r.right - r.left;
        if side > 0 && side == r.bottom - r.top && radius * 2 >= side {
            let mut graphics = null_mut();
            if GdipCreateFromHDC(self.dc, &mut graphics) == 0 {
                GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias8x8);
                GdipSetPixelOffsetMode(graphics, PixelOffsetModeHalf);
                let argb = 0xff000000 | (color.swap_bytes() >> 8);
                let mut fill = null_mut();
                if GdipCreateSolidFill(argb, &mut fill) == 0 {
                    let result = GdipFillEllipse(
                        graphics,
                        fill.cast(),
                        r.left as f32,
                        r.top as f32,
                        side as f32,
                        side as f32,
                    );
                    GdipDeleteBrush(fill.cast());
                    GdipDeleteGraphics(graphics);
                    if result == 0 {
                        return;
                    }
                } else {
                    GdipDeleteGraphics(graphics);
                }
            }
        }
        let brush = CreateSolidBrush(color);
        if radius == 0 {
            FillRect(self.dc, &r, brush);
        } else {
            let old = SelectObject(self.dc, brush);
            let pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
            RoundRect(
                self.dc,
                r.left,
                r.top,
                r.right,
                r.bottom,
                radius * 2,
                radius * 2,
            );
            SelectObject(self.dc, pen);
            SelectObject(self.dc, old);
        }
        DeleteObject(brush);
    }
    unsafe fn text(&self, mut r: RECT, s: &str, color: u32, icon: bool, flags: u32) -> i32 {
        if s.is_empty() {
            return 0;
        }
        let old = SelectObject(self.dc, if icon { self.icon } else { self.normal });
        let chars: Vec<_> = s.encode_utf16().collect();
        SetTextColor(self.dc, color);
        DrawTextW(
            self.dc,
            chars.as_ptr(),
            chars.len() as i32,
            &mut r,
            flags | DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER,
        );
        SelectObject(self.dc, old);
        r.right - r.left
    }
    unsafe fn bar(
        &self,
        bounds: RECT,
        c: &Config,
        s: Sample,
        hover: Option<Item>,
    ) -> Vec<(Item, RECT)> {
        let scale = |v| px(v, self.dpi);
        let gap = scale(c.gap);
        let mut left = gap / 3;
        let mut right = bounds.right - left;
        let mut hits = Vec::new();
        let t = time();
        for (i, end) in c
            .left
            .iter()
            .map(|&i| (i, false))
            .chain(c.right.iter().rev().map(|&i| (i, true)))
        {
            let icon = matches!(i, Menu | Network | Sound | Bell);
            let power = quick::MODEL.with_borrow(|m| m.battery);
            if i == Battery && power.is_none() {
                continue;
            }
            let text = label(i, s, t, c);
            let metric = match i {
                Cpu => Some((0, "CPU", s.cpu)),
                Gpu => Some((1, "GPU", s.gpu)),
                Ram => Some((2, "RAM", s.ram)),
                _ => None,
            };
            let bar = metric.is_some_and(|(k, _, _)| c.load_bars[k]);
            let degrees =
                metric.and_then(|(k, _, _)| c.temperatures[k].then(|| temperature::values()[k]));
            let measure = |s: &str| self.text(RECT::default(), s, 0, false, DT_CALCRECT);
            let extra = if degrees.is_some() {
                scale(5) + measure("100°C")
            } else {
                0
            };
            let unread = if i == Bell {
                notifications::CENTER.with_borrow(|c| c.count())
            } else {
                0
            };
            // Keep the same click target when opening the inbox clears its badge.
            let width = if let Some((_, name, _)) = metric.filter(|_| bar) {
                measure(name) + scale(49)
            } else if i == Battery {
                self.text(RECT::default(), "100%", 0, false, DT_CALCRECT) + scale(c.font_size + 9)
            } else if icon {
                scale(c.font_size + 2)
            } else {
                let reserve = match i {
                    Cpu => "CPU 100%",
                    Gpu => "GPU 100%",
                    Ram => "RAM 100%",
                    _ => &text,
                };
                self.text(RECT::default(), reserve, 0, false, DT_CALCRECT)
            } + gap
                + extra
                + if i == Bell { scale(20) } else { 0 };
            if right - left < width {
                continue;
            }
            let x = if end {
                right -= width;
                right
            } else {
                left += width;
                left - width
            };
            let r = rect(x, 0, x + width, bounds.bottom);
            hits.push((i, r));
            // An empty height requests layout only for the settings preview.
            if bounds.bottom == 0 {
                continue;
            }
            let mut glyph = r;
            if i == Bell {
                glyph.right -= scale(20);
            }
            if hover == Some(i) {
                let mut hot = if unread == 0 { glyph } else { r };
                InflateRect(&mut hot, -scale(1), -scale(3));
                self.fill(hot, 0x35312e, scale(6))
            }
            let color = if hover == Some(i) {
                c.accent
            } else if icon || i == Clock {
                0xf6f3f2
            } else {
                c.foreground
            };
            if let Some((_, name, value)) = metric {
                let mut main = r;
                main.right -= extra;
                if bar {
                    let left = x + gap / 2;
                    let edge = left + measure(name);
                    self.text(rect(left, 0, edge, r.bottom), name, color, false, DT_LEFT);
                    let a = edge + scale(7);
                    let w = scale(42);
                    let height = scale(6);
                    let y = (r.bottom - height) / 2;
                    self.fill(rect(a, y, a + w, y + height), 0x49423d, height / 2);
                    if let Some(v) = value.filter(|v| *v > 0) {
                        let fill = ((w * v.min(100) as i32 + 50) / 100).max(1);
                        self.fill(
                            rect(a, y, a + fill, y + height),
                            load_color(v),
                            height.min(fill) / 2,
                        );
                    }
                } else {
                    self.text(main, &text, color, false, DT_CENTER);
                }
                if let Some(temp) = degrees {
                    let t = temp.map_or_else(|| "—°C".into(), |v| format!("{v}°C"));
                    self.text(
                        rect(main.right - gap / 2, 0, r.right - gap / 2, r.bottom),
                        &t,
                        color,
                        false,
                        DT_RIGHT,
                    );
                }
            } else if i == Battery {
                let b = power.unwrap_or_default();
                let split = x + gap / 2 + scale(c.font_size + 4);
                self.battery(
                    rect(x + gap / 2 - scale(1), 0, split + scale(1), bounds.bottom),
                    b,
                    if hover == Some(i) { c.accent } else { 0xf6f3f2 },
                );
                self.text(
                    rect(split, 0, r.right, bounds.bottom),
                    &text,
                    color,
                    false,
                    DT_CENTER,
                );
            } else if i == Menu {
                // Four open circles, in the same footprint as a Fluent glyph.
                let d = scale(c.font_size * 3 / 7);
                for row in 0..2 {
                    for col in 0..2 {
                        let a = x + width / 2 + (col - 1) * (d + scale(2)) + scale(1);
                        let y = bounds.bottom / 2 + (row - 1) * (d + scale(2)) + scale(1);
                        let mut dot = rect(a, y, a + d, y + d);
                        self.fill(dot, color, d);
                        let stroke = scale(1).max(d / 5);
                        InflateRect(&mut dot, -stroke, -stroke);
                        self.fill(
                            dot,
                            if hover == Some(i) {
                                0x35312e
                            } else {
                                c.background
                            },
                            d,
                        );
                    }
                }
            } else if i == Bell {
                let edge = r.right - gap / 4;
                let y = bounds.bottom / 2;
                self.text(glyph, &text, color, true, DT_CENTER);
                if unread == 0 {
                    continue;
                }
                let badge = rect(
                    edge - scale(21),
                    y - scale(9),
                    edge + scale(1),
                    y + scale(9),
                );
                self.fill(badge, 0x4435d9, scale(9));
                let small = Canvas::new(self.dc, self.dpi, 11);
                let count = if unread > 99 {
                    "99+".into()
                } else {
                    unread.to_string()
                };
                small.text(badge, &count, 0xffffff, false, DT_CENTER);
            } else {
                self.text(r, &text, color, icon, DT_CENTER);
            }
        }
        if c.music && bounds.bottom > 0 && right - left >= scale(92) {
            music::CURRENT.with_borrow(|track| {
                let Some(t) = track else { return };
                let title = if c.music_artist {
                    t.label()
                } else {
                    t.title.clone()
                };
                // Round each edge once: at fractional DPI, 2 * scale(4) can exceed scale(8).
                let start = left + scale(4);
                let end = right - scale(4);
                if end <= start {
                    return;
                }
                let w = (self.text(RECT::default(), &title, 0, false, DT_CALCRECT) + scale(42))
                    .min(scale(356))
                    .min(end - start);
                let x = ((bounds.right - w) / 2).clamp(start, end - w);
                let r = rect(x, 0, x + w, bounds.bottom);
                hits.push((Music, r));
                let hot = hover == Some(Music);
                if hot {
                    self.fill(
                        rect(x, scale(3), x + w, bounds.bottom - scale(3)),
                        0x35312e,
                        scale(6),
                    )
                }
                self.text(
                    rect(x + scale(5), 0, x + scale(29), bounds.bottom),
                    if t.playing { "\u{e8d6}" } else { "\u{e769}" },
                    c.accent,
                    true,
                    DT_CENTER,
                );
                self.text(
                    rect(x + scale(32), 0, x + w - scale(8), bounds.bottom),
                    &title,
                    if hot { c.accent } else { 0xf6f3f2 },
                    false,
                    DT_LEFT | DT_END_ELLIPSIS,
                );
            });
        }
        hits
    }
    unsafe fn popup(&self, i: Item, c: &Config, s: Sample) {
        let p = |v| px(v, self.dpi);
        let area = |x, y, w, h| rect(p(x), p(y), p(x + w), p(y + h));
        let (title, value, detail) = match i {
            Cpu => (
                crate::i18n::processor(),
                s.cpu,
                crate::i18n::logical_processors(processors()),
            ),
            Gpu => (
                crate::i18n::graphics(),
                s.gpu,
                crate::i18n::busiest_engine().into(),
            ),
            _ => (
                crate::i18n::memory(),
                s.ram,
                crate::i18n::memory_usage(s.used_mb as f64 / 1024., s.total_mb as f64 / 1024.),
            ),
        };
        self.text(area(18, 12, 175, 26), title, 0xf6f3f2, false, DT_LEFT);
        self.text(
            area(190, 12, 72, 26),
            &percent(value),
            c.accent,
            false,
            DT_RIGHT,
        );
        self.fill(area(18, 50, 244, 6), 0x433e39, p(3));
        if let Some(v) = value {
            if v > 0 {
                self.fill(area(18, 50, 244 * v as i32 / 100, 6), load_color(v), p(3))
            }
        }
        self.text(
            area(18, 66, 244, 30),
            if value.is_some() {
                &detail
            } else {
                crate::i18n::no_counter_data()
            },
            c.foreground,
            false,
            DT_LEFT,
        );
    }
}
fn processors() -> u32 {
    unsafe { windows_sys::Win32::System::Threading::GetActiveProcessorCount(0xffff) }
}
pub fn days(y: u16, m: u16) -> i32 {
    match m {
        2 if y.is_multiple_of(400) || (y.is_multiple_of(4) && !y.is_multiple_of(100)) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.normal);
            DeleteObject(self.icon);
        }
    }
}
struct SlideImage {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
}
impl Drop for SlideImage {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
thread_local! {static SLIDE:RefCell<Option<SlideImage>>=const{RefCell::new(None)};}
pub fn release_slide() {
    SLIDE.take();
}
fn exit_distance(width: i32, progress: f32) -> i32 {
    let t = progress.clamp(0., 1.);
    (width as f32 * t * t * (2. - t)).round() as i32
}
unsafe fn draw_exit(target: HDC, dc: HDC, r: RECT, exit: &notifications::Exit, background: u32) {
    let dx = exit_distance(r.right, exit.progress);
    let brush = CreateSolidBrush(background);
    let mut last = 0;
    for &(top, bottom) in &exit.bands {
        if top > last {
            BitBlt(target, 0, last, r.right, top - last, dc, 0, last, SRCCOPY);
        }
        if dx < r.right {
            BitBlt(
                target,
                0,
                top,
                r.right - dx,
                bottom - top,
                dc,
                dx,
                top,
                SRCCOPY,
            );
        }
        FillRect(target, &rect(r.right - dx, top, r.right, bottom), brush);
        last = bottom;
    }
    if last < r.bottom {
        BitBlt(
            target,
            0,
            last,
            r.right,
            r.bottom - last,
            dc,
            0,
            last,
            SRCCOPY,
        );
    }
    DeleteObject(brush);
}
// A pinned header moves only with the outer popup. Content scrolls beneath it.
unsafe fn blit_slide(target: HDC, dc: HDC, r: RECT, offset: i32, fold: Option<(i32, i32)>) {
    let (header, hidden) = fold.unwrap_or_default();
    let pinned = (header - offset).max(0);
    if pinned > 0 {
        BitBlt(target, 0, 0, r.right, pinned, dc, 0, offset, SRCCOPY);
    }
    let source = offset + pinned + hidden;
    if source < r.bottom {
        BitBlt(
            target,
            0,
            pinned,
            r.right,
            r.bottom - source,
            dc,
            0,
            source,
            SRCCOPY,
        );
    }
}
pub unsafe fn paint(hwnd: HWND, popup: Option<Item>, hover: Option<Item>) -> Vec<(Item, RECT)> {
    let mut ps = PAINTSTRUCT::default();
    let target = BeginPaint(hwnd, &mut ps);
    let mut r = RECT::default();
    GetClientRect(hwnd, &mut r);
    let offset = if popup.is_some_and(motion::slides) {
        slide_position()
    } else {
        0
    };
    let exiting = popup == Some(Bell) && notifications::exiting();
    let fold = (popup == Some(Clock)).then(|| {
        (
            calendar::MODEL.with_borrow(|c| c.header()),
            calendar::body_offset(),
        )
    });
    let moving = offset > 0 || (fold.is_some() && calendar::folding());
    if moving || exiting {
        hover::forget(hwnd);
    } else if hover::paint_tick(hwnd, target, r) {
        EndPaint(hwnd, &ps);
        return vec![];
    }
    if exiting {
        if let Some(dc) = SLIDE.with_borrow(|s| s.as_ref().map(|s| s.dc)) {
            notifications::CENTER.with_borrow(|c| {
                if let Some(exit) = &c.exit {
                    draw_exit(target, dc, r, exit, config().background)
                }
            });
            EndPaint(hwnd, &ps);
            return vec![];
        }
    } else if moving {
        let cached = SLIDE.with_borrow(|s| s.as_ref().map(|s| s.dc));
        if let Some(dc) = cached {
            blit_slide(target, dc, r, offset, fold);
            EndPaint(hwnd, &ps);
            return vec![];
        }
    } else if popup.is_some_and(motion::slides) {
        // Rebuild once at rest to include any notifications received in flight.
        release_slide();
    }
    let dc = CreateCompatibleDC(target);
    let bitmap = CreateCompatibleBitmap(target, r.right, r.bottom);
    let old = SelectObject(dc, bitmap);
    let c = config();
    let canvas = Canvas::new(
        dc,
        GetDpiForWindow(hwnd),
        if popup.is_some() { 14 } else { c.font_size },
    );
    let s = sample();
    canvas.fill(r, c.background, 0);
    let hits = if let Some(i) = popup {
        if settings::owns(hwnd) {
            settings::panel(dc, r);
        } else if i == Bell {
            canvas.inbox(r, &c)
        } else if i == Clock {
            calendar_view::draw(&canvas, r, &c)
        } else if quick::is_panel(i) {
            quick_view::draw(&canvas, r, &c, i)
        } else {
            canvas.popup(i, &c, s);
        }
        vec![]
    } else {
        canvas.bar(r, &c, s, hover)
    };
    drop(canvas);
    let frame = SlideImage {
        dc,
        bitmap,
        previous: old,
    };
    if moving || exiting {
        blit_slide(target, dc, r, offset, fold);
        SLIDE.replace(Some(frame));
    } else {
        hover::present(hwnd, target, r, frame);
    }
    EndPaint(hwnd, &ps);
    hits
}
#[test]
fn months() {
    assert_eq!(days(2000, 2), 29);
    assert_eq!(days(2100, 2), 28);
    assert_eq!(days(2026, 12), 31);
}

impl Canvas {
    unsafe fn paragraph(&self, mut area: RECT, body: &str, color: u32, measure: bool) -> i32 {
        let font = SelectObject(self.dc, self.normal);
        SetTextColor(self.dc, color);
        let chars: Vec<_> = body.encode_utf16().collect();
        let flags =
            DT_NOPREFIX | DT_WORDBREAK | DT_EDITCONTROL | if measure { DT_CALCRECT } else { 0 };
        DrawTextW(
            self.dc,
            chars.as_ptr(),
            chars.len() as i32,
            &mut area,
            flags,
        );
        SelectObject(self.dc, font);
        area.bottom - area.top
    }
    unsafe fn app_logo(&self, data: &[u8], x: i32, y: i32, size: i32, bg: u32) {
        self.square_image(data, x, y, size, bg, notifications::SIDE);
    }
    unsafe fn square_image(&self, data: &[u8], x: i32, y: i32, size: i32, bg: u32, side: i32) {
        // Blend premultiplied BGRA onto the panel before GDI downsamples it.
        let mut pixels = data.to_vec();
        let [red, green, blue, _] = bg.to_le_bytes();
        for pixel in pixels.as_chunks_mut::<4>().0 {
            let inverse = 255 - u16::from(pixel[3]);
            for (dst, channel) in pixel.iter_mut().zip([blue, green, red]) {
                *dst = dst.saturating_add(((u16::from(channel) * inverse + 127) / 255) as u8);
            }
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: side,
                biHeight: -side,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let old = SetStretchBltMode(self.dc, HALFTONE);
        SetBrushOrgEx(self.dc, 0, 0, null_mut());
        StretchDIBits(
            self.dc,
            x,
            y,
            size,
            size,
            0,
            0,
            side,
            side,
            pixels.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
        SetStretchBltMode(self.dc, old);
    }
    unsafe fn inbox(&self, r: RECT, c: &Config) {
        use notifications::{Action, State, CENTER};
        let p = |v| px(v, self.dpi);
        let w = r.right;
        let title = Canvas::new(self.dc, self.dpi, 18);
        let small = Canvas::new(self.dc, self.dpi, 12);
        let white = 0xfaf8f6;
        let muted = 0xbeb3ac;
        let card = 0x26221f;
        let chip = 0x38322f;
        CENTER.with_borrow_mut(|center| {
            let hovered = center.hover.as_ref();
            let targets = &mut center.targets;
            targets.clear();
            let mut button = |bounds: RECT, label: &str, action: Action, icon: bool| {
                self.fill(
                    bounds,
                    if hovered == Some(&action) {
                        0x504843
                    } else {
                        chip
                    },
                    p(7),
                );
                self.text(bounds, label, white, icon, DT_CENTER);
                targets.push((bounds, action));
            };
            title.text(
                rect(p(18), 0, w - p(152), p(58)),
                crate::i18n::notifications(),
                white,
                false,
                DT_LEFT,
            );
            button(
                rect(w - p(48), p(13), w - p(16), p(45)),
                "\u{e72c}",
                Action::Refresh,
                true,
            );
            let state = &center.view.state;
            let list = match state {
                State::Ready(list) if !list.is_empty() => list,
                _ => {
                    let (text, action) = match state {
                        State::Permission => (
                            crate::i18n::allow_windbar_to_read_notifications(),
                            Some((crate::i18n::allow(), Action::Permission)),
                        ),
                        State::Denied => (
                            crate::i18n::windows_blocked_notification_access(),
                            Some((crate::i18n::privacy_settings(), Action::Settings)),
                        ),
                        State::Unavailable => (
                            crate::i18n::could_not_load_notifications(),
                            Some((crate::i18n::retry(), Action::Refresh)),
                        ),
                        State::Loading => (crate::i18n::loading(), None),
                        State::Ready(_) if center.view.error => {
                            (crate::i18n::some_notifications_are_unavailable(), None)
                        }
                        _ => (crate::i18n::no_notifications_yet(), None),
                    };
                    let y = r.bottom / 2;
                    title.text(
                        rect(0, y - p(54), w, y - p(20)),
                        "\u{ea8f}",
                        c.accent,
                        true,
                        DT_CENTER,
                    );
                    self.text(
                        rect(0, y - p(14), w, y + p(14)),
                        text,
                        c.foreground,
                        false,
                        DT_CENTER,
                    );
                    if let Some((label, a)) = action {
                        button(
                            rect(w / 2 - p(84), y + p(24), w / 2 + p(84), y + p(56)),
                            label,
                            a,
                            false,
                        );
                    }
                    return;
                }
            };
            if let Some(keys) = &center.confirm {
                let y = r.bottom / 2;
                self.text(
                    rect(0, y - p(50), w, y - p(16)),
                    &crate::i18n::confirm_clear(keys.len()),
                    white,
                    false,
                    DT_CENTER,
                );
                button(
                    rect(w / 2 - p(116), y, w / 2 - p(4), y + p(34)),
                    crate::i18n::cancel(),
                    Action::Cancel,
                    false,
                );
                button(
                    rect(w / 2 + p(4), y, w / 2 + p(116), y + p(34)),
                    crate::i18n::clear(),
                    Action::Confirm,
                    false,
                );
                return;
            }
            button(
                rect(w - p(160), p(13), w - p(56), p(45)),
                crate::i18n::clear_all(),
                Action::Clear,
                false,
            );
            let top = p(58);
            let bottom = r.bottom - p(32);
            let mut rows = Vec::new();
            let mut total = 0;
            let mut prev = None;
            let mut retained = std::collections::HashSet::new();
            if let Some(exit) = &mut center.exit {
                exit.bands.clear();
                for n in list {
                    if !exit.keys.contains(&n.key) {
                        retained.insert(&n.app);
                    }
                }
            }
            for n in list {
                let group = prev != Some(&n.app);
                prev = Some(&n.app);
                if group {
                    total += p(34)
                }
                let avatar = n.phone && !n.title.is_empty();
                let inset = if avatar { p(80) } else { p(26) };
                let body = if n.body.is_empty() {
                    0
                } else {
                    self.paragraph(rect(inset, 0, w - p(32), 0), &n.body, c.foreground, true) + p(5)
                };
                let height = (p(66) + body).max(if avatar { p(88) } else { 0 });
                rows.push((n, group, total, height, inset, avatar));
                total += height + p(8);
            }
            center.limit = (total - (bottom - top)).max(0);
            center.offset = center.offset.clamp(0, center.limit);
            let saved = SaveDC(self.dc);
            IntersectClipRect(self.dc, 0, top, w, bottom);
            for (n, group, y, height, inset, avatar) in rows {
                let y = top + y - center.offset;
                if y + height <= top || y - p(34) >= bottom {
                    continue;
                }
                if let Some(exit) = &mut center.exit {
                    if exit.keys.contains(&n.key) {
                        let header = if group && !retained.contains(&n.app) {
                            p(34)
                        } else {
                            0
                        };
                        let band = ((y - header).max(top), (y + height).min(bottom));
                        if band.0 < band.1 {
                            exit.bands.push(band);
                        }
                    }
                }
                if group {
                    if let Some(logo) = &n.logo {
                        self.app_logo(logo, p(21), y - p(28), p(19), c.background);
                    } else {
                        self.text(
                            rect(p(21), y - p(34), p(40), y - p(3)),
                            "\u{e71d}",
                            c.accent,
                            true,
                            DT_CENTER,
                        );
                    }
                    self.text(
                        rect(p(48), y - p(34), w - p(16), y - p(3)),
                        if n.app.is_empty() { "Windows" } else { &n.app },
                        c.accent,
                        false,
                        DT_END_ELLIPSIS,
                    );
                }
                self.fill(rect(p(12), y, w - p(14), y + height), card, p(10));
                small.text(
                    rect(p(26), y + p(4), w - p(64), y + p(32)),
                    &n.stamp,
                    muted,
                    false,
                    DT_LEFT,
                );
                let x = rect(w - p(52), y + p(2), w - p(18), y + p(34));
                if hovered == Some(&Action::Remove(n.key)) {
                    let mut hot = x;
                    InflateRect(&mut hot, -p(4), -p(3));
                    self.fill(hot, 0x423753, p(7));
                }
                small.text(x, "\u{e711}", muted, true, DT_CENTER);
                if x.top >= top && x.bottom <= bottom {
                    targets.push((x, Action::Remove(n.key)))
                }
                if avatar {
                    let circle = rect(p(25), y + p(33), p(67), y + p(75));
                    self.fill(circle, 0x514136, p(21));
                    self.text(circle, &initials(&n.title), white, false, DT_CENTER);
                }
                self.text(
                    rect(inset, y + p(30), w - p(32), y + p(54)),
                    &n.title,
                    white,
                    false,
                    DT_END_ELLIPSIS,
                );
                if !n.body.is_empty() {
                    self.paragraph(
                        rect(inset, y + p(57), w - p(32), y + height),
                        &n.body,
                        c.foreground,
                        false,
                    );
                }
            }
            RestoreDC(self.dc, saved);
            if center.limit > 0 {
                let span = bottom - top;
                let thumb = (span * span / total).max(p(24));
                let y = top + (span - thumb) * center.offset / center.limit;
                self.fill(rect(w - p(7), y, w - p(4), y + thumb), 0x726760, p(2));
            }
            let footer = if center.view.error {
                crate::i18n::some_actions_are_unavailable().into()
            } else {
                crate::i18n::notification_count(list.len())
            };
            small.text(
                rect(p(18), bottom, w - p(18), r.bottom),
                &footer,
                muted,
                false,
                DT_LEFT,
            );
        });
    }
}

fn initials(title: &str) -> String {
    let mut parts = title.split_whitespace();
    let first = parts.next().unwrap_or("");
    if first.chars().count() <= 3 {
        return first.to_owned();
    }
    first
        .chars()
        .take(1)
        .chain(parts.next().and_then(|s| s.chars().next()))
        .collect::<String>()
        .to_uppercase()
}
#[test]
fn sender_labels() {
    assert_eq!(initials("hh работа"), "hh");
    assert_eq!(initials("Анна Соколова"), "АС");
    assert_eq!(initials("900"), "900");
}
#[cfg(test)]
pub unsafe fn measure_inbox() {
    let screen = GetDC(null_mut());
    let make_buffer = || {
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, 564, 771);
        let previous = SelectObject(dc, bitmap);
        SlideImage {
            dc,
            bitmap,
            previous,
        }
    };
    let src = make_buffer();
    let dst = make_buffer();
    ReleaseDC(null_mut(), screen);
    let c = config();
    let r = rect(0, 0, 564, 771);
    let mut draw = vec![];
    let mut copy = vec![];
    for _ in 0..31 {
        let start = Instant::now();
        let canvas = Canvas::new(src.dc, 144, 14);
        canvas.fill(r, c.background, 0);
        canvas.inbox(r, &c);
        drop(canvas);
        GdiFlush();
        draw.push(start.elapsed().as_micros());
        let start = Instant::now();
        assert_ne!(BitBlt(dst.dc, 0, 0, 564, 771, src.dc, 0, 0, SRCCOPY), 0);
        GdiFlush();
        copy.push(start.elapsed().as_micros());
    }
    let cold = draw[0];
    draw.sort_unstable();
    copy.sort_unstable();
    println!(
        "GDI microseconds: first {cold}, median draw {}, median copy {}",
        draw[15], copy[15]
    );
}
#[test]
fn empty_bell_hover_matches_sound() {
    unsafe {
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, 1400, 48);
        ReleaseDC(null_mut(), screen);
        let old = SelectObject(dc, bitmap);
        let c = config::parse(config::DEFAULT).unwrap();
        let canvas = Canvas::new(dc, 144, c.font_size);
        let bounds = rect(0, 0, 1400, 48);
        let width = |item| {
            canvas.fill(bounds, c.background, 0);
            canvas.bar(bounds, &c, Sample::default(), Some(item));
            (0..1400)
                .filter(|&x| GetPixel(dc, x, 9) == 0x35312e)
                .count()
        };
        let bell = width(Bell);
        let sound = width(Sound);
        drop(canvas);
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
        assert!(sound > 0);
        assert_eq!(bell, sound);
    }
}

#[test]
fn cards_move_left_without_moving_toolbar() {
    use notifications::{Exit, Notice, State, CENTER};
    unsafe {
        let screen = GetDC(null_mut());
        let make_buffer = || {
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, 376, 514);
            let previous = SelectObject(dc, bitmap);
            SlideImage {
                dc,
                bitmap,
                previous,
            }
        };
        let src = make_buffer();
        let dst = make_buffer();
        ReleaseDC(null_mut(), screen);
        let c = config();
        let r = rect(0, 0, 376, 514);
        let canvas = Canvas::new(src.dc, 96, 14);
        for all in [false, true] {
            CENTER.with_borrow_mut(|center| {
                center.view.state = State::Ready(
                    (1..=3)
                        .map(|id| Notice {
                            app: "Example".into(),
                            key: (id, 1),
                            title: "Test".into(),
                            ..Default::default()
                        })
                        .collect(),
                );
                let keys = if all {
                    vec![(1, 1), (2, 1), (3, 1)]
                } else {
                    vec![(1, 1)]
                };
                center.exit = Some(Exit {
                    keys: keys.into_iter().collect(),
                    bands: vec![],
                    progress: 0.5,
                });
            });
            canvas.fill(r, c.background, 0);
            canvas.inbox(r, &c);
            CENTER.with_borrow(|center| {
                let exit = center.exit.as_ref().unwrap();
                assert_eq!(exit.bands.len(), if all { 3 } else { 1 });
                assert_eq!(exit.bands[0].0, if all { 58 } else { 92 });
                draw_exit(dst.dc, src.dc, r, exit, c.background);
            });
            assert_eq!(GetPixel(dst.dc, 270, 24), GetPixel(src.dc, 270, 24));
            assert_ne!(GetPixel(src.dc, 305, 120), c.background);
            assert_eq!(GetPixel(dst.dc, 305, 120), c.background);
            assert_eq!(
                GetPixel(dst.dc, 35, 120),
                GetPixel(src.dc, 35 + exit_distance(376, 0.5), 120)
            );
            assert_eq!(GetPixel(dst.dc, 305, 194) == c.background, all);
        }
        CENTER.replace(Default::default());
    }
}
#[test]
fn clock_formats() {
    use config::{Date, Time};
    let mut c = config::parse(config::DEFAULT).unwrap();
    let mut t = SYSTEMTIME {
        wDay: 3,
        wMonth: 5,
        wYear: 2026,
        wDayOfWeek: 0,
        wMinute: 4,
        wSecond: 8,
        ..Default::default()
    };
    c.language = crate::i18n::Language::En;
    assert_eq!(clock_text(&c, t), "3 May 00:04");
    c.weekday = true;
    assert_eq!(clock_text(&c, t), "Sun 3 May 00:04");
    c.weekday = false;
    c.language = crate::i18n::Language::Ru;
    assert_eq!(clock_text(&c, t), "3 мая 00:04");
    c.time = Time::H12;
    c.seconds = true;
    c.weekday = true;
    c.date = Date::Full;
    assert_eq!(clock_text(&c, t), "вс 03.05.2026 12:04:08 AM");
    t.wHour = 12;
    c.date = Date::Hidden;
    assert_eq!(clock_text(&c, t), "вс 12:04:08 PM");
    c.time = Time::Hidden;
    c.date = Date::Iso;
    assert_eq!(clock_text(&c, t), "вс 2026-05-03");
    assert_ne!(load_color(59), load_color(60));
    assert_ne!(load_color(84), load_color(85));
}
