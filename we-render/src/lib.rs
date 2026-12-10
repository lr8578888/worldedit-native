//! # 渲染层
//!
//! 把 `we-model` 的数据 + `we-edit` 的富文本排成像素。
//!
//! **这一层不依赖窗口系统**，所以：
//! - 在 Android 本机可以出 PNG 逐帧验证外观（这是本项目的验收手段）
//! - 在 Windows 上同一套代码画到窗口位图，像素一致
//!
//! 分工：
//! - [`font`]   字体加载与字形缓存（含 CJK）
//! - [`layout`] 文本换行、测量、行盒
//! - [`paint`]  画到 tiny_skia 的 Pixmap
//! - [`theme`]  配色（对齐原版 CSS 变量）

pub mod font;
pub mod layout;
pub mod paint;
pub mod theme;

pub use font::FontSet;
pub use layout::{LayoutEngine, LineBox, PlacedGlyph};
pub use paint::{PaintCtx, Painter};
pub use theme::Theme;
