use super::*;
use std::collections::HashMap;

pub const FRAME: u32 = WM_APP + 10;

struct Fade {
    from: SlideImage,
    scratch: SlideImage,
    start: Instant,
    duration: Duration,
    pace: mpsc::Sender<()>,
}
struct Layer {
    image: SlideImage,
    size: (i32, i32),
    fade: Option<Fade>,
    requested: bool,
    ticking: bool,
}
thread_local! {static LAYERS:RefCell<HashMap<HWND,Layer>>=RefCell::new(HashMap::new());}

fn opacity(progress: f32) -> u8 {
    let t = progress.clamp(0., 1.);
    (255. * t * t * (3. - 2. * t)).round() as u8
}
fn duration() -> u32 {
    let c = config();
    if c.animation_ms == 0 {
        0
    } else {
        c.hover_ms.unwrap_or(80)
    }
}

pub fn forget(hwnd: HWND) {
    LAYERS.with_borrow_mut(|map| map.remove(&hwnd));
}
pub unsafe fn changed(hwnd: HWND) {
    LAYERS.with_borrow_mut(|map| {
        if let Some(layer) = map.get_mut(&hwnd) {
            layer.requested = true;
        }
    });
    InvalidateRect(hwnd, null(), 0);
    UpdateWindow(hwnd);
}
pub unsafe fn tick(hwnd: HWND) {
    // Let pending application changes (e.g. a new notification) take precedence.
    if GetUpdateRect(hwnd, null_mut(), 0) != 0 {
        UpdateWindow(hwnd);
        return;
    }
    if LAYERS.with_borrow_mut(|map| {
        let Some(layer) = map.get_mut(&hwnd) else {
            return false;
        };
        layer.ticking = layer.fade.is_some();
        layer.ticking
    }) {
        InvalidateRect(hwnd, null(), 0);
        UpdateWindow(hwnd);
    }
}
unsafe fn copy(to: HDC, from: HDC, (w, h): (i32, i32)) {
    BitBlt(to, 0, 0, w, h, from, 0, 0, SRCCOPY);
}
pub(super) unsafe fn paint_tick(hwnd: HWND, target: HDC, r: RECT) -> bool {
    LAYERS.with_borrow_mut(|map| {
        let Some(layer) = map.get_mut(&hwnd) else {
            return false;
        };
        if !std::mem::take(&mut layer.ticking)
            || layer.requested
            || layer.size != (r.right, r.bottom)
        {
            return false;
        }
        let Some(fade) = layer.fade.as_ref() else {
            return false;
        };
        let alpha = opacity(fade.start.elapsed().as_secs_f32() / fade.duration.as_secs_f32());
        if alpha == 255 {
            copy(target, layer.image.dc, layer.size);
            layer.fade = None;
        } else {
            copy(fade.scratch.dc, fade.from.dc, layer.size);
            let (w, h) = layer.size;
            let blend = BLENDFUNCTION {
                SourceConstantAlpha: alpha,
                ..Default::default()
            };
            GdiAlphaBlend(
                fade.scratch.dc,
                0,
                0,
                w,
                h,
                layer.image.dc,
                0,
                0,
                w,
                h,
                blend,
            );
            copy(target, fade.scratch.dc, layer.size);
            let _ = fade.pace.send(());
        }
        true
    })
}
// Only crossfade pointer state changes. A normal repaint (e.g. scrolling or
// a volume change) replaces the cached surface immediately.
pub(super) unsafe fn present(hwnd: HWND, target: HDC, r: RECT, image: SlideImage) {
    let ms = duration();
    let size = (r.right, r.bottom);
    if ms == 0 || size.0 <= 0 || size.1 <= 0 {
        forget(hwnd);
        copy(target, image.dc, size);
        return;
    }
    LAYERS.with_borrow_mut(|map| {
        let mut continued = false;
        let fade = map
            .remove(&hwnd)
            .filter(|l| l.requested && l.size == size)
            .and_then(|old| {
                // On rapid movement the last blended frame becomes the next starting point.
                let (from, scratch, pace) = if let Some(active) = old.fade {
                    continued = true;
                    (active.scratch, active.from, active.pace)
                } else {
                    let dc = CreateCompatibleDC(target);
                    let bitmap = CreateCompatibleBitmap(target, size.0, size.1);
                    let previous = SelectObject(dc, bitmap);
                    (
                        old.image,
                        SlideImage {
                            dc,
                            bitmap,
                            previous,
                        },
                        motion::clock_for(hwnd, FRAME)?,
                    )
                };
                copy(scratch.dc, from.dc, size);
                Some(Fade {
                    from,
                    scratch,
                    start: Instant::now(),
                    duration: Duration::from_millis(ms as u64),
                    pace,
                })
            });
        if let Some(f) = &fade {
            copy(target, f.from.dc, size);
            // Reversing an active animation already has one frame pending.
            if !continued {
                let _ = f.pace.send(());
            }
        } else {
            copy(target, image.dc, size);
        }
        map.insert(
            hwnd,
            Layer {
                image,
                size,
                fade,
                requested: false,
                ticking: false,
            },
        );
    });
}

#[test]
fn smooth_endpoints() {
    assert_eq!([0., 0.5, 1.].map(opacity), [0, 128, 255]);
    assert!((1..100).all(|n| opacity(n as f32 / 100.) >= opacity((n - 1) as f32 / 100.)));
}

#[test]
#[ignore = "Creates an isolated native menu without executing commands"]
fn live_hover() {
    unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: w!("Windbar.TestHover"),
            ..Default::default()
        };
        assert_ne!(RegisterClassW(&wc), 0);
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            wc.lpszClassName,
            w!("Windbar Test"),
            WS_POPUP,
            50,
            100,
            381,
            327,
            null_mut(),
            null_mut(),
            wc.hInstance,
            null(),
        );
        assert!(!hwnd.is_null());
        let dpi = GetDpiForWindow(hwnd);
        POP.replace(Some(Popup {
            hwnd,
            item: Item::Menu,
            start: Instant::now(),
            slide: 0,
            pace: None,
            duration_ms: 220,
            closing: false,
            phase: 1.,
        }));
        quick::opened(Item::Menu);
        SetWindowPos(
            hwnd,
            HWND_TOP,
            50,
            100,
            px(254, dpi),
            px(218, dpi),
            SWP_SHOWWINDOW | SWP_NOACTIVATE,
        );
        InvalidateRect(hwnd, null(), 0);
        UpdateWindow(hwnd);
        let sample = || {
            LAYERS.with_borrow(|layers| {
                let layer = &layers[&hwnd];
                let dc = layer.fade.as_ref().map_or(layer.image.dc, |f| f.scratch.dc);
                GetPixel(dc, px(231, dpi), px(25, dpi)) & 255
            })
        };
        let initial = sample();
        SendMessageW(hwnd, WM_KEYDOWN, 40, 0);
        let start = Instant::now();
        let mut shades = vec![];
        let mut reversed = false;
        while start.elapsed() < Duration::from_secs(2) {
            let mut msg = MSG::default();
            if PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
                if msg.message == FRAME {
                    let value = sample();
                    shades.push(value);
                    if !reversed && value > initial + 9 {
                        SendMessageW(hwnd, WM_KEYDOWN, 40, 0);
                        assert_eq!(sample(), value);
                        reversed = true;
                    }
                    if reversed && LAYERS.with_borrow(|layers| layers[&hwnd].fade.is_none()) {
                        break;
                    }
                }
            } else {
                MsgWaitForMultipleObjects(0, null(), 0, 30, QS_ALLINPUT);
            }
        }
        println!("Initial {initial}; samples {shades:?}");
        assert!(reversed && shades.len() >= 3);
        assert_eq!(sample(), initial);
        close_popup();
        assert!(LAYERS.with_borrow(|layers| layers.is_empty()));
        UnregisterClassW(wc.lpszClassName, wc.hInstance);
    }
}
