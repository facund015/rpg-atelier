use crate::theme;
use atelier_core::campaign::{SceneRecord, TokenRecord, MIN_TOKEN_SIZE};
use atelier_core::grid::{measure_distance, snap_to_cell_center, snap_to_vertex, GridKind, MapKind};
use eframe::egui::{self, Color32, ColorImage, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, Vec2};
use std::collections::HashMap;

const MIN_TOKEN_HIT_RADIUS_PX: f32 = 14.0;
const INPUT_GESTURE_LATCH_SECS: f64 = 0.25;
pub const MAP_THUMBNAIL_MAX_DIMENSION: u32 = 160;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CanvasTool {
    #[default]
    Select,
    Ruler,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RulerSnapMode {
    #[default]
    Center,
    Vertex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DetectedInputDevice {
    #[default]
    Trackpad,
    Mouse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CanvasInputMode {
    #[default]
    Auto,
    Trackpad,
    Mouse,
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
    pub input_mode: CanvasInputMode,
    pub detected_input_device: DetectedInputDevice,
    last_scroll_gesture_time: f64,
    pub snap_to_grid: bool,
    pub ruler_snap_mode: RulerSnapMode,
    pub selected_token_id: Option<i64>,
    pub hovered_token_id: Option<i64>,
    pub dragging_token_id: Option<i64>,
    pub drag_grab_offset: Vec2,
    pub drag_moved: bool,
    pub ruler_start: Option<Pos2>,
    pub ruler_end: Option<Pos2>,
    pub map_texture: Option<CachedMapTexture>,
    pub map_thumbnails: HashMap<String, CachedMapTexture>,
}

impl Default for CanvasState {
    fn default() -> Self {
        Self {
            camera: Camera2D::default(),
            tool: CanvasTool::Select,
            input_mode: CanvasInputMode::default(),
            detected_input_device: DetectedInputDevice::default(),
            last_scroll_gesture_time: -1.0,
            snap_to_grid: true,
            ruler_snap_mode: RulerSnapMode::default(),
            selected_token_id: None,
            hovered_token_id: None,
            dragging_token_id: None,
            drag_grab_offset: Vec2::ZERO,
            drag_moved: false,
            ruler_start: None,
            ruler_end: None,
            map_texture: None,
            map_thumbnails: HashMap::new(),
        }
    }
}

pub enum CanvasAction {
    TokenMoved { token_id: i64, x: f32, y: f32 },
}

#[derive(Debug, Clone)]
pub struct DecodedMapImage {
    pub hash: String,
    pub size: [u32; 2],
    pub color_image: ColorImage,
}

fn dynamic_image_to_decoded(hash: &str, decoded: image::DynamicImage) -> DecodedMapImage {
    let rgba = decoded.to_rgba8();
    let px_w = rgba.width();
    let px_h = rgba.height();
    let size = [px_w as usize, px_h as usize];
    let color_image = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    DecodedMapImage {
        hash: hash.to_string(),
        size: [px_w, px_h],
        color_image,
    }
}

/// Decodes image bytes into both full-size and thumbnail (`<= MAP_THUMBNAIL_MAX_DIMENSION`) buffers.
pub fn decode_map_image_and_thumbnail(
    hash: &str,
    bytes: &[u8],
) -> Result<(DecodedMapImage, DecodedMapImage), String> {
    let decoded =
        atelier_core::assets::decode_map_dynamic_image(bytes).map_err(|e| e.to_string())?;
    Ok(decoded_map_and_thumbnail_from_image(hash, decoded))
}

/// Decodes image bytes into a downscaled thumbnail (`<= MAP_THUMBNAIL_MAX_DIMENSION`) for map previews.
pub fn decode_map_thumbnail(hash: &str, bytes: &[u8]) -> Result<DecodedMapImage, String> {
    let decoded =
        atelier_core::assets::decode_map_dynamic_image(bytes).map_err(|e| e.to_string())?;
    let thumb = decoded.thumbnail(MAP_THUMBNAIL_MAX_DIMENSION, MAP_THUMBNAIL_MAX_DIMENSION);
    Ok(dynamic_image_to_decoded(hash, thumb))
}

/// Builds both full-size and thumbnail `DecodedMapImage` buffers directly from an in-memory image.
pub fn decoded_map_and_thumbnail_from_image(
    hash: &str,
    image: image::DynamicImage,
) -> (DecodedMapImage, DecodedMapImage) {
    let thumb_img = image.thumbnail(MAP_THUMBNAIL_MAX_DIMENSION, MAP_THUMBNAIL_MAX_DIMENSION);
    let full = dynamic_image_to_decoded(hash, image);
    let thumb = dynamic_image_to_decoded(hash, thumb_img);
    (full, thumb)
}

impl CanvasState {
    pub fn upload_decoded_map(&mut self, ctx: &egui::Context, decoded: DecodedMapImage) {
        let texture = ctx.load_texture(
            format!("battlemap_{}", decoded.hash),
            decoded.color_image,
            egui::TextureOptions::LINEAR,
        );
        self.map_texture = Some(CachedMapTexture {
            hash: decoded.hash,
            texture,
            size: decoded.size,
        });
    }

    pub fn upload_decoded_thumbnail(&mut self, ctx: &egui::Context, decoded: DecodedMapImage) {
        let hash = decoded.hash.clone();
        let texture = ctx.load_texture(
            format!("map_thumb_{hash}"),
            decoded.color_image,
            egui::TextureOptions::LINEAR,
        );
        self.map_thumbnails.insert(
            hash.clone(),
            CachedMapTexture {
                hash,
                texture,
                size: decoded.size,
            },
        );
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

        // Pinch-to-zoom, Ctrl/Cmd+scroll zoom, and auto/manual trackpad vs mouse scroll handling.
        if response.hovered() {
            let (zoom_delta, scroll_delta, zoom_mod, now_secs, detected) = ui.input(|i| {
                let zoom_delta = i.zoom_delta();
                let scroll_delta = i.smooth_scroll_delta;
                let zoom_mod = i.modifiers.command || i.modifiers.ctrl;
                let detected = classify_scroll_events(&i.events, zoom_delta, scroll_delta);
                (zoom_delta, scroll_delta, zoom_mod, i.time, detected)
            });
            self.apply_wheel_and_pinch_with_device(
                rect,
                response.hover_pos(),
                zoom_delta,
                scroll_delta,
                zoom_mod,
                detected,
                now_secs,
            );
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
        let (primary_down, primary_pressed, press_origin, pointer_latest) = ui.input(|i| {
            (
                i.pointer.primary_down(),
                i.pointer.primary_pressed(),
                i.pointer.press_origin(),
                i.pointer.latest_pos(),
            )
        });
        if self.tool != CanvasTool::Ruler || space_held {
            self.clear_ruler();
        }
        if space_held || self.tool != CanvasTool::Select {
            self.hovered_token_id = None;
        }
        if !space_held {
            match self.tool {
                CanvasTool::Select => {
                    self.handle_token_input(
                        &response,
                        rect,
                        scene,
                        tokens,
                        primary_down,
                        primary_pressed,
                        press_origin,
                        pointer_latest,
                        &mut actions,
                    );
                    if self.dragging_token_id.is_some() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    } else if self.hovered_token_id.is_some() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                    }
                }
                CanvasTool::Ruler => {
                    let (alt_held, shift_held) =
                        ui.input(|i| (i.modifiers.alt, i.modifiers.shift));
                    let pointer_world = response
                        .interact_pointer_pos()
                        .map(|pos| self.camera.screen_to_world(pos, rect))
                        .map(|world| self.snap_ruler_world(world, scene, alt_held, shift_held));
                    self.update_ruler_state(
                        primary_down,
                        response.drag_started_by(egui::PointerButton::Primary),
                        response.drag_stopped_by(egui::PointerButton::Primary),
                        pointer_world,
                    );
                }
            }
        }

        draw_tokens(
            &painter,
            rect,
            &self.camera,
            scene,
            tokens,
            self.selected_token_id,
            self.hovered_token_id,
        );

        if let (Some(a), Some(b)) = (self.ruler_start, self.ruler_end) {
            draw_ruler(&painter, rect, &self.camera, scene, a, b);
        }

        actions
    }

    pub fn effective_input_device(&self) -> DetectedInputDevice {
        match self.input_mode {
            CanvasInputMode::Auto => self.detected_input_device,
            CanvasInputMode::Trackpad => DetectedInputDevice::Trackpad,
            CanvasInputMode::Mouse => DetectedInputDevice::Mouse,
        }
    }

    #[cfg(test)]
    fn apply_wheel_and_pinch(
        &mut self,
        rect: Rect,
        pointer: Option<Pos2>,
        zoom_delta: f32,
        scroll_delta: Vec2,
        zoom_modifier: bool,
    ) {
        let detected = classify_scroll_events(&[], zoom_delta, scroll_delta);
        self.apply_wheel_and_pinch_with_device(
            rect,
            pointer,
            zoom_delta,
            scroll_delta,
            zoom_modifier,
            detected,
            self.last_scroll_gesture_time + INPUT_GESTURE_LATCH_SECS + 1.0,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_wheel_and_pinch_with_device(
        &mut self,
        rect: Rect,
        pointer: Option<Pos2>,
        zoom_delta: f32,
        scroll_delta: Vec2,
        zoom_modifier: bool,
        detected: Option<(DetectedInputDevice, bool)>,
        now_secs: f64,
    ) {
        if self.input_mode == CanvasInputMode::Auto {
            if let Some((device, force_immediate)) = detected {
                let cooldown_elapsed = self.last_scroll_gesture_time < 0.0
                    || (now_secs - self.last_scroll_gesture_time) > INPUT_GESTURE_LATCH_SECS;
                if force_immediate || cooldown_elapsed {
                    self.detected_input_device = device;
                }
                self.last_scroll_gesture_time = now_secs;
            }
        }
        let anchor = pointer.unwrap_or_else(|| rect.center());
        if (zoom_delta - 1.0).abs() > 1e-3 {
            self.camera.zoom_at(anchor, rect, zoom_delta.clamp(0.5, 2.0));
        } else if zoom_modifier || self.effective_input_device() == DetectedInputDevice::Mouse {
            if scroll_delta.y.abs() > 0.01 {
                let factor = (1.0 + scroll_delta.y * 0.0018).clamp(0.8, 1.25);
                self.camera.zoom_at(anchor, rect, factor);
            }
        } else if scroll_delta.length_sq() > 1e-4 {
            self.camera.center -= scroll_delta / self.camera.zoom;
        }
    }

    fn snap_ruler_world(
        &self,
        world: Pos2,
        scene: &SceneRecord,
        free_measure: bool,
        flip_target: bool,
    ) -> Pos2 {
        if free_measure || !self.snap_to_grid || scene_is_gridless(scene) {
            return world;
        }
        let target = match (self.ruler_snap_mode, flip_target) {
            (RulerSnapMode::Center, false) | (RulerSnapMode::Vertex, true) => RulerSnapMode::Center,
            (RulerSnapMode::Vertex, false) | (RulerSnapMode::Center, true) => RulerSnapMode::Vertex,
        };
        let (sx, sy) = match target {
            RulerSnapMode::Center => snap_to_cell_center(
                world.x,
                world.y,
                scene.grid_kind,
                scene.grid_size,
                scene.grid_offset_x,
                scene.grid_offset_y,
            ),
            RulerSnapMode::Vertex => snap_to_vertex(
                world.x,
                world.y,
                scene.grid_kind,
                scene.grid_size,
                scene.grid_offset_x,
                scene.grid_offset_y,
            ),
        };
        Pos2::new(sx, sy)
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

    #[allow(clippy::too_many_arguments)]
    fn handle_token_input(
        &mut self,
        response: &egui::Response,
        rect: Rect,
        scene: &SceneRecord,
        tokens: &mut [TokenRecord],
        primary_down: bool,
        primary_pressed: bool,
        press_origin: Option<Pos2>,
        pointer_latest: Option<Pos2>,
        actions: &mut Vec<CanvasAction>,
    ) {
        self.hovered_token_id = response.hover_pos().and_then(|pos| {
            let world = self.camera.screen_to_world(pos, rect);
            hit_test_scene_token(tokens, scene.id, scene.grid_size, self.camera.zoom, world)
        });

        // Acquire grab on initial press using press_origin so quick drags near token edges still hit.
        if (primary_pressed && response.hovered())
            || (response.drag_started_by(egui::PointerButton::Primary)
                && self.dragging_token_id.is_none())
        {
            if let Some(screen_pos) = press_origin.or_else(|| response.interact_pointer_pos()) {
                let world = self.camera.screen_to_world(screen_pos, rect);
                self.begin_scene_token_grab(world, scene.id, scene.grid_size, tokens);
            }
        }

        if primary_down {
            if let Some(drag_id) = self.dragging_token_id {
                if let Some(screen_pos) = response.interact_pointer_pos().or(pointer_latest) {
                    let world = self.camera.screen_to_world(screen_pos, rect);
                    if self.update_dragged_token(drag_id, world, tokens) {
                        self.drag_moved = true;
                    }
                }
            }
        } else if self.dragging_token_id.is_some() {
            self.finish_token_grab(scene, tokens, actions);
        }

        if response.clicked_by(egui::PointerButton::Primary) && !self.drag_moved {
            if let Some(pos) = press_origin.or_else(|| response.interact_pointer_pos()) {
                let world = self.camera.screen_to_world(pos, rect);
                self.selected_token_id =
                    hit_test_scene_token(tokens, scene.id, scene.grid_size, self.camera.zoom, world);
            }
        }
    }

    #[cfg(test)]
    fn begin_token_grab(
        &mut self,
        world: Pos2,
        grid_size: f32,
        tokens: &[TokenRecord],
    ) -> Option<i64> {
        let hit_id = hit_test_token(tokens, grid_size, self.camera.zoom, world)?;
        self.latch_token_grab(hit_id, world, tokens)
    }

    fn begin_scene_token_grab(
        &mut self,
        world: Pos2,
        scene_id: i64,
        grid_size: f32,
        tokens: &[TokenRecord],
    ) -> Option<i64> {
        let hit_id = hit_test_scene_token(tokens, scene_id, grid_size, self.camera.zoom, world)?;
        self.latch_token_grab(hit_id, world, tokens)
    }

    fn latch_token_grab(
        &mut self,
        hit_id: i64,
        world: Pos2,
        tokens: &[TokenRecord],
    ) -> Option<i64> {
        let token = tokens.iter().find(|t| t.id == hit_id)?;
        self.selected_token_id = Some(hit_id);
        self.dragging_token_id = Some(hit_id);
        self.drag_grab_offset = world - Pos2::new(token.x, token.y);
        self.drag_moved = false;
        Some(hit_id)
    }

    fn update_dragged_token(
        &self,
        drag_id: i64,
        pointer_world: Pos2,
        tokens: &mut [TokenRecord],
    ) -> bool {
        let Some(token) = tokens.iter_mut().find(|t| t.id == drag_id) else {
            return false;
        };
        let target = pointer_world - self.drag_grab_offset;
        if (token.x - target.x).abs() > 0.25 || (token.y - target.y).abs() > 0.25 {
            token.x = target.x;
            token.y = target.y;
            return true;
        }
        false
    }

    fn finish_token_grab(
        &mut self,
        scene: &SceneRecord,
        tokens: &mut [TokenRecord],
        actions: &mut Vec<CanvasAction>,
    ) {
        let Some(drag_id) = self.dragging_token_id.take() else {
            return;
        };
        let moved = std::mem::take(&mut self.drag_moved);
        self.drag_grab_offset = Vec2::ZERO;
        if !moved {
            return;
        }
        if let Some(token) = tokens.iter_mut().find(|t| t.id == drag_id) {
            if self.snap_to_grid && !scene_is_gridless(scene) {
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

fn hit_test_scene_token(
    tokens: &[TokenRecord],
    scene_id: i64,
    grid_size: f32,
    zoom: f32,
    world: Pos2,
) -> Option<i64> {
    hit_test_filtered_tokens(
        tokens.iter().filter(|t| t.scene_id == scene_id),
        grid_size,
        zoom,
        world,
    )
}

#[cfg(test)]
fn hit_test_token(tokens: &[TokenRecord], grid_size: f32, zoom: f32, world: Pos2) -> Option<i64> {
    hit_test_filtered_tokens(tokens.iter(), grid_size, zoom, world)
}

fn hit_test_filtered_tokens<'a>(
    mut tokens: impl DoubleEndedIterator<Item = &'a TokenRecord>,
    grid_size: f32,
    zoom: f32,
    world: Pos2,
) -> Option<i64> {
    let min_world_radius = MIN_TOKEN_HIT_RADIUS_PX / zoom.max(0.05);
    tokens
        .rfind(|token| {
            let world_radius = (token.size.max(MIN_TOKEN_SIZE) * grid_size.max(8.0)) * 0.45;
            let radius = world_radius.max(min_world_radius);
            let dx = world.x - token.x;
            let dy = world.y - token.y;
            dx * dx + dy * dy <= radius * radius
        })
        .map(|token| token.id)
}

fn scene_is_gridless(scene: &SceneRecord) -> bool {
    scene.map_kind == MapKind::World || scene.grid_kind == GridKind::None
}

fn draw_grid(painter: &egui::Painter, rect: Rect, camera: &Camera2D, scene: &SceneRecord) {
    if scene_is_gridless(scene) {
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
    hovered_id: Option<i64>,
) {
    let cell = scene.grid_size.max(8.0);
    for token in tokens.iter().filter(|t| t.scene_id == scene.id) {
        let center = camera.world_to_screen(Pos2::new(token.x, token.y), rect);
        let radius = token.size.max(MIN_TOKEN_SIZE) * cell * 0.45 * camera.zoom;
        let fill = parse_hex_color(&token.color);
        let is_selected = selected_id == Some(token.id);
        let is_hovered = hovered_id == Some(token.id);

        if is_selected {
            painter.circle_stroke(
                center,
                radius + 3.5,
                Stroke::new(2.0_f32, theme::ACCENT_BRASS),
            );
        } else if is_hovered {
            painter.circle_stroke(
                center,
                radius + 3.0,
                Stroke::new(1.5_f32, theme::ACCENT_SAPPHIRE),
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
        painter.rect_filled(pill, CornerRadius::same(theme::RADIUS_CONTROL), theme::RULER_LABEL_BG);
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
    painter.rect_filled(pill, CornerRadius::same(theme::RADIUS_CONTROL), theme::RULER_LABEL_BG);
    painter.rect_stroke(pill, CornerRadius::same(theme::RADIUS_CONTROL), Stroke::new(1.0_f32, theme::RULER_GOLD), StrokeKind::Middle);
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

fn classify_scroll_events(
    events: &[egui::Event],
    zoom_delta: f32,
    scroll_delta: Vec2,
) -> Option<(DetectedInputDevice, bool)> {
    if (zoom_delta - 1.0).abs() > 1e-3 || events.iter().any(|e| matches!(e, egui::Event::Zoom(_)))
    {
        return Some((DetectedInputDevice::Trackpad, true));
    }
    for ev in events {
        if let egui::Event::MouseWheel { unit, delta, .. } = ev {
            return match unit {
                egui::MouseWheelUnit::Point => {
                    Some((DetectedInputDevice::Trackpad, delta.x.abs() > 1e-3))
                }
                egui::MouseWheelUnit::Line if delta.x.abs() < 1e-3 => {
                    Some((DetectedInputDevice::Mouse, false))
                }
                egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => {
                    Some((DetectedInputDevice::Trackpad, true))
                }
            };
        }
    }
    if scroll_delta.x.abs() > 1e-3 {
        Some((DetectedInputDevice::Trackpad, true))
    } else if scroll_delta.y.abs() >= 20.0 && scroll_delta.y.fract().abs() < 1e-3 {
        Some((DetectedInputDevice::Mouse, false))
    } else if scroll_delta.length_sq() > 1e-4 {
        Some((DetectedInputDevice::Trackpad, false))
    } else {
        None
    }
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

    #[test]
    fn zoomed_out_hit_test_and_offset_anchored_grab_work_reliably() {
        let scene = SceneRecord {
            id: 1,
            name: String::from("Arena"),
            map_kind: MapKind::Zone,
            grid_kind: GridKind::Square,
            grid_size: 64.0,
            grid_offset_x: 0.0,
            grid_offset_y: 0.0,
            unit_per_cell: 5.0,
            unit_label: String::from("ft"),
            map_asset_hash: None,
            camera_center_x: None,
            camera_center_y: None,
            camera_zoom: None,
        };
        let mut tokens = vec![TokenRecord {
            id: 42,
            scene_id: 1,
            label: String::from("Hero"),
            x: 100.0,
            y: 100.0,
            size: 1.0,
            color: String::from("#3b82f6"),
            actor_id: None,
        }];

        // At zoom 0.2x, world radius (~28.8) expands to at least 14px / 0.2 = 70 world units.
        assert_eq!(
            hit_test_token(&tokens, scene.grid_size, 0.2, Pos2::new(155.0, 100.0)),
            Some(42)
        );
        assert_eq!(
            hit_test_token(&tokens, scene.grid_size, 1.0, Pos2::new(155.0, 100.0)),
            None
        );

        let mut state = CanvasState {
            snap_to_grid: false,
            ..Default::default()
        };
        // Grab near perimeter (offset +20, -10) and drag cleanly without center-snapping jump.
        let grabbed = state.begin_token_grab(Pos2::new(120.0, 90.0), scene.grid_size, &tokens);
        assert_eq!(grabbed, Some(42));
        assert!(state.update_dragged_token(42, Pos2::new(160.0, 140.0), &mut tokens));
        state.drag_moved = true;
        let mut actions = Vec::new();
        state.finish_token_grab(&scene, &mut tokens, &mut actions);
        assert!((tokens[0].x - 140.0).abs() < 1e-4);
        assert!((tokens[0].y - 150.0).abs() < 1e-4);
        assert_eq!(actions.len(), 1);
        assert_eq!(
            hit_test_scene_token(&tokens, 1, scene.grid_size, 1.0, Pos2::new(140.0, 150.0)),
            Some(42)
        );
        assert_eq!(
            hit_test_scene_token(&tokens, 2, scene.grid_size, 1.0, Pos2::new(140.0, 150.0)),
            None
        );

        // Small world-map tokens (`MIN_TOKEN_SIZE`) remain selectable via minimum hit radius.
        tokens[0].size = MIN_TOKEN_SIZE;
        assert_eq!(
            hit_test_scene_token(&tokens, 1, scene.grid_size, 1.0, Pos2::new(148.0, 150.0)),
            Some(42)
        );
    }

    #[test]
    fn ruler_snaps_to_centers_vertices_and_free_measure() {
        let mut scene = SceneRecord {
            id: 1,
            name: String::from("Square"),
            map_kind: MapKind::Zone,
            grid_kind: GridKind::Square,
            grid_size: 64.0,
            grid_offset_x: 10.0,
            grid_offset_y: 5.0,
            unit_per_cell: 5.0,
            unit_label: String::from("ft"),
            map_asset_hash: None,
            camera_center_x: None,
            camera_center_y: None,
            camera_zoom: None,
        };
        let mut state = CanvasState {
            tool: CanvasTool::Ruler,
            snap_to_grid: true,
            ruler_snap_mode: RulerSnapMode::Center,
            ..Default::default()
        };

        // Square cell center (`(71, 132)` sits inside col=0, row=1 with center `(42, 101)`).
        let c = state.snap_ruler_world(Pos2::new(71.0, 132.0), &scene, false, false);
        assert!((c.x - 42.0).abs() < 1e-4 && (c.y - 101.0).abs() < 1e-4);

        // Holding Shift temporarily flips Center -> Vertex.
        let v_shift = state.snap_ruler_world(Pos2::new(71.0, 132.0), &scene, false, true);
        assert!((v_shift.x - 74.0).abs() < 1e-4 && (v_shift.y - 133.0).abs() < 1e-4);

        // Explicit Vertex mode snaps square and hex corners.
        state.ruler_snap_mode = RulerSnapMode::Vertex;
        let v = state.snap_ruler_world(Pos2::new(71.0, 132.0), &scene, false, false);
        assert!((v.x - 74.0).abs() < 1e-4 && (v.y - 133.0).abs() < 1e-4);

        scene.grid_kind = GridKind::Hex;
        scene.grid_offset_x = 0.0;
        scene.grid_offset_y = 0.0;
        let radius = 64.0 / 3.0_f32.sqrt();
        let hv = state.snap_ruler_world(Pos2::new(30.0, radius * 0.5 - 1.0), &scene, false, false);
        assert!((hv.x - 32.0).abs() < 1e-3 && (hv.y - radius * 0.5).abs() < 1e-3);

        // Alt held, snap off, or GridKind::None leaves raw pointer coordinates intact.
        assert_eq!(
            state.snap_ruler_world(Pos2::new(19.5, 42.25), &scene, true, false),
            Pos2::new(19.5, 42.25)
        );
        state.snap_to_grid = false;
        assert_eq!(
            state.snap_ruler_world(Pos2::new(19.5, 42.25), &scene, false, false),
            Pos2::new(19.5, 42.25)
        );
        state.snap_to_grid = true;
        scene.grid_kind = GridKind::None;
        assert_eq!(
            state.snap_ruler_world(Pos2::new(19.5, 42.25), &scene, false, false),
            Pos2::new(19.5, 42.25)
        );
        scene.grid_kind = GridKind::Square;
        scene.map_kind = MapKind::World;
        assert_eq!(
            state.snap_ruler_world(Pos2::new(19.5, 42.25), &scene, false, false),
            Pos2::new(19.5, 42.25)
        );
    }

    #[test]
    fn trackpad_and_mouse_input_modes_pan_and_zoom_cleanly() {
        let viewport = Rect::from_min_max(Pos2::ZERO, Pos2::new(800.0, 600.0));
        let mut state = CanvasState::default();
        assert_eq!(state.input_mode, CanvasInputMode::Auto);
        assert_eq!(state.effective_input_device(), DetectedInputDevice::Trackpad);

        // Auto mode with diagonal trackpad Point swipe pans without zooming.
        let trackpad_events = [egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: Vec2::new(30.0, -20.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        }];
        state.apply_wheel_and_pinch_with_device(
            viewport,
            Some(Pos2::new(400.0, 300.0)),
            1.0,
            Vec2::new(30.0, -20.0),
            false,
            classify_scroll_events(&trackpad_events, 1.0, Vec2::new(30.0, -20.0)),
            1.0,
        );
        assert!((state.camera.zoom - 1.0).abs() < 1e-5);
        assert!((state.camera.center.x + 30.0).abs() < 1e-4);
        assert!((state.camera.center.y - 20.0).abs() < 1e-4);

        // Rapid vertical frame within 0.25s gesture latch stays Trackpad without flickering to Mouse zoom.
        let line_events = [egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: Vec2::new(0.0, 2.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        }];
        state.apply_wheel_and_pinch_with_device(
            viewport,
            Some(Pos2::new(400.0, 300.0)),
            1.0,
            Vec2::new(0.0, 40.0),
            false,
            classify_scroll_events(&line_events, 1.0, Vec2::new(0.0, 40.0)),
            1.1,
        );
        assert_eq!(state.effective_input_device(), DetectedInputDevice::Trackpad);
        assert!((state.camera.zoom - 1.0).abs() < 1e-5);

        // Discrete Line mouse wheel after cooldown (>0.25s) switches Auto to Mouse zoom.
        state.apply_wheel_and_pinch_with_device(
            viewport,
            Some(Pos2::new(400.0, 300.0)),
            1.0,
            Vec2::new(0.0, 100.0),
            false,
            classify_scroll_events(&line_events, 1.0, Vec2::new(0.0, 100.0)),
            1.5,
        );
        assert_eq!(state.effective_input_device(), DetectedInputDevice::Mouse);
        assert!(state.camera.zoom > 1.0);

        // Pinch gesture switches immediately back to Trackpad while zooming cleanly.
        let zoom_before_pinch = state.camera.zoom;
        state.apply_wheel_and_pinch_with_device(
            viewport,
            Some(Pos2::new(400.0, 300.0)),
            1.25,
            Vec2::new(50.0, 50.0),
            false,
            classify_scroll_events(&[], 1.25, Vec2::new(50.0, 50.0)),
            1.55,
        );
        assert_eq!(state.effective_input_device(), DetectedInputDevice::Trackpad);
        assert!((state.camera.zoom - zoom_before_pinch * 1.25).abs() < 1e-4);

        // Ctrl/Cmd + scroll zooms even in manual Trackpad mode.
        state.input_mode = CanvasInputMode::Trackpad;
        let zoom_before_ctrl = state.camera.zoom;
        state.apply_wheel_and_pinch(
            viewport,
            Some(Pos2::new(400.0, 300.0)),
            1.0,
            Vec2::new(0.0, 100.0),
            true,
        );
        assert!(state.camera.zoom > zoom_before_ctrl);

        // Manual Mouse override forces wheel zoom regardless of event stream.
        state.input_mode = CanvasInputMode::Mouse;
        let zoom_before_mouse = state.camera.zoom;
        state.apply_wheel_and_pinch(
            viewport,
            Some(Pos2::new(400.0, 300.0)),
            1.0,
            Vec2::new(0.0, 100.0),
            false,
        );
        assert!(state.camera.zoom > zoom_before_mouse);
    }
}
