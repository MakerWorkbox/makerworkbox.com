//! Portable print geometry. No external file is loaded when reopening a queued SCAD part.
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use scad_engine::Color;
use serde::{Deserializer, Serializer};

pub const MAX_BYTES: usize = 48 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub name: String,
    pub source: u64,
    pub version: u64,
    #[serde(serialize_with = "encode", deserialize_with = "decode")]
    geometry: Arc<Geometry>,
    #[serde(skip)]
    size: Arc<std::sync::OnceLock<[f64; 3]>>,
    #[serde(skip)]
    pieces: Arc<std::sync::OnceLock<(usize, bool)>>,
}
impl PartialEq for Snapshot {
    fn eq(&self, other: &Self) -> bool {
        self.source == other.source
            && self.version == other.version
            && self.name == other.name
            && (Arc::ptr_eq(&self.geometry, &other.geometry) || self.geometry == other.geometry)
    }
}
impl Snapshot {
    pub fn new(part: workbox_scad_ui::PrintPart) -> Result<Self, String> {
        let mut geometry = part.geometry;
        let Geometry::Solid(mesh) = &*geometry else {
            return Err("Only solids can be queued.".into());
        };
        validate_mesh(mesh)?;
        if mesh.surfaces.is_some() {
            let mut copy = mesh.clone();
            copy.surfaces = None;
            geometry = Arc::new(Geometry::Solid(copy));
        }
        let name = part
            .name
            .chars()
            .filter(|c| !c.is_control())
            .take(100)
            .collect::<String>();
        Ok(Self {
            name: if name.trim().is_empty() {
                "Untitled".into()
            } else {
                name
            },
            source: part.source,
            version: part.version,
            geometry,
            size: Default::default(),
            pieces: Default::default(),
        })
    }
    pub fn solid(&self) -> Arc<Geometry> {
        self.geometry.clone()
    }
    pub fn mesh(&self) -> &Mesh {
        let Geometry::Solid(m) = &*self.geometry else {
            unreachable!()
        };
        m
    }
    pub fn size(&self) -> [f64; 3] {
        *self
            .size
            .get_or_init(|| self.mesh().bounds().expect("validated mesh").size())
    }
    pub fn pieces(&self) -> (usize, bool) {
        *self.pieces.get_or_init(|| {
            let mesh = self.mesh();
            let z = mesh.bounds().unwrap().min[2];
            let parts = mesh.components();
            let raised = parts
                .iter()
                .any(|m| m.volume() > 0. && m.bounds().unwrap().min[2] > z + 0.001);
            (parts.len(), raised)
        })
    }
    pub fn split(&self, copies: u16) -> Result<Vec<Job>, String> {
        let (count, _) = self.pieces();
        if count < 2 || count * usize::from(copies) > 576 {
            return Err("Separate between 2 and 576 solids including copies.".into());
        }
        let prefix: String = self.name.chars().take(92).collect();
        self.mesh()
            .components()
            .into_iter()
            .enumerate()
            .map(|(index, m)| {
                if m.volume() <= 0. || !m.is_closed() {
                    return Err(
                        "Keep this model together. It contains a cavity or open surface.".into(),
                    );
                }
                let scad = Self::new(workbox_scad_ui::PrintPart {
                    name: format!("{prefix} · {}", index + 1),
                    source: self.source,
                    version: self.version,
                    geometry: Arc::new(Geometry::Solid(m)),
                })?;
                Ok(Job::Scad { scad, copies })
            })
            .collect()
    }
    pub fn export_name(&self) -> String {
        let safe: String = self
            .name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || " -_".contains(c) {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        safe[..safe.floor_char_boundary(210.min(safe.len()))].to_owned()
    }
}
pub fn length(m: &Mesh) -> usize {
    8 + m.vertices.len() * 24 + m.triangles.len() * 16
}
fn validate_mesh(m: &Mesh) -> Result<(), String> {
    if length(m) > MAX_BYTES {
        return Err("The solid exceeds the queue’s 48 MiB mesh limit.".into());
    }
    if m.vertices.is_empty()
        || m.triangles.is_empty()
        || m.vertices.len() > 3 * m.triangles.len()
        || m.colors.len() != m.triangles.len()
        || m.vertices
            .iter()
            .flatten()
            .any(|n| !n.is_finite() || n.abs() > 1e9)
        || m.triangles
            .iter()
            .flatten()
            .any(|&i| i as usize >= m.vertices.len())
        || m.bounds().is_none_or(|b| b.size().contains(&0.))
        || m.volume() <= 0.
        || !m.is_closed()
    {
        return Err("Invalid or empty 3D mesh in the print queue.".into());
    }
    Ok(())
}

// Little-endian vertex and face counts, XYZ doubles, then indexed triangles with packed RGBA.
fn encode<S: Serializer>(geometry: &Arc<Geometry>, s: S) -> Result<S::Ok, S::Error> {
    let Geometry::Solid(m) = &**geometry else {
        return Err(serde::ser::Error::custom("Expected a solid."));
    };
    let mut data = Vec::with_capacity(length(m));
    data.extend((m.vertices.len() as u32).to_le_bytes());
    data.extend((m.triangles.len() as u32).to_le_bytes());
    for v in m.vertices.iter().flatten() {
        data.extend(v.to_le_bytes());
    }
    for (&[a, b, c], color) in m.triangles.iter().zip(&m.colors) {
        for i in [a, b, c, color.0] {
            data.extend(i.to_le_bytes());
        }
    }
    s.serialize_str(&STANDARD.encode(data))
}
fn decode<'de, D: Deserializer<'de>>(d: D) -> Result<Arc<Geometry>, D::Error> {
    use serde::de::Error;
    let data = STANDARD
        .decode(String::deserialize(d)?)
        .map_err(D::Error::custom)?;
    if !(8..=MAX_BYTES).contains(&data.len()) {
        return Err(D::Error::custom("Invalid queue mesh size."));
    }
    let word = |slice: &[u8]| u32::from_le_bytes(slice.try_into().unwrap());
    let nv = word(&data[..4]) as u64;
    let nf = word(&data[4..8]) as u64;
    if 8 + 24 * nv + 16 * nf != data.len() as u64 {
        return Err(D::Error::custom("Invalid queue mesh counts."));
    }
    let (vertices, faces) = data[8..].split_at(24 * nv as usize);
    let vertices = vertices
        .as_chunks::<24>()
        .0
        .iter()
        .map(|v| {
            std::array::from_fn(|i| f64::from_le_bytes(v[i * 8..i * 8 + 8].try_into().unwrap()))
        })
        .collect();
    let (triangles, colors) = faces
        .as_chunks::<16>()
        .0
        .iter()
        .map(|f| {
            (
                [word(&f[0..4]), word(&f[4..8]), word(&f[8..12])],
                Color(word(&f[12..])),
            )
        })
        .unzip();
    let mesh = Mesh {
        vertices,
        triangles,
        colors,
        surfaces: None,
    };
    validate_mesh(&mesh).map_err(D::Error::custom)?;
    Ok(Arc::new(Geometry::Solid(mesh)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{self, History};
    fn part() -> Snapshot {
        Snapshot::new(workbox_scad_ui::PrintPart {
            name: "Lid & knob".into(),
            source: 101,
            version: 900,
            geometry: Arc::new(Geometry::Solid(Mesh {
                vertices: vec![
                    [-5., 0., -4.],
                    [5., 0., -4.],
                    [-5., 20., -4.],
                    [-5., 0., 26.],
                ],
                triangles: vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]],
                colors: vec![Color(0x0011ffff); 4],
                surfaces: None,
            })),
        })
        .unwrap()
    }
    #[test]
    fn portable_queue_undo_reopen_and_place() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("queue.mwb");
        let mut h = History::default();
        let mut jobs = vec![];
        for _ in 0..2 {
            Job::add(
                &mut jobs,
                Job::Scad {
                    scad: part(),
                    copies: 1,
                },
            );
        }
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].copies(), 2);
        h.set_jobs(jobs).unwrap();
        h.undo();
        assert!(h.project().jobs.is_empty());
        h.redo();
        project::save(&path, h.project()).unwrap();
        let restored = project::open(&path).unwrap();
        assert_eq!(&restored, h.project());
        let mut json: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(json["version"], 7);
        json["version"] = 3.into();
        std::fs::write(&path, json.to_string()).unwrap();
        assert!(project::open(&path).is_err());
        let batch = Batch::build(
            &mut Engine::default(),
            restored.jobs.clone(),
            Bed::new(None),
            &|| false,
        )
        .unwrap();
        let plate = batch.plate(0).unwrap();
        let Geometry::Solid(m) = &*plate else {
            panic!()
        };
        assert_eq!(m.triangles.len(), 8);
        assert_eq!(m.bounds().unwrap().min, [5., 5., 0.]);
        assert_eq!(m.colors, vec![Color(0x0011ffff); 8]);
        batch
            .export(&restored, &dir.path().join("plates.3mf"), None)
            .unwrap();
        export::parts(&restored, &dir.path().join("parts.zip"), None).unwrap();
    }
    #[test]
    fn separate_objects_place_each_on_the_bed_and_preserve_cavities() {
        let mut p = part();
        p.name = "盒".repeat(100);
        assert!(p.export_name().len() <= 210);
        let mut mesh = p.mesh().clone();
        let mut upper = mesh.clone();
        for v in &mut upper.vertices {
            v[2] += 55.;
        }
        mesh.append(&upper);
        p.geometry = Arc::new(Geometry::Solid(mesh));
        assert_eq!(p.pieces(), (2, true));
        let jobs = p.split(2).unwrap();
        assert_eq!(jobs.len(), 2);
        let batch = Batch::build(&mut Engine::default(), jobs, Bed::new(None), &|| false).unwrap();
        let plate = batch.plate(0).unwrap();
        let Geometry::Solid(combined) = &*plate else {
            panic!()
        };
        assert_eq!(combined.components().len(), 4);
        assert!(
            combined
                .components()
                .iter()
                .all(|c| c.bounds().unwrap().min[2] == 0.)
        );
        let mut hollow = part();
        let mut body = hollow.mesh().clone();
        let mut inner = body.clone();
        for p in &mut inner.vertices {
            for v in p {
                *v *= 0.5;
            }
        }
        for t in &mut inner.triangles {
            t.swap(1, 2);
        }
        body.append(&inner);
        hollow.geometry = Arc::new(Geometry::Solid(body));
        assert!(hollow.split(1).is_err());
    }

    #[test]
    fn reject_corrupt_counts_coordinates_and_indices() {
        let mut json = serde_json::to_value(part()).unwrap();
        let bytes = STANDARD.decode(json["geometry"].as_str().unwrap()).unwrap();
        for (offset, data) in [
            (0, u32::MAX.to_le_bytes().to_vec()),
            (8, f64::NAN.to_le_bytes().to_vec()),
            (104, 4u32.to_le_bytes().to_vec()),
        ] {
            let mut bad = bytes.clone();
            bad[offset..offset + data.len()].copy_from_slice(&data);
            json["geometry"] = STANDARD.encode(bad).into();
            assert!(serde_json::from_value::<Snapshot>(json.clone()).is_err());
        }
    }
}
