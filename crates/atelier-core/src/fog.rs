use serde::{Deserialize, Serialize};

pub const MAX_FOG_OPS: usize = 2048;
pub const MAX_POLYGON_POINTS: usize = 256;
pub const MAX_BRUSH_POINTS: usize = 1024;
pub const MIN_BRUSH_RADIUS: f32 = 4.0;
pub const MAX_BRUSH_RADIUS: f32 = 512.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FogMode {
    #[default]
    Reveal,
    Hide,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FogShape {
    Rect {
        min_x: f32,
        min_y: f32,
        max_x: f32,
        max_y: f32,
    },
    Polygon {
        points: Vec<[f32; 2]>,
    },
    Brush {
        points: Vec<[f32; 2]>,
        radius: f32,
    },
}

impl FogShape {
    /// Returns the world-space axis-aligned bounding box `(min_x, min_y, max_x, max_y)` if valid.
    pub fn bounds(&self) -> Option<(f32, f32, f32, f32)> {
        match self {
            Self::Rect {
                min_x,
                min_y,
                max_x,
                max_y,
            } => {
                if !min_x.is_finite()
                    || !min_y.is_finite()
                    || !max_x.is_finite()
                    || !max_y.is_finite()
                {
                    return None;
                }
                Some((min_x.min(*max_x), min_y.min(*max_y), min_x.max(*max_x), min_y.max(*max_y)))
            }
            Self::Polygon { points } => {
                if points.len() < 3 {
                    return None;
                }
                let mut iter = points
                    .iter()
                    .copied()
                    .filter(|p| p[0].is_finite() && p[1].is_finite());
                let first = iter.next()?;
                let (mut min_x, mut min_y, mut max_x, mut max_y) =
                    (first[0], first[1], first[0], first[1]);
                for p in iter {
                    min_x = min_x.min(p[0]);
                    min_y = min_y.min(p[1]);
                    max_x = max_x.max(p[0]);
                    max_y = max_y.max(p[1]);
                }
                Some((min_x, min_y, max_x, max_y))
            }
            Self::Brush { points, radius } => {
                if points.is_empty() || !radius.is_finite() {
                    return None;
                }
                let r = radius.clamp(MIN_BRUSH_RADIUS, MAX_BRUSH_RADIUS);
                let mut iter = points
                    .iter()
                    .copied()
                    .filter(|p| p[0].is_finite() && p[1].is_finite());
                let first = iter.next()?;
                let (mut min_x, mut min_y, mut max_x, mut max_y) =
                    (first[0], first[1], first[0], first[1]);
                for p in iter {
                    min_x = min_x.min(p[0]);
                    min_y = min_y.min(p[1]);
                    max_x = max_x.max(p[0]);
                    max_y = max_y.max(p[1]);
                }
                Some((min_x - r, min_y - r, max_x + r, max_y + r))
            }
        }
    }

    pub fn intersects_rect(&self, min_x: f32, min_y: f32, max_x: f32, max_y: f32) -> bool {
        let Some((ax0, ay0, ax1, ay1)) = self.bounds() else {
            return false;
        };
        ax0 <= max_x && ax1 >= min_x && ay0 <= max_y && ay1 >= min_y
    }

    pub fn contains_point(&self, x: f32, y: f32) -> bool {
        if !x.is_finite() || !y.is_finite() {
            return false;
        }
        match self {
            Self::Rect {
                min_x,
                min_y,
                max_x,
                max_y,
            } => {
                let Some((x0, y0, x1, y1)) = self.bounds() else {
                    let _ = (min_x, min_y, max_x, max_y);
                    return false;
                };
                x >= x0 && x <= x1 && y >= y0 && y <= y1
            }
            Self::Polygon { points } => point_in_polygon(x, y, points),
            Self::Brush { points, radius } => {
                if points.is_empty() || !radius.is_finite() {
                    return false;
                }
                let r = radius.clamp(MIN_BRUSH_RADIUS, MAX_BRUSH_RADIUS);
                let r_sq = r * r;
                if points.len() == 1 {
                    let dx = x - points[0][0];
                    let dy = y - points[0][1];
                    return dx * dx + dy * dy <= r_sq;
                }
                points.windows(2).any(|seg| {
                    dist_sq_point_to_segment(x, y, seg[0][0], seg[0][1], seg[1][0], seg[1][1])
                        <= r_sq
                })
            }
        }
    }

    fn sanitize(&self) -> Option<Self> {
        match self {
            Self::Rect {
                min_x,
                min_y,
                max_x,
                max_y,
            } => {
                if !min_x.is_finite()
                    || !min_y.is_finite()
                    || !max_x.is_finite()
                    || !max_y.is_finite()
                {
                    return None;
                }
                let (x0, x1) = (min_x.min(*max_x), min_x.max(*max_x));
                let (y0, y1) = (min_y.min(*max_y), min_y.max(*max_y));
                if (x1 - x0).abs() <= f32::EPSILON && (y1 - y0).abs() <= f32::EPSILON {
                    return None;
                }
                Some(Self::Rect {
                    min_x: x0,
                    min_y: y0,
                    max_x: x1,
                    max_y: y1,
                })
            }
            Self::Polygon { points } => {
                let mut clean: Vec<[f32; 2]> = points
                    .iter()
                    .copied()
                    .filter(|p| p[0].is_finite() && p[1].is_finite())
                    .take(MAX_POLYGON_POINTS)
                    .collect();
                if clean.len() >= 2 && clean.first() == clean.last() {
                    clean.pop();
                }
                if clean.len() < 3 {
                    return None;
                }
                Some(Self::Polygon { points: clean })
            }
            Self::Brush { points, radius } => {
                if !radius.is_finite() {
                    return None;
                }
                let r = radius.clamp(MIN_BRUSH_RADIUS, MAX_BRUSH_RADIUS);
                let min_step = (r * 0.12).clamp(2.0, 16.0);
                let min_step_sq = min_step * min_step;
                let finite: Vec<[f32; 2]> = points
                    .iter()
                    .copied()
                    .filter(|p| p[0].is_finite() && p[1].is_finite())
                    .collect();
                if finite.is_empty() {
                    return None;
                }
                let mut clean = Vec::with_capacity(finite.len().min(MAX_BRUSH_POINTS));
                clean.push(finite[0]);
                for &pt in &finite[1..] {
                    if clean.len() >= MAX_BRUSH_POINTS {
                        break;
                    }
                    let last = *clean.last().unwrap();
                    let dx = pt[0] - last[0];
                    let dy = pt[1] - last[1];
                    if dx * dx + dy * dy >= min_step_sq {
                        clean.push(pt);
                    }
                }
                if let Some(&last_raw) = finite.last() {
                    let last_clean = *clean.last().unwrap();
                    let dx = last_raw[0] - last_clean[0];
                    let dy = last_raw[1] - last_clean[1];
                    if dx * dx + dy * dy > 1e-4 {
                        if clean.len() >= MAX_BRUSH_POINTS {
                            if let Some(slot) = clean.last_mut() {
                                *slot = last_raw;
                            }
                        } else {
                            clean.push(last_raw);
                        }
                    }
                }
                Some(Self::Brush {
                    points: clean,
                    radius: r,
                })
            }
        }
    }
}

pub fn point_in_polygon(x: f32, y: f32, points: &[[f32; 2]]) -> bool {
    if points.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = points.len() - 1;
    for i in 0..points.len() {
        let (xi, yi) = (points[i][0], points[i][1]);
        let (xj, yj) = (points[j][0], points[j][1]);
        if !xi.is_finite() || !yi.is_finite() || !xj.is_finite() || !yj.is_finite() {
            j = i;
            continue;
        }
        let intersects = ((yi > y) != (yj > y))
            && (x < (xj - xi) * (y - yi) / ((yj - yi) + 0.0) + xi);
        if intersects {
            inside = !inside;
        }
        j = i;
    }
    inside
}

pub fn dist_sq_point_to_segment(
    px: f32,
    py: f32,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
) -> f32 {
    let abx = bx - ax;
    let aby = by - ay;
    let len_sq = abx * abx + aby * aby;
    if len_sq <= 1e-8 {
        let dx = px - ax;
        let dy = py - ay;
        return dx * dx + dy * dy;
    }
    let t = (((px - ax) * abx + (py - ay) * aby) / len_sq).clamp(0.0, 1.0);
    let cx = ax + t * abx;
    let cy = ay + t * aby;
    let dx = px - cx;
    let dy = py - cy;
    dx * dx + dy * dy
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FogOp {
    pub mode: FogMode,
    pub shape: FogShape,
}

fn default_fog_hidden() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneFogOfWar {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_fog_hidden")]
    pub default_hidden: bool,
    #[serde(default)]
    pub ops: Vec<FogOp>,
}

impl Default for SceneFogOfWar {
    fn default() -> Self {
        Self {
            enabled: false,
            default_hidden: true,
            ops: Vec::new(),
        }
    }
}

impl SceneFogOfWar {
    /// Returns whether `(x, y)` in world space is revealed (always `true` when fog is disabled).
    pub fn is_point_revealed(&self, x: f32, y: f32) -> bool {
        if !self.enabled {
            return true;
        }
        for op in self.ops.iter().rev() {
            if op.shape.contains_point(x, y) {
                return op.mode == FogMode::Reveal;
            }
        }
        !self.default_hidden
    }

    pub fn sanitize(&self) -> Self {
        let mut ops: Vec<FogOp> = self
            .ops
            .iter()
            .filter_map(|op| {
                op.shape.sanitize().map(|shape| FogOp {
                    mode: op.mode,
                    shape,
                })
            })
            .collect();
        if ops.len() > MAX_FOG_OPS {
            let drain = ops.len() - MAX_FOG_OPS;
            ops.drain(0..drain);
        }
        Self {
            enabled: self.enabled,
            default_hidden: self.default_hidden,
            ops,
        }
    }

    pub fn hide_all(&mut self) {
        self.enabled = true;
        self.default_hidden = true;
        self.ops.clear();
    }

    pub fn reveal_all(&mut self) {
        self.default_hidden = false;
        self.ops.clear();
    }

    pub fn push_op(&mut self, op: FogOp) {
        if let Some(shape) = op.shape.sanitize() {
            self.ops.push(FogOp {
                mode: op.mode,
                shape,
            });
            if self.ops.len() > MAX_FOG_OPS {
                let drain = self.ops.len() - MAX_FOG_OPS;
                self.ops.drain(0..drain);
            }
        }
    }

    pub fn undo(&mut self) -> bool {
        self.ops.pop().is_some()
    }

    /// Deterministic FNV-1a 64-bit hash over fog visibility state and quantized geometry.
    pub fn cache_hash(&self) -> u64 {
        let mut hash: u64 = 0xcbf29ce484222325;
        let feed_byte = |h: &mut u64, b: u8| {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x100000001b3);
        };
        let feed_i64 = |h: &mut u64, v: i64| {
            for b in v.to_le_bytes() {
                feed_byte(h, b);
            }
        };
        let feed_f32 = |h: &mut u64, v: f32| {
            let q = if v.is_finite() {
                (v * 100.0).round() as i64
            } else {
                0
            };
            feed_i64(h, q);
        };

        feed_byte(&mut hash, u8::from(self.enabled));
        feed_byte(&mut hash, u8::from(self.default_hidden));
        feed_i64(&mut hash, self.ops.len() as i64);
        for op in &self.ops {
            feed_byte(
                &mut hash,
                match op.mode {
                    FogMode::Reveal => 1,
                    FogMode::Hide => 2,
                },
            );
            match &op.shape {
                FogShape::Rect {
                    min_x,
                    min_y,
                    max_x,
                    max_y,
                } => {
                    feed_byte(&mut hash, 10);
                    feed_f32(&mut hash, *min_x);
                    feed_f32(&mut hash, *min_y);
                    feed_f32(&mut hash, *max_x);
                    feed_f32(&mut hash, *max_y);
                }
                FogShape::Polygon { points } => {
                    feed_byte(&mut hash, 20);
                    feed_i64(&mut hash, points.len() as i64);
                    for p in points {
                        feed_f32(&mut hash, p[0]);
                        feed_f32(&mut hash, p[1]);
                    }
                }
                FogShape::Brush { points, radius } => {
                    feed_byte(&mut hash, 30);
                    feed_f32(&mut hash, *radius);
                    feed_i64(&mut hash, points.len() as i64);
                    for p in points {
                        feed_f32(&mut hash, p[0]);
                        feed_f32(&mut hash, p[1]);
                    }
                }
            }
        }
        hash
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fog_shapes_reverse_order_and_bulk_ops_work() {
        let mut fog = SceneFogOfWar::default();
        assert!(!fog.enabled);
        assert!(fog.default_hidden);
        assert!(fog.is_point_revealed(10.0, 10.0)); // disabled -> always revealed

        fog.enabled = true;
        assert!(!fog.is_point_revealed(10.0, 10.0));

        // Reveal rect, then hide inner rect.
        fog.push_op(FogOp {
            mode: FogMode::Reveal,
            shape: FogShape::Rect {
                min_x: 100.0,
                min_y: 100.0,
                max_x: 0.0,
                max_y: 0.0,
            },
        });
        assert!(fog.is_point_revealed(50.0, 50.0));
        assert!(!fog.is_point_revealed(150.0, 50.0));

        fog.push_op(FogOp {
            mode: FogMode::Hide,
            shape: FogShape::Rect {
                min_x: 40.0,
                min_y: 40.0,
                max_x: 60.0,
                max_y: 60.0,
            },
        });
        assert!(!fog.is_point_revealed(50.0, 50.0));
        assert!(fog.is_point_revealed(20.0, 20.0));

        // Undo removes inner hide op.
        assert!(fog.undo());
        assert!(fog.is_point_revealed(50.0, 50.0));

        // Polygon reveal (triangle).
        let h_before = fog.cache_hash();
        fog.push_op(FogOp {
            mode: FogMode::Reveal,
            shape: FogShape::Polygon {
                points: vec![[200.0, 0.0], [300.0, 0.0], [250.0, 100.0]],
            },
        });
        assert_ne!(fog.cache_hash(), h_before);
        assert!(fog.is_point_revealed(250.0, 25.0));
        assert!(!fog.is_point_revealed(205.0, 90.0));

        // Brush single dab and multi-segment stroke.
        fog.push_op(FogOp {
            mode: FogMode::Reveal,
            shape: FogShape::Brush {
                points: vec![[400.0, 400.0]],
                radius: 20.0,
            },
        });
        assert!(fog.is_point_revealed(415.0, 400.0));
        assert!(!fog.is_point_revealed(425.0, 400.0));

        fog.push_op(FogOp {
            mode: FogMode::Reveal,
            shape: FogShape::Brush {
                points: vec![[500.0, 500.0], [600.0, 500.0]],
                radius: 15.0,
            },
        });
        assert!(fog.is_point_revealed(550.0, 512.0));
        assert!(!fog.is_point_revealed(550.0, 520.0));

        // Bounding-box intersection.
        assert!(fog.ops.last().unwrap().shape.intersects_rect(540.0, 480.0, 560.0, 520.0));
        assert!(!fog.ops.last().unwrap().shape.intersects_rect(0.0, 0.0, 10.0, 10.0));

        fog.reveal_all();
        assert!(fog.ops.is_empty());
        assert!(!fog.default_hidden);
        assert!(fog.is_point_revealed(9999.0, 9999.0));

        fog.hide_all();
        assert!(fog.enabled);
        assert!(fog.default_hidden);
        assert!(fog.ops.is_empty());
        assert!(!fog.is_point_revealed(9999.0, 9999.0));
    }

    #[test]
    fn fog_sanitize_drops_invalid_decimates_and_caps() {
        let mut brush_pts = Vec::new();
        for i in 0..(MAX_BRUSH_POINTS + 50) {
            brush_pts.push([i as f32 * 50.0, 0.0]);
        }
        // Add non-finite and tightly clustered points.
        brush_pts.insert(0, [f32::NAN, 0.0]);
        brush_pts.insert(2, [50.1, 0.1]);

        let raw = SceneFogOfWar {
            enabled: true,
            default_hidden: true,
            ops: vec![
                FogOp {
                    mode: FogMode::Reveal,
                    shape: FogShape::Rect {
                        min_x: f32::INFINITY,
                        min_y: 0.0,
                        max_x: 10.0,
                        max_y: 10.0,
                    },
                },
                FogOp {
                    mode: FogMode::Reveal,
                    shape: FogShape::Polygon {
                        points: vec![[0.0, 0.0], [10.0, 0.0]], // too few
                    },
                },
                FogOp {
                    mode: FogMode::Reveal,
                    shape: FogShape::Brush {
                        points: brush_pts,
                        radius: 9999.0, // clamped to MAX_BRUSH_RADIUS
                    },
                },
                FogOp {
                    mode: FogMode::Hide,
                    shape: FogShape::Brush {
                        points: vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0], [30.0, 0.0]],
                        radius: 1.0, // clamped to MIN_BRUSH_RADIUS
                    },
                },
            ],
        };
        let clean = raw.sanitize();
        assert_eq!(clean.ops.len(), 2);
        match &clean.ops[0].shape {
            FogShape::Brush { points, radius } => {
                assert_eq!(*radius, MAX_BRUSH_RADIUS);
                assert!(points.len() <= MAX_BRUSH_POINTS);
                assert!(points.iter().all(|p| p[0].is_finite() && p[1].is_finite()));
            }
            other => panic!("expected brush, got {other:?}"),
        }
        match &clean.ops[1].shape {
            FogShape::Brush { points, radius } => {
                assert_eq!(*radius, MIN_BRUSH_RADIUS);
                // [0,0], [2,0] kept (>= 2.0 step), [1,0] dropped, [30,0] kept.
                assert_eq!(points.len(), 3);
                assert_eq!(points.last().copied(), Some([30.0, 0.0]));
            }
            other => panic!("expected brush, got {other:?}"),
        }

        // Cap total ops to MAX_FOG_OPS keeping newest.
        let mut many = SceneFogOfWar {
            enabled: true,
            default_hidden: true,
            ops: Vec::new(),
        };
        for i in 0..(MAX_FOG_OPS + 10) {
            many.push_op(FogOp {
                mode: FogMode::Reveal,
                shape: FogShape::Rect {
                    min_x: i as f32,
                    min_y: 0.0,
                    max_x: i as f32 + 10.0,
                    max_y: 10.0,
                },
            });
        }
        assert_eq!(many.ops.len(), MAX_FOG_OPS);
        assert!(matches!(
            many.ops[0].shape,
            FogShape::Rect { min_x, .. } if (min_x - 10.0).abs() < 1e-4
        ));
    }
}
