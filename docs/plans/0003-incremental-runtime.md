---
title: "0003 · 增量运行时"
status: in_progress
depends_on: ["0002"]
unlocks: ["0004", "0005"]
updated: "2026-12-18"
---

# 0003 · 增量运行时

## 目标

把「一次改动」和「要重画多少」之间的账算清楚：Layout 与 Paint 分开失效，旧/新几何都进入
damage，有界地合并区域，失败保留待重试，成功 `Surface::end` 才确认。再加一个最小的
binding/revision 路径，让应用状态变化可以声明式地进入同一套失效规则。

完成本计划后，0004 才能把 Runtime 接进 Bevy；0005 才能在此之上做输入/focus。

## 依赖与解锁

- 依赖：0002 的静态软件帧、布局/测量与 Surface 骨架。
- 解锁：0004（Bevy 集成）、0005（输入/焦点；0005 的事件处理也遵循这里的状态机）。

## 已完成的工作包

- [x] **失效分层**：`set_fill` 只 mark Paint，不触发 layout；`set_text` 先比较内容，
      改变则更新测量并 mark Paint；测量改变才令 layout_dirty。
- [x] **旧 ∪ 新 damage**：`LayoutChange` 记录 old/new bounds；`Ui::sync` 将其并集转为
      damage；`PhysicalRect::from_logical` 负责取整与裁剪。
- [x] **有界 DirtyRegions**：`DirtyRegions<N>` 固定数组；满时合并（重叠/邻接/最少面积），
      不丢区域；core 单元测试覆盖合并与满容量。
- [x] **Presenter 语义**：`Ui::render` 处理 `needs_redraw`、`Persistence::Transient`、begin →
      paint_damage → flush → end → ack；任一失败保留 damage；`abort` 路径已实现。
- [x] **统计**：`Ui::layout_runs()`、`RenderStats { layout_ran, damage, flushed_regions,
      flushed_bytes }`；测试能直接断言 damage 集合和「区域外像素不变」。
- [x] **自动化测试**：首帧全屏、等宽文本局部更新、颜色改变不布局、文本测量重排旧/新 bounds、
      flush 失败重试、end 失败重试、`needs_redraw` 全屏、transient 全屏、节点容量错误、
      golden hash（详见 [incremental.rs](../../crates/embedded_ui_widgets/tests/incremental.rs)）。
- [x] **窗口/像素契约**：`PixelWindow` 带 origin/stride/format；`RecordingSurface` 按行复制
      验证 region 约定；失败注入测试。
- [x] [STATUS](../STATUS.md) 如实标为 `in_progress`，列出缺口。

## 待完成的工作包

- [ ] **最小 Binding/Revision 表**
  - `BindingId`（或等价物）+ 目标节点/属性 + source revision + `last_seen_revision`；
  - 显式 API 能注册/更新一个绑定（应用状态→一个 UI 属性），值相等门控后不失效；
  - 和当前 `set_text`/`set_fill` 的关系写清：显式 setter 是最小路径，绑定只是 source
    revision 的适配，不能另起第二套属性存储；
  - 只做 v0 所需的 `Changed`/revision 语义，不做 Computed/Effect 图；
  - 测试：revision 不变 → 零 damage；revision 变但值相同 → 零 damage；值变 → 正确
    Layout/Paint 失效（文字 vs fill）。
- [ ] **Clip 规则落地**
  - 明确并实现 damage 裁剪到 viewport 与祖先 clip 的语义（当前只裁 viewport）；
  - paint 与 damage 必须共用同一套 clip 计算；如果 v0 暂不支持祖先 clip，则要在 API 中
    明确「子节点不得溢出父级」并加测试/文档，不能默默漏画；
  - 至少一个集成测试覆盖 clip 的 damage 候选；滚动 clip 留到 W1/0005 之后。
- [ ] **补齐测试**
  - 同值 `set_text`/`set_fill` 调用后 zero damage；
  - 结构变化（添加/删除/重挂）的 damage 与旧像素不残留；
  - `DirtyRegions<8>` 在 `Ui::render` 路径上的溢出覆盖（构造 >8 个不相邻变化区域）；
  - 布局失败不污染几何、不派发空间输入（如已有可调用入口，至少先测 `sync` 错误路径）。
- [ ] **Harden 容量与错误的一致性**
  - 评估将 `UiLimits` 扩展为绑定/事件/draw command 的容量配置（具体上限可在 0006 实现，
    但 0003 要把字段和错误语义先写进计划/接口决策，避免 0004 再改核心签名）。

## 退出条件

- [ ] 上述待完成工作包全部完成，且 `cargo fmt --all -- --check`、`cargo clippy --workspace
      --all-targets -- -D warnings`、`cargo test --workspace` 通过。
- [ ] 自动化断言覆盖：
  - [x] 初始帧一次全屏 flush；
  - [x] 仅颜色改变：不重新布局，只 flush 该矩形；区域外像素逐字节不变；
  - [x] 文本测量变化：布局运行，damage 覆盖 old ∪ new；
  - [ ] 同值写入 / 无变化 tick：零布局、零绘制、零 flush（无变化 tick 已测；同值写入需补测）；
  - [x] flush/end 失败：damage 保留，下次成功才清除；
  - [x] `needs_redraw` 全屏并成功清除；
  - [x] transient surface 有 damage 全屏；无 damage 不 flush；
  - [ ] 脏区上限溢出：不丢区域（core 单元已测合并；需运行时集成用例）。
- [ ] Binding/revision 的最小路径有测试，且没有引入第二个 ECS 或通用响应式图。
- [ ] [STATUS](../STATUS.md) 更新为 `complete`（或把未满足项明确写出——不得把部分写成全部）；
      计划状态表同步。
- [ ] 文档（PRD/architecture）与 public API 一致；新增公共 API 有 README/示例。

## 建议实现顺序

1. binding/revision 表 + 同值门控测试（它决定了下一次失效类型）；
2. Clip 语义（先 viewport，再决定祖先 clip 的最小实现）；
3. 结构/同值/溢出测试；
4. `UiLimits` 的字段决定（放在 0006 实现前）；
5. 更新 STATUS 与计划勾选。

## 验证命令

```bash
cargo test -p embedded_ui_core
cargo test -p embedded_ui_render
cargo test -p embedded_ui_widgets
cargo run -p dashboard
just check
```

`cargo run -p dashboard` 当前会打印「temperature update 1 damage region, layouts ran 0」等
统计；它是观测值，不是耗时/内存基准。

## 不在本计划

- Bevy 插件、SystemSet、`Changed<T>` 适配、builder（0004）；
- 输入事件、hit-test、focus、按钮点击（0005）；
- ESP32 模拟与实板（0006）；
- 新增控件（Slider 等）、主题、动画、文本整形/CJK/IME；
- 通用响应式图（Computed/Effect）、异步资源等待、alloc 计数/峰值（后续）；
- 任何性能、内存、帧率的数字宣称。

## 风险与未决问题

- **binding API 形状**：需在 0003 决定成员/生命周期/值类型（避免为通用图过早抽象）；
- **clip 模型**：默认 clip 到父边界会改变溢出行为；必须明确是「v0 约束」还是实现 clip 栈；
- **溢出覆盖**：合并策略是在 core 固定测试的；`Ui` 层的区域数量与 merge 后 overdraw 需要
  被观测；不能只看 `damage.len()` 就说省。
