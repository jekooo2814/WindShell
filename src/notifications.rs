use super::*;
use std::collections::HashSet;
use std::{collections::HashMap, sync::Arc};
use windows::{
    core::Result,
    Foundation::TypedEventHandler,
    Win32::System::WinRT::*,
    UI::Notifications::{
        KnownNotificationBindings,
        Management::{
            UserNotificationListener as Listener, UserNotificationListenerAccessStatus as Access,
        },
        NotificationKinds, UserNotification,
    },
};
use windows::{ApplicationModel::AppDisplayInfo, Foundation::Size, Graphics::Imaging::*};

pub const CHANGED: u32 = WM_APP + 5;
pub const WAKE: u32 = WM_APP + 6;
pub type Key = (u32, i64);
pub const SIDE: i32 = 48;
type Logo = Arc<[u8]>;
type Logos = HashMap<String, Option<Logo>>;

fn shell_logo(id: &str) -> Option<Logo> {
    use windows::Win32::{
        Foundation::SIZE,
        UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY},
    };
    if id.is_empty() || id.contains(['/', '\\', ':']) {
        return None;
    }
    let path = windows::core::HSTRING::from(format!("shell:AppsFolder\\{id}"));
    unsafe {
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&path, None).ok()?;
        let bitmap = factory
            .GetImage(SIZE { cx: SIDE, cy: SIDE }, SIIGBF_ICONONLY)
            .ok()?
            .0;
        let mut meta = BITMAP::default();
        let mut pixels = vec![0u8; (SIDE * SIDE * 4) as usize];
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: SIDE,
                biHeight: -SIDE,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = CreateCompatibleDC(null_mut());
        let ok = GetObjectW(
            bitmap,
            size_of::<BITMAP>() as _,
            (&mut meta as *mut BITMAP).cast(),
        ) != 0
            && meta.bmWidth == SIDE
            && meta.bmHeight == SIDE
            && GetDIBits(
                dc,
                bitmap,
                0,
                SIDE as _,
                pixels.as_mut_ptr().cast(),
                &mut info,
                DIB_RGB_COLORS,
            ) == SIDE;
        DeleteDC(dc);
        DeleteObject(bitmap);
        (ok && pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 0)).then(|| Arc::from(pixels))
    }
}

// Decoding and stream access stay on the listener's MTA thread.
fn logo(display: &AppDisplayInfo) -> Result<Option<Logo>> {
    let stream = display
        .GetLogo(Size {
            Width: SIDE as f32,
            Height: SIDE as f32,
        })?
        .OpenReadAsync()?
        .join()?;
    decode(&stream, SIDE)
}
pub(super) fn decode(
    stream: &windows::Storage::Streams::IRandomAccessStreamWithContentType,
    side: i32,
) -> Result<Option<Logo>> {
    let decoder = BitmapDecoder::CreateAsync(stream)?.join()?;
    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(side as u32)?;
    transform.SetScaledHeight(side as u32)?;
    let data = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &transform,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?
        .DetachPixelData()?;
    Ok((data.len() == (side * side * 4) as usize
        && data.as_chunks::<4>().0.iter().any(|p| p[3] != 0))
    .then(|| Arc::from(&data[..])))
}
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Notice {
    pub key: Key,
    pub app: String,
    pub logo: Option<Logo>,
    pub phone: bool,
    pub title: String,
    pub body: String,
    pub stamp: String,
}
#[derive(Clone, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    Loading,
    Permission,
    Denied,
    Unavailable,
    Ready(Vec<Notice>),
}
#[derive(Clone, PartialEq, Eq, Default)]
pub struct View {
    pub state: State,
    pub error: bool,
}
#[derive(Default)]
pub struct Center {
    pub view: View,
    seen: HashSet<Key>,
    pub offset: i32,
    pub limit: i32,
    pub targets: Vec<(RECT, Action)>,
    pub hover: Option<Action>,
    pub confirm: Option<Vec<Key>>,
    pub exit: Option<Exit>,
}
pub struct Exit {
    pub keys: HashSet<Key>,
    pub bands: Vec<(i32, i32)>,
    pub progress: f32,
}

pub fn exiting() -> bool {
    CENTER.with_borrow(|c| c.exit.is_some())
}
pub fn end_exit() {
    CENTER.with_borrow_mut(|c| c.exit = None)
}
pub fn advance_exit(progress: f32) {
    if progress >= 1. {
        end_exit();
        render::release_slide();
    } else {
        CENTER.with_borrow_mut(|c| {
            if let Some(exit) = &mut c.exit {
                exit.progress = progress
            }
        });
    }
}

unsafe fn dismiss(keys: Vec<Key>) {
    let duration = POP.with_borrow(|p| p.as_ref().map_or(0, |p| p.duration_ms));
    if let Some((h, Item::Bell)) = popup().filter(|_| duration > 0 && !keys.is_empty()) {
        if let Some(pace) = frame_clock(h) {
            render::release_slide();
            CENTER.with_borrow_mut(|c| {
                c.exit = Some(Exit {
                    keys: keys.iter().copied().collect(),
                    bands: vec![],
                    progress: 0.,
                });
            });
            // Freeze the visible rows before the worker reconciles the Windows list.
            InvalidateRect(h, null(), 0);
            UpdateWindow(h);
            // A slow system refresh must not flash the old rows after the slide.
            // The next authoritative snapshot restores any failed dismissals.
            CENTER.with_borrow_mut(|c| {
                if let (State::Ready(list), Some(exit)) = (&mut c.view.state, &c.exit) {
                    list.retain(|n| !exit.keys.contains(&n.key));
                }
                c.targets.clear();
            });
            POP.with_borrow_mut(|p| {
                if let Some(p) = p {
                    p.start = Instant::now();
                    let _ = pace.send(());
                    p.pace = Some(pace);
                }
            });
        }
    }
    send(Command::Remove(keys));
}
#[derive(Clone, PartialEq)]
pub enum Action {
    Settings,
    Permission,
    Refresh,
    Clear,
    Confirm,
    Cancel,
    Remove(Key),
}
enum Command {
    Enable(bool),
    Refresh,
    Remove(Vec<Key>),
    Stop,
}
thread_local! {
 pub static CENTER:RefCell<Center>=RefCell::new(Center::default());
 static TX:RefCell<Option<mpsc::Sender<Command>>>=const{RefCell::new(None)};
}
static MAIL: Mutex<Option<View>> = Mutex::new(None);

fn stamp(value: i64) -> String {
    let ft = FILETIME {
        dwLowDateTime: value as u32,
        dwHighDateTime: (value >> 32) as u32,
    };
    let mut local = FILETIME::default();
    let mut t = SYSTEMTIME::default();
    unsafe {
        use windows_sys::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
        use windows_sys::Win32::System::Time::FileTimeToSystemTime;
        if FileTimeToLocalFileTime(&ft, &mut local) == 0
            || FileTimeToSystemTime(&local, &mut t) == 0
        {
            return String::new();
        }
    }
    let now = render::time();
    if (now.wYear, now.wMonth, now.wDay) == (t.wYear, t.wMonth, t.wDay) {
        format!("{:02}:{:02}", t.wHour, t.wMinute)
    } else {
        format!(
            "{:02}.{:02}  {:02}:{:02}",
            t.wDay, t.wMonth, t.wHour, t.wMinute
        )
    }
}
fn read(n: UserNotification, logos: &mut Logos) -> Result<Notice> {
    let key = (n.Id()?, n.CreationTime()?.UniversalTime);
    let info = n.AppInfo().ok();
    let id = info
        .as_ref()
        .and_then(|a| a.AppUserModelId().ok())
        .map(|v| v.to_string_lossy())
        .unwrap_or_default();
    let display = info.and_then(|a| a.DisplayInfo().ok());
    let app = display
        .as_ref()
        .and_then(|d| d.DisplayName().ok())
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    let phone = id.starts_with("Microsoft.YourPhone_")
        || matches!(app.as_str(), "Связь с телефоном" | "Phone Link");
    let logo = display.and_then(|d| {
        let k = if id.is_empty() { app.clone() } else { id };
        if logos.len() >= 64 && !logos.contains_key(&k) {
            logos.clear()
        }
        logos
            .entry(k)
            .or_insert_with_key(|k| logo(&d).ok().flatten().or_else(|| shell_logo(k)))
            .clone()
    });
    let visual = n.Notification()?.Visual()?;
    let binding = visual
        .GetBinding(&KnownNotificationBindings::ToastGeneric()?)
        .or_else(|_| visual.Bindings()?.GetAt(0))?;
    let mut texts = binding
        .GetTextElements()?
        .into_iter()
        .filter_map(|t| t.Text().ok())
        .map(|s| s.to_string_lossy().replace('\0', ""))
        .filter(|s| !s.trim().is_empty());
    let title = texts.next().unwrap_or_default().replace(['\r', '\n'], " ");
    let body = texts.collect::<Vec<_>>().join("\n");
    Ok(Notice {
        key,
        stamp: stamp(key.1),
        app,
        logo,
        phone,
        title,
        body,
    })
}
fn grouped(mut list: Vec<Notice>) -> Vec<Notice> {
    list.sort_by_key(|n| std::cmp::Reverse(n.key.1));
    let mut ids = HashSet::new();
    list.retain(|n| ids.insert(n.key.0));
    let mut groups = std::collections::HashMap::new();
    for (i, n) in list.iter().enumerate() {
        groups.entry(n.app.clone()).or_insert(i);
    }
    list.sort_by_key(|n| groups[&n.app]);
    list
}
fn snapshot(l: &Listener, remove: Vec<Key>, logos: &mut Logos) -> Result<View> {
    let status = l.GetAccessStatus()?;
    if status != Access::Allowed {
        logos.clear();
        return Ok(View {
            state: if status == Access::Denied {
                State::Denied
            } else {
                State::Permission
            },
            error: false,
        });
    }
    let mut error = false;
    for (id, created) in remove {
        // Don't dismiss a replacement delivered after the confirmation appeared.
        if l.GetNotification(id)
            .and_then(|n| n.CreationTime())
            .is_ok_and(|t| t.UniversalTime == created)
        {
            error |= l.RemoveNotification(id).is_err();
        }
    }
    let list = l.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
    let mut items = vec![];
    for n in list {
        match read(n, logos) {
            Ok(n) => items.push(n),
            Err(_) => error = true,
        }
    }
    Ok(View {
        state: State::Ready(grouped(items)),
        error,
    })
}
fn post(root: isize, msg: u32) {
    unsafe {
        PostMessageW(root as HWND, msg, 0, 0);
    }
}
fn run(root: isize, rx: mpsc::Receiver<Command>) {
    let initialized = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
    let mut listener = None;
    let mut token = None;
    let mut remove = vec![];
    let mut enabled = false;
    let mut tried = false;
    let mut logos = Logos::new();
    loop {
        if !enabled {
            logos.clear();
            if let (Some(l), Some(t)) = (&listener, token.take()) {
                let l: &Listener = l;
                let _ = l.RemoveNotificationChanged(t);
            }
            tried = false;
            listener = None;
            *MAIL.lock().unwrap() = Some(View::default());
            post(root, CHANGED);
            loop {
                match rx.recv() {
                    Ok(Command::Enable(true)) => {
                        enabled = true;
                        break;
                    }
                    Ok(Command::Stop) | Err(_) => break,
                    _ => {}
                }
            }
            if !enabled {
                break;
            }
        }
        if listener.is_none() {
            listener = Listener::Current().ok()
        }
        let view = listener
            .as_ref()
            .and_then(|l| snapshot(l, std::mem::take(&mut remove), &mut logos).ok())
            .unwrap_or(View {
                state: State::Unavailable,
                error: false,
            });
        let ready = matches!(view.state, State::Ready(_));
        if ready && !tried {
            tried = true;
            if let Some(l) = &listener {
                token = l
                    .NotificationChanged(&TypedEventHandler::new(move |_, _| {
                        post(root, WAKE);
                        Ok(())
                    }))
                    .ok();
            }
        }
        *MAIL.lock().unwrap() = Some(view);
        post(root, CHANGED);
        let cmd = if token.is_none() && ready {
            rx.recv_timeout(Duration::from_secs(15))
                .unwrap_or_else(|e| {
                    if e == mpsc::RecvTimeoutError::Timeout {
                        Command::Refresh
                    } else {
                        Command::Stop
                    }
                })
        } else {
            rx.recv().unwrap_or(Command::Stop)
        };
        match cmd {
            Command::Enable(v) => enabled = v,
            Command::Stop => break,
            Command::Refresh => {}
            Command::Remove(keys) => remove = keys,
        }
    }
    if let (Some(l), Some(t)) = (&listener, token) {
        let _ = l.RemoveNotificationChanged(t);
    }
    drop(listener);
    if initialized {
        unsafe { RoUninitialize() }
    }
}
pub fn start(root: isize) -> std::thread::JoinHandle<()> {
    let (tx, rx) = mpsc::channel();
    TX.replace(Some(tx));
    std::thread::spawn(move || run(root, rx))
}
fn send(cmd: Command) {
    TX.with_borrow(|tx| {
        if let Some(tx) = tx {
            let _ = tx.send(cmd);
        }
    })
}
pub fn stop() {
    send(Command::Stop)
}
pub fn enable(enabled: bool) {
    send(Command::Enable(enabled))
}
pub fn refresh() {
    send(Command::Refresh)
}
impl Center {
    fn mark(&mut self) {
        if let State::Ready(list) = &self.view.state {
            self.seen = list.iter().map(|n| n.key).collect()
        }
    }
    pub fn count(&self) -> usize {
        if let State::Ready(list) = &self.view.state {
            list.iter().filter(|n| !self.seen.contains(&n.key)).count()
        } else {
            0
        }
    }
}
fn invalidate() {
    unsafe {
        for b in bars() {
            InvalidateRect(b.hwnd, null(), 0);
        }
        if let Some((h, Item::Bell)) = popup() {
            InvalidateRect(h, null(), 0);
        }
    }
}
pub fn changed() {
    let Some(view) = MAIL.lock().unwrap().take() else {
        return;
    };
    let open = matches!(popup(), Some((_, Item::Bell)));
    if CENTER.with_borrow_mut(|c| {
        if c.view == view {
            return false;
        }
        c.view = view;
        if open {
            c.mark()
        }
        c.targets.clear();
        true
    }) {
        invalidate()
    }
}
pub fn opened() {
    CENTER.with_borrow_mut(|c| {
        c.hover = None;
        c.offset = 0;
        c.confirm = None;
        c.targets.clear();
        c.mark()
    });
    invalidate();
    refresh()
}
pub fn scroll(delta: i32) {
    if exiting() {
        return;
    }
    CENTER.with_borrow_mut(|c| {
        c.offset = (c.offset + delta).clamp(0, c.limit);
        c.hover = None;
        c.targets.clear()
    });
    invalidate()
}
pub unsafe fn mouse(h: HWND, l: Option<LPARAM>) {
    if exiting() {
        return;
    }
    let changed = CENTER.with_borrow_mut(|c| {
        let next = l.and_then(|l| {
            let point = POINT {
                x: l as i16 as i32,
                y: (l >> 16) as i16 as i32,
            };
            c.targets
                .iter()
                .find(|(r, _)| PtInRect(r, point) != 0)
                .map(|(_, a)| a.clone())
        });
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
pub unsafe fn click(l: LPARAM) {
    let p = POINT {
        x: l as i16 as i32,
        y: (l >> 16) as i16 as i32,
    };
    let a = CENTER.with_borrow(|c| {
        c.targets
            .iter()
            .find(|(r, _)| PtInRect(r, p) != 0)
            .map(|(_, a)| a.clone())
    });
    match a {
        Some(Action::Refresh) => refresh(),
        Some(Action::Settings) => shell("ms-settings:privacy-notifications"),
        Some(Action::Permission) => {
            let root = ROOT.get() as isize;
            if Listener::Current()
                .and_then(|l| l.RequestAccessAsync())
                .and_then(|op| op.when(move |_| post(root, WAKE)))
                .is_err()
            {
                shell("ms-settings:privacy-notifications")
            }
        }
        Some(Action::Remove(key)) => dismiss(vec![key]),
        Some(Action::Clear) => CENTER.with_borrow_mut(|c| {
            if let State::Ready(list) = &c.view.state {
                c.confirm = Some(list.iter().map(|n| n.key).collect())
            }
        }),
        Some(Action::Confirm) => {
            if let Some(keys) = CENTER.with_borrow_mut(|c| c.confirm.take()) {
                dismiss(keys)
            }
        }
        Some(Action::Cancel) => CENTER.with_borrow_mut(|c| c.confirm = None),
        None => return,
    }
    invalidate();
}
#[cfg(test)]
mod tests {
    use super::*;
    fn item(id: u32, t: i64, app: &str) -> Notice {
        Notice {
            key: (id, t),
            app: app.into(),
            ..Default::default()
        }
    }
    #[test]
    fn groups_update_in_place() {
        let items = grouped(vec![
            item(1, 1, "A"),
            item(2, 2, "B"),
            item(3, 3, "A"),
            item(2, 4, "B"),
        ]);
        assert_eq!(
            items.iter().map(|n| n.key).collect::<Vec<_>>(),
            [(2, 4), (3, 3), (1, 1)]
        );
    }
    #[test]
    fn seen_is_session_local() {
        let mut c = Center::default();
        c.view.state = State::Ready(vec![item(1, 1, "A")]);
        assert_eq!(c.count(), 1);
        c.mark();
        assert_eq!(c.count(), 0);
        c.view.state = State::Ready(vec![item(1, 2, "A")]);
        assert_eq!(c.count(), 1);
    }
}

#[test]
#[ignore = "Needs a Windows session with notifications and listener access"]
fn live_logos() {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED).unwrap() };
    let mut logos = Logos::new();
    let view = snapshot(&Listener::Current().unwrap(), vec![], &mut logos).unwrap();
    unsafe { RoUninitialize() };
    let State::Ready(items) = view.state else {
        panic!("No permission")
    };
    let loaded = logos.values().flatten().count();
    println!(
        "App logos: {loaded}/{}; messages with logos: {}/{}",
        logos.len(),
        items.iter().filter(|n| n.logo.is_some()).count(),
        items.len()
    );
    assert!(loaded > 0);
    CENTER.with_borrow_mut(|c| c.view.state = State::Ready(items));
    unsafe {
        render::measure_inbox();
    }
}

#[test]
#[ignore = "Creates a temporary native test popup with a disconnected notification worker"]
fn synthetic_dismissals() {
    unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: w!("Windbar.TestDismiss"),
            ..Default::default()
        };
        assert_ne!(RegisterClassW(&wc), 0);
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            wc.lpszClassName,
            w!("Windbar Test"),
            WS_POPUP,
            20,
            100,
            376,
            514,
            null_mut(),
            null_mut(),
            wc.hInstance,
            null(),
        );
        assert!(!hwnd.is_null());
        // Consume removal commands in this test only. Never start the WinRT worker.
        let (tx, rx) = mpsc::channel();
        TX.replace(Some(tx));
        POP.replace(Some(Popup {
            hwnd,
            item: Item::Bell,
            start: Instant::now(),
            slide: 0,
            pace: None,
            duration_ms: 220,
            closing: false,
            phase: 1.,
        }));
        CENTER.with_borrow_mut(|c| {
            c.view.state = State::Ready(
                (1..=3)
                    .map(|id| Notice {
                        app: "Example".into(),
                        key: (id, 1),
                        title: "Test".into(),
                        ..Default::default()
                    })
                    .collect(),
            );
        });
        SetWindowPos(
            hwnd,
            HWND_TOP,
            20,
            100,
            px(376, GetDpiForWindow(hwnd)),
            px(514, GetDpiForWindow(hwnd)),
            SWP_SHOWWINDOW | SWP_NOACTIVATE,
        );
        let press = |match_action: fn(&Action) -> bool| {
            InvalidateRect(hwnd, null(), 0);
            UpdateWindow(hwnd);
            let r =
                CENTER.with_borrow(|c| c.targets.iter().find(|(_, a)| match_action(a)).unwrap().0);
            SendMessageW(
                hwnd,
                WM_LBUTTONUP,
                0,
                ((r.left + r.right) / 2 + (((r.top + r.bottom) / 2) << 16)) as isize,
            );
        };
        for all in [false, true] {
            if all {
                press(|a| matches!(a, Action::Clear));
                assert!(rx.try_recv().is_err());
                press(|a| matches!(a, Action::Confirm));
            } else {
                press(|a| matches!(a, Action::Remove(_)));
            }
            let Command::Remove(keys) = rx.try_recv().unwrap() else {
                panic!("wrong command")
            };
            assert_eq!(keys.len(), if all { 2 } else { 1 });
            assert!(exiting());
            let start = Instant::now();
            let mut frames = 0;
            while exiting() && start.elapsed() < Duration::from_secs(2) {
                let mut msg = MSG::default();
                if PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE) != 0 {
                    if msg.message == SLIDE_FRAME {
                        frames += 1;
                    }
                    DispatchMessageW(&msg);
                } else {
                    MsgWaitForMultipleObjects(0, null(), 0, 30, QS_ALLINPUT);
                }
            }
            println!("all={all} frames={frames} elapsed={:?}", start.elapsed());
            assert!(!exiting() && frames >= 2);
        }
        close_popup();
        UnregisterClassW(wc.lpszClassName, wc.hInstance);
    }
}
