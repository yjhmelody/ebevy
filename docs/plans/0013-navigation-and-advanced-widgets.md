---
title: "0013 · 导航、浮层与高级控件"
status: planned
depends_on: ["0011", "0012"]
unlocks: ["0015", "0018"]
updated: "2026-12-18"
---

# 0013 · 导航、浮层与高级控件

## 目标

在基础控件/滚动/输入服务之上，对标 mirui 的常用应用级能力：TextInput/TextArea、Dropdown、
虚拟列表、TabView、Dialog/Modal、Toast/Tooltip、导航栈/路由、表格与图表基础。核心是控件
组合关系、焦点与生命周期，而不是堆外观。

## 依赖与解锁

- 依赖：0011（基础控件、布局、滚动）与 0012（输入/编辑/手势）。
- 解锁：0015（无障碍需要高级控件语义）、0018（动态模块通常挂接在导航/浮层树上）。

## 工作包

### A. 导航与浮层

- [ ] 导航栈/路由模型：push/pop/replace、路由参数、返回栈、深链接/状态序列化接口（存储可后续）。
- [ ] 页面/屏幕容器与转场 hook（动画在 0014；本 plan 只提供生命周期/布局边界）。
- [ ] 导航栏/侧栏/标签页/TabView 的语义、焦点/选中、lazy 页面。
- [ ] Overlay 层：Modal/Dialog/Toast/Tooltip/ContextMenu/Popup 的 z 顺序、定位、clip、焦点陷阱、
      点击外关闭、退出焦点恢复。
- [ ] Portal/Overlay 的根尺寸/安全区/坐标转换；多次打开/关闭的稳定 ID 与生命周期。
- [ ] 导航/浮层与 0003 damage、0005 焦点、0012 IME 的交互测试。

### B. 高级控件

- [ ] `TextInput` / `TextArea`：占位符、密码/只读/禁用、单行/多行、错误状态、清空；编辑语义
      复用 0012，输入法/选择/剪贴板不得重写。
- [ ] `Dropdown` / Select / ContextMenu：弹层定位、键盘导航、Option 状态。
- [ ] `ListView`（虚拟化/回收）与 `ScrollView` 的窗口化；只绘制可见项，damage 局部化。
- [ ] `Table` / `TreeView` / `DataTable`：排序/选择/虚拟化基础；不一次做完整数据网格。
- [ ] `Tabs`、`Drawer`、`Dialog`、`Toast`、`Tooltip`、`Stepper`、`RadioGroup` 按需要；
      widget catalog 与 mirui 对照表记录已做/未做。
- [ ] `Chart`/`Sparkline` 基础：用 0009 的矢量/图片渲染；数据与尺度 API 最小实现；不承诺
      完整图表库。

### C. 应用组合与生命周期

- [ ] 有条件子节点/列表/For/keyed children 的 API 方向（先普通 Rust，不强制宏）。
- [ ] 子控件/页面卸载/替换时的焦点恢复、IME 结束、定时器取消、资源释放。
- [ ] 页面/弹层/列表的嵌套和相互影响（例如列表中的弹层、TextInput 在 Modal 内）。
- [ ] 一个真实的 headless 应用示例：设置页/列表/对话框/文本输入/导航，全部由 0001–0013 能力组合。

### D. 测试与文档

- [ ] 每个高级控件的状态/焦点/错误/卸载测试；DOM-less 交互脚本。
- [ ] 虚拟列表的只绘制可见项/滚动 damage 测试；内存/命令数计数。
- [ ] 截图 golden（主题可用最小占位）；公共 API README/示例。
- [ ] 明确控件与 mirui 的差异、未覆盖的控件与理由。


### E. 0.62 对照补遗（2026-12-18）

- [ ] `PageView`、`NavigationStack`/`NavigationPath`、`TabBar`/`TabContent`、`PageDirection`/
      `PageTransition` 的页面模型与转场 hooks 与 0.62 对齐（转场动画本体在 0014）。
- [ ] `TextDocument`/`TextEditing`/`TextSelection`/`TextInput`/`Placeholder` 的组合：文档与
      编辑语义来自 0012，本 plan 负责控件呈现/布局/主题/焦点；与 `ui::selection`/
      `ui::clipboard` 共用，不重复实现。
- [ ] 0.62 的 `Text`/`ParagraphStyle`/`TextWrap`/`TextOverflow`/`TextAlign` 由 0008 提供；
      本 plan 的高级控件不绕开 0008 自行排版。
- [ ] **基线校正**：0.62 docs.rs `ui::widgets` re-export 没有独立的 Dropdown/ContextMenu/
      Dialog/Toast/Tooltip/Table/TreeView/Chart 类型（详见 [0.62 架构评估](../research/mirui-0.62-architecture-gap-analysis.md)）。
      这些仍可做，但必须标为「本项目额外扩展」并单独定义退出条件；不要把扩展控件写成
      mirui 0.62 parity 的必需项。
- [ ] 若 0013 开始时 0011 的 `View`/`Style`/`Dirty` 契约尚未完成，先只做能复用该契约的
      最小导航/高级控件；不先冻结一套和 View 模型冲突的 API。

## 退出条件

- [ ] 导航栈/页面和浮层（含焦点陷阱/退出恢复）有稳定实现与测试。
- [ ] TextInput、PageView/NavigationStack、TabBar/TabContent、虚拟 ListView 至少完成基础版；
      Dropdown/Dialog/Table/Chart 属本项目额外扩展，范围由本 plan 决定、不冒充 0.62 基线。
- [ ] 虚拟化/浮层变化不导致整屏重绘（有 damage 断言）；卸载时无残留焦点/定时器/IME/资源。
- [ ] 真实组合示例可在 host 运行并用同一 API 在目标 target 编译；`just check` 通过。
- [ ] 未实现控件/属性在文档中列出；本计划不宣称「完整 mirui 控件库」。
- [ ] 页面/导航/文本编辑控件的接口与 0011 的 View/Style、0012 的 TextDocument/Selection 一致；
      0.62 控件对照表已更新。

## 验证命令（目标）

```bash
just check
cargo test --workspace
# 组合示例/截图与事件回放命令在实现时补进 README
```

## 不在本计划

- 文本系统（0008）/输入编辑底层（0012）/渲染媒体（0009）/主题 i18n（0010）；
- 无障碍语义树（0015）、动态模块（0018）、音频/2.5D（0019）；
- 完整图表库、富文本编辑器、代码编辑器、可视化设计器；
- 与 `bevy_ui` 的组件/主题兼容层。

## 待定/风险

- 浮层/Portal 与现有单根树、Surface 的裁剪/damage 需在 0003/0011 后设计，不能草率加 z；
- 虚拟化列表的回收/键盘焦点/选中状态生命周期复杂；
- Chart/Table 的 API 范围容易膨胀，按「数据小、图形简单」的明确范围先做。
