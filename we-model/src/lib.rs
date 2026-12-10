//! # 数据模型
//!
//! 原版 `edit-world.html` 的状态结构，逐字段移植。
//!
//! 设计原则：**字段名保持与 JS 一致**（`snake_case` 化），
//! 这样导入原版数据时不需要任何映射层，导出回去也一样。
//!
//! 原版结构（edit-world.html:2712）：
//! ```js
//! state = {
//!   name, mapname, intro, tags[], group, visibility, cover,
//!   modules[], sidebarCollapsed, currentModule, blocks{}, dark
//! }
//! ```
//! 注意 `blocks` 是 `{ 模块名: 块数组 }`，模块名是**中文键**。

pub mod block;
pub mod ids;

pub use block::*;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 默认模块列表（原版 `DEF_MODULES`，edit-world.html:2566）。
pub const DEF_MODULES: &[&str] = &[
    "世界概览",
    "地点总览",
    "编年纪事",
    "种族",
    "势力",
    "文化",
    "概念",
];

/// 固定模块：不可删除，内容形态特殊。
pub const MOD_OVERVIEW: &str = "世界概览";
pub const MOD_STORY_INTRO: &str = "故事简介";

/// 可见模式（原版 `visibility`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Visibility {
    #[default]
    Public,
    Author,
    Friends,
    Guests,
}

impl Visibility {
    pub fn label(self) -> &'static str {
        match self {
            Visibility::Public => "所有人可见",
            Visibility::Author => "仅作者可见",
            Visibility::Friends => "仅好友可见",
            Visibility::Guests => "仅访客可见",
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Visibility::Public => "public",
            Visibility::Author => "author",
            Visibility::Friends => "friends",
            Visibility::Guests => "guests",
        }
    }
}

/// 一个世界观的完整状态。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldState {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub mapname: String,
    #[serde(default)]
    pub intro: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub visibility: Visibility,
    /// 封面资产 id（原版 `coverAsset`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_asset: Option<String>,
    /// 模块列表，顺序即侧栏顺序
    #[serde(default = "default_modules")]
    pub modules: Vec<String>,
    #[serde(default)]
    pub sidebar_collapsed: bool,
    #[serde(default)]
    pub current_module: String,
    /// 模块名 → 块列表
    #[serde(default)]
    pub blocks: BTreeMap<String, Vec<Block>>,
    #[serde(default)]
    pub dark: bool,
    /// 内容保护开关（原版 `protect`）
    #[serde(default)]
    pub protect: Protect,
}

fn default_modules() -> Vec<String> {
    DEF_MODULES.iter().map(|s| s.to_string()).collect()
}

impl Default for WorldState {
    fn default() -> Self {
        Self {
            name: String::new(),
            mapname: String::new(),
            intro: String::new(),
            tags: Vec::new(),
            group: String::new(),
            visibility: Visibility::Public,
            cover_asset: None,
            modules: default_modules(),
            sidebar_collapsed: false,
            current_module: MOD_OVERVIEW.to_string(),
            blocks: BTreeMap::new(),
            dark: false,
            protect: Protect::default(),
        }
    }
}

impl WorldState {
    /// 新建一个空世界观（原版 `createWorldview` 的 fresh 结构）。
    pub fn fresh(name: impl Into<String>) -> Self {
        let name = name.into();
        let mut s = Self {
            name: name.clone(),
            ..Default::default()
        };
        for m in &s.modules {
            s.blocks.insert(m.clone(), Vec::new());
        }
        s
    }

    /// 取某模块的块列表（不存在则空）。
    pub fn blocks_of(&self, module: &str) -> &[Block] {
        self.blocks.get(module).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// 取某模块的块列表（可变，不存在则创建）。
    pub fn blocks_of_mut(&mut self, module: &str) -> &mut Vec<Block> {
        self.blocks
            .entry(module.to_string())
            .or_insert_with(Vec::new)
    }

    /// 加一个模块（原版 `addModule`）。重名返回 false。
    pub fn add_module(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || self.modules.iter().any(|m| m == name) {
            return false;
        }
        // 「故事简介」只能由故事增删自动维护，不允许手动加
        if name == MOD_STORY_INTRO {
            return false;
        }
        self.modules.push(name.to_string());
        self.blocks.insert(name.to_string(), Vec::new());
        true
    }

    /// 删一个模块。固定模块拒删。
    pub fn remove_module(&mut self, name: &str) -> bool {
        if name == MOD_OVERVIEW || name == MOD_STORY_INTRO {
            return false;
        }
        let before = self.modules.len();
        self.modules.retain(|m| m != name);
        if self.modules.len() == before {
            return false;
        }
        self.blocks.remove(name);
        if self.current_module == name {
            self.current_module = self
                .modules
                .first()
                .cloned()
                .unwrap_or_else(|| MOD_OVERVIEW.to_string());
        }
        true
    }

    /// 重命名模块（保持位置与内容）。
    pub fn rename_module(&mut self, old: &str, new: &str) -> bool {
        let new = new.trim();
        if new.is_empty() || old == new || self.modules.iter().any(|m| m == new) {
            return false;
        }
        if old == MOD_OVERVIEW || old == MOD_STORY_INTRO {
            return false;
        }
        let Some(pos) = self.modules.iter().position(|m| m == old) else {
            return false;
        };
        self.modules[pos] = new.to_string();
        if let Some(blocks) = self.blocks.remove(old) {
            self.blocks.insert(new.to_string(), blocks);
        }
        if self.current_module == old {
            self.current_module = new.to_string();
        }
        true
    }

    /// 全文检索：返回所有命中 `needle` 的 (模块, 块索引) 列表。
    ///
    /// 这是原版 `runSearch` 的世界观内部搜索部分的最小实现；
    /// 跨实体（人物/故事）的搜索在 `SearchIndex` 里。
    pub fn find_text(&self, needle: &str) -> Vec<(String, usize)> {
        let needle = needle.to_lowercase();
        if needle.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (module, blocks) in &self.blocks {
            for (i, b) in blocks.iter().enumerate() {
                if b.plain_text().to_lowercase().contains(&needle) {
                    out.push((module.clone(), i));
                }
            }
        }
        out
    }

    /// 统计字数（中英混排：CJK 按字计，英文按词计）。
    pub fn word_count(&self) -> usize {
        self.blocks
            .values()
            .flat_map(|v| v.iter())
            .map(|b| count_words(&b.plain_text()))
            .sum()
    }
}

/// 内容保护（原版 `protect` 三开关）。
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Protect {
    #[serde(default)]
    pub no_copy: bool,
    #[serde(default)]
    pub no_download: bool,
    #[serde(default)]
    pub no_screenshot: bool,
    /// 细项按需选择关闭（原版「开启后禁止细项按需选择」）
    #[serde(default)]
    pub locked: bool,
}

/// 字数统计：CJK 每字 1，连续拉丁字母算 1 个词。
pub fn count_words(text: &str) -> usize {
    let mut n = 0;
    let mut in_word = false;
    for c in text.chars() {
        if is_cjk(c) {
            n += 1;
            in_word = false;
        } else if c.is_alphanumeric() {
            if !in_word {
                n += 1;
                in_word = true;
            }
        } else {
            in_word = false;
        }
    }
    n
}

/// 判断是否 CJK 字符（含扩展区与全角标点）。
pub fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x4E00..=0x9FFF     // 基本汉字
        | 0x3400..=0x4DBF   // 扩展 A
        | 0x20000..=0x2A6DF // 扩展 B
        | 0xF900..=0xFAFF   // 兼容汉字
        | 0x3000..=0x303F   // CJK 标点
        | 0xFF00..=0xFFEF   // 全角
        | 0x3040..=0x30FF   // 日文假名
    )
}

/// 一个完整的作品（世界观 + 元信息），对应原版 `dsh.worlds` 数组元素。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct World {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub t: i64,
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub owner_name: String,
    pub state: WorldState,
}

impl World {
    pub fn new(name: impl Into<String>, owner: impl Into<String>) -> Self {
        let name = name.into();
        Self {
            id: ids::new_id("w"),
            name: name.clone(),
            t: ids::now_ms(),
            owner: owner.into(),
            owner_name: String::new(),
            state: WorldState::fresh(name),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_world_has_all_default_modules() {
        let s = WorldState::fresh("测试世界");
        assert_eq!(s.modules.len(), DEF_MODULES.len());
        for m in DEF_MODULES {
            assert!(s.blocks.contains_key(*m), "缺少模块 {m}");
            assert!(s.blocks_of(m).is_empty());
        }
        assert_eq!(s.current_module, MOD_OVERVIEW);
    }

    #[test]
    fn add_module_rejects_duplicate_and_special() {
        let mut s = WorldState::fresh("x");
        assert!(s.add_module("新模块"));
        assert!(!s.add_module("新模块"), "重名必须拒绝");
        assert!(!s.add_module("  "), "空名必须拒绝");
        assert!(!s.add_module(MOD_STORY_INTRO), "故事简介不可手动加");
    }

    #[test]
    fn cannot_remove_fixed_modules() {
        let mut s = WorldState::fresh("x");
        assert!(!s.remove_module(MOD_OVERVIEW), "世界概览不可删");
        assert!(!s.remove_module(MOD_STORY_INTRO), "故事简介不可删");
        assert!(s.remove_module("种族"));
        assert!(!s.modules.iter().any(|m| m == "种族"));
        assert!(!s.blocks.contains_key("种族"));
    }

    #[test]
    fn rename_module_keeps_blocks() {
        let mut s = WorldState::fresh("x");
        s.blocks_of_mut("种族").push(Block::text("<p>精灵</p>"));
        assert!(s.rename_module("种族", "种族志"));
        assert!(s.modules.iter().any(|m| m == "种族志"));
        assert_eq!(s.blocks_of("种族志").len(), 1, "内容必须跟着走");
        assert!(!s.blocks.contains_key("种族"));
    }

    #[test]
    fn removing_current_module_moves_cursor() {
        let mut s = WorldState::fresh("x");
        s.current_module = "种族".into();
        s.remove_module("种族");
        assert_ne!(s.current_module, "种族");
        assert!(s.modules.contains(&s.current_module));
    }

    #[test]
    fn word_count_mixes_cjk_and_latin() {
        assert_eq!(count_words("你好世界"), 4);
        assert_eq!(count_words("hello world"), 2);
        assert_eq!(count_words("你好 hello 世界"), 5, "2 汉字 + 1 英文词 + 2 汉字");
        assert_eq!(count_words(""), 0);
        assert_eq!(count_words("   "), 0);
    }

    #[test]
    fn find_text_locates_blocks() {
        let mut s = WorldState::fresh("x");
        s.blocks_of_mut("地点总览")
            .push(Block::text("<p>北方的灯塔</p>"));
        s.blocks_of_mut("种族").push(Block::text("<p>精灵族</p>"));
        let hits = s.find_text("灯塔");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0, "地点总览");
        assert!(s.find_text("").is_empty());
        assert!(s.find_text("不存在").is_empty());
    }

    #[test]
    fn serde_roundtrip_preserves_everything() {
        let mut s = WorldState::fresh("序列化测试");
        s.intro = "简介".into();
        s.tags = vec!["奇幻".into()];
        s.visibility = Visibility::Friends;
        s.blocks_of_mut(MOD_OVERVIEW).push(Block::text("<p>体</p>"));
        let j = serde_json::to_string(&s).unwrap();
        let back: WorldState = serde_json::from_str(&j).unwrap();
        assert_eq!(back.name, "序列化测试");
        assert_eq!(back.visibility, Visibility::Friends);
        assert_eq!(back.blocks_of(MOD_OVERVIEW).len(), 1);
        assert_eq!(back.tags, vec!["奇幻".to_string()]);
    }

    #[test]
    fn deserialize_legacy_minimal_json() {
        // 只给最少字段，其余必须走默认值（兼容原版早期数据）
        let back: WorldState = serde_json::from_str(r#"{"name":"老数据"}"#).unwrap();
        assert_eq!(back.name, "老数据");
        assert_eq!(back.modules.len(), DEF_MODULES.len());
        assert_eq!(back.visibility, Visibility::Public);
    }
}
