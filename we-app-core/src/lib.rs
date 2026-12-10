//! 应用状态与交互逻辑（**不含窗口**）。
//!
//! 这一层是「桌面版的脑子」：持有文档、处理编辑操作、发出重绘请求。
//! 它不依赖 egui/winit/任何窗口系统，所以能在本机完整测试。
//!
//! 窗口层（`we-app`）只做三件事：把鼠标键盘事件翻译成 [`Action`]、
//! 调 [`App::apply`]、把 [`App::render`] 出的 pixmap 贴上屏。

pub mod selftest;

use we_edit::{Cursor, Document, Selection, Style};
use we_model::{Block, BlockKind, WorldState};

/// 一次用户操作。
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// 在当前光标处插入文本
    InsertText(String),
    /// 删除选区或光标前一个字符
    Backspace,
    /// 删除选区或光标后一个字符
    Delete,
    /// 移动光标（字符数）
    MoveCaret(i64),
    /// 扩展选区
    ExtendSelection(i64),
    /// 全选
    SelectAll,
    /// 移动光标到行首 / 行尾
    LineStart,
    LineEnd,
    /// 应用样式到选区（若无选区则应用到后续输入）
    ToggleBold,
    ToggleItalic,
    ToggleUnderline,
    ToggleStrike,
    SetColor(String),
    SetSize(f32),
    /// 撤销 / 重做
    Undo,
    Redo,
    /// 切换当前块类型（把文本块变成标题等）
    SetBlockKind(BlockKind),
    /// 插入新块（在当前块之后）
    NewBlock(BlockKind),
    /// 切换模块
    SwitchModule(String),
    /// 切换明暗主题
    ToggleTheme,
}

/// 编辑历史（撤销/重做）。
#[derive(Debug, Default)]
struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// 上限，与原版快照栈的量级一致
    limit: usize,
}

#[derive(Debug, Clone)]
struct Snapshot {
    html: String,
    sel_start: usize,
    sel_end: usize,
    label: String,
}

impl History {
    fn new() -> Self {
        Self { undo: Vec::new(), redo: Vec::new(), limit: 200 }
    }

    fn push(&mut self, snap: Snapshot) {
        self.undo.push(snap);
        if self.undo.len() > self.limit {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
}

/// 应用状态。
pub struct App {
    pub world: WorldState,
    /// 当前正在编辑的块索引
    pub editing: Option<usize>,
    /// 当前块的富文本文档
    pub doc: Document,
    pub selection: Selection,
    history: History,
    /// 待输入的样式（无选区时生效）
    pub pending_style: Style,
    /// 是否已修改（用于「未保存」提示）
    pub dirty: bool,
    /// 最近一次操作的说明（状态栏显示）
    pub status: String,
}

impl App {
    pub fn new(world: WorldState) -> Self {
        Self {
            world,
            editing: None,
            doc: Document::new(),
            selection: Selection::caret(0),
            history: History::new(),
            pending_style: Style::default(),
            dirty: false,
            status: String::new(),
        }
    }

    /// 打开某个块进入编辑。HTML 会解析成富文本。
    pub fn open_block(&mut self, index: usize) {
        let module = self.world.current_module.clone();
        let blocks = self.world.blocks_of(&module);
        let Some(b) = blocks.get(index) else {
            self.status = format!("块 {index} 不存在");
            return;
        };
        if !b.kind().has_text() {
            self.status = format!("{} 块不支持文本编辑", b.kind().label());
            return;
        }
        self.doc = we_edit::from_html(&b.html);
        self.editing = Some(index);
        self.selection = Selection::caret(self.doc.char_len());
        self.history = History::new();
        self.pending_style = Style::default();
    }

    /// 把当前文档写回块（HTML）。
    pub fn commit(&mut self) {
        let Some(i) = self.editing else { return };
        let module = self.world.current_module.clone();
        let html = we_edit::to_html(&self.doc);
        if let Some(b) = self.world.blocks_of_mut(&module).get_mut(i) {
            b.html = html;
            self.dirty = true;
        }
    }

    /// 关掉当前编辑。
    pub fn close_block(&mut self) {
        self.commit();
        self.editing = None;
        self.doc = Document::new();
        self.selection = Selection::caret(0);
    }

    /// 执行一个操作。
    pub fn apply(&mut self, action: Action) {
        match action {
            Action::InsertText(s) => self.insert_text(&s),
            Action::Backspace => self.backspace(),
            Action::Delete => self.delete_forward(),
            Action::MoveCaret(d) => {
                self.selection = self.selection.move_caret(d).clamp(self.doc.char_len());
            }
            Action::ExtendSelection(d) => {
                self.selection = self.selection.extend(d).clamp(self.doc.char_len());
            }
            Action::SelectAll => self.selection = self.doc.select_all(),
            Action::LineStart => {
                let line_start = self.line_start_of(self.selection.head.char);
                self.selection = Selection::caret(line_start);
            }
            Action::LineEnd => {
                let line_end = self.line_end_of(self.selection.head.char);
                self.selection = Selection::caret(line_end);
            }
            Action::ToggleBold => self.toggle_style(|s| s.toggle_bold(), "加粗"),
            Action::ToggleItalic => self.toggle_style(|s| s.toggle_italic(), "斜体"),
            Action::ToggleUnderline => self.toggle_style(|s| s.toggle_underline(), "下划线"),
            Action::ToggleStrike => self.toggle_style(|s| s.toggle_strike(), "删除线"),
            Action::SetColor(c) => self.set_style(Style::color(c), "颜色"),
            Action::SetSize(sz) => self.set_style(Style::size(sz), "字号"),
            Action::Undo => self.undo(),
            Action::Redo => self.redo(),
            Action::SetBlockKind(k) => self.set_block_kind(k),
            Action::NewBlock(k) => self.new_block(k),
            Action::SwitchModule(m) => {
                if self.world.modules.contains(&m) {
                    self.close_block();
                    self.world.current_module = m;
                }
            }
            Action::ToggleTheme => {
                self.world.dark = !self.world.dark;
                self.status = if self.world.dark { "夜间模式" } else { "日间模式" }.into();
            }
        }
    }

    fn snapshot(&mut self, label: &str) {
        let (s, e) = self.selection.range();
        self.history.push(Snapshot {
            html: we_edit::to_html(&self.doc),
            sel_start: s,
            sel_end: e,
            label: label.to_string(),
        });
    }

    fn insert_text(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        self.snapshot("输入");
        let (start, end) = self.selection.range();
        if start != end {
            self.doc.delete_chars(start, end);
        }
        self.doc.insert(start, s);
        // 无选区且有待用样式时，给新插入的文字染色
        if !self.pending_style.is_empty() {
            self.doc.apply_style(start, start + s.chars().count(), &self.pending_style);
        }
        let caret = start + s.chars().count();
        self.selection = Selection::caret(caret);
        self.commit();
    }

    fn backspace(&mut self) {
        let (start, end) = self.selection.range();
        if start == end {
            if start == 0 {
                return;
            }
            self.snapshot("退格");
            self.doc.delete_chars(start - 1, start);
            self.selection = Selection::caret(start - 1);
        } else {
            self.snapshot("删除选区");
            self.doc.delete_chars(start, end);
            self.selection = Selection::caret(start);
        }
        self.commit();
    }

    fn delete_forward(&mut self) {
        let (start, end) = self.selection.range();
        if start == end {
            if end >= self.doc.char_len() {
                return;
            }
            self.snapshot("向前删除");
            self.doc.delete_chars(start, start + 1);
        } else {
            self.snapshot("删除选区");
            self.doc.delete_chars(start, end);
        }
        self.selection = Selection::caret(start);
        self.commit();
    }

    fn toggle_style(&mut self, f: impl Fn(&mut Style), label: &str) {
        let (start, end) = self.selection.range();
        if start == end {
            // 无选区：翻转待用样式
            f(&mut self.pending_style);
            self.status = format!("{label}（将应用于后续输入）");
            return;
        }
        self.snapshot(label);
        // 先看选区起点当前是否已有该样式，有就取消，没有就加上
        let current = self.doc.style_at_char(start);
        let mut probe = current.clone();
        f(&mut probe);
        // 判断是否是「加上」：比较翻转后的值
        let adding = style_flag_changed_to_true(&current, &probe);
        if adding {
            let mut st = Style::default();
            f(&mut st);
            self.doc.apply_style(start, end, &st);
        } else {
            // 「取消」要真的把这个样式抹掉（置 None），不是留一个 Some(false)。
            // 留 Some(false) 会让后续 to_html 与「从未设置」区分开，导出时产生无意义差异。
            self.doc.remove_style(start, end, |s| {
                // 用 probe 判断该清理哪个字段
                let mut p = s.clone();
                f(&mut p);
                // 哪些字段从 Some(_) 变成了 Some(false) 或 None，就清哪个
                if p.bold != s.bold {
                    s.bold = None;
                }
                if p.italic != s.italic {
                    s.italic = None;
                }
                if p.underline != s.underline {
                    s.underline = None;
                }
                if p.strike != s.strike {
                    s.strike = None;
                }
            });
        }
        self.commit();
        self.status = label.to_string();
    }

    fn set_style(&mut self, st: Style, label: &str) {
        let (start, end) = self.selection.range();
        if start == end {
            self.pending_style = self.pending_style.merge(&st);
            self.status = format!("{label}（将应用于后续输入）");
            return;
        }
        self.snapshot(label);
        self.doc.apply_style(start, end, &st);
        self.commit();
        self.status = label.to_string();
    }

    fn undo(&mut self) {
        let Some(snap) = self.history.undo.pop() else {
            self.status = "没有可撤销的操作".into();
            return;
        };
        let cur = Snapshot {
            html: we_edit::to_html(&self.doc),
            sel_start: self.selection.start(),
            sel_end: self.selection.end(),
            label: snap.label.clone(),
        };
        self.history.redo.push(cur);
        self.restore(&snap);
        self.status = format!("撤销：{}", snap.label);
    }

    fn redo(&mut self) {
        let Some(snap) = self.history.redo.pop() else {
            self.status = "没有可重做的操作".into();
            return;
        };
        let cur = Snapshot {
            html: we_edit::to_html(&self.doc),
            sel_start: self.selection.start(),
            sel_end: self.selection.end(),
            label: snap.label.clone(),
        };
        self.history.undo.push(cur);
        self.restore(&snap);
        self.status = format!("重做：{}", snap.label);
    }

    fn restore(&mut self, snap: &Snapshot) {
        self.doc = we_edit::from_html(&snap.html);
        self.selection = Selection::new(
            Cursor::new(snap.sel_start),
            Cursor::new(snap.sel_end),
        )
        .clamp(self.doc.char_len());
        self.commit();
    }

    fn set_block_kind(&mut self, kind: BlockKind) {
        let Some(i) = self.editing else {
            self.status = "没有正在编辑的块".into();
            return;
        };
        let module = self.world.current_module.clone();
        self.commit();
        if let Some(b) = self.world.blocks_of_mut(&module).get_mut(i) {
            b.r#type = kind;
            if kind == BlockKind::Heading && b.level.is_none() {
                b.level = Some(1);
            }
            self.dirty = true;
            self.status = format!("转为{}", kind.label());
        }
    }

    fn new_block(&mut self, kind: BlockKind) {
        let module = self.world.current_module.clone();
        let at = self.editing.map(|i| i + 1).unwrap_or_else(|| {
            self.world.blocks_of(&module).len()
        });
        self.commit();
        let block = match kind {
            BlockKind::Heading => Block::heading(2, ""),
            BlockKind::Code => Block::code("plain", ""),
            BlockKind::Divider => Block::divider(),
            BlockKind::Quote => Block::quote(""),
            BlockKind::Highlight => Block::highlight(""),
            _ => Block::text(""),
        };
        let list = self.world.blocks_of_mut(&module);
        let at = at.min(list.len());
        list.insert(at, block);
        self.dirty = true;
        self.status = format!("插入{}块", kind.label());
    }

    /// 光标所在行的行首字符索引。
    fn line_start_of(&self, pos: usize) -> usize {
        let t: Vec<char> = self.doc.text().chars().collect();
        let mut i = pos.min(t.len());
        while i > 0 {
            if t[i - 1] == '\n' {
                return i;
            }
            i -= 1;
        }
        0
    }

    fn line_end_of(&self, pos: usize) -> usize {
        let t: Vec<char> = self.doc.text().chars().collect();
        let mut i = pos.min(t.len());
        while i < t.len() {
            if t[i] == '\n' {
                return i;
            }
            i += 1;
        }
        t.len()
    }

    /// 当前块列表（只读）。
    pub fn blocks(&self) -> &[Block] {
        self.world.blocks_of(&self.world.current_module)
    }

    pub fn can_undo(&self) -> bool {
        !self.history.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.history.redo.is_empty()
    }
}

/// 判断 `f` 是否把某个布尔样式从「非 true」翻成了「true」。
fn style_flag_changed_to_true(before: &Style, after: &Style) -> bool {
    (after.bold == Some(true) && before.bold != Some(true))
        || (after.italic == Some(true) && before.italic != Some(true))
        || (after.underline == Some(true) && before.underline != Some(true))
        || (after.strike == Some(true) && before.strike != Some(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app_with_text(text: &str) -> App {
        let mut w = WorldState::fresh("测试");
        w.blocks_of_mut("世界概览").push(Block::text(text));
        let mut a = App::new(w);
        a.open_block(0);
        a
    }

    #[test]
    fn opens_block_and_parses_html() {
        let a = app_with_text("<p>你好</p>");
        assert_eq!(a.doc.text(), "你好");
        assert_eq!(a.editing, Some(0));
        assert_eq!(a.selection.head.char, 2, "光标应在末尾");
    }

    #[test]
    fn non_text_block_refuses_edit() {
        let mut w = WorldState::fresh("t");
        w.blocks_of_mut("世界概览").push(Block::divider());
        let mut a = App::new(w);
        a.open_block(0);
        assert!(a.editing.is_none());
        assert!(a.status.contains("不支持"));
    }

    #[test]
    fn typing_inserts_at_caret() {
        let mut a = app_with_text("<p>ab</p>");
        a.selection = Selection::caret(1);
        a.apply(Action::InsertText("X".into()));
        assert_eq!(a.doc.text(), "aXb");
        assert_eq!(a.selection.head.char, 2, "光标应跟在插入内容后");
    }

    #[test]
    fn typing_replaces_selection() {
        let mut a = app_with_text("<p>abcdef</p>");
        a.selection = Selection::new(Cursor::new(1), Cursor::new(4));
        a.apply(Action::InsertText("X".into()));
        assert_eq!(a.doc.text(), "aXef");
    }

    #[test]
    fn backspace_deletes_previous_char() {
        let mut a = app_with_text("<p>你好</p>");
        a.apply(Action::Backspace);
        assert_eq!(a.doc.text(), "你");
        assert_eq!(a.selection.head.char, 1);
    }

    #[test]
    fn backspace_at_start_does_nothing() {
        let mut a = app_with_text("<p>ab</p>");
        a.selection = Selection::caret(0);
        a.apply(Action::Backspace);
        assert_eq!(a.doc.text(), "ab");
    }

    #[test]
    fn backspace_deletes_selection() {
        let mut a = app_with_text("<p>abcdef</p>");
        a.selection = Selection::new(Cursor::new(1), Cursor::new(4));
        a.apply(Action::Backspace);
        assert_eq!(a.doc.text(), "aef");
    }

    #[test]
    fn commit_writes_back_to_block() {
        let mut a = app_with_text("<p>ab</p>");
        a.apply(Action::InsertText("中文".into()));
        a.commit();
        let b = &a.blocks()[0];
        assert!(b.html.contains("中文"), "实际 {}", b.html);
        assert!(a.dirty);
    }

    #[test]
    fn bold_applies_to_selection() {
        let mut a = app_with_text("<p>abcd</p>");
        a.selection = Selection::new(Cursor::new(0), Cursor::new(2));
        a.apply(Action::ToggleBold);
        assert_eq!(a.doc.style_at_char(0).bold, Some(true));
        assert_eq!(a.doc.style_at_char(2).bold, None);
    }

    #[test]
    fn bold_toggles_off_when_already_bold() {
        let mut a = app_with_text("<p>abcd</p>");
        a.selection = Selection::new(Cursor::new(0), Cursor::new(2));
        a.apply(Action::ToggleBold);
        assert_eq!(a.doc.style_at_char(0).bold, Some(true));
        a.apply(Action::ToggleBold);
        assert_eq!(a.doc.style_at_char(0).bold, None, "再按一次应取消");
    }

    #[test]
    fn bold_without_selection_sets_pending() {
        let mut a = app_with_text("<p>ab</p>");
        a.selection = Selection::caret(2);
        a.apply(Action::ToggleBold);
        assert_eq!(a.pending_style.bold, Some(true));
        a.apply(Action::InsertText("新".into()));
        assert_eq!(a.doc.style_at_char(2).bold, Some(true), "后续输入应带粗体");
    }

    #[test]
    fn undo_redo_cycle() {
        let mut a = app_with_text("<p>ab</p>");
        a.apply(Action::InsertText("X".into()));
        assert_eq!(a.doc.text(), "abX");
        assert!(a.can_undo());
        a.apply(Action::Undo);
        assert_eq!(a.doc.text(), "ab");
        assert!(a.can_redo());
        a.apply(Action::Redo);
        assert_eq!(a.doc.text(), "abX");
    }

    #[test]
    fn undo_on_empty_history_is_safe() {
        let mut a = app_with_text("<p>ab</p>");
        a.apply(Action::Undo);
        assert_eq!(a.doc.text(), "ab");
        assert!(a.status.contains("没有可撤销"));
    }

    #[test]
    fn line_start_end() {
        let mut a = app_with_text("<p>第一行\n第二行</p>");
        a.selection = Selection::caret(5);
        a.apply(Action::LineStart);
        assert_eq!(a.selection.head.char, 4, "应在第二行行首");
        a.apply(Action::LineEnd);
        assert_eq!(a.selection.head.char, 7, "应在第二行行尾");
    }

    #[test]
    fn switch_module_changes_context() {
        let mut a = app_with_text("<p>x</p>");
        a.apply(Action::SwitchModule("地点总览".into()));
        assert_eq!(a.world.current_module, "地点总览");
        assert!(!a.world.modules.contains(&"不存在".to_string()));
        a.apply(Action::SwitchModule("不存在".into()));
        assert_eq!(a.world.current_module, "地点总览", "不存在的模块不应切换");
    }

    #[test]
    fn new_block_inserts_after_current() {
        let mut a = app_with_text("<p>原有</p>");
        a.apply(Action::NewBlock(BlockKind::Heading));
        assert_eq!(a.blocks().len(), 2);
        assert_eq!(a.blocks()[1].kind(), BlockKind::Heading);
    }

    #[test]
    fn set_block_kind_converts() {
        let mut a = app_with_text("<p>标题文字</p>");
        a.apply(Action::SetBlockKind(BlockKind::Heading));
        assert_eq!(a.blocks()[0].kind(), BlockKind::Heading);
        assert_eq!(a.blocks()[0].level, Some(1));
    }

    #[test]
    fn toggle_theme() {
        let mut a = app_with_text("<p>x</p>");
        let before = a.world.dark;
        a.apply(Action::ToggleTheme);
        assert_ne!(a.world.dark, before);
        assert!(a.status.contains("模式"));
    }

    #[test]
    fn cjk_editing_no_byte_corruption() {
        let mut a = app_with_text("<p>世界观设定</p>");
        a.selection = Selection::caret(0);
        a.apply(Action::InsertText("新".into()));
        assert_eq!(a.doc.text(), "新世界观设定");
        assert_eq!(a.doc.char_len(), 6);
    }
}
