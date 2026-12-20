//! Only control render sessions owned by the selected media application.
use std::ptr::null;
use windows::{
    core::Interface,
    Win32::{Media::Audio::*, System::Com::*},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_SUCCESS},
    Storage::Packaging::Appx::GetApplicationUserModelId,
    System::Threading::*,
};

pub enum Change {
    Level(u8),
    Mute,
}

unsafe fn belongs(pid: u32, source: &str) -> bool {
    if pid == 0 || source.is_empty() {
        return false;
    }
    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if process.is_null() {
        return false;
    }
    let mut buf = [0; 1024];
    let mut len = buf.len() as u32;
    let matched = if GetApplicationUserModelId(process, &mut len, buf.as_mut_ptr()) == ERROR_SUCCESS
        && len > 1
    {
        source.eq_ignore_ascii_case(&String::from_utf16_lossy(&buf[..len as usize - 1]))
    } else {
        len = buf.len() as u32;
        QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len) != 0
            && matches_exe(source, &String::from_utf16_lossy(&buf[..len as usize]))
    };
    CloseHandle(process);
    matched
}
fn matches_exe(source: &str, path: &str) -> bool {
    source.eq_ignore_ascii_case(path)
        || path
            .rsplit('\\')
            .next()
            .is_some_and(|exe| source.eq_ignore_ascii_case(exe))
}
pub(super) struct Mixer {
    source: String,
    channels: Vec<ISimpleAudioVolume>,
}
impl Mixer {
    pub fn find(source: &str) -> Option<Self> {
        unsafe {
            let api: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER).ok()?;
            let devices = api.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).ok()?;
            let mut active = Vec::new();
            let mut idle = Vec::new();
            for d in 0..devices.GetCount().ok()? {
                let Ok(sessions) = devices
                    .Item(d)
                    .and_then(|device| device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None))
                    .and_then(|m| m.GetSessionEnumerator())
                else {
                    continue;
                };
                for i in 0..sessions.GetCount().unwrap_or_default() {
                    let Ok(session) = sessions
                        .GetSession(i)
                        .and_then(|s| s.cast::<IAudioSessionControl2>())
                    else {
                        continue;
                    };
                    let Ok(state) = session.GetState() else {
                        continue;
                    };
                    if state == AudioSessionStateExpired
                        || !belongs(session.GetProcessId().unwrap_or_default(), source)
                    {
                        continue;
                    }
                    if let Ok(v) = session.cast::<ISimpleAudioVolume>() {
                        if state == AudioSessionStateActive {
                            active.push(v)
                        } else {
                            idle.push(v)
                        }
                    }
                }
            }
            if active.is_empty() {
                active = idle;
            }
            (!active.is_empty()).then(|| Self {
                source: source.into(),
                channels: active,
            })
        }
    }
    pub fn read(&self) -> Option<(u8, bool)> {
        unsafe {
            let v = self.channels.first()?;
            Some((
                (v.GetMasterVolume().ok()? * 100.).round() as u8,
                v.GetMute().ok()?.as_bool(),
            ))
        }
    }
    pub fn change(&self, source: &str, c: Change) {
        if source != self.source {
            return;
        }
        let Some((_, muted)) = self.read() else {
            return;
        };
        for v in &self.channels {
            unsafe {
                let _ = match c {
                    Change::Level(level) => {
                        v.SetMasterVolume(f32::from(level.min(100)) / 100., null())
                    }
                    Change::Mute => v.SetMute(!muted, null()),
                };
            }
        }
    }
}
#[test]
fn exact_executable() {
    assert!(matches_exe("Music.exe", r"C:\Test\music.exe"));
    assert!(!matches_exe("Music.exe", r"C:\Test\OtherMusic.exe"));
}
