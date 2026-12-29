use super::{MAX_POINTS, Point, svg};
use eframe::egui::{self, Color32, Ui};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbImage};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
    sync::Arc,
};

mod silhouette;

type Outline = (Vec<Point>, f64, f64);

fn read(path: &Path) -> Result<RgbImage, String> {
    const MAX_BYTES: u64 = 24 * 1024 * 1024;
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Choose a photo up to 24 MB.".into());
    }
    decode(&bytes)
}

fn decode(bytes: &[u8]) -> Result<RgbImage, String> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    if !matches!(
        reader.format(),
        Some(ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP)
    ) {
        return Err("Choose a JPEG, PNG or WebP photo.".into());
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(12000);
    limits.max_image_height = Some(12000);
    limits.max_alloc = Some(192 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let (w, h) = decoder.dimensions();
    if w.min(h) < 32
        || u64::from(w) * u64::from(h) > 32_000_000
        || decoder.total_bytes() > 128 * 1024 * 1024
    {
        return Err("Use a photo up to 32 megapixels with at least 32 pixels on each side.".into());
    }
    let orientation = decoder.orientation().map_err(|e| e.to_string())?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    image.apply_orientation(orientation);
    if w.max(h) > 1440 {
        image = image.thumbnail(1440, 1440);
    }
    // Composite transparent pixels onto white for both display and detection.
    if image.color().has_alpha() {
        let mut rgba = image.into_rgba8();
        for pixel in rgba.pixels_mut() {
            let alpha = u16::from(pixel[3]);
            for channel in &mut pixel.0[..3] {
                *channel = (255 - (255 - u16::from(*channel)) * alpha / 255) as u8;
            }
        }
        image = DynamicImage::ImageRgba8(rgba);
    }
    Ok(image.into_rgb8())
}

// Only this normalized, Y-up polygon leaves the photo dialog.
fn measure(marks: &[Point], mm: f64, points: &[Point]) -> Result<Outline, String> {
    let [a, b] = marks else {
        return Err("Mark both ends of a known distance.".into());
    };
    let pixels = (a[0] - b[0]).hypot(a[1] - b[1]);
    if pixels < 10. || !(0.1..=2000.).contains(&mm) {
        return Err("Mark a longer reference and enter its length in millimeters.".into());
    }
    if points.len() < 3 {
        return Err("Choose at least three points.".into());
    }
    let mut out = points.to_vec();
    let mut size = [0.; 2];
    for axis in 0..2 {
        let min = points.iter().map(|p| p[axis]).fold(f64::INFINITY, f64::min);
        let max = points
            .iter()
            .map(|p| p[axis])
            .fold(f64::NEG_INFINITY, f64::max);
        let span = max - min;
        size[axis] = span * mm / pixels;
        if !(0.1..=1000.).contains(&size[axis]) {
            return Err("Check the scale and outline. Each side must be 0.1 to 1,000 mm.".into());
        }
        for p in &mut out {
            p[axis] = (p[axis] - min) / span - 0.5;
        }
    }
    for p in &mut out {
        p[1] = -p[1];
    }
    svg::validate(&out)?;
    Ok((out, size[0], size[1]))
}

#[derive(Clone)]
struct Photo {
    image: Arc<RgbImage>,
    texture: egui::TextureHandle,
    marks: Vec<Point>,
    mm: f64,
    points: Vec<Point>,
    detect: bool,
    threshold: u8,
    error: Option<String>,
}

impl Photo {
    fn click(&mut self, point: Point) -> Result<(), String> {
        if self.marks.len() < 2 {
            if let Some(a) = self.marks.first()
                && (a[0] - point[0]).hypot(a[1] - point[1]) < 10.
            {
                return Err("Place the second mark farther away.".into());
            }
            self.marks.push(point);
        } else if self.detect {
            self.points.clear();
            self.points = silhouette::trace(&self.image, point, self.threshold)?;
        } else if self.points.len() < MAX_POINTS {
            self.points.push(point);
        } else {
            return Err(format!("Use up to {MAX_POINTS} points."));
        }
        Ok(())
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            let label = ui.label("Reference");
            ui.add(
                egui::DragValue::new(&mut self.mm)
                    .speed(0.1)
                    .range(0.1..=2000.)
                    .suffix(" mm"),
            )
            .labelled_by(label.id);
            ui.separator();
            let previous = self.detect;
            ui.selectable_value(&mut self.detect, true, "Detect edges");
            ui.selectable_value(&mut self.detect, false, "Trace by hand");
            if previous != self.detect {
                self.points.clear();
                self.error = None;
            }
            if self.detect
                && ui
                    .add(egui::Slider::new(&mut self.threshold, 5..=180).text("Threshold"))
                    .changed()
            {
                self.points.clear();
                self.error = None;
            }
        });
        ui.label(match self.marks.len() {
            0 => "Use an overhead photo. Enter a known length and click its first endpoint.",
            1 => "Click the other endpoint. Both marks must be in the same plane as the tool.",
            _ if self.detect => {
                "Click inside the tool against a plain background. Check the outline and size."
            }
            _ => "Click around the edge. The last point connects to the first automatically.",
        });
    }

    fn canvas(&mut self, ui: &mut Ui, height: f32) {
        let size = self.texture.size_vec2();
        let canvas = egui::vec2(ui.available_width(), height);
        let (area, _) = ui.allocate_exact_size(canvas, egui::Sense::hover());
        let rect = egui::Rect::from_center_size(
            area.center(),
            size * (canvas.x / size.x).min(canvas.y / size.y),
        );
        let response = ui
            .interact(rect, ui.scope_id().with("photo"), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::Crosshair);
        if response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let pixel = (pos - rect.min) / rect.size() * size;
            self.error = self.click([pixel.x as f64, pixel.y as f64]).err();
        }
        let painter = ui.painter();
        painter.rect_filled(area, 4., Color32::from_gray(30));
        painter.image(
            self.texture.id(),
            rect,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            Color32::WHITE,
        );
        let screen =
            |p: Point| rect.min + egui::vec2(p[0] as f32, p[1] as f32) / size * rect.size();
        for (points, color, dots) in [
            (&self.marks, Color32::YELLOW, true),
            (&self.points, Color32::from_rgb(40, 255, 201), !self.detect),
        ] {
            let mut line: Vec<_> = points.iter().copied().map(screen).collect();
            if line.len() >= 3 {
                line.push(line[0]);
            }
            if line.len() >= 2 {
                painter.add(egui::Shape::line(line.clone(), (4., Color32::BLACK)));
                painter.add(egui::Shape::line(line, (2., color)));
            }
            if dots {
                for &p in points {
                    painter.circle(screen(p), 4., color, (1., Color32::BLACK));
                }
            }
        }
    }

    fn dialog(&mut self, ui: &mut Ui) -> Option<Outline> {
        let size = ui.ctx().content_rect().size();
        ui.set_width((size.x - 64.).clamp(300., 980.));
        ui.heading("Trace a tool pocket");
        self.controls(ui);
        self.canvas(ui, (size.y - 265.).clamp(100., 680.));
        let measured = measure(&self.marks, self.mm, &self.points);
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        } else if let Ok((_, w, h)) = &measured {
            ui.label(format!(
                "{w:.2} × {h:.2} mm  ·  {} points  ·  Only the outline is saved.",
                self.points.len()
            ));
        } else if let Err(error) = &measured {
            ui.weak(error);
        }
        let mut result = None;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!self.marks.is_empty(), egui::Button::new("Undo"))
                .clicked()
            {
                if self.points.is_empty() {
                    self.marks.pop();
                } else if self.detect {
                    self.points.clear();
                } else {
                    self.points.pop();
                }
                self.error = None;
            }
            if ui.button("Reset").clicked() {
                self.marks.clear();
                self.points.clear();
                self.error = None;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(measured.is_ok(), egui::Button::new("Use outline"))
                    .clicked()
                {
                    result = measured.ok();
                }
                if ui.button("Cancel").clicked() {
                    ui.close();
                }
            });
        });
        result
    }
}

pub(super) fn show(ui: &mut Ui, key: egui::Id, open: bool) -> Result<Option<Outline>, String> {
    let key = key.with("tool-photo");
    let mut state = ui
        .data_mut(|d| d.remove_temp::<Option<Photo>>(key))
        .flatten();
    type Loading = Arc<std::sync::Mutex<std::sync::mpsc::Receiver<Result<RgbImage, String>>>>;
    let load_key = key.with("decode");
    let mut loading = ui
        .data_mut(|d| d.remove_temp::<Option<Loading>>(load_key))
        .flatten();
    if open
        && let Some(path) = rfd::FileDialog::new()
            .add_filter("Tool photo", &["png", "jpg", "jpeg", "webp"])
            .pick_file()
    {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("tool-photo".into())
            .spawn(move || {
                let _ = tx.send(read(&path));
            })
            .map_err(|e| e.to_string())?;
        loading = Some(Arc::new(std::sync::Mutex::new(rx)));
    }
    if let Some(rx) = loading {
        let result = rx.lock().unwrap().try_recv();
        let image = match result {
            Ok(image) => image?,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                return Err("Photo import stopped.".into());
            }
            Err(_) => {
                let modal = egui::Modal::new(load_key).show(ui.ctx(), |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Reading photo…");
                        ui.button("Cancel").clicked()
                    })
                    .inner
                });
                if !modal.should_close() && !modal.inner {
                    ui.data_mut(|d| d.insert_temp(load_key, Some(rx)));
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(80));
                }
                return Ok(None);
            }
        };
        let color = egui::ColorImage::from_rgb(
            [image.width() as usize, image.height() as usize],
            image.as_raw(),
        );
        state = Some(Photo {
            image: Arc::new(image),
            texture: ui
                .ctx()
                .load_texture("Tool photo", color, egui::TextureOptions::LINEAR),
            marks: Vec::new(),
            mm: 100.,
            points: Vec::new(),
            detect: true,
            threshold: 40,
            error: None,
        });
    }
    let Some(mut state) = state else {
        return Ok(None);
    };
    let modal = egui::Modal::new(key).show(ui.ctx(), |ui| state.dialog(ui));
    if !modal.should_close() && modal.inner.is_none() {
        ui.data_mut(|d| d.insert_temp(key, Some(state)));
    }
    Ok(modal.inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    #[test]
    fn diagonal_reference_scales_and_flips_to_bin_coordinates() {
        let marks = [[10., 10.], [40., 50.]];
        let (points, w, h) = measure(&marks, 25., &[[2., 2.], [42., 2.], [2., 22.]]).unwrap();
        assert_eq!((w, h), (20., 10.));
        assert_eq!(points, [[-0.5, 0.5], [0.5, 0.5], [-0.5, -0.5]]);
        assert!(measure(&marks, 10., &[[0., 0.], [3., 3.], [0., 4.], [4., 0.]]).is_err());
        assert!(measure(&[[1., 1.]; 2], 10., &points).is_err());
        assert!(measure(&marks, 0., &points).is_err());
    }

    #[test]
    fn selected_island_excludes_other_tools_and_fills_holes() {
        let mut image = RgbImage::from_fn(140, 100, |x, y| {
            let hole = (30..40).contains(&x) && (32..38).contains(&y);
            let tool = (20..80).contains(&x) && (20..60).contains(&y);
            let other = (100..120).contains(&x) && (30..60).contains(&y);
            Rgb([if (tool && !hole) || other { 0 } else { 255 }; 3])
        });
        let path = silhouette::trace(&image, [25., 25.], 40).unwrap();
        let (_, w, h) = measure(&[[0., 0.], [100., 0.]], 50., &path).unwrap();
        assert_eq!((w, h), (30., 20.));
        assert_eq!(path.len(), 4);
        assert!(silhouette::trace(&image, [0., 0.], 40).is_err());
        for x in 0..20 {
            image.put_pixel(x, 40, Rgb([0; 3]));
        }
        assert!(silhouette::trace(&image, [25., 25.], 40).is_err());
    }

    #[test]
    fn rejects_invalid_and_small_photos_and_downsamples_large_ones() {
        assert!(decode(b"not a photo").is_err());
        for (w, h) in [(16, 16), (2880, 512)] {
            let mut bytes = Cursor::new(Vec::new());
            RgbImage::new(w, h)
                .write_to(&mut bytes, ImageFormat::Png)
                .unwrap();
            let photo = decode(bytes.get_ref());
            if w == 16 {
                assert!(photo.is_err());
            } else {
                assert_eq!(photo.unwrap().dimensions(), (1440, 256));
            }
        }
    }
}
