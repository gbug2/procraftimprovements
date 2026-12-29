//! The simple body made taller, wider, stronger, a man's or a woman's: every corner of the one body moved
//! from where it is at rest, and its joints with them, so any pose fits any body and a slider shows
//! as it is dragged (nothing is meshed again).

use super::{Figure, FigureKind, Joint, SkinVertex, SkinnedMesh, V3, add, cross, length, scaled, sub, unit};

/// What a body is before its sliders.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BodyType {
    /// The plain figure, neither.
    #[default]
    Simple,
    Man,
    Woman,
    /// The realistic ones, which have hands and a head of their own too.
    RealMan,
    RealWoman,
}

impl BodyType {
    pub fn real(self) -> bool {
        matches!(self, BodyType::RealMan | BodyType::RealWoman)
    }
}

/// How a realistic figure's skin is: in planes, for light to break over, or rounded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Surface {
    #[default]
    Planes,
    /// A head in planes on a rounded body.
    PlanarHead,
    Smooth,
}

/// What of a body a slider changes, in the order of [`BodyShape::changes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Height,
    Weight,
    Muscle,
    Shoulders,
    Chest,
    Waist,
    Belly,
    Hips,
    ArmLength,
    LegLength,
    Head,
    HandsAndFeet,
    // (the realistic bodies' own from here on)
    Breasts,
    Butt,
    Thighs,
    Calves,
    UpperArms,
    Forearms,
    Back,
    Neck,
    Hands,
    Feet,
    Face,
}

/// Where on a body some of its sliders are, to show them together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeGroup {
    Whole,
    Torso,
    Arms,
    Legs,
    Head,
}

impl Change {
    pub const ALL: [Change; 23] = [
        Change::Height,
        Change::Weight,
        Change::Muscle,
        Change::Shoulders,
        Change::Chest,
        Change::Waist,
        Change::Belly,
        Change::Hips,
        Change::ArmLength,
        Change::LegLength,
        Change::Head,
        Change::HandsAndFeet,
        Change::Breasts,
        Change::Butt,
        Change::Thighs,
        Change::Calves,
        Change::UpperArms,
        Change::Forearms,
        Change::Back,
        Change::Neck,
        Change::Hands,
        Change::Feet,
        Change::Face,
    ];

    /// The sliders `figure` on a body of `kind` has, as they are shown together.
    pub fn groups(figure: FigureKind, kind: BodyType) -> &'static [(ChangeGroup, &'static [Change])] {
        use Change::*;
        const WHOLE: (ChangeGroup, &[Change]) = (ChangeGroup::Whole, &[Height, Weight, Muscle]);
        const ARMS: (ChangeGroup, &[Change]) = (ChangeGroup::Arms, &[UpperArms, Forearms, Hands, ArmLength]);
        const LEGS: (ChangeGroup, &[Change]) = (ChangeGroup::Legs, &[Thighs, Calves, Feet, LegLength]);
        const TOP: (ChangeGroup, &[Change]) = (ChangeGroup::Head, &[Head, Face, Neck]);
        match (figure, kind) {
            (FigureKind::Body, BodyType::RealMan) => {
                const TORSO: &[Change] = &[Shoulders, Chest, Back, Waist, Belly, Hips, Butt];
                &[WHOLE, (ChangeGroup::Torso, TORSO), ARMS, LEGS, TOP]
            }
            (FigureKind::Body, BodyType::RealWoman) => {
                const TORSO: &[Change] = &[Shoulders, Chest, Breasts, Back, Waist, Belly, Hips, Butt];
                &[WHOLE, (ChangeGroup::Torso, TORSO), ARMS, LEGS, TOP]
            }
            (FigureKind::Body, _) => &[
                WHOLE,
                (ChangeGroup::Torso, &[Shoulders, Chest, Waist, Belly, Hips]),
                (ChangeGroup::Arms, &[ArmLength]),
                (ChangeGroup::Legs, &[LegLength]),
                (ChangeGroup::Head, &[Head, HandsAndFeet]),
            ],
            (_, BodyType::Simple | BodyType::Man | BodyType::Woman) => &[],
            (FigureKind::Hand { .. }, _) => &[(ChangeGroup::Whole, &[Weight, Muscle])],
            (FigureKind::Head, _) => &[(ChangeGroup::Head, &[Face, Weight, Muscle, Neck])],
        }
    }
}

/// How a body is built.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct BodyShape {
    pub kind: BodyType,
    /// Each [`Change`], from -1 (least) to 1 (most).
    pub changes: [f32; Change::ALL.len()],
    /// Only the realistic ones have a choice.
    pub surface: Surface,
}

impl BodyShape {
    pub fn change(&self, c: Change) -> f32 {
        self.changes.get(c as usize).copied().filter(|v| v.is_finite()).map_or(0.0, |v| v.clamp(-1.0, 1.0))
    }

    pub fn set(&mut self, c: Change, value: f32) {
        if let Some(v) = self.changes.get_mut(c as usize) {
            *v = if value.is_finite() { value.clamp(-1.0, 1.0) } else { 0.0 };
        }
    }

    fn build(&self) -> Build {
        let mut b = match self.kind {
            BodyType::Simple => PLAIN,
            BodyType::Man | BodyType::RealMan => MAN,
            BodyType::Woman | BodyType::RealWoman => WOMAN,
        };
        let of = |c| self.change(c);
        // less of something changes a body less than more of it
        let eased = |v: f32, less: f32| if v < 0.0 { v * less } else { v };

        let tall = of(Change::Height);
        b.tall *= 1.0 + 0.16 * tall;
        // (a taller person's head is smaller to their body)
        b.head *= 1.0 - 0.07 * tall;

        let fat = eased(of(Change::Weight), 0.75);
        for (part, by) in [
            (&mut b.waist, 0.26),
            (&mut b.waist_deep, 0.26),
            (&mut b.hips, 0.15),
            (&mut b.hips_deep, 0.18),
            (&mut b.ribs, 0.13),
            (&mut b.ribs_deep, 0.17),
            (&mut b.arm, 0.28),
            (&mut b.forearm, 0.18),
            (&mut b.wrist, 0.07),
            (&mut b.thigh, 0.24),
            (&mut b.calf, 0.18),
            (&mut b.ankle, 0.09),
            (&mut b.neck, 0.17),
            (&mut b.jaw, 0.11),
        ] {
            *part *= 1.0 + by * fat;
        }
        b.belly += 0.70 * fat.max(0.0);
        b.seat += 0.45 * fat;
        b.pecs += 0.35 * fat.max(0.0);

        let strong = eased(of(Change::Muscle), 0.55);
        for (part, by) in [
            (&mut b.shoulders, 0.07),
            (&mut b.ribs, 0.09),
            (&mut b.ribs_deep, 0.07),
            (&mut b.waist, -0.02),
            (&mut b.arm, 0.34),
            (&mut b.forearm, 0.24),
            (&mut b.wrist, 0.05),
            (&mut b.thigh, 0.16),
            (&mut b.calf, 0.19),
            (&mut b.neck, 0.19),
        ] {
            *part *= 1.0 + by * strong;
        }
        b.pecs += 0.85 * strong;
        b.seat += 0.20 * strong;

        b.shoulders *= 1.0 + 0.16 * of(Change::Shoulders);
        let chest = of(Change::Chest);
        if self.kind == BodyType::Woman {
            b.bust += if chest < 0.0 { 0.42 * chest } else { 0.75 * chest };
            b.ribs_deep *= 1.0 + 0.03 * chest;
        } else {
            b.pecs += 0.65 * chest;
            b.ribs *= 1.0 + 0.08 * chest;
            b.ribs_deep *= 1.0 + 0.14 * chest;
        }
        b.waist *= 1.0 + 0.20 * of(Change::Waist);
        b.waist_deep *= 1.0 + 0.14 * of(Change::Waist);
        b.belly += eased(of(Change::Belly), 0.25);
        let hips = of(Change::Hips);
        b.hips *= 1.0 + 0.17 * hips;
        b.hips_deep *= 1.0 + 0.07 * hips;
        b.seat += 0.55 * hips;
        b.thigh *= 1.0 + 0.09 * hips;
        b.arm_long *= 1.0 + 0.16 * of(Change::ArmLength);
        b.leg_long *= 1.0 + 0.16 * of(Change::LegLength);
        b.head *= 1.0 + 0.22 * of(Change::Head);
        let ends = of(Change::HandsAndFeet);
        b.hand *= 1.0 + 0.22 * ends;
        b.foot *= 1.0 + 0.20 * ends;
        b
    }
}

/// How much of the plain body's each measure is; the last ones how full, the plain body's 0.
#[derive(Clone, Copy, Debug)]
struct Build {
    tall: f32,
    head: f32,
    jaw: f32,
    neck: f32,
    shoulders: f32,
    ribs: f32,
    ribs_deep: f32,
    waist: f32,
    waist_deep: f32,
    hips: f32,
    hips_deep: f32,
    arm: f32,
    forearm: f32,
    wrist: f32,
    arm_long: f32,
    hand: f32,
    thigh: f32,
    calf: f32,
    ankle: f32,
    leg_long: f32,
    foot: f32,
    pecs: f32,
    bust: f32,
    belly: f32,
    seat: f32,
}

const PLAIN: Build = Build {
    tall: 1.0,
    head: 1.0,
    jaw: 1.0,
    neck: 1.0,
    shoulders: 1.0,
    ribs: 1.0,
    ribs_deep: 1.0,
    waist: 1.0,
    waist_deep: 1.0,
    hips: 1.0,
    hips_deep: 1.0,
    arm: 1.0,
    forearm: 1.0,
    wrist: 1.0,
    arm_long: 1.0,
    hand: 1.0,
    thigh: 1.0,
    calf: 1.0,
    ankle: 1.0,
    leg_long: 1.0,
    foot: 1.0,
    pecs: 0.0,
    bust: 0.0,
    belly: 0.0,
    seat: 0.0,
};

const MAN: Build = Build {
    tall: 1.03,
    jaw: 1.05,
    neck: 1.12,
    shoulders: 1.09,
    ribs: 1.08,
    ribs_deep: 1.08,
    waist: 1.05,
    waist_deep: 1.06,
    hips: 0.97,
    arm: 1.15,
    forearm: 1.12,
    wrist: 1.08,
    hand: 1.06,
    thigh: 1.03,
    calf: 1.06,
    ankle: 1.05,
    foot: 1.05,
    pecs: 0.45,
    ..PLAIN
};

const WOMAN: Build = Build {
    tall: 0.95,
    head: 0.99,
    jaw: 0.92,
    neck: 0.82,
    shoulders: 0.89,
    ribs: 0.88,
    ribs_deep: 0.90,
    waist: 0.86,
    waist_deep: 0.90,
    hips: 1.06,
    hips_deep: 1.02,
    arm: 0.82,
    forearm: 0.83,
    wrist: 0.84,
    hand: 0.91,
    thigh: 1.02,
    calf: 0.93,
    ankle: 0.86,
    leg_long: 1.01,
    foot: 0.90,
    bust: 0.50,
    seat: 0.45,
    ..PLAIN
};

/// Where the plain body's joints are at rest (metres; see `build.rs`).
const HIPS_Y: f32 = 0.960;
const HEAD: V3 = [0.0, 1.585, -0.012];
const SHOULDER: V3 = [0.175, 1.390, -0.008];
const WRIST_X: f32 = 0.710;
const ELBOW: f32 = 0.280;
const HIP: V3 = [0.088, 0.915, 0.0];
const KNEE: f32 = 0.425;
const ANKLE: V3 = [0.088, 0.082, -0.006];

/// Which way of moving a joint's corners go by.
#[derive(Clone, Copy, PartialEq)]
enum Region {
    Trunk,
    Head,
    Collar,
    Arm,
    Hand,
    Leg,
    Foot,
}

fn region(j: &Joint) -> Region {
    match j.key {
        "hips" | "waist" | "chest" | "neck" => Region::Trunk,
        "head" | "jaw" | "eye" => Region::Head,
        "shoulder" => Region::Collar,
        "upper-arm" | "forearm" => Region::Arm,
        "thigh" | "shin" => Region::Leg,
        "foot" | "toes" => Region::Foot,
        _ => Region::Hand,
    }
}

/// `keys` (each a place and a value there, in order) at `at`, eased from each to the next.
fn along<const N: usize>(keys: [(f32, f32); N], at: f32) -> f32 {
    let mut before = keys[0];
    for key in keys {
        if at < key.0 {
            let t = ((at - before.0) / (key.0 - before.0).max(1e-6)).clamp(0.0, 1.0);
            return before.1 + (key.1 - before.1) * t * t * (3.0 - 2.0 * t);
        }
        before = key;
    }
    before.1
}

fn eased(from: f32, to: f32, at: f32) -> f32 {
    along([(from, 0.0), (to, 1.0)], at)
}

/// A dome over the middle of an oval, nothing past it: `x` and `y` in halves of it.
fn dome(x: f32, y: f32) -> f32 {
    let left = 1.0 - x * x - y * y;
    if left > 0.0 { left * left.sqrt() } else { 0.0 }
}

impl Build {
    /// The part of an arm's or a leg's girth a joint keeps.
    fn joint(a: f32) -> f32 {
        1.0 + (a - 1.0) * 0.55
    }

    /// How high the hips are, so that the feet stand where they stood.
    fn hips_at(&self) -> f32 {
        (HIPS_Y - HIP[1]) + (HIP[1] - ANKLE[1]) * self.leg_long + ANKLE[1] * self.foot
    }

    /// Where a point of the plain body at rest goes, on what moves as `region` does.
    fn moved(&self, region: Region, p: V3) -> V3 {
        // (the right as the left, turned over)
        let side = if p[0] < 0.0 { -1.0 } else { 1.0 };
        let q = [p[0].abs(), p[1], p[2]];
        let up = self.hips_at() - HIPS_Y;
        let out = match region {
            Region::Trunk => self.trunk(q, up),
            Region::Head => {
                let d = sub(q, HEAD);
                // a wide jaw, not a wide skull
                let jaw = 1.0 + (self.jaw - 1.0) * (1.0 - eased(-0.02, 0.07, d[1]));
                add(self.trunk(HEAD, up), scaled([d[0] * jaw, d[1], d[2]], self.head))
            }
            Region::Collar => {
                let thick = 1.0 + (self.arm - 1.0) * 0.6;
                [
                    q[0] * self.shoulders,
                    SHOULDER[1] + up + (q[1] - SHOULDER[1]) * thick,
                    SHOULDER[2] + (q[2] - SHOULDER[2]) * thick,
                ]
            }
            Region::Arm => {
                let d = q[0] - SHOULDER[0];
                let thick = along(
                    [
                        (-0.05, self.arm),
                        (0.16, self.arm),
                        (ELBOW, Build::joint(self.forearm)),
                        (ELBOW + 0.075, self.forearm),
                        (ELBOW + 0.235, self.wrist),
                    ],
                    d,
                );
                // (a thick arm hangs from its shoulder, not up beside the neck)
                let down = (thick - 1.0).max(0.0) * 0.030 * (1.0 - eased(0.04, 0.24, d));
                let d = if d > 0.0 { d * self.arm_long } else { d };
                [
                    SHOULDER[0] * self.shoulders + d,
                    SHOULDER[1] + up + (q[1] - SHOULDER[1]) * thick - down,
                    SHOULDER[2] + (q[2] - SHOULDER[2]) * thick,
                ]
            }
            Region::Hand => {
                let wrist = SHOULDER[0] * self.shoulders + (WRIST_X - SHOULDER[0]) * self.arm_long;
                [
                    wrist + (q[0] - WRIST_X) * self.hand,
                    SHOULDER[1] + up + (q[1] - SHOULDER[1]) * self.hand,
                    SHOULDER[2] + (q[2] - SHOULDER[2]) * self.hand,
                ]
            }
            Region::Leg => {
                let d = HIP[1] - q[1];
                let thick = along(
                    [
                        (0.18, self.thigh),
                        (KNEE, Build::joint(self.calf)),
                        (KNEE + 0.13, self.calf),
                        (KNEE + 0.35, self.ankle),
                    ],
                    d,
                );
                let d = if d > 0.0 { d * self.leg_long } else { d };
                [self.leg_across() + (q[0] - HIP[0]) * thick, HIP[1] + up - d, q[2] * thick]
            }
            Region::Foot => {
                let d = scaled(sub(q, ANKLE), self.foot);
                add([self.leg_across(), HIP[1] + up - (HIP[1] - ANKLE[1]) * self.leg_long, ANKLE[2] * self.ankle], d)
            }
        };
        [out[0] * side * self.tall, out[1] * self.tall, out[2] * self.tall]
    }

    /// How far off the middle a leg stands.
    fn leg_across(&self) -> f32 {
        // (thick thighs a little further, so they don't run into each other)
        HIP[0] * (1.0 + (self.hips - 1.0) * 0.8) + (self.thigh - 1.0).max(0.0) * 0.045
    }

    fn trunk(&self, q: V3, up: f32) -> V3 {
        let y = q[1];
        let wide = along(
            [
                (0.91, self.hips),
                (1.12, self.waist),
                (1.27, self.ribs),
                (1.39, self.shoulders),
                (1.455, 1.0 + (self.neck - 1.0) * 0.8),
                (1.49, self.neck),
                (1.575, 1.0 + (self.neck - 1.0) * 0.25),
            ],
            y,
        );
        let deep = along(
            [
                (0.91, self.hips_deep),
                (1.12, self.waist_deep),
                (1.27, self.ribs_deep),
                (1.39, self.ribs_deep),
                (1.49, self.neck),
                (1.575, 1.0 + (self.neck - 1.0) * 0.25),
            ],
            y,
        );
        let mut x = q[0] * wide;
        let mut z = q[2] * deep;
        // what stands out ahead, and behind, of its own
        let ahead = eased(-0.005, 0.055, q[2]);
        if ahead > 0.0 {
            let pec = dome((q[0] - 0.068) / 0.092, (y - 1.332) / if y > 1.332 { 0.080 } else { 0.058 });
            let bust = {
                let r = 0.066 + 0.016 * self.bust;
                let from = 1.302;
                dome((q[0] - 0.064) / r, (y - from) / if y > from { r * 1.45 } else { r * 0.92 })
            };
            let belly = dome(q[0] / 0.210, (y - 1.065) / if y > 1.065 { 0.240 } else { 0.200 });
            z += ahead * (0.017 * self.pecs * pec + 0.095 * self.bust.max(0.0) * bust + 0.095 * self.belly * belly);
            x += ahead
                * 0.010
                * self.bust.max(0.0)
                * bust
                * (q[0] - 0.030).signum()
                * eased(0.0, 0.05, (q[0] - 0.030).abs());
        }
        // a belly goes round the sides too
        x *= 1.0 + 0.16 * self.belly * dome(0.0, (y - 1.060) / 0.170);
        let behind = eased(0.0, 0.060, -q[2]);
        if behind > 0.0 {
            z -= behind * 0.036 * self.seat * dome((q[0] - 0.066) / 0.110, (y - 0.905) / 0.120);
        }
        [x, y + up, z]
    }
}

/// `plain`'s joints on a body of `shape`.
pub(super) fn joints(plain: &Figure, shape: &BodyShape) -> Vec<Joint> {
    let build = shape.build();
    let rest = plain.placed(&plain.rest());
    let moved: Vec<V3> = plain.joints.iter().zip(&rest).map(|(j, p)| build.moved(region(j), p.at)).collect();
    let of = |i: usize| moved.get(i).copied().unwrap_or_default();
    let on = plain.joints.iter().enumerate();
    on.map(|(i, j)| Joint { at: j.parent.map_or(of(i), |p| sub(of(i), of(p))), ..j.clone() }).collect()
}

/// `mesh`, which is `plain`'s, on a body of `shape`.
pub(super) fn mesh(plain: &Figure, mesh: &SkinnedMesh, shape: &BodyShape) -> SkinnedMesh {
    let build = shape.build();
    let regions: Vec<Region> = plain.joints.iter().map(region).collect();
    let region = |i: u16| regions.get(usize::from(i)).copied().unwrap_or(Region::Trunk);
    let moved = |v: &SkinVertex| {
        let [a, b] = v.joints.map(region);
        let on = build.moved(a, v.position);
        if a == b || v.weight == 0.0 {
            return on;
        }
        add(scaled(on, 1.0 - v.weight), scaled(build.moved(b, v.position), v.weight))
    };
    // the corners moved a share on each of a few threads
    let mut places = vec![[0.0f32; 3]; mesh.vertices.len()];
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    let share = mesh.vertices.len().div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for (out, vs) in places.chunks_mut(share).zip(mesh.vertices.chunks(share)) {
            s.spawn(move || out.iter_mut().zip(vs).for_each(|(o, v)| *o = moved(v)));
        }
    });
    // the way each faces turned by as much as the triangles round it have
    // (and how large those are at rest; a hand or a foot is only sized, which turns nothing)
    let mut turned = vec![([0.0f32; 3], 0.0f32); mesh.vertices.len()];
    let sized: Vec<bool> = mesh
        .vertices
        .iter()
        .map(|v| v.joints.iter().all(|j| matches!(region(*j), Region::Hand | Region::Foot)))
        .collect();
    for t in &mesh.triangles {
        if t.iter().all(|i| sized.get(*i as usize) == Some(&true)) {
            continue;
        }
        let was = t.map(|i| mesh.vertices.get(i as usize).map_or([0.0; 3], |v| v.position));
        let now = t.map(|i| places.get(i as usize).copied().unwrap_or_default());
        let facing = |[a, b, c]: [V3; 3]| cross(sub(b, a), sub(c, a));
        let (was, now) = (facing(was), facing(now));
        let (long, new) = (length(was), length(now));
        if long < 1e-12 || new < 1e-12 {
            continue;
        }
        let by = sub(scaled(now, long / new), was);
        for i in t {
            if let Some((n, size)) = turned.get_mut(*i as usize) {
                *n = add(*n, by);
                *size += long;
            }
        }
    }
    let vertices = mesh.vertices.iter().zip(places).zip(turned);
    SkinnedMesh {
        vertices: vertices
            .map(|((v, position), (by, size))| SkinVertex {
                position,
                normal: unit(add(v.normal, scaled(by, 1.0 / size.max(1e-12)))),
                ..*v
            })
            .collect(),
        triangles: mesh.triangles.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Placed, Pose};
    use super::*;

    fn all() -> Vec<BodyShape> {
        let mut out = Vec::new();
        for kind in [BodyType::Simple, BodyType::Man, BodyType::Woman] {
            out.push(BodyShape { kind, ..Default::default() });
            for changes in [[1.0; 23], [-1.0; 23]] {
                out.push(BodyShape { kind, changes, ..Default::default() });
            }
        }
        out
    }

    #[test]
    fn the_plain_shape_is_the_plain_body() {
        let f = Figure::of(FigureKind::Body);
        let same = f.shaped(&BodyShape::default());
        for (a, b) in f.joints.iter().zip(&same.joints) {
            assert!(length(sub(a.at, b.at)) < 1e-5, "{} {:?} {:?}", a.key, a.at, b.at);
        }
        for (a, b) in f.mesh().vertices.iter().zip(&same.mesh().vertices) {
            assert!(length(sub(a.position, b.position)) < 1e-5);
            assert!(length(sub(a.normal, b.normal)) < 1e-3);
        }
    }

    #[test]
    fn every_body_stands_on_the_ground_the_same_on_both_sides() {
        let f = Figure::of(FigureKind::Body);
        for shape in all() {
            let body = f.shaped(&shape);
            let start = std::time::Instant::now();
            let mesh = body.mesh();
            println!("{shape:?}: {:?}", start.elapsed());
            let least = mesh.vertices.iter().map(|v| v.position[1]).fold(f32::MAX, f32::min);
            assert!((-0.01..0.02).contains(&least), "{shape:?} stands at {least}");
            for v in &mesh.vertices {
                assert!(v.position.iter().all(|c| c.is_finite()) && (length(v.normal) - 1.0).abs() < 1e-3);
            }
            let rest = body.placed(&body.rest());
            for (i, j) in body.joints.iter().enumerate() {
                if let Some(o) = body.joint(j.key, -j.side) {
                    let (a, b) = (rest[i].at, rest[o].at);
                    assert!(length(sub(a, [-b[0], b[1], b[2]])) < 1e-4, "{shape:?} {}", j.key);
                }
            }
        }
    }

    #[test]
    fn every_slider_changes_the_body_it_says() {
        let f = Figure::of(FigureKind::Body);
        let measure = |shape: &BodyShape, near: V3| {
            let mesh = f.shaped(shape).mesh();
            let plain = f.mesh();
            let at = (0..plain.vertices.len()).min_by(|a, b| {
                let d = |i: usize| length(sub(plain.vertices[i].position, near));
                d(*a).total_cmp(&d(*b))
            });
            mesh.vertices[at.unwrap()].position
        };
        for kind in [BodyType::Simple, BodyType::Man, BodyType::Woman] {
            for (c, near, axis) in [
                (Change::Height, [0.0, 1.74, 0.0], 1),
                (Change::Weight, [0.119, 1.08, 0.0], 0),
                (Change::Muscle, [0.33, 1.39, 0.04], 2),
                (Change::Shoulders, [0.20, 1.44, 0.0], 0),
                (Change::Chest, [0.066, 1.30, 0.09], 2),
                (Change::Waist, [0.119, 1.08, 0.0], 0),
                (Change::Belly, [0.0, 1.06, 0.09], 2),
                (Change::Hips, [0.15, 0.95, 0.0], 0),
                (Change::ArmLength, [0.89, 1.39, 0.0], 0),
                (Change::LegLength, [0.0, 1.74, 0.0], 1),
                (Change::Head, [0.0, 1.74, 0.0], 1),
                (Change::HandsAndFeet, [0.89, 1.39, 0.0], 0),
            ] {
                let mut less = BodyShape { kind, ..Default::default() };
                let mut more = less;
                less.set(c, -1.0);
                more.set(c, 1.0);
                let (a, b) = (measure(&less, near)[axis], measure(&more, near)[axis]);
                assert!(b - a > 0.008, "{kind:?} {c:?}: {a} to {b}");
            }
        }
    }

    #[test]
    fn a_shaped_body_is_touched_where_it_shows() {
        let f = Figure::of(FigureKind::Body);
        let shape = BodyShape { kind: BodyType::Woman, changes: [0.6; 23], ..Default::default() };
        let body = f.shaped(&shape);
        let pose: Pose = body.preset("sitting").unwrap();
        let placed: Vec<Placed> = body.placed(&pose);
        for (key, side) in [("shin", 1), ("upper-arm", -1), ("head", 0)] {
            let i = body.joint(key, side).unwrap();
            let end = body.joints.iter().position(|j| j.parent == Some(i)).unwrap();
            let mut at = scaled(add(placed[i].at, placed[end].at), 0.5);
            if key == "head" {
                at = placed[i].point([0.0, 0.08, 0.0]);
            }
            let held = body.touched(&pose, [at[0], at[1], 4.0], [0.0, 0.0, -1.0], 0.0).expect(key);
            let on = placed[held.joint].point(held.local);
            assert!((on[0] - at[0]).abs() < 1e-3 && (on[1] - at[1]).abs() < 1e-3);
        }
        assert!(body.touched(&pose, [3.0, 3.0, 4.0], [0.0, 0.0, -1.0], 0.02).is_none());
    }
}
