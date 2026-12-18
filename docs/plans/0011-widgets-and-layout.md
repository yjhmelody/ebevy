---
title: "0011 · 控件库 I：基础控件与滚动"
status: planned
depends_on: ["0005", "0008", "0009"]
unlocks: ["0012", "0013", "0014", "0015"]
updated: "2026-12-18"
---

# 0011 · 控件库 I：基础控件与滚动

## 目标

在 v0 的 Container/Text/Button 与最小布局上建设可复用的控件基础层：补全常用布局、基础输入
控件、滚动/列表基础、统一状态样式钩子。对标 mirui 的常用控件与 Flexbox/absolute 能力，
但不是逐控件复制；每个控件要有状态、失效、无障碍/键盘操作的可扩展点。

## 依赖与解锁

- 依赖：0005（focus/hit-test/事件）、0008（文本）、0009（图片/矢量/渲染）。
- 解锁：0012（输入服务）、0013（高级控件/导航）、0014（动画/数据）、0015（无障碍）。

## 工作包

### A. 布局补全

- [ ] 增加 absolute 定位/inset、Stack/overlay 语义、wrap、min/max、aspect ratio、align-self/
      justify 变体、百分比语义的完整定义。
- [ ] 设计并测试 layout query/响应式约束接口（例如按容器宽高调整尺寸）；不直接照搬 mirui
      的 `@` 宏语法，先做显式 API。
- [ ] 布局失败/约束不能满足（负尺寸、不可解）时的错误或降级规则；树深/节点数继续受限。
- [ ] 保持「颜色/状态变化不重新布局」；新增约束失效必须有 damage 测试。
- [ ] 滚动区域的视口/clip/内容尺寸、局部伤害与 0009 的 clip 契约一致。
- [ ] `LayoutStyle` 扩展需有兼容性/文档/old tests 更新；不泄露 Taffy 类型。

### B. 基础控件

- [ ] 常见控件第一组：Checkbox、Switch、Slider、RadioGroup、ProgressBar、Divider、Spacer、
      Image/Icon（依赖 0009）、Tabs?（Tabs 可放 0013）。
- [ ] 统一状态模型（normal/hover/pressed/disabled/focus）、交互语义与 0010 的 token/状态层
      对接；先做最少状态，不复制所有皮肤。
- [ ] 键盘/焦点操作（Space/Enter、方向步进）按 0005/0012 的契约接入；pointer 拖动在 0012
      完善。
- [ ] 控件可扩展 API：自定义 widget 的 paint/measure/event hooks；避免把行为写死在 Ui 中。
- [ ] 每个控件有 measure、invalidations、paint，且不依赖 Bevy；可独立 headless 测试。

### C. 滚动与列表基础

- [ ] `ScrollView`：内容测量、滚动 offset、剪裁、滚动条（简化）、惯性在 0012；支持局部
      damage：滚动不能每次都全屏重绘（先明确语义与测量基线）。
- [ ] 列表基础：静态列表、item 状态与选择；虚拟化/回收可在 0013 做。
- [ ] 滚动区域的输入（wheel/drag/keyboard）由 0012 提供，本 plan 只定义几何/失效。
- [ ] 滚动/裁剪与图片/文本/阴影大小变化的 damage 测试。

### D. 验证与文档

- [ ] 每个控件的状态/尺寸/禁用/hover/pressed 测试；状态变化只发 Paint 失效的断言。
- [ ] 滚动/长内容/裁剪/golden 测试；列表的局部重绘与容量。
- [ ] 控件 API/用法示例与 README；不支持的属性/密度/主题列出。
- [ ] `no_std + alloc` 目标编译；新增控件在 core/renderer 中不引入 Bevy/std。
- [ ] 记录 widget 代码体积/内存/每帧成本（host/target 分开），没有测量不写数字。

## 退出条件

- [ ] 上述布局能力与基础控件有实现、可运行示例、测试和 public API 文档。
- [ ] 状态变化、尺寸变化分别产生正确的最小失效；滚动/裁剪/长列表输出与 0003 的 damage
      语义一致并有自动化断言。
- [ ] 至少有一个用基础控件组合成的 headless 面板示例（非仅静态 Text）。
- [ ] 控件可扩展性有验证（至少一个自定义 widget 不修改内核代码）。
- [ ] 目标 target 编译通过；`just check` 通过；STATUS/plan/README 更新。
- [ ] 未实现的高级控件/虚拟化/主题细节明确列为 0013/0010/0014 的范围。

## 验证命令（目标）

```bash
just check
cargo test --workspace
# 新 widget 示例/截图命令在实现时补充
```

## 不在本计划

- 高级控件（TextInput、Dropdown、ListView 虚拟化、Dialog、Navigation、Table、Chart）→ 0013；
- 文本整形/CJK/IME → 0008/0012；
- 主题 token/i18n 完整系统 → 0010（本 plan 用其接口，若无则先最小 token）；
- 动态模块、音频、2.5D → 0018/0019；多平台窗口/后端 → 0016。

## 待定/风险

- 布局能力扩展会让 Taffy 适配和 damage 变复杂，先以真实控件用例驱动，不为假想需求增加 API；
- 滚动/裁剪的 damage 与 clip 语义未定（0003），需在开始 ScrollView 前锁定；
- 每个控件的默认尺寸/密度/触控目标需要与平台/无障碍最小尺寸协调（0015/0016）。
