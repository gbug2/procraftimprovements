//! A layered package painted on a model (see `procraft_engine::native::model`) opened as one: the
//! model with its texture sets' layers in all their channels, seen and lit as it was left.

use std::sync::Arc;

use procraft_engine::document::{Document, LayerId};
use procraft_engine::mesh::{Mesh, MeshError};
use procraft_engine::native::model::{Camera, Model, Picture, TextureSet};
use procraft_gpu::Orbit;

use crate::CanvasSession;
use crate::scene3d::{Loaded, Opening, texture_side};

/// What a model painted on takes besides its layers, in textures its side square: its three
/// channels' strokes, composites and caches, the smaller copies of what shows, and its normals.
const BESIDES_LAYERS: u64 = 14;

/// A model this much thinner than it is wide is a card, or a sheet, to hold and tilt.
const CARD_THIN: f32 = 0.2;

impl CanvasSession {
    /// The package's `model` as an artwork named `name`; its colours laid flat, the first texture
    /// set's, where the model's file can't be read.
    pub(crate) fn open_package_model(model: Model, name: String, dpi: f32) -> Arc<CanvasSession> {
        let (mesh, unplaced) = match read(&model) {
            Ok(read) => read,
            Err(e) => {
                log::error!("a package's model ({}) can't be read, its texture opened flat: {e:?}", model.extension);
                return flat(model, name);
            }
        };
        let side = fitting_side(&model);
        let mut places = matched(&mesh, &model.sets);
        let current = places.iter().position(|p| *p == Some(model.current)).unwrap_or(0);
        let mut sets: Vec<Option<TextureSet>> = model.sets.into_iter().map(Some).collect();
        let loaded: Vec<Option<Loaded>> =
            places.iter_mut().map(|p| p.and_then(|p| sets.get_mut(p)?.take()).map(|s| loaded(s, side, dpi))).collect();
        let camera = model.camera.map(|c| orbit(&c, &mesh));
        let card = is_card(&mesh);
        let opening = Opening {
            file: model.file,
            extension: model.extension,
            mtl: model.materials,
            unplaced,
            side,
            current,
            orbit: camera,
            environment: model.environment,
            environment_shown: model.environment_shown,
            exposure: model.exposure,
            lights: model.lights.iter().map(|l| crate::ModelLight::coloured(l.place, l.color, l.intensity)).collect(),
            card,
        };
        CanvasSession::open_loaded_model(mesh, loaded, opening, name)
    }
}

/// The package's model, and whether its points are taken as written: some of the files packages hold
/// are painted so, whatever the transforms in them say, which the triangles kept beside them tell.
fn read(model: &Model) -> Result<(Mesh, bool), MeshError> {
    let placed = crate::scene3d::read_model(&model.file, &model.extension, model.materials.as_deref());
    let Some(bounds) = model.bounds.filter(|_| model.extension == "usdz") else { return placed.map(|m| (m, false)) };
    let written = procraft_engine::usd::read_usdz_unplaced(&model.file);
    match (placed, written) {
        (Ok(placed), Ok(written)) if apart(&written, bounds) < apart(&placed, bounds) => Ok((written, true)),
        (Err(_), Ok(written)) => Ok((written, true)),
        (placed, _) => placed.map(|m| (m, false)),
    }
}

/// How far the shape of the box about `mesh` is from that of `bounds`, whatever their sizes.
fn apart(mesh: &Mesh, bounds: ([f32; 3], [f32; 3])) -> f32 {
    let shape = |(lo, hi): ([f32; 3], [f32; 3])| {
        let sides = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
        let largest = sides.iter().copied().fold(1e-9, f32::max);
        let middle = [hi[0] + lo[0], hi[1] + lo[1], hi[2] + lo[2]];
        (sides.map(|s| s / largest), middle.map(|m| m / largest))
    };
    let Some(own) = mesh.bounds() else { return f32::MAX };
    let ((a, m), (b, n)) = (shape(own), shape(bounds));
    a.iter().chain(&m).zip(b.iter().chain(&n)).map(|(a, b)| (a - b).abs()).sum()
}

/// The first texture set's colour as an artwork of its own.
fn flat(mut model: Model, name: String) -> Arc<CanvasSession> {
    let at = if model.current < model.sets.len() { model.current } else { 0 };
    let set = model.sets.swap_remove(at);
    let (w, h) = (set.document.width(), set.document.height());
    let [colour, _, _] = set.channels;
    let fits = |(_, p): &(LayerId, Picture)| (p.width, p.height) == (w, h);
    let pixels = colour.into_iter().filter(fits).map(|(id, p)| (id, p.rgba)).collect();
    CanvasSession::with_document(set.document, name, pixels)
}

/// The side of the model's texture sets: the largest the package has them, unless the device
/// hasn't the memory to paint on them; then halved until it has (no smaller than a new model's).
fn fitting_side(model: &Model) -> u32 {
    let largest = model.sets.iter().map(|s| s.document.width().max(s.document.height())).max().unwrap_or(0);
    let mut side = texture_side(largest);
    let budget = crate::layers::resident_budget();
    let layers: u64 = model.sets.iter().flat_map(|s| &s.channels).map(|c| c.len() as u64).sum();
    let needed = |side: u32| (layers + BESIDES_LAYERS) * u64::from(side) * u64::from(side) * 4;
    while budget > 0 && needed(side) > budget && side / 2 >= crate::scene3d::DEFAULT_TEXTURE_SIZE {
        side /= 2;
    }
    side
}

/// The texture set painting each part of `mesh`: the one named as its material, else one covering
/// a mesh of its name, else the next left.
fn matched(mesh: &Mesh, sets: &[TextureSet]) -> Vec<Option<usize>> {
    let mut places: Vec<Option<usize>> = vec![None; mesh.parts.len()];
    let mut left: Vec<usize> = (0..sets.len()).collect();
    let mut take = |places: &mut Vec<Option<usize>>, fits: &dyn Fn(usize, &TextureSet) -> bool| {
        for (part, place) in places.iter_mut().enumerate().filter(|(_, p)| p.is_none()) {
            if let Some(at) = left.iter().position(|s| sets.get(*s).is_some_and(|s| fits(part, s))) {
                *place = Some(left.remove(at));
            }
        }
    };
    let material = |part: usize| mesh.parts.get(part).map_or("", |p| p.material.as_str());
    take(&mut places, &|part, s| !material(part).is_empty() && s.material == material(part));
    take(&mut places, &|part, s| {
        let mut meshes = mesh.submeshes.iter().filter(|m| m.part == part && !m.name.is_empty());
        meshes.any(|m| s.meshes.iter().any(|(name, _, _)| *name == m.name))
    });
    take(&mut places, &|_, _| true);
    places
}

/// `set` as the scene takes it, its pictures `side` square.
fn loaded(set: TextureSet, side: u32, dpi: f32) -> Loaded {
    let mut document =
        Document::from_layers(side, side, set.document.layers().to_vec(), set.document.current()).repaired();
    document.background_visible = false;
    document.profile = set.document.profile;
    document.dpi = dpi;
    Loaded {
        document,
        channels: set.channels.map(|c| c.into_iter().filter_map(|(id, p)| Some((id, fitted(p, side)?))).collect()),
        maps: [set.normal, set.occlusion].map(|m| m.and_then(|m| fitted(m, side)).map(Arc::new)),
        meshes: set.meshes,
        hidden: set.hidden,
        locked: set.locked,
    }
}

/// `p`'s pixels scaled to `side` square, if they aren't.
fn fitted(p: Picture, side: u32) -> Option<Vec<u8>> {
    if (p.width, p.height) == (side, side) {
        return Some(p.rgba);
    }
    let picture = image::RgbaImage::from_raw(p.width, p.height, p.rgba)?;
    Some(image::imageops::resize(&picture, side, side, image::imageops::FilterType::Triangle).into_raw())
}

/// The package's camera on `mesh`: its framing's units and middle made the model's.
fn orbit(camera: &Camera, mesh: &Mesh) -> Orbit {
    let mut orbit = Orbit::framing(mesh);
    let unit = Orbit::unit(mesh);
    orbit.rotation = camera.rotation;
    orbit.distance = camera.zoom * unit;
    // (the centre, then the way it was moved across the screen after turning, both away from the middle)
    let (right, up) = (orbit.right(), orbit.up());
    let [x, y, _] = camera.offset;
    for ((t, c), (r, u)) in orbit.target.iter_mut().zip(camera.centre).zip(right.iter().zip(up)) {
        *t += (c + x * r + y * u) * unit;
    }
    orbit
}

/// Whether `mesh` is a card: a sheet, flat or a little folded.
fn is_card(mesh: &Mesh) -> bool {
    let Some((lo, hi)) = mesh.bounds() else { return false };
    let [x, y, z] = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let thin = x.min(y).min(z);
    let middle = x.min(y).max(x.max(y).min(z));
    thin < middle * CARD_THIN
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene3d::tests::{frame, frame_pixels, shown};

    fn keep(name: &str, side: u32, pixels: &[u8]) {
        if let Ok(dir) = std::env::var("PROCRAFT_CARD_PICTURES") {
            image::save_buffer(format!("{dir}/{name}.png"), pixels, side, side, image::ColorType::Rgba8).unwrap();
        }
    }

    /// The packages in `PROCRAFT_CARD_PACKAGES`, each pictured as it opens, and as it opens again
    /// once saved.
    #[test]
    #[ignore = "wants packages of its own"]
    fn packages_of_models_open_as_they_were_left() {
        let packages = std::env::var("PROCRAFT_CARD_PACKAGES").unwrap();
        for entry in std::fs::read_dir(packages).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            let start = std::time::Instant::now();
            let s = CanvasSession::open_package(path.to_string_lossy().into_owned()).unwrap();
            println!("{name}: opened in {:?}", start.elapsed());
            println!("{:?} card {} lit by {:?}", s.model_info(), s.model_is_card(), s.model_environment());
            let dir = std::env::temp_dir().join(format!("procraft-package-{name}"));
            let _ = std::fs::remove_dir_all(&dir);
            let start = std::time::Instant::now();
            s.save(dir.to_string_lossy().into_owned()).unwrap();
            println!("saved in {:?}", start.elapsed());
            if !shown(&s) {
                return;
            }
            let light = |s: &CanvasSession| {
                let name = s.model_environment().unwrap_or_else(|| "studio".into());
                let hdr =
                    format!("{}/../../android/app/src/main/assets/environments/{name}.hdr", env!("CARGO_MANIFEST_DIR"));
                assert!(s.set_model_environment(name, std::fs::read(hdr).unwrap()));
            };
            light(&s);
            frame(&s, 1024);
            let first = frame_pixels(&s, 1024);
            keep(&name, 1024, &first);
            let again = CanvasSession::open(dir.to_string_lossy().into_owned()).unwrap();
            assert!(shown(&again));
            light(&again);
            frame(&again, 1024);
            let second = frame_pixels(&again, 1024);
            let off = first.iter().zip(&second).filter(|(a, b)| a.abs_diff(**b) > 2).count();
            println!("again: {off} bytes off");
            assert!(off < first.len() / 500, "{off}");
            assert_eq!(s.model_is_card(), again.model_is_card());
        }
    }
}
