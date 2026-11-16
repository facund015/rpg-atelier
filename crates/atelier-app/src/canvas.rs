use crate::theme;
use atelier_core::campaign::{AssetRecord, SceneRecord, TokenRecord};
use atelier_core::grid::{measure_distance, snap_to_cell_center, GridKind};
use eframe::egui::{self, Color32, ColorImage, FontId, Pos2, Rect, Rounding, Sense, Stroke, TextureHandle, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CanvasTool {
    #[default]
    Select,
    Ruler,
}

#[derive(Debug, Clone, Copy)]
pub struct Camera2D {
    /// World coordinate currently displayed at the center of the canvas viewport.
    pub center: Vec2,
    pub zoom: f32,
}

impl Default for Camera2D {
    fn default() -> Self {
        Self {
            center: Vec2::ZERO,
            zoom: 1.0,
        }
    }
}

impl Camera2D {
    pub fn world_to_screen(&self, world: Pos2, viewport_rect: Rect) -> Pos2 {
        let vp_center = viewport_rect.center();
        Pos2::new(
            vp_center.x + (world.x - self.center.x) * self.zoom,
            vp_center.y + (world.y - self.center.y) * self.zoom,
        )
    }

    pub fn screen_to_world(&self, screen: Pos2, viewport_rect: Rect) -> Pos2 {
        let vp_center = viewport_rect.center();
        Pos2::new(
            self.center.x + (screen.x - vp_center.x) / self.zoom,
            self.center.y + (screen.y - vp_center.y) / self.zoom,
        )
    }

    pub fn zoom_at(&mut self, screen_pos: Pos2, viewport_rect: Rect, factor: f32) {
        let before = self.screen_to_world(screen_pos, viewport_rect);
        self.zoom = (self.zoom * factor).clamp(0.15, 6.0);
        let after = self.screen_to_world(screen_pos, viewport_rect);
        self.center += before.to_vec2() - after.to_vec2();
    }

    pub fn reset(&mut self, map_size: Option<[u32; 2]>) {
        self.zoom = 1.0;
        self.center = match map_size {
            Some([w, h]) => Vec2::new(w as f32 * 0.5, h as f32 * 0.5),
            None => Vec2::ZERO,
        };
    }
}

pub struct CachedMapTexture {
    pub hash: String,
    pub texture: TextureHandle,
    pub size: [u32; 2],
}

pub struct CanvasState {
    pub camera: Camera2D,
    pub tool: CanvasTool,
    pub snap_to_grid: bool,
    pub selected_token_id: Option<i64>,
    pub dragging_token_id: Option<i64>,
    pub ruler_start: Option<Pos2>,
    pub ruler_end: Option<Pos2>,
    pub map_texture: Option<CachedMapTexture>,
}

impl Default for CanvasState {
    fn default() -> Self {
        Self {
            camera: Camera2D::default(),
            tool: CanvasTool::Select,
            snap_to_grid: true,
            selected_token_id: None,
            dragging_token_id: None,
            ruler_start: None,
            ruler_end: None,
            map_texture: None,
        }
    }
}

pub enum CanvasAction {
    TokenMoved { token_id: i64, x: f32, y: f32 },
}

impl CanvasState {
    pub fn ensure_map_texture(
        &mut self,
        ctx: &egui::Context,
        asset: Option<&AssetRecord>,
    ) -> Result<(), String> {
        let Some(asset) = asset else {
            self.map_texture = None;
            return Ok(());
        };
        if self
            .map_texture
            .as_ref()
            .is_some_and(|cached| cached.hash == asset.hash)
        {
            return Ok(());
        }

        let decoded = image::load_from_memory(&asset.data).map_err(|e| e.to_string())?;
        let rgba = decoded.to_rgba8();
        let px_w = rgba.width();
        let px_h = rgba.height();
        let size = [px_w as usize, px_h as usize];
        let color_image = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
        let texture = ctx.load_texture(
            format!("battlemap_{}", asset.hash),
            color_image,
            egui::TextureOptions::LINEAR,
        );
        self.map_texture = Some(CachedMapTexture {
            hash: asset.hash.clone(),
            texture,
            size: [px_w, px_h],
        });
        Ok(())
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        scene: &SceneRecord,
        tokens: &mut [TokenRecord],
    ) -> Vec<CanvasAction> {
        let mut actions = Vec::new();
        let available = ui.available_size();
        let (rect, response) = ui.allocate_exact_size(available, Sense::click_and_drag());
        let painter = ui.painter_at(rect);

        painter.rect_filled(rect, 0.0, theme::BG_CANVAS);

        // Cursor-centered zoom.
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.01 {
                if let Some(pointer) = response.hover_pos() {
                    let factor = (1.0 + scroll * 0.0018).clamp(0.8, 1.25);
                    self.camera.zoom_at(pointer, rect, factor);
                }
            }
        }

        // Middle or right drag (or Space + primary drag) pans the camera.
        let space_held = ui.input(|i| i.key_down(egui::Key::Space));
        if response.dragged_by(egui::PointerButton::Middle)
            || response.dragged_by(egui::PointerButton::Secondary)
            || (space_held && response.dragged_by(egui::PointerButton::Primary))
        {
            self.camera.center -= response.drag_delta() / self.camera.zoom;
        }

        // Draw battlemap image.
        if let Some(map) = &self.map_texture {
            let min = self.camera.world_to_screen(Pos2::ZERO, rect);
            let max = self.camera.world_to_screen(
                Pos2::new(map.size[0] as f32, map.size[1] as f32),
                rect,
            );
            painter.image(
                map.texture.id(),
                Rect::from_min_max(min, max),
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }

        draw_grid(&painter, rect, &self.camera, scene);

        // Primary pointer interactions (Select/Drag token or Ruler).
        let primary_down = ui.input(|i| i.pointer.primary_down());
        if self.tool != CanvasTool::Ruler || space_held {
            self.clear_ruler();
        }
        if !space_held {
            match self.tool {
                CanvasTool::Select => {
                    self.handle_token_input(
                        &response,
                        rect,
                        scene,
                        tokens,
                        &mut actions,
                    );
                }
                CanvasTool::Ruler => {
                    let pointer_world = response
                        .interact_pointer_pos()
                        .map(|pos| self.camera.screen_to_world(pos, rect));
                    self.update_ruler_state(
                        primary_down,
                        response.drag_started_by(egui::PointerButton::Primary),
                        response.drag_stopped_by(egui::PointerButton::Primary),
                        pointer_world,
                    );
                }
            }
        }

        draw_tokens(&painter, rect, &self.camera, scene, tokens, self.selected_token_id);

        if let (Some(a), Some(b)) = (self.ruler_start, self.ruler_end) {
            draw_ruler(&painter, rect, &self.camera, scene, a, b);
        }

        actions
    }

    pub fn clear_ruler(&mut self) {
        self.ruler_start = None;
        self.ruler_end = None;
    }

    fn update_ruler_state(
        &mut self,
        primary_down: bool,
        drag_started: bool,
        drag_stopped: bool,
        pointer_world: Option<Pos2>,
    ) {
        if drag_stopped || !primary_down {
            self.clear_ruler();
            return;
        }
        if drag_started {
            if let Some(world) = pointer_world {
                self.ruler_start = Some(world);
                self.ruler_end = Some(world);
            }
        } else if self.ruler_start.is_some() {
            if let Some(world) = pointer_world {
                self.ruler_end = Some(world);
            }
        }
    }

    fn handle_token_input(
        &mut self,
        response: &egui::Response,
        rect: Rect,
        scene: &SceneRecord,
        tokens: &mut [TokenRecord],
        actions: &mut Vec<CanvasAction>,
    ) {
        if response.clicked_by(egui::PointerButton::Primary) {
            if let Some(pos) = response.interact_pointer_pos() {
                let world = self.camera.screen_to_world(pos, rect);
                self.selected_token_id = hit_test_token(tokens, scene.grid_size, world);
            }
        }

        if response.drag_started_by(egui::PointerButton::Primary) {
            if let Some(pos) = response.interact_pointer_pos() {
                let world = self.camera.screen_to_world(pos, rect);
                if let Some(hit_id) = hit_test_token(tokens, scene.grid_size, world) {
                    self.selected_token_id = Some(hit_id);
                    self.dragging_token_id = Some(hit_id);
                }
            }
        }

        if response.dragged_by(egui::PointerButton::Primary) {
            if let Some(drag_id) = self.dragging_token_id {
                if let Some(token) = tokens.iter_mut().find(|t| t.id == drag_id) {
                    let delta = response.drag_delta() / self.camera.zoom;
                    token.x += delta.x;
                    token.y += delta.y;
                }
            }
        }

        if response.drag_stopped_by(egui::PointerButton::Primary) {
            if let Some(drag_id) = self.dragging_token_id.take() {
                if let Some(token) = tokens.iter_mut().find(|t| t.id == drag_id) {
                    if self.snap_to_grid && scene.grid_kind != GridKind::None {
                        let (sx, sy) = snap_to_cell_center(
                            token.x,
                            token.y,
                            scene.grid_kind,
                            scene.grid_size,
                            scene.grid_offset_x,
                            scene.grid_offset_y,
                        );
                        token.x = sx;
                        token.y = sy;
                    }
                    actions.push(CanvasAction::TokenMoved {
                        token_id: token.id,
                        x: token.x,
                        y: token.y,
                    });
                }
            }
        }
    }
}

fn hit_test_token(tokens: &[TokenRecord], grid_size: f32, world: Pos2) -> Option<i64> {
    tokens.iter().rev().find_map(|token| {
        let radius = (token.size.max(0.25) * grid_size.max(8.0)) * 0.45;
        let dx = world.x - token.x;
        let dy = world.y - token.y;
        (dx * dx + dy * dy <= radius * radius).then_some(token.id)
    })
}

fn draw_grid(painter: &egui::Painter, rect: Rect, camera: &Camera2D, scene: &SceneRecord) {
    if scene.grid_kind == GridKind::None {
        return;
    }

    let size = scene.grid_size.max(8.0);
    if size * camera.zoom < 6.0 {
        return;
    }

    let stroke = Stroke::new(1.0_f32, theme::GRID_LINE);
    let world_min = camera.screen_to_world(rect.min, rect);
    let world_max = camera.screen_to_world(rect.max, rect);

    match scene.grid_kind {
        GridKind::None => {}
        GridKind::Square => {
            let start_col = ((world_min.x - scene.grid_offset_x) / size).floor() as i32;
            let end_col = ((world_max.x - scene.grid_offset_x) / size).ceil() as i32;
            let start_row = ((world_min.y - scene.grid_offset_y) / size).floor() as i32;
            let end_row = ((world_max.y - scene.grid_offset_y) / size).ceil() as i32;

            for col in start_col..=end_col {
                let wx = scene.grid_offset_x + col as f32 * size;
                let top = camera.world_to_screen(Pos2::new(wx, world_min.y), rect);
                let bottom = camera.world_to_screen(Pos2::new(wx, world_max.y), rect);
                painter.line_segment([top, bottom], stroke);
            }
            for row in start_row..=end_row {
                let wy = scene.grid_offset_y + row as f32 * size;
                let left = camera.world_to_screen(Pos2::new(world_min.x, wy), rect);
                let right = camera.world_to_screen(Pos2::new(world_max.x, wy), rect);
                painter.line_segment([left, right], stroke);
            }
        }
        GridKind::Hex => {
            let radius = size / 3.0_f32.sqrt();
            let row_h = radius * 1.5;
            let start_r = ((world_min.y - scene.grid_offset_y) / row_h).floor() as i32 - 1;
            let end_r = ((world_max.y - scene.grid_offset_y) / row_h).ceil() as i32 + 1;

            for r in start_r..=end_r {
                let row_shift = r as f32 * 0.5;
                let start_q =
                    (((world_min.x - scene.grid_offset_x) / size) - row_shift).floor() as i32 - 1;
                let end_q =
                    (((world_max.x - scene.grid_offset_x) / size) - row_shift).ceil() as i32 + 1;

                for q in start_q..=end_q {
                    let cx = scene.grid_offset_x + size * (q as f32 + row_shift);
                    let cy = scene.grid_offset_y + row_h * r as f32;
                    let mut corners = [Pos2::ZERO; 6];
                    for (idx, corner) in corners.iter_mut().enumerate() {
                        let angle = std::f32::consts::FRAC_PI_6
                            + idx as f32 * std::f32::consts::FRAC_PI_3;
                        let wx = cx + radius * angle.cos();
                        let wy = cy + radius * angle.sin();
                        *corner = camera.world_to_screen(Pos2::new(wx, wy), rect);
                    }
                    for idx in 0..6 {
                        painter.line_segment([corners[idx], corners[(idx + 1) % 6]], stroke);
                    }
                }
            }
        }
    }
}

fn draw_tokens(
    painter: &egui::Painter,
    rect: Rect,
    camera: &Camera2D,
    scene: &SceneRecord,
    tokens: &[TokenRecord],
    selected_id: Option<i64>,
) {
    let cell = scene.grid_size.max(8.0);
    for token in tokens {
        let center = camera.world_to_screen(Pos2::new(token.x, token.y), rect);
        let radius = token.size.max(0.25) * cell * 0.45 * camera.zoom;
        let fill = parse_hex_color(&token.color);
        let is_selected = selected_id == Some(token.id);

        if is_selected {
            painter.circle_stroke(
                center,
                radius + 3.5,
                Stroke::new(2.0_f32, theme::ACCENT_BRASS),
            );
        }

        painter.circle_filled(
            center + Vec2::new(0.0, 2.0),
            radius,
            Color32::from_rgba_premultiplied(0, 0, 0, 95),
        );
        painter.circle_filled(center, radius, fill);
        painter.circle_stroke(
            center,
            radius,
            Stroke::new(
                if is_selected { 2.0_f32 } else { 1.5_f32 },
                if is_selected {
                    theme::ACCENT_BRASS
                } else {
                    theme::TEXT_PRIMARY
                },
            ),
        );

        if radius >= 12.0 {
            let initials = token_initials(&token.label);
            if !initials.is_empty() {
                painter.text(
                    center,
                    egui::Align2::CENTER_CENTER,
                    initials,
                    FontId::proportional((radius * 0.72).clamp(10.0, 18.0)),
                    theme::TEXT_PRIMARY,
                );
            }
        }

        let label_galley = painter.layout_no_wrap(
            token.label.clone(),
            FontId::proportional(12.0),
            theme::TEXT_PRIMARY,
        );
        let label_top = center + Vec2::new(0.0, radius + 7.0);
        let label_pos = Pos2::new(label_top.x - label_galley.size().x * 0.5, label_top.y);
        let pill = Rect::from_min_size(label_pos, label_galley.size()).expand2(Vec2::new(6.0, 2.0));
        painter.rect_filled(pill, Rounding::same(theme::RADIUS_CONTROL), theme::RULER_LABEL_BG);
        painter.galley(label_pos, label_galley, theme::TEXT_PRIMARY);
    }
}

fn token_initials(label: &str) -> String {
    label
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .collect::<String>()
        .to_uppercase()
}

fn draw_ruler(
    painter: &egui::Painter,
    rect: Rect,
    camera: &Camera2D,
    scene: &SceneRecord,
    a: Pos2,
    b: Pos2,
) {
    let sa = camera.world_to_screen(a, rect);
    let sb = camera.world_to_screen(b, rect);
    painter.line_segment([sa, sb], Stroke::new(2.5_f32, theme::RULER_GOLD));
    painter.circle_filled(sa, 4.5, theme::RULER_GOLD);
    painter.circle_filled(sb, 4.5, theme::RULER_GOLD);

    let (cells, units) = measure_distance(
        a.x,
        a.y,
        b.x,
        b.y,
        scene.grid_size,
        scene.unit_per_cell,
    );
    let label = format!("{units:.1} {} ({cells:.1} cells)", scene.unit_label);
    let galley = painter.layout_no_wrap(label, FontId::monospace(12.5), theme::RULER_GOLD);
    let anchor = Pos2::new(
        (sa.x + sb.x) * 0.5 - galley.size().x * 0.5,
        (sa.y + sb.y) * 0.5 - galley.size().y - 14.0,
    );
    let pill = Rect::from_min_size(anchor, galley.size()).expand2(Vec2::new(8.0, 4.0));
    painter.rect_filled(pill, Rounding::same(theme::RADIUS_CONTROL), theme::RULER_LABEL_BG);
    painter.rect_stroke(pill, Rounding::same(theme::RADIUS_CONTROL), Stroke::new(1.0_f32, theme::RULER_GOLD));
    painter.galley(anchor, galley, theme::RULER_GOLD);
}

pub fn parse_hex_color(hex: &str) -> Color32 {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&clean[0..2], 16),
            u8::from_str_radix(&clean[2..4], 16),
            u8::from_str_radix(&clean[4..6], 16),
        ) {
            return Color32::from_rgb(r, g, b);
        }
    }
    Color32::from_rgb(59, 130, 246)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_world_screen_roundtrip_and_cursor_zoom() {
        let viewport = Rect::from_min_max(Pos2::ZERO, Pos2::new(800.0, 600.0));
        let mut cam = Camera2D {
            center: Vec2::new(120.0, 80.0),
            zoom: 1.0,
        };
        let cursor = Pos2::new(620.0, 180.0);
        let world_before = cam.screen_to_world(cursor, viewport);
        cam.zoom_at(cursor, viewport, 1.5);
        let world_after = cam.screen_to_world(cursor, viewport);

        assert!((world_before.x - world_after.x).abs() < 1e-3);
        assert!((world_before.y - world_after.y).abs() < 1e-3);
        assert!((cam.zoom - 1.5).abs() < 1e-5);
    }

    #[test]
    fn ruler_clears_when_drag_stops_or_pointer_releases() {
        let mut state = CanvasState {
            tool: CanvasTool::Ruler,
            ..Default::default()
        };

        state.update_ruler_state(true, true, false, Some(Pos2::new(10.0, 20.0)));
        assert_eq!(state.ruler_start, Some(Pos2::new(10.0, 20.0)));
        assert_eq!(state.ruler_end, Some(Pos2::new(10.0, 20.0)));

        state.update_ruler_state(true, false, false, Some(Pos2::new(138.0, 20.0)));
        assert_eq!(state.ruler_end, Some(Pos2::new(138.0, 20.0)));

        // Releasing the mouse button clears the measurement.
        state.update_ruler_state(false, false, true, None);
        assert_eq!(state.ruler_start, None);
        assert_eq!(state.ruler_end, None);
    }

    #[test]
    fn token_initials_extracts_up_to_two_letters() {
        assert_eq!(token_initials("Goblin Scout"), "GS");
        assert_eq!(token_initials("Hero"), "H");
        assert_eq!(token_initials("   "), "");
    }
}
