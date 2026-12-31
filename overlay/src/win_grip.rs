// Only the two handles intercept input. Chart pixels remain click-through.
use super::*;
use std::cell::Cell;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

const MOVE: *const u16 = w!("OxideGlassGrip");
const RESIZE: *const u16 = w!("OxideGlassResize");

#[derive(Clone, Copy)]
struct Drag {
    handle: HWND,
    start: (i32, i32),
    initial: Option<(Frame, Preference)>,
}

thread_local! {
    static DRAG: Cell<Option<Drag>> = const { Cell::new(None) };
    static RESET: Cell<HWND> = const { Cell::new(null_mut()) };
}

pub fn active() -> bool {
    dragging() || !RESET.get().is_null()
}
pub fn dragging() -> bool {
    DRAG.get().is_some()
}

unsafe fn cancel(h: HWND) {
    if DRAG.get().is_some_and(|d| d.handle == h) {
        DRAG.set(None);
        if GetCapture() == h {
            ReleaseCapture();
        }
    }
    if RESET.get() == h {
        RESET.set(null_mut());
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as _,
        WM_LBUTTONDOWN => {
            let mut point = POINT {
                x: l as i16 as i32,
                y: (l >> 16) as i16 as i32,
            };
            if ClientToScreen(h, &mut point) != 0 {
                SetCapture(h);
                DRAG.set(Some(Drag {
                    handle: h,
                    start: (point.x, point.y),
                    initial: None,
                }));
            }
            0
        }
        WM_RBUTTONUP => {
            RESET.set(h);
            0
        }
        WM_CANCELMODE | WM_DESTROY => {
            cancel(h);
            0
        }
        WM_PAINT => {
            paint_target(h);
            0
        }
        _ => DefWindowProcW(h, msg, w, l),
    }
}

pub unsafe fn register(module: HINSTANCE) -> bool {
    for (class, cursor) in [(MOVE, IDC_SIZEALL), (RESIZE, IDC_SIZENESW)] {
        if RegisterClassW(&WNDCLASSW {
            lpszClassName: class,
            hInstance: module,
            lpfnWndProc: Some(proc),
            hCursor: LoadCursorW(null_mut(), cursor),
            ..zeroed()
        }) == 0
        {
            return false;
        }
    }
    true
}

pub unsafe fn create(module: HINSTANCE, hud: HWND, resize: bool) -> HWND {
    let h = CreateWindowExW(
        WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
        if resize { RESIZE } else { MOVE },
        if resize {
            w!("Resize SSH Glass")
        } else {
            w!("Move SSH Glass")
        },
        WS_POPUP,
        0,
        0,
        1,
        1,
        hud,
        null_mut(),
        module,
        null(),
    );
    if !h.is_null() {
        SetLayeredWindowAttributes(h, 0, 1, LWA_ALPHA);
    }
    h
}

pub unsafe fn place(h: HWND, f: Frame, x: i32, y: i32, w: i32, hgt: i32) {
    if !h.is_null() {
        SetWindowPos(
            h,
            null_mut(),
            f.pos.0 + f.scale(x),
            f.pos.1 + f.scale(y),
            f.scale(w),
            f.scale(hgt),
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

pub unsafe fn position(
    area: &placement::Area,
    hud: Option<&Hud>,
    stamp: &Stamp,
    shared: &Shared,
    wake: &mpsc::SyncSender<Input>,
) -> Option<(Frame, Preference)> {
    let current = hud.filter(|h| {
        h.stamp.as_ref().is_some_and(|s| {
            s.server == stamp.server && s.preview.is_some() == stamp.preview.is_some()
        })
    });
    let Some(hud) = current else {
        if let Some(old) = hud {
            cancel(old.grip);
            cancel(old.resize);
        }
        let pref = shared
            .lock()
            .unwrap()
            .placements
            .as_ref()
            .map(|book| book.get(&stamp.server))
            .unwrap_or_default();
        return Some((area.fit(pref)?, pref));
    };
    let mut pref = hud.preference;
    let mut commit = false;
    let owns = |h: HWND| !h.is_null() && (h == hud.grip || h == hud.resize);
    if owns(RESET.get()) {
        RESET.set(null_mut());
        pref = Preference::default();
        commit = true;
    } else if let Some(mut drag) = DRAG.get().filter(|d| owns(d.handle)) {
        let mut cursor = zeroed();
        if GetCursorPos(&mut cursor) != 0 {
            let (start, initial) = *drag.initial.get_or_insert((hud.frame, pref));
            pref = area.drag(
                initial,
                start,
                cursor.x - drag.start.0,
                cursor.y - drag.start.1,
                drag.handle == hud.resize,
            );
            DRAG.set(Some(drag));
        }
        // The non-activating popup can lose WM_LBUTTONUP outside its bounds.
        if GetAsyncKeyState(VK_LBUTTON as i32) >= 0 {
            cancel(drag.handle);
            commit = true;
        }
    }
    if commit
        && stamp.preview.is_none()
        && shared
            .lock()
            .unwrap()
            .placements
            .as_mut()
            .is_some_and(|book| book.remember(&stamp.server, pref))
    {
        // Only wake the protocol thread after release. Its normal sync also
        // flushes queued edits if another host message filled the channel.
        let _ = wake.try_send(Input::PlacementChanged);
    }
    Some((area.fit(pref)?, pref))
}
