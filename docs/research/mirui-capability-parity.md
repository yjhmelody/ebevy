# mirui 能力对标与差距清单

| 项目 | 内容 |
| --- | --- |
| 日期 | 2026-12-18 |
| 基准 | `~/code/github/mirui` v0.61.2（commit `beaedfe6`）的 README / 功能开关 / docs |
| 本项目现状 | 0001–0002 完成；0003 进行中；0004–0006 未开始；0007+ 为长期路线 |
| 目的 | 把「最终能力对标 mirui」拆成可规划的能力域，检查当前 plan 是否覆盖 |

> 对标的是**用户可见能力、平台覆盖和资源约束**，不是复制 mirui 的 ECS、macro 实现、目录或代码。
> 本项目保留两条不同的架构选择：Bevy 是唯一 ECS；UI Runtime 独立于 `bevy_ui`。
> 对标不改变 0001–0006 的 v0 范围；它是 0007 之后的长期目标。

## 1. 能力对照

图例：`现状/计划` 列写 `—` 表示当前计划未覆盖；`000x` 是已编号 plan。

| 能力域 | mirui 0.61.2 的能力基线 | 本项目当前/已规划 | 差距与后续计划 |
| --- | --- | --- | --- |
| 保留式 UI 树与生命周期 | 保留树、代际 entity、回收、子状态、keyed walk、虚拟机热替换挂载 | 0001–0003 的 `UiTree` / `NodeId` / generation / 删除 | v0 覆盖；更完整的组件组合、keyed 列表 → **0013** |
| 布局 | Flexbox（Row/Column/Stack/Wrap）、绝对定位、grow/shrink、padding/gap、HiDPI；Q24.8 定点 | Taffy 0.14 子集（Row/Column、padding/gap、宽高、grow/shrink、align/justify） | 缺 absolute、wrap、Stack/overlay、min/max、百分比/更多尺寸语义、响应式约束 → **0011**；定点/无 FPU 评估 → 0016 |
| 布局查询/自适应 | `@` 布局查询（`width`/`height`/`id(name)`）、条件尺寸、均等尺寸组 | 无（0003 只有节点测量与布局结果） | 需要布局依赖/查询 API 与响应式约束 → 0011（布局）+ 0014（响应式） |
| 应用状态与响应式 | `#[model]`、`#[observe]`、嵌套子模型、ModelList/Map/Set、事务提交、`$` 绑定 | 0003 计划最小 binding/revision；0004 Bevy 绑定适配 | v0 只做显式 revision；完整集合/派生/事务/模型化 → **0014** |
| 声明式编写与宏 | `ui!` DSL、`@`/`$` 表达式、`#[compose]`、`#[model]`、`#[view]`、`#[system]`、`walk`/条件 | 0004 计划普通 Rust builder；不先做宏 | 宏 DSL 是否/如何作为额外 authoring 层 → **0017**（在 builder 语义稳定后评估）；不复制语法 |
| ECS / 系统 | 自有 ECS、实体/组件/查询/资源、`SystemSlot` 调度 | **Bevy ECS/App/Plugin/Schedule 是唯一 ECS**；独立 UI Runtime | 这是有意的架构差异；能力目标为「相同应用开发能力」，不要求实现相同 → 无单独 plan |
| 输入：pointer / touch / key | pointer/touch、键盘、滚轮、多指手势、pinch/rotate、焦点、键盘导航、encoder、gamepad | 0005 计划最小 pointer/key、hit-test、focus、tab、Button、一个状态控件 | 手势/多指、encoder/gamepad、焦点细粒度、pointer capture 边界 → **0012**；外设/系统输入 → 0016 |
| 文本输入与编辑 | TextInput/TextArea、选择、光标、IME、剪贴板、原生编辑器、密码/溢出/占位符 | 无 | **0012**（文本编辑/IME/选区/剪贴板）；基础 TextInput widget 在 0013 |
| 文本排版与字体 | TextFlow 整形、BiDi、CJK、字体栈/回退、路径文本、字形缓存、字号/字重/段排版、文本有界容量 | 0002/0003 仅 8×8 bitmap、单行、ASCII、整数缩放 | **0008**（文本系统）；路径文本/复杂段落为其中后段 |
| 渲染：2D/矢量/图像 | 软件光栅、抗锯齿路径、SVG/矢量、图像/纹理、裁剪、阴影/模糊/玻璃、3D 变换四边形、组合/合成、效果 | 0002 只有矩形填充/描边、clip、bitmap text；无图片/AA/圆角/渐变 | **0009**（渲染与媒体）；高级效果/3D 2.5D、GPU 路由 → 0009 + 0016；是否全做按里程碑 |
| 渲染后端 | SDL CPU/GPU、wgpu、Web Canvas、Linux fb/DRM、NuttX；混合后端 fallback | 只 host 软件光栅 + framebuffer target | **0016**（平台服务与后端覆盖）；后端必须共享语义 |
| Surface / 显示 | 多缓冲、脏区局部 flush、DRM/缓冲 rotation、scale、safe area、size control、suspend/resume | 0001–0003 已做基本 Surface/失败语义；无 rotate/scale/safe area/多缓冲 | **0016**；滚动 clip/大小变化部分在 0011 |
| Widgets | 大量控件：Button/Image/Checkbox/Switch/Slider/Toggle/Radio/Tabs/TextInput/TextArea/Dropdown/Select/Scroll/List/LazyList/VirtualList/TreeView/DataTable/Dialog/ContextMenu/Navigation/Chart... | 0001–0002 仅 Container/Text/Button；0005 计划一个状态控件（Slider） | 分层补齐：**0011**（基础控件 + 滚动/虚拟列表）；**0013**（高级控件/导航/浮层/表/图） |
| 主题/设计 Token | Theme、ThemeInfo、语义 ColorToken、可编辑/热替换、button shape/surface style、状态层、字体/尺寸 token | 只有一个固定 dark `Theme`（0002） | **0010**（主题、样式、i18n） |
| 国际化 | 主题/文案 i18n、`t()`、字体回退 | 无 | **0010** |
| 动画 / 定时器 / 弹簧 | 动画、Spring、easing、presence/enter/exit、FLIP、定时器、sim 驱动无头回放 | 无 | **0014**（动画/定时器/数据） |
| 导航与浮层 | Navigator/SplitNavigator/Tabs/Drawer/Modal/Dialog/Dropdown/Toast/Tooltip/Portal、路由栈与转场 | 无 | **0013** |
| 无障碍 | AccessKit 语义树、focus ring、label/role/value、live region | 无 | **0015** |
| 资源/媒体 | MIRX 容器（图像/字体/帧）、编码/压缩/解码预算、Flash/DMA 对齐、纹理缓存、shared textures | 无；只有内存 bitmap 字型 | **0009**（资产与媒体）；预算/对齐与 0006 的嵌入内存协同 |
| 持久化 | 模型/布局/路由/控件偏好 `serde` + `postcard` 持久化 | 无 | **0014**（数据/持久化） |
| 热替换 / 动态模块 | `mircc` 编译器、`mirvm` 校验/执行、热替换保留状态、浏览器 Studio、`#[preview]` | 无；v0 明确不做 | **0018**（长期 parity；不进入 v0；需要独立安全/预算论证） |
| 音频 | 整数 PCM 混音、静态乐谱、SDL/Web Audio | 无（不是当前 UI 核心） | **0019**（媒体扩展） |
| 2.5D / Sprite Stack | `extensions/sprite-stack`、MIRX 帧序列、2.5D 程序化绘制 | 无 | **0019**（媒体扩展）；与 0009 渲染能力协同 |
| 预览 / Studio / 测试工具 | `#[preview]`、Playground、无头测试、sim 驱动、测试契约、CI | 0001–0003 有 golden snapshot + 集成测试；0004 计划 headless Bevy | **0017**（预览、测试工具、性能、回放） |
| 性能 / 诊断 | 帧耗时预算、PerfReport、FPS、Perfetto trace、按需采集、目标实测 | 有 layout_runs/damage/flush 计数（0003）；无 trace/预算报告 | **0017** 性能/诊断 + 0006 的嵌入预算 |
| 日志 / feature 裁剪 / 多目标 | feature 分包、std 可选、日志级别、桥接 log/tracing | 已有 `no_std+alloc` core / `taffy-layout` 可选；其余未规划 | **0016/0017**；feature 政策写进 0004/0006 |
| 其它平台：NuttX/Linux fb/DRM/Android/iOS | 完整后端/输入/系统服务 | 计划首个 ESP32-S3（0006）；无其它 | **0016**（按目标优先级逐项排期） |
| 事件 / 插件 / 生命周期 | 插件系统、生命周期 hook、事件、全局资源、timer/perf 插件 | 0004 计划 Bevy 插件与 action；其余无 | **0014**（timers/effects/plugin API 的部分）＋ 0017（perf/preview） |
| 文档/示例/迁移 | quickstart、tutorial、porting、theming、testing、示例 gallery、API docs | PRD/架构/plan/README + 单 example；后续按每 plan 补充 | **0017** 与每个 plan 的退出条件 |

## 2. 关键差距判断

按当前 v0 计划（0001–0006）完成后，我们会有：保留树、Taffy 布局子集、软件渲染、基础
widget、增量 damage/Surface、Bevy 集成、基本输入/focus、ESP32-S3 模拟。**离 mirui 的最终
能力还有明显距离**，主要差距按依赖顺序是：

1. **文本系统**（0008）是许多控件（TextInput、列表、表格、导航、国际化）的前置；当前只有 ASCII
   bitmap，不能宣称 CJK/排版/IME parity。
2. **输入服务与文本编辑**（0012）和 **widget 库**（0011、0013）：mirui 的竞争力很大一部分在于
   控件覆盖和交互语义，不是只有渲染。
3. **主题/i18n**（0010）、**动画/数据绑定/持久化**（0014）是常规应用体验的关键。
4. **渲染能力/资产**（0009）和 **平台后端**（0016）：图像、矢量、抗锯齿、多后端覆盖、DPI/
   safe area/lifecycle 等；当前只有 host 软件矩形/bitmap。
5. **无障碍**（0015）、**工具链/预览/性能**（0017）、**动态模块**（0018）、**媒体扩展**（0019）
   是 mirui 生态的长期能力；其中动态模块需要单独的安全/内存预算论证，不进入 v0。
6. **无 FPU / Q24.8 / 全面预算**：mirui 支持无 FPU MCU 并把容量写入各种 API；我们接受 v0 的
   f32 + alloc 选择，但若要达到「所有受限目标」的 parity，必须按 0006/0016 的测量再评估，
   不能靠当前 host 结果推断。

## 3. 不由 mirui 决定的差异（保留）

- 我们使用 **Bevy ECS/App/Schedule**；不建立第二套 ECS。
- 我们使用 **独立 UiTree** 与 `Surface`/damage 语义；不直接采用 `bevy_ui` 作为跨端底层
  （[决策 0002](../decisions/0002-bevy-ui-boundary.md)）。
- 我们不照搬 `mirui` 的宏语法/VM/目录；API 和实现可以不同。目标是对标「用户能做什么」和
  「资源/平台覆盖」，不是逐项复制代码。
- 当前 v0 的刻意不做项（CJK、主题、动画、a11y、动态模块等）是**延后**，不是永久放弃；
  具体落点见上表及 0007 之后各 plan。

## 4. 规划完整性结论

- **v0 主线（0001–0006）**：目标、契约、依赖、退出条件、风险和验证方式已写清；当前 0003 进行中。
- **最终能力对标**：此前 0007 只有一个候选清单，覆盖不够；本文件把它补成能力域矩阵，并按
  依赖拆出 0008–0019 的专门 plan。
- 仍属于「未排期/未承诺」的：各 post-v0 plan 的日期/人力/发布版本；它们不是 0001–0006 的
  退出条件。**能力域上已覆盖，不代表已实现或已承诺交付日期。**
- 下一步：先完成 0003 的剩余工作，再依次推进 0004–0006；post-v0 计划在这些前置满足后
  按各自依赖启动。期间任何能力范围变化都要同步 PRD、本矩阵和 0007。

相关：[PRD](../PRD.md) · [architecture](../architecture/README.md) ·
[0007 · Post-v0 路线](../plans/0007-post-v0-candidates.md)
