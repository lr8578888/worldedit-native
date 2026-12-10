//! 文本排版：把富文本排成行盒。
//!
//! 断行规则对齐浏览器（原版就是浏览器，观感必须一致）：
//! - **CJK 逐字可断**（中文没有词边界）
//! - **西文按词断**，不拆单词
//! - 标点遵循「避头尾」的最简形式：行首不能是 `，。！？、；：）》」』` 等
//!
//! 每个字形记录它来自哪个样式区间，渲染时按样式取颜色/粗细。

use crate::font::FontSet;
use we_edit::{Document, Style};

/// 一个已定位的字形。
#[derive(Debug, Clone)]
pub struct PlacedGlyph {
    pub ch: char,
    /// 相对于行起点的 x（逻辑像素）
    pub x: f32,
    pub width: f32,
    pub style: Style,
    /// 字号
    pub size: f32,
}

/// 一行。
#[derive(Debug, Clone)]
pub struct LineBox {
    pub glyphs: Vec<PlacedGlyph>,
    /// 相对排版区域顶部的 y
    pub y: f32,
    pub height: f32,
    pub width: f32,
    /// 该行最大字号（用于基线计算）
    pub max_size: f32,
}

impl LineBox {
    pub fn text(&self) -> String {
        self.glyphs.iter().map(|g| g.ch).collect()
    }
}

/// 排版参数。
#[derive(Debug, Clone)]
pub struct LayoutParams {
    /// 可用宽度
    pub width: f32,
    /// 基础字号
    pub font_size: f32,
    /// 行高倍数（相对字号）
    pub line_height: f32,
    /// 段间距
    pub para_spacing: f32,
    /// 左边距
    pub padding_left: f32,
    /// 右边距
    pub padding_right: f32,
}

impl Default for LayoutParams {
    fn default() -> Self {
        Self {
            width: 800.0,
            font_size: 16.0,
            line_height: 1.6,
            para_spacing: 8.0,
            padding_left: 0.0,
            padding_right: 0.0,
        }
    }
}

/// 免持有所有权的排版入口：直接用调用方的字体。
///
/// `LayoutEngine` 需要 `&mut FontSet` 才能查字形，但它只借用、不拥有，
/// 所以这里直接对一个临时引擎操作即可，字体所有权不发生移动。
pub fn layout_with(doc: &Document, font: &mut FontSet, params: &LayoutParams) -> Vec<LineBox> {
    let mut engine = LayoutEngineRef { font };
    engine.layout(doc, params)
}

/// 只借用字体的排版器（与 `LayoutEngine` 同一套算法，供 [`layout_with`] 使用）。
struct LayoutEngineRef<'a> {
    font: &'a mut FontSet,
}

impl LayoutEngineRef<'_> {
    fn layout(&mut self, doc: &Document, params: &LayoutParams) -> Vec<LineBox> {
        // 复用同一份实现
        layout_impl(doc, self.font, params)
    }
}

/// 把文档排成行盒。
pub fn layout_impl(doc: &Document, font: &mut FontSet, params: &LayoutParams) -> Vec<LineBox> {
    let avail = (params.width - params.padding_left - params.padding_right).max(1.0);
    let mut lines: Vec<LineBox> = Vec::new();
    let mut cur = LineBox {
        glyphs: Vec::new(),
        y: 0.0,
        height: 0.0,
        width: 0.0,
        max_size: params.font_size,
    };
    let mut x = 0.0f32;

    let text = doc.text();
    let mut byte = 0usize;

    for ch in text.chars() {
        let style = doc.style_at(byte);
        let size = style.size.unwrap_or(params.font_size);
        let adv = font.glyph(ch, size).advance;

        if ch == '\n' {
            finish_line(&mut lines, &mut cur, params);
            x = 0.0;
            byte += ch.len_utf8();
            continue;
        }

        // 西文按词断行
        if !is_cjk(ch) && !ch.is_whitespace() && x + adv > avail && !cur.glyphs.is_empty() {
            let word_start = find_word_start(&cur.glyphs);
            if word_start > 0 {
                let moved: Vec<PlacedGlyph> = cur.glyphs.split_off(word_start);
                x = cur.glyphs.last().map(|g| g.x + g.width).unwrap_or(0.0);
                finish_line(&mut lines, &mut cur, params);
                for mut g in moved {
                    g.x = x;
                    x += g.width;
                    cur.glyphs.push(g);
                }
            } else {
                finish_line(&mut lines, &mut cur, params);
                x = 0.0;
            }
        }

        // 放不下就换行（避头尾：行首禁则标点不单独成行）
        if x + adv > avail && !cur.glyphs.is_empty() && !is_no_start(ch) {
            finish_line(&mut lines, &mut cur, params);
            x = 0.0;
        }

        cur.max_size = cur.max_size.max(size);
        cur.glyphs.push(PlacedGlyph { ch, x, width: adv, style, size });
        x += adv;
        cur.width = x;
        byte += ch.len_utf8();
    }
    if !cur.glyphs.is_empty() {
        finish_line(&mut lines, &mut cur, params);
    }
    let mut y = 0.0;
    for line in &mut lines {
        line.y = y;
        y += line.height;
    }
    lines
}

fn finish_line(lines: &mut Vec<LineBox>, cur: &mut LineBox, params: &LayoutParams) {
    let empty = cur.glyphs.is_empty();
    if empty {
        cur.height = params.font_size * params.line_height;
    } else {
        cur.height = cur.max_size * params.line_height;
    }
    lines.push(std::mem::replace(
        cur,
        LineBox {
            glyphs: Vec::new(),
            y: 0.0,
            height: 0.0,
            width: 0.0,
            max_size: params.font_size,
        },
    ));
}

/// 排版引擎（持有字体，复用字形缓存）。
pub struct LayoutEngine {
    pub font: FontSet,
}

impl LayoutEngine {
    pub fn new(font: FontSet) -> Self {
        Self { font }
    }

    /// 把文档排成行盒。
    pub fn layout(&mut self, doc: &Document, params: &LayoutParams) -> Vec<LineBox> {
        layout_impl(doc, &mut self.font, params)
    }


    fn finish_line(&mut self, lines: &mut Vec<LineBox>, cur: &mut LineBox, params: &LayoutParams) {
        if cur.glyphs.is_empty() {
            // 空行也要占高度
            cur.height = params.font_size * params.line_height;
            lines.push(std::mem::replace(
                cur,
                LineBox { glyphs: Vec::new(), y: 0.0, height: 0.0, width: 0.0, max_size: params.font_size },
            ));
            return;
        }
        // 行高取该行最大字号
        cur.height = cur.max_size * params.line_height;
        lines.push(std::mem::replace(
            cur,
            LineBox { glyphs: Vec::new(), y: 0.0, height: 0.0, width: 0.0, max_size: params.font_size },
        ));
    }

    /// 总高度。
    pub fn total_height(lines: &[LineBox], params: &LayoutParams) -> f32 {
        lines.iter().map(|l| l.height).sum::<f32>()
            + params.para_spacing * lines.len().saturating_sub(1) as f32
    }

    /// 把行内字符按样式分组（渲染时减少状态切换）。
    pub fn style_runs(line: &LineBox) -> Vec<(usize, usize, Style)> {
        let mut out: Vec<(usize, usize, Style)> = Vec::new();
        for (i, g) in line.glyphs.iter().enumerate() {
            match out.last_mut() {
                Some((_, e, st)) if *st == g.style => *e = i + 1,
                _ => out.push((i, i + 1, g.style.clone())),
            }
        }
        out
    }
}

/// 是否 CJK（逐字可断）。
pub fn is_cjk(ch: char) -> bool {
    we_model::is_cjk(ch)
}

/// 行首禁则标点（不能出现在行首）。
pub fn is_no_start(ch: char) -> bool {
    matches!(
        ch,
        '，' | '。' | '！' | '？' | '、' | '；' | '：' | '）' | '》' | '」' | '』' | '】'
            | ',' | '.' | '!' | '?' | ';' | ':' | ')' | ']' | '}'
    )
}

/// 行尾禁则标点（不能出现在行尾）。
pub fn is_no_end(ch: char) -> bool {
    matches!(
        ch,
        '（' | '《' | '「' | '『' | '【' | '(' | '[' | '{'
    )
}

/// 从行尾往前找西文词的起点。
fn find_word_start(glyphs: &[PlacedGlyph]) -> usize {
    let mut i = glyphs.len();
    while i > 0 {
        let g = &glyphs[i - 1];
        if g.ch.is_whitespace() || is_cjk(g.ch) {
            break;
        }
        i -= 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::FontSet;

    fn engine() -> Option<LayoutEngine> {
        FontSet::load_first_available(&FontSet::default_search_paths())
            .ok()
            .map(LayoutEngine::new)
    }

    #[test]
    fn single_line_fits() {
        let Some(mut e) = engine() else { return };
        let d = Document::from_plain("短文本");
        let p = LayoutParams { width: 800.0, ..Default::default() };
        let lines = e.layout(&d, &p);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text(), "短文本");
    }

    #[test]
    fn long_text_wraps() {
        let Some(mut e) = engine() else { return };
        let d = Document::from_plain("这是一段很长的中文文本需要在窄容器里自动换行显示");
        let p = LayoutParams { width: 120.0, ..Default::default() };
        let lines = e.layout(&d, &p);
        assert!(lines.len() > 1, "窄容器必须换行，实际 {} 行", lines.len());
    }

    #[test]
    fn all_text_preserved_after_wrap() {
        let Some(mut e) = engine() else { return };
        let src = "这是一段很长的中文文本需要在窄容器里自动换行显示且不能丢字";
        let d = Document::from_plain(src);
        let p = LayoutParams { width: 100.0, ..Default::default() };
        let lines = e.layout(&d, &p);
        let joined: String = lines.iter().map(|l| l.text()).collect();
        assert_eq!(joined, src, "换行不能丢字或加字");
    }

    #[test]
    fn explicit_newline_breaks() {
        let Some(mut e) = engine() else { return };
        let d = Document::from_plain("第一行\n第二行");
        let p = LayoutParams { width: 800.0, ..Default::default() };
        let lines = e.layout(&d, &p);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text(), "第一行");
        assert_eq!(lines[1].text(), "第二行");
    }

    #[test]
    fn line_y_increases() {
        let Some(mut e) = engine() else { return };
        let d = Document::from_plain("甲\n乙\n丙");
        let p = LayoutParams { width: 800.0, ..Default::default() };
        let lines = e.layout(&d, &p);
        for w in lines.windows(2) {
            assert!(w[1].y > w[0].y, "行的 y 必须递增");
        }
    }

    #[test]
    fn glyph_x_increases_within_line() {
        let Some(mut e) = engine() else { return };
        let d = Document::from_plain("abc");
        let p = LayoutParams { width: 800.0, ..Default::default() };
        let lines = e.layout(&d, &p);
        let g = &lines[0].glyphs;
        for w in g.windows(2) {
            assert!(w[1].x >= w[0].x, "字形的 x 必须非递减");
        }
    }

    #[test]
    fn cjk_breaks_per_char() {
        let Some(mut e) = engine() else { return };
        // 5 个汉字，宽度只够 3 个
        let d = Document::from_plain("一二三四五");
        let w3 = e.font.measure("一二三", 16.0);
        let p = LayoutParams { width: w3 + 1.0, ..Default::default() };
        let lines = e.layout(&d, &p);
        assert!(lines.len() >= 2, "应至少换一次行");
        let total: String = lines.iter().map(|l| l.text()).collect();
        assert_eq!(total, "一二三四五");
    }

    #[test]
    fn style_is_carried_to_glyphs() {
        let Some(mut e) = engine() else { return };
        let mut d = Document::from_plain("正常粗体");
        d.apply_style(2, 4, &Style::bold());
        let p = LayoutParams { width: 800.0, ..Default::default() };
        let lines = e.layout(&d, &p);
        let g = &lines[0].glyphs;
        assert_eq!(g[0].style.bold, None);
        assert_eq!(g[2].style.bold, Some(true), "样式要跟到字形上");
    }

    #[test]
    fn larger_font_makes_taller_line() {
        let Some(mut e) = engine() else { return };
        let mut small = Document::from_plain("x");
        let mut big = Document::from_plain("x");
        big.apply_style(0, 1, &Style::size(32.0));
        let p = LayoutParams { width: 800.0, font_size: 16.0, ..Default::default() };
        let ls = e.layout(&small, &p);
        let lb = e.layout(&big, &p);
        assert!(lb[0].height > ls[0].height, "大字号行更高");
        small.set_plain("");
    }

    #[test]
    fn no_start_punctuation_detected() {
        assert!(is_no_start('，'));
        assert!(is_no_start('。'));
        assert!(!is_no_start('你'));
        assert!(is_no_end('（'));
        assert!(!is_no_end('）'));
    }

    #[test]
    fn empty_doc_gives_no_lines() {
        let Some(mut e) = engine() else { return };
        let d = Document::new();
        let p = LayoutParams::default();
        let lines = e.layout(&d, &p);
        assert!(lines.is_empty());
    }

    #[test]
    fn style_runs_grouped() {
        let Some(mut e) = engine() else { return };
        let mut d = Document::from_plain("aabb");
        d.apply_style(0, 2, &Style::bold());
        let p = LayoutParams { width: 800.0, ..Default::default() };
        let lines = e.layout(&d, &p);
        let runs = LayoutEngine::style_runs(&lines[0]);
        assert_eq!(runs.len(), 2, "应分成两段: {runs:?}");
        assert_eq!(runs[0].2.bold, Some(true));
        assert_eq!(runs[1].2.bold, None);
    }
}
