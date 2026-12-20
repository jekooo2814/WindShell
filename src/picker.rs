use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
use windows::{
    core::{GUID, HSTRING},
    Devices::{
        Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice},
        Enumeration::{DeviceInformation, DevicePairingResultStatus},
    },
    Win32::System::WinRT::*,
};
use windows_sys::Win32::NetworkManagement::WiFi::*;
pub const CHANGED: u32 = WM_APP + 12;
#[derive(Clone, PartialEq)]
pub enum Target {
    Wifi {
        adapter: GUID,
        ssid: Vec<u8>,
        profile: Vec<u16>,
        secure: bool,
    },
    Audio(String),
    Peripheral(String, bool),
}
#[derive(Clone, PartialEq)]
pub struct Entry {
    pub target: Target,
    pub name: String,
    pub connected: bool,
    pub quality: u32,
}
impl Entry {
    pub fn system(&self) -> Option<&'static str> {
        match &self.target {
            Target::Wifi {
                profile,
                secure: true,
                ..
            } if profile.is_empty() && !self.connected => Some("ms-availablenetworks:"),
            Target::Peripheral(_, true) => Some("ms-settings:bluetooth"),
            _ => None,
        }
    }
}

struct Client(HANDLE);
impl Drop for Client {
    fn drop(&mut self) {
        unsafe {
            WlanCloseHandle(self.0, null());
        }
    }
}
impl Client {
    unsafe fn open() -> Result<Self, u32> {
        let mut h = null_mut();
        let code = WlanOpenHandle(2, null(), &mut 0, &mut h);
        if code != 0 {
            return Err(code);
        }
        Ok(Self(h))
    }
    unsafe fn list(&self, scan: bool) -> Result<Vec<Entry>, u32> {
        let mut interfaces = null_mut();
        let code = WlanEnumInterfaces(self.0, null(), &mut interfaces);
        if code != 0 {
            return Err(code);
        }
        let mut list = vec![];
        let mut error = 0;
        for i in 0..(*interfaces).dwNumberOfItems as usize {
            let adapter = std::ptr::addr_of!((*interfaces).InterfaceInfo)
                .cast::<WLAN_INTERFACE_INFO>()
                .add(i);
            let id = &(*adapter).InterfaceGuid;
            let mut rows = null_mut();
            let code = WlanGetAvailableNetworkList(self.0, id, 0, null(), &mut rows);
            if code != 0 {
                error = code;
                continue;
            }
            if scan {
                WlanScan(self.0, id, null(), null(), null());
            }
            for k in 0..(*rows).dwNumberOfItems as usize {
                let n = &*std::ptr::addr_of!((*rows).Network)
                    .cast::<WLAN_AVAILABLE_NETWORK>()
                    .add(k);
                let bytes = &n.dot11Ssid.ucSSID[..(n.dot11Ssid.uSSIDLength as usize).min(32)];
                if bytes.is_empty() || n.dot11BssType != dot11_BSS_type_infrastructure {
                    continue;
                }
                let profile = n
                    .strProfileName
                    .split(|c| *c == 0)
                    .next()
                    .unwrap_or_default()
                    .to_vec();
                list.push(Entry {
                    target: Target::Wifi {
                        adapter: std::ptr::read((id as *const windows_sys::core::GUID).cast()),
                        ssid: bytes.to_vec(),
                        profile,
                        secure: n.bSecurityEnabled != 0,
                    },
                    name: String::from_utf8_lossy(bytes).into_owned(),
                    connected: n.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
                    quality: n.wlanSignalQuality.min(100),
                });
            }
            WlanFreeMemory(rows.cast());
        }
        WlanFreeMemory(interfaces.cast());
        if list.is_empty() && error != 0 {
            return Err(error);
        }
        list.sort_by_key(|e| (!e.connected, 100 - e.quality));
        Ok(list)
    }
    unsafe fn change(&self, entry: &Entry) -> bool {
        let Target::Wifi {
            adapter,
            ssid,
            profile,
            secure,
        } = &entry.target
        else {
            return false;
        };
        let id = (adapter as *const GUID).cast();
        // Reject stale selections, especially if a different network is now active.
        if !self.list(false).is_ok_and(|rows| {
            rows.iter()
                .any(|e| e.target == entry.target && e.connected == entry.connected)
        }) {
            return false;
        }
        if entry.connected {
            return WlanDisconnect(self.0, id, null()) == 0;
        }
        let mut params = WLAN_CONNECTION_PARAMETERS {
            dot11BssType: dot11_BSS_type_infrastructure,
            ..Default::default()
        };
        let mut name = profile.clone();
        let mut raw = DOT11_SSID::default();
        if profile.is_empty() {
            if *secure {
                return false;
            }
            raw.uSSIDLength = ssid.len() as u32;
            raw.ucSSID[..ssid.len()].copy_from_slice(ssid);
            params.pDot11Ssid = &mut raw;
            params.wlanConnectionMode = wlan_connection_mode_discovery_unsecure;
        } else {
            name.push(0);
            params.strProfile = name.as_ptr();
            params.wlanConnectionMode = wlan_connection_mode_profile;
        }
        WlanConnect(self.0, id, &params, null()) == 0
    }
}
// Windows can assign a new profile name after connecting to an open network.
fn same_network(a: &Target, b: &Target) -> bool {
    matches!((a,b),(Target::Wifi{adapter:x,ssid:s,secure:u,..},Target::Wifi{adapter:y,ssid:t,secure:v,..}) if x==y && s==t && u==v)
}
fn bluetooth() -> Vec<Entry> {
    let mut list = audio::bluetooth_endpoints();
    let mut active = Vec::new();
    let connected = BluetoothConnectionStatus::Connected;
    for selector in [
        BluetoothDevice::GetDeviceSelectorFromConnectionStatus(connected),
        BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(connected),
    ]
    .into_iter()
    .flatten()
    {
        if let Ok(devices) =
            DeviceInformation::FindAllAsyncAqsFilter(&selector).and_then(|op| op.join())
        {
            active.extend(devices.into_iter().filter_map(|d| d.Id().ok()));
        }
    }
    {
        let paired = true;
        for selector in [
            BluetoothDevice::GetDeviceSelectorFromPairingState(paired),
            BluetoothLEDevice::GetDeviceSelectorFromPairingState(paired),
        ]
        .into_iter()
        .flatten()
        {
            let Ok(devices) =
                DeviceInformation::FindAllAsyncAqsFilter(&selector).and_then(|op| op.join())
            else {
                continue;
            };
            for d in devices {
                let (Ok(id), Ok(name)) = (d.Id(), d.Name()) else {
                    continue;
                };
                let name = name.to_string_lossy();
                if name.trim().is_empty()
                    || list
                        .iter()
                        .any(|e| matches!(&e.target, Target::Audio(_)) && e.name.contains(&name))
                {
                    continue;
                }

                list.push(Entry {
                    connected: active.contains(&id),
                    name,
                    quality: 0,
                    target: Target::Peripheral(id.to_string_lossy(), paired),
                });
            }
        }
    }
    list.sort_by_key(|e| {
        (
            !e.connected,
            matches!(e.target, Target::Peripheral(_, false)),
            e.name.clone(),
        )
    });
    list
}
fn discover(
    mut items: Vec<Entry>,
    alive: impl Fn() -> bool,
    send: impl Fn(Vec<Entry>, Notice, bool),
) {
    use windows::{Devices::Enumeration::DeviceWatcher, Foundation::TypedEventHandler};
    let (tx, rx) = mpsc::channel();
    let mut watchers = vec![];
    for selector in [
        BluetoothDevice::GetDeviceSelectorFromPairingState(false),
        BluetoothLEDevice::GetDeviceSelectorFromPairingState(false),
    ]
    .into_iter()
    .flatten()
    {
        let Ok(w) = DeviceInformation::CreateWatcherAqsFilter(&selector) else {
            continue;
        };
        let sink = tx.clone();
        let handler = TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(move |_, d| {
            if let Some(device) = d.as_ref() {
                if let (Ok(id), Ok(name)) = (device.Id(), device.Name()) {
                    if !name.is_empty()
                        && device.Pairing().and_then(|p| p.CanPair()).unwrap_or(false)
                    {
                        let _ = sink.send((id.to_string_lossy(), name.to_string_lossy()));
                    }
                }
            }
            Ok(())
        });
        if let Ok(token) = w.Added(&handler) {
            if w.Start().is_ok() {
                watchers.push((w, token))
            } else {
                let _ = w.RemoveAdded(token);
            }
        }
    }
    let started = Instant::now();
    while !watchers.is_empty() && alive() && started.elapsed() < Duration::from_secs(12) {
        if let Ok((id, name)) = rx.recv_timeout(Duration::from_millis(150)) {
            let target = Target::Peripheral(id, false);
            if !items.iter().any(|e| e.target == target) {
                items.push(Entry {
                    target,
                    name,
                    quality: 0,
                    connected: false,
                });
                send(items.clone(), Notice::Searching, false);
            }
        }
    }
    for (watcher, token) in watchers {
        let _ = watcher.Stop();
        let _ = watcher.RemoveAdded(token);
    }
    send(items, Notice::None, false);
}
fn pair(id: &str) -> bool {
    use windows::Devices::Enumeration::DeviceInformationKind;
    DeviceInformation::CreateFromIdAsyncWithKindAndAdditionalProperties(
        &HSTRING::from(id),
        None,
        DeviceInformationKind::AssociationEndpoint,
    )
    .and_then(|op| op.join())
    .and_then(|d| d.Pairing())
    .and_then(|p| p.PairAsync())
    .and_then(|op| op.join())
    .and_then(|r| r.Status())
    .is_ok_and(|s| {
        matches!(
            s,
            DevicePairingResultStatus::Paired | DevicePairingResultStatus::AlreadyPaired
        )
    })
}
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Notice {
    #[default]
    None,
    Searching,
    Waiting,
    Failed,
    Scanning,
    LocationRequired,
    Unavailable,
}
impl Notice {
    pub fn text(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Searching => crate::i18n::searching(),
            Self::Waiting => crate::i18n::please_wait(),
            Self::Failed => crate::i18n::connection_failed(),
            Self::Scanning => crate::i18n::scanning_for_networks(),
            Self::LocationRequired => crate::i18n::allow_location_access(),
            Self::Unavailable => crate::i18n::network_list_unavailable(),
        }
    }
}
#[derive(Default)]
pub struct Picker {
    pub bt: bool,
    pub items: Vec<Entry>,
    pub selected: Option<Target>,
    pub busy: bool,
    pub notice: Notice,
    pub first: usize,
    pub visible: usize,
}
static GENERATION: AtomicU64 = AtomicU64::new(0);
struct Reply {
    items: Vec<Entry>,
    notice: Notice,
    busy: bool,
}
static MAIL: Mutex<Option<(u64, Reply)>> = Mutex::new(None);
pub fn cancel() {
    GENERATION.fetch_add(1, Ordering::Relaxed);
}
impl Picker {
    pub fn request(&mut self, change: Option<Entry>) {
        let generation = GENERATION.fetch_add(1, Ordering::Relaxed) + 1;
        let root = ROOT.get() as isize;
        let bt = self.bt;
        self.busy = true;
        self.notice = if change.is_some() {
            Notice::Waiting
        } else {
            Notice::Searching
        };
        std::thread::spawn(move || unsafe {
            let alive = || GENERATION.load(Ordering::Relaxed) == generation;
            let send = |items, notice, busy| {
                let mut mail = MAIL.lock().unwrap();
                if alive() {
                    *mail = Some((
                        generation,
                        Reply {
                            items,
                            notice,
                            busy,
                        },
                    ));
                    PostMessageW(root as HWND, CHANGED, 0, 0);
                }
            };
            let init = RoInitialize(RO_INIT_MULTITHREADED).is_ok();
            if !alive() {
                if init {
                    RoUninitialize()
                }
                return;
            }
            if bt {
                let ok = change.as_ref().is_none_or(|e| match &e.target {
                    Target::Peripheral(id, false) => pair(id),
                    Target::Audio(id) => audio::bluetooth_change(id, e.connected),
                    _ => false,
                });
                if change.is_some() && ok {
                    std::thread::sleep(Duration::from_millis(1200));
                }
                let mut items = bluetooth();
                for _ in 0..5 {
                    if !ok
                        || !alive()
                        || !change.as_ref().is_some_and(|e| {
                            matches!(e.target, Target::Audio(_))
                                && items
                                    .iter()
                                    .any(|v| v.target == e.target && v.connected == e.connected)
                        })
                    {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(650));
                    items = bluetooth();
                }
                let failed = !ok
                    || change.is_some_and(|e| {
                        items
                            .iter()
                            .any(|v| v.target == e.target && v.connected == e.connected)
                    });
                if !failed && alive() {
                    send(items.clone(), Notice::Searching, false);
                    discover(items, alive, send);
                } else {
                    send(items, Notice::Failed, false)
                }
            } else {
                let result = Client::open().and_then(|client| {
                    if let Some(e) = change {
                        let ok = client.change(&e);
                        for _ in 0..16 {
                            if !alive() {
                                return Ok(());
                            }
                            if !ok {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(450));
                            let items = client.list(false)?;
                            if items
                                .iter()
                                .any(|v| same_network(&v.target, &e.target) && v.connected)
                                != e.connected
                            {
                                send(items, Notice::None, false);
                                return Ok(());
                            }
                        }
                        send(client.list(false)?, Notice::Failed, false);
                    } else {
                        send(client.list(true)?, Notice::Scanning, false);
                        std::thread::sleep(Duration::from_secs(3));
                        if alive() {
                            send(client.list(false)?, Notice::None, false)
                        }
                    }
                    Ok(())
                });
                if let Err(code) = result {
                    send(
                        vec![],
                        if code == ERROR_ACCESS_DENIED {
                            Notice::LocationRequired
                        } else {
                            Notice::Unavailable
                        },
                        false,
                    )
                }
            }
            if init {
                RoUninitialize()
            }
        });
    }
}
pub unsafe fn changed() {
    let Some((generation, reply)) = MAIL.lock().unwrap().take() else {
        return;
    };
    if GENERATION.load(Ordering::Relaxed) != generation {
        return;
    }
    if let Some((h, Item::Network)) = popup() {
        quick::MODEL.with_borrow_mut(|m| {
            if let Some(p) = m.picker.as_mut() {
                if p.selected.is_none() && p.items.is_empty() {
                    p.selected = reply
                        .items
                        .iter()
                        .find(|e| e.connected)
                        .map(|e| e.target.clone())
                }
                p.items = reply.items;
                p.busy = reply.busy;
                p.notice = reply.notice;
                m.hits.clear();
                m.hover = None;
            }
        });
        InvalidateRect(h, null(), 0);
    }
}
#[test]
#[ignore = "Read-only list of nearby networks and paired devices"]
fn live_picker() {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED).unwrap();
        let rows = Client::open().unwrap().list(false).unwrap();
        let devices = bluetooth();
        let started = Instant::now();
        discover(
            devices.clone(),
            || started.elapsed() < Duration::from_secs(2),
            |_, _, _| {},
        );
        eprintln!(
            "networks={} active={} bluetooth={} audio={}",
            rows.len(),
            rows.iter().filter(|v| v.connected).count(),
            devices.len(),
            devices
                .iter()
                .filter(|v| matches!(v.target, Target::Audio(_)))
                .count()
        );
        RoUninitialize();
    }
}
