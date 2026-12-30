use serde_json::Value;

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
        let text = rgb(&ui["text"])?;
        Some(Self {
            surface: rgb(&ui["bgCard"]).or_else(|| rgb(&ui["bg"]))?,
            text,
            muted: rgb(&ui["textMuted"]).unwrap_or(text),
            accent,
            metrics: [
                accent,
                rgb(&terminal["magenta"]).unwrap_or(accent),
                rgb(&terminal["cyan"]).unwrap_or(accent),
                rgb(&terminal["yellow"]).unwrap_or(warning),
            ],
            success: rgb(&ui["success"])?,
            warning,
            error: rgb(&ui["error"])?,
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
