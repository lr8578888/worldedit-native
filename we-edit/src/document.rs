//! 文档核心：纯文本 + 样式区间。

use crate::cursor::{Cursor, Selection};

/// 可叠加的字符样式。
///
/// 用 `Option` 而不是 `bool` 是为了表达「继承/未设置」：
/// 在嵌套区间里，内层没写 `bold` 不代表「非粗体」，而是「沿用外层」。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Style {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    /// 前景色，`#rrggbb`
    pub color: Option<String>,
    /// 背景色，`#rrggbb`
    pub bg: Option<String>,
    /// 字号（px）
    pub size: Option<f32>,
    /// 链接目标（原版 `span[data-link]`）
    pub link: Option<String>,
}

impl Style {
    pub fn bold() -> Self {
        Self { bold: Some(true), ..Default::default() }
    }
    pub fn italic() -> Self {
        Self { italic: Some(true), ..Default::default() }
    }
    pub fn underline() -> Self {
        Self { underline: Some(true), ..Default::default() }
    }
    pub fn strike() -> Self {
        Self { strike: Some(true), ..Default::default() }
    }
    pub fn color(c: impl Into<String>) -> Self {
        Self { color: Some(c.into()), ..Default::default() }
    }
    pub fn size(s: f32) -> Self {
        Self { size: Some(s), ..Default::default() }
    }
    pub fn link(u: impl Into<String>) -> Self {
        Self { link: Some(u.into()), ..Default::default() }
    }

    /// 是否完全没有样式。
    pub fn is_empty(&self) -> bool {
        self.bold.is_none()
            && self.italic.is_none()
            && self.underline.is_none()
            && self.strike.is_none()
            && self.color.is_none()
            && self.bg.is_none()
            && self.size.is_none()
            && self.link.is_none()
    }

    /// 叠加：`other` 里有值的字段覆盖 `self`。
    pub fn merge(&self, other: &Style) -> Style {
        fn pick(a: &Option<bool>, b: &Option<bool>) -> Option<bool> {
            if b.is_some() { *b } else { *a }
        }
        Style {
            bold: pick(&self.bold, &other.bold),
            italic: pick(&self.italic, &other.italic),
            underline: pick(&self.underline, &other.underline),
            strike: pick(&self.strike, &other.strike),
            color: other.color.clone().or_else(|| self.color.clone()),
            bg: other.bg.clone().or_else(|| self.bg.clone()),
            size: other.size.or(self.size),
            link: other.link.clone().or_else(|| self.link.clone()),
        }
    }

    /// 翻转某个布尔样式（原版 Ctrl+B 切粗体的行为）。
    pub fn toggle_bold(&mut self) {
        self.bold = Some(!self.bold.unwrap_or(false));
    }
    pub fn toggle_italic(&mut self) {
        self.italic = Some(!self.italic.unwrap_or(false));
    }
    pub fn toggle_underline(&mut self) {
        self.underline = Some(!self.underline.unwrap_or(false));
    }
    pub fn toggle_strike(&mut self) {
        self.strike = Some(!self.strike.unwrap_or(false));
    }
}

/// 一段连续同一样式的文本区间。
#[derive(Debug, Clone, PartialEq)]
pub struct StyledRun {
    /// 字节区间 `[start, end)`
    pub start: usize,
    pub end: usize,
    pub style: Style,
}

impl StyledRun {
    pub fn new(start: usize, end: usize, style: Style) -> Self {
        Self { start, end, style }
    }
    pub fn len(&self) -> usize {
        self.end.saturating_sub(self.start)
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn contains(&self, byte: usize) -> bool {
        byte >= self.start && byte < self.end
    }
    pub fn overlaps(&self, start: usize, end: usize) -> bool {
        self.start < end && start < self.end
    }
}

/// 富文本文档。
#[derive(Debug, Clone, Default)]
pub struct Document {
    text: String,
    runs: Vec<StyledRun>,
}

impl Document {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_plain(text: impl Into<String>) -> Self {
        Self { text: text.into(), runs: Vec::new() }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn runs(&self) -> &[StyledRun] {
        &self.runs
    }

    /// 字符数（用户意义上的「几个字」）。
    pub fn char_len(&self) -> usize {
        self.text.chars().count()
    }

    /// 字节数。
    pub fn byte_len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// 字符索引 → 字节索引。越界会被 clamp 到末尾。
    ///
    /// 这是最高频的转换，必须正确处理多字节字符。
    pub fn byte_offset(&self, char_idx: usize) -> usize {
        if char_idx == 0 {
            return 0;
        }
        match self.text.char_indices().nth(char_idx) {
            Some((b, _)) => b,
            None => self.text.len(),
        }
    }

    /// 字节索引 → 字符索引。落在多字节字符中间时向下取整到该字符起点。
    pub fn char_offset(&self, byte_idx: usize) -> usize {
        let b = byte_idx.min(self.text.len());
        // 向前找到字符边界，避免落在非边界处
        let mut b = b;
        while b > 0 && !self.text.is_char_boundary(b) {
            b -= 1;
        }
        self.text[..b].chars().count()
    }

    /// 取字符区间对应的子串。
    pub fn slice_chars(&self, start: usize, end: usize) -> &str {
        let (s, e) = (start.min(end), start.max(end));
        let bs = self.byte_offset(s);
        let be = self.byte_offset(e);
        &self.text[bs..be]
    }

    /// 查询某个**字节**位置的生效样式（叠加所有覆盖它的区间）。
    ///
    /// ⚠️ 参数是字节偏移，不是字符索引。
    /// 生产代码里几乎总是想按字符查，请用 [`Document::style_at_char`]。
    /// 这两个函数分开命名是刻意的：早期只有一个 `style_at` 收字节偏移，
    /// 结果在中文文本上把「字符 3」当成「字节 3」，查到了错误的字符。
    pub fn style_at(&self, byte: usize) -> Style {
        let mut st = Style::default();
        for r in &self.runs {
            if r.contains(byte) {
                st = st.merge(&r.style);
            }
        }
        st
    }

    /// 查询第 `char_idx` 个字符的生效样式。越界返回空样式。
    pub fn style_at_char(&self, char_idx: usize) -> Style {
        if char_idx >= self.char_len() {
            return Style::default();
        }
        self.style_at(self.byte_offset(char_idx))
    }

    /// 把全文按样式切成一维片段列表（渲染直接用它）。
    ///
    /// 返回 `(字节起点, 字节终点, 样式)`，覆盖整个文本且不重叠。
    /// 区间边界会自然成为切分点。
    pub fn spans(&self) -> Vec<(usize, usize, Style)> {
        if self.text.is_empty() {
            return Vec::new();
        }
        // 收集所有切分点
        let mut cuts: Vec<usize> = vec![0, self.text.len()];
        for r in &self.runs {
            if r.start < self.text.len() {
                cuts.push(r.start);
            }
            if r.end < self.text.len() {
                cuts.push(r.end);
            }
        }
        cuts.sort_unstable();
        cuts.dedup();
        // 去掉落在非字符边界上的切分点（理论上不会出现，防御性处理）
        cuts.retain(|&b| self.text.is_char_boundary(b));

        let mut out = Vec::new();
        for w in cuts.windows(2) {
            let (s, e) = (w[0], w[1]);
            if s >= e {
                continue;
            }
            // ⚠️ 这里的 s 是字节偏移，必须用 style_at（收字节），
            // 不能用 style_at_char（收字符索引）。两者混用会让中文段落的样式整体错位。
            out.push((s, e, self.style_at(s)));
        }
        out
    }

    /// 在指定字符位置插入文本（不带样式）。
    pub fn insert(&mut self, char_idx: usize, s: &str) {
        let b = self.byte_offset(char_idx);
        self.insert_bytes(b, s);
    }

    /// 在指定字节位置插入文本，并把覆盖该处的区间向右撑开。
    fn insert_bytes(&mut self, b: usize, s: &str) {
        if s.is_empty() {
            return;
        }
        let n = s.len();
        self.text.insert_str(b, s);
        for r in &mut self.runs {
            if r.start >= b {
                r.start += n;
                r.end += n;
            } else if r.end > b {
                r.end += n;
            } else if r.end == b {
                // 正好在区间尾部插入：视作延续该区间（打字续写样式的正确行为）
                r.end += n;
            }
        }
        self.runs.retain(|r| !r.is_empty());
    }

    /// 删除字符区间 `[start, end)`。
    pub fn delete_chars(&mut self, start: usize, end: usize) {
        if start == end {
            return;
        }
        let (s, e) = (start.min(end), start.max(end));
        let bs = self.byte_offset(s);
        let be = self.byte_offset(e);
        self.delete_bytes(bs, be);
    }

    fn delete_bytes(&mut self, bs: usize, be: usize) {
        if bs >= be {
            return;
        }
        let n = be - bs;
        self.text.replace_range(bs..be, "");
        let mut out = Vec::with_capacity(self.runs.len());
        for mut r in std::mem::take(&mut self.runs) {
            if r.end <= bs {
                out.push(r);
            } else if r.start >= be {
                r.start -= n;
                r.end -= n;
                out.push(r);
            } else {
                // 与删除区间相交：收缩
                let new_start = r.start.min(bs);
                let new_end = if r.end >= be { r.end - n } else { bs };
                if new_end > new_start {
                    r.start = new_start;
                    r.end = new_end;
                    out.push(r);
                }
            }
        }
        self.runs = out;
    }

    /// 给字符区间施加样式（区间会被切分）。
    pub fn apply_style(&mut self, start: usize, end: usize, style: &Style) {
        if start == end || style.is_empty() {
            return;
        }
        let (s, e) = (start.min(end), start.max(end));
        let bs = self.byte_offset(s);
        let be = self.byte_offset(e);
        self.apply_style_bytes(bs, be, style);
    }

    /// 给字节区间施加样式。
    ///
    /// 用「切分点」算法而不是逐 run 拼装：
    /// 1. 把目标区间两端与所有相交 run 的端点一起作为切分点
    /// 2. 每两个相邻切点之间是「同质」的小段，单独算它的样式
    /// 3. 落在目标区间内的小段叠加新样式，其余保持原样
    ///
    /// 这样不会漏掉任何空隙——早期版本用 `inserted` 标志，
    /// 在新区间跨越多个 run 且有空洞时会把空洞丢掉（实测抓到的 bug）。
    fn apply_style_bytes(&mut self, bs: usize, be: usize, style: &Style) {
        if bs >= be {
            return;
        }
        let len = self.text.len();

        // 收集切分点
        let mut cuts: Vec<usize> = vec![0, len, bs, be];
        for r in &self.runs {
            cuts.push(r.start);
            cuts.push(r.end);
        }
        cuts.sort_unstable();
        cuts.dedup();
        cuts.retain(|&b| b <= len && self.text.is_char_boundary(b));

        // 对每个小段，先算原样式，再按是否在目标区间内决定叠加
        let mut out: Vec<StyledRun> = Vec::with_capacity(cuts.len());
        for w in cuts.windows(2) {
            let (s, e) = (w[0], w[1]);
            if s >= e {
                continue;
            }
            let base = self.style_at(s);
            let in_range = s >= bs && e <= be;
            let st = if in_range { base.merge(style) } else { base };
            if !st.is_empty() {
                out.push(StyledRun::new(s, e, st));
            }
        }
        self.runs = normalize(out);
    }

    /// 去掉区间上的某个样式（"取消粗体"）。
    pub fn remove_style(&mut self, start: usize, end: usize, which: impl Fn(&mut Style)) {
        let (s, e) = (start.min(end), start.max(end));
        let bs = self.byte_offset(s);
        let be = self.byte_offset(e);
        let mut out = Vec::new();
        for mut r in std::mem::take(&mut self.runs) {
            if !r.overlaps(bs, be) {
                out.push(r);
                continue;
            }
            if r.start < bs {
                out.push(StyledRun::new(r.start, bs, r.style.clone()));
            }
            let os = r.start.max(bs);
            let oe = r.end.min(be);
            if oe > os {
                let mut st = r.style.clone();
                which(&mut st);
                if !st.is_empty() {
                    out.push(StyledRun::new(os, oe, st));
                }
            }
            if r.end > be {
                out.push(StyledRun::new(be, r.end, r.style));
            }
        }
        out.sort_by_key(|r| (r.start, r.end));
        self.runs = normalize(out);
    }

    /// 全选。
    pub fn select_all(&self) -> Selection {
        Selection::new(Cursor::new(0), Cursor::new(self.char_len()))
    }

    pub fn set_plain(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.runs.clear();
    }

    /// 直接构造（供 HTML 解析器使用）。
    pub(crate) fn from_parts(text: String, runs: Vec<StyledRun>) -> Self {
        let mut d = Self { text, runs };
        d.runs.retain(|r| !r.is_empty() && r.end <= d.text.len());
        d.runs = normalize(d.runs);
        d
    }

    pub(crate) fn text_mut(&mut self) -> &mut String {
        &mut self.text
    }
    pub(crate) fn push_run(&mut self, r: StyledRun) {
        self.runs.push(r);
    }
}

/// 排序 + 合并「相邻且样式完全相同」的区间，减少碎片。
fn normalize(mut runs: Vec<StyledRun>) -> Vec<StyledRun> {
    runs.retain(|r| !r.is_empty());
    runs.sort_by_key(|r| (r.start, r.end));
    let mut out: Vec<StyledRun> = Vec::with_capacity(runs.len());
    for r in runs {
        if let Some(last) = out.last_mut() {
            if last.end == r.start && last.style == r.style {
                last.end = r.end;
                continue;
            }
        }
        out.push(r);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_char_offsets_with_cjk() {
        let d = Document::from_plain("你好abc");
        assert_eq!(d.char_len(), 5);
        assert_eq!(d.byte_len(), 9, "两个汉字 3 字节 + 3 个 ASCII");
        assert_eq!(d.byte_offset(0), 0);
        assert_eq!(d.byte_offset(1), 3);
        assert_eq!(d.byte_offset(2), 6);
        assert_eq!(d.byte_offset(3), 7);
        assert_eq!(d.byte_offset(99), 9, "越界要 clamp");
        assert_eq!(d.char_offset(0), 0);
        assert_eq!(d.char_offset(3), 1);
        assert_eq!(d.char_offset(6), 2);
        assert_eq!(d.char_offset(4), 1, "落在字符中间要向下取整");
    }

    #[test]
    fn slice_chars_correct() {
        let d = Document::from_plain("你好世界");
        assert_eq!(d.slice_chars(1, 3), "好世");
        assert_eq!(d.slice_chars(0, 4), "你好世界");
        assert_eq!(d.slice_chars(3, 1), "好世", "反向区间要自动纠正");
    }

    #[test]
    fn insert_and_delete_cjk() {
        let mut d = Document::from_plain("你好");
        d.insert(1, "，");
        assert_eq!(d.text(), "你，好");
        d.delete_chars(1, 2);
        assert_eq!(d.text(), "你好");
    }

    #[test]
    fn apply_style_creates_run() {
        let mut d = Document::from_plain("粗体正常");
        d.apply_style(0, 2, &Style::bold());
        assert_eq!(d.runs().len(), 1);
        assert_eq!(d.style_at_char(0).bold, Some(true));
        assert_eq!(d.style_at_char(3).bold, None);
    }

    #[test]
    fn style_survives_insert_inside() {
        let mut d = Document::from_plain("ab");
        d.apply_style(0, 2, &Style::bold());
        d.insert(1, "X");
        // 区间被撑开，插入的字符仍在粗体内
        assert_eq!(d.text(), "aXb");
        assert_eq!(d.style_at_char(1).bold, Some(true), "区间内插入要继承样式");
    }

    #[test]
    fn style_shift_after_insert_before() {
        let mut d = Document::from_plain("ab");
        d.apply_style(0, 2, &Style::bold());
        d.insert(0, "ZZ");
        assert_eq!(d.text(), "ZZab");
        assert_eq!(d.style_at_char(0).bold, None, "前缀不该被染色");
        assert_eq!(d.style_at_char(2).bold, Some(true), "原区间要整体右移");
    }

    #[test]
    fn style_shift_after_delete_before() {
        let mut d = Document::from_plain("XXab");
        d.apply_style(2, 4, &Style::bold());
        d.delete_chars(0, 2);
        assert_eq!(d.text(), "ab");
        assert_eq!(d.style_at_char(0).bold, Some(true), "删除前缀后区间要左移");
    }

    #[test]
    fn delete_inside_style_shrinks_it() {
        let mut d = Document::from_plain("abcd");
        d.apply_style(0, 4, &Style::bold());
        d.delete_chars(1, 3);
        assert_eq!(d.text(), "ad");
        assert_eq!(d.style_at_char(0).bold, Some(true));
        assert_eq!(d.style_at_char(1).bold, Some(true));
    }

    #[test]
    fn overlapping_styles_merge() {
        let mut d = Document::from_plain("abcd");
        d.apply_style(0, 3, &Style::bold());
        d.apply_style(2, 4, &Style::italic());
        assert_eq!(d.style_at_char(0).bold, Some(true));
        assert_eq!(d.style_at_char(2).bold, Some(true), "重叠区要同时有两个样式");
        assert_eq!(d.style_at_char(2).italic, Some(true));
        assert_eq!(d.style_at_char(3).bold, None);
        assert_eq!(d.style_at_char(3).italic, Some(true));
    }

    #[test]
    fn remove_style_clears_only_target() {
        let mut d = Document::from_plain("ab");
        d.apply_style(0, 2, &Style { bold: Some(true), color: Some("#f00".into()), ..Default::default() });
        d.remove_style(0, 2, |s| s.bold = None);
        assert_eq!(d.style_at_char(0).bold, None);
        assert_eq!(d.style_at_char(0).color.as_deref(), Some("#f00"), "其它样式要保留");
    }

    #[test]
    fn spans_covers_whole_text_contiguously() {
        let mut d = Document::from_plain("abcdef");
        d.apply_style(1, 4, &Style::bold());
        d.apply_style(3, 6, &Style::italic());
        let spans = d.spans();
        assert_eq!(spans.first().unwrap().0, 0);
        assert_eq!(spans.last().unwrap().1, 6);
        for w in spans.windows(2) {
            assert_eq!(w[0].1, w[1].0, "片段必须首尾相接，不能有缝或重叠");
        }
    }

    #[test]
    fn adjacent_same_style_runs_merged() {
        let mut d = Document::from_plain("abcd");
        d.apply_style(0, 2, &Style::bold());
        d.apply_style(2, 4, &Style::bold());
        // normalize 应把它们并成一段
        assert_eq!(d.runs().len(), 1, "相邻同样式区间应合并，实际 {:?}", d.runs());
        assert_eq!(d.runs()[0].start, 0);
        assert_eq!(d.runs()[0].end, 4);
    }

    #[test]
    fn empty_document_edge_cases() {
        let mut d = Document::new();
        assert!(d.is_empty());
        assert_eq!(d.char_len(), 0);
        assert!(d.spans().is_empty());
        assert_eq!(d.byte_offset(0), 0);
        assert_eq!(d.char_offset(0), 0);
        d.insert(0, "x");
        assert_eq!(d.text(), "x");
        d.delete_chars(0, 1);
        assert_eq!(d.text(), "");
    }

    #[test]
    fn select_all_selects_everything() {
        let d = Document::from_plain("你好世界");
        let sel = d.select_all();
        assert_eq!(sel.anchor.char, 0);
        assert_eq!(sel.head.char, 4);
    }

    #[test]
    fn style_merge_prefers_override() {
        let a = Style { bold: Some(true), color: Some("#111".into()), ..Default::default() };
        let b = Style { color: Some("#222".into()), ..Default::default() };
        let m = a.merge(&b);
        assert_eq!(m.bold, Some(true), "未被覆盖的保留");
        assert_eq!(m.color.as_deref(), Some("#222"), "被覆盖的用新值");
    }

    #[test]
    fn toggle_style() {
        let mut s = Style::default();
        s.toggle_bold();
        assert_eq!(s.bold, Some(true));
        s.toggle_bold();
        assert_eq!(s.bold, Some(false));
    }
}
