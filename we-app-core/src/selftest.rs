//! 无窗口自检的核心逻辑。
//!
//! 放在这里（而不是窗口层）是因为：窗口层在本机编译不了，
//! 而自检逻辑本身不该依赖窗口。这样「自检会不会误报」也能被测试覆盖。

use crate::{Action, App};
use we_edit::Selection;
use we_model::WorldState;

/// 一项检查结果。
#[derive(Debug, Clone)]
pub struct Check {
    pub name: &'static str,
    pub ok: bool,
    pub detail: String,
}

/// 自检报告。
#[derive(Debug, Clone, Default)]
pub struct Report {
    pub checks: Vec<Check>,
}

impl Report {
    pub fn failures(&self) -> usize {
        self.checks.iter().filter(|c| !c.ok).count()
    }
    pub fn passed(&self) -> bool {
        self.failures() == 0 && !self.checks.is_empty()
    }
    pub fn summary(&self) -> String {
        if self.checks.is_empty() {
            return "自检没有执行任何检查".to_string();
        }
        if self.passed() {
            format!("自检通过（{} 项）", self.checks.len())
        } else {
            format!("自检失败 {} 项 / 共 {} 项", self.failures(), self.checks.len())
        }
    }
    fn push(&mut self, name: &'static str, ok: bool, detail: impl Into<String>) {
        self.checks.push(Check { name, ok, detail: detail.into() });
    }
}

/// 跑一遍不依赖渲染的检查（模型 + 富文本 + 编辑操作）。
///
/// 渲染相关检查由窗口层补上（它才有字体），这里保证核心逻辑是自己验过的。
pub fn run_core_checks() -> Report {
    let mut r = Report::default();

    // 1. 模型
    let w = WorldState::fresh("自检世界");
    r.push(
        "建立世界观",
        w.modules.len() == we_model::DEF_MODULES.len(),
        format!("{} 个默认模块", w.modules.len()),
    );

    // 2. 富文本解析
    let d = we_edit::from_html("<p>测试<b>粗体</b>结束</p>");
    r.push(
        "解析富文本",
        d.text() == "测试粗体结束" && d.style_at_char(2).bold == Some(true),
        format!("文本={:?}", d.text()),
    );

    // 3. 导出 HTML
    let back = we_edit::to_html(&d);
    r.push("导出 HTML", back.contains("<b>"), back);

    // 4. 编辑输入
    // 注意：fresh 世界的模块是空的，必须先建一个块才能 open_block，
    // 否则 editing 一直是 None（自检第一次跑就踩到这个坑）。
    let mut w2 = WorldState::fresh("编辑");
    w2.blocks_of_mut("世界概览").push(we_model::Block::text(""));
    let mut app = App::new(w2);
    app.open_block(0);
    let opened = app.editing.is_some();
    app.apply(Action::InsertText("你好".into()));
    r.push(
        "编辑输入",
        opened && app.doc.text() == "你好",
        format!("文本={:?}", app.doc.text()),
    );

    // 5. 撤销
    app.apply(Action::Undo);
    r.push("撤销", app.doc.text().is_empty(), format!("文本={:?}", app.doc.text()));

    // 6. 重做
    app.apply(Action::Redo);
    r.push("重做", app.doc.text() == "你好", format!("文本={:?}", app.doc.text()));

    // 7. 加粗
    app.selection = Selection::new(we_edit::Cursor::new(0), we_edit::Cursor::new(2));
    app.apply(Action::ToggleBold);
    r.push(
        "加粗",
        app.doc.style_at_char(0).bold == Some(true),
        format!("{:?}", app.doc.style_at_char(0).bold),
    );

    // 8. 中文不损坏（回归：早期按字节处理会出乱码）
    let mut w3 = WorldState::fresh("中文");
    w3.blocks_of_mut("世界概览").push(we_model::Block::text(""));
    let mut a2 = App::new(w3);
    a2.open_block(0);
    a2.apply(Action::InsertText("世界观设定".into()));
    r.push(
        "中文完整",
        a2.doc.text() == "世界观设定" && a2.doc.char_len() == 5,
        format!("{:?} / {} 字", a2.doc.text(), a2.doc.char_len()),
    );

    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_checks_all_pass() {
        let r = run_core_checks();
        assert!(!r.checks.is_empty(), "必须真的执行了检查");
        for c in &r.checks {
            assert!(c.ok, "检查「{}」失败：{}", c.name, c.detail);
        }
        assert!(r.passed());
        assert_eq!(r.failures(), 0);
    }

    #[test]
    fn summary_reports_count() {
        let r = run_core_checks();
        let s = r.summary();
        assert!(s.contains("通过"), "实际 {s}");
        assert!(s.contains(&r.checks.len().to_string()));
    }

    #[test]
    fn empty_report_is_not_passed() {
        let r = Report::default();
        assert!(!r.passed(), "空报告不能算通过");
        assert!(r.summary().contains("没有执行"));
    }

    #[test]
    fn failure_is_counted() {
        let mut r = Report::default();
        r.push("好", true, "ok");
        r.push("坏", false, "boom");
        assert_eq!(r.failures(), 1);
        assert!(!r.passed());
        assert!(r.summary().contains("失败 1 项"));
    }
}
