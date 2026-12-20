use super::*;
use audio::{Command as Audio, Sound};
use network::{Battery, Command as Wireless, Network};

pub const CHANGED: u32 = WM_APP + 9;
pub enum Update {
    Network(Network),
    Sound(Sound),
}
static MAIL: Mutex<(Option<Network>, Option<Sound>)> = Mutex::new((None, None));
pub fn publish(root: isize, u: Update) {
    let mut m = MAIL.lock().unwrap();
    let wake = m.0.is_none() && m.1.is_none();
    match u {
        Update::Network(v) => m.0 = Some(v),
        Update::Sound(v) => m.1 = Some(v),
    }
    drop(m);
    if wake {
        unsafe {
            PostMessageW(root as HWND, CHANGED, 0, 0);
        }
    }
}

#[derive(Clone, PartialEq)]
pub enum Action {
    Browse(bool),
    Back,
    Choose(picker::Target),
    Apply(picker::Entry),
    Player(music::Control),
    Connection,
    Menu(u8),
    Settings(&'static str),
    Toggle(bool, bool),
    Refresh,
    Tab(usize),
    Mute,
    Slider,
    AppVolume(String),
    AppMute(String),
    Seek,
    Brightness,
    Saver(bool),
    Center(control_center::Page),
    Device(String),
    Page(i32),
}
#[derive(Default)]
pub struct Model {
    pub picker: Option<picker::Picker>,
    pub audio: Sound,
    pub net: Network,
    pub power_state: power::State,
    pub power_layout: power::State,
    power_tx: Option<mpsc::Sender<power::Command>>,
    pub battery: Option<Battery>,
    pub hits: Vec<(RECT, Action)>,
    pub hover: Option<Action>,
    pub tab: usize,
    pub first: usize,
    pub rows: usize,
    drag: Option<(RECT, u8, Action)>,
    audio_tx: Option<mpsc::Sender<Audio>>,
    net_tx: Option<mpsc::Sender<Wireless>>,
}
thread_local! {pub static MODEL:RefCell<Model>=RefCell::new(Model::default());}
pub fn start(root: isize) -> [std::thread::JoinHandle<()>; 3] {
    let (p, u) = power::start(root);
    let (a, t) = audio::start(root);
    let (n, w) = network::start(root);
    MODEL.with_borrow_mut(|m| {
        m.power_tx = Some(p);
        m.audio_tx = Some(a);
        m.net_tx = Some(n);
        m.battery = network::battery();
        if m.battery.is_some() {
            m.send_power(power::Command::Refresh);
        }
    });
    [t, w, u]
}
pub fn stop() {
    MODEL.with_borrow(|m| {
        m.send_power(power::Command::Stop);
        m.sound(Audio::Stop);
        m.wireless(Wireless::Stop)
    })
}
pub fn is_panel(i: Item) -> bool {
    matches!(
        i,
        Item::Menu | Item::Network | Item::Sound | Item::Battery | Item::Music
    )
}
pub fn opened(i: Item) {
    MODEL.with_borrow_mut(|m| {
        picker::cancel();
        m.picker = None;
        m.tab = 0;
        m.first = 0;
        m.hover = None;
        m.drag = None;
        m.hits.clear();
        match i {
            Item::Network => m.wireless(Wireless::Refresh),
            Item::Battery => {
                m.power_layout = m.power_state;
                m.battery = network::battery();
                m.send_power(power::Command::Refresh)
            }
            Item::Sound => m.sound(Audio::Refresh),
            Item::Music => music::refresh_mixer(),
            _ => {}
        }
    })
}
unsafe fn redraw(i: Item) {
    for b in bars() {
        InvalidateRect(b.hwnd, null(), 0);
    }
    if let Some((h, j)) = popup() {
        if i == j {
            InvalidateRect(h, null(), 0);
        }
    }
}
pub unsafe fn changed() {
    let (net, audio) = std::mem::take(&mut *MAIL.lock().unwrap());
    if let Some(n) = net {
        if MODEL.with_borrow_mut(|m| {
            if m.net == n {
                return false;
            }
            if let Some(p) = m.picker.as_mut() {
                let radio = |v: &Network| if p.bt { v.bluetooth } else { v.wifi };
                if radio(&n) != radio(&m.net) {
                    picker::cancel();
                    p.items.clear();
                    p.first = 0;
                    p.selected = None;
                    p.busy = false;
                    if radio(&n) == Some(true) {
                        p.request(None);
                    }
                }
            }
            m.net = n;
            true
        }) {
            redraw(Item::Network)
        }
    }
    if let Some(a) = audio {
        if MODEL.with_borrow_mut(|m| {
            if m.audio == a {
                return false;
            }
            m.audio = a;
            true
        }) {
            redraw(Item::Sound)
        }
    }
}
pub unsafe fn power() {
    let next = network::battery();
    if MODEL.with_borrow_mut(|m| std::mem::replace(&mut m.battery, next) != next) {
        redraw(Item::Battery)
    }
}
impl Model {
    fn send_power(&self, cmd: power::Command) {
        if let Some(tx) = &self.power_tx {
            let _ = tx.send(cmd);
        }
    }
    pub fn brightness(&self) -> Option<u8> {
        self.drag_value(Action::Brightness)
            .or(self.power_state.brightness)
    }
    fn sound(&self, c: Audio) {
        if let Some(tx) = &self.audio_tx {
            let _ = tx.send(c);
        }
    }
    fn wireless(&self, c: Wireless) {
        if let Some(tx) = &self.net_tx {
            let _ = tx.send(c);
        }
    }
    fn hit(&self, l: LPARAM) -> Option<(RECT, Action)> {
        let x = l as i16 as i32;
        let y = (l >> 16) as i16 as i32;
        self.hits
            .iter()
            .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
            .cloned()
    }
    pub fn drag_value(&self, action: Action) -> Option<u8> {
        self.drag
            .as_ref()
            .and_then(|(_, v, a)| (*a == action).then_some(*v))
    }
    pub fn volume(&self) -> Option<u8> {
        self.drag_value(Action::Slider)
            .or(self.audio.channels[self.tab].level)
    }
    fn page(&mut self, step: i32) {
        if let Some(p) = self.picker.as_mut() {
            p.first = p
                .first
                .saturating_add_signed(step as isize)
                .min(p.items.len().saturating_sub(1));
            self.hover = None;
            return;
        }
        self.first = self.first.saturating_add_signed(step as isize).min(
            self.audio.channels[self.tab]
                .devices
                .len()
                .saturating_sub(self.rows),
        );
        self.hover = None;
    }
}
pub fn speaker(level: Option<u8>, mute: bool) -> &'static str {
    match level {
        None => "\u{e7ed}",
        Some(0) => "\u{e74f}",
        _ if mute => "\u{e74f}",
        Some(1..=33) => "\u{e993}",
        Some(34..=66) => "\u{e994}",
        _ => "\u{e995}",
    }
}
pub fn wifi(n: &Network) -> &'static str {
    if n.kind == "Wi-Fi" {
        let level = n
            .quality
            .map(|q| q.div_ceil(25))
            .or(n.bars.map(|b| (b as u32 * 4).div_ceil(5)));
        return match level {
            Some(0 | 1) => "\u{e872}",
            Some(2) => "\u{e873}",
            Some(3) => "\u{e874}",
            Some(_) => "\u{e701}",
            _ => "\u{e701}",
        };
    }
    if n.kind == "Ethernet" {
        "\u{e839}"
    } else {
        "\u{e774}"
    }
}
fn level_at(r: RECT, x: i32) -> u8 {
    (((x - r.left) as f32 / (r.right - r.left).max(1) as f32 * 100.)
        .round()
        .clamp(0., 100.)) as u8
}
pub unsafe fn mouse(h: HWND, msg: u32, l: LPARAM) {
    if msg == WM_CAPTURECHANGED {
        MODEL.with_borrow_mut(|m| m.drag = None);
        return;
    }
    let hit = MODEL.with_borrow(|m| m.hit(l));
    if msg == WM_LBUTTONDOWN && slide_position() == 0 {
        if let Some((
            r,
            a @ (Action::AppVolume(_) | Action::Slider | Action::Brightness | Action::Seek),
        )) = &hit
        {
            SetCapture(h);
            MODEL.with_borrow_mut(|m| m.drag = Some((*r, 255, a.clone())));
        }
    }
    if matches!(msg, WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP)
        && MODEL.with_borrow_mut(|m| {
            let Some((r, old, a)) = m.drag.as_mut() else {
                return false;
            };
            let v = level_at(*r, l as i16 as i32);
            let changed = v != *old;
            *old = v;
            match a {
                Action::AppVolume(source) if changed => {
                    music::mix(source.clone(), music::Change::Level(v))
                }
                Action::Slider if changed => m.sound(Audio::Volume(m.tab, v)),
                Action::Brightness if msg == WM_LBUTTONUP => {
                    m.power_state.brightness = Some(v);
                    m.send_power(power::Command::Set(v));
                }
                Action::Seek if msg == WM_LBUTTONUP => music::press(music::Control::Seek(v)),
                _ => {}
            }
            true
        })
    {
        if msg == WM_LBUTTONUP {
            ReleaseCapture();
        }
        InvalidateRect(h, null(), 0);
        return;
    }
    if msg == WM_MOUSEMOVE || msg == WM_MOUSELEAVE {
        let hover = if msg == WM_MOUSELEAVE {
            None
        } else {
            hit.map(|(_, a)| a)
        };
        if MODEL.with_borrow_mut(|m| {
            if m.hover == hover {
                return false;
            }
            m.hover = hover;
            true
        }) {
            if msg == WM_MOUSEMOVE {
                TrackMouseEvent(&mut TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as _,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                });
            }
            render::hover::changed(h);
        }
        return;
    }
    if msg != WM_LBUTTONUP {
        return;
    }
    let Some((_, a)) = hit else { return };
    match a {
        Action::AppMute(source) => music::mix(source, music::Change::Mute),
        Action::Player(c) => music::press(c),
        Action::Back => {
            back(h);
            return;
        }
        Action::Browse(bt) => MODEL.with_borrow_mut(|m| {
            let mut p = picker::Picker {
                bt,
                ..Default::default()
            };
            if (if bt { m.net.bluetooth } else { m.net.wifi }) != Some(false) {
                p.request(None)
            }
            m.picker = Some(p);
            m.hits.clear();
            m.hover = None;
        }),
        Action::Choose(target) => MODEL.with_borrow_mut(|m| {
            if let Some(p) = m.picker.as_mut() {
                p.selected = if p.selected.as_ref() == Some(&target) {
                    None
                } else {
                    Some(target.clone())
                };
                if let Some(i) = p.items.iter().position(|v| v.target == target) {
                    p.first = p.first.max(i.saturating_sub(p.visible.saturating_sub(2)))
                }
                m.hits.clear();
                m.hover = None;
            }
        }),
        Action::Apply(entry) => MODEL.with_borrow_mut(|m| {
            if let Some(p) = m.picker.as_mut() {
                if !p.busy && p.items.contains(&entry) {
                    p.request(Some(entry));
                }
            }
        }),
        Action::Center(page) => {
            hide_popup(false);
            control_center::open(page);
            return;
        }
        Action::Saver(on) => {
            hide_popup(false);
            saver::set(on);
            return;
        }
        Action::Connection => {
            hide_popup(false);
            shell("ms-settings:network-status");
            return;
        }
        Action::Menu(cmd) => {
            menu_command(cmd);
            return;
        }
        Action::Settings(uri) => {
            hide_popup(false);
            shell(uri);
            return;
        }
        Action::Toggle(bt, on) => {
            if let Some(tx) = MODEL.with_borrow(|m| m.net_tx.clone()) {
                network::toggle(bt, on, tx)
            }
        }
        other => MODEL.with_borrow_mut(|m| match other {
            Action::Tab(i) => {
                m.tab = i;
                m.first = 0;
                m.hover = None;
            }
            Action::Device(id) => m.sound(Audio::Select(m.tab, id)),
            Action::Mute => m.sound(Audio::Mute(m.tab)),
            Action::Page(n) => m.page(n),
            Action::Refresh => {
                if let Some(p) = m.picker.as_mut() {
                    if !p.busy {
                        p.request(None)
                    }
                }
                m.wireless(Wireless::Refresh)
            }
            _ => {}
        }),
    }
    InvalidateRect(h, null(), 0);
}
pub unsafe fn scroll(h: HWND, w: usize) {
    MODEL.with_borrow_mut(|m| m.page(if (w >> 16) as i16 > 0 { -1 } else { 1 }));
    InvalidateRect(h, null(), 0);
}
#[test]
fn levels() {
    let r = render::rect(30, 10, 230, 25);
    assert_eq!([0, 130, 300].map(|x| level_at(r, x)), [0, 50, 100]);
    let bars = [1, 30, 51, 100].map(|q| {
        wifi(&Network {
            quality: Some(q),
            kind: "Wi-Fi",
            ..Default::default()
        })
    });
    assert!(bars.windows(2).all(|p| p[0] != p[1]));
}

pub unsafe fn menu_key(h: HWND, w: usize) {
    let current = MODEL.with_borrow(|m| {
        if let Some(Action::Menu(id)) = m.hover {
            id
        } else {
            0
        }
    });
    match w {
        38 | 40 => {
            let order = [1, 2, 3, 4, 6, 5];
            let at = order.iter().position(|&id| id == current);
            let next = if w == 38 {
                (at.unwrap_or(0) + order.len() - 1) % order.len()
            } else {
                at.map_or(0, |i| (i + 1) % order.len())
            };
            MODEL.with_borrow_mut(|m| m.hover = Some(Action::Menu(order[next])));
            render::hover::changed(h);
        }
        13 if current != 0 => menu_command(current),
        _ => {}
    }
}
pub fn in_picker() -> bool {
    MODEL.with_borrow(|m| m.picker.is_some())
}
pub unsafe fn back(h: HWND) {
    picker::cancel();
    MODEL.with_borrow_mut(|m| {
        m.picker = None;
        m.hover = None;
        m.hits.clear();
        m.wireless(Wireless::Refresh);
    });
    InvalidateRect(h, null(), 0);
}
