//! Offline README captures. Run this ignored test alone, without starting Windbar.
use super::*;
use windows::Win32::UI::Shell as shell;

unsafe fn example(name: &str, path: &std::path::Path) -> Arc<Entry> {
    let factory: shell::IShellItemImageFactory = shell::SHCreateItemFromParsingName(
        windows::core::PCWSTR(wide(path.to_str().unwrap()).as_ptr()),
        None,
    )
    .unwrap();
    let bitmap = factory
        .GetImage(
            windows::Win32::Foundation::SIZE { cx: 96, cy: 96 },
            shell::SIIGBF_ICONONLY | shell::SIIGBF_SCALEUP,
        )
        .unwrap();
    Arc::new(Entry {
        name: name.into(),
        key: name.to_lowercase(),
        icon: bitmap.0 as isize,
        id: vec![],
    })
}

unsafe fn save(frame: &SlideImage, path: &str) {
    let png = windows_sys::core::GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
    SelectObject(frame.dc, frame.previous);
    let mut bitmap = null_mut();
    assert_eq!(
        GdipCreateBitmapFromHBITMAP(frame.bitmap, null_mut(), &mut bitmap),
        0
    );
    let status = GdipSaveImageToFile(bitmap.cast(), wide(path).as_ptr(), &png, null());
    GdipDisposeImage(bitmap.cast());
    assert_eq!(status, 0);
}

#[test]
#[ignore = "Write sample screenshots to target/screenshots"]
fn readme_screenshots() {
    unsafe {
        let _gdi = Smoothing::start();
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        )
        .ok()
        .unwrap();
        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join("screenshots");
        std::fs::create_dir_all(&dir).unwrap();
        let mut c = config::parse(config::DEFAULT).unwrap();
        c.language = i18n::Language::En;
        c.load_bars = [true; 3];
        i18n::set_language(c.language);
        CONFIG.replace(Rc::new(c.clone()));
        DATA.set(Sample {
            cpu: Some(18),
            gpu: Some(32),
            ram: Some(64),
            ..Default::default()
        });
        let mut track = music::Track::default();
        track.title = "Northern Lights".into();
        track.artist = "Paper Planes".into();
        track.playing = true;
        music::CURRENT.replace(Some(track));
        quick::MODEL.with_borrow_mut(|m| {
            m.net = network::Network {
                kind: "Wi-Fi",
                name: "Studio Wi-Fi".into(),
                online: true,
                wifi: Some(true),
                bluetooth: Some(true),
                devices: vec!["Headphones".into()],
                quality: Some(92),
                bars: Some(4),
                rates: Some((866000, 866000)),
                failed: false,
            };
            m.battery = Some(network::Battery {
                percent: Some(87),
                ..Default::default()
            });
        });
        let mut state = State {
            loaded: true,
            dark: true,
            ..Default::default()
        };
        for name in [
            "Projects",
            "Design",
            "Music",
            "Photos",
            "Notes.txt",
            "Roadmap.md",
            "Budget.csv",
            "Archive.zip",
            "Guide.pdf",
            "Recordings",
            "Research",
            "Drafts",
            "Assets",
            "Readme.txt",
            "Launch.wav",
            "Report.pdf",
            "Styles.css",
            "Backup.zip",
        ] {
            let path = dir.join(name);
            if path.extension().is_none() {
                std::fs::create_dir_all(&path).unwrap()
            } else if !path.exists() {
                std::fs::File::create_new(&path).unwrap();
            }
            state.items.push(example(name, &path));
        }
        state.filter();
        for dpi in [96, 144] {
            for (name, width, height) in [
                ("settings", 664, 532),
                ("calendar", 336, 458),
                ("network", 348, 394),
                ("launcher", 1080, 568),
            ] {
                let r = rect(0, 0, px(width, dpi), px(height, dpi));
                let screen = GetDC(null_mut());
                let frame = surface(screen, r.right, r.bottom).unwrap();
                ReleaseDC(null_mut(), screen);
                let cv = Canvas::new(frame.dc, dpi, 14);
                cv.fill(r, c.background, 0);
                match name {
                    "settings" => settings::panel(frame.dc, r),
                    "calendar" => {
                        calendar::open(dpi, r.bottom);
                        calendar_view::draw(&cv, r, &c)
                    }
                    "network" => quick_view::draw(&cv, r, &c, Network),
                    _ => {
                        let h = px(c.height, dpi);
                        cv.bar(rect(0, 0, r.right, h), &c, sample(), None);
                        SetViewportOrgEx(frame.dc, 0, h, null_mut());
                        let body = rect(0, 0, r.right, r.bottom - h);
                        cv.fill(body, 0x231e1b, 0);
                        draw(&cv, body, &mut state);
                    }
                }
                drop(cv);
                save(&frame, &format!("target/screenshots/{name}-{dpi}.png"));
            }
        }
        windows::Win32::System::Com::CoUninitialize();
    }
}
