//! Bounded damage accumulation.
//!
//! `DirtyRegions<N>` never grows without bound. When full it merges regions
//! until it fits; it never silently discards a damaged pixel. Merging adjacent
//! or overlapping rectangles costs some extra overdraw but keeps the flush
//! plan bounded.

use crate::geometry::PhysicalRect;

/// A normalized, bounded set of physical dirty rectangles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirtyRegions<const N: usize> {
    regions: [PhysicalRect; N],
    len: usize,
}

impl<const N: usize> Default for DirtyRegions<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> DirtyRegions<N> {
    pub const fn new() -> Self {
        Self {
            regions: [PhysicalRect::EMPTY; N],
            len: 0,
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub fn as_slice(&self) -> &[PhysicalRect] {
        &self.regions[..self.len]
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        N
    }

    /// The smallest rectangle containing all damaged pixels.
    pub fn bounds(&self) -> PhysicalRect {
        self.regions[..self.len]
            .iter()
            .copied()
            .fold(PhysicalRect::EMPTY, PhysicalRect::union)
    }

    /// Add a damaged rectangle, merging as needed to respect `N`.
    ///
    /// Empty rectangles are ignored. If every slot is occupied, the incoming
    /// rectangle is merged with the existing rectangle whose union adds the
    /// least area, then any overlaps introduced by that union are merged too.
    pub fn insert(&mut self, mut rect: PhysicalRect) {
        if rect.is_empty() {
            return;
        }

        // First absorb every existing region that can be merged without
        // inventing uncovered area (overlap or a shared edge).
        let mut index = 0;
        while index < self.len {
            let existing = self.regions[index];
            if mergeable(existing, rect) {
                rect = existing.union(rect);
                self.remove(index);
            } else {
                index += 1;
            }
        }

        if self.len < N {
            self.regions[self.len] = rect;
            self.len += 1;
            return;
        }

        if N == 0 {
            debug_assert!(false, "DirtyRegions<0> cannot hold damage");
            return;
        }

        let mut best_index = 0;
        let mut best_extra = u64::MAX;
        for (i, existing) in self.regions[..self.len].iter().copied().enumerate() {
            let union = existing.union(rect);
            let extra = union.area().saturating_sub(existing.area());
            if extra < best_extra {
                best_extra = extra;
                best_index = i;
            }
        }
        self.regions[best_index] = self.regions[best_index].union(rect);

        self.coalesce();
    }

    /// Merge any pair that can be combined without adding uncovered area.
    fn coalesce(&mut self) {
        'restart: loop {
            for left in 0..self.len {
                for right in (left + 1)..self.len {
                    let a = self.regions[left];
                    let b = self.regions[right];
                    if mergeable(a, b) {
                        self.regions[left] = a.union(b);
                        self.remove(right);
                        continue 'restart;
                    }
                }
            }
            break;
        }
    }

    fn remove(&mut self, index: usize) {
        debug_assert!(index < self.len);
        self.len -= 1;
        if index != self.len {
            self.regions[index] = self.regions[self.len];
        }
        self.regions[self.len] = PhysicalRect::EMPTY;
    }
}

/// Merging is free of new coverage only when the union area is at most the
/// sum of the inputs. That covers overlap and edge-adjacency.
#[inline]
fn mergeable(a: PhysicalRect, b: PhysicalRect) -> bool {
    a.union(b).area() <= a.area().saturating_add(b.area())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_regions_merge() {
        let mut regions = DirtyRegions::<4>::new();
        regions.insert(PhysicalRect::new(0, 0, 10, 10));
        regions.insert(PhysicalRect::new(5, 0, 10, 10));
        assert_eq!(regions.len(), 1);
        assert_eq!(regions.as_slice()[0], PhysicalRect::new(0, 0, 15, 10));
    }

    #[test]
    fn full_set_merges_instead_of_dropping() {
        let mut regions = DirtyRegions::<2>::new();
        let a = PhysicalRect::new(0, 0, 10, 10);
        let b = PhysicalRect::new(100, 100, 10, 10);
        let c = PhysicalRect::new(10, 0, 10, 10);
        regions.insert(a);
        regions.insert(b);
        regions.insert(c);
        assert_eq!(regions.len(), 2);
        let bounds = regions.bounds();
        assert!(bounds.contains(5, 5));
        assert!(bounds.contains(15, 5));
        assert!(bounds.contains(105, 105));
    }

    #[test]
    fn empty_input_is_ignored() {
        let mut regions = DirtyRegions::<1>::new();
        regions.insert(PhysicalRect::EMPTY);
        assert!(regions.is_empty());
    }

    #[test]
    fn full_set_keeps_every_inserted_rect_covered() {
        let mut regions = DirtyRegions::<8>::new();
        let mut inserted = [PhysicalRect::EMPTY; 12];
        for (index, slot) in inserted.iter_mut().enumerate() {
            let rect = PhysicalRect::new(10 + index as i32 * 24, 10, 20, 10);
            *slot = rect;
            regions.insert(rect);
        }
        assert_eq!(
            regions.len(),
            8,
            "inserting 12 disjoint rects must overflow"
        );
        for rect in inserted {
            assert!(
                regions
                    .as_slice()
                    .iter()
                    .any(|region| region.intersect(rect) == rect),
                "damage {rect:?} was lost in {:?}",
                regions.as_slice()
            );
        }
    }
}
