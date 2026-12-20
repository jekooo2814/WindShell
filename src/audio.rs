use std::{
    ptr::null,
    sync::mpsc::{self, Sender},
};
use windows::{
    core::*,
    Win32::{
        Foundation::PROPERTYKEY,
        Media::Audio::{Endpoints::*, *},
        System::{
            Com::{StructuredStorage::*, *},
            WinRT::*,
        },
    },
};

#[derive(Clone, Default, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
}
#[derive(Clone, Default, PartialEq)]
pub struct Channel {
    pub devices: Vec<Device>,
    pub current: String,
    pub level: Option<u8>,
    pub muted: bool,
}
#[derive(Clone, Default, PartialEq)]
pub struct Sound {
    pub channels: [Channel; 2],
    pub failed: bool,
}
pub enum Command {
    Refresh,
    Levels,
    Volume(usize, u8),
    Mute(usize),
    Select(usize, String),
    Stop,
}
#[implement(IMMNotificationClient, IAudioEndpointVolumeCallback)]
struct Listener(Sender<Command>);
impl Listener_Impl {
    fn wake(&self) -> Result<()> {
        let _ = self.0.send(Command::Refresh);
        Ok(())
    }
}
impl IMMNotificationClient_Impl for Listener_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.wake()
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        self.wake()
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        self.wake()
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        self.wake()
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        self.wake()
    }
}
impl IAudioEndpointVolumeCallback_Impl for Listener_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        let _ = self.0.send(Command::Levels);
        Ok(())
    }
}
unsafe fn identifier(d: &IMMDevice) -> Result<String> {
    let raw = d.GetId()?;
    let id = raw.to_string();
    CoTaskMemFree(Some(raw.0.cast()));
    Ok(id?)
}
unsafe fn device(d: IMMDevice) -> Result<Device> {
    let id = identifier(&d)?;
    let prop = PROPERTYKEY {
        fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
        pid: 14,
    };
    let mut value = d.OpenPropertyStore(STGM_READ)?.GetValue(&prop)?;
    let mut buf = [0u16; 512];
    let result = PropVariantToString(&value, &mut buf);
    let _ = PropVariantClear(&mut value);
    result?;
    Ok(Device {
        id,
        name: String::from_utf16_lossy(
            &buf[..buf.iter().position(|v| *v == 0).unwrap_or(buf.len())],
        ),
    })
}
// Windows has no documented MMDevice setter for the system default.
// Keep the optional IPolicyConfig ABI isolated and validate the endpoint before calling it.
#[repr(C)]
pub struct PolicyVtable {
    base: IUnknown_Vtbl,
    reserved: [usize; 10],
    set_default: unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, ERole) -> HRESULT,
}
windows_core::imp::define_interface!(Policy, PolicyVtable, 0xf8679f50_850a_41cf_9c72_430f290290c8);
unsafe fn policy() -> Result<Policy> {
    CoCreateInstance(
        &GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9),
        None,
        CLSCTX_INPROC_SERVER,
    )
}
unsafe fn select(channel: &Channel, id: &str) -> Result<()> {
    if !channel.devices.iter().any(|d| d.id == id) {
        return Err(windows::Win32::Foundation::E_INVALIDARG.into());
    }
    let p = policy()?;
    let text = HSTRING::from(id);
    for role in [eConsole, eMultimedia] {
        (p.vtable().set_default)(p.as_raw(), PCWSTR(text.as_ptr()), role).ok()?;
    }
    Ok(())
}
struct Control {
    volume: IAudioEndpointVolume,
    callback: IAudioEndpointVolumeCallback,
}
impl Drop for Control {
    fn drop(&mut self) {
        unsafe {
            let _ = self.volume.UnregisterControlChangeNotify(&self.callback);
        }
    }
}
unsafe fn load(
    api: &IMMDeviceEnumerator,
    flow: EDataFlow,
    cb: &IAudioEndpointVolumeCallback,
) -> (Channel, Option<Control>) {
    let mut c = Channel::default();
    if let Ok(devices) = api.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) {
        for i in 0..devices.GetCount().unwrap_or_default() {
            if let Ok(d) = devices.Item(i).and_then(|d| device(d)) {
                c.devices.push(d)
            }
        }
    }
    let Ok(d) = api.GetDefaultAudioEndpoint(flow, eMultimedia) else {
        return (c, None);
    };
    c.current = identifier(&d).unwrap_or_default();
    c.devices.sort_by_key(|device| device.id != c.current);
    let Ok(volume) = d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) else {
        return (c, None);
    };
    let _ = volume.RegisterControlChangeNotify(cb);
    (
        c,
        Some(Control {
            volume,
            callback: cb.clone(),
        }),
    )
}
unsafe fn read_levels(c: &mut Channel, ctrl: &Option<Control>) {
    if let Some(ctrl) = ctrl {
        c.level = ctrl
            .volume
            .GetMasterVolumeLevelScalar()
            .ok()
            .map(|v| (v * 100.).round() as u8);
        c.muted = ctrl.volume.GetMute().is_ok_and(|v| v.as_bool())
    }
}
unsafe fn run(tx: Sender<Command>, rx: mpsc::Receiver<Command>, root: isize) -> Result<()> {
    let api: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let listener: IMMNotificationClient = Listener(tx).into();
    let volume_cb = listener.cast::<IAudioEndpointVolumeCallback>()?;
    let _ = api.RegisterEndpointNotificationCallback(&listener);
    let mut controls = [None, None];
    let mut sound = Sound::default();
    let mut cmd = Command::Refresh;
    loop {
        match cmd {
            Command::Stop => break,
            Command::Refresh => {
                controls = [None, None];
                for (i, flow) in [eRender, eCapture].into_iter().enumerate() {
                    (sound.channels[i], controls[i]) = load(&api, flow, &volume_cb);
                }
            }
            Command::Levels => {}
            Command::Select(i, ref id) => {
                sound.failed = select(&sound.channels[i], id).is_err();
                cmd = Command::Refresh;
                continue;
            }
            Command::Volume(i, value) => {
                sound.failed = controls[i].as_ref().is_none_or(|v| {
                    v.volume
                        .SetMasterVolumeLevelScalar(value.min(100) as f32 / 100., null())
                        .is_err()
                })
            }
            Command::Mute(i) => {
                sound.failed = controls[i]
                    .as_ref()
                    .is_none_or(|v| v.volume.SetMute(!sound.channels[i].muted, null()).is_err())
            }
        }
        for (c, v) in sound.channels.iter_mut().zip(&controls) {
            read_levels(c, v)
        }
        super::quick::publish(root, super::quick::Update::Sound(sound.clone()));
        cmd = rx.recv().unwrap_or(Command::Stop);
    }
    let _ = api.UnregisterEndpointNotificationCallback(&listener);
    Ok(())
}
pub fn start(root: isize) -> (Sender<Command>, std::thread::JoinHandle<()>) {
    let (tx, rx) = mpsc::channel();
    let send = tx.clone();
    let join = std::thread::spawn(move || unsafe {
        let initialized = RoInitialize(RO_INIT_MULTITHREADED).is_ok();
        if run(send, rx, root).is_err() {
            super::quick::publish(
                root,
                super::quick::Update::Sound(Sound {
                    failed: true,
                    ..Default::default()
                }),
            );
        }
        if initialized {
            RoUninitialize()
        }
    });
    (tx, join)
}
#[test]
#[ignore = "Read-only endpoint check in a Windows desktop session"]
fn live_audio() {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED).unwrap();
        let api: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
        let listener: IAudioEndpointVolumeCallback = Listener(mpsc::channel().0).into();
        for flow in [eRender, eCapture] {
            let (mut c, ctrl) = load(&api, flow, &listener);
            read_levels(&mut c, &ctrl);
            println!(
                "Devices {}, named default {}, volume available {}",
                c.devices.len(),
                c.devices
                    .iter()
                    .any(|d| d.id == c.current && !d.name.is_empty()),
                c.level.is_some()
            );
        }
        println!("Device selection interface available {}", policy().is_ok());
        drop(api);
        drop(listener);
        RoUninitialize();
    }
}

// Only operate on a Bluetooth render filter, never on a default audio endpoint.
unsafe fn bt_filter(endpoint: &IMMDevice) -> Result<String> {
    let topology: IDeviceTopology = endpoint.Activate(CLSCTX_ALL, None)?;
    let raw = topology.GetConnector(0)?.GetDeviceIdConnectedTo()?;
    let id = raw.to_string();
    CoTaskMemFree(Some(raw.0.cast()));
    Ok(id?)
}
pub fn bluetooth_endpoints() -> Vec<crate::picker::Entry> {
    unsafe {
        let mut out = vec![];
        let Ok(all) =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return out;
        };
        let Ok(devices) = all.EnumAudioEndpoints(
            eRender,
            DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0),
        ) else {
            return out;
        };
        for i in 0..devices.GetCount().unwrap_or(0) {
            let Ok(d) = devices.Item(i) else { continue };
            let Ok(filter) = bt_filter(&d) else { continue };
            if !filter.to_ascii_uppercase().contains("BTH") {
                continue;
            }
            let connected = d.GetState() == Ok(DEVICE_STATE_ACTIVE);
            if let Ok(item) = device(d) {
                out.push(crate::picker::Entry {
                    target: crate::picker::Target::Audio(item.id),
                    name: item.name,
                    connected,
                    quality: 0,
                })
            }
        }
        out
    }
}
pub fn bluetooth_change(id: &str, connected: bool) -> bool {
    use windows::Win32::Media::KernelStreaming::*;
    unsafe fn request(id: &str, connected: bool) -> Result<()> {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let d = all.GetDevice(&HSTRING::from(id))?;
        let filter = bt_filter(&d)?;
        if !filter.to_ascii_uppercase().contains("BTH")
            || (d.GetState()? == DEVICE_STATE_ACTIVE) != connected
        {
            return Err(Error::empty());
        }
        let ks: IKsControl = all
            .GetDevice(&HSTRING::from(filter))?
            .Activate(CLSCTX_ALL, None)?;
        let prop = KSIDENTIFIER {
            Anonymous: KSIDENTIFIER_0 {
                Anonymous: KSIDENTIFIER_0_0 {
                    Set: KSPROPSETID_BtAudio,
                    Id: if connected {
                        KSPROPERTY_ONESHOT_DISCONNECT
                    } else {
                        KSPROPERTY_ONESHOT_RECONNECT
                    }
                    .0 as u32,
                    Flags: KSPROPERTY_TYPE_GET,
                },
            },
        };
        ks.KsProperty(
            &prop,
            std::mem::size_of_val(&prop) as u32,
            std::ptr::null_mut(),
            0,
            &mut 0,
        )
    }
    unsafe { request(id, connected).is_ok() }
}
