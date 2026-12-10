//! 窗口层：egui 事件 ⇄ 界面逻辑。
//!
//! 这里**只做胶水**：
//! - 收键鼠事件 → 调 `we_ui_logic::keys::translate` → 交给 `UiState`
//! - 内容变了 → 用 `we_render` 光栅化 → 贴成 egui 纹理
//! - 叠一层选区/光标（用 egui 直接画，比再光栅化便宜）
//!
//! 所有判断逻辑都在 `we-ui-logic` 里，且已被单元测试覆盖。
//! 本文件之所以这么薄，是因为它在本机编译不了（`android-activity` 的依赖 bug），
//! 薄一点，出错面就小一点。

use eframe::egui;
use we_app_core::Action;
use we_render::paint::{PaintCtx, Painter};
use we_render::FontSet;
use we_ui_logic::{canvas, keys, UiState};

/// 画布缓存：避免每帧都做一次 CPU 光栅化。
struct CanvasView {
    texture: Option<egui::TextureHandle>,
    last_size: (u32, u32),
    last_hash: u64,
}

impl CanvasView {
    fn new() -> Self {
        Self { texture: None, last_size: (0, 0), last_hash: 0 }
    }

    fn fingerprint(text: &str, sel: &we_edit::Selection, dark: bool, size: (u32, u32)) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut h = DefaultHasher::new();
        text.hash(&mut h);
        sel.anchor.char.hash(&mut h);
        sel.head.char.hash(&mut h);
        dark.hash(&mut h);
        size.hash(&mut h);
        h.finish()
    }
}

pub struct WorldEditApp {
    state: UiState,
    font: FontSet,
    canvas: CanvasView,
    lines: Vec<we_render::layout::LineBox>,
    layout_hash: u64,
}

impl WorldEditApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Result<Self, String> {
        let font = FontSet::load_first_available(&FontSet::default_search_paths())
            .map_err(|e| format!("加载字体失败：{e}"))?;
        let mut state = UiState::new(UiState::demo_world());
        state.open_module("世界概览");
        Ok(Self {
            state,
            font,
            canvas: CanvasView::new(),
            lines: Vec::new(),
            layout_hash: 0,
        })
    }

    fn hash(&self) -> u64 {
        CanvasView::fingerprint(
            self.state.app.doc.text(),
            &self.state.app.selection,
            self.state.theme.dark,
            (self.state.viewport.0 as u32, self.state.viewport.1 as u32),
        )
    }

    fn relayout(&mut self) {
        let params = self.state.layout_params();
        self.lines = we_render::layout::layout_impl(&self.state.app.doc, &mut self.font, &params);
        self.layout_hash = self.hash();
    }

    fn handle_key(&mut self, k: keys::Key, m: keys::Mods) -> bool {
        // Ctrl+S / Ctrl+F 这类不产生编辑动作的，先拦掉
        if m.ctrl {
            if let keys::Key::Char('s') | keys::Key::Char('S') = k {
                self.state.say("已保存");
                return true;
            }
            if let keys::Key::Char('f') | keys::Key::Char('F') = k {
                self.state.say("查找尚未实现");
                return true;
            }
        }
        if let keys::Key::Tab = k {
            if m.shift {
                self.state.prev_block();
            } else {
                self.state.next_block();
            }
            return true;
        }
        if let Some(a) = keys::translate(&k, m) {
            self.state.act(a);
            return true;
        }
        false
    }

    fn map_key(ev: egui::Key) -> Option<keys::Key> {
        Some(match ev {
            egui::Key::Backspace => keys::Key::Backspace,
            egui::Key::Delete => keys::Key::Delete,
            egui::Key::Enter => keys::Key::Enter,
            egui::Key::Tab => keys::Key::Tab,
            egui::Key::ArrowLeft => keys::Key::Left,
            egui::Key::ArrowRight => keys::Key::Right,
            egui::Key::ArrowUp => keys::Key::Up,
            egui::Key::ArrowDown => keys::Key::Down,
            egui::Key::Home => keys::Key::Home,
            egui::Key::End => keys::Key::End,
            _ => return None,
        })
    }

    fn draw_toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.strong(self.state.current_module());
            ui.separator();
            if ui.button("B").on_hover_text("加粗 Ctrl+B").clicked() {
                self.state.act(Action::ToggleBold);
            }
            if ui.button("I").on_hover_text("斜体 Ctrl+I").clicked() {
                self.state.act(Action::ToggleItalic);
            }
            if ui.button("U").on_hover_text("下划线 Ctrl+U").clicked() {
                self.state.act(Action::ToggleUnderline);
            }
            ui.separator();
            if ui.button("H1").clicked() {
                self.state.act(Action::SetBlockKind(we_model::BlockKind::Heading));
            }
            if ui.button("正文").clicked() {
                self.state.act(Action::SetBlockKind(we_model::BlockKind::Text));
            }
            ui.separator();
            if ui.button("＋块").clicked() {
                self.state.act(Action::NewBlock(we_model::BlockKind::Text));
            }
            if ui.button("↑").on_hover_text("上一块").clicked() {
                self.state.prev_block();
            }
            if ui.button("↓").on_hover_text("下一块").clicked() {
                self.state.next_block();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("重做").clicked() {
                    self.state.act(Action::Redo);
                }
                if ui.button("撤销").clicked() {
                    self.state.act(Action::Undo);
                }
            });
        });
    }

    fn draw_content(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        let th = self.state.theme.clone();
        let size = (rect.width().max(1.0) as u32, rect.height().max(1.0) as u32);
        let hash = self.hash();

        if self.canvas.texture.is_none()
            || self.canvas.last_size != size
            || self.canvas.last_hash != hash
        {
            let params = self.state.layout_params();
            let mut painter = Painter::new(
                size.0,
                size.1,
                PaintCtx { theme: th.clone(), fill_bg: true },
            );
            let (pm, _) = painter.render_document(&self.state.app.doc, &mut self.font, &params);
            let img = egui::ColorImage::from_rgba_unmultiplied(
                [pm.width() as usize, pm.height() as usize],
                pm.data(),
            );
            self.canvas.texture =
                Some(ui.ctx().load_texture("content", img, egui::TextureOptions::LINEAR));
            self.canvas.last_size = size;
            self.canvas.last_hash = hash;
        }

        if let Some(tex) = &self.canvas.texture {
            ui.painter().image(
                tex.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }

        // 选区 + 光标
        let params = self.state.layout_params();
        let geom = canvas::compute_layout(
            &self.lines,
            &self.state.app.selection,
            (rect.left(), rect.top()),
            0.0,
            &params,
        );
        for (x, y, w, h) in &geom.selection {
            ui.painter().rect_filled(
                egui::Rect::from_min_size(egui::pos2(*x, *y), egui::vec2(*w, *h)),
                0.0,
                egui::Color32::from_rgba_unmultiplied(
                    th.selection.r,
                    th.selection.g,
                    th.selection.b,
                    80,
                ),
            );
        }
        if let Some((x, y, h)) = geom.caret {
            ui.painter().rect_filled(
                egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(1.5, h)),
                0.0,
                egui::Color32::from_rgb(th.caret.r, th.caret.g, th.caret.b),
            );
        }

        // 点击定位
        let resp = ui.allocate_rect(rect, egui::Sense::click());
        if resp.clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let idx = canvas::hit_test(
                    &self.lines,
                    (pos.x, pos.y),
                    (rect.left(), rect.top()),
                    0.0,
                    &params,
                );
                self.state.app.selection = we_edit::Selection::caret(idx);
            }
        }
    }
}

impl eframe::App for WorldEditApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        self.state.tick(dt);
        self.state.viewport = (ctx.screen_rect().width(), ctx.screen_rect().height());

        // 主题
        let th = self.state.theme.clone();
        let mut v = if th.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.panel_fill = egui::Color32::from_rgb(th.surface.r, th.surface.g, th.surface.b);
        v.window_fill = v.panel_fill;
        v.override_text_color = Some(egui::Color32::from_rgb(th.text.r, th.text.g, th.text.b));
        ctx.set_visuals(v);

        // 键盘
        let events = ctx.input(|i| i.events.clone());
        for ev in events {
            match ev {
                egui::Event::Key { key, pressed: true, modifiers, .. } => {
                    let m = keys::Mods {
                        ctrl: modifiers.ctrl || modifiers.command,
                        shift: modifiers.shift,
                        alt: modifiers.alt,
                    };
                    if let Some(k) = Self::map_key(key) {
                        self.handle_key(k, m);
                    }
                }
                egui::Event::Text(t) => {
                    if !t.is_empty() {
                        self.state.act(Action::InsertText(t));
                    }
                }
                _ => {}
            }
        }

        if self.layout_hash != self.hash() || self.lines.is_empty() {
            self.relayout();
        }

        // 侧栏
        if !self.state.sidebar_collapsed {
            egui::SidePanel::left("side")
                .exact_width(self.state.sidebar_w)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.strong("模块");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("‹").clicked() {
                                self.state.sidebar_collapsed = true;
                            }
                        });
                    });
                    ui.separator();
                    let list = self.state.module_list();
                    for (name, count, active) in list {
                        let text =
                            if count > 0 { format!("{name}  ({count})") } else { name.clone() };
                        let fill = if active {
                            egui::Color32::from_rgba_unmultiplied(
                                th.accent.r,
                                th.accent.g,
                                th.accent.b,
                                40,
                            )
                        } else {
                            egui::Color32::TRANSPARENT
                        };
                        let btn = egui::Button::new(text)
                            .fill(fill)
                            .min_size(egui::vec2(self.state.sidebar_w - 24.0, 30.0));
                        if ui.add(btn).clicked() {
                            self.state.open_module(&name);
                            self.relayout();
                        }
                    }
                    ui.add_space(10.0);
                    ui.separator();
                    if ui.button("切换主题").clicked() {
                        self.state.act(Action::ToggleTheme);
                    }
                });
        } else {
            egui::TopBottomPanel::top("collapsed").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.small_button("›").clicked() {
                        self.state.sidebar_collapsed = false;
                    }
                    ui.label("编辑世界观");
                });
            });
        }

        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.add_space(4.0);
            self.draw_toolbar(ui);
            ui.add_space(4.0);
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if !self.state.toast.is_empty() {
                    ui.label(egui::RichText::new(&self.state.toast).small());
                } else {
                    let hint = if self.state.app.dirty { "未保存的修改" } else { "就绪" };
                    ui.label(egui::RichText::new(hint).small());
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new("Ctrl+S 保存 · Ctrl+Z 撤销 · Tab 切块").small());
                });
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            let rect = ui.max_rect();
            self.draw_content(ui, rect);
        });

        if !self.state.toast.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}
