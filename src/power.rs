use super::*;
use windows::{
    core::{Result, BSTR, PCWSTR},
    Devices::{Enumeration::DeviceInformation, Lights::LampArray},
    Win32::System::{Com::*, Variant::VARIANT, WinRT::*, Wmi::*},
};

pub const UPDATED: u32 = WM_APP + 11;
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct State {
    pub brightness: Option<u8>,
    pub lighting: bool,
    pub center: bool,
    pub failed: bool,
}
impl State {
    pub fn height(self) -> i32 {
        276 + 44 * i32::from(self.lighting) + 130 * i32::from(self.center)
    }
}
pub enum Command {
    Refresh,
    Set(u8),
    Stop,
}
static LATEST: Mutex<Option<State>> = Mutex::new(None);

fn lighting() -> Result<bool> {
    let selector = LampArray::GetDeviceSelector()?;
    Ok(DeviceInformation::FindAllAsyncAqsFilter(&selector)?
        .join()?
        .Size()?
        > 0)
}
unsafe fn connect() -> Result<IWbemServices> {
    connect_namespace(r"ROOT\WMI")
}
pub(super) unsafe fn connect_namespace(namespace: &str) -> Result<IWbemServices> {
    let loc: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
    let empty = BSTR::new();
    let service = loc.ConnectServer(
        &BSTR::from(namespace),
        &empty,
        &empty,
        &empty,
        0,
        &empty,
        None,
    )?;
    // WMI needs caller impersonation for local ROOT\WMI queries.
    CoSetProxyBlanket(
        &service,
        10,
        0,
        None,
        RPC_C_AUTHN_LEVEL_CALL,
        RPC_C_IMP_LEVEL_IMPERSONATE,
        None,
        EOAC_NONE,
    )?;
    Ok(service)
}
pub(super) unsafe fn property(obj: &IWbemClassObject, key: PCWSTR) -> Result<VARIANT> {
    let mut val = VARIANT::default();
    obj.Get(key, 0, &mut val, None, None)?;
    Ok(val)
}
unsafe fn monitor(s: &IWbemServices, class: &str) -> Result<IWbemClassObject> {
    let query = format!("SELECT * FROM {class} WHERE Active=TRUE");
    let rows = s.ExecQuery(
        &"WQL".into(),
        &BSTR::from(query.as_str()),
        WBEM_FLAG_FORWARD_ONLY,
        None,
    )?;
    let mut obj = [None];
    let mut count = 0;
    rows.Next(1200, &mut obj, &mut count).ok()?;
    obj[0].take().ok_or_else(windows::core::Error::empty)
}
unsafe fn brightness(s: &IWbemServices) -> Result<u8> {
    let value = u32::try_from(&property(
        &monitor(s, "WmiMonitorBrightness")?,
        windows::core::w!("CurrentBrightness"),
    )?)?;
    Ok(value.min(100) as u8)
}
unsafe fn set_brightness(s: &IWbemServices, v: u8) -> Result<()> {
    let obj = monitor(s, "WmiMonitorBrightnessMethods")?;
    let path = BSTR::try_from(&property(&obj, windows::core::w!("__PATH"))?)?;
    let flags = WBEM_GENERIC_FLAG_TYPE(0);
    let mut class = None;
    s.GetObject(
        &"WmiMonitorBrightnessMethods".into(),
        flags,
        None,
        Some(&mut class),
        None,
    )?;
    let mut signature = None;
    class.ok_or_else(windows::core::Error::empty)?.GetMethod(
        windows::core::w!("WmiSetBrightness"),
        0,
        &mut signature,
        null_mut(),
    )?;
    let input = signature
        .ok_or_else(windows::core::Error::empty)?
        .SpawnInstance(0)?;
    input.Put(windows::core::w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
    input.Put(
        windows::core::w!("Brightness"),
        0,
        &VARIANT::from(v.min(100)),
        0,
    )?;
    // Some WMI providers return no ReturnValue. Verify the actual level instead.
    s.ExecMethod(
        &path,
        &"WmiSetBrightness".into(),
        flags,
        None,
        &input,
        None,
        None,
    )
}
impl State {
    fn record_level(&mut self, reading: Option<u8>, requested: Option<u8>) {
        self.failed = reading.is_none()
            || requested.is_some_and(|v| Some(v) != reading && reading == self.brightness);
        if reading.is_some() {
            self.brightness = reading;
        }
    }
}
pub fn start(root: isize) -> (mpsc::Sender<Command>, std::thread::JoinHandle<()>) {
    let (tx, rx) = mpsc::channel();
    let thread = std::thread::spawn(move || unsafe {
        if RoInitialize(RO_INIT_MULTITHREADED).is_err() {
            return;
        }
        let mut state = State::default();
        while let Ok(cmd) = rx.recv() {
            if matches!(cmd, Command::Stop) {
                break;
            }
            if matches!(cmd, Command::Refresh) {
                state.center = control_center::installed();
                state.lighting = lighting().unwrap_or(false);
            }
            let svc = connect().ok();
            let requested = match cmd {
                Command::Set(v) => Some(v),
                _ => None,
            };
            let read = || svc.as_ref().and_then(|s| brightness(s).ok());
            let mut level = if let (Some(s), Some(v)) = (&svc, requested) {
                let accepted = set_brightness(s, v).is_ok();
                let mut level = read();
                // Give the display driver time to publish a change after the write.
                if accepted && level != Some(v) {
                    for ms in [50, 120] {
                        std::thread::sleep(Duration::from_millis(ms));
                        level = read();
                        if level == Some(v) {
                            break;
                        }
                    }
                }
                level
            } else {
                read()
            };
            if level.is_none() && requested.is_none() {
                level = read();
            }
            state.record_level(level, requested);
            *LATEST.lock().unwrap() = Some(state);
            PostMessageW(root as HWND, UPDATED, 0, 0);
        }
        RoUninitialize();
    });
    (tx, thread)
}
pub unsafe fn changed() {
    let Some(state) = LATEST.lock().unwrap().take() else {
        return;
    };
    quick::MODEL.with_borrow_mut(|m| m.power_state = state);
    if let Some((h, Item::Battery)) = popup() {
        InvalidateRect(h, null(), 0);
    }
}
#[test]
#[ignore]
fn live_power() {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED).unwrap();
        let svc = connect().unwrap();
        let level = brightness(&svc).unwrap();
        let device = monitor(&svc, "WmiMonitorBrightnessMethods").unwrap();
        assert!(
            !BSTR::try_from(&property(&device, windows::core::w!("__PATH")).unwrap())
                .unwrap()
                .is_empty()
        );
        eprintln!(
            "screen={level} lighting={:?} center={:?}",
            lighting(),
            control_center::installed()
        );
        drop((device, svc));
        RoUninitialize();
    }
}
#[test]
#[ignore = "Reapply the current brightness on a Windows laptop"]
fn live_brightness_write() {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED).unwrap();
        let svc = connect().unwrap();
        let level = brightness(&svc).unwrap();
        let result = set_brightness(&svc, level);
        let after = brightness(&svc).unwrap();
        eprintln!("brightness {level} -> {after}: {result:?}");
        drop(svc);
        RoUninitialize();
        result.unwrap();
        assert_eq!(after, level);
    }
}
#[test]
fn keep_slider_on_driver_error() {
    let mut state = State::default();
    state.record_level(Some(70), None);
    state.record_level(None, Some(50));
    assert!(state.failed);
    assert_eq!(state.brightness, Some(70));
    state.record_level(Some(70), Some(50));
    assert!(state.failed);
    state.record_level(Some(50), Some(50));
    assert_eq!(state.brightness, Some(50));
    assert!(!state.failed);
}
