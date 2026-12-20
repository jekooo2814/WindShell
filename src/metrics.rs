use std::{collections::HashMap, mem::size_of, ptr::null_mut};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::FILETIME,
        System::{Performance::*, SystemInformation::*, Threading::GetSystemTimes},
    },
};

#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub struct Sample {
    pub cpu: Option<u32>,
    pub gpu: Option<u32>,
    pub ram: Option<u32>,
    pub used_mb: u64,
    pub total_mb: u64,
}
fn cpu_time() -> Option<(u64, u64)> {
    let mut idle = FILETIME::default();
    let (mut k, mut u) = (idle, idle);
    if unsafe { GetSystemTimes(&mut idle, &mut k, &mut u) } == 0 {
        return None;
    }
    let ticks = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) + t.dwLowDateTime as u64;
    Some((ticks(idle), ticks(k) + ticks(u)))
}
fn usage((i, t): (u64, u64), (i0, t0): (u64, u64)) -> Option<u32> {
    let delta = t.checked_sub(t0)?;
    let busy = delta.saturating_sub(i.checked_sub(i0)?);
    (delta > 0).then(|| (busy as f64 * 100. / delta as f64).round() as u32)
}
#[derive(Default)]
struct Gpu {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
    buffer: Vec<PDH_FMT_COUNTERVALUE_ITEM_W>,
}
impl Drop for Gpu {
    fn drop(&mut self) {
        if !self.query.is_null() {
            unsafe {
                PdhCloseQuery(self.query);
            }
        }
    }
}
impl Gpu {
    unsafe fn read(&mut self) -> Option<u32> {
        if self.query.is_null() {
            if PdhOpenQueryW(std::ptr::null(), 0, &mut self.query) != 0 {
                return None;
            }
            if PdhAddEnglishCounterW(
                self.query,
                w!("\\GPU Engine(*)\\Utilization Percentage"),
                0,
                &mut self.counter,
            ) != 0
            {
                return None;
            }
        }
        if self.counter.is_null() || PdhCollectQueryData(self.query) != 0 {
            return None;
        }
        let unit = size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        for _ in 0..3 {
            let mut bytes = (unit * self.buffer.len()) as u32;
            let mut count = 0;
            let ptr = if bytes == 0 {
                null_mut()
            } else {
                self.buffer.as_mut_ptr()
            };
            match PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                ptr,
            ) {
                PDH_MORE_DATA if bytes > 0 && bytes <= 16 * 1024 * 1024 => {
                    self.buffer
                        .resize((bytes as usize).div_ceil(unit), Default::default());
                    continue;
                }
                0 => {}
                _ => return None,
            }
            let mut engines = HashMap::new();
            for item in self.buffer.get(..count as usize)? {
                if item.FmtValue.CStatus > 1 || item.szName.is_null() {
                    continue;
                }
                let value = item.FmtValue.Anonymous.doubleValue;
                if !value.is_finite() || value < 0. {
                    continue;
                }
                let mut len = 0;
                while *item.szName.add(len) != 0 {
                    len += 1
                }
                let name = std::slice::from_raw_parts(item.szName, len);
                // Drop pid_N_ and keep adapter, physical device and engine.
                let Some(key) = name.splitn(3, |&c| c == 95).nth(2) else {
                    continue;
                };
                *engines.entry(key).or_insert(0.) += value;
            }
            return engines
                .into_values()
                .reduce(f64::max)
                .map(|v| v.round().min(100.) as u32);
        }
        None
    }
}
#[derive(Default)]
pub struct Collector {
    prev: Option<(u64, u64)>,
    gpu: Gpu,
}
impl Collector {
    pub fn sample(&mut self, need_gpu: bool) -> Sample {
        let now = cpu_time();
        let mut s = Sample {
            cpu: now.zip(self.prev).and_then(|(a, b)| usage(a, b)),
            ..Default::default()
        };
        self.prev = now;
        let mut m = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if unsafe { GlobalMemoryStatusEx(&mut m) } != 0 {
            s.ram = Some(m.dwMemoryLoad);
            s.total_mb = m.ullTotalPhys >> 20;
            s.used_mb = (m.ullTotalPhys - m.ullAvailPhys) >> 20;
        }
        if need_gpu {
            s.gpu = unsafe { self.gpu.read() }
        }
        s
    }
}
#[test]
fn deltas() {
    assert_eq!(usage((80, 200), (30, 100)), Some(50));
    assert_eq!(usage((0, 0), (0, 0)), None);
}
