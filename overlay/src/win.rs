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
use placement::{Frame, Preference, WIDTH};
use std::{
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    rc::Rc,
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
pub fn start(shared: Shared, wake: mpsc::SyncSender<Input>) {
    std::thread::spawn(move || unsafe { run_ui(shared, wake) });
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
    server: Arc<str>,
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
    resize: HWND,
    scaled: Option<layer::Scaled>,
    preference: Preference,
    h: HWND,
    stamp: Option<Rc<Stamp>>,
    confirmed_at: Instant,
    frame: Frame,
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
                server: Arc::default(),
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
    fn popup_pos(&self) -> (i32, i32) {
        (
            self.frame.pos.0 + (self.frame.width - WIDTH).min(0),
            self.frame.pos.1,
        )
    }

    unsafe fn create(module: HINSTANCE, owner: HWND, frame: Frame) -> Option<Self> {
        let h = CreateWindowExW(
            PASSIVE,
            CLASS,
            w!("SSH Glass"),
            WS_POPUP,
            frame.pos.0,
            frame.pos.1,
            frame.width,
            frame.height,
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
            grip: grip::create(module, h, false),
            resize: grip::create(module, h, true),
            scaled: None,
            preference: Preference::default(),
            arrow: null_mut(),
            stamp: None,
            confirmed_at: Instant::now(),
            frame,
        })
    }

    unsafe fn update(
        &mut self,
        module: HINSTANCE,
        frame: Frame,
        panel: &Panel,
        restore: bool,
    ) -> bool {
        let first = self.stamp.is_none();
        let stamp = &panel.stamp;
        let resized = frame.width != self.frame.width || frame.height != self.frame.height;
        let full = resized
            || restore
            || self
                .stamp
                .as_ref()
                .is_none_or(|old| !Rc::ptr_eq(old, stamp));
        let pos = frame.pos;
        let moved = self.frame.pos != pos;
        if full || panel.changed {
            let partial = !full && !moved;
            let presented = if frame.width == WIDTH {
                self.scaled = None;
                panel.layer.present(self.h, pos, partial)
            } else {
                if self
                    .scaled
                    .as_ref()
                    .is_none_or(|s| !s.matches(frame, stamp.height()))
                {
                    self.scaled = layer::Scaled::new(frame, stamp.height());
                }
                self.scaled
                    .as_mut()
                    .is_some_and(|s| s.present(&panel.layer, self.h, frame, partial))
            };
            if !presented {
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
        if full {
            self.stamp = Some(Rc::clone(stamp));
        }
        let has_arrow = !self.arrow.is_null();
        if first || moved || resized || restore || stamp.multiple != has_arrow {
            self.frame = frame;
            grip::place(self.grip, frame, WIDTH - 41, 6, 31, 22);
            grip::place(self.resize, frame, 0, stamp.height() - 12, 16, 12);
            disk_menu::place(self, module, stamp.multiple);
        }
        true
    }
}

// Every window has independent native controls. The GUI thread paints a
// single bitmap per visible connection, then presents it to each owner.
type Panels = HashMap<Key, Panel>;
struct Panel {
    stamp: Rc<Stamp>,
    layer: Layer,
    chart: chart::Chart,
    visited: Option<Instant>,
    changed: bool,
}

impl Panel {
    unsafe fn prepare(
        panels: &mut Panels,
        stamp: Rc<Stamp>,
        samples: Option<chart::Samples>,
        now: Instant,
        frame: bool,
    ) -> Option<&Self> {
        if samples.is_some() && !panels.contains_key(&stamp.key) {
            let layer = Layer::new(stamp.height())?;
            panels.insert(
                stamp.key.clone(),
                Self {
                    stamp: Rc::clone(&stamp),
                    layer,
                    chart: chart::Chart::default(),
                    visited: None,
                    changed: false,
                },
            );
        }
        let panel = panels.get_mut(&stamp.key)?;
        if panel.visited != Some(now) {
            panel.paint(stamp, samples, now, frame)?;
            panel.visited = Some(now);
        }
        Some(panel)
    }

    unsafe fn paint(
        &mut self,
        stamp: Rc<Stamp>,
        samples: Option<chart::Samples>,
        now: Instant,
        frame: bool,
    ) -> Option<()> {
        self.changed = samples.is_some();
        if let Some(samples) = samples {
            if self.layer.height != stamp.height() {
                self.layer = Layer::new(stamp.height())?;
            }
            if self.visited.is_none() || self.stamp.time != stamp.time {
                self.chart.set_samples(samples);
            } else {
                // Repainting labels clears the entire bitmap, including the plots.
                self.chart.invalidate();
            }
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
            self.stamp = stamp;
        }
        let stamp = &self.stamp;
        if self.changed || (frame && stamp.preview.is_none()) {
            let time = if stamp.preview.is_some() {
                stamp.time + Duration::from_millis(350)
            } else {
                now
            };
            let bg = self.layer.bg;
            self.changed |= self.chart.draw(
                time,
                self.layer.pixels(),
                WIDTH as usize,
                bg,
                stamp.theme.metrics,
            );
        }
        Some(())
    }
}

type Snapshot = (Rc<Stamp>, Option<chart::Samples>, Instant);
fn snapshot(
    state: &State,
    raw: &str,
    old_hud: Option<&Hud>,
    panels: &Panels,
    now: Instant,
) -> Option<Snapshot> {
    let old = old_hud.and_then(|hud| hud.stamp.as_ref());
    if raw == settings::TITLE
        && !state.targets.contains_key(raw)
        && let Some(preview) = &state.preview
    {
        if let Some(panel) = panels.get(&Key::default())
            && (panel.visited == Some(now)
                || (panel.stamp.preview.as_ref() == Some(preview)
                    && panel.stamp.theme == state.theme))
        {
            return Some((Rc::clone(&panel.stamp), None, now));
        }
        let (stamp, samples) = Stamp::example(preview, state.theme, now);
        return Some((Rc::new(stamp), Some(samples), now));
    }
    let previous = old_hud.zip(old).and_then(|(hud, stamp)| {
        (state.targets.get(&stamp.title) == Some(&stamp.key))
            .then_some((stamp.title.as_str(), hud.confirmed_at))
    });

    let (title, confirmed_at) = state.titles.for_hud(raw, now, previous)?;
    let key = state.targets.get(title)?;
    let panel = panels.get(key);
    if let Some(panel) = panel
        && panel.visited == Some(now)
    {
        return Some((Rc::clone(&panel.stamp), None, confirmed_at));
    }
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
    if let Some(stamp) = panel.map(|p| &p.stamp)
        && stamp.time == time
        && stamp.top == top
        && stamp.alpha == state.alpha
        && stamp.title == title
        && stamp.mount == mount
        && stamp.disk == disk
        && stamp.multiple == (series.disks.len() > 1)
        && stamp.theme == state.theme
    {
        return Some((Rc::clone(stamp), None, confirmed_at));
    }
    Some((
        Rc::new(Stamp {
            preview: None,
            details: series.details.clone(),
            top,
            time,
            key: key.clone(),
            title: title.to_owned(),
            server: state
                .lookups
                .get(key)
                .map(|a| a.server.clone())
                .unwrap_or_default(),
            alpha: state.alpha,
            mount: mount.into(),
            disk,
            theme: state.theme,
            multiple: series.disks.len() > 1,
        }),
        Some(series.chart_samples()),
        confirmed_at,
    ))
}

unsafe fn run_ui(shared: Shared, sender: mpsc::SyncSender<Input>) {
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

    let mut huds = HashMap::<HWND, Hud>::new();
    let mut panels = Panels::new();
    let timer = pace::Timer::new();
    let mut watch = pace::WindowWatch::new(pid);
    let mut foreground = null_mut();
    let mut all = Windows { pid, list: vec![] };
    let mut keep = HashSet::new();
    let mut next_frame = Instant::now();
    let mut wake = next_frame;
    let mut animating = false;
    #[cfg(feature = "frame-metrics")]
    let (mut started, mut frames, mut presented) = (Instant::now(), 0u32, 0u32);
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
        let frame = cadence::due(&mut next_frame, now);
        let scan = watch.refresh(now);
        let previous = foreground;
        if scan {
            foreground = GetForegroundWindow();
            all.list.clear();
            EnumWindows(Some(collect), &mut all as *mut _ as isize);
            // Track every visible owner, including duplicates. They have
            // independent grips even when their rendered panel is shared.
            let shown = all.list.iter().map(|(_, title, _)| title.clone()).collect();
            shared.lock().unwrap().titles.set_windows(shown);
        }
        keep.clear();
        animating = false;
        for (owner, raw, p) in &all.list {
            let old_hud = huds.get(owner);
            let Some((stamp, samples, confirmed_at)) =
                snapshot(&shared.lock().unwrap(), raw, old_hud, &panels, now)
            else {
                continue;
            };
            let is_preview = stamp.preview.is_some();
            let (bounds, pref) = match old_hud {
                Some(hud)
                    if !scan
                        && !grip::active()
                        && hud.stamp.as_ref().is_some_and(|s| {
                            s.height() == stamp.height()
                                && s.server == stamp.server
                                && s.preview.is_some() == is_preview
                        }) =>
                {
                    (hud.frame, hud.preference)
                }
                _ => {
                    let area = placement::Area::new(
                        (p.left, p.top, p.right, p.bottom),
                        GetDpiForWindow(*owner),
                        stamp.height(),
                    )
                    .with_pane_header(!is_preview && *raw != stamp.title);
                    let Some(result) = grip::position(&area, old_hud, &stamp, &shared, &sender)
                    else {
                        continue;
                    };
                    result
                }
            };
            let Some(panel) = Panel::prepare(&mut panels, stamp, samples, now, frame) else {
                continue;
            };
            let hud = match huds.entry(*owner) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    let Some(h) = Hud::create(module, *owner, bounds) else {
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
            hud.preference = pref;
            if !hud.update(module, bounds, panel, restore) {
                continue;
            }
            animating |= !is_preview;
            #[cfg(feature = "frame-metrics")]
            if frame && panel.changed {
                presented += 1;
            }
            keep.insert(*owner);
        }
        huds.retain(|o, _| keep.contains(o));
        panels.retain(|_, panel| panel.visited == Some(now));
        // Only the dedicated Windows benchmark build emits frame counts.
        #[cfg(feature = "frame-metrics")]
        if huds.len() != 8 || panels.len() != 8 {
            (started, frames, presented) = (now, 0, 0);
        } else if frame {
            frames += 1;
            let seconds = now.duration_since(started).as_secs_f64();
            if seconds >= 5. {
                eprintln!("frames {frames} {seconds:.6} {presented}");
                (started, frames, presented) = (now, 0, 0);
            }
        }
        menu.update(&huds, &shared, module);
        hover.update(&huds, &panels, &menu, module, now, &shared);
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
    // Diagonal marks leave the disk percentage clear on the opposite edge.
    for length in [5, 9] {
        for x in 0..length {
            let y = stamp.height() - 5 - length + x;
            FillRect(
                dc,
                &RECT {
                    left: 4 + x,
                    top: y,
                    right: 5 + x,
                    bottom: y + 1,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detached_windows_share_a_panel_only_for_the_same_connection() {
        let mut state = State::default();
        let mut panels = Panels::new();
        let now = Instant::now();
        let tree = json!([
            {"label":"lab","id":"a","connectionId":"c1","terminalIds":["t1","t2","t3"],"connectionState":"active"},
            {"label":"dev","id":"b","connectionId":"c2","terminalIds":["t4"],"connectionState":"active"}
        ]);
        state.targets = resolve(&tree);
        state.titles.set_tree(&tree);
        state
            .titles
            .set_windows(vec!["lab".into(), "lab (2)".into(), "dev".into()]);
        for (label, usage) in [("lab", 25.), ("dev", 75.)] {
            let series = state.stats.entry(state.targets[label].clone()).or_default();
            series.push_sample(Sample {
                time: now,
                values: [usage; 4],
                poll: PollInterval::default(),
            });
        }
        let (stamp, samples, _) = snapshot(&state, "lab", None, &panels, now).unwrap();
        let first = Rc::clone(&stamp);
        // Use memory DCs, without creating desktop windows or opening SSH.
        unsafe { Panel::prepare(&mut panels, stamp, samples, now, true) }.unwrap();
        let (stamp, samples, _) = snapshot(&state, "lab (2)", None, &panels, now).unwrap();
        assert!(samples.is_none() && Rc::ptr_eq(&first, &stamp));
        let (stamp, samples, _) = snapshot(&state, "dev", None, &panels, now).unwrap();
        assert!(!Rc::ptr_eq(&first, &stamp));
        unsafe { Panel::prepare(&mut panels, stamp, samples, now, true) }.unwrap();
        assert_eq!(panels.len(), 2);
        assert_eq!(panels[&state.targets["lab"]].chart.latest().values[0], 25.);
        assert_eq!(panels[&state.targets["dev"]].chart.latest().values[0], 75.);
        assert!(!panels.contains_key(&Key::default()));
        let later = now + Duration::from_millis(33);
        state.alpha = 127;
        let (changed, samples, _) = snapshot(&state, "lab (2)", None, &panels, later).unwrap();
        assert!(!Rc::ptr_eq(&first, &changed));
        unsafe { Panel::prepare(&mut panels, changed, samples, later, true) }.unwrap();
        let (synced, samples, _) = snapshot(&state, "lab", None, &panels, later).unwrap();
        assert_eq!(synced.alpha, 127);
        assert!(samples.is_none());
        panels.retain(|_, p| p.visited == Some(later));
        assert_eq!(panels.len(), 1);
        assert!(panels.contains_key(&first.key));
    }
}
