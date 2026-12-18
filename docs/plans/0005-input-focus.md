---
title: "0005 · 输入、焦点与交互"
status: planned
depends_on: ["0004"]
unlocks: ["0006"]
updated: "2026-12-18"
---

# 0005 · 输入、焦点与交互

## 目标

让 UI 真正可操作：平台事件归一化为 `UiEvent`，按最新布局做 hit-test，驱动焦点与 pointer
capture，产生语义 action；Button/至少一个状态控件能通过交互改变应用状态，并走 0003 的增量
damage/Surface 路径。

输入语义属于 UI Runtime（不依赖 Bevy 或某个窗口库）；Bevy 只是输入事件的一个来源。

## 依赖与解锁

- **依赖**：0004（Bevy 适配层、`UiHandle`/事件出口）与 0003（damage/绑定/重试状态机）。
- **解锁**：0006（首板验收需要在真实输入形式下检查）。

## 工作包

### A. 归一化输入与队列

- [ ] `UiEvent`：pointer move/down/up、touch 起点/移动/结束（至少作为 pointer 别名）、
      key down/up；坐标明确是逻辑像素，宿主负责物理到逻辑的转换。
- [ ] 有界事件队列（容量显式，超限 error/报告，不丢而不报）；可合并高频 pointer move，
      但不能改变 down/up 的次序。
- [ ] 输入是外部驱动/Behave 适配器送入；Core 不轮询窗口、不使用墙钟、不阻塞。
- [ ] Bevy 输入适配：把 `bevy_input` 事件按 schedule 放进队列（0004 的 SystemSet 次序）。

### B. Hit test 与事件路由

- [ ] 命中前保证 `ensure_layout()` 成功；失败一帧不派发空间输入。
- [ ] 仅可见、命中测试通过且适合交互的节点参与；绘制顺序/子节点顺序与 topmost 规则明确。
- [ ] pointer capture：按下命中的节点捕获后续 move/up；释放/取消有确定语义；离开窗口或
      节点删除的处理要定义。
- [ ] 事件从最具体节点路由到其可交互祖先（如需冒泡则规则明确），disabled 节点不响应。
- [ ] 输入处理导致的失效进入同一帧的 settle；不允许无限事件→失效循环。

### C. 焦点与键盘导航

- [ ] 可聚焦节点（focusable）与 tab order：树顺序（或显式 tab index）可预测。
- [ ] Tab / Shift+Tab 顺序、方向键空间导航的最小实现；焦点环的绘制只是 Paint 失效。
- [ ] Enter/Space 激活 Button；焦点丢失/节点删除/不可见后有明确 fallback。
- [ ] 焦点管理和 hit-test 共用缓存几何，不重新布局来查询 bounds。
- [ ] 键盘/焦点行为有确定性测试，不依赖窗口。

### D. Action 与基础控件

- [ ] 语义 action：`Click(node)`、`ValueChanged(node, value)` 等，有界队列到 Bevy 事件/
      Observer；不把通用闭包存进 Core。
- [ ] Button 的 hover/pressed/disabled/focus 外观与状态（可从简化版开始），并确保
      画面状态变化只发 Paint 失效（除测量/布局改变）。
- [ ] **一个状态控件**（建议 Slider）完整走通：输入 → 值更新 → 绑定/用户处理 →
      `ValueChanged` action → 增量重绘/局部 flush。值改变不能默认升级为全屏重绘。
- [ ] 如果实现 Slider，至少支持 pointer 拖动、键盘步进、边界约束、禁用状态。

### E. 测试、示例与文档

- [ ] 测试：点击命中/未命中、点在控件外、pointer capture、clip 外不命中、disabled 不响应、
      Tab 顺序、焦点删除 fallback、事件坐标/逻辑 scaling、队列满错误。
- [ ] 一个可交互的 headless Bevy 测试/示例；不要求打开窗口。
- [ ] README/STATUS/architecture 更新；输入/焦点模块的分配与容量写清楚。

## 退出条件

- [ ] 在无窗口 App 中注入 pointer/key 事件后，命中节点收到正确 action；未命中节点不触发。
- [ ] `ensure_layout` 在命中前生效；布局失败不派发空间事件（有测试）。
- [ ] Tab/Shift+Tab、方向导航、Enter/Space 激活有测试；焦点在节点删除后不悬空。
- [ ] pointer capture 保证按下与释放配对；滑出/释放/取消行为可预测。
- [ ] 一个状态控件（Slider 或等价物）展示 interaction → value → 局部 damage/flush 闭环；
      值改变不导致全屏伤害（除正常重排区域）。
- [ ] 事件队列、绑定表等容量有上限与错误；没有隐式无限增长。
- [ ] Core 仍 `no_std + alloc`，不依赖 Bevy；Bevy 适配只在 `bevy_embedded_ui`。
- [ ] `just check`/STATUS/计划状态更新为 complete；未实现/未测试的项不冒称。

## 验证命令（目标）

```bash
cargo test --workspace
# 新增的输入/focus 集成测试与可交互示例的命令在实现时补进 README
just check
```

## 不在本计划

- 中文文本输入、IME、复制粘贴、文本选择（T1 / TextInput）；
- 手势识别、滚动手势/惯性（W1/W2 之后）；
- 无障碍语义树（A1）；
- 完整动画/过渡（H1）；
- 真实 ESP32 输入外设与实板；
- 鼠标悬停/触摸多点等全部平台特性（最小 pointer/key 先）。

## 未决问题

- 事件坐标的缩放来源（Surface 的 logical size 与 scale；Bevy 窗口物理→逻辑谁来归一化）；
- 冒泡/捕获模型是否 v0 需要，还是只做「最具体命中节点 + 祖先 action」；
- tab order 的显式 index 是否 v0 需要；
- Slider 是否就是 0005 的第一个状态控件（还是更简单的 Toggle）。
