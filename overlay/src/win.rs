// All HWND and GDI resources live on this thread. The protocol thread never calls Win32.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
#[path = "win_disk.rs"]
mod disk_menu;
#[path = "win_grip.rs"]
mod grip;
use std::{
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{
            Diagnostics::ToolHelp::*, LibraryLoader::GetModuleHandleW,
            Threading::GetCurrentProcessId,
        },
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::w,
};
pub fn start(shared: Shared) {
    std::thread::spawn(move || unsafe { run_ui(shared) });
}
unsafe fn parent() -> u32 {
    let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if h == INVALID_HANDLE_VALUE {
        return 0;
    }
    let mut e: PROCESSENTRY32W = zeroed();
    e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    let mut ok = Process32FirstW(h, &mut e);
    let mut pid = 0;
    while ok != 0 {
        if e.th32ProcessID == GetCurrentProcessId() {
            pid = e.th32ParentProcessID;
            break;
        }
        ok = Process32NextW(h, &mut e)
    }
    CloseHandle(h);
    pid
}
struct Windows {
    pid: u32,
    list: Vec<(HWND, String, RECT)>,
}
unsafe extern "system" fn collect(h: HWND, arg: LPARAM) -> BOOL {
    let a = &mut *(arg as *mut Windows);
    let mut id = 0;
    GetWindowThreadProcessId(h, &mut id);
    if id != a.pid
        || IsWindowVisible(h) == 0
        || IsIconic(h) != 0
        || GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0
    {
        return 1;
    }
    let mut title = [0; 512];
    let len = GetWindowTextW(h, title.as_mut_ptr(), 512);
    let mut rect: RECT = zeroed();
    if len <= 0
        || len >= 511
        || GetClientRect(h, &mut rect) == 0
        || rect.right < 310
        || rect.bottom < 210
    {
        return 1;
    }
    let mut origin: POINT = zeroed();
    if ClientToScreen(h, &mut origin) != 0 {
        OffsetRect(&mut rect, origin.x, origin.y);
        a.list
            .push((h, String::from_utf16_lossy(&title[..len as usize]), rect));
    }
    1
}
unsafe extern "system" fn handler(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => HTTRANSPARENT as _,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as _,
        _ => DefWindowProcW(h, msg, w, l),
    }
}
struct Hud {
    arrow: HWND,
    grip: HWND,
    h: HWND,
    stamp: Option<(Instant, u8, String, String, bool)>,
    pos: (i32, i32),
}
impl Drop for Hud {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.h);
        }
    }
}
const WIDTH: i32 = 282;
const HEIGHT: i32 = 150;
unsafe fn run_ui(shared: Shared) {
    SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let pid = parent();
    if pid == 0 {
        return;
    }
    let module = GetModuleHandleW(null());
    let class = w!("OxideGlassV1");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(handler),
        hInstance: module,
        lpszClassName: class,
        ..zeroed()
    };
    if RegisterClassW(&wc) == 0 || !grip::register(module) || !disk_menu::register(module) {
        return;
    }
    let mut offsets = HashMap::new();
    let mut huds = HashMap::<HWND, Hud>::new();
    loop {
        let mut msg = zeroed();
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        disk_menu::handle_click(&huds, &shared);
        let mut all = Windows { pid, list: vec![] };
        EnumWindows(Some(collect), &mut all as *mut _ as isize);
        let mut keep = HashSet::new();
        let mut shown = HashSet::new();
        for (owner, title, p) in &all.list {
            if all.list.iter().filter(|(_, n, _)| n == title).count() != 1 {
                continue;
            }
            shown.insert(title.clone());
            let (stamp, points) = {
                let state = shared.lock().unwrap();
                let Some(key) = state.targets.get(title) else {
                    continue;
                };
                let Some(series) = state.stats.get(key) else {
                    continue;
                };
                let Some((time, _)) = series.points.back() else {
                    continue;
                };
                if time.elapsed() > Duration::from_secs(10) {
                    continue;
                }
                let stamp = (
                    *time,
                    state.alpha,
                    title.clone(),
                    series.disk(),
                    series.disks.len() > 1,
                );
                let change = huds
                    .get(owner)
                    .is_none_or(|hud| hud.stamp.as_ref() != Some(&stamp));
                (stamp, change.then(|| series.points.clone()))
            };
            let grip = huds.get(owner).map_or(null_mut(), |hud| hud.grip);
            let pos = grip::position(*owner, grip, p, &mut offsets);
            let hud = huds.entry(*owner).or_insert_with(|| {
                let h = CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                    class,
                    w!("SSH Glass"),
                    WS_POPUP,
                    pos.0,
                    pos.1,
                    WIDTH,
                    HEIGHT,
                    *owner,
                    null_mut(),
                    module,
                    null(),
                );
                Hud {
                    arrow: null_mut(),
                    grip: grip::create(module, h),
                    h,
                    stamp: None,
                    pos,
                }
            });
            if hud.h.is_null() || IsWindow(hud.h) == 0 {
                continue;
            }
            let multiple = stamp.4;
            if let Some(points) = points {
                if !paint(hud.h, pos, &points, stamp.1, title, &stamp.3, multiple) {
                    continue;
                }
                hud.stamp = Some(stamp);
                hud.pos = pos;
                ShowWindow(hud.h, SW_SHOWNOACTIVATE);
                grip::move_to(hud.grip, pos);
                disk_menu::place(hud, module, multiple);
            } else if hud.pos != pos
                && SetWindowPos(
                    hud.h,
                    null_mut(),
                    pos.0,
                    pos.1,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
                ) != 0
            {
                hud.pos = pos;
                grip::move_to(hud.grip, pos);
                disk_menu::place(hud, module, multiple);
            }
            keep.insert(*owner);
        }
        huds.retain(|o, _| keep.contains(o));
        offsets.retain(|h, _| IsWindow(*h) != 0);
        shared.lock().unwrap().visible = shown;
        MsgWaitForMultipleObjects(
            0,
            null(),
            0,
            if grip::dragging() { 12 } else { 40 },
            QS_ALLINPUT,
        );
    }
}
unsafe fn label(dc: HDC, x: i32, y: i32, color: u32, s: &str) {
    SetTextColor(dc, color);
    let t: Vec<u16> = s.encode_utf16().collect();
    TextOutW(dc, x, y, t.as_ptr(), t.len() as i32);
}
fn format_rate(n: f64) -> String {
    if n >= 1048576. {
        format!("{:.1} MiB/s", n / 1048576.)
    } else if n >= 1024. {
        format!("{:.1} KiB/s", n / 1024.)
    } else {
        format!("{n:.0} B/s")
    }
}
unsafe fn paint(
    h: HWND,
    pos: (i32, i32),
    data: &VecDeque<(Instant, [f64; 4])>,
    alpha: u8,
    name: &str,
    disk: &str,
    multiple: bool,
) -> bool {
    let dc = CreateCompatibleDC(null_mut());
    if dc.is_null() {
        return false;
    }
    let mut info: BITMAPINFO = zeroed();
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: WIDTH,
        biHeight: -HEIGHT,
        biPlanes: 1,
        biBitCount: 32,
        ..zeroed()
    };
    let mut raw = null_mut();
    let bm = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut raw, null_mut(), 0);
    if bm.is_null() {
        DeleteDC(dc);
        return false;
    }
    let old = SelectObject(dc, bm);
    let pixels = std::slice::from_raw_parts_mut(raw as *mut u32, (WIDTH * HEIGHT) as usize);
    pixels.fill(0);
    let font = CreateFontW(-15, 0, 0, 0, 500, 0, 0, 0, 1, 0, 0, 4, 0, w!("Consolas"));
    let prev = SelectObject(dc, font);
    SetBkMode(dc, TRANSPARENT as i32);
    label(
        dc,
        14,
        9,
        0xc9e4ff,
        &name.chars().take(27).collect::<String>(),
    );
    let (end, last) = data.back().unwrap();
    for (i, (key, c)) in [
        ("CPU", 0xffbf62),
        ("RAM", 0xff9ed0),
        ("RX", 0xbce765),
        ("TX", 0x67caff),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 33 + 22 * i as i32;
        label(dc, 14, y, c, key);
        label(
            dc,
            54,
            y,
            0xffffff,
            &if i < 2 {
                format!("{:.1}%", last[i])
            } else {
                format_rate(last[i])
            },
        );
        let scale = if i < 2 {
            100.
        } else {
            data.iter().map(|v| v.1[i]).fold(1., f64::max)
        };
        let pen = CreatePen(PS_SOLID, 2, c);
        let oldpen = SelectObject(dc, pen);
        let mut prev = None;
        for (t, values) in data {
            let x = 264 - ((end.duration_since(*t).as_secs_f64() / 60.).min(1.) * 103.) as i32;
            let yy = y + 16 - (values[i] * 15. / scale) as i32;
            if prev.is_none_or(|a| t.duration_since(a).as_secs() > 8) {
                MoveToEx(dc, x, yy, null_mut());
            }
            LineTo(dc, x, yy);
            prev = Some(*t);
        }
        LineTo(dc, 266, y + 16 - (last[i] * 15. / scale) as i32);
        SelectObject(dc, oldpen);
        DeleteObject(pen);
    }
    let x = if multiple { 32 } else { 14 };
    label(dc, x, 122, 0xe4daca, "Disk");
    let short = if disk.chars().count() > 24 {
        let suffix = disk.chars().rev().take(12).collect::<Vec<_>>();
        format!(
            "{}…{}",
            disk.chars().take(11).collect::<String>(),
            suffix.into_iter().rev().collect::<String>()
        )
    } else {
        disk.to_owned()
    };
    label(dc, x + 42, 122, 0xffffff, &short);
    GdiFlush();
    // Convert GDI's black background into premultiplied translucent navy.
    for (n, px) in pixels.iter_mut().enumerate() {
        let x = n as i32 % WIDTH;
        let y = n as i32 / WIDTH;
        let dx = (9 - x).max(x - WIDTH + 10).max(0);
        let dy = (9 - y).max(y - HEIGHT + 10).max(0);
        if dx * dx + dy * dy > 81 {
            *px = 0;
            continue;
        }
        let a = alpha as u32;
        if *px & 0xffffff == 0 {
            *px = (a << 24) | ((10 * a / 255) << 16) | ((22 * a / 255) << 8) | (37 * a / 255)
        } else {
            *px |= 0xff000000
        }
    }
    let ok = UpdateLayeredWindow(
        h,
        null_mut(),
        &POINT { x: pos.0, y: pos.1 },
        &SIZE {
            cx: WIDTH,
            cy: HEIGHT,
        },
        dc,
        &POINT { x: 0, y: 0 },
        0,
        &BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: 1,
        },
        ULW_ALPHA,
    );
    SelectObject(dc, prev);
    DeleteObject(font);
    SelectObject(dc, old);
    DeleteObject(bm);
    DeleteDC(dc);
    ok != 0
}
