//! 端到端演示：模型 → 编辑操作 → 渲染出图。
use we_app_core::{Action, App};
use we_edit::Selection;
use we_model::{Block, WorldState};
use we_render::{layout::LayoutParams, paint::{save_png, PaintCtx, Painter}, theme::Theme, FontSet};

fn main() {
    let mut font = FontSet::load_first_available(&FontSet::default_search_paths()).unwrap();

    // 建世界 + 造内容
    let mut w = WorldState::fresh("星海纪元");
    w.mapname = "北境大陆".into();
    w.blocks_of_mut("世界概览").push(Block::text(
        "<p>这是一个被数据流包裹的世界，城市悬浮于云层之上，地表只剩遗迹。</p>"
    ));

    let mut app = App::new(w);
    app.world.current_module = "世界概览".into();
    app.open_block(0);
    // 把光标放到开头，用真实的编辑操作插入标题
    app.selection = Selection::caret(0);
    app.apply(Action::InsertText("星海纪元 · 世界概览\n".into()));
    // 给「星海纪元」加粗并放大
    app.selection = Selection::new(we_edit::Cursor::new(0), we_edit::Cursor::new(4));
    app.apply(Action::ToggleBold);
    app.apply(Action::SetSize(30.0));
    // 给「数据流」加颜色
    let text = app.doc.text().to_string();
    if let Some(p) = text.find("数据流") {
        let s = text[..p].chars().count();
        app.selection = Selection::new(we_edit::Cursor::new(s), we_edit::Cursor::new(s + 3));
        app.apply(Action::SetColor("#e0352b".into()));
    }
    app.commit();
    println!("状态: {}", app.status);
    println!("最终 HTML: {}", app.blocks()[0].html);

    let prm = LayoutParams { width: 820.0, font_size: 17.0, line_height: 1.75, padding_left: 32.0, padding_right: 32.0, ..Default::default() };
    for (tag, theme) in [("light", Theme::light()), ("dark", Theme::dark())] {
        let mut p = Painter::new(880, 300, PaintCtx { theme, fill_bg: true });
        let (pm, st) = p.render_document(&app.doc, &mut font, &prm);
        // 写到当前工作目录，不写死路径（CI 里不存在 Android 的 /storage 路径）
        let out = std::env::current_dir()
            .unwrap_or_else(|_| std::path::PathBuf::from("."))
            .join(format!("demo-{tag}.png"));
        let out = out.display().to_string();
        save_png(&pm, std::path::Path::new(&out)).unwrap();
        println!("{tag}: {} 行 / {} 字形 -> {}", st.lines, st.glyphs_drawn, out);
    }
}
