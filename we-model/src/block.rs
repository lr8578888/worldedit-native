//! 块（Block）模型。
//!
//! 原版 9 种块类型，从 `edit-world.html` 的 `blockHTML` / `blockInnerHTML` 反推：
//!
//! | type       | 原版字段                       | 说明 |
//! |------------|--------------------------------|------|
//! | `text`     | `html`                         | 普通富文本段 |
//! | `heading`  | `html`, `level` (1..3)         | 标题，独立成块（用户反复要求） |
//! | `quote`    | `html`                         | 引用 |
//! | `highlight`| `html`                         | 高亮块 |
//! | `code`     | `html`, `lang`                 | 代码块 |
//! | `divider`  | 无                             | 分界线 |
//! | `table`    | `table: {rows, cols, cells, widths, ...}` | 表格 |
//! | `file`     | `file: {name, kind, asset...}` | 附件（图片/视频/音频） |
//! | `graph`    | `graph: {nodes, edges}`        | 思维导图 |
//!
//! 所有块还有 `id` 与 `tags[]`。
//!
//! **关键设计**：`html` 字段保留原始 HTML 字符串，与 JS 版逐字节兼容。
//! 富文本的样式信息就藏在 HTML 标签里（`<b>` `<i>` `<span style>`），
//! 自研编辑器解析它成区间，渲染时再还原——这样导入导出不会丢样式。

use serde::{Deserialize, Serialize};

/// 块类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockKind {
    Text,
    Heading,
    Quote,
    Highlight,
    Code,
    Divider,
    Table,
    File,
    Graph,
}

impl BlockKind {
    pub fn as_str(self) -> &'static str {
        match self {
            BlockKind::Text => "text",
            BlockKind::Heading => "heading",
            BlockKind::Quote => "quote",
            BlockKind::Highlight => "highlight",
            BlockKind::Code => "code",
            BlockKind::Divider => "divider",
            BlockKind::Table => "table",
            BlockKind::File => "file",
            BlockKind::Graph => "graph",
        }
    }

    /// 是否有可编辑正文。
    pub fn has_text(self) -> bool {
        matches!(
            self,
            BlockKind::Text
                | BlockKind::Heading
                | BlockKind::Quote
                | BlockKind::Highlight
                | BlockKind::Code
        )
    }

    /// 是否是「分组断点」——原版 `isBreaker(b) = b.type==='file'`。
    ///
    /// 排序时附件块会切断标题的管辖范围，这是用户明确要求过的行为。
    pub fn is_breaker(self) -> bool {
        matches!(self, BlockKind::File)
    }

    pub fn label(self) -> &'static str {
        match self {
            BlockKind::Text => "正文",
            BlockKind::Heading => "标题",
            BlockKind::Quote => "引用",
            BlockKind::Highlight => "高亮",
            BlockKind::Code => "代码",
            BlockKind::Divider => "分界线",
            BlockKind::Table => "表格",
            BlockKind::File => "附件",
            BlockKind::Graph => "思维导图",
        }
    }
}

/// 一个内容块。
///
/// `html` 只在 `has_text()` 的类型上有意义；其它类型用各自的结构体。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Block {
    pub id: String,
    #[serde(default = "default_kind")]
    pub r#type: BlockKind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub html: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// 标题级别 1..3（仅 heading）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
    /// 代码语言（仅 code）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<Table>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<FileRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graph: Option<Graph>,
}

fn default_kind() -> BlockKind {
    BlockKind::Text
}

impl Block {
    pub fn text(html: impl Into<String>) -> Self {
        Self {
            id: crate::ids::new_id("b"),
            r#type: BlockKind::Text,
            html: html.into(),
            tags: Vec::new(),
            level: None,
            lang: None,
            table: None,
            file: None,
            graph: None,
        }
    }

    pub fn heading(level: u8, html: impl Into<String>) -> Self {
        Self {
            r#type: BlockKind::Heading,
            level: Some(level.clamp(1, 3)),
            ..Self::text(html)
        }
    }

    pub fn code(lang: impl Into<String>, html: impl Into<String>) -> Self {
        Self {
            r#type: BlockKind::Code,
            lang: Some(lang.into()),
            ..Self::text(html)
        }
    }

    pub fn divider() -> Self {
        Self {
            r#type: BlockKind::Divider,
            ..Self::text("")
        }
    }

    pub fn quote(html: impl Into<String>) -> Self {
        Self {
            r#type: BlockKind::Quote,
            ..Self::text(html)
        }
    }

    pub fn highlight(html: impl Into<String>) -> Self {
        Self {
            r#type: BlockKind::Highlight,
            ..Self::text(html)
        }
    }

    pub fn table(t: Table) -> Self {
        Self {
            r#type: BlockKind::Table,
            table: Some(t),
            ..Self::text("")
        }
    }

    pub fn file(f: FileRef) -> Self {
        Self {
            r#type: BlockKind::File,
            file: Some(f),
            ..Self::text("")
        }
    }

    pub fn graph(g: Graph) -> Self {
        Self {
            r#type: BlockKind::Graph,
            graph: Some(g),
            ..Self::text("")
        }
    }

    pub fn kind(&self) -> BlockKind {
        self.r#type
    }

    /// 提取纯文本（用于搜索、字数统计、Markdown 导出）。
    ///
    /// 表格按行列展开、思维导图取节点文字、附件取文件名——
    /// 与原版 `stripTags()` 的语义对齐，但更完整。
    pub fn plain_text(&self) -> String {
        match self.r#type {
            BlockKind::Table => self
                .table
                .as_ref()
                .map(|t| t.plain_text())
                .unwrap_or_default(),
            BlockKind::File => self
                .file
                .as_ref()
                .map(|f| f.name.clone())
                .unwrap_or_default(),
            BlockKind::Graph => self
                .graph
                .as_ref()
                .map(|g| g.plain_text())
                .unwrap_or_default(),
            BlockKind::Divider => String::new(),
            _ => strip_html(&self.html),
        }
    }
}

/// 从 HTML 提取纯文本。
///
/// 不是完整的 HTML 解析器——原版的 `html` 只由 `contenteditable`
/// 产生（`<p>` `<b>` `<i>` `<u>` `<s>` `<span style>` `<br>` `<h1..3>` `<li>`），
/// 范围可控。这里按相同假设实现：去标签、解实体、`<br>` 转换行、块级元素后补空格。
pub fn strip_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    let mut tag_buf = String::new();

    // ⚠️ 必须按 `char` 遍历，不能按字节：UTF-8 中文是多字节，
    // 按字节走会把「你」撕成三个乱码字符（这是实测抓到的 bug）。
    for ch in html.chars() {
        if ch == '<' {
            in_tag = true;
            tag_buf.clear();
            continue;
        }
        if in_tag {
            if ch == '>' {
                in_tag = false;
                let t = tag_buf.trim_start_matches('/').to_ascii_lowercase();
                // 块级元素与换行在文本层需要分隔，否则「段落」会粘成一坨
                let is_block = matches!(
                    t.split_whitespace().next().unwrap_or(""),
                    "p" | "div" | "br" | "li" | "h1" | "h2" | "h3" | "tr" | "blockquote"
                );
                if is_block && !out.ends_with('\n') && !out.is_empty() {
                    out.push('\n');
                }
            } else {
                tag_buf.push(ch);
            }
            continue;
        }
        out.push(ch);
    }

    // 第二阶段：解 HTML 实体（单独一遍，避免与标签状态机纠缠）
    let unescaped = unescape_entities(&out);

    // 折叠多余空行
    let mut cleaned = String::with_capacity(unescaped.len());
    let mut blank = 0;
    for line in unescaped.lines() {
        let t = line.trim();
        if t.is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        cleaned.push_str(t);
        cleaned.push('\n');
    }
    cleaned.trim_end().to_string()
}

/// 把 `&amp;` `&#65;` `&#x4E16;` 之类还原成字符。
fn unescape_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        // 实体名最长 10 字符，且必须以 ; 结束
        match after.find(';').filter(|n| *n <= 10) {
            Some(semi) => {
                let ent = &after[..semi];
                match decode_entity(ent) {
                    Some(ch) => {
                        out.push(ch);
                        rest = &after[semi + 1..];
                    }
                    None => {
                        out.push('&');
                        rest = after;
                    }
                }
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn decode_entity(ent: &str) -> Option<char> {
    Some(match ent {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "mdash" => '—',
        "ndash" => '–',
        "hellip" => '…',
        "middot" => '·',
        _ => {
            if let Some(hex) = ent.strip_prefix("#x").or_else(|| ent.strip_prefix("#X")) {
                char::from_u32(u32::from_str_radix(hex, 16).ok()?)?
            } else if let Some(dec) = ent.strip_prefix('#') {
                char::from_u32(dec.parse().ok()?)?
            } else {
                return None;
            }
        }
    })
}

/// 表格。
///
/// 原版结构（`makeTable`）：`{rows, cols, cells: [[html]], widths: [num], bg, border, text}`。
/// `widths` 是用户拖拽出来的列宽，必须保留，否则用户调整过的表格会回弹。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Table {
    pub rows: usize,
    pub cols: usize,
    /// `cells[row][col]` = 单元格 HTML
    pub cells: Vec<Vec<String>>,
    /// 列宽（px），长度应等于 cols；缺省按平均分布
    #[serde(default)]
    pub widths: Vec<f32>,
    /// 行高（px），长度应等于 rows
    #[serde(default)]
    pub heights: Vec<f32>,
    #[serde(default)]
    pub bg: String,
    #[serde(default)]
    pub border: String,
    #[serde(default)]
    pub text: String,
}

impl Table {
    pub fn new(rows: usize, cols: usize) -> Self {
        let rows = rows.max(1);
        let cols = cols.max(1);
        Self {
            rows,
            cols,
            cells: vec![vec![String::new(); cols]; rows],
            widths: vec![120.0; cols],
            heights: vec![40.0; rows],
            bg: String::new(),
            border: String::new(),
            text: String::new(),
        }
    }

    pub fn cell(&self, r: usize, c: usize) -> &str {
        self.cells
            .get(r)
            .and_then(|row| row.get(c))
            .map(|s| s.as_str())
            .unwrap_or("")
    }

    pub fn set_cell(&mut self, r: usize, c: usize, html: impl Into<String>) {
        if let Some(row) = self.cells.get_mut(r) {
            if let Some(cell) = row.get_mut(c) {
                *cell = html.into();
            }
        }
    }

    /// 插入行（原版 `tblInsert(row)`）。
    pub fn insert_row(&mut self, at: usize) {
        let at = at.min(self.rows);
        self.cells.insert(at, vec![String::new(); self.cols]);
        self.heights.insert(at, 40.0);
        self.rows += 1;
    }

    pub fn insert_col(&mut self, at: usize) {
        let at = at.min(self.cols);
        for row in &mut self.cells {
            row.insert(at, String::new());
        }
        self.widths.insert(at, 120.0);
        self.cols += 1;
    }

    /// 删行。至少保留 1 行。
    pub fn delete_row(&mut self, at: usize) -> bool {
        if self.rows <= 1 || at >= self.rows {
            return false;
        }
        self.cells.remove(at);
        if at < self.heights.len() {
            self.heights.remove(at);
        }
        self.rows -= 1;
        true
    }

    pub fn delete_col(&mut self, at: usize) -> bool {
        if self.cols <= 1 || at >= self.cols {
            return false;
        }
        for row in &mut self.cells {
            if at < row.len() {
                row.remove(at);
            }
        }
        if at < self.widths.len() {
            self.widths.remove(at);
        }
        self.cols -= 1;
        true
    }

    /// 列宽总和（渲染与「适合视图」都要用）。
    pub fn total_width(&self) -> f32 {
        self.widths.iter().sum()
    }

    /// 拖动调整列宽。`delta` 是与手指/鼠标的位移，**必须同向**。
    ///
    /// 这是用户明确纠正过的坑（需求 69）：
    /// 「往下拉的时候表格边缘往上凸起」——方向反了。
    /// 原版 `startColDrag` 用的是 `wanted = startW + delta * k`，**正号**。
    /// 这里把 `k = 1/scale` 的换算留给调用方（渲染坐标 → 逻辑坐标）。
    pub fn resize_col(&mut self, col: usize, start_w: f32, delta: f32, min_w: f32) {
        if col >= self.cols {
            return;
        }
        let w = (start_w + delta).max(min_w);
        self.widths[col] = w;
    }

    pub fn resize_row(&mut self, row: usize, start_h: f32, delta: f32, min_h: f32) {
        if row >= self.rows {
            return;
        }
        let h = (start_h + delta).max(min_h);
        self.heights[row] = h;
    }

    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        for r in 0..self.rows {
            for c in 0..self.cols {
                let t = strip_html(self.cell(r, c));
                if !t.is_empty() {
                    if !out.is_empty() {
                        out.push(' ');
                    }
                    out.push_str(&t);
                }
            }
            out.push('\n');
        }
        out.trim_end().to_string()
    }

    /// 导出为 Markdown 表格（原版 `blockMd` 的表格分支）。
    pub fn to_markdown(&self) -> String {
        let mut lines = Vec::new();
        for r in 0..self.rows {
            let row: Vec<String> = (0..self.cols)
                .map(|c| strip_html(self.cell(r, c)).replace('|', "\\|"))
                .collect();
            lines.push(format!("| {} |", row.join(" | ")));
            if r == 0 {
                let sep: Vec<&str> = (0..self.cols).map(|_| " --- ").collect();
                lines.push(format!("|{}|", sep.join("|")));
            }
        }
        lines.join("\n")
    }
}

/// 附件引用。
///
/// `asset` 是资源 id（原版存 IndexedDB，桌面版存文件）。
/// `vassets` 是按观看者区分的多版本（盲水印），结构必须保留。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FileRef {
    #[serde(default)]
    pub name: String,
    /// `image` / `video` / `audio` / `other`
    #[serde(default)]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poster_asset: Option<String>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub vassets: std::collections::BTreeMap<String, String>,
    /// 内联图片整幅显示（原版 `file.inline`）
    #[serde(default)]
    pub inline: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wm_author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wm_ts: Option<i64>,
}

/// 思维导图。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Graph {
    #[serde(default)]
    pub nodes: Vec<GraphNode>,
    #[serde(default)]
    pub edges: Vec<GraphEdge>,
    #[serde(default)]
    pub scale: Option<f32>,
    #[serde(default)]
    pub view_x: Option<f32>,
    #[serde(default)]
    pub view_y: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: String,
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    #[serde(default)]
    pub text: String,
    /// `rect` / `round` / `ellipse` / `diamond` / `section`
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub members: Vec<String>,
    #[serde(default)]
    pub w: Option<f32>,
    #[serde(default)]
    pub h: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphEdge {
    pub id: String,
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub arrow: bool,
    #[serde(default)]
    pub dash: bool,
    #[serde(default)]
    pub width: Option<f32>,
    #[serde(default)]
    pub color: Option<String>,
}

impl Graph {
    pub fn plain_text(&self) -> String {
        self.nodes
            .iter()
            .map(|n| n.text.clone())
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn node(&self, id: &str) -> Option<&GraphNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// 加节点（位置为图坐标）。
    pub fn add_node(&mut self, text: impl Into<String>, x: f32, y: f32) -> String {
        let id = crate::ids::new_id("n");
        self.nodes.push(GraphNode {
            id: id.clone(),
            x,
            y,
            text: text.into(),
            kind: "rect".into(),
            color: None,
            members: Vec::new(),
            w: None,
            h: None,
        });
        id
    }

    /// 连线；重复连接返回 false。
    pub fn add_edge(&mut self, from: &str, to: &str) -> bool {
        if from == to {
            return false;
        }
        if self.edges.iter().any(|e| e.from == from && e.to == to) {
            return false;
        }
        self.edges.push(GraphEdge {
            id: crate::ids::new_id("e"),
            from: from.to_string(),
            to: to.to_string(),
            arrow: false,
            dash: false,
            width: None,
            color: None,
        });
        true
    }

    /// 删节点，连带删掉与它相连的所有边。
    pub fn remove_node(&mut self, id: &str) -> bool {
        let before = self.nodes.len();
        self.nodes.retain(|n| n.id != id);
        if self.nodes.len() == before {
            return false;
        }
        self.edges.retain(|e| e.from != id && e.to != id);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_html_basic_markup() {
        assert_eq!(strip_html("<p>你好</p>"), "你好");
        assert_eq!(strip_html("<p>a</p><p>b</p>"), "a\nb");
        assert_eq!(strip_html("<b>粗</b><i>斜</i>"), "粗斜");
        assert_eq!(strip_html(""), "");
    }

    #[test]
    fn strip_html_entities() {
        assert_eq!(strip_html("a &amp; b"), "a & b");
        assert_eq!(strip_html("&lt;tag&gt;"), "<tag>");
        assert_eq!(strip_html("a&nbsp;b"), "a b", "行内 nbsp 变成空格");
        assert_eq!(strip_html("&nbsp;x"), "x", "行首空白会被 trim");
        assert_eq!(strip_html("&#65;"), "A");
        assert_eq!(strip_html("&#x4E16;"), "世");
    }

    #[test]
    fn strip_html_br_becomes_newline() {
        assert_eq!(strip_html("第一行<br>第二行"), "第一行\n第二行");
    }

    #[test]
    fn heading_is_breaker_false_file_is_true() {
        // 契约：附件是分组断点，标题不是
        assert!(BlockKind::File.is_breaker());
        assert!(!BlockKind::Heading.is_breaker());
        assert!(!BlockKind::Text.is_breaker());
    }

    #[test]
    fn heading_level_clamped() {
        assert_eq!(Block::heading(0, "x").level, Some(1));
        assert_eq!(Block::heading(9, "x").level, Some(3));
        assert_eq!(Block::heading(2, "x").level, Some(2));
    }

    #[test]
    fn table_resize_follows_drag_direction() {
        // 用户纠正过的关键行为：往正方向拖，宽度必须变大
        let mut t = Table::new(2, 3);
        t.widths[1] = 120.0;
        t.resize_col(1, 120.0, 40.0, 40.0);
        assert!(t.widths[1] > 120.0, "向右拖必须变宽，实际 {}", t.widths[1]);
        t.resize_col(1, 120.0, -40.0, 40.0);
        assert!(t.widths[1] < 120.0, "向左拖必须变窄");
    }

    #[test]
    fn table_resize_respects_min() {
        let mut t = Table::new(1, 1);
        t.resize_col(0, 120.0, -1000.0, 40.0);
        assert_eq!(t.widths[0], 40.0, "不能小于下限");
    }

    #[test]
    fn table_insert_delete() {
        let mut t = Table::new(2, 2);
        t.insert_row(1);
        assert_eq!(t.rows, 3);
        t.insert_col(0);
        assert_eq!(t.cols, 3);
        assert_eq!(t.widths.len(), 3);
        assert!(t.delete_row(0));
        assert_eq!(t.rows, 2);
        assert!(t.delete_col(0));
        assert_eq!(t.cols, 2);
    }

    #[test]
    fn table_cannot_delete_last_row_or_col() {
        let mut t = Table::new(1, 1);
        assert!(!t.delete_row(0), "最后一行不可删");
        assert!(!t.delete_col(0), "最后一列不可删");
    }

    #[test]
    fn table_plain_text_and_markdown() {
        let mut t = Table::new(2, 2);
        t.set_cell(0, 0, "姓名");
        t.set_cell(0, 1, "职业");
        t.set_cell(1, 0, "艾拉");
        let txt = t.plain_text();
        assert!(txt.contains("姓名") && txt.contains("艾拉"));
        let md = t.to_markdown();
        assert!(md.contains("| 姓名 | 职业 |"));
        assert!(md.contains("---"), "首行后要有分隔行");
    }

    #[test]
    fn table_escapes_pipe_in_markdown() {
        let mut t = Table::new(1, 1);
        t.set_cell(0, 0, "a|b");
        assert!(t.to_markdown().contains("a\\|b"));
    }

    #[test]
    fn graph_add_remove() {
        let mut g = Graph::default();
        let a = g.add_node("A", 0.0, 0.0);
        let b = g.add_node("B", 100.0, 0.0);
        assert!(g.add_edge(&a, &b));
        assert!(!g.add_edge(&a, &b), "重复连线必须拒绝");
        assert!(!g.add_edge(&a, &a), "自连必须拒绝");
        assert_eq!(g.edges.len(), 1);
        assert!(g.remove_node(&a));
        assert_eq!(g.edges.len(), 0, "删节点要连带删边");
        assert_eq!(g.nodes.len(), 1);
    }

    #[test]
    fn block_plain_text_covers_all_kinds() {
        assert_eq!(Block::text("<p>正文</p>").plain_text(), "正文");
        assert_eq!(Block::heading(1, "<p>标题</p>").plain_text(), "标题");
        assert_eq!(Block::divider().plain_text(), "");

        let mut t = Table::new(1, 1);
        t.set_cell(0, 0, "格");
        assert!(Block::table(t).plain_text().contains("格"));

        let f = FileRef {
            name: "图.png".into(),
            ..Default::default()
        };
        assert_eq!(Block::file(f).plain_text(), "图.png");

        let mut g = Graph::default();
        g.add_node("节点文字", 0.0, 0.0);
        assert!(Block::graph(g).plain_text().contains("节点文字"));
    }

    #[test]
    fn block_serde_roundtrip_with_styles() {
        // 富文本样式藏在 HTML 里，必须原样往返
        let html = r#"<p><b>粗</b><i>斜</i><span style="color:#e33">红</span></p>"#;
        let b = Block::text(html);
        let j = serde_json::to_string(&b).unwrap();
        let back: Block = serde_json::from_str(&j).unwrap();
        assert_eq!(back.html, html);
        assert_eq!(back.plain_text(), "粗斜红");
    }

    #[test]
    fn block_kind_serde_uses_lowercase() {
        let b = Block::heading(2, "x");
        let j = serde_json::to_string(&b).unwrap();
        assert!(j.contains("\"type\":\"heading\""), "实际 {j}");
    }
}
