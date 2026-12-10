//! 界面逻辑（**不依赖任何窗口系统**）。
//!
//! 这里放能在无图形环境测试的部分：状态机、按键映射、几何计算。
//! 窗口层（`we-app`）只负责把 egui 事件喂进来、把像素贴出去。
//!
//! 这样拆分的原因很实际：`eframe` 的依赖树里 `android-activity` 有编译 bug，
//! 在 Android 目标上必然拉入。把逻辑隔离出来，就能在本机完整验证它，
//! 而不必等 Windows CI。

pub mod canvas;
pub mod keys;
pub mod state;

pub use canvas::{compute_layout, hit_test, ViewGeometry};
pub use keys::{translate, Key, Mods};
pub use state::{Focus, UiState};
