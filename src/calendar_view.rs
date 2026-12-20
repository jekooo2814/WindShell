use super::*;
use calendar::{Action::*, Date, MODEL};

const NAMES: [&str; 12] = [
    "Январь",
    "Февраль",
    "Март",
    "Апрель",
    "Май",
    "Июнь",
    "Июль",
    "Август",
    "Сентябрь",
    "Октябрь",
    "Ноябрь",
    "Декабрь",
];
const GENITIVE: [&str; 12] = [
    "января",
    "февраля",
    "марта",
    "апреля",
    "мая",
    "июня",
    "июля",
    "августа",
    "сентября",
    "октября",
    "ноября",
    "декабря",
];
const WEEK: [&str; 7] = [
    "понедельник",
    "вторник",
    "среда",
    "четверг",
    "пятница",
    "суббота",
    "воскресенье",
];
const WHITE: u32 = 0xfafafa;
const MUTED: u32 = 0x9b9799;
const BASE: u32 = 0x292929;
const BAND: u32 = 0x222222;
const EDGE: u32 = 0x1b1b1b;
const CHIP: u32 = 0x393939;

pub(super) unsafe fn draw(cv: &Canvas, r: RECT, c: &Config) {
    MODEL.with_borrow_mut(|state| {
        state.hits.clear();
        let today = Date::today();
        let selected = state.date();
        let x = |v: i32| (v * r.right + 168) / 336;
        let y = |v: i32| (v * state.full + 229) / 458;
        let p = |v| px(v, cv.dpi);
        let head = state.header();
        let small = Canvas::weighted(cv.dc, cv.dpi, 12, 600);
        let icons = Canvas::new(cv.dc, cv.dpi, 11);
        let hover = state.hover;
        let showing_body = state.showing_body();
        let mut button = |a, area: RECT, label: &str, glyph: bool, raised: bool| {
            state.hits.push((area, a));
            let hot = hover == Some(a);
            if raised || hot {
                cv.fill(area, if hot { 0x505050 } else { CHIP }, p(5));
            }
            if glyph {
                icons.text(area, label, WHITE, true, DT_CENTER);
            } else {
                cv.text(area, label, WHITE, false, DT_CENTER);
            }
        };
        cv.fill(r, BASE, 0);
        cv.fill(rect(0, 0, r.right, head), BAND, 0);
        let ru = c.language.is_ru();
        let months = if ru {
            NAMES
        } else {
            [
                "January",
                "February",
                "March",
                "April",
                "May",
                "June",
                "July",
                "August",
                "September",
                "October",
                "November",
                "December",
            ]
        };
        let weekdays = if ru {
            WEEK
        } else {
            [
                "Monday",
                "Tuesday",
                "Wednesday",
                "Thursday",
                "Friday",
                "Saturday",
                "Sunday",
            ]
        };
        let line = format!(
            "{}, {} {}",
            weekdays[today.weekday() as usize],
            today.day,
            (if ru { GENITIVE } else { months })[today.month as usize - 1]
        );
        let date_area = rect(x(17), 0, x(285), head);
        cv.text(
            date_area,
            &line,
            if hover == Some(Today) {
                c.accent
            } else {
                WHITE
            },
            false,
            DT_END_ELLIPSIS,
        );
        let mid = head / 2;
        button(
            Fold,
            rect(x(296), mid - p(12), x(320), mid + p(12)),
            if state.folded { "\u{e70d}" } else { "\u{e70e}" },
            true,
            true,
        );
        if showing_body {
            cv.fill(rect(0, head - 1, r.right, head), EDGE, 0);
            let month = format!("{} {}", months[selected.month as usize - 1], selected.year);
            let heading = Canvas::weighted(cv.dc, cv.dpi, 14, 600);
            heading.text(
                rect(x(17), head, x(243), y(109)),
                &month,
                WHITE,
                false,
                DT_LEFT,
            );
            button(
                Month(-1),
                rect(x(255), y(65), x(285), y(96)),
                "",
                false,
                false,
            );
            button(
                Month(1),
                rect(x(295), y(65), x(325), y(96)),
                "",
                false,
                false,
            );
            for (cx, dir) in [(270, -1), (310, 1)] {
                let center = x(cx);
                let mid = y(81);
                let brush = CreateSolidBrush(if hover == Some(Month(dir)) {
                    WHITE
                } else {
                    MUTED
                });
                let old = SelectObject(cv.dc, brush);
                let pen = SelectObject(cv.dc, GetStockObject(NULL_PEN));
                let points = [
                    POINT {
                        x: center - p(5),
                        y: mid - dir * p(3),
                    },
                    POINT {
                        x: center + p(5),
                        y: mid - dir * p(3),
                    },
                    POINT {
                        x: center,
                        y: mid + dir * p(4),
                    },
                ];
                Polygon(cv.dc, points.as_ptr(), 3);
                SelectObject(cv.dc, pen);
                SelectObject(cv.dc, old);
                DeleteObject(brush);
            }
            let days = if ru {
                ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"]
            } else {
                ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"]
            };
            for (j, label) in days.iter().enumerate() {
                let cx = x(26 + 47 * j as i32);
                small.text(
                    rect(cx - x(22), y(111), cx + x(22), y(148)),
                    label,
                    WHITE,
                    false,
                    DT_CENTER,
                );
            }
            let footer = y(408);
            cv.fill(rect(0, footer, r.right, footer + 1), EDGE, 0);
            let cy = (footer + r.bottom) / 2;
            let btn = |a, b| rect(x(a), cy - p(12), x(b), cy + p(12));
            if let Some(deadline) = state.deadline {
                let seconds = deadline
                    .saturating_duration_since(Instant::now())
                    .as_secs_f64()
                    .ceil() as u64;
                let label = if state.session.is_some() {
                    crate::i18n::focus()
                } else {
                    crate::i18n::timer()
                };
                cv.text(
                    btn(14, 202),
                    &format!("{label}   {:02}:{:02}", seconds / 60, seconds % 60),
                    c.accent,
                    false,
                    DT_LEFT,
                );
                button(Focus, btn(211, 319), crate::i18n::stop(), false, true);
            } else {
                button(Adjust(-5), btn(17, 41), "\u{e738}", true, true);
                cv.text(
                    btn(42, 121),
                    &crate::i18n::minutes(state.minutes),
                    WHITE,
                    false,
                    DT_CENTER,
                );
                button(Adjust(5), btn(122, 146), "\u{e710}", true, true);
                button(Focus, btn(211, 319), "", false, true);
                icons.text(btn(214, 234), "\u{e768}", WHITE, true, DT_CENTER);
                small.text(
                    btn(232, 315),
                    crate::i18n::focus_session(),
                    WHITE,
                    false,
                    DT_CENTER,
                );
            }
            let rad = (x(21)).min(y(21));
            for j in 0..42 {
                let day = selected.cell(j);
                let cx = x(26 + 47 * (j % 7));
                let cy = y(173 + 42 * (j / 7));
                let area = rect(cx - rad, cy - rad, cx + rad, cy + rad);
                state.hits.push((area, Pick(day)));
                let color = if day == today {
                    cv.fill(
                        area,
                        if hover == Some(Pick(day)) {
                            0xffcabf
                        } else {
                            c.accent
                        },
                        rad,
                    );
                    c.background
                } else {
                    if state.selected == Some(day) {
                        cv.fill(area, c.accent, rad);
                        let mut inside = area;
                        InflateRect(&mut inside, -p(1), -p(1));
                        cv.fill(
                            inside,
                            if hover == Some(Pick(day)) {
                                0x414141
                            } else {
                                BASE
                            },
                            rad,
                        );
                    } else if hover == Some(Pick(day)) {
                        cv.fill(area, 0x414141, rad);
                    }
                    if day.month == selected.month {
                        WHITE
                    } else {
                        MUTED
                    }
                };
                cv.text(area, &day.day.to_string(), color, false, DT_CENTER);
            }
        }
        state.hits.push((date_area, Today));
    });
}
