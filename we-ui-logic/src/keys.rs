//! 键鼠事件 → `Action` 的映射。
//!
//! 不依赖 egui：输入一个「按键描述」，输出 `Action`。
//! 这样快捷键行为可以脱离窗口系统测试。
//!
//! 快捷键对齐桌面习惯，并且**不覆盖原版语义**：
//! - Ctrl+S 保存（原版是自动保存，这里给显式反馈）
//! - Ctrl+Z / Ctrl+Shift+Z 撤销重做（走自己的历史栈）
//! - Ctrl+B / I / U 加粗斜体下划线
//! - Ctrl+A 全选
//! - Home / End 行首行尾
//! - Tab / Shift+Tab 切块

use we_app_core::Action;

/// 一个按键（与具体 GUI 框架解耦）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Backspace,
    Delete,
    Enter,
    Tab,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    /// 其它按键（忽略）
    Other,
}

/// 修饰键状态。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// 把一次按键翻译成动作。没有对应动作返回 `None`。
pub fn translate(key: &Key, mods: Mods) -> Option<Action> {
    // 有 Ctrl 时优先走快捷键
    if mods.ctrl {
        return match key {
            Key::Char('z') | Key::Char('Z') => Some(if mods.shift {
                Action::Redo
            } else {
                Action::Undo
            }),
            Key::Char('y') | Key::Char('Y') => Some(Action::Redo),
            Key::Char('a') | Key::Char('A') => Some(Action::SelectAll),
            Key::Char('b') | Key::Char('B') => Some(Action::ToggleBold),
            Key::Char('i') | Key::Char('I') => Some(Action::ToggleItalic),
            Key::Char('u') | Key::Char('U') => Some(Action::ToggleUnderline),
            Key::Home => Some(Action::LineStart),
            Key::End => Some(Action::LineEnd),
            _ => None,
        };
    }

    match key {
        Key::Backspace => Some(Action::Backspace),
        Key::Delete => Some(Action::Delete),
        Key::Enter => Some(Action::InsertText("\n".into())),
        Key::Left => Some(if mods.shift {
            Action::ExtendSelection(-1)
        } else {
            Action::MoveCaret(-1)
        }),
        Key::Right => Some(if mods.shift {
            Action::ExtendSelection(1)
        } else {
            Action::MoveCaret(1)
        }),
        // 上下键在没有行信息时退化为大跳，避免「按了没反应」
        Key::Up => Some(Action::MoveCaret(-40)),
        Key::Down => Some(Action::MoveCaret(40)),
        Key::Home => Some(Action::LineStart),
        Key::End => Some(Action::LineEnd),
        Key::Char(c) => Some(Action::InsertText(c.to_string())),
        _ => None,
    }
}

/// Tab / Shift+Tab 是「切块」而不是插入字符，单独处理。
pub fn tab_target(mods: Mods) -> bool {
    mods.shift
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(ctrl: bool, shift: bool) -> Mods {
        Mods { ctrl, shift, alt: false }
    }

    #[test]
    fn plain_char_inserts() {
        assert_eq!(translate(&Key::Char('a'), Mods::default()), Some(Action::InsertText("a".into())));
    }

    #[test]
    fn cjk_char_inserts_even_with_shift() {
        // Shift 打大写/符号，但中文字符不应被吞
        assert_eq!(
            translate(&Key::Char('世'), m(false, true)),
            Some(Action::InsertText("世".into()))
        );
    }

    #[test]
    fn ctrl_z_undoes() {
        assert_eq!(translate(&Key::Char('z'), m(true, false)), Some(Action::Undo));
    }

    #[test]
    fn ctrl_shift_z_redoes() {
        assert_eq!(translate(&Key::Char('z'), m(true, true)), Some(Action::Redo));
    }

    #[test]
    fn ctrl_y_also_redoes() {
        assert_eq!(translate(&Key::Char('y'), m(true, false)), Some(Action::Redo));
    }

    #[test]
    fn ctrl_b_i_u_toggle_styles() {
        assert_eq!(translate(&Key::Char('b'), m(true, false)), Some(Action::ToggleBold));
        assert_eq!(translate(&Key::Char('i'), m(true, false)), Some(Action::ToggleItalic));
        assert_eq!(translate(&Key::Char('u'), m(true, false)), Some(Action::ToggleUnderline));
    }

    #[test]
    fn ctrl_a_selects_all() {
        assert_eq!(translate(&Key::Char('a'), m(true, false)), Some(Action::SelectAll));
    }

    #[test]
    fn arrows_move_or_extend() {
        assert_eq!(translate(&Key::Left, m(false, false)), Some(Action::MoveCaret(-1)));
        assert_eq!(translate(&Key::Left, m(false, true)), Some(Action::ExtendSelection(-1)));
        assert_eq!(translate(&Key::Right, m(false, true)), Some(Action::ExtendSelection(1)));
    }

    #[test]
    fn backspace_and_delete() {
        assert_eq!(translate(&Key::Backspace, Mods::default()), Some(Action::Backspace));
        assert_eq!(translate(&Key::Delete, Mods::default()), Some(Action::Delete));
    }

    #[test]
    fn enter_inserts_newline() {
        assert_eq!(translate(&Key::Enter, Mods::default()), Some(Action::InsertText("\n".into())));
    }

    #[test]
    fn home_end_go_line_bounds() {
        assert_eq!(translate(&Key::Home, Mods::default()), Some(Action::LineStart));
        assert_eq!(translate(&Key::End, Mods::default()), Some(Action::LineEnd));
    }

    #[test]
    fn ctrl_with_unmapped_key_does_nothing() {
        // Ctrl+W 之类不能变成插入 'w'
        assert_eq!(translate(&Key::Char('w'), m(true, false)), None);
    }

    #[test]
    fn ctrl_is_not_swallowed_into_text() {
        // 关键：带 Ctrl 的字母绝不能当文本插入，否则会出现「按下 Ctrl+S 却输出了 s」
        for c in ['s', 'f', 'p', 'n'] {
            assert_eq!(translate(&Key::Char(c), m(true, false)), None, "Ctrl+{c} 不该插入文字");
        }
    }
}
