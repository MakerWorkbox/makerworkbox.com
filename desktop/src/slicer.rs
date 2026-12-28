//! Explicit local handoff. Project data can highlight a slicer but cannot specify a command.
use crate::printer::{Printer, Slicer};
use eframe::egui;
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub fn menu(
    ui: &mut egui::Ui,
    printer: Option<&Printer>,
    name: &str,
    export: impl FnOnce(&Path) -> Result<(), String>,
) -> Option<Result<(), String>> {
    let preferred = printer.map(|p| p.slicer).unwrap_or_default();
    let mut choice = None;
    ui.menu_button("Open in slicer", |ui| {
        ui.set_max_width(260.);
        ui.weak(
            "Save a local 3MF and open it in the selected app. Slicers can use online services.",
        );
        ui.separator();
        for app in [
            Slicer::Orca,
            Slicer::Bambu,
            Slicer::Creality,
            Slicer::Prusa,
            Slicer::Cura,
        ] {
            if ui.selectable_label(preferred == app, app.label()).clicked() {
                choice = Some(app);
                ui.close();
            }
        }
    });
    let app = choice?;
    let path = rfd::FileDialog::new()
        .add_filter("3MF", &["3mf"])
        .set_file_name(format!("{name}.3mf"))
        .save_file()?;
    Some(save_and_open(&path, export, |path| {
        launch(ui.ctx().clone(), app, path)
    }))
}

fn save_and_open(
    path: &Path,
    export: impl FnOnce(&Path) -> Result<(), String>,
    open: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("3mf"))
    {
        return Err("Choose a local file with the .3mf extension.".into());
    }
    export(path)?;
    open(path).map_err(|e| format!("{e} Open the saved file manually at {}", path.display()))
}

fn installed(app: Slicer) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let paths: Vec<_> = {
        let relative = match app {
            Slicer::Orca => "OrcaSlicer/orca-slicer.exe",
            Slicer::Bambu => "Bambu Studio/bambu-studio.exe",
            Slicer::Prusa => "Prusa3D/PrusaSlicer/prusa-slicer.exe",
            Slicer::Creality => "Creality Print/CrealityPrint.exe",
            Slicer::Cura => "UltiMaker Cura/UltiMaker-Cura.exe",
            Slicer::Ask => return None,
        };
        ["ProgramW6432", "ProgramFiles"]
            .into_iter()
            .filter_map(std::env::var_os)
            .map(|root| PathBuf::from(root).join(relative))
            .collect()
    };
    #[cfg(target_os = "macos")]
    let paths = [PathBuf::from("/Applications").join(format!(
        "{}.app",
        match app {
            Slicer::Cura => "UltiMaker Cura",
            Slicer::Ask => return None,
            other => other.label(),
        }
    ))];
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let paths = ["/usr/bin", "/usr/local/bin"].map(|dir| {
        Path::new(dir).join(match app {
            Slicer::Orca => "orca-slicer",
            Slicer::Bambu => "bambu-studio",
            Slicer::Prusa => "prusa-slicer",
            Slicer::Creality => "CrealityPrint",
            Slicer::Cura => "cura",
            Slicer::Ask => "",
        })
    });
    paths.into_iter().find(|p| {
        p.is_absolute()
            && if cfg!(target_os = "macos") {
                p.is_dir()
            } else {
                p.is_file()
            }
    })
}

pub fn notice(ctx: &egui::Context) {
    let id = egui::Id::unique("slicer-failure");
    let Some(message) = ctx.data(|d| d.get_temp::<String>(id)) else {
        return;
    };
    egui::Window::new("Slicer handoff")
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(message);
            if ui.button("Close").clicked() {
                ctx.data_mut(|d| d.remove::<String>(id));
            }
        });
}
fn launch(ctx: egui::Context, app: Slicer, path: &Path) -> Result<(), String> {
    let program = installed(app).ok_or_else(|| {
        format!(
            "Could not find {} in the standard installation folders.",
            app.label()
        )
    })?;
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("/usr/bin/open");
        c.arg("-a").arg(program);
        c
    };
    #[cfg(not(target_os = "macos"))]
    let mut cmd = Command::new(program);
    let mut process = cmd
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Could not start {}. {e}", app.label()))?;
    let saved = path.to_owned();
    std::thread::spawn(move || {
        if !process.wait().is_ok_and(|status| status.success()) {
            let message = format!(
                "{} exited with an error. Open the saved file manually at {}",
                app.label(),
                saved.display()
            );
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique("slicer-failure"), message));
            ctx.request_repaint();
        }
    });
    Ok(())
}

#[test]
fn failed_handoff_retains_file_and_never_opens_a_failed_export() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("M3 & M4.3mf");
    let failed = save_and_open(&file, |_| Err("disk full".into()), |_| panic!());
    assert_eq!(failed.unwrap_err(), "disk full");
    let msg = save_and_open(
        &file,
        |path| crate::project::write(path, b"fixture"),
        |_| Err("missing".into()),
    )
    .unwrap_err();
    assert!(msg.contains(file.to_str().unwrap()));
    assert_eq!(std::fs::read(&file).unwrap(), b"fixture");
    assert!(save_and_open(&file.with_extension("txt"), |_| panic!(), |_| panic!()).is_err());
}
