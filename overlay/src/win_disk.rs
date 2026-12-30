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
            paint_target(h);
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
        SetLayeredWindowAttributes(hud.arrow, 0, 1, LWA_ALPHA);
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
    items: Vec<(String, Disk)>,
    selected: String,
    cursor: Option<usize>,
    first: usize,
    rows: usize,
    layer: Layer,
    alpha: u8,
    theme: Theme,
    pos: (i32, i32),
    hud_pos: (i32, i32),
    hud_height: i32,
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
    // Fit details around both cards, even when the menu opened above its HUD.
    pub(super) fn span(&self, owner: HWND, pos: (i32, i32), height: i32) -> ((i32, i32), i32) {
        if let Some(p) = &self.0
            && p.owner == owner
        {
            let top = pos.1.min(p.pos.1);
            let bottom = (pos.1 + height).max(p.pos.1 + p.height());
            ((pos.0, top), bottom - top)
        } else {
            (pos, height)
        }
    }

    pub(super) unsafe fn hovered(&self, point: POINT) -> Option<tip::Target<'_>> {
        let p = self.0.as_ref()?;
        let y = point.y - p.pos.1 - PAD;
        if !(0..ROW * p.rows as i32).contains(&y)
            || !meter::hit(point.x - p.pos.0, y % ROW - ROW / 2)
            || WindowFromPoint(point) != p.h
        {
            return None;
        }
        let (path, disk) = &p.items[p.first + (y / ROW) as usize];
        let (pos, height) = self.span(p.owner, p.hud_pos, p.hud_height);
        Some(tip::Target {
            parent: p.h,
            path: Some(path),
            key: &p.key,
            layer: &p.layer,
            view: tip::View {
                data: tip::Data::Disk(disk.capacity?),
                theme: p.theme,
                alpha: p.alpha,
                pos,
                height,
            },
        })
    }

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
    fn height(&self) -> i32 {
        PAD * 2 + ROW * self.rows as i32
    }

    unsafe fn open(owner: HWND, hud: &Hud, module: HINSTANCE, shared: &Shared) -> Option<Self> {
        let stamp = hud.stamp.as_ref()?;
        let items: Vec<_> = {
            let s = shared.lock().unwrap();
            let series = s.stats.get(&stamp.key)?;
            series.disks.iter().map(|(k, v)| (k.clone(), *v)).collect()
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
            theme: stamp.theme,
            pos: (0, 0),
            hud_pos: hud.pos,
            hud_height: hud.layer.height,
            dirty: true,
        };
        p.pos = anchor(hud.h, hud.pos, hud.layer.height, p.height());
        if !p.paint() {
            return None;
        }
        ShowWindow(h, SW_SHOW);
        SetForegroundWindow(h);
        SetFocus(h);
        Some(p)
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
            for ((_, disk), latest) in self.items.iter_mut().zip(series.disks.values()) {
                self.dirty |= disk.pct != latest.pct;
                *disk = *latest;
            }
            self.sample = stamp.time;
        }
        if hud.pos != self.hud_pos || hud.layer.height != self.hud_height {
            self.hud_pos = hud.pos;
            self.hud_height = hud.layer.height;
            self.pos = anchor(hud.h, hud.pos, self.hud_height, self.height());
            self.dirty = true;
        }
        if self.selected != stamp.mount || self.alpha != stamp.alpha || self.theme != stamp.theme {
            self.theme = stamp.theme;
            self.selected.clone_from(&stamp.mount);
            self.alpha = stamp.alpha;
            self.dirty = true;
        }
        !self.dirty || self.paint()
    }

    unsafe fn paint(&mut self) -> bool {
        let visible = &self.items[self.first..self.first + self.rows];
        let theme = self.theme;
        self.layer.paint(self.alpha, theme, |dc| {
            let pen = CreatePen(PS_SOLID, 2, bgr(theme.accent));
            let old = SelectObject(dc, pen);
            for (i, (path, disk)) in visible.iter().enumerate() {
                let y = PAD + i as i32 * ROW;
                let selected = path == &self.selected;
                if selected {
                    MoveToEx(dc, 12, y + 14, null_mut());
                    LineTo(dc, 16, y + 18);
                    LineTo(dc, 23, y + 10);
                }
                disk_labels(dc, 32, y + ROW / 2, theme, path, Some(disk.pct), selected);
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
            let tint = chart::over(theme.accent, bg, strength);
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
        for (i, (_, disk)) in visible.iter().enumerate() {
            let center = PAD + i as i32 * ROW + ROW / 2;
            meter::draw(
                pixels,
                WIDTH as usize,
                center as usize,
                theme,
                Some(disk.pct),
            );
        }
        if self.items.len() > self.rows {
            let track = ROW as usize * self.rows;
            let thumb = (track * self.rows / self.items.len()).max(10);
            let start =
                PAD as usize + (track - thumb) * self.first / (self.items.len() - self.rows);
            for y in start..start + thumb {
                let idx = (y + 1) * WIDTH as usize - 5;
                pixels[idx..idx + 2].fill(0xff000000 | theme.muted);
            }
        }
        self.dirty = false;
        self.layer.present(self.h, self.pos, false)
    }
}
