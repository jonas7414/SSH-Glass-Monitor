use serde_json::Value;

// Terminal ANSI colors can have very little contrast on the UI card,
// especially when a light UI is paired with a dark terminal palette.
fn luminance(rgb: u32) -> f64 {
    let linear = |shift: u32| {
        let x = f64::from((rgb >> shift) & 255) / 255.;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(16) + 0.7152 * linear(8) + 0.0722 * linear(0)
}

fn readable(color: u32, bg: f64, ratio: f64) -> u32 {
    let target = if bg < 0.179 { 255 } else { 0 };
    // Adjust only low-contrast colors, once when the host theme changes.
    for step in 0..=16 {
        let channel =
            |shift: u32| ((((color >> shift) & 255) * (16 - step) + target * step) / 16) << shift;
        let rgb = channel(16) | channel(8) | channel(0);
        let fg = luminance(rgb);
        if (fg.max(bg) + 0.05) >= ratio * (fg.min(bg) + 0.05) || step == 16 {
            return rgb;
        }
    }
    color
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Theme {
    pub surface: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub metrics: [u32; 4],
    pub success: u32,
    pub warning: u32,
    pub error: u32,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            surface: 0x161b22,
            text: 0xf0f6fc,
            muted: 0x9ca6b0,
            accent: 0x58a6ff,
            metrics: [0x58a6ff, 0xbc8cff, 0x39c5cf, 0xd29922],
            success: 0x3fb950,
            warning: 0xd29922,
            error: 0xf85149,
        }
    }
}

impl Theme {
    // OxideTerm serializes its effective colors as 24-bit RGB integers.
    // Keep the current palette if the host cannot supply a complete UI theme.
    pub fn from_tokens(tokens: &Value) -> Option<Self> {
        let ui = &tokens["ui"];
        let terminal = &tokens["terminal"];
        let rgb = |v: &Value| v.as_u64().filter(|&v| v <= 0xffffff).map(|v| v as u32);
        let accent = rgb(&ui["accent"])?;
        let warning = rgb(&ui["warning"])?;
        let surface = rgb(&ui["bgCard"]).or_else(|| rgb(&ui["bg"]))?;
        let bg = luminance(surface);
        let text = readable(rgb(&ui["text"])?, bg, 4.5);
        Some(Self {
            surface,
            text,
            muted: readable(rgb(&ui["textMuted"]).unwrap_or(text), bg, 5.5),
            accent: readable(accent, bg, 4.5),
            metrics: [
                accent,
                rgb(&terminal["magenta"]).unwrap_or(accent),
                rgb(&terminal["cyan"]).unwrap_or(accent),
                rgb(&terminal["yellow"]).unwrap_or(warning),
            ]
            .map(|c| readable(c, bg, 4.5)),
            success: readable(rgb(&ui["success"])?, bg, 3.0),
            warning: readable(warning, bg, 3.0),
            error: readable(rgb(&ui["error"])?, bg, 3.0),
        })
    }

    #[cfg(any(windows, test))]
    pub fn usage_color(self, pct: u16) -> u32 {
        match pct {
            0..=69 => self.success,
            70..=89 => self.warning,
            _ => self.error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn labels_remain_readable_for_low_contrast_terminal_palettes() {
        for surface in [0x101418, 0xf8f9fa, 0x777777] {
            let bg = luminance(surface);
            for rgb in [surface, 0xbec4ca, 0x374158, 0xf2d70c] {
                let fg = luminance(readable(rgb, bg, 4.5));
                assert!((fg.max(bg) + 0.05) / (fg.min(bg) + 0.05) >= 4.5);
            }
        }
    }
    #[test]
    fn reads_active_palette_and_validates_rgb() {
        let mut tokens = json!({
            "ui":{"bgCard":0xffffff,"text":0,"textMuted":3,"accent":4,
                "success":5,"warning":6,"error":7},
            "terminal":{"magenta":8,"cyan":9,"yellow":10}
        });
        let t = Theme::from_tokens(&tokens).unwrap();
        assert_eq!((t.surface, t.text, t.muted), (0xffffff, 0, 3));
        assert_eq!(t.metrics, [4, 8, 9, 10]);
        for (pct, color) in [
            (0, 5),
            (69, 5),
            (70, 6),
            (89, 6),
            (90, 7),
            (100, 7),
            (101, 7),
        ] {
            assert_eq!(t.usage_color(pct), color);
        }
        tokens["ui"]["text"] = json!(0x1000000);
        assert!(Theme::from_tokens(&tokens).is_none());
        assert!(Theme::from_tokens(&Value::Null).is_none());
    }
}
