use super::*;
pub(super) fn slides(item: Item) -> bool {
    matches!(item, Item::Clock | Item::Bell) || quick::is_panel(item)
}
// Wait for composition off the UI thread. Only one frame may be outstanding.
// Dropping the sender stops the clock on completion or dismissal.
pub(super) fn frame_clock(hwnd: HWND) -> Option<mpsc::Sender<()>> {
    clock_for(hwnd, SLIDE_FRAME)
}
pub(super) fn clock_for(hwnd: HWND, message: u32) -> Option<mpsc::Sender<()>> {
    let target = hwnd as isize;
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("windbar-slide".into())
        .spawn(move || {
            let clock = unsafe { display::Clock::for_window(target as HWND) };
            while rx.recv().is_ok() {
                unsafe {
                    clock.wait();
                    if PostMessageW(target as HWND, message, 0, 0) == 0 {
                        break;
                    }
                }
            }
        })
        .ok()?;
    Some(tx)
}
pub(super) fn slide_position() -> i32 {
    POP.with_borrow(|p| p.as_ref().map_or(0, |p| p.slide))
}

pub(super) fn slide_offset(height: i32, progress: f32) -> i32 {
    let t = progress.clamp(0., 1.);
    ((height - 1) as f32 * (1. - t * t * (3. - 2. * t))).round() as i32
}

pub(super) unsafe fn slide_widget(hwnd: HWND, progress: f32) {
    let mut bounds = RECT::default();
    GetClientRect(hwnd, &mut bounds);
    if bounds.bottom <= 0 {
        return;
    }
    let folded = if matches!(popup(), Some((_, Item::Clock))) {
        calendar::body_offset()
    } else {
        0
    };
    let offset = slide_offset(bounds.bottom - folded, progress);
    POP.with_borrow_mut(|p| {
        if let Some(p) = p {
            p.slide = offset;
            p.phase = progress;
        }
    });
    // Clip the moving surface below the bar, even on vertically stacked monitors.
    let diameter = px(16, GetDpiForWindow(hwnd));
    let region = CreateRoundRectRgn(
        0,
        -offset,
        bounds.right + 1,
        bounds.bottom - folded - offset + 1,
        diameter,
        diameter,
    );
    if !region.is_null() && SetWindowRgn(hwnd, region, 0) == 0 {
        DeleteObject(region);
    }
    InvalidateRect(hwnd, null(), 0);
    UpdateWindow(hwnd);
}
// Reverse the same easing curve at its last displayed point.
pub(super) unsafe fn hide_popup(toggle: bool) {
    let Some((h, _)) = popup().filter(|(_, i)| slides(*i)) else {
        return close_popup();
    };
    let (closing, phase, ms, running) = POP.with_borrow(|p| {
        let p = p.as_ref().unwrap();
        (p.closing, p.phase, p.duration_ms, p.pace.is_some())
    });
    if closing && !toggle {
        return;
    }
    if ms == 0 || (!closing && phase == 0.) {
        return close_popup();
    }
    if notifications::exiting() {
        notifications::end_exit();
        render::release_slide();
    }
    let pace = if running { None } else { frame_clock(h) };
    if !running && pace.is_none() && SetTimer(h, 1, 10, None) == 0 {
        return close_popup();
    }
    POP.with_borrow_mut(|p| {
        let p = p.as_mut().unwrap();
        p.closing = !closing;
        let elapsed = if p.closing { 1. - phase } else { phase };
        p.start = Instant::now() - Duration::from_secs_f32(elapsed * ms as f32 / 1000.);
        if let Some(tx) = pace {
            let _ = tx.send(());
            p.pace = Some(tx);
        }
    });
    if closing {
        SetForegroundWindow(h);
        SetFocus(h);
    }
}
