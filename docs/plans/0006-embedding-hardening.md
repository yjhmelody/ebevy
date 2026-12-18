---
title: "0006 · 嵌入式加固与首板"
status: planned
depends_on: ["0005"]
unlocks: ["post-v0"]
updated: "2026-12-18"
---

# 0006 · 嵌入式加固与首板

## 目标

把「在 host 上能跑」推进到「有明确资源预算、能在 ESP32-S3 等价参数下模拟、能指向实板验证」。
关键是给证据和边界，而不是加更多功能。

- [ ] 使用显式 `UiLimits` 给节点/深度/绑定/事件/绘制命令/文本缓存等设上限，全部超限返回
      类型化错误；
- [ ] 记录 host 和裸机 target 上的分配、内存、栈与时间证据（能测多少测多少，不能测的标注
      未验证）；
- [ ] 做一个 ESP32-S3 参数的 host 模拟显示端：240×240、RGB565（含 swapped 情形）、有限
      传输缓冲、SPI 窗口式局部 flush；
- [ ] 真实上板作为独立 gate；没有硬件时明确写「未验证」，不能用模拟替代。

## 依赖与解锁

- **依赖**：0005（输入/焦点/状态控件）与 0003（damage/Surface 语义）。
- **解锁**：post-v0 的更多平台/控件/性能工作；本计划不自动解锁任何未经测量的性能承诺。

## 工作包

### A. 预算、上限与错误

- [ ] 设计/实现完整 `UiLimits`（名称可调整）：至少节点数、树深、绑定数、事件队列长度、
      damage 区域数量、draw command 数量、文本内容/字形缓存预算（若已有文本缓存）；
      每项都有明确错误语义和测试。
- [ ] 给 `append_child`/`add` 加树深检查；给事件/绑定/draw list 加上限；溢出时不 panic、
      不丢弃 damage，必要时返回错误并保留上一帧可显示状态。
- [ ] 明确固定容量 vs `alloc` 的边界：哪些结构是 const generic、哪些是运行时预算；记录
      为什么，避免为了预算引入不必要的泛型爆炸。
- [ ] 对当前已知分配点做审计：`compute_layout` 的 mirror/absolute Vec、`take_layout_changes`/
      `take_paint_dirty`、draw list、Taffy 内部；标明每帧/首次分配的归属与生命周期。
- [ ] 需要时引入测试用 allocation counter / scratch 复用；把测量结果写入 `STATUS` 或
      单独的 `docs/evidence/`，带 host/target、配置与样本数。
- [ ] 0006 是容量预算的**唯一登记处**：`UiLimits`/配置入口与 [architecture 04](../architecture/04-mirui-062-alignment.md) §4
      的 App/Host 统一；为 View 注册表、响应式图（signal/computed/effect/边）、离屏/输出、
      glyph cache 等后续预算预留分类与命名（可先只文档化，未实现字段明确标未做）。
- [ ] 0006 不另造一套 AppConfig；若 0016 需要扩展配置字段，走同一个 `UiLimits`/config
      结构（或明确记录两层的分工与迁移）。

### B. Target 与资源证据

- [ ] `riscv32imac-unknown-none-elf`（或选定的 target）上 compile check 持续通过；
      必要的 `thumbv...` target 评估记录在文档。
- [ ] 以 release 配置记录：静态大小（text/data/bss）、可用时的栈高水位、峰值堆、代表性
      UI 的布局/绘制耗时；若无法测量某一项，说明为什么。
- [ ] 不用桌面数字冒充 MCU 数字；每个数字带环境、样本、构建 profile、负载说明。

### C. ESP32-S3 等价 host 模拟

- [ ] `examples/` 或测试宿主提供 240×240（或首个真实屏幕分辨率）模拟显示端：
      RGB565 / RGB565Swapped + 有限传输 buffer；可选 SPI 窗口式局部刷新。
- [ ] 同一 view 在模拟端和 host 大屏分别显示（view 可用响应式布局适配不同尺寸，或选择
      相同 viewport 做一致性比较）。
- [ ] 输出每帧的 `damage`、`flushed_regions`、`flushed_bytes`、传输窗口/合并行为；用证据
      说明「改变一个数值只刷新必要区域」。
- [ ] 对比 0002 的 host snapshot；在同一 viewport、同一格式、同一 view 下逻辑 bounds 与
      damage 计划一致；差异不能静默接受。
- [ ] 模拟参数与实板屏幕/驱动差异写入文档；不要把模拟通过写成实板通过。

### D. 真实硬件 gate（与 CI 分离）

- [ ] 选定具体 ESP32-S3 板、屏幕控制器、SPI/DMA 方案，写一个独立的 board plan/proof；
      包括初始化、SPI 窗口写、像素字节序、传输完成/错误处理。
- [ ] 如果硬件可用：上板运行同一 view，记录照片/串口日志/传输计数与观察到的 flush 局部性；
      如果不可用：在 STATUS 写「未验证」，不将 gate 勾选。
- [ ] 测量真实内存/时序；确认双缓冲/DMA 所需的缓冲所有权与同步（如果尚未实现异步提交，
      则明确本板使用同步 flush 的代价与限制）。

### E. 文档与状态

- [ ] 更新 `STATUS`（所有证据/未验证项）、PRD 的验收、计划状态和任何决策记录。
- [ ] 把所有「尚未支持」列出来（例如没有中文/IME、没有完整控件/主题/动画、没有异步 DMA
      等），避免用户误以为 v0 是完整 GUI。
- [ ] 评估 post-v0 的优先顺序（T1 文本、W1 控件等）并给出依赖明确的下一批 plan。

## 退出条件

- [ ] `UiLimits` 的所有字段都有实现、错误路径与测试；节点/深度/事件/draw command 都有明确
      上限；`DirtyRegions` 满时不丢 damage。
- [ ] host 与裸机 target 的资源证据表完成（至少：核心目标编译通过、代表性 UI 的堆/分配
      计数、release 二进制大小；栈/耗时有实测或明确未测）。
- [ ] ESP32-S3 等价模拟宿主可运行，同一份 view 输出一致的布局/damage 计划与局部 flush
      数据；`flushed_bytes` 等计数有记录。
- [ ] 真实板 gate 明确：要么有实板证据，要么在 STATUS 标成未验证（不能被模拟替代）。
- [ ] `just check` 通过；文档与实现一致；计划状态同步。
- [ ] `UiLimits`/配置入口与 0006 的 App 层归属一致；后续预算类别的登记表已文档化（未实现项不写成已有）。
- [ ] 没有未测量的性能/内存数字被写成事实。

## 验证命令（目标）

```bash
just check
cargo check --release --target riscv32imac-unknown-none-elf
# 模拟宿主、统计/证据命令在实现时提供并写入 README
```

## 不在本计划

- 完整 widget 库、主题/动画/无障碍、中文字体/IME（分别属于 post-v0 的 W/H/A/T 计划）；
- 多显示器、多 Surface、GPU 后端、Web 预览；
- 动态模块/VM；
- 把系统移植到每个 RTOS/芯片（只验证 ESP32-S3 首目标，其它平台另立 plan）。

## 风险

- 没有真实硬件时，0006 的实板 gate 会一直是 `blocked/unverified`；不要把 host sim 当结论；
- `no_std` 编译通过不等于链接/运行成功（需要分配器、临界区、启动代码）；
- Taffy/`f32` 在无 FPU target 的软浮点成本未测；如果差，再评估定点后端，而不是盲换；
- 预算过严可能让 UI 构建失败，过松失去意义：需要以真实用例测参数，记录调整理由。
