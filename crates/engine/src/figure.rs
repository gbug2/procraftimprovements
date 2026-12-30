//! The Poser's figures: a body, a hand and a head with joints that bend as a person's do, to pose
//! and put in a drawing. Each is made in code: its joints here and in `figure/build.rs`, its solid
//! shapes and the meshes made of them in `figure/shape.rs`; the realistic man and woman, on the
//! same joints, come from a file (`figure/real.rs`).
//!
//! Joints turn from a rest pose (the body stands as a T, y up, facing +z, its left along +x; metres).
//! A joint's turn is three angles, a *swing* across its bone (its bend and its side) and a *twist*
//! along it, each kept within what the joint can do, so any pose a drag or a slider makes is one a
//! person could take. The angles mean the same on the left and the right.

mod build;
mod props;
mod real;
mod shape;
mod shaped;

use std::sync::{Arc, OnceLock};

pub use build::{PRESETS, Preset, preset_names};
pub use props::{Met, PropMesh, Weapon, WeaponGroup};
use shape::{Piece, Skin, cast};
pub use shape::{SkinVertex, SkinnedMesh};
pub use shaped::{BodyShape, BodyType, Change, ChangeGroup, Surface};

/// A point or direction in space.
pub type V3 = [f32; 3];
/// A turn: a unit quaternion (i, j, k, real).
pub type Quat = [f32; 4];

pub const UNTURNED: Quat = [0.0, 0.0, 0.0, 1.0];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scaled(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn length(a: V3) -> f32 {
    dot(a, a).sqrt()
}

/// `a` made one long (nothing, along x).
pub fn unit(a: V3) -> V3 {
    let l = length(a);
    if l > 1e-9 { scaled(a, 1.0 / l) } else { [1.0, 0.0, 0.0] }
}

/// The turn a·b: `b` first.
pub fn turned_by(a: Quat, b: Quat) -> Quat {
    let ([ax, ay, az, aw], [bx, by, bz, bw]) = (a, b);
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

pub fn back(q: Quat) -> Quat {
    [-q[0], -q[1], -q[2], q[3]]
}

pub fn normal(q: Quat) -> Quat {
    let l = q.iter().map(|c| c * c).sum::<f32>().sqrt();
    if l > 1e-9 && l.is_finite() { q.map(|c| c / l) } else { UNTURNED }
}

pub fn rotate(q: Quat, v: V3) -> V3 {
    let u = [q[0], q[1], q[2]];
    let t = scaled(cross(u, v), 2.0);
    add(add(v, scaled(t, q[3])), cross(u, t))
}

/// The turn about `axis` (a unit vector) by `angle`.
pub fn about(axis: V3, angle: f32) -> Quat {
    let (s, c) = (angle / 2.0).sin_cos();
    [axis[0] * s, axis[1] * s, axis[2] * s, c]
}

/// The turn a rotation vector gives: about it, by its length.
fn turn_of(v: V3) -> Quat {
    let angle = length(v);
    if angle < 1e-7 { UNTURNED } else { about(scaled(v, 1.0 / angle), angle) }
}

/// The least turn taking direction `from` onto `to`.
fn between(from: V3, to: V3) -> Quat {
    let (a, b) = (unit(from), unit(to));
    let d = dot(a, b);
    if d < -0.99999 {
        // the opposite way: about anything across it
        let across = if a[0].abs() < 0.8 { cross(a, [1.0, 0.0, 0.0]) } else { cross(a, [0.0, 1.0, 0.0]) };
        return about(unit(across), std::f32::consts::PI);
    }
    let c = cross(a, b);
    normal([c[0], c[1], c[2], 1.0 + d])
}

/// How far along the line from `from` the triangle is that it goes through, if it does.
fn pierced(from: V3, along: V3, [a, b, c]: [V3; 3]) -> Option<f32> {
    let (ab, ac) = (sub(b, a), sub(c, a));
    let p = cross(along, ac);
    let det = dot(ab, p);
    if det.abs() < 1e-14 {
        return None;
    }
    let o = sub(from, a);
    let u = dot(o, p) / det;
    let q = cross(o, ab);
    let v = dot(along, q) / det;
    let at = dot(ac, q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && at > 0.0).then_some(at)
}

/// Which figure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FigureKind {
    Body,
    /// One hand, the figure's left or right.
    Hand {
        left: bool,
    },
    Head,
}

/// What a joint is a part of, for its name and what a drag of it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The joint everything hangs from: dragged, the figure moves.
    Root,
    /// The back, neck and head, collarbones, feet and jaw: turned by themselves.
    Alone,
    /// The first bone of a limb or a finger.
    First,
    /// The ones after it, that bend one way.
    Hinge,
    /// The hand on an arm: dragged, the arm follows.
    Hand,
}

/// A joint and the bone past it.
#[derive(Clone, Debug)]
pub struct Joint {
    /// What it is called, without its side ("elbow").
    pub key: &'static str,
    /// Its side: 1 the figure's left, -1 its right, 0 the middle.
    pub side: i8,
    pub parent: Option<usize>,
    /// Its place from its parent's, at rest.
    pub at: V3,
    /// What it bends about, leans sideways about, and twists along.
    pub axes: [V3; 3],
    /// The least and most of each (radians).
    pub limits: [[f32; 2]; 3],
    pub part: Part,
    /// Whether it is one of a hand's fingers' joints.
    pub finger: bool,
}

impl Joint {
    /// The turn that angles `a` are.
    fn turn(&self, a: [f32; 3]) -> Quat {
        let [bend, side, twist] = self.axes;
        turned_by(turn_of(add(scaled(bend, a[0]), scaled(side, a[1]))), about(twist, a[2]))
    }

    /// The angles that make turn `q`, however far past the limits.
    fn angles(&self, q: Quat) -> [f32; 3] {
        let [bend, side, twist] = self.axes;
        let q = if q[3] < 0.0 { q.map(|c| -c) } else { q };
        let along = dot([q[0], q[1], q[2]], twist);
        let half = along.atan2(q[3]);
        let swing = turned_by(q, about(twist, -2.0 * half));
        let swing = if swing[3] < 0.0 { swing.map(|c| -c) } else { swing };
        let v = [swing[0], swing[1], swing[2]];
        let s = length(v);
        let angle = 2.0 * s.atan2(swing[3]);
        let v = if s > 1e-7 { scaled(v, angle / s) } else { [0.0; 3] };
        [dot(v, bend), dot(v, side), 2.0 * half]
    }

    /// `a` brought within what the joint can do.
    pub fn kept(&self, a: [f32; 3]) -> [f32; 3] {
        let mut out = [0.0; 3];
        for ((o, v), [lo, hi]) in out.iter_mut().zip(a).zip(self.limits) {
            *o = if v.is_finite() { v.clamp(lo, hi) } else { 0.0 };
        }
        out
    }
}

/// How a figure is bent: each joint's bend, side and twist (radians).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pose {
    pub angles: Vec<[f32; 3]>,
}

/// Where a joint is, and how its bone is turned, in the figure's space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub at: V3,
    pub turn: Quat,
}

impl Placed {
    pub fn point(&self, p: V3) -> V3 {
        add(self.at, rotate(self.turn, p))
    }

    pub fn local(&self, p: V3) -> V3 {
        rotate(back(self.turn), sub(p, self.at))
    }
}

/// A point held on a figure, to drag it by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Held {
    pub joint: usize,
    /// Where on the joint's bone, in its own space.
    pub local: V3,
}

/// A share of joint `of`'s twist that some of what is on joint `on` turns by, past what `on` does: skin
/// turns less near a shoulder than at the elbow, and a forearm's goes with the hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Twist {
    on: usize,
    of: usize,
    share: f32,
}

/// Something the corners of a figure's mesh go by: where it is, and where it was at rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carrier {
    pub now: Placed,
    pub rest: V3,
    /// The joint it is of.
    pub joint: usize,
}

/// A figure: its joints, the solid pieces on them, and its mesh once made.
pub struct Figure {
    pub kind: FigureKind,
    pub joints: Vec<Joint>,
    pieces: Vec<Piece>,
    /// Which pieces are one skin, and how fine each is meshed.
    skins: Vec<Skin>,
    mesh: OnceLock<Arc<SkinnedMesh>>,
    /// What the body is shaped as, where that isn't as it was built.
    shape: Option<BodyShape>,
    /// What its mesh goes by after its joints.
    twists: Vec<Twist>,
}

impl Figure {
    /// The figure of `kind`, made once and kept.
    pub fn of(kind: FigureKind) -> &'static Arc<Figure> {
        static BODY: OnceLock<Arc<Figure>> = OnceLock::new();
        static LEFT: OnceLock<Arc<Figure>> = OnceLock::new();
        static RIGHT: OnceLock<Arc<Figure>> = OnceLock::new();
        static HEAD: OnceLock<Arc<Figure>> = OnceLock::new();
        let kept = match kind {
            FigureKind::Body => &BODY,
            FigureKind::Hand { left: true } => &LEFT,
            FigureKind::Hand { left: false } => &RIGHT,
            FigureKind::Head => &HEAD,
        };
        kept.get_or_init(|| Arc::new(build::figure(kind)))
    }

    /// The figure's mesh, made the first time it is asked for (a moment's work).
    pub fn mesh(&self) -> Arc<SkinnedMesh> {
        Arc::clone(self.mesh.get_or_init(|| {
            Arc::new(match &self.shape {
                Some(shape) => {
                    let plain = Figure::of(self.kind);
                    let real = if shape.kind.real() { real::mesh(plain, shape) } else { None };
                    real.unwrap_or_else(|| shaped::mesh(plain, &plain.mesh(), shape))
                }
                None => shape::skin(&self.joints, &self.pieces, &self.skins),
            })
        }))
    }

    /// This figure on a body of `shape`, its mesh made when asked for. (Only a realistic body has
    /// a hand and a head of its own: any other's are the plain ones.)
    pub fn shaped(&self, shape: &BodyShape) -> Figure {
        let plain = Figure::of(self.kind);
        let real = shape.kind.real();
        let changed = real || self.kind == FigureKind::Body;
        Figure {
            kind: self.kind,
            joints: match (real, changed) {
                (true, _) => real::joints(plain, shape),
                (_, true) => shaped::joints(plain, shape),
                _ => plain.joints.clone(),
            },
            pieces: if changed { Vec::new() } else { plain.pieces.clone() },
            skins: plain.skins.clone(),
            mesh: OnceLock::new(),
            shape: changed.then_some(*shape),
            twists: if real { real::twists(self.kind) } else { Vec::new() },
        }
    }

    /// What the mesh's corners go by in `pose`: its joints, then the parts of their twists that go
    /// by themselves.
    pub fn carriers(&self, pose: &Pose) -> Vec<Carrier> {
        let (now, rest) = (self.placed(pose), self.placed(&self.rest()));
        let joints = now.iter().zip(&rest).enumerate();
        let mut out: Vec<Carrier> =
            joints.map(|(joint, (now, rest))| Carrier { now: *now, rest: rest.at, joint }).collect();
        for t in &self.twists {
            let (Some(on), Some(of)) = (out.get(t.on).copied(), self.joints.get(t.of)) else { continue };
            let by = pose.angles.get(t.of).map_or(0.0, |a| a[2]) * t.share;
            let turn = normal(turned_by(on.now.turn, about(of.axes[2], by)));
            out.push(Carrier { now: Placed { at: on.now.at, turn }, ..on });
        }
        out
    }

    /// How many things the mesh's corners go by (see [`carriers`](Self::carriers)).
    pub fn carrier_count(&self) -> usize {
        self.joints.len() + self.twists.len()
    }

    /// The mesh's corners where they are in `pose`.
    fn corners(&self, mesh: &SkinnedMesh, pose: &Pose) -> Vec<V3> {
        let on = self.carriers(pose);
        let to: Vec<Placed> =
            on.iter().map(|c| Placed { at: sub(c.now.at, rotate(c.now.turn, c.rest)), turn: c.now.turn }).collect();
        let on = |j: u16, p: V3| to.get(usize::from(j)).map_or(p, |t| t.point(p));
        let corner = |v: &SkinVertex| {
            let [a, b] = v.joints;
            let mut at = on(a, v.position);
            if a != b && v.weight != 0.0 {
                at = add(scaled(at, 1.0 - v.weight), scaled(on(b, v.position), v.weight));
            }
            let [(c, wc), (d, wd)] = v.also;
            if wc > 0.0 {
                let rest = add(scaled(on(c, v.position), wc), scaled(on(d, v.position), wd));
                at = add(scaled(at, 1.0 - wc - wd), rest);
            }
            at
        };
        mesh.vertices.iter().map(corner).collect()
    }

    /// What [`touched`](Self::touched) finds, looked for on the mesh itself: the joint and the
    /// point there.
    fn touched_mesh(&self, pose: &Pose, placed: &[Placed], from: V3, along: V3, reach: f32) -> Option<Held> {
        let mesh = self.mesh();
        let corners = self.corners(&mesh, pose);
        let at = |i: u32| corners.get(i as usize).copied().unwrap_or_default();
        // held by the joint most of what is there goes by: the corners' shares, the nearest counting most
        let held = |of: &[u32], point: V3| {
            let mut shares: Vec<(usize, f32)> = Vec::new();
            for i in of {
                let v = mesh.vertices.get(*i as usize)?;
                let near = 1.0 / length(sub(at(*i), point)).max(1e-4);
                let [(c, wc), (d, wd)] = v.also;
                let rest = 1.0 - wc - wd;
                let [a, b] = v.joints;
                for (j, w) in [(a, rest * (1.0 - v.weight)), (b, rest * v.weight), (c, wc), (d, wd)] {
                    let on = usize::from(j);
                    // (what goes by part of a twist is the joint's it is on)
                    let twist = on.checked_sub(self.joints.len()).and_then(|t| self.twists.get(t));
                    let on = twist.map_or(on, |t| t.on);
                    match shares.iter_mut().find(|(j, _)| *j == on) {
                        Some((_, sum)) => *sum += w * near,
                        None => shares.push((on, w * near)),
                    }
                }
            }
            let (joint, _) = shares.into_iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
            Some(Held { joint, local: placed.get(joint)?.local(point) })
        };
        let mut hit: Option<(f32, &[u32; 3])> = None;
        for t in &mesh.triangles {
            let [a, b, c] = t.map(at);
            if let Some(d) = pierced(from, along, [a, b, c])
                && hit.is_none_or(|(h, _)| d < h)
            {
                hit = Some((d, t));
            }
        }
        if let Some((d, t)) = hit {
            return held(t, add(from, scaled(along, d)));
        }
        let mut near: Option<(f32, u32, f32)> = None;
        for (i, p) in corners.iter().enumerate() {
            let d = dot(sub(*p, from), along);
            let miss = length(sub(add(from, scaled(along, d)), *p)) / d.max(1e-6);
            if d > 0.0 && miss < reach && near.is_none_or(|(m, ..)| miss < m) {
                near = Some((miss, i as u32, d));
            }
        }
        near.and_then(|(_, i, d)| held(&[i], add(from, scaled(along, d))))
    }

    /// How its hands hold a grip.
    fn hold(&self) -> &'static props::Hold {
        match self.shape.map(|s| s.kind) {
            Some(BodyType::RealMan) => &props::MANS,
            Some(BodyType::RealWoman) => &props::WOMANS,
            _ => &props::SIMPLE,
        }
    }

    /// How far its middle knuckle is from its wrist.
    fn reach(&self) -> f32 {
        self.joints.iter().find(|j| j.key == "middle 1").map_or(1.0, |j| length(j.at))
    }

    /// Where `weapon` is as the hand on `side` holds it, its grip in the fist: turned by
    /// `twist` about its grip, and `over` end for end.
    pub fn gripped(&self, placed: &[Placed], side: i8, weapon: Weapon, twist: f32, over: bool) -> Option<Placed> {
        let hand = placed.get(self.joint("hand", side)?)?;
        let hold = self.hold();
        let [x, y, z] = scaled(hold.grip, self.reach() / hold.reach);
        let left = side > 0;
        let at = [if left { x } else { -x }, y, z];
        let half = std::f32::consts::PI;
        // (the right hand's is the left's turned over, which way round as the weapon lies in it)
        let mut turn = match (left, weapon.faces_out()) {
            (true, _) => UNTURNED,
            (_, true) => about([0.0, 1.0, 0.0], half),
            _ => about([0.0, 0.0, 1.0], half),
        };
        if over {
            turn = turned_by(turn, about([1.0, 0.0, 0.0], half));
        }
        turn = turned_by(turn, about([0.0, 0.0, 1.0], twist));
        Some(Placed { at: hand.point(at), turn: normal(turned_by(hand.turn, turn)) })
    }

    /// `pose` with the fingers of the hand on `side` closed on `weapon`.
    pub fn holding(&self, pose: &Pose, side: i8, weapon: Weapon) -> Pose {
        let mut out = pose.clone();
        for (key, turn) in weapon.grip(self.hold()) {
            if let Some(a) = self.joint(key, side).and_then(|i| out.angles.get_mut(i)) {
                *a = turn.map(f32::to_radians);
            }
        }
        self.kept(&out)
    }

    pub fn rest(&self) -> Pose {
        Pose { angles: vec![[0.0; 3]; self.joints.len()] }
    }

    /// `pose` as this figure can hold it: an angle triple for each joint, within its limits.
    pub fn kept(&self, pose: &Pose) -> Pose {
        let angles = self.joints.iter().enumerate();
        Pose { angles: angles.map(|(i, j)| j.kept(pose.angles.get(i).copied().unwrap_or_default())).collect() }
    }

    /// Joint `key` on `side`.
    pub fn joint(&self, key: &str, side: i8) -> Option<usize> {
        self.joints.iter().position(|j| j.key == key && j.side == side)
    }

    /// Where every joint is in `pose`.
    pub fn placed(&self, pose: &Pose) -> Vec<Placed> {
        let mut out: Vec<Placed> = Vec::with_capacity(self.joints.len());
        for (i, j) in self.joints.iter().enumerate() {
            let turn = j.turn(pose.angles.get(i).copied().unwrap_or_default());
            // (a joint comes after its parent)
            let placed = match j.parent.and_then(|p| out.get(p)) {
                Some(p) => Placed { at: p.point(j.at), turn: normal(turned_by(p.turn, turn)) },
                None => Placed { at: j.at, turn },
            };
            out.push(placed);
        }
        out
    }

    /// What the line from `from` along `along` (a unit vector) touches first in `pose`, or passes
    /// nearest to within `reach` times its distance along the line (a finger is wide, and a
    /// figure's fingers are thin).
    pub fn touched(&self, pose: &Pose, from: V3, along: V3, reach: f32) -> Option<Held> {
        let placed = self.placed(pose);
        if self.shape.is_some() {
            return self.touched_mesh(pose, &placed, from, along, reach).and_then(|h| self.turning(&placed, h));
        }
        let mut hit: Option<(f32, Held)> = None;
        let mut near: Option<(f32, Held)> = None;
        for piece in &self.pieces {
            let Some(p) = placed.get(piece.joint) else { continue };
            let (o, d) = (p.local(from), rotate(back(p.turn), along));
            let c = cast(piece, o, d);
            let held = Held { joint: piece.joint, local: add(o, scaled(d, c.at)) };
            if c.hit {
                if hit.is_none_or(|(at, _)| c.at < at) {
                    hit = Some((c.at, held));
                }
            } else if c.miss < reach && near.is_none_or(|(m, _)| c.miss < m) {
                near = Some((c.miss, held));
            }
        }
        self.turning(&placed, hit.or(near).map(|(_, h)| h)?)
    }

    /// `held` by the joint that turns it: what doesn't turn is held by what it is on.
    fn turning(&self, placed: &[Placed], held: Held) -> Option<Held> {
        let mut joint = held.joint;
        while let Some(j) = self.joints.get(joint) {
            let still = j.limits.iter().all(|[lo, hi]| hi - lo < 1e-4);
            match j.parent {
                Some(parent) if still => joint = parent,
                _ => break,
            }
        }
        let at = placed.get(held.joint)?.point(held.local);
        Some(Held { joint, local: placed.get(joint)?.local(at) })
    }

    /// `pose` with the point `held` brought to `target`, or as near as the joints let it: a hand or
    /// foot dragged takes its limb with it, a fingertip its finger, the head half its turn from the
    /// neck. What takes the point nearer or farther than one bone reaches is looked for on the
    /// line of sight from `eye` through `target`. The root doesn't move (the figure is moved then).
    pub fn dragged(&self, pose: &Pose, held: Held, target: V3, eye: V3) -> Pose {
        let mut pose = pose.clone();
        let Some(joint) = self.joints.get(held.joint) else { return pose };
        match joint.part {
            Part::Root => {}
            Part::Alone => {
                // shared out along the back: the joint before it goes part of the way
                if let Some(before) = joint.parent.filter(|_| matches!(joint.key, "chest" | "head")) {
                    self.aim(&mut pose, before, held, target, eye, true, 0.4);
                }
                self.aim(&mut pose, held.joint, held, target, eye, true, 1.0);
            }
            Part::First => self.aim(&mut pose, held.joint, held, target, eye, true, 1.0),
            Part::Hinge | Part::Hand => {
                // the hinges between the point and the limb's first joint
                let mut hinges = Vec::new();
                let mut at = if joint.part == Part::Hand { joint.parent } else { Some(held.joint) };
                let first = loop {
                    let Some((i, j)) = at.and_then(|i| self.joints.get(i).map(|j| (i, j))) else { return pose };
                    if j.part != Part::Hinge {
                        break i;
                    }
                    hinges.push(i);
                    at = j.parent;
                };
                // bent until the point is as far from the first joint as the target is, then aimed;
                // again, as what the first joint can't do changes what is left
                for _ in 0..3 {
                    self.fold(&mut pose, first, &hinges, held, target);
                    self.aim(&mut pose, first, held, target, eye, false, 1.0);
                }
            }
        }
        pose
    }

    /// Bends `hinges` together until `held` is as far from joint `first` as `target` is.
    fn fold(&self, pose: &mut Pose, first: usize, hinges: &[usize], held: Held, target: V3) {
        let Some(pivot) = self.placed(pose).get(first).map(|p| p.at) else { return };
        let wanted = length(sub(target, pivot));
        let reach =
            |pose: &Pose| self.placed(pose).get(held.joint).map_or(0.0, |p| length(sub(p.point(held.local), pivot)));
        let set = |pose: &mut Pose, share: f32| {
            for &h in hinges {
                let Some([_, most]) = self.joints.get(h).map(|j| j.limits[0]) else { continue };
                if let Some(a) = pose.angles.get_mut(h) {
                    a[0] = most * share;
                }
            }
        };
        // straight reaches farthest, folded nearest
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        for _ in 0..18 {
            let mid = (lo + hi) / 2.0;
            set(pose, mid);
            if reach(pose) > wanted {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        set(pose, (lo + hi) / 2.0);
    }

    /// Turns joint `i` so that `held` goes toward `target`, `share` of the way. `sphere`: the
    /// target is where the line of sight meets the ball the point can move on, on the side it is
    /// on now, so that a bone dragged toward its joint points at the viewer rather than stopping.
    fn aim(&self, pose: &mut Pose, i: usize, held: Held, target: V3, eye: V3, sphere: bool, share: f32) {
        let placed = self.placed(pose);
        let (Some(joint), Some(own), Some(on)) = (self.joints.get(i), placed.get(i), placed.get(held.joint)) else {
            return;
        };
        let from = sub(on.point(held.local), own.at);
        let mut to = sub(target, own.at);
        if sphere {
            let sight = unit(sub(target, eye));
            // the line's nearest point to the joint, and how far before or behind it the ball is
            let near = sub(to, scaled(sight, dot(to, sight)));
            let room = dot(from, from) - dot(near, near);
            let depth = room.max(0.0).sqrt() * if dot(from, sight) > 0.0 { 1.0 } else { -1.0 };
            to = add(near, scaled(sight, depth));
        }
        if length(from) < 1e-5 || length(to) < 1e-5 {
            return;
        }
        let whole = between(from, to);
        let turn = if share >= 1.0 {
            whole
        } else {
            normal([whole[0] * share, whole[1] * share, whole[2] * share, whole[3] * share + (1.0 - share)])
        };
        let above = joint.parent.and_then(|p| placed.get(p)).map_or(UNTURNED, |p| p.turn);
        let local = turned_by(back(above), turned_by(turn, own.turn));
        if let Some(a) = pose.angles.get_mut(i) {
            // the angle last held, a whole turn on, is the same turn: the root alone goes that far
            *a = joint.kept(joint.angles(normal(local)));
        }
    }

    /// `pose` with its left and right changed over (a hand's or a head's middle joints lean and
    /// turn the other way).
    pub fn mirrored(&self, pose: &Pose) -> Pose {
        let mut out = pose.clone();
        for (i, j) in self.joints.iter().enumerate() {
            let one_sided = !self.joints.iter().any(|o| o.side == -j.side && o.key == j.key);
            let from = if one_sided { Some(i) } else { self.joint(j.key, -j.side) };
            let a = from.and_then(|f| pose.angles.get(f)).copied().unwrap_or_default();
            if let Some(o) = out.angles.get_mut(i) {
                *o = if j.side == 0 { [a[0], -a[1], -a[2]] } else { a };
            }
        }
        self.kept(&out)
    }

    /// The finger joints on the hand `hand` is, first joints and hinges alike.
    pub fn fingers(&self, hand: usize) -> Vec<usize> {
        let on = |mut i: usize| {
            while let Some(p) = self.joints.get(i).and_then(|j| j.parent) {
                if p == hand {
                    return true;
                }
                i = p;
            }
            false
        };
        (0..self.joints.len()).filter(|&i| self.joints.get(i).is_some_and(|j| j.finger) && on(i)).collect()
    }

    /// The hand `joint` is or is a finger of.
    pub fn hand_of(&self, joint: usize) -> Option<usize> {
        let mut at = Some(joint);
        while let Some((i, j)) = at.and_then(|i| self.joints.get(i).map(|j| (i, j))) {
            if j.key == "hand" {
                return Some(i);
            }
            at = j.parent.filter(|_| j.finger);
        }
        None
    }

    /// How far the fingers on `hand` are curled: 0 straight, 1 a fist.
    pub fn curl(&self, pose: &Pose, hand: usize) -> f32 {
        let (mut sum, mut count) = (0.0, 0.0f32);
        for i in self.fingers(hand) {
            let (Some(j), Some(a)) = (self.joints.get(i), pose.angles.get(i)) else { continue };
            sum += (a[0] / j.limits[0][1].max(1e-3)).clamp(0.0, 1.0);
            count += 1.0;
        }
        sum / count.max(1.0)
    }

    /// Curls every finger on `hand`.
    pub fn set_curl(&self, pose: &mut Pose, hand: usize, curl: f32) {
        for i in self.fingers(hand) {
            if let (Some(j), Some(a)) = (self.joints.get(i), pose.angles.get_mut(i)) {
                a[0] = j.limits[0][1] * curl.clamp(0.0, 1.0);
            }
        }
    }

    /// The smallest box round the figure's joints in `pose`, with room for what is on them.
    pub fn bounds(&self, pose: &Pose) -> (V3, V3) {
        let placed = self.placed(pose);
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        if self.shape.is_some() {
            for p in self.corners(&self.mesh(), pose) {
                for ((l, h), v) in lo.iter_mut().zip(hi.iter_mut()).zip(p) {
                    *l = l.min(v);
                    *h = h.max(v);
                }
            }
        }
        for piece in &self.pieces {
            let Some(p) = placed.get(piece.joint) else { continue };
            let (a, b) = piece.bounds();
            for k in 0..8u8 {
                let pick = |bit: u8, a: f32, b: f32| if k & bit == 0 { a } else { b };
                let c = p.point([pick(1, a[0], b[0]), pick(2, a[1], b[1]), pick(4, a[2], b[2])]);
                for ((l, h), v) in lo.iter_mut().zip(hi.iter_mut()).zip(c) {
                    *l = l.min(v);
                    *h = h.max(v);
                }
            }
        }
        if lo[0] > hi[0] { ([-1.0; 3], [1.0; 3]) } else { (lo, hi) }
    }
}

#[cfg(test)]
const KIND_ALL: [FigureKind; 4] =
    [FigureKind::Body, FigureKind::Hand { left: true }, FigureKind::Hand { left: false }, FigureKind::Head];

#[cfg(test)]
mod tests {
    /// A realistic head is held by its jaw at the chin, on both sides and whatever its surface, and not
    /// under it; dragged down there, its mouth opens.
    #[test]
    fn a_chin_dragged_down_opens_the_mouth() {
        for body in [BodyType::RealMan, BodyType::RealWoman] {
            for surface in [Surface::Planes, Surface::PlanarHead, Surface::Smooth] {
                let shape = BodyShape { kind: body, surface, ..BodyShape::default() };
                let f = Figure::of(FigureKind::Head).shaped(&shape);
                let jaw = f.joint("jaw", 0).unwrap();
                let head = f.placed(&f.rest())[f.joint("head", 0).unwrap()].at;
                let touched =
                    |x: f32, y: f32| f.touched(&f.rest(), add(head, [x, y, 1.0]), [0.0, 0.0, -1.0], 0.0).unwrap();
                for x in [-0.015, 0.0, 0.015] {
                    let held = touched(x, -0.055);
                    assert_eq!(held.joint, jaw, "{body:?} {surface:?} {x}");
                    assert_ne!(touched(x, -0.105).joint, jaw, "{body:?} {surface:?} {x}");
                    let from = f.placed(&f.rest())[jaw].point(held.local);
                    let pose = f.dragged(&f.rest(), held, sub(from, [0.0, 0.02, 0.0]), add(from, [0.0, 0.0, 1.0]));
                    assert!(pose.angles[jaw][0] > 0.1, "{:?}", pose.angles[jaw]);
                }
                // and a whole body's opens as far
                let whole = Figure::of(FigureKind::Body).shaped(&shape);
                assert_eq!(whole.joints[whole.joint("jaw", 0).unwrap()].limits, f.joints[jaw].limits);
            }
        }
    }

    use super::KIND_ALL as KINDS;
    use super::*;

    fn near(a: V3, b: V3, by: f32) -> bool {
        length(sub(a, b)) < by
    }

    #[test]
    fn a_joints_angles_come_back_from_its_turn() {
        for kind in KINDS {
            for j in &Figure::of(kind).joints {
                for k in 0..20u32 {
                    let share = |n: u32| ((k * n) % 19) as f32 / 18.0;
                    let mut a = [0.0; 3];
                    for (n, (v, [lo, hi])) in a.iter_mut().zip(j.limits).enumerate() {
                        *v = lo + (hi - lo) * share([7, 11, 5][n]);
                    }
                    // (past half a turn a swing is told as the shorter one the other way)
                    if (a[0] * a[0] + a[1] * a[1]).sqrt() > 3.0 || a[2].abs() > 3.0 {
                        continue;
                    }
                    let b = j.angles(j.turn(a));
                    assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-2), "{} {a:?} {b:?}", j.key);
                }
            }
        }
    }

    #[test]
    fn joints_axes_are_square_to_each_other_and_parents_come_first() {
        for kind in KINDS {
            for (i, j) in Figure::of(kind).joints.iter().enumerate() {
                let [a, b, c] = j.axes;
                assert!(dot(a, b).abs() < 1e-4 && dot(b, c).abs() < 1e-4 && dot(a, c).abs() < 1e-4, "{}", j.key);
                assert!([a, b, c].iter().all(|v| (length(*v) - 1.0).abs() < 1e-4), "{}", j.key);
                assert!(j.parent.is_none_or(|p| p < i));
                assert!(j.limits.iter().all(|[lo, hi]| *lo <= 0.0 && *hi >= 0.0), "{} can rest", j.key);
            }
        }
    }

    /// A hand dragged goes where it is dragged, the elbow bending, wherever the arm can reach.
    #[test]
    fn a_hand_dragged_takes_its_arm_along() {
        let f = Figure::of(FigureKind::Body);
        for side in [1i8, -1] {
            let hand = f.joint("hand", side).unwrap();
            let shoulder = f.placed(&f.rest())[f.joint("upper-arm", side).unwrap()].at;
            let held = Held { joint: hand, local: [0.0; 3] };
            let s = f32::from(side);
            for way in [[0.3 * s, -0.25, 0.15], [0.1 * s, -0.4, 0.2], [0.05 * s, 0.35, 0.2], [0.0, 0.0, 0.4]] {
                let target = add(shoulder, way);
                let mut pose = f.rest();
                // as a finger drags it: a little at a time
                let from = f.placed(&pose)[hand].at;
                for k in 1..=30 {
                    let t = k as f32 / 30.0;
                    let on = add(scaled(from, 1.0 - t), scaled(target, t));
                    pose = f.dragged(&pose, held, on, add(on, [0.0, 0.0, 5.0]));
                }
                let at = f.placed(&pose)[hand].at;
                assert!(near(at, target, 0.02), "side {side} to {target:?} came to {at:?}");
                assert_eq!(pose, f.kept(&pose), "within what the joints can do");
            }
        }
    }

    #[test]
    fn a_foot_dragged_up_bends_the_knee_the_right_way() {
        let f = Figure::of(FigureKind::Body);
        let foot = f.joint("foot", 1).unwrap();
        let at = f.placed(&f.rest())[foot].at;
        let target = add(at, [0.0, 0.4, 0.25]);
        let pose = f.dragged(&f.rest(), Held { joint: foot, local: [0.0; 3] }, target, [5.0, 1.0, 0.0]);
        let placed = f.placed(&pose);
        assert!(near(placed[foot].at, target, 0.03), "{:?} {target:?}", placed[foot].at);
        // the knee ahead of the line from hip to ankle
        let (hip, knee) = (placed[f.joint("thigh", 1).unwrap()].at, placed[f.joint("shin", 1).unwrap()].at);
        assert!(knee[2] > (hip[2] + placed[foot].at[2]) / 2.0);
    }

    #[test]
    fn a_fingertip_dragged_to_the_palm_curls_its_finger_alone() {
        for left in [true, false] {
            let f = Figure::of(FigureKind::Hand { left });
            let side = if left { 1 } else { -1 };
            let tip = f.joint("index 3", side).unwrap();
            let held = Held { joint: tip, local: [0.015 * f32::from(side), 0.0, 0.0] };
            let palm = f.placed(&f.rest())[f.joint("index 1", side).unwrap()].at;
            let target = add(palm, [0.0, -0.03, 0.0]);
            let mut pose = f.rest();
            let from = f.placed(&pose)[tip].point(held.local);
            for k in 1..=20 {
                let t = k as f32 / 20.0;
                let on = add(scaled(from, 1.0 - t), add(scaled(target, t), [0.0, -0.05 * (t * (1.0 - t)), 0.0]));
                pose = f.dragged(&pose, held, on, add(on, [0.0, 0.0, 1.0]));
            }
            assert!(near(f.placed(&pose)[tip].point(held.local), target, 0.012));
            for (i, a) in pose.angles.iter().enumerate() {
                assert!(f.joints[i].key.starts_with("index") || *a == [0.0; 3], "{} moved", f.joints[i].key);
            }
        }
    }

    #[test]
    fn a_touch_finds_what_is_under_it_and_a_near_miss_the_nearest() {
        let f = Figure::of(FigureKind::Body);
        let pose = f.rest();
        let placed = f.placed(&pose);
        for (key, side) in [("shin", 1), ("upper-arm", -1), ("head", 0), ("chest", 0), ("hand", 1)] {
            let i = f.joint(key, side).unwrap();
            // the middle of its bone, seen from the front
            let bone = match key {
                "shin" => [0.0, -0.2, 0.0],
                "upper-arm" => [-0.14, 0.0, 0.0],
                "hand" => [0.05, 0.0, 0.0],
                _ => [0.0, 0.08, 0.0],
            };
            let at = placed[i].point(bone);
            let held = f.touched(&pose, [at[0], at[1], 4.0], [0.0, 0.0, -1.0], 0.0).expect(key);
            assert_eq!(f.joints[held.joint].key, key);
        }
        // beside the shin, a finger's width off it
        let at = placed[f.joint("shin", 1).unwrap()].point([0.09, -0.2, 0.0]);
        assert!(f.touched(&pose, [at[0], at[1], 4.0], [0.0, 0.0, -1.0], 0.0).is_none());
        let held = f.touched(&pose, [at[0], at[1], 4.0], [0.0, 0.0, -1.0], 0.02).unwrap();
        assert_eq!(f.joints[held.joint].key, "shin");
        // and nothing far away
        assert!(f.touched(&pose, [3.0, 3.0, 4.0], [0.0, 0.0, -1.0], 0.02).is_none());
    }

    #[test]
    fn every_preset_is_within_the_joints_and_mirrors_back() {
        for kind in KINDS {
            let f = Figure::of(kind);
            for name in preset_names(kind) {
                let pose = f.preset(name).unwrap();
                assert_eq!(pose, f.kept(&pose), "{name}");
                assert_eq!(f.mirrored(&f.mirrored(&pose)), pose, "{name}");
            }
        }
        assert!(preset_names(FigureKind::Body).len() > 5);
    }

    #[test]
    fn a_drag_off_the_end_of_reach_stays_a_pose() {
        for kind in KINDS {
            let f = Figure::of(kind);
            for joint in 0..f.joints.len() {
                let held = Held { joint, local: [0.01, 0.01, 0.01] };
                for t in [[9.0, 9.0, -9.0], [0.0; 3], [0.0, 1.4, 0.0], [f32::NAN; 3], [1e30, 0.0, 0.0]] {
                    let pose = f.dragged(&f.rest(), held, t, [0.0, 1.0, 5.0]);
                    assert!(pose.angles.iter().flatten().all(|a| a.is_finite()), "{}", f.joints[joint].key);
                }
            }
        }
    }

    #[test]
    fn meshes_are_closed_and_light_enough_to_turn_on_a_tablet() {
        for kind in KINDS {
            let start = std::time::Instant::now();
            let mesh = Figure::of(kind).mesh();
            println!(
                "{kind:?}: {} corners, {} triangles, {:?}",
                mesh.vertices.len(),
                mesh.triangles.len(),
                start.elapsed()
            );
            assert!(mesh.triangles.len() > 5_000 && mesh.triangles.len() < 250_000);
            // every edge has a triangle on either side, going opposite ways
            let mut edges = std::collections::HashMap::new();
            for t in &mesh.triangles {
                for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    *edges.entry((a, b)).or_insert(0) += 1;
                }
            }
            let open = edges.keys().filter(|(a, b)| !edges.contains_key(&(*b, *a))).count();
            assert_eq!(open, 0, "{kind:?}");
            for v in &mesh.vertices {
                assert!((length(v.normal) - 1.0).abs() < 1e-3);
                assert!(v.position.iter().all(|c| c.is_finite()) && (0.0..=1.0).contains(&v.weight));
            }
        }
    }
}
