---
title: "0001 · 契约与可行性"
status: complete
depends_on: []
unlocks: ["0002"]
updated: "2026-12-18"
---

# 0001 · 契约与可行性

## 目标

在写渲染或 Bevy 集成之前，验证路线的三个关键前提：

1. `embedded_ui_core` 可以在 `no_std + alloc` 下工作，且不依赖 Bevy/GPU/std；
2. Taffy 0.14 可以作为布局实现并编译到裸机 target，同时不把 Taffy 类型泄漏到公共 API；
3. 六个契约（Widget Tree、Binding、Layout、Dirty Tracking、Renderer、Surface）能写成不依赖
   第二套 ECS 的稳定边界。

## 依赖与解锁

- 依赖：无。
- 解锁：0002（CPU 垂直切片）。

## 工作包

- [x] 完成 vut / mirui 调研，记录可借鉴机制与边界（[研究报告](../research/bevy-embedded-ui-research-and-design.md)）。
- [x] 形成并接受 [决策记录 0001](../decisions/0001-v0-direction.md)：独立 UiTree + Bevy 应用层、
  `no_std + alloc`、Taffy 0.14、软件渲染优先、ESP32-S3 首目标、ASCII 文本 v0。
- [x] 建立 workspace 与依赖方向：`embedded_ui_core` → `embedded_ui_render` → `embedded_ui_widgets`；
  `bevy_embedded_ui` 留到 0004，不在 core 依赖中出现。
- [x] 写 core 基础：代际 `NodeId`、`UiTree<D>`、`LayoutStyle`、逻辑/物理几何、
  `DirtyRegions<N>`、容量错误。
- [x] 实现 Taffy 0.14 适配（`taffy-layout` 可选 feature）：row/column、padding、gap、
  width/height、grow/shrink、align/justify、叶子测量；Taffy 类型不进入公开契约。
- [x] 用 `riscv32imac-unknown-none-elf` 编译检查 core（含/不含 Taffy feature）；记录
  Taffy 0.14 在 no_std target 上可编译的探针。
- [x] 建好 `justfile`、每 crate README（crate 根 `include_str!` 嵌入）、AGENTS 工作规则。

## 退出条件

- [x] `cargo test -p embedded_ui_core` 通过（树代际/容量/cycle、布局 padding/gap/测量/隐藏、
  几何取整、damage 合并）。
- [x] `cargo check -p embedded_ui_core --no-default-features --target riscv32imac-unknown-none-elf`
      与带 `taffy-layout` 的同一 target 检查通过。
- [x] core 的依赖只有可选 Taffy + `alloc`；没有 Bevy / `bevy_ui` / `wgpu` / `std` / 线程。
- [x] 公开布局 API 是本项目的 `LayoutStyle` / `Dimension`，不是 Taffy 类型。
- [x] 六个契约写进 [architecture](../architecture/01-contracts.md)；产品范围写进 [PRD](../PRD.md)。
- [x] 没有把未测量的性能/内存数字写为事实。

## 验证命令

```bash
cargo test -p embedded_ui_core
cargo check -p embedded_ui_core --no-default-features --target riscv32imac-unknown-none-elf
cargo check -p embedded_ui_core --target riscv32imac-unknown-none-elf
```

> 本计划是回溯补录的：0001 的实现与 0002 的第一片一起提交，证据以当前仓库内测试/命令为准。
> 这并不改变退出条件的含义。

## 证据与工件

- [core tree](../../crates/embedded_ui_core/src/tree.rs)、[style](../../crates/embedded_ui_core/src/style.rs)、
  [layout](../../crates/embedded_ui_core/src/layout.rs)、[damage](../../crates/embedded_ui_core/src/damage.rs)；
- 测试与命令见上；当前 `just check` 覆盖 fmt/clippy/test/no_std 检查。

## 不在本计划

- 任何像素渲染、widget、Surface 实现（属于 0002）；
- 增量 damage / binding（属于 0003）；
- Bevy 集成、输入、硬件验证（属于 0004–0006）；
- 零分配、Q24.8、更多布局特性（未接受为 v0 前提）；
- 许可证选择、发布与 CI 托管服务（后续工程事项）。
