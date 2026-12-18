# 04 · mirui 0.62 对齐：UI 对象模型、Renderer、状态与宿主契约

- **状态**：Proposed（待评审；不是已实现事实）
- **日期**：2026-12-18
- **对照**：[mirui 0.62 架构对照与差距评估](../research/mirui-0.62-architecture-gap-analysis.md)
- **适用范围**：post-v0（0008–0019）。不改变 0001–0006 的 v0 范围，也不改变
  [决策 0001](../decisions/0001-v0-direction.md) / [0002](../decisions/0002-bevy-ui-boundary.md)。

本文把 0.62 对照中发现、但当前 architecture/plan 还没有落位的**接口契约**写成推荐方向。
每项在进入对应 plan 的实现前，应转成一条接受或拒绝的决策记录；被拒绝的项必须在能力矩阵里
标成有意的能力缺口，而不是悄悄消失。精确 Rust 签名由实现时的 plan 定，语义与边界先定。

## 1. UI 对象模型：`Widget` / `View` / `Style` / `Dirty`

mirui 0.62 将「节点是什么」「节点怎么行为」「看起来怎样」「哪里失效了」拆成
`Widget` / `View` / `Style` / `Dirty`（另有 `state`、`property`、`ViewInvalidation`）。
我们目前是一个闭合 `Widget` enum + `Ui` 方法，样式字段在各 widget payload，失效是内部
tree 标记 + damage；0011 只写了一条 custom widget hooks。

### 推荐方向

1. **保留 `UiTree` / `NodeId`**，不引入第二套 ECS；Widget 数据仍由 Runtime 拥有。
2. 增加 **`View` 描述与注册表**（暂定 `ViewId` / `ViewRegistry`，位于 `ebevy_widgets` 或
   独立的 `ebevy_view` feature）。一个 View 描述一种 widget kind 的：
   - 测量/布局选项（需要时）；
   - paint（可访问节点 rect、解析后的样式、damage/clip 区域）；
   - input/action 钩子（与 0005/0012 的事件路由共用）；
   - 生命周期钩子（attach/detach/reparent/remove）；
   - 失效范围（Paint / Layout / Subtree，见下）。
   内置控件与用户自定义控件走同一条分发路径；**新增控件不应需要修改 `Ui` 的 match**。
3. **`Widget` 数据与 `View` 行为分离**：内置控件可以保留强类型 payload；自定义 View 需要
   一个受控的 payload 槽（具体用枚举扩展、`Box<dyn WidgetData>` 还是 registry-owned 存储，
   由 0011 的 ADR 决定）。约束是：数据在 Runtime、不进入 ECS archetype、不存每实例
   闭包；paint/input 行为由 View 注册，应用回调仍走 action/observer。
4. **`Style` 成为独立层**：把布局属性、视觉属性（背景、边框、圆角、文字颜色、透明度、
   阴影等）与 theme token/state 的解析分开；widget payload 保留语义（label、value、spec、
   子节点）。`LayoutStyle` 保留为布局部分，由 `Style` 组合或在 0011 前重命名。
   `StyleSheet`/`StylePreset`/`Typography`/`ClassList` 等是 0010/0011 的实现选项，不要求
   照搬 name；但要求：样式复用、主题解析、状态层和 style 变更的失效分类明确。
5. **`Dirty` / 失效范围**：
   - 父节点的 paint 失效默认只贡献自己的矩形，**不自动把所有后代标脏**；需要整树刷新时
     显式 `mark_subtree_dirty`（主题切换、viewport 重排、全局缩放）。
   - 每个节点至少区分 layout-dirty / paint-dirty / transform-dirty（或等价语义）；old 与 new
     几何都进 damage；transform 的旧/新矩形与后代如何跟随要写成测试契约。
   - 公开 `Dirty`/`ViewInvalidation` 的概念，但不需要照搬 mirui 的组件内存布局。
6. `state` / `property`：公开受控写入 API（暂名 `WidgetMut`/`Prop`）并定义写入触发的失效范围；
   `InteractionState`（hover/pressed/disabled/focus…）与 `UserState`（应用状态）分离。
   不要求复制 mirui 的泛型类型树，但控件不得各自实现互相冲突的状态/写入路径。

**落位**：0011 的「对象模型与扩展前置」先于任何新控件目录；0010 负责 Style/Theme 解析部分。
**退出证据**：一个不改 `Ui` 源码的自定义 View 能完成 measure/paint/input；主题/样式切换只
产生正确的 Paint 失效；父子级联 dirty 的规则有单测与 golden/damage 断言。

## 2. Renderer 与 Surface

### 现状与问题

- `ebevy_render` 目前是 `DrawCommand` + `rasterize(&[DrawCommand], &mut FrameBuffer)`，
  `Ui::render` 直接接收 `&mut FrameBuffer` 与 `&mut dyn Surface`；没有 `Renderer` 抽象。
- `Surface` 只有 display 事务 `begin/flush/end/abort`；输入由 `ebevy_integration`/host 负责。
- mirui 0.62 的 `render` 有 `Renderer` trait/factory/engine、`RenderRoute`/fallback/`partial`/
  `scene`/`scratch`/`target`/`texture`/`glyph_run` 等；它的 `surface::Surface` 同时抽象
  display + input，并有 display info、safe area、size control 等。

### 推荐方向

1. **Renderer 是一个独立抽象，Surface 仍是显示事务**：
   - Renderer 接收「一帧的 draw 请求 + damage/clip/transform 描述 + render target」，负责把
     `DrawCommand` 变成 CPU 像素或图形后端提交；返回 `RenderStats`/错误。
   - Surface 负责显示目标生命周期与呈现（begin/flush/end/abort），保留 0003 的失败/重试
     语义；不把输入、窗口或 GPU 状态塞进 core 的 `Surface`。
   - UI 不直接调用后端；`Ui::render` 仅作为软件后端的便利入口，后续可增加
     `Ui::render_with(&mut renderer, ...)`（或等价 seam），**不要**在 0009/0016 才改 UI 与
     后端的边界。
2. **软件后端先实现**：`SoftwareRenderer`（当前 raster 路径）是第一个 `Renderer`；`FrameBuffer`
   是软件 target，不假设所有后端都能提供一块可写的 CPU 像素缓冲。GPU/Web target 可以是
   纹理/命令缓冲，不改变 UI 的 damage/clip 语义。
3. **能力与 fallback**：定义 backend capability（feature/rendering capability）与 fallback
   区域/`RenderRoute` 语义：不支持的圆角、混合、3D 变换等不能静默画错；要么返回到软件
   fallback（如果预算允许），要么返回类型化错误。`partial`/局部绘制与 0003 damage 的关系写
   成测试契约。
4. **Render features 的范围**（在 0009 设计、0016 实现后端）：
   `scene`（可保存的 SceneOp 流，供 replay/矢量持久化）、`texture`、`glyph_run`、`scratch`
   复用、`target`/`DisplayInfo`、`partial`、`RendererFactory`/`RenderEngine`（至少一个可切换
   renderer 的 host 路径）。不要求复制全部名字，但能力域必须有对应条目。
5. **Surface 的平台能力**：若保持 display-only（推荐，理由是 0005 的输入/焦点语义已由 Bevy
   adapter 与 host 统一），则 0016 要提供等价的宿主层契约：
   `DisplayInfo`/safe area/size control/rotation/backbuffer persistence/redraw strategy/
   suspend-resume；输入适配器负责 `UiEvent`。如果决定统一成 mirui 式平台 trait，需要单独
   决策并把 0004/0005 的 adapter 边界迁移也列入计划。
6. **离屏/纹理**：`ui::offscreen`/`outputs`/`paint_phase`/`render_system` 需要 Renderer 提供
   可复用的中间 target（以及 group opacity/blur/mirror 的合成）；输出纹理的生命周期、
   容量、依赖失效和 damage 由 0009/0011 共同定义，0014 负责 temporal 效果。

**落位**：0009 开工前先有最小 `Renderer`/`Surface` 合约（可先落在 `ebevy_render` 的
document + stub/trait）；0016 实现多后端/平台能力。

## 3. 状态、模型与响应式

### 现状

0003 的 revision 绑定只解决「值有没有变、变的是文本还是 fill」；0004 的
`Changed<Resource/Component>` 是 Bevy 的粗粒度变更检测；0014 还把「是否需要 Computed」
写成开放问题。mirui 的 `Model` / `Signal` / `Computed` / `Effect` / model registry / 事务
是面向应用的响应式层。两者不是同一种东西。

### 推荐方向（待 0014 设计确认）

- 在 0003 绑定表之上增加一个**可选、有界、非 ECS 的响应式层**（候选：`ebevy_reactive` crate
  或 `ebevy_widgets` 的 feature；是否独立 crate 由 0014 决定）：
  - `Signal`（可观察值）、`Computed`（懒计算，依赖失效才重算）、`Effect`（依赖变化后执行，
    可绑定节点/组件生命周期，drop/dispose 必须反注册）；
  - model/collection：键控列表、子模型、增删/重排/替换；应用状态仍首选 Bevy Resource/
    Component，响应式层可以读取/适配它们，不成为第二 ECS；
  - 事务：一帧内多次写入合并，失败不发布；派生值只在变化时通知；求值顺序确定；
  - 调度：在输入投递 / action 之后、`UiSet::Bind` 之前刷新，或与 Bevy schedule 的明确
    边界；不拥有线程、不读墙钟；无变化时零工作。
- 容量与安全：限制 signal/computed/effect/边/订阅数；循环依赖、悬空 effect、节点删除和
  重建时的清理；每项有类型化错误与测试。
- 与现有 binding 的关系：revision 表仍是 UI 属性的最终门控；响应式层只能通过公开
  `Ui::bind_*`/`update_*` 或 0004 的 adapter 进入 UI；不能把依赖图当布局依赖图。
- **如果决定不做**：明确记录「只用 Bevy `Changed<T>`/Observers + 显式 revision」，把
  Computed/Effect/Model 等列为有意的能力缺口，不把它们写成已对标。

**落位**：0014 开头（设计 + 原型 + ADR），并前置到 0011/0013 使用复杂状态之前。

## 4. 应用组织层、宿主循环、配置与生命周期

### 现状

Bevy 路径上我们以 Bevy `App` / Plugin / Schedule 为应用层，`EmbeddedUiPlugin` 提供挂载，
`UiSet` 定义顺序；这替代了 mirui 的 `App`/`AppBuilder`/`Runner`。但：

- 非 Bevy host 没有统一的 `tick(dt)`/step/config 契约；
- `UiLimits` 只是结构体，尚未形成 `AppConfig` 式总入口；
- 内置能力的 plugin/feature 归属未定（time、perf、input feedback、audio、preview）；
- lifecycle 只在 0016 有概括 bullet。

### 推荐方向

1. **明确 Bevy App 是 host 的规范应用层**（不另造一个与 Bevy 平行的 App/ECS）；
   `EmbeddedUiPlugin` + `UiSet` + `UiLimits`/`SurfaceInfo` 是 Bevy 侧的配置入口。
2. 给**非 Bevy/裸机宿主**定义最小的 `UiHost`/`UiRunner` 契约（语义，不强制具体类型）：
   宿主提供时间 `dt`、原始输入、Surface；宿主按固定顺序调用 sync/input/layout/paint/present，
   Runtime 不读墙钟、不阻塞、不拥有线程。可在 0014/0016 提供示例 `ManualRunner`。
3. **配置**：建议用 `UiConfig`/`EmbeddedUiConfig`（或扩展 `UiLimits`）统一初始容量/策略/
   feature 选择；任何新预算（View、响应式图、offscreen、glyph cache）必须在这里登记并
   有类型化超限错误。`UiLimits` 现有字段保持兼容；不要 0006 长一套、0016 再长一套。
4. **Plugin/feature 归属**：Bevy plugin 负责 host 特有的服务（time/perf/input feedback/
   audio/preview）；共享响应的 feature 放在对应 crate；0012/0017/0019 列出清单，不把
   plugin 机制塞进 core 的 UI API。
5. **生命周期**：0016 定义 `Suspended/Resumed`、失焦、content loss、resize、旋转、safe area
   的输入/上下文效果：暂停 timer/动画、清 capture/hover/pressed、保持 focus 或按规则清理、
   触发 `needs_redraw`/重建；每个规则有测试或明确未验证。

**落位**：0006/0016 的 App 层契约；0014 的 timer/runner；0017/0019 的 plugin/feature 清单。

## 5. 离屏、变换、合成与效果

- `ui::offscreen`/`outputs`/`paint_phase`/`render_system` 属于 UI/渲染的对象模型，不是
  「可选高级效果」。推荐把**离屏 target 的所有权/容量/生命周期**放入 0009（渲染）与
  0011（UI 节点/输出依赖）的共同契约：
  - `OffscreenRender` 的局部 bounds、scale、group opacity、合成顺序；
  - `WidgetTexture` 的生成、复用、失效与释放；只可在有界池中存活；
  - 输出依赖（如 Mirror/Follow/Temporal）不得形成无界图或环；有容量与错误；
  - source 改变时依赖输出的 damage 传播与旧/新 geometry 规则。
- 具体 widget/effect：`Canvas`、`Icon`、`DropShadow`/`DropGlow`、`BackgroundBlur`、
  `TemporalMix`、`FollowBounds`、`MirrorOf`、`WidgetTransform`/`WidgetTransform3D` 在
  0009/0011/0014 有明确落点；`WidgetTransform3D`/2.5D 的支持能力与 fallback 写入 0009/0016，
  不把「支持 3D 变换」写成默认 MCU 能力。

## 6. Core services、schema、Native API 与 preview

不建议为了「名字对齐」把 mirui 的 module tree 整体搬来；按首个消费者落位、feature-gated：

- `cache` / `resource` / `storage` / `log` / `bounded_vec`：先确定是否需要一个可选的共享
  `ebevy_services`（或各 crate 内 feature）；至少把 0009 的资产缓存、0014 的持久化、
  0016 的存储驱动接口和 0017 的日志/诊断统一到有界、可观测的抽象，避免各自造轮子。
- `log`：优先兼容 `log` facade 的 optional feature；不得默认把 std 带进 core。
- `schema`：明确 widget/style/event/property descriptor 的拥有者（候选 `ebevy_schema`，
  可选 feature）；Rust 类型是 source of truth，descriptor 用于 preview/动态模块/测试，
  只能由 0017/0018 依赖。
- `api`：Native API 注册与 `ModuleAsset` adapter（0018）要有明确的权限/容量边界；不得成为
  core 到宿主的任意回调通道。
- `preview`：0017 定义 metadata + optional static registry（对应 `#[preview]` / registry）；
  与 0006 的 ESP32-S3 模拟、0012 事件回放、0017 golden 共用 harness。
- `audio`（0019）与帧/MIRX 媒体、`render::scene`/texture 的关系由 0019 与 0009 对齐。

**落位**：0017 先定义 preview/schema 的接口；0018 定义 Native API/ModuleAsset；0016/0009
定义缓存/存储/日志边界。决定不做的项写入矩阵。

## 7. 推进顺序（与 0007 一致）

1. 文档 baseline/术语对齐（本文件、能力矩阵、gap analysis）。
2. **0009 前**：§2 Renderer/Surface 决策；把 `offscreen`/effects 纳入 0009/0011。
3. **0011 前**：§1 View/Style/Dirty 决策与最小原型；0010 扩到 Style 层。
4. **0014 前**：§3 响应式/模型层决策；0011/0013 的重状态功能不要先于它锁死 API。
5. **0006/0016 前**：§4 App/Host/Config/Lifecycle 与预算入口。
6. **0017/0018/0019/0012/0008**：§5/§6 的落位与 checklist 更新。

这些顺序不是新增 plan 编号，也不改变 v0 完成定义。
