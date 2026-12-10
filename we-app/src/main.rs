//! WorldEdit 原生版入口。
//!
//! 两种模式：
//! - 默认：开窗口
//! - `--selftest`：**无窗口自检**。跑一遍核心链路并打印结果，成功返回 0。
//!   用途是 CI 里验证「编译出来的程序真的能跑」——CI 没有显示器，
//!   直接开窗口会挂死或崩溃，那样就测不出真正的问题。

// 注意：只有正常启动（开窗口）才用 GUI 子系统。
// 若全局设成 windows，`--selftest` 时控制台输出会消失，CI 就看不到结果了。
// 这里用一个编译期开关：selftest 版本由 CI 用 debug 构建（默认带控制台）。
#![cfg_attr(
    all(not(debug_assertions), not(feature = "console")),
    windows_subsystem = "windows"
)]

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--selftest") {
        return selftest();
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 860.0])
            .with_min_inner_size([900.0, 600.0])
            .with_title("编辑世界观 · 桌面版"),
        ..Default::default()
    };
    eframe::run_native(
        "WorldEdit",
        options,
        Box::new(|cc| Ok(Box::new(we_app::WorldEditApp::new(cc)?))),
    )
    .map_err(|e| format!("窗口启动失败：{e}").into())
}

/// 无窗口自检。
///
/// 核心检查逻辑在 `we_app_core::selftest`（那部分在本机就能测，
/// 不会出现「CI 里因自检自身 bug 而失败」的情况）。
/// 这里只补窗口层独有的检查：字体加载与渲染出图。
fn selftest() -> Result<(), Box<dyn std::error::Error>> {
    use we_render::paint::{save_png, PaintCtx, Painter};
    use we_render::theme::Theme;
    use we_render::FontSet;

    println!("=== WorldEdit 自检 ===");

    // 核心逻辑检查（模型 / 富文本 / 编辑 / 撤销）
    let mut report = we_app_core::selftest::run_core_checks();
    for c in &report.checks {
        let mark = if c.ok { "✓" } else { "✗" };
        println!("  {mark} {}  {}", c.name, c.detail);
    }

    // 窗口层独有的：字体 + 渲染
    let font = FontSet::load_first_available(&FontSet::default_search_paths());
    let (font_ok, font_detail) = match &font {
        Ok(f) => (true, f.family.clone()),
        Err(e) => (false, e.clone()),
    };
    println!("  {} 加载字体  {}", if font_ok { "✓" } else { "✗" }, font_detail);

    let mut render_ok = false;
    let mut render_detail = String::from("字体不可用，跳过");
    if let Ok(mut f) = font {
        let mut app = we_app_core::App::new(we_model::WorldState::fresh("渲染"));
        let mut w = we_model::WorldState::fresh("渲染");
        w.blocks_of_mut("世界概览").push(we_model::Block::text("<p>渲染测试</p>"));
        app = we_app_core::App::new(w);
        app.open_block(0);

        let params = we_render::layout::LayoutParams {
            width: 600.0,
            font_size: 18.0,
            padding_left: 16.0,
            ..Default::default()
        };
        let mut painter =
            Painter::new(640, 240, PaintCtx { theme: Theme::light(), fill_bg: true });
        let (pm, stats) = painter.render_document(&app.doc, &mut f, &params);

        let out = std::env::temp_dir().join("worldedit-selftest.png");
        let saved = save_png(&pm, &out).is_ok();
        let size = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
        render_ok = stats.glyphs_drawn > 0 && saved && size > 500;
        render_detail =
            format!("{} 字形 / {} 行 / {} 字节", stats.glyphs_drawn, stats.lines, size);
    }
    println!(
        "  {} 渲染出图  {}",
        if render_ok { "✓" } else { "✗" },
        render_detail
    );

    let extra_ok = font_ok && render_ok;
    let total_fail = report.failures() + if extra_ok { 0 } else { 1 };

    println!();
    let summary = if total_fail == 0 {
        format!("自检通过（{} 项 + 字体/渲染）", report.checks.len())
    } else {
        format!("自检失败：{total_fail} 项")
    };
    println!("{summary}");

    // 结果写文件：GUI 子系统下 stdout 可能不可见，CI 读文件也能判断
    let report_path = std::env::temp_dir().join("worldedit-selftest.txt");
    let _ = std::fs::write(&report_path, &summary);

    if total_fail == 0 {
        Ok(())
    } else {
        Err(summary.into())
    }
}
