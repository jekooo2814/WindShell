//! Use the Settings switch without changing automatic battery thresholds.
use super::*;
use windows::Win32::{
    System::{Com::*, Variant::VARIANT},
    UI::Accessibility::*,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};

unsafe fn settings_element(e: &IUIAutomationElement) -> bool {
    let Ok(pid) = e.CurrentProcessId() else {
        return false;
    };
    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid as u32);
    if process.is_null() {
        return false;
    }
    let mut buffer = [0u16; 512];
    let mut n = buffer.len() as u32;
    let ok = QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut n);
    CloseHandle(process);
    ok != 0
        && String::from_utf16_lossy(&buffer[..n as usize])
            .to_ascii_lowercase()
            .ends_with(r"\immersivecontrolpanel\systemsettings.exe")
}
unsafe fn control(a: &IUIAutomation, h: HWND) -> Option<IUIAutomationTogglePattern> {
    let root = a
        .ElementFromHandle(windows::Win32::Foundation::HWND(h))
        .ok()?;
    let find = |parent: &IUIAutomationElement, id: &str| {
        let cond = a
            .CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from(id))
            .ok()?;
        parent.FindFirst(TreeScope_Descendants, &cond).ok()
    };
    let label = find(
        &root,
        "SystemSettings_PowerAndBattery_EnergySaver_ValueTextBlock",
    )?;
    if !settings_element(&label) {
        return None;
    }
    let group = a.ControlViewWalker().ok()?.GetParentElement(&label).ok()?;
    let button = find(&group, "EntityItemButton")?;
    let exp: IUIAutomationExpandCollapsePattern = button
        .GetCurrentPatternAs(UIA_ExpandCollapsePatternId)
        .ok()?;
    if exp.CurrentExpandCollapseState().ok()? == ExpandCollapseState_Collapsed {
        if let Ok(scroll) =
            button.GetCurrentPatternAs::<IUIAutomationScrollItemPattern>(UIA_ScrollItemPatternId)
        {
            let _ = scroll.ScrollIntoView();
        }
        exp.Expand().ok()?;
        return None;
    }
    let switch = find(
        &group,
        "SystemSettings_PowerAndBattery_EnergySaverAlwaysOn_ToggleSwitch",
    )?;
    if !settings_element(&switch) || !switch.CurrentIsEnabled().ok()?.as_bool() {
        return None;
    }
    switch.GetCurrentPatternAs(UIA_TogglePatternId).ok()
}
unsafe fn switch(on: Option<bool>) -> bool {
    let Ok(a) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
    else {
        return false;
    };
    for _ in 0..24 {
        std::thread::sleep(Duration::from_millis(125));
        let mut h = null_mut();
        let toggle = loop {
            h = FindWindowExW(null_mut(), h, w!("ApplicationFrameWindow"), null());
            if h.is_null() {
                break None;
            }
            if (on.is_some() && GetForegroundWindow() != h)
                || IsWindowVisible(h) == 0
                || IsIconic(h) != 0
            {
                continue;
            }
            if let Some(t) = control(&a, h) {
                break Some(t);
            }
        };
        let Some(toggle) = toggle else { continue };
        let Ok(current) = toggle.CurrentToggleState() else {
            return false;
        };
        let Some(desired) = on else { return true };
        if GetForegroundWindow() != h {
            return false;
        }
        if current
            == if desired {
                ToggleState_On
            } else {
                ToggleState_Off
            }
        {
            return true;
        }
        return toggle.Toggle().is_ok();
    }
    false
}
pub unsafe fn set(on: bool) {
    shell("ms-settings:batterysaver");
    std::thread::spawn(move || {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() {
            // On older builds the user can still use the opened Settings page.
            switch(Some(on));
            CoUninitialize();
        }
    });
}
#[test]
#[ignore]
fn live_saver_read_only() {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        assert!(switch(None));
        CoUninitialize();
    }
}
