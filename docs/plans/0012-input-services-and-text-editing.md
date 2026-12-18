---
title: "0012 · 输入服务与文本编辑"
status: planned
depends_on: ["0008", "0011"]
unlocks: ["0013", "0015", "0016"]
updated: "2026-12-18"
---

# 0012 · 输入服务与文本编辑

## 目标

在 0005 的最小 pointer/key/focus 上，补齐常规 GUI 和受限设备常见的输入语义：设备类型、
手势/拖动、键盘导航细节、文本编辑系统（光标、选区、IME、剪贴板）以及虚拟键盘接口。对标
mirui 的触摸/手势/焦点/文本编辑/剪贴板能力；输入归一化仍在 UI Runtime，平台适配器只提供
原始事件。

## 依赖与解锁

- 依赖：0008（文本/排版）与 0011（基础控件/滚动），确保完整性；0005 已经提供最小事件。
- 解锁：0013（TextInput/高级控件需要编辑服务）、0015（无障碍动作/文本）、0016（系统输入/虚拟键盘）。

## 工作包

### A. 输入设备与手势

- [ ] 事件标准化覆盖 pointer、touch、wheel、key、encoder、gamepad（可分批）；设备 id、
      pointer capture、取消、离开窗口/断连的语义明确。
- [ ] 手势识别（基础）：tap、long press、drag、swipe、pinch/rotate（后两者可独立里程碑）；
      识别器在 core 中可测试，不依赖 OS。
- [ ] `HitSlop` / 最小触控目标、滚动冲突/手势竞技场（gesture arena）、锁轴等基本规则。
- [ ] 键盘 repeat、修饰键、快捷键/命令路由；焦点导航（方向/空间/roving）与 tab index 细化。
- [ ] 有界事件队列/识别器容量；事件丢弃/排队/合并可观测，不静默丢按下/抬起。
- [ ] 无头事件脚本回放：输入 → action → 状态 → damage 的确定性测试。

### B. 文本编辑服务

- [ ] 编辑器模型：光标/锚点/选区、UTF-8 字节与字符/字形索引的边界、方向键/Home/End/
      PageUp/Down、删除/替换/undo 的可选分层。
- [ ] IME 契约：组合开始/更新/提交/取消、候选位置、编辑区；平台适配器负责系统 IME 接口。
- [ ] 剪贴板：copy/cut/paste 的异步请求/结果/失败；不要求所有 Surface 支持。
- [ ] 虚拟键盘显示/隐藏/类型/inset 请求（与 0016 一起接系统）；键盘弹出后的安全区/尺寸变化。
- [ ] 文本内容有界容量；超限保留旧内容并返回错误（0008 契约）；选区/光标不越界。
- [ ] 鼠标/触摸选择、拖拽选择、双击词选择（基础）；不做富文本编辑器、拼写检查。

### C. 与控件的接口

- [ ] 0011 基础控件接入 hover/pressed/disabled/focus 的真实输入；Slider/Checkbox 拖动/切换；
      ScrollView 的 wheel/drag 滚动与边界/惯性在 0012 或 0014 明确归属（必须写清）。
- [ ] 0013 的 TextInput 只负责呈现/布局，编辑语义复用此 plan；避免两套光标/选区实现。
- [ ] Bevy 输入适配器（0004）只转换事件，不实现 hit-test/IME 逻辑。
- [ ] 无障碍动作（increment、set value、activate 等）可在后续接到同一 action 路径。

### D. 验证与文档

- [ ] 手势/焦点/IME/剪贴板的单元与集成测试；平台模拟平台事件可回放。
- [ ] 失败路径：IME 取消、剪贴板不可用、指针 capture 丢失、键盘隐藏失败。
- [ ] 事件队列/识别器上限与溢出行为测试。
- [ ] 敏感数据：剪贴板/IME 内容的生命周期与不必要拷贝；不在日志里泄漏文本。
- [ ] 平台接口文档与支持矩阵（host sim 先；实板后）。


### E. 0.62 对照补遗（2026-12-18）

- [ ] `input::feedback`：光标/旋钮/手势等可视化反馈 overlay 的契约；只能作为可选/可关闭
      的 Paint 层，不改变输入语义、命中优先级或焦点；无反馈时零工作；与 0005 的 hover/
      capture、0011 的 effects 统一。参考 0.62 `input::feedback`（光标 + rotary 反馈）。
- [ ] `ui::clipboard` 与 `ui::selection` 边界：组件选择快照（selection）、选择命令、自定义可
      选中组件；剪贴板请求/结果/确认/失败/重试的异步状态机与容量；复制内容只由宿主确认
      后生效；敏感数据不落日志。
- [ ] `ui::text_input` session：应用提供输入方法/IME 会话的边界；`TextDocument`（有界 UTF-8
      文档）、`TextEditing`/`TextSelection`、Placeholder 与 0013 的 TextInput/TextArea 共用；
      不允许 0012/0013 各写一套光标/选区/文档模型。
- [ ] `TextDocument` 编辑操作（插入/删除/替换/撤销分层可选）与 0008 的 UTF-8/字形索引边界、
      `TextLayout`/`TextGeometry` 的映射；失败/超限保留旧文档并返回类型化错误。
- [ ] 焦点/状态细节：`InteractionState`/`UserState` 的读/写语义、roving tabindex、键盘命令
      路由；手势 arena 与滚动/拖拽冲突。未实现的 0.62 输入能力（encoder/gamepad/多指等）
      在对照表明确标注。

## 退出条件

- [ ] 0005 的最小输入扩展为完整的设备/手势/焦点/键盘事件体系，并有回放测试。
- [ ] TextInput 的基础编辑（输入/删除/选区/光标/IME/剪贴板）服务就绪且与 0013 接口一致。
- [ ] 事件/手势队列有上限、失败路径可观察；不会因队列溢出丢掉配对的 down/up。
- [ ] 平台适配器与 core 边界明确；core 不依赖 Bevy/OS/窗口库。
- [ ] 在目标 target 可编译；`just check` 通过；STATUS/plan 更新。
- [ ] `input::feedback`、`ui::selection`/`ui::clipboard`、text-input session 有独立契约与
      测试，或明确不实现并记入能力缺口；
- [ ] `TextDocument`/`TextEditing` 与 0013 的 TextInput 共用同一套数据/选区/光标模型。

## 验证命令（目标）

```bash
just check
cargo test --workspace
# 事件脚本/IME 模拟演示在实现时补充
```

## 不在本计划

- 完整的 TextInput/TextArea 控件外观/表单集成（0013）；
- 平台系统 IME/虚拟键盘/剪贴板实现（0016 的适配器；本 plan 定义契约）；
- 语音、手写识别、输入法引擎；完整富文本/代码编辑器；
- 无障碍完整语义树（0015）。

## 待定/风险

- IME 的跨平台差异大，需先做 host 可回放模型并明确「仅契约、未实机验证」项；
- 触摸手势与滚动/拖拽的冲突规则（gesture arena）需要真机样本；
- UTF-8/字形索引映射与 0008 的 shaping 结果要共用数据模型，避免两套边界。
