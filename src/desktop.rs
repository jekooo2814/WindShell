//! Explorer's merged desktop namespace, including public, redirected and virtual items.
use super::*;
use std::sync::Arc;
use windows::Win32::{
    System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED},
    UI::Shell as sh,
};

pub const READY: u32 = WM_APP + 24;
pub const HOTKEY: i32 = 37;
pub const REFRESH: usize = 37;
thread_local! {
    static HIDDEN:Cell<HWND>=const{Cell::new(null_mut())};
    static REQUEST:RefCell<Option<mpsc::SyncSender<()>>>=const{RefCell::new(None)};
    static SHORTCUT:Cell<&'static str>=const{Cell::new("")};
}
type Items = Vec<Arc<Entry>>;
static MAIL: Mutex<Option<Items>> = Mutex::new(None);
pub struct Entry {
    pub name: String,
    pub key: String,
    pub id: Vec<u8>,
    pub icon: isize,
}
impl Drop for Entry {
    fn drop(&mut self) {
        if self.icon != 0 {
            unsafe {
                DeleteObject(self.icon as HBITMAP);
            }
        }
    }
}
unsafe fn enumerate(old: &Items) -> Option<Items> {
    use windows::{
        core::Interface,
        Win32::System::{
            Com::{CoCreateInstance, IServiceProvider, CLSCTX_LOCAL_SERVER},
            Variant::VARIANT,
        },
    };
    let shell: sh::IShellWindows =
        CoCreateInstance(&sh::ShellWindows, None, CLSCTX_LOCAL_SERVER).ok()?;
    let empty = VARIANT::default();
    let desktop = shell
        .FindWindowSW(
            &empty,
            &empty,
            sh::SWC_DESKTOP,
            &mut 0,
            sh::SWFO_NEEDDISPATCH,
        )
        .ok()?;
    let browser: sh::IShellBrowser = desktop
        .cast::<IServiceProvider>()
        .ok()?
        .QueryService(&sh::SID_STopLevelBrowser)
        .ok()?;
    let view = browser
        .QueryActiveShellView()
        .ok()?
        .cast::<sh::IFolderView>()
        .ok()?;
    let count = view.ItemCount(sh::SVGIO_ALLVIEW).ok()?;
    let mut items = Vec::new();
    for index in 0..count {
        let pidl = view.Item(index).ok()?;
        if pidl.is_null() {
            return None;
        }
        let id = std::slice::from_raw_parts(pidl.cast::<u8>(), sh::ILGetSize(Some(pidl)) as usize)
            .to_vec();
        let name = sh::SHGetNameFromIDList(pidl, sh::SIGDN_NORMALDISPLAY)
            .ok()
            .map(|s| {
                let text = s.to_string().unwrap_or_default();
                CoTaskMemFree(Some(s.0.cast()));
                text
            })
            .unwrap_or_default();
        if !name.is_empty() {
            if let Some(entry) = old.iter().find(|e| e.id == id && e.name == name) {
                items.push(entry.clone());
            } else {
                let icon = sh::SHCreateItemFromIDList::<sh::IShellItemImageFactory>(pidl)
                    .and_then(|f| {
                        f.GetImage(
                            windows::Win32::Foundation::SIZE { cx: 96, cy: 96 },
                            sh::SIIGBF_ICONONLY | sh::SIIGBF_SCALEUP,
                        )
                    })
                    .map_or(0, |h| h.0 as isize);
                items.push(Arc::new(Entry {
                    key: name.to_lowercase(),
                    name,
                    id,
                    icon,
                }));
            }
        }
        CoTaskMemFree(Some(pidl.cast()));
    }
    if items.len() != count as usize {
        return None;
    }
    items.sort_by(|a, b| a.key.cmp(&b.key).then_with(|| a.id.cmp(&b.id)));
    Some(items)
}
pub unsafe fn open(entry: &Entry) {
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_IDLIST,
        lpIDList: entry.id.as_ptr().cast_mut().cast(),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    if ShellExecuteExW(&mut info) == 0 && GetLastError() != ERROR_CANCELLED {
        refresh();
    }
}
unsafe fn icons() -> HWND {
    let mut parent = FindWindowW(w!("Progman"), null());
    let mut worker = null_mut();
    loop {
        if !parent.is_null() {
            let view = FindWindowExW(parent, null_mut(), w!("SHELLDLL_DefView"), null());
            if !view.is_null() {
                return FindWindowExW(view, null_mut(), w!("SysListView32"), null());
            }
        }
        worker = FindWindowExW(null_mut(), worker, w!("WorkerW"), null());
        if worker.is_null() {
            return null_mut();
        }
        parent = worker;
    }
}
const MARK: *const u16 = w!("Windbar.Desktop.Hidden");
pub unsafe fn hide_icons() {
    if std::env::args_os().any(|arg| arg == "--safe") {
        return;
    }
    let list = icons();
    // Do not change Explorer preferences or reveal icons hidden before startup.
    if !list.is_null() && IsWindowVisible(list) != 0 && ShowWindowAsync(list, SW_HIDE) != 0 {
        SetPropW(list, MARK, ROOT.get());
        HIDDEN.set(list);
    }
}
pub unsafe fn restore() {
    let list = HIDDEN.replace(null_mut());
    if !list.is_null() && list == icons() {
        RemovePropW(list, MARK);
        ShowWindowAsync(list, SW_SHOWNOACTIVATE);
    }
    REQUEST.take();
    UnregisterHotKey(ROOT.get(), HOTKEY);
}
pub fn shortcut() -> &'static str {
    SHORTCUT.get()
}
pub fn refresh() {
    REQUEST.with_borrow(|tx| {
        if let Some(tx) = tx {
            let _ = tx.try_send(());
        }
    });
}
pub unsafe fn ready() {
    let next = MAIL.lock().unwrap().take();
    if let Some(items) = next {
        render::launcher::update(items);
        hide_icons();
    }
}
pub unsafe fn start(h: HWND) {
    // Recover a list hidden by an earlier interrupted Windbar session.
    let list = icons();
    if !list.is_null() && !RemovePropW(list, MARK).is_null() {
        ShowWindowAsync(list, SW_SHOWNOACTIVATE);
    }
    for (key, label) in [(VK_D, "Ctrl + Alt + D"), (VK_SPACE, "Ctrl + Alt + Space")] {
        if RegisterHotKey(h, HOTKEY, MOD_NOREPEAT | MOD_CONTROL | MOD_ALT, key as u32) != 0 {
            SHORTCUT.set(label);
            break;
        }
    }
    let root = h as isize;
    let (tx, rx) = mpsc::sync_channel(1);
    REQUEST.replace(Some(tx));
    std::thread::spawn(move || {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            return;
        }
        let mut cache = Vec::new();
        while rx.recv().is_ok() {
            if let Some(next) = enumerate(&cache) {
                cache = next;
                *MAIL.lock().unwrap() = Some(cache.clone());
                PostMessageW(root as HWND, READY, 0, 0);
            }
        }
        CoUninitialize();
    });
    refresh();
}
#[test]
#[ignore = "Read-only shell desktop enumeration"]
fn live_desktop() {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap();
        let items = enumerate(&vec![]).unwrap();
        eprintln!(
            "desktop={} icons={} visible={}",
            items.len(),
            items.iter().filter(|e| e.icon != 0).count(),
            IsWindowVisible(icons())
        );
        assert!(items.iter().all(|e| !e.id.is_empty() && !e.name.is_empty()));
        CoUninitialize();
    }
}
