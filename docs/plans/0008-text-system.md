---
title: "0008 · 文本系统"
status: planned
depends_on: ["0003", "0005"]
unlocks: ["0010", "0011", "0012"]
updated: "2026-12-18"
---

# 0008 · 文本系统

## 目标

把 v0 的 8×8 ASCII bitmap 升级为可支撑常规 GUI 的文本系统：字体资产、Unicode 覆盖、测量、
整形、换行、字形缓存与显式预算。它是 TextInput、列表、表格、i18n、主题排版的前置。对标
mirui 的 TextFlow/字体栈能力，但不照搬它的实现；不使用 `bevy_text` 作为跨端核心。

## 依赖与解锁

- 依赖：0003（damage/测量失效规则）与 0005（文本输入之前的 focus/交互基础；本 plan 的
  排版部分可以在 0005 完成前做前段）。
- 解锁：0010（主题/排版角色）、0011（控件文本）、0012（文本编辑/IME）。

## 工作包

### A. 文本引擎契约

- [ ] 独立 `/text` 模块与 trait：`TextMeasure`、`Shape`、`RasterGlyph`、`FontProvider`；与
      `ebevy_widgets` 的 Text payload 解耦，布局只依赖测量结果。
- [ ] 文本测量输入：内容、字体、字号、字重、可用宽/高、换行策略；输出尺寸、基线、行数。
- [ ] 明确测量缓存 key 与失效条件（内容/字体/字号/语言）；文本修改只影响相关缓存。
- [ ] 文本布局失败、缺字、字体载入失败是类型化错误；保留旧的有效内容/布局，不 panic。

### B. 字体与 Unicode

- [ ] 字形/字体表示：内置默认字体（支持拉丁），可替换字体资产；字体大小/字重。
- [ ] Unicode 整形（shaping）、字形定位、基线；拉丁先行，CJK/组合字符/连字作为后续阶段。
- [ ] 双向文本 (BiDi) / 语言回退；至少明确支持范围与不支持范围。
- [ ] 换行：单词/字符断行、行高、行间距、对齐、省略号/溢出策略。
- [ ] 字形缓存：按 font/size/glyph 的容量上限、淘汰策略、预分配与释放；目标 target 上不得
      无界增长。
- [ ] 字体子集/资源压缩评估（资产格式可复用 0009 媒体协议）；字体授权与文件大小记录。

### C. 渲染与布局集成

- [ ] 字形输出接入 `DrawCommand`（复用 `Text` 或扩展 glyph-run 命令），避免每条命令 clone
      文本；固定/受限字形图集按需更新 damage。
- [ ] 文本测量变化进入既有 LayoutInvalidation；纯内容改变（测量不变）只发 Paint。
- [ ] 文本块只重绘受影响区域；与 clip/滚动（0011）一致。
- [ ] 文本样式/富文本 span 至少预留模型接口；完整富文本可拆成后续子阶段。
- [ ] 中文/日文/韩文至少一个端到端示例（美观非目标，正确性/容量为主）。
- [ ] 扩展 Text/Button 的 API 文档与示例；移除“仅 ASCII bitmap”的旧边界说明。

### D. 验证

- [ ] 单元测试：UTF-8/UTF-16?、缺字、组合字符、换行、BiDi、测量缓存命中和淘汰、字体失败。
- [ ] 文本 capacity 溢出：保留旧值并报告 `TextContentError`；容量统计可观测。
- [ ] golden 图像/哈希：拉丁、CJK、混排、长文本；更新必须记录原因。
- [ ] `no_std + alloc` 目标 `cargo check`；记录字体/字形缓存最坏情况下的内存估算（实测或
      明确未测）。
- [ ] 不因文本更新导致无关区域的 layout；与 0003 的测试矩阵保持通过。


### E. 0.62 对照补遗（2026-12-18）

- [ ] 文本引擎对象/接口覆盖：`TextFlow`（整形/换行的主要对象）、`TextLayout`（行/run/glyph/
      caret stop）、`TextPath` 与路径文本、`ShapeRequest`/`ShapeError`、`Typeface`/`GlyphSource`、
      `StaticGlyphRun`（渲染器可直接消费）、`TextGeometry`/`TextGeometryRead`、caret/selection
      geometry。名字可按实现调整，上述能力域必须有明确归属。
- [ ] 文本样式语义：`ParagraphStyle`、`TextWrap`、`TextOverflow`、`TextAlign`、`TextVerticalAlign`、
      `ShapingPolicy`、`FontFeatures`、`LanguageTag`；不能只提供「测量宽高」。
- [ ] 字体身份与回退：`FontId`/`GlyphId`/`FontMetrics`/`Typeface`、字体栈/语言 fallback、
      字形数量和特征容量上限；缺字/字体加载失败可定位到原因。
- [ ] `TextGeometry`/`TextLayout` 是控件测量与渲染共享的只读结果；发布/失效走 0003 的失效
      规则，不得每次 paint 重新整形或隐式全量重排。
- [ ] 路径文本与 caret/selection 几何的失败语义与容量限制；复杂路径文本可排后，但接口
      和未实现项要在 0008 的对照表中列出。

## 退出条件

- [ ] 文本系统有稳定契约；`Text` 的测量、布局、字形输出使用同一套引擎。
- [ ] 0.62 对照中的 `TextFlow`/`TextLayout`/`TextPath`/`StaticGlyphRun`/`TextGeometry`/caret 几何等接口有公开契约与测试，未实现/不做的项列明。
- [ ] 支持拉丁 + 至少一个 CJK 字符集（可配置字体），支持换行/省略号/对齐中的核心集合；
      shaping/BiDi 的已知限制写入文档。
- [ ] 字形缓存与文本布局有明确容量、超限错误/回退、以及自动测试；无界增长不存在。
- [ ] 文本变更只触发正确分类的失效；局部 damage/paint 测试通过。
- [ ] 目标 target 可编译；host 字符/图像证据可复现；实板性能另由 0006/0016 记录。
- [ ] STATUS/public API docs/README 已同步；未支持的文本能力明确标为未支持。

## 验证命令（目标）

```bash
cargo test --workspace
just check
# 新增的文本示例/截图/golden 命令在实现时加入 README
```

## 不在本计划

- IME/候选词/文本选择/剪贴板/光标编辑（0012）；
- 完整 TextInput/TextArea 控件及表单（0013）；
- 主题/字体角色（0010）、富文本编辑器、复杂排版编辑器；
- PDF/打印、服务端字体下载、网络字体加载；
- 用 `bevy_text`/`cosmic-text`/`parley` 的跨端核心依赖（可评估但不得默认进入 core）。

## 待定/风险

- 自研 shaping 的成本高；可以评估可裁剪的第三方 shaping crate，但须检查 `no_std`、alloc、
  字体文件体积和许可证，并写决策记录；
- 字形缓存的内存模型（固定容量 vs 动态）需在 0006 的预算框架下决定；
- CJK 的字体子集与 fallback 策略可能显著影响资产大小，需实测并记录。
