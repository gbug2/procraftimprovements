//! The Metallic brushes' surfaces: how rough their metal is from place to place (black polished,
//! white dull), and where a leaf has worn through. Painted on a model its lighting reads them as
//! relief too (see mesh.wgsl), so each is drawn as a height as much as a tone: smooth slopes where
//! the metal is shaped, fine grit where it is only worn.

use super::{TAU, cells, edge, fbm, fbm_xy_finer, field, hash, octaves_more, segment, smooth, value_noise, zoom_of};

/// Metal drawn over an abrasive: long streaks along it, each at its own depth, a few deep
/// scratches among them, and pits.
pub(super) fn brushed(side: usize) -> Vec<u8> {
    let more = octaves_more(side);
    let deep = scratches(44, 0.1, 0.35, 0.05, 5101);
    field(side, |x, y| {
        // streaks at three widths, none running the whole tile
        let broad = fbm_xy_finer(x * 2.0, y * 24.0, (2, 24), 2, 0, 5107);
        let streaks = fbm_xy_finer(x * 5.0, y * 128.0, (5, 128), 1, more, 5113);
        let hairs = fbm_xy_finer(x * 9.0, y * 96.0, (9, 96), 1, more, 5123);
        let marks = worst(&deep, x, y, 0.0011);
        let pits = pits(x, y, 96, 0.93, 5119);
        (0.12 + 0.2 * broad + 0.34 * (streaks - 0.2).max(0.0) + 0.16 * hairs + 0.45 * marks + 0.35 * pits).min(1.0)
    })
}

/// Metal beaten with a round hammer: bowls of every size side by side, polished where the hammer
/// struck and dull along the ridges between, fine pits and scratches over all of it.
pub(super) fn hammered(side: usize) -> Vec<u8> {
    let more = octaves_more(side);
    let nicks = scratches(36, 0.02, 0.08, 6.3, 5201);
    field(side, |x, y| {
        // the bowls' edges pushed about, so that none is a plain polygon
        let push = |seed: u32| (fbm(x * 6.0, y * 6.0, 6, 3, seed) - 0.5) * 0.035;
        let (u, v) = (x + push(5203), y + push(5209));
        let (f1, f2) = dents(u, v, 9, 5227);
        // a round floor rising to the ridge
        let rise = (f1 / (f1 + f2).max(1e-4) * 2.0).clamp(0.0, 1.0);
        let bowl = rise * rise * (0.7 + 0.3 * rise);
        let grit = fbm_xy_finer(x * 64.0, y * 64.0, (64, 64), 2, more, 5231) - 0.5;
        let marks = worst(&nicks, x, y, 0.0012);
        (0.1 + 0.52 * bowl + 0.13 * grit + 0.3 * marks + 0.3 * pits(x, y, 72, 0.9, 5233)).clamp(0.02, 1.0)
    })
}

/// Leaf laid by hand: whole nearly everywhere (white), torn at its overlaps, rubbed through in
/// patches and cracked between them, their edges crisp.
pub(super) fn leaf(side: usize) -> Vec<u8> {
    let (zoom, more) = (zoom_of(side), octaves_more(side));
    let rubs = scratches(70, 0.03, 0.16, 6.3, 5303);
    field(side, |x, y| {
        let push = (fbm(x * 9.0, y * 9.0, 9, 4, 5309) - 0.5) * 0.06;
        let wear = fbm_xy_finer(x * 5.0, y * 5.0, (5, 5), 5, more, 5323);
        let grain = fbm_xy_finer(x * 48.0, y * 48.0, (48, 48), 2, more, 5333);
        // cracks wandering where the leaf is thinnest
        let (f1, f2) = cells(x + push, y - push, 11, 5347);
        let crack = edge((0.055 - (f2 - f1)) * 14.0 * smooth((wear - 0.42) * 7.0), zoom);
        let gone = edge((wear * 0.78 + grain * 0.22 - 0.585) * 16.0 + 0.5, zoom);
        let flecks = pits(x, y, 80, 0.86, 5351);
        let marks = edge(worst(&rubs, x, y, 0.0014) * 1.4 - 0.2, zoom) * smooth((wear - 0.3) * 6.0);
        (1.0 - gone.max(crack).max(flecks).max(marks)).max(0.0)
    })
}

/// Fine grit: flakes of every size packed together, each lying its own way (polished, dull or
/// between), dust between them.
pub(super) fn grit(side: usize) -> Vec<u8> {
    let more = octaves_more(side);
    field(side, |x, y| {
        let coarse = flake(x, y, 40, 5407);
        let fine = flake(x, y, 104, 5413);
        let dust = fbm_xy_finer(x * 96.0, y * 96.0, (96, 96), 1, more, 5417);
        let drift = fbm(x * 4.0, y * 4.0, 4, 3, 5419);
        (0.42 * coarse + 0.3 * fine + 0.28 * dust + 0.12 * (drift - 0.5)).clamp(0.0, 1.0)
    })
}

/// Polished metal that has been handled: nearly even, hairline scratches every way across it,
/// smears where it was wiped.
pub(super) fn polished(side: usize) -> Vec<u8> {
    let lines = scratches(120, 0.04, 0.3, 6.3, 5501);
    field(side, |x, y| {
        let smear = fbm(x * 3.0, y * 5.0, 3, 1, 5503) * 0.5 + super::fbm_xy(x * 3.0, y * 7.0, (3, 7), 4, 5507) * 0.5;
        let marks = worst(&lines, x, y, 0.0009);
        (0.22 + 0.36 * smooth((smear - 0.35) * 2.6) + 0.5 * marks + 0.4 * pits(x, y, 64, 0.95, 5519)).min(1.0)
    })
}

/// [`cells`] with their middles kept apart, so that each has a floor of its own.
fn dents(x: f32, y: f32, n: i32, seed: u32) -> (f32, f32) {
    let (px, py) = (x * n as f32, y * n as f32);
    let (ci, cj) = (px.floor() as i32, py.floor() as i32);
    let (mut f1, mut f2) = (f32::MAX, f32::MAX);
    for j in cj - 2..=cj + 2 {
        for i in ci - 2..=ci + 2 {
            let (wi, wj) = (i.rem_euclid(n), j.rem_euclid(n));
            let (ox, oy) = (0.2 + 0.6 * hash(wi, wj, seed), 0.2 + 0.6 * hash(wi, wj, seed + 1));
            let d = (i as f32 + ox - px).hypot(j as f32 + oy - py);
            (f1, f2) = if d < f1 { (d, f1) } else { (f1, f2.min(d)) };
        }
    }
    (f1, f2)
}

/// A flake to each of `n` cells across: how the one at (`x`, `y`) lies, its edges softened.
fn flake(x: f32, y: f32, n: i32, seed: u32) -> f32 {
    let (px, py) = (x * n as f32, y * n as f32);
    let (ci, cj) = (px.floor() as i32, py.floor() as i32);
    let mut best = (f32::MAX, 0.0);
    for j in cj - 1..=cj + 1 {
        for i in ci - 1..=ci + 1 {
            let (wi, wj) = (i.rem_euclid(n), j.rem_euclid(n));
            let (dx, dy) = (i as f32 + hash(wi, wj, seed) - px, j as f32 + hash(wi, wj, seed + 1) - py);
            let d = dx * dx + dy * dy;
            if d < best.0 {
                // tilted: one side of it higher than the other
                let way = hash(wi, wj, seed + 2) * TAU;
                best = (d, hash(wi, wj, seed + 3) + 0.35 * (dx * way.cos() + dy * way.sin()));
            }
        }
    }
    best.1.clamp(0.0, 1.0)
}

/// Pits scattered over `n` cells across, in the share of them past `rare`, each its own size.
fn pits(x: f32, y: f32, n: i32, rare: f32, seed: u32) -> f32 {
    let (px, py) = (x * n as f32, y * n as f32);
    let (i, j) = (px.floor() as i32, py.floor() as i32);
    let (wi, wj) = (i.rem_euclid(n), j.rem_euclid(n));
    if hash(wi, wj, seed) < rare {
        return 0.0;
    }
    let (ox, oy) = (0.35 + 0.3 * hash(wi, wj, seed + 1), 0.35 + 0.3 * hash(wi, wj, seed + 2));
    let r = 0.06 + 0.24 * hash(wi, wj, seed + 3).powi(3);
    // not round: its edge comes and goes
    let ragged = 0.75 + 0.5 * value_noise(x * 4.0 * n as f32, y * 4.0 * n as f32, 4 * n, seed + 4);
    let d = (px - i as f32 - ox).hypot(py - j as f32 - oy);
    smooth((1.0 - d / (r * ragged)) * 1.6)
}

/// A scratch: its middle, half its length each way, how deep it is.
type Scratch = (f32, f32, f32, f32, f32);

/// `count` scratches from `short` to `long` (shares of the tile), most of them short, their ways
/// spread over `spread` radians about the tile's x axis.
fn scratches(count: i32, short: f32, long: f32, spread: f32, seed: u32) -> Vec<Scratch> {
    (0..count)
        .map(|k| {
            let way = (hash(k, 3, seed) - 0.5) * spread;
            let half = 0.5 * (short + (long - short) * hash(k, 4, seed).powi(2));
            (hash(k, 1, seed), hash(k, 2, seed), way.cos() * half, way.sin() * half, 0.25 + 0.75 * hash(k, 5, seed))
        })
        .collect()
}

/// How deep the deepest of `lines` is at (`x`, `y`), each `wide` either way at its middle and
/// tapering to its ends, read across the tile's wrap.
fn worst(lines: &[Scratch], x: f32, y: f32, wide: f32) -> f32 {
    lines.iter().fold(0.0, |deepest: f32, &(cx, cy, dx, dy, depth)| {
        let (u, v) = (x - cx - (x - cx).round(), y - cy - (y - cy).round());
        // out of reach of the whole line: most are, everywhere
        if u.abs() > dx.abs() + 0.006 || v.abs() > dy.abs() + 0.006 {
            return deepest;
        }
        let (off, along) = segment(u, v, (-dx, -dy), (dx, dy));
        let taper = 1.0 - (2.0 * along - 1.0).powi(4);
        deepest.max(smooth((1.0 - off / (wide * (0.5 + depth))).max(0.0) * 1.5) * depth * taper)
    })
}
