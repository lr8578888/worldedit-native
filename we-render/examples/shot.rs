use we_edit::{Document, Style};
use we_render::{paint::{save_png, PaintCtx, Painter}, layout::LayoutParams, theme::Theme, FontSet};

fn main() {
    let mut font = FontSet::load_first_available(&FontSet::default_search_paths())
        .expect("需要字体");
    let p = LayoutParams {
        width: 760.0, font_size: 17.0, line_height: 1.7,
        padding_left: 24.0, padding_right: 24.0, ..Default::default()
    };

    // 造一份带样式的文档
    let mut d = Document::from_plain(
        "世界观设定\n这是一段普通正文，用来检查中文排版是否正确换行。如果这一行很长，应该在容器宽度处自动折到下一行，而且不能丢字。\n粗体与斜体：这是加粗的文字，这是斜体的文字。\n颜色测试：红色文字、蓝色文字。\nEnglish text also needs to wrap correctly when it exceeds the container width limit."
    );
    // 定位并加样式
    let t = d.text().to_string();
    if let Some(pos) = t.find("这是加粗的文字") {
        let s = t[..pos].chars().count();
        d.apply_style(s, s + 7, &Style::bold());
    }
    if let Some(pos) = t.find("这是斜体的文字") {
        let s = t[..pos].chars().count();
        d.apply_style(s, s + 7, &Style::italic());
    }
    if let Some(pos) = t.find("红色文字") {
        let s = t[..pos].chars().count();
        d.apply_style(s, s + 4, &Style::color("#e0352b"));
    }
    if let Some(pos) = t.find("蓝色文字") {
        let s = t[..pos].chars().count();
        d.apply_style(s, s + 4, &Style::color("#2b6fe0"));
    }
    // 标题放大
    if let Some(pos) = t.find("世界观设定") {
        let s = t[..pos].chars().count();
        d.apply_style(s, s + 5, &Style::size(26.0));
    }

    for (tag, theme) in [("light", Theme::light()), ("dark", Theme::dark())] {
        let mut painter = Painter::new(800, 420, PaintCtx { theme, fill_bg: true });
        let (pm, stats) = painter.render_document(&d, &mut font, &p);
        let out = std::env::current_dir()
            .unwrap_or_else(|_| std::path::PathBuf::from("."))
            .join(format!("shot-{tag}.png"));
        save_png(&pm, &out).unwrap();
        println!("{tag}: 行数={} 字形={} 跳过={} -> {}", stats.lines, stats.glyphs_drawn, stats.glyphs_skipped, out.display());
    }
}
