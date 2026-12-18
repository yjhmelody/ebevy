# 02 · Bevy 集成边界

本文定义 **Bevy 怎样与 UI Runtime 合作**，不定义具体实现细节。目标 crate
`bevy_embedded_ui` 尚未创建（0004）；本文件是它的设计契约，而不是当前能力宣称。

## 1. 原则

1. **Bevy ECS 是唯一的 ECS**。应用状态用 Resource / Component，调度用 App / Plugin /
   Schedule，输入用 `bevy_input`，时间用 `bevy_time`。UI Runtime 不再造 World、Entity、
   Query 或 Scheduler。
2. **UI 的派生状态仍归 UI Runtime**。树、布局几何、失效、damage、焦点与绘制缓存不变成
   每个节点的 ECS 组件。Bevy 负责「应用发生了什么」，Runtime 负责「这个变化让 UI 的哪一部分
   重新计算」。
3. **Core 不依赖 Bevy**。共享 crate 只认识自己的 `Ui`、`NodeId`、`Surface`、`DrawCommand`；
   `bevy_embedded_ui` 是把它们接进 Bevy 的薄适配层。
4. **不把 `bevy_ui` / `bevy_ui_render` / `bevy_render` 当成默认 UI 运行时或嵌入式渲染路径**。
   桌面预览与 MCU 模拟走同一个软件渲染器与同一份 UI 定义；桌面原生 Bevy UI 风格不是 v0 的目标。
   Bevy 0.20.1 的 UI API 与默认渲染 feature 已拆开，但 `bevy_ui` 仍是 std 栈；完整论证见
   [决策 0002](../decisions/0002-bevy-ui-boundary.md)。
5. **友好的 builder 与 ECS 组件 API 并存**，但 builder 不取代 ECS，而是构建 Runtime 的树，
   并允许应用通过句柄或声明式绑定控制它。

## 2. 为什么不把 UI 节点全做成 Bevy Entity

VUT 展示了「`Widget::spawn` 直接写入 Bevy 层级」的流畅体验；这适合桌面 Bevy UI，但不适合
我们的嵌入式目标：

- 真正绘制依赖 `bevy_ui`/`bevy_ui_render`/`bevy_render`，不能在 MCU 上用；
- 节点的布局缓存、脏区、焦点和绘制状态天然是 UI Runtime 的密集数据结构，不是 ECS 的
  archetype 访问模式；
- 将「每帧都可能变的几何、失效」做成组件会带来不必要的变更检测、查询和生命周期工作；
- 还需要一套软件渲染器，届时 `bevy_ui` 与 Runtime 会变成两套语义。

同样，不引入 mirui 式的第二套 ECS：那会要求使用者在两个 World、两套 Entity 和两套事件
之间转换，偏离 Bevy 生态定位。v0 采用「**Bevy 应用层 + 独立 Runtime 树 + 薄句柄**」。

### 2.1 关于 Bevy 0.20.1 的 UI 拆分（事实校正）

- `bevy_ui` 0.20.1 **不再直接依赖 `bevy_render`**；顶层 `bevy` 有 `ui_api`（`bevy_ui` 等）
  与 `ui_bevy_render`（再加 `bevy_render` / `bevy_core_pipeline` / `bevy_ui_render`）两组 feature。
  所以「`bevy_ui` 一定等于 GPU/完整渲染栈」的说法不准确。
- 但 `bevy_ui` 仍依赖 `bevy_text`、`bevy_sprite`、`bevy_asset`、`bevy_window`、`bevy_input`、
  `accesskit`、`parley`、`swash`、`taffy(std)` 等，且没有 `no_std` 入口。它不是 MCU core，
  也没有我们的跨端保留树/damage/局部 flush 语义。
- `bevy_ui_render` 依赖 `bevy_render`、`bevy_ui`、`bevy_text`，消费 `bevy_ui` 的节点/提取数据；
  它不是可接受任意 `DrawCommand` 的通用 GPU 后端。

结论：**桌面-only、愿意接受另一种语义的 Bevy 原生模式可以是独立方向；本项目的默认跨端
路径不采用它。** 我们不重写 ECS/App/窗口，也不重写 Taffy；只拥有必须跨端一致的 UI Runtime
（详见 [决策 0002](../decisions/0002-bevy-ui-boundary.md)）。

## 3. 所有权与交互

| 关注点 | Bevy 侧 | UI Runtime 侧 |
| --- | --- | --- |
| 业务数据（温度、配置、路由） | `Resource` / `Component` | 只通过绑定读取 |
| 应用系统、Plugin、调度 | `App` / `Schedule` / `SystemSet` | 被外部驱动，不拥有主循环 |
| 输入 | `bevy_input` 事件 | 归一化成 `UiEvent`、焦点、命中 |
| 时间 | `bevy_time`（后续动画使用） | 仅在显式传入时使用；v0 不依赖墙钟 |
| UI 结构/样式/几何/失效 | 不复制 | `UiTree`、`LayoutStyle`、`DirtyRegions`、`DrawCommand` |
| 节点 ↔ 实体关联 | `UiNodeRef(NodeId)` 一类小句柄组件 | 持有 `NodeId`（generation 校验） |
| 绘制目标/显示 | 可选宿主资源 | `FrameBuffer`、`Surface` 契约 |

**规则**：Bevy 组件只存应用状态和小句柄；Runtime 的 `NodeId` 不被当作 `Entity` 使用。
改变应用状态不会自动让布局失效；必须有绑定或显式 setter 将变化送入 Runtime。

## 4. 计划中的插件与调度

0004 要提供的入口（名称/泛型最终由实现决定）：

```
app.add_plugins(EmbeddedUiPlugin::new(display));
app.ui(|ui| {
    ui.column().padding(12).gap(8).children(|ui| {
        ui.text("Device Status");
        ui.button("Start").on_action(Action::Start);
    });
});
```

### 4.1 调度顺序契约

必须能表达以下先后关系，而不是依赖用户随意 `.before/.after`：

```
输入采集 → 用户系统修改状态 → 绑定/失效同步 → ensure_layout → paint → present → 确认 damage
```

实现建议：

- 使用 `SystemSet` 标出命名的阶段（例如 `UiSet::Input`、`UiSet::Bind`、`UiSet::Layout`、
  `UiSet::Paint`、`UiSet::Present`），并把 UI 绘制放在用户 `Update` 之后（如 `PostUpdate`
  或等价顺序）。**精确的 setName 由 0004 plan 确定**。
- 绑定求值只在用户系统之后、布局之前运行，且只读变化的源；
- `ensure_layout` 是布局的唯一入口：布局失败时不得派发空间输入或提交 damage；
- paint/present 只在有 damage、`needs_redraw` 或 transient 需要时工作；
- UI 的 `Ui`、`FrameBuffer`、`Surface` 可以存为 Resource；如果某个平台的 Surface 是 `!Send`
  （裸硬件句柄），应使用 Bevy 的非 Send 资源 / exclusive 路径，而不是让 Core 的 Surface trait
  强制 `Send`。Core 当前不要求在 trait 上加 `Send`。

### 4.2 绑定：利用 Bevy 变化检测，但不把它当布局依赖

- 第一版用 `Changed<Resource>` / `Changed<Component>` 或显式 dirty Set 判断「值变了」；
- 绑定表记录 `(NodeId, property, source, last_revision)`；值未变不发出 invalidation；
- 变化后由 Runtime 决定失效范围：文本/测量 → Layout + Paint；颜色 → Paint；
- ECS change 只是输入信号，不能直接等价为「所有祖先/子节点布局脏」；
- 不要求 v0 引入 Bevy 全量响应式图；typed Signal 组件、`OnChange` 之类可以作为后续糖。

### 4.3 句柄与生命周期

- 对外句柄（例如 `UiNodeRef(NodeId)`）是小型组件；它不复制节点的几何/样式。
- 句柄不拥有节点。谁创建/删除节点、以及 `Entity` despawn 是否连带删除 UI 节点，必须在 0004
  中明确并测试；不能靠「NodeId 可能失效」的偶然行为。
- 节点删除由 Runtime 的 generation 规则保护；UI 树的所有变更走 Runtime API，不通过 ECS
  archetype 直接写节点字段。
- 句柄的生成与回收必须可回放、可测；不允许隐式在线程间共享可变 UI 状态。

### 4.4 事件与 action

- Core 的 widget 不保存任意闭包；它发出语义动作，例如 `Click(node)`、`ValueChanged(node, value)`，
  进入有界队列。
- Bevy 适配层读出队列，转成 Bevy 事件/Observer/Trigger（使用 Bevy 0.20.1 的相应 API），
  应用可以注册系统或 observer 处理。
- 一帧内事件的顺序、重复与消费规则必须可测；队列满时返回/记录类型化错误，不能丢事件
  而不报告。
- 输入、焦点、动作是 0005 的工作；本文件只锁定「Core 不存闭包、跨层用语义事件」的方向。

## 5. 两层对外 API

### 5.1 ECS 组件 API（Bevy 开发者）

适合需要精确控制、查询、与其它 Bevy 系统深度结合的应用。方向：

- 小句柄组件（如 `UiNodeRef(NodeId)`、`UiRoot`）连接实体与 Runtime；
- 应用系统通过 `ResMut<Ui>` / 句柄调用 `set_text`/`set_fill` 或设置绑定；
- 之后可增加更细的组件/观察者，但**不**把每个样式/几何属性都镜像成组件；
- API 必须要能直接访问/调试 UI 节点（测试用 headless world）。

### 5.2 声明式 GUI API（常规应用）

- 以普通 Rust builder 为第一版入口（不是 proc-macro DSL）；
- `app.ui(|ui| { ... })` 在启动时构建 Runtime 树；返回或保存节点 handle 供应用更新；
- 事件使用语义 action，不把闭包塞进 Core；
- 以后如有真实需求再做宏；不复制 mirui 的 `#[compose]`/`#[model]` 系统，也不复制 VUT 的
  proc-macro 机制。

### 5.3 示例中的共享 view

目标是把「view 函数」放在普通 crate 中，由不同 host 使用：

```
dashboard_view(&mut ui, &mut bindings)   // 共享：只调用 builder / 设置绑定
  ├─ desktop host: 软件渲染到窗口/纹理或 headless 快照
  └─ mcu-sim host: RGB565 framebuffer + 模拟显示刷新
```

host 只选择目标/表面和显示方式，不允许复制布局、样式或事件语义。0004/0006 的验收会以这条
约束为准。

## 6. 与 `no_std` / MCU 的关系

- 目前 Core/Render/Widgets 的 `no_std + alloc` 已在 `riscv32imac-unknown-none-elf` 编译通过
  （compile check，不是运行结果）。
- Bevy 0.20.1 的 `bevy_app` / `bevy_ecs` 源码本身按 `no_std` 组织（可用 alloc），但这不等于
  「完整 Bevy 集成可在目标上运行」。0004 先做 host；把 Bevy 层放到裸机是单独的、需要验证的
  0006+ 事项。
- 无论 Bevy 是否上板，Core 的独立路径必须一直保持可编译：这是对「可裁剪」和「不依赖第二套
  ECS」的硬约束。
- `bevy_embedded_ui` 的依赖需要避免 `bevy_ui`, `bevy_render`, `wgpu` 等默认特性；若桌面宿主
  使用 Bevy 的渲染/窗口，也只在显式 feature 中。

## 7. 版本、调度和升级

- 固定 **Bevy 0.20.1**，并在 `bevy_embedded_ui` 的 Cargo feature 中最小化依赖。
- Bevy 升级是独立变更：先跑 core 的契约测试，再升级适配层；不允许在杂项改动里跟随
  `Cargo.lock` 漂移。
- 不能将 `Schedule` 的隐式顺序当保证；0004 要把所需的顺序写成命名 SystemSet 并有测试验证。
- 未来的 GPU/桌面原生 Bevy 后端只能在「共享同一套 UI 语义」前提下引入；若会形成两条语义，
  必须先写决策记录。

## 8. 当前状态与未决问题

- `bevy_embedded_ui` **尚未创建**；`Ui` 目前由宿主直接驱动（`Ui::sync`/`Ui::render`）。
- 未决：`Entity` 与 `UiNodeRef` 的生命周期归属（删除策略）、非 Send Surface 的存放方式、
  builder closure 的启动时机、绑定 API 的具体名称。这些在 0004 plan 里落成工作包和测试，不在
  架构规范里虚拟出 API。

相关：[PRD](../PRD.md) · [六个契约](01-contracts.md) · [渲染/内存/文本](03-rendering-memory-text.md) ·
[0004 plan](../plans/0004-bevy-integration.md)
