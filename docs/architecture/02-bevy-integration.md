# 02 · Bevy 集成边界

本文定义 **Bevy 怎样与 UI Runtime 合作**，并记录 0004/0005 落地的实现契约。0004（Bevy
插件/调度/绑定/句柄）与 0005（`UiSet::Input` 的 `bevy_input` 适配、焦点、滑块交互）已
完成各自清单；硬件/DMA/预算仍是 0006。当前能力边界以 [STATUS](../STATUS.md) 为准。

## 1. 原则

1. **Bevy ECS 是唯一的 ECS**。应用状态用 Resource / Component，调度用 App / Plugin /
   Schedule，输入用 `bevy_input`，时间用 `bevy_time`。UI Runtime 不再造 World、Entity、
   Query 或 Scheduler。
2. **UI 的派生状态仍归 UI Runtime**。树、布局几何、失效、damage、焦点与绘制缓存不变成
   每个节点的 ECS 组件。Bevy 负责「应用发生了什么」，Runtime 负责「这个变化让 UI 的哪一部分
   重新计算」。
3. **Core 不依赖 Bevy**。共享 crate 只认识自己的 `Ui`、`NodeId`、`Surface`、`DrawCommand`；
   `ebevy_integration` 是把它们接进 Bevy 的薄适配层。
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

入口（`crates/ebevy_integration`）：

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

`UiSet` 的 8 个命名阶段（`crates/ebevy_integration/src/plugin.rs`）：

```text
PreUpdate:  UiSet::Input → UiSet::Actions
Update:     用户系统（UiSet::User 是可选标签；普通 Update 系统也在 PostUpdate 之前）
PostUpdate: UiSet::Bind → UiSet::Layout → UiSet::Paint → UiSet::Present → UiSet::Ack
```

- `Input`（PreUpdate）：默认系统 `bevy_input_to_ui`（0005）。它在
  `bevy_input::InputSystems` **之后**、`Actions` 之前运行：把 `KeyboardInput` /
  `MouseButtonInput` / `TouchInput` 归一化为 `UiEvent` 入队，再调用
  `Ui::process_events()`（`ensure_layout` → hit-test → capture/focus → 语义 action）。
  因此输入产生的 `Click`/`ValueChanged` 在同一帧的 `Actions` 被 observer 收到。
  详见 §4.4 与 §4.5。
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
  这个阶段留给需要观察已提交帧的用户系统（0005 没有增加默认系统；一次性输入状态由
  `UiSet::Input` 内部维护，见 §4.5）。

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
- 0005 沿用同一套绑定：输入产生的 `ValueChanged(node, value)` 由 observer/系统更新
  `Resource`（或 `Ui::set_slider_value`），随后 0003 的 revision 相等门控与 0004 的
  `Changed<T>` 适配照常把变化落到文本/填充；输入本身不写绑定表。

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

- Core 的 widget 不保存闭包。Runtime 有 `UiAction::{Click(NodeId), ValueChanged(NodeId, f32)}`、
  不透明每节点 `ActionId`（`Ui::set_action` / builder `button_with_action` /
  `slider_with_action` / `set_action`）和由 `UiLimits::max_events`（默认 32，与输入事件
  队列共用）约束的 FIFO action queue（`Ui::enqueue_action`、`take_actions`、
  `pending_action_count`）。
- Bevy 侧：`UiActionEvent { action, tag }` 是 `Event`，observer 用
  `On<UiActionEvent>` 接收；`UiActionMessage { action, tag }` 是 buffered `Message`，
  system 用 `MessageReader<UiActionMessage>` 读。Actions 阶段按 FIFO drain，重复保留。
- 队列满 → `UiError::Action(ActionError::QueueFull { capacity })`（capacity =
  `max_events`）；stale 节点 enqueue → `TreeError::UnknownNode`；`remove_subtree` 清理
  该子树的标签和已入队动作；dispatch 期间由 observer 再 enqueue 的动作留到下一帧
  （禁止帧内无界循环）。`UiAction`/`UiActionEvent`/`UiActionMessage` 因 `f32` 只派生
  `PartialEq`。
- **输入路径（0005）**：`UiSet::Input` 的 `bevy_input_to_ui` 把 Bevy 消息归一化为
  `UiEvent` 并调用 `Ui::process_events`；`process_events` 的 `ensure_layout` 可能先于
  Layout 阶段跑布局，`UiFrameState::input_layout_ran` 把这次 pass 计入
  `RenderStats::layout_ran`。输入/动作队列满在 `UiStatus` 中记录为
  `Runtime(Input(QueueFull))` / `Runtime(Action(QueueFull))`；Input 阶段的布局失败不重复
  记录（Layout 阶段报 `LayoutFailed`/`layout_error`），事件留在队列里重试。
  `bevy_input` 没有绝对光标位置：宿主用 `AppUiExt::set_ui_pointer_position`（记录逻辑
  光标并入队 move；`clear_ui_pointer_position` 入队 leave）或 `queue_ui_event`；无位置时
  的鼠标按键记 `PointerPositionUnavailable` 并忽略。适配器不依赖 `bevy_window`，不使用
  原始 `MouseMotion` 增量；触摸位置按 UI 逻辑坐标处理。详见 §4.5。

### 4.5 输入适配器与 `UiSet::Input`（0005）

实现：`crates/ebevy_integration/src/input.rs`（`UiPointerState`、`bevy_input_to_ui`）、
`ext.rs`（`set_ui_pointer_position` / `clear_ui_pointer_position` / `queue_ui_event`）。

- **依赖**：`bevy_input = "=0.20.1"`，`default-features = false`，features `keyboard`、
  `mouse`、`touch`；`bevy_math` 仅作为 dev-dependency（测试构造 `Vec2`）。没有
  `bevy_window`/`bevy_winit`/`bevy_render`/`bevy_ui`/`wgpu`；`just deps` 继续守卫。
- **调度**：`bevy_input_to_ui` 在 `UiSet::Input`（PreUpdate），
  `.after(bevy_input::InputSystems)`、链式早于 `UiSet::Actions`。`EmbeddedUiPlugin`
  幂等地 `add_message` 注册 `KeyboardInput`/`MouseButtonInput`/`TouchInput` 并插入
  `UiPointerState`，因此 headless app 不添加 `InputPlugin` 也能直接 `write_message`；
  真实应用应添加 `bevy_input::InputPlugin`，让 `ButtonInput<KeyCode>`（Shift/Ctrl/Alt）
  与其它 input resource 更新。
- **映射**：`KeyboardInput.key_code`（物理键）→ `Key::{Tab, Enter, Space, Escape,
  ArrowLeft/Right/Up/Down}`；`NumpadEnter` 也算 Enter；其余键忽略。modifier 读
  `Option<Res<ButtonInput<KeyCode>>>`（无 `InputPlugin` 时为 `NONE`）。`TouchInput`
  的 Started/Moved/Ended/Canceled → `PointerDown/Move/Up/Cancel`，pointer id =
  `PointerId::touch(touch.id)`；位置按 UI 逻辑坐标处理。`MouseButtonInput` 只处理
  `MouseButton::Left`，位置来自 `UiPointerState`。
- **光标位置**：`bevy_input` 没有绝对光标事件（Bevy 0.20 的 `bevy_window::CursorMoved`
  才是）；本适配器不依赖它。宿主在收到窗口光标移动时调用
  `AppUiExt::set_ui_pointer_position(LogicalPoint)`：写入 `UiPointerState` 并入队一次
  主 pointer move（更新 hover）；`clear_ui_pointer_position` 清位置并入队 pointer leave。
  也可以用 `queue_ui_event(UiEvent)` 送完整事件（含自定义缩放/坐标）。没有已记录位置时
  收到鼠标按键：记 `UiBridgeError::PointerPositionUnavailable` 并忽略。原始
  `MouseMotion` 是未过滤物理增量，不用于光标定位。
- **错误与报告**：`enqueue_event`/`process_events` 的 `Input(QueueFull)`、
  `Action(QueueFull)` 等错误记入 `UiStatus::errors()`（`Runtime(...)`）；`process_events`
  的 `Layout` 失败不重复记录（Layout 阶段报 `LayoutFailed`/`layout_error`），事件保留在
  队列中等待重试。`UiSet::Input` 里的 `ensure_layout` 可能先跑布局；
  `UiFrameState::input_layout_ran` 在 Present 时 OR 进 `RenderStats::layout_ran`。
- **`AppUiExt` 0005 方法**：`set_ui_pointer_position(LogicalPoint)`、
  `clear_ui_pointer_position()`、`queue_ui_event(UiEvent)`。`queue_ui_event` 只入队，
  在下一个 `App::update()` 的 Input 阶段处理；`set_ui_pointer_position` 同时入队 move。
- **测试**：`crates/ebevy_integration/tests/input.rs`（9 个）覆盖：鼠标点击在
  Input→Actions→observer→Bind→Paint 同一 `App::update()` 生效且只 damage 局部；
  Tab/Arrow/Enter/Space；鼠标 hover/press/drag/release 与 capture 配对；touch 别名与
  pointer id；`InputPlugin` 的 Shift+Tab；布局失败不派发、事件保留、重建后补发且
  `layout_ran` 报告 Input 阶段 pass；事件/action 队列满写 `UiStatus`；无光标位置的
  鼠标按键报错并忽略。

## 5. 两层对外 API

### 5.1 ECS 组件 API（Bevy 开发者）

- `UiNodeRef`/`UiHandle` 小句柄组件连接 entity 与 Runtime 节点；`UiRuntime` resource 提供
  直接访问（`set_text`、`set_fill`、`remove_subtree`、`sync` 等）；`AppUiExt` 提供
  `bind_*`、`unbind_ui`、`enqueue_ui_action`、`spawn_ui_node`，以及 0005 的
  `set_ui_pointer_position`、`clear_ui_pointer_position`、`queue_ui_event`。
- 不把每个样式/几何属性镜像成组件；需要精确控制或与其它 Bevy 系统深度结合时用 runtime
  setter 或显式绑定。
- Headless world 里可直接查询 `Res<UiRuntime>` 的 bounds/damage/layout_runs 与
  `Res<UiStatus>` 的 present 结果、错误日志。

### 5.2 声明式 GUI API（常规应用）

- `UiBuilder`（在 `ebevy_widgets`，host 无关）是普通 Rust parent-stack builder：
  `root`、`column`、`row`、`container`、`panel`、`text`、`heading`、`muted`、`button`、
  `button_with_action`、`slider`、`slider_with_action`、`set_disabled`、`set_action`、
  `bind_text`、`bind_fill`；返回 `NodeId`。没有 proc macro。
- `AppUiExt::ui(|ui: &mut UiBuilder| -> Result<R, UiError>) -> Result<R, UiBridgeError>`
  立即在调用线程用 `Ui` resource 构建并返回 closure 的 `R`（可放句柄 struct）。children
  closure 失败会回滚该子树；`app.ui` 失败且调用前没有 root 时移除新 root。失败返回
  `UiBridgeError::Runtime(UiErrorKind::...)`，不 panic。
- 事件使用语义 action；不把闭包塞进 Core；以后如有真实需求再做宏。

### 5.3 示例中的共享 view

共享 view 在 `examples/ebevy_shared_view`（`ebevy_shared_view::dashboard_view`，`no_std`，不依赖
Bevy/host）。它只调用 builder 并返回 `DashboardView`（9 个 `NodeId` 的句柄 struct）；
`DashboardState::{INITIAL, UPDATED}` 与文本/fill 常量也是共享的。

```
dashboard_view(&mut UiBuilder)        // 共享：只调用 builder
  ├─ desktop host (examples/ebevy_dashboard): RGB888 FrameBuffer + SnapshotSurface -> PPM
  ├─ mcu-sim host (examples/ebevy_mcu_sim):  240x240 RGB565 + Rgb565Surface -> PPM + raw RGB565
  └─ headless Bevy test:               EmbeddedUiPlugin + bind_text_resource/bind_fill_resource
```

host 只选择目标/表面、绑定方式（Bevy `Changed<Resource>` vs 0003 revision 表）和显示方式，
不复制布局、样式或文本。`examples/ebevy_dashboard/tests/host_parity.rs` 在相同 240×240、scale 1 下
比较两宿主：逻辑 bounds 完全相同、damage 计划与 flush 区域完全相同；像素在 RGB565
量化意义下相同（唯一合法差异是 3 字节 RGB888 vs 2 字节 RGB565 的编码）。`ebevy_integration`
的 `tests/ebevy_shared_view.rs` 用同一个 `dashboard_view` 跑 headless Bevy 的
action → observer → Resource → 局部重绘。

0005 在同一 crate 增加 `settings_view`（`SettingsView` 12 个 `NodeId`：Apply/Reset 按钮、
全宽 Slider、禁用 Lock 与状态/值文本；action tag 11–14）。`examples/ebevy_interactive` 用
`InteractiveSession<S: Surface>` + `run_demo` 的 21 步脚本驱动它（Tab、方向键、Enter、
Space、鼠标拖动、禁用控件、Shift+Tab、Escape），打印每步 actions/damage/flush/layout/
focus/hover/capture/state 并写 PPM 快照；`tests/parity.rs` 在 240×240 上比较 RGB888 与
RGB565 两种宿主：逐步 actions/damage/flush 数/layout/输入与宿主状态一致、累计 flush
区域一致、最终像素在 5-6-5 量化意义下一致。`ebevy_integration/tests/input.rs` 用同一
`settings_view` 跑 headless Bevy 对应流程。

## 6. 与 `no_std` / MCU 的关系

- Core/Render/Widgets 的 `no_std + alloc` 已在 `riscv32imac-unknown-none-elf` 编译通过；
  0004 的 `ebevy_shared_view` 也通过同一目标编译检查（compile check，不是运行结果）。
- 0004/0005 的 Bevy 层是 **host-only std crate**：`ebevy_integration` 使用 `std`、
  `bevy_app`/`bevy_ecs`/`bevy_input`（`default-features = false`）与共享 crate，不在
  riscv32 上检查、更不声称能运行。Bevy 0.20.1 的这些 crate 源码按 no_std 组织（可用
  alloc），但这不等于完整 Bevy 集成可在裸机运行；把 Bevy 层放上板是 0006+ 的独立事项。
- 无论 Bevy 是否上板，Core 的独立路径一直可编译：这是「可裁剪」与「不依赖第二套 ECS」的硬约束。
- `ebevy_integration` 不依赖 `bevy_ui`/`bevy_render`/`bevy_winit`/`wgpu`；`just deps` 用
  `cargo tree` 守卫，并检查共享 crate/host 无 Bevy。若桌面宿主未来使用 Bevy 渲染/窗口，
  也只能在显式 feature/独立计划中（0004 不做）。

## 7. 版本、调度和升级

- 固定 **Bevy 0.20.1**：`bevy_app = "=0.20.1"`、`bevy_ecs = "=0.20.1"`、
  `bevy_input = "=0.20.1"`（`default-features = false`，features `keyboard`、`mouse`、
  `touch`）；`bevy_math` 仅 dev-dependency。没有 `bevy_time` 依赖（动画仍属后续计划）。
- Bevy 升级是独立变更：先跑 core 的契约测试，再升级适配层（`cargo test -p
  ebevy_integration`），再 `just check`；不允许在杂项改动里跟随 `Cargo.lock` 漂移。
- 不能将 `Schedule` 的隐式顺序当保证；`UiSet` 的链式排序由
  `named_system_sets_run_in_the_documented_order` 固定。
- 未来的 GPU/桌面原生 Bevy 后端只能在「共享同一套 UI 语义」前提下引入；若会形成两条语义，
  必须先写决策记录。

## 8. 当前状态与未决问题

**0004 与 0005 已落地**：`ebevy_integration` 完成 Bevy 集成与输入适配；实现边界与证据见
[0004 plan](../plans/0004-bevy-integration.md)、[0005 plan](../plans/0005-input-focus.md)
与 [STATUS](../STATUS.md)。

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
  计数、值相等 0003 判定；0005 的滑块/按钮输入经由 Resource 更新继续使用它。见 §4.2。

0005 计划中列出的未决问题也已落定（细节见 §4.5、§5.3 与 0005 plan）：

- **事件坐标与缩放**：`UiEvent` 始终携带逻辑 `LogicalPoint`；宿主负责物理→逻辑换算。
  Bevy 适配器不从 `bevy_input` 猜光标位置：窗口宿主转发逻辑光标（
  `set_ui_pointer_position`）或完整 `UiEvent`；触摸位置按 UI 逻辑坐标处理；运行时不再
  乘 `scale`。scale=2 的换算语义在 core 测试中固定，Bevy 测试在 scale 1。
- **冒泡/捕获模型**：v0 不做通用冒泡；hit-test 选 topmost 交互控件，非交互后代路由到
  最近可交互祖先；disabled 控件吸收按下；单 pointer capture 按 `PointerId` 配对。
- **显式 tab index**：v0 不做；tab order = 树先序（paint 顺序）。
- **首个状态控件**：Slider（`SliderSpec`）；带 pointer drag、键盘步进、边界、disabled、
  `ValueChanged`、局部 damage。`Click` 与 `ValueChanged` 都走 0004 的 action 路径。

仍未做（属于后续计划，不是 0004/0005 的未决实现项）：

- **真实窗口/光标集成**：没有 `bevy_window`/`bevy_winit`；窗口宿主需转发逻辑光标；
  无 window focus-lost 自动清输入（宿主可 `clear_ui_pointer_position`）；无真实触屏/
  DPI 验证；无多点/手势/滚轮/右键语义。
- **Bevy 窗口/GPU 纹理上传、真实显示驱动、SPI/DMA/transfer budget、ESP32-S3 模拟与实板、
  树深/draw-command 上限、分配/耗时测量 → 0006+**。
- **Bevy 层上裸机**：未尝试；只做了 host 构建与共享 crate/ebevy_shared_view 的 riscv32 编译检查。
- 无 CJK/IME/文本输入、a11y、动画；祖先 clip 仍不在 v0（hit-test 与 paint 都只按视口
  裁剪；溢出子控件可命中）；详见 [0005 plan](../plans/0005-input-focus.md) 的未验证项。

相关：[PRD](../PRD.md) · [六个契约](01-contracts.md) · [渲染/内存/文本](03-rendering-memory-text.md) ·
[0004 plan](../plans/0004-bevy-integration.md) · [STATUS](../STATUS.md)
