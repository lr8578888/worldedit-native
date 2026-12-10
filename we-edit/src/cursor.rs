//! 光标与选区。
//!
//! 位置用**字符索引**（不是字节），因为用户的移动语义是「一个字符」。
//! 但真正落到 `Document` 上时要转字节，由 `Document::byte_offset` 负责。

/// 一个插入点。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cursor {
    /// 字符索引
    pub char: usize,
}

impl Cursor {
    pub fn new(char: usize) -> Self {
        Self { char }
    }
    pub fn at_start() -> Self {
        Self { char: 0 }
    }
    pub fn move_by(self, delta: i64) -> Self {
        let v = self.char as i64 + delta;
        Self { char: v.max(0) as usize }
    }
}

/// 选区 = 锚点 + 头部，方向有意义（用于 Shift+方向键扩展）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Selection {
    pub anchor: Cursor,
    pub head: Cursor,
}

impl Selection {
    pub fn caret(at: usize) -> Self {
        Self { anchor: Cursor::new(at), head: Cursor::new(at) }
    }

    pub fn new(anchor: Cursor, head: Cursor) -> Self {
        Self { anchor, head }
    }

    /// 是否只是光标（没有选中内容）。
    pub fn is_caret(&self) -> bool {
        self.anchor.char == self.head.char
    }

    /// 选中区间 `[start, end)`，自动按大小排序。
    pub fn range(&self) -> (usize, usize) {
        let a = self.anchor.char;
        let b = self.head.char;
        (a.min(b), a.max(b))
    }

    pub fn start(&self) -> usize {
        self.range().0
    }

    pub fn end(&self) -> usize {
        self.range().1
    }

    /// 选中长度（字符数）。
    pub fn len(&self) -> usize {
        self.end() - self.start()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 折叠到起点（按左方向键取消选区的行为）。
    pub fn collapse_to_start(self) -> Self {
        let s = self.start();
        Self::caret(s)
    }

    /// 折叠到终点。
    pub fn collapse_to_end(self) -> Self {
        let e = self.end();
        Self::caret(e)
    }

    /// 扩展头部到头部位移（Shift+方向键）。
    pub fn extend(mut self, delta: i64) -> Self {
        self.head = self.head.move_by(delta);
        self
    }

    /// 移动光标并清除选区（普通方向键）。
    pub fn move_caret(self, delta: i64) -> Self {
        let base = if self.is_caret() {
            self.head.char
        } else if delta < 0 {
            self.start()
        } else {
            self.end()
        };
        Self::caret((base as i64 + delta).max(0) as usize)
    }

    /// 全部 clamp 到 `[0, max)`，防止越界。
    pub fn clamp(&self, char_len: usize) -> Self {
        Self {
            anchor: Cursor::new(self.anchor.char.min(char_len)),
            head: Cursor::new(self.head.char.min(char_len)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caret_has_no_range() {
        let s = Selection::caret(3);
        assert!(s.is_caret());
        assert_eq!(s.len(), 0);
        assert_eq!(s.range(), (3, 3));
    }

    #[test]
    fn selection_range_normalizes_direction() {
        // 反向选区（从后往前选）也要给出正确的区间
        let s = Selection::new(Cursor::new(5), Cursor::new(2));
        assert_eq!(s.range(), (2, 5));
        assert_eq!(s.len(), 3);
    }

    #[test]
    fn move_caret_collapses_to_correct_edge() {
        let s = Selection::new(Cursor::new(2), Cursor::new(5));
        // 向右移动：从右边界出发
        assert_eq!(s.move_caret(1).head.char, 6);
        // 向左移动：从左边界出发
        assert_eq!(s.move_caret(-1).head.char, 1);
    }

    #[test]
    fn move_caret_clamps_at_start() {
        let s = Selection::caret(0);
        assert_eq!(s.move_caret(-5).head.char, 0, "不能移到负位置");
    }

    #[test]
    fn extend_keeps_anchor() {
        let s = Selection::caret(3).extend(2);
        assert_eq!(s.anchor.char, 3);
        assert_eq!(s.head.char, 5);
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn clamp_to_length() {
        let s = Selection::new(Cursor::new(100), Cursor::new(50));
        let c = s.clamp(10);
        assert_eq!(c.anchor.char, 10);
        assert_eq!(c.head.char, 10);
    }

    #[test]
    fn collapse_to_edges() {
        let s = Selection::new(Cursor::new(2), Cursor::new(6));
        assert_eq!(s.collapse_to_start().head.char, 2);
        assert_eq!(s.collapse_to_end().head.char, 6);
    }
}
