// Sample the pointer on the existing frame tick. Never install a mouse hook,
// add a hit target, or activate the tooltip.
use super::*;
use disk::Capacity;

pub(super) struct Target<'a> {
    pub parent: HWND,
    pub key: &'a Key,
    pub path: &'a str,
    pub layer: &'a Layer,
    pub view: View,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct View {
    pub capacity: Capacity,
    pub theme: Theme,
    pub alpha: u8,
    pub pos: (i32, i32),
    pub height: i32,
}

unsafe fn target<'a>(
    huds: &'a HashMap<HWND, Hud>,
    menu: &'a disk_menu::Menu,
) -> Option<Target<'a>> {
    let mut point = zeroed();
    if huds.is_empty() || grip::active() || GetCursorPos(&mut point) == 0 {
        return None;
    }
    if let Some(row) = menu.hovered(point) {
        return Some(row);
    }
    for (&owner, hud) in huds {
        if !meter::hit(
            point.x - hud.pos.0,
            point.y - hud.pos.1 - meter::CENTER as i32,
        ) {
            continue;
        }
        // The transparent HUD normally resolves to the terminal underneath it.
        // Do not reveal a mount if another application covers this window.
        let hit = WindowFromPoint(point);
        if hit != hud.h && hit != owner && IsChild(owner, hit) == 0 {
            continue;
        }
        let stamp = hud.stamp.as_ref()?;
        let (pos, height) = menu.span(owner, hud.pos, hud.layer.height);
        return Some(Target {
            parent: hud.h,
            key: &stamp.key,
            path: &stamp.mount,
            layer: &hud.layer,
            view: View {
                capacity: stamp.disk?.capacity?,
                theme: stamp.theme,
                alpha: stamp.alpha,
                pos,
                height,
            },
        });
    }
    None
}

#[derive(Default)]
pub(super) struct Hover(Option<Focus>);
struct Focus {
    parent: HWND,
    key: Key,
    path: String,
    since: Instant,
    card: Option<Card>,
}

impl Hover {
    pub unsafe fn update(
        &mut self,
        huds: &HashMap<HWND, Hud>,
        menu: &disk_menu::Menu,
        module: HINSTANCE,
        now: Instant,
    ) {
        let Some(t) = target(huds, menu) else {
            self.0 = None;
            return;
        };
        let focus = self.0.get_or_insert_with(|| Focus {
            parent: t.parent,
            key: t.key.clone(),
            path: t.path.into(),
            since: now,
            card: None,
        });
        if focus.parent != t.parent || focus.key != *t.key || focus.path != t.path {
            self.0 = None;
            return;
        }
        if now.duration_since(focus.since) < Duration::from_millis(200) {
            return;
        }
        if let Some(card) = &mut focus.card {
            if card.view != t.view && !card.paint(t.parent, t.view) {
                self.0 = None;
            }
        } else {
            focus.card = Card::open(&t, module);
            if focus.card.is_none() {
                self.0 = None;
            }
        }
    }
}

struct Card {
    h: HWND,
    layer: Layer,
    lines: Vec<String>,
    view: View,
}

impl Drop for Card {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(self.h) != 0 {
                DestroyWindow(self.h);
            }
        }
    }
}

const LINE: i32 = 19;
impl Card {
    unsafe fn open(t: &Target, module: HINSTANCE) -> Option<Self> {
        let lines: Vec<_> = t
            .layer
            .wrap_path(t.path)
            .into_iter()
            .map(String::from)
            .collect();
        let height = LINE * lines.len() as i32 + 90;
        let layer = Layer::new(height)?;
        let h = CreateWindowExW(
            PASSIVE,
            CLASS,
            w!("SSH Glass disk details"),
            WS_POPUP,
            0,
            0,
            WIDTH,
            height,
            t.parent,
            null_mut(),
            module,
            null(),
        );
        if h.is_null() {
            return None;
        }
        let mut card = Self {
            h,
            layer,
            lines,
            view: t.view,
        };
        if !card.paint(t.parent, t.view) {
            return None;
        }
        ShowWindow(h, SW_SHOWNOACTIVATE);
        Some(card)
    }

    unsafe fn paint(&mut self, parent: HWND, view: View) -> bool {
        self.view = view;
        let divider = LINE * self.lines.len() as i32 + 13;
        self.layer.paint(view.alpha, view.theme, |dc| {
            for (i, line) in self.lines.iter().enumerate() {
                text(
                    dc,
                    14,
                    WIDTH - 14,
                    17 + i as i32 * LINE,
                    view.theme.accent,
                    line,
                    DT_LEFT,
                );
            }
            for (i, (label, value)) in [
                ("Used", disk::size(view.capacity.used)),
                ("Available", disk::size(view.capacity.available)),
                ("Total", disk::size(view.capacity.total)),
            ]
            .into_iter()
            .enumerate()
            {
                let y = divider + 17 + i as i32 * 21;
                text(dc, 14, 122, y, view.theme.muted, label, DT_LEFT);
                text(dc, 122, WIDTH - 14, y, view.theme.text, &value, DT_RIGHT);
            }
        });
        let row = (divider * WIDTH) as usize;
        for px in &mut self.layer.pixels()[row + 14..row + 268] {
            *px = chart::over(view.theme.muted, *px, 48);
        }
        let pos = anchor(parent, view.pos, view.height, self.layer.height);
        self.layer.present(self.h, pos, false)
    }
}
