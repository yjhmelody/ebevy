# 架构文档

本目录是 **Bevy Embedded UI v0** 的架构规范。产品范围见 [PRD](../PRD.md)，阶段顺序与
退出条件见 [plans](../plans/README.md)，背景调研与权衡见
[research report](../research/bevy-embedded-ui-research-and-design.md)。

- [01 · 六个核心契约](01-contracts.md) — Widget Tree、Binding、Layout、Dirty Tracking、Renderer、Surface
- [02 · Bevy 集成边界](02-bevy-integration.md) — Bevy 管什么、Runtime 管什么、插件/调度/句柄
- [03 · 渲染、内存、文本与平台](03-rendering-memory-text.md) — 软件渲染、预算、文本、Surface 与验证边界
- [04 · mirui 0.62 对齐：UI 对象模型、Renderer、状态与宿主契约](04-mirui-062-alignment.md) — **Proposed**：View/Style/Dirty、Renderer/Surface、响应式、App 层的推荐方向

## 1. 分层与依赖

```text
                 应用 / 业务状态
        Bevy Resource / Component / Observer / Schedule
                          │
                          ▼
              ebevy_integration（0004，host-only）
         Plugin · Schedule · UiHandle 桥 · 输入/时间适配
                          │
                          ▼
               ebevy_widgets
          builder / widget 状态 / Ui 运行时编排
                    │              │
                    ▼              ▼
       ebevy_core      ebevy_render
    tree · layout · damage    DrawCommand · software raster
    binding · input/focus     FrameBuffer · Surface 契约
                    │              │
                    └──────┬───────┘
                           ▼
                   FrameBuffer / 像素窗口
                           │
                           ▼
                  Surface（显示驱动 / 模拟器）
```

**依赖方向固定为**：

```text
ebevy_core ← ebevy_render ← ebevy_widgets ← ebevy_integration
```

`ebevy_core` 与 `ebevy_render` 是 `#![no_std]` + `alloc`；不得依赖 Bevy、
`bevy_ui`、`bevy_render`、`wgpu`、`std`、线程或操作系统服务。`ebevy_widgets`
也是 `no_std + alloc` 并使用前两者。只有 `ebevy_integration` 和示例宿主允许使用 `std`/Bevy。

### 1.1 当前 crate 状态（2026-12-18）

| crate | 状态 | 职责 |
| --- | --- | --- |
| `ebevy_core` | 已实现（0001–0003；0005 加 `LogicalPoint`/`contains`） | 代际 `NodeId` 保留树、`LayoutStyle`、Taffy 0.14 适配、`DirtyRegions<N>`、逻辑/物理几何 |
| `ebevy_render` | 已实现（0002–0003） | `DrawCommand`、软件光栅器、`FrameBuffer`、像素格式、`Surface` 契约、`PixelWindow` |
| `ebevy_widgets` | 已实现（0002–0005） | `Ui` 编排、Container/Text/Button/Slider、增量 damage、revision 绑定、结构 add/remove/reparent、`RenderStats`、`Theme`、0005 的输入/队列/hit-test/capture/focus/键盘导航与交互视觉 |
| `ebevy_integration` | 已实现（0004–0005，host-only） | Bevy 0.20.1 插件、Schedule 桥、`Changed<T>` 绑定、句柄、语义 action 路径、声明式 API 入口；0005 的 `bevy_input` 适配器（`UiSet::Input`、`UiPointerState`）；无窗口/时间适配 |
| `examples/ebevy_shared_view` | 已实现（0004–0005） | host 无关的共享 dashboard view 与 settings view（仅 builder）；desktop / mcu-sim / headless Bevy / interactive 共用 |
| `examples/ebevy_dashboard` | 已实现（0002；0004 改为共享 view 的 desktop 快照宿主） | RGB888 headless snapshot，输出 PPM 与统计；`host_parity` 对比 mcu-sim |
| `examples/ebevy_mcu_sim` | 已实现（0004） | 240×240 RGB565 模拟屏宿主，输出 PPM + 原始 RGB565 |
| `examples/ebevy_interactive` | 已实现（0005） | 320×240 headless 设置面板脚本演示：pointer/key 事件、focus、Slider、PPM 快照、damage/flush/layout stats；RGB888 vs RGB565 parity |

0003、0004、0005 已完成各自清单；0006 尚未实现。未验证项与后续上限归属写在 [STATUS](../STATUS.md)；
本目录描述的是**规范及其当前实现程度**，不把计划当现状。

## 2. 所有权边界

| 数据 | 所有者 | 说明 |
| --- | --- | --- |
| 业务状态（传感器值、配置、计数、路由） | **Bevy** Resource / Component | 使用 ECS 的 `Changed<T>`、Observer、序列化与调度 |
| UI 树结构、样式、测量输入、布局后矩形 | **UiRuntime**（`ebevy_core`） | 密集、要求稳定 ID、频繁结构变化；不放进 ECS archetype |
| 绑定描述、源 revision、上次求值 | **UiRuntime** 的绑定表 | UI 语义，不等于 ECS change detection |
| Invalidation、Damage、待确认的 flush | **UiRuntime** | 渲染状态，不属于某一个 widget |
| 焦点、pointer capture、事件队列、hover/pressed、Slider 值 | **UiRuntime**（`input`/`focus` 模块 + `Ui` 字段） | 平台无关的交互语义；固定大小的 `Option` 状态，无第二套 ECS |
| DrawCommand / 绘制 scratch | **Renderer**（按帧） | 临时数据，不跨帧保存 |
| 目标像素缓冲 | **FrameBuffer / Renderer** | 软件渲染输出 |
| 显示缓冲、DMA transfer、完成状态 | **Surface** | 硬件所有权；UI 不得覆盖在途像素 |
| 应用访问 UI 的句柄（如 `UiHandle(NodeId)`） | 小型 Bevy 组件 | 只建立「实体 ↔ UI 节点」关联，不复制节点状态 |

**规则**：按「谁产生、谁失效、谁负责生命周期」分配所有权。不要把 DirtyRegion 做成
widget Component，不要把 Surface 塞进 widget 树，不要把 Signal 图当布局依赖图；
也不要把 UI 的几何、失效和绘制状态全部搬进 ECS。

## 3. 顶层不变量

1. **唯一 ECS 是 Bevy ECS**。Runtime 不实现 Entity/Component/World/Scheduler；UI 节点用
   `NodeId { index, generation }`，不是 Bevy `Entity`。
2. **UI 语义在 Runtime，应用语义在 ECS**。应用状态改变通过 revision/绑定进入 UI；布局依赖由
   UI Runtime 自己维护，不能把 ECS change detection 直接当布局依赖。
3. **Layout 与 Paint 是两类失效**。只改颜色不得重新布局；文本变化总是需要重绘，测量变化才
   需要重新布局。
4. **所有可见的旧、新几何都要进入 Damage**；Damage 由成功 `Surface::end` 确认；失败必须保留。
5. **无变化不做工作**。没有输入/绑定变化/失效时：不布局、不绘制、不 flush。
6. **没有隐式无限增长**。每个可增长结构有明确上限与类型化错误；Damage 满时合并，不丢弃。
7. **Core 可独立运行**。Core/渲染/控件不能依赖 Bevy 或 `std`；Bevy 只是可选上层。
8. **先测量再做承诺**。任何性能、内存、帧率数字都要带环境与配置；host 结果不能证明 MCU。

这些不变量在 [01-contracts](01-contracts.md) 中被具体化为可检查的契约。

## 4. 术语

| 术语 | 含义 |
| --- | --- |
| **Invalidation** | 声明某个属性/子树需要重新计算（Layout 或 Paint） |
| **Damage** | 要重画的逻辑/物理矩形；包含旧位置与新位置 |
| **Flush** | 把物理像素区域提交到 Surface 的动作 |
| **Target** | 软件绘制的像素目标（本实现是 `FrameBuffer`） |
| **Surface** | 显示输出的事务接口（begin/flush/end/abort） |
| **Presenter** | 驱动一次同步/绘制/提交并确认 damage 的 Runtime 流程（当前是 `Ui::render`） |
| **Binding** | 应用状态到 UI 属性的关联，带 revision 与相等门控 |
| **Host / mcu-sim** | 主机预览端 / 用嵌入式参数运行在主机上的模拟端 |

## 5. 版本与上游约束

- **Bevy 0.20.1**：Bevy 集成层需要与它对上；Core 不直接依赖 Bevy。升级是单独变更，不跟随
  `Cargo.lock` 漂移。
- **Taffy 0.14.0**：与 Bevy 0.20.1 的依赖主版本一致；通过 `taffy-layout` feature 可选。
  布局 API 不暴露 Taffy 类型，未来要换实现必须先有测量证据和决策记录。
- **Rust edition 2024 / rust-version 1.100**：以 workspace 的 `Cargo.toml` 为准。
- **`alloc` 是 v0 的硬前提**：Core 可以要求 allocator；但不能在热路径里无上限增长。零分配、
  固定容量或 Q24.8 是后续需要单独评估的变更。
- 依赖新增必须检查 `no_std`、默认 feature、传递依赖与目标支持；不允许为一个小功能引入
  `std` / Bevy / GPU 栈。

## 6. 与 vut / mirui 的借鉴边界

- 从 **vut** 借鉴：组件即构造树的 API 形状、类型安全 handle、按变化 tick 门控的绑定、
  派生几何缓存、把纯逻辑（focus/a11y）放在 no_std core、区分布局变化和画面变化。
- 从 **mirui** 借鉴：保留树、布局脏/画面脏分级、旧新版 damage、有界脏区、Surface 帧事务与
  失败语义、文本的容量与错误设计、软件优先的渲染器。
- 不照搬：vut 的 `bevy_ui` 渲染路径与 Bevy 内部耦合；mirui 的自有 ECS、宏 DSL、完整
  widget catalog、VM 与 34 万行实现。理由与证据在 [research report](../research/bevy-embedded-ui-research-and-design.md)。

## 7. 对照 mirui 0.62 的未落位架构（2026-12-18）

本轮对照 [mirui 0.62 架构差距评估](../research/mirui-0.62-architecture-gap-analysis.md) 后，
推荐方向写在 [04 · mirui 0.62 对齐](04-mirui-062-alignment.md)（**Proposed**；待评审/决策记录）。
以下契约还没有在已实现代码或对应 plan 的退出条件中定稿；它们不影响已完成的 0001–0005，但
会影响 0009/0011/0014/0016 的接口，开工前需要决策记录：

- UI 对象模型：`View`/`ViewRegistry`、`Style`/`StyleSheet`、每实体 `Dirty`/`state`/`property`
  ——目前是闭合 `Widget` enum + `Ui` 方法；
- 绘制边界：`Renderer` trait/factory/路由与 fallback/`partial`/`scene`/离屏 texture；
  当前只有 `rasterize` 自由函数与 `Ui::render(&mut FrameBuffer, &mut Surface)`；
- 状态层：`Model`/`Signal`/`Computed`/`Effect`/事务/集合尚是 0014 的开放问题；
- 应用/宿主层：非 Bevy 宿主的 Runner/tick/`AppConfig`/plugin/lifecycle 与 `UiLimits` 配置入口；
- 离屏/变换/效果，以及 core services、schema、Native API、preview metadata/registry 的具体落位。

现状仍是：Bevy ECS/App 为应用层，`ebevy_core`/`ebevy_render`/`ebevy_widgets` 独立于 Bevy，
`ebevy_integration` host-only；这些有意差异不因对照而改变。
