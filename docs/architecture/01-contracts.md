# 01 · 六个核心契约

六个契约定义 UI Runtime 的数据流和生命周期：

```
应用状态 ──(Binding)──▶ Widget Tree ──(Layout)──▶ 几何
                                         │
                                         ▼
                                  Dirty Tracking ──▶ Damage
                                         │
                                         ▼
                                      Renderer ──▶ 像素
                                         │
                                         ▼
                                      Surface ──▶ 显示
```

契约的名字来自 [设计报告 §5.4](../research/bevy-embedded-ui-research-and-design.md)。本文件把它们
写成可执行的规则，并标注当前实现（见 [STATUS](../STATUS.md)）。

> 命名说明：`NodeId`、`UiTree`、`LayoutStyle`、`DirtyRegions`、`DrawCommand`、`Surface` 是当前
> 代码里的名字；`BindingId` 已在 0003 的 `embedded_ui_widgets::binding` 实现（只覆盖 text/fill）。
> `ReactiveModel` 只是规范里的语义名，v0 没有通用响应式图。

---

## A. Widget Tree

**职责**：拥有 UI 的结构、布局输入、测量输入与布局输出几何；提供稳定节点身份。它不绘制像素，
不实现 ECS，也不解释 Button/Text 的业务语义。

### 规范

- `NodeId` 是代际句柄 `{ index, generation }`。节点删除后 generation 递增，旧 id 必须报错或
  被忽略，不能解析到复用的槽位。
- 树按「父 → 子」拥有节点；子节点有序。每个节点有一个 `LayoutStyle`、可见性、可选的测量尺寸
  （叶子由文本/图标测量提供）、一个布局后的 `LogicalRect`，以及由调用者泛型提供的 `D` 数据。
- 节点总数有上限（`UiTree::new(max_nodes)`），超限返回 `TreeError::Capacity`。删除子树、重挂
  子节点、环检测都必须正确维护父子关系。当前 root 不能被 `append_child` 变成子节点
  （`TreeError::RootCannotBeChild`）；更换 root 只能走 `set_root`。
- 修改会失效：
  - 样式/测量/可见性/结构改变 → **Layout 失效**；
  - 仅外观改变（颜色等） → **Paint 失效**，不改变布局输入；
  - 删除子树 → 必须触发全屏重绘（旧几何不再可比较）——当前实现选择 `full_repaint`，
    而不是尝试保存被删子树的所有旧矩形。这在语义上安全，代价是多画；
  - 新节点/首次布局的旧 bounds 视为空，会自然贡献新几何。
- 节点数据和样式不能被绕过 API 直接修改；`data_mut` 之后调用者必须显式标记失效。

### 当前实现

- [tree.rs](../../crates/embedded_ui_core/src/tree.rs)：`UiTree<D>`、`NodeId`、`Node<D>`、
  `LayoutChange`、`TreeError`、`append_child`、`remove_subtree` 等。
- [style.rs](../../crates/embedded_ui_core/src/style.rs)：`LayoutStyle` 的 v0 子集。
- 通过 `data_mut` 修改数据后，由 `Ui` 的 setter 负责 `set_measured_size`/`mark_paint_dirty`。
- 结构 API（widgets 层）：`Ui::remove_subtree` 删除叶或整棵子树（全屏重绘、释放相关绑定、旧
  id 失效）；`Ui::reparent` 移动已有子树（旧/新 bounds damage + 被移动子树 paint 失效，
  cycle/root 错误不改状态）；`UiTree::append_child` 对 root 返回 `TreeError::RootCannotBeChild`。
- **尚未实现**：树深上限（目前只有节点数上限）、子节点数量上限、移除子树时保存旧几何做局部
  damage 的精细方案。

### 不变量（可测试）

1. 删除后旧 `NodeId` 不能读取任何数据；槽位复用时 generation 必须不同。
2. 父节点必须先存在，成环的 `append_child` 返回 `TreeError::Cycle`。
3. 容量超限是错误，不是 panic，也不得静默替换旧节点。
4. 删除子树、结构变化后，下一次渲染不能留下旧子树像素（当前通过全屏请求保守保证）。
5. 当前 root 不能被挂到别的节点下；`append_child` 返回 `RootCannotBeChild` 且父子关系不变。
6. 结构变化的 damage：新增节点覆盖新 bounds；删子树请求全屏；重挂覆盖每个变化节点的
   old ∪ new bounds，并重绘被移动子树（`incremental.rs` 的 structural 用例）。

---

## B. Reactive Model / Binding

**职责**：把「应用状态变化」转成「哪些 UI 属性失效」。业务状态由应用拥有（Bevy 的
Resource/Component，或独立 MCU 应用的本地值）；绑定表只描述依赖关系和 revision。

### 规范

- 一项绑定至少描述：目标节点、属性（文本、fill、可见性等）、来源、上次看到的 revision。
  不复制整份应用模型。
- 求值在用户状态更新之后、布局/绘制之前。**按来源 revision 或 ECS change tick 门控**，不要
  每帧全量比较所有 UI 属性。
- 相等门控：值没变不失效；浮点含 NaN 安全；大对象使用显式 revision/changed 掩码（后续）。
- 绑定的结果写进节点属性后，由属性决定最小失效：
  - 文本、测量、尺寸、显隐 → `Layout`（文本总是同时需要 `Paint`）；
  - 颜色、fill 等 → 仅 `Paint`；
  - 一个属性只能发出它能证明的最窄失效，不能「保险起见全树脏」。
- **不引入通用响应式图作为 v0 前提**：没有 Computed/Effect/任意闭包；先做显式的 revision
  表与 Bevy `Changed<T>` 适配。等确实有共享派生/异步需求再设计。
- ECS 的 `Changed<T>` 只说明「输入变了」，布局依赖的传播仍由 UI Runtime 自己计算。不能用
  ECS change detection 直接决定布局节点集合。
- 一帧内多次修改应尽量合并为最终值比较；求值顺序必须确定（绑定表插入序或显式序）。
- 回调用语义 action 队列，不让 core 保存任意 `Arc<dyn Fn>`：widget 发出 `Click(node)`、
  `ValueChanged(node, value)` 等；Bevy 适配层把它们转成事件/Observer，MCU 应用轮询处理。

### 旧式与目标 API

显式 setter 是最小基座：`Ui::set_text`、`Ui::set_fill` 让失效/绘制语义先跑通，避免一开始就造
响应式框架。0003 已在这之上补齐最小的 revision 绑定表：`bind_text`/`bind_fill` 返回
`BindingId`，`update_text`/`update_fill(binding, revision, value)` 先按 revision 门控，再按值
相等门控，变化时走同一套 `set_text`/`set_fill` 路径；绑定不复制第二份属性存储。

0004 已把绑定接到 Bevy（`bevy_embedded_ui`）：应用用 `AppUiExt::bind_text_resource` /
`bind_fill_resource` / `bind_text_component` / `bind_fill_component` 声明「这段文字/填充跟随
某个 Resource/Component」，adapter 按 source 类型注册泛型系统，用 `Res::is_changed()` 或
`Changed<T>` 门控，只对变化源求值。ECS 的变化检测只是输入信号，值相等与布局/绘制失效仍由
Runtime 的 0003 绑定判定；声明式 builder（`UiBuilder`）返回 `NodeId`/句柄，`app.ui(...)`
是构建入口。

### 当前实现与缺口

- 已实现（0003）：`BindingId` 代际表、`BindingProperty::{Text, Fill}`、source revision 门控、
  值相等门控、`BindingUpdate::{SameRevision, Unchanged, Applied}`、`remove_binding` 代际失效，
  以及容量上限 `UiLimits.max_bindings`（默认 64）。`remove_subtree` 会释放指向被删节点的绑定，
  `reparent` 保留绑定。测试见 [bindings.rs](../../crates/embedded_ui_widgets/tests/bindings.rs)。
- 已实现（0004，`bevy_embedded_ui::binding`）：`Changed<Resource>`（`Option<Res<T>>` +
  `Res::is_changed()`）与 `Changed<Component>`（`Changed<T>` + `RemovedComponents<T>`）
  适配。每种有绑定的 source 类型注册一个泛型系统，只处理该类型（component 再按 entity）的
  绑定；不每帧扫描全部绑定。注册时应用当前值一次，之后 source 移除 → `SourceRemoved`、
  目标节点被删 → `StaleBinding`、容量满 → `BindingError::Capacity`，均在 `UiStatus` 中
  类型化记录/返回，不 panic。测试见
  [bevy binding tests](../../crates/bevy_embedded_ui/tests/bindings.rs)。
- 当前只绑定 text 与 fill；visibility/尺寸等属性未纳入，浮点 NaN 规则只对 fill（`Color`）与
  `&str` 相等有效，没有通用对象 revision 掩码。
- 没有 Computed/派生缓存和异步资源等待；这些不属于 v0 承诺。
- 语义 action 路径（0004 + 0005）：`UiAction::{Click(NodeId), ValueChanged(NodeId, f32)}` +
  每节点不透明 `ActionId` + 由 `UiLimits::max_events` 约束的队列（0004 的固定 16 已移除）。
  Bevy adapter 在 Actions 阶段 drain 成 `UiActionEvent`（observer）与
  `UiActionMessage`（buffered）。`Click` 来自按钮释放/Enter/Space；`ValueChanged` 来自
  Slider 指针拖动/键盘步进（只在值真的改变时）。输入归一化、hit-test、capture、焦点与
  键盘规则见 §I；widget 仍不保存闭包。

---

## C. Layout

**职责**：把样式、约束和测量结果变成节点的逻辑矩形，且只在需要时运行。

### 规范

- **实现**：Taffy 0.14.0（与 Bevy 0.20.1 同一主版本），`alloc` / `taffy_tree` / `flexbox`
  features，`taffy-layout` 是 core 的默认 feature。公开 API 用本 crate 的 `LayoutStyle` /
  `Dimension`，Taffy 类型不出现在公共契约中。
- **v0 子集**：`FlexDirection::{Row, Column}`，padding，gap，width/height（Auto/Px/Percent 0–100），
  grow/shrink，`AlignItems`（Start/Center/End/Stretch），`JustifyContent`
  （Start/Center/End/SpaceBetween）。没有 margin、absolute、wrap、grid、block、border-in-layout、
  aspect-ratio。新增字段必须先定义语义、映射与测试。
- **测量**：叶子以 `set_measured_size(Some(width, height))` 提供内容尺寸；文本/按钮的测量由
  widget 层负责。Taffy 的 measure 回调只负责把 known dimensions 和测量结果组合给引擎。
  测量值变化属于 Layout 失效。
- **何时运行**：`Ui::sync` 只在 `tree.layout_dirty()` 为真时调用 `compute_layout`。仅 Paint 的
  失效绝不能触发布局。当前 `compute_layout` 重建 Taffy 镜像并从根计算；Taffy 内部仍有缓存，
  但这不是「只重新计算脏子树」的声明。
- **几何落定**：Taffy 输出逻辑 `f32`；所有节点 bounds 写入树时，按统一规则转换成积分的物理
  矩形（`PhysicalRect::from_logical`：origin 向下取整，far edge 向上取整，再裁剪到 viewport）。
  之后的 Damage、Surface、DMA 只用整数矩形。不要在另外一层使用不同的取整。
- **失败**：无根、Taffy 错误等返回 `LayoutError`；失败的一帧不得替换为「布局成功」状态，也不
  得用过期几何派发空间输入。旧的 bounds 保留到布局成功。当前实现是**两阶段提交**：所有
  Taffy 查询与新矩形先算完，只有全部成功后才写回 bounds、记录 `LayoutChange` 并清除
  `layout_dirty`；失败时 `Ui::sync` 返回 `UiError::Layout`，damage 未被追加，dirty 状态保留
  供重试。（当前唯一可触发的错误是 `NoRoot`；Taffy `Engine` 错误没有注入入口，由两阶段
  结构保证不部分写回，未做错误注入测试。）
- **深度/节点限制**：节点数当前有 `UiTree::new(max_nodes)` 上限；树深限制是 0006 的安全项
  （Taffy 递归）。

### 当前实现

- [layout.rs](../../crates/embedded_ui_core/src/layout.rs)：`compute_layout`、`LayoutError`。
  每次调用收集可达节点、建 Taffy 镜像、`compute_layout_with_measure`，再分两阶段计算并写回
  bounds、记录 `LayoutChange`，成功后才清除 `layout_dirty`。
- [geometry.rs](../../crates/embedded_ui_core/src/geometry.rs)：`LogicalRect` 与
  `PhysicalRect::from_logical`。
- 主要测试：padding/gap、测量叶子、hidden 节点零 bounds、逻辑→物理取整和裁剪、布局失败
  保留旧 bounds 与 dirty 状态（`failed_layout_keeps_previous_bounds_and_dirty_state`）。

### 尚未实现 / 不要误读

- **没有增量布局算法**：没有脏子树重算、布局依赖图或可见性裁剪的优化。当前只保证
  「不因颜色变化运行布局」；`layout_runs` 表示整次 pass 的数量，不是代价。
- 没有文本 wrapping、measure cache、基线、行高模型。
- 没有 clip 对布局的影响（clip 目前只在 raster 层由损坏区域/命令栈表达）。
- **v0 没有祖先/父级 clip**：这是明确的 v0 规则，不是遗漏——溢出父级的子节点按自己的
  viewport 裁剪后 bounds 绘制并进入 damage；详见 §D、§E 与
  [03-rendering-memory-text §1.3](03-rendering-memory-text.md)。祖先 clip / 滚动 clip 留给
  0009 与 0011，届时 damage 与 paint 必须共用同一套 clip 几何。

---

## D. Dirty Tracking

**职责**：把失效原因变成「实际要重画的屏幕矩形」，管理 flush 确认的账本。这一层是项目
最核心的差异点。

### 三层状态

| 层 | 存在哪里 | 含义 |
| --- | --- | --- |
| **Invalidation** | 树/运行时标志 | 需要重新计算什么（Layout、Paint、结构） |
| **Damage** | `DirtyRegions<N>`（物理坐标） | 实际要重画的矩形，覆盖旧与新位置 |
| **Pending flush** | 同一个 damage 集，直到确认 | 已尝试提交但未成功；必须保留重试 |

流转：

```
ui.set_text(...) / set_fill(...)
        │
        ├─ layout 变化 ──▶ compute_layout ──▶ 比较 old/new bounds
        │                                        └─▶ Damage += old ∪ new
        └─ paint 变化  ─────────────────────────▶ Damage += 当前 bounds
                                                     │
                                            clip 到 viewport
                                                     │
                                          paint → flush → end
                                                     │
                                           成功：clear damage
                                           失败：damage 保留
```

### 规范

- **旧 ∪ 新**：移动、尺寸变化、文本变长变短、布局移动都要覆盖旧与新范围。被移动子树也
  要做到完整覆盖。当前实现为每个 bounds 变化的节点记录 `LayoutChange` 并累计 old ∪ new，
  所以父容器移动时，子树里每个移动的节点都会贡献自己的旧/新矩形；文本变长导致兄弟移动
  与 reparent 移动子树都有测试（`text_measure_change...`、`reparent_moves...`）。
- **裁剪**：v0 的 damage 只裁到视口（`PhysicalRect::from_logical`）；屏幕外不进入 damage。
  paint 与 damage 共用同一套逻辑→物理取整和视口裁剪。**v0 没有祖先 clip**：溢出父级的
  子节点按它自己的 bounds 绘制并进入 damage，不得静默跳过；paint 遍历不能因为祖先或节点
  自身不与 damage 区域相交就剪掉其子树。祖先/圆角/滚动 clip 属于后续计划（0009/0011），
  加入时必须同时修改 damage 与 paint。
- **有界**：`DirtyRegions<N>` 使用固定数组；满了选择合并（重叠、邻接或最少增加面积的
  并集），**绝不丢弃**。合并可能多画像素（额外 overdraw），这是用画面积换内存/区域数量。
  当前实现 `DirtyRegions<8>` 在 `Ui::render` 中使用；`N=0` 只是防御性 debug 断言，不属于支持配置。
- **确认**：只有 `Surface::end()` 成功才清空 damage。`begin` 失败、任意 `flush` 失败、
  `end` 失败一律保留。`begin` 失败表示事务尚未开始，Runtime **不调用 `abort`**（没有需要
  释放的半帧）；`begin` 成功后的 `flush`/`end` 失败才调用 `abort`。`abort` 后已写像素不回滚，
  但 damage 仍会被重试覆盖；不能假设半帧成功。
- **Content loss**：`Surface::needs_redraw()` 是查询，不是消费；Add full viewport damage；
  只有本轮成功提交才清除。它和「有 damage」是两回事。
- **持久性**：`Persistence::Persistent` 可复用上一帧像素；`Transient` 有 damage 即全屏重绘。
  无 damage 的帧仍不 flush。
- **空闲**：没有输入、绑定变化或失效时，不 layout、不 paint、不 flush。宿主决定何时调用；
  Runtime 不拥有主循环。
- **事件顺序（0005 已固定）**：`process_events` 先 `ensure_layout`（= `sync`）；布局失败
  返回 `Layout` 错误、不消费事件、不派发任何输入，事件留待重试。事件 FIFO 单次处理、
  不重入、不产生新事件；hover/pressed/focus/slider 值只标 Paint，由同一帧的 `sync` 进入
  damage。详见 §I。

### 当前实现映射

- [damage.rs](../../crates/embedded_ui_core/src/damage.rs)：`DirtyRegions<N>`、容量、合并和裁剪。
- [ui.rs](../../crates/embedded_ui_widgets/src/ui.rs)：`Ui::sync`（消费失效为 damage）、
  `Ui::paint_damage`（按 damage 画；不因祖先不交区域而剪枝）、`Ui::render`（Surface 事务 +
  成功确认 + 失败保留）、`remove_subtree`/`reparent` 的结构失效。
- 测试：[incremental.rs](../../crates/embedded_ui_widgets/tests/incremental.rs) 覆盖全屏首帧、
  等宽文本局部重绘、仅颜色改不布局、测量变更与兄弟移动、失败重试、`needs_redraw`、transient、
  同值写入零工作、结构 add/remove/reparent 的 damage 与像素、`DirtyRegions<8>` 经由
  `Ui::render` 的溢出覆盖、溢出子节点绘制、布局失败路径。

### 0003 之后仍未覆盖的东西

- 祖先 clip / 滚动区域与 damage 的精确关系：0003 明确 v0 不做（见上），由 0009/0011 实现。
- 事件队列、action 队列与 `ensure_layout` 的空间输入顺序（0005）。
- 全链路分配计数、draw command / 事件 / 树深上限与错误行为（0006）；当前只有
  `max_nodes`、`max_bindings` 与编译期 `DirtyRegions<8>`。
- damage 合并后的 overdraw 面积、`flushed_bytes` 之外的流量的测量（0006）。

---

## E. Renderer

**职责**：把「树 + 已解析几何 + widget 属性 + Damage」变成有序的绘制命令，并把命令变成像素。
它不知道 SPI/DMA，也不知道 Surface。

### 规范

- **两段式**：
  1. **Paint traversal**：按绘制顺序（父先/子后）遍历可见树，只有 bounds 与当前 damage 区域
     相交的节点才产生带裁剪的 `DrawCommand`。**v0 无祖先 clip**：即使节点或祖先不与区域相交，
     也必须继续遍历子节点，否则溢出内容会被漏画；不可见节点及其子树跳过。
  2. **Rasterize**：软件光栅器消费命令，只写目标缓冲的 damage 区域。
- **DrawCommand** 是临时 scratch，不是持久状态。文本命令借用树拥有的字符串，不在每条命令里
  重新分配 `String`；`DrawList` 可复用。当前实现每个 damage 区域新建 `DrawList`/部分 Vec
  （0003 的 v0 简化，尚未做 scratch 复用）。
- **v0 命令集**：`FillRect`、`StrokeRect`、`Text`、`PushClip`、`PopClip`。像素格式至少
  RGB565 / RGB565Swapped / RGB888 / RGBA8888。首版不做圆角、渐变、阴影、图片、抗锯齿。
- **绘制顺序**：当前为树的先序（父、子）。z-index/排序是后续扩展；不能在未定义前依赖。
- **裁剪**：rasterizer 的 clip 栈以 damage 区域为根 clip；widget 的 paint traversal 为每个
  damage 区域 push 这一个 clip，没有祖先/父级 clip。damage 与 paint 使用同一 viewport 和
  `PhysicalRect::from_logical`。测试 `v0_clip_rule_paints_and_damages_overflowing_children`
  固定了这个规则：一个完全位于父 bounds 之外的子节点仍被绘制，其 fill 更新只 damage 自身
  矩形并正确重绘。祖先/圆角/滚动 clip 留给 0009/0011。
- **hit-test 与 paint 对齐（0005）**：命中沿用同一套 v0 规则——只在逻辑视口内命中；没有
  祖先 clip，因此溢出父 bounds 的交互子控件在自己的 bounds 内也照样被命中（与它被绘制
  一致）。祖先 clip 落地时 hit-test 必须同时修改。详见 §I。
- **背景与持久性**：v0 要求 root 的背景覆盖视口；每个 damage 区域按 paint 顺序重绘 root
  background 和相交内容，因此不读取旧像素也能覆盖旧内容。如果 root 不覆盖视口，必须显式
  处理清屏/背景，否则会留下旧像素。该要求应在 UI API 层明确/断言。
- **同源**：桌面预览与 MCU 路径共享同一套 DrawCommand 与软件光栅语义；不得用 `bevy_ui` 再
  实现一份「仅供桌面」的 UI。未来 GPU 后端可以加速同一份命令契约，但不能反向污染 core。
- **与 Surface 分开**：Renderer 持有/写入像素目标；Surface 只接收 `PixelWindow` 并负责传输。
  Renderer 不应调用 SPI/DMA，Surface 不应理解 widget。

### 当前实现

- [command.rs](../../crates/embedded_ui_render/src/command.rs)：`DrawCommand`、`DrawList`。
- [raster.rs](../../crates/embedded_ui_render/src/raster.rs)：`rasterize` 与 bitmap text。
- [target.rs](../../crates/embedded_ui_render/src/target.rs)：`FrameBuffer`、`PixelFormat`、`PixelWindow`。
- [ui.rs](../../crates/embedded_ui_widgets/src/ui.rs)：`paint_node` 遍历树并生成命令。
- 颜色：[color.rs](../../crates/embedded_ui_render/src/color.rs) 的 straight-alpha 混合。

### 非目标/未验证

- 未实现图像、渐变、圆角、阴影、AA、z-order、滚动；祖先/父级 clip 按 v0 规则明确不做
  （溢出子节点仍绘制并 damage），由 0009/0011 补齐。
- 文本是 8×8 bitmap，不是字体系统；见下一份文档。
- 未测量绘制命令数、分配峰值或 raster 耗时。

---

## F. Surface

**职责**：拥有物理显示缓冲/传输的所有权，把像素安全呈送到显示；不解析 widget，不做焦点。

### 规范

```text
trait Surface {
    info() -> SurfaceInfo
    begin() -> Result<(), SurfaceError>
    flush(region: PhysicalRect, pixels: PixelWindow<'_>) -> Result<(), SurfaceError>
    end() -> Result<(), SurfaceError>
    abort()
    persistence() -> Persistence
    needs_redraw() -> bool
}
```

- **帧事务**：`begin` 成功 → `0..N flush → end`；`flush`/`end` 失败调用 `abort`。`begin`
  本身失败时事务未开始，**不调用 `abort`**：damage 保留，下一次尝试从 `begin` 重新开始。
  `end` 成功才算一帧提交成功；只有这时 Runtime 才能确认 damage。
- **PixelWindow**：给出 `data`、`stride`、`format`、origin、尺寸，并可用 `row(i)` 取某一行的
  连续字节。驱动不需要从「整块 buffer + 区域」自己猜 stride/字节序。这是对 mirui
  `FramebufSurface` 的明确改进。
- **像素所有权（同步）**：v0 的 `flush` 借用只在调用期间有效；驱动不得保存 slice。若以后支持
  异步 DMA，必须新增 `submit() -> TransferId` + `poll()`/完成事件协议，并规定在完成前该缓冲
  区域不可复用；不得用「借用的 PixelWindow 发出去后继续写」来冒充异步。
- **持久性**：`Persistent` 仅重画 damage；`Transient` 任何 damage → 全屏。`needs_redraw` 是
  内容丢失查询，不消费请求；成功的 `end` 才清除。
- **尺寸、格式、裁剪**：Surface 报告物理/逻辑尺寸、scale、像素格式；`flush` 的 region 是
  物理像素坐标，Runtime 负责逻辑→物理与 clip。
- **错误**：`begin/flush/end` 返回可处理错误；失败后 damage 保留供重试。`begin` 失败不调用
  `abort`（无事务）；`begin` 成功后的 `flush`/`end` 失败调用 `abort`；`abort` 不代表像素回滚。
- **不做**：不把焦点/输入事件解析塞进 Surface（当前 trait 没有 `poll_event`；输入适配器是
  单独契约）。未来也不要求所有 Surface 支持输入。

### 当前实现

- [surface.rs](../../crates/embedded_ui_render/src/surface.rs) 定义 `Surface`、`SurfaceInfo`、
  `Persistence`、`SurfaceError`。
- `Ui::render` 是当前的 Presenter：处理 `needs_redraw`/transient → sync → begin → paint →
  flush → end → 清 damage；任一步失败都保留 damage。`begin` 失败直接返回 `UiError::Surface`，
  不 paint/flush/end/abort；`flush`/`end` 失败调用 `abort`。
- 测试的 `RecordingSurface` 会复制每行 `PixelWindow` 字节，验证 region/stride/origin 契约；它
  不是生产驱动。
- **未实现**：RGB565 真实 SPI/DMA 驱动、异步 completion、双缓冲、旋转/缩放、safe area、多 surface。

---

## G. 帧生命周期（整体顺序）

**启动/构建**：创建 `Ui` → 添加 root/子节点（标 Layout 失效）→ 第一次 `sync` 触发
`compute_layout` → 所有 bounds 变化（旧空）进入 damage；首次 full damage 覆盖视口。

**稳态帧（当前 v0）**：

1. 宿主/应用修改状态（`Ui` 的 setter，0003 的 `update_text`/`update_fill` revision 绑定，
   或 0004 的 Bevy `Changed<Resource>`/`Changed<Component>` 绑定适配；Bevy 的
   `UiSet` 顺序见 [02](02-bevy-integration.md)）；
2. `Ui::sync()`：若有 LayoutDirty → `compute_layout` → old/new bounds damage；再合并
   paint-dirty 节点；处理 `full_repaint`；
3. `Ui::render(target, surface)`：检查 `needs_redraw`、persistence；`begin`；
   `paint_damage`（逐 damage 区域生成命令并光栅化）；逐区域 `flush`；`end`；成功后清 damage；
4. 没有 damage：直接返回，不调用 Surface 的 begin/flush/end。

**0005 的输入顺序**：输入事件由宿主/`bevy_input` 适配器送入有界队列；`process_events`
先 `ensure_layout`（布局失败不派发、事件保留），再按 FIFO 做命中/捕获/焦点/键盘处理并产生
语义 action；由输入引起的失效是 Paint-only，进入同一帧的 `sync` 与后续 Present。Bevy 中
对应 `UiSet::Input → Actions → User → Bind → Layout → Paint → Present`；详见 §I 与
[02-bevy-integration](02-bevy-integration.md)。

---

## H. 必须保持的测试矩阵（v0 最低集）

| 场景 | 断言 |
| --- | --- |
| 首次渲染 | 全屏 damage / 一次 flush；layout 运行 |
| 同尺寸文本变化 | 不重新布局；damage=文本当前矩形；区域外像素不变 |
| 字体测量变化（变长） | layout 运行；旧和新矩形都被 damage 覆盖 |
| 仅颜色/fill 变化 | layout 不运行；damage=该节点矩形 |
| 无变化 tick | damage 为空；不 begin/flush；layout 不运行 |
| 同值 `set_text`/`set_fill` | 同上：零 damage、零布局、零 begin/flush/end |
| `begin` 失败 | 返回错误；damage 保留；不 flush/end/abort；重试成功才清 |
| flush 失败 | 返回错误；damage 保留；abort；重试成功才清 |
| end 失败 | 同上 |
| `needs_redraw` | 全屏 damage；成功提交后才清请求 |
| Transient + 有 damage | 全屏；无 damage 仍不 flush |
| 容量满 | 明确错误（tree）/ 合并覆盖（DirtyRegions）|
| `DirtyRegions<8>` 溢出 | 12 个不相邻变化合并为 8 区，逐块覆盖、flush、像素正确 |
| 添加节点 | 新 bounds 被 damage；新节点覆写旧像素后画面正确 |
| 删除/删除子树 | 旧 NodeId 失效；全屏重绘；旧像素被 root 背景覆盖，绑定被释放 |
| 重挂（reparent） | 旧/新位置都 damage；旧位置恢复旧父背景；不降级成全屏 |
| 溢出子节点 | 父 bounds 外的子节点仍被绘制；其 damage 与重绘正确，不被祖先剪枝 |
| 布局失败 | `Layout(NoRoot)`；无 begin/flush/end；damage/dirty/旧 bounds 保留，可重试/重建 |

当前已覆盖的测试见 [incremental.rs](../../crates/embedded_ui_widgets/tests/incremental.rs) 与
[bindings.rs](../../crates/embedded_ui_widgets/tests/bindings.rs) 以及各 crate 的单元测试；
未验证项与后续归属列在 [STATUS](../STATUS.md) 与
[plans/0003](../plans/0003-incremental-runtime.md)。

---

## I. 输入、焦点与交互（0005）

**职责**：把宿主归一化的输入事件变成命中、pointer capture、焦点与键盘导航，并产生语义
action。输入语义完全属于 UI Runtime（`embedded_ui_widgets`，`no_std + alloc`），不依赖
Bevy、窗口库或墙钟；Bevy 只是事件来源之一（`UiSet::Input`），MCU/宿主可以直接入队。

### I.1 事件与队列

- `UiEvent`（`embedded_ui_widgets::input`）：`PointerMove/PointerDown/PointerUp/
  PointerCancel/PointerLeave`（`pointer: PointerId`、`position: LogicalPoint`、
  `button: PointerButton`）、`KeyDown { key, modifiers, repeat }`、`KeyUp { key, modifiers }`。
  `LogicalPoint` 是逻辑像素（core geometry）；**宿主负责物理→逻辑换算**，运行时不会把
  事件坐标再乘一次 `scale`。`Key` 是 Tab/Enter/Space/Escape/四个方向键的归一化集合；
  `KeyModifiers { shift, ctrl, alt }` 中只有 Shift 在 v0 改变行为。
- touch 是 pointer 别名：`UiEvent::touch_start/move/end/cancel(id, …)` 构造普通 pointer
  事件，`PointerId::touch(id) = id + 1`，鼠标是 `PointerId::MOUSE = 0`。v0 只解释主按键和
  单个 capture；第二 pointer 的 down 在 capture 期间被忽略（无多点/手势）。
- 队列容量是 `UiLimits::max_events`（默认 32），**同时**约束输入事件队列与语义 action
  队列；0004 的固定 `ACTION_QUEUE_CAPACITY` 已删除。超限返回
  `UiError::Input(InputError::QueueFull { capacity })` /
  `UiError::Action(ActionError::QueueFull { capacity })`，不静默丢弃。
- 合并：`enqueue_event` 只把「队列末尾且同一 pointer」的连续 `PointerMove` 替换为最新
  样本；down/up/cancel/leave/key 永不合并或重排。合并发生在容量检查之前。
- 外部驱动 API：`Ui::enqueue_event`、`Ui::process_events`（FIFO，返回 `InputReport`）、
  `Ui::dispatch_event`（enqueue+process）、`pending_events`/`pending_event_count`/
  `clear_events`。`InputReport { events, layout_ran, actions_emitted, focus, hover,
  capture }`。Core 从不轮询窗口、不读时钟、不阻塞。
- **`ensure_layout` 先于命中**：`process_events` 在派发任何事件前调用 `ensure_layout`
  （= `sync`；只在 layout-dirty 时跑 Taffy，并把已有 Paint/full 失效落成 damage）。
  布局失败返回 `UiError::Layout`：**不消费事件、不派发、不改变输入状态**，事件留在队列中
  可重试。`hit_test` 与 `focus_direction` 也先 `ensure_layout`。
- 事件逐条处理。若某个事件要发 action 而 action 队列已满：该事件已经消费（输入状态
  一致，例如 capture 已释放）、action 不入队、返回 `Action(QueueFull)`，剩余事件留在
  队列。处理不重入、不产生新事件；输入导致的失效只标 Paint，同一帧的 `sync` 收进
  damage；空闲下一帧零工作。
- **Bevy 适配**（仅 `bevy_embedded_ui`）：`UiSet::Input` 的 `bevy_input_to_ui` 在
  `bevy_input::InputSystems` 之后、`UiSet::Actions` 之前消费 `KeyboardInput`（物理
  `KeyCode` 映射；modifier 取自 `Option<Res<ButtonInput<KeyCode>>>`）、`TouchInput` 与
  左键 `MouseButtonInput`，入队并调用 `process_events`。`bevy_input` 没有绝对光标位置，
  适配器不依赖 `bevy_window`：宿主用 `AppUiExt::set_ui_pointer_position(LogicalPoint)`
  （记录并入队 pointer move）或 `queue_ui_event(UiEvent)` 提供；`clear_ui_pointer_position`
  入队 pointer leave。无位置时鼠标按键 → `UiBridgeError::PointerPositionUnavailable`
  并忽略。`MouseMotion`（物理增量）不驱动光标；触摸位置按 UI 逻辑坐标处理（宿主换算）。

### I.2 Hit test 与路由

命中规则（与 v0 paint 规则逐条对齐）：

1. 点必须在逻辑视口内（半开区间：`x < right && y < bottom`）；视口外永远 miss。
2. 隐藏节点跳过整棵子树；节点到根的整条链必须可见（paint 同样跳过隐藏子树）。
3. **只有交互控件**（Button/Slider）是候选，**包括 disabled**。disabled 控件若是 topmost，
   吸收按下：不改变焦点/capture/值、不产生 action，也不落到下方控件；非交互的
   container/text 不遮挡下方控件。
4. topmost = 逆向绘制顺序：后画的子节点优先于先画的兄弟与父节点；命中非交互后代时路由
   到最近的可交互祖先。v0 交互控件没有交互子节点，因此没有通用冒泡阶段。
5. **v0 无祖先 clip**：溢出父 bounds 的交互子控件仍按自己的 bounds 被绘制，也在那里被
   命中；这与 0003 的 damage/paint 规则一致。将来加入祖先/滚动 clip 时 hit-test 必须一起改。

API：`Ui::hit_test(&mut self, point) -> Result<Option<NodeId>, UiError>`（先
`ensure_layout`；返回含 disabled 的 topmost 候选，调用方可用 `is_disabled` 判断）。
命中与方向导航只读 `tree.bounds` 缓存，不重新布局。

### I.3 Pointer capture 与 hover

- 状态是单个 `Option<Capture { pointer, node }>`，按 `PointerId` 配对。只有
  `PointerButton::Primary` 生效。
- 在 enabled 交互控件上 down：设 hover、pointer focus、capture 与 pressed；Slider 立即
  click-to-seek。空白处 down 清 hover/focus；disabled 上 down 无状态变化。
- 捕获期间 move 只路由给捕获节点（其他 pointer 忽略）：Button 仅在指针位于自身 bounds
  内时 pressed；Slider 拖出节点/视口仍继续并按范围 clamp。
- Button 在节点内（且视口内）up → `Click(node)`；移出后 up → 取消。Slider 在 down/move
  时更新值并只在值改变时发 `ValueChanged`；up 只结束 capture，不重复发。
- `PointerLeave` / `PointerCancel`：结束 capture、清 pressed 与 hover、**不 Click**；
  Slider 保留最后一次值。没有 capture 的 up 是 no-op。
- 节点删除（含祖先）、隐藏、禁用时调用 `reconcile_interaction_state`：清掉悬空的
  focus/hover/capture/pressed；之后的 up 是 no-op；禁用/删除/隐藏中途取消 capture 也不
  Click。`remove_subtree` 已请求全屏重绘；隐藏会由 layout 的 old→zero bounds 进入 damage。
- hover = 无 capture 时最近一次 move 的 topmost **enabled** 交互控件；disabled 不 hover；
  移出/离开/取消/禁用/删除清 hover。hover/pressed/capture/focus 的视觉变化只
  `mark_paint_dirty` 受影响的旧/新节点，**不触发布局**。

### I.4 焦点与键盘

- 可聚焦 = 可见链上、未禁用的 Button 或 Slider。tab order = 树先序（paint 顺序），
  不需要 tab-index 表；显式 tab index 不在 v0。
- `focus_next`/`focus_previous`：从 `None` 分别聚焦首/尾；回绕；跳过 disabled 与隐藏
  子树；无可聚焦节点时清空并返回 `None`。Tab / Shift+Tab（Shift 反向）走同一逻辑；
  Tab 的 repeat 被忽略。`focus_node` 对未知节点返回 `TreeError::UnknownNode`，对不可聚焦
  节点返回 `UiError::Focus(FocusError::NotFocusable)`。
- 方向导航（`focus_direction` / 方向键）：无焦点时聚焦首个；候选必须在请求方向的半平面
  （贴边算前方）；评分 = 主轴 gap + 2 × 另轴 gap（区间投影重叠时 gap=0）；最小者胜，
  平手按 tab order；不 wrap。这样全宽 Slider 可达且窄控件不会被远处按钮抢走。只读缓存
  几何，`ensure_layout` 只在脏时跑布局。
- 聚焦 Slider 消费 Left/Right 步进（repeat 允许；Up/Down 仍导航焦点）；Button 四向都
  导航。repeat 对 Tab/Enter/Space/方向导航无效。
- Enter/Space（非 repeat）在聚焦 Button 上发 `Click(node)` 并显示 pressed 直到 keyup；
  Slider/无焦点时无动作。Escape 清焦点。焦点切换会释放 keyboard pressed。
- **fallback**：删除焦点节点/祖先、隐藏、禁用 → 焦点清为 `None`（不悬空、不隐式转移）；
  下一次 Tab/Shift+Tab 从首/尾重新开始。`Ui::focused()` 永远只返回可见、启用、可聚焦的
  节点。
- 焦点环画在节点自身 bounds 内（2 逻辑像素宽，按 scale 取整），只把旧/新焦点节点标
  Paint 失效；Button 的 hover/pressed/disabled 同样纯 Paint。焦点与 hit-test 共用几何。

### I.5 Action、视觉状态与 Slider

- `UiAction::{Click(NodeId), ValueChanged(NodeId, f32)}`；`UiAction`/`UiActionEvent`/
  `UiActionMessage` 只派生 `PartialEq`（`f32` 不再有 `Eq`）。`ActionId` 标签随 action
  传递；Bevy 路径仍是 Actions 阶段 drain → observer `UiActionEvent` + buffered
  `UiActionMessage`；`remove_subtree` 清理标签与队列。
- Button：`disabled: bool` 在 widget 数据里；hover/pressed/disabled/focus 外观在 paint 时
  由运行时状态派生（普通=基础 fill；hover 向白 14%；pressed 向黑 22%；disabled 向背景
  62% 且文字用 `disabled_text`；focus ring 最上层）。`set_disabled` 仅 Button/Slider。
- Slider：`SliderSpec { min, max, value, step }` + `SliderWidget`。校验（有限、`step>0`、
  `max>min`、value 有限）失败返回 `UiError::Slider` 且不建节点；值始终 clamp 到
  `[min,max]` 并 snap 到从 `min` 起算的最近 step；键盘越界 clamp 到边界（max 总能到达）。
  `slider_value` / `set_slider_value`（clamp/snap、返回是否改变、Paint-only、不发 action；
  非有限值 → `SliderError::NonFiniteValue`）。指针用与绘制相同的 10px knob 轨道映射
  （两端各内缩半个 knob）；press 立即定位、move 拖动、越界 clamp、值改变才发
  `ValueChanged`；键盘 Left/Right ±step；disabled 不 hover/不可聚焦/不响应且外观 disabled。
  外观（track/fill/knob/focus ring）全部在节点自身 bounds 内，只标该节点 Paint。
- Builder：`UiBuilder::{slider, slider_with_action, set_disabled}`；`Ui` 对应
  `slider`/`slider_styled`/`slider_value`/`set_slider_value`/`set_disabled`/`is_disabled`/
  `set_visible`/`focus_*`/`hit_test`/`ensure_layout`/事件 API。

### I.6 当前实现与测试

- [input.rs](../../crates/embedded_ui_widgets/src/input.rs)：`UiEvent` 及子类型、
  `InputError`、`InputReport`、`NavigationDirection`。
- [focus.rs](../../crates/embedded_ui_widgets/src/focus.rs)：`FocusError`、可见性/可聚焦
  谓词、tab order、wrap、方向 gap 评分。
- [ui.rs](../../crates/embedded_ui_widgets/src/ui.rs)：队列、`process_events`、hit-test、
  capture/hover/pressed、focus 状态与 fallback、键盘处理、Slider 交互与 paint、Button/
  Slider 视觉状态。
- [input.rs (Bevy)](../../crates/bevy_embedded_ui/src/input.rs)：`UiPointerState`、
  `bevy_input_to_ui`（`UiSet::Input`）。
- [widget.rs](../../crates/embedded_ui_widgets/src/widget.rs)：`SliderSpec`/`SliderError`/
  `SliderWidget`、`disabled`、`is_focusable`/`is_interactive`/`is_disabled`。
- 测试：`embedded_ui_widgets/tests/{input,focus,slider}.rs`（14+5+8）、
  `bevy_embedded_ui/tests/input.rs`（8）、`examples/interactive/tests/{demo,parity}.rs`
  （2+1）、`examples/shared-view/tests/settings.rs`（3）。覆盖：命中/未命中/视口外、
  capture 配对与移出取消、多 pointer 隔离、touch 别名、leave/cancel、disabled、删除/隐藏/
  fallback、溢出子控件与 paint 一致、ensure_layout 先于 hit 与布局失败保留事件、队列上限/
  合并/顺序、scale 2 逻辑坐标与物理 damage、Tab/Shift+Tab 回绕与跳过、方向导航、Enter/
  Space/重复/Escape、焦点环纯 Paint、Slider 拖动/键盘/边界/禁用/ValueChanged/局部 damage、
  Button 视觉纯 Paint、Bevy Input→Actions→绑定同帧流、布局失败后重建补发、事件/action
  队列满写入 `UiStatus`、无光标位置报错、示例 21 步逐像素 damage 覆盖与 RGB888/RGB565
  parity。
- 未验证项见 [STATUS](../STATUS.md) 与 [0005 plan](../plans/0005-input-focus.md)：无 CJK/
  IME、无手势/多点/滚轮、无显式 tab index、无 a11y、无 `bevy_window`/`bevy_winit` 光标
  集成、无实板；祖先 clip 仍不在 v0。
