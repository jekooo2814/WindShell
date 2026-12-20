//! Timeline for the Store player that omits its timeline from SMTC.
//! UI Automation objects stay on the media worker.
use super::*;
use windows::Win32::{
    System::{Com::*, Variant::VARIANT},
    UI::Accessibility::*,
};
use windows_sys::Win32::{
    Storage::Packaging::Appx::GetApplicationUserModelId,
    System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
};
const APP: &str = "A025C540.Yandex.Music_vfvw9svesycw6!App";
fn duration(text: &str) -> Option<i64> {
    let parts: Vec<_> = text.trim().split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    let mut seconds = 0i64;
    for (i, p) in parts.iter().enumerate() {
        let n = p.parse::<u32>().ok()?;
        if i > 0 && n >= 60 {
            return None;
        }
        seconds = seconds * 60 + i64::from(n);
    }
    (seconds > 0)
        .then(|| seconds.checked_mul(10_000_000))
        .flatten()
}
unsafe fn window() -> Option<HWND> {
    find_core(null_mut()).or_else(|| {
        let class = wide("ApplicationFrameWindow");
        let mut frame = null_mut();
        loop {
            frame = FindWindowExW(null_mut(), frame, class.as_ptr(), null());
            if frame.is_null() {
                return None;
            }
            if let Some(h) = find_core(frame) {
                return Some(h);
            }
        }
    })
}
unsafe fn find_core(parent: HWND) -> Option<HWND> {
    let mut h = null_mut();
    let class = wide("Windows.UI.Core.CoreWindow");
    loop {
        h = FindWindowExW(parent, h, class.as_ptr(), null());
        if h.is_null() {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            continue;
        }
        let mut buf = [0; 256];
        let mut len = 256;
        let code = GetApplicationUserModelId(process, &mut len, buf.as_mut_ptr());
        CloseHandle(process);
        if code == ERROR_SUCCESS
            && len > 1
            && String::from_utf16_lossy(&buf[..len as usize - 1]) == APP
        {
            return Some(h);
        }
    }
}
pub(super) struct Player {
    title: IUIAutomationElement,
    length: IUIAutomationElement,
    slider: IUIAutomationRangeValuePattern,
    equalizer: Option<IUIAutomationElement>,
    repeat: Option<IUIAutomationTogglePattern>,
    shuffle: Option<IUIAutomationTogglePattern>,
}
impl Player {
    unsafe fn connect() -> Option<Self> {
        let h = window()?;
        let api: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let root = api
            .ElementFromHandle(windows::Win32::Foundation::HWND(h))
            .ok()?;
        let condition = api
            .CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from("Slider"))
            .ok()?;
        let element = root.FindFirst(TreeScope_Descendants, &condition).ok()?;
        let walker = api.ControlViewWalker().ok()?;
        // The transport buttons precede the timeline in the player's control view.
        let mut equalizer = None;
        let mut sibling = element.clone();
        let (mut title, mut repeat, mut shuffle) = (None, None, None);
        for _ in 0..28 {
            let Ok(prev) = walker.GetPreviousSiblingElement(&sibling) else {
                break;
            };
            sibling = prev;
            let toggle = || {
                sibling
                    .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                    .ok()
            };
            let id = sibling.CurrentAutomationId().ok()?.to_string();
            if id.is_empty()
                && sibling
                    .CurrentName()
                    .is_ok_and(|s| s == "Эквалайзер" || s == "Equalizer")
            {
                equalizer = Some(sibling.clone());
            }
            match id.as_str() {
                "EqualizerButton" | "EqualizerToggle" => equalizer = Some(sibling.clone()),
                "TitleButton" => title = Some(sibling.clone()),
                "Repeat" => repeat = toggle(),
                "Shuffle" => shuffle = toggle(),
                "PreviousButton" => break,
                _ => {}
            }
        }
        let time = walker.GetNextSiblingElement(&element).ok()?;
        if time.CurrentAutomationId().ok()? != "Time" {
            return None;
        }
        let length = walker.GetNextSiblingElement(&time).ok()?;
        let slider = element
            .GetCurrentPatternAs::<IUIAutomationRangeValuePattern>(UIA_RangeValuePatternId)
            .ok()?;
        if slider.CurrentMinimum().ok()? != 0. || slider.CurrentMaximum().ok()? != 100. {
            return None;
        }
        Some(Self {
            equalizer,
            title: title?,
            length,
            slider,
            repeat,
            shuffle,
        })
    }
    unsafe fn eq_button(&self) -> Option<IUIAutomationInvokePattern> {
        let e = self.equalizer.as_ref()?;
        if !e.CurrentIsEnabled().ok()?.as_bool() || e.CurrentIsOffscreen().ok()?.as_bool() {
            return None;
        }
        e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
            .ok()
    }
    unsafe fn matches(&self, t: &Track) -> bool {
        self.title
            .CurrentName()
            .is_ok_and(|s| s.to_string().trim() == t.title.trim())
    }
    unsafe fn update(&self, t: &mut Track) -> Option<()> {
        if !self.matches(t) {
            return None;
        }
        let total = duration(&self.length.CurrentName().ok()?.to_string())?;
        let percent = self.slider.CurrentValue().ok()?;
        if !(0.0..=100.0).contains(&percent) {
            return None;
        }
        t.duration = total;
        t.position = (total as f64 * percent / 100.).round() as i64;
        t.stamp = now();
        // RangeValue.SetValue only moves the thumb until the next playback tick.
        // Never activate the player or inject input to work around that.
        t.seek = false;
        t.equalizer = self.eq_button().is_some();
        t.shuffle = self
            .shuffle
            .as_ref()
            .and_then(|b| b.CurrentToggleState().ok())
            .map(|s| s == ToggleState_On);
        t.repeat = self
            .repeat
            .as_ref()
            .and_then(|b| b.CurrentToggleState().ok())
            .map(|s| match s {
                state if state == ToggleState_On => RepeatMode::List,
                state if state == ToggleState_Indeterminate => RepeatMode::Track,
                _ => RepeatMode::None,
            });
        Some(())
    }
    pub(super) fn press(&self, t: &Track, c: Control) -> bool {
        unsafe {
            if !matches!(c, Control::Repeat | Control::Shuffle | Control::Equalizer)
                || !self.matches(t)
            {
                return false;
            }
            match c {
                Control::Equalizer => self.eq_button().is_some_and(|b| b.Invoke().is_ok()),
                Control::Repeat => self.repeat.as_ref().is_some_and(|b| b.Toggle().is_ok()),
                Control::Shuffle => self.shuffle.as_ref().is_some_and(|b| b.Toggle().is_ok()),
                _ => false,
            }
        }
    }
}
pub(super) fn supplement(cache: &mut Option<Player>, session: &Session, t: &mut Track) {
    if t.duration > 0 || !session.SourceAppUserModelId().is_ok_and(|id| id == APP) {
        *cache = None;
        return;
    }
    unsafe {
        if cache.is_none() {
            *cache = Player::connect();
        }
        if cache.as_ref().and_then(|p| p.update(t)).is_none() {
            *cache = None;
        }
    }
}
#[test]
fn parse_time() {
    assert_eq!(duration("2:29"), Some(1_490_000_000));
    assert_eq!(duration("1:00:01"), Some(36_010_000_000));
    for v in ["0:00", "3:71", "live", ""] {
        assert_eq!(duration(v), None);
    }
}
#[test]
#[ignore = "Read player timeline through UI Automation"]
fn live_timeline() {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED).unwrap();
    }
    let manager = Manager::RequestAsync().unwrap().join().unwrap();
    let session = manager
        .GetSessions()
        .unwrap()
        .into_iter()
        .find(|s| s.SourceAppUserModelId().is_ok_and(|v| v == APP))
        .unwrap();
    let mut t = read(&session, None, true).unwrap();
    let mut cache = None;
    supplement(&mut cache, &session, &mut t);
    eprintln!(
        "duration={} position={} playing={} seek={} repeat={} shuffle={}",
        t.duration,
        t.position,
        t.playing,
        t.seek,
        t.repeat.is_some(),
        t.shuffle.is_some()
    );
    assert!(t.duration > 0 && !t.seek);
    drop((cache, session, manager));
    unsafe {
        RoUninitialize();
    }
}
