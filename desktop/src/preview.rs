use crate::{
    bin::Bin,
    queue::{Batch, Bed, Job},
};
pub enum Request {
    Custom(
        Arc<customizer_runtime::Document>,
        customizer_runtime::Overrides,
        bool,
        std::sync::mpsc::Sender<egui::ColorImage>,
    ),
    Case(
        crate::cases::Design,
        crate::cases::Part,
        u8,
        bool,
        Option<Box<crate::layout::Layout>>,
    ),
    Accessory(crate::labels::accessory::Design),
    Bin(
        Bin,
        Result<Vec<crate::labels::Label>, String>,
        crate::labels::installed::Display,
    ),
    Baseplate(
        crate::baseplate::Baseplate,
        Vec<crate::baseplate::Segment>,
        Option<f64>,
    ),
    Sbc(crate::sbc::Design, Arc<scad_engine::MemoryFiles>),
    Layout(crate::layout::Layout),
    Plate(Vec<Job>, Bed, usize),
    Label(Vec<Job>, Bed),
}
use eframe::egui;
use scad_engine::{Engine, Geometry};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
    mpsc,
};

type Outcome = (Result<Arc<Geometry>, String>, Option<Arc<Batch>>);

pub struct Preview {
    version: Arc<AtomicU64>,
    send: mpsc::Sender<(u64, Request)>,
    results: mpsc::Receiver<(u64, Outcome)>,
}

impl Preview {
    pub fn new(ctx: egui::Context) -> Self {
        let version = Arc::new(AtomicU64::new(0));
        let current = version.clone();
        let (send, requests) = mpsc::channel::<(u64, Request)>();
        let (reply, results) = mpsc::channel();
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(move || {
                let mut engine = Engine::default();
                let mut bins = crate::labels::installed::Cache::default();
                let mut cache = crate::cases::interior::Cache::default();
                let mut batch: Option<Arc<Batch>> = None;
                while let Ok((revision, request)) = requests.recv() {
                    let cancelled = || current.load(Ordering::Acquire) != revision;
                    if cancelled() {
                        continue;
                    }
                    let mut packed = None;
                    let result = (|| match request {
                        Request::Custom(doc, values, preview, thumbnail) => {
                            let rendered = doc.render(&values, preview, &cancelled)?.rendered;
                            let model = rendered.geometry.ok_or("No geometry.")?;
                            if !cancelled()
                                && let Some(image) = model_thumbnail(&model)
                            {
                                let _ = thumbnail.send(image);
                            }
                            Ok(model)
                        }
                        Request::Case(d, p, a, h, plan) => {
                            let case = d.render(&mut engine, p, a, h, &cancelled)?;
                            if let Some(layout) = plan {
                                d.check_plan(&layout)?;
                                let bins = cache.bins(*layout, &mut engine, &cancelled)?;
                                d.with_bins(case, &bins, p)
                            } else {
                                Ok(case)
                            }
                        }
                        Request::Accessory(design) => design.render(&mut engine, &cancelled),
                        Request::Baseplate(p, parts, layer) => p.render(parts, layer, &cancelled),
                        Request::Sbc(design, files) => {
                            design.render(&mut engine, &files, &cancelled)
                        }
                        Request::Layout(plan) => plan.render_context(&mut engine, &cancelled),
                        Request::Bin(bin, labels, display) => {
                            bins.render(bin, labels, display, &mut engine, &cancelled)
                        }
                        Request::Label(jobs, bed) => {
                            let b = Arc::new(Batch::preview(&mut engine, jobs, bed, &cancelled)?);
                            let face = b.label_face()?;
                            packed = Some(b);
                            Ok(face)
                        }
                        Request::Plate(jobs, bed, page) => {
                            if !batch.as_ref().is_some_and(|b| b.matches(&jobs, bed)) {
                                drop(batch.take());
                                batch = Some(Arc::new(Batch::build(
                                    &mut engine,
                                    jobs,
                                    bed,
                                    &cancelled,
                                )?));
                            }
                            let b = batch.as_ref().ok_or("No batch.")?;
                            packed = Some(b.clone());
                            b.plate(page)
                        }
                    })();
                    if !cancelled() {
                        if reply.send((revision, (result, packed))).is_err() {
                            break;
                        }
                        ctx.request_repaint();
                    }
                }
            })
            .expect("Start preview worker");
        Self {
            version,
            send,
            results,
        }
    }

    pub fn cancel(&self, generation: u64) {
        self.version.store(generation, Ordering::Release);
    }
    pub fn start(&self, revision: u64, bin: Request) -> Result<(), String> {
        self.version.store(revision, Ordering::Release);
        self.send
            .send((revision, bin))
            .map_err(|_| "The geometry worker stopped.".into())
    }

    pub fn poll(&self, revision: u64) -> Option<Outcome> {
        loop {
            match self.results.try_recv() {
                Ok((id, value)) if id == revision => return Some(value),
                Ok(_) => continue,
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    return Some((Err("The geometry worker stopped.".into()), None));
                }
            }
        }
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.version.store(u64::MAX, Ordering::Release);
    }
}

// Rasterize the finished mesh on the preview worker. Browsing never evaluates a file.
fn model_thumbnail(model: &Arc<Geometry>) -> Option<egui::ColorImage> {
    use scad_engine::{Rendered, Scene, picture};
    let Geometry::Solid(mesh) = model.as_ref() else {
        return None;
    };
    if mesh.triangles.len() > 20_000 || mesh.vertices.len() > 60_000 {
        return None;
    }
    let (scene, data) = Scene::new(&Rendered {
        geometry: Some(model.clone()),
        ..Default::default()
    });
    let camera = picture::Camera::fit(Some(mesh.bounds()?), [64., 0., 31.], true, 4. / 3.);
    let png = picture::draw(&scene, &data, &camera, (96, 72));
    let mut reader = png::Decoder::new(std::io::Cursor::new(png))
        .read_info()
        .ok()?;
    let mut pixels = vec![0; 96 * 72 * 3];
    reader.next_frame(&mut pixels).ok()?;
    Some(egui::ColorImage::from_rgb([96, 72], &pixels))
}
