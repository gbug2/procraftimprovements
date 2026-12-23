//! A skybox of the user's own for a model to be lit by and to mirror: a picture made into a panorama
//! of light. A 360° panorama is taken as it is (Radiance `.hdr`, or a picture twice as wide as tall);
//! six faces laid out as a cross or in a row are wrapped round; any other picture is put in front
//! and, mirrored, behind, so that its sides meet.

use procraft_engine::environment::{Equirect, read_hdr, write_hdr};
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

/// The name of a sky of the user's own among the environments (no asset has it).
pub(crate) const OWN: &str = "own";
/// How wide a sky is kept: as wide as the light is worked out from.
const WIDTH: u32 = 1024;
/// How far a picture's whitest is taken past white: it can't say how bright a lamp or the sun is, and
/// metal without anything bright to mirror looks grey.
const BRIGHTEST: f32 = 6.0;

/// A sky as it is kept with the artwork: a Radiance file.
#[derive(Clone)]
pub(crate) struct Sky {
    pub(crate) hdr: Arc<Vec<u8>>,
    /// The name of its file in the artwork's folder, by what is in it.
    pub(crate) file: String,
}

impl Sky {
    pub(crate) fn new(panorama: &Equirect) -> Sky {
        Sky::kept(write_hdr(panorama))
    }

    pub(crate) fn kept(hdr: Vec<u8>) -> Sky {
        let file = format!("sky-{:016x}.hdr", crate::project::pixels_hash(&hdr));
        Sky { hdr: Arc::new(hdr), file }
    }
}

/// Whether `name` is the file of a sky (and no way to any other file).
pub(crate) fn is_sky_file(name: &str) -> bool {
    name.strip_prefix("sky-")
        .and_then(|n| n.strip_suffix(".hdr"))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The panorama the picture file `bytes` makes; none if it can't be read.
pub(crate) fn panorama(bytes: &[u8]) -> Option<Equirect> {
    if let Some(light) = read_hdr(bytes) {
        return Some(wrapped(light));
    }
    let picture = image::load_from_memory(bytes).ok()?;
    // no bigger than it can be told from the light
    let picture = if picture.width().max(picture.height()) > 4 * WIDTH {
        picture.thumbnail(4 * WIDTH, 4 * WIDTH)
    } else {
        picture
    };
    let rgb = picture.to_rgb8();
    let (width, height) = rgb.dimensions();
    let light = |v: u8| {
        let c = f32::from(v) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let pixels = rgb
        .pixels()
        .map(|p| {
            let c = p.0.map(light);
            let bright = c[0].max(c[1]).max(c[2]);
            let past = ((bright - 0.75) / 0.25).clamp(0.0, 1.0);
            let gain = 1.0 + (BRIGHTEST - 1.0) * past * past;
            c.map(|v| v * gain)
        })
        .collect();
    Some(wrapped(Equirect { width, height, pixels }))
}

/// How a picture is laid out round the sky.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Layout {
    Panorama,
    /// Six faces in a cross lying down: the sides across its middle, top and bottom over and under
    /// the second.
    Cross,
    /// Six faces in a row: right, left, top, bottom, front, back.
    Row,
    Picture,
}

fn layout(e: &Equirect) -> Layout {
    let (w, h) = (e.width, e.height);
    let ratio = w as f32 / h.max(1) as f32;
    if (1.8..=2.2).contains(&ratio) {
        return Layout::Panorama;
    }
    if (5.9..=6.1).contains(&ratio) {
        return Layout::Row;
    }
    // a cross has nothing in its corners, a photo of the same proportions does
    let corner = |cx: u32, cy: u32| {
        let side = w / 4;
        let first = texel(e, cx * side + side / 8, cy * (h / 3) + side / 8);
        (0..64).all(|k| {
            let (x, y) = (side / 8 + (k % 8) * side * 3 / 32, side / 8 + (k / 8) * side * 3 / 32);
            let c = texel(e, cx * side + x, cy * (h / 3) + y);
            c.iter().zip(first).all(|(a, b)| (a - b).abs() < 0.02)
        })
    };
    if (1.31..=1.36).contains(&ratio)
        && [(0, 0), (2, 0), (3, 0), (0, 2), (2, 2), (3, 2)].iter().all(|&(x, y)| corner(x, y))
    {
        return Layout::Cross;
    }
    Layout::Picture
}

fn texel(e: &Equirect, x: u32, y: u32) -> [f32; 3] {
    let i = y.min(e.height.saturating_sub(1)) as usize * e.width as usize + x.min(e.width.saturating_sub(1)) as usize;
    e.pixels.get(i).copied().unwrap_or_default()
}

/// `e` read between its texels at (`x`, `y`), kept within the box `(left, top, width, height)`.
fn between(e: &Equirect, (left, top, width, height): (f32, f32, f32, f32), x: f32, y: f32) -> [f32; 3] {
    let x = (left + x * width - 0.5).clamp(left, (left + width - 1.0).max(left));
    let y = (top + y * height - 0.5).clamp(top, (top + height - 1.0).max(top));
    let (tx, ty) = (x.fract(), y.fract());
    let (right, below) = ((x + 1.0).min(left + width - 1.0) as u32, (y + 1.0).min(top + height - 1.0) as u32);
    let (x, y) = (x as u32, y as u32);
    let mut out = [0.0; 3];
    for (c, share) in [
        (texel(e, x, y), (1.0 - tx) * (1.0 - ty)),
        (texel(e, right, y), tx * (1.0 - ty)),
        (texel(e, x, below), (1.0 - tx) * ty),
        (texel(e, right, below), tx * ty),
    ] {
        for (o, v) in out.iter_mut().zip(c) {
            *o += v * share;
        }
    }
    out
}

/// `e` round the whole sky, [`WIDTH`] wide at most.
fn wrapped(e: Equirect) -> Equirect {
    let layout = layout(&e);
    if layout == Layout::Panorama {
        return e.at_most(WIDTH);
    }
    // halved first until read about a texel at a time
    let across = match layout {
        Layout::Cross => WIDTH,
        Layout::Row => WIDTH * 3 / 2,
        _ => WIDTH / 2,
    };
    let e = if e.width >= across * 2 { e.at_most(across * 2 - 1) } else { e };
    let (w, h) = (e.width as f32, e.height as f32);
    let (width, height) = (WIDTH, WIDTH / 2);
    let mut pixels = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            let (u, v) = ((x as f32 + 0.5) / width as f32, (y as f32 + 0.5) / height as f32);
            pixels.push(match layout {
                Layout::Cross | Layout::Row => {
                    let (face, s, t) = face(u, v);
                    let (left, top, side) = match layout {
                        Layout::Row => ([4.0, 0.0, 5.0, 1.0, 2.0, 3.0].get(face).copied().unwrap_or(0.0), 0.0, w / 6.0),
                        _ => {
                            let place = [(1.0, 1.0), (2.0, 1.0), (3.0, 1.0), (0.0, 1.0), (1.0, 0.0), (1.0, 2.0)];
                            let (x, y) = place.get(face).copied().unwrap_or_default();
                            (x, y, w / 4.0)
                        }
                    };
                    let tall = if layout == Layout::Row { h } else { h / 3.0 };
                    between(&e, (left * side, top * tall, side, tall), s, t)
                }
                // its middle in front (the middle of the panorama), its mirror image behind
                _ => {
                    let across = (u * 2.0 - 0.5).rem_euclid(2.0);
                    between(&e, (0.0, 0.0, w, h), if across > 1.0 { 2.0 - across } else { across }, v)
                }
            });
        }
    }
    Equirect { width, height, pixels }
}

/// The face of a cube the sky at (`u`, `v`) of a panorama is on (front, right, back, left, top,
/// bottom), and where on it, across and down.
fn face(u: f32, v: f32) -> (usize, f32, f32) {
    let (around, down) = ((u - 0.5) * TAU, v * PI);
    let (x, y, z) = (around.sin() * down.sin(), down.cos(), -around.cos() * down.sin());
    let (ax, ay, az) = (x.abs(), y.abs(), z.abs());
    let (face, s, t, far) = if ay >= ax && ay >= az {
        if y > 0.0 { (4, x, -z, ay) } else { (5, x, z, ay) }
    } else if ax >= az {
        if x > 0.0 { (1, z, -y, ax) } else { (3, -z, -y, ax) }
    } else if z < 0.0 {
        (0, x, -y, az)
    } else {
        (2, -x, -y, az)
    };
    let far = far.max(1e-6);
    (face, (s / far * 0.5 + 0.5).clamp(0.0, 1.0), (t / far * 0.5 + 0.5).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32, colour: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
        let picture = image::RgbImage::from_fn(w, h, |x, y| image::Rgb(colour(x, y)));
        let mut out = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    /// The colour `e` has at (`u`, `v`), as which of its three is the brightest (3: all alike).
    fn at(e: &Equirect, u: f32, v: f32) -> usize {
        let c = texel(e, (u * e.width as f32) as u32, (v * e.height as f32) as u32);
        let most = c.iter().copied().fold(0.0, f32::max);
        if c.iter().all(|x| most - x < 0.05) { 3 } else { c.iter().position(|x| *x == most).unwrap() }
    }

    #[test]
    fn a_panorama_stays_as_it_is() {
        let e = panorama(&png(2048, 1024, |x, _| if x < 1024 { [200, 0, 0] } else { [0, 0, 200] })).unwrap();
        assert_eq!((e.width, e.height), (1024, 512));
        assert_eq!((at(&e, 0.25, 0.5), at(&e, 0.75, 0.5)), (0, 2));
        // and one of light is read as light
        let hdr = write_hdr(&Equirect { width: 4, height: 2, pixels: vec![[20.0, 1.0, 1.0]; 8] });
        let e = panorama(&hdr).unwrap();
        assert!((e.pixels[0][0] - 20.0).abs() < 0.2);
        assert!(panorama(b"no picture").is_none());
    }

    #[test]
    fn six_faces_are_wrapped_round() {
        // in a row: right red, left green, top blue, the rest grey
        let row = png(384, 64, |x, _| match x / 64 {
            0 => [180, 0, 0],
            1 => [0, 180, 0],
            2 => [0, 0, 180],
            _ => [90, 90, 90],
        });
        let read = image::load_from_memory(&row).unwrap().to_rgb8();
        // the same faces in a cross
        let of = |face: u32, x: u32, y: u32| read.get_pixel(face * 64 + x % 64, y % 64).0;
        let cross = png(256, 192, |x, y| match (x / 64, y / 64) {
            (0, 1) => of(1, x, y),
            (1, 1) => of(4, x, y),
            (2, 1) => of(0, x, y),
            (3, 1) => of(5, x, y),
            (1, 0) => of(2, x, y),
            (1, 2) => of(3, x, y),
            _ => [0; 3],
        });
        for picture in [row, cross] {
            let e = panorama(&picture).unwrap();
            assert_eq!((e.width, e.height), (1024, 512));
            // front in the middle, right to its right, left to its left, up at the top
            assert_eq!(at(&e, 0.5, 0.5), 3);
            assert_eq!(at(&e, 0.75, 0.5), 0);
            assert_eq!(at(&e, 0.25, 0.5), 1);
            assert_eq!(at(&e, 0.5, 0.02), 2);
        }
    }

    #[test]
    fn any_other_picture_meets_itself() {
        let e = panorama(&png(300, 300, |x, _| if x < 150 { [200, 0, 0] } else { [0, 200, 0] })).unwrap();
        // its left half to the left of the middle, its right half to the right
        assert_eq!((at(&e, 0.4, 0.5), at(&e, 0.6, 0.5)), (0, 1));
        // and nothing jumps where its sides meet their mirror images
        assert_eq!((at(&e, 0.24, 0.5), at(&e, 0.26, 0.5)), (0, 0));
        assert_eq!((at(&e, 0.74, 0.5), at(&e, 0.76, 0.5)), (1, 1));
    }

    #[test]
    fn only_a_sky_s_own_file_is_one() {
        let sky = Sky::new(&Equirect::uniform([1.0; 3]));
        assert!(is_sky_file(&sky.file));
        for name in ["sky-.hdr", "sky-../x.hdr", "model.obj", "sky-12.png"] {
            assert!(!is_sky_file(name), "{name}");
        }
    }
}
