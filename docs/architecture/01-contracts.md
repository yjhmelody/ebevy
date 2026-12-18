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
> 代码里的名字；`BindingId`、`ReactiveModel` 等是规范里的语义名，0003/0004 尚未实现绑定表。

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
  子节点、环检测都必须正确维护父子关系。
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
- **尚未实现**：树深上限（目前只有节点数上限）、子节点数量上限、移除子树时保存旧几何做局部
  damage 的精细方案。

### 不变量（可测试）

1. 删除后旧 `NodeId` 不能读取任何数据；槽位复用时 generation 必须不同。
2. 父节点必须先存在，成环的 `append_child` 返回 `TreeError::Cycle`。
3. 容量超限是错误，不是 panic，也不得静默替换旧节点。
4. 删除子树、结构变化后，下一次渲染不能留下旧子树像素（当前通过全屏请求保守保证）。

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

当前 0002/0003 的可用 API 是显式 setter：`Ui::set_text`、`Ui::set_fill`。这是刻意的最小基座：
它让失效/绘制语义先跑通，避免一开始就造响应式框架。

目标 API 是 revision 绑定（0003 尾部 + 0004）：应用可以声明「这段文字跟随温度资源」，运行时只
对变化源求值。Bevy 侧优先用 `Changed<Resource>` / `Changed<Component>` 或显式 dirty 位，
不要求用户理解 ECS 的 tick 细节。声明式 builder 可以在此之上提供 `.bind(...)` 糖。

### 当前缺口

- 未实现 `BindingId` / binding table / revision 记录；0003 进行中。
- Bevy 集成层未实现，因此目前没有 `Changed<T>` 适配器；见 [plans/0003](../plans/0003-incremental-runtime.md)
  与 [plans/0004](../plans/0004-bevy-integration.md)。
- 没有 Computed/派生缓存和异步资源等待；这些不属于 v0 承诺。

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
  得用过期几何派发空间输入。旧的 bounds 保留到布局成功。（当前实现：错误直接从 `Ui::sync` 返回。）
- **深度/节点限制**：节点数当前有 `UiTree::new(max_nodes)` 上限；树深限制是 0006 的安全项
  （Taffy 递归）。

### 当前实现

- [layout.rs](../../crates/embedded_ui_core/src/layout.rs)：`compute_layout`、`LayoutError`。
  每次调用收集可达节点、建 Taffy 镜像、`compute_layout_with_measure`、回写 bounds、记录
  `LayoutChange` 并清除 `layout_dirty`。
- [geometry.rs](../../crates/embedded_ui_core/src/geometry.rs)：`LogicalRect` 与
  `PhysicalRect::from_logical`。
- 主要测试：padding/gap、测量叶子、hidden 节点零 bounds、逻辑→物理取整和裁剪。

### 尚未实现 / 不要误读

- **没有增量布局算法**：没有脏子树重算、布局依赖图或可见性裁剪的优化。当前只保证
  「不因颜色变化运行布局」；`layout_runs` 表示整次 pass 的数量，不是代价。
- 没有文本 wrapping、measure cache、基线、行高模型。
- 没有 clip 对布局的影响（clip 目前只在 raster 层由损坏区域/命令栈表达）。
- parent/ancestor bounds 对子节点绘制的裁剪也尚未实现；不得声称已支持。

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
  要做到完整覆盖；当前实现以每个节点的 `LayoutChange` union 计算，若父容器移动可能覆盖
  到子节点各自的 change（值得加入测试）。
- **裁剪**：先裁到视口（及未来祖先 clip/滚动区域）；屏幕外不进入 damage。paint 和 damage
  必须使用同一套裁剪几何，避免漏画/过画边界像素。
- **有界**：`DirtyRegions<N>` 使用固定数组；满了选择合并（重叠、邻接或最少增加面积的
  并集），**绝不丢弃**。合并可能多画像素（额外 overdraw），这是用画面积换内存/区域数量。
  当前实现 `DirtyRegions<8>` 在 `Ui::render` 中使用；`N=0` 只是防御性 debug 断言，不属于支持配置。
- **确认**：只有 `Surface::end()` 成功才清空 damage。`begin` 失败、任意 `flush` 失败、
  `end` 失败一律保留。`abort` 后已写像素不回滚，但 damage 仍会被重试覆盖；不能假设半帧成功。
- **Content loss**：`Surface::needs_redraw()` 是查询，不是消费；Add full viewport damage；
  只有本轮成功提交才清除。它和「有 damage」是两回事。
- **持久性**：`Persistence::Persistent` 可复用上一帧像素；`Transient` 有 damage 即全屏重绘。
  无 damage 的帧仍不 flush。
- **空闲**：没有输入、绑定变化或失效时，不 layout、不 paint、不 flush。宿主决定何时调用；
  Runtime 不拥有主循环。
- **事件顺序（0005 前需固定）**：空间输入前必须保证布局新鲜（`ensure_layout`）；布局失败
  不派发空间事件。事件处理导致的失效在同一帧的 settle 中处理，不无限循环。

### 当前实现映射

- [damage.rs](../../crates/embedded_ui_core/src/damage.rs)：`DirtyRegions<N>`、容量、合并和裁剪。
- [ui.rs](../../crates/embedded_ui_widgets/src/ui.rs)：`Ui::sync`（消费失效为 damage）、
  `Ui::paint_damage`（按 damage 画）、`Ui::render`（Surface 事务 + 成功确认 + 失败保留）。
- 测试：[incremental.rs](../../crates/embedded_ui_widgets/tests/incremental.rs) 覆盖全屏首帧、
  等宽文本局部重绘、仅颜色改不布局、测量变更、失败重试、`needs_redraw`、transient。

### 0003 还缺的东西

- Binding/revision 表（见 B）。
- 祖先 clip / 滚动区域与 damage 的精确关系；当前只按 viewport 裁剪。
- 子节点变化后父/祖先移动矩形覆盖的专项测试；stack 深度/断言的统一错误边界。
- 全链路分配计数和 draw command/事件/绑定上限的错误行为（0006）。
- `DirtyRegions` 的 overflow **集成级**测试（core 的单元测试已有满时合并）；
  当前未在 `Ui::render` 路径构造真实区域溢出的用例。

---

## E. Renderer

**职责**：把「树 + 已解析几何 + widget 属性 + Damage」变成有序的绘制命令，并把命令变成像素。
它不知道 SPI/DMA，也不知道 Surface。

### 规范

- **两段式**：
  1. **Paint traversal**：仅访问与当前 damage 区域相交的可见子树，按绘制顺序（父先/子后）产生
     带裁剪的 `DrawCommand`。必须处理祖先背景、clip 栈、可见性；不相关节点不产生命令。
  2. **Rasterize**：软件光栅器消费命令，只写目标缓冲的 damage 区域。
- **DrawCommand** 是临时 scratch，不是持久状态。文本命令借用树拥有的字符串，不在每条命令里
  重新分配 `String`；`DrawList` 可复用。当前实现每个 damage 区域新建 `DrawList`/部分 Vec
  （0003 的 v0 简化，尚未做 scratch 复用）。
- **v0 命令集**：`FillRect`、`StrokeRect`、`Text`、`PushClip`、`PopClip`。像素格式至少
  RGB565 / RGB565Swapped / RGB888 / RGBA8888。首版不做圆角、渐变、阴影、图片、抗锯齿。
- **绘制顺序**：当前为树的先序（父、子）。z-index/排序是后续扩展；不能在未定义前依赖。
- **裁剪**：当前 rasterizer 的 clip 栈以 damage 区域为根 clip；父节点 bounds 裁剪尚未实现。
  damage 与 paint 使用同一 viewport 和 `PhysicalRect::from_logical`。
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

- 未实现图像、渐变、圆角、阴影、AA；未实现 clip by ancestor、z-order、滚动。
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

- **帧事务**：`begin → 0..N flush → end`；失败调用 `abort`。`end` 成功才算一帧提交成功；
  只有这时 Runtime 才能确认 damage。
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
- **错误**：`begin/flush/end` 返回可处理错误；失败后 damage 保留供重试。`abort` 不代表
  像素回滚。
- **不做**：不把焦点/输入事件解析塞进 Surface（当前 trait 没有 `poll_event`；输入适配器是
  单独契约）。未来也不要求所有 Surface 支持输入。

### 当前实现

- [surface.rs](../../crates/embedded_ui_render/src/surface.rs) 定义 `Surface`、`SurfaceInfo`、
  `Persistence`、`SurfaceError`。
- `Ui::render` 是当前的 Presenter：处理 `needs_redraw`/transient → sync → begin → paint →
  flush → end → 清 damage；任一步失败都保留 damage。
- 测试的 `RecordingSurface` 会复制每行 `PixelWindow` 字节，验证 region/stride/origin 契约；它
  不是生产驱动。
- **未实现**：RGB565 真实 SPI/DMA 驱动、异步 completion、双缓冲、旋转/缩放、safe area、多 surface。

---

## G. 帧生命周期（整体顺序）

**启动/构建**：创建 `Ui` → 添加 root/子节点（标 Layout 失效）→ 第一次 `sync` 触发
`compute_layout` → 所有 bounds 变化（旧空）进入 damage；首次 full damage 覆盖视口。

**稳态帧（当前 v0）**：

1. 宿主/应用修改状态（目前通过 `Ui` 的 setter；0003 尾部/ 0004 引入 revision 绑定）；
2. `Ui::sync()`：若有 LayoutDirty → `compute_layout` → old/new bounds damage；再合并
   paint-dirty 节点；处理 `full_repaint`；
3. `Ui::render(target, surface)`：检查 `needs_redraw`、persistence；`begin`；
   `paint_damage`（逐 damage 区域生成命令并光栅化）；逐区域 `flush`；`end`；成功后清 damage；
4. 没有 damage：直接返回，不调用 Surface 的 begin/flush/end。

**0005 计划的前置约束**：命中测试/焦点改变之前先 `ensure_layout`；布局失败不得用旧几何派发
空间输入；输入事件处理引起的失效在同一帧 settle，不允许无界循环。

---

## H. 必须保持的测试矩阵（v0 最低集）

| 场景 | 断言 |
| --- | --- |
| 首次渲染 | 全屏 damage / 一次 flush；layout 运行 |
| 同尺寸文本变化 | 不重新布局；damage=文本当前矩形；区域外像素不变 |
| 字体测量变化（变长） | layout 运行；旧和新矩形都被 damage 覆盖 |
| 仅颜色/fill 变化 | layout 不运行；damage=该节点矩形 |
| 无变化 tick | damage 为空；不 begin/flush；layout 不运行 |
| flush 失败 | 返回错误；damage 保留；abort；重试成功才清 |
| end 失败 | 同上 |
| `needs_redraw` | 全屏 damage；成功提交后才清请求 |
| Transient + 有 damage | 全屏；无 damage 仍不 flush |
| 容量满 | 明确错误（tree）/ 合并覆盖（DirtyRegions）|
| 删除/重建节点 | 旧 NodeId 失效；不留下旧像素（当前全屏保守）|

当前已覆盖的测试见 [incremental.rs](../../crates/embedded_ui_widgets/tests/incremental.rs) 与
各 crate 的单元测试；尚未覆盖的列在 [STATUS](../STATUS.md) 与
[plans/0003](../plans/0003-incremental-runtime.md)。
