---
title: "0007 · Post-v0 与 mirui 能力对标路线"
status: planned
depends_on: ["0006"]
unlocks: []
updated: "2026-12-18"
---

# 0007 · Post-v0 与 mirui 能力对标路线

## 目标

0001–0006 交付 v0：嵌入式核心、增量运行时、Bevy 集成、输入/焦点和首板验证。0007 及其
后续 plan 定义 **最终能力对标 mirui 0.62.0** 的长期路线（本地 0.61.2 源码可作对照）：不复制 mirui 的 ECS/宏/VM，而是
在其用户可见能力域上逐项补齐（布局/控件、文本、输入、主题、动画、资产、无障碍、平台
后端、工具链等）。

> 本文件是索引与依赖总纲；能力矩阵与证据在
> [mirui 能力对标与差距清单](../research/mirui-capability-parity.md)，模块/架构级对照在
> [mirui 0.62 架构对照与差距评估](../research/mirui-0.62-architecture-gap-analysis.md)。
> 各 plan 的完成状态以 [STATUS](../STATUS.md) 和各自的 checkbox 为准。编号只标识文档，
> 不表示发布日期或人力承诺。

## 依赖总览

```
v0 主线: 0001 → 0002 → 0003 → 0004 → 0005 → 0006
                                         │
          ┌──────────────────────────────┼───────────────────────────────┐
          ▼                              ▼                               ▼
     0008 文本系统                  0009 渲染与媒体                  0017 工具/性能
          │                              │                               │
          ├──────────┬──────────┐        ├──────────┐                    │
          ▼          ▼          ▼        ▼          ▼                    │
     0010 主题/i18n 0011 基础控件 0012 输入服务 0016 平台/后端          │
          │          │          │        │
          │          ├──────────┘        │
          │          ▼                   │
          │     0013 导航/高级控件        │
          │          │                   │
          │          ├─────────────┐     │
          │          ▼             ▼     │
          │     0014 动画/数据   0015 无障碍
          │          │                   │
          └──────────┴─────────┬─────────┘
                               ▼
                         0018 动态模块
                         0019 音频/2.5D 媒体
```

（同一层中除上箭头外，以各 plan 的 `depends_on` 为准；箭头是主要依赖，不是唯一解锁关系。）

## Post-v0 plan 表

| 编号 | Plan | 直接依赖 | 核心产出 |
| --- | --- | --- | --- |
| 0008 | [文本系统](0008-text-system.md) | 0003、0005 | 字体、测量/整形、CJK、换行、glyph cache、文本预算；文本编辑的排版基础 |
| 0009 | [渲染与媒体](0009-rendering-and-media.md) | 0003、0006 | 图片/纹理、矢量/路径、抗锯齿、圆角/渐变/裁剪、效果、资产/解码/缓存 |
| 0010 | [主题与国际化](0010-theme-and-i18n.md) | 0008、0009 | 设计 token、主题切换、状态层、图标/字体角色、文案/locale |
| 0011 | [控件库 I：基础控件与滚动](0011-widgets-and-layout.md) | 0005、0008、0009 | 布局补全、基础控件、ScrollView、列表基础、状态/禁用/hover 语义 |
| 0012 | [输入服务与文本编辑](0012-input-services-and-text-editing.md) | 0008、0011 | 多指/手势、encoder/gamepad、IME、选区、光标、剪贴板、虚拟键盘接口 |
| 0013 | [导航、浮层与高级控件](0013-navigation-and-advanced-widgets.md) | 0011、0012 | 导航栈、TabView、Dialog/Modal、Dropdown、TextInput、表格、图表、虚拟列表 |
| 0014 | [动画、数据与持久化](0014-animation-data-and-persistence.md) | 0005、0011 | spring/easing/presence/FLIP、timer、动画层、模型集合/绑定、持久化 |
| 0015 | [无障碍](0015-accessibility.md) | 0011、0013 | 语义树、role/label/value、焦点环、live region、AccessKit 投影 |
| 0016 | [平台服务与后端](0016-platforms-and-backends.md) | 0006、0009、0012 | 桌面/web/Linux/NuttX/移动端后端、DPI/safe area/旋转/lifecycle/系统服务 |
| 0017 | [工具链、预览与性能](0017-tooling-preview-and-performance.md) | 0006、0009 | preview/Studio、截图/回放、模拟器、perf/trace、文档/模板、作者 API（含宏评估） |
| 0018 | [动态 UI 模块](0018-dynamic-ui-modules.md) | 0011、0013、0017 | 可选热重载/动态模块：schema、字节码/验证、状态保留、安全与预算 |
| 0019 | [音频与 2.5D/媒体扩展](0019-audio-and-sprite-extensions.md) | 0009、0017 | 音频混音/输出、帧动画、2.5D Sprite Stack、媒体管线扩展 |

## 推荐启动顺序（不是日期承诺）

1. **0006**（v0 收尾）完成嵌入加固/首板；0001–0005 已完成各自范围。
2. v0 完成后，先做 **0008 文本** 与 **0009 渲染/媒体**：它们是最多控件、主题与多语言的前提。
   **开工 0009 前**先完成 §架构前置里的 Renderer/Surface 边界决策；0008 补 TextFlow/
   TextLayout/TextPath/caret 等具体条目。
3. 接着 **0011 基础控件** + **0010 主题/i18n**；**开工 0011 前**先定 View/Style/Dirty 对象模型与
   扩展契约，0010 扩展到 Style/StyleSheet/Typography 等样式层；再按依赖做 **0012 输入服务**、
   **0013 高级控件**。
4. **0014 动画/数据**、**0015 无障碍**、**0016 平台后端**、**0017 工具/性能** 可与前几步并行，
   但不要在不影响退出条件的前提下同时开太多；**0014 开头**先做响应式/模型层设计，**0016**
   同时处理 App 层/生命周期/平台 Surface 契约。
5. 最后评估 **0018 动态模块**（安全/预算要求最高）与 **0019 音频/2.5D**。它们为完整 parity
   需要，但不是 v0 或 0008–0017 的阻塞项。

## 架构前置（对照 mirui 0.62.0，待决策）

[mirui 0.62 架构对照与差距评估](../research/mirui-0.62-architecture-gap-analysis.md) 发现当前
能力域矩阵没有覆盖的模块级差距。下列事项先作为**开工前决策**，不新增 plan 编号，也不改变
v0 范围；确认后落入对应 plan 的 checklist/退出条件：

- **0011 前**：`View`/`ViewRegistry`/`ViewInvalidation`、`Style`/`StyleSheet`/`StylePreset`/
  `Typography`/`ClassList`、每实体 `Dirty`/`state`/`property`、`offscreen`/`outputs`/
  `paint_phase`/`render_system`；决定闭合 `Widget` enum 还是可扩展 View 注册。
- **0009 前**：`Renderer`/`RendererFactory`/`RenderEngine`/路由与 fallback/`partial`/`scene`/
  `texture`/`glyph_run`/`scratch`/`target` 的边界；`Surface` 保持 display-only 还是扩为
  平台 trait（0.62 的 Surface 同时抽象 display+input）；离屏输出 texture/合成/变换的 damage 语义。
- **0014 前**（最好早于 0011/0013）：`Signal`/`Computed`/`Effect`/model/集合/事务的响应式层，
  或明确只用 Bevy change detection 并记录能力缺口；容量、调度与持久化边界。
- **0006/0016 前**：非 Bevy 宿主的 `Runner`/tick/`AppConfig`/plugin/lifecycle 最小契约；
  `UiLimits` 与配置入口；内置 plugin 的归属。
- **0017/0018**：`preview` metadata/registry、`schema` 的 widget/style/event/property descriptor、
  Native API/`ModuleAsset` 的具体接口；0012 补 `input::feedback` 与 selection/clipboard session
  边界；0008 补 `TextFlow`/`TextLayout`/`TextPath`/caret 等文本接口。

这些是**架构/接口落位**，不是新增控件清单；具体建议表见差距评估 §4。若某一项被决定为
「不做/非目标」，必须在矩阵中标记为有意的能力缺口。


## 完备性规则

- 能力域 → plan 的映射以 [parity matrix](../research/mirui-capability-parity.md) 为唯一总表；
  每个 mirui 能力域要么有对应 plan，要么被明确标为「有意的架构差异」/「不做」。
- 任何新能力先在矩阵中落位，再进入某份 plan 的 checklist 与退出条件；不能只在聊天/PR 中宣称。
- 各 plan 的日期/版本/人力不在此处承诺；启动前必须重读前置的退出条件和 STATUS。
- 能力对标不是「复制 mirui 的代码/API」：Bevy ECS 作为应用层、独立 UiTree、`Surface`/damage、
  无 `bevy_ui` 默认底层等架构约束仍然有效。
- 0.62 对照后的模块级补遗已写进 0008–0019 各自的「0.62 对照补遗」小节；推荐契约见
  [architecture 04](../architecture/04-mirui-062-alignment.md)（Proposed）。这些是待实现/待决策，
  不改变各 plan 的 status；plan 开工前要先确认对应的架构前置项。

## 当前状态

0001–0005 已完成各自定义的范围；**0006 是 v0 剩余计划（未开始）**。0007 及 0008–0019 均未
开始（planned）。开工 0009/0011/0014/0016 前先完成上节架构前置决策；各 plan 的 0.62 对照
补遗已加入 checklist，尚未逐项展开为独立退出条件的部分仍不作为已承诺能力。
