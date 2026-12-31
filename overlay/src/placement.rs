// Coordinates are relative to the available space, not the Windows desktop.
// A temporary reduction in available space must never overwrite a preference.
use serde_json::{Value, json};
use std::collections::VecDeque;

pub const WIDTH: i32 = 282;
const MIN: i32 = 212;
const MAX: i32 = 508;
const UNIT: i32 = 10000;
const CAPACITY: usize = 100;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Preference {
    width: i32,
    right: i32,
    top: i32,
}

impl Default for Preference {
    fn default() -> Self {
        Self {
            width: WIDTH,
            right: 0,
            top: 0,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub pos: (i32, i32),
    pub width: i32,
    pub height: i32,
}

fn muldiv(x: i32, n: i32, d: i32) -> i32 {
    ((i64::from(x) * i64::from(n) + i64::from(d) / 2) / i64::from(d)) as i32
}

impl Frame {
    pub fn scale(self, px: i32) -> i32 {
        muldiv(px, self.width, WIDTH)
    }

    pub fn local(self, x: i32, y: i32) -> (i32, i32) {
        (
            (x - self.pos.0) * WIDTH / self.width,
            (y - self.pos.1) * WIDTH / self.width,
        )
    }
}

pub struct Area {
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
    dpi: i32,
    base_height: i32,
}

impl Area {
    pub fn new((l, t, r, b): (i32, i32, i32, i32), dpi: u32, base_height: i32) -> Self {
        let dpi = dpi.clamp(96, 768) as i32;
        let dip = |n| muldiv(n, dpi, 96);
        // OxideTerm 2.6 uses 42 DIP rails, a 30 DIP title bar and 34 DIP tabs.
        // Keep margins on both sides even with swapped or collapsed sidebars.
        Self {
            left: l + dip(42),
            right: r - dip(56),
            top: t + dip(76),
            bottom: b - dip(36),
            dpi,
            base_height,
        }
    }

    pub fn with_pane_header(mut self, split: bool) -> Self {
        // A split adds its own title and controls below the tab strip.
        if split {
            self.top += muldiv(28, self.dpi, 96);
        }
        self
    }

    pub fn fit(&self, pref: Preference) -> Option<Frame> {
        let w = (self.right - self.left)
            .min((self.bottom - self.top) * WIDTH / self.base_height)
            .min(muldiv(pref.width, self.dpi, 96));
        if w < 160 {
            return None;
        }
        let h = muldiv(w, self.base_height, WIDTH);
        let x = self.right - w - muldiv(self.right - self.left - w, pref.right, UNIT);
        let y = self.top + muldiv(self.bottom - self.top - h, pref.top, UNIT);
        Some(Frame {
            pos: (x, y),
            width: w,
            height: h,
        })
    }

    pub fn drag(
        &self,
        pref: Preference,
        start: Frame,
        dx: i32,
        dy: i32,
        resize: bool,
    ) -> Preference {
        if dx == 0 && dy == 0 {
            return pref;
        }
        let mut next = pref;
        let (mut x, mut y) = start.pos;
        if resize {
            // A lower-left grip can grow down and left from the default corner.
            let vertical = dy * WIDTH / self.base_height;
            let delta = if dx.abs() > vertical.abs() {
                -dx
            } else {
                vertical
            };
            next.width = muldiv((start.width + delta).max(1), 96, self.dpi).clamp(MIN, MAX);
        } else {
            x += dx;
            y += dy;
        }
        if let Some(f) = self.fit(next) {
            if resize {
                x += start.width - f.width;
            }
            let fraction = |offset: i32, travel: i32, old| {
                if travel > 0 {
                    muldiv(offset.clamp(0, travel), UNIT, travel)
                } else {
                    old
                }
            };
            next.right = fraction(
                self.right - x - f.width,
                self.right - self.left - f.width,
                pref.right,
            );
            next.top = fraction(y - self.top, self.bottom - self.top - f.height, pref.top);
        }
        next
    }
}

// Only the endpoint goes into layout storage. Do not couple it to tab titles,
// SSH session IDs, credentials or the monitor's automatic/saved profile state.
pub fn server(config: &Value) -> String {
    format!(
        "[{}]:{}",
        config["host"]
            .as_str()
            .unwrap_or_default()
            .to_ascii_lowercase(),
        config["port"]
    )
}

#[derive(Default)]
pub struct Book {
    entries: VecDeque<(String, Preference)>,
    dirty: bool,
}

impl Book {
    pub fn load(data: &Value) -> Self {
        let mut book = Self::default();
        for row in data.as_array().into_iter().flatten().take(CAPACITY) {
            if let (Some(id), Some(width), Some(right), Some(top)) = (
                row[0].as_str(),
                row[1].as_i64(),
                row[2].as_i64(),
                row[3].as_i64(),
            ) && !id.is_empty()
                && id.len() <= 512
                && (MIN as i64..=MAX as i64).contains(&width)
                && (0..=UNIT as i64).contains(&right)
                && (0..=UNIT as i64).contains(&top)
            {
                book.entries.push_back((
                    id.into(),
                    Preference {
                        width: width as i32,
                        right: right as i32,
                        top: top as i32,
                    },
                ));
            }
        }
        book
    }

    pub fn get(&self, server: &str) -> Preference {
        self.entries
            .iter()
            .find(|(id, _)| id == server)
            .map(|(_, p)| *p)
            .unwrap_or_default()
    }

    pub fn remember(&mut self, server: &str, pref: Preference) -> bool {
        if server.is_empty() || server.len() > 512 || self.get(server) == pref {
            return false;
        }
        self.entries.retain(|(id, _)| id != server);
        if pref != Preference::default() {
            self.entries.push_front((server.into(), pref));
            self.entries.truncate(CAPACITY);
        }
        self.dirty = true;
        true
    }

    pub fn changes(&mut self) -> Option<Value> {
        std::mem::take(&mut self.dirty).then(|| {
            Value::Array(
                self.entries
                    .iter()
                    .map(|(k, p)| json!([k, p.width, p.right, p.top]))
                    .collect(),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_header_is_reserved_even_after_a_drag() {
        for dpi in [96, 144, 192] {
            let pref = Preference::default();
            let area = Area::new((0, 0, 1366, 768), dpi, 150).with_pane_header(true);
            let f = area.fit(pref).unwrap();
            assert_eq!(f.pos.1, muldiv(104, dpi as i32, 96));
            let raised = area.drag(pref, f, 200, -100, false);
            assert_eq!(area.fit(raised), Some(f));
        }
    }

    #[test]
    fn rails_are_reserved_across_dpi_window_sizes_and_drag_limits() {
        for dpi in [96, 120, 144, 168, 192, 240, 288] {
            for (w, h) in [
                (310, 210),
                (380, 265),
                (640, 480),
                (1024, 720),
                (1366, 768),
                (1920, 1080),
                (2560, 1440),
                (3840, 2160),
            ] {
                for height in [150, 170, 190, 210] {
                    let area = Area::new((-w, -40, 0, h - 40), dpi, height);
                    let pref = Preference::default();
                    let Some(initial) = area.fit(pref) else {
                        assert!(
                            area.right - area.left < 160
                                || (area.bottom - area.top) * WIDTH / height < 160
                        );
                        continue;
                    };
                    assert_eq!(initial.pos.0 + initial.width, area.right);
                    assert_eq!(initial.pos.1, area.top);
                    for dx in [-5000, 0, 5000] {
                        for dy in [-5000, 0, 5000] {
                            for resize in [true, false] {
                                let f = area.fit(area.drag(pref, initial, dx, dy, resize)).unwrap();
                                assert!(f.pos.0 >= area.left && f.pos.0 + f.width <= area.right);
                                assert!(f.pos.0 + f.width <= -(42 * dpi as i32 / 96));
                                assert!(f.pos.1 >= area.top && f.pos.1 + f.height <= area.bottom);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn resize_pins_upper_right_and_preserves_preference_in_tight_windows() {
        let area = Area::new((0, 0, 1024, 720), 96, 150);
        let original = area.fit(Preference::default()).unwrap();
        let moved = area.drag(Preference::default(), original, -130, 171, false);
        let start = area.fit(moved).unwrap();
        assert_eq!(start.pos, (original.pos.0 - 130, original.pos.1 + 171));
        let pref = area.drag(moved, start, -88, 45, true);
        let resized = area.fit(pref).unwrap();
        assert_eq!(resized.width, 370);
        assert_eq!(resized.pos, (start.pos.0 - 88, start.pos.1));
        assert_eq!(
            resized.local(
                resized.pos.0 + resized.scale(85),
                resized.pos.1 + resized.scale(132)
            ),
            (85, 131)
        );
        let tight = Area::new((0, 0, 380, 265), 96, 150);
        let small = tight.fit(pref).unwrap();
        assert!(small.width < resized.width);
        assert_eq!(tight.drag(pref, small, 0, 0, true), pref);
        assert_eq!(area.fit(pref).unwrap(), resized);
        assert_eq!(
            Area::new((0, 0, 2048, 1440), 192, 150)
                .fit(pref)
                .unwrap()
                .width,
            740
        );
        assert_eq!(Area::new((0, 0, 300, 180), 192, 210).fit(pref), None);
    }

    #[test]
    fn storage_tracks_endpoints_not_labels_or_sessions() {
        let key = |host: &str, port: u16, label: &str| {
            server(&json!({"host":host,"port":port,"label":label}))
        };
        let a = key("host.A", 22, "Work");
        assert_eq!(a, key("HOST.a", 22, "Other"));
        let b = key("host.a", 2222, "Work");
        let c = key("host.b", 22, "Work");
        let mut book = Book::default();
        let saved = Preference {
            width: 344,
            right: 850,
            top: 1040,
        };
        assert!(book.remember(&a, saved));
        assert!(!book.remember(&a, saved));
        assert!(book.remember(
            &b,
            Preference {
                width: 222,
                ..saved
            }
        ));
        let mut restored = Book::load(&book.changes().unwrap());
        assert!(book.changes().is_none());
        assert_eq!(restored.get(&a), saved);
        assert_eq!(restored.get(&b).width, 222);
        assert_eq!(restored.get(&c), Preference::default());
        assert!(restored.remember(&a, Preference::default()));
        let reset = Book::load(&restored.changes().unwrap());
        assert_eq!(reset.get(&a), Preference::default());
        assert_eq!(reset.get(&b).width, 222);
    }

    #[test]
    fn rejects_corrupt_rows_and_bounds_storage() {
        let mut book = Book::load(&json!([
            null,
            ["a", -1, 0, 0],
            ["b", 282, 12345, 0],
            ["c", 282, 1, 1]
        ]));
        assert_eq!(book.entries.len(), 1);
        for i in 0..=CAPACITY {
            book.remember(
                &i.to_string(),
                Preference {
                    width: 400,
                    ..Preference::default()
                },
            );
        }
        assert_eq!(book.entries.len(), CAPACITY);
        assert_eq!(book.get("0"), Preference::default());
    }
}
