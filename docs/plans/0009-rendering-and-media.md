---
title: "0009 · 渲染与媒体"
status: planned
depends_on: ["0003", "0006"]
unlocks: ["0010", "0011", "0016", "0017", "0019"]
updated: "2026-12-18"
---

# 0009 · 渲染与媒体

## 目标

把 v0 的矩形/描边/bitmap 渲染扩展为常规 GUI 所需的软件渲染与媒体能力：抗锯齿形状、矢量、
图片/纹理、裁剪/变换、效果，以及解码、缓存、预算和资源生命周期。对标 mirui 的软件
光栅器/SVG/矢量/纹理/MIRX 容器能力；不把 `bevy_ui_render`/`wgpu` 作为 Core 依赖。

## 依赖与解锁

- 依赖：0003（damage 语义，保证效果只重绘相关区域）与 0006（容量/资源预算框架）。
- 解锁：0010（主题视觉）、0011（Image 控件）、0016（后端/设备）、0017（预览/测试）、
  0019（2.5D/媒体扩展的前置）。

## 工作包

### A. 软件渲染能力

- [ ] `DrawCommand` 扩展：圆角矩形、抗锯齿边、路径填充/描边、渐变、图片/纹理、圆角 clip。
- [ ] 裁剪模型：祖先 clip、矩形/圆角 clip、滚动区域；与 damage 的计算一致（补齐 0003 的
      clip 约定）。不能只靠全屏。
- [ ] 像素格式扩展策略：RGBA/索引/灰度/e-paper 等按真实目标逐项加入；每种格式有 roundtrip
      与内存/速度记录。
- [ ] 透明度/图层：组透明度、混合模式（至少 straight-alpha）；合成不能破坏局部重绘语义。
- [ ] 可选的高级效果：阴影/模糊/毛玻璃/3D 变换四边形——各自单独测量成本，不能默认启用。
- [ ] 对 raster 进行确定性 golden/字节测试；大形状/极端坐标的裁剪、溢出保护。

### B. 图片与矢量资源

- [ ] 图片解码格式/加载方式：从静态 `&[u8]`/Flash 资源解码；流式/异步加载先建立 pending 状态
      与错误语义；支持缩放/裁剪/像素格式转换。
- [ ] 矢量：路径解析（是否 SVG 子集/其他资产格式）、路径裁剪、图标资源；不要一次性做完整
      SVG/动画引擎。
- [ ] 纹理/图标缓存：大小上限、淘汰、共享引用、颜色/缩放变化；无界增长禁止。
- [ ] 资产容器/打包：定义可选的二进制/压缩资产格式和编译器（分别评价是否需要 MIRX 风格
      的验证/对齐；不直接引入 mirui 的 mirx 实现）。
- [ ] 缓冲区/对齐约束：Flash 零拷贝、DMA 对齐、cache 一致性在 0016/0006 的 Surface/预算
      框架下落实。

### C. 失效与性能

- [ ] 图片/矢量变化只影响对应区域；解码或上传后要更新 damage。
- [ ] 资源加载中/失败/替换：保留旧画面或显示 fallback，并返回类型化错误。
- [ ] 绘制/解码/缓存计数器：命令数、像素数、解码字节、缓存命中/淘汰；host 与 target 分开记录。
- [ ] 每帧/每次 resize 的分配痕迹要可观察；确定 scratch 复用路径。

### D. 验证与文档

- [ ] 光学 golden：圆角、AA、渐变、图片、裁剪、混合、简单矢量；误差/像素对比规则明确。
- [ ] 资源失败/缓存满/解码失败/缺字体图标的测试。
- [ ] `no_std + alloc` 构建通过；核心依赖没有 `std`/GPU 栈；资源 crate 的 feature 默认关闭重功能。
- [ ] 各 crate README/示例与预算、对齐、已知限制；不把 GPU 后端的工作混进来。


### E. 0.62 对照补遗（2026-12-18）

**前置契约（开工前，见 [architecture 04](../architecture/04-mirui-062-alignment.md) §2）**

- [ ] 写 Renderer/Surface 边界决策：`Renderer` 接收一帧 draw 请求 + damage/clip/transform
      描述 + target，产出目标更新/统计；`Surface` 保持显示事务（begin/flush/end/abort）；
      `Ui::render`/`FrameBuffer` 在软件路径中的角色；不把输入或 GPU 状态硬塞进 core `Surface`。
- [ ] 最小 `Renderer` 实现（软件后端先在现有 raster 之上封装）与可替换 renderer 入口；
      GPU/Web 后端共享 damage/clip 语义，不依赖 `bevy_ui_render`。
- [ ] backend capability + `RenderRoute`/fallback region：不支持的能力（圆角/混合/3D 变换等）
      要么软件 fallback（受预算约束），要么类型化错误，不静默画错。
- [ ] `partial`（局部重绘）与 0003 damage 的一致性测试；`scratch` 复用与容量；
      `target`/`BackendTarget`/target descriptor、`texture`、`glyph_run` 的数据契约。
- [ ] `scene`/SceneOp（可保存/回放的绘制流）与 MIRX/2.5D 的关系；本 plan 只定义渲染侧契约，
      帧动画/媒体放进 0019。
- [ ] 离屏/纹理对象模型（与 0011 共享）：`OffscreenRender`/`WidgetTexture`/`Outputs`/
      `paint_phase`/`render_system`；局部 bounds、scale、group opacity、合成顺序、容量、释放，
      以及输出依赖（mirror/follow/temporal）和 damage 传播。
- [ ] 0.62 实际渲染/效果能力条目：`Canvas`/`CanvasOp`、`Icon`/icons 资源、`DropShadow`/`DropGlow`、
      `BackgroundBlur`、`TemporalMix`、`WidgetTransform`/`WidgetTransform3D`；逐项标出软件/后端
      支持、预算与 fallback，未做的列入未验证。

## 退出条件

- [ ] 软件渲染至少覆盖：AA 圆角/边框、渐变、图片（至少一种解码格式）、路径/矢量基础、
      clip 与局部 damage 一致。
- [ ] 图片/矢量/缓存有容量与失败语义；无界增长会报错/淘汰，不静默丢数据或损坏显示。
- [ ] golden 与失败测试可在 host 重复；target 编译检查通过；内存/速度有测量表（或明确未测）。
- [ ] 与 0003 的局部刷新测试仍然成立：修改单张图/颜色不改无关区域。
- [ ] 资产 API/格式的决策记录与架构文档更新；明确不支持的矢量/效果/格式。
- [ ] Renderer/Surface 边界有决策记录与最小可替换实现；`partial`/fallback、`scene`、
      离屏/texture 有测试或明确未实现。
- [ ] 0.62 的 Canvas/Icon/Shadow/Blur/Temporal/Transform 等有落位与支持矩阵，未实现的明确列出。

## 验证命令（目标）

```bash
just check
cargo test --workspace
# 渲染截图/资产示例与 target 检查命令在实现时写进 README
```

## 不在本计划

- `bevy_ui_render`/wgpu/Web Canvas/平台后端实现（0016；0009 提供后端要实现的命令契约）；
- 文本整形/字体（0008）；主题/i18n（0010）；控件（0011/0013）；
- 音频/2.5D sprite stack（0019）；
- 完整 SVG 动画/滤镜/3D 引擎；不把 GPU 后端作为嵌入式默认路径。

## 待定/风险

- 自研矢量/抗锯齿光栅成本高；可评估可裁剪 crate，但要与 `no_std`/预算/二进制大小兼容。
- 图片解码库通常带 alloc/std；需要 feature 化与目标审计。
- 资源格式是否需要「验证/压缩/对齐」的容器，取决于 0006 的内存/Flash 数据；先把最小
  可工作的解码/缓存做好，再做编辑器。
