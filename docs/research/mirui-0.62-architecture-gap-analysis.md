# mirui 0.62 架构对照与差距评估

| 项目 | 内容 |
| --- | --- |
| 日期 | 2026-12-18 |
| mirui 基线 | docs.rs `mirui 0.62.0`（latest）的 crate / module docs；本地 `~/code/github/mirui` 仍为 `0.61.2`（commit `beaedfe6`） |
| 本项目现状 | 0001–0005 完成；0006 未开始；0007–0019 为 planned |
| 对照范围 | 层次关系、依赖关系、组件能力；不复制 mirui 的 ECS、宏实现、VM 或目录 |
| 结论 | 能力域大体已覆盖，但 **UI 对象模型、状态/响应式、Renderer/Surface 边界、应用组织层与若干 0.62 模块** 还没有在架构或 plan 中落位 |

> 证据等级：0.62.0 只核对了 docs.rs 的模块页与公开条目，**没有拉取 0.62.0 源码逐项核对**；
> 本地 0.61.2 可以查源码与功能开关。两者都存在的模块会写「两版均见」，不把 0.62.0 的新
> 结构直接当成 0.61.2 的事实。能力矩阵仍是
> [mirui 能力对标与差距清单](mirui-capability-parity.md)，本文件补充**架构/接口层**的对照。

## 1. 已经对齐的部分

- **宏观分层方向一致**：应用/宿主 → UI 构建 → UI Runtime（Widget、布局、输入）→ 绘制/Surface；
  横向能力（文本、主题、动画、无障碍、平台、工具）也都有 0008–0019 的能力域落点。
- **保留式 UI + 增量**：`UiTree` / `NodeId` 代际 / damage / Surface 事务是 0001–0005 的主线。
- **有意且已记录的差异**：Bevy ECS/App/Schedule 代替自有 ECS；独立 `UiTree` 与 `Surface` 事务；
  不照搬 mirui 宏语法/VM；Taffy 0.14/f32（v0 不承诺 Q24.8/无 FPU/no-alloc）。
  这些不是差距，不应为了 parity 回退。
- **能力域覆盖**：输入、文本、渲染、主题、控件、动画、平台、无障碍、工具、动态模块、音频
  在 0008–0019 都有对应 plan；没有把 0008–0019 说成已实现。
- **v0 的可验证性**：headless、逐像素/damage 断言、边界检查、非目标 target 的 compile check
  与未验证项清单是后续架构扩展应保持的基线。

## 2. 六层逐层对照

下表以用户给出的 0.62 逻辑层次为参照；`现状/计划` 只写现有文档能对上的部分。

| 层 | 0.62 模块能力（docs.rs） | 我们的文档/计划 | 差距 |
| --- | --- | --- | --- |
| 应用组织 `app` | `App`、`AppBuilder`/`AppConfig`、`Runner`、`Plugin`、`lifecycle`、`plugins`；内置 perf/输入反馈等 plugin | Bevy `App`/`Plugin`/`Schedule` + `EmbeddedUiPlugin`/`UiSet`；`UiLimits`；0006/0016 谈预算与生命周期 | 无 `Runner`/tick 或统一 `AppConfig` 契约；生命周期只有 0016 的一行 bullet；内置 plugin 的归属未定义；非 Bevy 宿主只有手写示例 |
| UI 构建 `ui::builder`/宏 | `#[compose]`、`ui!`、`#[view]`、`#[component]`、`#[model]`、`#[event]`、`#[system]` 等；`WidgetBuilder` | 0004 普通 Rust `UiBuilder` + `app.ui`；宏在 0017 才评估 | 作者层完全延后；`View`/`Component` 式注册与行为挂载没有等价契约；不能把 mirui 的宏当「纯语法糖」直接忽略 |
| ECS / 状态 `ecs`、`core::reactive` | 自有 ECS；`Model`、`Signal`、`Computed`、`Effect`、model registry、事务提交 | **Bevy ECS 是唯一 ECS**（已记录）；0003 revision 绑定；0004 `Changed<T>` 适配；0014 只有「是否要 Computed」等开放问题 | 没有面向应用的响应式/模型 API；没有 computed/effect 生命周期、事务、批量提交；`Changed<T>` 不是完整的依赖图；0014 需要先设计再实现 |
| UI 运行 `ui`、`layout`、`input` | `Widget`、`View`、`Style`、`Theme`、`Dirty`、`state`、`property`、`layout`、`HitTest`、`Focus`、`Gesture`、`input::feedback` | 0003 树/布局/damage；0005 input/focus/capture；0010 主题/i18n；0011 自定义 widget hooks；0012 手势/编辑 | **对象模型缺口**：`View` registry、`Style`/`StyleSheet`/`Typography`、每实体 `Dirty`、`state`/`property` 均未设计；`input::feedback` 未列入 0012；`Widget` enum 把行为写死在 `Ui` |
| 控件 `ui::widgets` | 0.62 re-export 见 §4；含 `Canvas`、`DropShadow`、`BackgroundBlur`、`TemporalMix`、`FollowBounds`、`MirrorOf`、`WidgetTransform`/`3D`、`Offscreen` 等 | 0011（基础 + Scroll/List）、0013（导航/高级）、0009（部分效果）、0019（2.5D） | 若干实际 0.62 widget 没有显式落位；同时 0013 中的 Dropdown/Dialog/Table/Chart 等**不是** 0.62 `ui::widgets` 的 re-export，需把「对标」与「我们额外计划」分开 |
| 绘制与平台 `render`/`surface`/`text` | `Renderer` trait/factory/engine、`RenderRoute`/fallback、`partial`、`scene`、`texture`、`glyph_run`、`scratch`、`target`；`Surface` 含显示+输入平台 trait、`DisplayInfo`、safe area、size control；`text` 有 `TextFlow`/`TextLayout`/`TextPath` | 0002–0003 的 `DrawCommand`/`rasterize`/`FrameBuffer` + display-only `Surface`；0008 文本；0009 渲染；0016 平台/后端 | **Renderer 还不是一个抽象**：当前是 `rasterize(&[DrawCommand], &mut FrameBuffer)` + `Ui::render(&mut FrameBuffer, &mut Surface)`；GPU/Web/partial/fallback 没有接口缝；Surface 的输入/显示信息/safe area/size 语义未契约化；0009/0016 把边界问题推迟了 |
| 横向 `core`/`anim`/`api`/`schema`/`preview`/`audio` | `core::{cache, resource, storage, model, reactive, bounded_vec, log, time, timer, perf}`；`anim`；`api`（Native API/`ModuleAsset`）；`schema`（widget/style/event/property descriptor）；`preview`；`audio` | 0008–0019 分散覆盖；0014 数据/持久化；0016 平台服务；0017 工具/性能；0018 动态模块；0019 音频 | `cache`/`resource`/`storage`/`log`/`bounded_vec` 没有对应设计；`schema` 描述、`api`/`ModuleAsset`、`preview` registry 只有模糊 bullet；0014 的 reactive 仍是开放问题；需要决定共享服务层/新 crate 还是明确不做 |

## 3. 需要先拍板的架构差距

### 3.1 UI 对象模型：`Widget` / `View` / `Style` / `Dirty`

0.62 把四件事拆开：

- `Widget` 是节点 kind；`View` 是「行为」注册（paint / attach / input / observe / system hooks），
  `ViewRegistry` 管理注册与失效；
- `Style`/`StyleSheet`/`StylePreset`/`Typography`/`ClassList` 是视觉与布局属性的复用层；
- `Theme`/`ColorToken`/`ThemeCatalog` 管语义色与主题；
- `Dirty`/`state`/`property` 管每实体的失效、交互状态与受控写入。

我们当前是：闭合的 `Widget` enum（Container/Text/Button/Slider）+ `Ui` 方法实现行为；
`LayoutStyle` 只管布局；Button/Slider 自己持有颜色/外观字段；`Theme` 固定结构；失效是
内部树标记 + damage，不是可扩展的实体级 `Dirty` 模型。0011 只有一条「自定义 widget hooks」，
0010 也只讲 token/主题。

**影响**：控件越多、主题/状态/动画越复杂，行为会越写死在 `Ui` 里；第三方控件、可替换 View、
样式复用和局部失效很难后补。

**需要决定**：是否引入 `View` trait/registry（以 `NodeId` 为键，数据仍在 `UiTree`，不复制 ECS）；
`Style` 是独立层还是继续由 `LayoutStyle` + widget 字段承载；是否提供公开 `Dirty`/每实体失效
与 transform damage 语义；何时拆出独立 `ebevy_view`/`ebevy_style` crate（或留在 `ebevy_widgets`）。
这应在 0011 的控件大量扩展前落成契约，并写一条决策记录。

### 3.2 Renderer 与 Surface 的边界

用户描述的关键点是「Renderer 把绘制命令变成像素/图形后端提交；Surface 提供显示目标与呈现」。
0.62 的 `render` 明确有 `Renderer` trait、`RendererFactory`/`RenderEngine`、`RenderRoute`/
`FallbackRegion` 等；`surface` 是平台 trait，且 **0.62 docs 说明它同时抽象 display + input**，
还包含 `DisplayInfo`、`SafeAreaInsets`、`SurfaceSizeControl`、`FramebufferAccess`、
`BackbufferPersistence`/`RedrawStrategy` 等。

我们目前：`ebevy_render` 暴露 `DrawCommand`、自由函数 `rasterize`、`FrameBuffer` 与
`Surface`（`begin/flush/end/abort`）；`Ui::render(&mut FrameBuffer, &mut Surface)` 把 UI
与 CPU framebuffer 直接耦合。输入由 `ebevy_integration`/host 适配，Surface 只管显示。
0016 才把「明确 Renderer/Surface/Presenter 边界」列为工作包。

**影响**：GPU/Web/SDL 后端、局部/fallback 渲染、离屏 texture、后端的输入/safe area/size 控制
没有接口缝；如果 0009/0011 之后再改，clip、damage、offscreen、合成语义都会返工。

**需要决定**：
- 是否在 0009 之前引入 `Renderer` trait（或 `RenderEngine`/factory 的最小等价物），把
  `Ui::render` 拆成「UI → RenderRequest → Renderer → Surface」；
- `FrameBuffer` 是软件后端实现细节还是公共类型；GPU 路径的 damage/partial/fallback 如何表达；
- 坚持「Surface = 显示事务、输入由 host adapter 负责」，还是补一个平台后端 trait 把
  display info/input/safe area/size control 统一（这会影响 0016 的 API）；
- `DisplayInfo`/safe area/size control/backbuffer persistence 进入 0016 的退出条件。

### 3.3 状态、模型与响应式（不能只靠 `Changed<T>`）

0.62 有 `Signal`（可观察值）、`Computed`（懒计算、依赖失效）、`Effect`（依赖变化后重跑，
可绑定 widget 生命周期）、model registry、事务提交与持久化；并且说明 reactive 工作在
输入投递和帧边界 flush。

我们只有 0003 的最小 revision 绑定和 0004 的 Bevy `Changed<Resource/Component>` 适配；
0014 的 B 节仍把「是否需要 Computed/派生」作为开放问题，没有 model 集合、事务、effect
调度与容量语义。`Changed<T>` 是 Bevy 的粗粒度变更检测，不能替代依赖图，也不能作为布局依赖。

**需要决定**：是否实现一个**可选、带容量上限**的 `ebevy_reactive`/状态层（Signal/Computed/
Effect、model/collection、transaction），或者明确只用 Bevy Observers/Change Detection 并
记录能力缺口；两者的所有权、与 `UiRuntime` 失效/损坏承诺的衔接、帧边界顺序、持久化与
Bevy `Component` 状态如何协作。建议在 0011/0013 大量使用状态前定契约（至少在 0014 开头
先做决策与原型），并纳入容量/循环/订阅泄漏测试。

### 3.4 应用组织层与宿主循环

0.62 的 `app` 提供 `AppBuilder`/`AppConfig`（初始资源限额/策略）、`Runner`（阻塞或
requestAnimationFrame）、`Plugin` 与内置 plugins、`lifecycle` 状态。

我们在 Bevy 路径上依赖 Bevy `App`/Schedule + `EmbeddedUiPlugin`/`UiSet`，这是合理的替代；
但：

- 非 Bevy host（MCU 裸机/纯 no_std 宿主）只有手写 `Ui::sync`/`render` 示例，没有统一的
  tick/step/config/lifecycle 契约；
- `UiLimits` 只是结构体，尚未形成 `AppConfig` 式的「初始容量/策略/feature」总入口；
- 输入反馈、time、perf、audio、preview 等内建能力是散落在 0005/0014/0017/0019 的 bullet，
  没有「哪些是 plugin、哪些是宿主服务」的规则；
- `suspend/resume`/重建/lifecycle 目前只在 0016 有概括条目。

**需要决定**：Bevy App 是否就是唯一 App 层（推荐明确写出）；裸机宿主的最小 run/tick/
step 契约是什么；`AppConfig`/limits/profile 放哪里；内置 plugin 的清单与归属；生命周期
状态和错误如何报告。至少要在 0006（预算/首板）与 0016（平台）前定清楚，否则 `UiLimits`
和 demo 宿主会各自长出一套。

### 3.5 离屏输出、变换、纹理与效果

0.62 的 `ui` 还有：`offscreen`（`OffscreenRender`/`WidgetTexture`/`OffscreenGeneration`）、
`outputs`（成功 prepared 输出借用）、`paint_phase`（paint 前后 hook）、`render_system`；
`ui::widgets` 有 `Canvas`、`DropShadow`/`DropGlow`、`BackgroundBlur`、`TemporalMix`、
`FollowBounds`、`MirrorOf`、`WidgetTransform`/`WidgetTransform3D`、`icon`、`Image` 等；
`ui::paint_phase` 与 `render::partial` 一起支撑局部合成。

我们的 0009 有「圆角/AA/渐变/图片/路径/阴影/模糊/3D 变换」的概括 bullet，0019 有 2.5D；
但没有离屏纹理、组透明度/输出重用、transform 的 damage 语义、Canvas、镜像/跟随、时间混合、
paint-phase hooks 的条目。它们是 UI 对象模型的一部分，不只是「高级效果」。

**需要决定**：离屏渲染/纹理输出的所有权与容量、局部 damage 传播、transform 只影响 paint
还是影响 layout、合成顺序/clip、特效功能的 feature 归属；给 0009/0011/0014 增加明确条目
（不能只留在「可选效果」一句话里）。

### 3.6 横向核心服务、schema、原生 API 与 preview

0.62 的 `core` 有 `cache`（通用 LRU）、`resource`（token 资源管理）、`storage`
（与序列化无关的字节存储）、`log`、`bounded_vec`、`model`、`reactive`、`perf`、`time`、
`timer`；`api` 有 Native API 与 `ModuleAsset`；`schema` 统一描述 widget/style/event/property；
`preview` 有 metadata 与 optional registry。

我们目前：0009 提到缓存/资产、0014 持久化、0016 平台服务、0017 perf/preview、0018
schema/ABI、0019 音频，但没有统一的缓存/资源/存储/日志层设计；`api::ModuleAsset`/native
API 没有明确落点；`schema` 的 widget/style/event/property 描述只在 0018 有概括句；
`preview` 的 metadata/registry 与 `#[preview]` 对应也没有在 0017 写清。

**需要决定**：这些是独立 crate/模块还是 feature-gated 子模块；哪些进入 no_std core，
哪些是 host-only；是否引入自有 schema/描述系统（还是用 Rust 类型 + 可选 serde 元数据）；
在 0017/0018 需要把 `preview` metadata/registry、`ModuleAsset`/Native API、schema 字段列为
明确工作包，而不是只有一个「schema/版本/ABI」的 bullet。

### 3.7 基准与事实校正

- 旧矩阵的基准是本地 0.61.2；本次描述是 0.62.0。两者都已有 `ui::offscreen`、`style`、
  `view`、`dirty`、`paint_phase` 等模块（本地 0.61.2 `src/ui/mod.rs` 可见），所以这些
  **不是 0.62 才有**；真正的问题是旧矩阵只写到能力域，漏了模块级契约。
- 0.62 docs.rs 的 `ui::widgets` re-export 中看到：`View`/`Row`/`Column`/`Stack`/`Scroll`/
  `Spacer`、`Button`、`Canvas`、`Checkbox`、`DropShadow`/`DropGlow`、`FollowBounds`、`Icon`、
  `Image`、`LazyList`、`MirrorOf`、`NavigationStack`/`PageView`、`ProgressBar`、`Slider`、
  `Switch`、`TabBar`/`TabContent`、`TemporalMix`、`Text`/`ParagraphStyle`、
  `TextDocument`/`TextEditing`/`TextInput`、`WidgetTransform`/`WidgetTransform3D`、
  `BackgroundBlur` 等。**没有看到**独立的 `Paragraph`、`Toggle`、`RadioGroup`、`Dropdown`、
  `ContextMenu`、`Dialog`、`Toast`、`Tooltip`、`Table`、`TreeView`、`Chart` 类型；
  旧矩阵的「大量控件」列表把这些混入了 mirui 基线，需要更正为「我们的扩展计划」。
- 0.62 `surface::Surface` 的文档说明是 **display + input** 平台 trait；我们的 `Surface` 只做
  显示事务，输入由 Bevy adapter/host 负责。这是一个有意的架构差异，但必须在 0016/架构文档
  写清楚等价物是什么（例如独立 `PlatformBackend`/host adapter 契约），不能当作同一个 API。
- 我们文档内部仍有过期状态：parity matrix 写「0003 进行中」，0007 写「当前主线仍是
  0003 in_progress」。实际 0001–0005 已完成、0006 未开始，应同步。

推荐方向与候选契约已经整理到
[architecture 04 · mirui 0.62 对齐](../architecture/04-mirui-062-alignment.md)（Proposed）。下面的
落位表是文档改造的索引；逐条 checklist 的补遗见各 plan 的 "0.62 对照补遗" 小节。

## 4. 建议落位（先不新增 plan 编号）

| 现有 plan | 需要补的架构/能力项 | 说明 |
| --- | --- | --- |
| 0008 文本 | `TextFlow`/`TextLayout`/`TextPath`/`ShapingPolicy`/`StaticGlyphRun`/`TextGeometry`/caret geometry、字体回退与容量 | 0008 已有方向，补具体数据/接口与路径文本 |
| 0009 渲染与媒体 | `Renderer` trait/factory/engine、routes/fallback/partial、`scene`、`texture`、`glyph_run`、`scratch`、`target`；`ui::offscreen`/`outputs`/`paint_phase`/`render_system`；`Canvas`、`Icon`、`DropShadow`/`DropGlow`、`BackgroundBlur`、`TemporalMix`、`WidgetTransform`/`3D` | Renderer/Surface 边界应在 0009 开工前拍板；effect/offscreen 要有 damage/容量条目 |
| 0010 主题/i18n | `Style`、`StyleSheet`、`StylePreset`、`ClassList`、`Typography`、`ThemeCatalog`、`ColorTokenKey`、`ThemedColor` | 从「token/主题」扩到完整的样式层；与 0011 的 `Style` 契约共用 |
| 0011 控件/布局 | `View`/`ViewRegistry`/`ViewInvalidation`、`Dirty`、`state`/`property`、`offscreen`、`outputs`、`paint_phase`、`render_system`、transform/Canvas 等；先定扩展模型再做控件目录 | 当前只有一条「custom widget hooks」；这是最容易返工的前置 |
| 0012 输入/编辑 | `input::feedback`、手势细节；`ui::clipboard`/`selection`/`text_input` session、IME/选区/裁剪板契约 | 已有方向；补 feedback 与独立 selection/clipboard 的模块边界 |
| 0013 导航/高级控件 | `NavigationStack`/`PageView`/`TabBar`/`TextDocument`/`TextEditing`/`TextInput`；Dropdown/Dialog/Table/Chart 标为**我们的额外扩展**，不要冒充 mirui 0.62 基线 | 把 baseline 与实际计划分开 |
| 0014 动画/数据/持久化 | 先做响应式设计：`Signal`/`Computed`/`Effect`/model/集合/事务/容量；timer/time；持久化；`TemporalMix` 等状态相关效果 | 0014 目前对 Computed「是否需要」仍未定；建议提前到 0011/0013 之前做设计 |
| 0016 平台/后端 | 应用 `Runner`/config/lifecycle；`Surface` 平台能力（display info、safe area、size control、backbuffer persistence）；输入/size/lifecycle 与后端的等价物 | 与 0006 的 UI 预算/首板衔接；Bevy 与裸机的边界写清 |
| 0017 工具/预览/性能 | preview harness/metadata/registry、`#[preview]` 等价物、回放、golden、perf/trace、文档 | 现有条目方向对，补 metadata/registry 与具体 API |
| 0018 动态模块 | schema（widget/style/event/property description）、Native API、`ModuleAsset`、ABI/版本、验证与预览 | 目前只有概括的 schema/ABI bullet；建议与 0017 的 preview 一起设计 |
| 0019 音频/媒体 | MIRX 帧/`mirx_frames`、`scene` 与 0009 的分工、2.5D/transform 等 | 与 0009 的 Renderer/场景契约对齐 |

> 把 `View`/`Style`/`Dirty`/`Reactive`/`App` 这些基础单独拆成新 plan（例如 0020）也可以，
> 但不要让它们散落在 0011/0014/0016 里各写一半：先有一份决策记录，再把 checklist 落回
> 对应 plan。当前建议是**先补 0007 的前置决策项**，不改 v0 范围。

## 5. 优先级建议

1. **先修文档真实性与基准**：0.62.0 与 0.61.2 双基准、当前状态（0001–0005 完成）、
   旧矩阵中不实的 widget 列表（已在本文件 §3.7 标注）、Surface 的 display+input 差异。
2. **在 0009/0016 开工前**定 Renderer/Surface 边界与 GPU/partial/offscreen 能力；否则
   0009 的 clip/damage 接口会返工。
3. **在 0011 扩充控件前**定 `View`/`Style`/`Dirty` 对象模型与扩展机制；先做一个最小
   `ViewRegistry`/custom widget 原型再铺控件目录。
4. **在 0014（最好在 0011/0013 之前）** 定响应式/模型层：可选 `ebevy_reactive`、事务、
   effect 生命周期、容量、与 Bevy 状态的边界。
5. **0006 可继续**（预算/首板不依赖上述 API），但 `UiLimits`/host config/lifecycle 的
   App 层决策要一起考虑，避免 0006 先长出一套配置 API。
6. 随后把 `offscreen`/transform/effects、core services、schema/api/preview 等条目落进
   0008–0019 的 checklist 并复评依赖图。

## 6. 证据入口

- [mirui 0.62.0 crate 文档（模块图）](https://docs.rs/mirui/latest/mirui/)
- [ui 模块](https://docs.rs/mirui/latest/mirui/ui/) · [ui::view](https://docs.rs/mirui/latest/mirui/ui/view/) · [ui::widgets](https://docs.rs/mirui/latest/mirui/ui/widgets/)
- [app 模块](https://docs.rs/mirui/latest/mirui/app/) · [render 模块](https://docs.rs/mirui/latest/mirui/render/) · [surface 模块](https://docs.rs/mirui/latest/mirui/surface/)
- [core 模块](https://docs.rs/mirui/latest/mirui/core/) · [core::reactive](https://docs.rs/mirui/latest/mirui/core/reactive/) · [text 模块](https://docs.rs/mirui/latest/mirui/text/) · [input 模块](https://docs.rs/mirui/latest/mirui/input/)
- 本地 0.61.2：`~/code/github/mirui`（`beaedfe6`），`src/ui/mod.rs`、`src/ui/widgets/mod.rs`、`src/lib.rs`、`Cargo.toml` 的 `[features]`。
