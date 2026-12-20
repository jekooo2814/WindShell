//! Optional Control Center 3 adapter. Never write EC, fan tables or GPU controls.
use super::*;
use windows::Win32::{
    System::{Com::*, Variant::VARIANT},
    UI::Accessibility::*,
};
use windows_sys::Win32::{
    Storage::Packaging::Appx::*,
    System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
};
const FAMILY: &str = "ControlCenter3_wrbgcf7aesyd8";
pub fn installed() -> bool {
    let (mut count, mut size) = (0, 0);
    let code = unsafe {
        GetPackagesByPackageFamily(
            wide(FAMILY).as_ptr(),
            &mut count,
            null_mut(),
            &mut size,
            null_mut(),
        )
    };
    code == ERROR_INSUFFICIENT_BUFFER && count > 0
}
#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Lighting,
    Modes,
    Profile(&'static str),
}

unsafe fn belongs(e: &IUIAutomationElement) -> bool {
    let Ok(pid) = e.CurrentProcessId() else {
        return false;
    };
    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid as u32);
    if process.is_null() {
        return false;
    }
    let mut buffer = [0; 128];
    let mut len = 128;
    let code = GetPackageFamilyName(process, &mut len, buffer.as_mut_ptr());
    CloseHandle(process);
    code == ERROR_SUCCESS
        && len > 1
        && String::from_utf16_lossy(&buffer[..len as usize - 1]) == FAMILY
}

struct Window<'a> {
    api: &'a IUIAutomation,
    h: HWND,
    root: IUIAutomationElement,
}
impl Window<'_> {
    unsafe fn find(&self, key: UIA_PROPERTY_ID, value: &str) -> Option<IUIAutomationElement> {
        let c = self
            .api
            .CreatePropertyCondition(key, &VARIANT::from(value))
            .ok()?;
        self.root.FindFirst(TreeScope_Descendants, &c).ok()
    }
    unsafe fn id(&self, s: &str) -> Option<IUIAutomationElement> {
        self.find(UIA_AutomationIdPropertyId, s)
    }
    unsafe fn text(&self, s: &str) -> Option<IUIAutomationElement> {
        self.find(UIA_NamePropertyId, s)
    }
    // The vendor uses plain images for preset checkboxes, with no Invoke pattern.
    // Require a labelled adjacent box, including when the heading repeats the active preset.
    unsafe fn preset(&self, name: &str) -> Option<IUIAutomationElement> {
        let walker = self.api.ControlViewWalker().ok()?;

        let title = self.text("Mode Selecting")?;

        if !belongs(&title) || self.id("ModeSelectings_NavViewItem").is_none() {
            return None;
        }
        let cond = self
            .api
            .CreatePropertyCondition(UIA_NamePropertyId, &VARIANT::from(name))
            .ok()?;
        let labels = self.root.FindAll(TreeScope_Descendants, &cond).ok()?;
        for i in 0..labels.Length().ok()? {
            let label = labels.GetElement(i).ok()?;
            let Ok(icon) = walker.GetPreviousSiblingElement(&label) else {
                continue;
            };
            let r = icon.CurrentBoundingRectangle().ok()?;
            let t = label.CurrentBoundingRectangle().ok()?;
            let w = r.right - r.left;

            if icon.CurrentControlType().ok()? == UIA_ImageControlTypeId
                && w > 0
                && w == r.bottom - r.top
                && (r.top - t.top).abs() < 4
                && (0..w).contains(&(t.left - r.right))
                && belongs(&icon)
            {
                return Some(icon);
            }
        }
        None
    }
    unsafe fn target(&self, e: &IUIAutomationElement) -> Option<POINT> {
        if !belongs(e)
            || e.CurrentIsOffscreen().ok()?.as_bool()
            || !e.CurrentIsEnabled().ok()?.as_bool()
        {
            return None;
        }
        let r = e.CurrentBoundingRectangle().ok()?;
        let p = POINT {
            x: r.left + ((r.right - r.left) / 2).min(30),
            y: (r.top + r.bottom) / 2,
        };
        let at = self
            .api
            .ElementFromPoint(windows::Win32::Foundation::POINT { x: p.x, y: p.y })
            .ok()?;
        if !self.api.CompareElements(e, &at).ok()?.as_bool()
            || GetForegroundWindow() != self.h
            || GetAncestor(WindowFromPoint(p), GA_ROOT) != self.h
        {
            return None;
        }
        Some(p)
    }
    unsafe fn click(&self, e: &IUIAutomationElement) -> Option<()> {
        let p = self.target(e)?;
        let mut old = POINT::default();
        if GetCursorPos(&mut old) == 0 || GetAsyncKeyState(VK_LBUTTON as i32) < 0 {
            return None;
        }
        let input = |dx, dy, flags| INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        };
        let mov = |pt: POINT| {
            let norm = |v: i32, axis, size| {
                (((v - GetSystemMetrics(axis)) as f64 + 0.5) * 65536.
                    / GetSystemMetrics(size).max(1) as f64) as i32
            };
            input(
                norm(pt.x, SM_XVIRTUALSCREEN, SM_CXVIRTUALSCREEN),
                norm(pt.y, SM_YVIRTUALSCREEN, SM_CYVIRTUALSCREEN),
                MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
            )
        };
        let batch = [
            mov(p),
            input(0, 0, MOUSEEVENTF_LEFTDOWN),
            input(0, 0, MOUSEEVENTF_LEFTUP),
            mov(old),
        ];
        if GetForegroundWindow() != self.h {
            return None;
        }
        (SendInput(4, batch.as_ptr(), size_of::<INPUT>() as i32) == 4).then_some(())
    }
}
unsafe fn navigate(page: Page) -> Option<()> {
    let a: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
    let mut home = false;
    let mut opened = false;
    let mut owner = None;
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(150));
        let h = GetForegroundWindow();
        if owner.is_some_and(|o| o != h) {
            return None;
        }
        let mut class = [0; 64];
        let n = GetClassNameW(h, class.as_mut_ptr(), 64);
        if String::from_utf16_lossy(&class[..n as usize]) != "ApplicationFrameWindow" {
            continue;
        }
        let root = a
            .ElementFromHandle(windows::Win32::Foundation::HWND(h))
            .ok()?;
        let win = Window { api: &a, h, root };
        let Some(bg) = win.id("backgroundImage") else {
            continue;
        };
        if !belongs(&bg) {
            continue;
        }
        owner = Some(h);
        if page != Page::Lighting {
            if let Some(nav) = win.id("ModeSelectings_NavViewItem") {
                if win.text("Office Mode").is_some() {
                    if let Page::Profile(name) = page {
                        let icon = win.preset(name)?;
                        win.click(&icon)?;
                    }
                    return Some(());
                }
                if !opened && belongs(&nav) {
                    nav.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                        .ok()?
                        .Invoke()
                        .ok()?;
                    opened = true;
                }
                continue;
            }
        } else if win.text("Keyboard Backlight").is_some() && win.id("MainGridView").is_none() {
            return Some(());
        }
        if win.id("MainGridView").is_some() {
            if !opened {
                let tile = win.text(if page == Page::Lighting {
                    "Light Settings"
                } else {
                    "Performance"
                })?;
                if tile.CurrentAutomationId().ok()? != "Title" {
                    return None;
                }
                win.click(&tile)?;
                opened = true;
                if page == Page::Lighting {
                    return Some(());
                }
                std::thread::sleep(Duration::from_millis(450));
            }
        } else if !home && !opened {
            let back = win.text("Home")?;
            win.click(&back)?;
            home = true;
            std::thread::sleep(Duration::from_millis(450));
        }
    }
    None
}
pub unsafe fn open(page: Page) {
    shell(&format!(r"shell:AppsFolder\{FAMILY}!App"));
    std::thread::spawn(move || {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() {
            navigate(page);
            CoUninitialize();
        }
    });
}
#[test]
#[ignore = "Read-only check with Control Center foreground on Mode Selecting"]
fn live_presets() {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        let a: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
        let h = GetForegroundWindow();
        let root = a
            .ElementFromHandle(windows::Win32::Foundation::HWND(h))
            .unwrap();
        let win = Window { api: &a, h, root };
        for name in ["Office Mode", "Balance Mode", "Turbo Mode"] {
            let icon = win.preset(name).expect(name);
            assert!(win.target(&icon).is_some(), "{name}");
        }
        drop(win);
        drop(a);
        CoUninitialize();
    }
}
#[test]
#[ignore = "Navigate between vendor pages without changing settings"]
fn live_navigation() {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        navigate(Page::Lighting).expect("Light Settings");
        std::thread::sleep(Duration::from_millis(800));
        navigate(Page::Modes).expect("Performance");
        CoUninitialize();
    }
}
