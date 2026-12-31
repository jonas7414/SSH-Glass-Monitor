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
            left: l + dip(50),
            right: r - dip(56),
            top: t + dip(76),
            bottom: b - dip(36),
            dpi,
            base_height,
        }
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
