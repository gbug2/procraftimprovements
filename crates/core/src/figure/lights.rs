//! The Poser's lights: up to six, each the sun, a lamp or a spotlight, in its own colour, that stand
//! where the viewer sees them, however the figure is turned.

use procraft_engine::figure::{V3, add, rotate, scaled, sub, unit};
use procraft_engine::geom::Vec2;
use procraft_gpu::{FigureLight as LookLight, LightKind, MOST_FIGURE_LIGHTS};
use serde::{Deserialize, Serialize};

use super::{FigurePreset, FigureSlider, Posing, percent};

/// What a light is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "kebab-case")]
pub enum FigureLightKind {
    /// A regular light: a bulb that shines every way, weaker further off.
    Lamp,
    /// A cone of light, pointed where its aim is.
    Spot,
    /// From one side, the same everywhere.
    Sun,
}

impl FigureLightKind {
    fn label(self) -> &'static str {
        match self {
            FigureLightKind::Lamp => crate::tr("Light"),
            FigureLightKind::Spot => crate::tr("Spotlight"),
            FigureLightKind::Sun => crate::tr("Sunlight"),
        }
    }
}

/// A kind of light to add, by name.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct FigureLightChoice {
    pub kind: FigureLightKind,
    pub label: String,
}

/// A light as it is now.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct FigureLight {
    pub kind: FigureLightKind,
    pub on: bool,
    pub label: String,
    /// Its colour, 0xRRGGBB.
    pub color: u32,
    /// Where to show its handle (window pixels), and that of what it is aimed at, a spotlight's.
    pub x: f32,
    pub y: f32,
    pub aim_x: Option<f32>,
    pub aim_y: Option<f32>,
}

/// A light, as posed and as kept.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Light {
    kind: FigureLightKind,
    on: bool,
    color: [u8; 3],
    /// 1 for plain daylight.
    strong: f32,
    /// Where it is from the figure's middle, to the right, up and toward the viewer, in the
    /// figure's sizes; the sun's only its way from there.
    at: V3,
    /// What a spotlight is aimed at, there.
    aim: [f32; 2],
    /// How wide its cone is, and how much of that is its soft edge (0 to 1).
    wide: f32,
    soft: f32,
}

/// All the light there is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Lights {
    lights: Vec<Light>,
    /// The light from all round, 0 to 1.
    sky: f32,
    shadows: bool,
}

/// How far off its middle a light can be put, the figure's sizes.
const FURTHEST: f32 = 1.5;
/// What a light is as strong as told at, the figure's sizes.
const REACH: f32 = 0.7;
/// How much of itself a plain white light gives: what is lit straight on is just short of white.
const GIVEN: f32 = 0.86;

const ACROSS: u32 = 60;
const UP: u32 = 61;
const AHEAD: u32 = 62;
const BRIGHT: u32 = 63;
const WIDE: u32 = 64;
const SOFT: u32 = 65;
pub(super) const SKY: u32 = 66;

/// Lights to begin from.
const PRESETS: [&str; 8] = ["daylight", "three-point", "side", "rim", "stage", "below", "sunset", "neon"];

fn preset_label(key: &str) -> &'static str {
    match key {
        "three-point" => crate::tr("Three lights"),
        "side" => crate::tr("From the side"),
        "rim" => crate::tr("From behind"),
        "stage" => crate::tr("Stage"),
        "below" => crate::tr("From below"),
        "sunset" => crate::tr("Sunset"),
        "neon" => crate::tr("Neon"),
        _ => crate::tr("Daylight"),
    }
}

const WHITE: [u8; 3] = [255, 253, 250];

impl Light {
    fn new(kind: FigureLightKind, at: V3, color: [u8; 3], strong: f32) -> Light {
        Light { kind, on: true, color, strong, at, aim: [0.0; 2], wide: 0.35, soft: 0.4 }
    }

    /// Fit to use: a file may hold anything.
    fn sound(mut self) -> Option<Light> {
        let all = [&self.at[..], &self.aim, &[self.strong, self.wide, self.soft]].concat();
        if !all.iter().all(|v| v.is_finite()) {
            return None;
        }
        self.at = self.at.map(|v| v.clamp(-FURTHEST, FURTHEST));
        self.aim = self.aim.map(|v| v.clamp(-FURTHEST, FURTHEST));
        self.strong = self.strong.clamp(0.0, 3.0);
        self.wide = self.wide.clamp(0.0, 1.0);
        self.soft = self.soft.clamp(0.0, 1.0);
        Some(self)
    }

    fn look(&self, place: impl Fn(V3) -> V3, size: f32) -> LookLight {
        let linear = self.color.map(|c| {
            let c = f32::from(c) / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        });
        let at = place(self.at);
        let aim = match self.kind {
            FigureLightKind::Spot => place([self.aim[0], self.aim[1], 0.0]),
            _ => place([0.0; 3]),
        };
        let edge = 0.08 + 1.0 * self.wide;
        LookLight {
            kind: match self.kind {
                FigureLightKind::Lamp => LightKind::Lamp,
                FigureLightKind::Spot => LightKind::Spot,
                FigureLightKind::Sun => LightKind::Sun,
            },
            at,
            way: unit(sub(aim, at)),
            color: scaled(linear, self.strong * GIVEN),
            reach: size * REACH,
            cone: [edge * (1.0 - self.soft * 0.95), edge],
        }
    }
}

impl Lights {
    /// One, as there was before there could be more: `light` round from the left to the right and
    /// up, each -1 to 1.
    pub(super) fn one([across, up]: [f32; 2]) -> Lights {
        let way = unit([across * 1.6, up * 1.4, (1.0 - 0.55 * across.abs()).max(0.2)]);
        Lights {
            lights: vec![Light::new(FigureLightKind::Sun, scaled(way, 0.62), WHITE, 1.0)],
            sky: 0.5,
            shadows: false,
        }
    }

    fn preset(key: &str) -> Option<Lights> {
        use FigureLightKind::{Lamp, Spot, Sun};
        let (sky, lights) = match key {
            "daylight" => (0.42, vec![Light::new(Sun, [-0.36, 0.40, 0.33], WHITE, 1.05)]),
            "three-point" => (
                0.2,
                vec![
                    Light::new(Lamp, [-0.55, 0.45, 0.60], [255, 241, 224], 1.1),
                    Light::new(Lamp, [0.65, 0.10, 0.55], [214, 228, 255], 0.38),
                    Light::new(Spot, [0.45, 0.60, -0.70], [255, 255, 255], 1.5),
                ],
            ),
            "side" => (0.12, vec![Light::new(Lamp, [-0.75, 0.15, 0.12], WHITE, 1.35)]),
            "rim" => (
                0.14,
                vec![
                    Light::new(Lamp, [-0.60, 0.40, -0.55], [255, 250, 240], 1.7),
                    Light::new(Lamp, [0.60, 0.25, -0.50], [225, 236, 255], 1.4),
                ],
            ),
            "stage" => (0.08, vec![Light::new(Spot, [0.10, 0.85, 0.55], [255, 246, 228], 1.9)]),
            "below" => (0.12, vec![Light::new(Lamp, [0.05, -0.70, 0.50], [255, 214, 170], 1.4)]),
            "sunset" => (
                0.22,
                vec![
                    Light::new(Sun, [-0.52, 0.12, 0.20], [255, 158, 84], 1.5),
                    Light::new(Lamp, [0.70, 0.30, 0.30], [112, 132, 255], 0.75),
                ],
            ),
            "neon" => (
                0.08,
                vec![
                    Light::new(Lamp, [-0.62, 0.10, 0.35], [255, 46, 170], 1.7),
                    Light::new(Lamp, [0.62, 0.20, 0.30], [32, 190, 255], 1.7),
                ],
            ),
            _ => return None,
        };
        Some(Lights { lights, sky, shadows: true })
    }

    /// Fit to use, whatever a file holds.
    pub(super) fn sound(&self) -> Lights {
        Lights {
            lights: self.lights.iter().filter_map(|l| l.sound()).take(MOST_FIGURE_LIGHTS).collect(),
            sky: if self.sky.is_finite() { self.sky.clamp(0.0, 1.0) } else { 0.5 },
            shadows: self.shadows,
        }
    }
}

impl Default for Lights {
    fn default() -> Lights {
        Lights::preset("daylight").unwrap_or_else(|| Lights::one([-0.42, 0.55]))
    }
}

pub(super) fn light_presets() -> Vec<FigurePreset> {
    let of = |k: &str| FigurePreset { key: k.to_owned(), label: preset_label(k).to_owned() };
    PRESETS.map(of).into()
}

pub(super) fn light_kinds() -> Vec<FigureLightChoice> {
    let of = |kind: FigureLightKind| FigureLightChoice { kind, label: kind.label().to_owned() };
    [FigureLightKind::Lamp, FigureLightKind::Spot, FigureLightKind::Sun].map(of).into()
}

impl Posing {
    /// A point by its place about the middle as it is seen (see [`Light::at`]), in the figure's
    /// space.
    fn stage(&self, p: V3) -> V3 {
        add(self.middle, rotate(self.seen.turn, scaled(p, self.size)))
    }

    /// Where a light's handle is on the canvas, and what a window's point is of the figure's sizes
    /// off the middle: one plane through it, however far before or behind it the light is.
    fn light_shown(&self, at: [f32; 2]) -> Vec2 {
        let k = self.seen.scale * self.size;
        Vec2::new(self.seen.at[0] + at[0] * k, self.seen.at[1] - at[1] * k)
    }

    fn light_there(&self, p: Vec2) -> [f32; 2] {
        let k = (self.seen.scale * self.size).max(1e-9);
        [(p.x - self.seen.at[0]) / k, (self.seen.at[1] - p.y) / k].map(|v| v.clamp(-FURTHEST, FURTHEST))
    }

    pub(super) fn look_lights(&self) -> (Vec<LookLight>, f32, bool) {
        let on = self.lights.lights.iter().filter(|l| l.on);
        let lights = on.map(|l| l.look(|p| self.stage(p), self.size)).collect();
        (lights, self.lights.sky * 2.0, self.lights.shadows)
    }

    /// A ball round all that may throw a shadow.
    pub(super) fn round(&self) -> (V3, f32) {
        let far = |at: V3| procraft_engine::figure::length(sub(at, self.middle)) + self.size * 0.35;
        let arms = self.arms_placed();
        let most = arms.iter().map(|(at, ..)| far(*at)).fold(self.size * 0.8, f32::max);
        (self.middle, most.min(self.size * 2.0))
    }

    pub(super) fn lights_shown(&self, on_screen: impl Fn(Vec2) -> Vec2) -> Vec<FigureLight> {
        let each = self.lights.lights.iter().enumerate();
        each.map(|(i, l)| {
            let at = on_screen(self.light_shown([l.at[0], l.at[1]]));
            let aim = (l.kind == FigureLightKind::Spot).then(|| on_screen(self.light_shown(l.aim)));
            let [r, g, b] = l.color.map(u32::from);
            FigureLight {
                kind: l.kind,
                on: l.on,
                label: format!("{} {}", l.kind.label(), i + 1),
                color: r << 16 | g << 8 | b,
                x: at.x,
                y: at.y,
                aim_x: aim.map(|p| p.x),
                aim_y: aim.map(|p| p.y),
            }
        })
        .collect()
    }

    pub(super) fn chosen_light(&self) -> Option<usize> {
        self.chosen_light.filter(|i| *i < self.lights.lights.len())
    }

    pub(super) fn light_room(&self) -> bool {
        self.lights.lights.len() < MOST_FIGURE_LIGHTS
    }

    pub(super) fn shadows(&self) -> bool {
        self.lights.shadows
    }

    pub(super) fn sky_slider(&self) -> FigureSlider {
        let label = crate::tr("Light all round").to_owned();
        FigureSlider { id: SKY, label, value: self.lights.sky, shown: percent(self.lights.sky) }
    }

    /// The chosen light's sliders.
    pub(super) fn light_sliders(&self) -> Vec<FigureSlider> {
        let Some(l) = self.chosen_light().and_then(|i| self.lights.lights.get(i)) else { return Vec::new() };
        let slider = |id, label: &str, value: f32, shown| FigureSlider {
            id,
            label: label.to_owned(),
            value: value.clamp(0.0, 1.0),
            shown,
        };
        let place = |v: f32| {
            let n = (v * 100.0).round() as i32;
            if n > 0 { format!("+{n}") } else { n.to_string() }
        };
        let [x, y, z] = l.at;
        let mut out = vec![slider(BRIGHT, crate::tr("Brightness"), (l.strong / 3.0).sqrt(), percent(l.strong))];
        if l.kind == FigureLightKind::Spot {
            out.push(slider(WIDE, crate::tr("Width of the cone"), l.wide, percent(l.wide)));
            out.push(slider(SOFT, crate::tr("Softness of its edge"), l.soft, percent(l.soft)));
        }
        for (id, label, v) in [
            (ACROSS, crate::tr("Left and right"), x),
            (UP, crate::tr("Height"), y),
            (AHEAD, crate::tr("Behind and in front"), z),
        ] {
            out.push(slider(id, label, (v + 1.0) / 2.0, place(v)));
        }
        out
    }

    /// Whether slider `id` is one of the lights'.
    pub(super) fn slide_light(&mut self, id: u32, v: f32) -> bool {
        if id == SKY {
            self.lights.sky = v;
            return true;
        }
        if !(ACROSS..=SOFT).contains(&id) {
            return false;
        }
        let Some(l) = self.chosen_light().and_then(|i| self.lights.lights.get_mut(i)) else { return true };
        match id {
            ACROSS => l.at[0] = v * 2.0 - 1.0,
            UP => l.at[1] = v * 2.0 - 1.0,
            AHEAD => l.at[2] = v * 2.0 - 1.0,
            BRIGHT => l.strong = v * v * 3.0,
            WIDE => l.wide = v,
            _ => l.soft = v,
        }
        true
    }

    pub(super) fn add_light(&mut self, kind: FigureLightKind) -> bool {
        if !self.light_room() {
            return false;
        }
        // each beside the ones there are
        const PLACES: [V3; MOST_FIGURE_LIGHTS] = [
            [-0.45, 0.45, 0.55],
            [0.50, 0.40, 0.50],
            [0.0, 0.65, 0.30],
            [-0.60, -0.10, 0.35],
            [0.60, -0.10, 0.35],
            [0.0, 0.50, -0.60],
        ];
        let free = PLACES
            .iter()
            .find(|p| self.lights.lights.iter().all(|l| (l.at[0] - p[0]).abs() + (l.at[1] - p[1]).abs() > 0.2));
        let at = free.copied().unwrap_or([0.2, 0.2, 0.6]);
        self.lights.lights.push(Light::new(kind, at, WHITE, if kind == FigureLightKind::Spot { 1.5 } else { 1.0 }));
        self.chosen_light = Some(self.lights.lights.len() - 1);
        true
    }

    pub(super) fn remove_light(&mut self) {
        if let Some(i) = self.chosen_light() {
            self.lights.lights.remove(i);
            self.chosen_light = self.lights.lights.len().checked_sub(1).map(|last| i.min(last));
        }
    }

    pub(super) fn with_light(&mut self, change: impl FnOnce(&mut Light)) {
        if let Some(l) = self.chosen_light().and_then(|i| self.lights.lights.get_mut(i)) {
            change(l);
        }
    }

    pub(super) fn switch_light(&mut self, light: u32, on: bool) {
        if let Some(l) = self.lights.lights.get_mut(light as usize) {
            l.on = on;
        }
    }

    pub(super) fn color_light(&mut self, color: u32) {
        let [_, r, g, b] = color.to_be_bytes();
        self.with_light(|l| l.color = [r, g, b]);
    }

    pub(super) fn make_light(&mut self, kind: FigureLightKind) {
        self.with_light(|l| l.kind = kind);
    }

    /// The chosen light's handle, or with `aim` what it is aimed at, brought to canvas point `p`.
    pub(super) fn move_light(&mut self, p: Vec2, aim: bool) {
        let [x, y] = self.light_there(p);
        self.with_light(|l| {
            if aim {
                l.aim = [x, y];
            } else {
                l.at = [x, y, l.at[2]];
            }
        });
    }

    pub(super) fn throw_shadows(&mut self, on: bool) {
        self.lights.shadows = on;
    }

    pub(super) fn light_as(&mut self, key: &str) {
        if let Some(lights) = Lights::preset(key) {
            self.lights = lights;
            self.chosen_light = Some(0);
        }
    }
}
