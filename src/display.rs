use super::*;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput};

pub struct Clock {
    period: Duration,
    output: Option<IDXGIOutput>,
}
fn period(hz: u32) -> Duration {
    let hz = if (10..=1000).contains(&hz) { hz } else { 60 };
    Duration::from_secs_f64(1.0 / f64::from(hz))
}
unsafe fn output_for(monitor: HMONITOR) -> Option<IDXGIOutput> {
    let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
    for a in 0.. {
        let Ok(adapter) = factory.EnumAdapters1(a) else {
            break;
        };
        for n in 0.. {
            let Ok(output) = adapter.EnumOutputs(n) else {
                break;
            };
            if output.GetDesc().is_ok_and(|d| d.Monitor.0 == monitor) {
                return Some(output);
            }
        }
    }
    None
}
impl Clock {
    pub unsafe fn for_window(hwnd: HWND) -> Self {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as _;
        let mut mode = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as _,
            ..Default::default()
        };
        let mut output = None;
        if GetMonitorInfoW(monitor, &mut info.monitorInfo) != 0 {
            EnumDisplaySettingsW(info.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode);
            // The desktop compositor can follow the primary display on mixed-Hz systems.
            if info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY == 0 {
                output = output_for(monitor);
            }
        }
        Self {
            period: period(mode.dmDisplayFrequency),
            output,
        }
    }
    pub unsafe fn wait(&self) {
        let start = Instant::now();
        if !self
            .output
            .as_ref()
            .is_some_and(|o| o.WaitForVBlank().is_ok())
        {
            DwmFlush();
        }
        let elapsed = start.elapsed();
        if elapsed < self.period / 5 {
            std::thread::sleep(self.period - elapsed);
        }
    }
}

#[test]
fn refresh_intervals() {
    for hz in [60, 120, 144, 165, 240, 300, 360] {
        assert!((period(hz).as_secs_f64() * hz as f64 - 1.).abs() < 0.00001);
    }
    assert_eq!(period(0), period(60));
}
