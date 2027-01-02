use serde::{Deserialize, Serialize};
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GridKind {
    #[default]
    Square,
    Hex,
    None,
}

impl GridKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Square => "square",
            Self::Hex => "hex",
            Self::None => "none",
        }
    }
}

impl FromStr for GridKind {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "square" => Ok(Self::Square),
            "hex" => Ok(Self::Hex),
            "none" => Ok(Self::None),
            _ => Err(()),
        }
    }
}

/// Classification of a campaign map: gridless overland/regional `World` maps vs. gridded tactical `Zone` maps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MapKind {
    World,
    #[default]
    Zone,
}

impl MapKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::World => "world",
            Self::Zone => "zone",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::World => "World Map",
            Self::Zone => "Zone Map",
        }
    }
}

impl FromStr for MapKind {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "world" => Ok(Self::World),
            "zone" => Ok(Self::Zone),
            _ => Err(()),
        }
    }
}

/// Snaps a world coordinate to the nearest grid cell center.
/// For `GridKind::Hex`, uses pointy-top hexes where `cell_size` is the horizontal hex width (`sqrt(3) * radius`).
pub fn snap_to_cell_center(
    x: f32,
    y: f32,
    grid: GridKind,
    cell_size: f32,
    offset_x: f32,
    offset_y: f32,
) -> (f32, f32) {
    let size = cell_size.max(8.0);
    match grid {
        GridKind::None => (x, y),
        GridKind::Square => {
            let col = ((x - offset_x) / size).floor();
            let row = ((y - offset_y) / size).floor();
            (
                offset_x + (col + 0.5) * size,
                offset_y + (row + 0.5) * size,
            )
        }
        GridKind::Hex => {
            let radius = size / 3.0_f32.sqrt();
            let px = x - offset_x;
            let py = y - offset_y;

            let qf = ((3.0_f32.sqrt() / 3.0) * px - (1.0 / 3.0) * py) / radius;
            let rf = ((2.0 / 3.0) * py) / radius;
            let (q, r) = axial_round(qf, rf);

            let cx = offset_x + radius * 3.0_f32.sqrt() * (q as f32 + r as f32 * 0.5);
            let cy = offset_y + radius * 1.5 * r as f32;
            (cx, cy)
        }
    }
}

/// Snaps a world coordinate to the nearest grid vertex (square intersection or pointy-top hex corner).
pub fn snap_to_vertex(
    x: f32,
    y: f32,
    grid: GridKind,
    cell_size: f32,
    offset_x: f32,
    offset_y: f32,
) -> (f32, f32) {
    let size = cell_size.max(8.0);
    match grid {
        GridKind::None => (x, y),
        GridKind::Square => {
            let col = ((x - offset_x) / size).round();
            let row = ((y - offset_y) / size).round();
            (offset_x + col * size, offset_y + row * size)
        }
        GridKind::Hex => {
            let radius = size / 3.0_f32.sqrt();
            let (cx, cy) = snap_to_cell_center(x, y, GridKind::Hex, size, offset_x, offset_y);
            let mut best = (cx, cy);
            let mut best_dist_sq = f32::INFINITY;
            for idx in 0..6 {
                let angle =
                    std::f32::consts::FRAC_PI_6 + idx as f32 * std::f32::consts::FRAC_PI_3;
                let vx = cx + radius * angle.cos();
                let vy = cy + radius * angle.sin();
                let dx = vx - x;
                let dy = vy - y;
                let dist_sq = dx * dx + dy * dy;
                if dist_sq < best_dist_sq {
                    best_dist_sq = dist_sq;
                    best = (vx, vy);
                }
            }
            best
        }
    }
}

/// Snaps a world coordinate to whichever of the nearest cell center or grid vertex is closest
/// to `(x, y)` (breaking exact ties toward the cell center).
pub fn snap_to_nearest_center_or_vertex(
    x: f32,
    y: f32,
    grid: GridKind,
    cell_size: f32,
    offset_x: f32,
    offset_y: f32,
) -> (f32, f32) {
    if grid == GridKind::None {
        return (x, y);
    }
    let (cx, cy) = snap_to_cell_center(x, y, grid, cell_size, offset_x, offset_y);
    let (vx, vy) = snap_to_vertex(x, y, grid, cell_size, offset_x, offset_y);
    let c_dist_sq = (cx - x) * (cx - x) + (cy - y) * (cy - y);
    let v_dist_sq = (vx - x) * (vx - x) + (vy - y) * (vy - y);
    if c_dist_sq <= v_dist_sq {
        (cx, cy)
    } else {
        (vx, vy)
    }
}

/// Computes straight-line distance in grid cells and scaled tabletop units.
pub fn measure_distance(
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    cell_size: f32,
    unit_per_cell: f32,
) -> (f32, f32) {
    let dx = bx - ax;
    let dy = by - ay;
    let pixels = (dx * dx + dy * dy).sqrt();
    let cells = pixels / cell_size.max(8.0);
    (cells, cells * unit_per_cell)
}

fn axial_round(qf: f32, rf: f32) -> (i32, i32) {
    let sf = -qf - rf;
    let mut q = qf.round();
    let mut r = rf.round();
    let s = sf.round();

    let q_diff = (q - qf).abs();
    let r_diff = (r - rf).abs();
    let s_diff = (s - sf).abs();

    if q_diff > r_diff && q_diff > s_diff {
        q = -r - s;
    } else if r_diff > s_diff {
        r = -q - s;
    }

    (q as i32, r as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snaps_to_square_cell_center_with_offset() {
        let (sx, sy) = snap_to_cell_center(74.0, 129.0, GridKind::Square, 64.0, 10.0, 5.0);
        assert!((sx - 106.0).abs() < 1e-4);
        assert!((sy - 101.0).abs() < 1e-4);
    }

    #[test]
    fn snaps_to_hex_cell_center() {
        let size = 64.0;
        let (cx, cy) = snap_to_cell_center(2.0, -3.0, GridKind::Hex, size, 0.0, 0.0);
        assert!(cx.abs() < 1e-3);
        assert!(cy.abs() < 1e-3);

        // One hex to the right should snap near (size, 0.0).
        let (nx, ny) = snap_to_cell_center(size + 3.0, 2.0, GridKind::Hex, size, 0.0, 0.0);
        assert!((nx - size).abs() < 1e-3);
        assert!(ny.abs() < 1e-3);
    }

    #[test]
    fn none_grid_returns_raw_coordinates() {
        let (x, y) = snap_to_cell_center(12.5, 48.25, GridKind::None, 64.0, 10.0, 10.0);
        assert!((x - 12.5).abs() < 1e-5);
        assert!((y - 48.25).abs() < 1e-5);
    }

    #[test]
    fn measures_distance_in_cells_and_units() {
        let (cells, feet) = measure_distance(0.0, 0.0, 192.0, 256.0, 64.0, 5.0);
        assert!((cells - 5.0).abs() < 1e-4);
        assert!((feet - 25.0).abs() < 1e-4);
    }

    #[test]
    fn snaps_to_square_and_hex_vertices() {
        // Square vertex with offset snaps to grid line intersection.
        let (sx, sy) = snap_to_vertex(71.0, 132.0, GridKind::Square, 64.0, 10.0, 5.0);
        assert!((sx - 74.0).abs() < 1e-4);
        assert!((sy - 133.0).abs() < 1e-4);

        // Pointy-top hex centered at (0, 0) has a corner at (radius * cos(30deg), radius * sin(30deg)) = (size/2, radius/2).
        let size = 64.0;
        let radius = size / 3.0_f32.sqrt();
        let (hx, hy) = snap_to_vertex(
            size * 0.5 - 2.0,
            radius * 0.5 - 1.0,
            GridKind::Hex,
            size,
            0.0,
            0.0,
        );
        assert!((hx - size * 0.5).abs() < 1e-3);
        assert!((hy - radius * 0.5).abs() < 1e-3);

        // GridKind::None returns raw coordinates unchanged.
        let (nx, ny) = snap_to_vertex(19.5, 42.25, GridKind::None, 64.0, 10.0, 10.0);
        assert!((nx - 19.5).abs() < 1e-5);
        assert!((ny - 42.25).abs() < 1e-5);
    }

    #[test]
    fn snaps_to_nearest_center_or_vertex_on_square_hex_and_none() {
        // Square with cell_size 64 and offset (10, 5): cell (0,1) center (42, 101), corner (74, 133).
        let sc = snap_to_nearest_center_or_vertex(45.0, 104.0, GridKind::Square, 64.0, 10.0, 5.0);
        assert!((sc.0 - 42.0).abs() < 1e-4 && (sc.1 - 101.0).abs() < 1e-4);

        let sv = snap_to_nearest_center_or_vertex(71.0, 132.0, GridKind::Square, 64.0, 10.0, 5.0);
        assert!((sv.0 - 74.0).abs() < 1e-4 && (sv.1 - 133.0).abs() < 1e-4);

        // Exact midpoint between (42, 101) and (74, 133) is (58, 117) -> ties break toward center.
        let tie = snap_to_nearest_center_or_vertex(58.0, 117.0, GridKind::Square, 64.0, 10.0, 5.0);
        assert!((tie.0 - 42.0).abs() < 1e-4 && (tie.1 - 101.0).abs() < 1e-4);

        // Hex centered at (0, 0) with radius = 64 / sqrt(3).
        let size = 64.0;
        let radius = size / 3.0_f32.sqrt();
        let hc = snap_to_nearest_center_or_vertex(4.0, -3.0, GridKind::Hex, size, 0.0, 0.0);
        assert!(hc.0.abs() < 1e-3 && hc.1.abs() < 1e-3);

        let hv = snap_to_nearest_center_or_vertex(
            size * 0.5 - 2.0,
            radius * 0.5 - 1.0,
            GridKind::Hex,
            size,
            0.0,
            0.0,
        );
        assert!((hv.0 - size * 0.5).abs() < 1e-3 && (hv.1 - radius * 0.5).abs() < 1e-3);

        // GridKind::None passes raw coordinates through unchanged.
        let none = snap_to_nearest_center_or_vertex(12.5, 48.25, GridKind::None, 64.0, 10.0, 10.0);
        assert!((none.0 - 12.5).abs() < 1e-5 && (none.1 - 48.25).abs() < 1e-5);
    }
}
