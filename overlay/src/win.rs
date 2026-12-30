// All HWND and GDI resources live on this thread. The protocol thread never calls Win32.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
#[path = "win_disk.rs"]
mod disk_menu;
#[path = "win_grip.rs"]
mod grip;
#[path = "win_layer.rs"]
mod layer;
#[path = "win_pace.rs"]
mod pace;
use layer::Layer;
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
struct Stamp {
    time: Instant,
    key: Key,
    title: String,
    alpha: u8,
    mount: String,
    disk: String,
    multiple: bool,
}
struct Hud {
    arrow: HWND,
    grip: HWND,
    h: HWND,
    stamp: Option<Stamp>,
    layer: Layer,
    chart: chart::Chart,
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
impl Hud {
    unsafe fn create(
        module: HINSTANCE,
        class: *const u16,
        owner: HWND,
        pos: (i32, i32),
    ) -> Option<Self> {
        let layer = Layer::new(HEIGHT)?;
        let h = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class,
            w!("SSH Glass"),
            WS_POPUP,
            pos.0,
            pos.1,
            WIDTH,
            HEIGHT,
            owner,
            null_mut(),
            module,
            null(),
        );
        if h.is_null() {
            return None;
        }
        Some(Self {
            h,
            grip: grip::create(module, h),
            arrow: null_mut(),
            stamp: None,
            layer,
            chart: chart::Chart::default(),
            pos,
        })
    }

    unsafe fn update(
        &mut self,
        module: HINSTANCE,
        pos: (i32, i32),
        change: Option<(Stamp, chart::Samples)>,
        frame: Option<Instant>,
    ) -> bool {
        let first = self.stamp.is_none();
        let full = change.is_some();
        let mut repaint = full;
        let moved = self.pos != pos;
        let mut controls = first || moved;
        if let Some((stamp, samples)) = change {
            if self.stamp.as_ref().is_some_and(|old| old.key != stamp.key) {
                self.chart = chart::Chart::default();
            }
            if self
                .stamp
                .as_ref()
                .is_none_or(|old| old.time != stamp.time || old.key != stamp.key)
            {
                self.chart.set_samples(samples);
            }
            let has_arrow = !self.arrow.is_null();
            controls |= stamp.multiple != has_arrow;
            self.layer
                .paint(stamp.alpha, |dc| labels(dc, self.chart.latest(), &stamp));
            self.stamp = Some(stamp);
        }
        if full || frame.is_some() {
            let now = frame.unwrap_or_else(Instant::now);
            let bg = self.layer.bg;
            repaint |= self
                .chart
                .draw(now, self.layer.pixels(), WIDTH as usize, bg);
        }
        if repaint {
            if !self.layer.present(self.h, pos, !full && !moved) {
                return false;
            }
            if first {
                ShowWindow(self.h, SW_SHOWNOACTIVATE);
            }
        } else if moved
            && SetWindowPos(
                self.h,
                null_mut(),
                pos.0,
                pos.1,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
            ) == 0
        {
            return false;
        }
        if controls {
            self.pos = pos;
            grip::move_to(self.grip, pos);
            disk_menu::place(self, module, self.stamp.as_ref().unwrap().multiple);
        }
        true
    }
}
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
    let mut menu = disk_menu::Menu::default();
    let mut offsets = HashMap::new();
    let mut huds = HashMap::<HWND, Hud>::new();
    let timer = pace::Timer::new();
    let mut watch = pace::WindowWatch::new(pid);
    let mut all = Windows { pid, list: vec![] };
    let mut keep = HashSet::new();
    let mut next_frame = Instant::now();
    let mut wake = next_frame;
    loop {
        let mut msg = zeroed();
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            if menu.input(&msg, &shared) {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let now = Instant::now();
        if now < wake && !(huds.is_empty() && watch.pending()) {
            timer.wait(wake - now, !huds.is_empty());
            continue;
        }
        let frame = cadence::due(&mut next_frame, now).then_some(now);
        let scan = watch.refresh(now);
        if scan {
            all.list.clear();
            EnumWindows(Some(collect), &mut all as *mut _ as isize);
            let mut shown = HashSet::new();
            let mut duplicates = HashSet::new();
            for (_, title, _) in &all.list {
                if !shown.insert(title.clone()) {
                    duplicates.insert(title.clone());
                }
            }
            all.list.retain(|(_, title, _)| !duplicates.contains(title));
            shown.retain(|n| !duplicates.contains(n));
            shared.lock().unwrap().visible = shown;
            offsets.retain(|h, _| IsWindow(*h) != 0);
        }
        keep.clear();
        for (owner, title, p) in &all.list {
            let change = {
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
                let old = huds.get(owner).and_then(|hud| hud.stamp.as_ref());
                let changed = old.is_none_or(|stamp| {
                    stamp.time != *time
                        || stamp.key != *key
                        || stamp.alpha != state.alpha
                        || stamp.title != *title
                        || stamp.mount != series.mount
                });
                changed.then(|| {
                    (
                        Stamp {
                            time: *time,
                            key: key.clone(),
                            title: title.clone(),
                            alpha: state.alpha,
                            mount: series.mount.clone(),
                            disk: series.disk(),
                            multiple: series.disks.len() > 1,
                        },
                        series.points.clone(),
                    )
                })
            };
            let pos = match huds.get(owner) {
                Some(hud) if !scan && !grip::active() => hud.pos,
                previous => grip::position(
                    *owner,
                    previous.map_or(null_mut(), |h| h.grip),
                    p,
                    &mut offsets,
                ),
            };
            let hud = match huds.entry(*owner) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    let Some(h) = Hud::create(module, class, *owner, pos) else {
                        continue;
                    };
                    e.insert(h)
                }
            };
            if (scan && IsWindow(hud.h) == 0) || !hud.update(module, pos, change, frame) {
                continue;
            }
            keep.insert(*owner);
        }
        huds.retain(|o, _| keep.contains(o));
        menu.update(&huds, &shared, module);
        wake = if huds.is_empty() {
            now + Duration::from_millis(200)
        } else if grip::dragging() {
            next_frame.min(now + Duration::from_millis(12))
        } else {
            next_frame
        };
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
unsafe fn labels(dc: HDC, last: &[f64; 4], stamp: &Stamp) {
    label(
        dc,
        14,
        9,
        0xc9e4ff,
        &stamp.title.chars().take(27).collect::<String>(),
    );
    for (i, key) in ["CPU", "RAM", "RX", "TX"].into_iter().enumerate() {
        let c = chart::COLORS[i].swap_bytes() >> 8;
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
    }
    let x = if stamp.multiple { 32 } else { 14 };
    label(dc, x, 122, 0xe4daca, "Disk");
    let disk = stamp.disk.as_str();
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
}
