---
title: "0010 · 主题与国际化"
status: planned
depends_on: ["0008", "0009"]
unlocks: ["0011", "0013", "0015"]
updated: "2026-12-18"
---

# 0010 · 主题与国际化

## 目标

建立可配置、可切换的主题与国际化能力：语义 token（颜色/字体/尺寸/圆角）、状态层、主题切换、
locale/文案/字体回退。当前只有一个固定的 dark `Theme` 结构体；它只是 v0 的占位，不是主题系统。

## 依赖与解锁

- 依赖：0008（文本/字体角色）、0009（渲染/颜色/渐变/角度等视觉能力）。
- 解锁：0011 的控件状态外观、0013 的高级控件、0015 的无障碍语义（role/state 需要主题层）。

## 工作包

### A. 语义 token 与主题

- [ ] 定义 token 模型：语义颜色（background/surface/primary/on-*/danger...）、字体角色
      （title/body/caption...）、尺寸（spacing/radius）、状态层（hover/pressed/disabled/focus）。
- [ ] 主题注册/切换：主题 ID/元数据、可替换 token、用户自定义；切换只重绘受影响的区域。
- [ ] 初始默认主题 + 至少一个对照主题（light/dark）用于测试；主题不应膨胀 core API。
- [ ] 主题 token 以紧凑、可 Copy 的引用/句柄存在；运行时解析结果可缓存。
- [ ] 处理主题热替换/局部 scope（子树主题）的 API 方向与失效边界。
- [ ] 文本/图标/图片在主题切换时的更新规则与 damage 测试。

### B. 控件状态样式

- [ ] 状态集合：normal/hover/pressed/disabled/focus（可选 selected）与状态层优先级。
- [ ] 状态由 0005/0012 的输入/焦点产生；样式变化属于 Paint；只有布局尺寸变化才 Layout。
- [ ] Button 之外的控件复用同一状态 API，不每个控件自造一份样式系统。
- [ ] 状态变更的像素/哈希测试：只重绘该控件或子树。

### C. 国际化

- [ ] 文案资源与 locale 查询：静态/符号 key、参数格式化；缺失 key 的可观察 fallback。
- [ ] locale 切换、回退语言、RTL/文本方向；需要与 0008 的 BiDi/shaping 能力一致。
- [ ] 语言与字体选择/fallback 的接口；不把某一种字体硬编码进控件。
- [ ] 纯 `no_std` 的文案资源视图；运行时重载/多语言包可选。
- [ ] i18n 相关失败（缺 key/缺字形）的测试与诊断。

### D. 验证与文档

- [ ] golden：默认主题、light 主题、hover/pressed/disabled/focus、locale 切换。
- [ ] token 非法/缺失/主题切换失败的 API 错误；不 panic。
- [ ] 在目标 target 上编译通过；不新增默认 std/GPU 依赖。
- [ ] 主题 token 列表/限制/API 示例写入 docs 与 crate README。


### E. 0.62 对照补遗（2026-12-18）

- [ ] 从 token/主题扩到**样式层**：`Style`、`StyleSheet`、`StylePreset`、`Typography`、
      `ClassList`（或等价物）的复用/组合/局部覆盖；与 0011 的 `Style`/`View` 契约共用，不各自实现。
- [ ] 主题注册/来源与语义：`ThemeCatalog`、`ThemeSource`、`ThemeError`、`ColorTokenKey`、
      `ThemedColor` 等能力——命名主题、注册/切换、缺失/非法 token 的可诊断行为。
- [ ] 状态层解析：normal/hover/pressed/disabled/focus 的优先级、state 叠加与 token 解析缓存；
      只触发 Paint，除非尺寸 token 变化导致 layout；与 `Dirty`/scope 语义一致。
- [ ] 局部主题/scope 与主题热替换的失效边界；与 0011 的 `Dirty`/`mark_subtree_dirty` 规则一致。
- [ ] 字体角色、图标角色（`Icon`）与 0008/0009 的对应；字体 fallback/主题换字体/换图标
      的 damage 测试。仅“设计 token”不覆盖样式表/预设/排版角色。
- [ ] `StyleSheetPlugin`/theme 注册在 Bevy 侧的插件 API（若实现）只属于 host/integration，
      不把 Bevy 类型带进 `ebevy_widgets` 核心。

## 退出条件

- [ ] 有一个可扩展的 token/主题模型，不再依赖固定 `Theme` 结构体。
- [ ] 主题切换/状态层能只触发必要 Paint 失效（有测量与测试）；不重新布局除非尺寸 token 改变。
- [ ] 至少两种主题与两种 locale 的 golden/集成测试；缺 key/缺字体也有可观察行为。
- [ ] 状态层与 i18n 的文法/语言支持边界明确，未支持项列入文档。
- [ ] `just check` 通过；STATUS/计划更新。
- [ ] 样式层（Style/StyleSheet/StylePreset/Typography）与主题 token 的分工有公开契约，
      token-only 的实现是 v0 占位而非最终主题系统。
- [ ] 状态层/主题切换/局部主题的 Paint-only 与失效测试覆盖 0.62 的样式层能力；未做的
      StyleSheet 等列出。

## 验证命令（目标）

```bash
just check
cargo test --workspace
# 主题/语言示例的截图和运行命令在实现时加入 README
```

## 不在本计划

- 设计工具（Figma/设计 Token 导入）、主题市场、在线主题编辑器（可后续）；
- 完整排版权/富文本、字体系统（0008）；
- 无障碍语义树（0015）；动态主题 VM/热重载（0018）；
- 不做默认的 `bevy_ui` 主题或 `bevy_text` 依赖。

## 待定/风险

- token 的 Rust 类型（枚举/结构体/常量数组）选择会影响 `Copy`/源码体积；需测量。
- 主题切换的局部/全局 scope 与缓存失效复杂度高，先只做全局再评估 scope。
- i18n 资源加载方式（静态表、资产包）需与 0009 资产容器协调。
