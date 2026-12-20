use super::quick::{publish, Update};
use std::{
    ptr::{null, null_mut},
    sync::mpsc::{self, Sender},
    time::Duration,
};
use windows::{
    core::GUID,
    Devices::{
        Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice},
        Enumeration::DeviceInformation,
        Radios::*,
    },
    Foundation::TypedEventHandler,
    Networking::Connectivity::*,
    Win32::System::WinRT::*,
};
use windows_sys::Win32::NetworkManagement::WiFi::*;
#[derive(Default, Clone, PartialEq)]
pub struct Network {
    pub kind: &'static str,
    pub name: String,
    pub online: bool,
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
    pub devices: Vec<String>,
    pub quality: Option<u32>,
    pub bars: Option<u8>,
    pub rates: Option<(u32, u32)>,
    pub failed: bool,
}
impl Network {
    pub fn label(&self) -> &'static str {
        match self.kind {
            "Offline" => crate::i18n::offline(),
            "Cellular" => crate::i18n::cellular(),
            "Network" => crate::i18n::network(),
            other => other,
        }
    }
}
pub enum Command {
    Refresh,
    Toggle(bool, bool),
    Denied,
    Stop,
}
#[derive(Default, Clone, Copy, PartialEq)]
pub struct Battery {
    pub percent: Option<u8>,
    pub plugged: bool,
    pub charging: bool,
    pub saver: bool,
    pub minutes: Option<u32>,
}
pub fn battery() -> Option<Battery> {
    use windows_sys::Win32::System::Power::*;
    let mut status = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut status) } == 0 || status.BatteryFlag & 128 != 0 {
        return None;
    }
    Some(Battery {
        percent: (status.BatteryLifePercent <= 100).then_some(status.BatteryLifePercent),
        plugged: status.ACLineStatus == 1,
        charging: status.BatteryFlag & 8 != 0,
        saver: status.SystemStatusFlag == 1,
        minutes: (status.BatteryLifeTime != u32::MAX).then_some(status.BatteryLifeTime / 60),
    })
}
// Prefix of WLAN_REALTIME_CONNECTION_QUALITY in wlanapi.h. No BSSID or location request.
#[repr(C)]
struct Quality {
    phy: u32,
    quality: u32,
    rx: u32,
    tx: u32,
}
fn quality(id: GUID) -> Option<(u32, u32, u32)> {
    unsafe {
        let mut version = 0;
        let mut handle = null_mut();
        if WlanOpenHandle(2, null(), &mut version, &mut handle) != 0 {
            return None;
        }
        let mut bytes = 0;
        let mut data = null_mut();
        const REALTIME_QUALITY: i32 = 19;
        let result = WlanQueryInterface(
            handle,
            (&id as *const GUID).cast(),
            REALTIME_QUALITY,
            null(),
            &mut bytes,
            &mut data,
            null_mut(),
        );
        let mut value = None;
        if result == 0 && !data.is_null() {
            if bytes as usize >= std::mem::size_of::<Quality>() {
                let q = &*data.cast::<Quality>();
                if q.quality <= 100 {
                    value = Some((q.quality, q.rx, q.tx))
                }
            }
            WlanFreeMemory(data);
        }
        WlanCloseHandle(handle, null());
        value
    }
}
fn signal(state: &mut Network, profile: &ConnectionProfile) {
    state.bars = profile
        .GetSignalBars()
        .and_then(|b| b.Value())
        .ok()
        .map(|n| n.min(5));
    state.quality = None;
    state.rates = None;
    if let Some((q, rx, tx)) = profile
        .NetworkAdapter()
        .and_then(|a| a.NetworkAdapterId())
        .ok()
        .and_then(quality)
    {
        state.quality = Some(q);
        state.rates = Some((rx, tx));
    }
}
fn connected() -> Vec<String> {
    let mut names = vec![];
    let status = BluetoothConnectionStatus::Connected;
    for selector in [
        BluetoothDevice::GetDeviceSelectorFromConnectionStatus(status),
        BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(status),
    ]
    .into_iter()
    .flatten()
    {
        if let Ok(devices) =
            DeviceInformation::FindAllAsyncAqsFilter(&selector).and_then(|op| op.join())
        {
            for d in devices {
                if let Ok(name) = d.Name() {
                    let s = name.to_string_lossy();
                    if !s.is_empty() && !names.contains(&s) {
                        names.push(s)
                    }
                }
            }
        }
    }
    names
}
fn read(radios: &[Radio], failed: bool) -> (Network, Option<ConnectionProfile>) {
    let mut s = Network {
        kind: "Offline",
        failed,
        ..Default::default()
    };
    for r in radios {
        let Ok(value) = r.State() else { continue };
        let on = value == RadioState::On;
        match r.Kind() {
            Ok(RadioKind::WiFi) => s.wifi = Some(on),
            Ok(RadioKind::Bluetooth) => s.bluetooth = Some(on),
            _ => {}
        }
    }
    if s.bluetooth == Some(true) {
        s.devices = connected()
    }
    let profile = NetworkInformation::GetInternetConnectionProfile()
        .ok()
        .or_else(|| {
            NetworkInformation::GetConnectionProfiles()
                .ok()?
                .into_iter()
                .find(|p| {
                    p.GetNetworkConnectivityLevel()
                        .is_ok_and(|v| v != NetworkConnectivityLevel::None)
                })
        });
    let Some(p) = profile else { return (s, None) };
    s.online = p.GetNetworkConnectivityLevel() == Ok(NetworkConnectivityLevel::InternetAccess);
    s.name = p
        .ProfileName()
        .map(|v| v.to_string_lossy())
        .unwrap_or_default();
    if p.IsWlanConnectionProfile().unwrap_or_default() {
        s.kind = "Wi-Fi";
        s.wifi = Some(true);
        signal(&mut s, &p);
        return (s, Some(p));
    }
    s.kind = match p.NetworkAdapter().and_then(|a| a.IanaInterfaceType()).ok() {
        Some(6) => "Ethernet",
        Some(243 | 244) => "Cellular",
        _ => "Network",
    };
    (s, None)
}
pub fn toggle(bt: bool, on: bool, tx: Sender<Command>) {
    let notify = tx.clone();
    if Radio::RequestAccessAsync()
        .and_then(|op| {
            op.when(move |access| {
                let _ = notify.send(if access == Ok(RadioAccessStatus::Allowed) {
                    Command::Toggle(bt, on)
                } else {
                    Command::Denied
                });
            })
        })
        .is_err()
    {
        let _ = tx.send(Command::Denied);
    }
}
fn run(tx: Sender<Command>, rx: mpsc::Receiver<Command>, root: isize) {
    let send = tx.clone();
    let network = NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(
        move |_| {
            let _ = send.send(Command::Refresh);
            Ok(())
        },
    ))
    .ok();
    let mut radios = Vec::new();
    let mut tokens = Vec::new();
    let mut failed;
    let mut cmd = Command::Refresh;
    loop {
        match cmd {
            Command::Stop => break,
            Command::Refresh => {
                for (radio, t) in tokens.drain(..) {
                    let radio: Radio = radio;
                    let _ = radio.RemoveStateChanged(t);
                }
                radios = Radio::GetRadiosAsync()
                    .and_then(|op| op.join())
                    .map(|r| r.into_iter().collect::<Vec<_>>())
                    .unwrap_or_default();
                for r in &radios {
                    let send = tx.clone();
                    if let Ok(t) = r.StateChanged(&TypedEventHandler::new(move |_, _| {
                        let _ = send.send(Command::Refresh);
                        Ok(())
                    })) {
                        tokens.push((r.clone(), t))
                    }
                }
                failed = false;
            }
            Command::Denied => failed = true,
            Command::Toggle(bt, on) => {
                let kind = if bt {
                    RadioKind::Bluetooth
                } else {
                    RadioKind::WiFi
                };
                failed = !radios.iter().filter(|r| r.Kind() == Ok(kind)).any(|r| {
                    r.SetStateAsync(if on { RadioState::On } else { RadioState::Off })
                        .and_then(|op| op.join())
                        == Ok(RadioAccessStatus::Allowed)
                });
            }
        }
        let (mut state, profile) = read(&radios, failed);
        loop {
            publish(root, Update::Network(state.clone()));
            if let Some(p) = &profile {
                match rx.recv_timeout(Duration::from_secs(5)) {
                    Ok(c) => {
                        cmd = c;
                        break;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => signal(&mut state, p),
                    Err(_) => return,
                }
            } else {
                cmd = rx.recv().unwrap_or(Command::Stop);
                break;
            }
        }
    }
    for (radio, t) in tokens {
        let _ = radio.RemoveStateChanged(t);
    }
    if let Some(t) = network {
        let _ = NetworkInformation::RemoveNetworkStatusChanged(t);
    }
}
pub fn start(root: isize) -> (Sender<Command>, std::thread::JoinHandle<()>) {
    let (tx, rx) = mpsc::channel();
    let send = tx.clone();
    let join = std::thread::spawn(move || unsafe {
        let initialized = RoInitialize(RO_INIT_MULTITHREADED).is_ok();
        run(send, rx, root);
        if initialized {
            RoUninitialize()
        }
    });
    (tx, join)
}
#[test]
#[ignore = "Read-only wireless and battery check"]
fn live_network() {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED).unwrap() };
    let radios = Radio::GetRadiosAsync()
        .and_then(|op| op.join())
        .map(|r| r.into_iter().collect::<Vec<_>>())
        .unwrap_or_default();
    let s = read(&radios, false).0;
    println!(
        "Radio count {}, link {}, signal quality {:?}, bars {:?}, battery {:?}",
        radios.len(),
        s.kind,
        s.quality,
        s.bars,
        battery().and_then(|b| b.percent)
    );
    drop(radios);
    unsafe { RoUninitialize() }
}
