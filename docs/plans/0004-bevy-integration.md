---
title: "0004 · Bevy 集成与声明式 API"
status: planned
depends_on: ["0003"]
unlocks: ["0005"]
updated: "2026-12-18"
---

# 0004 · Bevy 集成与声明式 API

## 目标

在 0003 的增量 Runtime 上增加 `bevy_embedded_ui`：

- 把 `Ui`、目标缓冲和 Surface 接进 Bevy `App` / `World`；
- 用命名 SystemSet 固定「用户状态更新 → 绑定 → 布局 → 绘制 → present」的顺序；
- 提供最小 `Changed<Resource/Component>` 绑定适配与 `UiHandle` 句柄；
- 提供一个普通 Rust 的声明式 builder（不先写宏 DSL），以及能驱动它的 headless Bevy 测试；
- 让同一份 view 代码在 host 预览与 mcu-sim 宿主上工作。

## 依赖与解锁

- **依赖**：0003。必须有可用的 binding/revision 基础、damage/重试语义、明确的 clip 规则。
- **解锁**：0005（输入/focus 需要 Bevy 的输入适配与事件路径）。
- 本计划不依赖 0006；0006 再对内存/硬件参数做加固。

## 工作包

### A. crate 与依赖边界

- [ ] 创建 `crates/bevy_embedded_ui`，Cargo.toml 固定 Bevy 0.20.1，只引入本阶段必需的
      `bevy_app` / `bevy_ecs` / `bevy_input` / `bevy_time`（按实际需要；不默认引入
      `bevy_ui` / `bevy_render` / `bevy_winit` / `wgpu`）。
- [ ] 依赖图中，`bevy_embedded_ui` 是唯一依赖 Bevy 的 crate；`embedded_ui_core` /
      `embedded_ui_render` / `embedded_ui_widgets` 不得新增 Bevy 依赖。
- [ ] 在 README/STATUS 记录 Bevy 版本、features 与升级策略；增加依赖边界检查（例如
      `cargo tree` 或 CI 断言）。

### B. Plugin / 调度 / 资源

- [ ] `EmbeddedUiPlugin`（最终名称可调整）：初始化/插入 `Ui`、`FrameBuffer`、Surface 资源；
      surface 可能在非 Send 平台句柄上，需要明确非 Send 路径。
- [ ] 用 `SystemSet` 表达并测试顺序：
      `输入采集 → 用户系统 → 绑定/失效 → ensure_layout → paint → present → 确认 damage`。
      用户 `Update` 应在绘制之前生效；精确 schedule 位置由实现决定并在 README 说明。
- [ ] 处理 `needs_redraw`、`Persistence`、失败保留与重试：不得绕过 0003 的 Presenter 语义；
      Surface 错误需要以 Bevy 可观察的方式报告。
- [ ] 无窗口的 Bevy `App::update()` 测试可以构建 UI、布局、软件渲染并断言 flush 结果。
- [ ] 不用 `bevy_ui`、不用 `bevy_render` 作为软件路径的依赖或实现。

### C. 绑定桥与句柄

- [ ] 最小绑定 API：从 Bevy `Changed<Resource>` / `Changed<Component>`（或显式变更集）到
      0003 的 revision 表；值没变不产生失效，布局/绘制失效按属性分类。
- [ ] 不把 ECS 的 change detection 直接当作布局依赖；不要求每帧遍历所有绑定。
- [ ] `UiHandle` / `UiNodeRef(NodeId)` 句柄组件：将 Entity 与 UI 节点关联；节点/实体生命
      周期（despawn、显式 remove）必须定义并测试，不能靠 stale NodeId 偶然失败。
- [ ] 处理非 Send Surface 的存放路径，不污染 Core 的 `Surface` trait。
- [ ] 错误路径：绑定源移除、节点已删除、容量满 → 类型化错误/记录，不 panic。

### D. 声明式 builder 与 action 路径

- [ ] builder（普通 Rust 函数/closures）：`column`、`row`、`container`、`panel`、`text`、
      `button` 等，返回/保存 `NodeId` 或句柄；不引入 proc-macro DSL。
- [ ] `app.ui(|| ...)` 或等价入口：能在启动时构建一棵树并返回句柄；写入失败可报告。
- [ ] Core 的语义 action 队列（`Click(node)` 等）通过 Bevy 适配层转成事件 / Observer /
      Trigger；widget 核心仍不存闭包。
- [ ] 至少一个 headless Bevy 示例/测试展示「用户改 Resource → 绑定 → 局部重绘」；
      事件路径的完整交互在 0005 继续。

### E. 共享 view 与两个宿主

- [ ] 提炼共享 view 函数到普通库（不依赖宿主）；`desktop` 与 `mcu-sim` 只选择 Surface/
      目标/显示方式，不复制 view。
- [ ] 一个 host 预览：软件渲染到 headless 快照（或上传为 Bevy 纹理，二者按实际实现）；
      第一版不要求打开窗口。
- [ ] 一个最小的 mcu-sim 宿主：使用 RGB565 目标和 240×240 等小屏参数；可先用整屏
      flush，budget/valid partial 留到 0006 强化。
- [ ] 相同 viewport/scale 下，同一 view 在两种宿主上逻辑 bounds、像素和 damage 计划一致
      （或解释不同 Surface 的合法差异）；写自动比对测试。

### F. 文档与验证

- [ ] crate README（crate 根 `#![doc = include_str!("../README.md")]`）、示例与 Bevy 版本说明。
- [ ] `just check` 加入 0004 的新测试；STATUS/计划状态更新。
- [ ] 在 `docs/architecture/02-bevy-integration.md` 的「未决问题」中得到实现答案并回写。

## 退出条件

- [ ] `bevy_embedded_ui` 能以最小 Bevy features 构建；依赖检查证明共享 crate 无 Bevy。
- [ ] `App::update()` 驱动的 headless 测试能完成 UI 构建 → 布局 → 绘制 → Surface flush → ack。
- [ ] 用户修改一个 Bevy Resource 后：绑定只处理变化源；颜色/fill 类变化不重新布局；
      同值写入不产生 damage；damage 仅覆盖变化区域。
- [ ] `UiHandle`/Entity 生命周期规则有测试：despawn/removal 后不 access stale 节点，不留下
      未定义行为或隐蔽全屏副作用。
- [ ] 同一 view 在 desktop host 与 mcu-sim 宿主使用同一套 builder；相同 viewport/scale 下
      布局与像素一致（差异来自 Surface 时须有理由与测试）。
- [ ] 没有 `bevy_ui`/`bevy_render`/wgpu 进入嵌入式路径；Core 依旧可脱离 Bevy 编译/测试。
- [ ] `just check` 通过，STATUS 更新并把 0004 标为 complete；未满足项明确写出，不提前宣称。

## 验证命令（目标）

```bash
cargo test --workspace
cargo tree -p bevy_embedded_ui --depth 2   # 检查依赖边界（具体路径以实现为准）
just check
# 新增的 headless Bevy / 共享 view 示例命令在实现时写进 README
```

## 明确的非目标

- 不在 0004 做输入/focus/点击交互（0005）；
- 不默认打开窗口、不引入 `bevy_winit`；桌面预览先 headless/纹理路径；
- 不做完整主题、动画、滑块、文本输入、中文/IME；
- 不做内存预算测量、ESP32-S3 实板、DMA；
- 不为了 Bevy 方便把 UI 树改成 ECS Component，也不 fork mirui。

## 待定设计点（实现中给出答案并记录）

- `SystemSet` 的具体名称、schedule 位置与冲突处理；
- builder 入口的签名/生命周期：`app.ui(...)` 如何拿到 `Ui` 资源，句柄如何保存；
- 非 Send Surface 的存放方式；
- Entity ↔ Node 的删除与回收策略（`UiHandle` 是否 RAII）;
- `Changed<T>` 适配器的泛型/存储形态（避免到 0005 时重写）。
