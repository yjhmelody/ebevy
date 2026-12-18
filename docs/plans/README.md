# Plans — 依赖顺序与迭代入口

本目录把 [PRD](../PRD.md) 和 [architecture](../architecture/README.md) 拆成可执行、可验收的阶段。
**当前状态只以 [STATUS](../STATUS.md) 为准**；plan 文件描述目标、依赖、工作包与退出条件，不把计划
当成实现。

## 依赖图

```
                      ┌──────────────────────────────┐
                      │  后续候选（post-v0，不在关键路径） │
                      │  T1 文本 · W1/W2 widgets      │
                      │  H1 theme/animation · A1 a11y │
                      │  P1 更多后端 · D1 诊断/性能     │
                      └───────────────┬──────────────┘
                                      │（在相应前置完成后独立立项）
                                      │
0001 ──▶ 0002 ──▶ 0003 ──▶ 0004 ──▶ 0005 ──▶ 0006
契约      CPU     增量     Bevy     输入    嵌入式
可行性    切片    运行时   集成     焦点    加固/首板
```

- **0001 → 0002 → 0003 → 0004 → 0005 → 0006** 是主线；每个阶段只有在其依赖阶段的 **退出条件** 满足后
  才能开始。文档可以先写，但开始工作前必须重读当前 STATUS 和上阶段交付。
- 允许在等待期间做不承诺行为的调研/讨论，不允许提前在代码中宣称下一阶段的能力。
- 每个阶段完成后：更新本文件状态表、对应 plan 的复选框、`STATUS.md`，并在 plan 中记录
  可复现证据（测试命令、截图、计数或 target check）。
- 如果发现依赖必须倒置或需要推翻已接受决策，先写新的 decisions 文档并更新 PRD/architecture；
  不在实现里偷偷绕开。

## 状态表

| 编号 | Plan | 状态 | 依赖 | 解锁 | 退出条件摘要 |
| --- | --- | --- | --- | --- | --- |
| 0001 | [契约 + 可行性](0001-contracts-and-feasibility.md) | **complete** | — | 0002 | workspace、决策、core `no_std + alloc`、Taffy 0.14 适配可编译/测试 |
| 0002 | [CPU 垂直切片](0002-cpu-vertical-slice.md) | **complete** | 0001 | 0003 | 320×240 软件渲染、基本 widget、黄金哈希、layout/render/widget 测试 |
| 0003 | [增量运行时](0003-incremental-runtime.md) | **complete** | 0002 | 0004、0005 | layout/paint 分离、damage、绑定/revision、Surface 重试语义完整 |
| 0004 | [Bevy 集成 + 声明式 API](0004-bevy-integration.md) | **complete** | 0003 | 0005 | `ebevy_integration` 插件/调度/句柄/builder；同一 view 的 host 预览 |
| 0005 | [输入 / 焦点 / 交互](0005-input-focus.md) | **complete** | 0004 | 0006 | 事件队列、hit-test、focus、Button 交互、首个状态控件（Slider） |
| 0006 | [嵌入式加固 + 首板](0006-embedding-hardening.md) | **planned** | 0005 | post-v0 | 总预算/容量错误、ESP32-S3 等价模拟、测量证据、实板 gate |
| 0007 | [Post-v0 候选池](0007-post-v0-candidates.md) | not scheduled | 各自前置 | — | 文本系统、widget 库、主题/动画、无障碍、更多后端 |

## 0003 完成情况

- [x] 最小 binding/revision 表（不造通用响应式图）
- [x] v0 clip 规则：damage 与 paint 只裁 viewport、无祖先 clip；溢出子节点仍绘制并 damage
- [x] `DirtyRegions` 溢出在 `Ui::render` 运行时的集成测试
- [x] 同值写入零工作、结构 add/remove/reparent 的 damage 与像素测试、布局失败路径
- [x] `UiLimits` 当前字段/默认值/错误已写入文档；事件→0005，树深/draw command→0006 的归属已记录

证据与剩余风险见 [0003 实施清单](0003-incremental-runtime.md) 和 [STATUS](../STATUS.md)。

## 0004 完成情况

- [x] `ebevy_integration`（Bevy 0.20.1，仅 `bevy_app` + `bevy_ecs`、无默认 feature）；
  `just deps` 证明共享 crate/host 无 Bevy、adapter 无 `bevy_ui`/`bevy_render`/`bevy_winit`/`wgpu`
- [x] `EmbeddedUiPlugin` + `UiRuntime`/`UiFrameBuffer`/非 Send `UiSurface`；命名 `UiSet` 顺序
  `Input → Actions → User → Bind → Layout → Paint → Present → Ack` 有 headless `App::update()` 测试
- [x] `Changed<Resource>` / `Changed<Component>` → 0003 revision 绑定；只求值变化源；值相等门控；
  fill-only 不 layout；同值写入零 damage
- [x] `UiNodeRef`/`UiHandle` 生命周期；stale 节点/绑定/动作是类型化错误；不 despawn、无隐藏全屏副作用
- [x] 普通 Rust `UiBuilder` + `app.ui(...)`；语义 action 队列 → Bevy observer `Event` / buffered `Message`
- [x] 共享 view（`examples/ebevy_shared_view`）被 desktop 快照、240×240 RGB565 `ebevy_mcu_sim` 和 headless Bevy
  使用；`host_parity` 自动比较 bounds / damage / flush 计划 / RGB565 量化像素
- [x] README/STATUS/architecture 02 更新；`just check`（含 no_std 与 deps）通过

证据与未验证项见 [0004 实施清单](0004-bevy-integration.md) 和 [STATUS](../STATUS.md)。

## 0005 完成情况

- [x] `UiEvent`（pointer move/down/up/cancel/leave、touch 别名、key down/up、逻辑坐标）+
  `UiLimits::max_events`（默认 32）同时约束输入事件与 action 队列；0004 的固定
  `ACTION_QUEUE_CAPACITY` 已移除；`InputError::QueueFull`/`ActionError::QueueFull`；
  连续同 pointer move 合并且不改变 down/up 次序；外部驱动 API
  （`enqueue_event`/`process_events`/`dispatch_event`）
- [x] `ensure_layout` 先于 hit-test；布局失败不消耗事件、不派发空间输入、可重试；
  hit-test 与 v0 paint 规则一致（可见链/topmost 逆向绘制顺序/disabled 吸收/非交互后代
  路由到最近可交互祖先/无祖先 clip → 溢出子控件可命中，视口外不命中）
- [x] 单 pointer capture 配对（按下→move/up；移出释放取消、leave/cancel/删除/隐藏/禁用
  不 Click；Slider 拖出 clamp）；hover 仅 enabled 交互控件
- [x] 焦点：可见链上未禁用的 Button/Slider，树先序 tab order；Tab/Shift+Tab 回绕；
  方向导航（gap 评分）；Enter/Space 激活 Button；Slider 消费 Left/Right；Escape 清焦点；
  删除/隐藏/禁用 fallback 为 `None`；焦点环纯 Paint、只 damage 旧/新节点；焦点与 hit-test
  共用缓存几何
- [x] `UiAction::{Click, ValueChanged}`；Button hover/pressed/disabled/focus 纯 Paint 视觉；
  Slider 拖动/键盘步进/边界/禁用/`ValueChanged`/局部 damage/flush（`set_slider_value`
  程序化写入 clamp/snap 且不发 action）
- [x] `bevy_input`（0.20.1，`keyboard`/`mouse`/`touch` 无默认 feature）适配器在
  `UiSet::Input`（`InputSystems` 之后、`Actions` 之前）消费 `KeyboardInput`/
  `MouseButtonInput`/`TouchInput` + `UiPointerState`（`set_ui_pointer_position`/
  `clear_ui_pointer_position`/`queue_ui_event`）；错误写入 `UiStatus`；Input 阶段布局计入
  `RenderStats::layout_ran`
- [x] `examples/ebevy_shared_view::settings_view` + `examples/ebevy_interactive` 21 步 headless 脚本
  示例（PPM 快照 + damage/flush/layout stats）；RGB888 desktop 与 RGB565 mcu-sim 240×240
  parity；headless Bevy 交互测试（8 个）
- [x] README / STATUS / architecture 01/02/03 / PRD / AGENTS 更新；`just check`（含
  no_std、deps）与 `just interactive-demo` 通过；未验证项（无 CJK/IME、无手势/多点、
  无显式 tab index、无 a11y、无 bevy_window/winit 光标集成、无实板）在 0005 与 STATUS 中
  明确记录

证据与未验证项见 [0005 实施清单](0005-input-focus.md) 和 [STATUS](../STATUS.md)。0006
（嵌入式加固/首板）尚未开始。

## 每个 plan 的固定结构

每份 plan 都包含：

1. **目标与边界**：这一阶段改变什么、不改变什么；
2. **依赖与解锁**：硬依赖的退出条件；
3. **工作包 Checklist**：可勾选的源码/测试/文档项；
4. **退出条件**：可复现、可核验的验收标准；
5. **验证命令**：运行什么、预期什么；
6. **不在本计划**：防止范围溢出。

工作包的完成与阶段状态分别管理：工作包可以提前做，但只有退出条件全部满足才把阶段
标为 `complete`。计划中的 `[ ]` 不代表任何承诺的实现时间；没有估算工期的任务列表不伪装
成日期计划。

## Post-v0 与 mirui 能力对标

最终能力目标是对标 mirui 0.62.0（本地 0.61.2 源码可对照）。能力域矩阵与差距在
[mirui 能力对标与差距清单](../research/mirui-capability-parity.md)；模块/架构级对照与
待决策项在 [mirui 0.62 架构对照与差距评估](../research/mirui-0.62-architecture-gap-analysis.md)，
它把每个能力域映射到下面的 plan（或明确标为有意的架构差异/不做）。依赖总纲是
[0007 · Post-v0 与 mirui 能力对标路线](0007-post-v0-candidates.md)。

推荐的模块级契约（Proposed）见
[architecture 04 · mirui 0.62 对齐](../architecture/04-mirui-062-alignment.md)。0008–0019 各自末尾的
「0.62 对照补遗」是 2026-12-18 新增的待实现/待决策条目，尚未逐项并入原有退出条件；开工前要
按 0007 的「架构前置」先确认对应决策，未决定的项不得写成已承诺能力。

| 编号 | 方向 | 前置 | 备注 |
| --- | --- | --- | --- |
| 0008 | [文本系统](0008-text-system.md) | 0003、0005 | 整形、CJK、换行、glyph cache、文本预算 |
| 0009 | [渲染与媒体](0009-rendering-and-media.md) | 0003、0006 | AA/矢量/图片/裁剪/效果/资产与缓存 |
| 0010 | [主题与国际化](0010-theme-and-i18n.md) | 0008、0009 | token/主题切换/状态层/locale |
| 0011 | [控件库 I：基础控件与滚动](0011-widgets-and-layout.md) | 0005、0008、0009 | 布局补全、常用控件、滚动/列表基础 |
| 0012 | [输入服务与文本编辑](0012-input-services-and-text-editing.md) | 0008、0011 | 手势/设备/IME/选区/剪贴板 |
| 0013 | [导航、浮层与高级控件](0013-navigation-and-advanced-widgets.md) | 0011、0012 | TextInput/Dropdown/虚拟列表/Dialog/Navigation |
| 0014 | [动画、数据与持久化](0014-animation-data-and-persistence.md) | 0005、0011 | 动画/弹簧/定时器/模型集合/持久化 |
| 0015 | [无障碍](0015-accessibility.md) | 0011、0013 | 语义树/角色状态/焦点/AccessKit 投影 |
| 0016 | [平台服务与后端](0016-platforms-and-backends.md) | 0006、0009、0012 | Desktop/Web/Linux/NuttX/移动端、DPI/lifecycle |
| 0017 | [工具链、预览与性能](0017-tooling-preview-and-performance.md) | 0006、0009 | 预览/回放/perf/文档/宏评估 |
| 0018 | [动态 UI 模块](0018-dynamic-ui-modules.md) | 0011、0013、0017 | 可选热重载；安全/预算要求最高 |
| 0019 | [音频与 2.5D/媒体扩展](0019-audio-and-sprite-extensions.md) | 0009、0017 | 整数 PCM、帧动画、Sprite Stack |

这些 plan 是 long-term parity 路线，尚未开始（planned）。没有日期/人力承诺；启动前要重读
其前置的退出条件和 [STATUS](../STATUS.md)。能力覆盖不等同于已实现；所有计划的详细
checklist、退出条件与不在范围都在各自文件中。
