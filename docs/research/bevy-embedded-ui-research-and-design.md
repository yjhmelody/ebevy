# Bevy Embedded UI：vut 与 mirui 调研及架构设计报告

| 项目 | 内容 |
| --- | --- |
| 日期 | 2026-12-18 |
| 状态 | 调研 + 设计建议，尚未进入实现 |
| 目的 | 为取代「Portable Rust Game Runtime / Microforge」的新方向提供事实基础、架构契约和迭代顺序 |
| 参考快照 | `~/code/github/vut`（vut 0.3.1，crates.io 解包）、`~/code/github/vut-core`（vut-core 0.3.1）、`~/code/github/mirui`（v0.61.2，commit `beaedfe6`） |

> 引用约定：`vut@src/lib.rs:35-36` 表示 `~/code/github/vut/src/lib.rs` 第 35–36 行；`vut-core@…`、`mirui@…` 同理。行号以本次读取的本地快照为准。

---

## 0. 一页结论

**要做的东西比 mirui 小得多，但比「给 Bevy 加几个 widget」大得多。**

1. **vut 的价值是「Bevy 原生体验」**：`Widget::spawn` 把声明式组件直接长成 Bevy 层级；`Signal<T>` 是带类型的 ECS 实体句柄；资源绑定按 `Tick` 变化节流；`CachedLogicalBounds` 只在布局变化时更新；焦点、可访问性、手势、响应式等纯算法被放进 `#![no_std]` 的 `vut-core`。问题在于：**真正渲染 UI 的 `vut` 依赖 Bevy 0.20.1 的完整 UI/渲染栈**；`vut-core` 里那套 headless Taffy 布局与 draw command **没有接进主运行时**，只是一个孤立的小工具。它是很好的「Bevy 侧 API 与机制」参考，不是嵌入式底座。
2. **mirui 的价值是「把嵌入式 GUI 全链路走通」**：自有 ECS、保留式 UI 树、Q24.8 定点数几何、脏区/局部重绘、`Surface` 帧生命周期、有界容器、文本缓存预算，以及 README 中链接的 ESP32-C3 真机示例。它证明这些机制可以组合成可上板的产品。但它是 **344k 行源码、自有 ECS、宏 DSL、完整控件库、动态模块 VM** 的完整生态。把它搬进来等于 fork 另一个框架，与「基于 Bevy 生态」冲突。可以借**契约和约束**，不能搬实现。
3. **推荐架构一句话**：**Bevy 负责应用世界（Resource / Component / Observer / Schedule / Input），独立的 `no_std + alloc` UI Runtime 负责 UI 语义（保留树 / 绑定 / 布局 / 失效 / 绘制 / 呈现）；两边通过一个很薄的插件与句柄层连接。** 不要把 UI 树的几何、失效和绘制状态塞回 ECS；也不要再造一个 ECS。
4. **推荐的技术选择**：布局复用 Taffy **0.14**（与 Bevy 0.20.1 相同的主版本，避免两份布局依赖），几何在布局层用 `f32`，到像素边界才转整数；渲染**先做软件光栅化器 + framebuffer**，不拿 `bevy_ui` / `bevy_render` 当嵌入式渲染路径；内存先接受 **`no_std + alloc`**，只对节点、脏区、事件队列等上限明确的数据做有界容量与显式错误，不承诺 v0 零分配。
5. **第一版不做**：新 ECS、宏 DSL、动态加载/VM、完整主题系统、SVG/玻璃/3D/停靠、整套 widget 库、跨平台字体整形。第一版只证明一件事：**同一份 UI 定义，桌面预览与「ESP32 参数等价」的模拟显示端产生同样的布局和像素；一个数值变化只导致相关区域重新布局、重绘、flush。**

---

## 1. 调研范围与方法

| 对象 | 版本 / 快照 | `src/` 规模 | 许可 |
| --- | --- | --- | --- |
| `vut` | 0.3.1；crates.io 解包；`.cargo_vcs_info` 指向 `domenukk/tona` 的 `0a66a16` | 166 个 `.rs`，89,584 行 | MIT OR Apache-2.0 |
| `vut-core` | 0.3.1；同一次提交的 `crates/vut-core` | 41 个 `.rs`，23,368 行 | MIT OR Apache-2.0 |
| `mirui` | 0.61.2；git `beaedfe64a696f92d42b28f94434d73cc989d17c`，2026-12-12 | 1,177 个 `.rs`，344,138 行 | MIT |

规模按本地快照 `find src -name '*.rs'` 后用 `wc -l` 求和；包含内联测试，只是量级参考。测试密度另作静态统计：`vut`/`vut-core` 中约 143 + 52 个 `#[test]` 标记，`mirui` 的 `src`+`tests` 中约 4.9k 个 `#[test]` 标记、`tests/` 有 374 个 `.rs` 文件。这些不是官方测试数。

本次工作：

- 通读 README、`Cargo.toml`、模块文档与关键实现：VUT 的 `widget`、`signals`、`binder`、`bounds`、`lifecycle`、`focus` 和 `vut-core` 的 `headless`；mirui 的 `ecs`、`ui/layout`、`ui/dirty`、`render/command`、`render/renderer`、`surface`、`app/frame`、`core/reactive`、`core/bounded_vec`、`text` 与相关中文文档。
- 做了一次**只读的可行性探针**：用临时 crate 以 `default-features = false, features = ["alloc", "taffy_tree", "flexbox"]` 引入 Taffy 0.14.0，`cargo check --target riscv32imac-unknown-none-elf` 通过。它只说明「Taffy 0.14 可以在裸机 target 上编译」，不说明运行时内存、性能或实板结果。
- **没有**运行两套仓库的完整测试，也没有做性能/体积基准。下文所有「实现已支持」的判断来自源码，不来自实机；涉及时会明确标注。

---

## 2. vut 调研

> 这里先看 `vut` 和它的 `vut-core`。`vut-core` 在另一个本地目录，但版本与提交相同，是同一个工作区的核心 crate。

### 2.1 它是什么

- `vut` 是面向 **Bevy 0.20.1** 的跨平台 UI toolkit；依赖特性直接列出 `bevy_ui`、`bevy_ui_render`、`bevy_render`、`bevy_sprite`、`bevy_text`、`bevy_picking` 等（`vut@Cargo.toml:164-181`）。默认特性包含 `std` / `bevy_ui` / 各类 widget / glass / svg（`vut@Cargo.toml:60-75`）。
- `vut-core` 才是文档里所说的 `#![no_std] + alloc` 部分：它声明 `#![no_std]`，并 `extern crate alloc`（`vut-core@src/lib.rs:1-14`）。其模块包括颜色/OKLCH、设计 Token、SVG、SDF contour、spring/motion、responsive、navigation、focus、a11y、gestures、HUD solver，以及一个**可选**的 `layout` 模块（依赖 Taffy 0.14，`vut-core@Cargo.toml.orig:36-43,55-75`）。
- `vut` 的模块列表非常宽：animations、binder、bounds、docking、focus、navigator、portal、responsive、scroll、signals、states、theme、touch、widgets、accessibility……（`vut@src/lib.rs:8-55` 与后文）。
- 结论：**`vut-core` 是一个「与渲染器无关的算法库」，不是 UI 运行时；`vut` 的运行时是 Bevy UI 之上的一层。**

### 2.2 值得借鉴的设计

#### （1）声明式组件 = 往 Bevy 层级里 spawn

`Widget` trait 只有一个方法：`spawn(self, &mut ChildSpawnerCommands, &VutEnvironment) -> Entity`（`vut@src/widget/mod.rs:7-12`）。`WidgetTuple` 为元组做 blanket impl，于是 `Row [ A, B, C ]` 这种「JSX 式」组合可以没有 `with_children` 闭包（同文件 14 行起）。`vut!` 宏和 `#[derive(VutWidget)]` 在其上提供 builder 语法。

可借用的是**「组件即构造树」的 API 形状**：友好 API 的职责最终只是生成/修改 Runtime 的节点，而不是制造另一套组件模型。需要注意 vut 的 trait 签名直接依赖 `ChildSpawnerCommands`，这正是它无法在离开 Bevy 的地方复用的原因。

#### （2）Signal 是带类型的 ECS 实体句柄

`Signal<T>` 是一个 ECS 实体；`SignalId<T>` 是 `Copy` 的 8 字节强类型句柄（`vut@src/signals/mod.rs:1-2,102-110`），用 `PhantomData` 防类型错配，且可零成本转成 `Entity`。`SignalEq` 对 `f32::NaN` 有特殊相等处理，避免 `NaN != NaN` 造成每次 `OnChange` 都误触发（同文件 20 行起）。`OnChange<T>` 是基于 Bevy Observer 的触发器。

值得借鉴的是「**类型安全句柄 + ECS 实体身份**」这个组合，而不是具体的闭包实现。对于 Bevy 侧，信号完全可以先退化成普通 Resource + `Changed<T>`，等有真实需求再升格为独立的 `Signal` 组件。

#### （3）变化门控的资源绑定：不做事就不分配

`binder` 模块明确写了三件事：绑定直接挂在目标 widget 实体上，没有包装实体；只在 `Res<R>` 变化时同步；文本先写进栈上的 `InlineStr<64>`，稳态零堆分配（`vut@src/binder/mod.rs:1-6`）。`TypedResourceLensSlot<R>` 记录 `last_seen_tick: Tick` 和批量更新列表（同文件 34-42 行）；`VutBinderPlugin` 在 `bevy::ui::UiSystems::Layout` 之前运行（同文件 95-100 行）。

可借鉴的是一套**「变更源 → 变更 tick → 只处理变化者」**的绑定适配器；这比「每帧遍历所有绑定、比较所有状态」更适合低资源设备。注意它的 per-frame 分配被压到了 `Vec` 工作区与栈缓冲，但并没有做到「全程无分配」；这是正确、可验证的目标，而不是口号。

#### （4）派生几何缓存只在布局变化时更新

`CachedLogicalBounds` 只在 `Changed<ComputedNode>` / `Changed<UiGlobalTransform>` / `Changed<GlobalTransform>` 时从 Bevy 的物理像素布局结果换算成逻辑像素 AABB；所以 docking、拖放、portal、空间焦点遍历在空闲帧不做 HiDPI 数学（`vut@src/bounds/mod.rs:1-6,106-120`）。结构是 `min/max/center/size`、是否有效、上次 inverse scale。

**这张「派生量 + 脏标记」的缓存表是嵌入式 UI 应当坚持的模式。** mirui 的 `VisualDirty`（见 §3）是另一种表现形式：布局完成后才缓存几何，命中测试/焦点/绘制都读缓存而不是每帧现场算。

#### （5）与渲染器无关的「难逻辑」放在 no_std core

`vut-core` 有 focus 的 2D 空间遍历、focus trap 栈、roving tabindex、AccessKit 节点投影、BiDi/RTL 逻辑几何、手势求解器、viewport 折叠加安全区等。这部分在主机和嵌入式可以共享语义，且不依赖 GPU。它和 `vut` 之间的分工，是我们「core 不依赖 Bevy / 渲染器」的先例。

#### （6）区分「影响布局的变化」和「只影响画面的变化」

README 的 game HUD 一节强调 HUD 每帧变化走 `UiTransform` / 材质 uniform，避免触发 `Changed<Node>` 导致的 Taffy 重排（`vut@README.md` 的「零布局抖动」小节）。这个原则比任何具体控件都重要：**文字/尺寸/显隐属于 Layout Invalidation；颜色/变换/透明度属于 Paint Invalidation；二者不能混用。** 我们的 Dirty 契约里必须有这种分级。

#### （7）插件预设与 feature 包

`VutPluginConfig::studio()` 与 `game()` 分别控制是否为每个 `Node` 挂 3D transform、是否启用 idle throttler（`vut@src/lib.rs:274-303,305-345`）。插件按需添加系统，重量级模块用 Cargo feature 隔离（`widgets-hud`、`glass` 等）。这说明一个现实做法：**默认配置要按场景分档**，不要为了 demo 把所有子系统都塞进默认安装。

### 2.3 对嵌入式目标而言的缺口

1. **no_std 只到 `vut-core`**。真实 UI 的布局、绘制、输入都在 Bevy 0.20.1 的 UI/渲染栈里：`vut` 的 Bevy 依赖特性包含 `bevy_ui_render`、`bevy_render`、`bevy_text` 等，默认特性还包含 `std`（`vut@Cargo.toml:60-75,164-181`）。因此它不能作为 MCU 上「同一份 UI 运行」的路径。
2. **headless 布局没有接入主运行时**。`vut-core` 的 `headless` 只有 `UiDrawCommand::{RoundedRect, GlassRect, Text, PushClip, PopClip}` 五种命令（`vut-core@src/headless/mod.rs:24-64`）；`HeadlessUiTree::compute_and_emit` 计算完整 Taffy 布局并递归地 `Vec::push` 命令、为文字 `String::clone`（同文件后半段）；没有 widget 状态、没有输入/焦点、没有响应式绑定、没有脏区/局部刷新。我们在 `vut/src` 和 `vut/examples` 中没有搜索到 `HeadlessUiTree` / `UiDrawCommand` / `vut_core::headless` 的使用。它证明 Taffy 可以 no_std，不证明 vut 的 UI 运行时可以 no_std。
3. **没有自己的 Surface / 局部刷新/ DMA 生命周期**。低功耗 `throttler` 是桌面 studio 的 idle 休睡，不是「脏区→局部 flush」。
4. **依赖不轻**。`vut-core` 即便 no_std 也依赖 `glam`、`libm`、`serde`、`accesskit`；SVG 打开时还有 `kurbo`、`roxmltree`、`svgtypes`（`vut-core@Cargo.toml.orig:21-53`）。它没有承诺固定容量/零分配：`alloc` 是默认 feature，核心字符串、路径等大量使用 `Vec`/`String`。
5. **API 面积大且与 Bevy 内部强耦合**。166 个源文件、几十种 widget；`Widget::spawn`、`observe`、`Arc<dyn Fn(&mut Commands)>` 这类 API 依赖 Bevy 的 `Commands`/observer 体系。这是一个产品级 Bevy UI toolkit 的合理成本，但不是我们想先验证的最小内核。
6. **可移植的只有思路，不是代码**。把 vut 的某个组件搬走，几乎要连带搬 Bevy UI 的 Node、布局、渲染、picking、text。真正能搬的是 `vut-core` 的独立算法；但如果我们的 core 用 Taffy 与自己的一套树，就连这些也要按我们的契约重写。

### 2.4 我们准备借鉴的 VUT 点

- 类型安全、可复制的 UI 句柄（不一定要和 `Entity` 同构）。
- 以 `Changed` / tick 为门控的绑定同步，而不是每帧全量比较。
- 派生几何缓存 + 严格失效；布局影响和画面影响分开。
- 纯逻辑（焦点遍历、命中测试、空间导航）用不依赖渲染器的 core 实现。
- feature/插件预设分档。
- 用 headless ECS 测试驱动 widget；VUT 的 `VutTestHarness` 是好的测试思路。

---

## 3. mirui 调研

### 3.1 它是什么

`mirui` 自称「`no_std` ECS-driven UI framework for embedded, mobile, desktop, and WebAssembly」（`mirui@Cargo.toml:1-14`）。它把一整条链路放在同一个 crate/workspace 里：

- 自有 ECS：`World`、`Entity`（id+generation）、组件存储、Query、System 调度（`mirui@src/lib.rs:66-85` 的 module map）。
- 自有 UI：保留式树、`ui!` DSL、`#[compose]`/`#[model]`/`#[view]` 宏、`SystemSlot` 阶段调度、布局、命中、焦点、文本输入。
- 布局：自研 Flexbox + absolute，Q24.8 定点数（`mirui@src/types/fixed.rs:1-35`；`src/ui/layout/`）。
- 渲染：`DrawCommand<'a>`、`Renderer`、`RendererFactory`、CPU 软件光栅器、SDL/GPU/WGPU/Web Canvas/Linux framebuffer 等后端。
- Surface：显示 + 输入 + flush 生命周期（`mirui@src/surface/mod.rs:144-256`）。
- 响应式：`Signal<T>` / `Computed<T>` / `Effect`、Model 的 `#[observe]` 字段、事务化发布（`mirui@src/core/reactive/mod.rs`；`docs/zh/state-management.md`）。
- 文本：`textflow-rs` 整形、字体、字形缓存、有界文本布局容量（`docs/zh/typography.md`）。
- 更外层还有：主题、动画、导航、SVG、表格、拖放、热更新 VM（`mirvm`/`mircc`）等等。

**规模是判断的一部分**：`src/` 下 1177 个 `.rs`、34.4 万行；仅 `src/ui` 约 6.5 万行，`src/render` 约 4.2 万行，`src/core` 约 3.5 万行，`src/input` 约 2.5 万行，`src/surface` 约 1.7 万行（不计 gallery）。默认 features 是 `quad-aa` + `log-stderr`，而 `log-stderr` 会打开 `std`（`mirui@Cargo.toml:33-35`）；嵌入式要显式 `default-features = false` 再加需要的 feature。它是 **no_std + alloc**：`#![cfg_attr(not(feature = "std"), no_std)]` 且无条件 `extern crate alloc`（`mirui@src/lib.rs:87-89`），并不是「不用堆」。

### 3.2 关键机制

#### （1）保留式树 + 以 Model/字段为源头的响应式

用户写 `#[compose]` 树（`ui!`），在 `#[model]` 结构体上用 `#[observe]` 标记观察字段/派生方法。读取器在属性表达式里被读取时建立依赖；修改字段只在最终值变化时发布。一个可变方法返回 `Err` 时，丢弃本次通知和 effects（`docs/zh/state-management.md` 的「已注册的模型实例」）。数据流是：

```
model 字段写入 → 事务提交/相等比较 → 依赖它的 UI 属性失效 → 该节点（或子树）重验 → 局部重绘
```

可借的是 **「显式观察源 + 值相等门控 + 事务提交」** 这套语义。不要照搬它的完整运行时依赖图（有 `Rc`/`RefCell`/`BTreeMap`/容量分区，public surface 很大），但我们的绑定表必须有「读什么、什么时候读、值没变就不失效」的清晰规则。

#### （2）自有 ECS 与 SystemSlot：确定性阶段

Entity 是 `id + generation`（`mirui@src/ecs/entity.rs:4-10`），World 里是 `HashMap<TypeId, Box<dyn ComponentStorage>>` 等若干分配结构（`mirui@src/ecs/world.rs:466-480`）。系统调度用 `SystemSlot` 给出粗粒度优先级：`SimInput 50 → DeltaTime 60 → InteractionState 80 → Animation/Timer 150 → ScrollInertia 250 → LazyList/TabPages 350 → Normal 500 → PreRender 700`（`mirui@src/ecs/system.rs:538-577`）。

**我们不会导入第二套 ECS**；但应当学它的「命名阶段 + 固定次序」：Bevy 侧用 `SystemSet` 明确 `input → binding sync → layout → paint → present`，而不是让用户系统与渲染系统靠隐式 `.before/.after` 互相猜。嵌入式 side 则由外部驱动的 `tick()` 按同样顺序执行。

#### （3）Q24.8 的端到端整数几何

布局、命中测试、脏区都使用 `Fixed(i32)`（高 24 位整数、低 8 位小数；`mirui@src/types/fixed.rs:4-35`）。好处是无 FPU 的设备不依赖 `libm`，且坐标、像素边界和脏区比较有确定性；代价是代码处处要留意溢出、精度和显示缩放。

**我们的判断：v0 不采用 Q24.8。** 原因不是它不好，而是我们既要复用 Taffy（浮点 `f32`）又要保持布局行为与 Bevy 一致；在边界上同时维护两套数值体系会增加转换与测试成本。先在**布局层用 Taffy 的 f32**，在「逻辑矩形 → 物理像素矩形」边界做一次确定性取整与 clip，之后所有 dirty/surface/DMA 代码只用整数 `u16/i32` 矩形。若以后实测表明无 FPU 目标的软浮点成本不可接受，再评估把布局后端换成定点实现（或只保留 integer rect 输出）。这是一个需要基准后才能翻案的决定。

#### （4）布局：自有 Flexbox + 绝对定位

`LayoutStyle` 包含 direction、wrap、justify、align、padding、gap、width/height/min/max、grow/shrink、position、left/top 等（`mirui@src/ui/layout/node.rs:1-112`）；布局是 `measure_node` → `compute_node` 的两阶段实现。**不要照抄**：Taffy 已经历更多场景，且 Bevy UI 也用它；我们只需在自己的 §布局契约里定义支持的 style 子集并映射到 Taffy 0.14。

#### （5）脏区分层：`Dirty` 与 `VisualDirty`

`ui/dirty.rs` 的模块文档明说：脏是 per-entity 的，没有自动 parent→child 传播；父节点被标脏只贡献它自己的矩形；全局变化才调用 `mark_subtree_dirty`；transform damage 会影响后代但不让后代内容失效（`mirui@src/ui/dirty.rs:1-5`）。`VisualDirty` 的状态区分「布局后待绘 / 已准备 / 仅 transform / 新节点」等（同文件 28-37 行）；`Dirty::prepare` 会把 layout dirty 合并进图片 dirty 状态。

这套「**布局脏与画面脏是两件不同的事；状态机记录处理到哪一步**」正是我们要的。它避免把所有失效都变成整树重算，也避免把 ECS 的 change detection 直接当成布局依赖图。

#### （6）脏区集合、合并与物理化

- `RegionSet<const N>` 用固定数组 `[Rect; N]`；满了之后取「合并代价最小」的一对矩形求并，再合并能够组成矩形的相邻并集（`mirui@src/ui/dirty/regions.rs:5-60`）。
- `DIRTY_REGION_CAPACITY = 8`，`DIRTY_PLAN_RECT_CAPACITY = 16`（`mirui@src/ui/render_system/damage.rs:479-480`）。`PhysicalDamage::coalesce_redraw` 还会按面积代价合并稀疏的小块，并把额外面积控制到原始面积的 1.5 倍以内（`mirui@src/ui/dirty/physical.rs`）。
- 关键语义：**收集脏区不清空像素、不确认帧；只有成功提交才确认**。`App::render_dirty` 先准备文本/几何，收集 dirty；若有 full-redraw 条件（`needs_redraw`、transient surface、root 重新可见等）则整屏；然后 `begin_flush`、按物理脏区绘制、`end_flush`；任何一步失败会 `abort_flush` 并把计划留到下次（`mirui@src/app/frame.rs:409-470,481-630` 附近）。`Surface::needs_redraw` 是「内容丢失，需要重画」的查询，查询本身不消费请求，成功 `end_flush` 才确认（`mirui@src/surface/mod.rs:242-245`）。

这是整个调研里**最值得直接继承的语义**。它是长期实机打磨出来的失败路径：失败保留 dirty、成功才确认、查询不吞请求。

#### （7）Surface 生命周期

`Surface` trait 的要点（`mirui@src/surface/mod.rs:144-256`）：

- `display_info`、逻辑/物理尺寸与 scale（`viewport` / `physical_size`）；
- `flush(PhysicalRect)` 由 App 负责把逻辑脏区换算成物理区；
- `begin_flush` / `end_flush` / `abort_flush` 构成帧事务；
- `persistence()` 区分 Persistent 与 Transient backbuffer（Transient 有脏就必须整屏）；
- `redraw_strategy()`（Adaptive / BoundingBox）；
- `needs_redraw()`（内容丢失，不等于有脏）；
- `buffer_count()`（多缓冲时用于 dirty mirror）；
- `poll_event()` 将输入也放在 surface 层（这使输入与平台更贴合，但也会让 surface 接口变大）。

`FramebufSurface` 持有整屏 `Vec<u8>`；flush 回调签名是 `FnMut(&[u8], PhysicalRect)`，即**传整块 buffer + 脏区矩形**（`mirui@src/surface/framebuf.rs:12-28,106-108`）。驱动必须自己按 stride 切行（`docs/zh/quickstart.md` 的 `porting` 示例）。它同时提供 `RGB565` / `RGB565Swapped` 等格式。`FramebufferAccess` 让 CPU renderer 直接拿到整块帧缓冲。

**我们可以改进的一点**：v0 的 flush API 不要把「整块 buffer + 区域」留给驱动自己算——很容易在 stride、行对齐、字节序上出错。改为传一个有明确全貌的 `PixelWindow { data, stride, format, origin }`（或等价的 `&[PixelRow]` 抽象），区域像素的寻址由 runtime 负责。这样驱动只做「把这一块发出去」。

#### （8）有界内存是「选择性的」，不是全局保证

`BoundedVec<T, N>` 是真正的 inline 固定容量，满了返回 `Err(value)` 而不是分配（`mirui@src/core/bounded_vec.rs:1-45`）。脏区数组、文本布局容量（`TextLayoutCapacity`、`TextLayoutLimits`、`with_text_layout_capacity`）都是显式容量；但与此同时，`World`、`Signal`（`Rc<RefCell<...>>` + `Vec`，`mirui@src/core/reactive/mod.rs:1129-1132`）、模型树、缓存仍大量用 `Vec`/`HashMap`/`Box`/`Rc`。所以它的正确表述是：**「no_std；关键热路径和部分数据结构有明确容量；其余用 alloc；容量吃紧有显式错误/统计」**。

这给了我们一个务实的目标：**v0 允许 alloc，但把「会无限增长的东西」列成配置项并让超限显式失败**（节点数、树深、脏区、事件、draw command、绑定、文本缓存）；不以「零 alloc」作为验收门槛。

#### （9）文本：独立引擎、独立容量、独立失败

mirui 的文本栈依赖 `textflow-rs`（`mirui@Cargo.toml:26`），内置默认 8px ASCII MIRX 字体、字体回退、`FontProvider`、字形缓存与局部重绘；文本布局有自己的 `TextLayoutLimits`、`TextLayoutCapacity`，可以预分配；`Text`/`Button` 的内容可以用 `capacity` 固定容量，溢出保留旧值并报告 `TextContentError`；文本准备失败返回 `RenderError::TextLayout` 而不是悄悄画错（`docs/zh/typography.md` 相关小节）。

**教训**：文本不是「测量一下 `len * font_size`」；它应当被当成一个独立子系统的契约（测量、整形、栅格、缓存、失败语义）。v0 先做单行 ASCII/拉丁 bitmap，把接口与错误路径立住；中文、整形、BiDi、IME 后续再评估，不要在第一个里程碑承诺。

#### （10）Draw command 与 renderer 的分层

`DrawCommand<'a>` 大量借用切片（`GlyphRun { glyphs: &'a [...], font: &'a Font }`），避免每帧复制文本数据（`mirui@src/render/command.rs:84` 起）；`Renderer` 是后端实现，`RendererFactory` 为生产 renderer 的工厂，`RenderEngine` 还支持混合路由（例如 DMA2D 只接 blit，其余回退软件）。这套分层和「按能力的 fallback」是大型产品才需要的复杂度。我们只取最核心的两层：**UI 树 → 有序 DrawCommand → 像素**，并保住「命令列表是临时的、可复用的 scratch，不是持久状态」。

### 3.3 对 mirui 的成本判断

- **它的强项是完整和实战**：从 README 链接的 ESP32-C3 真机示例（官方 examples 仓库）、NuttX、Linux framebuffer/DRM、SDL、WGPU、Web Canvas 到文本容量、3D 效果、动态模块、测试，都是为产品服务的。
- **它的代价是耦合和体量**：要「基于 mirui」就得同时接受它的 `World`、`Entity`、`SystemSlot`、宏与 Model 身份、插件系统、运行时依赖。那不是「基于 Bevy 生态」。它是竞争对手/参考实现，不是底座。
- 它验证了「独立于标准库、自己掌控 UI 语义 + Surface 生命周期」的路线是可行的；也提醒我们**不要低估 UI 框架的规模**：它 34 万行仍只覆盖它想覆盖的平台与能力。

### 3.4 我们准备从 mirui 借的点

- 保留树 + 显式状态机（不是每帧立即绘制）；`Dirty`/`VisualDirty` 的「布局脏 vs 画面脏」分级。
- 失败可重试的 dirty 语义：查询不消费、成功提交才确认、失败保留。
- 有界脏区集合和代价式合并；物理像素区域的归一化。
- `Surface` 的帧事务、`persistence`、`needs_redraw` 这些能力的概念（但接口精简，并修正 flush 的像素视图）。
- 有界容器/预算与显式错误的设计语言；文本预算的教训。
- 软件光栅器优先、`DrawCommand` 与后端分离。
- 用 headless 截图/预览/测试来驱动迭代（它的 preview 与大量测试体现了这一点）。

---

## 4. 对照表

| 维度 | VUT | MIRUI | 对 Bevy Embedded UI 的结论 |
| --- | --- | --- | --- |
| 与 Bevy 的关系 | Bevy 0.20.1 原生 UI toolkit；widget 是 Bevy 组件/实体 | 不依赖 Bevy；自己的 ECS 与 App | Bevy ECS/App 是应用层唯一 ECS；UI Runtime 不另造 ECS，也不把 `bevy_ui` 当嵌入式渲染器 |
| no_std 范围 | `vut-core` 算法库；主 crate 用 Bevy UI/渲染栈 | 整个 crate 可 `no_std`（需关默认 feature）；仍依赖 alloc | Core `no_std + alloc`，不依赖 Bevy/渲染器；Bevy 适配层另行 feature |
| 响应式 | 类型安全 `SignalId<T>` + ECS 实体；资源 lens 按 `Tick` 变化 | Model 字段 `#[observe]` + Signal/Computed/Effect + 事务 | 先用 revision/变更门控的绑定表 + Bevy `Changed`；不在 v0 造通用响应式图 |
| 布局 | Bevy UI/Taffy；vut-core 另有未接入的 Taffy headless | 自研 Q24.8 Flexbox + absolute | 使用 Taffy 0.14（与 Bevy 同版本）；不要抄第二个布局引擎 |
| 几何 | f32（Bevy） | Q24.8 定点端到端 | v0 布局 f32，像素边界转整数；Q24.8 留作实测后的选项 |
| 增量/脏区 | 主要依赖 Bevy UI；`CachedLogicalBounds`；低功耗 throttler | 每实体 Dirty + VisualDirty、精确区域、物理合并、失败保留 | 直接借「两级脏 + 预算 + 失败语义」 |
| 渲染 | bevy_ui_render / 自定义 shader；没有嵌入式软件后端 | 软件光栅 + SDL/WGPU/Web/fb；DrawCommand 借用 | 软件渲染优先；DrawCommand + 后端契约；`bevy_ui` 只可能作为宿主侧可选项，不是 core 依赖 |
| Surface | 无自己的 surface 契约 | 完整 `Surface` 生命周期、persistence、needs_redraw | 借生命周期概念；缩小接口，flush 传 `PixelWindow` 而不是整块 buffer + 区域 |
| 内存 | 局部优化（InlineStr、Modifier、Arc 回调）；无全局预算 | no_std+alloc；部分有界（BoundedVec、脏区、文本）；大量 Vec/HashMap/Rc | 接受 alloc；显式容量 + 错误；不把「无分配」作为 v0 承诺 |
| 文本 | 依赖 Bevy 文本栈（平台能力好） | 自研 textflow 集成、容量与错误完善 | 单独做 Text 契约；v0 只做最小字形路径 |
| 规模 | 约 11.3 万行（vut + vut-core） | 约 34.4 万行 | 不抄产品规模；只做垂直切片 |
| 适合当我们… | Bevy API 与交互体验的参考 | 嵌入式 Runtime 语义与契约的参考 | **都不是底座；是两本参考书** |

---

## 5. 设计建议：Bevy Embedded UI

### 5.1 定位与不做什么

**定位**：Bevy 生态里的资源高效 GUI runtime。让 UI 能在 MCU / RTOS / Embedded Linux 上运行，并能在桌面用同一套模型预览；利用 Bevy ECS、App、Plugin、Schedule、Input 的开发体验，但不要求目标设备能运行完整的 `bevy_ui` / `bevy_render`。

**不做什么**：

- 不做新 ECS，不做新的通用游戏引擎；
- 不以完整 Bevy 3D 游戏移植为目标，不依赖 `bevy_ui`/`bevy_render` 才能画 UI；
- 不强制所有平台使用同一个 Renderer，但共享同一套 UI 语义与数据流；
- v0 不做动态加载/VM、完整主题、SVG/玻璃、3D 变换、停靠、导航栈、富文本、输入法、无障碍、整套 widget 库；
- 不承诺零分配、不承诺立刻支持中文整形；用明确限制和错误代替承诺。

**两层产品**（与之前的定位一致）：

1. **Embedded UI Core**：UI 树、绑定、布局、增量失效、输入/焦点、DrawCommand、Surface/Renderer 契约。
2. **Bevy GUI**：面向应用开发者的 builder/widget，Bevy 的插件、调度、事件和预览。它是 Core 的**使用者**，也是 Bevy 开发体验的入口。

### 5.2 为什么不是另外两条路

**A. 把 UI 节点全部做成 Bevy Entity/Component（vut 的方式）**：在一个世界里写查询、观察者最舒服，但它把 UI 的布局/绘制语义交给 `bevy_ui`；到了 MCU 你仍要另写渲染，且要面对 ECS 中大量「派生、每帧重算」的 UI 状态。vut 的 no_std 核心和它的 Bevy UI 运行时实际上是两套东西，正好说明「同一套 UI 语义走两条路」没有免费实现。我们会使用 ECS 作为应用层，但**不把 UI 的几何/失效/绘制缓存做成每个节点的一组组件**。

**B. 引入 mirui 那样的自有 ECS / 自有 App（或直接 fork mirui）**：这能最快获得一个完整嵌入式 UI，但等于切换生态：Bevy 的 Resource/Component、Observer、Plugin、Input、Time 都接不进来，使用者要在两套世界之间迁移；也不满足「基于 Bevy 生态」的定位。343k 行的维护成本不是小项目能承担的。

**C. 推荐：Bevy 应用层 + 独立的 UI Runtime 树（本文方案）**：唯一 ECS 是 Bevy ECS；UI Runtime 是 Bevy 的下层子系统，像一个「有自己内存布局的视图引擎」。Bevy 侧的实体通过很小的句柄/组件与 UI 节点关联，用户系统用 Bevy 的方式改状态；Core 可以在完全没有 Bevy 的 `no_std` 环境下单独工作（给 MCU 用）。

### 5.3 所有权边界

| 数据 | 所有者 | 理由 |
| --- | --- | --- |
| 业务状态（传感器值、设备配置、计数器、路由） | **Bevy** Resource / Component | 应用模型；利用 `Changed<T>`、Observer、序列化等生态能力 |
| UI 树结构（父子、顺序、显隐）、布局样式 | **UiRuntime**（`embedded_ui_core`） | 密集、需要稳定代际 ID、频繁结构变化；不是 ECS archetype 擅长的数据形态 |
| 绑定描述、源版本号、上次求值结果 | **UiRuntime** 的绑定表 | UI 语义；不等于 ECS 的 change detection |
| 计算后的布局框、文本测量缓存、布局缓存 | **UiRuntime** | 派生数据，由布局算法产生；ECS 不应每帧查询/重算 |
| 失效标记、脏区集合、待确认的 flush 义务 | **UiRuntime** | 渲染状态，不属于任何单个 widget |
| focus、pointer capture、事件路由队列 | **UiRuntime**（input/focus 子模块） | 平台无关的交互语义；Bevy 只做事件来源 |
| DrawCommand/绘制 scratch | **Renderer**（按帧临时） | 每帧派生、可复用、可丢弃 |
| 物理像素缓冲、DMA 传输、busy 状态 | **Surface / 平台适配器** | 硬件所有权；UI Runtime 不得提前覆盖未完成的缓冲 |
| 应用访问 UI 的句柄（例如 `UiHandle(NodeId)`） | 小型 Bevy 组件 | 只需把「实体 ↔ UI 节点」连起来，不复制节点状态 |

规则：**按「谁产生、谁失效、谁负责其生命周期」分配所有权。** 特别是：不要把 DirtyRegion 做成 widget 的 Component，不要把 Surface 塞进 widget 树，不要把 Signal 图当布局依赖图。

### 5.4 六个核心契约与数据流

下面先给数据流，再定义六个契约。为了可读性，名称是语义名，不锁定 Rust 标识符。

#### 5.4.1 一次稳态帧的数据流

```
平台输入 → UiEvent 队列（有界）
                │
                ▼
应用状态（Bevy systems / 外部 driver）修改
                │  通过绑定源版本 / Changed<T> / 显式 set 值
                ▼
        Binding 求值（只有变化的源）
                │  Invalidation::{Layout, Paint}
                ▼
   UiTree（节点、样式、widget 语义属性）
                │  ensure_layout()：仅在 LayoutDirty 时
                ▼
       Taffy 布局（f32）→ 节点逻辑 Rect；旧/新 Rect 比较 → Damage
                │
                ▼
  Paint 遍历（按 Damage 区域裁剪）→ 有序 DrawCommand
                │
                ▼
  软件光栅化器 → Target 像素缓冲
                │
                ▼
 Surface.begin → flush(region, PixelWindow) → end
                │ 成功后才 ack Damage；失败 abort 并保留
                ▼
            LCD / 模拟 display
```

顺序中有两个必须明确的点：

1. **命中测试前布局必须是新鲜的 `ensure_layout()`**。若上一帧状态改过但尚未布局，要先把布局结算，再用新几何做 hit test / focus；不能用旧几何派发事件（mirui 的 widget-events 文档也是这个原则）。布局失败时不派发空间输入。
2. **没有输入、没有绑定变化、没有失效时，不重新布局、不重绘、不 flush。** 动画/定时器是显式唤醒源；UI runtime 不拥有主循环，由宿主在事件或定时器到来时调用 `tick()` / `update()`。Bevy 侧的 `App::update` 由 Bevy 驱动；MCU 侧由应用/BSP 外部驱动。

#### 5.4.2 契约 A：Widget Tree

**职责**：保存 UI 的结构、布局输入和已解析几何；提供稳定节点身份；不负责绘制像素。

建议的数据形态（概念）：

```
NodeId { index, generation }             // 固定/可扩充节点表，删除后复用并校验代际
UiNode {
    parent, first_child, next_sibling,   // 或等价的有序子节点结构
    style: LayoutStyle,                  // 只含本项目支持的子集
    visible: bool,
    flags: { layout_dirty, paint_dirty },
    bounds: LogicalRect,                 // 布局输出缓存
    widget_data: ...                     // 或由 widgets crate 的旁表按 NodeId 存
}
```

- **树由 core 拥有**；`embedded_ui_widgets` 用旁表按 NodeId 存文本、按钮标签、slider 值等 UI 状态，tree 本身保持通用。
- API 必须提供：创建/插入/删除子树/重排子项/修改样式/可见性；所有修改都产生 Invalidation。删除携带后代的子树时，旧几何必须贡献 damage；旧 NodeId 因 generation 失效。
- 约束：有限节点数、有限深度（显式错误，不 panic/不无限递归）；不依赖 ECS、不依赖 `Rc` 关系；单线程可变访问（无内部锁）。
- 不负责：布局算法（见 C）、绘制（见 E）、把 widget 的语义显示出来（由 widgets + renderer 读取属性）。

#### 5.4.3 契约 B：Reactive Model / Binding

**职责**：把「应用状态变化」变成「哪些 UI 属性失效」；不拥有业务状态。

- 绑定表的一项大致是：`BindingId { node: NodeId, property: NodeProperty, source: BindingSource, last_seen_revision: Revision }`。它描述谁依赖什么，不复制整个应用模型。
- 求值发生在用户状态更新之后、布局/绘制之前；**按源 revision 或 ECS change tick 做门控**。不要每帧全量扫描比较所有 UI 属性；值不过等（含 NaN 安全）不产生失效。
- 绑定结果先写入节点的属性快照，再由属性决定 `Invalidation::{Layout, Paint}`：文字内容可能改变测量尺寸 → Layout；颜色 → Paint；`visible` 改变 → Layout + 子树 paint；一个属性改变只能发出它能证明的最窄失效。
- **不要造通用依赖图**。v0 可以由应用通过显式 `set_text` / `set_binding` 或 Bevy `Changed<Resource>` 适配器触发；不做 Computed/Effect。等异步派生、共享订阅出现真实需求再加。
- Bevy 适配：`Changed<Resource/Component>` 只用来知道「输入变了」；布局依赖的传播仍然由 UiRuntime 自己的规则处理（不能把 ECS change 当布局依赖）。
- 事务性：一帧内多次修改，尽量合并为最终值比较；同一帧保持稳定顺序（绑定表插入序或拓扑序），保证结果可复现。
- 回调：core 不存 `Arc<dyn Fn>` 式通用闭包；widget 发出语义事件（`Click(node)`、`ValueChanged(node, value)`）放进有界队列。Bevy 适配层再把它们变成 Bevy 事件/Trigger；MCU 端由应用轮询处理。这样才能让 core 不依赖 alloc 的闭包、少拷贝，也便于测试/回放。

#### 5.4.4 契约 C：Layout

**职责**：把样式 + 约束 + 文本测量结果变成节点的逻辑矩形；仅在需要时运行。

- 输入：根节点、视口逻辑尺寸、DPI/scale、内边距（padding）、树、测量回调（文本/图片等）。输出：每个节点的 `LogicalRect`（x, y, w, h）或「无布局」状态。
- **实现用 Taffy 0.14**（0.14.0 与 Bevy 0.20.1 的依赖主版本一致，避免两份 Taffy）。自己的 `LayoutStyle` 是公开契约（可裁剪的支持子集：flex row/column、gap、padding、宽高/最小最大/百分比、grow/shrink、align；绝对定位后置），在适配层映射到 `taffy::Style`。**不要让 `taffy` 类型出现在 core 的公开 API**，这样以后能换实现。
- **布局缓存与失效**：样式变化向祖先标 LayoutDirty；布局时只从最近的脏祖先重新计算；Taffy 的缓存可以复用干净子树，但外部必须自己决定「什么时候调 `ensure_layout`」。v0 可以先从根 `compute_layout`，但只在整个树有 LayoutDirty 时调用——绝不能因为颜色变化每帧重算。后续再优化为脏子树重算/显式增量。
- **文本测量是回调/缓存**：由文本引擎按 (文本, 字号, 字体) 返回测量；文本改变导致测量变化时必须让祖先布局失效。
- **数值边界**：Taffy 的输出为 f32 逻辑像素；在每个节点几何落定时统一取整成整数逻辑/物理矩形（与 clip 一致），之后 dirty、Surface、DMA 全用整数。避免「同一个几何有两条精度路径」。
- **错误**：布局失败（无根、超深、测量错误、无界节点）是可返回的错误；失败一帧不污染旧几何；空间输入不得用过期布局派发。

#### 5.4.5 契约 D：Dirty Tracking

**职责**：把失效原因转成「实际要重画的屏幕矩形」，并管理 flush 确认的账本。

分三层，不要合并成一个 flag：

| 层 | 含义 | 例子 |
| --- | --- | --- |
| Invalidation | 节点/属性需要重算什么 | 颜色变 → Paint；文本变 → Layout |
| Damage | 需要重画的逻辑矩形集合（含旧位置与新位置） | 文本旧 AABB ∪ 新 AABB，裁剪到视口/祖先 clip |
| Pending flush | 已画但未成功提交的物理区域/缓冲义务 | 发送超时、SPI 出错要重试 |

规则与不变量：

- **旧+新几何都算 damage**：位置移动、尺寸变化、删除子树，都要覆盖旧的和新的可见范围；被移动子树要覆盖旧/新子树范围。
- **容量边界**：`RegionList<N>` 有固定上限；满了用最小面积代价合并（或合并为外接框/整屏），但**绝不静默丢脏区**。合并后可能多画一些像素，这是用画面积换内存与区域数量；要有计数与测试。容量、策略可在配置里。
- **裁剪**：先裁到节点祖先 clip 与视口；屏幕外不进入收集。对 `clip` 的计算在绘制遍历中使用同一套矩形，避免 dirty 与 paint 剪裁不一致。
- **确认**：只有 `Surface::end` 成功才从 pending 中清除区域；`abort`/错误保留 pending。`needs_redraw`（内容丢失）或 Transient backbuffer 有 dirty → 全屏伤害；查询不消费。
- **空闲**：没有 pending 就不绘制、不 flush。不允许为了「看看有没有变」做无事件 tick 的全量扫描。
- 测试应能直接断言「这次改动引起的 flush 区域集合」以及「区域之外像素未变」。

#### 5.4.6 契约 E：Renderer

**职责**：把「树 + 布局 + widget 属性 + Damage」变成像素；不接触 SPI/DMA，不知道显示设备。

- 第一阶段只做 **CPU 软件光栅化**。后续可加 GPU/Web 后端，但它们实现同一套绘制契约，不反向污染 core。
- 绘制分两段：
  1. **Paint 遍历**：只遍历与每个 damage 区域相交的子树，按父先子后/绘制顺序产生裁剪后的 `DrawCommand`（填充矩形、边框、文字/位图等）。必须正确处理祖先背景、clip 栈、可见性；不相关的节点不产生命令。
  2. **Rasterize**：光栅化器消费命令写目标 buffer；支持 RGB565 / RGB888 / RGBA8888（至少，按需加格式）。首版不做抗锯齿/圆角/渐变，避免范围爆炸。
- DrawCommand 是**临时 scratch**：从固定/可复用缓冲中取，不进入长期状态。可以用借用（由树/文本数据借出）避免复制字符串；如果没有把握，可以先用拥有所有权的命令 Vec，但要在迭代中把每帧分配计数记录下来。文本不应为每条命令重新分配 `String`。
- 同一份命令契约在桌面和 MCU 上一致；桌面可以先把软件光栅结果上传成 Bevy 的 `Image` 纹理来显示（v0 可用 headless/文件快照，不要求窗口）。**不把 `bevy_ui` 节点作为渲染目标或嵌入式渲染路径**；`bevy_ui` 可在未来的桌面专用宿主里另做，但会带来语义分叉，需单独论证。
- 渲染器看不到 Surface；Surface 看不到 widget；二者之间只有「像素缓冲 + 物理矩形」的数据。

#### 5.4.7 契约 F：Surface

**职责**：拥有物理显示缓冲/传输的所有权；把一片物理像素安全地呈送到屏幕上。

建议一个精简概念接口（最终命名以 ADR 为准）：

```
SurfaceInfo { physical_size, logical_size, scale, format, persistence }
PixelWindow<'a> { data, stride, format, origin }   // 区域像素视图

trait Surface {
    fn info(&self) -> SurfaceInfo;
    fn begin(&mut self) -> Result<(), SurfaceError>;
    fn flush(&mut self, region: PhysicalRect, pixels: PixelWindow<'_>) -> Result<(), SurfaceError>;
    fn end(&mut self) -> Result<(), SurfaceError>;
    fn abort(&mut self);
    fn needs_redraw(&self) -> bool;   // 内容丢失，不是「有脏」
}
```

- **事务**：`begin` → 若干 `flush` → `end`；失败走 `abort`，不提交半帧。是否 `begin/end` 必选、以及返回值用 Result 的形式，可在 0001 定稿。
- **像素所有权**：`flush` 的借用只在调用期间有效（同步）。v0 明确是同步 flush。若以后要支持异步 DMA，需要 `submit() -> TransferId` + `poll()`/完成事件；在完成前，runtime 不得复用对应像素缓冲/区域（应双缓冲或等完成）。这是契约的保留扩展点——不要在 v0 做假异步，也不要让 DMA 提前释放/复用 buffer。
- **持久性**：`persistence = Persistent` 时局部像素可复用；`Transient` 时任意 damage 都要全屏重画。`needs_redraw` 用于内容丢失（sleep、被裁剪、重建）。两者不能混为一谈。
- **物理 vs 逻辑**：Surface 报告逻辑尺寸与 scale；runtime 负责把逻辑 rect 转成物理 rect，并做 clip。`PhysicalRect` 的边界由整数来保证。
- **格式**：至少 RGB565、RGB888、RGBA8888；支持 byte-swap 的 RGB565（很多 SPI LCD 需要）。`PixelWindow` 带有 stride 与格式，驱动不自行猜。
- **接口不做**：不在 Surface 里做焦点/输入事件解析（应在上层 Input 模块）；v0 的 Input 契约由单独的平台事件适配器提供，Surface 不做 `poll_event` 这样把输入塞进显示接口的混合体。

### 5.5 Crate / 代码组织建议

不要一开始就按之前草案拆 8 个 crate。按「真实依赖边界」和组织需要，建议首批 4 个：

```
crates/
  embedded_ui_core/      # no_std + alloc：UiTree、layout(taffy feature)、binding、invalidation、damage、input/focus、runtime
  embedded_ui_render/    # no_std：DrawCommand、clip、Renderer、Surface 契约；软件光栅化与 framebuffer 先作为模块
  embedded_ui_widgets/   # no_std + alloc：Text/Button/Container/Slider、builder、基础主题
  bevy_embedded_ui/      # std 默认；Bevy Plugin / Schedule / ECS 桥 / 输入适配 /（可选）桌面显示适配
examples/
  dashboard/             # 共享 view 代码 + desktop / mcu-sim 两个宿主
```

何时再拆：当出现真正的第二实现（比如另一个软件后端、DMA 专用 framebuffer、GPU 后端）时，再把 `embedded_ui_software`、`embedded_ui_framebuffer`、`embedded_ui_layout_taffy` 拆出；**如果拆出的 crate 只被一个实现使用，就先保持模块**。Core 不依赖 Bevy，是硬的依赖方向；`bevy_embedded_ui` 只是可选的上层适配。特征建议：`embedded_ui_core` 的 `std` 仅用于 host 测试/错误信息；layout 适配器 feature 化；widget 默认关闭重功能。

### 5.6 对外 API 的初步方向

目标是同时有「ECS 组件 API」与「友好声明式 API」，但先在 0004/0005 验证桥接与交互，不先写宏。

- **Runtime 句柄 API**（无 Bevy 也能用）：`UiRuntime::new(limits)`、`ui.add_text(...)` 等返回 `UiNode` 句柄；更新/事件队列都是显式方法。Bevy 之外（`no_std` 应用）直接使用这一层。
- **Bevy 声明式 API**：`app.add_plugins(EmbeddedUiPlugin::new(backend))`，用 builder 构造树：
  ```rust
  ui.column().padding(12).gap(8).children(|ui| {
      ui.text("Device Status");
      ui.button("Start").on_action(ActionId::Start);
      ui.text(temp_binding);
  });
  ```
  `on_action` 不把闭包塞进 core；它产生语义 action，Bevy 适配层转成事件/observer。树的句柄可以被应用系统持有并更新。
- **Bevy ECS 组件 API**：在证明「树 ↔ ECS 句柄」桥接稳定后，再提供 `UiRoot`、`UiNodeRef` 等组件，让 ECS 系统可以通过句柄查询/更新属性。v0 不承诺「每个 widget 的每个属性都是一个 Component」——那会把 UI 派生状态重新变成 ECS 的负担。
- **Signals**：先做「Bevy Resource `Changed<T>` → binding」的适配；typed Signal 组件/`OnChange` 作为后续糖。不要一开始复刻 mirui 的 Model/Computed/Effect，也不要一开始复刻 vut 的 `SignalId<T>` 全量 API。

---

## 6. 关键决策与待验证假设

| 编号 | 决策 | 依据 | 何时需要复审 |
| --- | --- | --- | --- |
| D1 | Core 采用 `no_std + alloc`，不采用 no-alloc | mirui 的实践与 Taffy 的 alloc 现实；Taffy 0.14 已在 riscv target 编译通过 | 当真实 MCU 的堆预算/碎片成为阻碍时；审视容量 |
| D2 | 用 Taffy 0.14 作唯一布局实现；不写第二套 layout | 与 Bevy 0.20.1 同主版本，减少行为差异；vut-core 也选它 | 若有充分数据证明 Taffy 浮点/递归/体积不可接受，再考虑定点/自研 |
| D3 | v0 不用 Q24.8，布局用 f32，像素边界转整数 | Taffy f32 是现实；避免双精度体系成本 | 做性能基准后可重新考虑 |
| D4 | 独立 UiTree；Bevy ECS 只做应用层；通过薄句柄桥接 | 不复制 mirui 的 ECS，不把全部 UI 状态变 Bevy 组件 | 若 ECS 句柄 API 的同步成本被证明可接受/更自然，可评估更多 ECS 化 |
| D5 | 软件渲染优先；`bevy_ui`/wgpu 不进 core 依赖 | 目标是嵌入式；VUT 的路线正好说明 `bevy_ui` 不能当 cross-target 基础 | 桌面端要原样 Bevy 视觉时，评估可选的桌面后端（不改变语义） |
| D6 | 先不做通用响应式图；用 revision/变更门控绑定 | VUT binder 证明「按变化处理」可行；mirui 的通用图成本高 | Computed/Effect 有真实需求时再设计 |
| D7 | Dirty 用固定上限 `RegionList<N>`；满了合并/升级全屏，不丢弃 | mirui 的 DIRTY_REGION_CAPACITY=8 经验 | 根据应用/面板测量调参；策略可配置 |
| D8 | Surface flush 传 `PixelWindow`，不传整块 buffer | 避免 mirui 的 stride 手工切片错误；接口更易做 DMA 所有权 | 如果多个现有驱动只读全屏可加 helper，不改变语义 |
| D9 | v0 文本只做单行 bitmap/ASCII 子集 | 文本是最大坑；先立契约与失败语义 | 0005/0006 后评估 fontdue/textflow-rs，中文是单独里程碑 |
| D10 | 不做宏 DSL / VM / 主题 / 大规模 widget 库 | 先把 6 契约 + 垂直切片跑通 | 有真实用户与需求后 |

**待确认的问题**（会影响 0001 之后的工作）：

1. 第一个实板是否就是 ESP32-S3？其分辨率/屏幕控制器/SPI DMA 约束（RGB565、行对齐、是否支持局部窗口写）会决定 Surface 的细节和 0006 的模拟参数。
2. 是否接受 v0 的 `no_std + alloc` 与 Taffy f32（D1/D2/D3）？如果要求「首版就必须 Q24.8 / 无堆」，计划与范围需要重估。
3. 桌面第一版是否接受「软件光栅结果作为 Bevy 纹理显示 / 或先 headless 文件快照」作为预览，而不是直接用 `bevy_ui` 复刻？推荐前者，保证桌面与 MCU 的语义同源。
4. 中文文本与输入法是否必须在第一阶段出现？如果不是，建议按 D9 推迟；如果是，需要单独立项（字体子集、字形缓存、整形、输入法、容量预算）。

---

## 7. 风险清单

| 风险 | 说明 | 对策 |
| --- | --- | --- |
| 范围失控 | mirui 34 万行、vut 11 万行都说明 GUI 框架会无限长 | 用 §8 的退出条件卡住每个迭代；非目标写进 PRD/决策 |
| `no_std` 只是「能编译」 | Taffy 用 alloc/f32；堆碎片、栈深、libm 成本未验证 | host 测试 + riscv check + 分配计数/栈深测试；实板前不宣称通过 |
| 引擎层/应用层职责不清 | 业务状态与 UI 派生状态重复、同步 | 用 §5.3 的所有权表；任何新状态先问「谁拥有、谁失效、谁释放」 |
| 文本被低估 | 中文、整形、字形缓存、IME 是长期工程 | 单独 Text 契约与迭代；v0 只做 ASCII 位图；不在早期承诺完整文本 |
| DMA/双缓冲 bug | 提前复用 in-flight 缓冲会导致撕裂/错像素 | v0 同步 flush；异步留 `TransferId`/完成事件设计；先写状态机测试 |
| Bevy API 变化 | 0.20 → 后续版本经常破坏兼容 | 依赖集中在 `bevy_embedded_ui`，core 零 Bevy；锁定版本、升级单独做 |
| 过度抽象 | trait 为想象中的第二实现服务 | 先 concrete Taffy + software renderer；出现第二个实现再抽 trait/拆 crate |
| 只用 host 数字外推 | 桌面 60fps ≠ MCU 预算 | 声明 host 与 target 的差异；真实硬件验证单独 gate；未测就标未测 |

---

## 8. 迭代计划（建议）

以下「退出条件」是可核验的验收标准，不是口号。每一轮都产出代码、测试与文档；未通过不进入下一轮的新能力。

### 0001 — 契约 + 可行性（先不追求好看）

- 写定 6 个契约的 ADR 与 crate 边界；建立 workspace 与 CI 的 `fmt` / `clippy` / `test` / `no_std` 检查。
- `embedded_ui_core` 可在 `no_std + alloc` 下构建；Taffy 0.14 适配器可构建 row/column 树并输出矩形；riscv32imac（或选定目标）`cargo check` 通过。
- **退出条件**：host 单测覆盖节点创建/删除代际、简单布局；core 的依赖图中不出现 Bevy / bevy_ui / wgpu / std（feature gated 除外）；没有用 unsafe 才能在 target 上编译的部分（如需要，写明安全前提）。

### 0002 — 无 Bevy 的 CPU 垂直切片

- `embedded_ui_render`：DrawCommand（矩形、边框、bitmap 文本）、clip、软件光栅器、RGB565/RGBA8888 目标；一个 host framebuffer surface。
- `embedded_ui_widgets`：Container/Column、Text、Button（仅外观）三种基础 widget；Taffy 测量接入；单行 ASCII 位图字体。
- **退出条件**：无窗口示例在 320×240 上输出确定性像素快照（PNG/PPM 之一）；有 golden/哈希测试；布局有单元测试；目标 target 仍能 check。没有 Bevy/wgpu 依赖进入 core 的编译。

### 0003 — 增量链路（本项目的核心价值证明）

- 绑定表、revision 门控；`Invalidation::{Layout, Paint}` 分流；旧/新几何 damage；`RegionList<N>` 合并与溢出策略；Surface 事务与 ack（含失败保留、`needs_redraw`、Transient 全屏）。
- **退出条件**（必须自动化）：
  - 初始帧：一次全屏 flush；
  - 仅颜色改变：不重新布局，只 flush 该矩形；区域外像素逐字节不变；
  - 数字文本变长/移位：布局只受影响路径，damage 为旧 ∪ 新矩形；flush 不覆盖全屏；
  - 同值写入 / 无变化 tick：零布局、零绘制、零 flush；
  - 注入 flush 失败：pending 保留，下次成功才清除；`needs_redraw` 强制一次全屏；
  - 脏区上限溢出：不丢区域（合并或升级全屏），有计数可断言。
- 这一步做完，才说明「嵌入式增量 UI」不是 PPT。

### 0004 — Bevy 接入与声明式 API

- `bevy_embedded_ui`：Plugin、资源、`SystemSet` 次序（input → bindings → layout → paint → present）、headless `bevy_app` 测试；Bevy Resource `Changed<T>` → binding 的最小适配。
- 声明式 builder + 共享 view 定义；两个宿主（desktop preview、mcu-sim）读取同一份 view；不引入 `bevy_ui` 依赖进内部渲染。
- **退出条件**：同一个 view 定义在两种 surface 上生成相同的布局与初始像素/或按相同规则产生 flush 计划；Bevy 示例能用 `App::update` 驱动；有 headless Bevy 测试；core 不依赖 bevy。

### 0005 — 输入、焦点、基础交互

- 归一化输入事件队列（pointer/touch/key），命中测试只读缓存几何且先 `ensure_layout`；focus 管理器（tab 顺序、方向导航、焦点环）；Button 的 press/release、键盘激活、Slider 的值变化（可选）；action 队列。
- **退出条件**：点击只在命中节点内触发；clip 外不命中；Tab/Shift-Tab 顺序可测试；焦点失效/节点删除后不悬空；事件不跨越未布局成功的几何派发。

### 0006 — 嵌入式加固与第一块板

- 显式 `UiLimits`（节点、深度、绑定、事件、脏区、draw command、文本字节/字形缓存）；全部超限走类型化错误；已有路径的分配/栈深/最大节点测试。
- ESP32-S3 等价参数的 host 模拟（比如 240×240 RGB565、SPI 窗口写、有限的传输缓冲）与 flush 字节计数；riscv target 构建；真正上板是单独 gate（不能用 host 通过代替）。
- 文本/字体下一阶段 spike（评估 fontdue/textflow-rs 或自研最小字形缓存）；主题/小部件扩展排到后面。
- **退出条件**：预算测试与错误路径齐；模拟显示上的「数值更新 → 局部 flush」可重复；实板项明确为未验证或另立 gate。

### 之后（不在本轮承诺）

- Theme、Animation（注意动画对失效分级的影响）、更多 widget（List/Scroll/TextInput/Chart）；
- accessibility（AccessKit/语义树）、IME/中文、Web 预览/配置工具；
- GPU renderer / 桌面原生 Bevy 渲染后端（只有证明语义不分叉才引入）；
- 可选的固定点后端、no-alloc 路径、更多 RTOS/屏幕驱动。

> 对应此前 P0→P3：P0「layout/渲染解耦 + framebuffer」由 0001–0002 落地；P1「dirty/focus/text/widgets」由 0003–0005 证明核心部分；P2「声明式 API、主题、动画」中的声明式 API 提前到 0004（因为它是 Bevy 生态价值的一部分），主题/动画后置；P3 的其他显示/设备不在早期。

---

## 9. 我建议的用户决策点（需要你点头）

1. **按这个「独立 UiTree + Bevy 应用层」的方向走，而不是把 widget 全部 ECS 化或 fork mirui。**（最关键）
2. **接受 v0 的 `no_std + alloc` + Taffy 0.14/f32 组合**，不把「零分配 / Q24.8 全链路」作为第一版门槛。
3. **桌面先走同源软件渲染（headless 快照/纹理呈现皆可），暂不以 `bevy_ui` 复刻桌面版**。
4. **首个硬件目标确认为 ESP32-S3**（用于 0006 的模拟参数；不影响 0001–0005 的 host 推进）。
5. **中文文本/IME 不进入 0001–0005**，单独作为文本里程碑评估。

---

## 附录 A：关键证据索引

### VUT / vut-core

| 事实 | 证据 |
| --- | --- |
| vut 是 Bevy 0.20.1 UI toolkit；依赖 `bevy_ui_render`/`bevy_render`/`bevy_text` 等 | `vut@Cargo.toml:164-181` |
| 默认特性含 `std` 与 `bevy_ui`；`bevy_ui = ["std"]` | `vut@Cargo.toml:60-75` |
| 只有 `vut-core` 是 `#![no_std]` + alloc | `vut-core@src/lib.rs:1-17` |
| `vut-core` 的 `layout` 可选依赖 Taffy 0.14 + alloc，且不是默认 feature | `vut-core@Cargo.toml.orig:36-43,55-75` |
| `Widget::spawn` 直接写入 Bevy `ChildSpawnerCommands` | `vut@src/widget/mod.rs:7-33` |
| 强类型 `SignalId<T>`（8B，Copy）+ `Signal<T>` 实体 | `vut@src/signals/mod.rs:1-2,102-110` |
| 资源 lens 仅在 `Res<R>` 变化时处理、栈上格式化 | `vut@src/binder/mod.rs:1-6,34-42,95-100` |
| `CachedLogicalBounds` 只在布局/transform 变化时更新 | `vut@src/bounds/mod.rs:1-6,106-120` |
| `vut-core` 的 headless draw command 只有 5 种，使用 owned `String` | `vut-core@src/headless/mod.rs:24-64` |
| `vut-core` 可 no_std 的宣称与可选 Taffy headless | `vut-core@README.md` 的 capabilities；`vut-core@src/lib.rs:1-9` |
| 在 `vut/src` / `vut/examples` 未搜到 headless 使用 | 静态搜索 `HeadlessUiTree|UiDrawCommand|vut_core::headless`（本次调研） |

### MIRUI

| 事实 | 证据 |
| --- | --- |
| 版本 0.61.2 / edition 2024 / rust-version 1.85 | `mirui@Cargo.toml:1-14` |
| 默认 feature 含 `log-stderr`（即 std）；可 `no_std` | `mirui@Cargo.toml:33-35`；`mirui@src/lib.rs:87-89` |
| 模块地图（自有 ECS、UI、render、surface、text） | `mirui@src/lib.rs:64-85` |
| World 使用 HashMap/Box/RefCell/Rc 等 alloc 结构 | `mirui@src/ecs/world.rs:466-480` |
| SystemSlot 阶段与优先级 | `mirui@src/ecs/system.rs:538-577` |
| Q24.8 `Fixed(i32)` | `mirui@src/types/fixed.rs:4-35` |
| Dirty 不做默认 parent→child 传播；`VisualDirty` 状态 | `mirui@src/ui/dirty.rs:1-5,28-37` |
| 脏区固定容量 8 / plan 16 | `mirui@src/ui/render_system/damage.rs:479-480` |
| RegionSet 固定数组与面积代价合并 | `mirui@src/ui/dirty/regions.rs:5-60`；`mirui@src/ui/dirty/physical.rs` |
| `render_dirty` 全屏条件、begin/end/abort 与失败保留 | `mirui@src/app/frame.rs:409-470,481-630` 周边 |
| `Surface` 的 flush/begin/end/abort、persistence、needs_redraw | `mirui@src/surface/mod.rs:144-256` |
| FramebufSurface 的 flush 回调传整块 buffer + PhysicalRect | `mirui@src/surface/framebuf.rs:12-28,106-108` |
| BoundedVec 固定容量、满则返回 Err | `mirui@src/core/bounded_vec.rs:1-45` |
| Signal 使用 `Rc<RefCell<...>>` + Vec 订阅者 | `mirui@src/core/reactive/mod.rs:1129-1132` |
| DrawCommand 借用 glyph/font 数据 | `mirui@src/render/command.rs:84` 起 |
| 文本容量/有界内容/失败语义 | `mirui@docs/zh/typography.md` 的「有界动态文本内容」「预留有界排版存储」等小节 |

### 本次静态统计

| 统计 | 结果 |
| --- | --- |
| `vut/src` `.rs` 行数 | 89,584（166 文件） |
| `vut-core/src` 行数 | 23,368（41 文件） |
| `mirui/src` 行数 | 344,138（1,177 文件） |
| `mirui/tests` `.rs` 文件 | 374 |
| `#[test]` 标记（简单 grep） | vut 143（src/examples）；vut-core 52；mirui ≈4,923（src+tests） |

### 可复现命令（在对应目录执行）

```bash
# 行数
find src -name '*.rs' -exec cat {} + | wc -l
# mirui 版本
git -C ~/code/github/mirui rev-parse HEAD
# vut 源版本线索
cat ~/code/github/vut/.cargo_vcs_info.json
cat ~/code/github/vut-core/.cargo_vcs_info.json
# 测试标记计数
rg -c '#\[test\]' src tests | awk -F: '{s+=$2} END {print s}'
# headless 是否接入 vut 主 crate（预期无输出）
rg -n 'HeadlessUiTree|UiDrawCommand|vut_core::headless' ~/code/github/vut/src ~/code/github/vut/examples
```

---

## 附录 B：对下一步架构文档的输入

如果接受本报告的结论，后续 PRD / 架构文档可以直接据此落为三份材料：

1. **PRD**：定位、目标用户、MVP 边界、非目标、首个垂直切片验收（§0、§5.1、§8）。
2. **Architecture**：所有权表 + 六个契约 + 数据流 + 帧时序（§5.3–§5.4），每份契约各自 ADR。
3. **Roadmap**：0001–0006 的退出条件（§6、§8）与风险列表（§7）。

需要先由你确认 §9 的 5 项。未确认前，不建议先写正式 crate 代码或大规模删改旧文档；但 0001 的调研结论已经足以推翻「以 `bevy_ui` / `bevy_render` 为 MCU 路径」和「引入第二套 ECS」这两个方向。
