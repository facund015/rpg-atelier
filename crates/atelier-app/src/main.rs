mod canvas;

use atelier_core::assets::prepare_map_image;
use atelier_core::campaign::{CampaignSnapshot, CampaignStore};
use atelier_core::dice;
use atelier_core::grid::{snap_to_cell_center, GridKind};
use canvas::{CanvasAction, CanvasState, CanvasTool};
use eframe::egui;
use std::path::Path;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("RPG Atelier")
            .with_inner_size([1280.0, 800.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    eframe::run_native(
        "RPG Atelier",
        options,
        Box::new(|_cc| Ok(Box::new(AtelierApp::default()))),
    )
}

struct AtelierApp {
    campaign_name_input: String,
    campaign_path_input: String,
    map_path_input: String,
    new_token_label: String,
    actor_input: String,
    dice_input: String,
    status_message: String,
    store: Option<CampaignStore>,
    snapshot: Option<CampaignSnapshot>,
    canvas: CanvasState,
}

impl Default for AtelierApp {
    fn default() -> Self {
        let protocol = String::from_utf8_lossy(atelier_net::ALPN_PROTOCOL);
        Self {
            campaign_name_input: String::from("New Campaign"),
            campaign_path_input: String::from("campaign.sqlite"),
            map_path_input: String::new(),
            new_token_label: String::from("Hero"),
            actor_input: String::from("GM"),
            dice_input: String::from("2d20kh1+5"),
            status_message: format!("Ready ({protocol}) — create or open a local campaign."),
            store: None,
            snapshot: None,
            canvas: CanvasState::default(),
        }
    }
}

impl AtelierApp {
    fn create_campaign(&mut self) {
        match CampaignStore::create(&self.campaign_path_input, &self.campaign_name_input) {
            Ok(store) => match store.load_snapshot() {
                Ok(snap) => {
                    self.status_message = format!(
                        "Created campaign '{}' at {}",
                        snap.metadata.name, self.campaign_path_input
                    );
                    self.snapshot = Some(snap);
                    self.store = Some(store);
                    self.canvas = CanvasState::default();
                }
                Err(err) => self.status_message = format!("Load error: {err}"),
            },
            Err(err) => self.status_message = format!("Create error: {err}"),
        }
    }

    fn open_campaign(&mut self) {
        match CampaignStore::open(&self.campaign_path_input) {
            Ok(store) => match store.load_snapshot() {
                Ok(snap) => {
                    self.status_message = format!(
                        "Opened campaign '{}' ({} tokens, {} log entries)",
                        snap.metadata.name,
                        snap.tokens.len(),
                        snap.log_entries.len()
                    );
                    self.campaign_name_input = snap.metadata.name.clone();
                    self.snapshot = Some(snap);
                    self.store = Some(store);
                    self.canvas = CanvasState::default();
                }
                Err(err) => self.status_message = format!("Load error: {err}"),
            },
            Err(err) => self.status_message = format!("Open error: {err}"),
        }
    }

    fn import_map_from_path(&mut self, path: &Path) {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(err) => {
                self.status_message = format!("Map read error: {err}");
                return;
            }
        };
        self.import_map_bytes(&bytes, &path.display().to_string());
    }

    fn import_map_bytes(&mut self, bytes: &[u8], source_label: &str) {
        let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) else {
            self.status_message = String::from("Create or open a campaign before importing a map.");
            return;
        };

        let prepared = match prepare_map_image(bytes) {
            Ok(img) => img,
            Err(err) => {
                self.status_message = format!("Map import error: {err}");
                return;
            }
        };

        let hash = match store.store_asset(&prepared) {
            Ok(h) => h,
            Err(err) => {
                self.status_message = format!("Asset storage error: {err}");
                return;
            }
        };

        if let Some(scene) = snap.scenes.first_mut() {
            scene.map_asset_hash = Some(hash);
            if let Err(err) = store.update_scene(scene) {
                self.status_message = format!("Scene update error: {err}");
                return;
            }
            self.canvas
                .camera
                .reset(Some([prepared.width, prepared.height]));
            self.status_message = format!(
                "Loaded map {} ({}x{})",
                source_label, prepared.width, prepared.height
            );
        }
    }

    fn spawn_token(&mut self) {
        let (Some(store), Some(snap)) = (&self.store, &mut self.snapshot) else {
            return;
        };
        let Some(scene) = snap.scenes.first() else {
            return;
        };

        let raw_x = self.canvas.camera.center.x;
        let raw_y = self.canvas.camera.center.y;
        let (x, y) = if self.canvas.snap_to_grid {
            snap_to_cell_center(
                raw_x,
                raw_y,
                scene.grid_kind,
                scene.grid_size,
                scene.grid_offset_x,
                scene.grid_offset_y,
            )
        } else {
            (raw_x, raw_y)
        };

        let label = if self.new_token_label.trim().is_empty() {
            "Token"
        } else {
            self.new_token_label.trim()
        };

        match store.create_token(scene.id, label, x, y, 1.0, "#3b82f6") {
            Ok(token) => {
                self.canvas.selected_token_id = Some(token.id);
                snap.tokens.push(token);
                self.status_message = format!("Spawned token '{label}'");
            }
            Err(err) => self.status_message = format!("Token error: {err}"),
        }
    }

    fn submit_roll(&mut self) {
        let Some(store) = &self.store else {
            self.status_message = String::from("Create or open a campaign before rolling dice.");
            return;
        };

        let actor = if self.actor_input.trim().is_empty() {
            "Player"
        } else {
            self.actor_input.trim()
        };

        match dice::evaluate(&self.dice_input) {
            Ok(outcome) => {
                let summary = outcome.summary();
                match store.append_log("roll", actor, &summary) {
                    Ok(entry) => {
                        if let Some(snap) = &mut self.snapshot {
                            snap.log_entries.push(entry);
                        }
                        self.status_message = format!("Rolled {summary}");
                    }
                    Err(err) => self.status_message = format!("Failed to save roll: {err}"),
                }
            }
            Err(err) => self.status_message = format!("Roll error: {err}"),
        }
    }

    fn sync_active_map_texture(&mut self, ctx: &egui::Context) {
        let (Some(store), Some(snap)) = (&self.store, &self.snapshot) else {
            self.canvas.map_texture = None;
            return;
        };
        let Some(hash) = snap
            .scenes
            .first()
            .and_then(|s| s.map_asset_hash.as_deref())
        else {
            self.canvas.map_texture = None;
            return;
        };

        if self
            .canvas
            .map_texture
            .as_ref()
            .is_some_and(|cached| cached.hash == hash)
        {
            return;
        }

        match store.load_asset(hash) {
            Ok(asset) => {
                if let Err(err) = self.canvas.ensure_map_texture(ctx, asset.as_ref()) {
                    self.status_message = format!("Texture decode error: {err}");
                }
            }
            Err(err) => self.status_message = format!("Asset load error: {err}"),
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        let Some(file) = dropped.into_iter().next() else {
            return;
        };
        if let Some(bytes) = file.bytes {
            self.import_map_bytes(&bytes, &file.name);
        } else if let Some(path) = file.path {
            self.import_map_from_path(&path);
        }
    }
}

impl eframe::App for AtelierApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_dropped_files(ctx);
        self.sync_active_map_texture(ctx);

        egui::TopBottomPanel::top("campaign_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Campaign:");
                ui.text_edit_singleline(&mut self.campaign_name_input);
                ui.label("File:");
                ui.text_edit_singleline(&mut self.campaign_path_input);
                if ui.button("Create").clicked() {
                    self.create_campaign();
                }
                if ui.button("Open").clicked() {
                    self.open_campaign();
                }
            });
            ui.label(&self.status_message);

            if self.snapshot.is_some() {
                ui.separator();
                self.render_scene_toolbar(ui);
            }
        });

        if self.snapshot.is_some() {
            egui::SidePanel::right("session_panel")
                .default_width(300.0)
                .show(ctx, |ui| {
                    self.render_side_panel(ui);
                });
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            let Some(snap) = &mut self.snapshot else {
                ui.centered_and_justified(|ui| {
                    ui.label("Create a new campaign or open an existing .sqlite file in the top bar.");
                });
                return;
            };

            let Some(scene) = snap.scenes.first() else {
                return;
            };
            let actions = self.canvas.show(ui, scene, &mut snap.tokens);
            if let Some(store) = &self.store {
                for action in actions {
                    match action {
                        CanvasAction::TokenMoved { token_id, x, y } => {
                            if let Err(err) = store.move_token(token_id, x, y) {
                                self.status_message = format!("Token move save error: {err}");
                            }
                        }
                    }
                }
            }
        });
    }
}

impl AtelierApp {
    fn render_scene_toolbar(&mut self, ui: &mut egui::Ui) {
        let mut scene_changed = false;
        let mut load_map_clicked = false;
        let mut spawn_clicked = false;

        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.canvas.tool, CanvasTool::Select, "Select");
            ui.selectable_value(&mut self.canvas.tool, CanvasTool::Ruler, "Ruler");
            ui.checkbox(&mut self.canvas.snap_to_grid, "Snap");
            if ui.button("Reset View").clicked() {
                let map_size = self.canvas.map_texture.as_ref().map(|m| m.size);
                self.canvas.camera.reset(map_size);
            }

            ui.separator();
            if let Some(scene) = self.snapshot.as_mut().and_then(|s| s.scenes.first_mut()) {
                ui.label("Grid:");
                for (kind, label) in [
                    (GridKind::Square, "Square"),
                    (GridKind::Hex, "Hex"),
                    (GridKind::None, "None"),
                ] {
                    if ui.selectable_value(&mut scene.grid_kind, kind, label).changed() {
                        scene_changed = true;
                    }
                }
                ui.label("Cell px:");
                if ui
                    .add(egui::DragValue::new(&mut scene.grid_size).range(16.0..=256.0))
                    .changed()
                {
                    scene_changed = true;
                }
                ui.label("Off X:");
                if ui
                    .add(egui::DragValue::new(&mut scene.grid_offset_x).speed(1.0))
                    .changed()
                {
                    scene_changed = true;
                }
                ui.label("Off Y:");
                if ui
                    .add(egui::DragValue::new(&mut scene.grid_offset_y).speed(1.0))
                    .changed()
                {
                    scene_changed = true;
                }
            }

            ui.separator();
            ui.label("Map:");
            ui.add(
                egui::TextEdit::singleline(&mut self.map_path_input)
                    .hint_text("Path or drop PNG/JPEG/WebP")
                    .desired_width(180.0),
            );
            if ui.button("Load Map").clicked() {
                load_map_clicked = true;
            }

            ui.separator();
            ui.add(egui::TextEdit::singleline(&mut self.new_token_label).desired_width(80.0));
            if ui.button("+ Token").clicked() {
                spawn_clicked = true;
            }
        });

        if scene_changed {
            if let (Some(store), Some(scene)) = (
                &self.store,
                self.snapshot.as_ref().and_then(|s| s.scenes.first()),
            ) {
                if let Err(err) = store.update_scene(scene) {
                    self.status_message = format!("Scene save error: {err}");
                }
            }
        }
        if load_map_clicked && !self.map_path_input.trim().is_empty() {
            let path = self.map_path_input.trim().to_string();
            self.import_map_from_path(Path::new(&path));
        }
        if spawn_clicked {
            self.spawn_token();
        }
    }

    fn render_side_panel(&mut self, ui: &mut egui::Ui) {
        if let Some(selected_id) = self.canvas.selected_token_id {
            let mut token_updated = false;
            let mut delete_requested = false;
            if let Some(token) = self
                .snapshot
                .as_mut()
                .and_then(|s| s.tokens.iter_mut().find(|t| t.id == selected_id))
            {
                ui.heading("Selected Token");
                ui.horizontal(|ui| {
                    ui.label("Label:");
                    if ui.text_edit_singleline(&mut token.label).changed() {
                        token_updated = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Size (cells):");
                    if ui
                        .add(
                            egui::DragValue::new(&mut token.size)
                                .speed(0.1)
                                .range(0.5..=4.0),
                        )
                        .changed()
                    {
                        token_updated = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Color:");
                    for (hex, name) in [
                        ("#3b82f6", "Blue"),
                        ("#22c55e", "Green"),
                        ("#ef4444", "Red"),
                        ("#eab308", "Gold"),
                        ("#a855f7", "Purple"),
                    ] {
                        if ui.selectable_label(token.color == hex, name).clicked() {
                            token.color = hex.to_string();
                            token_updated = true;
                        }
                    }
                });
                if ui.button("Delete Token").clicked() {
                    delete_requested = true;
                }
                ui.separator();
            }

            if token_updated {
                if let (Some(store), Some(token)) = (
                    &self.store,
                    self.snapshot
                        .as_ref()
                        .and_then(|s| s.tokens.iter().find(|t| t.id == selected_id)),
                ) {
                    if let Err(err) = store.update_token(token) {
                        self.status_message = format!("Token update error: {err}");
                    }
                }
            }

            if delete_requested {
                if let Some(store) = &self.store {
                    if let Err(err) = store.delete_token(selected_id) {
                        self.status_message = format!("Token delete error: {err}");
                    } else if let Some(snap) = &mut self.snapshot {
                        snap.tokens.retain(|t| t.id != selected_id);
                        self.canvas.selected_token_id = None;
                    }
                }
            }
        }

        ui.heading("Dice & Session Log");
        let mut roll_triggered = false;
        ui.horizontal(|ui| {
            ui.label("Actor:");
            ui.add(egui::TextEdit::singleline(&mut self.actor_input).desired_width(80.0));
        });
        ui.horizontal(|ui| {
            ui.label("Dice:");
            let resp = ui.add(egui::TextEdit::singleline(&mut self.dice_input).desired_width(140.0));
            if (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                || ui.button("Roll").clicked()
            {
                roll_triggered = true;
            }
        });
        if roll_triggered {
            self.submit_roll();
        }

        ui.separator();
        if let Some(snap) = &self.snapshot {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for entry in snap.log_entries.iter().rev() {
                        ui.label(format!("[{}] {}: {}", entry.kind, entry.actor, entry.content));
                    }
                });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn app_controller_creates_campaign_and_persists_roll() {
        let mut path = std::env::temp_dir();
        path.push(format!("rpg_atelier_app_test_{}.sqlite", std::process::id()));
        let _ = fs::remove_file(&path);

        let mut app = AtelierApp {
            campaign_name_input: String::from("Test Table"),
            campaign_path_input: path.display().to_string(),
            actor_input: String::from("Aria"),
            dice_input: String::from("2d20kh1+5"),
            ..Default::default()
        };

        app.create_campaign();
        assert!(app.snapshot.is_some());
        app.submit_roll();
        assert_eq!(app.snapshot.as_ref().unwrap().log_entries.len(), 1);
        drop(app);

        let mut reopened = AtelierApp {
            campaign_path_input: path.display().to_string(),
            ..Default::default()
        };
        reopened.open_campaign();
        assert_eq!(reopened.snapshot.as_ref().unwrap().metadata.name, "Test Table");
        assert_eq!(reopened.snapshot.as_ref().unwrap().log_entries.len(), 1);
        drop(reopened);
        let _ = fs::remove_file(&path);
    }
}
