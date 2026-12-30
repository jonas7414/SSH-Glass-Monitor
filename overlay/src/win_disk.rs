// The arrow is a small owned popup. Only it intercepts mouse events.
use super::*;
use std::cell::Cell;

const CLASS: *const u16 = w!("OxideGlassDisk");
const SIZE: i32 = 20;
thread_local! {
    static CLICK: Cell<HWND> = const { Cell::new(null_mut()) };
}
unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as _,
        WM_LBUTTONUP => {
            CLICK.set(h);
            0
        }
        WM_DESTROY => {
            if CLICK.get() == h {
                CLICK.set(null_mut());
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
                    right: SIZE,
                    bottom: SIZE,
                },
                bg,
            );
            DeleteObject(bg);
            let pen = CreatePen(PS_SOLID, 2, 0xedd3ac);
            let old = SelectObject(dc, pen);
            MoveToEx(dc, 5, 8, null_mut());
            LineTo(dc, 10, 13);
            LineTo(dc, 15, 8);
            SelectObject(dc, old);
            DeleteObject(pen);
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
        hCursor: LoadCursorW(null_mut(), IDC_HAND),
        ..zeroed()
    }) != 0
}

pub unsafe fn place(hud: &mut Hud, module: HINSTANCE, multiple: bool) {
    if !multiple {
        if !hud.arrow.is_null() {
            DestroyWindow(hud.arrow);
            hud.arrow = null_mut();
        }
        return;
    }
    if hud.arrow.is_null() {
        hud.arrow = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            CLASS,
            w!("Select disk"),
            WS_POPUP,
            0,
            0,
            SIZE,
            SIZE,
            hud.h,
            null_mut(),
            module,
            null(),
        );
        if hud.arrow.is_null() {
            return;
        }
        SetLayeredWindowAttributes(hud.arrow, 0, 225, LWA_ALPHA);
    }
    SetWindowPos(
        hud.arrow,
        null_mut(),
        hud.pos.0 + 7,
        hud.pos.1 + 121,
        0,
        0,
        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
}

pub unsafe fn handle_click(huds: &HashMap<HWND, Hud>, shared: &Shared) {
    let arrow = CLICK.replace(null_mut());
    if arrow.is_null() {
        return;
    }
    let Some(hud) = huds.values().find(|hud| hud.arrow == arrow) else {
        return;
    };
    let Some((_, _, title, _, _)) = hud.stamp.as_ref() else {
        return;
    };
    // Snapshot before the modal Win32 menu so sampling continues while it is open.
    let (key, items, selected) = {
        let s = shared.lock().unwrap();
        let Some(key) = s.targets.get(title) else {
            return;
        };
        let Some(series) = s.stats.get(key) else {
            return;
        };
        if series.disks.len() < 2 {
            return;
        }
        (key.clone(), series.disks.clone(), series.mount.clone())
    };
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    for (i, (mount, pct)) in items.iter().enumerate() {
        let flags = if mount == &selected {
            MF_CHECKED
        } else {
            MF_UNCHECKED
        };
        let text: Vec<u16> = format!("{}\t{pct}\0", mount.replace('&', "&&"))
            .encode_utf16()
            .collect();
        AppendMenuW(menu, flags, i + 1, text.as_ptr());
    }
    let mut rect = zeroed();
    GetWindowRect(arrow, &mut rect);
    let id = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_NONOTIFY | TPM_LEFTALIGN,
        rect.left,
        rect.bottom,
        0,
        arrow,
        null(),
    );
    DestroyMenu(menu);
    if id <= 0 {
        return;
    }
    if let Some(path) = items.keys().nth(id as usize - 1) {
        let mut s = shared.lock().unwrap();
        if s.targets.get(title) == Some(&key)
            && let Some(series) = s.stats.get_mut(&key)
        {
            series.choose(path.clone());
        }
    }
}
