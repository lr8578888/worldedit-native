//! 主题配色：对齐原版 CSS 变量。
//!
//! 原版（`edit-world.html:8`）：
//! ```css
//! :root{--acc:#5b8ff9;--ui-bg:#f5f5f5;--ui-tbl-bg:#fff;...}
//! body.dark{--ui-bg:#0f1115;--ui-tbl-bg:#000;...}
//! ```
//! 这里把这些变量搬成 Rust 结构，保证桌面版配色与原版一致。

/// 颜色（RGBA，0..255）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// 解析 `#rgb` / `#rrggbb` / `#rrggbbaa`。
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim().trim_start_matches('#');
        let hex = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
        match s.len() {
            3 => {
                let d = |c: char| u8::from_str_radix(&c.to_string(), 16).ok().map(|v| v * 17);
                let mut it = s.chars();
                Some(Self::rgb(d(it.next()?)?, d(it.next()?)?, d(it.next()?)?))
            }
            6 => Some(Self::rgb(hex(0)?, hex(2)?, hex(4)?)),
            8 => Some(Self::rgba(hex(0)?, hex(2)?, hex(4)?, hex(6)?)),
            _ => None,
        }
    }

    pub fn to_css(self) -> String {
        if self.a == 255 {
            format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
        }
    }

    /// 与白色混合（提亮）。
    pub fn lighten(self, t: f32) -> Self {
        let f = |c: u8| (c as f32 + (255.0 - c as f32) * t.clamp(0.0, 1.0)) as u8;
        Self::rgba(f(self.r), f(self.g), f(self.b), self.a)
    }

    /// 与黑色混合（压暗）。
    pub fn darken(self, t: f32) -> Self {
        let f = |c: u8| (c as f32 * (1.0 - t.clamp(0.0, 1.0))) as u8;
        Self::rgba(f(self.r), f(self.g), f(self.b), self.a)
    }

    /// 相对亮度（用于判断该用浅色还是深色文字）。
    pub fn luminance(self) -> f32 {
        0.2126 * self.r as f32 + 0.7152 * self.g as f32 + 0.0722 * self.b as f32
    }
}

/// 一套主题。
#[derive(Debug, Clone)]
pub struct Theme {
    pub dark: bool,
    /// 主色（原版 `--acc`）
    pub accent: Color,
    /// 页面背景
    pub bg: Color,
    /// 卡片/正文背景
    pub surface: Color,
    /// 表格背景
    pub table_bg: Color,
    /// 正文前景
    pub text: Color,
    /// 次要文字
    pub text_dim: Color,
    /// 边框
    pub border: Color,
    /// 表格网格
    pub grid: Color,
    /// 选中高亮
    pub selection: Color,
    /// 光标
    pub caret: Color,
}

impl Default for Theme {
    fn default() -> Self {
        Self::light()
    }
}

impl Theme {
    /// 亮色主题（原版 `:root`）。
    pub fn light() -> Self {
        Self {
            dark: false,
            accent: Color::rgb(0x5b, 0x8f, 0xf9),
            bg: Color::rgb(0xf5, 0xf5, 0xf5),
            surface: Color::rgb(0xff, 0xff, 0xff),
            table_bg: Color::rgb(0xff, 0xff, 0xff),
            text: Color::rgb(0x33, 0x33, 0x33),
            text_dim: Color::rgb(0x99, 0x99, 0x99),
            border: Color::rgb(0xe8, 0xe8, 0xe8),
            grid: Color::rgb(0xd5, 0xdb, 0xe5),
            selection: Color::rgba(0x5b, 0x8f, 0xf9, 0x50),
            caret: Color::rgb(0x5b, 0x8f, 0xf9),
        }
    }

    /// 暗色主题（原版 `body.dark`）。
    pub fn dark() -> Self {
        Self {
            dark: true,
            accent: Color::rgb(0x5b, 0x8f, 0xf9),
            bg: Color::rgb(0x0f, 0x11, 0x15),
            surface: Color::rgb(0x1b, 0x21, 0x30),
            table_bg: Color::rgb(0x00, 0x00, 0x00),
            text: Color::rgb(0xe6, 0xe8, 0xed),
            text_dim: Color::rgb(0x8a, 0x93, 0xa5),
            border: Color::rgb(0x2a, 0x31, 0x40),
            grid: Color::rgb(0x39, 0x40, 0x4f),
            selection: Color::rgba(0x5b, 0x8f, 0xf9, 0x60),
            caret: Color::rgb(0x5b, 0x8f, 0xf9),
        }
    }

    pub fn for_dark(dark: bool) -> Self {
        if dark {
            Self::dark()
        } else {
            Self::light()
        }
    }

    /// 正文字号。
    pub fn body_size(&self) -> f32 {
        16.0
    }
    /// 一级/二级/三级标题字号。
    pub fn heading_size(&self, level: u8) -> f32 {
        match level {
            1 => 26.0,
            2 => 22.0,
            _ => 18.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_hex_variants() {
        assert_eq!(Color::parse("#5b8ff9"), Some(Color::rgb(0x5b, 0x8f, 0xf9)));
        assert_eq!(Color::parse("5b8ff9"), Some(Color::rgb(0x5b, 0x8f, 0xf9)));
        assert_eq!(Color::parse("#fff"), Some(Color::rgb(255, 255, 255)));
        assert_eq!(Color::parse("#00000080"), Some(Color::rgba(0, 0, 0, 0x80)));
        assert_eq!(Color::parse("nope"), None);
    }

    #[test]
    fn to_css_roundtrip() {
        for s in ["#5b8ff9", "#000000", "#ffffff"] {
            let c = Color::parse(s).unwrap();
            assert_eq!(c.to_css(), s);
        }
    }

    #[test]
    fn rgba_to_css() {
        let c = Color::rgba(0x5b, 0x8f, 0xf9, 0x80);
        assert_eq!(c.to_css(), "#5b8ff980");
    }

    #[test]
    fn lighten_darken() {
        let c = Color::rgb(100, 100, 100);
        assert!(c.lighten(0.5).r > c.r);
        assert!(c.darken(0.5).r < c.r);
        assert_eq!(Color::rgb(0, 0, 0).lighten(1.0), Color::rgb(255, 255, 255));
        assert_eq!(Color::rgb(255, 255, 255).darken(1.0), Color::rgb(0, 0, 0));
    }

    #[test]
    fn theme_matches_original_accent() {
        // 原版主色必须是 #5b8ff9
        assert_eq!(Theme::light().accent.to_css(), "#5b8ff9");
        assert_eq!(Theme::dark().accent.to_css(), "#5b8ff9");
    }

    #[test]
    fn dark_theme_has_dark_bg() {
        let d = Theme::dark();
        assert!(d.bg.luminance() < 40.0, "暗色背景应该很暗");
        let l = Theme::light();
        assert!(l.bg.luminance() > 200.0, "亮色背景应该很亮");
    }

    #[test]
    fn heading_sizes_descend() {
        let t = Theme::light();
        assert!(t.heading_size(1) > t.heading_size(2));
        assert!(t.heading_size(2) > t.heading_size(3));
    }
}
