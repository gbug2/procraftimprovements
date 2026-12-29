//! A figure's solid shapes: balls, tapered bones and rounded boxes melted into each other (signed
//! distances), found under a finger by walking along its line of sight, and made into meshes whose
//! corners follow the joints.

use std::sync::atomic::{AtomicUsize, Ordering};

use super::{Joint, Quat, UNTURNED, V3, add, back, cross, dot, length, rotate, scaled, sub, unit};

#[derive(Clone, Copy, Debug)]
pub(super) enum Solid {
    /// An ellipsoid by its half-widths, turned.
    Ball { at: V3, radii: V3, turn: Quat },
    /// A bone from one end to the other, round at both, as thick at each as given.
    Bone { from: V3, to: V3, thick: [f32; 2] },
    /// A box by its half-widths (with its rounding), turned.
    Box { at: V3, half: V3, round: f32, turn: Quat },
}

/// `v` turned back by `turn` (most aren't turned at all).
fn turned_back(turn: Quat, v: V3) -> V3 {
    if turn == UNTURNED { v } else { rotate(back(turn), v) }
}

impl Solid {
    fn distance(&self, p: V3) -> f32 {
        match *self {
            Solid::Ball { at, radii, turn } => {
                let q = turned_back(turn, sub(p, at));
                let a = length([q[0] / radii[0], q[1] / radii[1], q[2] / radii[2]]);
                let b =
                    length([q[0] / (radii[0] * radii[0]), q[1] / (radii[1] * radii[1]), q[2] / (radii[2] * radii[2])]);
                if b < 1e-6 { -radii[0].min(radii[1]).min(radii[2]) } else { a * (a - 1.0) / b }
            }
            Solid::Bone { from, to, thick } => {
                let (ab, ap) = (sub(to, from), sub(p, from));
                let t = (dot(ap, ab) / dot(ab, ab).max(1e-12)).clamp(0.0, 1.0);
                length(sub(ap, scaled(ab, t))) - (thick[0] + (thick[1] - thick[0]) * t)
            }
            Solid::Box { at, half, round, turn } => {
                let q = turned_back(turn, sub(p, at));
                let mut d = [0.0; 3];
                for ((o, c), h) in d.iter_mut().zip(q).zip(half) {
                    *o = c.abs() - (h - round);
                }
                let out = length(d.map(|c| c.max(0.0)));
                out + d[0].max(d[1]).max(d[2]).min(0.0) - round
            }
        }
    }

    /// The box round it.
    fn bounds(&self) -> (V3, V3) {
        match *self {
            Solid::Ball { at, radii, turn } | Solid::Box { at, half: radii, turn, .. } => {
                // turned, no wider than its corners
                let mut reach = [0.0f32; 3];
                for (k, r) in radii.iter().enumerate() {
                    let mut axis = [0.0; 3];
                    if let Some(a) = axis.get_mut(k) {
                        *a = *r;
                    }
                    for (o, c) in reach.iter_mut().zip(rotate(turn, axis)) {
                        *o += c.abs();
                    }
                }
                (sub(at, reach), add(at, reach))
            }
            Solid::Bone { from, to, thick } => {
                let mut lo = [0.0; 3];
                let mut hi = [0.0; 3];
                for (((l, h), a), b) in lo.iter_mut().zip(hi.iter_mut()).zip(from).zip(to) {
                    *l = (a - thick[0]).min(b - thick[1]);
                    *h = (a + thick[0]).max(b + thick[1]);
                }
                (lo, hi)
            }
        }
    }

    /// It with its left and right changed over.
    fn mirrored(self) -> Solid {
        let m = |v: V3| [-v[0], v[1], v[2]];
        let q = |t: Quat| [t[0], -t[1], -t[2], t[3]];
        match self {
            Solid::Ball { at, radii, turn } => Solid::Ball { at: m(at), radii, turn: q(turn) },
            Solid::Bone { from, to, thick } => Solid::Bone { from: m(from), to: m(to), thick },
            Solid::Box { at, half, round, turn } => Solid::Box { at: m(at), half, round, turn: q(turn) },
        }
    }
}

/// A solid added to what is there or cut out of it, melted in over `soft`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Step {
    pub solid: Solid,
    pub cut: bool,
    pub soft: f32,
}

impl Step {
    /// The distance at `p` with this done to what was `d` from it.
    fn on(&self, d: f32, p: V3) -> f32 {
        let e = self.solid.distance(p);
        if d == f32::MAX {
            e
        } else if self.cut {
            -melt(-d, e, self.soft)
        } else {
            melt(d, e, self.soft)
        }
    }

    /// It moved by `by`.
    pub(super) fn moved(self, by: V3) -> Step {
        let solid = match self.solid {
            Solid::Ball { at, radii, turn } => Solid::Ball { at: add(at, by), radii, turn },
            Solid::Bone { from, to, thick } => Solid::Bone { from: add(from, by), to: add(to, by), thick },
            Solid::Box { at, half, round, turn } => Solid::Box { at: add(at, by), half, round, turn },
        };
        Step { solid, ..self }
    }
}

/// The lesser of two distances, eased from one to the other within `k`.
fn melt(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k.max(1e-9);
    a.min(b) - h * h * k * 0.25
}

/// What is on one joint, in the joint's own space.
#[derive(Clone, Debug)]
pub(super) struct Piece {
    pub joint: usize,
    pub steps: Vec<Step>,
}

impl Piece {
    fn distance(&self, p: V3) -> f32 {
        self.steps.iter().fold(f32::MAX, |d, s| s.on(d, p))
    }

    /// The box round it.
    pub(super) fn bounds(&self) -> (V3, V3) {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for s in self.steps.iter().filter(|s| !s.cut) {
            let (a, b) = s.solid.bounds();
            for (((l, h), a), b) in lo.iter_mut().zip(hi.iter_mut()).zip(a).zip(b) {
                *l = l.min(a);
                *h = h.max(b);
            }
        }
        (lo, hi)
    }

    pub(super) fn mirrored(&self, joint: usize) -> Piece {
        Piece { joint, steps: self.steps.iter().map(|s| Step { solid: s.solid.mirrored(), ..*s }).collect() }
    }
}

/// Where a line went by a piece: how far along it, whether it met it, and if not how far off it
/// passed over how far along (the angle it missed by).
pub(super) struct Cast {
    pub at: f32,
    pub hit: bool,
    pub miss: f32,
}

/// Walks along the line from `from` along `along` until it meets `piece` or is past it.
pub(super) fn cast(piece: &Piece, from: V3, along: V3) -> Cast {
    let (lo, hi) = piece.bounds();
    let middle = scaled(add(lo, hi), 0.5);
    let round = length(sub(hi, lo)) / 2.0;
    let ahead = dot(sub(middle, from), along);
    let nearest = length(sub(add(from, scaled(along, ahead)), middle)) - round;
    // passing it well wide: no need to walk
    if ahead + round < 0.0 || nearest > ahead.max(1e-6) * 0.25 {
        return Cast { at: ahead.max(0.0), hit: false, miss: f32::MAX };
    }
    let mut t = (ahead - round * 1.5).max(0.0);
    let end = ahead + round * 1.5;
    let mut best = Cast { at: t, hit: false, miss: f32::MAX };
    for _ in 0..96 {
        let d = piece.distance(add(from, scaled(along, t)));
        if d < 2e-4 {
            return Cast { at: t, hit: true, miss: 0.0 };
        }
        let miss = d / t.max(1e-6);
        if miss < best.miss {
            best = Cast { at: t, hit: false, miss };
        }
        // (a squashed ball's distance is a guess: not all of it at once)
        t += (d * 0.75).max(3e-4);
        if t > end {
            break;
        }
    }
    best
}

/// A corner of a figure's mesh: where it is at rest, and the joints it follows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkinVertex {
    pub position: V3,
    pub normal: V3,
    /// The two joints it follows, and how much of its place is the second's (0 to 1).
    pub joints: [u16; 2],
    pub weight: f32,
    /// Two more, each with how much of the whole is its own (then the first two's is what is left).
    pub also: [(u16, f32); 2],
}

impl SkinVertex {
    /// How much of its place is `joint`'s.
    fn share(&self, joint: usize) -> f32 {
        let of = |j: u16, weight: f32| if usize::from(j) == joint { weight } else { 0.0 };
        of(self.joints[0], 1.0 - self.weight) + of(self.joints[1], self.weight)
    }
}

/// A figure's mesh at rest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SkinnedMesh {
    pub vertices: Vec<SkinVertex>,
    pub triangles: Vec<[u32; 3]>,
}

/// Pieces made one skin.
#[derive(Clone, Debug)]
pub(super) struct Skin {
    pub pieces: Vec<usize>,
    /// Its grid's step.
    pub step: f32,
    /// How far its pieces melt into each other.
    pub soft: f32,
    pub mouth: Option<Mouth>,
}

/// A mouth, made a little open and shut after: its lips have to be apart in the skin, or they'd be
/// one, stretched over it.
#[derive(Clone, Debug)]
pub(super) struct Mouth {
    pub skull: usize,
    pub jaw: usize,
    /// How far the jaw is open as the skin is made.
    pub open: Quat,
    /// What is cut out between the lips then, in the skull's own space.
    pub hollow: Vec<Step>,
}

/// A piece where a skin is made of it.
struct Set<'a> {
    piece: &'a Piece,
    at: V3,
    turn: Quat,
}

impl Set<'_> {
    fn distance(&self, p: V3) -> f32 {
        let q = sub(p, self.at);
        self.piece.distance(turned_back(self.turn, q))
    }

    /// The box round it.
    fn bounds(&self) -> (V3, V3) {
        let (a, b) = self.piece.bounds();
        if self.turn == UNTURNED {
            return (add(a, self.at), add(b, self.at));
        }
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for k in 0..8u8 {
            let c = [
                if k & 1 == 0 { a[0] } else { b[0] },
                if k & 2 == 0 { a[1] } else { b[1] },
                if k & 4 == 0 { a[2] } else { b[2] },
            ];
            for ((l, h), c) in lo.iter_mut().zip(hi.iter_mut()).zip(add(rotate(self.turn, c), self.at)) {
                *l = l.min(c);
                *h = h.max(c);
            }
        }
        (lo, hi)
    }
}

/// The meshes of `skins` as one, at rest.
pub(super) fn skin(joints: &[Joint], pieces: &[Piece], skins: &[Skin]) -> SkinnedMesh {
    // each joint's place at rest (nothing is turned there)
    let mut rest: Vec<V3> = Vec::with_capacity(joints.len());
    for j in joints {
        rest.push(add(j.at, j.parent.and_then(|p| rest.get(p)).copied().unwrap_or_default()));
    }
    let rest = |joint: usize| rest.get(joint).copied().unwrap_or_default();
    let make = |skin: &Skin| {
        let turn = |joint| match &skin.mouth {
            Some(m) if m.jaw == joint => m.open,
            _ => UNTURNED,
        };
        let on = skin.pieces.iter().filter_map(|&i| pieces.get(i));
        let set: Vec<Set<'_>> = on.map(|p| Set { piece: p, at: rest(p.joint), turn: turn(p.joint) }).collect();
        let Some(mouth) = &skin.mouth else {
            return one_skin(&set, skin.step, skin.soft, &[], 0.003);
        };
        let hollow: Vec<Step> = mouth.hollow.iter().map(|s| s.moved(rest(mouth.skull))).collect();
        let mut mesh = one_skin(&set, skin.step, skin.soft, &hollow, 0.002);
        // (far enough that cheeks give gently)
        spread(&mut mesh, mouth, (0.018 / skin.step) as usize);
        turn_back(&mut mesh, mouth.jaw, rest(mouth.jaw), mouth.open);
        mesh
    };
    let made: Vec<SkinnedMesh> = skins.iter().map(make).collect();
    let mut out = SkinnedMesh::default();
    for m in made {
        let first = out.vertices.len() as u32;
        out.vertices.extend(m.vertices);
        out.triangles.extend(m.triangles.iter().map(|t| t.map(|i| i + first)));
    }
    out
}

/// Each corner's neighbours in `mesh`, as where its own begin in one list of them all.
fn neighbours(mesh: &SkinnedMesh) -> (Vec<usize>, Vec<u32>) {
    let mut pairs: Vec<(u32, u32)> =
        mesh.triangles.iter().flat_map(|&[a, b, c]| [(a, b), (b, a), (b, c), (c, b), (c, a), (a, c)]).collect();
    pairs.sort_unstable();
    pairs.dedup();
    let mut first = vec![0usize; mesh.vertices.len() + 1];
    for (a, _) in &pairs {
        if let Some(n) = first.get_mut(*a as usize + 1) {
            *n += 1;
        }
    }
    let mut sum = 0;
    for n in &mut first {
        sum += *n;
        *n = sum;
    }
    (first, pairs.into_iter().map(|(_, b)| b).collect())
}

/// Lets how corners follow the jaw or the skull of `mouth` run out along the skin, `steps` corners
/// or so: along it and not across, so a lip isn't drawn along with the other.
fn spread(mesh: &mut SkinnedMesh, mouth: &Mouth, steps: usize) {
    let (first, near) = neighbours(mesh);
    let of = |j: u16| usize::from(j);
    // (what the neck has a part in stays as it is)
    let own = |v: &SkinVertex| v.joints.iter().all(|&j| of(j) == mouth.skull || of(j) == mouth.jaw);
    let free: Vec<bool> = mesh.vertices.iter().map(own).collect();
    let mut shares: Vec<f32> = mesh
        .vertices
        .iter()
        .map(|v| {
            let (jaw, skull) = (v.share(mouth.jaw), v.share(mouth.skull));
            if jaw + skull > 0.0 { jaw / (jaw + skull) } else { 0.0 }
        })
        .collect();
    for _ in 0..steps * steps / 2 {
        let next = |i: usize, own: f32| {
            let range = first.get(i).copied().unwrap_or(0)..first.get(i + 1).copied().unwrap_or(0);
            let round = near.get(range).unwrap_or_default();
            let sum: f32 = round.iter().filter_map(|&n| shares.get(n as usize)).sum();
            (own + sum) / (round.len() + 1) as f32
        };
        shares = shares
            .iter()
            .zip(&free)
            .enumerate()
            .map(|(i, (&own, free))| if *free { next(i, own) } else { own })
            .collect();
    }
    for ((v, share), free) in mesh.vertices.iter_mut().zip(shares).zip(free) {
        if free {
            v.joints = [mouth.skull as u16, mouth.jaw as u16];
            v.weight = share.clamp(0.0, 1.0);
        }
    }
}

/// Turns what follows `joint` (at `at`) back from the `turn` its skin was made with.
fn turn_back(mesh: &mut SkinnedMesh, joint: usize, at: V3, turn: Quat) {
    for v in &mut mesh.vertices {
        let rest = add(rotate(back(turn), sub(v.position, at)), at);
        let share = v.share(joint);
        v.position = add(scaled(v.position, 1.0 - share), scaled(rest, share));
        if share > 0.98 {
            v.normal = rotate(back(turn), v.normal);
        }
    }
    // where the skin gave, it faces as its triangles now do
    let mut facing = vec![[0.0f32; 3]; mesh.vertices.len()];
    let place = |i: u32| mesh.vertices.get(i as usize).map_or([0.0; 3], |v| v.position);
    for t in &mesh.triangles {
        let [a, b, c] = t.map(place);
        let n = cross(sub(b, a), sub(c, a));
        for i in t {
            if let Some(f) = facing.get_mut(*i as usize) {
                *f = add(*f, n);
            }
        }
    }
    for (v, f) in mesh.vertices.iter_mut().zip(facing) {
        if (0.02..=0.98).contains(&v.share(joint)) && length(f) > 0.0 {
            v.normal = unit(f);
        }
    }
}

/// `make` done for each of 0 to `n`, in order, by as many threads as there are cores: each takes the
/// next as it is done with one, so slow cores hold nothing up.
fn shared_out<T: Send>(n: usize, make: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 8)).min(n);
    if threads < 2 {
        return (0..n).map(make).collect();
    }
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            if i >= n {
                return done;
            }
            done.push((i, make(i)));
        }
    };
    let mut all: Vec<(usize, T)> = std::thread::scope(|s| {
        let running: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
        running.into_iter().filter_map(|r| r.join().ok()).flatten().collect()
    });
    all.sort_by_key(|(i, _)| *i);
    all.into_iter().map(|(_, t)| t).collect()
}

/// How many grid steps a block looked at as one is across.
const BLOCK: usize = 6;

/// The surface of `pieces` (each with its joint's place) as triangles, on a grid of `step`: a
/// corner in every cell the surface goes through, four round every grid edge it crosses.
///
/// `soft`: how far the pieces melt into each other; `cuts`: what is cut out of them all; `firm`: how
/// near a joint's piece a corner has to be to go wholly with it.
fn one_skin(pieces: &[Set<'_>], step: f32, soft: f32, cuts: &[Step], firm: f32) -> SkinnedMesh {
    let distance = |p: V3| {
        let whole = pieces.iter().fold(f32::MAX, |d, piece| {
            let e = piece.distance(p);
            if d == f32::MAX { e } else { melt(d, e, soft) }
        });
        cuts.iter().fold(whole, |d, s| s.on(d, p))
    };
    // (melted into each other, shapes swell a little past their own boxes)
    let margin = step * 3.0 + soft;
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for piece in pieces {
        let (a, b) = piece.bounds();
        for (((l, h), a), b) in lo.iter_mut().zip(hi.iter_mut()).zip(a).zip(b) {
            *l = l.min(a - margin);
            *h = h.max(b + margin);
        }
    }
    if lo[0] > hi[0] {
        return SkinnedMesh::default();
    }
    let n = [0, 1, 2].map(|k: usize| {
        let (l, h) = (lo.get(k).copied().unwrap_or(0.0), hi.get(k).copied().unwrap_or(0.0));
        ((h - l) / step).ceil() as usize + 1
    });
    let place = |x: usize, y: usize, z: usize| add(lo, scaled([x as f32, y as f32, z as f32], step));
    let index = |x: usize, y: usize, z: usize| (z * n[1] + y) * n[0] + x;
    // the distance at each grid point, looked at only in blocks the surface may go through
    let half = BLOCK as f32 * step / 2.0;
    // (a thin cut's distances say too little of how far off it is: all looked at round one)
    let by_a_cut = |p: V3| {
        cuts.iter().any(|c| {
            let (a, b) = c.solid.bounds();
            p.iter().zip(a).zip(b).all(|((p, a), b)| *p > a - half * 2.0 && *p < b + half * 2.0)
        })
    };
    let slab = |k: usize| {
        let bz = k * BLOCK;
        let deep = (bz + BLOCK).min(n[2]) - bz;
        let mut field = vec![step; n[0] * n[1] * deep];
        for by in (0..n[1]).step_by(BLOCK) {
            for bx in (0..n[0]).step_by(BLOCK) {
                let middle = add(place(bx, by, bz), [half; 3]);
                let d = distance(middle);
                // (half a block's diagonal, and again for distances that are guesses)
                let far = d.abs() > half * 1.75 * 1.6 && !by_a_cut(middle);
                for z in 0..deep {
                    for y in by..(by + BLOCK).min(n[1]) {
                        for x in bx..(bx + BLOCK).min(n[0]) {
                            if let Some(f) = field.get_mut(index(x, y, z)) {
                                *f = if far { d } else { distance(place(x, y, bz + z)) };
                            }
                        }
                    }
                }
            }
        }
        field
    };
    let field = shared_out(n[2].div_ceil(BLOCK), slab).concat();
    let at = |x: usize, y: usize, z: usize| field.get(index(x, y, z)).copied().unwrap_or(step);
    let slope = |p: V3| {
        let e = step * 0.3;
        unit([
            distance(add(p, [e, 0.0, 0.0])) - distance(sub(p, [e, 0.0, 0.0])),
            distance(add(p, [0.0, e, 0.0])) - distance(sub(p, [0.0, e, 0.0])),
            distance(add(p, [0.0, 0.0, e])) - distance(sub(p, [0.0, 0.0, e])),
        ])
    };
    // the cells the surface goes through, and about where
    let mut cells: Vec<V3> = Vec::new();
    let mut corner = vec![u32::MAX; field.len()];
    for z in 0..n[2] - 1 {
        for y in 0..n[1] - 1 {
            for x in 0..n[0] - 1 {
                // the middle of where the cell's edges cross the surface
                let (mut sum, mut count) = ([0.0f32; 3], 0.0f32);
                for (a, b) in CELL_EDGES {
                    let (da, db) = (at(x + a[0], y + a[1], z + a[2]), at(x + b[0], y + b[1], z + b[2]));
                    if (da < 0.0) != (db < 0.0) {
                        let t = da / (da - db);
                        let way = |k: usize| {
                            let (a, b) = (a.get(k).copied().unwrap_or(0) as f32, b.get(k).copied().unwrap_or(0) as f32);
                            a + (b - a) * t
                        };
                        sum = add(sum, [way(0), way(1), way(2)]);
                        count += 1.0;
                    }
                }
                if count == 0.0 {
                    continue;
                }
                if let Some(c) = corner.get_mut(index(x, y, z)) {
                    *c = cells.len() as u32;
                }
                cells.push(add(place(x, y, z), scaled(sum, step / count)));
            }
        }
    }
    let vertex = |mut p: V3| {
        // brought onto the surface itself, no farther than its own cell
        p = sub(p, scaled(slope(p), distance(p).clamp(-step * 0.5, step * 0.5)));
        let (joints, weight) = follows(pieces, p, firm);
        SkinVertex { position: p, normal: slope(p), joints, weight, also: [(0, 0.0); 2] }
    };
    const RUN: usize = 512;
    let run = |k: usize| cells.iter().skip(k * RUN).take(RUN).map(|&p| vertex(p)).collect::<Vec<_>>();
    let mut out = SkinnedMesh { vertices: shared_out(cells.len().div_ceil(RUN), run).concat(), triangles: Vec::new() };
    // the four cells round each edge the surface crosses, facing out
    let cell = |x: usize, y: usize, z: usize| corner.get(index(x, y, z)).copied().unwrap_or(u32::MAX);
    for z in 1..n[2] - 1 {
        for y in 1..n[1] - 1 {
            for x in 1..n[0] - 1 {
                let inside = at(x, y, z) < 0.0;
                let mut quad = |crossed: bool, c: [u32; 4]| {
                    if crossed && c.iter().all(|i| *i != u32::MAX) {
                        let [a, b, d, e] = if inside { c } else { [c[3], c[2], c[1], c[0]] };
                        out.triangles.extend([[a, b, d], [a, d, e]]);
                    }
                };
                let crosses = |d: f32| (d < 0.0) != inside;
                quad(
                    crosses(at(x + 1, y, z)),
                    [cell(x, y - 1, z - 1), cell(x, y, z - 1), cell(x, y, z), cell(x, y - 1, z)],
                );
                quad(
                    crosses(at(x, y + 1, z)),
                    [cell(x - 1, y, z - 1), cell(x - 1, y, z), cell(x, y, z), cell(x, y, z - 1)],
                );
                quad(
                    crosses(at(x, y, z + 1)),
                    [cell(x - 1, y - 1, z), cell(x, y - 1, z), cell(x, y, z), cell(x - 1, y, z)],
                );
            }
        }
    }
    out
}

/// A cell's edges, by the corners at their ends.
const CELL_EDGES: [([usize; 3], [usize; 3]); 12] = [
    ([0, 0, 0], [1, 0, 0]),
    ([0, 1, 0], [1, 1, 0]),
    ([0, 0, 1], [1, 0, 1]),
    ([0, 1, 1], [1, 1, 1]),
    ([0, 0, 0], [0, 1, 0]),
    ([1, 0, 0], [1, 1, 0]),
    ([0, 0, 1], [0, 1, 1]),
    ([1, 0, 1], [1, 1, 1]),
    ([0, 0, 0], [0, 0, 1]),
    ([1, 0, 0], [1, 0, 1]),
    ([0, 1, 0], [0, 1, 1]),
    ([1, 1, 0], [1, 1, 1]),
];

/// The two joints whose pieces `p` is nearest, and how much of it goes with the second.
fn follows(pieces: &[Set<'_>], p: V3, firm: f32) -> ([u16; 2], f32) {
    let pull = |piece: &Set<'_>| {
        let d = piece.distance(p).max(0.0) + firm;
        1.0 / (d * d)
    };
    let (mut first, mut second) = ((0u16, 0.0f32), (0u16, 0.0f32));
    for piece in pieces {
        let w = (piece.piece.joint as u16, pull(piece));
        if w.1 > first.1 {
            second = first;
            first = w;
        } else if w.1 > second.1 {
            second = w;
        }
    }
    if second.1 <= 0.0 {
        return ([first.0, first.0], 0.0);
    }
    ([first.0, second.0], second.1 / (first.1 + second.1))
}
