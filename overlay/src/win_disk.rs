// The small arrow and its open list accept clicks. The HUD stays transparent to input.
use super::*;
use std::cell::Cell;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

const CLASS: *const u16 = w!("OxideGlassDisk");
const LIST_CLASS: *const u16 = w!("OxideGlassList");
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
        lpszClassName: LIST_CLASS,
        hInstance: module,
        lpfnWndProc: Some(DefWindowProcW),
        hCursor: LoadCursorW(null_mut(), IDC_HAND),
        ..zeroed()
    }) != 0
        && RegisterClassW(&WNDCLASSW {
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

// A modeless tool window uses the HUD's normal pump, including when the
// pointer is stationary. Never enter TrackPopupMenu's nested message loop.
const ROW: i32 = 29;
const PAD: i32 = 5;
const MAX_ROWS: usize = 8;

#[derive(Default)]
pub struct Menu(Option<Popup>);
struct Popup {
    h: HWND,
    owner: HWND,
    arrow: HWND,
    key: Key,
    title: String,
    sample: Instant,
    items: Vec<(String, String)>,
    selected: String,
    cursor: Option<usize>,
    first: usize,
    rows: usize,
    layer: Layer,
    alpha: u8,
    pos: (i32, i32),
    hud_pos: (i32, i32),
    dirty: bool,
}
impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(self.h) != 0 {
                if GetForegroundWindow() == self.h
                    && IsWindow(self.owner) != 0
                    && IsIconic(self.owner) == 0
                {
                    SetForegroundWindow(self.owner);
                }
                DestroyWindow(self.h);
            }
        }
    }
}

impl Menu {
    pub unsafe fn update(&mut self, huds: &HashMap<HWND, Hud>, shared: &Shared, module: HINSTANCE) {
        let clicked = CLICK.replace(null_mut());
        if !clicked.is_null() {
            let same = self.0.as_ref().is_some_and(|p| p.arrow == clicked);
            self.0 = None;
            if !same && let Some((&owner, hud)) = huds.iter().find(|(_, h)| h.arrow == clicked) {
                self.0 = Popup::open(owner, hud, module, shared);
            }
            return;
        }
        if let Some(p) = &mut self.0
            && !p.refresh(huds, shared)
        {
            self.0 = None;
        }
    }

    pub unsafe fn input(&mut self, msg: &MSG, shared: &Shared) -> bool {
        let Some(p) = self.0.as_mut() else {
            return false;
        };
        if msg.hwnd != p.h {
            return false;
        }
        let row = || {
            let y = (msg.lParam >> 16) as i16 as i32 - PAD;
            (0..ROW * p.rows as i32)
                .contains(&y)
                .then(|| p.first + (y / ROW) as usize)
        };
        let pick = match msg.message {
            WM_MOUSEMOVE => {
                let next = row();
                if next != p.cursor {
                    p.cursor = next;
                    p.dirty = true;
                }
                return true;
            }
            WM_MOUSEWHEEL => {
                let steps = (msg.wParam >> 16) as i16;
                let top = p.first.saturating_add_signed(-3 * steps.signum() as isize);
                p.first = top.min(p.items.len() - p.rows);
                p.cursor = None;
                p.dirty = true;
                return true;
            }
            WM_LBUTTONUP => row(),
            WM_RBUTTONUP | WM_CLOSE => None,
            WM_KEYDOWN => match msg.wParam as u16 {
                VK_ESCAPE => None,
                VK_RETURN | VK_SPACE => p.cursor,
                key => {
                    let i = p.cursor.unwrap_or(p.first);
                    let next = match key {
                        VK_UP => i.saturating_sub(1),
                        VK_DOWN => i + 1,
                        VK_HOME => 0,
                        VK_END => p.items.len() - 1,
                        VK_PRIOR => i.saturating_sub(p.rows),
                        VK_NEXT => i + p.rows,
                        _ => return false,
                    }
                    .min(p.items.len() - 1);
                    p.first = p.first.clamp((next + 1).saturating_sub(p.rows), next);
                    p.cursor = Some(next);
                    p.dirty = true;
                    return true;
                }
            },
            _ => return false,
        };
        if let Some((path, _)) = pick.and_then(|idx| p.items.get(idx)) {
            let mut s = shared.lock().unwrap();
            if s.targets.get(&p.title) == Some(&p.key)
                && let Some(series) = s.stats.get_mut(&p.key)
            {
                series.choose(path.clone());
            }
        }
        self.0 = None;
        true
    }
}
impl Popup {
    unsafe fn open(owner: HWND, hud: &Hud, module: HINSTANCE, shared: &Shared) -> Option<Self> {
        let stamp = hud.stamp.as_ref()?;
        let items: Vec<_> = {
            let s = shared.lock().unwrap();
            let series = s.stats.get(&stamp.key)?;
            series
                .disks
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        };
        if items.len() < 2 {
            return None;
        }
        let rows = items.len().min(MAX_ROWS);
        let cursor = items
            .iter()
            .position(|(path, _)| path == &stamp.mount)
            .or(Some(0));
        let first = (cursor.unwrap_or(0) + 1).saturating_sub(rows);
        let layer = Layer::new(PAD * 2 + ROW * rows as i32)?;
        let h = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW,
            LIST_CLASS,
            w!("SSH Glass disks"),
            WS_POPUP,
            0,
            0,
            WIDTH,
            ROW,
            hud.h,
            null_mut(),
            module,
            null(),
        );
        if h.is_null() {
            return None;
        }
        let mut p = Self {
            h,
            owner,
            arrow: hud.arrow,
            key: stamp.key.clone(),
            title: stamp.title.clone(),
            sample: stamp.time,
            selected: stamp.mount.clone(),
            items,
            cursor,
            rows,
            first,
            layer,
            alpha: stamp.alpha,
            pos: (0, 0),
            hud_pos: hud.pos,
            dirty: true,
        };
        p.pos = p.anchor(hud);
        if !p.paint() {
            return None;
        }
        ShowWindow(h, SW_SHOW);
        SetForegroundWindow(h);
        SetFocus(h);
        Some(p)
    }

    unsafe fn anchor(&self, hud: &Hud) -> (i32, i32) {
        let (x, y) = hud.pos;
        let height = PAD * 2 + ROW * self.rows as i32;
        let mut monitor: MONITORINFO = zeroed();
        monitor.cbSize = size_of::<MONITORINFO>() as u32;
        let below = y + HEIGHT + 4;
        if GetMonitorInfoW(
            MonitorFromWindow(hud.h, MONITOR_DEFAULTTONEAREST),
            &mut monitor,
        ) == 0
        {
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

    unsafe fn refresh(&mut self, huds: &HashMap<HWND, Hud>, shared: &Shared) -> bool {
        let Some(hud) = huds.get(&self.owner) else {
            return false;
        };
        let Some(stamp) = &hud.stamp else {
            return false;
        };
        if hud.arrow != self.arrow
            || stamp.key != self.key
            || stamp.title != self.title
            || GetForegroundWindow() != self.h
            || grip::dragging()
        {
            return false;
        }
        if stamp.time != self.sample {
            let s = shared.lock().unwrap();
            let Some(series) = s.stats.get(&self.key) else {
                return false;
            };
            // A row must never change its mount under a pending click.
            if !series.disks.keys().eq(self.items.iter().map(|(k, _)| k)) {
                return false;
            }
            for ((_, pct), latest) in self.items.iter_mut().zip(series.disks.values()) {
                if pct != latest {
                    pct.clone_from(latest);
                    self.dirty = true;
                }
            }
            self.sample = stamp.time;
        }
        if hud.pos != self.hud_pos {
            self.hud_pos = hud.pos;
            self.pos = self.anchor(hud);
            self.dirty = true;
        }
        if self.selected != stamp.mount || self.alpha != stamp.alpha {
            self.selected.clone_from(&stamp.mount);
            self.alpha = stamp.alpha;
            self.dirty = true;
        }
        !self.dirty || self.paint()
    }

    unsafe fn paint(&mut self) -> bool {
        let visible = &self.items[self.first..self.first + self.rows];
        self.layer.paint(self.alpha, |dc| {
            let pen = CreatePen(PS_SOLID, 2, 0xffbf62);
            let old = SelectObject(dc, pen);
            for (i, (path, pct)) in visible.iter().enumerate() {
                let y = PAD + i as i32 * ROW;
                let selected = path == &self.selected;
                let color = if selected { 0xffbf62 } else { 0xf7ede1 };
                if selected {
                    MoveToEx(dc, 12, y + 14, null_mut());
                    LineTo(dc, 16, y + 18);
                    LineTo(dc, 23, y + 10);
                }
                let mut name: Vec<_> = path.encode_utf16().collect();
                let mut rect = RECT {
                    left: 32,
                    top: y,
                    right: 208,
                    bottom: y + ROW,
                };
                SetTextColor(dc, color);
                DrawTextW(
                    dc,
                    name.as_mut_ptr(),
                    name.len() as i32,
                    &mut rect,
                    DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_END_ELLIPSIS,
                );
                label(dc, WIDTH - 18 - 8 * pct.len() as i32, y + 6, color, pct);
            }
            SelectObject(dc, old);
            DeleteObject(pen);
        });
        let bg = self.layer.bg;
        let pixels = self.layer.pixels();
        for (i, (path, _)) in visible.iter().enumerate() {
            let strength = if self.cursor == Some(i + self.first) {
                55
            } else if *path == self.selected {
                27
            } else {
                continue;
            };
            let tint = chart::over(0x57baff, bg, strength);
            let start = (PAD + i as i32 * ROW) as usize;
            for dy in 1..ROW - 1 {
                let inset = 6 + (4 - dy).max(dy - ROW + 5).max(0);
                let base = (start + dy as usize) * WIDTH as usize;
                for px in &mut pixels[base + inset as usize..base + (WIDTH - inset) as usize] {
                    if *px == bg {
                        *px = tint;
                    }
                }
            }
        }
        if self.items.len() > self.rows {
            let track = ROW as usize * self.rows;
            let thumb = (track * self.rows / self.items.len()).max(10);
            let start =
                PAD as usize + (track - thumb) * self.first / (self.items.len() - self.rows);
            for y in start..start + thumb {
                let idx = (y + 1) * WIDTH as usize - 5;
                pixels[idx..idx + 2].fill(0xff79a5c1);
            }
        }
        self.dirty = false;
        self.layer.present(self.h, self.pos, false)
    }
}
