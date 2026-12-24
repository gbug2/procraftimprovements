//! A drawing as a card to hold and turn: a thin sheet with rounded corners, its front all of the
//! drawing and its back blank to paint on, as a model file any model is opened from.

use std::f32::consts::FRAC_PI_2;
use std::fmt::Write as _;

/// The card's longer side, its thickness and its corners' radius, in the model's units.
const LONG_SIDE: f32 = 4.0;
const THICKNESS: f32 = 0.045;
const CORNER: f32 = 0.12;
/// How many straight pieces a corner is made of.
const CORNER_PIECES: usize = 8;
/// The strip along the bottom of the back's texture the card's edge is painted in, and the gap
/// between them (texture coordinates).
const EDGE_STRIP: f32 = 0.02;
const EDGE_GAP: f32 = 0.01;

/// The texture sets' names: the front (the drawing), and the back with the edge.
pub const FRONT: &str = crate::message!("Front");
pub const BACK: &str = crate::message!("Back");
/// The materials' file, as the card's OBJ names it.
pub const MATERIALS: &str = "card.mtl";

/// A card for a `width` by `height` drawing: its OBJ, and its material file. The front's texture
/// coordinates run 0 to 1 across the whole drawing.
pub fn card(width: u32, height: u32) -> (String, String) {
    let (w, h) = (width.max(1) as f32, height.max(1) as f32);
    let long = w.max(h);
    // a sliver of a drawing is still a card to hold
    let half = [w, h].map(|side| (side / long * LONG_SIDE / 2.0).max(LONG_SIDE / 40.0));
    let outline = outline(half);
    let count = outline.len();
    let z = THICKNESS / 2.0;

    let mut obj = format!("mtllib {MATERIALS}\n");
    // (writing to a string can't fail)
    for depth in [z, -z] {
        for [x, y] in &outline {
            let _ = writeln!(obj, "v {x} {y} {depth}");
        }
    }
    let across = |[x, y]: [f32; 2]| [(x / half[0] + 1.0) / 2.0, (y / half[1] + 1.0) / 2.0];
    for &p in &outline {
        let [u, v] = across(p);
        let _ = writeln!(obj, "vt {u} {v}");
    }
    // the back, the right way round as the card is turned over
    let below = EDGE_STRIP + EDGE_GAP;
    for &p in &outline {
        let [u, v] = across(p);
        let _ = writeln!(obj, "vt {} {}", 1.0 - u, below + v * (1.0 - below));
    }
    // the edge, all round, its last corner the first again
    for v in [EDGE_STRIP, 0.0] {
        for i in 0..=count {
            let _ = writeln!(obj, "vt {} {v}", i as f32 / count as f32);
        }
    }
    let _ = writeln!(obj, "vn 0 0 1\nvn 0 0 -1");
    for i in 0..count {
        let [x, y] = outward(&outline, i);
        let _ = writeln!(obj, "vn {x} {y} 0");
    }

    let _ = writeln!(obj, "o Front\nusemtl {FRONT}");
    for i in 1..count - 1 {
        let _ = writeln!(obj, "f 1/1/1 {0}/{0}/1 {1}/{1}/1", i + 1, i + 2);
    }
    let _ = writeln!(obj, "o Back\nusemtl {BACK}");
    for i in 1..count - 1 {
        let (a, b, c) = (count + 1, count + i + 2, count + i + 1);
        let _ = writeln!(obj, "f {a}/{a}/2 {b}/{b}/2 {c}/{c}/2");
    }
    let _ = writeln!(obj, "o Edge\nusemtl {BACK}");
    for i in 0..count {
        let next = (i + 1) % count;
        let (top, low) = (2 * count + 1 + i, 3 * count + 2 + i);
        let (n, m) = (i + 3, next + 3);
        let (a, b) = (i + 1, next + 1);
        let _ = writeln!(
            obj,
            "f {a}/{top}/{n} {0}/{low}/{n} {1}/{2}/{m} {b}/{3}/{m}",
            a + count,
            b + count,
            low + 1,
            top + 1
        );
    }

    let mut mtl = String::new();
    // uncoated paper: the metallic paint is what shines
    for name in [FRONT, BACK] {
        let _ = writeln!(mtl, "newmtl {name}\nKd 1 1 1\nPr 0.8\nPm 0");
    }
    (obj, mtl)
}

/// The card's outline, counterclockwise seen from the front.
fn outline(half: [f32; 2]) -> Vec<[f32; 2]> {
    let r = CORNER.min(half[0]).min(half[1]);
    let corners = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
    let mut out: Vec<[f32; 2]> = Vec::with_capacity(4 * (CORNER_PIECES + 1));
    for (quarter, (sx, sy)) in corners.into_iter().enumerate() {
        let middle = [sx * (half[0] - r), sy * (half[1] - r)];
        for i in 0..=CORNER_PIECES {
            let (s, c) = ((quarter as f32 + i as f32 / CORNER_PIECES as f32) * FRAC_PI_2).sin_cos();
            out.push([middle[0] + r * c, middle[1] + r * s]);
        }
    }
    out
}

/// Which way the outline faces at its corner `i`.
fn outward(outline: &[[f32; 2]], i: usize) -> [f32; 2] {
    let n = outline.len();
    let at = |k: usize| outline.get(k % n).copied().unwrap_or_default();
    let (a, b) = (at(i + n - 1), at(i + 1));
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = (dx * dx + dy * dy).sqrt().max(1e-9);
    [dy / length, -dx / length]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::read_obj;

    #[test]
    fn a_card_is_as_wide_as_its_drawing_and_holds_all_of_it() {
        for (w, h) in [(2560, 1600), (1000, 1000), (300, 4000), (1, 8000)] {
            let (obj, mtl) = card(w, h);
            let mesh = read_obj(&obj, Some(&mtl)).unwrap();
            assert_eq!(mesh.parts.iter().map(|p| p.material.as_str()).collect::<Vec<_>>(), [FRONT, BACK]);
            assert!(!mesh.repeats_textures());
            for i in 0..mesh.submeshes.len() {
                assert!(mesh.uv_overlap(i, 512) < 0.01, "{w}x{h} mesh {i}");
            }
            let (lo, hi) = mesh.bounds().unwrap();
            let (sx, sy) = (hi[0] - lo[0], hi[1] - lo[1]);
            assert!((sx.max(sy) - LONG_SIDE).abs() < 1e-3);
            if w > 1 {
                assert!((sx / sy - w as f32 / h as f32).abs() < 0.02 * sx / sy, "{sx} {sy}");
            }
            // looked at from the front, the drawing's top left is at the card's top left
            let hit = mesh.first_surface([sx * -0.4, sy * 0.4, 5.0], [0.0, 0.0, -1.0], |_| false).unwrap();
            assert!((hit.uv[0] - 0.1).abs() < 1e-3 && (hit.uv[1] - 0.9).abs() < 1e-3, "{:?}", hit.uv);
            // from behind, the back's left is on the left
            let hit = mesh.first_surface([sx * 0.4, 0.0, -5.0], [0.0, 0.0, 1.0], |_| false).unwrap();
            assert!((hit.uv[0] - 0.1).abs() < 1e-3, "{:?}", hit.uv);
        }
    }
}
