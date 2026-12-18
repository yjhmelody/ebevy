---
title: "0004 · Bevy 集成与声明式 API"
status: complete
depends_on: ["0003"]
unlocks: ["0005"]
updated: "2026-12-18"
---

# 0004 · Bevy 集成与声明式 API

> 后续状态（2026-12-18）：0005 已完成。`UiSet::Input` 现在包含 `bevy_input` 适配器，
> action 队列容量已移入 `UiLimits::max_events`，`UiAction` 增加了 `ValueChanged`。本文中
> 「输入留给 0005」「固定 16」「Input 为空」等句子描述的是 0004 完成时的边界；当前行为
> 以 [STATUS](../STATUS.md)、[0005 plan](0005-input-focus.md) 与
> [architecture/02](../architecture/02-bevy-integration.md) 为准。

## 目标

在 0003 的增量 Runtime 上增加 `ebevy_integration`：

- 把 `Ui`、目标缓冲和 Surface 接进 Bevy `App` / `World`；
- 用命名 SystemSet 固定「用户状态更新 → 绑定 → 布局 → 绘制 → present」的顺序；
- 提供最小 `Changed<Resource/Component>` 绑定适配与 `UiHandle` 句柄；
- 提供一个普通 Rust 的声明式 builder（不先写宏 DSL），以及能驱动它的 headless Bevy 测试；
- 让同一份 view 代码在 host 预览与 mcu-sim 宿主上工作。

## 依赖与解锁

- **依赖**：0003。必须有可用的 binding/revision 基础、damage/重试语义、明确的 clip 规则。
- **解锁**：0005（输入/focus 需要 Bevy 的输入适配与事件路径）。
- 本计划不依赖 0006；0006 再对内存/硬件参数做加固。

## 工作包

### A. crate 与依赖边界

- [x] 创建 `crates/ebevy_integration`，Cargo.toml 固定 Bevy 0.20.1，只引入本阶段必需的
      `bevy_app` / `bevy_ecs`（`default-features = false`）；不默认引入
      `bevy_ui` / `bevy_render` / `bevy_winit` / `wgpu`。`bevy_input` / `bevy_time` 本阶段
      不需要，未加入。
- [x] 依赖图中，`ebevy_integration` 是唯一依赖 Bevy 的 crate；`ebevy_core` /
      `ebevy_render` / `ebevy_widgets` 未新增 Bevy 依赖；`ebevy_shared_view` 与两个
      plain host 也不依赖 Bevy。
- [x] 在 README/STATUS 记录 Bevy 版本、features 与升级策略；增加依赖边界检查
      （`just deps`，基于 `cargo tree`，并进入 `just check`）。

### B. Plugin / 调度 / 资源

- [x] `EmbeddedUiPlugin`：插入 `UiRuntime(Ui)`、`UiFrameBuffer(FrameBuffer)`、非 Send 的
      `UiSurface`（可 `Send` 的 convenience 构造 / 非 Send 的 deferred 路径）、`UiBindings`、
      `UiStatus`；`Ui`/`FrameBuffer` 是共享 crate 类型，无法直接实现 Bevy `Resource`，用
      `Deref` newtype 包装。
- [x] 用 `SystemSet` 表达并测试顺序：
      `UiSet::Input`（PreUpdate）→ `UiSet::Actions`（PreUpdate）→ user `Update`
      （`UiSet::User` 可选）→ `UiSet::Bind` → `UiSet::Layout` → `UiSet::Paint` →
      `UiSet::Present` → `UiSet::Ack`（PostUpdate，显式 `chain()`）。测试：
      `named_system_sets_run_in_the_documented_order`。
- [x] 处理 `needs_redraw`、`Persistence`、失败保留与重试：不绕过 0003 Presenter；adapter 用
      `Ui::begin_paint` + `Ui::present_painted`（`Ui::render` 的拆分形式，`render` 即二者顺序调用），
      Surface 错误以 `UiStatus::last = Some(PresentOutcome::Failed(..))` +
      有界 `UiStatus::errors()` 报告。
- [x] 无窗口的 Bevy `App::update()` 测试可以构建 UI、布局、软件渲染并断言 flush 结果
      （`tests/pipeline.rs`、`tests/ebevy_shared_view.rs`）。
- [x] 不用 `bevy_ui`、不用 `bevy_render` 作为软件路径的依赖或实现。

### C. 绑定桥与句柄

- [x] 最小绑定 API：`AppUiExt::bind_text_resource` / `bind_fill_resource` /
      `bind_text_component` / `bind_fill_component`；`Changed<Resource>` 用
      `Option<Res<T>>` + `Res::is_changed()`，`Changed<Component>` 用
      `Query<(Entity, &T), Changed<T>>`；写入 0003 的 `update_text` / `update_fill`；
      值没变不产生失效，布局/绘制失效按属性分类。
- [x] 不把 ECS change detection 直接当作布局依赖；不每帧遍历所有绑定：每种有绑定的 source
      类型注册一个泛型系统，只处理该类型（component 还按 entity）的绑定；未变化 source
      的系统直接返回。测试 `only_the_changed_source_is_evaluated`。
- [x] `UiHandle` / `UiNodeRef(NodeId)` 句柄组件：`UiNodeRef` 是小型 `Component`，`UiHandle`
      是它的别名；非 RAII、非拥有。节点/实体生命周期规则与测试在 `tests/handles.rs`：
      despawn entity 不触碰 UI；`remove_subtree` 后 Actions / Ack 阶段清理 stale `UiNodeRef`
      （不 despawn entity、不产生 0003 之外的额外 damage）；stale id 访问是类型化错误。
- [x] 处理非 Send Surface 的存放路径（`UiSurface` 非 Send resource + `NonSendMut` 系统），
      不污染 Core 的 `Surface` trait。
- [x] 错误路径：绑定源移除（`SourceRemoved`）、节点已删除（`StaleBinding` /
      `StaleAction` / `TreeError::UnknownNode`）、容量满（`BindingError::Capacity` /
      `ActionError::QueueFull`）→ 类型化错误/记录，不 panic；`UiStatus::errors()` 有界
      （8 项，丢弃计数）。

### D. 声明式 builder 与 action 路径

- [x] builder（普通 Rust 函数/closures）：`root`、`column`、`row`、`container`、`panel`、
      `text`、`heading`、`muted`、`button`、`button_with_action`；返回 `NodeId`；不引入
      proc-macro DSL。builder 在 `ebevy_widgets::UiBuilder`（host 无关）。
- [x] `app.ui(|| ...)` 入口（`AppUiExt::ui`）：在调用线程构建一棵树并返回 closure 的结果
      （句柄）；错误返回 `UiBridgeError`，失败时回滚本次创建的新 root / 失败子树。
- [x] Core 的语义 action 队列（`UiAction::Click(NodeId)`，固定容量 16）与每节点不透明
      `ActionId`；Bevy 适配层在 Actions 阶段 drain，写成 `UiActionMessage`（`MessageReader`）
      并立即 trigger `UiActionEvent`（`On<UiActionEvent>` observer）；widget 核心不存闭包。
- [x] 至少一个 headless Bevy 示例/测试展示「用户改 Resource → 绑定 → 局部重绘」
      （`tests/ebevy_shared_view.rs`：action → observer → Resource → Changed<Resource> → 局部
      damage；`tests/pipeline.rs` 的资源/组件绑定用例）；完整输入/焦点交互留给 0005。

### E. 共享 view 与两个宿主

- [x] 共享 view 提炼到 `examples/ebevy_shared_view`（`ebevy_shared_view::dashboard_view`），只依赖
      core/render/widgets；`ebevy_dashboard` 与 `ebevy_mcu_sim` 只选择 Surface/目标/显示方式，不复制 view。
- [x] 一个 host 预览：`examples/ebevy_dashboard` 软件渲染到 headless 快照（`SnapshotSurface`
      复制提交像素，输出 PPM）；不打开窗口。
- [x] 一个最小 mcu-sim 宿主：`examples/ebevy_mcu_sim`，240×240 RGB565 目标与
      `Rgb565Surface`（按窗口 flush 到模拟屏幕，输出 PPM + 原始 RGB565）；budget/DMA/实板
      留到 0006。
- [x] 相同 viewport/scale 下，同一 view 在两种宿主上逻辑 bounds、像素和 damage 计划一致；
      自动比对测试 `examples/ebevy_dashboard/tests/host_parity.rs`：bounds 与 damage/flush 计划
      完全相同，RGB565 像素 = RGB888 像素按 5-6-5 量化（唯一合法差异是像素编码）。

### F. 文档与验证

- [x] crate README（`#![doc = include_str!("../README.md")]`）、示例与 Bevy 版本说明；
      `ebevy_shared_view` / `ebevy_mcu_sim` / `ebevy_dashboard` 也有 README。
- [x] `just check` 加入 0004 的新测试（workspace `cargo test`）、`deps` 边界检查与
      `ebevy_shared_view` 的 riscv32 no_std 编译检查；`just demo` / `just mcu-demo` 可复现两个宿主。
- [x] 在 `docs/architecture/02-bevy-integration.md` 的「未决问题」中得到实现答案并回写。

## 退出条件

- [x] `ebevy_integration` 能以最小 Bevy features 构建；依赖检查证明共享 crate 无 Bevy
      （`just deps`：shared/hosts 无 Bevy；adapter 树无 `bevy_ui` / `bevy_render` /
      `bevy_winit` / `wgpu` / `naga`）。
- [x] `App::update()` 驱动的 headless 测试能完成 UI 构建 → 布局 → 绘制 → Surface flush → ack
      （`headless_update_builds_layouts_paints_presents_and_acks`）。
- [x] 用户修改一个 Bevy Resource 后：绑定只处理变化源；颜色/fill 类变化不重新布局；
      同值写入不产生 damage；damage 仅覆盖变化区域（`only_the_changed_source_is_evaluated`、
      `fill_only_resource_change_is_paint_only_and_damages_only_that_node`、
      `same_value_resource_write_produces_no_damage_or_surface_calls`、
      `text_change_is_paint_only_until_the_measured_size_changes`、组件版本
      `component_text_binding_follows_changed_component_and_gates_equal_values`）。
- [x] `UiHandle`/Entity 生命周期规则有测试：despawn/removal 后不 access stale 节点，不留下
      未定义行为或隐蔽全屏副作用（`tests/handles.rs`；节点删除的全屏重绘是 0003 明确记录的
      语义，测试断言仅此一次且无额外发生）。
- [x] 同一 view 在 desktop host 与 mcu-sim 宿主使用同一套 builder；相同 viewport/scale 下
      布局与像素一致（差异来自 Surface 编码并有测试）：
      `desktop_and_ebevy_mcu_sim_agree_on_bounds_damage_and_quantized_pixels`。
- [x] 没有 `bevy_ui`/`bevy_render`/wgpu 进入嵌入式路径；Core 依旧可脱离 Bevy 编译/测试
      （`just check` 的 no_std 目标检查与 workspace 测试）。
- [x] `just check` 通过，STATUS 更新并把 0004 标为 complete；未满足项在 STATUS 的
      「Explicitly not claimed」中明确写出，不提前宣称（0006 才做预算/DMA/实板；0005 才做
      输入/焦点/完整交互）。

## 验证命令（目标）

```bash
cargo test --workspace
cargo tree -p ebevy_integration -e normal --depth 1
just check          # fmt-check + clippy + workspace tests + no_std target checks + deps
just deps           # 依赖边界守卫（cargo tree）
just demo           # desktop 320x240 headless snapshot -> target/ebevy/dashboard/*.ppm
just mcu-demo       # mcu-sim 240x240 RGB565 -> target/ebevy/mcu-sim/*.ppm + *.rgb565
cargo test -p ebevy_dashboard --test host_parity
```

## 明确的非目标

- 不在 0004 做输入/focus/点击交互（0005）：`UiSet::Input` 是保留的空阶段；`Click` 由显式
  `enqueue_ui_action`（测试/宿主）送入，0005 的输入适配器将来在 Input/Actions 阶段送入。
- 不默认打开窗口、不引入 `bevy_winit`；桌面预览是 headless 快照，不是窗口/纹理上传。
- 不做完整主题、动画、滑块、文本输入、中文/IME。
- 不做内存预算测量、ESP32-S3 实板、DMA。
- 不为了 Bevy 方便把 UI 树改成 ECS Component，也不 fork mirui。
- **Bevy 层只做 host**（std crate）；把 Bevy/`bevy_app` 放上裸机是 0006+ 的独立事项。
  `ebevy_integration` 不在 riscv32 上编译；`ebevy_core`/`render`/`widgets`/`ebevy_shared_view`
  的 riscv32 检查是 compile check，不是运行结果。

## 实现中落定的设计点

- **`SystemSet` 名称与位置**：`UiSet::{Input, Actions, User, Bind, Layout, Paint, Present,
  Ack}`。PreUpdate：`Input → Actions`；Update：用户系统（`UiSet::User` 只是可选标签，
  普通 `Update` 系统同样保证在 PostUpdate 之前）；PostUpdate：`Bind → Layout → Paint →
  Present → Ack` 显式 chain。Actions 在 Update 之前执行，所以 observer 对 Resource 的修改
  在同一帧被 Bind 看到；`UiSet::Input` 留空给 0005。`UiSet::Ack` 在 Present 之后，damage
  实际在 `present_painted` 的 `Surface::end` 成功时确认。
- **builder 入口**：builder 位于 `ebevy_widgets::UiBuilder`；`AppUiExt::ui(|ui| ->
  Result<R, UiError>) -> Result<R, UiBridgeError>` 直接借用 `Ui` resource 构建并返回 closure
  的 `R`（宿主可返回句柄结构）。`app.ui` 失败时，若调用前没有 root，则移除本次创建的新 root
  （builder 自身也会回滚失败的 children 子树）。
- **非 Send Surface**：`UiSurface(Box<dyn Surface>)` 作为 Bevy non-send resource；
  `Paint`/`Present` 系统使用 `NonSendMut<UiSurface>`（Bevy 在主线程运行它们）。`Surface`
  trait 没有 `Send`；`EmbeddedUiPlugin::new(surface)` 只在构造器上要求 `Surface + Send`，
  `deferred(info)` + `insert_ui_surface(surface)` 支持任意 `!Send` surface 并校验
  `SurfaceInfo`。`Ui::render` 被拆为 `begin_paint` + `present_painted` 以便有两个命名阶段，
  但两个函数都在 widgets 内，`render` 是它们的顺序组合；`RenderStats::layout_ran` 由
  adapter 把 Layout 阶段的结果与 Paint 结果合并。
- **Entity ↔ Node 删除/回收**：`UiNodeRef(pub NodeId)`（别名 `UiHandle`）是 `Component`，
  非拥有、非 RAII：despawn entity / 移除组件不触碰节点；`remove_subtree` 不 despawn entity，
  Actions 阶段（以及 Present 之后的 Ack 阶段）的清理 system 只移除 stale 的 `UiNodeRef` 组件。节点删除仍按 0003 触发一次
  全屏重绘；除此之外没有隐藏副作用。绑定/动作的 stale 路径是类型化错误（见 C）。
- **`Changed<T>` 适配器**：`UiBindings` registry 按 source type（component 再按 entity）
  分组 `BindingId` + 投影闭包；首次为某 source 类型注册绑定时用 `app.add_systems` 加入对应的
  泛型 eval 系统（component 另加 `RemovedComponents<T>` 清理系统），因此每帧固定开销是
  「每个有绑定的 source 类型一个系统」而不是每个绑定。资源用 `Option<Res<T>>` 避免源被移除
  时 panic；`Res::is_changed()` / `Changed<T>` 是唯一门控。revision 由 adapter 单调计数器提供，
  值相等仍由 0003 `update_text`/`update_fill` 判定。`0005` 不需要重写它：输入只需在
  Input/Actions 阶段 enqueue `UiAction`；若 0005 引入 `ValueChanged(node, value)`，在
  `UiAction` 枚举上扩展即可。
- **Action 队列容量**：0003 的归属决定把事件/action 队列上限放到 0005 的
  `UiLimits::max_events`。0004 为 adapter 路径新增固定常量
  `ACTION_QUEUE_CAPACITY = 16`（`ActionError::QueueFull { capacity }`），不改 `UiLimits`
  形状；0005 做输入/焦点时把容量移入 `UiLimits::max_events`。

## 实现证据（2026-12-18）

- `crates/ebevy_integration`：plugin/schedule/资源（`plugin.rs`）、非 Send Surface
  （`surface.rs`）、binding 适配（`binding.rs`）、句柄（`handle.rs`）、action 路径
  （`action.rs`）、`AppUiExt`（`ext.rs`）、状态/错误（`status.rs`）、README。
- 测试（`cargo test --workspace` 全部通过）：
  - `crates/ebevy_integration/tests/pipeline.rs`（14）：headless build→layout→paint→present→ack、
    空闲帧、fill-only、同值、文本 paint-only/measure relayout、只求值变化源、缺 surface/
    mismatch deferred 路径、begin/flush/end 失败重试、needs_redraw+Transient、Send surface
    构造器、build 回滚、类型化错误、layout failure 不绘制/不提交、SystemSet 顺序。
  - `crates/ebevy_integration/tests/bindings.rs`（12）：资源/组件绑定、值相等门控、源移除（含同帧重插保留绑定）、首帧后动态注册绑定、
    节点删除后的 stale binding、注册错误（wrong widget/缺源/容量）、unbind、有界错误日志。
  - `crates/ebevy_integration/tests/handles.rs`（7）：spawn link、despawn/移除组件无 UI 副作用、
    节点删除清理 stale link（不 despawn、无额外 damage）、stale id 类型化错误、动作 purge。
  - `crates/ebevy_integration/tests/actions.rs`（9）：observer event + buffered message、tag、
    FIFO/重复、observer 改 state 同帧进 Bind、observer 再 enqueue 下一帧、队列上限、stale
    action、set_action/clear_action。
  - `crates/ebevy_integration/tests/ebevy_shared_view.rs`（1）：共享 view 在 headless Bevy 中
    action → observer → Resource → 局部重绘。
  - `crates/ebevy_widgets/tests/{builder,actions,split_present}.rs`：builder 结构/
    回滚/错误、action 队列/标签生命周期、`begin_paint`+`present_painted` 语义。
  - `examples/ebevy_shared_view/tests/view.rs`（3）：240×240/320×240 不溢出、初始值、root guard。
  - `examples/ebevy_dashboard/tests/host_parity.rs`（1）：desktop vs mcu-sim 的 bounds、damage、
    flush 计划与量化像素。
- `just check`：fmt-check、clippy（`-D warnings`）、workspace tests、riscv32 no_std 检查
  （core 无默认/默认 feature、render、widgets、ebevy_shared_view）、`just deps` 全部通过。
- `just demo` / `just mcu-demo` 产出 PPM / RGB565 快照（见 README）。
- 依赖边界：`cargo tree -p ebevy_integration -e normal --depth 1` 仅
  `bevy_app`、`bevy_ecs` + 共享 crate；完整树无 `bevy_ui`/`bevy_render`/`bevy_winit`/
  `wgpu`/`naga`/`bevy_text`/`bevy_sprite`/`bevy_asset`/`bevy_window`（`just deps`）。
