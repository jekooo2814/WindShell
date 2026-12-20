use super::*;
use windows::{
    core::BSTR,
    Win32::System::{WinRT::*, Wmi::*},
};
use windows_sys::Wdk::Graphics::Direct3D::*;

pub type Readings = [Option<u32>; 3];
pub const UPDATED: u32 = WM_APP + 13;
static LATEST: Mutex<Readings> = Mutex::new([None; 3]);
thread_local! {
    static REQUEST:RefCell<Option<mpsc::Sender<[bool;3]>>>=const{RefCell::new(None)};
    static VALUES:Cell<Readings>=const{Cell::new([None;3])};
}
pub fn values() -> Readings {
    VALUES.get()
}
pub fn request(enabled: [bool; 3]) {
    REQUEST.with_borrow(|tx| {
        if let Some(tx) = tx {
            let _ = tx.send(enabled);
        }
    });
}
pub fn restore() {
    let c = config();
    let mut enabled = c.temperatures;
    for (i, item) in [Item::Cpu, Item::Gpu, Item::Ram].iter().enumerate() {
        enabled[i] &= c.left.contains(item) || c.right.contains(item);
    }
    request(enabled);
}
pub unsafe fn changed() {
    let next = *LATEST.lock().unwrap();
    if VALUES.replace(next) != next {
        for b in bars() {
            InvalidateRect(b.hwnd, null(), 0);
        }
        if let Some((h, _)) = popup().filter(|(h, _)| render::settings::owns(*h)) {
            InvalidateRect(h, null(), 0);
        }
    }
}
pub fn stop() {
    REQUEST.take();
}
pub fn start(root: isize) -> std::thread::JoinHandle<()> {
    let (tx, rx) = mpsc::channel();
    REQUEST.replace(Some(tx));
    std::thread::spawn(move || unsafe {
        let init = RoInitialize(RO_INIT_MULTITHREADED).is_ok();
        let mut enabled = [false; 3];
        loop {
            if enabled.contains(&true) {
                match rx.recv_timeout(Duration::from_secs(3)) {
                    Ok(v) => enabled = v,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(_) => {}
                }
            } else if let Ok(v) = rx.recv() {
                enabled = v
            } else {
                break;
            }
            while let Ok(v) = rx.try_recv() {
                enabled = v
            }
            let mut next = [None; 3];
            if enabled[1] {
                next[1] = gpu();
            }
            if init && (enabled[0] || enabled[2] || (enabled[1] && next[1].is_none())) {
                let native = next[1];
                for ns in [r"ROOT\LibreHardwareMonitor", r"ROOT\OpenHardwareMonitor"] {
                    let _ = sensors(ns, &mut next);
                }
                next[1] = native.or(next[1]);
            }
            *LATEST.lock().unwrap() = next;
            PostMessageW(root as HWND, UPDATED, 0, 0);
        }
        if init {
            RoUninitialize()
        }
    })
}
// Windows reports tenths of a degree. Use the hottest reporting adapter.
unsafe fn gpu() -> Option<u32> {
    let mut adapters = [D3DKMT_ADAPTERINFO::default(); 32];
    let mut list = D3DKMT_ENUMADAPTERS2 {
        NumAdapters: adapters.len() as _,
        pAdapters: adapters.as_mut_ptr(),
    };
    if D3DKMTEnumAdapters2(&mut list) != 0 {
        return None;
    }
    let mut hottest = None;
    for adapter in adapters.iter().take(list.NumAdapters as usize) {
        let mut data = D3DKMT_ADAPTER_PERFDATA::default();
        let mut query = D3DKMT_QUERYADAPTERINFO {
            hAdapter: adapter.hAdapter,
            Type: KMTQAITYPE_ADAPTERPERFDATA,
            pPrivateDriverData: (&mut data as *mut D3DKMT_ADAPTER_PERFDATA).cast(),
            PrivateDriverDataSize: size_of::<D3DKMT_ADAPTER_PERFDATA>() as _,
        };
        if D3DKMTQueryAdapterInfo(&mut query) == 0 && (10..=1300).contains(&data.Temperature) {
            hottest = hottest.max(Some((data.Temperature + 5) / 10));
        }
        D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER {
            hAdapter: adapter.hAdapter,
        });
    }
    hottest
}
fn add(out: &mut Readings, id: &str, name: &str, v: f64) {
    if !(1.0..=130.0).contains(&v) {
        return;
    }
    let id = id.to_ascii_lowercase();
    let name = name.to_ascii_lowercase();
    let Some(hw) = id.split('/').find(|s| !s.is_empty()) else {
        return;
    };
    let i = if hw.ends_with("cpu") || hw.starts_with("amdcpu") {
        0
    } else if hw.starts_with("gpu") && (name.contains("core") || name == "gpu temperature") {
        1
    } else if hw.starts_with("gpu") {
        return;
    } else if hw == "ram"
        || hw == "memory"
        || hw.starts_with("dimm")
        || hw.starts_with("spd")
        || name.starts_with("dimm ")
        || name.starts_with("dram ")
    {
        2
    } else {
        return;
    };
    out[i] = out[i].max(Some(v.round() as u32));
}
unsafe fn sensors(ns: &str, out: &mut Readings) -> windows::core::Result<()> {
    let s = power::connect_namespace(ns)?;
    let rows = s.ExecQuery(
        &"WQL".into(),
        &"SELECT Identifier, Name, Value FROM Sensor WHERE SensorType='Temperature'".into(),
        WBEM_FLAG_FORWARD_ONLY,
        None,
    )?;
    for _ in 0..256 {
        let mut object = [None];
        rows.Next(400, &mut object, &mut 0).ok()?;
        let Some(row) = object[0].take() else { break };
        let text = |key| {
            power::property(&row, key)
                .and_then(|v| BSTR::try_from(&v))
                .map(|b| b.to_string())
        };
        if let (Ok(id), Ok(name), Ok(v)) = (
            text(windows::core::w!("Identifier")),
            text(windows::core::w!("Name")),
            power::property(&row, windows::core::w!("Value")).and_then(|v| f64::try_from(&v)),
        ) {
            add(out, &id, &name, v)
        }
    }
    Ok(())
}
#[test]
fn sensor_types() {
    let mut out = [None; 3];
    add(&mut out, "/amdcpu/0/temperature/0", "CPU Package", 65.3);
    add(&mut out, "/gpu-nvidia/0/temperature/0", "GPU Core", 53.);
    add(&mut out, "/gpu-nvidia/0/temperature/1", "GPU Memory", 78.);
    add(&mut out, "/mainboard/0/temperature/0", "System", 79.);
    assert_eq!(out, [Some(65), Some(53), None]);
    add(&mut out, "/memory/1/temperature/0", "DIMM 1", 43.7);
    assert_eq!(out[2], Some(44));
}
#[test]
#[ignore = "Read-only temperature check"]
fn live_temperatures() {
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED).unwrap();
        let mut out = [None; 3];
        for ns in [r"ROOT\LibreHardwareMonitor", r"ROOT\OpenHardwareMonitor"] {
            let _ = sensors(ns, &mut out);
        }
        eprintln!("WMI={out:?}, driver GPU={:?}", gpu());
        RoUninitialize();
    }
}
