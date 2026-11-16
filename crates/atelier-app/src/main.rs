use atelier_core::campaign::{CampaignSnapshot, CampaignStore};
use atelier_core::dice;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("RPG Atelier")
            .with_inner_size([960.0, 640.0]),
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
    actor_input: String,
    dice_input: String,
    status_message: String,
    store: Option<CampaignStore>,
    snapshot: Option<CampaignSnapshot>,
}

impl Default for AtelierApp {
    fn default() -> Self {
        let protocol = String::from_utf8_lossy(atelier_net::ALPN_PROTOCOL);
        Self {
            campaign_name_input: String::from("New Campaign"),
            campaign_path_input: String::from("campaign.sqlite"),
            actor_input: String::from("GM"),
            dice_input: String::from("2d20kh1+5"),
            status_message: format!("Ready ({protocol}) — create or open a local campaign."),
            store: None,
            snapshot: None,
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
                        "Opened campaign '{}' ({} log entries)",
                        snap.metadata.name,
                        snap.log_entries.len()
                    );
                    self.campaign_name_input = snap.metadata.name.clone();
                    self.snapshot = Some(snap);
                    self.store = Some(store);
                }
                Err(err) => self.status_message = format!("Load error: {err}"),
            },
            Err(err) => self.status_message = format!("Open error: {err}"),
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
}

impl eframe::App for AtelierApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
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
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            if self.snapshot.is_none() {
                ui.centered_and_justified(|ui| {
                    ui.label("Create a new campaign or open an existing .sqlite file in the top bar.");
                });
                return;
            }

            if let Some(snap) = &self.snapshot {
                ui.heading(&snap.metadata.name);
                if let Some(scene) = snap.scenes.first() {
                    ui.label(format!(
                        "Active Scene: {} ({} grid, {}px)",
                        scene.name, scene.grid_kind, scene.grid_size
                    ));
                }
            }
            ui.separator();

            let mut roll_triggered = false;
            ui.horizontal(|ui| {
                ui.label("Actor:");
                ui.add(egui::TextEdit::singleline(&mut self.actor_input).desired_width(100.0));
                ui.label("Dice:");
                let resp =
                    ui.add(egui::TextEdit::singleline(&mut self.dice_input).desired_width(180.0));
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
            ui.label("Session Log:");
            if let Some(snap) = &self.snapshot {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for entry in snap.log_entries.iter().rev() {
                            ui.label(format!("[{}] {}: {}", entry.kind, entry.actor, entry.content));
                        }
                    });
            }
        });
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
