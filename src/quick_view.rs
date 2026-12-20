use super::*;
use quick::{
    Action::{self, *},
    Model, MODEL,
};
const WHITE: u32 = 0xfaf8f6;
const SOFT: u32 = 0xc8bcb7;
const DIM: u32 = 0x9c9292;
const CARD: u32 = 0x25221f;
const HOT: u32 = 0x393431;
const DARK: u32 = 0x221b18;
struct Panel<'a> {
    cv: &'a Canvas,
    small: Canvas,
    title: Canvas,
    icons: Canvas,
    c: &'a Config,
}
impl Panel<'_> {
    fn r(&self, x: i32, y: i32, w: i32, h: i32) -> RECT {
        let p = |v| px(v, self.cv.dpi);
        rect(p(x), p(y), p(x + w), p(y + h))
    }
    unsafe fn text(&self, r: RECT, s: &str, color: u32) {
        self.cv.text(r, s, color, false, DT_LEFT | DT_END_ELLIPSIS);
    }
    unsafe fn icon(&self, r: RECT, s: &str, color: u32) {
        self.icons.text(r, s, color, true, DT_CENTER);
    }
    unsafe fn heading(&self, name: &str) {
        self.title
            .text(self.r(20, 8, 296, 40), name, WHITE, false, DT_LEFT);
    }
    unsafe fn row(&self, m: &mut Model, r: RECT, icon: &str, label: &str, action: Action) {
        let p = |v| px(v, self.cv.dpi);
        let hot = m.hover.as_ref() == Some(&action);
        let menu = matches!(action, Action::Menu(_));
        let color = if action == Action::Menu(5) {
            0x9996fb
        } else if hot {
            self.c.accent
        } else {
            WHITE
        };
        if hot || !menu {
            self.cv.fill(r, if hot { HOT } else { CARD }, p(7))
        }
        self.icon(
            rect(r.left + p(5), r.top, r.left + p(37), r.bottom),
            icon,
            if menu { color } else { self.c.accent },
        );
        self.text(
            rect(
                r.left + p(42),
                r.top,
                r.right - p(if menu { 6 } else { 28 }),
                r.bottom,
            ),
            label,
            color,
        );
        if !menu {
            self.small.text(
                rect(r.right - p(26), r.top, r.right - p(6), r.bottom),
                "\u{e76c}",
                DIM,
                true,
                DT_CENTER,
            );
        }
        m.hits.push((r, action));
    }
    unsafe fn menu(&self, m: &mut Model) {
        for (id, y, icon, text) in [
            (1, 8, "\u{e9d9}", crate::i18n::task_manager()),
            (2, 44, "\u{e713}", crate::i18n::windows_settings()),
            (3, 91, "\u{e713}", crate::i18n::windbar_settings()),
            (4, 127, "\u{e72c}", crate::i18n::reload_settings()),
            (6, 163, "\u{e8a9}", "Desktop Launcher"),
            (5, 210, "\u{e7e8}", crate::i18n::exit_windbar()),
        ] {
            self.row(m, self.r(8, y, 238, 36), icon, text, Action::Menu(id))
        }
        for y in [85, 204] {
            self.cv.fill(self.r(16, y, 222, 1), CARD, 0)
        }
    }
    unsafe fn picker(&self, m: &mut Model, bounds: RECT) {
        use crate::picker::Target;
        let p = m.picker.as_mut().unwrap();
        let bt = p.bt;
        let radio = if bt { m.net.bluetooth } else { m.net.wifi };
        let on = radio == Some(true);
        let name = if bt { "Bluetooth" } else { "Wi-Fi" };
        let uri = if bt {
            "ms-settings:bluetooth"
        } else {
            "ms-settings:network-wifi"
        };
        let h = bounds.bottom * 96 / self.cv.dpi as i32;
        let round = |n| px(n, self.cv.dpi);
        let mut button = |r: RECT, icon: &str, a: Action| {
            if m.hover.as_ref() == Some(&a) {
                self.cv.fill(r, HOT, round(6))
            }
            self.icon(r, icon, WHITE);
            m.hits.push((r, a));
        };
        button(self.r(10, 10, 34, 32), "\u{e72b}", Back);
        self.title
            .text(self.r(51, 5, 190, 42), name, WHITE, false, DT_LEFT);
        let top = 51;
        let bottom = h - 52;
        let count = p.items.len();
        p.first = p.first.min(count.saturating_sub(1));
        let height = |i: usize| {
            if p.selected.as_ref() == Some(&p.items[i].target) {
                91
            } else {
                48
            }
        };
        let mut used = 0;
        let mut end = p.first;
        while end < count && used + height(end) <= bottom - top {
            used += height(end);
            end += 1;
        }
        while p.first > 0 && used + height(p.first - 1) <= bottom - top {
            p.first -= 1;
            used += height(p.first);
        }
        p.visible = end - p.first;
        if p.first > 0 {
            button(self.r(213, h - 42, 31, 32), "\u{e70e}", Page(-1))
        }
        if end < count {
            button(self.r(246, h - 42, 31, 32), "\u{e70d}", Page(1))
        }
        if radio != Some(false) && !p.busy {
            button(self.r(296, h - 42, 34, 32), "\u{e72c}", Refresh)
        }
        let switch = if radio.is_some() {
            Toggle(bt, !on)
        } else {
            Settings(uri)
        };
        let hot = m.hover.as_ref() == Some(&switch);
        self.cv.fill(
            self.r(288, 16, 40, 20),
            if on {
                if hot {
                    0xffcabf
                } else {
                    self.c.accent
                }
            } else if hot {
                DIM
            } else {
                0x756d68
            },
            round(10),
        );
        self.cv.fill(
            self.r(if on { 311 } else { 291 }, 19, 14, 14),
            if on { DARK } else { WHITE },
            round(7),
        );
        m.hits.push((self.r(278, 7, 60, 37), switch));
        let foot = Settings(uri);
        if m.hover.as_ref() == Some(&foot) {
            self.cv.fill(self.r(12, h - 42, 195, 32), HOT, round(6))
        }
        self.small.text(
            self.r(19, h - 42, 189, 32),
            &crate::i18n::settings_for(name),
            self.c.accent,
            false,
            DT_LEFT,
        );
        m.hits.push((self.r(12, h - 42, 195, 32), foot));
        self.cv.fill(self.r(14, h - 49, 320, 1), CARD, 0);
        if radio == Some(false) || count == 0 {
            let msg = if radio == Some(false) {
                crate::i18n::off()
            } else if p.notice != picker::Notice::None {
                p.notice.text()
            } else if bt {
                crate::i18n::no_devices_found()
            } else {
                crate::i18n::no_networks_available()
            };
            self.icon(
                self.r(140, 90, 68, 34),
                if bt { "\u{e702}" } else { "\u{e701}" },
                DIM,
            );
            self.cv
                .text(self.r(12, 132, 324, 30), msg, SOFT, false, DT_CENTER);
            if !p.busy && radio != Some(false) {
                if !bt && p.notice == picker::Notice::LocationRequired {
                    self.row(
                        m,
                        self.r(16, 177, 316, 40),
                        "\u{e81d}",
                        crate::i18n::location_access(),
                        Settings("ms-settings:privacy-location"),
                    );
                }
                self.row(
                    m,
                    self.r(16, 225, 316, 40),
                    if bt { "\u{e710}" } else { "\u{e701}" },
                    if bt {
                        crate::i18n::add_device()
                    } else {
                        crate::i18n::windows_networks()
                    },
                    Settings(if bt { uri } else { "ms-availablenetworks:" }),
                );
            }
            return;
        }
        if p.notice != picker::Notice::None {
            self.small.text(
                self.r(148, 7, 131, 38),
                p.notice.text(),
                SOFT,
                false,
                DT_END_ELLIPSIS,
            );
        }
        if p.visible < count {
            let track = bottom - top;
            let size = (track * p.visible as i32 / count as i32).max(14);
            let pos = (track - size) * p.first as i32 / (count - p.visible) as i32;
            self.cv.fill(self.r(342, top + pos, 3, size), DIM, round(2));
        }
        let mut y = top;
        for (i, e) in p.items.iter().enumerate().take(end).skip(p.first) {
            let selected = p.selected.as_ref() == Some(&e.target);
            let action = Choose(e.target.clone());
            let hot = m.hover.as_ref() == Some(&action);
            let r = self.r(10, y, 328, height(i) - 3);
            if selected || hot {
                self.cv.fill(r, if hot { HOT } else { CARD }, round(7))
            }
            if e.connected {
                self.cv
                    .fill(self.r(10, y + 11, 3, 23), self.c.accent, round(2))
            }
            let main = if e.connected {
                crate::i18n::connected()
            } else {
                crate::i18n::paired()
            };
            let (icon, status) = match &e.target {
                Target::Wifi { secure, .. } => {
                    let signal = quick::wifi(&network::Network {
                        kind: "Wi-Fi",
                        quality: Some(e.quality),
                        ..Default::default()
                    });
                    let security = if *secure {
                        crate::i18n::secured()
                    } else {
                        crate::i18n::open_network()
                    };
                    (
                        signal,
                        if e.connected {
                            format!("{main}  ·  {security}")
                        } else {
                            security.to_string()
                        },
                    )
                }
                Target::Audio(_) => ("\u{e7f6}", main.into()),
                Target::Peripheral(_, paired) => (
                    "\u{e702}",
                    if *paired {
                        main
                    } else {
                        crate::i18n::available_to_pair()
                    }
                    .into(),
                ),
            };
            self.icon(
                self.r(18, y, 31, 45),
                icon,
                if e.connected { self.c.accent } else { WHITE },
            );
            let w = if bt { 274 } else { 226 };
            self.text(self.r(55, y + 1, w, 23), &e.name, WHITE);
            self.small.text(
                self.r(55, y + 22, w, 21),
                &status,
                SOFT,
                false,
                DT_END_ELLIPSIS,
            );
            if !bt {
                self.small.text(
                    self.r(279, y, 47, 45),
                    &format!("{}%", e.quality),
                    SOFT,
                    false,
                    DT_RIGHT,
                );
            }
            m.hits.push((self.r(10, y, 328, 45), action));
            if selected {
                let a = e.system().map(Settings).unwrap_or_else(|| Apply(e.clone()));
                let label = match &e.target {
                    Target::Peripheral(_, true) => crate::i18n::manage_in_windows(),
                    Target::Peripheral(_, false) => crate::i18n::pair(),
                    _ if e.connected => crate::i18n::disconnect(),
                    _ if e.system().is_some() => crate::i18n::connect_in_windows(),
                    _ => crate::i18n::connect(),
                };
                let r = self.r(141, y + 49, 186, 31);
                let hot = m.hover.as_ref() == Some(&a);
                self.cv
                    .fill(r, if hot { 0xffcabf } else { self.c.accent }, round(6));
                self.cv.text(
                    r,
                    if p.busy {
                        crate::i18n::please_wait()
                    } else {
                        label
                    },
                    DARK,
                    false,
                    DT_CENTER,
                );
                if !p.busy {
                    m.hits.push((r, a))
                }
            }
            y += height(i);
        }
    }
    unsafe fn network(&self, m: &mut Model, bounds: RECT) {
        if m.picker.is_some() {
            self.picker(m, bounds);
            return;
        }
        self.heading(crate::i18n::network_connections());
        let n = &m.net;
        let refresh = self.r(294, 11, 36, 34);
        if m.hover == Some(Refresh) {
            self.cv.fill(refresh, HOT, px(6, self.cv.dpi))
        }
        self.icon(refresh, "\u{e72c}", WHITE);
        m.hits.push((refresh, Refresh));
        for (bt, x, state, icon) in [
            (false, 16, n.wifi, "\u{e701}"),
            (true, 179, n.bluetooth, "\u{e702}"),
        ] {
            let on = state == Some(true);
            let color = if on { DARK } else { WHITE };
            let settings = Browse(bt);
            let switch = if state.is_some() {
                Toggle(bt, !on)
            } else {
                Settings(if bt {
                    "ms-settings:bluetooth"
                } else {
                    "ms-settings:network-wifi"
                })
            };
            let hover = m.hover.as_ref() == Some(&switch);
            let arrow = m.hover.as_ref() == Some(&settings);
            self.cv.fill(
                self.r(x, 55, 153, 49),
                match (on, hover) {
                    (true, true) => 0xffcabf,
                    (true, false) => self.c.accent,
                    (false, true) => HOT,
                    _ => CARD,
                },
                px(9, self.cv.dpi),
            );
            if arrow {
                let clip = SaveDC(self.cv.dc);
                let side = self.r(x + 107, 55, 46, 49);
                IntersectClipRect(self.cv.dc, side.left, side.top, side.right, side.bottom);
                self.cv.fill(
                    self.r(x, 55, 153, 49),
                    if on { 0xffcabf } else { HOT },
                    px(9, self.cv.dpi),
                );
                RestoreDC(self.cv.dc, clip);
            }
            self.cv.fill(
                self.r(x + 106, 55, 1, 49),
                if on { 0xd99f98 } else { HOT },
                0,
            );
            self.icon(self.r(x, 55, 106, 49), icon, color);
            self.small.text(
                self.r(x + 107, 55, 46, 49),
                "\u{e76c}",
                color,
                true,
                DT_CENTER,
            );
            m.hits.push((self.r(x, 55, 106, 49), switch));
            m.hits.push((self.r(x + 106, 55, 47, 49), settings));
            let name = if bt { "Bluetooth" } else { "Wi-Fi" };
            let sub = match state {
                Some(false) => crate::i18n::off(),
                None => crate::i18n::settings(),
                Some(true) if bt => n
                    .devices
                    .first()
                    .map_or(crate::i18n::no_devices_connected(), String::as_str),
                Some(true) if n.kind == "Wi-Fi" && !n.name.is_empty() => &n.name,
                _ => crate::i18n::not_connected(),
            };
            self.cv
                .text(self.r(x, 108, 153, 22), name, WHITE, false, DT_CENTER);
            self.small.text(
                self.r(x, 131, 153, 18),
                sub,
                SOFT,
                false,
                DT_CENTER | DT_END_ELLIPSIS,
            );
        }
        self.cv.fill(
            self.r(16, 161, 316, 68),
            if m.hover == Some(Connection) {
                HOT
            } else {
                CARD
            },
            px(9, self.cv.dpi),
        );
        self.icon(self.r(23, 161, 36, 68), quick::wifi(n), self.c.accent);
        let status = if n.online {
            crate::i18n::internet()
        } else {
            crate::i18n::no_internet()
        };
        let signal = if let Some(q) = n.quality {
            format!("   ·   {q}%")
        } else if let Some(b) = n.bars {
            format!("   ·   {b}/5")
        } else {
            String::new()
        };
        self.text(
            self.r(65, 169, 255, 24),
            &format!("{}   ·   {status}{signal}", n.label()),
            WHITE,
        );
        let detail = if n.failed {
            crate::i18n::access_to_this_switch_is().into()
        } else if let Some((rx, tx)) = n.rates {
            crate::i18n::link_speed(rx / 1000, tx / 1000)
        } else if n.name.is_empty() {
            crate::i18n::choose_a_network().into()
        } else {
            n.name.clone()
        };
        self.small.text(
            self.r(65, 194, 255, 24),
            &detail,
            SOFT,
            false,
            DT_END_ELLIPSIS,
        );
        m.hits.push((self.r(16, 161, 316, 68), Connection));
        for (x, y, icon, label, uri) in [
            (16, 241, "\u{e701}", "Wi-Fi", "ms-settings:network-wifi"),
            (
                179,
                241,
                "\u{e839}",
                "Ethernet",
                "ms-settings:network-ethernet",
            ),
            (
                16,
                289,
                "\u{e709}",
                crate::i18n::airplane(),
                "ms-settings:network-airplanemode",
            ),
            (179, 289, "\u{e705}", "VPN", "ms-settings:network-vpn"),
            (
                16,
                337,
                "\u{e88a}",
                crate::i18n::hotspot(),
                "ms-settings:network-mobilehotspot",
            ),
            (
                179,
                337,
                "\u{e713}",
                crate::i18n::settings(),
                "ms-settings:network-status",
            ),
        ] {
            self.row(m, self.r(x, y, 153, 40), icon, label, Settings(uri))
        }
    }
    unsafe fn sound(&self, m: &mut Model, bounds: RECT) {
        let p = |v| px(v, self.cv.dpi);
        let h = bounds.bottom * 96 / self.cv.dpi as i32;
        self.heading(crate::i18n::sound());
        for (i, x, label) in [
            (0, 16, crate::i18n::output()),
            (1, 179, crate::i18n::microphone()),
        ] {
            let r = self.r(x, 54, 153, 34);
            let active = m.tab == i;
            self.cv.fill(
                r,
                if active && m.hover == Some(Tab(i)) {
                    0xffcabf
                } else if active {
                    self.c.accent
                } else if m.hover == Some(Tab(i)) {
                    HOT
                } else {
                    CARD
                },
                p(8),
            );
            self.cv.text(
                r,
                label,
                if active { DARK } else { WHITE },
                false,
                DT_CENTER,
            );
            m.hits.push((r, Tab(i)));
        }
        let channel = &m.audio.channels[m.tab];
        let level = m.volume();
        let current = channel.devices.iter().find(|d| d.id == channel.current);
        self.text(
            self.r(20, 98, 308, 26),
            current.map_or(crate::i18n::no_active_device(), |d| &d.name),
            WHITE,
        );
        let mute = self.r(15, 129, 33, 32);
        if m.hover == Some(Mute) {
            self.cv.fill(mute, HOT, p(6))
        }
        self.icon(
            mute,
            if m.tab == 0 {
                quick::speaker(level, channel.muted)
            } else if channel.muted {
                "\u{ec54}"
            } else {
                "\u{e720}"
            },
            if channel.muted { self.c.accent } else { WHITE },
        );
        if level.is_some() {
            m.hits.push((mute, Mute));
        }
        self.slider(m.hover.as_ref(), &mut m.hits, (57, 129), level, Slider);
        let count = channel.devices.len();
        m.rows = ((h - 238) / 38).max(1) as usize;
        m.first = m.first.min(count.saturating_sub(m.rows));
        let header = if m.audio.failed {
            crate::i18n::check_sound_settings().into()
        } else {
            crate::i18n::devices(count)
        };
        self.small
            .text(self.r(20, 165, 233, 27), &header, SOFT, false, DT_LEFT);
        for (step, x, icon, allowed) in [
            (-1, 268, "\u{e70e}", m.first > 0),
            (1, 301, "\u{e70d}", m.first + m.rows < count),
        ] {
            let r = self.r(x, 165, 28, 27);
            if allowed {
                let action = Page(step * m.rows as i32);
                if m.hover.as_ref() == Some(&action) {
                    self.cv.fill(r, HOT, p(5))
                }
                self.small.text(r, icon, WHITE, true, DT_CENTER);
                m.hits.push((r, action));
            }
        }
        for (j, d) in channel
            .devices
            .iter()
            .skip(m.first)
            .take(m.rows)
            .enumerate()
        {
            let y = 195 + j as i32 * 38;
            let r = self.r(16, y, 316, 35);
            let active = d.id == channel.current;
            let action = Device(d.id.clone());
            self.cv.fill(
                r,
                if m.hover.as_ref() == Some(&action) {
                    HOT
                } else if active {
                    0x3c302f
                } else {
                    CARD
                },
                p(7),
            );
            if active {
                self.icon(self.r(18, y, 31, 35), "\u{e73e}", self.c.accent);
            }
            self.small.text(
                self.r(49, y, 274, 35),
                &d.name,
                if active { self.c.accent } else { WHITE },
                false,
                DT_END_ELLIPSIS,
            );
            m.hits.push((r, action));
        }
        self.row(
            m,
            self.r(16, h - 44, 153, 36),
            "\u{e9e9}",
            crate::i18n::mixer(),
            Settings("ms-settings:apps-volume"),
        );
        self.row(
            m,
            self.r(179, h - 44, 153, 36),
            "\u{e713}",
            crate::i18n::settings(),
            Settings("ms-settings:sound"),
        );
    }
    unsafe fn slider(
        &self,
        hover: Option<&Action>,
        hits: &mut Vec<(RECT, Action)>,
        (left, y): (i32, i32),
        level: Option<u8>,
        action: Action,
    ) {
        let p = |v| px(v, self.cv.dpi);
        let right = if matches!(action, AppVolume(_)) {
            271
        } else {
            281
        };
        let track = self.r(left, y + 14, right - left, 5);
        self.cv.fill(track, HOT, p(3));
        if let Some(v) = level {
            let x = track.left + (track.right - track.left) * v as i32 / 100;
            self.cv.fill(
                rect(track.left, track.top, x, track.bottom),
                self.c.accent,
                p(3),
            );
            let center = (track.bottom + track.top) / 2;
            let hot = hover == Some(&action);
            let radius = p(if hot { 9 } else { 7 });
            self.cv.fill(
                rect(x - radius, center - radius, x + radius, center + radius),
                if hot { WHITE } else { self.c.accent },
                radius,
            );
            self.cv.text(
                self.r(287, y, 40, 32),
                &format!("{v}%"),
                WHITE,
                false,
                DT_CENTER,
            );

            hits.push((self.r(left, y, right - left, 32), action));
        }
    }
    unsafe fn player(&self, m: &mut Model) {
        use music::Control::*;
        let p = |v| px(v, self.cv.dpi);
        music::CURRENT.with_borrow(|track| {
            let Some(t) = track else { return };
            let art = self.r(16, 11, 60, 60);
            self.cv.fill(art, CARD, p(9));
            if let Some(data) = &t.cover {
                let save = SaveDC(self.cv.dc);
                let region = CreateRoundRectRgn(
                    art.left,
                    art.top,
                    art.right + 1,
                    art.bottom + 1,
                    p(18),
                    p(18),
                );
                SelectClipRgn(self.cv.dc, region);
                DeleteObject(region);
                self.cv.square_image(
                    data,
                    art.left,
                    art.top,
                    art.right - art.left,
                    CARD,
                    music::SIDE,
                );
                RestoreDC(self.cv.dc, save);
            } else {
                Canvas::new(self.cv.dc, self.cv.dpi, 35).text(
                    art,
                    "\u{e8d6}",
                    self.c.accent,
                    true,
                    DT_CENTER,
                );
            }
            self.small.text(
                self.r(89, 8, 243, 19),
                if t.playing {
                    crate::i18n::now_playing()
                } else {
                    crate::i18n::paused()
                },
                self.c.accent,
                false,
                DT_LEFT,
            );
            self.title.text(
                self.r(88, 27, 244, 25),
                &t.title,
                WHITE,
                false,
                DT_LEFT | DT_END_ELLIPSIS,
            );
            self.text(self.r(89, 52, 243, 20), &t.artist, SOFT);
            let time = |ticks: i64| {
                let s = ticks / 10_000_000;
                if s >= 3600 {
                    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
                } else {
                    format!("{}:{:02}", s / 60, s % 60)
                }
            };
            if t.duration > 0 {
                let pos = m.drag_value(Action::Seek).map_or_else(
                    || t.position(),
                    |v| (t.duration as f64 * v as f64 / 100.) as i64,
                );
                if t.seek {
                    m.hits.push((self.r(70, 73, 208, 21), Action::Seek));
                }
                let mut track = self.r(70, 82, 208, 4);
                self.cv.fill(track, HOT, p(2));
                track.right = track.left
                    + ((track.right - track.left) as f64 * pos as f64 / t.duration as f64).round()
                        as i32;
                if track.right > track.left {
                    self.cv.fill(track, self.c.accent, p(2))
                }
                if t.seek {
                    let hot = m.hover == Some(Action::Seek) || m.drag_value(Action::Seek).is_some();
                    let radius = p(if hot { 6 } else { 4 });
                    let y = (track.top + track.bottom) / 2;
                    self.cv.fill(
                        rect(
                            track.right - radius,
                            y - radius,
                            track.right + radius,
                            y + radius,
                        ),
                        if hot { WHITE } else { self.c.accent },
                        radius,
                    );
                }
                self.small
                    .text(self.r(14, 74, 55, 20), &time(pos), SOFT, false, DT_LEFT);
                self.small.text(
                    self.r(279, 74, 55, 20),
                    &time(t.duration),
                    SOFT,
                    false,
                    DT_RIGHT,
                );
            }
            use windows::Media::MediaPlaybackAutoRepeatMode as Mode;
            let single = t.repeat == Some(Mode::Track);
            for (x, control, icon, enabled, active) in [
                (
                    50,
                    Shuffle,
                    "\u{e8b1}",
                    t.shuffle.is_some(),
                    t.shuffle == Some(true),
                ),
                (112, Previous, "\u{e892}", t.controls[0], false),
                (
                    174,
                    Toggle,
                    if t.playing { "\u{e769}" } else { "\u{e768}" },
                    t.controls[1],
                    false,
                ),
                (236, Next, "\u{e893}", t.controls[2], false),
                (
                    298,
                    Repeat,
                    if single { "\u{e8ed}" } else { "\u{e8ee}" },
                    t.repeat.is_some(),
                    single || t.repeat == Some(Mode::List),
                ),
            ] {
                if !self.c.music_modes && matches!(control, Shuffle | Repeat) {
                    continue;
                }
                let action = Player(control);
                let hot = enabled && m.hover.as_ref() == Some(&action);
                let big = control == Toggle;
                let half = p(if big { 19 } else { 17 });
                let (x, y) = (p(x), p(115));
                let r = rect(x - half, y - half, x + half, y + half);
                if big || hot {
                    self.cv.fill(
                        r,
                        match (big, enabled, hot) {
                            (true, true, true) => 0xffcabf,
                            (true, true, _) => self.c.accent,
                            (_, _, true) => HOT,
                            _ => CARD,
                        },
                        half,
                    )
                }
                self.icon(
                    r,
                    icon,
                    if !enabled {
                        DIM
                    } else if active {
                        self.c.accent
                    } else if big {
                        DARK
                    } else {
                        WHITE
                    },
                );
                if enabled {
                    m.hits.push((r, action))
                }
            }
            if self.c.music_volume {
                let slider = AppVolume(t.source.clone());
                let level = m.drag_value(slider.clone()).or(t.audio.map(|(v, _)| v));
                let muted = t.audio.is_some_and(|(_, muted)| muted);
                for (x, icon, a, enabled) in [
                    (12, "\u{e9e9}", Player(Equalizer), t.equalizer),
                    (
                        52,
                        quick::speaker(level, muted),
                        AppMute(t.source.clone()),
                        level.is_some(),
                    ),
                ] {
                    let r = self.r(x, 142, 32, 32);
                    if enabled && m.hover.as_ref() == Some(&a) {
                        self.cv.fill(r, HOT, p(6));
                    }
                    self.icon(
                        r,
                        icon,
                        if !enabled {
                            DIM
                        } else if muted && matches!(a, AppMute(_)) {
                            self.c.accent
                        } else {
                            WHITE
                        },
                    );
                    if enabled {
                        m.hits.push((r, a));
                    }
                }
                self.slider(m.hover.as_ref(), &mut m.hits, (94, 142), level, slider);
            }
        });
    }
    unsafe fn power(&self, m: &mut Model) {
        self.heading(crate::i18n::power());
        if let Some(b) = m.battery {
            let pct = percent(b.percent.map(u32::from));
            let label = if b.charging {
                crate::i18n::charging()
            } else if b.plugged {
                crate::i18n::plugged_in()
            } else {
                crate::i18n::on_battery()
            };
            self.cv.battery(self.r(20, 55, 24, 30), b, self.c.accent);
            let time = b
                .minutes
                .filter(|_| !b.plugged)
                .map(|t| crate::i18n::remaining(t / 60, t % 60))
                .unwrap_or_default();
            self.text(
                self.r(55, 55, 268, 30),
                &format!("{pct}   ·   {label}{time}"),
                WHITE,
            );
            self.cv
                .fill(self.r(19, 98, 310, 7), HOT, px(4, self.cv.dpi));
            if let Some(v) = b.percent {
                self.cv.fill(
                    self.r(19, 98, 310 * v as i32 / 100, 7),
                    self.c.accent,
                    px(4, self.cv.dpi),
                )
            }
            let action = Saver(!b.saver);
            let area = self.r(16, 119, 316, 40);
            let hot = m.hover == Some(action.clone());
            self.cv
                .fill(area, if hot { HOT } else { CARD }, px(7, self.cv.dpi));
            self.icon(self.r(20, 119, 33, 40), "\u{e945}", self.c.accent);
            self.text(self.r(58, 119, 211, 40), crate::i18n::energy_saver(), WHITE);
            self.cv.fill(
                self.r(279, 129, 40, 20),
                if b.saver { self.c.accent } else { 0x756d68 },
                px(10, self.cv.dpi),
            );
            self.cv.fill(
                self.r(if b.saver { 302 } else { 282 }, 132, 14, 14),
                if b.saver { DARK } else { WHITE },
                px(7, self.cv.dpi),
            );
            m.hits.push((area, action));
        } else {
            self.text(
                self.r(20, 55, 300, 30),
                crate::i18n::no_battery_detected(),
                SOFT,
            );
        }
        let state = m.power_state;
        if m.brightness().is_some() {
            self.small.text(
                self.r(20, 165, 310, 24),
                if state.failed {
                    crate::i18n::screen_brightness_try_again()
                } else {
                    crate::i18n::screen_brightness()
                },
                SOFT,
                false,
                DT_LEFT,
            );
            self.icon(self.r(16, 187, 33, 32), "\u{e706}", self.c.accent);
            let brightness = m.brightness();
            self.slider(
                m.hover.as_ref(),
                &mut m.hits,
                (57, 187),
                brightness,
                Brightness,
            );
        } else {
            self.row(
                m,
                self.r(16, 174, 316, 40),
                "\u{e706}",
                crate::i18n::display_settings(),
                Settings("ms-settings:display"),
            );
        }
        let mut y = 226;
        if m.power_layout.lighting {
            self.row(
                m,
                self.r(16, y, 316, 40),
                "\u{e765}",
                crate::i18n::dynamic_lighting(),
                Settings("ms-settings:personalization-lighting"),
            );
            y += 44;
        }
        if m.power_layout.center {
            use crate::control_center::Page;
            self.row(
                m,
                self.r(16, y, 316, 40),
                "\u{e765}",
                crate::i18n::keyboard_backlight(),
                Center(Page::Lighting),
            );
            y += 44;
            self.row(
                m,
                self.r(16, y, 316, 40),
                "\u{e950}",
                crate::i18n::fan_profile(),
                Center(Page::Modes),
            );
            y += 44;
            for (index, label, name) in [
                (0, crate::i18n::office(), "Office Mode"),
                (1, crate::i18n::balanced(), "Balance Mode"),
                (2, crate::i18n::turbo(), "Turbo Mode"),
            ] {
                let r = self.r(16 + 107 * index, y, 102, 34);
                let action = Center(Page::Profile(name));
                let hot = m.hover == Some(action.clone());
                self.cv
                    .fill(r, if hot { HOT } else { CARD }, px(7, self.cv.dpi));
                self.cv.text(
                    r,
                    label,
                    if hot { self.c.accent } else { WHITE },
                    false,
                    DT_CENTER,
                );
                m.hits.push((r, action));
            }
            y += 42;
        }
        self.row(
            m,
            self.r(16, y, 316, 40),
            "\u{e713}",
            crate::i18n::power_battery(),
            Settings("ms-settings:powersleep"),
        )
    }
}
pub(super) unsafe fn draw(cv: &Canvas, r: RECT, c: &Config, i: Item) {
    let panel = Panel {
        cv,
        c,
        small: Canvas::new(cv.dc, cv.dpi, 13),
        icons: Canvas::new(cv.dc, cv.dpi, 16),
        title: Canvas::weighted(cv.dc, cv.dpi, 18, 600),
    };
    MODEL.with_borrow_mut(|m| {
        m.hits.clear();
        match i {
            Item::Menu => panel.menu(m),
            Item::Network => panel.network(m, r),
            Item::Sound => panel.sound(m, r),
            Item::Battery => panel.power(m),
            Item::Music => panel.player(m),
            _ => {}
        }
    });
}

#[test]
fn action_regions_are_separate() {
    unsafe {
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, 696, 932);
        let previous = SelectObject(dc, bitmap);
        let _buffer = SlideImage {
            dc,
            bitmap,
            previous,
        };
        ReleaseDC(null_mut(), screen);
        let _aa = Smoothing::start();
        let c = config();
        for dpi in [96, 120, 144, 192] {
            let cv = Canvas::new(dc, dpi, 14);
            let area = rect(0, 0, px(348, dpi), px(466, dpi));
            MODEL.with_borrow_mut(|m| {
                m.net.wifi = Some(true);
                m.net.bluetooth = Some(false);
                m.audio.channels[0].level = Some(55);
                m.audio.channels[0].devices = (0..13)
                    .map(|id| audio::Device {
                        id: id.to_string(),
                        name: "Test".into(),
                    })
                    .collect();
            });
            let action = |x, y| {
                MODEL.with_borrow(|m| {
                    m.hits
                        .iter()
                        .find(|(r, _)| {
                            PtInRect(
                                r,
                                POINT {
                                    x: px(x, dpi),
                                    y: px(y, dpi),
                                },
                            ) != 0
                        })
                        .map(|(_, a)| a.clone())
                })
            };
            draw(&cv, area, &c, Network);
            assert!(matches!(action(66, 80), Some(Toggle(false, false))));
            assert!(matches!(action(235, 80), Some(Toggle(true, true))));
            assert!(matches!(action(146, 80), Some(Browse(false))));
            assert!(matches!(action(310, 80), Some(Browse(true))));
            MODEL.with_borrow_mut(|m| {
                let mut p = picker::Picker {
                    bt: true,
                    ..Default::default()
                };
                m.net.bluetooth = Some(true);
                p.items = (0..10)
                    .map(|id| picker::Entry {
                        target: picker::Target::Audio(id.to_string()),
                        name: "Headphones".into(),
                        connected: id == 0,
                        quality: 0,
                    })
                    .collect();
                p.selected = Some(p.items[0].target.clone());
                m.picker = Some(p);
            });
            draw(&cv, rect(0, 0, px(348, dpi), px(394, dpi)), &c, Network);
            assert!(matches!(action(26, 24), Some(Back)));
            assert!(matches!(action(310, 26), Some(Toggle(true, false))));
            assert!(matches!(action(88, 70), Some(Choose(_))));
            assert!(matches!(action(231,112),Some(Apply(e)) if e.connected));
            assert!(matches!(action(261, 368), Some(Page(1))));
            assert!(matches!(action(310, 365), Some(Refresh)));
            MODEL.with_borrow_mut(|m| m.picker = None);
            draw(&cv, area, &c, Sound);
            assert!(matches!(action(240, 70), Some(Tab(1))));
            assert!(matches!(action(168, 145), Some(Slider)));
            assert!(matches!(action(25, 145), Some(Mute)));
            assert!(matches!(action(80,210),Some(Device(id)) if id=="0"));
            assert!(matches!(action(312, 176), Some(Page(_))));
            MODEL.with_borrow_mut(|m| {
                m.battery = Some(Default::default());
                m.power_state.brightness = Some(55);
            });
            draw(&cv, area, &c, Battery);
            assert!(matches!(action(296, 140), Some(Saver(true))));
            assert!(matches!(action(155, 205), Some(Brightness)));
            MODEL.with_borrow_mut(|m| m.power_state.failed = true);
            draw(&cv, area, &c, Battery);
            assert!(matches!(action(155, 205), Some(Brightness)));
            MODEL.with_borrow_mut(|m| m.power_state.failed = false);
            assert!(matches!(
                action(90, 240),
                Some(Settings("ms-settings:powersleep"))
            ));
            MODEL.with_borrow_mut(|m| m.power_layout.center = true);
            draw(&cv, area, &c, Battery);
            assert!(matches!(
                action(66, 330),
                Some(Center(crate::control_center::Page::Profile("Office Mode")))
            ));
            assert!(matches!(
                action(270, 330),
                Some(Center(crate::control_center::Page::Profile("Turbo Mode")))
            ));
            MODEL.with_borrow_mut(|m| m.power_layout.center = false);
            let wide = rect(0, 0, px(1300, dpi), px(32, dpi));
            for playing in [true, false] {
                let mut track = music::Track::default();
                track.playing = playing;
                track.title = "Track".into();
                track.controls = [true; 3];
                track.audio = playing.then_some((77, false));
                track.equalizer = playing;
                track.source = "test".into();
                track.duration = 1000;
                track.seek = true;
                track.shuffle = Some(false);
                track.repeat = Some(windows::Media::MediaPlaybackAutoRepeatMode::Track);
                music::CURRENT.replace(Some(track));
                let hits = cv.bar(wide, &c, Sample::default(), None);
                let center = hits.iter().find(|(i, _)| *i == Music).unwrap().1;
                assert!((center.left + center.right - wide.right).abs() <= 1);
                draw(&cv, area, &c, Music);
                assert!(matches!(action(174, 84), Some(Seek)));
                if playing {
                    assert!(matches!(action(68,158),Some(AppMute(id)) if id=="test"));
                    assert!(matches!(action(200,158),Some(AppVolume(id)) if id=="test"));
                    assert!(matches!(
                        action(26, 158),
                        Some(Player(music::Control::Equalizer))
                    ));
                } else {
                    for x in [26, 68, 200] {
                        assert!(action(x, 158).is_none());
                    }
                }
                assert!(matches!(
                    action(50, 115),
                    Some(Player(music::Control::Shuffle))
                ));
                assert!(matches!(
                    action(298, 115),
                    Some(Player(music::Control::Repeat))
                ));

                assert!(matches!(
                    action(174, 115),
                    Some(Player(music::Control::Toggle))
                ));
            }
            // The settings preview can pick any intermediate DPI to fit its width.
            // A long title must fit between both independently rounded margins.
            let mut narrow = (*c).clone();
            narrow.left = vec![Item::Menu];
            narrow.right = vec![Sound];
            music::CURRENT
                .with_borrow_mut(|t| t.as_mut().unwrap().title = "Long track ".repeat(20));
            for preview_dpi in [84, 87, 109, 110, 133, 157] {
                let preview = Canvas::new(dc, preview_dpi, 14);
                let bounds = rect(0, 0, px(220, preview_dpi), px(32, preview_dpi));
                let hits = preview.bar(bounds, &narrow, Sample::default(), None);
                let edge = |item| hits.iter().find(|(i, _)| *i == item).unwrap().1;
                let padding = px(4, preview_dpi);
                assert_eq!(edge(Music).left, edge(Item::Menu).right + padding);
                assert_eq!(edge(Music).right, edge(Sound).left - padding);
            }
            music::CURRENT.replace(None);
            assert!(!cv
                .bar(wide, &c, Sample::default(), None)
                .iter()
                .any(|(i, _)| *i == Music));
            draw(&cv, area, &c, Item::Menu);
            assert!(matches!(action(88, 23), Some(Action::Menu(1))));
            assert!(matches!(action(88, 185), Some(Action::Menu(6))));
            assert!(matches!(action(88, 225), Some(Action::Menu(5))));
        }
        MODEL.replace(Default::default());
    }
}
