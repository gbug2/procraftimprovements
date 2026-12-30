//! The Poser, and 3D models put in a drawing: a figure to bend (a body, a hand or a head: see
//! [`procraft_engine::figure`]) or a model from a file, seen over the canvas where it will lie,
//! moved, turned and lit there, then drawn into a layer of its own. The canvas itself isn't touched
//! until then.
//!
//! What a layer was made from is kept beside the artwork (`figures.json`: a figure's pose and
//! camera by its layer), so opening the Poser on that layer takes the figure up where it was left.

mod arms;
mod lights;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use procraft_engine::document::LayerId;
use procraft_engine::figure::{
    BodyShape, BodyType, Change, ChangeGroup, Figure, FigureKind, Held, Part, Placed, Pose, Quat, Surface, UNTURNED,
    V3, Weapon, about, add, back, dot, normal, rotate, scaled, sub, turned_by, unit,
};
use procraft_engine::geom::{Affine, Vec2};
use procraft_engine::mesh::Mesh;
use procraft_engine::profile::Profile;
use procraft_gpu::{FigureLook, FigureView, PartPicture, wgpu};
use serde::{Deserialize, Serialize};

use arms::{Arm, KeptArm};
pub use arms::{FigureWeapon, FigureWeaponGroup, WeaponPlace, figure_weapon_groups};
use lights::Lights;
pub use lights::{FigureLight, FigureLightChoice, FigureLightKind};

use crate::scene3d::ModelFile;
use crate::{CanvasSession, MobileError, State};

/// What the Poser poses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, uniffi::Enum)]
pub enum FigureChoice {
    Body,
    LeftHand,
    RightHand,
    Head,
    /// No figure: weapons by themselves.
    Weapons,
}

impl FigureChoice {
    fn kind(self) -> Option<FigureKind> {
        Some(match self {
            FigureChoice::Body => FigureKind::Body,
            FigureChoice::LeftHand => FigureKind::Hand { left: true },
            FigureChoice::RightHand => FigureKind::Hand { left: false },
            FigureChoice::Head => FigureKind::Head,
            FigureChoice::Weapons => return None,
        })
    }

    /// The pose it opens in, and how the camera is turned about it (yaw, then pitch).
    fn opening(self) -> (&'static str, Quat) {
        let turned = |yaw: f32, pitch: f32| {
            turned_by(about([0.0, 1.0, 0.0], yaw.to_radians()), about([1.0, 0.0, 0.0], -pitch.to_radians()))
        };
        // a hand lies along x, palm down: the camera turned so that its fingers point up and its
        // palm is seen
        let upright = |left: bool| {
            // (the fingers of the right hand along -x)
            let k = if left { 0.5 } else { -0.5 };
            [0.5, k, -k, 0.5]
        };
        match self {
            FigureChoice::Body => ("standing", turned(18.0, 4.0)),
            FigureChoice::LeftHand => ("relaxed", upright(true)),
            FigureChoice::RightHand => ("relaxed", upright(false)),
            FigureChoice::Head => ("neutral", turned(24.0, 4.0)),
            FigureChoice::Weapons => ("", UNTURNED),
        }
    }
}

/// How the figure lies on the canvas.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Seen {
    /// The camera's turn about the figure.
    turn: Quat,
    /// Where the figure's middle shows (canvas pixels), and canvas pixels to its unit there.
    at: [f32; 2],
    scale: f32,
    /// How strong its perspective is, 0 (nearly flat) to 1 (seen from close by).
    depth: f32,
    /// Where the one light came from, before there could be more (see [`Lights::one`]).
    #[serde(default)]
    light: [f32; 2],
    opacity: f32,
}

/// How the body is built, as kept (files from before there was a choice have none).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct KeptShape {
    /// "man", "woman", "real-man" or "real-woman", else the plain body.
    #[serde(default)]
    kind: String,
    #[serde(default)]
    changes: Vec<f32>,
    /// "smooth" or "planar-head", else in planes.
    #[serde(default)]
    surface: String,
}

impl KeptShape {
    fn of(shape: &BodyShape) -> KeptShape {
        let kind = match shape.kind {
            BodyType::Simple => "",
            BodyType::Man => "man",
            BodyType::Woman => "woman",
            BodyType::RealMan => "real-man",
            BodyType::RealWoman => "real-woman",
        };
        let surface = match shape.surface {
            Surface::Planes => "",
            Surface::PlanarHead => "planar-head",
            Surface::Smooth => "smooth",
        };
        KeptShape { kind: kind.to_owned(), changes: shape.changes.to_vec(), surface: surface.to_owned() }
    }

    fn shape(&self) -> BodyShape {
        let kind = match self.kind.as_str() {
            "man" => BodyType::Man,
            "woman" => BodyType::Woman,
            "real-man" => BodyType::RealMan,
            "real-woman" => BodyType::RealWoman,
            _ => BodyType::Simple,
        };
        let surface = match self.surface.as_str() {
            "planar-head" => Surface::PlanarHead,
            "smooth" => Surface::Smooth,
            _ => Surface::Planes,
        };
        let mut shape = BodyShape { kind, surface, ..Default::default() };
        Change::ALL.into_iter().zip(&self.changes).for_each(|(c, v)| shape.set(c, *v));
        shape
    }
}

/// What a figure is posed as, as kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct KeptFigure {
    choice: FigureChoice,
    pose: Vec<[f32; 3]>,
    seen: Seen,
    /// The canvas's size then.
    canvas: [u32; 2],
    #[serde(default)]
    shape: KeptShape,
    #[serde(default)]
    weapons: Vec<KeptArm>,
    /// None from before there was a choice of them.
    #[serde(default)]
    lights: Option<Lights>,
}

/// `figures.json`: each figure by the layer it was drawn into.
#[derive(Debug, Default, Serialize, Deserialize)]
struct KeptFigures {
    layers: BTreeMap<u64, KeptFigure>,
}

const FIGURES_FILE: &str = "figures.json";

impl KeptFigures {
    fn read(dir: &Path) -> KeptFigures {
        let read = std::fs::read(dir.join(FIGURES_FILE)).ok();
        read.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn write(&self, dir: &Path) {
        let Ok(json) = serde_json::to_vec(self) else { return };
        let written = crate::project::write_atomically(&dir.join(FIGURES_FILE), |p| {
            crate::storage::write(p, &json).map_err(|e| crate::project::file_error(crate::message!("saving"), e))
        });
        if let Err(e) = written {
            log::warn!("keeping a figure's pose: {e}");
        }
    }
}

enum Subject {
    Figure(FigureChoice),
    Model { mesh: Arc<Mesh>, pictures: Vec<Option<PartPicture>> },
}

/// All of what is posed and how it is seen, for undo.
#[derive(Clone, Debug, PartialEq)]
struct Step {
    pose: Pose,
    seen: Seen,
    shape: BodyShape,
    arms: Vec<Arm>,
    lights: Lights,
}

/// What a drag has hold of.
#[derive(Clone, Copy)]
enum Grasp {
    /// A part of the figure, and how far before the camera it was.
    Part(Held, f32),
    /// A loose weapon: where on it from its own place, and how far before the camera.
    Loose(usize, V3, f32),
}

/// The figure or model over the canvas.
pub(crate) struct Posing {
    subject: Subject,
    pose: Pose,
    seen: Seen,
    shape: BodyShape,
    /// The body as it is shaped, where that isn't the plain one.
    shaped: Option<Arc<Figure>>,
    /// The weapons with it, and the one chosen (then no part of the figure is).
    arms: Vec<Arm>,
    chosen_arm: Option<usize>,
    lights: Lights,
    chosen_light: Option<usize>,
    /// The point of it the camera turns about, and how big it is.
    middle: V3,
    size: f32,
    /// How it was opened, for Reset.
    opened: Step,
    chosen: Option<usize>,
    held: Option<Grasp>,
    /// What there was before the change under way.
    before: Option<Step>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    view: Option<FigureView>,
    /// What of it the GPU has: the body's shape, and which weapons.
    sent: (BodyShape, Vec<Weapon>),
    /// The layer it is posed again from, if it is, and the artwork's folder.
    from: Option<LayerId>,
    dir: Option<PathBuf>,
}

/// The most steps the Poser goes back.
const MOST_STEPS: usize = 100;
/// How far off a part a finger still takes hold of it, points.
const TOUCH_REACH_PT: f32 = 22.0;
/// The most of the canvas's shorter side a figure takes up as it opens.
const OPENS_AT: f32 = 0.82;

impl Posing {
    fn figure(&self) -> Option<Arc<Figure>> {
        match self.subject {
            Subject::Figure(choice) => {
                self.shaped.clone().or_else(|| choice.kind().map(|kind| Arc::clone(Figure::of(kind))))
            }
            Subject::Model { .. } => None,
        }
    }

    /// The figure built as `shape` (its mesh is made when it is next drawn).
    fn set_shape(&mut self, shape: BodyShape) {
        let kind = match self.subject {
            Subject::Figure(choice) => choice.kind(),
            Subject::Model { .. } => None,
        };
        let Some(kind) = kind.filter(|_| shape != self.shape) else { return };
        self.shape = shape;
        let other = shape != BodyShape::default();
        self.shaped = other.then(|| Arc::new(Figure::of(kind).shaped(&shape)));
        // (a mouth left open shuts on a body whose lips are one)
        if let Some(f) = self.figure() {
            self.pose = f.kept(&self.pose);
        }
    }

    fn now(&self) -> Step {
        Step {
            pose: self.pose.clone(),
            seen: self.seen,
            shape: self.shape,
            arms: self.arms.clone(),
            lights: self.lights.clone(),
        }
    }

    /// Everything as `step` has it.
    fn put(&mut self, step: Step) {
        self.set_shape(step.shape);
        self.pose = step.pose;
        self.seen = step.seen;
        if step.arms.len() != self.arms.len() {
            self.chosen_arm = None;
        }
        self.arms = step.arms;
        self.lights = step.lights;
    }

    /// How far the camera stands from the middle.
    fn distance(&self) -> f32 {
        self.size / (0.07 + 0.75 * self.seen.depth.clamp(0.0, 1.0))
    }

    fn eye(&self) -> V3 {
        add(self.middle, rotate(self.seen.turn, [0.0, 0.0, self.distance()]))
    }

    /// The line of sight through canvas point `p`: from the camera, a unit direction.
    fn sight(&self, p: Vec2) -> (V3, V3) {
        let s = self.seen;
        let on = [(p.x - s.at[0]) / s.scale, -(p.y - s.at[1]) / s.scale, -self.distance()];
        (self.eye(), rotate(s.turn, unit(on)))
    }

    /// Where a point of the figure shows on the canvas; none behind the camera.
    fn shown_at(&self, p: V3) -> Option<Vec2> {
        let s = self.seen;
        let q = rotate(back(s.turn), sub(p, self.middle));
        let near = 1.0 - q[2] / self.distance();
        (near > 0.02).then(|| Vec2::new(s.at[0] + s.scale * q[0] / near, s.at[1] - s.scale * q[1] / near))
    }

    /// Clip space from the figure's, on a target of `size` pixels that `to_target` takes the
    /// canvas's pixels to.
    fn clip(&self, to_target: Affine, size: (u32, u32)) -> [[f32; 4]; 4] {
        let s = self.seen;
        let far = self.distance();
        // the camera's axes, each a row over (point, 1) about the middle
        let row = |axis: V3| {
            let a = rotate(s.turn, axis);
            [a[0], a[1], a[2], -dot(a, self.middle)]
        };
        let (right, up, toward) = (row([1.0, 0.0, 0.0]), row([0.0, 1.0, 0.0]), row([0.0, 0.0, 1.0]));
        // 1 at the middle, less nearer the camera
        let depth = [toward[0], toward[1], toward[2], toward[3] - far].map(|c| -c / far);
        let t = to_target;
        let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32);
        let at = t.apply(Vec2::new(s.at[0], s.at[1]));
        let (near_w, far_w) = (0.02, 1.0 + 3.0 * self.size / far);
        let (a, b) = (far_w / (far_w - near_w), -far_w * near_w / (far_w - near_w));
        let mut out = [[0.0; 4]; 4];
        for (((o, r), u), (d, one)) in
            out.iter_mut().zip(right).zip(up).zip(depth.into_iter().zip([0.0, 0.0, 0.0, 1.0]))
        {
            let x = at.x * d + s.scale * (t.a * r - t.c * u);
            let y = at.y * d + s.scale * (t.b * r - t.d * u);
            *o = [x * 2.0 / w - d, d - y * 2.0 / h, a * d + b * one, d];
        }
        out
    }

    fn look(&self, to_target: Affine, size: (u32, u32), convert: Option<[[f32; 3]; 3]>) -> FigureLook {
        let mut chosen_twist = None;
        let joints = match self.figure() {
            Some(f) => {
                let on = f.carriers(&self.pose);
                // (a part chosen is with the skin that goes by some of its twist)
                let own = f.joints.len();
                chosen_twist = on.iter().skip(own).position(|c| Some(c.joint) == self.chosen).map(|i| i + own);
                on.into_iter().map(|c| (c.now.at, c.now.turn, c.rest)).collect()
            }
            None if matches!(self.subject, Subject::Figure(_)) => Vec::new(),
            None => vec![([0.0; 3], UNTURNED, [0.0; 3])],
        };
        let joints: Vec<_> = joints;
        let chosen = self.chosen_arm.map(|i| joints.len() + i).or(self.chosen);
        let (lights, sky, shadows) = self.look_lights();
        FigureLook {
            clip: self.clip(to_target, size),
            turn: self.seen.turn,
            eye: self.eye(),
            lights,
            sky,
            shadows,
            round: self.round(),
            chosen,
            chosen_twist: chosen_twist.filter(|_| self.chosen_arm.is_none()),
            joints,
            props: self.arms_placed(),
            convert,
        }
    }

    /// Notes what there is before a change, once for a whole drag.
    fn begin_step(&mut self) {
        if self.before.is_none() {
            self.before = Some(self.now());
        }
    }

    /// The change under way is done: a step to undo if anything changed.
    fn end_step(&mut self) {
        if let Some(before) = self.before.take()
            && before != self.now()
        {
            self.undo.push(before);
            if self.undo.len() > MOST_STEPS {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    fn step(&mut self, undo: bool) -> bool {
        self.end_step();
        self.held = None;
        let now = self.now();
        let (from, to) = if undo { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        let Some(step) = from.pop() else { return false };
        to.push(now);
        self.put(step);
        true
    }

    /// The figure's box as it shows from `turn`, fitted in the middle of a `canvas`: its middle
    /// and its scale.
    fn fit(&mut self, canvas: (u32, u32)) {
        let (lo, hi) = match (&self.subject, self.figure()) {
            (_, Some(f)) => f.bounds(&self.pose),
            (Subject::Model { mesh, .. }, _) => mesh.bounds().unwrap_or(([-1.0; 3], [1.0; 3])),
            _ => ([-0.5; 3], [0.5; 3]),
        };
        self.middle = scaled(add(lo, hi), 0.5);
        self.size = lo.iter().zip(hi).map(|(l, h)| h - l).fold(1e-6f32, f32::max);
        let (w, h) = (canvas.0 as f32, canvas.1 as f32);
        self.seen.at = [w / 2.0, h / 2.0];
        self.seen.scale = 1.0;
        // how far its corners show from the middle at a scale of one
        let (mut across, mut down) = (1e-6f32, 1e-6f32);
        for k in 0..8u8 {
            let pick = |bit: u8, a: f32, b: f32| if k & bit == 0 { a } else { b };
            let c = [pick(1, lo[0], hi[0]), pick(2, lo[1], hi[1]), pick(4, lo[2], hi[2])];
            if let Some(p) = self.shown_at(c) {
                across = across.max((p.x - w / 2.0).abs());
                down = down.max((p.y - h / 2.0).abs());
            }
        }
        self.seen.scale = (w * OPENS_AT / 2.0 / across).min(h * OPENS_AT / 2.0 / down).max(1e-6);
    }
}

impl State {
    /// The figure's own hold of the GPU let go, with a device that is lost (it is sent again to the
    /// next).
    pub(crate) fn let_go_figure(&mut self) {
        if let Some(p) = self.posing.as_deref_mut() {
            p.view = None;
        }
    }

    /// Window pixels to the canvas's.
    fn figure_to_canvas(&self, x: f32, y: f32) -> Option<Vec2> {
        let p = self.view?.to_screen().inverse()?.apply(Vec2::new(x, y));
        (p.x.is_finite() && p.y.is_finite()).then_some(p)
    }
}

impl Posing {
    /// Lays it over the frame just drawn into `target`, the canvas shown there by its `to_screen`,
    /// in `screen`'s colours. Whether it would be smoother in another frame.
    pub(crate) fn show(&mut self, gpu: &procraft_gpu::Gpu, target: &procraft_gpu::Target<'_>, screen: Profile) -> bool {
        // (figures and models' pictures are in sRGB)
        let look = self.look(target.to_screen, target.size, crate::frame::colours_to(Profile::Srgb, screen));
        let opacity = self.seen.opacity;
        self.made(gpu).show(gpu, target.view, target.format, target.size, &look, opacity)
    }

    /// Lays it, as [`Posing::show`] did, over the small scene the glass blurs.
    pub(crate) fn show_small(
        &mut self,
        gpu: &procraft_gpu::Gpu,
        encoder: &mut wgpu::CommandEncoder,
        small: &wgpu::TextureView,
        format: wgpu::TextureFormat,
    ) {
        self.made(gpu).show_small(gpu, encoder, small, format);
    }

    /// It on the GPU, sent there the first time.
    fn made(&mut self, gpu: &procraft_gpu::Gpu) -> &mut FigureView {
        let figure = self.figure();
        let arms: Vec<Weapon> = self.arms.iter().map(|a| a.weapon).collect();
        let meshes = self.arm_meshes();
        let (shape, sent, subject) = (self.shape, &mut self.sent, &self.subject);
        let fresh = self.view.is_none();
        let view = self.view.get_or_insert_with(|| match (subject, &figure) {
            (Subject::Model { mesh, pictures }, _) => FigureView::model(gpu, mesh, pictures),
            (_, Some(f)) => FigureView::figure(gpu, &f.mesh()),
            (_, None) => FigureView::nothing(gpu),
        });
        if !fresh
            && sent.0 != shape
            && let Some(f) = &figure
        {
            // (sliders only move its corners; another kind of body or skin has others)
            let same = |a: BodyShape, b: BodyShape| {
                a.kind.real() == b.kind.real() && (!a.kind.real() || a.surface == b.surface)
            };
            if same(sent.0, shape) {
                view.reshape(gpu, &f.mesh());
            } else {
                view.remesh(gpu, &f.mesh());
            }
        }
        // (a weapon goes by what is after all the figure's own)
        let moved = sent.0.kind.real() != shape.kind.real();
        if (fresh && !arms.is_empty()) || (!fresh && (sent.1 != arms || moved)) {
            view.set_props(gpu, &meshes);
        }
        *sent = (shape, arms);
        view
    }
}

/// One of the sliders the Poser shows: what it is for, its place (0 to 1) and its value as told.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct FigureSlider {
    /// What to give [`CanvasSession::figure_slide`] back.
    pub id: u32,
    pub label: String,
    pub value: f32,
    pub shown: String,
}

/// A joint's dot over the figure (window pixels).
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct FigureDot {
    pub x: f32,
    pub y: f32,
    pub chosen: bool,
}

/// A pose to begin from: its name, and what to give [`CanvasSession::figure_preset`].
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct FigurePreset {
    pub key: String,
    pub label: String,
}

/// What a body is before its sliders.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum BodyBuild {
    Simple,
    Man,
    Woman,
    RealisticMan,
    RealisticWoman,
}

impl BodyBuild {
    fn of(kind: BodyType) -> BodyBuild {
        match kind {
            BodyType::Simple => BodyBuild::Simple,
            BodyType::Man => BodyBuild::Man,
            BodyType::Woman => BodyBuild::Woman,
            BodyType::RealMan => BodyBuild::RealisticMan,
            BodyType::RealWoman => BodyBuild::RealisticWoman,
        }
    }

    fn kind(self) -> BodyType {
        match self {
            BodyBuild::Simple => BodyType::Simple,
            BodyBuild::Man => BodyType::Man,
            BodyBuild::Woman => BodyType::Woman,
            BodyBuild::RealisticMan => BodyType::RealMan,
            BodyBuild::RealisticWoman => BodyType::RealWoman,
        }
    }

    fn label(self) -> &'static str {
        match self {
            BodyBuild::Simple => crate::tr("Simple"),
            BodyBuild::Man => crate::tr("Simple man"),
            BodyBuild::Woman => crate::tr("Simple woman"),
            BodyBuild::RealisticMan => crate::tr("Man"),
            BodyBuild::RealisticWoman => crate::tr("Woman"),
        }
    }
}

/// How a realistic figure's skin is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum BodySurface {
    /// In flat planes, for light to break over.
    Planes,
    /// Only its head.
    PlanarHead,
    Smooth,
}

impl BodySurface {
    fn of(surface: Surface) -> BodySurface {
        match surface {
            Surface::Planes => BodySurface::Planes,
            Surface::PlanarHead => BodySurface::PlanarHead,
            Surface::Smooth => BodySurface::Smooth,
        }
    }

    fn surface(self) -> Surface {
        match self {
            BodySurface::Planes => Surface::Planes,
            BodySurface::PlanarHead => Surface::PlanarHead,
            BodySurface::Smooth => Surface::Smooth,
        }
    }

    fn label(self) -> &'static str {
        match self {
            BodySurface::Planes => crate::tr("Planes"),
            BodySurface::PlanarHead => crate::tr("Planes on the head"),
            BodySurface::Smooth => crate::tr("Smooth"),
        }
    }
}

/// A body a figure can be built as, by name.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct BodyBuildChoice {
    pub build: BodyBuild,
    pub label: String,
}

/// A skin it can have, by name.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct BodySurfaceChoice {
    pub surface: BodySurface,
    pub label: String,
}

/// Sliders shown together, under a name.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct FigureSliderGroup {
    pub label: String,
    pub sliders: Vec<FigureSlider>,
}

/// The Poser as it is now.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct FigureShown {
    /// Which figure; none for a model.
    pub choice: Option<FigureChoice>,
    /// The part chosen, by name; none while there is none.
    pub part: Option<String>,
    /// The chosen part's sliders, then how the whole is seen.
    pub part_sliders: Vec<FigureSlider>,
    pub view_sliders: Vec<FigureSlider>,
    pub presets: Vec<FigurePreset>,
    /// How the figure is built and what else it could be, its skin (a realistic one's), and the
    /// sliders that change it; none and empty for weapons by themselves and models.
    pub build: Option<BodyBuild>,
    pub builds: Vec<BodyBuildChoice>,
    pub surface: Option<BodySurface>,
    pub surfaces: Vec<BodySurfaceChoice>,
    pub build_groups: Vec<FigureSliderGroup>,
    /// The lights, the chosen one (by its place among them) and its sliders, and what kinds there
    /// is to add, if there is room.
    pub lights: Vec<FigureLight>,
    pub light: Option<u32>,
    pub light_sliders: Vec<FigureSlider>,
    pub light_kinds: Vec<FigureLightChoice>,
    pub light_room: bool,
    pub light_presets: Vec<FigurePreset>,
    /// Whether they throw shadows.
    pub shadows: bool,
    /// Where weapons can go (nowhere with a model), and the chosen one, whose name and sliders are
    /// then the part's.
    pub places: Vec<WeaponPlace>,
    pub weapon: Option<FigureWeapon>,
    /// There is room for another weapon.
    pub weapon_room: bool,
    pub dots: Vec<FigureDot>,
    pub can_undo: bool,
    pub can_redo: bool,
    /// It was taken up again from the layer it was drawn into.
    pub again: bool,
    /// The drawing has room for the layer it would go on.
    pub room: bool,
}

const CURL: u32 = 3;
const PERSPECTIVE: u32 = 10;
const OPACITY: u32 = 13;
const MOUTH: u32 = 14;
/// The body's [`Change`]s, from here on.
const CHANGES: u32 = 100;

fn change_label(c: Change) -> &'static str {
    match c {
        Change::Height => crate::tr("Height"),
        Change::Weight => crate::tr("Weight"),
        Change::Muscle => crate::tr("Muscle"),
        Change::Shoulders => crate::tr("Shoulders"),
        Change::Chest => crate::tr("Chest"),
        Change::Waist => crate::tr("Waist"),
        Change::Belly => crate::tr("Belly"),
        Change::Hips => crate::tr("Hips"),
        Change::ArmLength => crate::tr("Arm length"),
        Change::LegLength => crate::tr("Leg length"),
        Change::Head => crate::tr("Head size"),
        Change::HandsAndFeet => crate::tr("Hands and feet"),
        Change::Breasts => crate::tr("Breasts"),
        Change::Butt => crate::tr("Butt"),
        Change::Thighs => crate::tr("Thighs"),
        Change::Calves => crate::tr("Calves"),
        Change::UpperArms => crate::tr("Upper arms"),
        Change::Forearms => crate::tr("Forearms"),
        Change::Back => crate::tr("Back"),
        Change::Neck => crate::tr("Neck"),
        Change::Hands => crate::tr("Hands"),
        Change::Feet => crate::tr("Feet"),
        Change::Face => crate::tr("Angular face"),
    }
}

fn group_label(group: ChangeGroup) -> &'static str {
    match group {
        ChangeGroup::Whole => crate::tr("Whole body"),
        ChangeGroup::Torso => crate::tr("Torso"),
        ChangeGroup::Arms => crate::tr("Arms"),
        ChangeGroup::Legs => crate::tr("Legs"),
        ChangeGroup::Head => crate::tr("Head"),
    }
}

/// A figure's part by name.
fn part_label(key: &str, side: i8) -> String {
    let name = match key {
        "hips" => crate::tr("Hips"),
        "waist" => crate::tr("Waist"),
        "chest" => crate::tr("Chest"),
        "neck" => crate::tr("Neck"),
        "head" => crate::tr("Head"),
        "jaw" => crate::tr("Jaw"),
        "eye" => crate::tr("Eye"),
        "shoulders" => crate::tr("Shoulders"),
        "shoulder" => crate::tr("Shoulder"),
        "upper-arm" => crate::tr("Upper arm"),
        "forearm" => crate::tr("Forearm"),
        "wrist" => crate::tr("Wrist"),
        "hand" => crate::tr("Hand"),
        "thigh" => crate::tr("Thigh"),
        "shin" => crate::tr("Lower leg"),
        "foot" => crate::tr("Foot"),
        "toes" => crate::tr("Toes"),
        k if k.starts_with("thumb") => crate::tr("Thumb"),
        k if k.starts_with("index") => crate::tr("Index finger"),
        k if k.starts_with("middle") => crate::tr("Middle finger"),
        k if k.starts_with("ring") => crate::tr("Ring finger"),
        k if k.starts_with("little") => crate::tr("Little finger"),
        other => other,
    };
    match side {
        1 => crate::trf("Left: {0}", &[("0", &name)]),
        -1 => crate::trf("Right: {0}", &[("0", &name)]),
        _ => name.to_owned(),
    }
}

/// A preset's name in the app's language.
fn preset_label(key: &str) -> &str {
    match key {
        "standing" => crate::tr("Standing"),
        "t-pose" => crate::tr("T-pose"),
        "contrapposto" => crate::tr("Contrapposto"),
        "walking" => crate::tr("Walking"),
        "running" => crate::tr("Running"),
        "sitting" => crate::tr("Sitting"),
        "crouching" => crate::tr("Crouching"),
        "fighting" => crate::tr("Fighting"),
        "jumping" => crate::tr("Jumping"),
        "relaxed" => crate::tr("Relaxed"),
        "open" => crate::tr("Open"),
        "fist" => crate::tr("Fist"),
        "pointing" => crate::tr("Pointing"),
        "peace" => crate::tr("Peace"),
        "thumbs-up" => crate::tr("Thumbs up"),
        "holding" => crate::tr("Holding"),
        "neutral" => crate::tr("Neutral"),
        "looking-up" => crate::tr("Looking up"),
        "looking-down" => crate::tr("Looking down"),
        "over-the-shoulder" => crate::tr("Over the shoulder"),
        "tilted" => crate::tr("Tilted"),
        "shouting" => crate::tr("Shouting"),
        other => other,
    }
}

/// Angle `k` of a joint, named.
fn turn_label(key: &str, k: usize) -> &'static str {
    match (key, k) {
        ("jaw", 0) => crate::tr("Open"),
        (_, 0) => crate::tr("Bend"),
        (_, 1) => crate::tr("Side"),
        _ => crate::tr("Twist"),
    }
}

impl Posing {
    /// What the figure can be built as: a hand or a head has only the one simple shape.
    fn builds(&self) -> &'static [BodyBuild] {
        use BodyBuild::*;
        match self.subject {
            Subject::Figure(FigureChoice::Body) => &[RealisticMan, RealisticWoman, Man, Woman, Simple],
            Subject::Figure(FigureChoice::Weapons) | Subject::Model { .. } => &[],
            Subject::Figure(_) => &[RealisticMan, RealisticWoman, Simple],
        }
    }

    /// The skins it can have (a hand has no head).
    fn surfaces(&self) -> &'static [BodySurface] {
        match self.subject {
            Subject::Figure(FigureChoice::Body) if self.shape.kind.real() => {
                &[BodySurface::Planes, BodySurface::PlanarHead, BodySurface::Smooth]
            }
            Subject::Figure(FigureChoice::Weapons) | Subject::Model { .. } => &[],
            _ if self.shape.kind.real() => &[BodySurface::Planes, BodySurface::Smooth],
            _ => &[],
        }
    }

    /// The sliders that change how the figure is built, each from -100 to 100.
    fn build_groups(&self) -> Vec<FigureSliderGroup> {
        let kind = match self.subject {
            Subject::Figure(choice) => choice.kind(),
            Subject::Model { .. } => None,
        };
        let slider = |c: &Change| {
            let v = self.shape.change(*c);
            let n = (v * 100.0).round() as i32;
            let shown = if n > 0 { format!("+{n}") } else { n.to_string() };
            FigureSlider { id: CHANGES + *c as u32, label: change_label(*c).to_owned(), value: (v + 1.0) / 2.0, shown }
        };
        let groups = kind.map(|kind| Change::groups(kind, self.shape.kind)).unwrap_or_default();
        let group = |(name, changes): &(ChangeGroup, &[Change])| FigureSliderGroup {
            label: group_label(*name).to_owned(),
            sliders: changes.iter().map(slider).collect(),
        };
        groups.iter().map(group).collect()
    }

    fn part_sliders(&self) -> Vec<FigureSlider> {
        if self.chosen_arm.is_some() {
            return self.arm_sliders();
        }
        let (Some(f), Some(i)) = (self.figure(), self.chosen) else { return Vec::new() };
        let (Some(j), Some(a)) = (f.joints.get(i), self.pose.angles.get(i)) else { return Vec::new() };
        let mut out = Vec::new();
        for (k, ([lo, hi], v)) in j.limits.iter().zip(a).enumerate() {
            if hi - lo > 1e-4 {
                out.push(FigureSlider {
                    id: k as u32,
                    label: turn_label(j.key, k).to_owned(),
                    value: (v - lo) / (hi - lo),
                    shown: format!("{}°", v.to_degrees().round() as i32),
                });
            }
        }
        // a hand, or a finger on one, curls every finger on it
        if let Some(hand) = f.hand_of(i) {
            let curl = f.curl(&self.pose, hand);
            out.push(FigureSlider {
                id: CURL,
                label: crate::tr("Curl fingers").to_owned(),
                value: curl,
                shown: percent(curl),
            });
        }
        out
    }

    fn view_sliders(&self) -> Vec<FigureSlider> {
        let s = self.seen;
        let slider =
            |id, label: &str, value| FigureSlider { id, label: label.to_owned(), value, shown: percent(value) };
        let mouth = self.jaw().map(|(i, [lo, hi])| {
            let open = self.pose.angles.get(i).map_or(0.0, |a| (a[0] - lo) / (hi - lo));
            slider(MOUTH, crate::tr("Mouth"), open)
        });
        let mut out: Vec<FigureSlider> = mouth.into_iter().collect();
        out.extend([
            slider(PERSPECTIVE, crate::tr("Perspective"), s.depth),
            self.sky_slider(),
            slider(OPACITY, crate::tr("Opacity"), s.opacity),
        ]);
        out
    }

    /// The figure's jaw and how far it opens, where it has one that does.
    fn jaw(&self) -> Option<(usize, [f32; 2])> {
        let f = self.figure()?;
        let i = f.joint("jaw", 0)?;
        let [open, ..] = f.joints.get(i)?.limits;
        (open[1] - open[0] > 1e-4).then_some((i, open))
    }

    fn slide(&mut self, id: u32, value: f32) {
        let v = if value.is_finite() { value.clamp(0.0, 1.0) } else { return };
        self.begin_step();
        match id {
            PERSPECTIVE => self.seen.depth = v,
            OPACITY => self.seen.opacity = v.max(0.05),
            MOUTH => {
                if let Some((i, [lo, hi])) = self.jaw()
                    && let Some(a) = self.pose.angles.get_mut(i)
                {
                    a[0] = lo + (hi - lo) * v;
                }
            }
            arms::SIZE | arms::SPIN => self.slide_arm(id, v),
            _ => {
                if self.slide_light(id, v) {
                    return;
                }
                let change = id.checked_sub(CHANGES).and_then(|i| Change::ALL.get(i as usize));
                if let Some(c) = change {
                    // (its middle, the body's own, is easily found again)
                    let v = v * 2.0 - 1.0;
                    let mut shape = self.shape;
                    shape.set(*c, if v.abs() < 0.03 { 0.0 } else { v });
                    return self.set_shape(shape);
                }
                let (Some(f), Some(i)) = (self.figure(), self.chosen) else { return };
                if id == CURL {
                    if let Some(hand) = f.hand_of(i) {
                        f.set_curl(&mut self.pose, hand, v);
                    }
                } else if let (Some(j), Some(a)) = (f.joints.get(i), self.pose.angles.get_mut(i))
                    && let (Some([lo, hi]), Some(a)) = (j.limits.get(id as usize), a.get_mut(id as usize))
                {
                    *a = lo + (hi - lo) * v;
                }
            }
        }
    }

    /// The joints to show dots at: the body's own, and a hand's fingers once it is chosen.
    fn dots(&self) -> Vec<(V3, bool)> {
        let Some(f) = self.figure() else { return Vec::new() };
        let hand = self.chosen.and_then(|i| f.hand_of(i));
        let shown = |i: usize| {
            let Some(j) = f.joints.get(i) else { return false };
            let turns = j.limits.iter().any(|[lo, hi]| hi - lo > 1e-4);
            // (a whole body's jaw is too near its head's)
            let turns = turns && (j.key != "jaw" || f.kind != FigureKind::Body);
            turns && (!j.finger || f.kind != FigureKind::Body || (hand.is_some() && f.hand_of(i) == hand))
        };
        let placed = f.placed(&self.pose);
        let on = placed.iter().enumerate().filter(|(i, _)| shown(*i));
        on.map(|(i, p): (usize, &Placed)| (p.at, self.chosen == Some(i))).collect()
    }
}

fn percent(v: f32) -> String {
    format!("{}%", (v * 100.0).round() as i32)
}

#[uniffi::export]
impl CanvasSession {
    /// Opens the Poser over the canvas with `choice`, as it was last posed here, or taken up again
    /// if the current layer is one it was drawn into (`dir` the artwork's folder, "" for none).
    /// False on a 3D model, or before there is a canvas. (The figure is made the first time: a
    /// moment's work, off the app's own thread.)
    pub fn figure_begin(&self, choice: FigureChoice, dir: String) -> bool {
        // made with the canvas free
        if let Some(kind) = choice.kind() {
            let shape = {
                let st = self.shared.lock();
                let layers = KeptFigures::read(Path::new(&dir)).layers;
                let again = layers.get(&st.doc.current().0).filter(|k| k.choice == choice);
                let kept = again.or_else(|| st.posed.iter().find(|k| k.choice == choice));
                kept.map_or(OPENING_SHAPE, |k| k.shape.shape())
            };
            ready(kind, &shape);
        }
        self.begin_figure(Some(choice), &dir)
    }

    /// Takes up again the figure the current layer was drawn from, whichever it is, or else opens
    /// the body (see [`figure_begin`](Self::figure_begin)). None where that can't open.
    pub fn figure_open(&self, dir: String) -> Option<FigureChoice> {
        let choice = {
            let st = self.shared.lock();
            let layers = KeptFigures::read(Path::new(&dir)).layers;
            layers.get(&st.doc.current().0).map_or(FigureChoice::Body, |k| k.choice)
        };
        self.figure_begin(choice, dir).then_some(choice)
    }

    /// Opens the model in `file` (OBJ, USDZ, USD or a zip of one, by `file_name`), with the
    /// `files` picked along with it, over the canvas to place in the drawing.
    pub fn figure_begin_model(
        &self,
        file: Vec<u8>,
        file_name: String,
        files: Vec<ModelFile>,
    ) -> Result<bool, MobileError> {
        let (mesh, pictures) = crate::scene3d::model_to_place(file, file_name, files)?;
        let mut st = self.shared.lock();
        if st.scene.is_some() || st.gpu.is_none() {
            return Ok(false);
        }
        st.finish_stroke();
        let yaw = about([0.0, 1.0, 0.0], 0.45);
        let seen = opening_look(turned_by(yaw, about([1.0, 0.0, 0.0], -0.2)));
        let mut posing = Posing::new(Subject::Model { mesh: Arc::new(mesh), pictures }, Pose::default(), seen);
        posing.fit((st.doc.width(), st.doc.height()));
        posing.opened = posing.now();
        st.posing = Some(Box::new(posing));
        self.shared.frame(&mut st);
        Ok(true)
    }

    /// The Poser as it is now; none while it is closed.
    pub fn figure_shown(&self) -> Option<FigureShown> {
        let st = self.shared.lock();
        let p = st.posing.as_deref()?;
        let to_screen = st.view.map(|v| v.to_screen());
        let dots = p.dots().into_iter().filter_map(|(at, chosen)| {
            let on = to_screen?.apply(p.shown_at(at)?);
            Some(FigureDot { x: on.x, y: on.y, chosen })
        });
        let choice = match p.subject {
            Subject::Figure(choice) => Some(choice),
            Subject::Model { .. } => None,
        };
        let part = p.chosen.and_then(|i| p.figure()?.joints.get(i).map(|j| part_label(j.key, j.side)));
        let part = p.arm_name().or(part);
        let places = p.places();
        let names = p.figure().map(|f| procraft_engine::figure::preset_names(f.kind));
        let preset = |k: &str| FigurePreset { key: k.to_owned(), label: preset_label(k).to_owned() };
        let real = p.shape.kind.real();
        Some(FigureShown {
            choice,
            part,
            part_sliders: p.part_sliders(),
            view_sliders: p.view_sliders(),
            presets: names.into_iter().flatten().map(preset).collect(),
            build: (!p.builds().is_empty()).then(|| BodyBuild::of(p.shape.kind)),
            builds: p.builds().iter().map(|b| BodyBuildChoice { build: *b, label: b.label().to_owned() }).collect(),
            surface: (real && !p.surfaces().is_empty()).then(|| BodySurface::of(p.shape.surface)),
            surfaces: p
                .surfaces()
                .iter()
                .map(|s| BodySurfaceChoice { surface: *s, label: s.label().to_owned() })
                .collect(),
            build_groups: p.build_groups(),
            lights: p.lights_shown(|at| to_screen.map_or(at, |t| t.apply(at))),
            light: p.chosen_light().map(|i| i as u32),
            light_sliders: p.light_sliders(),
            light_kinds: lights::light_kinds(),
            light_room: p.light_room(),
            light_presets: lights::light_presets(),
            shadows: p.shadows(),
            places,
            weapon: p.arm_shown(),
            weapon_room: p.arms.len() < arms::MOST_WEAPONS,
            dots: dots.collect(),
            can_undo: !p.undo.is_empty(),
            can_redo: !p.redo.is_empty(),
            again: p.from.is_some(),
            room: st.doc.has_room(1),
        })
    }

    /// A finger or the pen down at a window point: takes hold of the part under it (it is chosen),
    /// to be dragged. False where there is none (a drag from there turns the figure).
    pub fn figure_press(&self, x: f32, y: f32) -> bool {
        let mut st = self.shared.lock();
        let Some(at) = st.figure_to_canvas(x, y) else { return false };
        let zoom = st.view.map_or(1.0, |v| v.to_screen().scale_factor());
        let reach = TOUCH_REACH_PT * st.display_scale / zoom.max(1e-6);
        let Some(p) = st.posing.as_deref_mut() else { return false };
        let (eye, along) = p.sight(at);
        let reach = reach / p.seen.scale / p.distance();
        let ahead = rotate(p.seen.turn, [0.0, 0.0, -1.0]);
        let figure = p.figure();
        let placed = figure.as_ref().map(|f| f.placed(&p.pose)).unwrap_or_default();
        let point = |held: &Held| placed.get(held.joint).map(|j| j.point(held.local));
        let on = |reach| figure.as_ref().and_then(|f| f.touched(&p.pose, eye, along, reach));
        // what is touched itself, the nearer of the two; else what is only near: a weapon that lies
        // clear of the figure, then the figure
        let arm = p.arm_touched(eye, along, reach);
        let straight = on(0.0);
        let nearer = |at: f32| straight.as_ref().and_then(point).is_none_or(|q| at < dot(sub(q, eye), along));
        let arm = arm.filter(|a| if a.hit { nearer(a.at) } else { straight.is_none() });
        let part = if arm.is_some() { None } else { straight.or_else(|| on(reach)) };
        let grasp = match (arm, part) {
            (Some(t), _) => {
                let q = add(eye, scaled(along, t.at));
                let depth = dot(sub(q, eye), ahead);
                let Some(a) = p.arms.get(t.arm) else { return false };
                let hand = if a.side == 0 { None } else { figure.as_ref().and_then(|f| f.joint("hand", a.side)) };
                let grasp = match hand.and_then(|h| placed.get(h).map(|j| (h, j))) {
                    // (one held takes its hand along)
                    Some((joint, j)) => Grasp::Part(Held { joint, local: j.local(q) }, depth),
                    None => Grasp::Loose(t.arm, sub(q, a.at), depth),
                };
                p.choose_arm(Some(t.arm));
                grasp
            }
            (None, Some(held)) => {
                let Some(depth) = point(&held).map(|q| dot(sub(q, eye), ahead)) else { return false };
                p.choose_arm(None);
                p.chosen = Some(held.joint);
                // a whole body's chin chooses its jaw, for its sliders, but dragged it turns the head
                let head = figure.as_ref().filter(|f| f.kind == FigureKind::Body).and_then(|f| {
                    let j = f.joints.get(held.joint).filter(|j| j.key == "jaw")?;
                    let joint = j.parent?;
                    Some(Held { joint, local: placed.get(joint)?.local(point(&held)?) })
                });
                Grasp::Part(head.unwrap_or(held), depth)
            }
            (None, None) => return false,
        };
        p.end_step();
        p.held = Some(grasp);
        self.shared.frame(&mut st);
        true
    }

    /// The part held brought to a window point; the hips (or a wrist or shoulders, what the rest
    /// hangs from) move the whole figure.
    pub fn figure_drag(&self, x: f32, y: f32) {
        let mut st = self.shared.lock();
        let Some(at) = st.figure_to_canvas(x, y) else { return };
        let Some(p) = st.posing.as_deref_mut() else { return };
        let Some(grasp) = p.held else { return };
        p.begin_step();
        let (eye, along) = p.sight(at);
        let ahead = rotate(p.seen.turn, [0.0, 0.0, -1.0]);
        let (Grasp::Part(_, depth) | Grasp::Loose(.., depth)) = grasp;
        let target = add(eye, scaled(along, depth / dot(along, ahead).max(1e-3)));
        let held = match grasp {
            Grasp::Part(held, _) => held,
            Grasp::Loose(i, off, _) => {
                if let Some(a) = p.arms.get_mut(i) {
                    a.at = sub(target, off);
                }
                return self.shared.frame(&mut st);
            }
        };
        let Some(f) = p.figure() else { return };
        if f.joints.get(held.joint).is_some_and(|j| j.part == Part::Root) {
            let now = f.placed(&p.pose).get(held.joint).map(|j| j.point(held.local));
            if let Some(on) = now.and_then(|q| p.shown_at(q)) {
                p.seen.at = [p.seen.at[0] + at.x - on.x, p.seen.at[1] + at.y - on.y];
            }
        } else {
            p.pose = f.dragged(&p.pose, held, target, eye);
        }
        self.shared.frame(&mut st);
    }

    /// The part held let go, or a slider or the figure: what changed since is one step to undo.
    pub fn figure_let_go(&self) {
        if let Some(p) = self.shared.lock().posing.as_deref_mut() {
            p.held = None;
            p.end_step();
        }
    }

    /// Nothing chosen (a tap beside the figure).
    pub fn figure_choose_none(&self) {
        let mut st = self.shared.lock();
        if let Some(p) = st.posing.as_deref_mut() {
            p.choose_arm(None);
        }
        self.shared.frame(&mut st);
    }

    /// Turns the figure under a drag of (`dx`, `dy`) window pixels: sideways about its own upright,
    /// and over toward the viewer. A loose weapon that is chosen turns instead, by itself.
    pub fn figure_turn(&self, dx: f32, dy: f32) {
        let mut st = self.shared.lock();
        let per = 0.0075 / st.display_scale.max(0.5);
        let turned = st.view.map_or(0.0, |v| v.rotation());
        let Some(p) = st.posing.as_deref_mut() else { return };
        if !(dx.is_finite() && dy.is_finite()) {
            return;
        }
        p.begin_step();
        // along the canvas's own way up, however the canvas is turned on the screen
        let (sin, cos) = (-turned).sin_cos();
        let (dx, dy) = (dx * cos - dy * sin, dx * sin + dy * cos);
        if p.loose().is_some() {
            p.turn_loose(dx * per, dy * per);
            return self.shared.frame(&mut st);
        }
        // a hand has no upright of its own: about the screen's
        let spin = if matches!(
            p.subject,
            Subject::Figure(FigureChoice::LeftHand | FigureChoice::RightHand | FigureChoice::Weapons)
        ) {
            turned_by(p.seen.turn, about([0.0, 1.0, 0.0], -dx * per))
        } else {
            turned_by(about([0.0, 1.0, 0.0], -dx * per), p.seen.turn)
        };
        p.seen.turn = normal(turned_by(spin, about([1.0, 0.0, 0.0], -dy * per)));
        self.shared.frame(&mut st);
    }

    /// Two fingers on the figure: it goes with them, grown by `scale` and turned by `radians`
    /// about the point (`x`, `y`) between them, having moved by (`dx`, `dy`) (window pixels). A loose
    /// weapon that is chosen goes with them instead, by itself.
    pub fn figure_move(&self, x: f32, y: f32, dx: f32, dy: f32, scale: f32, radians: f32) {
        let mut st = self.shared.lock();
        let (Some(now), Some(was)) = (st.figure_to_canvas(x, y), st.figure_to_canvas(x - dx, y - dy)) else { return };
        let canvas = (st.doc.width().max(st.doc.height())) as f32;
        let Some(p) = st.posing.as_deref_mut() else { return };
        if !(scale.is_finite() && radians.is_finite() && scale > 0.0) {
            return;
        }
        p.begin_step();
        if p.loose().is_some() {
            p.move_loose(was, now, scale, radians);
            return self.shared.frame(&mut st);
        }
        // no smaller than a speck, nor so big that it is all inside
        let least = canvas * 0.02 / p.size;
        let grown = (p.seen.scale * scale).clamp(least, canvas * 40.0 / p.size) / p.seen.scale;
        let off = Vec2::new(p.seen.at[0] - was.x, p.seen.at[1] - was.y);
        let (sin, cos) = radians.sin_cos();
        p.seen.at = [now.x + (off.x * cos - off.y * sin) * grown, now.y + (off.x * sin + off.y * cos) * grown];
        p.seen.scale *= grown;
        // clockwise on the screen
        p.seen.turn = normal(turned_by(p.seen.turn, about([0.0, 0.0, 1.0], radians)));
        self.shared.frame(&mut st);
    }

    /// Slider `id` moved to `value` (0 to 1): one step to undo, with the rest of its drag, once let
    /// go ([`figure_let_go`](Self::figure_let_go)).
    pub fn figure_slide(&self, id: u32, value: f32) {
        let mut st = self.shared.lock();
        if let Some(p) = st.posing.as_deref_mut() {
            p.slide(id, value);
        }
        self.shared.frame(&mut st);
    }

    /// The figure in the pose `key`.
    pub fn figure_preset(&self, key: String) {
        let mut st = self.shared.lock();
        if let Some(p) = st.posing.as_deref_mut()
            && let Some(pose) = p.figure().and_then(|f| f.preset(&key))
        {
            p.begin_step();
            p.pose = pose;
            p.close_hands();
            p.end_step();
        }
        self.shared.frame(&mut st);
    }

    /// The figure made `build`, its sliders as they are.
    pub fn figure_build(&self, build: BodyBuild) {
        let kind = build.kind();
        let choice = match self.shared.lock().posing.as_deref().map(|p| &p.subject) {
            Some(Subject::Figure(choice)) => choice.kind(),
            _ => None,
        };
        if let Some(choice) = choice {
            ready(choice, &BodyShape { kind, ..Default::default() });
        }
        self.figure_step_of(|p| {
            if p.builds().contains(&build) {
                p.set_shape(BodyShape { kind, ..p.shape });
            }
        });
    }

    /// A realistic figure's skin made `surface`.
    pub fn figure_surface(&self, surface: BodySurface) {
        self.figure_step_of(|p| p.set_shape(BodyShape { surface: surface.surface(), ..p.shape }));
    }

    /// The figure's sliders all back in the middle.
    pub fn figure_build_reset(&self) {
        self.figure_step_of(|p| {
            p.set_shape(BodyShape { kind: p.shape.kind, surface: p.shape.surface, ..Default::default() });
        });
    }

    /// Another light, and chosen; false with no room for one.
    pub fn figure_light_add(&self, kind: FigureLightKind) -> bool {
        self.figure_step_of(|p| p.add_light(kind)).unwrap_or(false)
    }

    /// The chosen light taken away.
    pub fn figure_light_remove(&self) {
        self.figure_step_of(Posing::remove_light);
    }

    /// Light `light` (by its place among them) chosen, for its sliders, colour and handles; none for
    /// none.
    pub fn figure_light_choose(&self, light: Option<u32>) {
        if let Some(p) = self.shared.lock().posing.as_deref_mut() {
            p.chosen_light = light.map(|i| i as usize);
        }
    }

    /// Light `light` lit or put out.
    pub fn figure_light_switch(&self, light: u32, on: bool) {
        self.figure_step_of(|p| p.switch_light(light, on));
    }

    /// The chosen light made another kind, where it is.
    pub fn figure_light_kind(&self, kind: FigureLightKind) {
        self.figure_step_of(|p| p.make_light(kind));
    }

    /// The chosen light's colour, 0xRRGGBB: one step to undo, with the rest of its drag, once let go
    /// ([`figure_let_go`](Self::figure_let_go)).
    pub fn figure_light_color(&self, color: u32) {
        let mut st = self.shared.lock();
        if let Some(p) = st.posing.as_deref_mut() {
            p.begin_step();
            p.color_light(color);
        }
        self.shared.frame(&mut st);
    }

    /// The chosen light's handle dragged to a window point, or with `aim` that of what it is aimed
    /// at: one step to undo once let go.
    pub fn figure_light_move(&self, x: f32, y: f32, aim: bool) {
        let mut st = self.shared.lock();
        let Some(at) = st.figure_to_canvas(x, y) else { return };
        if let Some(p) = st.posing.as_deref_mut() {
            p.begin_step();
            p.move_light(at, aim);
        }
        self.shared.frame(&mut st);
    }

    /// The lights as `key` has them (see [`FigureShown::light_presets`]).
    pub fn figure_light_preset(&self, key: String) {
        self.figure_step_of(|p| p.light_as(&key));
    }

    /// Whether the lights throw shadows.
    pub fn figure_shadows(&self, on: bool) {
        self.figure_step_of(|p| p.throw_shadows(on));
    }

    /// Weapon `key` put at `place`, and chosen; false with no room for another.
    pub fn figure_weapon_add(&self, key: String, place: WeaponPlace) -> bool {
        self.figure_step_of(|p| p.add_arm(&key, place)).unwrap_or(false)
    }

    /// The chosen weapon put in a hand, or out of it to be moved by itself.
    pub fn figure_weapon_place(&self, place: WeaponPlace) {
        self.figure_step_of(|p| p.place_arm(place));
    }

    /// The chosen weapon turned end for end.
    pub fn figure_weapon_flip(&self) {
        self.figure_step_of(Posing::turn_arm_over);
    }

    /// Another like the chosen weapon, beside it.
    pub fn figure_weapon_copy(&self) {
        self.figure_step_of(Posing::copy_arm);
    }

    /// The chosen weapon taken away.
    pub fn figure_weapon_remove(&self) {
        self.figure_step_of(Posing::remove_arm);
    }

    /// The pose with its left and right changed over.
    pub fn figure_mirror(&self) {
        let mut st = self.shared.lock();
        if let Some(p) = st.posing.as_deref_mut()
            && let Some(f) = p.figure()
        {
            p.begin_step();
            p.pose = f.mirrored(&p.pose);
            // (what a hand holds goes to the other, where there is one)
            if f.joint("hand", 1).is_some() && f.joint("hand", -1).is_some() {
                p.arms.iter_mut().for_each(|a| a.side = -a.side);
            }
            p.end_step();
        }
        self.shared.frame(&mut st);
    }

    /// The figure as it first opened: its pose, its place and its look.
    pub fn figure_reset(&self) {
        let mut st = self.shared.lock();
        if let Some(p) = st.posing.as_deref_mut() {
            p.begin_step();
            p.put(p.opened.clone());
            p.end_step();
        }
        self.shared.frame(&mut st);
    }

    /// Takes the last change to the pose back, or (not `undo`) makes it again; whether there was one.
    pub fn figure_step(&self, undo: bool) -> bool {
        let mut st = self.shared.lock();
        let stepped = st.posing.as_deref_mut().is_some_and(|p| p.step(undo));
        self.shared.frame(&mut st);
        stepped
    }

    /// Closes the Poser. With `keep`, the figure is drawn into a new layer above the current one,
    /// as one step to undo (posed again from a layer, that layer is hidden, not lost), and its id
    /// is returned; none if there was no room for it, if none of it is on the canvas, or without
    /// `keep`. The figure stays open if it couldn't be kept.
    pub fn figure_end(&self, keep: bool) -> Option<u64> {
        let mut guard = self.shared.lock();
        let st = &mut *guard;
        let mut posing = st.posing.take()?;
        posing.end_step();
        if !keep {
            st.remember_figure(&posing);
            self.shared.frame(st);
            return None;
        }
        let (w, h) = (st.doc.width(), st.doc.height());
        let look = posing.look(Affine::IDENTITY, (w, h), crate::frame::colours_to(Profile::Srgb, st.doc.profile));
        let drawn = st.gpu.as_ref().map(|gpu| posing.made(gpu).picture(gpu, &look, w, h));
        let (rect, pixels) = match drawn {
            Some(Ok(Some(p))) => p,
            other => {
                if let Some(Err(e)) = other {
                    log::error!("drawing a figure into a layer: {e}");
                }
                st.posing = Some(posing);
                self.shared.frame(st);
                return None;
            }
        };
        drop(guard);
        let (name, step) = match posing.subject {
            Subject::Figure(FigureChoice::Weapons) => (crate::tr("Weapons"), crate::message!("add weapons")),
            Subject::Figure(_) => (crate::tr("Pose"), crate::message!("add pose")),
            Subject::Model { .. } => (crate::tr("3D Model"), crate::message!("add 3D model")),
        };
        let (opacity, from) = (posing.seen.opacity, posing.from);
        let made = self.change(step, |d| {
            d.has_room(1).then(|| {
                let id = d.add_layer();
                d.rename(id, name);
                d.set_opacity(id, opacity);
                if let Some(old) = from.filter(|&old| d.layer(old).is_some()) {
                    d.set_visible(old, false);
                }
                id
            })
        });
        let mut guard = self.shared.lock();
        let st = &mut *guard;
        let Some(id) = made else {
            st.posing = Some(posing);
            self.shared.frame(st);
            return None;
        };
        if let (Some(canvas), Some(gpu)) = (st.canvas.as_mut(), st.gpu.as_ref())
            && let Err(e) = canvas.upload_layer_part(gpu, id, rect, &pixels)
        {
            log::error!("a figure's layer: {e}");
        }
        st.revision += 1;
        st.remember_figure(&posing);
        if let (Some(dir), Some(kept)) = (&posing.dir, posing.kept((w, h))) {
            let mut figures = KeptFigures::read(dir);
            // those whose layers are gone for good go too (one undone may come back this session)
            figures.layers.insert(id.0, kept);
            figures.write(dir);
        }
        self.shared.frame(st);
        Some(id.0)
    }
}

/// How a figure turned `turn` is first seen.
fn opening_look(turn: Quat) -> Seen {
    Seen { turn, at: [0.0; 2], scale: 1.0, depth: 0.25, light: [-0.42, 0.55], opacity: 1.0 }
}

/// What a figure is until it is made something else.
const OPENING_SHAPE: BodyShape =
    BodyShape { kind: BodyType::RealMan, changes: [0.0; Change::ALL.len()], surface: Surface::Planes };

/// What takes a moment of making `kind` as `shape` done, to be kept.
fn ready(kind: FigureKind, shape: &BodyShape) {
    let f = Figure::of(kind);
    if shape.kind.real() {
        let _ = f.shaped(shape).mesh();
    } else {
        let _ = f.mesh();
    }
}

impl Posing {
    fn new(subject: Subject, pose: Pose, seen: Seen) -> Posing {
        Posing {
            subject,
            opened: Step {
                pose: pose.clone(),
                seen,
                shape: BodyShape::default(),
                arms: Vec::new(),
                lights: Lights::default(),
            },
            pose,
            seen,
            shape: BodyShape::default(),
            shaped: None,
            arms: Vec::new(),
            chosen_arm: None,
            lights: Lights::default(),
            chosen_light: Some(0),
            middle: [0.0; 3],
            size: 1.0,
            chosen: None,
            held: None,
            before: None,
            undo: Vec::new(),
            redo: Vec::new(),
            view: None,
            sent: (BodyShape::default(), Vec::new()),
            from: None,
            dir: None,
        }
    }

    fn kept(&self, canvas: (u32, u32)) -> Option<KeptFigure> {
        let Subject::Figure(choice) = self.subject else { return None };
        Some(KeptFigure {
            choice,
            pose: self.pose.angles.clone(),
            seen: self.seen,
            canvas: [canvas.0, canvas.1],
            shape: KeptShape::of(&self.shape),
            weapons: self.arms.iter().map(KeptArm::from).collect(),
            lights: Some(self.lights.clone()),
        })
    }

    /// Takes up `kept`, on a canvas `canvas` big now.
    fn take_up(&mut self, kept: &KeptFigure, canvas: (u32, u32)) {
        let s = kept.seen;
        let sound = s.at.iter().chain(&s.turn).chain(&s.light).chain([&s.scale, &s.depth, &s.opacity]);
        if !sound.into_iter().all(|v| v.is_finite()) || s.scale <= 0.0 {
            return;
        }
        if let Some(f) = self.figure() {
            self.pose = f.kept(&Pose { angles: kept.pose.clone() });
        }
        let shape = kept.shape.shape();
        // (a hand or a head of a simple man is the plain one)
        let shape = if self.builds().contains(&BodyBuild::of(shape.kind)) { shape } else { BodyShape::default() };
        self.set_shape(shape);
        self.lights =
            kept.lights.as_ref().map_or_else(|| Lights::one(s.light.map(|v| v.clamp(-1.0, 1.0))), Lights::sound);
        let places = self.places();
        let hand = |side: i8| places.iter().any(|p| *p != WeaponPlace::Loose && p.side() == side);
        let arms = kept.weapons.iter().filter_map(KeptArm::arm).filter(|a| a.side == 0 || hand(a.side));
        self.arms = arms.take(arms::MOST_WEAPONS).collect();
        // where it was on the canvas, whatever size that is now
        let grown = |k: usize, now: u32| now as f32 / kept.canvas.get(k).copied().unwrap_or(now).max(1) as f32;
        let (x, y) = (grown(0, canvas.0), grown(1, canvas.1));
        self.seen = Seen {
            turn: normal(s.turn),
            at: [s.at[0] * x, s.at[1] * y],
            scale: s.scale * x.min(y),
            depth: s.depth.clamp(0.0, 1.0),
            light: s.light.map(|v| v.clamp(-1.0, 1.0)),
            opacity: s.opacity.clamp(0.05, 1.0),
        };
    }
}

impl CanvasSession {
    /// What `change` does to what is posed, as one step to undo.
    fn figure_step_of<T>(&self, change: impl FnOnce(&mut Posing) -> T) -> Option<T> {
        let mut st = self.shared.lock();
        let done = st.posing.as_deref_mut().map(|p| {
            p.end_step();
            p.held = None;
            p.begin_step();
            let done = change(p);
            p.end_step();
            done
        });
        self.shared.frame(&mut st);
        done
    }
}

impl State {
    /// Keeps how a figure was left, for the next time its kind is opened in this artwork.
    fn remember_figure(&mut self, posing: &Posing) {
        if let Some(kept) = posing.kept((self.doc.width(), self.doc.height())) {
            self.posed.retain(|k: &KeptFigure| k.choice != kept.choice);
            self.posed.push(kept);
        }
    }
}

/// The figures as they were left, a kind each.
pub(crate) type Posed = Vec<KeptFigure>;

impl CanvasSession {
    fn begin_figure(&self, choice: Option<FigureChoice>, dir: &str) -> bool {
        let Some(choice) = choice else { return false };
        let folder = (!dir.is_empty()).then(|| PathBuf::from(dir));
        let kept_with = folder.as_deref().map(KeptFigures::read).unwrap_or_default();
        let mut guard = self.shared.lock();
        let st = &mut *guard;
        if st.scene.is_some() || st.gpu.is_none() {
            return false;
        }
        st.finish_stroke();
        // another figure over the canvas is left as it was
        let mut from = None;
        if let Some(open) = st.posing.take() {
            st.remember_figure(&open);
            from = open.from;
        }
        let canvas = (st.doc.width(), st.doc.height());
        let (preset, turn) = choice.opening();
        let f = choice.kind().map(Figure::of);
        let pose = f.and_then(|f| f.preset(preset)).unwrap_or_default();
        let mut posing = Posing::new(Subject::Figure(choice), pose, opening_look(turn));
        posing.set_shape(OPENING_SHAPE);
        posing.fit(canvas);
        if choice == FigureChoice::Weapons {
            // (one to begin with, rather than nothing at all)
            posing.add_arm(Weapon::Sword.key(), WeaponPlace::Loose);
        }
        posing.opened = posing.now();
        let current = st.doc.current();
        let again = kept_with.layers.get(&current.0).filter(|k| k.choice == choice);
        if let Some(kept) = again {
            posing.take_up(kept, canvas);
            posing.from = Some(current);
        } else {
            posing.from = from;
            if let Some(kept) = st.posed.iter().find(|k| k.choice == choice).cloned() {
                posing.take_up(&kept, canvas);
            }
        }
        posing.dir = folder;
        st.posing = Some(Box::new(posing));
        self.shared.frame(st);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use procraft_gpu::Gpu;

    /// A `w` × `h` canvas shown in a window its own size, and a GPU for it.
    fn session(w: u32, h: u32) -> Option<Arc<CanvasSession>> {
        let gpu = match Gpu::headless() {
            Ok(gpu) => gpu,
            Err(e) => {
                eprintln!("skipped: {e}");
                return None;
            }
        };
        let s = CanvasSession::new(w, h);
        {
            let mut st = s.shared.lock();
            st.gpu = Some(gpu);
            st.window_size = (w, h);
            st.view = Some(procraft_engine::view::View::fit((w, h), (w, h)));
            st.ensure_canvas();
        }
        Some(s)
    }

    /// A frame as the window shows it, `size` pixels (RGBA8).
    fn shown(s: &CanvasSession, size: (u32, u32)) -> Vec<u8> {
        let mut st = s.shared.lock();
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let target = st.gpu.as_ref().unwrap().device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test frame"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        // (a figure is smoothed over its first frames, each asking for the next)
        for _ in 0..10 {
            st.draw_frame(&view, format, size, Profile::Srgb, std::time::Instant::now());
            if !st.needs_frame {
                break;
            }
        }
        let gpu = st.gpu.as_ref().unwrap();
        assert_eq!(gpu.errors(), 0, "GPU validation errors");
        procraft_gpu::read_texture(gpu, &target, size.0, size.1).unwrap()
    }

    /// An artwork's folder of its own.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("procraft-figure-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Where the dot of joint `key` on `side` is (window pixels).
    fn dot_of(s: &CanvasSession, key: &str, side: i8) -> (f32, f32) {
        let st = s.shared.lock();
        let p = st.posing.as_deref().unwrap();
        let f = p.figure().unwrap();
        let at = f.placed(&p.pose)[f.joint(key, side).unwrap()].at;
        let on = st.view.unwrap().to_screen().apply(p.shown_at(at).unwrap());
        (on.x, on.y)
    }

    fn pose_of(s: &CanvasSession) -> Step {
        let st = s.shared.lock();
        let p = st.posing.as_deref().unwrap();
        p.now()
    }

    #[test]
    fn a_hand_dragged_follows_the_finger_and_undo_puts_it_back() {
        let Some(s) = session(600, 600) else { return };
        assert!(s.figure_shown().is_none());
        assert!(s.figure_begin(FigureChoice::Body, String::new()));
        let opened = pose_of(&s);
        let (x, y) = dot_of(&s, "hand", 1);
        assert!(s.figure_press(x, y));
        let (tx, ty) = (x + 40.0, y - 120.0);
        for k in 1..=20 {
            let t = k as f32 / 20.0;
            s.figure_drag(x + (tx - x) * t, y + (ty - y) * t);
        }
        s.figure_let_go();
        let (nx, ny) = dot_of(&s, "hand", 1);
        assert!((nx - tx).hypot(ny - ty) < 25.0, "{nx} {ny} for {tx} {ty}");
        let shown = s.figure_shown().unwrap();
        assert!(shown.can_undo && !shown.can_redo && shown.part.is_some());
        assert_eq!(shown.dots.iter().filter(|d| d.chosen).count(), 1);
        // the whole drag is one step
        let posed = pose_of(&s);
        assert!(s.figure_step(true));
        assert_eq!(pose_of(&s), opened);
        assert!(!s.figure_step(true));
        assert!(s.figure_step(false));
        assert_eq!(pose_of(&s), posed);
        // beside it there is nothing to take hold of
        assert!(!s.figure_press(5.0, 5.0));
        // and what isn't kept leaves the drawing alone
        let layers = s.shared.lock().doc.layers().len();
        assert_eq!(s.figure_end(false), None);
        assert_eq!(s.shared.lock().doc.layers().len(), layers);
        assert!(s.figure_shown().is_none());
    }

    #[test]
    fn a_figure_kept_is_a_layer_that_looks_as_it_did_and_undoes_in_one_step() {
        let Some(s) = session(500, 400) else { return };
        for choice in [FigureChoice::Body, FigureChoice::RightHand, FigureChoice::Head, FigureChoice::Weapons] {
            assert!(s.figure_begin(choice, String::new()));
            s.figure_choose_none();
            s.figure_turn(60.0, 10.0);
            s.figure_move(260.0, 210.0, 10.0, 10.0, 0.9, 0.2);
            s.figure_let_go();
            let before = shown(&s, (500, 400));
            let layers = s.shared.lock().doc.layers().len();
            let id = s.figure_end(true).expect("a layer");
            assert_eq!(s.shared.lock().doc.layers().len(), layers + 1);
            assert_eq!(s.shared.lock().doc.current().0, id);
            let after = shown(&s, (500, 400));
            let off = before.iter().zip(&after).filter(|(a, b)| a.abs_diff(**b) > 24).count();
            assert!(off < before.len() / 200, "{choice:?}: {off} of {} differ", before.len());
            assert!(s.undo().is_some());
            assert_eq!(s.shared.lock().doc.layers().len(), layers);
        }
    }

    #[test]
    fn the_poser_opened_on_its_own_layer_takes_the_pose_up_again() {
        let Some(s) = session(400, 400) else { return };
        let dir = folder("again");
        let at = dir.to_string_lossy().into_owned();
        assert_eq!(s.figure_open(at.clone()), Some(FigureChoice::Body));
        assert!(s.figure_begin(FigureChoice::Head, at.clone()));
        s.figure_preset("shouting".into());
        s.figure_turn(-80.0, 0.0);
        s.figure_let_go();
        let posed = pose_of(&s);
        let first = s.figure_end(true).unwrap();
        // forgotten by this session, as when the artwork is opened anew
        s.shared.lock().posed.clear();
        assert_eq!(s.figure_open(at.clone()), Some(FigureChoice::Head));
        assert_eq!(pose_of(&s), posed);
        assert!(s.figure_shown().unwrap().again);
        s.figure_preset("tilted".into());
        let second = s.figure_end(true).unwrap();
        let st = s.shared.lock();
        assert_ne!(first, second);
        assert!(!st.doc.layer(LayerId(first)).unwrap().visible, "the old one is hidden, not lost");
        assert!(st.doc.layer(LayerId(second)).unwrap().visible);
        drop(st);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_model_without_texture_coordinates_is_put_in_the_drawing() {
        let Some(s) = session(300, 300) else { return };
        let obj = b"v -1 -1 0\nv 1 -1 0\nv 1 1 0\nv -1 1 0\nv 0 0 1\nf 1 2 5\nf 2 3 5\nf 3 4 5\nf 4 1 5\nf 4 3 2 1\n";
        assert!(s.figure_begin_model(obj.to_vec(), "pyramid.obj".into(), Vec::new()).unwrap());
        let now = s.figure_shown().unwrap();
        assert!(now.choice.is_none() && now.dots.is_empty() && now.presets.is_empty() && now.part_sliders.is_empty());
        // there is nothing to bend: a drag from anywhere turns it
        assert!(!s.figure_press(150.0, 150.0));
        s.figure_turn(50.0, 30.0);
        s.figure_slide(OPACITY, 0.5);
        s.figure_let_go();
        let id = s.figure_end(true).unwrap();
        assert!((s.shared.lock().doc.layer(LayerId(id)).unwrap().opacity - 0.5).abs() < 1e-3);
        assert!(s.figure_begin_model(b"not a model".to_vec(), "a.obj".into(), Vec::new()).is_err());
        assert!(s.figure_shown().is_none());
    }

    #[test]
    fn a_figure_off_the_canvas_stays_open() {
        let Some(s) = session(300, 300) else { return };
        assert!(s.figure_begin(FigureChoice::Body, String::new()));
        s.figure_move(5000.0, 150.0, 4850.0, 0.0, 1.0, 0.0);
        s.figure_let_go();
        assert_eq!(s.figure_end(true), None);
        assert!(s.figure_shown().is_some());
        s.figure_reset();
        assert!(s.figure_end(true).is_some());
    }

    #[test]
    fn a_whole_bodys_mouth_opens_and_its_chin_chooses_its_jaw() {
        let Some(s) = session(600, 600) else { return };
        assert!(s.figure_begin(FigureChoice::Body, String::new()));
        let mouth = |s: &CanvasSession| s.figure_shown().unwrap().view_sliders.into_iter().find(|v| v.id == MOUTH);
        assert_eq!(mouth(&s).unwrap().value, 0.0);
        s.figure_slide(MOUTH, 1.0);
        s.figure_let_go();
        assert!((mouth(&s).unwrap().value - 1.0).abs() < 1e-4);
        assert!(s.figure_step(true));
        assert_eq!(mouth(&s).unwrap().value, 0.0);
        // the chin, a little under where the head turns
        let (x, y) = {
            let st = s.shared.lock();
            let p = st.posing.as_deref().unwrap();
            let f = p.figure().unwrap();
            let head = f.placed(&p.pose)[f.joint("head", 0).unwrap()];
            let on = p.shown_at(head.point([0.0, -0.055, 0.09])).unwrap();
            let on = st.view.unwrap().to_screen().apply(on);
            (on.x, on.y)
        };
        assert!(s.figure_press(x, y));
        let shown = s.figure_shown().unwrap();
        assert_eq!(shown.part.as_deref(), Some("Jaw"));
        assert_eq!(shown.part_sliders.len(), 2);
        // dragged it is the head that turns
        s.figure_drag(x + 15.0, y);
        s.figure_let_go();
        assert_eq!(mouth(&s).unwrap().value, 0.0);
        assert!(s.figure_shown().unwrap().can_undo);
        // a simple body's lips are one
        s.figure_slide(MOUTH, 1.0);
        s.figure_build(BodyBuild::Man);
        assert!(mouth(&s).is_none());
        let _ = s.figure_end(false);
    }

    #[test]
    fn every_slider_and_preset_does_something() {
        let Some(s) = session(300, 300) else { return };
        for choice in [FigureChoice::Body, FigureChoice::LeftHand, FigureChoice::RightHand, FigureChoice::Head] {
            assert!(s.figure_begin(choice, String::new()));
            let now = s.figure_shown().unwrap();
            assert_eq!(now.choice, Some(choice));
            assert!(now.dots.len() > 3 && now.presets.len() > 4);
            for v in now.view_sliders {
                let was = pose_of(&s);
                s.figure_slide(v.id, 0.9);
                s.figure_let_go();
                assert!(pose_of(&s) != was || v.value == 0.9, "{}", v.label);
            }
            for p in now.presets {
                assert!(!preset_label(&p.key).is_empty());
                s.figure_preset(p.key);
            }
            let joints = s.shared.lock().posing.as_deref().unwrap().figure().unwrap().joints.len();
            for i in 0..joints {
                s.shared.lock().posing.as_deref_mut().unwrap().chosen = Some(i);
                for slider in s.figure_shown().unwrap().part_sliders {
                    for v in [0.0, 1.0, 0.3] {
                        s.figure_slide(slider.id, v);
                        let now = s.figure_shown().unwrap().part_sliders;
                        let now = now.iter().find(|n| n.id == slider.id).unwrap().value;
                        assert!((now - v).abs() < 0.02, "{choice:?} {i} {}: {now} for {v}", slider.label);
                    }
                }
            }
            s.figure_mirror();
            s.figure_let_go();
            s.figure_end(false);
        }
    }

    /// How much of the window differs between two frames of it.
    fn differs(a: &[u8], b: &[u8]) -> usize {
        a.chunks_exact(4)
            .zip(b.chunks_exact(4))
            .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 24))
            .count()
    }

    /// Where the middle of weapon `i` is (window pixels).
    fn weapon_at(s: &CanvasSession, i: usize) -> (f32, f32) {
        let st = s.shared.lock();
        let p = st.posing.as_deref().unwrap();
        let (at, turn, size) = p.arms_placed()[i];
        let (lo, hi) = p.arms[i].weapon.mesh().bounds();
        let q = add(at, rotate(turn, scaled(add(lo, hi), size / 2.0)));
        let on = st.view.unwrap().to_screen().apply(p.shown_at(q).unwrap());
        (on.x, on.y)
    }

    fn build_sliders(s: &CanvasSession) -> Vec<FigureSlider> {
        s.figure_shown().unwrap().build_groups.into_iter().flat_map(|g| g.sliders).collect()
    }

    #[test]
    fn a_body_is_built_otherwise_and_kept_so() {
        let Some(s) = session(300, 300) else { return };
        let dir = folder("built");
        let at = dir.to_string_lossy().into_owned();
        assert!(s.figure_begin(FigureChoice::Body, at.clone()));
        assert_eq!(s.figure_shown().unwrap().build, Some(BodyBuild::RealisticMan));
        s.figure_build(BodyBuild::Simple);
        let mut was = shown(&s, (300, 300));
        for (build, count) in [(BodyBuild::Woman, 12), (BodyBuild::RealisticMan, 21), (BodyBuild::RealisticWoman, 22)] {
            s.figure_build(build);
            let body = shown(&s, (300, 300));
            assert!(differs(&was, &body) > 300);
            // each slider moves the body, and is one step to undo however far it is dragged
            let sliders = build_sliders(&s);
            assert_eq!(sliders.len(), count);
            for slider in &sliders {
                for v in [0.6, 0.8, 1.0] {
                    s.figure_slide(slider.id, v);
                }
                s.figure_let_go();
                let now = build_sliders(&s);
                assert_eq!(now.iter().find(|n| n.id == slider.id).unwrap().shown, "+100", "{}", slider.label);
                assert!(differs(&body, &shown(&s, (300, 300))) > 5, "{}", slider.label);
                assert!(s.figure_step(true));
                assert_eq!(differs(&body, &shown(&s, (300, 300))), 0, "{}", slider.label);
            }
            was = body;
        }
        // its skin otherwise
        assert_eq!(s.figure_shown().unwrap().surface, Some(BodySurface::Planes));
        for surface in [BodySurface::PlanarHead, BodySurface::Smooth] {
            s.figure_surface(surface);
            assert!(differs(&was, &shown(&s, (300, 300))) > 20, "{surface:?}");
        }
        s.figure_slide(build_sliders(&s)[2].id, 0.9);
        s.figure_let_go();
        let built = pose_of(&s);
        // its hand is where it shows
        let (x, y) = dot_of(&s, "hand", 1);
        assert!(s.figure_press(x, y));
        s.figure_let_go();
        assert!(s.figure_end(true).is_some());
        s.shared.lock().posed.clear();
        assert_eq!(s.figure_open(at), Some(FigureChoice::Body));
        assert_eq!(pose_of(&s), built);
        s.figure_build_reset();
        assert_eq!(s.figure_shown().unwrap().build, Some(BodyBuild::RealisticWoman));
        assert!(build_sliders(&s).iter().all(|b| b.value == 0.5));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn hands_and_heads_are_built_and_a_weapon_stays_with_them() {
        let Some(s) = session(300, 300) else { return };
        for choice in [FigureChoice::LeftHand, FigureChoice::RightHand, FigureChoice::Head] {
            assert!(s.figure_begin(choice, String::new()));
            let first = s.figure_shown().unwrap();
            assert_eq!((first.build, first.surfaces.len()), (Some(BodyBuild::RealisticMan), 2));
            let place = if choice == FigureChoice::Head { WeaponPlace::Loose } else { first.places[0] };
            assert!(s.figure_weapon_add("sword".into(), place));
            let man = shown(&s, (300, 300));
            for build in [BodyBuild::RealisticWoman, BodyBuild::Simple] {
                s.figure_build(build);
                assert_eq!(s.figure_shown().unwrap().build, Some(build));
                assert!(differs(&man, &shown(&s, (300, 300))) > 100, "{choice:?} {build:?}");
            }
            // (one it hasn't is left alone)
            s.figure_build(BodyBuild::Man);
            assert_eq!(s.figure_shown().unwrap().build, Some(BodyBuild::Simple));
            s.figure_build(BodyBuild::RealisticMan);
            assert_eq!(differs(&man, &shown(&s, (300, 300))), 0);
        }
    }

    #[test]
    fn lights_are_added_moved_coloured_and_kept() {
        let Some(s) = session(300, 300) else { return };
        let dir = folder("lit");
        let at = dir.to_string_lossy().into_owned();
        assert!(s.figure_begin(FigureChoice::Head, at.clone()));
        let day = shown(&s, (300, 300));
        let first = s.figure_shown().unwrap();
        assert_eq!((first.lights.len(), first.light, first.shadows), (1, Some(0), true));
        // every kind lights it, in its colour, where its handle is dragged
        for kind in [FigureLightKind::Lamp, FigureLightKind::Spot, FigureLightKind::Sun] {
            assert!(s.figure_light_add(kind));
            let now = s.figure_shown().unwrap();
            let light = &now.lights[now.light.unwrap() as usize];
            assert_eq!((light.kind, light.aim_x.is_some()), (kind, kind == FigureLightKind::Spot));
            let white = shown(&s, (300, 300));
            assert!(differs(&day, &white) > 200, "{kind:?}");
            s.figure_light_color(0xff0000);
            s.figure_light_color(0xff2000);
            s.figure_let_go();
            let red = shown(&s, (300, 300));
            assert!(differs(&white, &red) > 200, "{kind:?}");
            s.figure_light_move(40.0, 120.0, false);
            s.figure_let_go();
            let moved = s.figure_shown().unwrap();
            let light = &moved.lights[moved.light.unwrap() as usize];
            assert!((light.x - 40.0).abs() < 0.5 && (light.y - 120.0).abs() < 0.5 && light.color == 0xff2000);
            for slider in &moved.light_sliders {
                let was = shown(&s, (300, 300));
                s.figure_slide(slider.id, if slider.value > 0.5 { 0.1 } else { 0.9 });
                s.figure_let_go();
                assert!(differs(&was, &shown(&s, (300, 300))) > 10, "{kind:?} {}", slider.label);
                assert!(s.figure_step(true));
            }
            assert!(s.figure_step(true) && s.figure_step(true), "moved, coloured");
            assert_eq!(differs(&white, &shown(&s, (300, 300))), 0);
            s.figure_light_switch(moved.light.unwrap(), false);
            assert_eq!(differs(&day, &shown(&s, (300, 300))), 0, "put out");
            s.figure_light_remove();
        }
        // no more than there is room for
        while s.figure_light_add(FigureLightKind::Lamp) {}
        let full = s.figure_shown().unwrap();
        assert_eq!((full.lights.len(), full.light_room), (procraft_gpu::MOST_FIGURE_LIGHTS, false));
        for preset in &full.light_presets {
            s.figure_light_preset(preset.key.clone());
            let lit = shown(&s, (300, 300));
            s.figure_shadows(false);
            assert!(differs(&lit, &shown(&s, (300, 300))) > 20, "{}", preset.key);
        }
        s.figure_light_choose(None);
        assert!(s.figure_shown().unwrap().light_sliders.is_empty());
        let kept = pose_of(&s);
        assert!(s.figure_end(true).is_some());
        s.shared.lock().posed.clear();
        assert_eq!(s.figure_open(at), Some(FigureChoice::Head));
        assert_eq!(pose_of(&s), kept);
        let gpu_errors = s.shared.lock().gpu.as_ref().unwrap().errors();
        assert_eq!(gpu_errors, 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_weapon_in_a_hand_goes_where_the_hand_goes() {
        let Some(s) = session(600, 600) else { return };
        assert!(s.figure_begin(FigureChoice::Body, String::new()));
        let places = s.figure_shown().unwrap().places;
        assert_eq!(places, [WeaponPlace::RightHand, WeaponPlace::LeftHand, WeaponPlace::Loose]);
        assert!(s.figure_weapon_add("axe".into(), WeaponPlace::RightHand));
        assert!(s.figure_weapon_add("sword".into(), WeaponPlace::LeftHand));
        let was = weapon_at(&s, 1);
        // taken by its blade, the arm comes along
        assert!(s.figure_press(was.0, was.1));
        s.figure_drag(was.0 + 5.0, was.1 - 30.0);
        s.figure_drag(was.0 + 15.0, was.1 - 80.0);
        s.figure_let_go();
        let now = s.figure_shown().unwrap();
        assert_eq!(now.weapon, Some(FigureWeapon { place: WeaponPlace::LeftHand }));
        assert_eq!(now.part.as_deref(), Some("Sword"));
        let to = weapon_at(&s, 1);
        assert!(to.1 < was.1 - 30.0, "{was:?} {to:?}");
        // another pose, and it is still held
        s.figure_preset("fighting".into());
        assert_eq!(pose_of(&s).arms.len(), 2);
        // changed over with the other hand's
        s.figure_weapon_place(WeaponPlace::RightHand);
        let arms = pose_of(&s).arms;
        assert_eq!((arms[0].side, arms[1].side), (1, -1));
        // another in the same hand is instead of it
        assert!(s.figure_weapon_add("pistol".into(), WeaponPlace::RightHand));
        assert_eq!(pose_of(&s).arms.len(), 2);
        s.figure_mirror();
        assert_eq!(pose_of(&s).arms[1].side, 1);
        // let go of, it stays where it was
        let held = weapon_at(&s, 1);
        s.figure_weapon_place(WeaponPlace::Loose);
        let loose = weapon_at(&s, 1);
        assert!((held.0 - loose.0).hypot(held.1 - loose.1) < 1.0);
        s.figure_weapon_remove();
        assert_eq!(pose_of(&s).arms.len(), 1);
        assert!(s.figure_shown().unwrap().weapon.is_none());
    }

    #[test]
    fn a_loose_weapon_moves_turns_and_grows_by_itself() {
        let Some(s) = session(600, 600) else { return };
        for choice in [FigureChoice::Body, FigureChoice::Head, FigureChoice::Weapons] {
            assert!(s.figure_begin(choice, String::new()));
            assert!(s.figure_weapon_add("battle-axe".into(), WeaponPlace::Loose));
            let i = pose_of(&s).arms.len() - 1;
            let start = pose_of(&s);
            let (x, y) = weapon_at(&s, i);
            assert!(s.figure_press(x, y));
            s.figure_drag(x + 30.0, y - 40.0);
            s.figure_let_go();
            let (nx, ny) = weapon_at(&s, i);
            assert!((nx - x - 30.0).hypot(ny - y + 40.0) < 2.0, "{choice:?} {x} {y} to {nx} {ny}");
            // turned and sized about where it is, nothing else moving
            s.figure_turn(50.0, 20.0);
            s.figure_let_go();
            let turned = weapon_at(&s, i);
            assert!((turned.0 - nx).hypot(turned.1 - ny) < 2.0, "{choice:?}");
            let was = pose_of(&s).arms[i];
            s.figure_move(nx, ny, 0.0, 0.0, 1.5, 0.3);
            s.figure_let_go();
            let grown = pose_of(&s).arms[i];
            assert!((grown.size / was.size - 1.5).abs() < 0.01);
            let now = pose_of(&s);
            assert!(now.seen == start.seen && now.pose == start.pose, "{choice:?}");
            assert_eq!(now.arms[..i], start.arms[..i]);
            // with nothing chosen, all of it turns
            s.figure_choose_none();
            s.figure_turn(50.0, 0.0);
            s.figure_let_go();
            assert!(pose_of(&s).seen != start.seen && pose_of(&s).arms == now.arms);
            for _ in 0..4 {
                assert!(s.figure_step(true));
            }
            assert_eq!(pose_of(&s), start);
            s.figure_end(false);
        }
    }

    #[test]
    fn weapons_are_kept_with_their_layer_and_there_is_an_end_to_them() {
        let Some(s) = session(300, 300) else { return };
        let dir = folder("arms");
        let at = dir.to_string_lossy().into_owned();
        assert!(s.figure_begin(FigureChoice::Weapons, at.clone()));
        let empty = pose_of(&s).arms.len();
        let all: Vec<FigurePreset> = figure_weapon_groups().into_iter().flat_map(|g| g.weapons).collect();
        assert_eq!(all.len(), Weapon::ALL.len());
        for w in all.iter().take(arms::MOST_WEAPONS - empty) {
            assert!(s.figure_weapon_add(w.key.clone(), WeaponPlace::RightHand), "loose, there being no hand");
        }
        assert!(!s.figure_shown().unwrap().weapon_room);
        assert!(!s.figure_weapon_add("bat".into(), WeaponPlace::Loose));
        assert!(!s.figure_weapon_add("spoon".into(), WeaponPlace::Loose));
        for v in s.figure_shown().unwrap().part_sliders {
            s.figure_slide(v.id, 0.4);
        }
        s.figure_weapon_flip();
        let posed = pose_of(&s);
        assert!(s.figure_end(true).is_some());
        s.shared.lock().posed.clear();
        assert_eq!(s.figure_open(at), Some(FigureChoice::Weapons));
        let again = pose_of(&s);
        assert_eq!(again.arms.len(), posed.arms.len());
        for (a, b) in again.arms.iter().zip(&posed.arms) {
            assert!(a.weapon == b.weapon && length_off(a.at, b.at) < 1e-4 && (a.size - b.size).abs() < 1e-4);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    fn length_off(a: V3, b: V3) -> f32 {
        procraft_engine::figure::length(sub(a, b))
    }

    /// A layer posed before bodies had builds and hands had weapons opens as it was.
    #[test]
    fn a_figure_kept_by_an_older_version_is_read() {
        let old = r#"{"layers":{"7":{"choice":"Body","pose":[[0.1,0.0,0.0]],"seen":{"turn":[0.0,0.0,0.0,1.0],
            "at":[10.0,20.0],"scale":3.0,"depth":0.2,"light":[0.0,0.5],"opacity":1.0},"canvas":[100,100]}}}"#;
        let kept: KeptFigures = serde_json::from_str(old).unwrap();
        let k = &kept.layers[&7];
        assert!(k.weapons.is_empty() && k.shape.shape() == BodyShape::default());
    }

    /// Pictures of every pose, to look at: `PROCRAFT_FIGURES=<folder>`.
    #[test]
    fn write_figures_to_look_at() {
        let Some(dir) = std::env::var_os("PROCRAFT_FIGURES").map(PathBuf::from) else { return };
        let side = 640;
        let s = session(side, side).unwrap();
        for choice in [FigureChoice::Body, FigureChoice::LeftHand, FigureChoice::RightHand, FigureChoice::Head] {
            assert!(s.figure_begin(choice, String::new()));
            for (i, p) in s.figure_shown().unwrap().presets.iter().enumerate() {
                s.figure_preset(p.key.clone());
                s.shared.lock().posing.as_deref_mut().unwrap().fit((side, side));
                let image = crate::ThumbnailImage { width: side, height: side, rgba: shown(&s, (side, side)) };
                let png = crate::picture_png(&image, &[]).unwrap();
                std::fs::write(dir.join(format!("{choice:?}-{i}-{}.png", p.key)), png).unwrap();
            }
        }
        // and builds, with weapons held and loose
        type Armed = (FigureChoice, BodyBuild, &'static str, &'static [(&'static str, WeaponPlace)]);
        let looks: [Armed; 7] = [
            (
                FigureChoice::Body,
                BodyBuild::Man,
                "standing",
                &[("sword", WeaponPlace::RightHand), ("shield", WeaponPlace::LeftHand)],
            ),
            (
                FigureChoice::Body,
                BodyBuild::Woman,
                "fighting",
                &[("pistol", WeaponPlace::RightHand), ("knife", WeaponPlace::LeftHand)],
            ),
            (FigureChoice::Body, BodyBuild::Man, "running", &[("axe", WeaponPlace::RightHand)]),
            (
                FigureChoice::Body,
                BodyBuild::Woman,
                "standing",
                &[("bow", WeaponPlace::LeftHand), ("spear", WeaponPlace::Loose), ("mace", WeaponPlace::Loose)],
            ),
            (FigureChoice::Head, BodyBuild::Simple, "neutral", &[("dagger", WeaponPlace::Loose)]),
            (
                FigureChoice::RightHand,
                BodyBuild::Simple,
                "relaxed",
                &[("revolver", WeaponPlace::RightHand), ("bat", WeaponPlace::Loose)],
            ),
            (
                FigureChoice::Weapons,
                BodyBuild::Simple,
                "",
                &[("rifle", WeaponPlace::Loose), ("pistol", WeaponPlace::Loose), ("shield", WeaponPlace::Loose)],
            ),
        ];
        for (i, (choice, build, pose, arms)) in looks.into_iter().enumerate() {
            s.figure_end(false);
            s.shared.lock().posed.clear();
            assert!(s.figure_begin(choice, String::new()));
            s.figure_build(build);
            s.figure_preset(pose.into());
            for (key, place) in arms {
                assert!(s.figure_weapon_add((*key).into(), *place));
            }
            s.figure_choose_none();
            let image = crate::ThumbnailImage { width: side, height: side, rgba: shown(&s, (side, side)) };
            std::fs::write(dir.join(format!("Armed-{i}.png")), crate::picture_png(&image, &[]).unwrap()).unwrap();
        }
    }

    /// The Poser's bar is glass over the figure: the figure is blurred under it, not sharp over it,
    /// and shows as it does without glass everywhere else.
    #[test]
    fn the_glass_lies_over_the_figure() {
        let Some(s) = session(400, 400) else { return };
        assert!(s.figure_begin(FigureChoice::Body, String::new()));
        let size = (400, 400);
        let plain = shown(&s, size);
        let glass = [0.0, 150.0, 400.0, 260.0, 0.0, 1.0];
        let frosted = |s: &CanvasSession| {
            s.shared.lock().backdrops = vec![glass];
            shown(s, size)
        };
        let with = frosted(&s);
        s.figure_end(false);
        let without = frosted(&s);
        let at = |px: &[u8], x: usize, y: usize| px[(y * 400 + x) * 4 + 1];
        let steepest = |px: &[u8]| {
            (170..240)
                .flat_map(|y| (1..400).map(move |x| (x, y)))
                .map(|(x, y)| at(px, x, y).abs_diff(at(px, x - 1, y)))
                .max()
        };
        let (sharp, soft) = (steepest(&plain).unwrap(), steepest(&with).unwrap());
        assert!(sharp > 40 && soft < sharp / 4, "the figure's edges: {sharp} without glass, {soft} under it");
        let behind = (170..240)
            .flat_map(|y| (0..400).map(move |x| (x, y)))
            .map(|(x, y)| at(&with, x, y).abs_diff(at(&without, x, y)))
            .max();
        assert!(behind.unwrap() > 15, "the figure shows through the glass: {behind:?}");
        for y in (0..140).chain(270..400) {
            assert_eq!(plain[y * 1600..(y + 1) * 1600], with[y * 1600..(y + 1) * 1600], "row {y}, clear of the glass");
        }
    }
}
