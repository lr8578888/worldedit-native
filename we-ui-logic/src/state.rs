//! UI 状态机与事件翻译。
//!
//! 这里刻意把「界面逻辑」与「eframe 依赖」分开：
//! [`UiState`] 不依赖 egui，可单独测试；窗口层只是把它接上 eframe。
//!
//! 这样即使 eframe 在某平台编译不过（比如本机的 Android），
//! 界面逻辑仍然能被验证。

use we_app_core::{Action, App};
use we_model::{Block, BlockKind, WorldState};
use we_render::{layout::LayoutParams, theme::Theme};

/// 界面焦点区域。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// 模块列表（左栏）
    Modules,
    /// 正文编辑区
    Editor,
}

/// 界面状态（不依赖 egui）。
pub struct UiState {
    pub app: App,
    pub focus: Focus,
    pub theme: Theme,
    /// 视口尺寸（逻辑像素）
    pub viewport: (f32, f32),
    /// 左栏宽度
    pub sidebar_w: f32,
    /// 左栏是否收起
    pub sidebar_collapsed: bool,
    /// 滚动偏移
    pub scroll_y: f32,
    /// 状态栏文字
    pub toast: String,
    /// toast 剩余显示时间（秒）
    pub toast_left: f32,
}

impl UiState {
    pub fn new(world: WorldState) -> Self {
        let dark = world.dark;
        Self {
            app: App::new(world),
            focus: Focus::Editor,
            theme: Theme::for_dark(dark),
            viewport: (1280.0, 860.0),
            sidebar_w: 200.0,
            sidebar_collapsed: false,
            scroll_y: 0.0,
            toast: String::new(),
            toast_left: 0.0,
        }
    }

    /// 演示用的初始世界（首次启动时）。
    pub fn demo_world() -> WorldState {
        let mut w = WorldState::fresh("我的世界观");
        w.intro = "在这里写下你的世界。".into();
        w.blocks_of_mut("世界概览").push(Block::text(
            "<p>欢迎使用 WorldEdit 桌面版。点击任意文字开始编辑。</p>",
        ));
        w.blocks_of_mut("地点总览").push(Block::heading(2, "<p>地点总览</p>"));
        w.blocks_of_mut("地点总览").push(Block::text("<p>在下方记录你的地点。</p>"));
        w
    }

    /// 排版参数（跟随视口与主题）。
    pub fn layout_params(&self) -> LayoutParams {
        let pad = 32.0;
        LayoutParams {
            width: (self.viewport.0 - self.content_left()).max(200.0),
            font_size: self.theme.body_size(),
            line_height: 1.75,
            para_spacing: 10.0,
            padding_left: pad,
            padding_right: pad,
        }
    }

    /// 正文区左边界。
    pub fn content_left(&self) -> f32 {
        if self.sidebar_collapsed {
            0.0
        } else {
            self.sidebar_w
        }
    }

    /// 显示一条提示。
    pub fn say(&mut self, msg: impl Into<String>) {
        self.toast = msg.into();
        self.toast_left = 2.5;
    }

    /// 执行操作并同步主题。
    pub fn act(&mut self, a: Action) {
        let before_dark = self.app.world.dark;
        self.app.apply(a);
        if self.app.world.dark != before_dark {
            self.theme = Theme::for_dark(self.app.world.dark);
        }
        if !self.app.status.is_empty() {
            let s = self.app.status.clone();
            self.say(s);
        }
    }

    /// 切到某个模块并自动进入首块编辑。
    pub fn open_module(&mut self, module: &str) {
        self.act(Action::SwitchModule(module.to_string()));
        self.enter_first_block();
    }

    /// 进入当前模块第一个可编辑块。
    pub fn enter_first_block(&mut self) {
        if self.app.editing.is_some() {
            return;
        }
        let idx = self
            .app
            .blocks()
            .iter()
            .position(|b| b.kind().has_text());
        if let Some(i) = idx {
            self.app.open_block(i);
        }
    }

    /// 前进到下一个可编辑块。
    pub fn next_block(&mut self) {
        let cur = self.app.editing.unwrap_or(0);
        let blocks = self.app.blocks();
        for i in (cur + 1)..blocks.len() {
            if blocks[i].kind().has_text() {
                self.app.commit();
                self.app.open_block(i);
                return;
            }
        }
        self.say("已经是最后一个块");
    }

    /// 后退到上一个可编辑块。
    pub fn prev_block(&mut self) {
        let cur = self.app.editing.unwrap_or(0);
        let blocks = self.app.blocks();
        for i in (0..cur).rev() {
            if blocks[i].kind().has_text() {
                self.app.commit();
                self.app.open_block(i);
                return;
            }
        }
        self.say("已经是第一个块");
    }

    /// 每秒推进一次（用于 toast 计时）。
    pub fn tick(&mut self, dt: f32) {
        if self.toast_left > 0.0 {
            self.toast_left -= dt;
            if self.toast_left <= 0.0 {
                self.toast.clear();
            }
        }
    }

    /// 当前模块名。
    pub fn current_module(&self) -> String {
        self.app.world.current_module.clone()
    }

    /// 模块列表（含每块数量，用于左栏显示）。
    pub fn module_list(&self) -> Vec<(String, usize, bool)> {
        let cur = self.current_module();
        self.app
            .world
            .modules
            .iter()
            .map(|m| {
                let n = self.app.world.blocks_of(m).len();
                (m.clone(), n, *m == cur)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_world_has_content() {
        let w = UiState::demo_world();
        assert!(!w.blocks_of("世界概览").is_empty());
        assert!(!w.blocks_of("地点总览").is_empty());
    }

    #[test]
    fn theme_follows_dark_flag() {
        let mut w = WorldState::fresh("t");
        w.dark = true;
        let ui = UiState::new(w);
        assert!(ui.theme.dark);
    }

    #[test]
    fn toggle_theme_updates_ui_theme() {
        let mut ui = UiState::new(WorldState::fresh("t"));
        assert!(!ui.theme.dark);
        ui.act(Action::ToggleTheme);
        assert!(ui.theme.dark, "UI 主题必须跟着切换");
        ui.act(Action::ToggleTheme);
        assert!(!ui.theme.dark);
    }

    #[test]
    fn content_left_respects_sidebar() {
        let mut ui = UiState::new(WorldState::fresh("t"));
        ui.sidebar_collapsed = false;
        assert_eq!(ui.content_left(), 200.0);
        ui.sidebar_collapsed = true;
        assert_eq!(ui.content_left(), 0.0);
    }

    #[test]
    fn layout_params_follow_viewport() {
        let mut ui = UiState::new(WorldState::fresh("t"));
        ui.viewport = (1000.0, 800.0);
        let p = ui.layout_params();
        assert!(p.width > 0.0);
        assert!(p.width < 1000.0, "要减去左栏宽度");
    }

    #[test]
    fn open_module_enters_first_block() {
        let mut ui = UiState::new(UiState::demo_world());
        ui.open_module("地点总览");
        assert_eq!(ui.current_module(), "地点总览");
        assert!(ui.app.editing.is_some(), "应自动进入首块");
    }

    #[test]
    fn next_prev_block_navigates() {
        let mut ui = UiState::new(UiState::demo_world());
        ui.open_module("地点总览");
        let first = ui.app.editing.unwrap();
        ui.next_block();
        assert_eq!(ui.app.editing.unwrap(), first + 1);
        ui.prev_block();
        assert_eq!(ui.app.editing.unwrap(), first);
    }

    #[test]
    fn nav_at_edges_is_safe() {
        let mut ui = UiState::new(UiState::demo_world());
        ui.open_module("地点总览");
        ui.prev_block();
        assert!(ui.toast.contains("第一个") || ui.app.editing == Some(0));
    }

    #[test]
    fn toast_expires() {
        let mut ui = UiState::new(WorldState::fresh("t"));
        ui.say("提示");
        assert!(!ui.toast.is_empty());
        ui.tick(3.0);
        assert!(ui.toast.is_empty(), "超时后应清空");
    }

    #[test]
    fn module_list_marks_current() {
        let mut ui = UiState::new(UiState::demo_world());
        let list = ui.module_list();
        assert!(!list.is_empty());
        let cur = list.iter().filter(|(_, _, active)| *active).count();
        assert_eq!(cur, 1, "只能有一个当前模块");
    }

    #[test]
    fn typing_through_ui_updates_block() {
        let mut ui = UiState::new(UiState::demo_world());
        ui.open_module("世界概览");
        ui.act(Action::InsertText("新内容".into()));
        let html = &ui.app.blocks()[0].html;
        assert!(html.contains("新内容"), "实际 {html}");
    }

    #[test]
    fn block_kind_label_used_in_status() {
        let mut ui = UiState::new(UiState::demo_world());
        ui.open_module("世界概览");
        ui.act(Action::SetBlockKind(BlockKind::Heading));
        assert!(ui.app.status.contains("标题") || ui.toast.contains("标题"));
    }
}
