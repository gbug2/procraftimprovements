//! Things for a figure to hold, or to lie in a drawing by themselves: weapons, simple enough to draw
//! from and told at a glance by their outline. Original work, put together here in code from rods,
//! slabs and blades.
//!
//! Each is as a left hand holds it: its grip about the origin and along z, z toward the thumb, x
//! ahead (the way the arm points) and y out of the back of the hand; metres. A right hand's is its
//! mirror, x turned over.

use std::ops::Range;
use std::sync::{Arc, OnceLock};

use super::{V3, add, cross, dot, length, pierced, scaled, sub, unit};

/// A weapon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weapon {
    Knife,
    Dagger,
    Sword,
    Katana,
    Axe,
    BattleAxe,
    Hammer,
    Mace,
    Bat,
    Spear,
    Staff,
    Bow,
    Shield,
    Pistol,
    Revolver,
    Shotgun,
    Rifle,
    AssaultRifle,
}

/// What a part of one is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stuff {
    Steel,
    Dark,
    Wood,
    Leather,
    Cord,
}

impl Stuff {
    const ALL: [Stuff; 5] = [Stuff::Steel, Stuff::Dark, Stuff::Wood, Stuff::Leather, Stuff::Cord];

    /// Its colour (sRGB), and how much it shines.
    fn look(self) -> [f32; 4] {
        match self {
            Stuff::Steel => [0.66, 0.68, 0.71, 3.0],
            Stuff::Dark => [0.27, 0.28, 0.31, 1.6],
            Stuff::Wood => [0.56, 0.40, 0.27, 0.8],
            Stuff::Leather => [0.36, 0.26, 0.20, 0.5],
            Stuff::Cord => [0.82, 0.79, 0.72, 0.3],
        }
    }
}

/// A weapon's mesh.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PropMesh {
    /// Each corner's place and which way it faces.
    pub vertices: Vec<(V3, V3)>,
    pub triangles: Vec<[u32; 3]>,
    /// Runs of the triangles, and the colour (sRGB) and shine of each.
    pub runs: Vec<(Range<u32>, [f32; 4])>,
    /// The lines it lies along, for a finger that only nearly touches it.
    lines: Vec<(V3, V3)>,
}

/// Where a line of sight met a weapon, or how near it came.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Met {
    /// How far along the line.
    pub at: f32,
    pub hit: bool,
    /// How far off it passed over how far along.
    pub miss: f32,
}

impl PropMesh {
    /// The box round it.
    pub fn bounds(&self) -> (V3, V3) {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for (p, _) in &self.vertices {
            for ((l, h), v) in lo.iter_mut().zip(hi.iter_mut()).zip(p) {
                *l = l.min(*v);
                *h = h.max(*v);
            }
        }
        if lo[0] > hi[0] { ([0.0; 3], [0.0; 3]) } else { (lo, hi) }
    }

    /// The line from `from` along `along` (a unit vector) against it.
    pub fn met(&self, from: V3, along: V3) -> Met {
        let place = |i: u32| self.vertices.get(i as usize).map_or([0.0; 3], |v| v.0);
        let mut nearest = f32::MAX;
        for t in &self.triangles {
            if let Some(at) = pierced(from, along, t.map(place)) {
                nearest = nearest.min(at);
            }
        }
        if nearest < f32::MAX {
            return Met { at: nearest, hit: true, miss: 0.0 };
        }
        let mut best = Met { at: 0.0, hit: false, miss: f32::MAX };
        for &(a, b) in &self.lines {
            for k in 0..=32u8 {
                let p = add(a, scaled(sub(b, a), f32::from(k) / 32.0));
                let at = dot(sub(p, from), along);
                let miss = length(sub(add(from, scaled(along, at)), p)) / at.max(1e-6);
                if at > 0.0 && miss < best.miss {
                    best = Met { at, hit: false, miss };
                }
            }
        }
        best
    }
}

/// A weapon as it is put together: each piece's corners with what it is made of.
#[derive(Default)]
struct Making {
    vertices: Vec<(V3, V3)>,
    triangles: Vec<(Stuff, [u32; 3])>,
    lines: Vec<(V3, V3)>,
}

/// The middle of `ring`.
fn middle(ring: &[V3]) -> V3 {
    scaled(ring.iter().fold([0.0; 3], |a, p| add(a, *p)), 1.0 / ring.len().max(1) as f32)
}

/// A place on the plane a weapon lies flat in.
fn on(x: f32, z: f32) -> V3 {
    [x, 0.0, z]
}

impl Making {
    /// The skin over `rings` (each as many corners, in turn) and its two ends; `round`: its sides
    /// shaded as one curved surface.
    fn loft(&mut self, stuff: Stuff, rings: &[Vec<V3>], round: bool) {
        for pair in rings.windows(2) {
            let [a, b] = pair else { continue };
            let n = a.len();
            let axis = scaled(add(middle(a), middle(b)), 0.5);
            // each side's own way out
            let facing: Vec<V3> = (0..n)
                .map(|i| {
                    let j = (i + 1) % n;
                    let (Some(p), Some(q), Some(r), Some(s)) = (a.get(i), a.get(j), b.get(j), b.get(i)) else {
                        return [0.0; 3];
                    };
                    let f = unit(cross(sub(*r, *p), sub(*s, *q)));
                    let out = sub(scaled(add(add(*p, *q), add(*r, *s)), 0.25), axis);
                    if dot(f, out) < 0.0 { scaled(f, -1.0) } else { f }
                })
                .collect();
            let way = |i: usize| facing.get(i % n).copied().unwrap_or_default();
            for i in 0..n {
                let j = (i + 1) % n;
                let (Some(&p), Some(&q), Some(&r), Some(&s)) = (a.get(i), a.get(j), b.get(j), b.get(i)) else {
                    continue;
                };
                let (own, next) = if round {
                    (unit(add(way(i + n - 1), way(i))), unit(add(way(i), way(i + 1))))
                } else {
                    (way(i), way(i))
                };
                let first = self.vertices.len() as u32;
                self.vertices.extend([(p, own), (q, next), (r, next), (s, own)]);
                self.triangles.push((stuff, [first, first + 1, first + 2]));
                self.triangles.push((stuff, [first, first + 2, first + 3]));
            }
        }
        if let (Some(a), Some(b)) = (rings.first(), rings.last()) {
            let along = unit(sub(middle(b), middle(a)));
            for (ring, facing) in [(a, scaled(along, -1.0)), (b, along)] {
                let first = self.vertices.len() as u32;
                self.vertices.push((middle(ring), facing));
                self.vertices.extend(ring.iter().map(|p| (*p, facing)));
                let n = ring.len() as u32;
                self.triangles.extend((0..n).map(|i| (stuff, [first, first + 1 + i, first + 1 + (i + 1) % n])));
            }
        }
    }

    /// Round about the line through `points`, as thick at each as given with it.
    fn round(&mut self, stuff: Stuff, points: &[(V3, f32)], sides: u8) {
        // (rings at one height, as a rim's edge has, lie across the whole)
        let whole = points.first().zip(points.last()).map_or([0.0; 3], |(a, b)| sub(b.0, a.0));
        let across = if unit(whole)[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] };
        let ring = |k: usize, at: V3, thick: f32| {
            let of = |k: usize| points.get(k).map_or(at, |p| p.0);
            let along = sub(of(k + 1), of(k.saturating_sub(1)));
            let along = unit(if length(along) > 1e-6 { along } else { whole });
            let u = unit(cross(along, across));
            let v = cross(along, u);
            (0..sides)
                .map(|i| {
                    let (s, c) = (f32::from(i) * std::f32::consts::TAU / f32::from(sides)).sin_cos();
                    add(at, add(scaled(u, c * thick), scaled(v, s * thick)))
                })
                .collect()
        };
        let rings: Vec<Vec<V3>> = points.iter().enumerate().map(|(k, (at, thick))| ring(k, *at, *thick)).collect();
        self.loft(stuff, &rings, true);
    }

    fn rod(&mut self, stuff: Stuff, from: V3, to: V3, thick: f32) {
        self.round(stuff, &[(from, thick), (to, thick)], 16);
    }

    fn ball(&mut self, stuff: Stuff, at: V3, radius: f32) {
        let turns = (0..=8u8).map(|k| {
            let (s, c) = (f32::from(k) * std::f32::consts::PI / 8.0).sin_cos();
            (add(at, [0.0, 0.0, -c * radius]), (s * radius).max(1e-5))
        });
        self.round(stuff, &turns.collect::<Vec<_>>(), 16);
    }

    /// A square-edged beam in the flat plane, `wide` at each end across it there (half), `deep`
    /// through (half).
    fn beam(&mut self, stuff: Stuff, from: V3, to: V3, wide: [f32; 2], deep: f32) {
        let along = unit(sub(to, from));
        let across = [along[2], 0.0, -along[0]];
        let ring = |at: V3, w: f32| {
            [(1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (-1.0, 1.0)]
                .map(|(a, b): (f32, f32)| add(at, add(scaled(across, a * w), [0.0, b * deep, 0.0])))
                .to_vec()
        };
        self.loft(stuff, &[ring(from, wide[0]), ring(to, wide[1])], false);
    }

    /// A slab lying along x: at each x, from which z to which, and how deep (half).
    fn slab(&mut self, stuff: Stuff, rows: &[(f32, [f32; 2], f32)]) {
        let ring = |&(x, [lo, hi], deep): &(f32, [f32; 2], f32)| {
            vec![[x, deep, lo], [x, deep, hi], [x, -deep, hi], [x, -deep, lo]]
        };
        self.loft(stuff, &rows.iter().map(ring).collect::<Vec<_>>(), false);
    }

    /// A blade standing along z: at each z, its back and its front, and how thick it is (half).
    /// With `both`, sharp both ways and thickest between; else only ahead.
    fn blade(&mut self, rows: &[(f32, [f32; 2], f32)], both: bool) {
        let ring = |&(z, [back, front], deep): &(f32, [f32; 2], f32)| {
            let mid = back + (front - back) * if both { 0.5 } else { 0.45 };
            if both {
                vec![[back, 0.0, z], [mid, deep, z], [front, 0.0, z], [mid, -deep, z]]
            } else {
                vec![[back, deep, z], [mid, deep, z], [front, 0.0, z], [mid, -deep, z], [back, -deep, z]]
            }
        };
        self.loft(Stuff::Steel, &rows.iter().map(ring).collect::<Vec<_>>(), false);
        if let (Some(a), Some(b)) = (rows.first(), rows.last()) {
            self.lines.push((on((a.1[0] + a.1[1]) / 2.0, a.0), on((b.1[0] + b.1[1]) / 2.0, b.0)));
        }
    }

    /// The guard round a gun's trigger, and the trigger, below `z` from `x` on.
    fn trigger(&mut self, x: f32, z: f32) {
        let r = 0.0032;
        let round = [(0.0, 0.0), (0.004, -0.019), (0.014, -0.027), (0.030, -0.027), (0.041, -0.018), (0.045, 0.0)];
        self.round(Stuff::Dark, &round.map(|(dx, dz)| (on(x + dx, z + dz), r)), 8);
        self.round(Stuff::Dark, &[(on(x + 0.022, z), 0.003), (on(x + 0.017, z - 0.018), 0.0022)], 8);
    }

    /// A line of it for a near miss to be told by.
    fn line(&mut self, from: V3, to: V3) {
        self.lines.push((from, to));
    }

    fn done(self) -> PropMesh {
        let mut out = PropMesh { vertices: self.vertices, lines: self.lines, ..PropMesh::default() };
        for stuff in Stuff::ALL {
            let first = out.triangles.len() as u32;
            out.triangles.extend(self.triangles.iter().filter(|(s, _)| *s == stuff).map(|(_, t)| *t));
            let end = out.triangles.len() as u32;
            if end > first {
                out.runs.push((first..end, stuff.look()));
            }
        }
        out
    }
}

/// Where a hand's grip is, in the hand's own space (the left's).
pub(super) const GRIP: V3 = [0.079, -0.032, -0.002];

/// The fingers closed round a grip, in degrees.
const CLOSED: &[(&str, [f32; 3])] = &[
    ("index 1", [58.0, 0.0, 0.0]),
    ("index 2", [78.0, 0.0, 0.0]),
    ("index 3", [44.0, 0.0, 0.0]),
    ("middle 1", [60.0, 0.0, 0.0]),
    ("middle 2", [80.0, 0.0, 0.0]),
    ("middle 3", [46.0, 0.0, 0.0]),
    ("ring 1", [62.0, 0.0, 0.0]),
    ("ring 2", [80.0, 0.0, 0.0]),
    ("ring 3", [46.0, 0.0, 0.0]),
    ("little 1", [64.0, 0.0, 0.0]),
    ("little 2", [78.0, 0.0, 0.0]),
    ("little 3", [44.0, 0.0, 0.0]),
    ("thumb 1", [40.0, 14.0, 0.0]),
    ("thumb 2", [26.0, 0.0, 0.0]),
    ("thumb 3", [34.0, 0.0, 0.0]),
];

/// The same with a finger on a trigger.
const ON_A_TRIGGER: &[(&str, [f32; 3])] =
    &[("index 1", [34.0, 6.0, 0.0]), ("index 2", [42.0, 0.0, 0.0]), ("index 3", [26.0, 0.0, 0.0])];

impl Weapon {
    pub const ALL: [Weapon; 18] = [
        Weapon::Knife,
        Weapon::Dagger,
        Weapon::Sword,
        Weapon::Katana,
        Weapon::Axe,
        Weapon::BattleAxe,
        Weapon::Hammer,
        Weapon::Mace,
        Weapon::Bat,
        Weapon::Spear,
        Weapon::Staff,
        Weapon::Bow,
        Weapon::Shield,
        Weapon::Pistol,
        Weapon::Revolver,
        Weapon::Shotgun,
        Weapon::Rifle,
        Weapon::AssaultRifle,
    ];

    /// What it is kept as.
    pub fn key(self) -> &'static str {
        match self {
            Weapon::Knife => "knife",
            Weapon::Dagger => "dagger",
            Weapon::Sword => "sword",
            Weapon::Katana => "katana",
            Weapon::Axe => "axe",
            Weapon::BattleAxe => "battle-axe",
            Weapon::Hammer => "hammer",
            Weapon::Mace => "mace",
            Weapon::Bat => "bat",
            Weapon::Spear => "spear",
            Weapon::Staff => "staff",
            Weapon::Bow => "bow",
            Weapon::Shield => "shield",
            Weapon::Pistol => "pistol",
            Weapon::Revolver => "revolver",
            Weapon::Shotgun => "shotgun",
            Weapon::Rifle => "rifle",
            Weapon::AssaultRifle => "assault-rifle",
        }
    }

    pub fn of(key: &str) -> Option<Weapon> {
        Weapon::ALL.into_iter().find(|w| w.key() == key)
    }

    /// Whether its front is out from the back of the hand (whichever hand holds it).
    pub fn faces_out(self) -> bool {
        self == Weapon::Shield
    }

    /// How a hand's fingers close on it: each joint's angles in degrees, the later of two holding.
    pub(super) fn grip(self) -> impl Iterator<Item = &'static (&'static str, [f32; 3])> {
        let gun =
            matches!(self, Weapon::Pistol | Weapon::Revolver | Weapon::Shotgun | Weapon::Rifle | Weapon::AssaultRifle);
        CLOSED.iter().chain(if gun { ON_A_TRIGGER } else { &[] })
    }

    /// Its mesh, made once and kept.
    pub fn mesh(self) -> Arc<PropMesh> {
        static MADE: [OnceLock<Arc<PropMesh>>; 18] = [const { OnceLock::new() }; 18];
        let place = Weapon::ALL.iter().position(|w| *w == self).and_then(|i| MADE.get(i));
        match place {
            Some(kept) => Arc::clone(kept.get_or_init(|| Arc::new(self.made()))),
            None => Arc::new(self.made()),
        }
    }

    fn made(self) -> PropMesh {
        use Stuff::{Cord, Dark, Leather, Steel, Wood};
        let mut m = Making::default();
        match self {
            Weapon::Knife => {
                m.beam(Dark, on(0.0, -0.058), on(0.0, 0.056), [0.0145, 0.0125], 0.0095);
                m.beam(Steel, on(0.0, 0.056), on(0.0, 0.063), [0.018, 0.018], 0.0105);
                m.blade(
                    &[
                        (0.063, [-0.012, 0.016], 0.0026),
                        (0.150, [-0.012, 0.018], 0.0024),
                        (0.190, [-0.012, 0.010], 0.0018),
                        (0.215, [-0.012, -0.010], 0.0006),
                    ],
                    false,
                );
                m.line(on(0.0, -0.058), on(0.0, 0.06));
            }
            Weapon::Dagger => {
                m.rod(Leather, on(0.0, -0.052), on(0.0, 0.052), 0.0125);
                m.ball(Steel, on(0.0, -0.064), 0.017);
                m.beam(Steel, on(-0.050, 0.058), on(0.050, 0.058), [0.0065, 0.0065], 0.0085);
                m.blade(
                    &[
                        (0.064, [-0.017, 0.017], 0.0045),
                        (0.215, [-0.012, 0.012], 0.0035),
                        (0.285, [-0.0004, 0.0004], 0.0005),
                    ],
                    true,
                );
                m.line(on(0.0, -0.06), on(0.0, 0.06));
            }
            Weapon::Sword => {
                m.rod(Leather, on(0.0, -0.105), on(0.0, 0.060), 0.0130);
                m.ball(Steel, on(0.0, -0.120), 0.024);
                m.beam(Steel, on(-0.105, 0.067), on(0.105, 0.067), [0.0095, 0.0095], 0.0110);
                m.blade(
                    &[
                        (0.075, [-0.028, 0.028], 0.0055),
                        (0.800, [-0.021, 0.021], 0.0045),
                        (0.910, [-0.0005, 0.0005], 0.0006),
                    ],
                    true,
                );
                m.line(on(0.0, -0.12), on(0.0, 0.07));
            }
            Weapon::Katana => {
                m.round(Dark, &[(on(-0.012, -0.200), 0.0145), (on(0.0, -0.070), 0.0140), (on(0.0, 0.058), 0.0145)], 16);
                m.rod(Steel, on(0.0, 0.058), on(0.0, 0.065), 0.0400);
                // its edge ahead, bending back
                let row = |k: u8| {
                    let t = f32::from(k) / 10.0;
                    let mid = -0.075 * t * t;
                    (0.065 + 0.70 * t, [mid - 0.0150, mid + 0.0150], 0.0036)
                };
                let mut rows: Vec<_> = (0..=10).map(row).collect();
                rows.push((0.805, [-0.0970, -0.0960], 0.0008));
                m.blade(&rows, false);
                m.line(on(-0.01, -0.2), on(0.0, 0.07));
            }
            Weapon::Axe => {
                m.round(
                    Wood,
                    &[(on(-0.010, -0.120), 0.0165), (on(0.0, -0.040), 0.0135), (on(0.004, 0.330), 0.0135)],
                    14,
                );
                axe_head(&mut m, 0.285, 1.0, 1.0);
                m.slab(Steel, &[(-0.030, [0.262, 0.308], 0.0170), (0.022, [0.260, 0.310], 0.0170)]);
                m.line(on(0.0, -0.12), on(0.0, 0.33));
                m.line(on(0.05, 0.285), on(0.11, 0.285));
            }
            Weapon::BattleAxe => {
                m.rod(Wood, on(0.0, -0.300), on(0.0, 0.600), 0.0155);
                m.ball(Steel, on(0.0, -0.305), 0.022);
                m.rod(Leather, on(0.0, -0.070), on(0.0, 0.070), 0.0175);
                m.rod(Steel, on(0.0, 0.440), on(0.0, 0.610), 0.0235);
                axe_head(&mut m, 0.520, 1.0, 1.75);
                axe_head(&mut m, 0.520, -1.0, 1.75);
                m.round(Steel, &[(on(0.0, 0.610), 0.0140), (on(0.0, 0.720), 0.0008)], 12);
                m.line(on(0.0, -0.3), on(0.0, 0.7));
                m.line(on(-0.17, 0.52), on(0.17, 0.52));
            }
            Weapon::Hammer => {
                m.round(Wood, &[(on(0.0, -0.200), 0.0175), (on(0.0, -0.060), 0.0145), (on(0.0, 0.420), 0.0150)], 14);
                m.beam(Steel, on(-0.030, 0.395), on(0.030, 0.395), [0.030, 0.030], 0.030);
                for s in [1.0f32, -1.0] {
                    m.round(Steel, &[(on(0.030 * s, 0.395), 0.026), (on(0.045 * s, 0.395), 0.026)], 16);
                    m.round(
                        Steel,
                        &[(on(0.045 * s, 0.395), 0.037), (on(0.092 * s, 0.395), 0.041), (on(0.098 * s, 0.395), 0.036)],
                        16,
                    );
                }
                m.line(on(0.0, -0.2), on(0.0, 0.42));
                m.line(on(-0.1, 0.395), on(0.1, 0.395));
            }
            Weapon::Mace => {
                m.rod(Wood, on(0.0, -0.150), on(0.0, 0.390), 0.0145);
                m.ball(Steel, on(0.0, -0.150), 0.020);
                m.rod(Leather, on(0.0, -0.075), on(0.0, 0.070), 0.0165);
                let head = on(0.0, 0.430);
                m.ball(Dark, head, 0.056);
                // spikes all round, and one on top
                let mut ways = vec![[0.0, 0.0, 1.0]];
                for (up, count, from) in [(0.62f32, 5u8, 0.0f32), (0.0, 7, 0.4), (-0.62, 5, 0.6)] {
                    let flat = (1.0 - up * up).sqrt();
                    ways.extend((0..count).map(|k| {
                        let (s, c) = (from + f32::from(k) * std::f32::consts::TAU / f32::from(count)).sin_cos();
                        [c * flat, s * flat, up]
                    }));
                }
                for way in ways {
                    let from = add(head, scaled(way, 0.050));
                    m.round(Steel, &[(from, 0.0110), (add(head, scaled(way, 0.092)), 0.0008)], 8);
                }
                m.line(on(0.0, -0.15), on(0.0, 0.5));
            }
            Weapon::Bat => {
                let line = [
                    (-0.108, 0.0120),
                    (-0.106, 0.0235),
                    (-0.094, 0.0235),
                    (-0.082, 0.0130),
                    (0.100, 0.0130),
                    (0.300, 0.0210),
                    (0.460, 0.0315),
                    (0.680, 0.0330),
                    (0.715, 0.0290),
                    (0.726, 0.0160),
                ];
                m.round(Wood, &line.map(|(z, r)| (on(0.0, z), r)), 20);
                m.rod(Leather, on(0.0, -0.082), on(0.0, 0.110), 0.0142);
                m.line(on(0.0, -0.1), on(0.0, 0.72));
            }
            Weapon::Spear => {
                m.rod(Wood, on(0.0, -0.900), on(0.0, 0.900), 0.0135);
                m.round(Steel, &[(on(0.0, 0.840), 0.0170), (on(0.0, 0.940), 0.0120)], 14);
                m.round(Steel, &[(on(0.0, -0.900), 0.0145), (on(0.0, -0.960), 0.0010)], 12);
                m.blade(
                    &[
                        (0.930, [-0.010, 0.010], 0.0070),
                        (0.985, [-0.034, 0.034], 0.0060),
                        (1.180, [-0.0005, 0.0005], 0.0006),
                    ],
                    true,
                );
                m.line(on(0.0, -0.95), on(0.0, 0.95));
            }
            Weapon::Staff => {
                m.round(
                    Wood,
                    &[
                        (on(0.0, -0.850), 0.0130),
                        (on(0.0, 0.0), 0.0150),
                        (on(0.0, 0.800), 0.0165),
                        (on(0.0, 0.850), 0.0230),
                    ],
                    14,
                );
                m.rod(Leather, on(0.0, -0.080), on(0.0, 0.080), 0.0165);
                // a crook at its top
                let crook = (0..=14u8).map(|k| {
                    let t = f32::from(k) / 14.0;
                    let (s, c) = (-0.5 + t * 5.0f32).sin_cos();
                    let r = 0.075 - 0.030 * t;
                    (on(-0.066 + r * c, 0.886 + r * s), 0.0190 - 0.0110 * t)
                });
                m.round(Wood, &crook.collect::<Vec<_>>(), 12);
                m.line(on(0.0, -0.85), on(0.0, 0.95));
            }
            Weapon::Bow => {
                let limb = [
                    (0.0, 0.0, 0.0150),
                    (0.0, 0.065, 0.0145),
                    (0.012, 0.120, 0.0125),
                    (0.004, 0.280, 0.0110),
                    (-0.050, 0.460, 0.0095),
                    (-0.130, 0.610, 0.0080),
                    (-0.165, 0.680, 0.0070),
                    (-0.166, 0.720, 0.0060),
                ];
                let below = limb.iter().skip(1).rev().map(|&(x, z, r)| (on(x, -z), r));
                let all: Vec<_> = below.chain(limb.iter().map(|&(x, z, r)| (on(x, z), r))).collect();
                m.round(Wood, &all, 12);
                m.rod(Leather, on(0.0, -0.062), on(0.0, 0.062), 0.0165);
                m.rod(Cord, on(-0.166, -0.705), on(-0.166, 0.705), 0.0022);
                m.line(on(0.0, -0.3), on(0.0, 0.3));
                m.line(on(0.0, 0.3), on(-0.165, 0.7));
                m.line(on(0.0, -0.3), on(-0.165, -0.7));
            }
            Weapon::Shield => {
                // held by a grip behind its middle, out from the back of the hand, the forearm along it
                let out = |y: f32, z: f32| [0.0, y, z];
                m.rod(Leather, on(0.0, -0.062), on(0.0, 0.062), 0.0120);
                for s in [1.0f32, -1.0] {
                    m.round(Dark, &[(on(0.0, 0.062 * s), 0.0090), (out(0.066, 0.082 * s), 0.0090)], 8);
                }
                let face = [(0.052, 0.300), (0.064, 0.300), (0.082, 0.220), (0.092, 0.120), (0.095, 0.075)];
                m.round(Wood, &face.map(|(x, r)| (out(x, 0.0), r)), 40);
                let rim = [(0.046, 0.302), (0.046, 0.316), (0.070, 0.316), (0.074, 0.290)];
                m.round(Steel, &rim.map(|(x, r)| (out(x, 0.0), r)), 40);
                let boss = [(0.090, 0.082), (0.100, 0.078), (0.122, 0.056), (0.134, 0.026), (0.136, 0.004)];
                m.round(Steel, &boss.map(|(x, r)| (out(x, 0.0), r)), 24);
                m.line(out(0.08, -0.25), out(0.08, 0.25));
            }
            Weapon::Pistol => {
                m.beam(Dark, on(0.012, 0.045), on(-0.014, -0.066), [0.0215, 0.0215], 0.0135);
                m.beam(Dark, on(-0.014, -0.066), on(-0.0155, -0.073), [0.0250, 0.0250], 0.0150);
                m.slab(Dark, &[(-0.032, [0.036, 0.050], 0.0125), (0.132, [0.038, 0.050], 0.0125)]);
                m.slab(
                    Steel,
                    &[
                        (-0.042, [0.052, 0.078], 0.0130),
                        (-0.034, [0.050, 0.082], 0.0140),
                        (0.150, [0.050, 0.082], 0.0140),
                    ],
                );
                m.rod(Dark, on(0.149, 0.068), on(0.153, 0.068), 0.0075);
                m.slab(Dark, &[(0.134, [0.081, 0.087], 0.0020), (0.143, [0.081, 0.087], 0.0020)]);
                m.slab(Dark, &[(-0.030, [0.081, 0.087], 0.0070), (-0.022, [0.081, 0.087], 0.0070)]);
                m.trigger(0.030, 0.038);
                m.line(on(-0.04, 0.066), on(0.15, 0.066));
                m.line(on(0.012, 0.045), on(-0.014, -0.066));
            }
            Weapon::Revolver => {
                m.round(
                    Wood,
                    &[
                        (on(0.000, 0.046), 0.0145),
                        (on(-0.006, 0.010), 0.0150),
                        (on(-0.014, -0.030), 0.0165),
                        (on(-0.032, -0.064), 0.0185),
                        (on(-0.038, -0.072), 0.0150),
                    ],
                    14,
                );
                m.slab(Steel, &[(-0.024, [0.036, 0.074], 0.0100), (0.082, [0.036, 0.090], 0.0100)]);
                m.rod(Steel, on(0.022, 0.066), on(0.066, 0.066), 0.0225);
                m.rod(Steel, on(0.080, 0.075), on(0.215, 0.075), 0.0105);
                m.rod(Steel, on(0.080, 0.056), on(0.165, 0.056), 0.0060);
                m.rod(Dark, on(0.214, 0.075), on(0.218, 0.075), 0.0062);
                m.slab(Steel, &[(0.190, [0.084, 0.088], 0.0020), (0.208, [0.084, 0.095], 0.0020)]);
                m.beam(Steel, on(-0.018, 0.070), on(-0.036, 0.094), [0.0065, 0.0045], 0.0045);
                m.trigger(0.024, 0.038);
                m.line(on(-0.02, 0.07), on(0.21, 0.07));
                m.line(on(0.0, 0.046), on(-0.038, -0.07));
            }
            Weapon::Shotgun => {
                stock(&mut m, Wood);
                m.slab(Dark, &[(-0.060, [0.030, 0.082], 0.0165), (0.130, [0.032, 0.086], 0.0165)]);
                m.rod(Dark, on(0.120, 0.074), on(0.640, 0.074), 0.0115);
                m.rod(Dark, on(0.120, 0.048), on(0.560, 0.048), 0.0110);
                m.rod(Dark, on(0.545, 0.061), on(0.560, 0.061), 0.0240);
                // the grip that is pumped, ribbed
                m.rod(Wood, on(0.250, 0.048), on(0.420, 0.048), 0.0220);
                for k in 0..6u8 {
                    let x = 0.268 + f32::from(k) * 0.026;
                    m.rod(Wood, on(x, 0.048), on(x + 0.012, 0.048), 0.0245);
                }
                m.trigger(0.026, 0.034);
                m.line(on(-0.36, 0.0), on(-0.05, 0.05));
                m.line(on(-0.05, 0.06), on(0.64, 0.07));
            }
            Weapon::Rifle => {
                stock(&mut m, Wood);
                m.slab(
                    Wood,
                    &[
                        (-0.060, [0.024, 0.062], 0.0170),
                        (0.160, [0.024, 0.064], 0.0185),
                        (0.440, [0.040, 0.066], 0.0140),
                    ],
                );
                m.rod(Dark, on(-0.050, 0.070), on(0.150, 0.070), 0.0150);
                m.round(Dark, &[(on(0.150, 0.070), 0.0120), (on(0.760, 0.070), 0.0085)], 14);
                m.round(Dark, &[(on(-0.018, 0.066), 0.0048), ([-0.026, -0.044, 0.050], 0.0048)], 8);
                m.ball(Dark, [-0.027, -0.050, 0.046], 0.0085);
                // its telescope
                let tube = [
                    (-0.070, 0.0190),
                    (-0.025, 0.0190),
                    (-0.012, 0.0125),
                    (0.120, 0.0125),
                    (0.140, 0.0220),
                    (0.200, 0.0220),
                ];
                m.round(Dark, &tube.map(|(x, r)| (on(x, 0.116), r)), 16);
                for x in [0.010, 0.095] {
                    m.slab(Dark, &[(x, [0.080, 0.112], 0.0080), (x + 0.018, [0.080, 0.112], 0.0080)]);
                }
                m.trigger(0.026, 0.028);
                m.line(on(-0.36, 0.0), on(-0.05, 0.05));
                m.line(on(-0.05, 0.065), on(0.76, 0.07));
            }
            Weapon::AssaultRifle => {
                m.beam(Dark, on(0.010, 0.040), on(-0.022, -0.066), [0.0185, 0.0200], 0.0130);
                m.slab(
                    Dark,
                    &[
                        (-0.110, [0.044, 0.088], 0.0160),
                        (-0.060, [0.034, 0.094], 0.0190),
                        (0.180, [0.034, 0.094], 0.0190),
                    ],
                );
                m.slab(Wood, &[(0.180, [0.046, 0.094], 0.0205), (0.390, [0.052, 0.090], 0.0175)]);
                m.rod(Dark, on(0.380, 0.070), on(0.600, 0.070), 0.0085);
                m.rod(Dark, on(0.570, 0.070), on(0.620, 0.070), 0.0125);
                m.slab(Dark, &[(0.530, [0.070, 0.112], 0.0035), (0.548, [0.070, 0.108], 0.0035)]);
                m.slab(Dark, &[(0.090, [0.092, 0.108], 0.0090), (0.130, [0.092, 0.102], 0.0090)]);
                // its curved magazine
                for (from, to) in [
                    (on(0.112, 0.040), on(0.122, -0.022)),
                    (on(0.120, -0.016), on(0.140, -0.080)),
                    (on(0.137, -0.074), on(0.170, -0.130)),
                ] {
                    m.beam(Dark, from, to, [0.0270, 0.0260], 0.0125);
                }
                // its stock
                m.slab(
                    Wood,
                    &[
                        (-0.345, [-0.045, 0.076], 0.0180),
                        (-0.325, [-0.048, 0.078], 0.0190),
                        (-0.105, [0.042, 0.086], 0.0165),
                    ],
                );
                m.trigger(0.028, 0.036);
                m.line(on(-0.34, 0.02), on(-0.1, 0.06));
                m.line(on(-0.1, 0.065), on(0.62, 0.07));
                m.line(on(0.11, 0.04), on(0.165, -0.12));
            }
        }
        m.done()
    }
}

/// An axe's head at height `z`, its edge ahead (`way` 1) or behind (-1), `size` times a hatchet's.
fn axe_head(m: &mut Making, z: f32, way: f32, size: f32) {
    let rows = [
        (0.015, 0.024, 0.024, 0.0130),
        (0.050, 0.026, 0.030, 0.0090),
        (0.085, 0.042, 0.052, 0.0050),
        (0.105, 0.058, 0.076, 0.0022),
        (0.112, 0.052, 0.068, 0.0006),
    ];
    let rows = rows.map(|(x, up, down, deep): (f32, f32, f32, f32)| {
        (x * way * (0.6 + 0.4 * size), [z - down * size, z + up * size], deep)
    });
    m.slab(Stuff::Steel, &rows);
}

/// A long gun's shoulder stock, and the wrist of it a hand holds.
fn stock(m: &mut Making, stuff: Stuff) {
    m.beam(stuff, on(0.004, 0.036), on(-0.030, -0.052), [0.0200, 0.0190], 0.0135);
    m.slab(
        stuff,
        &[
            (-0.375, [-0.080, 0.050], 0.0190),
            (-0.360, [-0.082, 0.052], 0.0200),
            (-0.200, [-0.030, 0.056], 0.0185),
            (-0.055, [0.026, 0.062], 0.0165),
        ],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_weapon_is_a_sound_mesh_with_its_grip_in_the_fist() {
        for w in Weapon::ALL {
            let m = w.mesh();
            assert_eq!(Weapon::of(w.key()), Some(w));
            assert!(m.triangles.len() > 20 && m.triangles.len() < 6_000, "{w:?}: {}", m.triangles.len());
            assert!(m.triangles.iter().flatten().all(|i| (*i as usize) < m.vertices.len()));
            for (p, n) in &m.vertices {
                assert!(p.iter().chain(n).all(|c| c.is_finite()) && (length(*n) - 1.0).abs() < 1e-3, "{w:?}");
            }
            // every triangle in a run, one after the other
            let mut end = 0;
            for (run, _) in &m.runs {
                assert_eq!(run.start, end);
                end = run.end;
            }
            assert_eq!(end as usize, m.triangles.len());
            let (lo, hi) = m.bounds();
            let long = length(sub(hi, lo));
            assert!((0.15..2.4).contains(&long), "{w:?} is {long} long");
            // something of it where the hand closes, seen from the back of the hand
            assert!(m.met([-0.001, 1.0, 0.0], [0.0, -1.0, 0.0]).hit, "{w:?}");
            // near it, but not on it
            let near = m.met([hi[0] + 0.01, 1.0, 0.0], [0.0, -1.0, 0.0]);
            assert!(!near.hit && near.miss < 1.0);
        }
    }
}
