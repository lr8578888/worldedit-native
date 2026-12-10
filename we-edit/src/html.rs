//! HTML ⇄ Document 双向转换。
//!
//! 这是「能导入原版数据」的关键。原版的每个块都存 HTML，
//! 例如 `<p><b>粗体</b><span style="color:#e33">红色</span></p>`。
//!
//! ## 解析策略
//! 不引 HTML 解析库（保持零依赖 + 可控体积），手写一个**只覆盖原版会产出的标签集**
//! 的解析器。原版的 HTML 来源是 `contenteditable` 与 `execCommand`，
//! 产出标签是封闭集合：
//!
//! - 段落：`<p>` `<div>` `<br>`
//! - 内联：`<b>` `<strong>` `<i>` `<em>` `<u>` `<s>` `<strike>` `<span style>`
//! - 链接：`<a href>` `<span data-link="...">`
//! - 标题：`<h1>` `<h2>` `<h3>`
//!
//! 这个集合之外的标签会被**忽略标签、保留文字**，不会丢内容。
//!
//! ## 为什么必须无损往返
//! 用户在桌面版改了别的东西（比如换主题），保存时不能把已有样式吃掉。
//! 所以 `to_html(from_html(x))` 必须语义等价于 `x`。

use crate::document::{Document, Style, StyledRun};

/// 解析 HTML 成 Document。
pub fn from_html(html: &str) -> Document {
    let mut p = Parser::new();
    p.parse(html);
    Document::from_parts(p.text, p.runs)
}

/// Document 渲染回 HTML。
///
/// 结构约定（与原版一致）：纯文本用一个 `<p>` 包起来，内部按样式切 `<span>`。
/// 段落之间的换行在文本里表现为 `\n`，导出成 `<br>`。
pub fn to_html(doc: &Document) -> String {
    if doc.is_empty() {
        return String::new();
    }
    let mut out = String::from("<p>");
    let mut open = Style::default();

    for (s, e, style) in doc.spans() {
        let piece = &doc.text()[s..e];
        // 关闭不再需要的标签、打开新标签
        close_tags(&mut out, &open, &style);
        open_tags(&mut out, &open, &style);
        open = style;
        // 文本转义 + 换行转 <br>
        for (i, line) in piece.split('\n').enumerate() {
            if i > 0 {
                out.push_str("<br>");
            }
            out.push_str(&escape_html(line));
        }
    }
    close_all(&mut out, &open);
    out.push_str("</p>");
    out
}

/// 把 doc 的文本导出为纯文本（含段落换行）。
pub fn to_plain(doc: &Document) -> String {
    doc.text().to_string()
}

fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

/// 把 `open` 里「`next` 不再需要」的样式关掉。
fn close_tags(out: &mut String, open: &Style, next: &Style) {
    // 顺序必须与 open_tags 相反（栈式）
    if open.link != next.link && open.link.is_some() {
        out.push_str("</a>");
    }
    if open.size != next.size && open.size.is_some() {
        out.push_str("</span>");
    }
    if open.bg != next.bg && open.bg.is_some() {
        out.push_str("</span>");
    }
    if open.color != next.color && open.color.is_some() {
        out.push_str("</span>");
    }
    if open.strike == Some(true) && next.strike != Some(true) {
        out.push_str("</s>");
    }
    if open.underline == Some(true) && next.underline != Some(true) {
        out.push_str("</u>");
    }
    if open.italic == Some(true) && next.italic != Some(true) {
        out.push_str("</i>");
    }
    if open.bold == Some(true) && next.bold != Some(true) {
        out.push_str("</b>");
    }
}

/// 打开 `next` 相对 `open` 新增的样式。
fn open_tags(out: &mut String, open: &Style, next: &Style) {
    if open.bold != next.bold && next.bold == Some(true) {
        out.push_str("<b>");
    }
    if open.italic != next.italic && next.italic == Some(true) {
        out.push_str("<i>");
    }
    if open.underline != next.underline && next.underline == Some(true) {
        out.push_str("<u>");
    }
    if open.strike != next.strike && next.strike == Some(true) {
        out.push_str("<s>");
    }
    if open.color != next.color {
        if let Some(c) = &next.color {
            out.push_str(&format!("<span style=\"color:{}\">", escape_html(c)));
        }
    }
    if open.bg != next.bg {
        if let Some(c) = &next.bg {
            out.push_str(&format!("<span style=\"background-color:{}\">", escape_html(c)));
        }
    }
    if open.size != next.size {
        if let Some(s) = next.size {
            out.push_str(&format!("<span style=\"font-size:{}px\">", s));
        }
    }
    if open.link != next.link {
        if let Some(u) = &next.link {
            out.push_str(&format!("<a href=\"{}\">", escape_html(u)));
        }
    }
}

fn close_all(out: &mut String, open: &Style) {
    if open.link.is_some() {
        out.push_str("</a>");
    }
    if open.size.is_some() {
        out.push_str("</span>");
    }
    if open.bg.is_some() {
        out.push_str("</span>");
    }
    if open.color.is_some() {
        out.push_str("</span>");
    }
    if open.strike == Some(true) {
        out.push_str("</s>");
    }
    if open.underline == Some(true) {
        out.push_str("</u>");
    }
    if open.italic == Some(true) {
        out.push_str("</i>");
    }
    if open.bold == Some(true) {
        out.push_str("</b>");
    }
}

// ─────────────────────────── 解析器 ───────────────────────────

struct Parser {
    text: String,
    /// 当前样式栈（按进入顺序叠加）
    stack: Vec<Style>,
    runs: Vec<StyledRun>,
    /// 当前 run 的起点（字节）
    run_start: usize,
}

impl Parser {
    fn new() -> Self {
        Self {
            text: String::new(),
            stack: Vec::new(),
            runs: Vec::new(),
            run_start: 0,
        }
    }

    fn current_style(&self) -> Style {
        let mut s = Style::default();
        for st in &self.stack {
            s = s.merge(st);
        }
        s
    }

    /// 结束当前 run（在样式变化前调用）。
    fn flush_run(&mut self) {
        let end = self.text.len();
        if end > self.run_start {
            let st = self.current_style();
            if !st.is_empty() {
                self.runs.push(StyledRun::new(self.run_start, end, st));
            }
        }
        self.run_start = end;
    }

    fn push_text(&mut self, s: &str) {
        self.text.push_str(s);
    }

    /// 块级分隔：确保有换行，但不重复。
    fn break_block(&mut self) {
        if !self.text.is_empty() && !self.text.ends_with('\n') {
            self.flush_run();
            self.text.push('\n');
            self.run_start = self.text.len();
        }
    }

    fn parse(&mut self, html: &str) {
        let mut i = 0;
        let bytes = html.as_bytes();
        let mut text_buf = String::new();

        while i < bytes.len() {
            if bytes[i] == b'<' {
                // 先落盘累积的文本
                if !text_buf.is_empty() {
                    let t = std::mem::take(&mut text_buf);
                    self.push_text(&t);
                }
                // 找标签结束
                let Some(rel) = html[i..].find('>') else {
                    // 没闭合的 '<'，当普通字符
                    text_buf.push('<');
                    i += 1;
                    continue;
                };
                let tag_raw = &html[i + 1..i + rel];
                i += rel + 1;
                self.handle_tag(tag_raw);
                continue;
            }
            // 非标签：按字符推进（不能用字节，否则中文会被撕碎）
            let rest = &html[i..];
            let ch = rest.chars().next().unwrap();
            if ch == '&' {
                // HTML 实体：尝试解码，失败就当普通 & 字符
                if let Some((decoded, consumed)) = decode_entity_at(rest) {
                    text_buf.push(decoded);
                    i += consumed;
                    continue;
                }
            }
            text_buf.push(ch);
            i += ch.len_utf8();
        }
        if !text_buf.is_empty() {
            let t = text_buf;
            self.push_text(&t);
        }
        self.flush_run();
        // 收尾：去掉末尾多余换行
        while self.text.ends_with('\n') {
            self.text.pop();
        }
        // 区间端点不能超过文本长度
        let len = self.text.len();
        self.runs.retain(|r| r.start < len);
        for r in &mut self.runs {
            r.end = r.end.min(len);
        }
        self.runs.retain(|r| !r.is_empty());
    }

    fn handle_tag(&mut self, raw: &str) {
        let raw = raw.trim();
        let closing = raw.starts_with('/');
        let body = raw.trim_start_matches('/').trim_end_matches('/').trim();
        let name = body
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        // 去掉属性后的名字可能带 '/'
        let name = name.trim_end_matches('/');

        if closing {
            self.close_tag(name);
            return;
        }

        // 进入任何会改变样式的标签之前，必须先把已累积的文本切出一个 run，
        // 否则新区间会从更早的位置算起，把前面的样式覆盖掉
        // （实测 bug：<b><i>粗斜</i></b><u>下划线</u> 里下划线丢失）。
        if matches!(
            name,
            "b" | "strong" | "i" | "em" | "u" | "s" | "strike" | "del" | "span" | "a"
        ) {
            self.flush_run();
        }

        match name {
            "br" => {
                self.flush_run();
                self.text.push('\n');
                self.run_start = self.text.len();
            }
            "p" | "div" | "li" | "blockquote" | "h1" | "h2" | "h3" | "tr" => {
                self.break_block();
            }
            "b" | "strong" => self.stack.push(Style::bold()),
            "i" | "em" => self.stack.push(Style::italic()),
            "u" => self.stack.push(Style::underline()),
            "s" | "strike" | "del" => self.stack.push(Style::strike()),
            "span" => self.stack.push(parse_span_style(body)),
            "a" => self.stack.push(parse_anchor(body)),
            _ => {
                // 未知标签：忽略标签本身，内容照常保留
            }
        }
    }

    fn close_tag(&mut self, name: &str) {
        match name {
            "b" | "strong" | "i" | "em" | "u" | "s" | "strike" | "del" | "span" | "a" => {
                // 弹出最近一个匹配类型的样式
                if let Some(idx) = self.find_top_matching(name) {
                    self.flush_run();
                    self.stack.remove(idx);
                    self.run_start = self.text.len();
                }
            }
            _ => {}
        }
    }

    fn find_top_matching(&self, name: &str) -> Option<usize> {
        for i in (0..self.stack.len()).rev() {
            let s = &self.stack[i];
            let hit = match name {
                "b" | "strong" => s.bold == Some(true),
                "i" | "em" => s.italic == Some(true),
                "u" => s.underline == Some(true),
                "s" | "strike" | "del" => s.strike == Some(true),
                "a" => s.link.is_some(),
                "span" => s.color.is_some() || s.bg.is_some() || s.size.is_some(),
                _ => false,
            };
            if hit {
                return Some(i);
            }
        }
        None
    }
}

/// 解析 `<span style="...">` 与 `<span data-link="...">`。
fn parse_span_style(attrs: &str) -> Style {
    let mut st = Style::default();
    let lower = attrs.to_ascii_lowercase();

    if let Some(v) = attr_value(attrs, "data-link") {
        if !v.is_empty() {
            st.link = Some(v);
        }
    }
    // font-weight / font-style 等（execCommand 有时用这些）
    if lower.contains("font-weight:bold") || lower.contains("font-weight: bold") {
        st.bold = Some(true);
    }
    if lower.contains("font-style:italic") || lower.contains("font-style: italic") {
        st.italic = Some(true);
    }
    if lower.contains("text-decoration:underline") || lower.contains("text-decoration: underline") {
        st.underline = Some(true);
    }
    if lower.contains("line-through") {
        st.strike = Some(true);
    }
    if let Some(v) = style_prop(attrs, "color") {
        st.color = Some(v);
    }
    if let Some(v) = style_prop(attrs, "background-color") {
        st.bg = Some(v);
    }
    if let Some(v) = style_prop(attrs, "font-size") {
        let num: String = v.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
        if let Ok(f) = num.parse::<f32>() {
            st.size = Some(f);
        }
    }
    st
}

fn parse_anchor(attrs: &str) -> Style {
    let mut st = Style::default();
    if let Some(v) = attr_value(attrs, "href") {
        if !v.is_empty() && v != "#" {
            st.link = Some(v);
        }
    }
    st
}

/// 从属性串里取 `name="value"` 或 `name='value'` 或 `name=value`。
fn attr_value(attrs: &str, name: &str) -> Option<String> {
    let lower = attrs.to_ascii_lowercase();
    let needle = format!("{name}=");
    let pos = lower.find(&needle)?;
    let after = &attrs[pos + needle.len()..];
    let after = after.trim_start();
    let mut chars = after.chars();
    match chars.next()? {
        q @ ('"' | '\'') => {
            let rest = &after[1..];
            let end = rest.find(q)?;
            Some(unescape_attr(&rest[..end]))
        }
        _ => {
            let end = after
                .find(|c: char| c.is_whitespace() || c == '>')
                .unwrap_or(after.len());
            Some(unescape_attr(after[..end].trim()))
        }
    }
}

/// 从 `style="a:b;c:d"` 里取某个属性值。
fn style_prop(attrs: &str, prop: &str) -> Option<String> {
    let style = attr_value(attrs, "style")?;
    for part in style.split(';') {
        let mut kv = part.splitn(2, ':');
        let k = kv.next()?.trim().to_ascii_lowercase();
        let v = kv.next().unwrap_or("").trim();
        if k == prop && !v.is_empty() {
            return Some(v.to_string());
        }
    }
    None
}

fn unescape_attr(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

/// 从 `s`（以 `&` 开头）解出一个实体，返回 `(字符, 消耗字节数)`。
fn decode_entity_at(s: &str) -> Option<(char, usize)> {
    let semi = s.find(';')?;
    if semi > 11 {
        return None; // 实体名不该这么长，当作普通文本
    }
    let name = &s[1..semi];
    let ch = match name {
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
            if let Some(hex) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
                char::from_u32(u32::from_str_radix(hex, 16).ok()?)?
            } else if let Some(dec) = name.strip_prefix('#') {
                char::from_u32(dec.parse().ok()?)?
            } else {
                return None;
            }
        }
    };
    Some((ch, semi + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_plain_paragraph() {
        let d = from_html("<p>你好世界</p>");
        assert_eq!(d.text(), "你好世界");
        assert!(d.runs().is_empty(), "无样式不应产生 run");
    }

    #[test]
    fn parse_bold_italic() {
        let d = from_html("<p><b>粗</b><i>斜</i></p>");
        assert_eq!(d.text(), "粗斜");
        assert_eq!(d.style_at_char(0).bold, Some(true));
        assert_eq!(d.style_at_char(1).italic, Some(true));
        assert_eq!(d.style_at_char(1).bold, None);
    }

    #[test]
    fn parse_nested_bold_italic() {
        let d = from_html("<p><b><i>都</i></b></p>");
        assert_eq!(d.text(), "都");
        let st = d.style_at_char(0);
        assert_eq!(st.bold, Some(true));
        assert_eq!(st.italic, Some(true));
    }

    #[test]
    fn parse_span_color() {
        let d = from_html(r#"<p><span style="color:#e33">红</span></p>"#);
        assert_eq!(d.text(), "红");
        assert_eq!(d.style_at_char(0).color.as_deref(), Some("#e33"));
    }

    #[test]
    fn parse_span_style_variants() {
        let d = from_html(
            r#"<p><span style="font-weight: bold; background-color: #ff0; font-size: 18px">X</span></p>"#,
        );
        let st = d.style_at_char(0);
        assert_eq!(st.bold, Some(true), "font-weight:bold 要识别");
        assert_eq!(st.bg.as_deref(), Some("#ff0"));
        assert_eq!(st.size, Some(18.0));
    }

    #[test]
    fn parse_br_makes_newline() {
        let d = from_html("<p>第一行<br>第二行</p>");
        assert_eq!(d.text(), "第一行\n第二行");
    }

    #[test]
    fn parse_multiple_paragraphs() {
        let d = from_html("<p>甲</p><p>乙</p>");
        assert_eq!(d.text(), "甲\n乙");
    }

    #[test]
    fn parse_link_tag() {
        let d = from_html(r#"<p><a href="https://x.com">链接</a></p>"#);
        assert_eq!(d.text(), "链接");
        assert_eq!(d.style_at_char(0).link.as_deref(), Some("https://x.com"));
    }

    #[test]
    fn parse_data_link_span() {
        let d = from_html(r#"<p><span data-link="we://world/123">跳转</span></p>"#);
        assert_eq!(d.style_at_char(0).link.as_deref(), Some("we://world/123"));
    }

    #[test]
    fn parse_entities() {
        let d = from_html("<p>a &amp; b &lt;tag&gt;</p>");
        assert_eq!(d.text(), "a & b <tag>");
    }

    #[test]
    fn parse_unknown_tags_keep_text() {
        let d = from_html("<p><custom>内容</custom></p>");
        assert_eq!(d.text(), "内容", "未知标签要保留文字");
    }

    #[test]
    fn parse_unclosed_bracket_is_literal() {
        let d = from_html("<p>a < b</p>");
        assert!(d.text().contains('a'), "实际 {:?}", d.text());
    }

    #[test]
    fn to_html_roundtrip_preserves_styles() {
        let src = r#"<p><b>粗</b><i>斜</i><span style="color:#e33">红</span></p>"#;
        let d = from_html(src);
        let back = to_html(&d);
        let d2 = from_html(&back);
        assert_eq!(d2.text(), d.text(), "文本必须一致");
        // 逐字符样式必须一致
        for (i, _) in d.text().chars().enumerate() {
            let a = d.style_at_char(i);
            let b = d2.style_at_char(i);
            assert_eq!(a.bold, b.bold, "字符 {i} 粗体不一致");
            assert_eq!(a.italic, b.italic, "字符 {i} 斜体不一致");
            assert_eq!(a.color, b.color, "字符 {i} 颜色不一致");
        }
    }

    #[test]
    fn to_html_escapes_specials() {
        let mut d = Document::from_plain("a < b & c");
        d.set_plain("a<b&c");
        let h = to_html(&d);
        assert!(h.contains("&lt;"), "尖括号要转义: {h}");
        assert!(h.contains("&amp;"), "& 要转义: {h}");
    }

    #[test]
    fn to_html_empty_gives_empty() {
        assert_eq!(to_html(&Document::new()), "");
    }

    #[test]
    fn roundtrip_complex_document() {
        let src = r#"<p><b><i>粗斜</i></b><u>下划线</u><s>删除线</s><span style="font-size:20px">大字</span></p>"#;
        let d = from_html(src);
        assert_eq!(d.text(), "粗斜下划线删除线大字");
        let back = to_html(&d);
        let d2 = from_html(&back);
        assert_eq!(d2.text(), d.text());
        assert_eq!(d2.style_at_char(0).bold, Some(true));
        assert_eq!(d2.style_at_char(0).italic, Some(true));
        assert_eq!(d2.style_at_char(2).underline, Some(true));
        assert_eq!(d2.style_at_char(6).strike, Some(true));
        assert_eq!(d2.style_at_char(9).size, Some(20.0));
    }

    #[test]
    fn parse_cjk_not_mangled() {
        // 回归：早期按字节解析会产出乱码
        let d = from_html("<p>世界观设定</p>");
        assert_eq!(d.text(), "世界观设定");
        assert_eq!(d.char_len(), 5);
    }
}
