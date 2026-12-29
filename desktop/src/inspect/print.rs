//! Estimates use the same shell approximation and defaults as apps/dashboard/measure.js.
use eframe::egui::{self, Ui};
use scad_engine::Mesh;

#[derive(Clone, Copy)]
pub(crate) struct Metrics {
    volume: f64,
    area: f64,
}

impl From<&Mesh> for Metrics {
    fn from(mesh: &Mesh) -> Self {
        Self {
            volume: mesh.volume().abs(),
            area: mesh.area(),
        }
    }
}

pub(crate) struct Print {
    density: f64,
    infill: f64,
    shell: f64,
    price: f64,
    flow: f64,
}

impl Default for Print {
    fn default() -> Self {
        Self {
            density: 1.24,
            infill: 15.,
            shell: 0.8,
            price: 20.,
            flow: 8.,
        }
    }
}

impl Print {
    fn estimate(&self, Metrics { volume, area }: Metrics) -> [f64; 3] {
        let core = (volume - area * self.shell).max(0.);
        let material = volume - core * (1. - self.infill / 100.);
        let grams = material * self.density / 1000.;
        [
            grams,
            grams * self.price / 1000.,
            material / self.flow / 60.,
        ]
    }

    pub(crate) fn format(&self, metrics: Metrics) -> String {
        let [grams, cost, minutes] = self.estimate(metrics);
        let m = minutes.round() as u64;
        let time = match m {
            0 => "<1 min".to_owned(),
            1..60 => format!("{m} min"),
            _ => format!("{} h {} min", m / 60, m % 60),
        };
        format!("≈ {grams:.1} g · ${cost:.2} · {time}")
    }

    pub(crate) fn button(&mut self, ui: &mut Ui, metrics: Metrics) {
        let summary = self.format(metrics);
        let caption = if ui.available_width() >= 240. {
            &summary
        } else {
            "Estimate"
        };
        let button = ui
            .button((caption, workbox_scad_ui::Icon::ChevronDown.image(ui)))
            .on_hover_text("Print estimate and material settings");
        egui::Popup::from_toggle_button_response(&button)
            .width(290.)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(290.);
                ui.heading("Print estimate");
                ui.label(summary);
                ui.small(format!("{:.2} cm³ volume · {:.1} cm² surface", metrics.volume / 1000., metrics.area / 100.));
                ui.separator();
                for (name, value, range, speed) in [
                    ("Density (g/cm³)", &mut self.density, 0.01..=25., 0.01),
                    ("Infill (%)", &mut self.infill, 0.0..=100., 1.),
                    ("Shell (mm)", &mut self.shell, 0.0..=20., 0.05),
                    ("Price ($/kg)", &mut self.price, 0.0..=10000., 0.5),
                    ("Flow (mm³/s)", &mut self.flow, 0.1..=500., 0.1),
                ] {
                    workbox_cad_ui::theme::field_response(ui, name, |ui| {
                        ui.add_sized([ui.available_width(), 28.], egui::DragValue::new(value).speed(speed).range(range))
                    });
                }
                ui.add(egui::Label::new("Approximate shell and infill for the displayed mesh. Excludes supports, travel and warm-up. Check your slicer before printing.").wrap());
                if ui.button("Reset estimates").clicked() {
                    *self = Self::default();
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_web_shell_and_infill() {
        // 10 mm cube, 480 mm³ shell plus 15% of the remaining 520 mm³.
        let p = Print::default();
        let [g, dollars, minutes] = p.estimate(Metrics {
            volume: 1000.,
            area: 600.,
        });
        assert!((g - 0.69192).abs() < 1e-9);
        assert!((dollars - 0.0138384).abs() < 1e-9);
        assert!((minutes - 1.1625).abs() < 1e-9);
    }

    #[test]
    fn thin_shells_do_not_exceed_solid_volume() {
        let mesh = Mesh::new(
            vec![[0., 0., 0.], [6., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            vec![[0, 1, 2], [0, 3, 1], [0, 2, 3], [1, 3, 2]],
        );
        let metrics = Metrics::from(&mesh);
        assert_eq!(metrics.volume, 1.);
        assert_eq!(Print::default().estimate(metrics)[0], 0.00124);
    }
}
