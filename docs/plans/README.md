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
| 0003 | [增量运行时](0003-incremental-runtime.md) | **in_progress** | 0002 | 0004、0005 | layout/paint 分离、damage、绑定/revision、Surface 重试语义完整 |
| 0004 | [Bevy 集成 + 声明式 API](0004-bevy-integration.md) | **planned** | 0003 | 0005 | `bevy_embedded_ui` 插件/调度/句柄/builder；同一 view 的 host 预览 |
| 0005 | [输入 / 焦点 / 交互](0005-input-focus.md) | **planned** | 0004 | 0006 | 事件队列、hit-test、focus、Button 交互、首个状态控件 |
| 0006 | [嵌入式加固 + 首板](0006-embedding-hardening.md) | **planned** | 0005 | post-v0 | 总预算/容量错误、ESP32-S3 等价模拟、测量证据、实板 gate |
| 0007 | [Post-v0 候选池](0007-post-v0-candidates.md) | not scheduled | 各自前置 | — | 文本系统、widget 库、主题/动画、无障碍、更多后端 |

## 当前 0003 的剩余项（详情见 plan）

- [ ] 最小 binding/revision 表（不造通用响应式图）
- [ ] 祖先 clip 与 damage 的精确规则（当前只裁 viewport）
- [ ] `DirtyRegions` 溢出在运行时的集成测试
- [ ] 同值写入无变化的显式测试、结构变更/子树移动的 damage 测试
- [ ] 绑定、事件、draw command 等上限的规划与错误路径（可拆到 0004/0006）

0003 的已实现部分见 [0003 实施清单](0003-incremental-runtime.md) 和
[STATUS](../STATUS.md)。0004 尚未创建 `bevy_embedded_ui` crate。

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

## 后续候选与它们的依赖

| 候选 | 前置（至少） | 说明 |
| --- | --- | --- |
| T1 文本系统 | 0003 + 0005 | CJK、整形、字形缓存、文本容量、IME 输入是独立里程碑 |
| W1 常用控件 | 0005 | Slider/Checkbox/Switch/ProgressBar/ScrollView，先证明交互与滚动 |
| W2 高级控件 | W1 + T1 | TextInput/Dropdown/List/Table/Chart/Navigation 等 |
| H1 Theme/Animation | 0005 | 主题 token、状态 layer、动画；必须遵守失效分级 |
| A1 Accessibility | 0005 | AccessKit/语义树、焦点、辅助技术 |
| P1 更多后端/预览 | 0006（Surface 稳定） | Web Canvas、wgpu、Linux framebuffer、桌面窗口预览 |
| D1 诊断/性能工具 | 0003 之后可逐步 | 计数器、分配追踪、帧分析、preview 工具 |

这些是候选，不是当前已经排期的承诺；开始前要有自己的 plan、退出条件和证据要求。
