# 02 · Bevy 集成边界

本文定义 **Bevy 怎样与 UI Runtime 合作**，并记录 0004 落地的实现契约。0004 已完成其清单；
输入/focus 交互仍是 0005，硬件/DMA/预算仍是 0006。当前能力边界以 [STATUS](../STATUS.md) 为准。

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
| 输入 | `bevy_input` 事件（0005） | 归一化成 `UiEvent`、焦点、命中 |
| 时间 | `bevy_time`（后续动画使用） | 仅在显式传入时使用；v0 不依赖墙钟 |
| UI 结构/样式/几何/失效 | 不复制 | `UiTree`、`LayoutStyle`、`DirtyRegions`、`DrawCommand` |
| 节点 ↔ 实体关联 | `UiNodeRef(NodeId)` 小句柄组件 | 持有 `NodeId`（generation 校验） |
| 绘制目标/显示 | `UiFrameBuffer`（包装 `FrameBuffer`）、非 Send `UiSurface` | `FrameBuffer`、`Surface` 契约 |

**规则**：Bevy 组件只存应用状态和小句柄；Runtime 的 `NodeId` 不被当作 `Entity` 使用。
改变应用状态不会自动让布局失效；必须有绑定或显式 setter 将变化送入 Runtime。

`Ui` 与 `FrameBuffer` 属于共享 crate，不能实现 Bevy 的 `Resource`（共享 crate 不能依赖
Bevy）。adapter 用 `UiRuntime(pub Ui)` / `UiFrameBuffer(pub FrameBuffer)` newtype 包装并
`Deref`/`DerefMut`；Bevy 侧看到的是 `ResMut<UiRuntime>` / `Res<UiFrameBuffer>`。

## 4. 已实现的插件与调度（0004）

入口（`crates/bevy_embedded_ui`）：

```rust,ignore
app.add_plugins(EmbeddedUiPlugin::new(send_surface));   // Send surface 便捷路径
// 或：app.add_plugins(EmbeddedUiPlugin::deferred(info));
//     app.insert_ui_surface(non_send_surface)?;          // !Send Surface

let handles = app.ui(|ui| {
    ui.root(style, |ui| {
        ui.heading("Device Status")?;
        ui.button_with_action("Start", ActionId(1))?;
        Ok(())
    })
})?;
app.bind_text_resource::<State, _>(node, |s| s.text.clone())?;
app.update();
```

### 4.1 调度顺序契约

`UiSet` 的 8 个命名阶段（`crates/bevy_embedded_ui/src/plugin.rs`）：

```text
PreUpdate:  UiSet::Input → UiSet::Actions
Update:     用户系统（UiSet::User 是可选标签；普通 Update 系统也在 PostUpdate 之前）
PostUpdate: UiSet::Bind → UiSet::Layout → UiSet::Paint → UiSet::Present → UiSet::Ack
```

- `Input`（PreUpdate）：**保留给 0005**，默认没有系统。
- `Actions`（PreUpdate）：先用普通 Commands 系统清理 stale `UiNodeRef`，再由 exclusive
  system drain runtime action queue，写 `UiActionMessage` 并立即 trigger `UiActionEvent`。
  因为它在 `Update` 之前运行，observer 对 Resource 的修改可以在同一帧进入 Bind。
- `User`（Update）：可选标签。任意普通 `Update` 系统无需加入集合也保证在 PostUpdate 之前；
  `UiSet::User` 只用于表达意图。
- `Bind`（PostUpdate）：只求值发生变化的 source 的绑定。
- `Layout`（PostUpdate）：`Ui::sync()`，唯一布局入口；失败时 `frame.layout_ok = false`，
  Present 报 `LayoutFailed`，不 begin/paint/flush/ack。
- `Paint`（PostUpdate）：`Ui::begin_paint()` —— 处理 content loss/transient、sync、
  `Surface::begin`、把 damage 画进 `FrameBuffer`。
- `Present`（PostUpdate）：`Ui::present_painted()` —— flush、`Surface::end`，成功后才确认
  damage。
- `Ack`（PostUpdate）：在 Present 之后；damage 的确认已发生在 `present_painted` 里，
  这个阶段留给需要观察已提交帧的用户系统（0005 会用它做一次性输入状态）。

`PreUpdate` 的 `(Input, Actions)` 与 `PostUpdate` 的 `(Bind, Layout, Paint, Present, Ack)`
都用 `configure_sets(...).chain()` 显式排序，不依赖 Bevy 隐式调度，也不要求用户写
`.before/.after`。测试 `named_system_sets_run_in_the_documented_order` 用各阶段之间的
marker 系统和状态断言固定了这个顺序（Input → Actions → Update user → Bind → Layout →
Paint → Present → Ack）。

**Presenter 语义**：`Ui::render` 仍是单调用 Presenter。0004 在 widgets 中把它的两个阶段开放为
`Ui::begin_paint`（返回 `PaintedFrame`）与 `Ui::present_painted`，`render` 就是二者顺序调用；
`begin` 失败发生在任何 paint 之前、不调用 `abort`；`flush`/`end` 失败调用 `abort` 并保留
damage。Paint/Present 两个 SystemSet 直接调用这两个函数，不复制逻辑。`Ui::render` 的所有
0003 重试测试不变通过；`tests/split_present.rs` 固定拆分 API 的同一组语义。

`RenderStats::layout_ran` 在 Bevy 路径由 adapter 合并：Layout 阶段的 `ui.layout_runs()` 增量
OR 进 `present_painted` 返回的 stats（因为 `begin_paint` 里 layout 已不 dirty）。

### 4.2 绑定：利用 Bevy 变化检测，但不把它当布局依赖

实现（`binding.rs`）：

- `AppUiExt::{bind_text_resource, bind_fill_resource, bind_text_component,
  bind_fill_component, unbind_ui}`；每个绑定通过 0003 的 `Ui::bind_text` / `bind_fill`
  取得 `BindingId`，adapter 只保存 `(BindingId, node, 投影闭包)`。
- **按 source 类型分组**：`UiBindings` 按 `TypeId`（component 再按 `(TypeId, Entity)`）存
  投影；第一次为某 source 类型注册绑定时才 `app.add_systems(PostUpdate, eval_...::<T>
  .in_set(UiSet::Bind))`。因此每帧固定成本是「有绑定的 source 类型数」，不是绑定总数；
  变化的 resource 只求值绑定到该 resource 的条目，变化的 component 只求值该 entity 的条目。
- Resource：`Option<Res<T>>` + `Res::is_changed()`；不存在时不 panic，而是 retire 该类型
  的所有绑定并记录 `SourceRemoved`。Component：`Query<(Entity, &T), Changed<T>>`；
  `RemovedComponents<T>`（先于 eval）处理移除/despawn。
- **ECS change 只是输入信号**：adapter 用单调 revision 调 `update_text`/`update_fill`，
  值相等仍由 0003 绑定判定（`BindingUpdate::Unchanged` → 无失效）。文本走 `set_text`
  （总是 paint；测量变化才 layout），fill 走 `set_fill`（只 paint，绝不 layout）。
  adapter 不标记祖先/兄弟，也不从 `Changed<T>` 推导布局节点集合。
- 错误（全部类型化，不 panic）：注册时缺 source → `SourceUnavailable`（不创建绑定）；
  之后 source 消失 → `SourceRemoved`（释放 runtime slot，widget 保留最后值，不 damage）；
  目标节点被删 → 下次 source 变化时 `StaleBinding` 并丢弃条目（或 `unbind_ui` 立即释放）；
  绑定容量满 → `Runtime(Binding(Capacity(..)))`；`UiStatus::errors()` 有界 8 条。
- 0005 不需要重写：输入只要 enqueue `UiAction`；新增 action 种类在 `UiAction` 上扩展。

### 4.3 句柄与生命周期

- `UiNodeRef(pub NodeId)` 是小型 `Component`；`UiHandle` 是它的别名。
  `AppUiExt::spawn_ui_node(node) -> Result<Entity, UiBridgeError>` 生成带 link 的 entity，
  对 stale id 直接返回类型化错误。
- **非拥有、非 RAII**：despawn entity 或移除 `UiNodeRef` 不删除节点、不失效、不 damage、
  不调用 Surface（测试断言 idle 帧、像素不变）。一个节点可以被 0/1/多个 entity 引用。
- **节点删除**只能显式走 Runtime：`Ui::remove_subtree(node)` 按 0003 释放子树绑定/action
  标签并请求一次全屏重绘（已记录语义，不是隐藏副作用）。它不 despawn entity；
  `UiSet::Actions` 的 cleanup（以及 Present 之后 `UiSet::Ack` 再跑一次，覆盖用户 Update 里删节点的情况）
  只移除那些指向已删除节点的 `UiNodeRef` 组件（entity 的其它组件保留）。cleanup 只访问带 `UiNodeRef` 的 entity，不扫描绑定、不改树，
  不产生 damage。下一次 update 不会再有额外工作。
- **直接访问 stale id** 是类型化错误：`TreeError::UnknownNode` / `BindingError::Unknown`；
  adapter 的 action dispatch 对已死节点记录 `StaleAction` 并丢弃，不 dereference。

### 4.4 事件与 action

- Core 的 widget 不保存闭包。Runtime 有 `UiAction::Click(NodeId)`、不透明每节点
  `ActionId`（`Ui::set_action` / builder `button_with_action` / `set_action`）和固定容量
  16 的 FIFO action queue（`Ui::enqueue_action`、`take_actions`、`pending_action_count`）。
- Bevy 侧：`UiActionEvent { action, tag }` 是 `Event`，observer 用
  `On<UiActionEvent>` 接收；`UiActionMessage { action, tag }` 是 buffered `Message`，
  system 用 `MessageReader<UiActionMessage>` 读。Actions 阶段按 FIFO drain，重复保留。
- 队列满 → `UiError::Action(ActionError::QueueFull { capacity: 16 })`；stale 节点 enqueue →
  `TreeError::UnknownNode`；`remove_subtree` 清理该子树的标签和已入队动作；dispatch 期间由
  observer 再 enqueue 的动作留到下一帧（禁止帧内无界循环）。
- **输入/focus/点击交互是 0005**。0004 只提供注册、队列、分发、事件/消息路径和测试；宿主
  或测试显式 enqueue `Click`。0005 的输入适配器在 `UiSet::Input` / `Actions` 阶段把
  `bevy_input` 归一化并 enqueue。

## 5. 两层对外 API

### 5.1 ECS 组件 API（Bevy 开发者）

- `UiNodeRef`/`UiHandle` 小句柄组件连接 entity 与 Runtime 节点；`UiRuntime` resource 提供
  直接访问（`set_text`、`set_fill`、`remove_subtree`、`sync` 等）；`AppUiExt` 提供
  `bind_*`、`unbind_ui`、`enqueue_ui_action`、`spawn_ui_node`。
- 不把每个样式/几何属性镜像成组件；需要精确控制或与其它 Bevy 系统深度结合时用 runtime
  setter 或显式绑定。
- Headless world 里可直接查询 `Res<UiRuntime>` 的 bounds/damage/layout_runs 与
  `Res<UiStatus>` 的 present 结果、错误日志。

### 5.2 声明式 GUI API（常规应用）

- `UiBuilder`（在 `embedded_ui_widgets`，host 无关）是普通 Rust parent-stack builder：
  `root`、`column`、`row`、`container`、`panel`、`text`、`heading`、`muted`、`button`、
  `button_with_action`、`set_action`、`bind_text`、`bind_fill`；返回 `NodeId`。
  没有 proc macro。
- `AppUiExt::ui(|ui: &mut UiBuilder| -> Result<R, UiError>) -> Result<R, UiBridgeError>`
  立即在调用线程用 `Ui` resource 构建并返回 closure 的 `R`（可放句柄 struct）。children
  closure 失败会回滚该子树；`app.ui` 失败且调用前没有 root 时移除新 root。失败返回
  `UiBridgeError::Runtime(UiErrorKind::...)`，不 panic。
- 事件使用语义 action；不把闭包塞进 Core；以后如有真实需求再做宏。

### 5.3 示例中的共享 view

共享 view 在 `examples/shared-view`（`shared_view::dashboard_view`，`no_std`，不依赖
Bevy/host）。它只调用 builder 并返回 `DashboardView`（9 个 `NodeId` 的句柄 struct）；
`DashboardState::{INITIAL, UPDATED}` 与文本/fill 常量也是共享的。

```
dashboard_view(&mut UiBuilder)        // 共享：只调用 builder
  ├─ desktop host (examples/dashboard): RGB888 FrameBuffer + SnapshotSurface -> PPM
  ├─ mcu-sim host (examples/mcu-sim):  240x240 RGB565 + Rgb565Surface -> PPM + raw RGB565
  └─ headless Bevy test:               EmbeddedUiPlugin + bind_text_resource/bind_fill_resource
```

host 只选择目标/表面、绑定方式（Bevy `Changed<Resource>` vs 0003 revision 表）和显示方式，
不复制布局、样式或文本。`examples/dashboard/tests/host_parity.rs` 在相同 240×240、scale 1 下
比较两宿主：逻辑 bounds 完全相同、damage 计划与 flush 区域完全相同；像素在 RGB565
量化意义下相同（唯一合法差异是 3 字节 RGB888 vs 2 字节 RGB565 的编码）。`bevy_embedded_ui`
的 `tests/shared_view.rs` 用同一个 `dashboard_view` 跑 headless Bevy 的
action → observer → Resource → 局部重绘。

## 6. 与 `no_std` / MCU 的关系

- Core/Render/Widgets 的 `no_std + alloc` 已在 `riscv32imac-unknown-none-elf` 编译通过；
  0004 的 `shared_view` 也通过同一目标编译检查（compile check，不是运行结果）。
- 0004 的 Bevy 层是 **host-only std crate**：`bevy_embedded_ui` 使用 `std`、`bevy_app`/
  `bevy_ecs`（`default-features = false`）与共享 crate，不在 riscv32 上检查、更不声称能运行。
  Bevy 0.20.1 的 `bevy_app`/`bevy_ecs` 源码按 no_std 组织（可用 alloc），但这不等于完整
  Bevy 集成可在裸机运行；把 Bevy 层放上板是 0006+ 的独立事项。
- 无论 Bevy 是否上板，Core 的独立路径一直可编译：这是「可裁剪」与「不依赖第二套 ECS」的硬约束。
- `bevy_embedded_ui` 不依赖 `bevy_ui`/`bevy_render`/`bevy_winit`/`wgpu`；`just deps` 用
  `cargo tree` 守卫，并检查共享 crate/host 无 Bevy。若桌面宿主未来使用 Bevy 渲染/窗口，
  也只能在显式 feature/独立计划中（0004 不做）。

## 7. 版本、调度和升级

- 固定 **Bevy 0.20.1**：`bevy_app = "=0.20.1"`、`bevy_ecs = "=0.20.1"`，
  `default-features = false`；当前没有 `bevy_input`/`bevy_time` 依赖（0005 按需加入）。
- Bevy 升级是独立变更：先跑 core 的契约测试，再升级适配层（`cargo test -p
  bevy_embedded_ui`），再 `just check`；不允许在杂项改动里跟随 `Cargo.lock` 漂移。
- 不能将 `Schedule` 的隐式顺序当保证；`UiSet` 的链式排序由
  `named_system_sets_run_in_the_documented_order` 固定。
- 未来的 GPU/桌面原生 Bevy 后端只能在「共享同一套 UI 语义」前提下引入；若会形成两条语义，
  必须先写决策记录。

## 8. 当前状态与未决问题

**0004 已落地**：`bevy_embedded_ui` 存在并完成本阶段；实现边界与证据见
[0004 plan](../plans/0004-bevy-integration.md) 与 [STATUS](../STATUS.md)。

0004 计划中列出的未决问题已在实现里回答（细节见 §4 与 plan 的「实现中落定的设计点」）：

- **`SystemSet` 名称/位置**：`UiSet::{Input, Actions, User, Bind, Layout, Paint, Present,
  Ack}`；PreUpdate `Input→Actions`，PostUpdate `Bind→Layout→Paint→Present→Ack` 显式 chain，
  `User` 在 Update。见 §4.1。
- **builder 入口与生命周期**：`UiBuilder` 在 widgets（host 无关）；`app.ui(|ui| ...)` 借用
  `Ui` resource 立即构建并返回 closure 的 `R`；失败回滚新 root/失败子树。见 §5.2。
- **非 Send Surface**：`UiSurface(Box<dyn Surface>)` 作为 non-send resource，Paint/Present
  用 `NonSendMut<UiSurface>`；`new(Send)` 与 `deferred(info)+insert_ui_surface(!Send)` 两条
  路径，`SurfaceInfo` 不匹配是类型化错误；core `Surface` 不加 `Send`。见 §4/§6。
- **Entity ↔ Node 删除与回收**：`UiNodeRef`（别名 `UiHandle`）非拥有、非 RAII；despawn
  entity 无 UI 影响；节点删除走 `Ui::remove_subtree`，Actions/Ack 阶段只清理 stale link
  组件、不 despawn entity。见 §4.3。
- **`Changed<T>` 适配器形态**：按 source 类型泛型系统 + `UiBindings` registry；资源
  `Option<Res<T>>`/`is_changed`，组件 `Changed<T>`/`RemovedComponents<T>`；revision 单调
  计数、值相等 0003 判定；可直接供 0005 使用。见 §4.2。

仍未做（属于后续计划，不是 0004 的未决实现项）：

- **输入、焦点、hit-test、pointer capture、键盘导航与真实控件交互 → 0005**；
  `UiSet::Input` 目前为空，`Click` 由显式 enqueue 产生。0005 还要把 action 队列容量移入
  `UiLimits::max_events`。
- **Bevy 窗口/GPU 纹理上传、真实显示驱动、SPI/DMA/transfer budget、ESP32-S3 模拟与实板、
  树深/draw-command 上限、分配/耗时测量 → 0006+**。
- **Bevy 层上裸机**：未尝试；只做了 host 构建与共享 crate/shared_view 的 riscv32 编译检查。

相关：[PRD](../PRD.md) · [六个契约](01-contracts.md) · [渲染/内存/文本](03-rendering-memory-text.md) ·
[0004 plan](../plans/0004-bevy-integration.md) · [STATUS](../STATUS.md)
