//! 画布：把渲染结果贴到屏幕。
//!
//! 分两半：
//! - [`compute_layout`] 纯计算，不依赖 egui，可单独测试
//! - 窗口层另有 `CanvasView` 把结果贴到 egui（在 we-app 里）

use we_edit::Selection;
use we_render::layout::{LayoutParams, LineBox};
use we_render::theme::Theme;

/// 一次绘制的几何信息（不依赖 egui）。
#[derive(Debug, Clone)]
pub struct ViewGeometry {
    /// 每个字符的屏幕矩形 `(x, y, w, h)`
    pub char_boxes: Vec<(f32, f32, f32, f32)>,
    /// 光标位置（屏幕坐标）
    pub caret: Option<(f32, f32, f32)>,
    /// 选区矩形（可能跨行，所以是多个）
    pub selection: Vec<(f32, f32, f32, f32)>,
    /// 内容总高度
    pub content_height: f32,
}

impl Default for ViewGeometry {
    fn default() -> Self {
        Self {
            char_boxes: Vec::new(),
            caret: None,
            selection: Vec::new(),
            content_height: 0.0,
        }
    }
}

/// 由排版结果 + 选区算出屏幕几何。
///
/// `origin` 是内容区左上角在屏幕上的位置；`scroll_y` 是滚动偏移。
pub fn compute_layout(
    lines: &[LineBox],
    sel: &Selection,
    origin: (f32, f32),
    scroll_y: f32,
    params: &LayoutParams,
) -> ViewGeometry {
    let mut g = ViewGeometry::default();
    let (ox, oy) = origin;

    for line in lines {
        let line_top = oy + line.y - scroll_y;
        let line_h = line.height;
        for glyph in &line.glyphs {
            let x = ox + params.padding_left + glyph.x;
            g.char_boxes.push((x, line_top, glyph.width, line_h));
        }
        g.content_height = (line.y + line_h).max(g.content_height);
    }

    // 光标：位于 `sel.head.char` 这个字符**之前**
    if let Some((x, y, h)) = caret_rect(lines, sel.head.char, origin, scroll_y, params) {
        g.caret = Some((x, y, h));
    }

    // 选区：按行切分
    if !sel.is_empty() {
        let (start, end) = sel.range();
        let mut char_idx = 0usize;
        for line in lines {
            let line_start = char_idx;
            let line_end = char_idx + line.glyphs.len();
            let s = start.max(line_start);
            let e = end.min(line_end);
            if s < e {
                let x0 = char_x(line, s - line_start, origin.0, params.padding_left);
                let x1 = char_x(line, e - line_start, origin.0, params.padding_left);
                let y = oy + line.y - scroll_y;
                g.selection.push((x0, y, x1 - x0, line.height));
            }
            char_idx = line_end;
            // 换行符占一字符，要跳过（否则后续行索引偏移）
            if char_idx < start.max(line_end) {}
        }
    }
    g
}

/// 第 `i` 个字符在一行内的 x 坐标（屏幕绝对）。
fn char_x(line: &LineBox, i: usize, ox: f32, pad: f32) -> f32 {
    if let Some(g) = line.glyphs.get(i) {
        ox + pad + g.x
    } else if let Some(last) = line.glyphs.last() {
        ox + pad + last.x + last.width
    } else {
        ox + pad
    }
}

/// 光标矩形。
fn caret_rect(
    lines: &[LineBox],
    char_idx: usize,
    origin: (f32, f32),
    scroll_y: f32,
    params: &LayoutParams,
) -> Option<(f32, f32, f32)> {
    let mut idx = 0usize;
    for line in lines {
        let len = line.glyphs.len();
        if char_idx <= idx + len {
            let rel = char_idx.saturating_sub(idx);
            let x = char_x(line, rel, origin.0, params.padding_left);
            let y = origin.1 + line.y - scroll_y;
            return Some((x, y, line.height));
        }
        idx += len;
        // 行间换行符
        idx += 1;
    }
    // 超出末尾：放到最后一行末尾
    let last = lines.last()?;
    let x = char_x(last, last.glyphs.len(), origin.0, params.padding_left);
    let y = origin.1 + last.y - scroll_y;
    Some((x, y, last.height))
}

/// 屏幕坐标 → 字符索引（点击定位）。
///
/// 找不到精确位置时返回最近的位置，保证点击总能落到某处。
pub fn hit_test(
    lines: &[LineBox],
    pos: (f32, f32),
    origin: (f32, f32),
    scroll_y: f32,
    params: &LayoutParams,
) -> usize {
    let rel_y = pos.1 - origin.1 + scroll_y;
    let mut idx = 0usize;
    for line in lines {
        let in_line = rel_y >= line.y && rel_y < line.y + line.height;
        if in_line && !line.glyphs.is_empty() {
            let rel_x = pos.0 - origin.0 - params.padding_left;
            for (i, g) in line.glyphs.iter().enumerate() {
                if rel_x < g.x + g.width / 2.0 {
                    return idx + i;
                }
            }
            return idx + line.glyphs.len();
        }
        idx += line.glyphs.len() + 1; // +1 是换行符
    }
    // 落在所有行之外：取末尾
    lines.iter().map(|l| l.glyphs.len() + 1).sum::<usize>().saturating_sub(1)
}
