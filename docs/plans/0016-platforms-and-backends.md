---
title: "0016 · 平台服务与后端"
status: planned
depends_on: ["0006", "0009", "0012"]
unlocks: ["0017"]
updated: "2026-12-18"
---

# 0016 · 平台服务与后端

## 目标

在 0006 的 host 模拟、Surface 与预算之上，建立可替换的多平台后端：桌面窗口、Web Canvas、
Linux framebuffer/DRM、NuttX、Android/iOS（按优先级）、GPU 后端，以及平台服务
（输入、DPI、safe area、生命周期、剪贴板、虚拟键盘、系统字体等）。对标 mirui 的多后端
覆盖与移植能力；Core 始终不依赖这些后端。

## 依赖与解锁

- 依赖：0006（Surface/预算/首板框架）、0009（渲染/媒体命令）、0012（输入/编辑契约）。
- 解锁：0017（预览/工具可在更多后端上运行）；后续 post-v0 工作都可在更多目标上验证。

## 工作包

### A0. App / Host / Config / Lifecycle（见 [architecture 04](../architecture/04-mirui-062-alignment.md) §4）

- [ ] 明确 **Bevy `App`/Plugin/Schedule 是规范 host 应用层**；`EmbeddedUiPlugin` + `UiSet` +
      `UiLimits`/配置入口是 Bevy 侧配置，不另造平行 App/ECS。
- [ ] 非 Bevy/裸机宿主的 `UiHost`/`UiRunner` 最小契约（语义即可）：宿主提供时间 `dt`、原始
      输入、Surface；按顺序驱动 sync/input/layout/paint/present；Runtime 不读墙钟、不阻塞、
      不拥有线程。提供 `ManualRunner`/示例或明确未验证。
- [ ] 统一配置入口：`UiConfig`/`EmbeddedUiConfig`（或扩展 `UiLimits`）覆盖容量、feature、
      surface info、perf/log 选项；0006 的 `UiLimits` 与后续 View、响应式、offscreen、glyph
      cache 预算都在这里登记，避免 0006 和 0016 两套配置。
- [ ] Plugin/feature 归属清单：time、perf、input feedback、audio、preview 哪些是 Bevy plugin、
      哪些是共享 feature；Bevy 类型不进 core，关闭 feature 不增加依赖。
- [ ] 生命周期：Suspended/Resumed、失焦、content loss、resize/rotation/safe area；定义
      timer/动画/输入队列/capture/hover/pressed/focus 的暂停/清理/重建规则与 `needs_redraw`；
      每项有测试或明确未验证。

### A. 后端契约与 GPU 路径

- [ ] 明确 `Renderer`/`Surface`/`Presenter` 在后端之间的边界：Core 只发 DrawCommand/damage/
      PixelWindow；后端不得反向泄漏 UI 状态。
- [ ] 桌面窗口后端：选择 SDL/winit/其他方案；输入事件→`UiEvent`、DPI、窗口大小变化；
      评估是否可用 `bevy_window`/`bevy_winit` 作为宿主。
- [ ] GPU 后端：基于我们的 DrawCommand/damage，而不是 `bevy_ui_render`；确定 wgpu 的
      surface/纹理上传/内存策略；与软件后端语义一致。
- [ ] Web Canvas：WASM 宿主、Canvas2D/像素呈现、事件与 DPR；packaging 体积。
- [ ] Linux framebuffer / KMS-DRM + evdev；NuttX；移动端（Android/iOS）按目标排期；
      每种都要真实平台测试或明确未验证。
- [ ] 后端能力查询/降级：不支持的能力（例如透明层/圆角）回退策略；不支持时返回错误而非错误像素。
- [ ] 可选混合后端路由（例如 DMA2D/GPU blit）只有在不破坏局部刷新/像素所有权前提下才做。
- [ ] `Surface` 平台能力契约（0.62 对照）：`DisplayInfo`、`SafeAreaInsets`、`SurfaceSizeControl`/
      `SurfaceSizeHost`/`SurfaceSizeState`、`FramebufferAccess`、`BackbufferPersistence`、`RedrawStrategy`；
      决定保持 display-only Surface + host adapter（推荐）还是统一平台 trait。
- [ ] 若保持 display-only：用一个显式的 `PlatformBackend`/host 契约覆盖 display + input +
      size/safe-area 的等价能力，避免 0.62 能力在名字上对齐、语义上缺失。

### B. 平台服务

- [ ] 生命周期：suspend/resume、失焦/重建、content loss 后全屏或恢复策略；Surface 需要
      `needs_redraw`/重建路径。
- [ ] DPI/scale、逻辑/物理转换、安全区 insets、旋转、窗口 resize；与 0003 的 damage clip 一致。
- [ ] 输入设备接入：touch/keyboard/mouse/encoder/gamepad 的 OS 适配；IME 虚拟键盘接口（0012）；
      剪贴板；系统字体发现（可选）；窗口/屏幕尺寸控制。
- [ ] 系统服务和 UI Runtime 的错误/资源所有权：fail closed 或回退，不崩溃。
- [ ] PLATFORM 特定 feature 必须默认关闭，Core 的依赖图保持干净。

### C. 构建、验证与文档

- [ ] 每个后端的 host/target 构建矩阵与 CI/人工 gate；真实设备要单独记录。
- [ ] 多端的语义一致性测试：相同 viewport/格式/字体/主题下，布局/damage/关键像素一致（后端
      合法差异有文档/容差）。
- [ ] 输入/DPI/safe-area/lifecycle 的回归测试；硬件/模拟器证据。
- [ ] 移植指南（backend 实现者需要实现什么）、feature/依赖/二进制大小/内存表。
- [ ] 对未验证的平台明确标注，不用 host 编译代替实机。

## 退出条件

- [ ] 至少一个桌面窗口后端 + Web Canvas 或 Linux/嵌入式一个目标后端在 host/target 运行；
      评测结果与未验证项写入 STATUS。
- [ ] GPU（若实现）与软件后端在相同 view 上的布局/damage/关键像素一致；不依赖 `bevy_ui_render`。
- [ ] 平台服务（DPI/safe area/lifecycle/输入/IME/剪贴板）覆盖目标并有错误/重建测试。
- [ ] 每个新后端是可选 feature，Core 无新增默认 std/GPU 依赖；`just check` 多目标通过。
- [ ] 迁移文档/feature 和二进制大小等证据；没有把单板结果外推到所有设备。
- [ ] App/host/config/lifecycle 的最小契约有实现或明确未验证；`UiLimits`/配置入口与 0006 统一；
- [ ] Surface 平台能力与 0.62 对照逐项列出；display-only 的拆分由 host/平台契约补齐输入与尺寸能力。

## 验证命令（目标）

```bash
just check
# 后端构建/浏览器或实机命令在实现时写进 README
```

## 不在本计划

- 新控件/文本/主题/动画/无障碍（各自 plan）；
- 动态模块/音频/2.5D（0018/0019）；
- 为每个 Android/iOS 型号做设备矩阵；具体商业硬件认证；
- 把 `bevy_ui` 作为桌面 UI 语义的默认实现（决策 0002）。

## 待定/风险

- 后端数量很大，每个都是长期维护成本；需按真实用户/目标排序并保留 feature 开关；
- Web/GPU 平台的最小支持版本、驱动差异与测试资源是风险；
- 无 FPU/低资源目标的 Taffy 浮点成本仍需实测，必要时考虑定点/另一布局后端（单独决策）。
- 平台相关 API（IME/字体/无障碍）可能比 UI 核心更重，需保持依赖边界。
