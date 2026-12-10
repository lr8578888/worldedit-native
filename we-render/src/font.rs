//! 字体加载与字形缓存。
//!
//! egui 的默认字体不含中文，系统字体在 Windows/Linux 上路径各异，
//! 所以**把字体随程序打包**（`assets/fonts/NotoSansCJK-Regular.ttc`），
//! 保证三个平台字形一致、不多不少。
//!
//! `.ttc` 是字体集合（多字体打包）。`fontdue` 支持从 ttc 里按索引取，
//! 我们取第 0 个（Noto Sans CJK SC）。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// 字形位图与度量。
#[derive(Debug, Clone)]
pub struct Glyph {
    pub width: usize,
    pub height: usize,
    /// 灰度位图（0..255），长度 = width*height
    pub bitmap: Vec<u8>,
    pub advance: f32,
    /// 相对基线的偏移
    pub xmin: i32,
    pub ymin: i32,
}

/// 字体集合 + 字形缓存。
pub struct FontSet {
    font: fontdue::Font,
    /// (字符, 字号×10 取整) → 字形。字号用 0.1 精度做 key，避免浮点 key。
    cache: HashMap<(char, i32), Glyph>,
    /// 行高系数
    pub line_height: f32,
    /// 字体族名（调试显示用）
    pub family: String,
}

impl FontSet {
    /// 从字节加载。
    pub fn from_bytes(data: &[u8]) -> Result<Self, String> {
        let settings = fontdue::FontSettings {
            collection_index: 0,
            ..Default::default()
        };
        let font = fontdue::Font::from_bytes(data, settings)
            .map_err(|e| format!("字体解析失败：{e:?}"))?;
        Ok(Self {
            font,
            cache: HashMap::new(),
            line_height: 1.5,
            family: "Noto Sans CJK".to_string(),
        })
    }

    /// 按顺序尝试若干路径，找到第一个能用的。
    pub fn load_first_available(paths: &[PathBuf]) -> Result<Self, String> {
        let mut errs = Vec::new();
        for p in paths {
            if !p.exists() {
                continue;
            }
            match std::fs::read(p) {
                Ok(bytes) => match Self::from_bytes(&bytes) {
                    Ok(f) => return Ok(f),
                    Err(e) => errs.push(format!("{}: {e}", p.display())),
                },
                Err(e) => errs.push(format!("{}: 读取失败 {e}", p.display())),
            }
        }
        Err(format!(
            "找不到可用字体。尝试过：\n  {}\n",
            if errs.is_empty() {
                "（以上路径都不存在）".to_string()
            } else {
                errs.join("\n  ")
            }
        ))
    }

    /// 程序内置字体的默认搜索路径。
    ///
    /// 顺序：exe 同级 → 开发树 → 各平台系统字体。
    /// 字体**不随仓库分发**（19MB 会拖垮 git），
    /// 所以必须覆盖三个平台常见的 CJK 字体位置。
    pub fn default_search_paths() -> Vec<PathBuf> {
        let mut v = Vec::new();

        // 1. exe 同级（打包时可放一份进去）
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                for name in [
                    "assets/fonts/NotoSansCJK-Regular.ttc",
                    "fonts/NotoSansCJK-Regular.ttc",
                    "NotoSansCJK-Regular.ttc",
                ] {
                    v.push(dir.join(name));
                }
            }
        }

        // 2. 开发树：从 CWD 往上找
        if let Ok(cwd) = std::env::current_dir() {
            let mut d = Some(cwd.as_path());
            let mut depth = 0;
            while let Some(cur) = d {
                v.push(cur.join("assets/fonts/NotoSansCJK-Regular.ttc"));
                if depth > 3 {
                    break;
                }
                d = cur.parent();
                depth += 1;
            }
        }

        // 3. Windows：微软雅黑是中文系统必备，覆盖绝大多数机器
        #[cfg(target_os = "windows")]
        {
            let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".to_string());
            let fonts = PathBuf::from(windir).join("Fonts");
            for name in [
                "msyh.ttc",   // 微软雅黑（Win7+）
                "msyh.ttf",
                "msyhl.ttc",
                "simsun.ttc", // 宋体（更老的系统）
                "simhei.ttf", // 黑体
                "Deng.ttf",   // 等线
                "simkai.ttf", // 楷体
            ] {
                v.push(fonts.join(name));
            }
        }

        // 4. macOS
        #[cfg(target_os = "macos")]
        {
            for p in [
                "/System/Library/Fonts/PingFang.ttc",
                "/System/Library/Fonts/STHeiti Light.ttc",
                "/Library/Fonts/Arial Unicode.ttf",
            ] {
                v.push(PathBuf::from(p));
            }
        }

        // 5. Linux / Android
        #[cfg(any(target_os = "linux", target_os = "android"))]
        {
            for p in [
                "/system/fonts/NotoSansCJK-Regular.ttc",
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
                "/usr/share/fonts/opentype/noto/NotoSansCJKsc-Regular.otf",
                "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
                "/usr/share/fonts/truetype/arphic/uming.ttc",
            ] {
                v.push(PathBuf::from(p));
            }
        }

        // 6. 环境变量兜底（CI / 特殊部署可指定）
        if let Ok(p) = std::env::var("WE_FONT") {
            if !p.trim().is_empty() {
                v.insert(0, PathBuf::from(p));
            }
        }

        v
    }

    /// 取字形（带缓存）。字号以 0.1px 为单位量化成整数做 key。
    pub fn glyph(&mut self, ch: char, size: f32) -> &Glyph {
        let key = (ch, (size * 10.0).round() as i32);
        if !self.cache.contains_key(&key) {
            let (metrics, bitmap) = self.font.rasterize(ch, size);
            let g = Glyph {
                width: metrics.width,
                height: metrics.height,
                bitmap,
                advance: metrics.advance_width,
                xmin: metrics.xmin,
                ymin: metrics.ymin,
            };
            self.cache.insert(key, g);
        }
        self.cache.get(&key).unwrap()
    }

    /// 测量一段文本的宽度（单行）。
    pub fn measure(&mut self, text: &str, size: f32) -> f32 {
        let mut w = 0.0;
        for ch in text.chars() {
            w += self.glyph(ch, size).advance;
        }
        w
    }

    /// 字体 ascent（从基线往上）。
    ///
    /// fontdue 没直接给 ascent，用行高反推：行高 = 字号 × line_height，
    /// 基线在行盒内约 0.8 处。
    pub fn ascent(&self, size: f32) -> f32 {
        size * 0.8
    }

    pub fn line_gap(&self, size: f32) -> f32 {
        size * (self.line_height - 1.0)
    }

    /// 行盒高度。
    pub fn line_box_height(&self, size: f32) -> f32 {
        size * self.line_height
    }

    /// 缓存命中情况（性能观察用）。
    pub fn cache_len(&self) -> usize {
        self.cache.len()
    }

    /// 清空缓存（换字号策略时用）。
    pub fn clear_cache(&mut self) {
        self.cache.clear();
    }
}

impl std::fmt::Debug for FontSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FontSet({}, {} 个字形已缓存)", self.family, self.cache.len())
    }
}

/// 一个空字体，用于测试环境（不出字但能跑排版逻辑）。
pub fn stub_font() -> Option<FontSet> {
    FontSet::load_first_available(&FontSet::default_search_paths()).ok()
}

/// 把 ttc 里的字体信息列出来（调试用）。
pub fn describe(path: &Path) -> String {
    match std::fs::read(path) {
        Ok(b) => match fontdue::Font::from_bytes(&b[..], fontdue::FontSettings::default()) {
            Ok(f) => format!(
                "{}: {} 字形, 行高 {:.2}",
                path.display(),
                f.horizontal_line_metrics(f.units_per_em()).map(|m| m.new_line_size).unwrap_or(0.0),
                f.units_per_em(),
            ),
            Err(e) => format!("{}: 解析失败 {e:?}", path.display()),
        },
        Err(e) => format!("{}: 读取失败 {e}", path.display()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 加载测试字体。**没有字体时返回 None 让测试优雅跳过**。
    ///
    /// 为什么不用 expect：CI 的 ubuntu-latest 默认不带 CJK 字体，
    /// 硬失败会让「本机通过、CI 挂掉」这种噪音掩盖真实问题。
    /// 真正部署时字体缺失会在启动阶段就被 `selftest` 明确报出来，
    /// 不需要靠单元测试来守。
    fn font() -> Option<FontSet> {
        match FontSet::load_first_available(&FontSet::default_search_paths()) {
            Ok(f) => Some(f),
            Err(_) => {
                eprintln!("[跳过] 本环境没有可用的 CJK 字体");
                None
            }
        }
    }

    /// 拿不到字体就跳过（返回）。
    macro_rules! need_font {
        () => {
            match font() {
                Some(f) => f,
                None => return,
            }
        };
    }

    #[test]
    fn loads_cjk_font() {
        let f = need_font!();
        assert!(f.cache_len() == 0);
        println!("字体: {}", f.family);
    }

    #[test]
    fn cjk_glyph_has_ink() {
        let mut f = need_font!();
        let g = f.glyph('世', 24.0);
        let ink = g.bitmap.iter().filter(|&&v| v > 0).count();
        assert!(ink > 20, "「世」应该有墨点，实际 {ink}");
        assert!(g.width > 0 && g.height > 0);
        assert!(g.advance > 0.0);
    }

    #[test]
    fn latin_glyph_works() {
        let mut f = need_font!();
        let g = f.glyph('A', 16.0);
        assert!(g.width > 0);
        assert!(g.advance > 0.0);
    }

    #[test]
    fn space_has_advance_but_no_ink() {
        let mut f = need_font!();
        let g = f.glyph(' ', 16.0);
        assert!(g.advance > 0.0, "空格要有宽度");
        assert_eq!(g.width * g.height > 0 && g.bitmap.iter().any(|&v| v > 0), false,
                   "空格不该有墨点");
    }

    #[test]
    fn measure_scales_with_size() {
        let mut f = need_font!();
        let w16 = f.measure("世界观", 16.0);
        let w32 = f.measure("世界观", 32.0);
        assert!(w32 > w16 * 1.8, "32px 宽度应接近 16px 的两倍: {w16} vs {w32}");
    }

    #[test]
    fn measure_adds_up() {
        let mut f = need_font!();
        let a = f.measure("世", 20.0);
        let b = f.measure("界", 20.0);
        let ab = f.measure("世界", 20.0);
        assert!((a + b - ab).abs() < 0.01, "宽度必须可加: {a}+{b} vs {ab}");
    }

    #[test]
    fn cache_reuses_glyph() {
        let mut f = need_font!();
        let _ = f.glyph('A', 16.0);
        let n1 = f.cache_len();
        let _ = f.glyph('A', 16.0);
        assert_eq!(f.cache_len(), n1, "同字号同字符应命中缓存");
        let _ = f.glyph('A', 20.0);
        assert_eq!(f.cache_len(), n1 + 1, "不同字号应新增缓存");
    }

    #[test]
    fn missing_fonts_give_clear_error() {
        let r = FontSet::load_first_available(&[PathBuf::from("/definitely/not/here.ttf")]);
        assert!(r.is_err());
        assert!(r.unwrap_err().contains("找不到可用字体"));
    }
}
