---
title: "0002 · 无 Bevy 的 CPU 垂直切片"
status: complete
depends_on: ["0001"]
unlocks: ["0003"]
updated: "2026-12-18"
---

# 0002 · 无 Bevy 的 CPU 垂直切片

## 目标

在没有 Bevy、没有 GPU、没有窗口的情况下，把「一棵带样式的 UI 树 → 布局 → 绘制命令 →
软件像素 → 图片」这条链路跑通，并让 320×240 的首帧可重复。

## 依赖与解锁

- 依赖：0001 的 core 树/布局/damage/几何和 Taffy 适配。
- 解锁：0003 的增量链路（它需要可工作的静态帧作为基线）。

## 工作包

- [x] `embedded_ui_render`：`Color`（straight alpha）、`PixelFormat`（RGB565 / RGB565Swapped /
  RGB888 / RGBA8888）、`FrameBuffer`、`PixelWindow`（origin/stride/format/row）。
- [x] `DrawCommand`：`FillRect`、`StrokeRect`、`Text`、`PushClip`、`PopClip`；`DrawList` 为临时 scratch。
- [x] 软件光栅器：矩形填充/描边、alpha 混合、clip 栈、8×8 bitmap 文本；无 AA/圆角/渐变/图片。
- [x] `bitmap_text_size`：单行字符数 × 8 × scale；未知字符跳过但占一个 cell。
- [x] widget 数据与构建器：`Ui::root`、`container`、`panel`、`text`、`heading`、`muted`、
  `text_styled`、`button`；固定 dark `Theme`（仅为 v0 外观）。
- [x] 文本/Button 叶子测量接入 Taffy：文本测量尺寸成为布局输入。
- [x] `Ui::sync` / `paint_damage`：把尺寸/测量写入树、按 damage 生成命令、软件绘制。
- [x] `examples/dashboard`：320×240 的 Device Status 面板；输出 `dashboard-initial.ppm` 与
  `dashboard-updated.ppm`，并打印 damage/layout 统计。
- [x] 初始帧 FNV-1a golden hash 测试；文档资产保存了转换后的 PNG 参考图。
- [x] 每个 crate 的 README 包含可用示例与边界；`just check` 可重跑。

## 退出条件

- [x] 无窗口示例能在 320×240 目标上用软件渲染输出确定性画面；同一输入重复运行得到相同
      RGB888 字节与同一 golden hash。
- [x] 有 layout 单元测试：padding/gap、测量叶子、hidden 零 bounds、逻辑→物理取整与裁剪。
- [x] 有 render 单元测试：RGB565 roundtrip、PixelWindow 行可见性、alpha、clip、bitmap 文本。
- [x] `cargo test --workspace` 通过；`cargo clippy --workspace --all-targets -- -D warnings` 通过。
- [x] 三个共享 crate（core/render/widgets）在 `riscv32imac-unknown-none-elf` 上 `cargo check` 通过。
- [x] 没有 Bevy / `bevy_ui` / `wgpu` / `std` 进入共享 crate 的依赖图；`unsafe` 被禁止。
- [x] [STATUS](../STATUS.md) 和 README 明确区分已实现与计划。

**0002 的边界（不要误读）**：只完成软件渲染和最小 widget 外观；不是可用的完整 GUI。尚无输入、
Bevy 集成、Slider/文本输入、圆角/图片、字体系统、父级裁剪。详见 [STATUS](../STATUS.md)。

## 验证命令

```bash
cargo test -p embedded_ui_core
cargo test -p embedded_ui_render
cargo test -p embedded_ui_widgets
cargo run -p dashboard
cargo check -p embedded_ui_render --target riscv32imac-unknown-none-elf
cargo check -p embedded_ui_widgets --target riscv32imac-unknown-none-elf
```

`cargo run -p dashboard` 的预期输出（当前版本）：首帧 1 个全屏 damage 区域、首次 layout=1；
温度等宽更新 1 个 damage 区域且 layouts ran 0；状态变长会运行布局。输出位置：
`target/ebevy/dashboard/dashboard-initial.ppm` 与 `dashboard-updated.ppm`。

## 证据

- [incremental.rs](../../crates/embedded_ui_widgets/tests/incremental.rs) 的
  `initial_frame_pixels_are_deterministic`：FNV-1a hash `0x7dabc9a62ed75105`（320×240 初始帧）。
- 截图参考：[dashboard-initial.png](../assets/dashboard-initial.png)。
- 具体测试列表见 [STATUS](../STATUS.md) 的「Implemented and tested」。

## 不在本计划

- 增量失效/damage/绑定（0003）；Bevy 插件与声明式 API（0004）；输入/焦点（0005）；
  ESP32-S3 模拟与上板（0006）；中文、整形、IME、图片、圆角、AA、滚动、主题系统；
  任何性能/内存数字承诺（未测量）。
