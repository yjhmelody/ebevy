# embedded_ui_core

Platform-neutral UI runtime primitives for ebevy. `#![no_std] + alloc`, with no
Bevy, `bevy_ui`, `wgpu` or `std` dependency.

## What it provides

- **Retained tree** — generational `NodeId`s, ordered parent/children, bounded node
  count, style, visibility and measured leaf size. Removing a node bumps its slot
  generation so stale ids cannot read the new occupant. `append_child` rejects
  cycles and refuses to attach the current root as a child
  (`TreeError::RootCannotBeChild`).
- **Layout contract** — a small flexbox subset (`LayoutStyle`) mapped to Taffy 0.14
  behind the default `taffy-layout` feature. Taffy's `f32` logical rectangles are
  written back to the tree; no Taffy type appears in the public API. The layout
  pass is two-phase: all fallible work and new rectangles are computed first and
  only then written back, so a failed pass keeps the previous bounds and dirty
  state for retry.
- **Invalidation and damage** — layout changes record old/new bounds; paint-only
  edits use a separate queue; `DirtyRegions<N>` keeps a bounded, merge-on-overflow
  set of physical rectangles. It never discards a damaged pixel.
- **Geometry** — logical `f32` rectangles convert to clipped integer
  `PhysicalRect`s at the paint boundary, clipped only to the viewport. There is
  no ancestor/parent clip in v0 (the widget runtime documents the overflow rule).
  `LogicalPoint` and half-open `LogicalRect::contains` (0005) are the shared
  vocabulary for hit testing: a logical point is inside when
  `x <= point.x < right && y <= point.y < bottom`; empty rectangles contain no
  point.

## What it does not do

There is no widget, paint command, pixel buffer, surface or renderer here; those
belong to `embedded_ui_render` and `embedded_ui_widgets`. There is no ECS. The
higher-level runtime in `embedded_ui_widgets` drives these primitives.

## Basic use

```rust
# fn main() -> Result<(), Box<dyn std::error::Error>> {
use embedded_ui_core::{
    layout::compute_layout, LogicalSize, LayoutStyle, UiTree,
};

let mut tree: UiTree<()> = UiTree::new(16);
let root = tree.add((), LayoutStyle::column().width_percent(100.0).height_percent(100.0))?;
tree.set_root(root)?;
let label = tree.add((), LayoutStyle::default())?;
tree.set_measured_size(label, Some(LogicalSize::new(80.0, 16.0)))?;
tree.append_child(root, label)?;

compute_layout(&mut tree, LogicalSize::new(200.0, 120.0))?;
let bounds = tree.bounds(label).expect("laid out");
assert_eq!((bounds.width, bounds.height), (80.0, 16.0));
# Ok(())
# }
```

Errors are explicit: `TreeError::Capacity(limit)` when the node table is full,
`TreeError::UnknownNode` for a stale id, `TreeError::Cycle` for an attempted cycle,
`TreeError::RootCannotBeChild` for rooting a node under another one, and
`LayoutError::NoRoot` for layout without a root. The tree is single-threaded by
design; the caller owns all mutation.

## Design notes and limits

- `compute_layout` visits every reachable node and rebuilds its internal Taffy
  mirror. The caller must only invoke it when `tree.layout_dirty()` is true. Taffy's
  cache is used internally; rebuilding the mirror is the v0 simplification. On
  error the pass has not written any bounds or layout changes and `layout_dirty`
  stays set. Today `LayoutError::NoRoot` is the only reachable failure; Taffy
  engine errors have no injection seam in the adapter.
- Leaf measurement comes from `set_measured_size` (text/bitmap measurement is done
  by the widget layer). No text shaping or wrapping exists here.
- Supported style subset: row/column flex, padding, gap, width/height (px/percent),
  grow/shrink, align-items, justify-content. No absolute positioning, margin,
  wrapping, grid, block, border or shadow.
- Layout uses `f32`; only pixel-boundary rectangles are integers. Q24.8 is not used
  by this crate.
- Damage capacity is a const generic (`DirtyRegions<8>` in the runtime). Promoting a
  full set merges overlapping/adjacent rectangles first; if still full, the
  least-area union is chosen. A future overflow policy may coalesce to the bounding
  box, but only if that is measured and tested.
- Limits implemented here are the node count (`UiTree::new(max_nodes)` /
  `UiLimits.max_nodes`). Tree depth, draw-command counts and text caches are not
  limited here yet; their planning ownership is recorded in
  `docs/plans/0003-incremental-runtime.md` (depth/draw commands 0006, text cache
  0008). Event/action queues are bounded by `UiLimits.max_events` in
  `embedded_ui_widgets` (0005); they are runtime, not core, state.
