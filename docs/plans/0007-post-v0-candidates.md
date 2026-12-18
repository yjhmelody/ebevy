---
title: "0007 · Post-v0 候选方向与依赖"
status: not_scheduled
depends_on: ["0003", "0005", "0006"]
updated: "2026-12-18"
---

# 0007 · Post-v0 候选方向与依赖

这些方向保持 [PRD](../PRD.md) 的产品目标，但**不进入 0001–0006 的退出条件**，也没有工期承诺。
开始其中任何一项之前：先写一份与 0001–0006 同结构的 plan，明确前置、退出条件和证据；若需要改变
已接受决策（如启用零分配、Q24.8、GPU 路径或第二套 API），先写新的决策记录。

## 候选依赖

```
0003 ──▶ T1 文本系统 ───────────────┐
0005 ──▶ W1 常用控件 ──▶ W2 高级控件 ◀┘
0005 ──▶ H1 主题 / 动画
0005 ──▶ A1 无障碍
0006 ──▶ P1 更多后端 / 预览
0003 ──▶ D1 诊断与性能工具（可逐步）
```

候选方向之间可以并行，但不要同时开太多；每个新的 crate/依赖要先过 NFR/依赖方向检查。

## T1 · 文本系统

**前置**：0003（damage/binding 稳定）、0005（文本输入之前需要 focus）。

范围候选：

- 字体资产与字形缓存（容量、LRU/淘汰、预分配）；
- 文本测量与换行/省略号/对齐；字体大小/字重；
- Unicode shaping、BiDi、CJK 回退、局部错误语义；
- `TextInput`/IME 所需的光标、选区、输入法接入；
- 保持 `Text` 的 layout + paint 失效分类，不允许文本更新无脑全屏。

**退出示例**：一个有界字形缓存的中文文本截图；文本内容溢出时保留旧值并报告 typed error；
文本变更只让相关区域 damage；在目标 target 上编译并记录字体/缓存内存；无默认 std 依赖。

**不照搬**：mirui 的 TextFlow 集成、VUT 的 Bevy text stack；先评估依赖的 `no_std`/alloc 与体积。

## W1 · 常用控件（第一批）

**前置**：0005（交互、焦点、事件；没有这些不建议做控件库）。

候选：Checkbox、Slider、Switch、ProgressBar、ScrollView、ListView（基础）。

**退出示例**：控件共享同一套 focus/hover/pressed/disabled 状态语义；状态变化只触发必要
Paint（测量/布局改变除外）；Scroll 的 clip 与 damage 语义明确；keyboard 可操作；有 headless
测试；文档列明未实现的属性和可裁剪 feature。

## W2 · 高级控件

**前置**：W1 + T1（多数高级控件依赖文本与滚动）。

候选：TextInput、Dropdown、ListView 的虚拟化、TabView、Dialog、Navigation、Table、Chart。

**退出示例**：先证明长列表/弹层的焦点与生命周期；虚拟化列表的 damage 只覆盖可见新窗口；
对话框的焦点陷阱/返回焦点；不把整套控件一次做完。

## H1 · 主题与动画

**前置**：0005（状态与交互）。

候选：主题 token/配色/尺寸/状态层；过渡/弹簧/动画；`prefers-reduced-motion` 类偏好（不要求
浏览器 API）；动画如何避免每帧触发布局。

**约束**：动画必须区分「只影响画面（transform/opacity）」与「影响布局（width/height）」；
后者必须有预算/失效边界。不能把 60 FPS 全量布局当默认。

## A1 · 无障碍

**前置**：0005（焦点/事件）。

候选：AccessKit/语义树、角色/标签/状态、焦点环可见性、live region。

借鉴 VUT 的 `vut-core` a11y 语义和 VUT 的 AccessKit 集成思路；不默认引入重量级依赖到
Core；可以先做纯语义数据层，再做后端投影。

## P1 · 更多后端与预览

**前置**：0006（Surface 语义/预算稳定）。

候选：Web Canvas 预览、wgpu/GPU 后端、Linux framebuffer、桌面窗口宿主、纹理上传预览。

共享约束：所有后端消费同一 `DrawCommand`/damage/Surface 语义；不得用另一套 UI 实现；
依赖必须保持可选，不能进入 Core 的默认依赖图。每个后端都要有自己的测试/证据矩阵。

## D1 · 诊断与性能工具

**前置**：0003 后可以逐步做；0006 后系统化。

- 计数器：damage 面积/额外 overdraw、区域合并、draw commands、flush 字节、layout 次数；
- 分配追踪、峰值堆、栈高水位、耗时/trace（host 优先；target 能测才写）；
- headless 预览工具、屏幕/帧模拟、记录回放；
- 不要为 debug 功能把 `std`/格式化/日志分配到默认设备路径。

## 明确不计划

- 动态模块/热更新 VM（mirui 的 mirvm/mircc 路线）；
- 自己的 ECS、自己的窗口系统、自己的完整渲染引擎；
- 为「完整游戏」补齐 Mesh/Material/Animation/Audio 等；
- 把 `bevy_ui` 作为嵌入式渲染路径，或在 Core 里引入 `std`/wgpu/线程。

这些不是永远禁止，而是当前定位之外的重大方向，需要新的产品决策与独立计划。
