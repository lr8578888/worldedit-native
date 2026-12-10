//! 光栅化：把排版结果画到 pixmap。
//!
//! 只依赖 `tiny-skia`（纯 CPU），不碰 GPU/窗口——
//! 这样在 Android 本机能出 PNG 逐帧核对，在 Windows 上画到窗口位图时结果一致。

use crate::font::FontSet;
use crate::layout::{LayoutEngine, LineBox, LayoutParams};
use crate::theme::{Color, Theme};
use tiny_skia::{Pixmap, Transform};
use we_edit::{Document, Style};

/// 绘制上下文。
pub struct PaintCtx {
    pub theme: Theme,
    /// 背景是否填充
    pub fill_bg: bool,
}

impl Default for PaintCtx {
    fn default() -> Self {
        Self { theme: Theme::light(), fill_bg: true }
    }
}

/// 画笔：持有字体与画布。
pub struct Painter {
    pub ctx: PaintCtx,
    pub width: u32,
    pub height: u32,
}

/// 一次绘制的统计（测试与性能观察用）。
#[derive(Debug, Default, Clone)]
pub struct PaintStats {
    pub glyphs_drawn: usize,
    pub glyphs_skipped: usize,
    pub lines: usize,
    pub runs: usize,
}

impl Painter {
    pub fn new(width: u32, height: u32, ctx: PaintCtx) -> Self {
        Self { ctx, width, height }
    }

    /// 画一份文档到新 pixmap。
    ///
    /// 字体以 `&mut` 传入（复用字形缓存），排版由内部的 LayoutEngine 完成。
    /// 早期版本为了绕开所有权把字体 move 进引擎再 move 出来，需要占位值；
    /// 现在改成 LayoutEngine 只在需要时借用，避免那种脆弱的写法。
    pub fn render_document(
        &mut self,
        doc: &Document,
        font: &mut FontSet,
        params: &LayoutParams,
    ) -> (Pixmap, PaintStats) {
        let mut pm = Pixmap::new(self.width, self.height)
            .unwrap_or_else(|| Pixmap::new(1, 1).expect("1x1 pixmap 必须能创建"));
        let mut stats = PaintStats::default();

        if self.ctx.fill_bg {
            pm.fill(to_skia(self.ctx.theme.bg));
        }

        let lines = crate::layout::layout_with(doc, font, params);
        stats.lines = lines.len();

        for line in &lines {
            stats.runs += LayoutEngine::style_runs(line).len();
            self.draw_line(&mut pm, line, font, params, &mut stats);
        }
        (pm, stats)
    }

    /// 画一行。
    fn draw_line(
        &mut self,
        pm: &mut Pixmap,
        line: &LineBox,
        font: &mut FontSet,
        params: &LayoutParams,
        stats: &mut PaintStats,
    ) {
        // 基线：让字形的视觉中心落在行盒中心。
        // 早期用 y + max_size*0.8，大字号行会让文字顶到行盒上缘（实测截图可见）。
        let baseline = line.y + (line.height + line.max_size * 0.72) / 2.0;
        for g in &line.glyphs {
            if g.ch == '\n' || g.ch == '\t' {
                continue;
            }
            // 颜色：样式里的 color 覆盖主题
            let color = g
                .style
                .color
                .as_deref()
                .and_then(Color::parse)
                .unwrap_or(self.ctx.theme.text);

            let glyph = font.glyph(g.ch, g.size);
            if glyph.width == 0 || glyph.height == 0 {
                // 空白字符：无需绘制
                if g.ch.is_whitespace() {
                    continue;
                }
                stats.glyphs_skipped += 1;
                continue;
            }

            let px = params.padding_left + g.x + glyph.xmin as f32;
            let py = baseline - glyph.ymin as f32 - glyph.height as f32;

            self.blit_glyph(
                pm,
                &glyph.bitmap,
                glyph.width,
                glyph.height,
                px,
                py,
                color,
                g.style.bold.unwrap_or(false),
                g.style.italic.unwrap_or(false),
                g.style.underline.unwrap_or(false),
                g.style.strike.unwrap_or(false),
                g.width,
                g.size,
            );
            stats.glyphs_drawn += 1;
        }
    }

    /// 把一个灰度字形贴到 pixmap 上（带颜色）。
    ///
    /// 斜体用**剪切变换**实现（与浏览器 synthetic oblique 一致，
    /// 约 1/6 的倾斜量）；粗体用「横向加粗 + 多方向偏移叠加」。
    /// 字体本身没有斜体字重时，这是唯一能保持观感接近的做法。
    #[allow(clippy::too_many_arguments)]
    fn blit_glyph(
        &self,
        pm: &mut Pixmap,
        bitmap: &[u8],
        gw: usize,
        gh: usize,
        px: f32,
        py: f32,
        color: Color,
        bold: bool,
        italic: bool,
        underline: bool,
        strike: bool,
        advance: f32,
        size: f32,
    ) {
        let ox = px.round() as i32;
        let oy = py.round() as i32;
        let w = pm.width() as i32;
        let h = pm.height() as i32;
        let data = pm.data_mut();

        let mut blend = |x: i32, y: i32, a: u8| {
            if x < 0 || y < 0 || x >= w || y >= h || a == 0 {
                return;
            }
            let idx = ((y * w + x) * 4) as usize;
            let sa = a as f32 / 255.0;
            let da = data[idx + 3] as f32 / 255.0;
            let out_a = sa + da * (1.0 - sa);
            if out_a <= 0.0 {
                return;
            }
            let mix = |sc: u8, dc: u8| -> u8 {
                ((sc as f32 * sa + dc as f32 * da * (1.0 - sa)) / out_a) as u8
            };
            data[idx] = mix(color.r, data[idx]);
            data[idx + 1] = mix(color.g, data[idx + 1]);
            data[idx + 2] = mix(color.b, data[idx + 2]);
            data[idx + 3] = (out_a * 255.0) as u8;
        };

        // 斜体倾斜量：底部不动、顶部右移。Instagram/browser 用约 0.2 的斜率。
        let skew = if italic { gh as f32 * 0.34 } else { 0.0 };
        let bold_offsets: &[(i32, i32)] = if bold {
            // 四方向轻微叠加，得到明显的加粗观感
            &[(0, 0), (1, 0), (1, 1), (0, 1)]
        } else {
            &[(0, 0)]
        };

        for gy in 0..gh {
            // 顶部偏移大、底部为 0
            let row_shift = if italic {
                (skew * (1.0 - gy as f32 / gh.max(1) as f32)).round() as i32
            } else {
                0
            };
            for gx in 0..gw {
                let a = bitmap[gy * gw + gx];
                if a == 0 {
                    continue;
                }
                let x = ox + gx as i32 + row_shift;
                let y = oy + gy as i32;
                for (dx, dy) in bold_offsets {
                    blend(x + dx, y + dy, a);
                }
            }
        }

        // 下划线 / 删除线
        let line_y_base = oy + gh as i32 + 1;
        if underline {
            let t = (size * 0.06).max(1.0) as i32;
            for dy in 0..t {
                for dx in 0..(advance.round() as i32).max(1) {
                    blend(ox + dx, line_y_base + dy, 200);
                }
            }
        }
        if strike {
            let t = (size * 0.06).max(1.0) as i32;
            let y0 = oy + (gh as i32 / 2);
            for dy in 0..t {
                for dx in 0..(advance.round() as i32).max(1) {
                    blend(ox + dx, y0 + dy, 200);
                }
            }
        }
    }

    /// 画一个矩形（卡片、表格单元格、边框）。
    pub fn fill_rect(&self, pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, color: Color) {
        let mut paint = tiny_skia::Paint::default();
        paint.set_color(to_skia(color));
        if let Some(r) = tiny_skia::Rect::from_xywh(x, y, w.max(0.0), h.max(0.0)) {
            pm.fill_rect(r, &paint, Transform::identity(), None);
        }
    }

    /// 画描边矩形。
    pub fn stroke_rect(
        &self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: Color,
        width: f32,
    ) {
        let mut paint = tiny_skia::Paint::default();
        paint.set_color(to_skia(color));
        paint.anti_alias = true;
        let path = tiny_skia::PathBuilder::from_rect(
            tiny_skia::Rect::from_xywh(x, y, w.max(0.0), h.max(0.0)).unwrap_or(
                tiny_skia::Rect::from_xywh(0.0, 0.0, 0.0, 0.0).unwrap(),
            ),
        );
        let stroke = tiny_skia::Stroke {
            width,
            ..Default::default()
        };
        pm.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }

    /// 画光标。
    pub fn draw_caret(&self, pm: &mut Pixmap, x: f32, y: f32, h: f32, color: Color) {
        self.fill_rect(pm, x, y, 1.5, h, color);
    }

    /// 画选区高亮。
    pub fn draw_selection(
        &self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: Color,
    ) {
        self.fill_rect(pm, x, y, w, h, color);
    }
}

fn to_skia(c: Color) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8(c.r, c.g, c.b, c.a)
}

/// 把 pixmap 存成 PNG。
pub fn save_png(pm: &Pixmap, path: &std::path::Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    pm.save_png(path).map_err(|e| format!("保存 PNG 失败：{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font() -> Option<FontSet> {
        FontSet::load_first_available(&FontSet::default_search_paths()).ok()
    }

    #[test]
    fn renders_non_blank_image() {
        let Some(f) = font() else { return };
        let mut f = f;
        let mut p = Painter::new(400, 200, PaintCtx::default());
        let doc = Document::from_plain("你好世界 Hello");
        let params = LayoutParams { width: 400.0, padding_left: 10.0, ..Default::default() };
        let (pm, stats) = p.render_document(&doc, &mut f, &params);
        assert_eq!(pm.width(), 400);
        assert!(stats.glyphs_drawn > 0, "应该有字形被画出来");
        // 检查图像不是纯背景色
        let c = p.ctx.theme.bg;
        let bg = tiny_skia::PremultipliedColorU8::from_rgba(c.r, c.g, c.b, c.a)
            .expect("背景色必须合法");
        let non_bg = pm.pixels().iter().filter(|px| **px != bg).count();
        assert!(non_bg > 100, "应该有像素被改变，实际 {non_bg}");
    }

    #[test]
    fn empty_doc_renders_blank() {
        let Some(f) = font() else { return };
        let mut f = f;
        let mut p = Painter::new(100, 100, PaintCtx::default());
        let (_, stats) = p.render_document(&Document::new(), &mut f, &LayoutParams::default());
        assert_eq!(stats.glyphs_drawn, 0);
    }

    #[test]
    fn dark_theme_changes_background() {
        let Some(f) = font() else { return };
        let mut f = f;
        let mut light = Painter::new(
            50,
            50,
            PaintCtx { theme: Theme::light(), fill_bg: true },
        );
        let mut dark = Painter::new(
            50,
            50,
            PaintCtx { theme: Theme::dark(), fill_bg: true },
        );
        let doc = Document::from_plain("x");
        let prm = LayoutParams { width: 50.0, ..Default::default() };
        let (pl, _) = light.render_document(&doc, &mut f, &prm);
        let (pd, _) = dark.render_document(&doc, &mut f, &prm);
        let l = pl.pixels()[0];
        let d = pd.pixels()[0];
        assert_ne!(l, d, "明暗主题的背景必须不同");
        assert!(d.blue() < 40, "暗色主题背景应该暗");
    }

    #[test]
    fn saves_png() {
        let Some(f) = font() else { return };
        let mut f = f;
        let mut p = Painter::new(200, 100, PaintCtx::default());
        let (pm, _) =
            p.render_document(&Document::from_plain("导出测试"), &mut f, &LayoutParams { width: 200.0, padding_left: 8.0, ..Default::default() });
        let out = std::env::temp_dir().join(format!("we-render-test-{}.png", std::process::id()));
        save_png(&pm, &out).unwrap();
        assert!(out.exists());
        let meta = std::fs::metadata(&out).unwrap();
        assert!(meta.len() > 200, "PNG 应该有实际内容");
        let _ = std::fs::remove_file(out);
    }

    #[test]
    fn styled_text_draws_differently() {
        let Some(f) = font() else { return };
        let mut f = f;
        let prm = LayoutParams { width: 300.0, padding_left: 5.0, ..Default::default() };
        let mut p = Painter::new(300, 100, PaintCtx::default());

        let plain = Document::from_plain("AAAA");
        let (pm1, _) = p.render_document(&plain, &mut f, &prm);

        let mut bold = Document::from_plain("AAAA");
        bold.apply_style(0, 4, &Style::bold());
        let (pm2, _) = p.render_document(&bold, &mut f, &prm);

        assert_ne!(pm1.data(), pm2.data(), "粗体渲染结果必须不同");
    }
}
