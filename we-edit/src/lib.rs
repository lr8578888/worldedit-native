//! # 区间式富文本引擎
//!
//! 替代浏览器的 `contenteditable`。核心表示：
//!
//! ```text
//! text:  "粗体斜体红色"
//! runs:  [ (0..2, {bold}), (2..4, {italic}), (4..6, {color:#e33}) ]
//! ```
//!
//! 也就是「一段纯文本 + 若干带样式的字节区间」。这是所有现代编辑器
//! （VS Code、Google Docs、ProseMirror）的共同底层思路，
//! 好处是插入/删除只是文本操作 + 区间平移，不会有 DOM 那样的嵌套结构问题。
//!
//! ## 为什么区间用字节偏移
//! Rust 字符串天然按 UTF-8 字节索引，用字节偏移可以零拷贝切片。
//! 但**对外的光标位置必须用字符索引**（用户按一次左键退一个字符，不是退一个字节），
//! 所以这里的 `byte_offset(char_idx)` / `char_offset(byte_idx)` 是高频且必须正确的函数。
//!
//! ## 与原版的兼容
//! 原版把样式存在 HTML 里。本引擎提供 [`Document::from_html`] 与
//! [`Document::to_html`]，双向无损往返——这是能导入原版数据的前提。

pub mod cursor;
pub mod document;
pub mod html;

pub use cursor::{Cursor, Selection};
pub use document::{Document, Style, StyledRun};
pub use html::{from_html, to_html};
