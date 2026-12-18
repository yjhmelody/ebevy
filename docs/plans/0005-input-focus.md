---
title: "0005 · 输入、焦点与交互"
status: complete
depends_on: ["0004"]
unlocks: ["0006"]
updated: "2026-12-18"
---

# 0005 · 输入、焦点与交互

## 目标

让 UI 真正可操作：平台事件归一化为 `UiEvent`，按最新布局做 hit-test，驱动焦点与 pointer
capture，产生语义 action；Button/至少一个状态控件能通过交互改变应用状态，并走 0003 的增量
damage/Surface 路径。

输入语义属于 UI Runtime（不依赖 Bevy 或某个窗口库）；Bevy 只是输入事件的一个来源。

## 依赖与解锁

- **依赖**：0004（Bevy 适配层、`UiHandle`/事件出口）与 0003（damage/绑定/重试状态机）。
- **解锁**：0006（首板验收需要在真实输入形式下检查）。

## 工作包

### A. 归一化输入与队列

- [x] `UiEvent`：pointer move/down/up、touch 起点/移动/结束（作为 pointer 别名）、
      key down/up；坐标明确是逻辑像素，宿主负责物理到逻辑的转换。
- [x] 有界事件队列（`UiLimits::max_events`，超限 `InputError::QueueFull`，不丢而不报）；
      连续 pointer move 合并且不改变 down/up 的次序。
- [x] 输入是外部驱动（`enqueue_event`/`process_events`/`dispatch_event`，Bevy 适配器也是
      外部驱动者）；Core 不轮询窗口、不使用墙钟、不阻塞。
- [x] Bevy 输入适配：`bevy_input` 0.20.1 的 `KeyboardInput`/`MouseButtonInput`/`TouchInput`
      在 `UiSet::Input` 归一化进队列并处理。

### B. Hit test 与事件路由

- [x] 命中前保证 `ensure_layout()` 成功；失败一帧不派发任何输入（事件保留，可重试）。
- [x] 仅可见链上的交互控件参与；topmost 按逆向绘制顺序（后画的子节点优先，非交互后代
      路由到最近的可交互祖先）；disabled 控件吸收按下但不响应。
- [x] pointer capture：按下命中的节点捕获后续 move/up（按 `PointerId` 配对）；按钮只在
      节点内释放才 Click；离开/取消/删除/隐藏/禁用有确定语义（不 Click）。
- [x] 事件路由与 disabled 规则落地（见下）；v0 不做通用冒泡，只有「最近可交互祖先」。
- [x] 输入处理只产生 Paint 失效（hover/pressed/focus/slider 值），进入同一帧 settle；
      `process_events` 单次 FIFO、不重入、不产生新事件，无事件→失效循环。

### C. 焦点与键盘导航

- [x] 可聚焦节点：可见链上的、未禁用的 Button/Slider；tab order = 树先序（= paint 顺序）。
      明确不做显式 tab index（v0 记录为后续）。
- [x] Tab / Shift+Tab 顺序并回绕；方向键空间导航（gap 评分，详见下）；焦点环只在节点
      自身 bounds 内绘制，是纯 Paint 失效。
- [x] Enter/Space 激活 Button；焦点丢失/节点删除/隐藏/禁用后明确 fallback 为 `None`，
      下一次 Tab/Shift+Tab 从首/尾重新开始；不悬空。
- [x] 焦点管理与 hit-test 共用缓存几何（`tree.bounds`）；方向导航/焦点切换不触发布局。
- [x] 键盘/焦点行为有确定性 headless 测试（不依赖窗口）。

### D. Action 与基础控件

- [x] 语义 action：`Click(node)`、`ValueChanged(node, value)`；有界队列（`max_events`）到
      Bevy 事件/Observer；Core 不存通用闭包。
- [x] Button 的 hover/pressed/disabled/focus 外观与状态（由运行时交互状态派生），
      所有状态变化只发 Paint 失效（无布局）。
- [x] **Slider** 完整走通：输入 → 值更新 → 宿主绑定/处理 → `ValueChanged` → 局部 damage/
      flush；没有全屏伤害。
- [x] Slider 支持 pointer 拖动（含点击定位、拖出边界后 clamp）、键盘步进、边界约束、禁用；
      另提供 `set_slider_value`（程序化写入，clamp/snap、无 action）。

### E. 测试、示例与文档

- [x] 测试：点击命中/未命中、点在控件外、pointer capture、clip 外不命中、disabled 不响应、
      Tab 顺序、焦点删除 fallback、事件坐标/逻辑 scaling、队列满错误；另含方向导航、
      Enter/Space、焦点环纯 Paint、Slider 拖动/键盘/边界/禁用/ValueChanged/局部 damage、
      Bevy 输入适配、布局失败重试、action 队列满。
- [x] 可交互的 headless Bevy 测试（`crates/ebevy_integration/tests/input.rs`，9 个）与
      可运行 headless 示例（`examples/ebevy_interactive`，21 步脚本 + 快照 + stats）。
- [x] README/STATUS/architecture 更新；输入/焦点模块分配、容量与未验证项写清楚。

## 退出条件

- [x] 在无窗口 App 中注入 pointer/key 事件后，命中节点收到正确 action；未命中节点不触发。
      （`ebevy_integration/tests/input.rs`：鼠标/键盘/触摸 → `Click`/`ValueChanged`；
      `ebevy_widgets/tests/input.rs`：命中/未命中/控件外/视口外。）
- [x] `ensure_layout` 在命中前生效；布局失败不派发空间事件（有测试）。
      （`hit_test_ensures_layout_before_using_geometry`、
      `a_layout_failure_blocks_spatial_dispatch_and_keeps_events_for_retry`、
      Bevy `layout_failure_blocks_spatial_dispatch_and_queued_events_apply_after_rebuild`。）
- [x] Tab/Shift+Tab、方向导航、Enter/Space 激活有测试；焦点在节点删除后不悬空。
      （`ebevy_widgets/tests/focus.rs` 5 个；Bevy 键盘流与 InputPlugin Shift 测试。）
- [x] pointer capture 保证按下与释放配对；滑出/释放/取消行为可预测。
      （`press_captures_and_release_inside_activates_but_release_outside_cancels`、
      `pointer_leave_and_cancel_cancel_capture_without_click`、
      `pointers_do_not_cross_talk_while_a_capture_is_active`、
      `deleting_a_control_clears_focus_hover_and_capture_and_later_events_are_noops`；
      Bevy 鼠标/触摸配对测试。）
- [x] 一个状态控件（Slider）展示 interaction → value → 局部 damage/flush 闭环；值改变
      不导致全屏伤害。（`ebevy_widgets/tests/slider.rs`；`examples/ebevy_interactive`
      的 21 步日志与 `tests/demo.rs` 的逐像素 damage 覆盖断言。）
- [x] 事件队列、action 队列、绑定表等容量有上限与错误；没有隐式无限增长。
      （`UiLimits { max_nodes, max_bindings, max_events }`；`ACTION_QUEUE_CAPACITY` 已移除。）
- [x] Core 仍 `no_std + alloc`，不依赖 Bevy；Bevy 适配只在 `ebevy_integration`。
      （`just no-std` 对 core/render/widgets/ebevy_shared_view 的 riscv32 编译检查通过；
      `just deps` 证明共享 crate/host 无 Bevy。）
- [x] `just check`/STATUS/计划状态更新为 complete；未实现/未测试的项不冒称（见下）。

## 验证命令（目标）

```bash
cargo test --workspace
cargo test -p ebevy_widgets --test input
cargo test -p ebevy_widgets --test focus
cargo test -p ebevy_widgets --test slider
cargo test -p ebevy_integration --test input
cargo test -p ebevy_interactive
cargo run -p ebevy_interactive        # 或 just interactive-demo
just check
```

`cargo test --workspace` 覆盖全部新测试；`just check` 还运行 fmt-check、clippy、全部
workspace 测试、`no-std`（riscv32imac-unknown-none-elf 对共享 crate 与 ebevy_shared_view 的
编译检查）以及 `deps` 依赖边界检查。

## 实现中落定的设计点

### A. 事件与队列

- 输入层在 `ebevy_widgets::input`（`no_std + alloc`）：
  `UiEvent::{PointerMove, PointerDown, PointerUp, PointerCancel, PointerLeave, KeyDown, KeyUp}`。
  位置是 core 的 `LogicalPoint`（逻辑像素，左上原点，半开区间语义）。宿主负责把物理窗口
  像素换算为 UI 逻辑坐标；运行时不再乘 `scale`。`LogicalPoint`/`LogicalRect::contains`
  在 `ebevy_core::geometry`。
- 触摸是 pointer 别名：`UiEvent::touch_start/move/end/cancel(id, ...)` 生成普通 pointer 事件，
  `PointerId::touch(id) = id + 1`，鼠标是 `PointerId::MOUSE = 0`，不会互相捕获。v0 不做
  多点/手势；一次只有一个 capture，其他 pointer 的 down 被忽略。
- `Key`：Tab、Enter、Space、Escape、四个方向键；`KeyModifiers { shift, ctrl, alt }`（只有
  Shift 改变行为）。`repeat` 在 `KeyDown` 上：Tab/Enter/Space/方向导航忽略 repeat，
  Slider 的 Left/Right 步进接受 repeat。
- 容量：`UiLimits::max_events`（默认 32）**同时**约束输入事件队列与语义 action 队列；
  0004 的固定 `ACTION_QUEUE_CAPACITY = 16` 已删除。输入超限是
  `UiError::Input(InputError::QueueFull { capacity })`，action 超限是
  `UiError::Action(ActionError::QueueFull { capacity })`；都不会静默丢弃。
- 合并：`enqueue_event` 只把「队列末尾且同一 pointer」的连续 `PointerMove` 合并为最新样本；
  跨 down/up/cancel/leave/key 不合并，不改变顺序。队列满时（非可合并）返回错误且队列不变。
- 外部驱动 API：`Ui::enqueue_event`、`Ui::process_events`（FIFO，返回 `InputReport`）、
  `Ui::dispatch_event`（= enqueue + process）、`pending_events`/`pending_event_count`/
  `clear_events`。`InputReport` 含 `events/layout_ran/actions_emitted/focus/hover/capture`。
- `process_events` 先 `ensure_layout()`（= `sync()`，只在 layout-dirty 时跑布局，并把已有
  paint/full 失效落成 damage）。布局失败：返回 `UiError::Layout`，**不消费任何事件、不派发、
  不改变输入状态**，事件留在队列里可重试。事件逐条处理；若某事件要发 action 时 action 队列
  已满：该事件已被消费（输入状态一致，如 capture 已释放），action 不入队，返回
  `UiError::Action(QueueFull)`，剩余事件留在队列。
- 输入处理不重入、不产生新事件；由输入导致的 hover/pressed/focus/slider 值失效只标 Paint，
  在下一次 `sync`（同一帧的 settle）进入 damage；空闲下一帧零工作。

### B. Hit test / 路由 / capture

- 命中前一律 `ensure_layout`；`hit_test` 与 `process_events` 都保证这一点。
- 命中规则（与 v0 paint 语义对齐，文档见 `01-contracts.md` 与 `ui.rs` 的 `hit_test`）：
  - 点必须在逻辑视口内（半开区间）；视口外永远 miss；**没有祖先 clip**：溢出父节点的
    子控件在自身 bounds 内照样被绘制、照样可命中；
  - 隐藏节点跳过整棵子树（包括隐藏祖先下的后代）；根到节点整条链都必须可见；
  - 只有交互控件（Button/Slider）是命中候选，**包括 disabled**；disabled 控件是 topmost
    时吸收按下（不落到下层、不改变焦点/capture/值、不产生 action）；非交互的
    container/text 不遮挡下层控件；
  - topmost = 逆向 paint 顺序：后画的子节点优先于先画的兄弟与父节点；非交互后代命中时
    路由到最近的可交互祖先；v0 交互控件不含交互子节点，因此没有通用冒泡阶段。
- capture 是单个 `Option<Capture { pointer, node }>`：
  - 主按键在可交互节点上 down → 该 pointer 捕获该节点；同时 pointer focus 该节点、
    显示 pressed；pointer down 在空白处会清除焦点与 hover；
  - 按下期间 move 只路由给捕获节点（其他 pointer 忽略）：Button 仅在指针位于自身 bounds
    内时显示 pressed；Slider 拖出边界仍继续（clamp 到 min/max）；
  - Button 在节点内（且视口内）up → `Click(node)`；移出后 up → 取消，不 Click；Slider
    在 down/move 时更新值，up 只结束 capture（不重复发 action）；
  - `PointerLeave` / `PointerCancel`：结束 capture、清 pressed、清 hover，不 Click；
    Slider 保留最后一次值；
  - 没有 capture 的 up 不触发任何东西；down/up 必须按 `PointerId` 配对；
  - 删除节点（或其祖先）/隐藏/禁用会调用 `reconcile_interaction_state`：清除悬空的
    focus/hover/capture/pressed，之后的 up 是 no-op；禁用时 capture 被取消且不 Click；
  - hover = 无 capture 时最近一次 move 的 topmost **enabled** 交互控件；disabled 不 hover；
    移出/离开/取消/禁用/删除会清 hover 并只重画受影响的旧/新节点。
- 失效仅 Paint：hover/pressed/focus/capture 视觉变化只 `mark_paint_dirty` 相关节点，不触发布局。

### C. 焦点

- 可聚焦 = 可见链上、未禁用的 Button 或 Slider；tab order = 树先序（paint 顺序），不需要
  额外状态或 tab-index 表。显式 tab index 不在 v0（已记录）。
- Tab 从 `None` 到首个，Shift+Tab 从 `None` 到末尾；两者回绕；跳过 disabled 与隐藏子树；
  没有可聚焦节点时清空焦点并返回 `None`。Tab 的 repeat 被忽略。
- 方向键：从 `None` 时聚焦首个；候选必须在请求方向的半平面内（贴边算在前方）；评分 =
  主轴 gap + 2 × 另一轴 gap（区间投影重叠时 gap 为 0），最小者胜，平手按 tab order；
  不 wrap。这样全宽 Slider 可以经上下方向键到达（其 x 区间覆盖按钮），而窄按钮
  不会被跳过 Slider 的远处按钮抢走。方向导航只读 `tree.bounds` 缓存，不重新布局。
- Slider 聚焦时消费 Left/Right 做步进（含 repeat）；Up/Down 仍做焦点导航。Button 聚焦时
  四向都导航。Escape 清焦点。
- Enter/Space（非 repeat）在聚焦的 Button 上触发 `Click(node)` 并显示 pressed 直到 keyup；
  repeat 不重复触发；聚焦 Slider 或无焦点时无动作。焦点切换会释放 keyboard pressed。
- 焦点 fallback：删除焦点节点/祖先、隐藏、禁用都会把焦点清为 `None`（不悬空、不隐式转移）；
  下一次 Tab/Shift+Tab 从首/尾重新开始。`focus_node` 对未知 id 返回 `TreeError::UnknownNode`，
  对非可聚焦节点返回 `UiError::Focus(FocusError::NotFocusable)`。
- 焦点环画在节点自身 bounds 内（2px 逻辑宽，按 scale 取整；Button/Slider 的配色在 theme：
  `focus_ring`），只标记旧/新焦点节点 Paint 失效；hover/pressed 同样纯 Paint。

### D. Action / 控件

- `UiAction::{Click(NodeId), ValueChanged(NodeId, f32)}`；`UiAction`/`UiActionEvent`/
  `UiActionMessage` 现在只有 `PartialEq`（`ValueChanged` 携带 `f32`，不再有 `Eq`）。
  `remove_subtree` 清理队列与 tag；Bevy 路径与 0004 相同（Actions 阶段 drain → Observer
  `UiActionEvent` + buffered `UiActionMessage`，tag 随 action 传递）。
- Button：`disabled: bool` 在 widget 数据里；hover/pressed/disabled/focus 外观由运行时状态
  派生到 paint（不复制到 ECS，不存闭包）：普通=基础 fill，hover 向白混合 14%，pressed 向黑
  混合 22%，disabled 向背景混合 62% 且文字用 `disabled_text`；focus ring 覆盖在最上层。
  `set_disabled(node, bool)` 仅 Button/Slider 可用（其他返回 `WrongWidget`）。
- Slider：`SliderSpec { min, max, value, step }` + `SliderWidget`。
  - 校验：`min/max/step` 必须有限、`step > 0`、`max > min`、value 有限，否则
    `UiError::Slider(SliderError::InvalidRange/NonFiniteValue)` 且不新增节点；
  - 值始终 clamp 到 `[min, max]` 并 snap 到从 `min` 起算的最近 step；键盘步进越过边界时
    clamp 到边界（max 总能到达，即使 `(max-min)` 不是 step 整数倍）；
  - `slider_value(node)` / `set_slider_value(node, value)`（clamp/snap、返回是否改变、只发
    Paint、不发 `ValueChanged`；非有限值返回 `SliderError::NonFiniteValue`）；
  - 指针：用与绘制相同的 10px knob 几何把逻辑 x 映射为值（轨道两端各内缩半个 knob）；
    press 立即点击定位；move 拖动；越界 clamp 并持续 capture；值改变才发
    `ValueChanged`；up 不发第二次；
  - 键盘：Left/Right ±step（repeat 允许）；Up/Down 导航焦点；
  - 禁用：不 hover、不可聚焦、不响应指针/键盘/capture，外观 disabled；
  - 外观：track/fill/knob + focus ring 全部在节点自身 bounds 内；只标该节点 Paint。
- `UiBuilder` 新增 `slider`、`slider_with_action`、`set_disabled`；`Ui` 新增 `slider`、
  `slider_styled`、`slider_value`、`set_slider_value`、`set_disabled`、`is_disabled`、
  `set_visible`（隐藏时清交互状态）、`focus_*`、`hit_test`、`ensure_layout`、事件 API。

### E. Bevy 适配（仅 `ebevy_integration`，host-only std）

- 新依赖：`bevy_input = "=0.20.1"`，`default-features = false`，features `keyboard`、
  `mouse`、`touch`；`bevy_math` 仅 dev-dependency（测试构造 `Vec2`）。仍未引入
  `bevy_window`/`bevy_winit`/`bevy_render`/`bevy_ui`/`wgpu`；`just deps` 继续守卫。
- `UiSet::Input`（PreUpdate）现在有默认系统 `bevy_input_to_ui`，排在
  `bevy_input::InputSystems` 之后、`UiSet::Actions` 之前：
  - `KeyboardInput` → KeyDown/KeyUp（按物理 `KeyCode` 映射 Tab/Enter/NumpadEnter/Space/
    Escape/方向键；modifier 来自 `Option<Res<ButtonInput<KeyCode>>>`，加 `InputPlugin` 时
    在 `InputSystems` 之后读到本帧 Shift 状态）；
  - `TouchInput` → pointer alias（Started/Moved/Ended/Canceled，pointer id = touch id+1）；
  - `MouseButtonInput` 的左键 → 在追踪的指针位置 down/up（其他按钮忽略）。
- **光标位置来源**：`bevy_input` 没有绝对光标事件（Bevy 0.20 在 `bevy_window::CursorMoved`）。
  本适配器不依赖 `bevy_window`；窗口宿主用
  `AppUiExt::set_ui_pointer_position(LogicalPoint)` 转发「已换算到 UI 逻辑坐标的光标位置」
  （同时入队一次 pointer move 以更新 hover），或用 `AppUiExt::queue_ui_event(UiEvent)` 送
  完整事件。`clear_ui_pointer_position` 入队 pointer leave。没有已知位置时收到鼠标按键，
  记 `UiBridgeError::PointerPositionUnavailable` 并忽略（不猜坐标）。原始 `MouseMotion`
  是物理增量，不用于光标定位。
- 触摸坐标按 UI 逻辑坐标处理（和所有 `UiEvent` 一致）；Surface/窗口逻辑空间不等时由宿主
  转换后送 `queue_ui_event`，文档已写明。
- 新资源 `UiPointerState`（`set`/`position`/`clear`）；`AppUiExt` 新方法
  `set_ui_pointer_position`、`clear_ui_pointer_position`、`queue_ui_event`。
- 错误可观测：新 `UiErrorKind::{Input, Focus, Slider}` 与
  `UiBridgeError::PointerPositionUnavailable`；输入/动作队列满在 `UiStatus::errors()` 中
  作为 `Runtime(Input/Action(QueueFull))` 记录。`process_events` 的 Layout 失败不重复记录
  （Layout 阶段会报 `LayoutFailed`/`layout_error`），事件保留等待重试。
- 帧报告：`UiSet::Input` 的 `ensure_layout` 可能先于 Layout 阶段跑布局；
  `UiFrameState::input_layout_ran` 把这次布局计入 `RenderStats::layout_ran`（与 Layout 阶段
  OR），避免 `Input` 消费掉布局后报告 false。
- 输入/焦点/滑块状态全部在 `UiRuntime`（没有新 ECS 组件）；`UiPointerState` 只是宿主光标
  位置缓存。

### F. 示例与共享 view

- `examples/ebevy_shared_view` 新增 `settings_view` / `SettingsView`（12 个 NodeId）：Settings/
  Audio 标题、Volume 面板（caption + `50%` 文本 + 全宽 Slider）、Apply/Reset 行、禁用 Lock +
  状态文本行；action tag：Apply=11、Reset=12、Volume=13、Lock=14；120/320×240 都适配。
- `examples/ebevy_interactive`：`InteractiveSession<S: Surface>`（共享 view + 0003 文本绑定 +
  action→宿主状态处理 + render），`run_demo` / `run_demo_observed` 21 步确定性脚本：
  initial → Tab → ArrowRight×2 → Tab → Enter/释放 → Tab → Space/释放 → hover/press/drag 75/
  release → disabled Lock 移动/按下/释放 → Tab → Shift+Tab → Escape → idle。
  每一步打印 actions、damage、flush 数/字节、layout_ran、layout_runs、focus/hover/capture、
  volume/status；`cargo run -p ebevy_interactive`（`just interactive-demo`）写 4 张 PPM 快照。
  `tests/demo.rs` 校验每步像素变化都在该步 damage 内、停用/空闲步零变化、确定性、焦点环/
  knob 像素；`tests/parity.rs` 在 240×240 上对比 RGB888 desktop 与 RGB565 mcu-sim：每步
  actions/damage/flush 数/layout 状态/输入状态/宿主状态一致，累计 flush 区域一致，最终像素
  在 5-6-5 量化意义下一致。既有 dashboard/mcu-sim 示例保持通过。

## 测试与证据（本机，2026-12-18）

| 测试位置 | 数量 | 覆盖 |
| --- | --- | --- |
| `ebevy_widgets/tests/input.rs` | 14 | 命中/未命中/视口外、capture 配对与移出取消、多 pointer 隔离、touch 别名、leave/cancel、hover 纯 Paint + 空闲、disabled、删除/隐藏 fallback、溢出子控件(与 paint 一致)、ensure_layout 先于 hit（含 pending layout）、布局失败保留事件并重试、队列上限/合并/顺序、scale 2 逻辑坐标与物理 damage、Bevy 侧对应项另见下 |
| `ebevy_widgets/tests/focus.rs` | 5 | tab/Shift+Tab 回绕与跳过 disabled/hidden（事件与 API）、方向导航（gap 评分/禁用/边界/ensure layout）、Enter/Space/重复/Escape、删除/隐藏/禁用 fallback 与错误、焦点环纯 Paint 且只 damage 旧新节点、焦点与 hit 共用缓存几何 |
| `ebevy_widgets/tests/slider.rs` | 8 | 拖动（点击定位/拖出 clamp/step snap/只发一次 ValueChanged/只 damage 自己）、键盘步进与边界/repeat、程序化写入 clamp/snap 无 action、禁用（不可聚焦/capture 取消/外观）、方向导航与 Slider 消费 Left/Right、Button hover/pressed/disabled/focus 视觉纯 Paint、builder 与非法 spec 不建节点 |
| `ebevy_integration/tests/input.rs` | 8 | 鼠标点击在 Input→Actions 同帧生效并更新绑定状态（局部 damage）、键盘 Tab/Arrow/Enter/Space 全流程、鼠标 hover/press/drag/release 与 capture、touch 别名与 pointer id、InputPlugin Shift+Tab、布局失败保留事件/重建后补发并报告 Input 阶段布局、事件/action 队列满写入 UiStatus、无光标位置时 mouse 报错忽略 |
| `examples/ebevy_interactive/tests/demo.rs` | 2 | 21 步完整日志断言、逐像素变化 ⊆ 该步 damage、停用/空闲零变化、确定性两次运行逐字节一致、焦点环/knob/标签像素语义 |
| `examples/ebevy_interactive/tests/parity.rs` | 1 | 240×240 RGB888 vs RGB565 的 21 步 actions/damage/flush 数/layout/输入/宿主状态、bounds、累计 flush 区域、最终量化像素 |
| `examples/ebevy_shared_view/tests/settings.rs` | 3 | settings view 在 240/320 适配、控件/action/初始值/focus order、重复 root 报错 |
| 既有测试 | — | 0001–0004 全部保持通过（core 17、render 8、widgets 其余 40 + 5 doctest、bevy 其余 43、dashboard parity 1、shared-view dashboard 3） |

`cargo test --workspace` 通过。`just check`（fmt-check、clippy `-D warnings`、workspace tests、
`no-std` riscv32 编译检查、`deps`）通过。测试计数见 [STATUS](../STATUS.md)。

## 未验证 / 明确不在本计划

- 无 CJK/IME/复制粘贴/文本选择；无手势识别、滚轮、惯性、多点触控（第二 pointer 的 down 在
  capture 期间被忽略，取消/离开语义只覆盖单 pointer）；无右键/中键语义。
- 无无障碍语义树/读屏/高对比主题；无完整动画/过渡；无圆角/阴影。
- **无祖先 clip**（0003 的 v0 规则不变）：溢出子控件仍被绘制且在父 bounds 外可命中；
  因此「clip 外不命中」在 v0 指**视口外**不命中，不是祖先外不命中；祖先/滚动 clip 是
  0009/0011 的工作，届时 hit-test 必须与 paint/damage 一起改。
- 显式 tab index、焦点组/焦点陷阱、焦点记忆与空间导航的完整算法不在 v0；方向导航是
  「最近 gap」启发式，不是 W3C 空间导航的严格算法。
- 未做 `bevy_window`/`bevy_winit` 集成：没有打开真实窗口；鼠标光标位置必须由宿主转发
  （`set_ui_pointer_position`）或改送 `UiEvent`；`MouseMotion` 不驱动光标；无 window
  focus lost/离开窗口的自动事件（宿主可送 `clear_ui_pointer_position` 或 pointer leave）。
  触摸坐标按逻辑坐标处理是适配器的约定，未在真实触屏/窗口缩放下验证。
- `UiEvent` 的物理→逻辑换算、DPI 与窗口缩放在 core 侧只以 scale=2 的单测固定；Bevy 适配
  测试均为 scale 1。未在真实窗口/设备上验证。
- 没有 CSP/ESP32-S3 运行或真实输入外设；riscv32 只是共享 crate 的编译检查（Bevy 层 host
  only，不在该 target 检查）。没有实板、SPI/DMA、时序或分配峰值测量。
- Slider 仅水平、单值、线性映射；没有 tick 标签、双向 range、拖动惯性、动画；没有
  Slider 值绑定（宿主在 action 中读取/写入值）；没有通用 `ValueChanged` 去抖或合并。
- 布局失败路径在 Bevy 中：Input 的 `ensure_layout` 失败时不消耗事件、不派发；事件会在
  树恢复后的下一帧补发（`layout_failure_..._rebuild` 测试）。若期间持续输入，事件队列
  会按 `max_events` 报 `QueueFull`（类型化记录），不会无限增长。

## 不在本计划

- 中文文本输入、IME、复制粘贴、文本选择（T1 / TextInput）；
- 手势识别、滚动手势/惯性（W1/W2 之后）；
- 无障碍语义树（A1）；
- 完整动画/过渡（H1）；
- 真实 ESP32 输入外设与实板；
- 鼠标悬停/触摸多点等全部平台特性（最小 pointer/key 先）。
