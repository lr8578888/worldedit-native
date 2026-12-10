# WorldEdit 原生版（纯 Rust 重写）

**不用 HTML 前端，全部 Rust 实现。**

原版是 22864 行单文件 HTML（926 个函数，靠浏览器 `contenteditable` 做编辑）。
这个项目把它重做成原生应用：数据模型、富文本引擎、排版渲染、交互逻辑全部 Rust，
不依赖 WebView，不依赖 GPU。

## 架构

```
we-model      数据模型：世界观 / 模块 / 9 种块 / 表格 / 思维导图
we-edit       区间式富文本引擎：样式区间、插入删除、HTML 双向
we-render     排版（CJK 逐字断行）+ 纯 CPU 光栅化出图
we-app-core   交互逻辑：编辑操作、撤销重做、模块切换、自检
we-ui-logic   界面状态机、按键映射、几何计算
we-app        窗口层（eframe）：只做事件翻译与贴图
```

前 5 层**不依赖任何窗口系统**，所以能在没有图形界面的环境完整测试，
也能逐帧导出 PNG 核对外观。窗口层刻意做得很薄，因为它是唯一无法在无图形环境验证的部分。

## 为什么自研富文本

浏览器提供 `contenteditable`，原生没有。这里用**区间式表示**：

```text
文本:  "粗体斜体红色"
区间:  [ (0..2, {bold}), (2..4, {italic}), (4..6, {color:#e33}) ]
```

这是 VS Code / ProseMirror / Google Docs 的共同底层思路：
插入删除只是文本操作 + 区间平移，没有 DOM 嵌套带来的结构问题。

样式仍存 HTML（`<b>` / `<span style>`），所以**导入原版数据无损**，
导出回去网页版也认。

## 为什么渲染不依赖 GPU

用 `tiny-skia` 纯 CPU 光栅化：
- 任何环境都能出图验证（CI、无显卡服务器、手机上）
- 不受显卡驱动兼容性影响
- 与窗口层解耦，界面外观可以先离线确认再上屏

字体随程序打包（`assets/fonts/NotoSansCJK-Regular.ttc`），
三个平台字形一致，不依赖系统装了什么字体。

## 本地运行

```bash
cargo test --workspace                       # 除窗口层的全部测试
cargo run -p we-render --example demo        # 出明暗两张 PNG
cargo run -p we-app --release                # 开窗口（需图形环境）
cargo run -p we-app --release --features console -- --selftest   # 无窗口自检
```

## 状态

已完成并验证：

| 项 | 测试数 |
|---|---|
| 数据模型（含表格拖拽方向、附件分组断点） | 28 |
| 富文本引擎（含中文、样式往返、区间平移） | 40 |
| 排版与渲染（含 CJK 断行、明暗主题） | 32 |
| 交互逻辑（含撤销重做、中文完整性） | 23 |
| 界面逻辑（含按键映射、命中测试） | 25 |

**148 项测试**，全部通过。

尚未实现：表格全屏编辑、思维导图交互、导入导出界面、图片水印、社区功能。
