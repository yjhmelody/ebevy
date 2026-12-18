# 0002 · 边界：bevy_ui / bevy_ui_render / bevy_render 能否作为底层实现

- **Status:** Accepted (clarifies 0001 D3/D5)
- **Date:** 2026-12-18

## Question

在非嵌入式、常见的桌面场景下，是否可以/应该用 `bevy_ui`、`bevy_ui_render`、`bevy_render`
作为本项目的底层实现，还是必须全部自己重写？

## Facts checked for Bevy 0.20.1

- `bevy_ui` 0.20.1 **不再直接依赖 `bevy_render`**。顶层 `bevy` 的 feature 也已拆开：
  `ui_api` 包含 `bevy_ui`、`bevy_input_focus` 等；`ui_bevy_render` 才额外加入
  `bevy_render`、`bevy_core_pipeline`、`bevy_ui_render`。所以「bevy_ui 一定等于 GPU 栈」
  是不准确的旧印象。
- 但 `bevy_ui` 0.20.1 仍直接依赖 `bevy_text`、`bevy_sprite`、`bevy_asset`、`bevy_window`、
  `bevy_input`、`bevy_a11y`/`accesskit`、`parley`、`swash`、`taffy(std)` 等；它的 `lib.rs`
  没有 `no_std` 入口。它是 **std/alloc 的桌面/主机 UI 栈**，不是 MCU core 候选。
- `bevy_ui_render` 依赖 `bevy_render`、`bevy_ui`、`bevy_text`，消费的是 `bevy_ui` 的节点/
  提取数据与 Bevy render world；它不是可接受任意 `DrawCommand` 的通用光栅/显示后端。
- 本项目的 Core 已有自己的保留树、失效、damage、DrawCommand 与 Surface 语义；它们要求
  在没有标准库、没有 GPU 时也能工作。

## Decision

1. **不把 `bevy_ui` / `bevy_ui_render` 当成项目的标准 UI 运行时、布局层或绘制层**——桌面也
   不这样做，除非以后明确另立一个桌面产品模式（见下）。
2. 继续复用 Bevy 的**应用栈**：`bevy_ecs`、`bevy_app`、Plugin/Schedule、`bevy_input`、
   `bevy_time`，以及集成所需的观察者/事件。
3. 复用 Taffy 0.14 作为布局算法（`bevy_ui` 用的是同一主版本），由我们自己的 style/layout
   adapter 调用；不重写 Flexbox。
4. 桌面宿主的**窗口与呈现**是可选的 Bevy 集成面：可以用 `bevy_window` 收事件，或用
   `bevy_render` 把软件渲染的 `FrameBuffer` 上传成纹理显示。它们不是 UI 语义的前提，也不
   进入 Core 依赖。`bevy_ui_render` 不在这条呈现路径里。
5. 若以后要做**只面向桌面、愿意接受与嵌入式语义不同**的「Bevy 原生模式」，可以单独评估
   使用 `bevy_ui`/`bevy_ui_render`：它应是可选的、独立的 adapter/feature，不进入 Core，
   也不冒充「同一份 UI 跨端一致」。**当前不排期，需要新的 plan。**

## Why

- 这不是「完全重新实现 Bevy」，而是**只拥有必须跨端一致、而 `bevy_ui` 不提供的那层 UI
  Runtime**：`UiTree`、binding/invalidation、damage、focus/input、DrawCommand、软件光栅和
  Surface。ECS/App/调度/窗口/纹理上传以及布局算法都来自 Bevy 生态/其依赖，不重造。
- 若桌面用 `bevy_ui`、嵌入式用我们的 Core，会同时存在两棵 UI 树、两套布局/测量/命中/焦点
  规则；用 `bevy_ui_render` 还必须把我们的树镜像成它的节点状态。这样「同一份 UI 定义、同一
  套语义、同一局部刷新结果」就不成立，也破坏产品定位。
- VUT 的经验是：把 UI API 与 no_std 核心分在两处并不自动得到同源运行；它主 crate 的 UI 仍
  走 Bevy UI。我们需要的是**一个 Runtime 的多个后端**，不是一个 Runtime 加一个完整 Bevy UI。

## Consequences

- 桌面预览继续用同一 `Ui` Runtime 与软件渲染器（或把同一 `FrameBuffer` 上传成纹理）。
- 未来 GPU/Web/其他渲染后端消费同一 `DrawCommand`/damage/Surface 契约；`bevy_ui_render`
  不是这些后端的捷径。
- 文档中的「不把 bevy_ui 当嵌入式渲染路径」扩展为「**不作为默认的跨端 UI 底层**」；
  关于桌面-only 模式的讨论需要引用本决策并单独 plan。

## Revisit when

- 项目定位变为桌面-only，或明确需要 Bevy 原生 UI 的完整文本/控件/无障碍体验；
- Bevy 的 UI API 更进一步变得可裁剪/`no_std`，且能接住我们的保留树、失效与局部刷新模型；
- 有测量与测试证明两套语义可以长期保持一致（而不是只在 demo 上看起来一样）。
