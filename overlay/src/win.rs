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
#[path = "win_tip.rs"]
mod tip;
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
    details: details::Details,
    top: processes::Options,
    preview: Option<settings::Preview>,
    time: Instant,
    key: Key,
    title: String,
    alpha: u8,
    mount: String,
    disk: Option<Disk>,
    theme: Theme,
    multiple: bool,
}
struct Hud {
    arrow: HWND,
    grip: HWND,
    h: HWND,
    stamp: Option<Stamp>,
    confirmed_at: Instant,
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
const CLASS: *const u16 = w!("OxideGlassV1");
const PASSIVE: u32 = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
const WIDTH: i32 = 282;
const BASE_HEIGHT: i32 = 150;
const DETAIL_STEP: i32 = 20;
impl Stamp {
    fn height(&self) -> i32 {
        BASE_HEIGHT + DETAIL_STEP * self.details.rows.len() as i32
    }

    fn example(preview: &settings::Preview, theme: Theme, now: Instant) -> (Self, chart::Samples) {
        // A fixed local timeline keeps the preview still and works even on
        // machines that have been running for less than a full chart window.
        let poll = preview.poll;
        let samples = (0..=20)
            .map(|i| {
                let x = f64::from(i);
                Sample {
                    time: now + poll.period() * i,
                    poll,
                    values: if i == 20 {
                        [23.4, 56.7, 1.2 * 1048576., 82. * 1024.]
                    } else {
                        [
                            32. + 18. * x.sin(),
                            48. + x * 0.45,
                            120000. * (1. + x * 3. % 14.),
                            15000. * (1. + x * 7. % 11.),
                        ]
                    },
                }
            })
            .collect();
        (
            Self {
                time: now + poll.chart_window(),
                // Real SSH node and connection IDs are always non-empty.
                key: Key {
                    node: String::new(),
                    connection: String::new(),
                },
                title: "Preview".into(),
                alpha: (preview.opacity.clamp(10, 100) * 255 / 100) as u8,
                mount: preview.mount.clone(),
                disk: Some(Disk::percent(62)),
                theme,
                multiple: false,
                details: preview.fields.example(),
                top: preview.top,
                preview: Some(preview.clone()),
            },
            samples,
        )
    }
}
impl Hud {
    unsafe fn create(module: HINSTANCE, owner: HWND, pos: (i32, i32), height: i32) -> Option<Self> {
        let layer = Layer::new(height)?;
        let h = CreateWindowExW(
            PASSIVE,
            CLASS,
            w!("SSH Glass"),
            WS_POPUP,
            pos.0,
            pos.1,
            WIDTH,
            height,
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
            confirmed_at: Instant::now(),
            layer,
            chart: chart::Chart::default(),
            pos,
        })
    }

    unsafe fn update(
        &mut self,
        module: HINSTANCE,
        pos: (i32, i32),
        change: Change,
        frame: Option<Instant>,
        restore: bool,
    ) -> bool {
        let first = self.stamp.is_none();
        let full = change.is_some() || restore;
        let mut repaint = full;
        let moved = self.pos != pos;
        let mut controls = first || moved || restore;
        if let Some((stamp, samples)) = change {
            if self.layer.height != stamp.height() {
                let Some(layer) = Layer::new(stamp.height()) else {
                    return false;
                };
                self.layer = layer;
            }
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
            self.layer.paint(stamp.alpha, stamp.theme, |dc| {
                labels(dc, self.chart.latest(), &stamp)
            });
            let pixels = self.layer.pixels();
            let row = 119 * WIDTH as usize;
            for px in &mut pixels[row + 14..row + 268] {
                *px = chart::over(stamp.theme.muted, *px, 48);
            }
            meter::draw(
                pixels,
                WIDTH as usize,
                meter::CENTER,
                stamp.theme,
                stamp.disk.map(|d| d.pct),
            );
            self.stamp = Some(stamp);
        }
        let stamp = self.stamp.as_ref().unwrap();
        if full || (frame.is_some() && stamp.preview.is_none()) {
            let now = if stamp.preview.is_some() {
                stamp.time + Duration::from_millis(350)
            } else {
                frame.unwrap_or_else(Instant::now)
            };
            let bg = self.layer.bg;
            repaint |= self.chart.draw(
                now,
                self.layer.pixels(),
                WIDTH as usize,
                bg,
                self.stamp.as_ref().unwrap().theme.metrics,
            );
        }
        if repaint {
            if !self.layer.present(self.h, pos, !full && !moved) {
                return false;
            }
            if first || (restore && IsWindowVisible(self.h) == 0) {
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
type Change = Option<(Stamp, chart::Samples)>;
fn snapshot(
    state: &State,
    raw: &str,
    old_hud: Option<&Hud>,
    now: Instant,
) -> Option<(Change, Instant)> {
    let old = old_hud.and_then(|hud| hud.stamp.as_ref());
    if raw == settings::TITLE
        && !state.targets.contains_key(raw)
        && let Some(preview) = &state.preview
    {
        let changed = old.is_none_or(|stamp| {
            stamp.preview.as_ref() != Some(preview) || stamp.theme != state.theme
        });
        return Some((
            changed.then(|| Stamp::example(preview, state.theme, now)),
            now,
        ));
    }
    let previous = old_hud.zip(old).and_then(|(hud, stamp)| {
        (state.targets.get(&stamp.title) == Some(&stamp.key))
            .then_some((stamp.title.as_str(), hud.confirmed_at))
    });

    let (title, confirmed_at) = state.titles.for_hud(raw, now, previous)?;
    let key = state.targets.get(title)?;
    let series = state.stats.get(key)?;
    let last = series.points.back()?;
    let time = last.time;
    if time.elapsed() > last.poll.stale_after() {
        return None;
    }
    let (mount, disk) = series.disk();
    let top = state
        .lookups
        .get(key)
        .map(|access| access.options)
        .unwrap_or_default();
    let changed = old.is_none_or(|stamp| {
        stamp.time != time
            || stamp.top != top
            || stamp.key != *key
            || stamp.alpha != state.alpha
            || stamp.title != title
            || stamp.mount != mount
            || stamp.disk != disk
            || stamp.theme != state.theme
    });
    let change = changed.then(|| {
        (
            Stamp {
                preview: None,
                details: series.details.clone(),
                top,
                time,
                key: key.clone(),
                title: title.to_owned(),
                alpha: state.alpha,
                mount: mount.into(),
                disk,
                theme: state.theme,
                multiple: series.disks.len() > 1,
            },
            series.chart_samples(),
        )
    });

    Some((change, confirmed_at))
}

unsafe fn run_ui(shared: Shared) {
    SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let pid = parent();
    if pid == 0 {
        return;
    }
    let module = GetModuleHandleW(null());
    let wc = WNDCLASSW {
        lpfnWndProc: Some(handler),
        hInstance: module,
        lpszClassName: CLASS,
        ..zeroed()
    };
    if RegisterClassW(&wc) == 0 || !grip::register(module) || !disk_menu::register(module) {
        return;
    }
    let mut menu = disk_menu::Menu::default();
    let mut hover = tip::Hover::default();
    let mut offsets = HashMap::new();
    let mut preview_offsets = HashMap::new();
    let mut huds = HashMap::<HWND, Hud>::new();
    let timer = pace::Timer::new();
    let mut watch = pace::WindowWatch::new(pid);
    let mut foreground = null_mut();
    let mut all = Windows { pid, list: vec![] };
    let mut keep = HashSet::new();
    let mut next_frame = Instant::now();
    let mut wake = next_frame;
    let mut animating = false;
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
        if now < wake && (animating || !(watch.pending() || grip::active())) {
            timer.wait(wake - now, animating);
            continue;
        }
        let frame = cadence::due(&mut next_frame, now).then_some(now);
        let scan = watch.refresh(now);
        let previous = foreground;
        if scan {
            foreground = GetForegroundWindow();
            all.list.clear();
            EnumWindows(Some(collect), &mut all as *mut _ as isize);
            // Each HWND keeps its own layer and grip. Matching terminals on
            // the same SSH node share the sampler and its timestamped series.
            let shown = all.list.iter().map(|(_, title, _)| title.clone()).collect();
            shared.lock().unwrap().titles.set_windows(shown);
            offsets.retain(|h, _| IsWindow(*h) != 0);
            preview_offsets.retain(|h, _| IsWindow(*h) != 0);
        }
        keep.clear();
        animating = false;
        for (owner, raw, p) in &all.list {
            let old_hud = huds.get(owner);
            let Some((change, confirmed_at)) = snapshot(&shared.lock().unwrap(), raw, old_hud, now)
            else {
                continue;
            };
            let stamp = change
                .as_ref()
                .map(|(stamp, _)| stamp)
                .or_else(|| old_hud.and_then(|hud| hud.stamp.as_ref()))
                .unwrap();
            let height = stamp.height();
            if p.bottom - p.top < height + 8 {
                continue;
            }
            let is_preview = stamp.preview.is_some();
            let pos = match old_hud {
                Some(hud)
                    if !scan
                        && !grip::active()
                        && hud.layer.height == height
                        && hud
                            .stamp
                            .as_ref()
                            .is_some_and(|s| s.preview.is_some() == is_preview) =>
                {
                    hud.pos
                }
                previous => grip::position(
                    *owner,
                    previous.map_or(null_mut(), |h| h.grip),
                    p,
                    height,
                    if is_preview {
                        &mut preview_offsets
                    } else {
                        &mut offsets
                    },
                ),
            };
            let hud = match huds.entry(*owner) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    let Some(h) = Hud::create(module, *owner, pos, height) else {
                        continue;
                    };
                    e.insert(h)
                }
            };
            hud.confirmed_at = confirmed_at;
            if scan && IsWindow(hud.h) == 0 {
                continue;
            }
            // An owned popup can be hidden without its HWND being destroyed.
            // Reconcile even on a quiet desktop and republish the whole layer
            // when the terminal regains focus, without changing its Z order.
            let restore = scan
                && (IsWindowVisible(hud.h) == 0
                    || (foreground != previous && foreground == *owner));
            if !hud.update(module, pos, change, frame, restore) {
                continue;
            }
            animating |= !is_preview;
            keep.insert(*owner);
        }
        huds.retain(|o, _| keep.contains(o));
        menu.update(&huds, &shared, module);
        hover.update(&huds, &menu, module, now, &shared);
        animating |= grip::dragging();
        wake = if huds.is_empty() {
            now + Duration::from_millis(200)
        } else if !animating {
            // Static preview only. Avoid the high-resolution animation timer.
            now + Duration::from_millis(80)
        } else if grip::dragging() {
            next_frame.min(now + Duration::from_millis(12))
        } else {
            next_frame
        };
    }
}
// Keep the native click targets separate from the click-through HUD.
// Their glyphs are painted into the HUD, so the surface behind them has
// the same theme and opacity. A nonzero alpha keeps Win32 hit testing.
unsafe fn paint_target(h: HWND) {
    let mut ps = zeroed();
    let dc = BeginPaint(h, &mut ps);
    FillRect(dc, &ps.rcPaint, GetStockObject(BLACK_BRUSH) as HBRUSH);
    EndPaint(h, &ps);
}

fn bgr(rgb: u32) -> u32 {
    rgb.swap_bytes() >> 8
}

unsafe fn text(dc: HDC, left: i32, right: i32, center: i32, color: u32, value: &str, align: u32) {
    // A wrapped value has no label on continuation rows. DrawTextW can
    // still dereference the input pointer when the character count is zero.
    if value.is_empty() {
        return;
    }
    let mut rect = RECT {
        left,
        top: center - 10,
        right,
        bottom: center + 10,
    };
    SetTextColor(dc, bgr(color));
    let mut wide: Vec<u16> = value.encode_utf16().collect();
    DrawTextW(
        dc,
        wide.as_mut_ptr(),
        wide.len() as i32,
        &mut rect,
        DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_END_ELLIPSIS | align,
    );
}

unsafe fn fits(dc: HDC, value: &str, width: i32) -> bool {
    let mut size = zeroed();
    let wide: Vec<_> = value.encode_utf16().collect();
    GetTextExtentPoint32W(dc, wide.as_ptr(), wide.len() as i32, &mut size) != 0 && size.cx <= width
}

unsafe fn disk_labels(
    dc: HDC,
    x: i32,
    center: i32,
    theme: Theme,
    path: &str,
    pct: Option<u16>,
    selected: bool,
) {
    let end = meter::LEFT as i32 - 7;
    let fits = |value: &str| fits(dc, value, end - x);
    // Keep the distinguishing suffix. Measure the actual ellipsis, whose
    // fallback font can be wider than an ASCII character.
    let mut name = path.to_owned();
    if !fits(path) {
        let len = path.chars().count();
        for keep in (2..=len.saturating_sub(1).min(16)).rev() {
            name.clear();
            name.extend(path.chars().take(keep / 2));
            name.push('…');
            name.extend(path.chars().skip(len - keep.div_ceil(2)));
            if fits(&name) {
                break;
            }
        }
    }
    text(
        dc,
        x,
        end,
        center,
        if selected { theme.accent } else { theme.text },
        &name,
        DT_LEFT,
    );
    let label = pct.map_or_else(|| "—".to_owned(), |value| format!("{value}%"));
    text(
        dc,
        (meter::LEFT + meter::WIDTH) as i32 + 3,
        WIDTH - 13,
        center,
        theme.text,
        &label,
        DT_RIGHT,
    );
}

fn format_rate(n: f64) -> String {
    if n >= 1073741824. {
        format!("{:.1} GiB/s", n / 1073741824.)
    } else if n >= 1048576. {
        format!("{:.1} MiB/s", n / 1048576.)
    } else if n >= 1024. {
        format!("{:.1} KiB/s", n / 1024.)
    } else {
        format!("{n:.0} B/s")
    }
}
unsafe fn labels(dc: HDC, last: &Sample, stamp: &Stamp) {
    let theme = stamp.theme;
    let range = format!("Last {}", last.poll.chart_label());
    let end = WIDTH - 45;
    let start = end - range.len() as i32 * 9;
    text(dc, 28, start - 6, 17, theme.text, &stamp.title, DT_LEFT);
    text(dc, start, end, 17, theme.muted, &range, DT_RIGHT);
    let dot = CreateSolidBrush(bgr(theme.accent));
    let old = SelectObject(dc, dot);
    let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
    Ellipse(dc, 14, 14, 21, 21);
    SelectObject(dc, old_pen);
    SelectObject(dc, old);
    DeleteObject(dot);
    let grip = CreateSolidBrush(bgr(theme.muted));
    for x in [249, 255, 261] {
        for y in [13, 19] {
            FillRect(
                dc,
                &RECT {
                    left: x,
                    top: y,
                    right: x + 3,
                    bottom: y + 3,
                },
                grip,
            );
        }
    }
    DeleteObject(grip);
    for (i, key) in ["CPU", "RAM", "RX", "TX"].into_iter().enumerate() {
        let y = 42 + 22 * i as i32;
        text(dc, 14, 53, y, theme.metrics[i], key, DT_LEFT);
        let value = if i < 2 {
            format!("{:.1}%", last.values[i])
        } else {
            format_rate(last.values[i])
        };
        text(dc, 48, 143, y, theme.text, &value, DT_RIGHT);
    }
    if stamp.multiple {
        let pen = CreatePen(PS_SOLID, 2, bgr(theme.muted));
        let old = SelectObject(dc, pen);
        MoveToEx(dc, 12, 131, null_mut());
        LineTo(dc, 17, 136);
        LineTo(dc, 22, 131);
        SelectObject(dc, old);
        DeleteObject(pen);
    }
    let x = if stamp.multiple { 29 } else { 14 };
    text(
        dc,
        x,
        x + 36,
        meter::CENTER as i32,
        theme.muted,
        "Disk",
        DT_LEFT,
    );
    disk_labels(
        dc,
        x + 40,
        meter::CENTER as i32,
        theme,
        &stamp.mount,
        stamp.disk.map(|d| d.pct),
        false,
    );
    for (index, (name, value)) in stamp.details.rows.iter().enumerate() {
        let y = meter::CENTER as i32 + (index as i32 + 1) * DETAIL_STEP;
        let split = if *name == "Boot" { 64 } else { 88 };
        text(dc, 14, split, y, theme.muted, name, DT_LEFT);
        text(dc, split, WIDTH - 13, y, theme.text, value, DT_RIGHT);
    }
}

unsafe fn anchor(h: HWND, (x, y): (i32, i32), parent_height: i32, height: i32) -> (i32, i32) {
    let mut monitor: MONITORINFO = zeroed();
    monitor.cbSize = size_of::<MONITORINFO>() as u32;
    let below = y + parent_height + 4;
    if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut monitor) == 0 {
        return (x, below);
    }
    let area = monitor.rcWork;
    let top = if below + height <= area.bottom {
        below
    } else {
        y - height - 4
    };
    (
        x.min(area.right - WIDTH).max(area.left),
        top.min(area.bottom - height).max(area.top),
    )
}
