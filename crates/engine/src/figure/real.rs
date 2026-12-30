//! The realistic man and woman: one mesh for both, laid out by `tools/figures` from MakeHuman's own
//! body and what its makers modelled for it (all of it given to the public domain, CC0), kept in
//! `real.bin`. What each slider moves is kept beside it, so any of them add up, the joints going
//! along; and the body can be shown as planes, as a sculptor blocks one in, their corners laid on
//! the smooth body so that they follow it.

use std::sync::OnceLock;

use super::shaped::{BodyShape, BodyType, Change, Surface};
use super::{Figure, FigureKind, Joint, SkinVertex, SkinnedMesh, Twist, V3, add, build, cross, scaled, sub, unit};

/// (`tools/figures/bake.py` writes it.)
const PACKED: &[u8] = include_bytes!("real.bin");
/// A step of what is kept in whole numbers, metres.
const STEP: f32 = 1.0 / 16000.0;

/// What a slider moves, all the way one way: the joints, and the corners.
struct Moved {
    joints: Vec<V3>,
    corners: Vec<[i16; 3]>,
}

/// What sliders move, each by how far.
type Gone<'a> = Vec<(&'a Moved, f32)>;

struct Sex {
    joints: Vec<V3>,
    corners: Vec<[i16; 3]>,
    /// By the slider, more then less.
    moved: Vec<[Moved; 2]>,
}

/// A figure's surface: triangles rounded over, and flat planes, each with the triangles it is
/// drawn as.
struct Cut {
    round: Vec<[u16; 3]>,
    planes: Vec<(Vec<u16>, Vec<[u8; 3]>)>,
}

struct Real {
    /// Which of [`BodyShape::changes`] each slider kept is.
    sliders: Vec<usize>,
    twists: Vec<Twist>,
    /// The joints each corner goes by (past the body's own its twists), and how much of each.
    joints: Vec<[u8; 4]>,
    shares: Vec<[u8; 4]>,
    /// The corners after the body's own, laid between three before them.
    laid: Vec<([u16; 3], [f32; 3])>,
    /// By the surface, then the figure: the body, the left hand, the right and the head.
    cuts: Vec<Vec<Cut>>,
    /// The man, the woman.
    sexes: Vec<Sex>,
}

/// What is left to read of the file.
struct Rest<'a>(&'a [u8]);

impl Rest<'_> {
    fn bytes<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (first, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*first)
    }

    fn whole(&mut self) -> Option<usize> {
        self.bytes().map(|b| u32::from_le_bytes(b) as usize)
    }

    fn short(&mut self) -> Option<u16> {
        self.bytes().map(u16::from_le_bytes)
    }

    fn shorts<const N: usize>(&mut self) -> Option<[u16; N]> {
        let mut out = [0; N];
        for o in &mut out {
            *o = self.short()?;
        }
        Some(out)
    }

    fn point(&mut self) -> Option<V3> {
        let mut out = [0.0; 3];
        for o in &mut out {
            *o = f32::from_le_bytes(self.bytes()?);
        }
        Some(out)
    }

    fn many<T>(&mut self, count: usize, mut one: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        (0..count).map(|_| one(self)).collect()
    }

    /// Points in whole steps: each axis by itself, each the step from the one before, their low
    /// bytes and then their high.
    fn steps(&mut self, count: usize) -> Option<Vec<[i16; 3]>> {
        let (low, rest) = self.0.split_at_checked(count * 3)?;
        let (high, rest) = rest.split_at_checked(count * 3)?;
        self.0 = rest;
        let mut out = vec![[0i16; 3]; count];
        let mut at = 0i16;
        for (i, (l, h)) in low.iter().zip(high).enumerate() {
            at = at.wrapping_add(i16::from_le_bytes([*l, *h]));
            if let Some(o) = out.get_mut(i % count).and_then(|p| p.get_mut(i / count)) {
                *o = at;
            }
        }
        Some(out)
    }
}

impl Real {
    fn read(packed: &[u8]) -> Option<Real> {
        let (long, packed) = packed.split_first_chunk::<4>()?;
        let long = u32::from_le_bytes(*long) as usize;
        let all = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(packed, long).ok()?;
        let mut r = Rest(&all);
        let (own, laid, joints, twists, sliders) = (r.whole()?, r.whole()?, r.whole()?, r.whole()?, r.whole()?);
        let sliders = r.many(sliders, |r| r.bytes().map(|[b]: [u8; 1]| usize::from(b)))?;
        let twists = r.many(twists, |r| {
            let [on, of] = r.bytes()?;
            Some(Twist { on: on.into(), of: of.into(), share: f32::from_le_bytes(r.bytes()?) })
        })?;
        let on = r.many(own + laid, Rest::bytes)?;
        let shares = r.many(own + laid, Rest::bytes)?;
        let between = r.many(laid, Rest::shorts)?;
        let laid = between.into_iter().zip(r.many(laid, Rest::point)?).collect();
        let cut = |r: &mut Rest<'_>| {
            let (round, planes) = (r.whole()?, r.whole()?);
            let round = r.many(round, Rest::shorts)?;
            let planes = r.many(planes, |r| {
                let [count] = r.bytes()?;
                let corners = r.many(count.into(), Rest::short)?;
                Some((corners, r.many(usize::from(count).saturating_sub(2), Rest::bytes)?))
            })?;
            Some(Cut { round, planes })
        };
        let cuts = r.many(3, |r| r.many(4, cut))?;
        let sexes = r.many(2, |r| {
            let at = |r: &mut Rest<'_>| Some((r.many(joints, Rest::point)?, r.steps(own)?));
            let (rest, corners) = at(r)?;
            let one = |r: &mut Rest<'_>| at(r).map(|(joints, corners)| Moved { joints, corners });
            let moved = r.many(sliders.len(), |r| Some([one(r)?, one(r)?]))?;
            Some(Sex { joints: rest, corners, moved })
        })?;
        Some(Real { sliders, twists, joints: on, shares, laid, cuts, sexes })
    }

    fn get() -> Option<&'static Real> {
        static REAL: OnceLock<Option<Real>> = OnceLock::new();
        REAL.get_or_init(|| Real::read(PACKED)).as_ref()
    }

    /// Which way and how far each slider that isn't in its middle has gone.
    fn gone<'a>(&'a self, shape: &BodyShape) -> Option<(&'a Sex, f32, Gone<'a>)> {
        let sex = self.sexes.get(usize::from(shape.kind == BodyType::RealWoman))?;
        let on = self.sliders.iter().zip(&sex.moved).filter_map(|(at, [more, less])| {
            let v = shape.change(*Change::ALL.get(*at)?);
            (v != 0.0).then_some((if v > 0.0 { more } else { less }, v.abs()))
        });
        Some((sex, 1.0 + 0.14 * shape.change(Change::Height), on.collect()))
    }

    /// Where the body's joints are.
    fn joints(&self, shape: &BodyShape) -> Option<Vec<V3>> {
        let (sex, tall, gone) = self.gone(shape)?;
        let mut at = sex.joints.clone();
        for (moved, by) in gone {
            at.iter_mut().zip(&moved.joints).for_each(|(a, m)| *a = add(*a, scaled(*m, by)));
        }
        Some(at.into_iter().map(|a| scaled(a, tall)).collect())
    }

    /// Where every corner is, the laid ones after the body's own.
    fn corners(&self, shape: &BodyShape) -> Option<Vec<V3>> {
        let (sex, tall, gone) = self.gone(shape)?;
        let mut at: Vec<V3> = Vec::with_capacity(self.joints.len());
        at.extend(sex.corners.iter().map(|c| c.map(f32::from)));
        for (moved, by) in gone {
            for (a, m) in at.iter_mut().zip(&moved.corners) {
                *a = add(*a, scaled(m.map(f32::from), by));
            }
        }
        at.iter_mut().for_each(|a| *a = scaled(*a, tall * STEP));
        for (from, share) in &self.laid {
            let on = from.iter().zip(share);
            at.push(on.fold([0.0; 3], |sum, (i, k)| add(sum, scaled(at_of(&at, *i), *k))));
        }
        Some(at)
    }
}

fn at_of(at: &[V3], i: u16) -> V3 {
    at.get(usize::from(i)).copied().unwrap_or_default()
}

/// What of a body `kind` is, and its joints by the body's: the body's joint for each of its own.
fn of_the_body(kind: FigureKind, joints: &[Joint]) -> Vec<Option<usize>> {
    let body = Figure::of(FigureKind::Body);
    joints
        .iter()
        .map(|j| {
            let side = match kind {
                FigureKind::Hand { left } => {
                    if left {
                        1
                    } else {
                        -1
                    }
                }
                _ => j.side,
            };
            body.joint(j.key, side)
        })
        .collect()
}

/// What the body is moved by for its hand or head to be where that figure's is.
fn off(plain: &Figure, on: &[Option<usize>], at: &[V3]) -> V3 {
    // (the first joint of its own that the body has too stays where the figure has it)
    let own = plain.placed(&plain.rest());
    let first = on.iter().zip(&own).find_map(|(i, p)| Some(sub(p.at, *at.get((*i)?)?)));
    if plain.kind == FigureKind::Body { [0.0; 3] } else { first.unwrap_or_default() }
}

/// `plain`'s joints on a realistic body of `shape`.
pub(super) fn joints(plain: &Figure, shape: &BodyShape) -> Vec<Joint> {
    let Some(at) = Real::get().and_then(|r| r.joints(shape)) else { return plain.joints.clone() };
    let on = of_the_body(plain.kind, &plain.joints);
    let off = off(plain, &on, &at);
    let own = plain.placed(&plain.rest());
    let place = |i: usize| match on.get(i).copied().flatten().and_then(|b| at.get(b)) {
        Some(p) => add(*p, off),
        None => own.get(i).map_or([0.0; 3], |p| p.at),
    };
    let each = plain.joints.iter().enumerate();
    each.map(|(i, j)| Joint {
        at: j.parent.map_or(place(i), |p| sub(place(i), place(p))),
        // (its lips are apart on the whole body too)
        limits: if j.key == "jaw" { build::JAW.map(|l| l.map(f32::to_radians)) } else { j.limits },
        ..j.clone()
    })
    .collect()
}

/// The shares of a joint's twist that go by themselves, after `kind`'s joints.
pub(super) fn twists(kind: FigureKind) -> Vec<Twist> {
    let of = Real::get().filter(|_| kind == FigureKind::Body);
    of.map(|r| r.twists.clone()).unwrap_or_default()
}

/// `plain` as the realistic body of `shape` has it. The same corners and triangles whatever the
/// sliders are.
pub(super) fn mesh(plain: &Figure, shape: &BodyShape) -> Option<SkinnedMesh> {
    let real = Real::get()?;
    let at = real.corners(shape)?;
    let bones = real.joints(shape)?;
    let on = of_the_body(plain.kind, &plain.joints);
    let off = off(plain, &on, &bones);
    let which = match plain.kind {
        FigureKind::Body => 0,
        FigureKind::Hand { left: true } => 1,
        FigureKind::Hand { left: false } => 2,
        FigureKind::Head => 3,
    };
    let surface = match shape.surface {
        Surface::Planes => 0,
        Surface::PlanarHead => 1,
        Surface::Smooth => 2,
    };
    let cut = real.cuts.get(surface)?.get(which)?;

    // the figure's joint for each of the body's (its root for those it has none for)
    let joint = |body: u8| match plain.kind {
        FigureKind::Body => u16::from(body),
        _ => on.iter().position(|b| *b == Some(usize::from(body))).unwrap_or(0) as u16,
    };
    let corner = |i: u16, normal: V3| {
        let i = usize::from(i);
        let [a, b, c, d] = real.joints.get(i).copied().unwrap_or_default().map(joint);
        let [wa, wb, wc, wd] = real.shares.get(i).copied().unwrap_or([255, 0, 0, 0]).map(|w| f32::from(w) / 255.0);
        SkinVertex {
            position: add(at.get(i).copied().unwrap_or_default(), off),
            normal,
            joints: [a, b],
            weight: wb / (wa + wb).max(1e-6),
            also: [(c, wc), (d, wd)],
        }
    };

    let mut facing = vec![[0.0f32; 3]; at.len()];
    let mut place = vec![u32::MAX; at.len()];
    let mut order: Vec<u16> = Vec::new();
    for t in &cut.round {
        let [a, b, c] = t.map(|i| at_of(&at, i));
        let n = cross(sub(b, a), sub(c, a));
        for i in t {
            if let Some(f) = facing.get_mut(usize::from(*i)) {
                *f = add(*f, n);
            }
            if let Some(p) = place.get_mut(usize::from(*i)).filter(|p| **p == u32::MAX) {
                *p = order.len() as u32;
                order.push(*i);
            }
        }
    }
    let mut out = SkinnedMesh::default();
    out.vertices.extend(order.iter().map(|&i| corner(i, unit(at_of(&facing, i)))));
    let placed = |i: u16| place.get(usize::from(i)).copied().unwrap_or(0);
    out.triangles.extend(cut.round.iter().map(|t| t.map(placed)));
    for (corners, triangles) in &cut.planes {
        // square to it as a whole: its corners are only near one plane
        let ring = corners.iter().zip(corners.iter().cycle().skip(1));
        let normal = ring.fold([0.0; 3], |n, (a, b)| add(n, cross(at_of(&at, *a), at_of(&at, *b))));
        let first = out.vertices.len() as u32;
        out.vertices.extend(corners.iter().map(|&i| corner(i, unit(normal))));
        out.triangles.extend(triangles.iter().map(|t| t.map(|i| first + u32::from(i))));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::super::{KIND_ALL, Pose, length};
    use super::*;

    fn shapes() -> Vec<BodyShape> {
        let mut out = Vec::new();
        for kind in [BodyType::RealMan, BodyType::RealWoman] {
            for surface in [Surface::Planes, Surface::PlanarHead, Surface::Smooth] {
                for changes in [[0.0; 23], [1.0; 23], [-1.0; 23]] {
                    out.push(BodyShape { kind, changes, surface });
                }
            }
        }
        out
    }

    #[test]
    fn a_realistic_figure_keeps_its_corners_however_it_is_shaped() {
        for kind in KIND_ALL {
            let mut counts = Vec::new();
            for shape in shapes() {
                let f = Figure::of(kind).shaped(&shape);
                let m = f.mesh();
                assert!(m.triangles.len() > 500, "{kind:?} {}", m.triangles.len());
                counts.push((shape.surface, m.vertices.len(), m.triangles.clone()));
                for v in &m.vertices {
                    assert!(v.position.iter().chain(&v.normal).all(|c| c.is_finite()));
                    assert!((length(v.normal) - 1.0).abs() < 1e-3);
                    let joints = v.joints.iter().chain(v.also.iter().map(|(j, _)| j));
                    assert!(joints.into_iter().all(|j| usize::from(*j) < f.carrier_count()));
                    assert!(v.also[0].1 + v.also[1].1 <= 0.75, "the first two are the most");
                }
                // facing out
                let at = |i: u32| m.vertices[i as usize].position;
                let inside: f32 =
                    m.triangles.iter().map(|t| super::super::dot(at(t[0]), cross(at(t[1]), at(t[2])))).sum();
                assert!(inside > 0.0);
            }
            for (s, count, triangles) in &counts {
                for (o, n, t) in &counts {
                    assert!(s != o || (count == n && triangles == t), "one can be made another");
                }
            }
        }
    }

    #[test]
    fn a_realistic_body_stands_on_the_ground_and_bends_whole() {
        for shape in shapes() {
            let f = Figure::of(FigureKind::Body).shaped(&shape);
            let (lo, hi) = f.bounds(&f.rest());
            assert!(lo[1].abs() < 0.06 && (1.2..2.4).contains(&hi[1]), "{lo:?} {hi:?}");
            for name in super::super::preset_names(FigureKind::Body) {
                let pose: Pose = f.preset(name).unwrap();
                let m = f.mesh();
                let at = f.corners(&m, &pose);
                let was = |i: u32| m.vertices[i as usize].position;
                for t in &m.triangles {
                    for (a, b) in [(t[0], t[1]), (t[1], t[2])] {
                        let (now, was) = (length(sub(at[a as usize], at[b as usize])), length(sub(was(a), was(b))));
                        assert!(now < was * 3.0 + 0.12, "{name}: {was} to {now}");
                    }
                }
            }
        }
    }

    #[test]
    fn its_hand_and_head_are_where_the_plain_ones_are() {
        for kind in [FigureKind::Hand { left: true }, FigureKind::Hand { left: false }, FigureKind::Head] {
            let plain = Figure::of(kind);
            for shape in shapes() {
                let f = plain.shaped(&shape);
                let (a, b) = (f.bounds(&f.rest()), plain.bounds(&plain.rest()));
                for k in 0..3 {
                    assert!((a.0[k] - b.0[k]).abs() < 0.13 && (a.1[k] - b.1[k]).abs() < 0.13, "{kind:?} {a:?} {b:?}");
                }
            }
        }
    }
}
