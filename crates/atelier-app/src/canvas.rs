use crate::theme;
use atelier_core::campaign::{
    FogMode, FogOp, FogShape, MapRecord, SceneFogOfWar, SceneRecord, TokenRecord, MAX_MAP_SCALE,
    MIN_MAP_SCALE, MIN_TOKEN_SIZE,
};
use atelier_core::grid::{
    measure_distance, snap_to_cell_center, snap_to_nearest_center_or_vertex, snap_to_vertex,
    GridKind,
};
use eframe::egui::{self, Color32, ColorImage, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, Vec2};
use std::collections::HashMap;

const MIN_TOKEN_HIT_RADIUS_PX: f32 = 14.0;
const INPUT_GESTURE_LATCH_SECS: f64 = 0.25;
pub const MAP_THUMBNAIL_MAX_DIMENSION: u32 = 160;
pub const TOKEN_TEXTURE_MAX_DIMENSION: u32 = 256;
pub const FOG_CHUNK_WORLD_SIZE: f32 = 512.0;
pub const FOG_CHUNK_TEX_SIZE: usize = 512;
pub const MAX_FOG_CACHED_CHUNKS: usize = 96;
const FOG_AA_WIDTH: f32 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CanvasTool {
    #[default]
    Select,
    AreaSelect,
    Ruler,
    Fog,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FogToolShape {
    #[default]
    Rect,
    Polygon,
    Brush,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DetectedInputDevice {
    #[default]
    Trackpad,
    Mouse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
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

    pub fn reset_to_bounds(&mut self, bounds: Option<(f32, f32, f32, f32)>) {
        self.zoom = 1.0;
        self.center = match bounds {
            Some((min_x, min_y, max_x, max_y)) => {
                Vec2::new((min_x + max_x) * 0.5, (min_y + max_y) * 0.5)
            }
            None => Vec2::ZERO,
        };
    }
}

pub struct CachedMapTexture {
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
    pub selected_token_id: Option<i64>,
    pub selected_token_ids: Vec<i64>,
    pub active_turn_token_id: Option<i64>,
    pub hovered_token_id: Option<i64>,
    pub dragging_token_id: Option<i64>,
    pub drag_grab_offset: Vec2,
    pub drag_group_offsets: Vec<(i64, Vec2)>,
    pub drag_moved: bool,
    pub ruler_start: Option<Pos2>,
    pub ruler_end: Option<Pos2>,
    pub marquee_start: Option<Pos2>,
    pub marquee_end: Option<Pos2>,
    pub selected_placement_id: Option<i64>,
    pub dragging_placement_id: Option<i64>,
    placement_drag_grab_offset: Vec2,
    placement_drag_moved: bool,
    pub move_tokens_with_map: bool,
    drag_carried_tokens: Vec<(i64, Vec2)>,
    pub map_textures: HashMap<String, CachedMapTexture>,
    pub map_thumbnails: HashMap<String, CachedMapTexture>,
    pub token_textures: HashMap<String, CachedMapTexture>,
    pub fog_mode: FogMode,
    pub fog_shape: FogToolShape,
    pub fog_brush_radius: f32,
    pub fog_gm_opacity: f32,
    pub fog_preview_as_player: bool,
    pub fog_viewer_is_gm: bool,
    pub fog_owned_token_ids: Vec<i64>,
    fog_rect_start: Option<Pos2>,
    fog_rect_end: Option<Pos2>,
    pub fog_polygon_points: Vec<Pos2>,
    fog_brush_points: Vec<Pos2>,
    fog_cache_key: Option<(i64, u64)>,
    fog_chunk_textures: HashMap<(i32, i32), TextureHandle>,
    fog_raster_count: u64,
    fog_brush_preview_key: Option<u64>,
    fog_brush_preview_tex: Option<(Rect, TextureHandle)>,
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
            selected_token_id: None,
            selected_token_ids: Vec::new(),
            active_turn_token_id: None,
            hovered_token_id: None,
            dragging_token_id: None,
            drag_grab_offset: Vec2::ZERO,
            drag_group_offsets: Vec::new(),
            drag_moved: false,
            ruler_start: None,
            ruler_end: None,
            marquee_start: None,
            marquee_end: None,
            selected_placement_id: None,
            dragging_placement_id: None,
            placement_drag_grab_offset: Vec2::ZERO,
            placement_drag_moved: false,
            move_tokens_with_map: false,
            drag_carried_tokens: Vec::new(),
            map_textures: HashMap::new(),
            map_thumbnails: HashMap::new(),
            token_textures: HashMap::new(),
            fog_mode: FogMode::Reveal,
            fog_shape: FogToolShape::Rect,
            fog_brush_radius: 64.0,
            fog_gm_opacity: 0.55,
            fog_preview_as_player: false,
            fog_viewer_is_gm: true,
            fog_owned_token_ids: Vec::new(),
            fog_rect_start: None,
            fog_rect_end: None,
            fog_polygon_points: Vec::new(),
            fog_brush_points: Vec::new(),
            fog_cache_key: None,
            fog_chunk_textures: HashMap::new(),
            fog_raster_count: 0,
            fog_brush_preview_key: None,
            fog_brush_preview_tex: None,
        }
    }
}

pub enum CanvasAction {
    TokenMoved { token_id: i64, x: f32, y: f32 },
    PlacementMoved { placement_id: i64, x: f32, y: f32 },
    FogOpCommitted(FogOp),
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

/// Decodes token image bytes, center-crops to square, resizes to `<= TOKEN_TEXTURE_MAX_DIMENSION`,
/// and applies a smooth circular alpha mask.
pub fn decode_circular_token_image(hash: &str, bytes: &[u8]) -> Result<DecodedMapImage, String> {
    let decoded =
        atelier_core::assets::decode_map_dynamic_image(bytes).map_err(|e| e.to_string())?;
    let (w, h) = (decoded.width(), decoded.height());
    let side = w.min(h).max(1);
    let mut square = decoded.crop_imm((w - side) / 2, (h - side) / 2, side, side);
    if side > TOKEN_TEXTURE_MAX_DIMENSION {
        square = square.resize_exact(
            TOKEN_TEXTURE_MAX_DIMENSION,
            TOKEN_TEXTURE_MAX_DIMENSION,
            image::imageops::FilterType::Triangle,
        );
    }
    let mut rgba = square.to_rgba8();
    let (rw, rh) = (rgba.width() as f32, rgba.height() as f32);
    let cx = rw * 0.5;
    let cy = rh * 0.5;
    let radius = cx.min(cy) - 0.5;
    for (px, py, pixel) in rgba.enumerate_pixels_mut() {
        let dx = px as f32 + 0.5 - cx;
        let dy = py as f32 + 0.5 - cy;
        let dist = (dx * dx + dy * dy).sqrt();
        let mask = (radius + 0.5 - dist).clamp(0.0, 1.0);
        pixel.0[3] = ((pixel.0[3] as f32) * mask).round() as u8;
    }
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color_image = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Ok(DecodedMapImage {
        hash: hash.to_string(),
        size: [rgba.width(), rgba.height()],
        color_image,
    })
}

impl CanvasState {
    pub fn set_single_selected_token(&mut self, id: Option<i64>) {
        self.selected_token_id = id;
        self.selected_token_ids = id.into_iter().collect();
    }

    pub fn set_selected_tokens(&mut self, ids: Vec<i64>) {
        let mut unique = Vec::with_capacity(ids.len());
        for id in ids {
            if !unique.contains(&id) {
                unique.push(id);
            }
        }
        self.selected_token_id = (unique.len() == 1).then(|| unique[0]);
        self.selected_token_ids = unique;
    }

    pub fn clear_token_selection(&mut self) {
        self.selected_token_id = None;
        self.selected_token_ids.clear();
    }

    pub fn is_token_selected(&self, id: i64) -> bool {
        self.selected_token_id == Some(id) || self.selected_token_ids.contains(&id)
    }

    pub fn effective_selected_token_ids(&self) -> Vec<i64> {
        if self.selected_token_ids.len() > 1 {
            self.selected_token_ids.clone()
        } else if let Some(id) = self.selected_token_id {
            vec![id]
        } else {
            self.selected_token_ids.clone()
        }
    }

    pub fn upload_decoded_token_image(&mut self, ctx: &egui::Context, decoded: DecodedMapImage) {
        let hash = decoded.hash.clone();
        let texture = ctx.load_texture(
            format!("token_img_{hash}"),
            decoded.color_image,
            egui::TextureOptions::LINEAR,
        );
        self.token_textures.insert(
            hash,
            CachedMapTexture {
                texture,
                size: decoded.size,
            },
        );
    }

    pub fn clear_placement_selection(&mut self) {
        self.selected_placement_id = None;
        self.dragging_placement_id = None;
        self.placement_drag_grab_offset = Vec2::ZERO;
        self.placement_drag_moved = false;
        self.move_tokens_with_map = false;
        self.drag_carried_tokens.clear();
    }

    pub fn clear_fog_draft(&mut self) {
        self.fog_rect_start = None;
        self.fog_rect_end = None;
        self.fog_polygon_points.clear();
        self.fog_brush_points.clear();
        self.fog_brush_preview_key = None;
        self.fog_brush_preview_tex = None;
    }

    #[cfg(test)]
    pub fn fog_raster_count(&self) -> u64 {
        self.fog_raster_count
    }

    #[cfg(test)]
    pub fn fog_chunk_cache_len(&self) -> usize {
        self.fog_chunk_textures.len()
    }

    pub fn retain_map_textures(&mut self, keep_hashes: &[String]) {
        self.map_textures
            .retain(|hash, _| keep_hashes.contains(hash));
    }

    pub fn upload_decoded_map(&mut self, ctx: &egui::Context, decoded: DecodedMapImage) {
        let hash = decoded.hash.clone();
        let texture = ctx.load_texture(
            format!("battlemap_{hash}"),
            decoded.color_image,
            egui::TextureOptions::LINEAR,
        );
        self.map_textures.insert(
            hash,
            CachedMapTexture {
                texture,
                size: decoded.size,
            },
        );
    }

    pub fn upload_decoded_thumbnail(&mut self, ctx: &egui::Context, decoded: DecodedMapImage) {
        let hash = decoded.hash.clone();
        let texture = ctx.load_texture(
            format!("map_thumb_{hash}"),
            decoded.color_image,
            egui::TextureOptions::LINEAR,
        );
        self.map_thumbnails.insert(
            hash,
            CachedMapTexture {
                texture,
                size: decoded.size,
            },
        );
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        scene: &mut SceneRecord,
        maps: &[MapRecord],
        tokens: &mut [TokenRecord],
        allow_map_edit: bool,
    ) -> Vec<CanvasAction> {
        let mut actions = Vec::new();
        let available = ui.available_size();
        let (rect, response) = ui.allocate_exact_size(available, Sense::click_and_drag());
        let painter = ui.painter_at(rect);

        painter.rect_filled(rect, 0.0, theme::bg_canvas());

        if !allow_map_edit && self.tool == CanvasTool::Fog {
            self.tool = CanvasTool::Select;
        }
        if !allow_map_edit
            || self.tool != CanvasTool::Select
            || self
                .selected_placement_id
                .is_some_and(|pid| !scene.placements.iter().any(|p| p.id == pid))
        {
            self.clear_placement_selection();
        }
        if allow_map_edit
            && self.selected_placement_id.is_some()
            && ui.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.clear_placement_selection();
        }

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

        // Draw active-scene map placements in ascending z-order with per-map clipped grids.
        for placement in &scene.placements {
            let Some(map) = maps.iter().find(|m| m.id == placement.map_id) else {
                continue;
            };
            let (min_x, min_y, max_x, max_y) = placement.world_bounds(map);
            let s_min = self.camera.world_to_screen(Pos2::new(min_x, min_y), rect);
            let s_max = self.camera.world_to_screen(Pos2::new(max_x, max_y), rect);
            let map_rect = Rect::from_min_max(s_min, s_max);
            if !map_rect.intersects(rect) {
                continue;
            }
            if let Some(tex) = self.map_textures.get(&map.asset_hash) {
                painter.image(
                    tex.texture.id(),
                    map_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else {
                painter.rect_filled(map_rect, 0.0, theme::bg_panel());
                painter.rect_stroke(
                    map_rect,
                    0.0,
                    Stroke::new(1.0_f32, theme::border_subtle()),
                    StrokeKind::Inside,
                );
                painter.text(
                    map_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("Loading '{}'...", map.name),
                    FontId::proportional(13.0),
                    theme::text_muted(),
                );
            }

            if !placement.is_gridless() {
                let clip = map_rect.intersect(rect);
                if clip.width() > 0.0 && clip.height() > 0.0 {
                    let eff_scale = placement.scale.clamp(MIN_MAP_SCALE, MAX_MAP_SCALE);
                    let eff_size = (placement.grid_size * eff_scale).max(8.0);
                    let eff_ox = placement.x + placement.grid_offset_x * eff_scale;
                    let eff_oy = placement.y + placement.grid_offset_y * eff_scale;
                    draw_clipped_grid(
                        &painter.with_clip_rect(clip),
                        rect,
                        &self.camera,
                        placement.grid_kind,
                        eff_size,
                        eff_ox,
                        eff_oy,
                    );
                }
            }

            if allow_map_edit && self.selected_placement_id == Some(placement.id) {
                painter.rect_stroke(
                    map_rect,
                    0.0,
                    Stroke::new(2.5_f32, theme::accent()),
                    StrokeKind::Outside,
                );
                for corner in [
                    map_rect.left_top(),
                    map_rect.right_top(),
                    map_rect.left_bottom(),
                    map_rect.right_bottom(),
                ] {
                    painter.circle_filled(corner, 4.5, theme::accent());
                }
            }
        }

        // Primary pointer interactions (Select/Drag token, GM double-click map, or Ruler).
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
        if self.tool != CanvasTool::AreaSelect || space_held {
            self.marquee_start = None;
            self.marquee_end = None;
        }
        if self.tool != CanvasTool::Fog || space_held {
            self.clear_fog_draft();
        }
        if space_held || !matches!(self.tool, CanvasTool::Select | CanvasTool::AreaSelect) {
            self.hovered_token_id = None;
        }
        if !space_held {
            match self.tool {
                CanvasTool::Select => {
                    self.handle_select_input(
                        &response,
                        rect,
                        scene,
                        maps,
                        tokens,
                        allow_map_edit,
                        primary_down,
                        primary_pressed,
                        press_origin,
                        pointer_latest,
                        &mut actions,
                    );
                    if self.dragging_token_id.is_some() || self.dragging_placement_id.is_some() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    } else if self.hovered_token_id.is_some() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                    } else if allow_map_edit
                        && self.selected_placement_id.is_some_and(|sel_id| {
                            response.hover_pos().is_some_and(|pos| {
                                let w = self.camera.screen_to_world(pos, rect);
                                scene
                                    .placements
                                    .iter()
                                    .find(|p| p.id == sel_id)
                                    .and_then(|p| {
                                        maps.iter().find(|m| m.id == p.map_id).map(|m| {
                                            let (a, b, c, d) = p.world_bounds(m);
                                            w.x >= a && w.x <= c && w.y >= b && w.y <= d
                                        })
                                    })
                                    .unwrap_or(false)
                            })
                        })
                    {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
                    }
                }
                CanvasTool::AreaSelect => {
                    self.handle_area_select_input(
                        &response,
                        rect,
                        scene,
                        maps,
                        tokens,
                        primary_down,
                        primary_pressed,
                        press_origin,
                        pointer_latest,
                        &mut actions,
                    );
                    if self.dragging_token_id.is_some() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    } else if self.marquee_start.is_some() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                    } else if self.hovered_token_id.is_some() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                    }
                }
                CanvasTool::Ruler => {
                    let alt_held = ui.input(|i| i.modifiers.alt);
                    let start_world = press_origin
                        .or_else(|| response.interact_pointer_pos())
                        .map(|pos| self.camera.screen_to_world(pos, rect))
                        .map(|world| self.snap_ruler_world(world, scene, maps, alt_held));
                    let pointer_world = response
                        .interact_pointer_pos()
                        .map(|pos| self.camera.screen_to_world(pos, rect))
                        .map(|world| self.snap_ruler_world(world, scene, maps, alt_held));
                    if response.drag_started_by(egui::PointerButton::Primary) {
                        self.update_ruler_state(primary_down, true, false, start_world);
                        if let Some(end) = pointer_world {
                            self.ruler_end = Some(end);
                        }
                    } else {
                        self.update_ruler_state(
                            primary_down,
                            false,
                            response.drag_stopped_by(egui::PointerButton::Primary),
                            pointer_world,
                        );
                    }
                }
                CanvasTool::Fog => {
                    let (alt_held, enter_pressed, esc_pressed) = ui.input(|i| {
                        (
                            i.modifiers.alt,
                            i.key_pressed(egui::Key::Enter),
                            i.key_pressed(egui::Key::Escape),
                        )
                    });
                    self.handle_fog_input(
                        &response,
                        rect,
                        scene,
                        maps,
                        primary_down,
                        primary_pressed,
                        press_origin,
                        pointer_latest,
                        alt_held,
                        enter_pressed,
                        esc_pressed,
                        &mut actions,
                    );
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                }
            }
        }

        let selected_ids = self.effective_selected_token_ids();
        let player_like_fog = !self.fog_viewer_is_gm || self.fog_preview_as_player;
        if scene.fog.enabled && player_like_fog {
            let mut non_owned_visible: Vec<TokenRecord> = Vec::new();
            let mut owned_visible: Vec<TokenRecord> = Vec::new();
            for t in tokens.iter().filter(|t| t.scene_id == scene.id) {
                if !t.visible_to_players {
                    continue;
                }
                if self.fog_owned_token_ids.contains(&t.id) {
                    owned_visible.push(t.clone());
                } else if scene.fog.is_point_revealed(t.x, t.y) {
                    non_owned_visible.push(t.clone());
                }
            }
            draw_tokens(
                &painter,
                rect,
                &self.camera,
                scene,
                maps,
                &non_owned_visible,
                &selected_ids,
                self.hovered_token_id,
                self.active_turn_token_id,
                &self.token_textures,
            );
            let opaque_tint = Color32::from_rgb(10, 12, 18);
            self.draw_fog_overlay(ui.ctx(), &painter, rect, scene, opaque_tint);
            draw_tokens(
                &painter,
                rect,
                &self.camera,
                scene,
                maps,
                &owned_visible,
                &selected_ids,
                self.hovered_token_id,
                self.active_turn_token_id,
                &self.token_textures,
            );
        } else {
            draw_tokens(
                &painter,
                rect,
                &self.camera,
                scene,
                maps,
                tokens,
                &selected_ids,
                self.hovered_token_id,
                self.active_turn_token_id,
                &self.token_textures,
            );
            if scene.fog.enabled {
                let alpha = (self.fog_gm_opacity.clamp(0.15, 0.90) * 255.0).round() as u8;
                let gm_tint = Color32::from_rgba_unmultiplied(10, 12, 18, alpha);
                self.draw_fog_overlay(ui.ctx(), &painter, rect, scene, gm_tint);
            }
        }

        if self.tool == CanvasTool::Fog && !space_held {
            let alt_held = ui.input(|i| i.modifiers.alt);
            self.draw_fog_tool_preview(
                ui.ctx(),
                &painter,
                rect,
                response.hover_pos(),
                pointer_latest,
                scene,
                maps,
                alt_held,
            );
        }

        if let (Some(a), Some(b)) = (self.marquee_start, self.marquee_end) {
            let screen_a = self.camera.world_to_screen(a, rect);
            let screen_b = self.camera.world_to_screen(b, rect);
            let marquee_rect = Rect::from_two_pos(screen_a, screen_b);
            painter.rect_filled(
                marquee_rect,
                0.0,
                Color32::from_rgba_unmultiplied(
                    theme::accent_secondary().r(),
                    theme::accent_secondary().g(),
                    theme::accent_secondary().b(),
                    40,
                ),
            );
            painter.rect_stroke(
                marquee_rect,
                0.0,
                Stroke::new(1.5_f32, theme::accent_secondary()),
                StrokeKind::Inside,
            );
        }

        if let (Some(a), Some(b)) = (self.ruler_start, self.ruler_end) {
            draw_ruler(&painter, rect, &self.camera, scene, maps, a, b);
        } else if self.tool == CanvasTool::Ruler
            && !space_held
            && self.snap_to_grid
            && !ui.input(|i| i.modifiers.alt)
        {
            if let Some(hp) = response.hover_pos() {
                let world = self.camera.screen_to_world(hp, rect);
                if scene
                    .topmost_placement_at(maps, world.x, world.y)
                    .is_some_and(|(p, _)| !p.is_gridless())
                {
                    let snapped = self.snap_ruler_world(world, scene, maps, false);
                    let sp = self.camera.world_to_screen(snapped, rect);
                    let gold = theme::ruler_gold();
                    painter.circle_filled(
                        sp,
                        4.5,
                        Color32::from_rgba_unmultiplied(gold.r(), gold.g(), gold.b(), 120),
                    );
                    painter.circle_stroke(sp, 4.5, Stroke::new(1.5_f32, gold));
                }
            }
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
        maps: &[MapRecord],
        free_measure: bool,
    ) -> Pos2 {
        if free_measure || !self.snap_to_grid {
            return world;
        }
        let Some((placement, _)) = scene.topmost_placement_at(maps, world.x, world.y) else {
            return world;
        };
        if placement.is_gridless() {
            return world;
        }
        let eff_scale = placement.scale.clamp(MIN_MAP_SCALE, MAX_MAP_SCALE);
        let eff_size = (placement.grid_size * eff_scale).max(8.0);
        let eff_ox = placement.x + placement.grid_offset_x * eff_scale;
        let eff_oy = placement.y + placement.grid_offset_y * eff_scale;
        let (sx, sy) = snap_to_nearest_center_or_vertex(
            world.x,
            world.y,
            placement.grid_kind,
            eff_size,
            eff_ox,
            eff_oy,
        );
        Pos2::new(sx, sy)
    }

    pub fn clear_ruler(&mut self) {
        self.ruler_start = None;
        self.ruler_end = None;
    }

    fn snap_fog_world(
        &self,
        world: Pos2,
        scene: &SceneRecord,
        maps: &[MapRecord],
        alt_held: bool,
    ) -> Pos2 {
        snap_fog_world_with(&self.camera, self.snap_to_grid, world, scene, maps, alt_held)
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_fog_input(
        &mut self,
        response: &egui::Response,
        rect: Rect,
        scene: &SceneRecord,
        maps: &[MapRecord],
        primary_down: bool,
        primary_pressed: bool,
        press_origin: Option<Pos2>,
        pointer_latest: Option<Pos2>,
        alt_held: bool,
        enter_pressed: bool,
        esc_pressed: bool,
        actions: &mut Vec<CanvasAction>,
    ) {
        if esc_pressed {
            self.clear_fog_draft();
            return;
        }
        if !scene.fog.enabled {
            self.clear_fog_draft();
            return;
        }
        let snap_to_grid = self.snap_to_grid;
        let camera = self.camera;
        let to_world = |spos: Pos2, snap: bool| {
            let w = camera.screen_to_world(spos, rect);
            if snap {
                snap_fog_world_with(&camera, snap_to_grid, w, scene, maps, alt_held)
            } else {
                w
            }
        };
        match self.fog_shape {
            FogToolShape::Rect => {
                if (primary_pressed && response.hovered())
                    || (response.drag_started_by(egui::PointerButton::Primary)
                        && self.fog_rect_start.is_none())
                {
                    if let Some(spos) = press_origin.or_else(|| response.interact_pointer_pos()) {
                        let w = to_world(spos, true);
                        self.fog_rect_start = Some(w);
                        self.fog_rect_end = Some(w);
                    }
                }
                if primary_down {
                    if self.fog_rect_start.is_some() {
                        if let Some(spos) = response.interact_pointer_pos().or(pointer_latest) {
                            self.fog_rect_end = Some(to_world(spos, true));
                        }
                    }
                } else if let (Some(a), Some(b)) =
                    (self.fog_rect_start.take(), self.fog_rect_end.take())
                {
                    let screen_span = ((b.x - a.x).abs().max((b.y - a.y).abs())) * self.camera.zoom;
                    if screen_span > 4.0 {
                        actions.push(CanvasAction::FogOpCommitted(FogOp {
                            mode: self.fog_mode,
                            shape: FogShape::Rect {
                                min_x: a.x.min(b.x),
                                min_y: a.y.min(b.y),
                                max_x: a.x.max(b.x),
                                max_y: a.y.max(b.y),
                            },
                        }));
                    }
                }
            }
            FogToolShape::Polygon => {
                if enter_pressed && self.fog_polygon_points.len() >= 3 {
                    let pts = self
                        .fog_polygon_points
                        .drain(..)
                        .map(|p| [p.x, p.y])
                        .collect();
                    actions.push(CanvasAction::FogOpCommitted(FogOp {
                        mode: self.fog_mode,
                        shape: FogShape::Polygon { points: pts },
                    }));
                    return;
                }
                if response.double_clicked_by(egui::PointerButton::Primary)
                    && self.fog_polygon_points.len() >= 3
                {
                    let pts = self
                        .fog_polygon_points
                        .drain(..)
                        .map(|p| [p.x, p.y])
                        .collect();
                    actions.push(CanvasAction::FogOpCommitted(FogOp {
                        mode: self.fog_mode,
                        shape: FogShape::Polygon { points: pts },
                    }));
                    return;
                }
                if response.clicked_by(egui::PointerButton::Primary) {
                    if let Some(spos) = press_origin.or_else(|| response.interact_pointer_pos()) {
                        let w = to_world(spos, true);
                        let close_hit = self.fog_polygon_points.len() >= 3 && {
                            let first_s =
                                self.camera.world_to_screen(self.fog_polygon_points[0], rect);
                            (first_s - spos).length() <= 12.0
                        };
                        if close_hit {
                            let pts = self
                                .fog_polygon_points
                                .drain(..)
                                .map(|p| [p.x, p.y])
                                .collect();
                            actions.push(CanvasAction::FogOpCommitted(FogOp {
                                mode: self.fog_mode,
                                shape: FogShape::Polygon { points: pts },
                            }));
                        } else {
                            self.fog_polygon_points.push(w);
                        }
                    }
                }
            }
            FogToolShape::Brush => {
                let radius = self.fog_brush_radius.clamp(
                    atelier_core::fog::MIN_BRUSH_RADIUS,
                    atelier_core::fog::MAX_BRUSH_RADIUS,
                );
                let min_step = (radius * 0.12).clamp(2.0, 16.0);
                let min_step_sq = min_step * min_step;
                if (primary_pressed && response.hovered())
                    || (response.drag_started_by(egui::PointerButton::Primary)
                        && self.fog_brush_points.is_empty())
                {
                    if let Some(spos) = press_origin.or_else(|| response.interact_pointer_pos()) {
                        let w = to_world(spos, false);
                        self.fog_brush_points.clear();
                        self.fog_brush_points.push(w);
                    }
                }
                if primary_down {
                    if !self.fog_brush_points.is_empty() {
                        if let Some(spos) = response.interact_pointer_pos().or(pointer_latest) {
                            let w = to_world(spos, false);
                            let last = *self.fog_brush_points.last().unwrap();
                            if (w - last).length_sq() >= min_step_sq {
                                self.fog_brush_points.push(w);
                            }
                        }
                    }
                } else if !self.fog_brush_points.is_empty() {
                    let pts = self
                        .fog_brush_points
                        .drain(..)
                        .map(|p| [p.x, p.y])
                        .collect();
                    actions.push(CanvasAction::FogOpCommitted(FogOp {
                        mode: self.fog_mode,
                        shape: FogShape::Brush {
                            points: pts,
                            radius,
                        },
                    }));
                }
            }
        }
    }

    fn draw_fog_overlay(
        &mut self,
        ctx: &egui::Context,
        painter: &egui::Painter,
        rect: Rect,
        scene: &SceneRecord,
        tint: Color32,
    ) {
        let key = (scene.id, scene.fog.cache_hash());
        if self.fog_cache_key != Some(key) {
            self.fog_chunk_textures.clear();
            self.fog_cache_key = Some(key);
        }

        let op_bounds: Vec<(usize, (f32, f32, f32, f32))> = scene
            .fog
            .ops
            .iter()
            .enumerate()
            .filter_map(|(idx, op)| op.shape.bounds().map(|b| (idx, b)))
            .collect();

        let world_min = self.camera.screen_to_world(rect.min, rect);
        let world_max = self.camera.screen_to_world(rect.max, rect);
        let cx_min = (world_min.x / FOG_CHUNK_WORLD_SIZE).floor() as i32;
        let cx_max = (world_max.x / FOG_CHUNK_WORLD_SIZE).floor() as i32;
        let cy_min = (world_min.y / FOG_CHUNK_WORLD_SIZE).floor() as i32;
        let cy_max = (world_max.y / FOG_CHUNK_WORLD_SIZE).floor() as i32;
        let full_uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));

        for cy in cy_min..=cy_max {
            for cx in cx_min..=cx_max {
                let wx0 = cx as f32 * FOG_CHUNK_WORLD_SIZE;
                let wy0 = cy as f32 * FOG_CHUNK_WORLD_SIZE;
                let wx1 = wx0 + FOG_CHUNK_WORLD_SIZE;
                let wy1 = wy0 + FOG_CHUNK_WORLD_SIZE;
                let s0 = self.camera.world_to_screen(Pos2::new(wx0, wy0), rect);
                let s1 = self.camera.world_to_screen(Pos2::new(wx1, wy1), rect);
                let chunk_rect = Rect::from_min_max(s0, s1);

                let local_op_indices: Vec<usize> = op_bounds
                    .iter()
                    .filter(|(_, (bx0, by0, bx1, by1))| {
                        *bx0 - FOG_AA_WIDTH <= wx1
                            && *bx1 + FOG_AA_WIDTH >= wx0
                            && *by0 - FOG_AA_WIDTH <= wy1
                            && *by1 + FOG_AA_WIDTH >= wy0
                    })
                    .map(|(idx, _)| *idx)
                    .collect();

                if local_op_indices.is_empty() {
                    if scene.fog.default_hidden {
                        painter.rect_filled(chunk_rect, 0.0, tint);
                    }
                    continue;
                }

                let chunk_key = (cx, cy);
                if !self.fog_chunk_textures.contains_key(&chunk_key) {
                    if self.fog_chunk_textures.len() >= MAX_FOG_CACHED_CHUNKS {
                        self.fog_chunk_textures.clear();
                    }
                    let img = rasterize_fog_chunk(&scene.fog, &local_op_indices, wx0, wy0);
                    let opts = egui::TextureOptions {
                        magnification: egui::TextureFilter::Linear,
                        minification: egui::TextureFilter::Linear,
                        wrap_mode: egui::TextureWrapMode::ClampToEdge,
                        mipmap_mode: None,
                    };
                    let handle = ctx.load_texture(
                        format!("fog_{}_{}_{}_{}", scene.id, key.1, cx, cy),
                        img,
                        opts,
                    );
                    self.fog_chunk_textures.insert(chunk_key, handle);
                    self.fog_raster_count += 1;
                }
                if let Some(tex) = self.fog_chunk_textures.get(&chunk_key) {
                    painter.image(tex.id(), chunk_rect, full_uv, tint);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_fog_tool_preview(
        &mut self,
        ctx: &egui::Context,
        painter: &egui::Painter,
        rect: Rect,
        hover_pos: Option<Pos2>,
        pointer_latest: Option<Pos2>,
        scene: &SceneRecord,
        maps: &[MapRecord],
        alt_held: bool,
    ) {
        let accent = match self.fog_mode {
            FogMode::Reveal => theme::status_ok(),
            FogMode::Hide => Color32::from_rgb(239, 68, 68),
        };
        let fill = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 45);
        let brush_fill = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 115);
        let stroke = Stroke::new(2.0_f32, accent);

        match self.fog_shape {
            FogToolShape::Rect => {
                if let (Some(a), Some(b)) = (self.fog_rect_start, self.fog_rect_end) {
                    let sa = self.camera.world_to_screen(a, rect);
                    let sb = self.camera.world_to_screen(b, rect);
                    let r = Rect::from_two_pos(sa, sb);
                    painter.rect_filled(r, 0.0, fill);
                    painter.rect_stroke(r, 0.0, stroke, StrokeKind::Inside);
                }
            }
            FogToolShape::Polygon => {
                if !self.fog_polygon_points.is_empty() {
                    let screen_pts: Vec<Pos2> = self
                        .fog_polygon_points
                        .iter()
                        .map(|p| self.camera.world_to_screen(*p, rect))
                        .collect();
                    for seg in screen_pts.windows(2) {
                        painter.line_segment([seg[0], seg[1]], stroke);
                    }
                    if let Some(hp) = hover_pos {
                        let snapped = self.snap_fog_world(
                            self.camera.screen_to_world(hp, rect),
                            scene,
                            maps,
                            alt_held,
                        );
                        let shp = self.camera.world_to_screen(snapped, rect);
                        painter.line_segment([*screen_pts.last().unwrap(), shp], stroke);
                        if screen_pts.len() >= 3 && (screen_pts[0] - hp).length() <= 12.0 {
                            painter.circle_stroke(screen_pts[0], 9.0, stroke);
                        }
                    }
                    for sp in &screen_pts {
                        painter.circle_filled(*sp, 3.5, accent);
                    }
                }
            }
            FogToolShape::Brush => {
                let r_world = self.fog_brush_radius.clamp(
                    atelier_core::fog::MIN_BRUSH_RADIUS,
                    atelier_core::fog::MAX_BRUSH_RADIUS,
                );
                let r_screen = r_world * self.camera.zoom;
                let cursor_screen = hover_pos.or(pointer_latest);
                if self.fog_brush_points.is_empty() {
                    self.fog_brush_preview_key = None;
                    self.fog_brush_preview_tex = None;
                    if let Some(hp) = hover_pos {
                        painter.circle_filled(hp, r_screen, brush_fill);
                        painter.circle_stroke(hp, r_screen, stroke);
                    }
                } else {
                    let mut preview_pts: Vec<[f32; 2]> =
                        self.fog_brush_points.iter().map(|p| [p.x, p.y]).collect();
                    if let Some(cs) = cursor_screen {
                        let cw = self.camera.screen_to_world(cs, rect);
                        let last = *preview_pts.last().unwrap();
                        let dx = cw.x - last[0];
                        let dy = cw.y - last[1];
                        if dx * dx + dy * dy > 0.25 {
                            preview_pts.push([cw.x, cw.y]);
                        }
                    }
                    let (mut min_x, mut min_y, mut max_x, mut max_y) = (
                        preview_pts[0][0],
                        preview_pts[0][1],
                        preview_pts[0][0],
                        preview_pts[0][1],
                    );
                    for p in &preview_pts[1..] {
                        min_x = min_x.min(p[0]);
                        min_y = min_y.min(p[1]);
                        max_x = max_x.max(p[0]);
                        max_y = max_y.max(p[1]);
                    }
                    let pad = r_world + FOG_AA_WIDTH;
                    let vp_min = self.camera.screen_to_world(rect.min, rect);
                    let vp_max = self.camera.screen_to_world(rect.max, rect);
                    let wx0 = (min_x - pad).max(vp_min.x - FOG_AA_WIDTH);
                    let wy0 = (min_y - pad).max(vp_min.y - FOG_AA_WIDTH);
                    let wx1 = (max_x + pad).min(vp_max.x + FOG_AA_WIDTH);
                    let wy1 = (max_y + pad).min(vp_max.y + FOG_AA_WIDTH);

                    if wx1 > wx0 && wy1 > wy0 {
                        let key = brush_preview_hash(
                            &preview_pts,
                            r_world,
                            wx0,
                            wy0,
                            wx1,
                            wy1,
                        );
                        if self.fog_brush_preview_key != Some(key) {
                            let img = rasterize_brush_preview(&preview_pts, r_world, wx0, wy0, wx1, wy1);
                            let opts = egui::TextureOptions {
                                magnification: egui::TextureFilter::Linear,
                                minification: egui::TextureFilter::Linear,
                                wrap_mode: egui::TextureWrapMode::ClampToEdge,
                                mipmap_mode: None,
                            };
                            let tex = ctx.load_texture("fog_brush_preview_active", img, opts);
                            let world_rect = Rect::from_min_max(
                                Pos2::new(wx0, wy0),
                                Pos2::new(wx1, wy1),
                            );
                            self.fog_brush_preview_tex = Some((world_rect, tex));
                            self.fog_brush_preview_key = Some(key);
                        }
                        if let Some((world_rect, tex)) = &self.fog_brush_preview_tex {
                            let s0 = self.camera.world_to_screen(world_rect.min, rect);
                            let s1 = self.camera.world_to_screen(world_rect.max, rect);
                            let screen_rect = Rect::from_min_max(s0, s1);
                            painter.image(
                                tex.id(),
                                screen_rect,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                brush_fill,
                            );
                        }
                    }
                    if let Some(hp) = cursor_screen {
                        painter.circle_stroke(hp, r_screen, stroke);
                    }
                }
            }
        }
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
    fn handle_select_input(
        &mut self,
        response: &egui::Response,
        rect: Rect,
        scene: &mut SceneRecord,
        maps: &[MapRecord],
        tokens: &mut [TokenRecord],
        allow_map_edit: bool,
        primary_down: bool,
        primary_pressed: bool,
        press_origin: Option<Pos2>,
        pointer_latest: Option<Pos2>,
        actions: &mut Vec<CanvasAction>,
    ) {
        let fog_player_filter = scene.fog.enabled && !self.fog_viewer_is_gm;
        let owned_ids = self.fog_owned_token_ids.clone();
        self.hovered_token_id = response.hover_pos().and_then(|pos| {
            let world = self.camera.screen_to_world(pos, rect);
            let cell = token_cell_size(scene, maps, world.x, world.y);
            pick_visible_scene_token(tokens, scene, cell, self.camera.zoom, world, fog_player_filter, &owned_ids)
        });

        // GM-only double-click on a placed map (when no token is under cursor) selects it for editing.
        if allow_map_edit && response.double_clicked_by(egui::PointerButton::Primary) {
            if let Some(pos) = response.interact_pointer_pos().or(press_origin) {
                let world = self.camera.screen_to_world(pos, rect);
                let cell = token_cell_size(scene, maps, world.x, world.y);
                if pick_visible_scene_token(tokens, scene, cell, self.camera.zoom, world, fog_player_filter, &owned_ids).is_none() {
                    if let Some((p, _)) = scene.topmost_placement_at(maps, world.x, world.y) {
                        self.selected_placement_id = Some(p.id);
                        self.dragging_placement_id = None;
                        self.placement_drag_moved = false;
                        self.move_tokens_with_map = false;
                        self.drag_carried_tokens.clear();
                        self.clear_token_selection();
                    } else {
                        self.clear_placement_selection();
                    }
                    return;
                }
            }
        }

        // Acquire grab on initial press; tokens always take precedence over placed maps.
        if (primary_pressed && response.hovered())
            || (response.drag_started_by(egui::PointerButton::Primary)
                && self.dragging_token_id.is_none()
                && self.dragging_placement_id.is_none())
        {
            if let Some(screen_pos) = press_origin.or_else(|| response.interact_pointer_pos()) {
                let world = self.camera.screen_to_world(screen_pos, rect);
                let cell = token_cell_size(scene, maps, world.x, world.y);
                if let Some(hit_id) = pick_visible_scene_token(tokens, scene, cell, self.camera.zoom, world, fog_player_filter, &owned_ids) {
                    self.clear_placement_selection();
                    self.latch_token_grab(hit_id, world, tokens);
                } else if allow_map_edit {
                    if let Some(sel_id) = self.selected_placement_id {
                        let inside_selected = scene
                            .placements
                            .iter()
                            .find(|p| p.id == sel_id)
                            .and_then(|p| {
                                maps.iter().find(|m| m.id == p.map_id).map(|m| {
                                    let bounds = p.world_bounds(m);
                                    let inside = world.x >= bounds.0
                                        && world.x <= bounds.2
                                        && world.y >= bounds.1
                                        && world.y <= bounds.3;
                                    (p.x, p.y, bounds, inside)
                                })
                            });
                        if let Some((px, py, bounds, true)) = inside_selected {
                            self.begin_placement_grab(sel_id, px, py, bounds, world, scene.id, tokens);
                        } else {
                            self.clear_placement_selection();
                        }
                    }
                }
            }
        }

        if primary_down {
            if self.dragging_token_id.is_some() {
                if let Some(screen_pos) = response.interact_pointer_pos().or(pointer_latest) {
                    let world = self.camera.screen_to_world(screen_pos, rect);
                    if self.update_dragged_tokens(world, tokens) {
                        self.drag_moved = true;
                    }
                }
            } else if let Some(sel_id) = self.dragging_placement_id {
                if let Some(screen_pos) = response.interact_pointer_pos().or(pointer_latest) {
                    let world = self.camera.screen_to_world(screen_pos, rect);
                    if self.update_dragged_placement(sel_id, world, scene, tokens) {
                        self.placement_drag_moved = true;
                    }
                }
            }
        } else if self.dragging_token_id.is_some() {
            self.finish_token_grab(scene, maps, tokens, actions);
        } else if self.dragging_placement_id.is_some() {
            self.finish_placement_grab(scene, tokens, actions);
        }

        if response.clicked_by(egui::PointerButton::Primary)
            && !self.drag_moved
            && !self.placement_drag_moved
        {
            if let Some(pos) = press_origin.or_else(|| response.interact_pointer_pos()) {
                let world = self.camera.screen_to_world(pos, rect);
                let cell = token_cell_size(scene, maps, world.x, world.y);
                let hit = pick_visible_scene_token(tokens, scene, cell, self.camera.zoom, world, fog_player_filter, &owned_ids);
                if hit.is_some() {
                    self.clear_placement_selection();
                    self.set_single_selected_token(hit);
                } else if self.selected_placement_id.is_some_and(|sel_id| {
                    !scene
                        .placements
                        .iter()
                        .find(|p| p.id == sel_id)
                        .and_then(|p| maps.iter().find(|m| m.id == p.map_id).map(|m| p.world_bounds(m)))
                        .is_some_and(|(a, b, c, d)| {
                            world.x >= a && world.x <= c && world.y >= b && world.y <= d
                        })
                }) {
                    self.clear_placement_selection();
                } else {
                    self.set_single_selected_token(None);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn begin_placement_grab(
        &mut self,
        placement_id: i64,
        px: f32,
        py: f32,
        bounds: (f32, f32, f32, f32),
        world: Pos2,
        scene_id: i64,
        tokens: &[TokenRecord],
    ) {
        self.dragging_placement_id = Some(placement_id);
        self.placement_drag_grab_offset = world - Pos2::new(px, py);
        self.placement_drag_moved = false;
        self.drag_carried_tokens = if self.move_tokens_with_map {
            let (min_x, min_y, max_x, max_y) = bounds;
            tokens
                .iter()
                .filter(|t| {
                    t.scene_id == scene_id
                        && t.x >= min_x
                        && t.x <= max_x
                        && t.y >= min_y
                        && t.y <= max_y
                })
                .map(|t| (t.id, Vec2::new(t.x - px, t.y - py)))
                .collect()
        } else {
            Vec::new()
        };
    }

    fn update_dragged_placement(
        &self,
        placement_id: i64,
        pointer_world: Pos2,
        scene: &mut SceneRecord,
        tokens: &mut [TokenRecord],
    ) -> bool {
        let Some(p) = scene.placements.iter_mut().find(|p| p.id == placement_id) else {
            return false;
        };
        let target = pointer_world - self.placement_drag_grab_offset;
        if (p.x - target.x).abs() > 0.25 || (p.y - target.y).abs() > 0.25 {
            p.x = target.x;
            p.y = target.y;
            let (px, py) = (p.x, p.y);
            for &(tid, rel) in &self.drag_carried_tokens {
                if let Some(tok) = tokens.iter_mut().find(|t| t.id == tid) {
                    tok.x = px + rel.x;
                    tok.y = py + rel.y;
                }
            }
            return true;
        }
        false
    }

    fn finish_placement_grab(
        &mut self,
        scene: &SceneRecord,
        tokens: &[TokenRecord],
        actions: &mut Vec<CanvasAction>,
    ) {
        let Some(placement_id) = self.dragging_placement_id.take() else {
            return;
        };
        let moved = std::mem::take(&mut self.placement_drag_moved);
        let carried = std::mem::take(&mut self.drag_carried_tokens);
        self.placement_drag_grab_offset = Vec2::ZERO;
        if !moved {
            return;
        }
        if let Some(p) = scene.placements.iter().find(|p| p.id == placement_id) {
            actions.push(CanvasAction::PlacementMoved {
                placement_id,
                x: p.x,
                y: p.y,
            });
        }
        for (tid, _) in carried {
            if let Some(tok) = tokens.iter().find(|t| t.id == tid) {
                actions.push(CanvasAction::TokenMoved {
                    token_id: tid,
                    x: tok.x,
                    y: tok.y,
                });
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_area_select_input(
        &mut self,
        response: &egui::Response,
        rect: Rect,
        scene: &SceneRecord,
        maps: &[MapRecord],
        tokens: &mut [TokenRecord],
        primary_down: bool,
        primary_pressed: bool,
        press_origin: Option<Pos2>,
        pointer_latest: Option<Pos2>,
        actions: &mut Vec<CanvasAction>,
    ) {
        let fog_player_filter = scene.fog.enabled && !self.fog_viewer_is_gm;
        let owned_ids = self.fog_owned_token_ids.clone();
        self.hovered_token_id = response.hover_pos().and_then(|pos| {
            let world = self.camera.screen_to_world(pos, rect);
            let cell = token_cell_size(scene, maps, world.x, world.y);
            pick_visible_scene_token(tokens, scene, cell, self.camera.zoom, world, fog_player_filter, &owned_ids)
        });

        if (primary_pressed && response.hovered())
            || (response.drag_started_by(egui::PointerButton::Primary)
                && self.dragging_token_id.is_none()
                && self.marquee_start.is_none())
        {
            if let Some(screen_pos) = press_origin.or_else(|| response.interact_pointer_pos()) {
                let world = self.camera.screen_to_world(screen_pos, rect);
                let cell = token_cell_size(scene, maps, world.x, world.y);
                if let Some(hit_id) = pick_visible_scene_token(
                    tokens,
                    scene,
                    cell,
                    self.camera.zoom,
                    world,
                    fog_player_filter,
                    &owned_ids,
                ) {
                    if self.is_token_selected(hit_id) {
                        self.latch_token_grab(hit_id, world, tokens);
                    } else {
                        self.marquee_start = Some(world);
                        self.marquee_end = Some(world);
                    }
                } else {
                    self.marquee_start = Some(world);
                    self.marquee_end = Some(world);
                }
            }
        }

        if primary_down {
            if self.dragging_token_id.is_some() {
                if let Some(screen_pos) = response.interact_pointer_pos().or(pointer_latest) {
                    let world = self.camera.screen_to_world(screen_pos, rect);
                    if self.update_dragged_tokens(world, tokens) {
                        self.drag_moved = true;
                    }
                }
            } else if self.marquee_start.is_some() {
                if let Some(screen_pos) = response.interact_pointer_pos().or(pointer_latest) {
                    let world = self.camera.screen_to_world(screen_pos, rect);
                    self.marquee_end = Some(world);
                }
            }
        } else if self.dragging_token_id.is_some() {
            self.finish_token_grab(scene, maps, tokens, actions);
        } else if let (Some(a), Some(b)) = (self.marquee_start.take(), self.marquee_end.take()) {
            self.apply_marquee_selection(scene, maps, tokens, a, b);
        }
    }

    fn apply_marquee_selection(
        &mut self,
        scene: &SceneRecord,
        maps: &[MapRecord],
        tokens: &[TokenRecord],
        world_a: Pos2,
        world_b: Pos2,
    ) {
        let dist_px = (world_b - world_a).length() * self.camera.zoom;
        if dist_px > 4.0 {
            let marquee = Rect::from_two_pos(world_a, world_b);
            let ids = tokens
                .iter()
                .filter(|t| {
                    if t.scene_id != scene.id || !marquee.contains(Pos2::new(t.x, t.y)) {
                        return false;
                    }
                    if scene.fog.enabled && !self.fog_viewer_is_gm {
                        return t.visible_to_players
                            && (self.fog_owned_token_ids.contains(&t.id)
                                || scene.fog.is_point_revealed(t.x, t.y));
                    }
                    true
                })
                .map(|t| t.id)
                .collect();
            self.set_selected_tokens(ids);
        } else {
            let cell = token_cell_size(scene, maps, world_b.x, world_b.y);
            let hit = hit_test_filtered_tokens(
                tokens.iter().filter(|t| {
                    if t.scene_id != scene.id {
                        return false;
                    }
                    if scene.fog.enabled && !self.fog_viewer_is_gm {
                        return t.visible_to_players
                            && (self.fog_owned_token_ids.contains(&t.id)
                                || scene.fog.is_point_revealed(t.x, t.y));
                    }
                    true
                }),
                cell,
                self.camera.zoom,
                world_b,
            );
            self.set_single_selected_token(hit);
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

    #[cfg(test)]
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
        let selected = self.effective_selected_token_ids();
        let drag_ids: Vec<i64> = if selected.len() > 1 && selected.contains(&hit_id) {
            tokens
                .iter()
                .filter(|t| t.scene_id == token.scene_id && selected.contains(&t.id))
                .map(|t| t.id)
                .collect()
        } else {
            self.set_single_selected_token(Some(hit_id));
            vec![hit_id]
        };

        self.dragging_token_id = Some(hit_id);
        self.drag_grab_offset = world - Pos2::new(token.x, token.y);
        self.drag_group_offsets = drag_ids
            .into_iter()
            .filter_map(|id| {
                tokens
                    .iter()
                    .find(|t| t.id == id)
                    .map(|t| (id, world - Pos2::new(t.x, t.y)))
            })
            .collect();
        self.drag_moved = false;
        Some(hit_id)
    }

    #[cfg(test)]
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

    fn update_dragged_tokens(&self, pointer_world: Pos2, tokens: &mut [TokenRecord]) -> bool {
        if self.drag_group_offsets.is_empty() {
            let Some(drag_id) = self.dragging_token_id else {
                return false;
            };
            let Some(token) = tokens.iter_mut().find(|t| t.id == drag_id) else {
                return false;
            };
            let target = pointer_world - self.drag_grab_offset;
            if (token.x - target.x).abs() > 0.25 || (token.y - target.y).abs() > 0.25 {
                token.x = target.x;
                token.y = target.y;
                return true;
            }
            return false;
        }

        let mut any_moved = false;
        for &(tid, offset) in &self.drag_group_offsets {
            if let Some(token) = tokens.iter_mut().find(|t| t.id == tid) {
                let target = pointer_world - offset;
                if (token.x - target.x).abs() > 0.25 || (token.y - target.y).abs() > 0.25 {
                    token.x = target.x;
                    token.y = target.y;
                    any_moved = true;
                }
            }
        }
        any_moved
    }

    fn finish_token_grab(
        &mut self,
        scene: &SceneRecord,
        maps: &[MapRecord],
        tokens: &mut [TokenRecord],
        actions: &mut Vec<CanvasAction>,
    ) {
        let Some(drag_id) = self.dragging_token_id.take() else {
            return;
        };
        let moved = std::mem::take(&mut self.drag_moved);
        let group = std::mem::take(&mut self.drag_group_offsets);
        self.drag_grab_offset = Vec2::ZERO;
        if !moved {
            return;
        }
        let ids: Vec<i64> = if group.is_empty() {
            vec![drag_id]
        } else {
            group.into_iter().map(|(id, _)| id).collect()
        };
        for tid in ids {
            if let Some(token) = tokens.iter_mut().find(|t| t.id == tid) {
                if self.snap_to_grid {
                    if let Some((placement, _)) = scene.topmost_placement_at(maps, token.x, token.y) {
                        if !placement.is_gridless() {
                            let eff_scale = placement.scale.clamp(MIN_MAP_SCALE, MAX_MAP_SCALE);
                            let eff_size = (placement.grid_size * eff_scale).max(8.0);
                            let eff_ox = placement.x + placement.grid_offset_x * eff_scale;
                            let eff_oy = placement.y + placement.grid_offset_y * eff_scale;
                            let (sx, sy) = snap_to_cell_center(
                                token.x,
                                token.y,
                                placement.grid_kind,
                                eff_size,
                                eff_ox,
                                eff_oy,
                            );
                            token.x = sx;
                            token.y = sy;
                        }
                    }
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

fn snap_fog_world_with(
    _camera: &Camera2D,
    snap_to_grid: bool,
    world: Pos2,
    scene: &SceneRecord,
    maps: &[MapRecord],
    alt_held: bool,
) -> Pos2 {
    if alt_held || !snap_to_grid {
        return world;
    }
    let Some((placement, _)) = scene.topmost_placement_at(maps, world.x, world.y) else {
        return world;
    };
    if placement.is_gridless() {
        return world;
    }
    let eff_scale = placement.scale.clamp(MIN_MAP_SCALE, MAX_MAP_SCALE);
    let eff_size = (placement.grid_size * eff_scale).max(8.0);
    let eff_ox = placement.x + placement.grid_offset_x * eff_scale;
    let eff_oy = placement.y + placement.grid_offset_y * eff_scale;
    let (sx, sy) = snap_to_vertex(
        world.x,
        world.y,
        placement.grid_kind,
        eff_size,
        eff_ox,
        eff_oy,
    );
    Pos2::new(sx, sy)
}

fn pick_visible_scene_token(
    tokens: &[TokenRecord],
    scene: &SceneRecord,
    grid_size: f32,
    zoom: f32,
    world: Pos2,
    fog_player_filter: bool,
    owned_ids: &[i64],
) -> Option<i64> {
    hit_test_filtered_tokens(
        tokens.iter().filter(|t| {
            if t.scene_id != scene.id {
                return false;
            }
            if fog_player_filter {
                return t.visible_to_players
                    && (owned_ids.contains(&t.id) || scene.fog.is_point_revealed(t.x, t.y));
            }
            true
        }),
        grid_size,
        zoom,
        world,
    )
}

#[cfg(test)]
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

pub fn token_cell_size(scene: &SceneRecord, maps: &[MapRecord], wx: f32, wy: f32) -> f32 {
    if let Some((p, _)) = scene.topmost_placement_at(maps, wx, wy) {
        if !p.is_gridless() {
            let eff_scale = p.scale.clamp(MIN_MAP_SCALE, MAX_MAP_SCALE);
            return (p.grid_size * eff_scale).max(8.0);
        }
    }
    scene.default_grid_size.max(8.0)
}

fn draw_clipped_grid(
    painter: &egui::Painter,
    rect: Rect,
    camera: &Camera2D,
    grid_kind: GridKind,
    grid_size: f32,
    grid_offset_x: f32,
    grid_offset_y: f32,
) {
    let size = grid_size.max(8.0);
    if size * camera.zoom < 6.0 || grid_kind == GridKind::None {
        return;
    }

    let stroke = Stroke::new(1.0_f32, theme::grid_line());
    let clip = painter.clip_rect();
    let world_min = camera.screen_to_world(clip.min.max(rect.min), rect);
    let world_max = camera.screen_to_world(clip.max.min(rect.max), rect);

    match grid_kind {
        GridKind::None => {}
        GridKind::Square => {
            let start_col = ((world_min.x - grid_offset_x) / size).floor() as i32;
            let end_col = ((world_max.x - grid_offset_x) / size).ceil() as i32;
            let start_row = ((world_min.y - grid_offset_y) / size).floor() as i32;
            let end_row = ((world_max.y - grid_offset_y) / size).ceil() as i32;

            for col in start_col..=end_col {
                let wx = grid_offset_x + col as f32 * size;
                let top = camera.world_to_screen(Pos2::new(wx, world_min.y), rect);
                let bottom = camera.world_to_screen(Pos2::new(wx, world_max.y), rect);
                painter.line_segment([top, bottom], stroke);
            }
            for row in start_row..=end_row {
                let wy = grid_offset_y + row as f32 * size;
                let left = camera.world_to_screen(Pos2::new(world_min.x, wy), rect);
                let right = camera.world_to_screen(Pos2::new(world_max.x, wy), rect);
                painter.line_segment([left, right], stroke);
            }
        }
        GridKind::Hex => {
            let radius = size / 3.0_f32.sqrt();
            let row_h = radius * 1.5;
            let start_r = ((world_min.y - grid_offset_y) / row_h).floor() as i32 - 1;
            let end_r = ((world_max.y - grid_offset_y) / row_h).ceil() as i32 + 1;

            for r in start_r..=end_r {
                let row_shift = r as f32 * 0.5;
                let start_q =
                    (((world_min.x - grid_offset_x) / size) - row_shift).floor() as i32 - 1;
                let end_q =
                    (((world_max.x - grid_offset_x) / size) - row_shift).ceil() as i32 + 1;

                for q in start_q..=end_q {
                    let cx = grid_offset_x + size * (q as f32 + row_shift);
                    let cy = grid_offset_y + row_h * r as f32;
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

#[allow(clippy::too_many_arguments)]
fn draw_tokens(
    painter: &egui::Painter,
    rect: Rect,
    camera: &Camera2D,
    scene: &SceneRecord,
    maps: &[MapRecord],
    tokens: &[TokenRecord],
    selected_ids: &[i64],
    hovered_id: Option<i64>,
    active_turn_id: Option<i64>,
    token_textures: &HashMap<String, CachedMapTexture>,
) {
    for token in tokens.iter().filter(|t| t.scene_id == scene.id) {
        let cell = token_cell_size(scene, maps, token.x, token.y);
        let center = camera.world_to_screen(Pos2::new(token.x, token.y), rect);
        let radius = token.size.max(MIN_TOKEN_SIZE) * cell * 0.45 * camera.zoom;
        let base_fill = parse_hex_color(&token.color);
        let fill = if token.visible_to_players {
            base_fill
        } else {
            Color32::from_rgba_unmultiplied(base_fill.r(), base_fill.g(), base_fill.b(), 145)
        };
        let is_selected = selected_ids.contains(&token.id);
        let is_hovered = hovered_id == Some(token.id);
        let is_active_turn = active_turn_id == Some(token.id);

        if is_active_turn {
            painter.circle_stroke(
                center,
                radius + 6.5,
                Stroke::new(
                    4.0_f32,
                    Color32::from_rgba_unmultiplied(
                        theme::status_ok().r(),
                        theme::status_ok().g(),
                        theme::status_ok().b(),
                        70,
                    ),
                ),
            );
            painter.circle_stroke(
                center,
                radius + 5.0,
                Stroke::new(2.5_f32, theme::status_ok()),
            );
        }

        if is_selected {
            painter.circle_stroke(
                center,
                radius + 3.5,
                Stroke::new(2.0_f32, theme::accent()),
            );
        } else if is_hovered {
            painter.circle_stroke(
                center,
                radius + 3.0,
                Stroke::new(1.5_f32, theme::accent_secondary()),
            );
        }

        painter.circle_filled(
            center + Vec2::new(0.0, 2.0),
            radius,
            Color32::from_rgba_premultiplied(0, 0, 0, 95),
        );
        let token_tex = token
            .image_asset_hash
            .as_deref()
            .and_then(|hash| token_textures.get(hash));
        if let Some(tex) = token_tex {
            painter.circle_filled(center, radius, fill);
            let tint = if token.visible_to_players {
                Color32::WHITE
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 160)
            };
            let img_rect = Rect::from_center_size(center, Vec2::splat(radius * 2.0));
            painter.image(
                tex.texture.id(),
                img_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                tint,
            );
        } else {
            painter.circle_filled(center, radius, fill);
        }
        painter.circle_stroke(
            center,
            radius,
            Stroke::new(
                if is_selected { 2.0_f32 } else { 1.5_f32 },
                if is_selected {
                    theme::accent()
                } else if !token.visible_to_players {
                    theme::text_muted()
                } else {
                    theme::text_primary()
                },
            ),
        );

        if token_tex.is_none() && radius >= 12.0 {
            let initials = token_initials(&token.label);
            if !initials.is_empty() {
                painter.text(
                    center,
                    egui::Align2::CENTER_CENTER,
                    initials,
                    FontId::proportional((radius * 0.72).clamp(10.0, 18.0)),
                    theme::text_primary(),
                );
            }
        }

        if !token.visible_to_players && radius >= 8.0 {
            let badge_r = (radius * 0.34).clamp(8.0, 13.0);
            let badge_center = if radius >= 18.0 {
                center + Vec2::new(radius * 0.62, -radius * 0.62)
            } else {
                center
            };
            painter.circle_filled(badge_center, badge_r, theme::ruler_label_bg());
            painter.circle_stroke(
                badge_center,
                badge_r,
                Stroke::new(1.25_f32, theme::accent()),
            );
            painter.text(
                badge_center,
                egui::Align2::CENTER_CENTER,
                egui_phosphor::regular::EYE_SLASH,
                FontId::proportional((badge_r * 1.2).clamp(9.0, 15.0)),
                theme::accent(),
            );
        }

        let label_galley = painter.layout_no_wrap(
            token.label.clone(),
            FontId::proportional(12.0),
            theme::text_primary(),
        );
        let label_top = center + Vec2::new(0.0, radius + 7.0);
        let label_pos = Pos2::new(label_top.x - label_galley.size().x * 0.5, label_top.y);
        let pill = Rect::from_min_size(label_pos, label_galley.size()).expand2(Vec2::new(6.0, 2.0));
        painter.rect_filled(pill, CornerRadius::same(theme::RADIUS_CONTROL), theme::ruler_label_bg());
        painter.rect_stroke(
            pill,
            CornerRadius::same(theme::RADIUS_CONTROL),
            Stroke::new(1.0_f32, theme::border_subtle()),
            StrokeKind::Inside,
        );
        painter.galley(label_pos, label_galley, theme::text_primary());

        if let Some(bar) = &token.health_bar {
            if radius >= 10.0 {
                let ratio = bar.ratio.clamp(0.0, 1.0);
                let show_numbers = bar.current.is_some() && bar.max.is_some();
                let bar_w = (radius * 2.1).clamp(40.0, 96.0);
                let bar_h = if show_numbers { 14.0 } else { 7.0 };
                let bar_rect = Rect::from_min_size(
                    Pos2::new(center.x - bar_w * 0.5, center.y - radius - 6.0 - bar_h),
                    Vec2::new(bar_w, bar_h),
                );
                let bar_radius = CornerRadius::same(3);
                painter.rect_filled(bar_rect, bar_radius, theme::ruler_label_bg());

                let fill_w = (bar_rect.width() * ratio).max(0.0);
                if fill_w > 0.5 {
                    let fill_rect = Rect::from_min_size(
                        bar_rect.min,
                        Vec2::new(fill_w, bar_rect.height()),
                    );
                    let fill_color = theme::hp_bar_fill(ratio);
                    painter.rect_filled(fill_rect, bar_radius, fill_color);
                }

                let border_color = if bar.has_temp_hp {
                    theme::accent_secondary()
                } else {
                    theme::border_strong()
                };
                painter.rect_stroke(
                    bar_rect,
                    bar_radius,
                    Stroke::new(1.0_f32, border_color),
                    StrokeKind::Inside,
                );

                if let (Some(cur), Some(max)) = (bar.current, bar.max) {
                    let label = match bar.temp {
                        Some(tmp) if tmp > 0 => format!("{cur}/{max} (+{tmp})"),
                        _ => format!("{cur}/{max}"),
                    };
                    painter.text(
                        bar_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        label,
                        FontId::proportional(10.5),
                        theme::text_primary(),
                    );
                }
            }
        }

        if is_active_turn && radius >= 8.0 {
            let badge_galley = painter.layout_no_wrap(
                String::from("TURN"),
                FontId::proportional(10.0),
                theme::status_ok(),
            );
            let bar_offset = if token.health_bar.is_some() && radius >= 10.0 {
                24.0
            } else {
                0.0
            };
            let badge_center = center - Vec2::new(0.0, radius + 12.0 + bar_offset);
            let badge_rect = Rect::from_center_size(
                badge_center,
                badge_galley.size() + Vec2::new(10.0, 4.0),
            );
            painter.rect_filled(
                badge_rect,
                CornerRadius::same(theme::RADIUS_CONTROL),
                theme::ruler_label_bg(),
            );
            painter.rect_stroke(
                badge_rect,
                CornerRadius::same(theme::RADIUS_CONTROL),
                Stroke::new(1.0_f32, theme::status_ok()),
                StrokeKind::Inside,
            );
            painter.galley(
                badge_center - badge_galley.size() * 0.5,
                badge_galley,
                theme::status_ok(),
            );
        }
    }
}

#[inline]
fn sdf_coverage_u8(sd: f32, aa_width: f32) -> u8 {
    let t = ((0.5 * aa_width - sd) / aa_width).clamp(0.0, 1.0);
    let cov = t * t * (3.0 - 2.0 * t);
    (cov * 255.0).round() as u8
}

#[inline]
fn apply_fog_cov(dst: &mut u8, cov_u8: u8, mode: FogMode) {
    match mode {
        FogMode::Reveal => *dst = (*dst).min(255 - cov_u8),
        FogMode::Hide => *dst = (*dst).max(cov_u8),
    }
}

fn brush_preview_hash(
    points: &[[f32; 2]],
    radius: f32,
    wx0: f32,
    wy0: f32,
    wx1: f32,
    wy1: f32,
) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    let feed = |h: &mut u64, v: i64| {
        for b in v.to_le_bytes() {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x100000001b3);
        }
    };
    feed(&mut hash, points.len() as i64);
    feed(&mut hash, (radius * 10.0).round() as i64);
    feed(&mut hash, wx0.round() as i64);
    feed(&mut hash, wy0.round() as i64);
    feed(&mut hash, wx1.round() as i64);
    feed(&mut hash, wy1.round() as i64);
    if let Some(&last) = points.last() {
        feed(&mut hash, (last[0] * 10.0).round() as i64);
        feed(&mut hash, (last[1] * 10.0).round() as i64);
    }
    hash
}

fn rasterize_brush_preview(
    points: &[[f32; 2]],
    radius: f32,
    wx0: f32,
    wy0: f32,
    wx1: f32,
    wy1: f32,
) -> ColorImage {
    let ww = (wx1 - wx0).max(1.0);
    let wh = (wy1 - wy0).max(1.0);
    let max_dim = ww.max(wh);
    let scale = (256.0 / max_dim).min(1.0);
    let tw = ((ww * scale).ceil() as usize).clamp(8, 256);
    let th = ((wh * scale).ceil() as usize).clamp(8, 256);
    let step_x = ww / tw as f32;
    let step_y = wh / th as f32;
    let aa = FOG_AA_WIDTH.max(step_x.max(step_y));
    let mut mask = vec![0u8; tw * th];
    let max_x_idx = (tw - 1) as i32;
    let max_y_idx = (th - 1) as i32;
    let to_range = |lo: f32, hi: f32, origin: f32, inv_step: f32, max_i: i32| -> Option<(usize, usize)> {
        let p0 = ((lo - origin) * inv_step - 0.5).floor() as i32;
        let p1 = ((hi - origin) * inv_step - 0.5).ceil() as i32;
        if p1 < 0 || p0 > max_i {
            return None;
        }
        Some((p0.max(0) as usize, p1.min(max_i) as usize))
    };
    let inv_sx = tw as f32 / ww;
    let inv_sy = th as f32 / wh;

    let pad = radius + aa;
    if points.len() == 1 {
        let [cx, cy] = points[0];
        if let (Some((px0, px1)), Some((py0, py1))) = (
            to_range(cx - pad, cx + pad, wx0, inv_sx, max_x_idx),
            to_range(cy - pad, cy + pad, wy0, inv_sy, max_y_idx),
        ) {
            for py in py0..=py1 {
                let dy = wy0 + (py as f32 + 0.5) * step_y - cy;
                let row = py * tw;
                for px in px0..=px1 {
                    let dx = wx0 + (px as f32 + 0.5) * step_x - cx;
                    let sd = (dx * dx + dy * dy).sqrt() - radius;
                    let cov = sdf_coverage_u8(sd, aa);
                    mask[row + px] = mask[row + px].max(cov);
                }
            }
        }
    } else {
        for seg in points.windows(2) {
            let (ax, ay) = (seg[0][0], seg[0][1]);
            let (bx, by) = (seg[1][0], seg[1][1]);
            let (Some((px0, px1)), Some((py0, py1))) = (
                to_range(ax.min(bx) - pad, ax.max(bx) + pad, wx0, inv_sx, max_x_idx),
                to_range(ay.min(by) - pad, ay.max(by) + pad, wy0, inv_sy, max_y_idx),
            ) else {
                continue;
            };
            for py in py0..=py1 {
                let wy = wy0 + (py as f32 + 0.5) * step_y;
                let row = py * tw;
                for px in px0..=px1 {
                    let wx = wx0 + (px as f32 + 0.5) * step_x;
                    let sd = atelier_core::fog::dist_sq_point_to_segment(wx, wy, ax, ay, bx, by)
                        .sqrt()
                        - radius;
                    let cov = sdf_coverage_u8(sd, aa);
                    mask[row + px] = mask[row + px].max(cov);
                }
            }
        }
    }

    let mut pixels = vec![255u8; tw * th * 4];
    for (i, &alpha) in mask.iter().enumerate() {
        pixels[i * 4 + 3] = alpha;
    }
    ColorImage::from_rgba_unmultiplied([tw, th], &pixels)
}

fn rasterize_fog_chunk(
    fog: &SceneFogOfWar,
    op_indices: &[usize],
    wx0: f32,
    wy0: f32,
) -> ColorImage {
    let step = FOG_CHUNK_WORLD_SIZE / FOG_CHUNK_TEX_SIZE as f32;
    let inv_step = FOG_CHUNK_TEX_SIZE as f32 / FOG_CHUNK_WORLD_SIZE;
    let max_idx = (FOG_CHUNK_TEX_SIZE - 1) as i32;
    let world_to_px_range = |lo: f32, hi: f32, origin: f32| -> Option<(usize, usize)> {
        let p0 = ((lo - origin) * inv_step - 0.5).floor() as i32;
        let p1 = ((hi - origin) * inv_step - 0.5).ceil() as i32;
        if p1 < 0 || p0 > max_idx {
            return None;
        }
        Some((p0.max(0) as usize, p1.min(max_idx) as usize))
    };

    let default_alpha: u8 = if fog.default_hidden { 255 } else { 0 };
    let mut mask = vec![default_alpha; FOG_CHUNK_TEX_SIZE * FOG_CHUNK_TEX_SIZE];

    for &idx in op_indices {
        let op = &fog.ops[idx];
        let solid_val: u8 = match op.mode {
            FogMode::Reveal => 0,
            FogMode::Hide => 255,
        };
        match &op.shape {
            FogShape::Rect {
                min_x,
                min_y,
                max_x,
                max_y,
            } => {
                let Some((x0, y0, x1, y1)) = op.shape.bounds() else {
                    let _ = (min_x, min_y, max_x, max_y);
                    continue;
                };
                let (Some((px0, px1)), Some((py0, py1))) = (
                    world_to_px_range(x0 - FOG_AA_WIDTH, x1 + FOG_AA_WIDTH, wx0),
                    world_to_px_range(y0 - FOG_AA_WIDTH, y1 + FOG_AA_WIDTH, wy0),
                ) else {
                    continue;
                };
                let inner_x0 = x0 + FOG_AA_WIDTH;
                let inner_x1 = x1 - FOG_AA_WIDTH;
                let inner_y0 = y0 + FOG_AA_WIDTH;
                let inner_y1 = y1 - FOG_AA_WIDTH;
                let inner_px = (inner_x1 > inner_x0)
                    .then(|| world_to_px_range(inner_x0, inner_x1, wx0))
                    .flatten();
                for py in py0..=py1 {
                    let wy = wy0 + (py as f32 + 0.5) * step;
                    let row = py * FOG_CHUNK_TEX_SIZE;
                    let in_core_y = inner_y1 > inner_y0 && wy >= inner_y0 && wy <= inner_y1;
                    if in_core_y {
                        if let Some((ix0, ix1)) = inner_px {
                            let c0 = ix0.max(px0);
                            let c1 = ix1.min(px1);
                            if c1 >= c0 {
                                mask[row + c0..=row + c1].fill(solid_val);
                            }
                            let dy = (y0 - wy).max(0.0).max(wy - y1);
                            for px in px0..c0 {
                                let wx = wx0 + (px as f32 + 0.5) * step;
                                let dx = (x0 - wx).max(0.0).max(wx - x1);
                                let sd = if dx == 0.0 && dy == 0.0 {
                                    -(wx - x0).min(x1 - wx).min(wy - y0).min(y1 - wy)
                                } else {
                                    (dx * dx + dy * dy).sqrt()
                                };
                                apply_fog_cov(
                                    &mut mask[row + px],
                                    sdf_coverage_u8(sd, FOG_AA_WIDTH),
                                    op.mode,
                                );
                            }
                            for px in (c1 + 1)..=px1 {
                                let wx = wx0 + (px as f32 + 0.5) * step;
                                let dx = (x0 - wx).max(0.0).max(wx - x1);
                                let sd = if dx == 0.0 && dy == 0.0 {
                                    -(wx - x0).min(x1 - wx).min(wy - y0).min(y1 - wy)
                                } else {
                                    (dx * dx + dy * dy).sqrt()
                                };
                                apply_fog_cov(
                                    &mut mask[row + px],
                                    sdf_coverage_u8(sd, FOG_AA_WIDTH),
                                    op.mode,
                                );
                            }
                            continue;
                        }
                    }
                    let dy = (y0 - wy).max(0.0).max(wy - y1);
                    for px in px0..=px1 {
                        let wx = wx0 + (px as f32 + 0.5) * step;
                        let dx = (x0 - wx).max(0.0).max(wx - x1);
                        let sd = if dx == 0.0 && dy == 0.0 {
                            -(wx - x0).min(x1 - wx).min(wy - y0).min(y1 - wy)
                        } else {
                            (dx * dx + dy * dy).sqrt()
                        };
                        apply_fog_cov(
                            &mut mask[row + px],
                            sdf_coverage_u8(sd, FOG_AA_WIDTH),
                            op.mode,
                        );
                    }
                }
            }
            FogShape::Polygon { points } => {
                let Some((x0, y0, x1, y1)) = op.shape.bounds() else {
                    continue;
                };
                let (Some((px0, px1)), Some((py0, py1))) = (
                    world_to_px_range(x0 - FOG_AA_WIDTH, x1 + FOG_AA_WIDTH, wx0),
                    world_to_px_range(y0 - FOG_AA_WIDTH, y1 + FOG_AA_WIDTH, wy0),
                ) else {
                    continue;
                };
                let n = points.len();
                for py in py0..=py1 {
                    let wy = wy0 + (py as f32 + 0.5) * step;
                    let row = py * FOG_CHUNK_TEX_SIZE;
                    for px in px0..=px1 {
                        let wx = wx0 + (px as f32 + 0.5) * step;
                        let mut min_d_sq = f32::MAX;
                        for i in 0..n {
                            let a = points[i];
                            let b = points[(i + 1) % n];
                            let d_sq = atelier_core::fog::dist_sq_point_to_segment(
                                wx, wy, a[0], a[1], b[0], b[1],
                            );
                            if d_sq < min_d_sq {
                                min_d_sq = d_sq;
                            }
                        }
                        let dist = min_d_sq.sqrt();
                        let sd = if atelier_core::fog::point_in_polygon(wx, wy, points) {
                            -dist
                        } else {
                            dist
                        };
                        apply_fog_cov(
                            &mut mask[row + px],
                            sdf_coverage_u8(sd, FOG_AA_WIDTH),
                            op.mode,
                        );
                    }
                }
            }
            FogShape::Brush { points, radius } => {
                if points.is_empty() || !radius.is_finite() {
                    continue;
                }
                let r = radius.clamp(
                    atelier_core::fog::MIN_BRUSH_RADIUS,
                    atelier_core::fog::MAX_BRUSH_RADIUS,
                );
                let pad = r + FOG_AA_WIDTH;
                if points.len() == 1 {
                    let [cx, cy] = points[0];
                    let (Some((px0, px1)), Some((py0, py1))) = (
                        world_to_px_range(cx - pad, cx + pad, wx0),
                        world_to_px_range(cy - pad, cy + pad, wy0),
                    ) else {
                        continue;
                    };
                    for py in py0..=py1 {
                        let dy = wy0 + (py as f32 + 0.5) * step - cy;
                        let row = py * FOG_CHUNK_TEX_SIZE;
                        for px in px0..=px1 {
                            let dx = wx0 + (px as f32 + 0.5) * step - cx;
                            let sd = (dx * dx + dy * dy).sqrt() - r;
                            apply_fog_cov(
                                &mut mask[row + px],
                                sdf_coverage_u8(sd, FOG_AA_WIDTH),
                                op.mode,
                            );
                        }
                    }
                } else {
                    for seg in points.windows(2) {
                        let (ax, ay) = (seg[0][0], seg[0][1]);
                        let (bx, by) = (seg[1][0], seg[1][1]);
                        let (Some((px0, px1)), Some((py0, py1))) = (
                            world_to_px_range(ax.min(bx) - pad, ax.max(bx) + pad, wx0),
                            world_to_px_range(ay.min(by) - pad, ay.max(by) + pad, wy0),
                        ) else {
                            continue;
                        };
                        for py in py0..=py1 {
                            let wy = wy0 + (py as f32 + 0.5) * step;
                            let row = py * FOG_CHUNK_TEX_SIZE;
                            for px in px0..=px1 {
                                let wx = wx0 + (px as f32 + 0.5) * step;
                                let sd = atelier_core::fog::dist_sq_point_to_segment(
                                    wx, wy, ax, ay, bx, by,
                                )
                                .sqrt()
                                    - r;
                                apply_fog_cov(
                                    &mut mask[row + px],
                                    sdf_coverage_u8(sd, FOG_AA_WIDTH),
                                    op.mode,
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    let mut pixels = vec![255u8; FOG_CHUNK_TEX_SIZE * FOG_CHUNK_TEX_SIZE * 4];
    for (i, &alpha) in mask.iter().enumerate() {
        pixels[i * 4 + 3] = alpha;
    }
    ColorImage::from_rgba_unmultiplied([FOG_CHUNK_TEX_SIZE, FOG_CHUNK_TEX_SIZE], &pixels)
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
    maps: &[MapRecord],
    a: Pos2,
    b: Pos2,
) {
    let sa = camera.world_to_screen(a, rect);
    let sb = camera.world_to_screen(b, rect);
    painter.line_segment([sa, sb], Stroke::new(2.5_f32, theme::ruler_gold()));
    painter.circle_filled(sa, 4.5, theme::ruler_gold());
    painter.circle_filled(sb, 4.5, theme::ruler_gold());

    let (grid_size, unit_per_cell, unit_label) = scene
        .topmost_placement_at(maps, a.x, a.y)
        .or_else(|| scene.topmost_placement_at(maps, b.x, b.y))
        .filter(|(p, _)| !p.is_gridless())
        .map(|(p, _)| {
            let eff_scale = p.scale.clamp(MIN_MAP_SCALE, MAX_MAP_SCALE);
            (
                (p.grid_size * eff_scale).max(8.0),
                p.unit_per_cell,
                p.unit_label.as_str(),
            )
        })
        .unwrap_or((
            scene.default_grid_size.max(8.0),
            scene.default_unit_per_cell,
            scene.default_unit_label.as_str(),
        ));
    let (cells, units) = measure_distance(a.x, a.y, b.x, b.y, grid_size, unit_per_cell);
    let label = format!("{units:.1} {unit_label} ({cells:.1} cells)");
    let galley = painter.layout_no_wrap(label, FontId::monospace(12.5), theme::ruler_gold());
    let anchor = Pos2::new(
        (sa.x + sb.x) * 0.5 - galley.size().x * 0.5,
        (sa.y + sb.y) * 0.5 - galley.size().y - 14.0,
    );
    let pill = Rect::from_min_size(anchor, galley.size()).expand2(Vec2::new(8.0, 4.0));
    painter.rect_filled(pill, CornerRadius::same(theme::RADIUS_CONTROL), theme::ruler_label_bg());
    painter.rect_stroke(pill, CornerRadius::same(theme::RADIUS_CONTROL), Stroke::new(1.0_f32, theme::ruler_gold()), StrokeKind::Middle);
    painter.galley(anchor, galley, theme::ruler_gold());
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
    use atelier_core::grid::MapKind;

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
            default_grid_size: 64.0,
            default_unit_per_cell: 5.0,
            default_unit_label: String::from("ft"),
            camera_center_x: None,
            camera_center_y: None,
            camera_zoom: None,
            placements: Vec::new(),
            fog: SceneFogOfWar::default(),
        };
        let maps: Vec<MapRecord> = Vec::new();
        let mut tokens = vec![TokenRecord {
            id: 42,
            scene_id: 1,
            label: String::from("Hero"),
            x: 100.0,
            y: 100.0,
            size: 1.0,
            color: String::from("#3b82f6"),
            actor_id: None,
            image_asset_hash: None,
            visible_to_players: true,
            health_bar: None,
        }];

        // At zoom 0.2x, world radius (~28.8) expands to at least 14px / 0.2 = 70 world units.
        assert_eq!(
            hit_test_token(&tokens, scene.default_grid_size, 0.2, Pos2::new(155.0, 100.0)),
            Some(42)
        );
        assert_eq!(
            hit_test_token(&tokens, scene.default_grid_size, 1.0, Pos2::new(155.0, 100.0)),
            None
        );

        let mut state = CanvasState {
            snap_to_grid: false,
            ..Default::default()
        };
        // Grab near perimeter (offset +20, -10) and drag cleanly without center-snapping jump.
        let grabbed =
            state.begin_token_grab(Pos2::new(120.0, 90.0), scene.default_grid_size, &tokens);
        assert_eq!(grabbed, Some(42));
        assert!(state.update_dragged_token(42, Pos2::new(160.0, 140.0), &mut tokens));
        state.drag_moved = true;
        let mut actions = Vec::new();
        state.finish_token_grab(&scene, &maps, &mut tokens, &mut actions);
        assert!((tokens[0].x - 140.0).abs() < 1e-4);
        assert!((tokens[0].y - 150.0).abs() < 1e-4);
        assert_eq!(actions.len(), 1);
        assert_eq!(
            hit_test_scene_token(
                &tokens,
                1,
                scene.default_grid_size,
                1.0,
                Pos2::new(140.0, 150.0)
            ),
            Some(42)
        );
        assert_eq!(
            hit_test_scene_token(
                &tokens,
                2,
                scene.default_grid_size,
                1.0,
                Pos2::new(140.0, 150.0)
            ),
            None
        );

        // Small world-map tokens (`MIN_TOKEN_SIZE`) remain selectable via minimum hit radius.
        tokens[0].size = MIN_TOKEN_SIZE;
        assert_eq!(
            hit_test_scene_token(
                &tokens,
                1,
                scene.default_grid_size,
                1.0,
                Pos2::new(148.0, 150.0)
            ),
            Some(42)
        );
    }

    #[test]
    fn ruler_snaps_to_centers_vertices_and_free_measure() {
        let map = MapRecord {
            id: 1,
            name: String::from("Square"),
            map_kind: MapKind::Zone,
            grid_kind: GridKind::Square,
            grid_size: 64.0,
            grid_offset_x: 10.0,
            grid_offset_y: 5.0,
            unit_per_cell: 5.0,
            unit_label: String::from("ft"),
            asset_hash: String::from("h"),
            width: 500,
            height: 500,
        };
        let mut scene = SceneRecord {
            id: 1,
            name: String::from("Square"),
            default_grid_size: 64.0,
            default_unit_per_cell: 5.0,
            default_unit_label: String::from("ft"),
            camera_center_x: None,
            camera_center_y: None,
            camera_zoom: None,
            placements: vec![atelier_core::campaign::SceneMapPlacement::from_map(
                1, 1, &map, 0.0, 0.0, 1.0, 0,
            )],
            fog: SceneFogOfWar::default(),
        };
        let mut state = CanvasState {
            tool: CanvasTool::Ruler,
            snap_to_grid: true,
            ..Default::default()
        };

        // Near square cell center (`(42, 101)`) snaps to center.
        let c = state.snap_ruler_world(
            Pos2::new(45.0, 104.0),
            &scene,
            std::slice::from_ref(&map),
            false,
        );
        assert!((c.x - 42.0).abs() < 1e-4 && (c.y - 101.0).abs() < 1e-4);

        // Near square corner (`(71, 132)`) automatically snaps to vertex (`(74, 133)`).
        let v = state.snap_ruler_world(
            Pos2::new(71.0, 132.0),
            &scene,
            std::slice::from_ref(&map),
            false,
        );
        assert!((v.x - 74.0).abs() < 1e-4 && (v.y - 133.0).abs() < 1e-4);

        // Hex center vs corner automatically chosen by proximity.
        scene.placements[0].grid_kind = GridKind::Hex;
        scene.placements[0].grid_offset_x = 0.0;
        scene.placements[0].grid_offset_y = 0.0;
        let hc = state.snap_ruler_world(
            Pos2::new(4.0, 2.0),
            &scene,
            std::slice::from_ref(&map),
            false,
        );
        assert!(hc.x.abs() < 1e-3 && hc.y.abs() < 1e-3);

        let radius = 64.0 / 3.0_f32.sqrt();
        let hv = state.snap_ruler_world(
            Pos2::new(30.0, radius * 0.5 - 1.0),
            &scene,
            std::slice::from_ref(&map),
            false,
        );
        assert!((hv.x - 32.0).abs() < 1e-3 && (hv.y - radius * 0.5).abs() < 1e-3);

        // Alt held, snap off, GridKind::None, World map, or empty canvas leaves raw coords intact.
        assert_eq!(
            state.snap_ruler_world(
                Pos2::new(19.5, 42.25),
                &scene,
                std::slice::from_ref(&map),
                true,
            ),
            Pos2::new(19.5, 42.25)
        );
        state.snap_to_grid = false;
        assert_eq!(
            state.snap_ruler_world(
                Pos2::new(19.5, 42.25),
                &scene,
                std::slice::from_ref(&map),
                false,
            ),
            Pos2::new(19.5, 42.25)
        );
        state.snap_to_grid = true;
        scene.placements[0].grid_kind = GridKind::None;
        assert_eq!(
            state.snap_ruler_world(
                Pos2::new(19.5, 42.25),
                &scene,
                std::slice::from_ref(&map),
                false,
            ),
            Pos2::new(19.5, 42.25)
        );
        scene.placements[0].grid_kind = GridKind::Square;
        scene.placements[0].map_kind = MapKind::World;
        assert_eq!(
            state.snap_ruler_world(
                Pos2::new(19.5, 42.25),
                &scene,
                std::slice::from_ref(&map),
                false,
            ),
            Pos2::new(19.5, 42.25)
        );
        assert_eq!(
            state.snap_ruler_world(Pos2::new(900.0, 900.0), &scene, &[map], false),
            Pos2::new(900.0, 900.0)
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

    #[test]
    fn draw_tokens_renders_numbers_only_when_health_bar_has_exact_values() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let scene = SceneRecord {
            id: 1,
            name: String::from("Arena"),
            default_grid_size: 64.0,
            default_unit_per_cell: 5.0,
            default_unit_label: String::from("ft"),
            camera_center_x: None,
            camera_center_y: None,
            camera_zoom: None,
            placements: Vec::new(),
            fog: SceneFogOfWar::default(),
        };
        let maps: Vec<MapRecord> = Vec::new();
        let tokens = vec![
            TokenRecord {
                id: 1,
                scene_id: 1,
                label: String::from("Ally"),
                x: 100.0,
                y: 100.0,
                size: 1.0,
                color: String::from("#3b82f6"),
                actor_id: Some(1),
                image_asset_hash: None,
                visible_to_players: true,
                health_bar: Some(atelier_core::campaign::TokenHealthBar {
                    ratio: 0.75,
                    has_temp_hp: false,
                    current: Some(18),
                    max: Some(24),
                    temp: Some(0),
                }),
            },
            TokenRecord {
                id: 2,
                scene_id: 1,
                label: String::from("Foe"),
                x: 240.0,
                y: 100.0,
                size: 1.0,
                color: String::from("#ef4444"),
                actor_id: Some(2),
                image_asset_hash: None,
                visible_to_players: true,
                health_bar: Some(atelier_core::campaign::TokenHealthBar {
                    ratio: 0.4,
                    has_temp_hp: false,
                    current: None,
                    max: None,
                    temp: None,
                }),
            },
        ];
        let camera = Camera2D {
            center: Vec2::new(170.0, 100.0),
            zoom: 1.0,
        };
        let empty_textures = HashMap::new();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 300.0))),
            ..Default::default()
        };
        let _ = ctx.run_ui(input.clone(), |ui| {
            let rect = ui.max_rect();
            draw_tokens(
                ui.painter(),
                rect,
                &camera,
                &scene,
                &maps,
                &tokens,
                &[],
                None,
                None,
                &empty_textures,
            );
        });
        let out = ctx.run_ui(input, |ui| {
            let rect = ui.max_rect();
            draw_tokens(
                ui.painter(),
                rect,
                &camera,
                &scene,
                &maps,
                &tokens,
                &[],
                None,
                None,
                &empty_textures,
            );
        });

        fn collect_texts(shape: &egui::epaint::Shape, texts: &mut Vec<String>) {
            match shape {
                egui::epaint::Shape::Text(t) => texts.push(t.galley.text().to_string()),
                egui::epaint::Shape::Vec(children) => {
                    for child in children {
                        collect_texts(child, texts);
                    }
                }
                _ => {}
            }
        }
        let mut texts = Vec::new();
        for c in &out.shapes {
            collect_texts(&c.shape, &mut texts);
        }
        assert!(texts.iter().any(|t| t == "18/24"));
        assert!(!texts.iter().any(|t| t.contains('/') && t != "18/24"));
    }

    #[test]
    fn area_select_marquee_selects_and_moves_multiple_tokens_together() {
        let scene = SceneRecord {
            id: 1,
            name: String::from("Arena"),
            default_grid_size: 64.0,
            default_unit_per_cell: 5.0,
            default_unit_label: String::from("ft"),
            camera_center_x: None,
            camera_center_y: None,
            camera_zoom: None,
            placements: Vec::new(),
            fog: SceneFogOfWar::default(),
        };
        let maps: Vec<MapRecord> = Vec::new();
        let mk = |id, x, y| TokenRecord {
            id,
            scene_id: 1,
            label: format!("T{id}"),
            x,
            y,
            size: 1.0,
            color: String::from("#3b82f6"),
            actor_id: None,
            image_asset_hash: None,
            visible_to_players: true,
            health_bar: None,
        };
        let mut tokens = vec![mk(1, 100.0, 100.0), mk(2, 160.0, 140.0), mk(3, 500.0, 500.0)];
        let mut state = CanvasState {
            snap_to_grid: false,
            tool: CanvasTool::AreaSelect,
            ..Default::default()
        };

        state.apply_marquee_selection(
            &scene,
            &maps,
            &tokens,
            Pos2::new(60.0, 60.0),
            Pos2::new(220.0, 220.0),
        );
        assert_eq!(state.effective_selected_token_ids(), vec![1, 2]);
        assert_eq!(state.selected_token_id, None);

        // Grabbing token 1 drags both token 1 and token 2 by the same delta.
        let grabbed = state.begin_scene_token_grab(
            Pos2::new(105.0, 105.0),
            1,
            scene.default_grid_size,
            &tokens,
        );
        assert_eq!(grabbed, Some(1));
        assert!(state.update_dragged_tokens(Pos2::new(155.0, 165.0), &mut tokens));
        state.drag_moved = true;
        let mut actions = Vec::new();
        state.finish_token_grab(&scene, &maps, &mut tokens, &mut actions);
        assert_eq!(actions.len(), 2);
        assert!((tokens[0].x - 150.0).abs() < 1e-4 && (tokens[0].y - 160.0).abs() < 1e-4);
        assert!((tokens[1].x - 210.0).abs() < 1e-4 && (tokens[1].y - 200.0).abs() < 1e-4);
        assert!((tokens[2].x - 500.0).abs() < 1e-4 && (tokens[2].y - 500.0).abs() < 1e-4);
    }

    #[test]
    fn draw_tokens_renders_hidden_indicator_and_circular_token_texture() {
        let img = image::ImageBuffer::from_pixel(16, 16, image::Rgba([200u8, 80, 60, 255]));
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let decoded = decode_circular_token_image("hash_tok", &png).unwrap();
        assert_eq!(decoded.color_image.pixels[0].a(), 0);
        let center_px = decoded.color_image.pixels[8 * 16 + 8];
        assert!(center_px.a() > 200);

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut canvas = CanvasState::default();
        canvas.upload_decoded_token_image(&ctx, decoded);

        let scene = SceneRecord {
            id: 1,
            name: String::from("Crypt"),
            default_grid_size: 64.0,
            default_unit_per_cell: 5.0,
            default_unit_label: String::from("ft"),
            camera_center_x: None,
            camera_center_y: None,
            camera_zoom: None,
            placements: Vec::new(),
            fog: SceneFogOfWar::default(),
        };
        let maps: Vec<MapRecord> = Vec::new();
        let tokens = vec![TokenRecord {
            id: 1,
            scene_id: 1,
            label: String::from("Sneaky"),
            x: 100.0,
            y: 100.0,
            size: 1.0,
            color: String::from("#ef4444"),
            actor_id: None,
            image_asset_hash: Some(String::from("hash_tok")),
            visible_to_players: false,
            health_bar: None,
        }];
        let camera = Camera2D {
            center: Vec2::new(100.0, 100.0),
            zoom: 1.0,
        };
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 300.0))),
            ..Default::default()
        };
        let _ = ctx.run_ui(input.clone(), |ui| {
            let rect = ui.max_rect();
            draw_tokens(
                ui.painter(),
                rect,
                &camera,
                &scene,
                &maps,
                &tokens,
                &[],
                None,
                None,
                &canvas.token_textures,
            );
        });
        let out = ctx.run_ui(input, |ui| {
            let rect = ui.max_rect();
            draw_tokens(
                ui.painter(),
                rect,
                &camera,
                &scene,
                &maps,
                &tokens,
                &[],
                None,
                None,
                &canvas.token_textures,
            );
        });

        fn collect_texts(shape: &egui::epaint::Shape, texts: &mut Vec<String>) {
            match shape {
                egui::epaint::Shape::Text(t) => texts.push(t.galley.text().to_string()),
                egui::epaint::Shape::Vec(children) => {
                    for child in children {
                        collect_texts(child, texts);
                    }
                }
                _ => {}
            }
        }
        let mut texts = Vec::new();
        for c in &out.shapes {
            collect_texts(&c.shape, &mut texts);
        }
        assert!(texts.iter().any(|t| t == egui_phosphor::regular::EYE_SLASH));
        assert!(!texts.iter().any(|t| t == "S"));
    }

    #[test]
    fn draw_tokens_renders_active_turn_highlight_and_badge() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let scene = SceneRecord {
            id: 1,
            name: String::from("Arena"),
            default_grid_size: 64.0,
            default_unit_per_cell: 5.0,
            default_unit_label: String::from("ft"),
            camera_center_x: None,
            camera_center_y: None,
            camera_zoom: None,
            placements: Vec::new(),
            fog: SceneFogOfWar::default(),
        };
        let maps: Vec<MapRecord> = Vec::new();
        let tokens = vec![
            TokenRecord {
                id: 1,
                scene_id: 1,
                label: String::from("Hero"),
                x: 100.0,
                y: 100.0,
                size: 1.0,
                color: String::from("#3b82f6"),
                actor_id: Some(1),
                image_asset_hash: None,
                visible_to_players: true,
                health_bar: None,
            },
            TokenRecord {
                id: 2,
                scene_id: 1,
                label: String::from("Goblin"),
                x: 200.0,
                y: 100.0,
                size: 1.0,
                color: String::from("#ef4444"),
                actor_id: Some(2),
                image_asset_hash: None,
                visible_to_players: true,
                health_bar: None,
            },
        ];
        let camera = Camera2D {
            center: Vec2::new(150.0, 100.0),
            zoom: 1.0,
        };
        let empty_textures = HashMap::new();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 300.0))),
            ..Default::default()
        };
        let _ = ctx.run_ui(input.clone(), |ui| {
            let rect = ui.max_rect();
            draw_tokens(
                ui.painter(),
                rect,
                &camera,
                &scene,
                &maps,
                &tokens,
                &[],
                None,
                Some(1),
                &empty_textures,
            );
        });
        let out = ctx.run_ui(input, |ui| {
            let rect = ui.max_rect();
            draw_tokens(
                ui.painter(),
                rect,
                &camera,
                &scene,
                &maps,
                &tokens,
                &[],
                None,
                Some(1),
                &empty_textures,
            );
        });

        fn collect_texts_and_green_circles(
            shape: &egui::epaint::Shape,
            texts: &mut Vec<String>,
            green_strokes: &mut usize,
        ) {
            match shape {
                egui::epaint::Shape::Text(t) => texts.push(t.galley.text().to_string()),
                egui::epaint::Shape::Circle(c) if c.stroke.color == theme::status_ok() => {
                    *green_strokes += 1;
                }
                egui::epaint::Shape::Vec(children) => {
                    for child in children {
                        collect_texts_and_green_circles(child, texts, green_strokes);
                    }
                }
                _ => {}
            }
        }
        let mut texts = Vec::new();
        let mut green_strokes = 0;
        for c in &out.shapes {
            collect_texts_and_green_circles(&c.shape, &mut texts, &mut green_strokes);
        }
        assert!(texts.iter().any(|t| t == "TURN"));
        assert!(green_strokes >= 1);
    }

    #[test]
    fn multi_map_topmost_grid_snap_and_empty_canvas_freeform() {
        let base_map = MapRecord {
            id: 1,
            name: String::from("Base Floor"),
            map_kind: MapKind::Zone,
            grid_kind: GridKind::Square,
            grid_size: 80.0,
            grid_offset_x: 0.0,
            grid_offset_y: 0.0,
            unit_per_cell: 5.0,
            unit_label: String::from("ft"),
            asset_hash: String::from("h1"),
            width: 500,
            height: 500,
        };
        let top_map = MapRecord {
            id: 2,
            name: String::from("Inset Room"),
            map_kind: MapKind::Zone,
            grid_kind: GridKind::Square,
            grid_size: 50.0,
            grid_offset_x: 5.0,
            grid_offset_y: 5.0,
            unit_per_cell: 5.0,
            unit_label: String::from("ft"),
            asset_hash: String::from("h2"),
            width: 100,
            height: 100,
        };
        let world_map = MapRecord {
            id: 3,
            name: String::from("World Sheet"),
            map_kind: MapKind::World,
            grid_kind: GridKind::None,
            grid_size: 64.0,
            grid_offset_x: 0.0,
            grid_offset_y: 0.0,
            unit_per_cell: 1.0,
            unit_label: String::from("mi"),
            asset_hash: String::from("h3"),
            width: 200,
            height: 200,
        };
        let maps = vec![base_map, top_map, world_map];
        let scene = SceneRecord {
            id: 1,
            name: String::from("Tavern Hall"),
            default_grid_size: 64.0,
            default_unit_per_cell: 5.0,
            default_unit_label: String::from("ft"),
            camera_center_x: None,
            camera_center_y: None,
            camera_zoom: None,
            placements: vec![
                atelier_core::campaign::SceneMapPlacement::from_map(
                    1, 1, &maps[0], 0.0, 0.0, 1.0, 0,
                ),
                atelier_core::campaign::SceneMapPlacement::from_map(
                    2, 1, &maps[1], 100.0, 100.0, 2.0, 1,
                ),
                atelier_core::campaign::SceneMapPlacement::from_map(
                    3, 1, &maps[2], 600.0, 0.0, 1.0, 2,
                ),
            ],
            fog: SceneFogOfWar::default(),
        };

        // Topmost map at (160, 160) is scaled 2x Inset Room (effective cell 100, offset 110).
        assert!((token_cell_size(&scene, &maps, 160.0, 160.0) - 100.0).abs() < 1e-4);
        assert!((token_cell_size(&scene, &maps, 20.0, 20.0) - 80.0).abs() < 1e-4);
        assert!((token_cell_size(&scene, &maps, 650.0, 50.0) - 64.0).abs() < 1e-4);

        let state = CanvasState {
            snap_to_grid: true,
            ..Default::default()
        };
        let snapped_top = state.snap_ruler_world(Pos2::new(160.0, 160.0), &scene, &maps, false);
        assert!((snapped_top.x - 160.0).abs() < 1e-4 && (snapped_top.y - 160.0).abs() < 1e-4);
        let snapped_top2 = state.snap_ruler_world(Pos2::new(130.0, 140.0), &scene, &maps, false);
        assert!((snapped_top2.x - 160.0).abs() < 1e-4 && (snapped_top2.y - 160.0).abs() < 1e-4);
        let snapped_vertex = state.snap_ruler_world(Pos2::new(120.0, 120.0), &scene, &maps, false);
        assert!((snapped_vertex.x - 110.0).abs() < 1e-4 && (snapped_vertex.y - 110.0).abs() < 1e-4);

        // World map and empty canvas remain free-form.
        assert_eq!(
            state.snap_ruler_world(Pos2::new(633.5, 41.25), &scene, &maps, false),
            Pos2::new(633.5, 41.25)
        );
        assert_eq!(
            state.snap_ruler_world(Pos2::new(999.5, 888.25), &scene, &maps, false),
            Pos2::new(999.5, 888.25)
        );
    }

    #[test]
    fn gm_double_click_selects_and_drags_map_with_optional_carried_tokens() {
        let map = MapRecord {
            id: 1,
            name: String::from("Tavern Hall"),
            map_kind: MapKind::Zone,
            grid_kind: GridKind::Square,
            grid_size: 50.0,
            grid_offset_x: 0.0,
            grid_offset_y: 0.0,
            unit_per_cell: 5.0,
            unit_label: String::from("ft"),
            asset_hash: String::from("h_tavern"),
            width: 300,
            height: 200,
        };
        let mut scene = SceneRecord {
            id: 1,
            name: String::from("Tavern Hall"),
            default_grid_size: 50.0,
            default_unit_per_cell: 5.0,
            default_unit_label: String::from("ft"),
            camera_center_x: None,
            camera_center_y: None,
            camera_zoom: None,
            placements: vec![atelier_core::campaign::SceneMapPlacement::from_map(
                7, 1, &map, 100.0, 100.0, 1.0, 0,
            )],
            fog: SceneFogOfWar::default(),
        };
        let mut tokens = vec![
            TokenRecord {
                id: 1,
                scene_id: 1,
                label: String::from("Inside"),
                x: 200.0,
                y: 180.0,
                size: 1.0,
                color: String::from("#3b82f6"),
                actor_id: None,
                image_asset_hash: None,
                visible_to_players: true,
                health_bar: None,
            },
            TokenRecord {
                id: 2,
                scene_id: 1,
                label: String::from("Outside"),
                x: 500.0,
                y: 400.0,
                size: 1.0,
                color: String::from("#ef4444"),
                actor_id: None,
                image_asset_hash: None,
                visible_to_players: true,
                health_bar: None,
            },
        ];

        let ctx = egui::Context::default();
        theme::install(&ctx);
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        let mut state = CanvasState::default();
        state.camera.center = Vec2::new(400.0, 300.0);

        let run_ev = |state: &mut CanvasState,
                      scene: &mut SceneRecord,
                      tokens: &mut [TokenRecord],
                      allow_map_edit: bool,
                      events: Vec<egui::Event>,
                      time: f64| {
            let mut out_actions = Vec::new();
            let _ = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    out_actions =
                        state.show(ui, scene, std::slice::from_ref(&map), tokens, allow_map_edit);
                },
            );
            out_actions
        };
        let click_at = |pos: Pos2| {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };

        // Remote player double-click cannot select or move map.
        let p = Pos2::new(150.0, 140.0);
        let _ = run_ev(&mut state, &mut scene, &mut tokens, false, click_at(p), 0.1);
        let _ = run_ev(&mut state, &mut scene, &mut tokens, false, click_at(p), 0.2);
        assert_eq!(state.selected_placement_id, None);

        // GM single-click drag does not move map.
        let _ = run_ev(
            &mut state,
            &mut scene,
            &mut tokens,
            true,
            vec![
                egui::Event::PointerMoved(p),
                egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerMoved(Pos2::new(210.0, 180.0)),
                egui::Event::PointerButton {
                    pos: Pos2::new(210.0, 180.0),
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            1.0,
        );
        assert_eq!(scene.placements[0].x, 100.0);
        assert_eq!(state.selected_placement_id, None);

        // GM double-click selects map with move_tokens_with_map defaulting to false.
        let _ = run_ev(&mut state, &mut scene, &mut tokens, true, click_at(p), 2.0);
        let _ = run_ev(&mut state, &mut scene, &mut tokens, true, click_at(p), 2.1);
        assert_eq!(state.selected_placement_id, Some(7));
        assert!(!state.move_tokens_with_map);

        // Dragging with toggle off moves map only.
        state.begin_placement_grab(7, 100.0, 100.0, (100.0, 100.0, 400.0, 300.0), p, 1, &tokens);
        assert!(state.update_dragged_placement(7, Pos2::new(200.0, 190.0), &mut scene, &mut tokens));
        state.placement_drag_moved = true;
        let mut actions = Vec::new();
        state.finish_placement_grab(&scene, &tokens, &mut actions);
        assert!((scene.placements[0].x - 150.0).abs() < 1e-4);
        assert!((scene.placements[0].y - 150.0).abs() < 1e-4);
        assert!((tokens[0].x - 200.0).abs() < 1e-4);
        assert!(matches!(
            actions.as_slice(),
            [CanvasAction::PlacementMoved { placement_id: 7, .. }]
        ));

        // Dragging with move_tokens_with_map enabled carries Inside token only.
        state.move_tokens_with_map = true;
        state.begin_placement_grab(
            7,
            150.0,
            150.0,
            (150.0, 150.0, 450.0, 350.0),
            Pos2::new(200.0, 200.0),
            1,
            &tokens,
        );
        assert!(state.update_dragged_placement(7, Pos2::new(240.0, 230.0), &mut scene, &mut tokens));
        state.placement_drag_moved = true;
        let mut carried_actions = Vec::new();
        state.finish_placement_grab(&scene, &tokens, &mut carried_actions);
        assert!((scene.placements[0].x - 190.0).abs() < 1e-4);
        assert!((scene.placements[0].y - 180.0).abs() < 1e-4);
        assert!((tokens[0].x - 240.0).abs() < 1e-4);
        assert!((tokens[0].y - 210.0).abs() < 1e-4);
        assert!((tokens[1].x - 500.0).abs() < 1e-4);
        assert!((tokens[1].y - 400.0).abs() < 1e-4);
        assert_eq!(carried_actions.len(), 2);

        // Deselect resets move_tokens_with_map back to false.
        state.clear_placement_selection();
        assert_eq!(state.selected_placement_id, None);
        assert!(!state.move_tokens_with_map);
    }

    #[test]
    fn draw_tokens_adapts_name_pill_and_health_bar_to_light_theme() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        theme::apply_appearance(
            &ctx,
            theme::ThemePreset::AtelierLight,
            theme::AccentPreset::Brass,
        );
        let light_bg = theme::ruler_label_bg();
        let light_text = theme::text_primary();
        let light_hp_ok = theme::hp_bar_fill(0.8);

        let scene = SceneRecord {
            id: 1,
            name: String::from("Light Arena"),
            default_grid_size: 64.0,
            default_unit_per_cell: 5.0,
            default_unit_label: String::from("ft"),
            camera_center_x: None,
            camera_center_y: None,
            camera_zoom: None,
            placements: Vec::new(),
            fog: SceneFogOfWar::default(),
        };
        let tokens = vec![TokenRecord {
            id: 1,
            scene_id: 1,
            label: String::from("Scout"),
            x: 100.0,
            y: 100.0,
            size: 1.0,
            color: String::from("#3b82f6"),
            actor_id: Some(1),
            image_asset_hash: None,
            visible_to_players: true,
            health_bar: Some(atelier_core::campaign::TokenHealthBar {
                ratio: 0.8,
                has_temp_hp: false,
                current: Some(16),
                max: Some(20),
                temp: Some(0),
            }),
        }];
        let camera = Camera2D {
            center: Vec2::new(100.0, 100.0),
            zoom: 1.0,
        };
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0))),
            ..Default::default()
        };
        let out = ctx.run_ui(input, |ui| {
            draw_tokens(
                ui.painter(),
                ui.max_rect(),
                &camera,
                &scene,
                &[],
                &tokens,
                &[],
                None,
                None,
                &HashMap::new(),
            );
        });
        let has_light_pill = out
            .shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::epaint::Shape::Rect(r) if r.fill == light_bg));
        let has_light_hp = out
            .shapes
            .iter()
            .any(|cs| matches!(&cs.shape, egui::epaint::Shape::Rect(r) if r.fill == light_hp_ok));
        let has_dark_label = out.shapes.iter().any(|cs| {
            matches!(
                &cs.shape,
                egui::epaint::Shape::Text(t)
                    if t.galley.text() == "Scout"
                        && t.galley.job.sections.first().map(|s| s.format.color) == Some(light_text)
            )
        });
        assert!(has_light_pill, "expected light-themed name/HP pill background");
        assert!(has_light_hp, "expected light-themed HP bar fill");
        assert!(has_dark_label, "expected dark label text on Atelier Light");
        assert_ne!(light_bg, Color32::from_rgba_premultiplied(14, 16, 21, 224));
    }

    #[test]
    fn fog_chunk_cache_reuses_textures_across_pan_zoom_opacity_and_preview() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut fog = SceneFogOfWar::default();
        fog.enabled = true;
        fog.push_op(FogOp {
            mode: FogMode::Reveal,
            shape: FogShape::Rect {
                min_x: 0.0,
                min_y: 0.0,
                max_x: 300.0,
                max_y: 300.0,
            },
        });
        let mut scene = SceneRecord {
            id: 42,
            name: String::from("Sun Vault"),
            default_grid_size: 64.0,
            default_unit_per_cell: 5.0,
            default_unit_label: String::from("ft"),
            camera_center_x: None,
            camera_center_y: None,
            camera_zoom: None,
            placements: Vec::new(),
            fog,
        };
        let mut state = CanvasState {
            fog_viewer_is_gm: true,
            fog_gm_opacity: 0.5,
            ..Default::default()
        };
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0));
        let run = |st: &mut CanvasState, sc: &mut SceneRecord| {
            let _ = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    st.show(ui, sc, &[], &mut [], true);
                },
            );
        };

        run(&mut state, &mut scene);
        let initial_rasters = state.fog_raster_count();
        assert!(initial_rasters >= 1);
        assert!(state.fog_chunk_cache_len() >= 1);

        // Changing opacity, preview mode, and zooming within same chunks must NOT re-rasterize.
        state.fog_gm_opacity = 0.85;
        run(&mut state, &mut scene);
        state.fog_preview_as_player = true;
        run(&mut state, &mut scene);
        state.camera.zoom = 1.4;
        run(&mut state, &mut scene);
        assert_eq!(state.fog_raster_count(), initial_rasters);

        // Mutating fog invalidates cache and re-rasterizes.
        scene.fog.push_op(FogOp {
            mode: FogMode::Hide,
            shape: FogShape::Rect {
                min_x: 50.0,
                min_y: 50.0,
                max_x: 120.0,
                max_y: 120.0,
            },
        });
        run(&mut state, &mut scene);
        assert!(state.fog_raster_count() > initial_rasters);
    }

    #[test]
    fn fog_tool_rect_polygon_brush_and_owned_token_drag_in_fog_work() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut fog = SceneFogOfWar::default();
        fog.enabled = true;
        let mut scene = SceneRecord {
            id: 50,
            name: String::from("Lower Crypt"),
            default_grid_size: 64.0,
            default_unit_per_cell: 5.0,
            default_unit_label: String::from("ft"),
            camera_center_x: None,
            camera_center_y: None,
            camera_zoom: None,
            placements: Vec::new(),
            fog,
        };
        let mut state = CanvasState {
            tool: CanvasTool::Fog,
            fog_mode: FogMode::Reveal,
            fog_shape: FogToolShape::Rect,
            snap_to_grid: false,
            ..Default::default()
        };
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 400.0));
        let frame = |st: &mut CanvasState,
                     sc: &mut SceneRecord,
                     toks: &mut [TokenRecord],
                     allow_gm: bool,
                     events: Vec<egui::Event>| {
            let mut out_actions = Vec::new();
            let out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    out_actions = st.show(ui, sc, &[], toks, allow_gm);
                },
            );
            (out_actions, out)
        };

        // Rect drag commit.
        let p0 = Pos2::new(100.0, 100.0);
        let p1 = Pos2::new(220.0, 180.0);
        let _ = frame(&mut state, &mut scene, &mut [], true, vec![egui::Event::PointerMoved(p0)]);
        let _ = frame(
            &mut state,
            &mut scene,
            &mut [],
            true,
            vec![egui::Event::PointerButton {
                pos: p0,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        let _ = frame(&mut state, &mut scene, &mut [], true, vec![egui::Event::PointerMoved(p1)]);
        let (rect_actions, _) = frame(
            &mut state,
            &mut scene,
            &mut [],
            true,
            vec![egui::Event::PointerButton {
                pos: p1,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(rect_actions.iter().any(|a| matches!(
            a,
            CanvasAction::FogOpCommitted(FogOp {
                mode: FogMode::Reveal,
                shape: FogShape::Rect { .. }
            })
        )));

        // Polygon commit via Enter.
        state.fog_shape = FogToolShape::Polygon;
        state.fog_polygon_points = vec![
            Pos2::new(0.0, 0.0),
            Pos2::new(100.0, 0.0),
            Pos2::new(50.0, 80.0),
        ];
        let (poly_actions, _) = frame(
            &mut state,
            &mut scene,
            &mut [],
            true,
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(poly_actions.iter().any(|a| matches!(
            a,
            CanvasAction::FogOpCommitted(FogOp {
                shape: FogShape::Polygon { .. },
                ..
            })
        )));

        // Brush dab commit.
        state.fog_shape = FogToolShape::Brush;
        state.fog_brush_radius = 40.0;
        let bp = Pos2::new(300.0, 200.0);
        let _ = frame(&mut state, &mut scene, &mut [], true, vec![egui::Event::PointerMoved(bp)]);
        let _ = frame(
            &mut state,
            &mut scene,
            &mut [],
            true,
            vec![egui::Event::PointerButton {
                pos: bp,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        let (brush_actions, _) = frame(
            &mut state,
            &mut scene,
            &mut [],
            true,
            vec![egui::Event::PointerButton {
                pos: bp,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(brush_actions.iter().any(|a| matches!(
            a,
            CanvasAction::FogOpCommitted(FogOp {
                shape: FogShape::Brush { .. },
                ..
            })
        )));

        // Player view renders owned token above fog and hides non-owned fogged token, allowing drag.
        let mut tokens = vec![
            TokenRecord {
                id: 1,
                scene_id: 50,
                label: String::from("Kestrel"),
                x: 0.0,
                y: 0.0,
                size: 1.0,
                color: String::from("#3b82f6"),
                actor_id: Some(1),
                image_asset_hash: None,
                visible_to_players: true,
                health_bar: None,
            },
            TokenRecord {
                id: 2,
                scene_id: 50,
                label: String::from("Cave Stalker"),
                x: 120.0,
                y: 0.0,
                size: 1.0,
                color: String::from("#ef4444"),
                actor_id: Some(2),
                image_asset_hash: None,
                visible_to_players: true,
                health_bar: None,
            },
        ];
        state.tool = CanvasTool::Select;
        state.fog_viewer_is_gm = false;
        state.fog_owned_token_ids = vec![1];
        let (_, player_out) = frame(&mut state, &mut scene, &mut tokens, false, vec![]);
        let texts: Vec<String> = player_out
            .shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::epaint::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
        assert!(texts.iter().any(|t| t == "Kestrel"));
        assert!(!texts.iter().any(|t| t == "Cave Stalker"));

        // Drag owned token inside fog.
        let t_start = state.camera.world_to_screen(Pos2::new(0.0, 0.0), screen);
        let t_end = state.camera.world_to_screen(Pos2::new(80.0, 40.0), screen);
        let _ = frame(&mut state, &mut scene, &mut tokens, false, vec![egui::Event::PointerMoved(t_start)]);
        let _ = frame(
            &mut state,
            &mut scene,
            &mut tokens,
            false,
            vec![egui::Event::PointerButton {
                pos: t_start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        let _ = frame(&mut state, &mut scene, &mut tokens, false, vec![egui::Event::PointerMoved(t_end)]);
        let (drag_actions, _) = frame(
            &mut state,
            &mut scene,
            &mut tokens,
            false,
            vec![egui::Event::PointerButton {
                pos: t_end,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(drag_actions
            .iter()
            .any(|a| matches!(a, CanvasAction::TokenMoved { token_id: 1, .. })));
    }

    #[test]
    fn fog_edges_are_antialiased_and_curved_brush_preview_uses_single_texture() {
        // 1. Diagonal polygon and curved brush produce intermediate AA alpha values.
        let mut fog = SceneFogOfWar {
            enabled: true,
            default_hidden: true,
            ops: vec![
                FogOp {
                    mode: FogMode::Reveal,
                    shape: FogShape::Polygon {
                        points: vec![[50.0, 50.0], [200.0, 120.0], [100.0, 220.0]],
                    },
                },
                FogOp {
                    mode: FogMode::Reveal,
                    shape: FogShape::Brush {
                        points: vec![[300.0, 120.0], [360.0, 160.0], [340.0, 240.0]],
                        radius: 40.0,
                    },
                },
            ],
        };
        let img = rasterize_fog_chunk(&fog, &[0, 1], 0.0, 0.0);
        let mut saw_aa = false;
        let mut saw_revealed = false;
        let mut saw_hidden = false;
        for px in &img.pixels {
            let a = px.a();
            if a == 0 {
                saw_revealed = true;
            } else if a == 255 {
                saw_hidden = true;
            } else {
                saw_aa = true;
            }
        }
        assert!(saw_revealed && saw_hidden && saw_aa, "expected SDF antialiased fog edges");

        // 2. Curved multi-point brush drag populates continuous textured preview and clears on release.
        let ctx = egui::Context::default();
        theme::install(&ctx);
        fog.ops.clear();
        let mut scene = SceneRecord {
            id: 77,
            name: String::from("Smooth Fog"),
            default_grid_size: 64.0,
            default_unit_per_cell: 5.0,
            default_unit_label: String::from("ft"),
            camera_center_x: None,
            camera_center_y: None,
            camera_zoom: None,
            placements: Vec::new(),
            fog,
        };
        let mut state = CanvasState {
            tool: CanvasTool::Fog,
            fog_shape: FogToolShape::Brush,
            fog_mode: FogMode::Reveal,
            fog_brush_radius: 48.0,
            ..Default::default()
        };
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 400.0));
        let step_ui = |st: &mut CanvasState, sc: &mut SceneRecord, events: Vec<egui::Event>| {
            let _ = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let _ = st.show(ui, sc, &[], &mut [], true);
                },
            );
        };
        let p0 = Pos2::new(150.0, 150.0);
        let p1 = Pos2::new(220.0, 175.0);
        let p2 = Pos2::new(260.0, 240.0);
        step_ui(&mut state, &mut scene, vec![egui::Event::PointerMoved(p0)]);
        step_ui(
            &mut state,
            &mut scene,
            vec![egui::Event::PointerButton {
                pos: p0,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        step_ui(&mut state, &mut scene, vec![egui::Event::PointerMoved(p1)]);
        step_ui(&mut state, &mut scene, vec![egui::Event::PointerMoved(p2)]);
        assert!(
            state.fog_brush_preview_tex.is_some(),
            "expected continuous brush preview texture during curved drag"
        );
        step_ui(
            &mut state,
            &mut scene,
            vec![egui::Event::PointerButton {
                pos: p2,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(
            state.fog_brush_preview_tex.is_none(),
            "expected brush preview texture to clear on release"
        );
    }

    #[test]
    fn ruler_hover_previews_dynamic_snap_and_drags_center_to_vertex() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let map = MapRecord {
            id: 1,
            name: String::from("Arena"),
            map_kind: MapKind::Zone,
            grid_kind: GridKind::Square,
            grid_size: 64.0,
            grid_offset_x: 0.0,
            grid_offset_y: 0.0,
            unit_per_cell: 5.0,
            unit_label: String::from("ft"),
            asset_hash: String::from("h"),
            width: 512,
            height: 512,
        };
        let mut scene = SceneRecord {
            id: 1,
            name: String::from("Arena"),
            default_grid_size: 64.0,
            default_unit_per_cell: 5.0,
            default_unit_label: String::from("ft"),
            camera_center_x: None,
            camera_center_y: None,
            camera_zoom: None,
            placements: vec![atelier_core::campaign::SceneMapPlacement::from_map(
                1, 1, &map, 0.0, 0.0, 1.0, 0,
            )],
            fog: SceneFogOfWar::default(),
        };
        let mut state = CanvasState {
            tool: CanvasTool::Ruler,
            snap_to_grid: true,
            ..Default::default()
        };
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 400.0));
        let frame = |st: &mut CanvasState, sc: &mut SceneRecord, events: Vec<egui::Event>| {
            ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::NONE)
                        .show_inside(ui, |ui| {
                            let _ = st.show(ui, sc, std::slice::from_ref(&map), &mut [], true);
                        });
                },
            )
        };
        let find_snap_dot = |out: &egui::FullOutput, expected: Pos2| {
            out.shapes.iter().any(|cs| {
                matches!(&cs.shape, egui::epaint::Shape::Circle(c)
                    if (c.radius - 4.5).abs() < 0.1
                        && (c.center - expected).length() < 0.5)
            })
        };

        // Warm up widget rect registration so egui populates hover_pos().
        let _ = frame(&mut state, &mut scene, vec![]);

        // Hover near center (32, 32) -> golden dot appears at snapped center.
        let center_world = Pos2::new(32.0, 32.0);
        let center_screen = state.camera.world_to_screen(center_world, screen);
        let hover_c = state.camera.world_to_screen(Pos2::new(36.0, 30.0), screen);
        let out_c = frame(&mut state, &mut scene, vec![egui::Event::PointerMoved(hover_c)]);
        assert!(find_snap_dot(&out_c, center_screen));

        // Hover near vertex (128, 64) -> dot moves to snapped vertex.
        let vertex_world = Pos2::new(128.0, 64.0);
        let vertex_screen = state.camera.world_to_screen(vertex_world, screen);
        let hover_v = state.camera.world_to_screen(Pos2::new(125.0, 66.0), screen);
        let out_v = frame(&mut state, &mut scene, vec![egui::Event::PointerMoved(hover_v)]);
        assert!(find_snap_dot(&out_v, vertex_screen));

        // Alt held or snap off hides preview marker.
        let alt_out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                modifiers: egui::Modifiers {
                    alt: true,
                    ..Default::default()
                },
                events: vec![egui::Event::PointerMoved(hover_v)],
                ..Default::default()
            },
            |ui| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show_inside(ui, |ui| {
                        let _ = state.show(ui, &mut scene, std::slice::from_ref(&map), &mut [], true);
                    });
            },
        );
        assert!(!find_snap_dot(&alt_out, vertex_screen));

        state.snap_to_grid = false;
        let nosnap_out = frame(&mut state, &mut scene, vec![egui::Event::PointerMoved(hover_v)]);
        assert!(!find_snap_dot(&nosnap_out, vertex_screen));
        state.snap_to_grid = true;

        // Dragging from near center (32, 32) to near vertex (128, 64) snaps each independently.
        let _ = frame(&mut state, &mut scene, vec![egui::Event::PointerMoved(hover_c)]);
        let _ = frame(
            &mut state,
            &mut scene,
            vec![egui::Event::PointerButton {
                pos: hover_c,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        let _ = frame(&mut state, &mut scene, vec![egui::Event::PointerMoved(hover_v)]);
        assert_eq!(state.ruler_start, Some(center_world));
        assert_eq!(state.ruler_end, Some(vertex_world));
    }
}
