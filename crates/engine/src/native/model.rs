//! The 3D half of a package: an artwork painted on a model keeps the model's file
//! (`Mesh/Mesh.<extension>`), and in its archive the texture sets (`unwrappedLayers3D`), each with
//! layers of three pictures (colour, roughness, metalness) and the model's own normal and occlusion
//! maps, and how the model was seen and lit (`scene`). The document's own layers are only the
//! colours, laid flat.

use super::{Canvas, ReadError, blend_of, parse_size};
use crate::document::{BlendMode, Document, Layer, LayerId, LayerKind};
use crate::keyed::{Entry, Object};
use crate::profile::Profile;
use crate::zip::ZipReader;

/// The folder the model's files are in, and its file's name but for the extension.
const MESH_FOLDER: &str = "Mesh/";
const MESH_FILE: &str = "Mesh/Mesh.";

/// The most texture sets read, and the most layers in one.
const MOST_SETS: usize = 256;
const MOST_LAYERS: usize = 4096;

/// A picture of a texture set: a square's worth of premultiplied RGBA8, top row first.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// One texture set as the package keeps it.
#[derive(Clone, Debug)]
pub struct TextureSet {
    /// Its name now, and as the model's file had it (its material's).
    pub name: String,
    pub material: String,
    /// The names of the meshes it covers, and whether each is hidden and locked.
    pub meshes: Vec<(String, bool, bool)>,
    /// Its layers, the colour texture's size.
    pub document: Document,
    /// The layers' colour, roughness and metalness: those with anything on them.
    pub channels: [Vec<(LayerId, Picture)>; 3],
    pub normal: Option<Picture>,
    pub occlusion: Option<Picture>,
    pub hidden: bool,
    pub locked: bool,
}

/// The camera: turned about `centre`, `zoom` off it, then moved in its own plane by `offset`.
/// Lengths are in the package's framing: the model's middle at the origin, its largest side 4.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub centre: [f32; 3],
    /// A quaternion: i, j, k, real.
    pub rotation: [f32; 4],
    pub zoom: f32,
    pub offset: [f32; 3],
}

/// A light, in the camera's framing: its place, its colour (sRGB) and intensity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub place: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
}

/// A model painted on, as a package keeps it.
#[derive(Clone, Debug)]
pub struct Model {
    /// The model's file, its kind (its extension, lower case) and its material file if it has one.
    pub file: Vec<u8>,
    pub extension: String,
    pub materials: Option<String>,
    /// The corners of the box its triangles lie in as the app that made it had them, if it kept them.
    pub bounds: Option<([f32; 3], [f32; 3])>,
    pub sets: Vec<TextureSet>,
    /// The set being painted.
    pub current: usize,
    pub camera: Option<Camera>,
    /// Its environment's place in the Lighting Studio's list, whether it shows behind the model,
    /// and its exposure.
    pub environment: Option<usize>,
    pub environment_shown: bool,
    pub exposure: f32,
    pub lights: Vec<Light>,
}

/// The model of the package `zip` with the archive's `root`, if it is of one.
pub(super) fn read(
    zip: &ZipReader<'_>,
    root: &Object<'_>,
    tile: u32,
    profile: Profile,
) -> Result<Option<Model>, ReadError> {
    let kept = root.array("unwrappedLayers3D");
    if kept.is_empty() {
        return Ok(None);
    }
    let Some(name) = mesh_name(zip, root.string("meshExtension")) else { return Ok(None) };
    let Some(file) = zip.read(&name) else { return Ok(None) };
    let selected = root.object("selectedLayer").and_then(|l| l.string("UUID"));
    let reader = Reader { zip, tile, profile, size: root.string("size").and_then(|s| parse_size(&s)) };
    let mut sets = Vec::new();
    let mut current = 0;
    for item in kept.iter().take(MOST_SETS) {
        let (set, holds) = reader.set(item, selected.as_deref())?;
        if holds {
            current = sets.len();
        }
        sets.push(set);
    }
    let mut model = Model {
        extension: name.rsplit('.').next().unwrap_or_default().to_lowercase(),
        file,
        materials: zip
            .names()
            .find(|n| n.starts_with(MESH_FOLDER) && n.to_lowercase().ends_with(".mtl"))
            .and_then(|n| zip.read(n))
            .map(|b| String::from_utf8_lossy(&b).into_owned()),
        bounds: kept_bounds(zip),
        sets,
        current,
        camera: None,
        environment: None,
        environment_shown: true,
        exposure: 1.0,
        lights: Vec::new(),
    };
    if let Some(scene) = root.object("scene") {
        read_scene(&scene, &mut model);
    }
    Ok(Some(model))
}

/// The model's file: the one the archive names, else the one there.
fn mesh_name(zip: &ZipReader<'_>, extension: Option<String>) -> Option<String> {
    let named = extension.map(|e| format!("{MESH_FILE}{e}"));
    let is_mesh = |n: &&str| n.starts_with(MESH_FILE) && !n.to_lowercase().ends_with(".mtl");
    named
        .and_then(|name| zip.names().find(|n| n.eq_ignore_ascii_case(&name)).map(str::to_owned))
        .or_else(|| zip.names().find(is_mesh).map(str::to_owned))
}

/// The box about the triangles kept beside the model, ready to draw: [`KEPT_TRIANGLE`] bytes each,
/// its three corners first (little-endian floats), then their three normals.
fn kept_bounds(zip: &ZipReader<'_>) -> Option<([f32; 3], [f32; 3])> {
    let is_kept =
        |n: &&str| n.starts_with("MeshCache/") && zip.size(n).is_some_and(|s| s > 0 && s % KEPT_TRIANGLE == 0);
    let mut names: Vec<&str> = zip.names().filter(is_kept).collect();
    names.sort_by_key(|n| std::cmp::Reverse(zip.size(n)));
    names.into_iter().take(4).find_map(|name| {
        let bytes = zip.read(name)?;
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for triangle in bytes.as_chunks::<KEPT_TRIANGLE>().0 {
            let floats = triangle.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b));
            let floats: Vec<f32> = floats.take(18).collect();
            let (corners, normals) = floats.as_chunks::<3>().0.split_at_checked(3)?;
            // (another kind of file has no unit normals there)
            if normals.iter().any(|n| (n.iter().map(|c| c * c).sum::<f32>() - 1.0).abs() > 0.01) {
                return None;
            }
            for corner in corners {
                for ((l, h), c) in lo.iter_mut().zip(&mut hi).zip(corner) {
                    (*l, *h) = (l.min(*c), h.max(*c));
                }
            }
        }
        Some((lo, hi))
    })
}

/// The bytes a triangle takes in a package's drawn model.
const KEPT_TRIANGLE: usize = 168;

/// How the model was seen and lit.
fn read_scene(scene: &Object<'_>, model: &mut Model) {
    model.camera = scene.object("cameraManager").and_then(|c| c.object("canvasCamera")).and_then(|c| camera(&c));
    if let Some(environment) = scene.object("environment_ALPHA") {
        let kind = environment.int("environmentType");
        model.environment = kind.and_then(|k| usize::try_from(k).ok());
        model.environment_shown = environment.bool("environmentVisibleKey").unwrap_or(true);
        // each environment's own exposure, by its number
        let exposures = environment.object("environmentExposures");
        if let Some(e) = kind.zip(exposures).and_then(|(k, e)| e.numbered(k)).and_then(Entry::real) {
            model.exposure = finite(e).unwrap_or(1.0);
        }
    }
    model.lights = scene.array("lights").iter().filter_map(light).collect();
}

fn finite(v: f64) -> Option<f32> {
    let v = v as f32;
    v.is_finite().then_some(v)
}

fn camera(c: &Object<'_>) -> Option<Camera> {
    let number = |key: String| c.real(&key).and_then(finite);
    let three =
        |name: &str| Some([number(format!("{name}X"))?, number(format!("{name}Y"))?, number(format!("{name}Z"))?]);
    let [i, j, k] = three("cameraRotation")?;
    let real = number("cameraRotationW".to_owned())?;
    let length = (i * i + j * j + k * k + real * real).sqrt();
    let zoom = number("cameraZoom".to_owned()).filter(|z| *z > 0.0)?;
    (length > 1e-3).then(|| Camera {
        centre: three("cameraCenter").unwrap_or_default(),
        rotation: [i / length, j / length, k / length, real / length],
        zoom,
        offset: three("cameraPostPivotOffset").unwrap_or_default(),
    })
}

fn light(l: &Object<'_>) -> Option<Light> {
    let number = |key: &str| l.real(key).and_then(finite);
    let place = [number("lightPositionX")?, number("lightPositionY")?, number("lightPositionZ")?];
    let components = l.object("lightColor").map(|c| c.values("SiColorArchiveComponentsKey")).unwrap_or_default();
    let component = |i: usize| components.get(i).and_then(|v| v.as_real()).and_then(finite).unwrap_or(1.0);
    Some(Light {
        place,
        color: [component(0), component(1), component(2)].map(|c| c.clamp(0.0, 1.0)),
        intensity: number("lightIntensity")?,
    })
}

/// Reads the texture sets' pictures and layers.
struct Reader<'a> {
    zip: &'a ZipReader<'a>,
    tile: u32,
    profile: Profile,
    /// The document's size, for a picture that doesn't say its own.
    size: Option<(u32, u32)>,
}

/// A texture set's layers as they are read, bottom first.
#[derive(Default)]
struct Layers {
    layers: Vec<Layer>,
    channels: [Vec<(LayerId, Picture)>; 3],
    /// The layer the archive has selected, by its colour's id.
    selected: Option<LayerId>,
    next: u64,
}

impl Layers {
    fn id(&mut self) -> LayerId {
        self.next += 1;
        LayerId(self.next)
    }
}

impl Reader<'_> {
    /// The texture set `item`, and whether it holds the layer whose colour is `selected`.
    fn set(&self, item: &Object<'_>, selected: Option<&str>) -> Result<(TextureSet, bool), ReadError> {
        let mut read = Layers::default();
        // the top first, as the document's own
        for layer in item.array("layers").iter().rev() {
            self.layer(layer, None, selected, &mut read)?;
        }
        let side = |key: &str| item.int(key).and_then(|s| u32::try_from(s).ok()).filter(|s| *s > 0);
        let size = side("textureSizeWidth").zip(side("textureSizeHeight")).or(self.size);
        let (w, h) = size.ok_or(ReadError::Damaged("texture size"))?;
        if w.max(h) > crate::document::MAX_CANVAS_EDGE {
            return Err(ReadError::TooLarge);
        }
        let mut document = Document::from_layers(w, h, read.layers, read.selected.unwrap_or(LayerId(1)));
        document.background_visible = false;
        document.profile = self.profile;
        let map = |key: &str| item.object(key).map_or(Ok(None), |l| self.picture(&l));
        let mesh = |m: &Object<'_>| {
            let on = |key| m.bool(key).unwrap_or(false);
            Some((m.string("name")?, on("isHidden"), on("isLocked")))
        };
        let name = item.string("name").unwrap_or_default();
        let set = TextureSet {
            material: item.string("originalName").unwrap_or_else(|| name.clone()),
            name,
            meshes: item.array("meshes").iter().filter_map(mesh).collect(),
            document,
            channels: read.channels,
            normal: map("normalLayer")?,
            occlusion: map("ambientOcclusionLayer")?,
            hidden: item.bool("isHidden").unwrap_or(false),
            locked: item.bool("isLocked").unwrap_or(false),
        };
        Ok((set, read.selected.is_some()))
    }

    /// Adds a layer (with its mask) or a group with what it holds.
    fn layer(
        &self,
        item: &Object<'_>,
        parent: Option<LayerId>,
        selected: Option<&str>,
        read: &mut Layers,
    ) -> Result<(), ReadError> {
        if read.layers.len() > MOST_LAYERS {
            return Err(ReadError::TooLarge);
        }
        let id = read.id();
        let on = |key| item.bool(key).unwrap_or(false);
        let made = Layer {
            id,
            name: item.string("name").unwrap_or_else(|| "Layer".to_owned()),
            visible: !on("isHidden"),
            opacity: item.real("opacity").unwrap_or(1.0) as f32,
            blend: BlendMode::Normal,
            alpha_lock: on("preserve"),
            clipped: on("isClipped"),
            locked: on("isLocked"),
            reference: false,
            kind: LayerKind::Paint,
            parent,
            collapsed: on("isCollapsed"),
            text: None,
            private: false,
            assisted: on("perspectiveAssisted"),
            plugin: None,
            filter: None,
            marks: Default::default(),
            outside: None,
        };
        let Some(colour) = item.object("albedoLayer") else {
            // a group sits above what it holds
            for child in item.array("children").iter().rev() {
                self.layer(child, Some(id), selected, read)?;
            }
            read.layers.push(Layer { kind: LayerKind::Group, alpha_lock: false, assisted: false, ..made });
            return Ok(());
        };
        if selected.is_some() && colour.string("UUID").as_deref() == selected {
            read.selected = Some(id);
        }
        // (the colour's says more of its blend mode than the layer's own number)
        let blend = match blend_of(&colour) {
            BlendMode::Normal => blend_of(item),
            blend => blend,
        };
        for (key, channel) in ["albedoLayer", "roughnessLayer", "metallicLayer"].iter().zip(&mut read.channels) {
            if let Some(picture) = item.object(key).map_or(Ok(None), |l| self.picture(&l))? {
                channel.push((id, picture));
            }
        }
        read.layers.push(Layer { blend, collapsed: false, ..made.clone() });
        // a mask goes just above its layer, and covers all three
        if let Some(mask) = item.object("mask").or_else(|| colour.object("mask")) {
            let own = read.id();
            read.layers.push(Layer {
                id: own,
                name: "Layer Mask".to_owned(),
                visible: !mask.bool("hidden").unwrap_or(false),
                opacity: 1.0,
                alpha_lock: false,
                clipped: false,
                locked: mask.bool("locked").unwrap_or(false),
                kind: LayerKind::Mask,
                parent: Some(id),
                collapsed: false,
                assisted: false,
                ..made
            });
            if let Some(uuid) = mask.string("UUID") {
                let canvas = self.canvas(&mask)?;
                // only the tiles painted on are kept: the rest shows the layer
                let grey = canvas.pixels(&uuid, 1, 255)?;
                let rgba: Vec<u8> = grey.iter().flat_map(|&g| [g, g, g, 255]).collect();
                for channel in &mut read.channels {
                    channel.push((own, Picture { width: canvas.w, height: canvas.h, rgba: rgba.clone() }));
                }
            }
        }
        Ok(())
    }

    /// Where the picture `layer` lies: a texture, its first row the top whichever way the screen
    /// was turned.
    fn canvas(&self, layer: &Object<'_>) -> Result<Canvas<'_>, ReadError> {
        let side = |key: &str| layer.int(key).and_then(|s| u32::try_from(s).ok()).filter(|s| *s > 0);
        let (w, h) = side("sizeWidth").zip(side("sizeHeight")).or(self.size).ok_or(ReadError::Damaged("size"))?;
        if w.max(h) > crate::document::MAX_CANVAS_EDGE {
            return Err(ReadError::TooLarge);
        }
        let (tile, profile) = (self.tile, self.profile);
        Ok(Canvas { zip: self.zip, w, h, tile, turns: 0, flip_x: false, flip_y: false, profile })
    }

    /// The picture `layer` holds, or none if nothing is on it.
    fn picture(&self, layer: &Object<'_>) -> Result<Option<Picture>, ReadError> {
        let Some(uuid) = layer.string("UUID").filter(|u| !u.is_empty()) else { return Ok(None) };
        let prefix = format!("{uuid}/");
        if !self.zip.names().any(|n| n.starts_with(&prefix)) {
            return Ok(None);
        }
        let canvas = self.canvas(layer)?;
        // roughness and metalness are kept as a grey and an alpha, or as a grey alone
        let rgba = match canvas.texel_bytes(&uuid) {
            Some(1) => canvas.pixels(&uuid, 1, 0)?.iter().flat_map(|&g| [g, g, g, 255]).collect(),
            Some(2) => {
                let pairs = canvas.pixels(&uuid, 2, 0)?;
                pairs.as_chunks::<2>().0.iter().flat_map(|&[g, a]| [g, g, g, a]).collect()
            }
            _ => canvas.pixels(&uuid, 4, 0)?,
        };
        Ok(Some(Picture { width: canvas.w, height: canvas.h, rgba }))
    }
}

#[cfg(test)]
mod tests {
    use crate::keyed::Builder;
    use crate::native::read;
    use crate::plist::Value;
    use crate::zip::ZipWriter;

    const OBJ: &[u8] = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 0 1\nf 1/1 2/2 3/3\n";

    /// A package of a model with one texture set, 16 texels square: a layer of `colour`, half rough
    /// (grey and alpha) and metal (grey alone).
    fn package(colour: [u8; 4], with_mesh: bool) -> Vec<u8> {
        let mut zip = ZipWriter::new();
        let mut b = Builder::new();
        let texels = 16 * 16;
        let mut layer = |b: &mut Builder, id: &str, pixels: Vec<u8>| {
            zip.add(&format!("{id}/0~0.lz4"), &crate::applz4::encode(&pixels));
            let uuid = b.string(id);
            b.object(
                &["SilicaLayer"],
                vec![("UUID", uuid), ("sizeWidth", Value::Int(16)), ("sizeHeight", Value::Int(16))],
            )
        };
        let albedo = layer(&mut b, "A", colour.repeat(texels));
        let rough = layer(&mut b, "R", [128, 255].repeat(texels));
        let metal = layer(&mut b, "M", vec![255; texels]);
        let name = b.string("Ink");
        let material = b.object(
            &["ValkyrieMaterialLayer"],
            vec![
                ("name", name),
                ("opacity", Value::Real(0.5)),
                ("albedoLayer", albedo.clone()),
                ("roughnessLayer", rough),
                ("metallicLayer", metal),
            ],
        );
        let layers = b.array(vec![material], true);
        let set_name = b.string("Card");
        let set = b.object(
            &["ValkyrieDocumentTextureSet"],
            vec![
                ("layers", layers),
                ("originalName", set_name),
                ("textureSizeWidth", Value::Int(16)),
                ("textureSizeHeight", Value::Int(16)),
            ],
        );
        let sets = b.array(vec![set], true);
        let camera = b.object(
            &["Camera"],
            vec![
                ("cameraRotationX", Value::Real(0.0)),
                ("cameraRotationY", Value::Real(2.0)),
                ("cameraRotationZ", Value::Real(0.0)),
                ("cameraRotationW", Value::Real(0.0)),
                ("cameraZoom", Value::Real(1.5)),
            ],
        );
        let manager = b.object(&["Manager"], vec![("canvasCamera", camera)]);
        let environment = b.object(
            &["Environment"],
            vec![("environmentType", Value::Int(4)), ("environmentVisibleKey", Value::Bool(false))],
        );
        let scene = b.object(&["Scene"], vec![("cameraManager", manager), ("environment_ALPHA", environment)]);
        let (size, extension) = (b.string("{16, 16}"), b.string("obj"));
        let document = b.object(
            &["SilicaDocument"],
            vec![
                ("size", size),
                ("tileSize", Value::Int(256)),
                ("unwrappedLayers3D", sets),
                ("meshExtension", extension),
                ("selectedLayer", albedo),
                ("scene", scene),
            ],
        );
        zip.add("Document.archive", &b.finish(document));
        if with_mesh {
            zip.add("Mesh/Mesh.obj", OBJ);
        }
        zip.finish()
    }

    #[test]
    fn a_model_comes_in_with_its_textures_and_how_it_was_seen() {
        let read = read(&package([10, 20, 30, 255], true)).unwrap();
        let model = read.model.unwrap();
        assert!(read.pixels.is_empty());
        assert_eq!((&model.file[..], model.extension.as_str(), model.current), (OBJ, "obj", 0));
        let [set] = &model.sets[..] else { panic!("{} sets", model.sets.len()) };
        assert_eq!(set.material, "Card");
        let ink = set.document.layers().iter().find(|l| l.name == "Ink").unwrap();
        assert!((ink.opacity - 0.5).abs() < 1e-6);
        // the colour as it is, the roughness from a grey and an alpha, the metalness from a grey
        let first = |k: usize| {
            let [(id, picture)] = &set.channels[k][..] else { panic!("channel {k}") };
            assert_eq!((*id, picture.width, picture.height), (ink.id, 16, 16));
            assert_eq!(picture.rgba.len(), 16 * 16 * 4);
            picture.rgba[..4].to_vec()
        };
        assert_eq!((first(0), first(1), first(2)), (vec![10, 20, 30, 255], vec![128, 128, 128, 255], vec![255; 4]));
        let camera = model.camera.unwrap();
        assert_eq!((camera.rotation, camera.zoom), ([0.0, 1.0, 0.0, 0.0], 1.5));
        assert_eq!((model.environment, model.environment_shown, model.exposure), (Some(4), false, 1.0));
    }

    #[test]
    fn one_without_its_model_is_a_flat_artwork() {
        assert!(read(&package([10, 20, 30, 255], false)).is_ok_and(|i| i.model.is_none()));
    }
}
