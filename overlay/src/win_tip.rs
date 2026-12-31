// Sample the pointer on the existing frame tick. Never install a mouse hook,
// add a hit target, or activate the tooltip.
use super::*;
use disk::Capacity;
use processes::Metric;

pub(super) struct Target<'a> {
    pub parent: HWND,
    pub key: &'a Key,
    pub path: Option<&'a str>,
    pub layer: &'a Layer,
    pub view: View,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Data {
    Disk(Capacity),
    Users(Arc<details::Logins>, usize),
    Top(Metric, Option<processes::Rows>),
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct View {
    pub data: Data,
    pub theme: Theme,
    pub alpha: u8,
    pub pos: (i32, i32),
    pub height: i32,
}

unsafe fn target<'a>(
    huds: &'a HashMap<HWND, Hud>,
    panels: &'a Panels,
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
        let x = point.x - hud.pos.0;
        let y = point.y - hud.pos.1;
        let stamp = hud.stamp.as_ref()?;
        let disk = meter::hit(x, y - meter::CENTER as i32);
        // Users is the final optional row, regardless of which others are enabled.
        let center = meter::CENTER as i32 + stamp.height() - BASE_HEIGHT;
        let users = stamp.details.logins.is_some()
            && (10..WIDTH - 10).contains(&x)
            && (-DETAIL_STEP / 2..DETAIL_STEP / 2).contains(&(y - center));
        let metric = if (10..WIDTH - 10).contains(&x) {
            [Metric::Cpu, Metric::Ram]
                .into_iter()
                .find(|m| stamp.top.enabled(*m) && m.hit(y))
        } else {
            None
        };
        if !disk && !users && metric.is_none() {
            continue;
        }
        // The transparent HUD normally resolves to the terminal underneath it.
        // Do not reveal details if another application covers this window.
        let hit = WindowFromPoint(point);
        if hit != hud.h && hit != owner && IsChild(owner, hit) == 0 {
            continue;
        }
        let (path, data) = if let Some(metric) = metric {
            (None, Data::Top(metric, None))
        } else if users {
            (None, Data::Users(stamp.details.logins.clone()?, 0))
        } else {
            (
                Some(stamp.mount.as_str()),
                Data::Disk(stamp.disk?.capacity?),
            )
        };
        let (pos, height) = menu.span(owner, hud.pos, stamp.height());
        return Some(Target {
            parent: hud.h,
            key: &stamp.key,
            path,
            layer: &panels.get(&stamp.key)?.layer,
            view: View {
                data,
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
    path: Option<String>,
    metric: Option<Metric>,
    watch: processes::Watch,
    since: Instant,
    card: Option<Card>,
}

impl Hover {
    pub unsafe fn update(
        &mut self,
        huds: &HashMap<HWND, Hud>,
        panels: &Panels,
        menu: &disk_menu::Menu,
        module: HINSTANCE,
        now: Instant,
        shared: &Shared,
    ) {
        let Some(mut t) = target(huds, panels, menu) else {
            self.0 = None;
            return;
        };
        let metric = match t.view.data {
            Data::Top(metric, _) => Some(metric),
            _ => None,
        };
        let focus = self.0.get_or_insert_with(|| Focus {
            parent: t.parent,
            key: t.key.clone(),
            path: t.path.map(str::to_owned),
            metric,
            watch: processes::Watch::default(),
            since: now,
            card: None,
        });
        if focus.parent != t.parent
            || focus.key != *t.key
            || focus.path.as_deref() != t.path
            || focus.metric != metric
        {
            self.0 = None;
            return;
        }
        let elapsed = now.duration_since(focus.since);
        if elapsed < Duration::from_millis(200) {
            return;
        }
        if let Data::Users(logins, page) = &mut t.view.data {
            *page = logins.page(elapsed.as_secs());
        }
        if let Data::Top(metric, rows) = &mut t.view.data {
            *rows = if t.key.node.is_empty() {
                Some(focus.watch.example(*metric, now))
            } else {
                focus.watch.read(*metric, now, |req| {
                    if let Some(access) = shared.lock().unwrap().lookups.get(t.key) {
                        access.request(req);
                    }
                })
            };
        }
        if let Some(card) = &mut focus.card {
            if card.view != t.view && !card.paint(&t) {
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

enum Line {
    Title(String),
    Pair(&'static str, String),
    Process(String, String, String, u32),
    Divider,
}

impl Line {
    fn height(&self) -> i32 {
        match self {
            Self::Title(_) => 19,
            Self::Pair(..) | Self::Process(..) => 21,
            Self::Divider => 11,
        }
    }
}

impl Target<'_> {
    // Measure only when the visible content changes. The tooltip stays passive,
    // even for long IPv6 addresses and multiple pages of login records.
    unsafe fn layout(&self) -> Vec<Line> {
        let mut lines = Vec::new();
        match &self.view.data {
            Data::Top(metric, rows) => {
                let label = match metric {
                    Metric::Cpu => "CPU",
                    Metric::Ram => "RAM",
                };
                let theme = self.view.theme;
                lines.push(Line::Process(
                    "PID".into(),
                    "Process".into(),
                    format!("Top 5 · {label}"),
                    theme.muted,
                ));
                lines.push(Line::Divider);
                match rows {
                    None => lines.push(Line::Title("Measuring…".into())),
                    Some(rows) if rows.is_empty() => lines.push(Line::Title("Unavailable".into())),
                    Some(rows) => {
                        for entry in rows.iter() {
                            lines.push(Line::Process(
                                entry.pid.to_string(),
                                entry.name.clone(),
                                entry.usage.clone(),
                                theme.metrics[*metric as usize],
                            ));
                        }
                    }
                }
            }
            Data::Disk(capacity) => {
                for part in self.layer.wrap(self.path.unwrap_or_default(), WIDTH - 28) {
                    lines.push(Line::Title(part.into()));
                }
                lines.extend([
                    Line::Divider,
                    Line::Pair("Used", disk::size(capacity.used)),
                    Line::Pair("Available", disk::size(capacity.available)),
                    Line::Pair("Total", disk::size(capacity.total)),
                ]);
            }
            Data::Users(logins, page) => {
                if logins.total == 0 {
                    lines.push(Line::Title("No logged-in users".into()));
                }
                for entry in logins.visible(*page) {
                    if !lines.is_empty() {
                        lines.push(Line::Divider);
                    }
                    for part in self.layer.wrap(&entry.account, WIDTH - 28) {
                        lines.push(Line::Title(part.into()));
                    }
                    let ip = entry.ip.map(|ip| ip.to_string());
                    for (label, value) in [("IP", ip.as_deref()), ("Login", entry.time.as_deref())]
                    {
                        for (i, part) in self
                            .layer
                            .wrap(value.unwrap_or("—"), WIDTH - 80)
                            .into_iter()
                            .enumerate()
                        {
                            lines.push(Line::Pair(if i == 0 { label } else { "" }, part.into()));
                        }
                    }
                }
                if logins.pages() > 1 {
                    lines.push(Line::Pair(
                        "Page",
                        format!("{} / {}", page + 1, logins.pages()),
                    ));
                }
                if logins.total > logins.entries.len() {
                    lines.push(Line::Pair(
                        "Not shown",
                        (logins.total - logins.entries.len()).to_string(),
                    ));
                }
            }
        }
        lines
    }
}

impl Card {
    unsafe fn open(t: &Target, module: HINSTANCE) -> Option<Self> {
        let lines = t.layout();
        let height = Self::height(&lines);
        let layer = Layer::new(height)?;
        let title = match t.view.data {
            Data::Disk(_) => w!("SSH Glass disk details"),
            Data::Users(..) => w!("SSH Glass login details"),
            Data::Top(..) => w!("SSH Glass top processes"),
        };
        let h = CreateWindowExW(
            PASSIVE,
            CLASS,
            title,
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
            view: t.view.clone(),
        };
        if !card.draw(t.parent, &lines) {
            return None;
        }
        ShowWindow(h, SW_SHOWNOACTIVATE);
        Some(card)
    }

    fn height(lines: &[Line]) -> i32 {
        16 + lines.iter().map(Line::height).sum::<i32>()
    }

    unsafe fn paint(&mut self, t: &Target) -> bool {
        let lines = t.layout();
        let height = Self::height(&lines);
        if self.layer.height != height {
            let Some(layer) = Layer::new(height) else {
                return false;
            };
            self.layer = layer;
        }
        self.view = t.view.clone();
        self.draw(t.parent, &lines)
    }

    unsafe fn draw(&mut self, parent: HWND, lines: &[Line]) -> bool {
        let view = &self.view;
        let mut dividers = vec![];
        self.layer.paint(view.alpha, view.theme, |dc| {
            let mut top = 8;
            for line in lines {
                let y = top + line.height() / 2;
                match line {
                    Line::Process(pid, name, value, color) => {
                        text(dc, 12, 74, y, view.theme.muted, pid, DT_LEFT);
                        let header = pid == "PID";
                        let split = if header { 174 } else { 207 };
                        text(
                            dc,
                            77,
                            split - 3,
                            y,
                            if header {
                                view.theme.muted
                            } else {
                                view.theme.text
                            },
                            name,
                            DT_LEFT,
                        );
                        text(dc, split, WIDTH - 12, y, *color, value, DT_RIGHT);
                    }
                    Line::Title(value) => {
                        text(dc, 14, WIDTH - 14, y, view.theme.accent, value, DT_LEFT)
                    }
                    Line::Pair(label, value) => {
                        let split = if matches!(view.data, Data::Disk(_)) || *label == "Not shown" {
                            122
                        } else {
                            66
                        };
                        text(dc, 14, split, y, view.theme.muted, label, DT_LEFT);
                        text(dc, split, WIDTH - 14, y, view.theme.text, value, DT_RIGHT);
                    }
                    Line::Divider => dividers.push((y * WIDTH) as usize),
                }
                top += line.height();
            }
        });
        for row in dividers {
            for px in &mut self.layer.pixels()[row + 14..row + 268] {
                *px = chart::over(view.theme.muted, *px, 48);
            }
        }
        let pos = anchor(parent, view.pos, view.height, self.layer.height);
        self.layer.present(self.h, pos, false)
    }
}
