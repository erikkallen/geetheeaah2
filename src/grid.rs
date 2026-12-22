//! A grid of points (cars, people) built once per frame by the system that needs it, so a
//! car looks only at what is near it instead of at everything on the map.

use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Grid cells are this many map cells wide.
const CELL: f32 = 2.0;

/// Indices of points, by the grid cell they are in.
#[derive(Default)]
pub struct Grid {
    cells: HashMap<IVec2, Vec<usize>>,
}

fn key(p: Vec2) -> IVec2 {
    (p / CELL).floor().as_ivec2()
}

impl Grid {
    pub fn new(points: impl IntoIterator<Item = Vec2>) -> Grid {
        let mut grid = Grid::default();
        for (i, p) in points.into_iter().enumerate() {
            grid.cells.entry(key(p)).or_default().push(i);
        }
        grid
    }

    /// The points within `r` of `p` (and some a little further), in the order they were given:
    /// so a `find` over them picks the same one as over all of them.
    pub fn near(&self, p: Vec2, r: f32) -> Vec<usize> {
        let (lo, hi) = (key(p - r), key(p + r));
        let span = hi.as_i64vec2() - lo.as_i64vec2() + 1;
        let mut found: Vec<usize> = if !r.is_finite() || span.x * span.y > self.cells.len() as i64 {
            self.cells.values().flatten().copied().collect()
        } else {
            (lo.x..=hi.x).flat_map(|x| (lo.y..=hi.y).map(move |y| IVec2::new(x, y))).filter_map(|k| self.cells.get(&k)).flatten().copied().collect()
        };
        found.sort_unstable();
        count(found.len());
        found
    }
}

/// Pairs checked this frame (one thing against another), for the perf scenarios.
static CHECKS: AtomicUsize = AtomicUsize::new(0);

pub fn count(n: usize) {
    CHECKS.fetch_add(n, Ordering::Relaxed);
}

/// The pairs checked since the last call.
pub fn take_checks() -> usize {
    CHECKS.swap(0, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_is_near_in_order() {
        // and a row far off, so there are more cells than a query spans
        let far = (0..20).map(|i| Vec2::new(i as f32 * 3.0, 50.0));
        let pts: Vec<Vec2> = [Vec2::new(0.5, 0.5), Vec2::new(10.0, 10.0), Vec2::new(-1.5, 0.2), Vec2::new(3.9, -0.1)].into_iter().chain(far).collect();
        let grid = Grid::new(pts.iter().copied());
        let near = grid.near(Vec2::ZERO, 2.0);
        assert!(near.windows(2).all(|w| w[0] < w[1]));
        for (i, p) in pts.iter().enumerate() {
            if p.length() <= 2.0 {
                assert!(near.contains(&i), "{i} is within reach");
            }
        }
        assert!(!near.contains(&1));
        assert_eq!(grid.near(Vec2::ZERO, f32::INFINITY), (0..pts.len()).collect::<Vec<_>>());
    }
}
