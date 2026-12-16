#[cfg(test)]
use hecs::Entity;

/// Dense fixed-grid spatial index rebuilt each tick via counting sort.
///
/// Entities are bucketed into contiguous per-cell slices (`offsets[c]..offsets[c + 1]`)
/// across flat `slots`, `xs`, and `ys` vectors — zero hashing and sequential
/// cache reads during radius queries. Out-of-bounds positions clamp to edge
/// cells (contractive, preserving completeness for bounded-radius lookups).
pub struct SpatialGrid {
    cell_size: f32,
    min_cell_x: i32,
    min_cell_y: i32,
    cols: usize,
    rows: usize,
    counts: Vec<u32>,
    offsets: Vec<u32>,
    cursor: Vec<u32>,
    staging_cells: Vec<u32>,
    slots: Vec<u32>,
    xs: Vec<f32>,
    ys: Vec<f32>,
    /// Staging storage used only by the unit-test `insert` helper.
    #[cfg(test)]
    staged_entities: Vec<(Entity, f32, f32)>,
}

impl Default for SpatialGrid {
    fn default() -> Self {
        Self::new(25.0)
    }
}

impl SpatialGrid {
    pub fn new(cell_size: f32) -> Self {
        Self::with_world_size(cell_size, 1000.0)
    }

    pub fn with_world_size(cell_size: f32, world_size: f32) -> Self {
        let cell_size = cell_size.max(1.0);
        let half = (world_size * 0.5).max(cell_size);
        let min_cell_x = (-half / cell_size).floor() as i32;
        let max_cell_x = (half / cell_size).floor() as i32;
        let cols = (max_cell_x - min_cell_x + 1).max(1) as usize;
        let rows = cols;
        let num_cells = cols * rows;

        Self {
            cell_size,
            min_cell_x,
            min_cell_y: min_cell_x,
            cols,
            rows,
            counts: vec![0; num_cells],
            offsets: vec![0; num_cells + 1],
            cursor: vec![0; num_cells],
            staging_cells: Vec::new(),
            slots: Vec::new(),
            xs: Vec::new(),
            ys: Vec::new(),
            #[cfg(test)]
            staged_entities: Vec::new(),
        }
    }

    pub fn clear(&mut self) {
        self.counts.fill(0);
        self.offsets.fill(0);
        self.staging_cells.clear();
        self.slots.clear();
        self.xs.clear();
        self.ys.clear();
        #[cfg(test)]
        self.staged_entities.clear();
    }

    /// Return up to `k` well-spaced cell centres with the highest entity counts
    /// (for the auto-director camera to glide between active clusters).
    pub fn densest_cells(&self, k: usize) -> Vec<(f32, f32, u32)> {
        let mut ranked: Vec<(u32, usize)> = self
            .counts
            .iter()
            .enumerate()
            .filter_map(|(i, &c)| (c > 0).then_some((c, i)))
            .collect();
        ranked.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

        let min_sep_sq = (self.cell_size * 3.0).powi(2);
        let mut out: Vec<(f32, f32, u32)> = Vec::with_capacity(k);
        for (count, idx) in ranked {
            let gx = (idx % self.cols) as i32 + self.min_cell_x;
            let gy = (idx / self.cols) as i32 + self.min_cell_y;
            let cx = (gx as f32 + 0.5) * self.cell_size;
            let cy = (gy as f32 + 0.5) * self.cell_size;
            if out
                .iter()
                .all(|&(ox, oy, _)| (cx - ox).powi(2) + (cy - oy).powi(2) >= min_sep_sq)
            {
                out.push((cx, cy, count));
                if out.len() >= k {
                    break;
                }
            }
        }
        out
    }

    #[inline]
    pub fn get_cell_coords(&self, x: f32, y: f32) -> (i32, i32) {
        let cell_x = (x / self.cell_size).floor() as i32;
        let cell_y = (y / self.cell_size).floor() as i32;
        (cell_x, cell_y)
    }

    #[inline]
    fn clamped_cell_index(&self, cx: i32, cy: i32) -> usize {
        let gx = (cx - self.min_cell_x).clamp(0, self.cols as i32 - 1) as usize;
        let gy = (cy - self.min_cell_y).clamp(0, self.rows as i32 - 1) as usize;
        gy * self.cols + gx
    }

    /// Rebuild the dense grid from parallel `xs`/`ys` slices via 3-pass
    /// counting sort (count -> prefix sum -> scatter). Retains allocations.
    pub fn rebuild(&mut self, xs: &[f32], ys: &[f32]) {
        let n = xs.len().min(ys.len());
        self.counts.fill(0);
        self.staging_cells.clear();
        self.staging_cells.reserve(n);

        for (&x, &y) in xs[..n].iter().zip(&ys[..n]) {
            let (cx, cy) = self.get_cell_coords(x, y);
            let cell = self.clamped_cell_index(cx, cy);
            self.counts[cell] += 1;
            self.staging_cells.push(cell as u32);
        }

        let mut sum = 0u32;
        for (c, &count) in self.counts.iter().enumerate() {
            self.offsets[c] = sum;
            self.cursor[c] = sum;
            sum += count;
        }
        self.offsets[self.counts.len()] = sum;

        self.slots.resize(n, 0);
        self.xs.resize(n, 0.0);
        self.ys.resize(n, 0.0);
        for i in 0..n {
            let cell = self.staging_cells[i] as usize;
            let dst = self.cursor[cell] as usize;
            self.cursor[cell] = (dst + 1) as u32;
            self.slots[dst] = i as u32;
            self.xs[dst] = xs[i];
            self.ys[dst] = ys[i];
        }
    }

    #[inline]
    fn cell_range(&self, x: f32, y: f32, radius: f32) -> (usize, usize, usize, usize) {
        let (cx, cy) = self.get_cell_coords(x, y);
        let cell_radius = (radius / self.cell_size).ceil().max(0.0) as i32;
        let max_col = self.cols as i32 - 1;
        let max_row = self.rows as i32 - 1;
        let min_gx = (cx - cell_radius - self.min_cell_x).clamp(0, max_col) as usize;
        let max_gx = (cx + cell_radius - self.min_cell_x).clamp(0, max_col) as usize;
        let min_gy = (cy - cell_radius - self.min_cell_y).clamp(0, max_row) as usize;
        let max_gy = (cy + cell_radius - self.min_cell_y).clamp(0, max_row) as usize;
        (min_gx, max_gx, min_gy, max_gy)
    }

    /// Collect dense `(d2, entity_bits, slot)` candidates within
    /// `(0.001, radius^2]` into `out`, reusing its allocation.
    pub fn collect_nearby_candidates(
        &self,
        x: f32,
        y: f32,
        radius: f32,
        entity_bits: &[u64],
        out: &mut Vec<(f32, u64, u32)>,
    ) {
        out.clear();
        if self.slots.is_empty() {
            return;
        }
        let r2 = radius * radius;
        let (min_gx, max_gx, min_gy, max_gy) = self.cell_range(x, y, radius);

        for gy in min_gy..=max_gy {
            let row_base = gy * self.cols;
            let row_start = self.offsets[row_base + min_gx] as usize;
            let row_end = self.offsets[row_base + max_gx + 1] as usize;
            let xs = &self.xs[row_start..row_end];
            let ys = &self.ys[row_start..row_end];
            let slots = &self.slots[row_start..row_end];
            for i in 0..xs.len() {
                let dx = xs[i] - x;
                let dy = ys[i] - y;
                let d2 = dx * dx + dy * dy;
                if d2 > 0.001 && d2 <= r2 {
                    let slot = slots[i];
                    out.push((d2, entity_bits[slot as usize], slot));
                }
            }
        }
    }

    #[cfg(test)]
    pub fn insert(&mut self, entity: Entity, x: f32, y: f32) {
        self.staged_entities.push((entity, x, y));
        let xs: Vec<f32> = self.staged_entities.iter().map(|e| e.1).collect();
        let ys: Vec<f32> = self.staged_entities.iter().map(|e| e.2).collect();
        self.rebuild(&xs, &ys);
    }

    #[cfg(test)]
    pub fn get_nearby_entities(&self, x: f32, y: f32, radius: f32) -> Vec<Entity> {
        let mut nearby = Vec::new();
        if self.slots.is_empty() {
            return nearby;
        }
        let (min_gx, max_gx, min_gy, max_gy) = self.cell_range(x, y, radius);
        for gy in min_gy..=max_gy {
            let row_base = gy * self.cols;
            let row_start = self.offsets[row_base + min_gx] as usize;
            let row_end = self.offsets[row_base + max_gx + 1] as usize;
            for &slot in &self.slots[row_start..row_end] {
                nearby.push(self.staged_entities[slot as usize].0);
            }
        }
        nearby
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{Color, Energy, Position, Size, Velocity};
    use crate::genes::Genes;
    use hecs::World;
    use rand::rng;

    #[test]
    fn test_spatial_grid_creation() {
        let grid = SpatialGrid::new(25.0);
        assert!(grid.slots.is_empty());
    }

    #[test]
    fn test_cell_coordinate_calculation() {
        let grid = SpatialGrid::new(10.0);
        assert_eq!(grid.get_cell_coords(5.0, 5.0), (0, 0));
        assert_eq!(grid.get_cell_coords(15.0, 15.0), (1, 1));
        assert_eq!(grid.get_cell_coords(-5.0, -5.0), (-1, -1));
        assert_eq!(grid.get_cell_coords(25.0, 35.0), (2, 3));
    }

    #[test]
    fn test_entity_insertion_and_retrieval() {
        let mut world = World::new();
        let entity = world.spawn((
            Position { x: 10.0, y: 10.0 },
            Energy {
                current: 50.0,
                max: 100.0,
            },
            Size { radius: 5.0 },
            Genes::new_random(&mut rng()),
            Color {
                r: 1.0,
                g: 0.0,
                b: 0.0,
            },
            Velocity { x: 0.0, y: 0.0 },
        ));

        let mut grid = SpatialGrid::new(25.0);
        grid.insert(entity, 10.0, 10.0);

        let nearby = grid.get_nearby_entities(10.0, 10.0, 30.0);
        assert!(nearby.contains(&entity));
    }

    #[test]
    fn test_multiple_entities_same_cell() {
        let mut world = World::new();
        let entity1 = world.spawn((
            Position { x: 5.0, y: 5.0 },
            Energy {
                current: 50.0,
                max: 100.0,
            },
            Size { radius: 5.0 },
            Genes::new_random(&mut rng()),
            Color {
                r: 1.0,
                g: 0.0,
                b: 0.0,
            },
            Velocity { x: 0.0, y: 0.0 },
        ));
        let entity2 = world.spawn((
            Position { x: 8.0, y: 8.0 },
            Energy {
                current: 50.0,
                max: 100.0,
            },
            Size { radius: 5.0 },
            Genes::new_random(&mut rng()),
            Color {
                r: 0.0,
                g: 1.0,
                b: 0.0,
            },
            Velocity { x: 0.0, y: 0.0 },
        ));

        let mut grid = SpatialGrid::new(25.0);
        grid.insert(entity1, 5.0, 5.0);
        grid.insert(entity2, 8.0, 8.0);

        let nearby = grid.get_nearby_entities(5.0, 5.0, 30.0);
        assert!(nearby.contains(&entity1));
        assert!(nearby.contains(&entity2));
    }

    #[test]
    fn test_grid_clear() {
        let mut world = World::new();
        let entity = world.spawn((
            Position { x: 10.0, y: 10.0 },
            Energy {
                current: 50.0,
                max: 100.0,
            },
            Size { radius: 5.0 },
            Genes::new_random(&mut rng()),
            Color {
                r: 1.0,
                g: 0.0,
                b: 0.0,
            },
            Velocity { x: 0.0, y: 0.0 },
        ));

        let mut grid = SpatialGrid::new(25.0);
        grid.insert(entity, 10.0, 10.0);
        grid.clear();

        let nearby = grid.get_nearby_entities(10.0, 10.0, 30.0);
        assert!(nearby.is_empty());
    }

    #[test]
    fn test_nearby_entities_search() {
        let mut world = World::new();
        let entity1 = world.spawn((
            Position { x: 0.0, y: 0.0 },
            Energy {
                current: 50.0,
                max: 100.0,
            },
            Size { radius: 5.0 },
            Genes::new_random(&mut rng()),
            Color {
                r: 1.0,
                g: 0.0,
                b: 0.0,
            },
            Velocity { x: 0.0, y: 0.0 },
        ));
        let entity2 = world.spawn((
            Position { x: 100.0, y: 100.0 },
            Energy {
                current: 50.0,
                max: 100.0,
            },
            Size { radius: 5.0 },
            Genes::new_random(&mut rng()),
            Color {
                r: 0.0,
                g: 1.0,
                b: 0.0,
            },
            Velocity { x: 0.0, y: 0.0 },
        ));

        let mut grid = SpatialGrid::new(25.0);
        grid.insert(entity1, 0.0, 0.0);
        grid.insert(entity2, 100.0, 100.0);

        let nearby = grid.get_nearby_entities(0.0, 0.0, 25.0);
        assert!(nearby.contains(&entity1));
        assert!(!nearby.contains(&entity2));
    }

    #[test]
    fn test_different_cell_sizes() {
        let grid_small = SpatialGrid::new(10.0);
        let grid_large = SpatialGrid::new(50.0);

        assert_eq!(grid_small.get_cell_coords(25.0, 25.0), (2, 2));
        assert_eq!(grid_large.get_cell_coords(25.0, 25.0), (0, 0));
    }

    #[test]
    fn test_edge_case_coordinates() {
        let grid = SpatialGrid::new(25.0);

        assert_eq!(grid.get_cell_coords(0.0, 0.0), (0, 0));
        assert_eq!(grid.get_cell_coords(25.0, 25.0), (1, 1));
        assert_eq!(grid.get_cell_coords(-0.1, -0.1), (-1, -1));
    }

    #[test]
    fn test_zero_radius_search() {
        let mut grid = SpatialGrid::new(25.0);
        let mut world = World::new();
        let entity = world.spawn((
            Position { x: 10.0, y: 10.0 },
            Energy {
                current: 50.0,
                max: 100.0,
            },
            Size { radius: 5.0 },
            Genes::new_random(&mut rng()),
            Color {
                r: 1.0,
                g: 0.0,
                b: 0.0,
            },
            Velocity { x: 0.0, y: 0.0 },
        ));

        grid.insert(entity, 10.0, 10.0);

        let nearby = grid.get_nearby_entities(10.0, 10.0, 0.0);
        assert!(nearby.contains(&entity));
    }

    #[test]
    fn test_spatial_grid_bias() {
        let mut grid = SpatialGrid::new(25.0);
        let mut world = World::new();

        let mut entities = Vec::new();
        for i in 0..10 {
            let entity = world.spawn((
                Position {
                    x: i as f32 * 30.0,
                    y: i as f32 * 30.0,
                },
                Energy {
                    current: 50.0,
                    max: 100.0,
                },
                Size { radius: 5.0 },
                Genes::new_random(&mut rng()),
                Color {
                    r: 1.0,
                    g: 0.0,
                    b: 0.0,
                },
                Velocity { x: 0.0, y: 0.0 },
            ));
            grid.insert(entity, i as f32 * 30.0, i as f32 * 30.0);
            entities.push(entity);
        }

        let nearby = grid.get_nearby_entities(150.0, 150.0, 200.0);

        for entity in &entities {
            assert!(
                nearby.contains(entity),
                "Entity missing from spatial grid search"
            );
        }
    }

    #[test]
    fn test_spatial_grid_order_bias() {
        let mut grid = SpatialGrid::new(25.0);
        let mut world = World::new();

        let entity1 = world.spawn((
            Position { x: -50.0, y: -50.0 },
            Energy {
                current: 50.0,
                max: 100.0,
            },
            Size { radius: 5.0 },
            Genes::new_random(&mut rng()),
            Color {
                r: 1.0,
                g: 0.0,
                b: 0.0,
            },
            Velocity { x: 0.0, y: 0.0 },
        ));
        let entity2 = world.spawn((
            Position { x: 50.0, y: 50.0 },
            Energy {
                current: 50.0,
                max: 100.0,
            },
            Size { radius: 5.0 },
            Genes::new_random(&mut rng()),
            Color {
                r: 0.0,
                g: 1.0,
                b: 0.0,
            },
            Velocity { x: 0.0, y: 0.0 },
        ));

        grid.insert(entity1, -50.0, -50.0);
        grid.insert(entity2, 50.0, 50.0);

        let nearby = grid.get_nearby_entities(0.0, 0.0, 100.0);
        assert!(nearby.contains(&entity1), "Entity1 not found");
        assert!(nearby.contains(&entity2), "Entity2 not found");
    }

    #[test]
    fn test_counting_sort_matches_brute_force_with_out_of_bounds_clamping() {
        let mut grid = SpatialGrid::with_world_size(25.0, 200.0);
        // Includes interior, boundary, and newborn-overshoot out-of-bounds points.
        let xs = [-112.0, -95.0, -10.0, 0.0, 24.9, 50.0, 95.0, 109.0];
        let ys = [-108.0, -90.0, 15.0, 0.0, 25.0, -40.0, 94.0, 105.0];
        let bits: Vec<u64> = (10..10 + xs.len() as u64).collect();

        grid.rebuild(&xs, &ys);
        assert_eq!(*grid.offsets.last().unwrap() as usize, xs.len());
        assert_eq!(grid.slots.len(), xs.len());

        let mut got = Vec::new();
        for (i, (&qx, &qy)) in xs.iter().zip(&ys).enumerate() {
            let radius = 45.0;
            grid.collect_nearby_candidates(qx, qy, radius, &bits, &mut got);
            let mut got_slots: Vec<u32> = got.iter().map(|c| c.2).collect();
            got_slots.sort_unstable();

            let mut expected: Vec<u32> = xs
                .iter()
                .zip(&ys)
                .enumerate()
                .filter_map(|(j, (&ox, &oy))| {
                    let dx = ox - qx;
                    let dy = oy - qy;
                    let d2 = dx * dx + dy * dy;
                    (j != i && d2 > 0.001 && d2 <= radius * radius).then_some(j as u32)
                })
                .collect();
            expected.sort_unstable();
            assert_eq!(got_slots, expected, "mismatch for query point {i}");
        }
    }
}
