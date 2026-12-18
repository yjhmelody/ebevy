---
title: "0003 · 增量运行时"
status: complete
depends_on: ["0002"]
unlocks: ["0004", "0005"]
updated: "2026-12-18"
---

# 0003 · 增量运行时

## 目标

把「一次改动」和「要重画多少」之间的账算清楚：Layout 与 Paint 分开失效，旧/新几何都进入
damage，有界地合并区域，失败保留待重试，成功 `Surface::end` 才确认。再加一个最小的
binding/revision 路径，让应用状态变化可以声明式地进入同一套失效规则。

完成本计划后，0004 才能把 Runtime 接进 Bevy；0005 才能在此之上做输入/focus。

## 依赖与解锁

- 依赖：0002 的静态软件帧、布局/测量与 Surface 骨架。
- 解锁：0004（Bevy 集成）、0005（输入/焦点；0005 的事件处理也遵循这里的状态机）。

## 已完成的工作包

- [x] **失效分层**：`set_fill` 只 mark Paint，不触发 layout；`set_text` 先比较内容，
      改变则更新测量并 mark Paint；测量改变才令 layout_dirty。
- [x] **旧 ∪ 新 damage**：`LayoutChange` 记录 old/new bounds；`Ui::sync` 将其并集转为
      damage；`PhysicalRect::from_logical` 负责取整与裁剪。
- [x] **有界 DirtyRegions**：`DirtyRegions<N>` 固定数组；满时合并（重叠/邻接/最少面积），
      不丢区域；core 单元测试覆盖合并与满容量。
- [x] **Presenter 语义**：`Ui::render` 处理 `needs_redraw`、`Persistence::Transient`、begin →
      paint_damage → flush → end → ack；任一失败保留 damage。`begin` 失败时事务未开始：
      直接返回 `UiError::Surface`，不 paint/flush/end，也**不调用 `abort`**；`begin` 成功后的
      `flush`/`end` 失败才调用 `abort`。
- [x] **统计**：`Ui::layout_runs()`、`RenderStats { layout_ran, damage, flushed_regions,
      flushed_bytes }`；测试能直接断言 damage 集合和「区域外像素不变」。
- [x] **自动化测试**：首帧全屏、等宽文本局部更新、颜色改变不布局、文本测量重排旧/新 bounds、
      flush 失败重试、end 失败重试、`needs_redraw` 全屏、transient 全屏、节点容量错误、
      golden hash（详见 [incremental.rs](../../crates/embedded_ui_widgets/tests/incremental.rs)）。
- [x] **窗口/像素契约**：`PixelWindow` 带 origin/stride/format；`RecordingSurface` 按行复制
      验证 region 约定；失败注入测试。
- [x] [STATUS](../STATUS.md) 在 0003 完成时更新为 `complete`，并明确列出未验证项与后续上限归属。

## 本阶段补齐的工作包

- [x] **最小 Binding/Revision 表**
  - `BindingId`（或等价物）+ 目标节点/属性 + source revision + `last_seen_revision`；
  - 显式 API 能注册/更新一个绑定（应用状态→一个 UI 属性），值相等门控后不失效；
  - 和当前 `set_text`/`set_fill` 的关系写清：显式 setter 是最小路径，绑定只是 source
    revision 的适配，不能另起第二套属性存储；
  - 只做 v0 所需的 `Changed`/revision 语义，不做 Computed/Effect 图；
  - 测试：revision 不变 → 零 damage；revision 变但值相同 → 零 damage；值变 → 正确
    Layout/Paint 失效（文字 vs fill）。
- [x] **Clip 规则落地（v0 决定：只裁 viewport，无祖先 clip）**
  - damage 与 paint 都只把节点矩形按 `PhysicalRect::from_logical` 裁到 viewport；paint 再在
    光栅器内按当前 damage 区域裁剪（`PushClip(region)`）。没有父级/祖先边界裁剪。
  - 约定：**溢出父级的子节点仍按自己的 bounds 绘制并进入 damage，不得静默跳过**。paint 遍历
    即使节点或祖先不与当前 damage 区域相交，也必须继续访问其子节点；之前「祖先不交则整棵
    子树跳过」的行为已修复。
  - 集成测试 `v0_clip_rule_paints_and_damages_overflowing_children`：第二个溢出子节点完全
    位于父 bounds 之外（damage 区域与父不相交），仍被绘制，fill 变化后正确 damage/重绘。
  - 祖先 clip、圆角 clip、滚动 clip 仍不在 v0；由 0009（裁剪模型）与 0011（ScrollView）实现，
    届时 damage 与 paint 共用同一套 clip 几何。根容器必须覆盖 viewport 的既有约束不变。
- [x] **补齐测试**
  - [x] 同值 `set_text`/`set_fill`：`same_value_set_text_and_set_fill_do_no_work`—零 damage、
    不布局、不 begin/flush/end；
  - [x] `begin` 失败：`failed_begin_keeps_damage_without_flush_end_or_abort_and_retries`—返回
    `UiError::Surface`、damage 保留、不 flush/end/abort、目标未被绘制、重试成功才清；
    `failed_flush_keeps_damage_and_retry_acknowledges_it` 同时断言 flush/end 失败均递增
    `aborts`、失败 `end` 不计入成功提交；并断言部分 flush 的 `PixelWindow`
    origin/stride/format、行字节与 `flushed_bytes`（`initial_frame_is_full_then_text_update_is_local`）；
  - [x] 文本测量测试 `text_measure_change_relayouts_and_damages_old_and_new_bounds` 逐像素断言
    old/new 与兄弟 old/new 四个矩形完整包含在 damage 中（不只检查中心点）；
  - [x] 结构变化：`adding_a_node_over_existing_pixels_damages_and_paints_it`（新增节点覆写旧像素）、
    `remove_subtree_clears_descendant_pixels_and_old_ids`（删子树全屏重绘、旧像素与旧 id 失效）、
    `reparent_moves_damage_and_repaints_old_and_new_locations`（旧/新位置 damage 与像素、
    cycle/root 错误不失效）；`reparent_keeps_bindings`（bindings.rs）验证 reparent 保留绑定、
    之后删除新父节点仍释放绑定；
  - [x] `DirtyRegions<8>` 运行时溢出：`dirty_regions_overflow_through_render_loses_no_changed_area`
    （12 个不相邻 fill 变化 → 合并为 8 个区域，逐块断言覆盖、flush 与像素，无丢失）；
  - [x] 布局失败：core 的 `failed_layout_keeps_previous_bounds_and_dirty_state`（NoRoot 不改旧
    bounds、保持 dirty、可重试）与 `layout_failure_is_typed_and_leaves_damage_and_surface_untouched`
    （`Ui::render` 返回 `Layout(NoRoot)`，不 begin/flush/end、不改 damage、重建 root 后恢复）。
  - 新增最小结构 API：`Ui::remove_subtree`（叶或子树；全屏重绘并释放相关绑定）、
    `Ui::reparent`（旧/新 bounds damage + 被移动子树 paint）；`UiTree::append_child` 拒绝把
    当前 root 变成子节点（`TreeError::RootCannotBeChild`）。`compute_layout` 改为两阶段提交：
    引擎计算全部成功后才写回 bounds。
  - 空间输入入口尚不存在（0005）；布局失败时「不派发空间输入」由 0005 的 `ensure_layout` 测试覆盖。
- [x] **Harden 容量与错误的一致性**
  - `UiLimits` 当前字段（公开、带 rustdoc 与默认值）：`max_nodes = 256`、`max_bindings = 64`；
    超限分别返回 `UiError::Tree(TreeError::Capacity(limit))` /
    `UiError::Binding(BindingError::Capacity(limit))`。Damage 容量是编译期常量
    `DirtyRegions<8>`，不放进 `UiLimits`。
  - 失败的结构添加先校验父节点存在，再分配槽位：未知/过期父节点返回
    `TreeError::UnknownNode`，不留下孤儿节点、不消耗节点容量（`failed_add_to_a_stale_parent_does_not_leak_a_node`）。
  - 归属决定（0004 不新增字段、不改签名，只消费现有 `UiLimits`）：
    - **事件 / action 队列上限 → 0005**：输入事件队列在 0005 才出现，届时向 `UiLimits` 增加
      `max_events`，由 0005 定义类型化错误；0004 的 Bevy 适配层只转发并映射错误。
    - **draw command 上限 → 0006**：`max_draw_commands` 作为 `UiLimits` 字段，由 render/paint
      路径执行并返回类型化错误；当前 `DrawList` 仍是无上限 `Vec`，STATUS 明确标为未实现。
    - **树深上限 → 0006**：`max_depth` 字段与 `append_child` 检查；当前只有节点数上限。
    - 文本/字形缓存预算属于文本里程碑（0008），不在 v0。
  - 新增字段会破坏穷举式 struct literal；从 `UiLimits::default()` 出发、用
    `..UiLimits::default()` 覆盖部分字段的写法可跨字段新增保持源码兼容。
  - **0004 更新（2026-12-18）**：0004 没有修改 `UiLimits` 字段；为 Bevy 适配层的语义
    action 路径在 `Ui` 上新增了最小队列（`UiAction::Click`、每节点 `ActionId`、固定
    `ACTION_QUEUE_CAPACITY = 16`、`ActionError::QueueFull`）。它不改现有绑定/事件预算
    字段；0005 做输入/焦点时把容量并入 `UiLimits::max_events`。详见
    [0004 plan](0004-bevy-integration.md) 与 [STATUS](../STATUS.md)。

## 退出条件

- [x] 上述工作包全部完成，且 `cargo fmt --all -- --check`、`cargo clippy --workspace
      --all-targets -- -D warnings`、`cargo test --workspace` 通过。
- [x] 自动化断言覆盖：
  - [x] 初始帧一次全屏 flush；
  - [x] 仅颜色改变：不重新布局，只 flush 该矩形；区域外像素逐字节不变；
  - [x] 文本测量变化：布局运行，damage 覆盖 old ∪ new；
  - [x] 同值写入 / 无变化 tick：零布局、零绘制、零 flush；
  - [x] `begin` 失败：返回错误、damage 保留、不 flush/end/abort、重试成功才清；
  - [x] flush/end 失败：damage 保留，下次成功才清除；
  - [x] `needs_redraw` 全屏并成功清除；
  - [x] transient surface 有 damage 全屏；无 damage 不 flush；
  - [x] 脏区上限溢出：不丢区域（core 单元 + `Ui::render` 运行时集成）。
- [x] Binding/revision 的最小路径有测试，且没有引入第二个 ECS 或通用响应式图。
- [x] [STATUS](../STATUS.md) 更新为 `complete`（未验证项与后续上限归属明确写出）；
      计划状态表同步。
- [x] 文档（PRD/architecture）与 public API 一致；新增公共 API 有 README/示例。

## 实现结果与验证（2026-12-18）

Host: macOS arm64, Rust 1.100.1；`just check` 使用仓库的 `.cache/cargo-home`，裸机检查使用已安装的
`riscv32imac-unknown-none-elf`。这些是编译/自动化测试证据，不是 MCU 或实板证据。

- `cargo fmt --all -- --check` — 通过。
- `cargo clippy --workspace --all-targets -- -D warnings` — 通过。
- `cargo test --workspace` — 通过：core 16、render 8、widgets 集成测试 23（`incremental.rs` 16 +
  `bindings.rs` 7）、4 个 README doctest（core 1、render 1、widgets 2；0003 当时计数）。
- `just check` — 通过：fmt-check、clippy、test、`no-std` 的 4 个
  `cargo check ... --target riscv32imac-unknown-none-elf`。

未验证/留给后续：树深与 draw command 等预算（0006）、事件队列（0005）、元素级布局增量、
分配/栈/耗时测量、实板运行、祖先/滚动 clip（0009/0011）。damage 合并的 overdraw 面积尚未计数。

## 建议实现顺序

1. binding/revision 表 + 同值门控测试（它决定了下一次失效类型）；
2. Clip 语义（先 viewport，再决定祖先 clip 的最小实现）；
3. 结构/同值/溢出测试；
4. `UiLimits` 的字段决定（放在 0006 实现前）；
5. 更新 STATUS 与计划勾选。

## 验证命令

```bash
cargo test -p embedded_ui_core
cargo test -p embedded_ui_render
cargo test -p embedded_ui_widgets
cargo run -p dashboard
just check
```

`cargo run -p dashboard` 当前会打印「temperature update 1 damage region, layouts ran 0」等
统计；它是观测值，不是耗时/内存基准。

## 不在本计划

- Bevy 插件、SystemSet、`Changed<T>` 适配、builder（0004）；
- 输入事件、hit-test、focus、按钮点击（0005）；
- ESP32 模拟与实板（0006）；
- 新增控件（Slider 等）、主题、动画、文本整形/CJK/IME；
- 通用响应式图（Computed/Effect）、异步资源等待、alloc 计数/峰值（后续）；
- 任何性能、内存、帧率的数字宣称。

## 已决问题与剩余风险

- **binding API 形状**：已决定为 `BindingId` 代际表 + `BindingProperty::{Text, Fill}` +
  source revision + `BindingUpdate`；不引入 Computed/Effect 图。细节见 `binding.rs` 与
  `tests/bindings.rs`。
- **clip 模型**：已决定 v0 **不做祖先 clip**；damage 与 paint 都只裁 viewport，溢出子节点按
  自身 bounds 绘制并 damage（见上）。祖先/圆角/滚动 clip 留给 0009/0011；若将来加入，必须
  同时改 damage 与 paint 并补溢出对应用例。
- **溢出覆盖**：合并策略与 `Ui::render` 逃逸路径已有集成测试；但 merge 后 overdraw 面积
  尚未计数，不能仅凭 `damage.len()` 宣称省流量。该测量归 0006。
- **布局失败**：当前 `compute_layout` 唯一可触发的错误是 `NoRoot`；Taffy 的 Engine 错误路径
  没有可注入入口，因此只由两阶段提交在结构上保证不部分写回，未做错误注入测试。空间输入
  失败路径属于 0005。
