//! A project-scoped stdio session runs in its own process, independent of the bin workbench.
use eframe::egui;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

#[derive(Default)]
struct Activity {
    running: Vec<&'static str>,
    last: Option<&'static str>,
    ended: bool,
    error: Option<String>,
}
impl Activity {
    fn update(&mut self, tool: &'static str, started: bool) {
        if started {
            self.running.push(tool);
        } else if let Some(i) = self.running.iter().position(|&t| t == tool) {
            self.running.swap_remove(i);
            self.last = Some(tool);
        }
    }
}

struct Monitor {
    folder: PathBuf,
    activity: Arc<Mutex<Activity>>,
}
impl eframe::App for Monitor {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.should_close(ui) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}
impl Monitor {
    fn should_close(&self, ui: &mut egui::Ui) -> bool {
        let activity = self
            .activity
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if activity.ended {
            return true;
        }
        let mut disconnect = false;
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("SCAD assistant");
            ui.label("This MCP session can read and change saved project files.");
            egui::ScrollArea::vertical().max_height(46.).show(ui, |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(self.folder.display().to_string()).monospace(),
                    )
                    .wrap(),
                );
            });
            ui.separator();
            ui.horizontal(|ui| {
                if let Some(tool) = activity.running.last() {
                    ui.spinner();
                    ui.label(format!("Running {tool}"));
                } else if let Some(tool) = activity.last {
                    ui.label(format!("Last request · {tool}"));
                } else {
                    ui.label("Waiting for a request");
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Disconnect").clicked() {
                        disconnect = true;
                    }
                });
            });
        });
        disconnect
    }
}

pub fn run(folder: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    if !folder.is_absolute() {
        return Err("Provide the absolute path to one SCAD project folder.".into());
    }
    let server = scad_mcp::Server::new(&folder)?.with_model_files(workbox_scad_ui::model_files);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([510., 185.])
            .with_min_inner_size([400., 170.]),
        ..Default::default()
    };
    let result = Arc::new(Mutex::new(Activity::default()));
    let activity = result.clone();
    eframe::run_native(
        "Maker Workbox · SCAD assistant",
        options,
        Box::new(move |cc| {
            crate::shell::fonts(&cc.egui_ctx);

            let monitor = Monitor {
                folder,
                activity: activity.clone(),
            };
            let progress = activity.clone();
            let ctx = cc.egui_ctx.clone();
            let repaint = ctx.clone();
            let server = server.with_activity(move |tool, started| {
                progress
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .update(tool, started);
                repaint.request_repaint();
            });
            std::thread::spawn(move || {
                let error = scad_mcp::serve_stdio(server).err().map(|e| e.to_string());
                {
                    let mut state = activity
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    state.error = error;
                    state.ended = true;
                }
                ctx.request_repaint();
            });
            Ok(Box::new(monitor))
        }),
    )?;
    let mut result = result
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(error) = result.error.take() {
        return Err(error.into());
    }
    Ok(())
}

#[test]
fn disconnect_remains_reachable_with_a_long_project_path() {
    use egui_kittest::{Harness, kittest::Queryable};
    let monitor = Monitor {
        folder: PathBuf::from("A long project folder/".repeat(80)),
        activity: Default::default(),
    };
    {
        let mut activity = monitor.activity.lock().unwrap();
        activity.update("export_model", true);
        activity.update("export_model", false);
    }
    let mut h = Harness::builder()
        .with_size(egui::vec2(400., 170.))
        .build_ui_state(
            |ui, (monitor, closed): &mut (Monitor, bool)| {
                *closed |= monitor.should_close(ui);
            },
            (monitor, false),
        );
    h.run();
    assert!(!h.state().1);
    h.get_by_label("Last request · export_model");
    h.get_by_label("Disconnect").click();
    h.run();
    assert!(h.state().1);
}
