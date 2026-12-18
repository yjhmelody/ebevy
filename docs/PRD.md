# Bevy Embedded UI — 产品需求文档（PRD）

| 项目 | 内容 |
| --- | --- |
| 文档版本 | v0 基线（accepted） |
| 日期 | 2026-12-18 |
| 产品名 | **Bevy Embedded UI**（仓库代号 `ebevy`） |
| 当前实现状态 | 0001–0005 完成（各自定义的切片）；0006 尚未开始；详见 [STATUS](STATUS.md) |
| 依据 | [vut / mirui 调研与设计报告](research/bevy-embedded-ui-research-and-design.md)、[决策记录 0001](decisions/0001-v0-direction.md) |

本文定义**产品要解决的问题、目标用户、范围与验收语义**。技术契约见 [architecture](architecture/README.md)，
迭代拆分与依赖见 [plans](plans/README.md)。若文档之间出现冲突，产品范围以本文和
决策记录为准，技术细节以 architecture 为准，阶段顺序以 plans 为准。

---

## 1. 产品定位

> **面向 Embedded、RTOS 和 Bare-metal 的、Bevy 生态内的资源高效 GUI runtime。**

它不是「让完整 Bevy 3D 游戏跑在 MCU 上」，也不是一个替代 `bevy_ui` 的桌面 UI 库。
它解决的问题是：

- 设备 UI 通常只需要布局、控件、输入、文字和局部刷新，不需要 Mesh、PBR、3D 渲染器；
- 许多设备没有 GPU、内存和 IO 带宽紧张，持续 60 FPS 绘制并不合适；
- 嵌入式开发者希望用 Rust 和 Bevy 的 ECS / App / Plugin / Schedule / Input 开发模型，而不想同时维护第二套世界、第二套实体系统和第二套 UI 生命周期；
- 桌面开发时需要快速预览同一份 UI，而不是维护两套外观和交互逻辑。

**核心承诺**：同一份 UI 定义、同一套 UI 语义，在桌面预览与嵌入式显示端产生一致的结果；状态变化只触发必要的布局、重绘和 flush。

### 1.1 两层产品

| 层次 | 面向谁 | 提供什么 |
| --- | --- | --- |
| **Embedded UI Core** | 嵌入式开发者、平台适配者 | `no_std + alloc` 的保留式 UI Runtime：树、布局、绑定、脏区、输入/焦点、绘制命令、Surface/Renderer 契约；不依赖 Bevy |
| **Bevy GUI** | Bevy 应用开发者 | `bevy_embedded_ui` 插件、与 Bevy ECS/App/Input/Time 的薄适配、声明式易用 API、桌面/模拟预览 |

Core 是产品的基础；Bevy 集成是可选入口，不是 Core 的运行时前提。

### 1.2 不做什么（全项目边界）

- 不做新 ECS，不做新的通用游戏引擎；
- 不以完整 Bevy 3D 游戏移植为目标；不把 `bevy_ui` / `bevy_ui_render` / `bevy_render` / `wgpu`
  作为默认跨端 UI 底层或嵌入式路径的必需依赖（桌面-only 的 Bevy 原生模式若将来推出须单独评估，
  见 [决策 0002](decisions/0002-bevy-ui-boundary.md)）；
- 不强制所有后端使用同一个 Renderer，但共享同一套 UI 语义；
- 不替代 LVGL：这不是重写 LVGL 的 C 控件 catalog，而是把 Rust + Bevy 的开发模型带到受限设备上；
- 不默认支持动态模块 / 字节码 VM、SVG、毛玻璃、3D transform、docking、完整富文本、IME、无障碍；
- 不承诺 v0 零分配，也不把 Q24.8 定点数作为第一版前提；
- 不把 host / simulator 的通过当成 MCU 或实板的通过。

---

## 2. 用户与使用场景

### 2.1 目标用户

1. **嵌入式 Rust 开发者 / 固件团队**：使用 ESP32-S3、STM32、RP2350 等 MCU，设备有 RGB565 LCD，可能只有 SPI、有限 RAM 和有限 DMA buffer。
2. **Bevy 应用开发者**：已有 Bevy 应用/工具，需要更轻的 GUI 层；希望界面能在桌面预览并部署到嵌入式目标。
3. **框架 / 平台适配者**：实现新的 Surface、显示驱动或 Renderer（例如 Linux framebuffer、Web Canvas、另一个 LCD 控制器）。
4. **贡献者**：开发 widget、文本、焦点、可访问性等上层能力；需要清楚的契约和依赖方向。

### 2.2 核心场景（v0 及之后）

- 智能家居面板：温度、湿度、连接状态，按钮/滑块修改设置；
- 工业控制面板 / 仪表盘：数值读数、状态指示、页面切换；
- 可穿戴设备：小屏、低功耗、按事件刷新；
- IoT 设备配置界面：列表、输入、确认对话框（后续 widget）；
- 上述 UI 的桌面预览：同一份 view 代码，不同的 host/Renderer。

### 2.3 用户要完成的任务（Jobs to be done）

- 用 Rust 写一个 UI，在 PC 上看到效果，然后能在带小屏幕的设备上跑；
- 状态变时只更新变化的部分，不重新处理整屏；
- 能对 RAM / 节点数 / 刷新区域设置上限，并在超限时得到可处理的错误；
- 用 Bevy 的 ECS / App / Plugin / Schedule / Input 写应用，而不是学习第二个 ECS；
- 不必为每种设备重写 UI 语义，只需替换 Surface/Renderer/平台适配。

---

## 3. 为什么是现在，为什么不是照搬 vut / mirui

调研报告给出了完整证据，这里只保留对产品有影响的结论：

- **vut** 提供了很好的 Bevy 原生开发体验（组件即 UI、typed signal、资源绑定、缓存几何、focus/a11y 纯逻辑），但真正渲染 UI 的是 Bevy 0.20.1 的完整 UI/render 栈；它的 no_std `vut-core` 是算法库和未接入的 headless 布局工具。可作为 **API 和机制参考**。
- **mirui** 证明了嵌入式 UI 的全链路可行（保留树、定点数、脏区、局部 flush、Surface 生命周期、文本预算、真实硬件示例），但有自己的 ECS、宏 DSL、VM 和 34 万行实现。可作为 **嵌入式契约参考**，不能作为底座。
- **本项目的差异化**：Bevy 生态 + 可裁剪 `no_std` UI Runtime + 增量布局/渲染 + 有界内存 + 可替换后端 + 友好的声明式入口。

与 LVGL 的关系不是「重写同样的控件库」，而是为 Rust + Bevy 的开发者提供自己的开发体验与扩展方式；LVGL 的硬件驱动经验值得尊重，但不是 v0 要复刻的对象。

---

## 4. v0 的目标与成功标准

### 4.1 产品目标

| 编号 | 目标 |
| --- | --- |
| G1 | 同一份 UI 定义能在桌面预览与嵌入式参数模拟端运行，布局和输出语义一致 |
| G2 | 状态变化只触发必要的失效、布局、重绘与 flush；无变化时零工作 |
| G3 | Core 可在 `no_std + alloc` 环境运行，不依赖 Bevy / `bevy_ui` / `bevy_render` / `wgpu` / `std` |
| G4 | 内存增长受明确约束，容量超限有类型化错误，不静默丢功能或丢像素 |
| G5 | 应用状态和调度用 Bevy ECS/App 的既有开发模型；不引入第二套 ECS |
| G6 | 开发者通过友好 builder 和 widget API 写 UI，不需要手动创建大量 Entity/Component |

### 4.2 v0 不成功就意味着方向错了的证据

- 一次数值变化导致整屏或整棵树重算，且无法定位到具体脏区；
- Core 的编译依赖中出现 `std` / Bevy UI / GPU 渲染栈；
- 在没有事件的空闲 tick 中仍在布局、绘制或 flush；
- Surface 失败后丢失 damage，界面停留在半更新状态；
- 节点/脏区/事件无上限增长，或超限直接 panic；
- 桌面只能靠另一套 `bevy_ui` 实现，与嵌入式 UI 语义分叉。

### 4.3 第一个垂直切片（已经开始的验收目标）

同一份 view 定义，桌面预览与「ESP32-S3 等价参数」的模拟显示端：

1. 初始帧完整呈现；
2. 温度数值变化（等宽文本）→ 只重新绘制相关文本区域，**不重新布局**；
3. 文本变长或位置移动 → 产生旧位置 ∪ 新位置的 damage；
4. 颜色变化 → 只标记 paint，不触发布局；
5. 没有变化的一帧 → 不布局、不绘制、不 flush；
6. flush/end 失败 → damage 保留，重试成功后才确认；
7. content loss / transient surface → 触发全屏重绘。

> 当前状态：0001–0005 完成，0003 的增量链路（失效分层、damage、Surface 事务重试、最小
> revision 绑定、结构变化、v0 视口裁剪规则）、0004 的 Bevy 集成/声明式 API 与 0005 的
> 输入/焦点/交互（`UiEvent`、有界队列、hit-test、pointer capture、焦点与键盘导航、
> Button/Slider、`Click`/`ValueChanged`、`bevy_input` 适配、交互示例；见
> [STATUS](STATUS.md)）已有实现与测试；0006 尚未开始。上面是 v0 的验收目标，不是
> 此刻已全部完成的能力宣称。

---

## 5. 功能需求

优先级：**P0** = v0 核心链路的硬要求；**P1** = v0 完整闭环需要；
**P2** = v0 之后首批扩展。阶段（0001–0006）见 [plans](plans/README.md)。

| 编号 | 需求 | 优先级 | 验收语义 / 阶段 |
| --- | --- | --- | --- |
| FR-01 | 保留式 UI 树，稳定代际 NodeId，有限节点数 | P0 | 删除后旧 id 不能访问新节点；超容量返回错误。0001 |
| FR-02 | 布局：行/列 flex、padding、gap、宽高（px/百分比）、grow/shrink、对齐 | P0 | 复用 Taffy 0.14；只做需要的子集；布局只在 LayoutDirty 时运行。0001–0002 |
| FR-03 | 测量：文本/叶子测量的尺寸参与布局 | P0 | 测量变化会触发受影响节点重排；当前为叶子测量回调。0002 |
| FR-04 | 视觉与控件：Container/Panel、Text、Button；可设 fill | P0 | 有外观渲染与点击前的静态状态；0002 |
| FR-05 | 失效分层：Layout 与 Paint 分开 | P0 | fill 改变不触发 layout；文本改变总是 paint，测量变化才 layout。0003 |
| FR-06 | Damage：旧 ∪ 新矩形、视口裁剪、有界合并、不静默丢失 | P0 | 初始全屏；单节点变化只覆盖其矩形；溢出合并而非丢弃。0003 |
| FR-07 | Surface 事务：begin / flush / end / abort；失败可重试 | P0 | 成功 `end` 才确认 damage；失败后 damage 保留。0003 |
| FR-08 | `needs_redraw` / Persistent vs Transient 语义 | P0 | 内容丢失或 Transient 有 damage → 全屏重绘；无 damage 的帧不 flush。0003 |
| FR-09 | 软件渲染：填充、描边、文本、clip；物理像素格式 | P0 | RGB565 / RGB565Swapped / RGB888 / RGBA8888；bitmap 文本。0002 |
| FR-10 | 文本 v0：单行 ASCII 位图测量与光栅 | P0 | 8x8 cell、整数倍 scale；无整形、wrap、CJK。0002 |
| FR-11 | Bevy 集成：Plugin、Schedule 驱动、Resource/状态适配 | P1 | `bevy_embedded_ui` 是唯一的 Bevy 依赖入口；共享 core 不依赖 Bevy。0004 |
| FR-12 | 声明式 builder + ECS 句柄 API | P1 | 常规应用不手写大量 Entity/Component；同时保留 ECS 可控路径。0004 |
| FR-13 | 绑定/响应式更新（最小 revision 机制） | P1 | 值不变不失效；变更门控；不引入通用 Computed/Effect 图作为 v0 前提。0003–0004 |
| FR-14 | 输入、命中、焦点、基本交互 | P1 | 输入队列有界；先 ensure_layout 再 hit-test；按钮 press/release；Tab 顺序。0005 |
| FR-15 | 首个有状态控件（Slider 或等价）作为验证 | P1 | 通过值变化验证交互→状态→增量更新闭环。0005 |
| FR-16 | 明确的内存预算与错误 | P1 | 节点、深度、绑定、事件、脏区、draw command、文本缓存的配置项与超限错误。0003 已有节点/绑定/damage 上限并记录其余归属；事件 0005；深度/draw command 0006 |
| FR-17 | 诊断与证据：damage/flush/layout 计数、测试快照 | P1 | counters、golden hash、无变化零 flush 的自动断言。0002–0006 |
| FR-18 | ESP32-S3 参数的主机模拟 | P1 | RGB565、有限传输缓冲、局部窗口 flush；不当作实板证据。0006 |
| FR-19 | 后续文字系统（CJK、整形、IME、字形缓存） | P2 | 独立文本里程碑，不阻塞 0001–0005；须有自己的预算与失败语义。 |
| FR-20 | 更多控件、主题、动画、无障碍、Web/GPU 预览 | P2 | 单独 plan，不混入 v0 的退出条件。 |

### 5.1 后续控件方向（不进入 v0 验收）

第一阶段扩展：Checkbox、Slider、Switch、ProgressBar、ScrollView；
第二阶段：TextInput、Dropdown、ListView、TabView、Dialog、Navigation、Table、Chart；
第三阶段：Theme、Animation、Accessibility、Data Binding、Virtualized List。
这些方向来自产品定位；它们需要独立迭代和单独验收，不能用现在的静态 Container/Text/Button 代表完成。

---

## 6. 非功能需求

| 编号 | 需求 |
| --- | --- |
| NFR-01 | `embedded_ui_core`、`embedded_ui_render` 是 `#![no_std]` + alloc；不依赖 `std`、Bevy、`bevy_ui`、`bevy_render`、`wgpu`、线程或 OS 服务 |
| NFR-02 | 依赖方向单向：core ← render ← widgets ← bevy 集成；Core 必须能在没有 Bevy 的环境单独工作 |
| NFR-03 | 任何可无限增长的数据要有明确容量与错误；不能静默丢 damage、吞错误或靠 OOM/panic 结束 |
| NFR-04 | 默认单线程、外部驱动。UI Runtime 不拥有主循环；没有事件/定时器/失效时不做工作 |
| NFR-05 | 输出确定：相同输入、相同版本、相同 target 得到相同布局、像素与 flush 计划；不使用墙钟或随机性 |
| NFR-06 | 所有性能/内存结论必须有可复现证据（测试、计数、快照、target 构建）；host 结果不宣称是 MCU 结果 |
| NFR-07 | 默认禁止 unsafe；如确需 unsafe，必须记录安全前提与替代方案；范围缩到最小 |
| NFR-08 | 公开 API 与依赖版本可控：Bevy 0.20.1 / Taffy 0.14 的锁定与升级策略写在架构文档中 |
| NFR-09 | 错误直接说明原因与下一步；容量、布局失败、Surface 失败都有类型化路径 |
| NFR-10 | 用户文档可独立使用：每个 crate 的 README、根 README、STATUS 与计划要保持一致；代码注释不依赖文档才能理解 |

### 6.1 性能与内存度量口径

- `layout_runs`：执行过布局 pass 的次数；不等于耗时。
- `damage_regions` / `flushed_regions`：当前帧实际要绘制与 flush 的矩形数量。
- `flushed_bytes`：按窗口物理像素字节数计算的传输量（当前 `Ui::render` 的统计）。
- 之后计划补充：节点/深度上限、事件队列上限、draw command 上限、分配次数、峰值堆、栈使用、固件大小。
- 任何具体 CPU 时间/内存/帧率数字必须在文字中写明 host/target、构建配置、负载和样本数；当前没有这样的数字，不写。

---

## 7. 体验与 API 需求

### 7.1 两层 API

1. **ECS 组件 API**：Bevy 开发者可以用 Entity/Component、系统、Observer、事件去控制 UI；UI 节点与 ECS 实体通过轻量句柄连接，UI 几何/失效/绘制状态仍由 Runtime 私有持有。
2. **声明式 GUI API**：常规应用通过 builder 描述界面，不要求了解 ECS 的所有细节；它构建在 Runtime 之上，不另造一套世界。

0004 已落地的形状（普通 Rust builder；当前只有 Text/Button/Panel/Container 与
Resource/Component 的 text/fill 绑定，Slider 等仍在后续计划）：

```rust,ignore
app.add_plugins(EmbeddedUiPlugin::new(display)); // 或 deferred(info)+insert_ui_surface(!Send)
let status = app.ui(|ui| {
    ui.root(LayoutStyle::column().padding(Edges::all(12.0)).gap(8.0), |ui| {
        ui.text("Device Status")?;
        ui.button_with_action("Start", ActionId(1))?;
        Ok(())
    })
})?;
app.bind_text_resource::<Settings, _>(status, |s| s.status.clone())?;
app.add_observer(|event: On<UiActionEvent>, mut clicks: ResMut<Clicks>| { /* ... */ });
```

实现原则：

- 先做 builder（普通 Rust 函数），不先把宏 DSL 当 v0 的入口；
- `on_action` 以语义 action/事件队列表达；Core 不存通用 `Arc<dyn Fn>` 闭包；
- UI 句柄可以被应用系统持有；事件（点击、值变化）可由 Bevy 适配层转成事件/Observer；
- 不从其它框架照抄 API；借鉴 vut 的「组件即构造树」和 mirui 的「按模型读取建立依赖」思想。

### 7.2 用户可见的失败路径

- 容量满、无根、布局失败、未知节点、错误 widget 类型 → 明确错误，不能 panic；
- Surface `begin/flush/end` 失败 → 不确认当前 damage，不显示「已刷新」成功；
- 文本/测量溢出（后续有界文本）→ 保留上一个有效值并报告错误，不画错；
- 不支持的特性（CJK、输入法等）→ 文档明确标注未实现，不以占位行为冒充。

---

## 8. 范围与优先级摘要

| 阶段 | 主题 | 主要交付 |
| --- | --- | --- |
| 0001 | 契约与可行性 | 决策记录、workspace、core 基础、Taffy no_std 适配 |
| 0002 | CPU 垂直切片 | 软件渲染、基本 widget、快照与 golden |
| 0003 | 增量运行时 | layout/paint 失效、damage、Surface 事务、重试语义；**已完成（本切片）** |
| 0004 | Bevy 集成 + 声明式 API | `bevy_embedded_ui` 插件、调度、句柄、builder |
| 0005 | 输入 / 焦点 / 交互 | 事件队列、hit-test、focus、Button 交互、首个状态控件 |
| 0006 | 嵌入式加固 / 首板 | 全套预算、ESP32-S3 模拟、实板 gate |
| 之后 | 文本、更多 widget、主题、动画、a11y… | 独立 plan，不阻塞 v0 |

依赖顺序：`0001 → 0002 → 0003 → 0004 → 0005 → 0006`。详细依赖图与每个阶段的退出条件见
[plans/README.md](plans/README.md)。

---

## 9. v0 发布判定

只有同时满足以下条件，才把 v0 标为完成：

- [ ] v0 功能需求（FR-01 至 FR-18 中标记为 P0/P1 的当前范围）有对应实现与测试；
- [ ] 0001–0006 的退出条件在 `docs/plans` 中逐项满足并链接证据；
- [ ] Core 的 `no_std + alloc` 目标编译持续通过；
- [ ] 同一 view 在桌面预览与 ESP32-S3 参数模拟上产生一致的布局/像素/局部 flush 结果；
- [ ] 无变化帧零布局、零绘制、零 flush；单值变化只覆盖必要区域；
- [ ] 失败/重试/内容丢失/transient 的语义有测试；
- [ ] 明确记录未验证项（尤其真实硬件、性能、内存）；
- [ ] 文档与实现一致，且没有把未来能力写成已支持。

---

## 10. 术语

| 术语 | 含义 |
| --- | --- |
| **UI Runtime** | 管理 UI 树、绑定、布局、失效、焦点、绘制计划与 Surface 交互的运行时 |
| **Retained UI** | 节点长期存在，由状态变化触发机制更新，不是每帧重建整棵树 |
| **Invalidation** | 「某些 UI 属性需要重新计算」的声明（Layout 或 Paint） |
| **Damage** | 需要重绘的逻辑/物理矩形集合，包含旧位置与新位置 |
| **Flush** | 把物理像素区域提交到 Surface / display 的动作 |
| **Surface** | 显示输出的契约：begin/flush/end/abort、持久性与内容丢失报告 |
| **Presenter / Target** | 当前实现中的 `FrameBuffer` 绘制目标和由 Runtime 控制的 `render` 流程 |
| **Binding** | 应用状态到 UI 属性的声明式关联，带 revision/相等门控 |
| **Host** / **mcu-sim** | 主机预览端 / 用嵌入式参数但运行在主机上的模拟显示端 |
| **Bevy 集成层** | `bevy_embedded_ui`：插件、调度、句柄、输入/时间适配；不产生第二套 ECS |

---

## 11. 变更记录

- 2026-12-18：初版。根据已接受的调研报告与决策记录 0001 建立产品边界、v0 目标、FR/NFR 与验收原则；与当前 0001–0002 实现、0003 进行中的状态保持一致。
- 2026-12-18：0003 完成其清单（绑定/revision、v0 clip 规则、结构与溢出测试、`UiLimits` 归属决定），状态同步为 0001–0003 完成；未实现的预算与 clip 能力在 [STATUS](STATUS.md) 明确列出。
- 2026-12-18：0004 完成其清单（Bevy 0.20.1 adapter、SystemSet 顺序、Changed 绑定、UiNodeRef 生命周期、UiBuilder/app.ui、action 路径、共享 view + desktop/mcu-sim 宿主与 parity 测试），状态同步为 0001–0004 完成；输入/focus 与预算/实板仍分别属于 0005/0006，详见 [STATUS](STATUS.md)。
- 2026-12-18：0005 完成其清单（`UiEvent`/有界队列/`UiLimits::max_events`、ensure_layout 前置 hit-test、pointer capture、焦点与 Tab/方向键/Enter/Space、`Click`/`ValueChanged`、Button 状态与 Slider、`bevy_input` 适配（`UiSet::Input`）、`examples/interactive` 21 步 headless 示例与 RGB888/RGB565 parity、headless 测试），状态同步为 0001–0005 完成；预算/实板仍属于 0006，输入范围（无 CJK/IME、无手势/多点、无显式 tab index、无 a11y、无窗口光标集成）在 [STATUS](STATUS.md) 明确列出。
