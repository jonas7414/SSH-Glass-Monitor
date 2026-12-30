// A small owned popup handles dragging. The layered chart stays click-through.
use super::*;
use std::cell::Cell;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

const CLASS: *const u16 = w!("OxideGlassGrip");
const DX: i32 = WIDTH - 41;
const DY: i32 = 6;
const W: i32 = 31;
const H: i32 = 22;

#[derive(Clone, Copy)]
struct Drag {
    grip: HWND,
    x: i32,
    y: i32,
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

unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as _,
        WM_LBUTTONDOWN => {
            SetCapture(h);
            DRAG.set(Some(Drag {
                grip: h,
                x: DX + l as i16 as i32,
                y: DY + (l >> 16) as i16 as i32,
            }));
            0
        }
        WM_RBUTTONUP => {
            RESET.set(h);
            0
        }
        WM_CANCELMODE | WM_DESTROY => {
            if DRAG.get().is_some_and(|d| d.grip == h) {
                DRAG.set(None);
                if GetCapture() == h {
                    ReleaseCapture();
                }
            }
            if RESET.get() == h {
                RESET.set(null_mut());
            }
            0
        }
        WM_PAINT => {
            let mut ps = zeroed();
            let dc = BeginPaint(h, &mut ps);
            let bg = CreateSolidBrush(0x39281a);
            FillRect(
                dc,
                &RECT {
                    left: 0,
                    top: 0,
                    right: W,
                    bottom: H,
                },
                bg,
            );
            DeleteObject(bg);
            let dot = CreateSolidBrush(0xedd3ac);
            for x in [8, 14, 20] {
                for y in [6, 13] {
                    FillRect(
                        dc,
                        &RECT {
                            left: x,
                            top: y,
                            right: x + 3,
                            bottom: y + 3,
                        },
                        dot,
                    );
                }
            }
            DeleteObject(dot);
            EndPaint(h, &ps);
            0
        }
        _ => DefWindowProcW(h, msg, w, l),
    }
}
pub unsafe fn register(module: HINSTANCE) -> bool {
    RegisterClassW(&WNDCLASSW {
        lpszClassName: CLASS,
        hInstance: module,
        lpfnWndProc: Some(proc),
        hCursor: LoadCursorW(null_mut(), IDC_SIZEALL),
        ..zeroed()
    }) != 0
}

pub unsafe fn create(module: HINSTANCE, hud: HWND) -> HWND {
    if hud.is_null() {
        return null_mut();
    }
    let h = CreateWindowExW(
        WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
        CLASS,
        w!("Move SSH Glass"),
        WS_POPUP,
        0,
        0,
        W,
        H,
        hud,
        null_mut(),
        module,
        null(),
    );
    if !h.is_null() {
        SetLayeredWindowAttributes(h, 0, 225, LWA_ALPHA);
    }
    h
}

pub unsafe fn move_to(h: HWND, pos: (i32, i32)) {
    if !h.is_null() {
        SetWindowPos(
            h,
            null_mut(),
            pos.0 + DX,
            pos.1 + DY,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

// Store the distance from the owner's top-right corner for this window's lifetime.
pub unsafe fn position(
    owner: HWND,
    grip: HWND,
    rect: &RECT,
    offsets: &mut HashMap<HWND, (i32, i32)>,
) -> (i32, i32) {
    let right = rect.right - WIDTH;
    let top = rect.top;
    let min_y =
        (48 * GetDpiForWindow(owner).max(96) as i32 / 96).min(rect.bottom - top - HEIGHT - 4);
    let max_x = right - rect.left - 4;
    let max_y = rect.bottom - top - HEIGHT - 4;
    if !grip.is_null() && RESET.get() == grip {
        RESET.set(null_mut());
        offsets.remove(&owner);
    }
    if let Some(d) = DRAG.get().filter(|d| d.grip == grip) {
        let mut cursor = zeroed();
        if GetCursorPos(&mut cursor) != 0 {
            offsets.insert(
                owner,
                (
                    (right - cursor.x + d.x).clamp(4, max_x),
                    (cursor.y - top - d.y).clamp(min_y, max_y),
                ),
            );
        }
        // A non-activating popup can lose mouse-up delivery outside its bounds.
        if GetAsyncKeyState(VK_LBUTTON as i32) >= 0 {
            DRAG.set(None);
            if GetCapture() == grip {
                ReleaseCapture();
            }
        }
    }
    let (x, y) = offsets.get(&owner).copied().unwrap_or((16, min_y));
    (right - x.clamp(4, max_x), top + y.clamp(min_y, max_y))
}
