---
title: "0017 · 工具链、预览与性能"
status: planned
depends_on: ["0006", "0009"]
unlocks: ["0018", "0019"]
updated: "2026-12-18"
---

# 0017 · 工具链、预览与性能

## 目标

补齐让框架可被使用、验证和持续演进的工作：预览/模拟器、截图与回放、测试 harness、性能
计数/剖析、文档/模板、作者 API（含宏 DSL 评估）。对标 mirui 的 `#[preview]`/Playground/
无头测试/性能报告/Perfetto 经验，不照搬其 Studio/VM。

## 依赖与解锁

- 依赖：0006（预算/首板）与 0009（渲染/媒体）——预览和性能需要对真实内容/目标有代表性。
- 解锁：0018（动态模块需要 preview/测试/预算）、0019（媒体扩展需要测试工具）。

## 工作包

### A. 预览与模拟

- [ ] desktop preview host：软件渲染快照或纹理；可列出 view/状态/主题，不默认打开窗口。
- [ ] 预览时间/状态驱动：模拟时间步进、输入脚本/自动化回放；截图/PPM/PNG 导出。
- [ ] 目标参数模拟（屏幕尺寸/像素格式/DPI/safe area/传输缓冲）可配置；与 0006 的 ESP32-S3
      模拟共享入口。
- [ ] 多分辨率/多主题/多 locale 的展示与批量截图；期望输出可比较。
- [ ] 非交互式 CI 模式与人类可读的本地模式；无 Windows-only 依赖。
- [ ] 需要时提供 Web/WASM 预览（0016 提供后端）；不把浏览器 API 放进 Core。

### B. 测试与回归

- [ ] headless Bevy test harness（0004）与 no-BeVy core harness 的统一入口；
      事件脚本→action→状态→damage/flush 的断言。
- [ ] golden 图片/哈希管理：基线位置、更新工具必须说明原因；多后端容差规则。
- [ ] 失败路径测试（Surface、布局、解码、字体、事件溢出）、模糊/随机输入测试（可行的部分）。
- [ ] CI 矩阵：host tests、target `cargo check`、clippy/fmt、WASM/backend（如果有）；可重复。
- [ ] 测试/示例的容量/内存证据；无基准不写性能数字。

### C. 性能与诊断

- [ ] 计数器与可观察性：layout runs、damage 面积/额外 overdraw、draw command 数、flush 字节、
      分配次数、缓存命中/淘汰、图片/字形数量。
- [ ] 按需耗时采集/报告（默认关闭），可选 trace 导出（例如 Perfetto 兼容）；不把时间采集
      默认带进 MCU。
- [ ] budget report：UI 树的节点/内存/缓存/传输预算，超限在哪；和 0006 的 `UiLimits` 一致。
- [ ] host 与 target 的基准/测量说明：环境、profile、样本、负载；未测项列出。
- [ ] 优化必须以前后证据为门槛（不提前做无数据支持的复杂优化）。

### D. 作者体验与文档

- [ ] 从 0 到运行的最小教程（desktop + 目标）、后端移植指南、控件/主题/文本指南；
      示例可编译、可被 CI 检查。
- [ ] 模板/脚手架（可选）与 feature/依赖选择说明；不用 runtime 网络下载。
- [ ] 评估声明式宏 DSL：在 builder/API 稳定后，是否真的能显著改善用户代码？
      若引入，必须可读、可编译错误友好、生成/调用同一 UiTree API；不复制 mirui 的宏语法。
- [ ] API 文档生成/链接检查/文档测试；release 说明与兼容性策略。
- [ ] 测试/预览/性能工具的 README 与示例。


### E. 0.62 对照补遗（2026-12-18）

- [ ] `preview` metadata + optional static registry（对应 `#[preview]`/`preview-registry`）：
      预览 entry 名、输入脚本、截图/断言、主题/locale/尺寸；feature 关闭时零依赖、零注册。
- [ ] 预览 harness 支持多 view/多状态/多主题/多 locale、240×240/320×240、RGB888/RGB565；
      事件脚本回放（复用 0012）、golden 输出与差异报告；与 0006 的 ESP32-S3 模拟、0017
      CI 共享入口。
- [ ] `core::perf` 等价能力：bounded span recording、perf report、可选 trace 导出；未启用时
      零成本/无 std 依赖；与 0006/0017 的预算表一致。
- [ ] 与 0018 共享 schema：preview metadata 引用 schema descriptor，但 core 不依赖
      preview/schema；预览 registry 不进入默认 feature。
- [ ] 文档/示例：preview 如何写、如何跑、如何更新 golden；未实现的 metadata/registry 标
      未验证（不能只在 plan 里写“preview”）。

## 退出条件

- [ ] 一条可重复命令可以在 host 上构建 view、跑输入脚本、比对 golden、输出布局/damage/flush
      统计；CI 使用它。
- [ ] 至少一个目标 simulate 参数配置与 0006 的 ESP32-S3 模拟联动；截图/重置/重放可复现。
- [ ] 性能/内存计数与预算报告可用；有至少一组 host/target 证据（或明确未测量）。
- [ ] 一个从零到运行、到目标编译的完整教程与模板经过检查。
- [ ] 是否引入宏 DSL 有明确的评估结论（可以是「不做，builder 足够」），并记录理由。
- [ ] preview metadata/optional registry 有最小实现与示例，feature 关闭时默认构建不含它；
- [ ] 0.62 的 preview/perf/schema 关联能力有清单，未做的明确未验证。
- [ ] `just check` 通过；STATUS/plan 更新。

## 验证命令（目标）

```bash
just check
cargo test --workspace
# 预览/截图/回放/基准命令在实现时补充并加入 justfile
```

## 不在本计划

- 动态模块/Studio/热重载运行时（0018）；
- 完整 IDE/可视化设计器/云服务；在线市场；
- 音频/2.5D（0019）；新控件/主题/文本（各自 plan）；
- 为预览提供另一套 UI 语义或依赖 `bevy_ui` 作为实现。

## 待定/风险

- 预览/截图测试容易产生平台差异（字体/浮点/AA）；需要明确 golden 与容差。
- 性能测量在 macOS host 与 RISC-V MCU 上不可直接比较，必须分开写。
- 宏 DSL 的复杂度/编译时间/调试体验风险大，先评估后决定；builder API 必须一直可用。
