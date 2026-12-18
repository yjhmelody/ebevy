# 03 · 渲染、内存、文本与平台

本文补充 [六个契约](01-contracts.md) 中 Renderer / Surface 的实现细节，以及项目贯穿始终的
资源约束与验证边界。

## 1. 渲染路径

```
UiTree (layouts + widget data)
        │  paint_node / damage intersection
        ▼
   DrawCommand 列表（临时）
        │  rasterize
        ▼
   FrameBuffer（软件像素目标）
        │  PixelWindow(region)
        ▼
      Surface（begin → flush → end）
```

- **`Ui`（widgets crate）**：遍历树、决定每条 command、按 damage 区域组织绘制；
- **`embedded_ui_render`**：命令定义、光栅化、像素目标、Surface 契约；
- **Surface**：只负责接收物理像素区域并呈送；不理解 widget。

### 1.1 当前 v0 的绘制语义

1. 对每个 damage 区域 push 一个 clip（该物理区域）；
2. 从 root 开始做先序遍历。不可见节点及其子树跳过；节点有 bounds 且与区域相交才产生自己的
   命令，但**即使节点/祖先不与区域相交也继续访问子节点**（v0 无祖先 clip，溢出子节点必须
   照常绘制）；
3. 依次画填充、描边、文本（当前 DrawCommand 的顺序就是 z 顺序）；
4. 将命令交给软件光栅器，写入 `FrameBuffer`；
5. 将每个区域通过 `PixelWindow` flush 到 Surface。

根容器必须覆盖视口并画背景（`Ui::root` 默认使用 theme background）。这样每个 damage 区域
从 root background 开始重绘，不需要读上一帧像素；旧位置上的内容会被新的根背景覆盖。
如果 root 不覆盖整屏，必须在 UI API 层显式处理清屏，不能默默依赖旧像素。

### 1.2 `DrawCommand` v0 命令集

| 命令 | 含义 |
| --- | --- |
| `FillRect { rect, color }` | 物理像素矩形填充，straight-alpha 混合 |
| `StrokeRect { rect, color, width }` | 四边矩形描边；宽度被裁剪到矩形尺寸内 |
| `Text { x, y, text, color, scale }` | 从 `(x,y)` 开始的单行 8×8 bitmap；`scale` 是整数倍 |
| `PushClip(PhysicalRect)` / `PopClip` | clip 栈；默认 clip 为整个 target |

坐标全部是物理整数像素。`DrawList` 是一次 paint 的 scratch，不存跨帧状态；文本 command
借用 widget 拥有的字符串。**当前** `Ui::paint_damage` 为每个 damage 区域新建 `DrawList`，
未做 scratch 复用；这是后续 0006 的优化点，不是已经实现的「零稳态分配」。

### 1.3 裁剪

**v0 规则：damage 与 paint 只裁到 viewport，不做祖先/父级 clip。**

- rasterizer 的 clip 栈根是目标全屏；`paint_damage` 对每个 damage 区域 `PushClip(region)`。
  这是唯一的 clip 层。
- damage 的物理矩形由 `PhysicalRect::from_logical` 统一产生并裁到 viewport；paint 用同一
  函数得到每个节点的矩形。二者取整与视口裁剪规则一致。
- **溢出是允许且不可静默丢弃的**：子节点超出父 bounds 时，仍按自己的 bounds 绘制并进入
  damage。paint 遍历不能因为某个节点/祖先不与 damage 区域相交就剪掉整棵子树——一个完全
  位于父 bounds 之外的溢出子节点可能正是 damage 区域里唯一需要重画的内容。
  `v0_clip_rule_paints_and_damages_overflowing_children` 固定了这一点（第二个溢出子节点与
  父 bounds 不相交，仍被绘制并在 fill 变化后正确 damage/重绘）。
- 代价是每个 damage 区域会遍历可见树（不因祖先裁剪而剪枝）；这是 v0 用正确性换简单性的
  选择，节点数量有上限，后续可加子树 bounds 缓存。
- **未实现**：父节点/容器边界裁剪、圆角 clip、scroll clip、clip 与滚动 damage 的关系、
  z-index 排序。祖先/滚动 clip 由 0009（裁剪模型）与 0011（ScrollView）补齐；届时 damage
  与 paint 必须共用同一套 clip 几何。

### 1.4 像素格式与取整

`PixelFormat`：

| 格式 | 每像素字节 | 备注 |
| --- | --- | --- |
| `Rgb565` | 2 | 16-bit 5-6-5，little-endian（低字节先） |
| `Rgb565Swapped` | 2 | 高字节先；多数 SPI LCD 需要 |
| `Rgb888` | 3 | 8-8-8 |
| `Rgba8888` | 4 | 8-8-8-8，straight alpha；不透明输出写 alpha=255 |

- 软件 alpha 混合按 straight alpha 对目标 RGB 混合；目标本身没有保存独立 alpha 的语义
  （RGBA8888 写 255）。
- 逻辑→物理转换：`PhysicalRect::from_logical(rect, scale, viewport)`，origin 向下取整、far
  edge 向上取整，再裁剪到 viewport。其他层不得重复使用不同取整规则。
- 不考虑旋转、屏幕缩放算法、subpixel、抗锯齿、圆角、渐变、阴影、图片、矢量。

### 1.5 Surface 与 DMA

详见 [01-contracts §F](01-contracts.md) 和 [surface.rs](../../crates/embedded_ui_render/src/surface.rs)。

- 当前 `Surface` 是**同步**的：`begin` 成功 → `flush(region, PixelWindow)` → `end`；
  `flush`/`end` 失败调用 `abort`。`begin` 本身失败说明事务尚未开始，Runtime 不调用 `abort`，
  damage 保留供下一次从 `begin` 重试。
- `PixelWindow` 暴露区域的行 stride、origin 和 format，`row(i)` 返回区域内：`data` 是整个
  framebuffer 的借用，但调用方通过 API 读取的只有该区域；驱动不需要自己计算偏移。
- `Persistence::Persistent` 可复用旧像素；`Transient` 有 damage 时整屏；`needs_redraw` 是
  内容丢失查询，成功 `end` 才清除。
- 异步 DMA/双缓冲**尚未设计成 API**。以后再定义 `submit()/completion`，并强制 in-flight
  像素所有权：提交后、完成前不得覆盖同一缓冲区域。当前禁止把 `PixelWindow` 的引用保存到
  `flush` 返回之后。
- 生产级 SPI/DMA 驱动、旋转、多 surface、safe area 不属于 v0 当前实现。

## 2. 内存模型

### 2.1 原则

- **v0 允许 alloc**。不承诺 zero-allocation，更不承诺所有状态在栈上。
- **可控增长**：节点、深度、绑定、事件、damage 区域、draw command、文本缓存等有显式上限；
  超限是类型化错误，不能 OOM/panic；damage 满时合并，不丢区域。
- **分配有归属**：每处分配的所有者/生命周期写入代码注释或文档；热路径（每帧）的分配要
  可被计数并逐步消除，不能用宿主性能掩盖 MCU 成本。
- **不把 Bevy 的现有实现当作核心运行时**：我们不改造/优化 bevy_ecs 的内存；但 core 自己
  不引入新的隐式 `std`/线程/锁。

### 2.2 当前实际分配与上限

| 位置 | 当前行为 |
| --- | --- |
| `UiTree<D>` | `Vec<Slot<D>>` 按需增长；节点数由 `UiTree::new(max_nodes)` 限制，超限返回 `TreeError::Capacity`；`UiLimits.max_nodes` 默认 256 |
| 布局 | 每次 `compute_layout` 分配可达节点 `Vec`、Taffy 节点、Taffy 镜像、absolute 矩形 `Vec` 等临时缓冲；未计数 |
| 节点移除 | `Ui::remove_subtree` 先收集子树 id（`Vec`），再释放节点、释放相关绑定并触发 `full_repaint`（不保存旧子树几何）；`reparent` 为被移动子树收集节点并标记 paint 失效（`Vec`） |
| Damage | `DirtyRegions<8>` 固定数组；满时合并；不分配 |
| 绑定 | `BindingTable` 按需 `Vec<Slot>`；`UiLimits.max_bindings` 默认 64，超限 `BindingError::Capacity`；`remove_subtree` 释放指向被删节点的绑定 |
| Damage 变更记录 | `take_layout_changes`/`take_paint_dirty` 取得 `Vec`（`mem::take` 后由调用者释放）；未计数 |
| Draw list | 每个 damage 区域新建 `Vec<DrawCommand>`（可带 capacity）；未限制/计数 |
| 文本 | `TextWidget`/`ButtonWidget` 的内容为 `String`，`set_text` 改变长度时会分配/缩容（`clear`+`push_str`），字形数据是静态表，无字形缓存；Slider 无文本（值由宿主绑定到 Text 或直接读取） |
| 像素目标 | `FrameBuffer` 一次性 `Vec<u8>`，大小 = 宽×高×bpp；没有内部 resize 支持 |
| Surface | 由平台/适配器负责；测试 recorder 保存拷贝用于断言 |
| Input 队列（0005） | `Ui` 内 `VecDeque<UiEvent>`，上限 `UiLimits.max_events`（默认 32）；连续同 pointer `PointerMove` 在入队时合并；满时 `InputError::QueueFull { capacity }`，不静默丢弃；`process_events` 逐条 drain；`dispatch_event` 是 enqueue+process 的便捷入口 |
| Action 队列 | `Ui` 内 `VecDeque<UiAction>`，上限同为 `UiLimits.max_events`（0004 的固定 16 已移除）；满时 `ActionError::QueueFull { capacity }`，不静默丢弃；`remove_subtree` 清理已删子树的入队动作；Bevy adapter 每帧在 Actions 阶段 drain；`UiAction` 含 `f32` 故只派生 `PartialEq` |
| 焦点/capture 状态（0005） | `Ui` 内固定大小的 `Option<NodeId>`/`Option<Capture>`（focus、hover、capture、pressed、key_pressed），无堆分配、无每节点状态表；focus/hover/capture/disabled 状态在节点删除/隐藏/禁用时清理 |
| Bevy adapter（0004） | `UiBindings` 每个 source 类型一个 `Vec` 条目 + 投影闭包（`String`/`Color`，仅变化源求值）；`UiStatus::errors()` 有界 8 条；`UiSurface` 非 Send resource；`UiRuntime`/`UiFrameBuffer` 是 newtype，不复制数据 |

**当前已实现的上限**：`max_nodes`（256）、`max_bindings`（64）、`max_events`（32，输入
事件与 action 队列各一份）、固定 `DirtyRegions<8>`、单个 pointer capture / 焦点节点、
`UiStatus` 有界错误日志 8 条。
**归属决定（0003 记录；0004 的更新见下）**：

- 事件 / action 队列 → **0005 已落地**：`UiLimits::max_events`（默认 32）同时约束输入
  事件队列与 action 队列；`ACTION_QUEUE_CAPACITY = 16` 已删除；超限分别返回
  `InputError::QueueFull` / `ActionError::QueueFull`（capacity = `max_events`）。
- 树深 `max_depth` 与 draw command 上限 `max_draw_commands` → 0006 实现（字段放在
  `UiLimits`，draw command 限额由 render/paint 路径执行）；当前 `DrawList` 仍是无上限 `Vec`。
- 文本/字形缓存预算 → 文本里程碑 0008。

这些上限不在当前代码中，[STATUS](../STATUS.md) 有明确列示；不得当作已支持。

### 2.3 内存/预算的下一步

- 沿用 `UiLimits` 作为唯一应用可见预算对象，按 0003 的归属决定增量加字段（事件/action
  已在 0005 并入 `max_events`；深度与 draw command 在 0006，文本缓存在 0008）；每项有
  `Err(Capacity)` 类错误与测试。
- 记录分配计数/峰值（至少 host）；对 target 的堆使用做保守估计并标注「未测量」。
- 热路径减少 `Vec`/`String` 重新分配：scratch 复用、`InlineStr` 类栈缓冲（借鉴 VUT/mirui），
  但必须先测量，不可用「看起来更省」替代证据。
- damage 合并策略的 overdraw 需要计数：`damage` 面积、合并后面积、额外面积。

## 3. 文本

### 3.1 当前 v0

- `font8x8` 的 Basic Latin（U+0000–U+007F）8×8 位图：每行 byte，bit 0 为左边第一像素。
- `bitmap_text_size(text, scale) = (字符数 × 8 × scale, 8 × scale)`；`scale = 1,2,3...`。
  未知字符被跳过但仍占一个 cell。
- 文本是单行，无 wrapping、对齐（仅 Button 内居中）、字距、kerning、shaping、BiDi、CJK、
  IME、选择、光标、字形缓存。`Text` 的视觉宽高由测量参与布局；`set_text` 先比较字符串，
  变化才更新测量与 paint。
- 颜色/alpha 来自 `Color`；无字体栈或主题字重。

### 3.2 后续文本里程碑（T1，不在 v0）

需要单独 plan，不阻塞 0001–0005：

- 独立的测量/整形/光栅/缓存边界与容量；
- 字形缓存预算、字体子集/回退、CJK、IME、BiDi；
- 文本溢出/失败语义（保留旧值、返回 typed error）；
- 任何字形/整形依赖必须审查 `no_std`、alloc 与二进制体积。
- 可参考 mirui 的「有界文本容量 + 独立失败」与 VUT 的文本/accessibility 分层，但不能
  直接移植其大依赖。

## 4. 平台与宿主

### 4.1 当前

- macOS arm64 host，Rust 1.100.1；测试通过 `cargo test`。
- `riscv32imac-unknown-none-elf` 仅做了 `cargo check`：core（含/不含 Taffy）、render、widgets。
  这是编译证据，不是运行时、内存或实板证据。
- 示例 `examples/dashboard` 是 host 软件渲染，无窗口、无 Surface 生产驱动；输出 PPM 并用
  FNV-1a 哈希固定初始帧。
- **没有** ESP32-S3 代码、没有 SPI/LCD 驱动、没有 DMA、没有实板或 RTOS 验证。

### 4.2 首个硬件目标（0006+）

- 以 ESP32-S3 为第一目标，host 模拟的参数至少包括 240×240、RGB565（可能需要 swapped）、
  有限传输缓冲、SPI window 式局部 flush；
- 模拟端记录每帧 flushed region/字节数，不把模拟结果当实板结果；
- 实板是单独 gate：需要真实显示初始化/SPI 传输/时序/供电/帧缓冲内存的验证；
- 在此之前不宣称 RTOS 或裸机运行性能。

### 4.3 平台边界

- 平台适配器负责输入轮询/中断、显示驱动、DMA、时钟；Core 只接受归一化事件、`Surface`
  和显式时间参数（未来动画）。
- 不要求线程；默认单线程、由应用/BSP 外部驱动。`std::thread`、阻塞等待与墙钟不能进入 core。
- 后续若要 GPU（wgpu）、Web Canvas、Linux framebuffer，它们实现同一 Surface/Renderer
  语义，并独立放在后端/适配器 crate，不进入 Core 的依赖图。

## 5. 诊断与测试边界

当前可观察量：

- `Ui::layout_runs()`：布局 pass 次数（不表示耗时）；
- `Ui::damage()`：当前待确认的物理 damage 区域；
- `RenderStats { layout_ran, damage, flushed_regions, flushed_bytes }`；
- 测试 `RecordingSurface` 记录 region、宽度/高度、每行像素拷贝。

当前测试边界（详见 [STATUS](../STATUS.md) 和 [incremental.rs](../../crates/embedded_ui_widgets/tests/incremental.rs)）：

- core 单元测试（树代际/容量/cycle、布局、测量、隐藏、几何、damage 合并）；
- render 单元测试（格式 roundtrip、window row、clip、bitmap text、alpha）；
- widgets 集成测试（首帧全屏、局部文本更新、paint-only、测量重排与兄弟移动、失败重试、
  content loss、transient、容量错误、同值零工作、结构 add/remove/reparent、溢出子节点、
  `DirtyRegions<8>` 运行时溢出、布局失败、golden hash、revision 绑定）；
- 三个共享 crate 的 riscv32 target compile check；
- 尚无内存/分配/栈/耗时/二进制大小测量，也没有实板。

测试规范：

- 新行为必须有 unit 或 integration test；错误路径与成功路径同等重要；
- 期望不是「看起来对」：要断言 damage 区域、区域外像素不变、flush 次数、错误恢复；
- golden hash 变更要说明原因（字体/布局/渲染改动），不能随手重录；
- 只在文档/计划中写已通过测试的事实；未测试就标未验证。

## 6. 未来需要单独决策的点

| 主题 | 现有选择 | 何时重新评估 |
| --- | --- | --- |
| Q24.8 定点 | 不用；布局用 Taffy f32，边界转整数 | 在无 FPU 目标上有实测后 |
| 零分配 / no-alloc | v0 允许 alloc | 实测堆/碎片是阻碍时；先看容量预算 |
| 异步 DMA | v0 同步 Surface | 真实 SPI/显示驱动需要重叠传输时；先写所有权协议 |
| GPU / bevy_ui 桌面后端 | 不进入 core | 证明不产生语义分叉，并有单独 plan |
| 通用响应式图 / Computed | 不做 | 有真实共享派生与异步需求时 |
| 文本整形/CJK/IME | 不在 v0 | T1 文本里程碑 |
| 更多像素格式/旋转/缩放 | 仅四种 v0 格式 | 具体屏幕驱动需求出现时 |

相关：[01 契约](01-contracts.md) · [02 Bevy 集成](02-bevy-integration.md) · [STATUS](../STATUS.md)
