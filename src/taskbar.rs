//! Optional Windows 11 taskbar appearance, independent of the Windbar appbar.
use super::*;
use std::os::windows::ffi::OsStrExt;
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
const STYLE: *const u16 = w!("Windbar.Taskbar.Style.1");
const STATUS: *const u16 = w!("Windbar.Taskbar.Status.1");
const CLIENT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/windbar-taskbar.dll"));
const CLASS: windows_sys::core::GUID =
    windows_sys::core::GUID::from_u128(0x0b345036_e68c_4ab7_81a9_4e5451aa32fb);
thread_local! {static ATTEMPT:Cell<u32>=const{Cell::new(0)};}

fn style(c: &Config) -> usize {
    c.taskbar_transparency as usize | ((c.taskbar_zoom as usize) << 8)
}
pub unsafe fn apply(c: &Config) {
    let h = ROOT.get();
    RemovePropW(h, STATUS);
    if style(c) == 0 {
        RemovePropW(h, STYLE);
        return;
    }
    SetPropW(h, STYLE, style(c) as HANDLE);
    // A previous Windbar instance may already have connected to this Explorer.
    SetTimer(h, TIMER, 800, None);
}
pub const TIMER: usize = 19;
pub unsafe fn start() {
    let h = ROOT.get();
    KillTimer(h, TIMER);
    if GetPropW(h, STYLE).is_null() || !GetPropW(h, STATUS).is_null() {
        return;
    }
    let mut pid = 0;
    let tray = FindWindowW(w!("Shell_TrayWnd"), null());
    GetWindowThreadProcessId(tray, &mut pid);
    let mut shell = 0;
    GetWindowThreadProcessId(GetShellWindow(), &mut shell);
    if pid == 0 || pid != shell || ATTEMPT.replace(pid) == pid {
        return;
    }
    std::thread::spawn(move || {
        if let Err(e) = connect(pid) {
            eprintln!("Taskbar: {e}");
        }
    });
}
pub fn status() -> &'static str {
    let c = config();
    if style(&c) == 0 {
        return "Сейчас используется оформление Windows";
    }
    let flags = unsafe { GetPropW(ROOT.get(), STATUS) } as usize;
    if flags == 0 {
        "Нет связи с панелью задач Windows"
    } else if c.taskbar_transparency > 0 && flags & 2 == 0 {
        "Фон панели недоступен в этой сборке Windows"
    } else if c.taskbar_zoom > 0 && flags & 4 == 0 {
        "Увеличение значков недоступно в этой сборке Windows"
    } else {
        "Оформление Windbar активно"
    }
}
fn connect(pid: u32) -> std::io::Result<()> {
    use std::{
        hash::{DefaultHasher, Hash, Hasher},
        io::{Error, Write},
    };
    let mut hash = DefaultHasher::new();
    CLIENT.hash(&mut hash);
    let path = std::env::current_exe()?
        .with_file_name(format!("windbar-taskbar-{:016x}.dll", hash.finish()));
    if !path.exists() {
        let mut file = std::fs::File::create_new(&path)?;
        file.write_all(CLIENT)?;
    }
    use std::os::windows::fs::OpenOptionsExt;
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&path)?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut file, &mut bytes)?;
    if bytes != CLIENT {
        return Err(Error::other("Unexpected taskbar module"));
    }
    let dll = path
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect::<Vec<_>>();
    unsafe {
        let xaml = w!("Windows.UI.Xaml.dll");
        let lib = LoadLibraryExW(xaml, null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if lib.is_null() {
            return Err(Error::last_os_error());
        }
        let proc = GetProcAddress(lib, windows_sys::core::s!("InitializeXamlDiagnosticsEx"))
            .ok_or_else(Error::last_os_error)?;
        type Init = unsafe extern "system" fn(
            *const u16,
            u32,
            *const u16,
            *const u16,
            windows_sys::core::GUID,
            *const u16,
        ) -> i32;
        let init = std::mem::transmute::<unsafe extern "system" fn() -> isize, Init>(proc);
        let mut result = 0;
        for n in 1..=64 {
            let endpoint = wide(&format!("VisualDiagConnection{n}"));
            result = init(endpoint.as_ptr(), pid, xaml, dll.as_ptr(), CLASS, null());
            if result >= 0 {
                return Ok(());
            }
            if result != 0x80070490u32 as i32 {
                break;
            }
        }
        Err(Error::other(format!("XAML diagnostics 0x{result:08x}")))
    }
}
