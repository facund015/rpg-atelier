use crate::fog::dist_sq_point_to_segment;
use serde::{Deserialize, Serialize};

pub const MAX_SCENE_TEMPLATES: usize = 128;
pub const MAX_SCENE_DRAWINGS: usize = 512;
pub const MAX_DRAWING_POINTS: usize = 1024;
pub const MIN_STROKE_WIDTH: f32 = 2.0;
pub const MAX_STROKE_WIDTH: f32 = 16.0;
pub const MIN_TEMPLATE_SPAN: f32 = 4.0;
pub const MAX_TEMPLATE_SPAN: f32 = 16_384.0;
pub const DEFAULT_CONE_ANGLE_DEG: f32 = 53.0;
pub const MIN_CONE_ANGLE_DEG: f32 = 15.0;
pub const MAX_CONE_ANGLE_DEG: f32 = 170.0;
pub const MIN_LINE_WIDTH_CELLS: f32 = 0.25;
pub const MAX_LINE_WIDTH_CELLS: f32 = 10.0;
pub const DEFAULT_OVERLAY_COLOR: &str = "#D4A34F";
pub const MAX_OWNER_ID_LEN: usize = 128;

fn default_next_id() -> u64 {
    1
}

/// Normalizes a hex color string to uppercase `#RRGGBB`, falling back to `DEFAULT_OVERLAY_COLOR`.
pub fn normalize_hex_color(raw: &str) -> String {
    let trimmed = raw.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        format!("#{}", hex.to_ascii_uppercase())
    } else {
        String::from(DEFAULT_OVERLAY_COLOR)
    }
}

/// Sanitizes an owner peer ID, defaulting blank strings to `"gm"`.
pub fn sanitize_owner_id(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        String::from("gm")
    } else {
        trimmed.chars().take(MAX_OWNER_ID_LEN).collect()
    }
}

/// Decimates freehand stroke points in world space while preserving the final finite point.
pub fn decimate_stroke_points(points: &[[f32; 2]], width: f32) -> Vec<[f32; 2]> {
    let w = if width.is_finite() {
        width.clamp(MIN_STROKE_WIDTH, MAX_STROKE_WIDTH)
    } else {
        MIN_STROKE_WIDTH
    };
    let min_step = (w * 0.6).clamp(2.0, 12.0);
    let min_step_sq = min_step * min_step;
    let finite: Vec<[f32; 2]> = points
        .iter()
        .copied()
        .filter(|p| p[0].is_finite() && p[1].is_finite())
        .collect();
    if finite.is_empty() {
        return Vec::new();
    }
    let mut clean = Vec::with_capacity(finite.len().min(MAX_DRAWING_POINTS));
    clean.push(finite[0]);
    for &pt in &finite[1..] {
        if clean.len() >= MAX_DRAWING_POINTS {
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
            if clean.len() >= MAX_DRAWING_POINTS {
                if let Some(slot) = clean.last_mut() {
                    *slot = last_raw;
                }
            } else {
                clean.push(last_raw);
            }
        }
    }
    clean
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AoeShape {
    Circle {
        origin: [f32; 2],
        radius: f32,
    },
    Cone {
        origin: [f32; 2],
        target: [f32; 2],
        angle_deg: f32,
    },
    Line {
        origin: [f32; 2],
        target: [f32; 2],
        width: f32,
    },
    Square {
        min_x: f32,
        min_y: f32,
        max_x: f32,
        max_y: f32,
    },
}

impl AoeShape {
    pub fn sanitize(&self) -> Option<Self> {
        match self {
            Self::Circle { origin, radius } => {
                if !origin[0].is_finite() || !origin[1].is_finite() || !radius.is_finite() {
                    return None;
                }
                if *radius < MIN_TEMPLATE_SPAN {
                    return None;
                }
                Some(Self::Circle {
                    origin: *origin,
                    radius: radius.clamp(MIN_TEMPLATE_SPAN, MAX_TEMPLATE_SPAN),
                })
            }
            Self::Cone {
                origin,
                target,
                angle_deg,
            } => {
                if !origin[0].is_finite()
                    || !origin[1].is_finite()
                    || !target[0].is_finite()
                    || !target[1].is_finite()
                    || !angle_deg.is_finite()
                {
                    return None;
                }
                let dx = target[0] - origin[0];
                let dy = target[1] - origin[1];
                let len = (dx * dx + dy * dy).sqrt();
                if len < MIN_TEMPLATE_SPAN {
                    return None;
                }
                let clamped_len = len.clamp(MIN_TEMPLATE_SPAN, MAX_TEMPLATE_SPAN);
                let scale = clamped_len / len;
                Some(Self::Cone {
                    origin: *origin,
                    target: [origin[0] + dx * scale, origin[1] + dy * scale],
                    angle_deg: angle_deg.clamp(MIN_CONE_ANGLE_DEG, MAX_CONE_ANGLE_DEG),
                })
            }
            Self::Line {
                origin,
                target,
                width,
            } => {
                if !origin[0].is_finite()
                    || !origin[1].is_finite()
                    || !target[0].is_finite()
                    || !target[1].is_finite()
                    || !width.is_finite()
                {
                    return None;
                }
                let dx = target[0] - origin[0];
                let dy = target[1] - origin[1];
                let len = (dx * dx + dy * dy).sqrt();
                if len < MIN_TEMPLATE_SPAN {
                    return None;
                }
                let clamped_len = len.clamp(MIN_TEMPLATE_SPAN, MAX_TEMPLATE_SPAN);
                let scale = clamped_len / len;
                Some(Self::Line {
                    origin: *origin,
                    target: [origin[0] + dx * scale, origin[1] + dy * scale],
                    width: width.clamp(MIN_TEMPLATE_SPAN, MAX_TEMPLATE_SPAN),
                })
            }
            Self::Square {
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
                let x0 = min_x.min(*max_x);
                let y0 = min_y.min(*max_y);
                let w = (max_x - min_x).abs();
                let h = (max_y - min_y).abs();
                let side = w.max(h);
                if side < MIN_TEMPLATE_SPAN {
                    return None;
                }
                let clamped_side = side.clamp(MIN_TEMPLATE_SPAN, MAX_TEMPLATE_SPAN);
                Some(Self::Square {
                    min_x: x0,
                    min_y: y0,
                    max_x: x0 + clamped_side,
                    max_y: y0 + clamped_side,
                })
            }
        }
    }

    pub fn translate(&mut self, dx: f32, dy: f32) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        match self {
            Self::Circle { origin, .. } => {
                origin[0] += dx;
                origin[1] += dy;
            }
            Self::Cone { origin, target, .. } | Self::Line { origin, target, .. } => {
                origin[0] += dx;
                origin[1] += dy;
                target[0] += dx;
                target[1] += dy;
            }
            Self::Square {
                min_x,
                min_y,
                max_x,
                max_y,
            } => {
                *min_x += dx;
                *min_y += dy;
                *max_x += dx;
                *max_y += dy;
            }
        }
    }

    pub fn origin(&self) -> [f32; 2] {
        match self {
            Self::Circle { origin, .. }
            | Self::Cone { origin, .. }
            | Self::Line { origin, .. } => *origin,
            Self::Square { min_x, min_y, .. } => [*min_x, *min_y],
        }
    }

    pub fn primary_world_span(&self) -> f32 {
        match self {
            Self::Circle { radius, .. } => *radius,
            Self::Cone { origin, target, .. } | Self::Line { origin, target, .. } => {
                let dx = target[0] - origin[0];
                let dy = target[1] - origin[1];
                (dx * dx + dy * dy).sqrt()
            }
            Self::Square { min_x, max_x, .. } => (max_x - min_x).abs(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AoeTemplate {
    pub id: u64,
    pub owner_peer_id: String,
    pub color: String,
    pub shape: AoeShape,
}

impl AoeTemplate {
    fn sanitize(&self) -> Option<Self> {
        let shape = self.shape.sanitize()?;
        Some(Self {
            id: self.id,
            owner_peer_id: sanitize_owner_id(&self.owner_peer_id),
            color: normalize_hex_color(&self.color),
            shape,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FreehandStroke {
    pub id: u64,
    pub owner_peer_id: String,
    pub color: String,
    pub width: f32,
    pub points: Vec<[f32; 2]>,
}

impl FreehandStroke {
    fn sanitize(&self) -> Option<Self> {
        if !self.width.is_finite() {
            return None;
        }
        let width = self.width.clamp(MIN_STROKE_WIDTH, MAX_STROKE_WIDTH);
        let points = decimate_stroke_points(&self.points, width);
        if points.is_empty() {
            return None;
        }
        Some(Self {
            id: self.id,
            owner_peer_id: sanitize_owner_id(&self.owner_peer_id),
            color: normalize_hex_color(&self.color),
            width,
            points,
        })
    }
}

pub fn hit_test_template(tpl: &AoeTemplate, x: f32, y: f32) -> bool {
    if !x.is_finite() || !y.is_finite() {
        return false;
    }
    match &tpl.shape {
        AoeShape::Circle { origin, radius } => {
            let dx = x - origin[0];
            let dy = y - origin[1];
            dx * dx + dy * dy <= radius * radius
        }
        AoeShape::Cone {
            origin,
            target,
            angle_deg,
        } => {
            let ax = target[0] - origin[0];
            let ay = target[1] - origin[1];
            let len_sq = ax * ax + ay * ay;
            if len_sq <= f32::EPSILON {
                return false;
            }
            let px = x - origin[0];
            let py = y - origin[1];
            let p_sq = px * px + py * py;
            if p_sq > len_sq {
                return false;
            }
            if p_sq <= 1e-4 {
                return true;
            }
            let cos_half = (angle_deg.clamp(MIN_CONE_ANGLE_DEG, MAX_CONE_ANGLE_DEG) * 0.5)
                .to_radians()
                .cos();
            let dot = ax * px + ay * py;
            let denom = len_sq.sqrt() * p_sq.sqrt();
            dot / denom >= cos_half
        }
        AoeShape::Line {
            origin,
            target,
            width,
        } => {
            let half_w = width.max(MIN_TEMPLATE_SPAN) * 0.5;
            dist_sq_point_to_segment(x, y, origin[0], origin[1], target[0], target[1])
                <= half_w * half_w
        }
        AoeShape::Square {
            min_x,
            min_y,
            max_x,
            max_y,
        } => x >= *min_x && x <= *max_x && y >= *min_y && y <= *max_y,
    }
}

pub fn hit_test_stroke(stroke: &FreehandStroke, x: f32, y: f32, extra_tolerance: f32) -> bool {
    if !x.is_finite() || !y.is_finite() || stroke.points.is_empty() {
        return false;
    }
    let radius = stroke.width.max(MIN_STROKE_WIDTH) * 0.5 + extra_tolerance.max(0.0);
    let r_sq = radius * radius;
    if stroke.points.len() == 1 {
        let dx = x - stroke.points[0][0];
        let dy = y - stroke.points[0][1];
        return dx * dx + dy * dy <= r_sq;
    }
    stroke.points.windows(2).any(|seg| {
        dist_sq_point_to_segment(x, y, seg[0][0], seg[0][1], seg[1][0], seg[1][1]) <= r_sq
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneOverlays {
    #[serde(default = "default_next_id")]
    pub next_id: u64,
    #[serde(default)]
    pub templates: Vec<AoeTemplate>,
    #[serde(default)]
    pub drawings: Vec<FreehandStroke>,
}

impl Default for SceneOverlays {
    fn default() -> Self {
        Self {
            next_id: 1,
            templates: Vec::new(),
            drawings: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SceneOverlayOp {
    AddTemplate {
        shape: AoeShape,
        color: String,
    },
    UpdateTemplate {
        id: u64,
        shape: AoeShape,
        color: String,
    },
    MoveTemplate {
        id: u64,
        dx: f32,
        dy: f32,
    },
    DeleteTemplate {
        id: u64,
    },
    ClearTemplates {
        all: bool,
    },
    AddDrawing {
        color: String,
        width: f32,
        points: Vec<[f32; 2]>,
    },
    DeleteDrawing {
        id: u64,
    },
    ClearDrawings {
        all: bool,
    },
}

impl SceneOverlays {
    pub fn is_empty(&self) -> bool {
        self.templates.is_empty() && self.drawings.is_empty()
    }

    fn alloc_id(&mut self) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id.saturating_add(1);
        id
    }

    pub fn sanitize(&self) -> Self {
        let mut next_id = self.next_id.max(1);
        let mut seen = std::collections::HashSet::new();

        let mut templates = Vec::with_capacity(self.templates.len().min(MAX_SCENE_TEMPLATES));
        for raw in &self.templates {
            if templates.len() >= MAX_SCENE_TEMPLATES {
                break;
            }
            let Some(mut clean) = raw.sanitize() else {
                continue;
            };
            if clean.id == 0 || !seen.insert(clean.id) {
                while seen.contains(&next_id) || next_id == 0 {
                    next_id = next_id.saturating_add(1);
                }
                clean.id = next_id;
                seen.insert(clean.id);
            }
            if clean.id >= next_id {
                next_id = clean.id.saturating_add(1);
            }
            templates.push(clean);
        }

        let mut drawings = Vec::with_capacity(self.drawings.len().min(MAX_SCENE_DRAWINGS));
        for raw in &self.drawings {
            if drawings.len() >= MAX_SCENE_DRAWINGS {
                break;
            }
            let Some(mut clean) = raw.sanitize() else {
                continue;
            };
            if clean.id == 0 || !seen.insert(clean.id) {
                while seen.contains(&next_id) || next_id == 0 {
                    next_id = next_id.saturating_add(1);
                }
                clean.id = next_id;
                seen.insert(clean.id);
            }
            if clean.id >= next_id {
                next_id = clean.id.saturating_add(1);
            }
            drawings.push(clean);
        }

        Self {
            next_id,
            templates,
            drawings,
        }
    }

    /// Applies an atomic overlay operation with ownership enforcement.
    /// Returns `Ok(true)` if state changed, `Ok(false)` if the target was already absent or nothing cleared.
    pub fn apply_op(
        &mut self,
        op: SceneOverlayOp,
        actor_peer_id: &str,
        is_gm_or_co_gm: bool,
    ) -> Result<bool, String> {
        let owner = sanitize_owner_id(actor_peer_id);
        match op {
            SceneOverlayOp::AddTemplate { shape, color } => {
                if self.templates.len() >= MAX_SCENE_TEMPLATES {
                    return Err(format!(
                        "maximum of {MAX_SCENE_TEMPLATES} templates reached on this scene"
                    ));
                }
                let Some(clean_shape) = shape.sanitize() else {
                    return Err(String::from("invalid or degenerate template geometry"));
                };
                let id = self.alloc_id();
                self.templates.push(AoeTemplate {
                    id,
                    owner_peer_id: owner,
                    color: normalize_hex_color(&color),
                    shape: clean_shape,
                });
                Ok(true)
            }
            SceneOverlayOp::UpdateTemplate { id, shape, color } => {
                let Some(tpl) = self.templates.iter_mut().find(|t| t.id == id) else {
                    return Ok(false);
                };
                if !is_gm_or_co_gm && tpl.owner_peer_id != owner {
                    return Err(String::from("you can only edit your own templates"));
                }
                let Some(clean_shape) = shape.sanitize() else {
                    return Err(String::from("invalid or degenerate template geometry"));
                };
                tpl.shape = clean_shape;
                tpl.color = normalize_hex_color(&color);
                Ok(true)
            }
            SceneOverlayOp::MoveTemplate { id, dx, dy } => {
                if !dx.is_finite() || !dy.is_finite() {
                    return Err(String::from("invalid template move offset"));
                }
                let Some(tpl) = self.templates.iter_mut().find(|t| t.id == id) else {
                    return Ok(false);
                };
                if !is_gm_or_co_gm && tpl.owner_peer_id != owner {
                    return Err(String::from("you can only move your own templates"));
                }
                tpl.shape.translate(dx, dy);
                Ok(true)
            }
            SceneOverlayOp::DeleteTemplate { id } => {
                let Some(pos) = self.templates.iter().position(|t| t.id == id) else {
                    return Ok(false);
                };
                if !is_gm_or_co_gm && self.templates[pos].owner_peer_id != owner {
                    return Err(String::from("you can only delete your own templates"));
                }
                self.templates.remove(pos);
                Ok(true)
            }
            SceneOverlayOp::ClearTemplates { all } => {
                if all && !is_gm_or_co_gm {
                    return Err(String::from("only GM or Co-GM can clear all templates"));
                }
                let before = self.templates.len();
                if all {
                    self.templates.clear();
                } else {
                    self.templates.retain(|t| t.owner_peer_id != owner);
                }
                Ok(self.templates.len() != before)
            }
            SceneOverlayOp::AddDrawing {
                color,
                width,
                points,
            } => {
                if self.drawings.len() >= MAX_SCENE_DRAWINGS {
                    return Err(format!(
                        "maximum of {MAX_SCENE_DRAWINGS} drawings reached on this scene"
                    ));
                }
                if !width.is_finite() {
                    return Err(String::from("invalid stroke width"));
                }
                let clean_width = width.clamp(MIN_STROKE_WIDTH, MAX_STROKE_WIDTH);
                let clean_points = decimate_stroke_points(&points, clean_width);
                if clean_points.is_empty() {
                    return Err(String::from("drawing stroke has no valid points"));
                }
                let id = self.alloc_id();
                self.drawings.push(FreehandStroke {
                    id,
                    owner_peer_id: owner,
                    color: normalize_hex_color(&color),
                    width: clean_width,
                    points: clean_points,
                });
                Ok(true)
            }
            SceneOverlayOp::DeleteDrawing { id } => {
                let Some(pos) = self.drawings.iter().position(|d| d.id == id) else {
                    return Ok(false);
                };
                if !is_gm_or_co_gm && self.drawings[pos].owner_peer_id != owner {
                    return Err(String::from("you can only delete your own drawings"));
                }
                self.drawings.remove(pos);
                Ok(true)
            }
            SceneOverlayOp::ClearDrawings { all } => {
                if all && !is_gm_or_co_gm {
                    return Err(String::from("only GM or Co-GM can clear all drawings"));
                }
                let before = self.drawings.len();
                if all {
                    self.drawings.clear();
                } else {
                    self.drawings.retain(|d| d.owner_peer_id != owner);
                }
                Ok(self.drawings.len() != before)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_shapes_colors_decimates_strokes_and_enforces_caps() {
        assert_eq!(normalize_hex_color("#4f8cf5"), "#4F8CF5");
        assert_eq!(normalize_hex_color("e56b6f"), "#E56B6F");
        assert_eq!(normalize_hex_color("not-a-color"), DEFAULT_OVERLAY_COLOR);

        assert!(AoeShape::Circle {
            origin: [f32::NAN, 0.0],
            radius: 50.0,
        }
        .sanitize()
        .is_none());
        assert!(AoeShape::Line {
            origin: [0.0, 0.0],
            target: [1.0, 1.0],
            width: 32.0,
        }
        .sanitize()
        .is_none());
        let sq = AoeShape::Square {
            min_x: 100.0,
            min_y: 80.0,
            max_x: 20.0,
            max_y: 60.0,
        }
        .sanitize()
        .unwrap();
        assert_eq!(
            sq,
            AoeShape::Square {
                min_x: 20.0,
                min_y: 60.0,
                max_x: 100.0,
                max_y: 140.0,
            }
        );

        let decimated = decimate_stroke_points(
            &[
                [0.0, 0.0],
                [0.5, 0.5],
                [f32::INFINITY, 0.0],
                [10.0, 0.0],
                [10.5, 0.2],
                [20.0, 0.0],
                [21.0, 0.0],
            ],
            4.0,
        );
        assert_eq!(decimated.first().copied(), Some([0.0, 0.0]));
        assert_eq!(decimated.last().copied(), Some([21.0, 0.0]));
        assert!(decimated.len() < 6);

        let mut raw = SceneOverlays {
            next_id: 1,
            templates: (0..MAX_SCENE_TEMPLATES + 5)
                .map(|i| AoeTemplate {
                    id: 0,
                    owner_peer_id: String::from("p1"),
                    color: String::from("bad"),
                    shape: AoeShape::Circle {
                        origin: [i as f32, 0.0],
                        radius: 40.0,
                    },
                })
                .collect(),
            drawings: (0..MAX_SCENE_DRAWINGS + 5)
                .map(|i| FreehandStroke {
                    id: 5,
                    owner_peer_id: String::from(" "),
                    color: String::from("#abc123"),
                    width: 99.0,
                    points: vec![[i as f32, 0.0]],
                })
                .collect(),
        };
        raw = raw.sanitize();
        assert_eq!(raw.templates.len(), MAX_SCENE_TEMPLATES);
        assert_eq!(raw.drawings.len(), MAX_SCENE_DRAWINGS);
        assert_eq!(raw.templates[0].color, DEFAULT_OVERLAY_COLOR);
        assert_eq!(raw.drawings[0].owner_peer_id, "gm");
        assert_eq!(raw.drawings[0].width, MAX_STROKE_WIDTH);
        assert_eq!(raw.drawings[0].color, "#ABC123");
        assert!(raw.next_id > (MAX_SCENE_TEMPLATES + MAX_SCENE_DRAWINGS) as u64);
    }

    #[test]
    fn hit_tests_all_template_shapes_and_strokes() {
        let circle = AoeTemplate {
            id: 1,
            owner_peer_id: "gm".into(),
            color: DEFAULT_OVERLAY_COLOR.into(),
            shape: AoeShape::Circle {
                origin: [100.0, 100.0],
                radius: 50.0,
            },
        };
        assert!(hit_test_template(&circle, 120.0, 120.0));
        assert!(!hit_test_template(&circle, 160.0, 100.0));

        let cone = AoeTemplate {
            id: 2,
            owner_peer_id: "gm".into(),
            color: DEFAULT_OVERLAY_COLOR.into(),
            shape: AoeShape::Cone {
                origin: [0.0, 0.0],
                target: [100.0, 0.0],
                angle_deg: 60.0,
            },
        };
        assert!(hit_test_template(&cone, 60.0, 10.0));
        assert!(!hit_test_template(&cone, -10.0, 0.0));
        assert!(!hit_test_template(&cone, 120.0, 0.0));
        assert!(!hit_test_template(&cone, 50.0, 80.0));

        let line = AoeTemplate {
            id: 3,
            owner_peer_id: "gm".into(),
            color: DEFAULT_OVERLAY_COLOR.into(),
            shape: AoeShape::Line {
                origin: [0.0, 0.0],
                target: [100.0, 0.0],
                width: 20.0,
            },
        };
        assert!(hit_test_template(&line, 50.0, 8.0));
        assert!(!hit_test_template(&line, 50.0, 20.0));

        let square = AoeTemplate {
            id: 4,
            owner_peer_id: "gm".into(),
            color: DEFAULT_OVERLAY_COLOR.into(),
            shape: AoeShape::Square {
                min_x: 10.0,
                min_y: 20.0,
                max_x: 60.0,
                max_y: 70.0,
            },
        };
        assert!(hit_test_template(&square, 30.0, 40.0));
        assert!(!hit_test_template(&square, 80.0, 40.0));

        let stroke = FreehandStroke {
            id: 5,
            owner_peer_id: "p1".into(),
            color: "#E56B6F".into(),
            width: 6.0,
            points: vec![[0.0, 0.0], [100.0, 0.0]],
        };
        assert!(hit_test_stroke(&stroke, 50.0, 4.0, 2.0));
        assert!(!hit_test_stroke(&stroke, 50.0, 20.0, 2.0));
    }

    #[test]
    fn apply_op_enforces_ownership_and_gm_co_gm_permissions() {
        let mut overlays = SceneOverlays::default();
        assert!(overlays
            .apply_op(
                SceneOverlayOp::AddTemplate {
                    shape: AoeShape::Circle {
                        origin: [10.0, 10.0],
                        radius: 40.0,
                    },
                    color: "#4f8cf5".into(),
                },
                "peer-a",
                false,
            )
            .unwrap());
        assert!(overlays
            .apply_op(
                SceneOverlayOp::AddDrawing {
                    color: "#e56b6f".into(),
                    width: 4.0,
                    points: vec![[0.0, 0.0], [40.0, 40.0]],
                },
                "peer-b",
                false,
            )
            .unwrap());
        let tpl_id = overlays.templates[0].id;
        let drw_id = overlays.drawings[0].id;
        assert_ne!(tpl_id, drw_id);

        // Cross-player mutations and ClearAll fail.
        assert!(overlays
            .apply_op(
                SceneOverlayOp::UpdateTemplate {
                    id: tpl_id,
                    shape: AoeShape::Circle {
                        origin: [10.0, 10.0],
                        radius: 60.0,
                    },
                    color: "#e56b6f".into(),
                },
                "peer-b",
                false,
            )
            .is_err());
        assert!(overlays
            .apply_op(
                SceneOverlayOp::MoveTemplate {
                    id: tpl_id,
                    dx: 10.0,
                    dy: 0.0,
                },
                "peer-b",
                false,
            )
            .is_err());
        assert!(overlays
            .apply_op(SceneOverlayOp::DeleteTemplate { id: tpl_id }, "peer-b", false)
            .is_err());
        assert!(overlays
            .apply_op(SceneOverlayOp::DeleteDrawing { id: drw_id }, "peer-a", false)
            .is_err());
        assert!(overlays
            .apply_op(SceneOverlayOp::ClearTemplates { all: true }, "peer-a", false)
            .is_err());
        assert!(overlays
            .apply_op(SceneOverlayOp::ClearDrawings { all: true }, "peer-b", false)
            .is_err());

        // Owner can edit and move own template; GM/Co-GM can edit any and clear all.
        assert!(overlays
            .apply_op(
                SceneOverlayOp::UpdateTemplate {
                    id: tpl_id,
                    shape: AoeShape::Circle {
                        origin: [10.0, 10.0],
                        radius: 64.0,
                    },
                    color: "#48b884".into(),
                },
                "peer-a",
                false,
            )
            .unwrap());
        assert_eq!(overlays.templates[0].color, "#48B884");
        assert!(overlays
            .apply_op(
                SceneOverlayOp::UpdateTemplate {
                    id: tpl_id,
                    shape: AoeShape::Circle {
                        origin: [10.0, 10.0],
                        radius: 80.0,
                    },
                    color: "#9b7bea".into(),
                },
                "co-gm",
                true,
            )
            .unwrap());
        assert_eq!(overlays.templates[0].color, "#9B7BEA");
        assert!(overlays
            .apply_op(
                SceneOverlayOp::MoveTemplate {
                    id: tpl_id,
                    dx: 25.0,
                    dy: -5.0,
                },
                "peer-a",
                false,
            )
            .unwrap());
        assert_eq!(overlays.templates[0].shape.origin(), [35.0, 5.0]);

        assert!(overlays
            .apply_op(SceneOverlayOp::ClearDrawings { all: false }, "peer-a", false)
            .unwrap()
            == false);
        assert_eq!(overlays.drawings.len(), 1);

        assert!(overlays
            .apply_op(SceneOverlayOp::ClearDrawings { all: true }, "co-gm", true)
            .unwrap());
        assert!(overlays.drawings.is_empty());
        assert!(overlays
            .apply_op(SceneOverlayOp::DeleteTemplate { id: tpl_id }, "gm", true)
            .unwrap());
        assert!(overlays.is_empty());
    }
}
