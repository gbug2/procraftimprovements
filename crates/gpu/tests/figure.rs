//! The Poser's figures and models drawn: smooth-edged on nothing, the same in pieces as whole, and
//! drawn again only when something changed.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use procraft_engine::figure::{
    BodyShape, BodyType, Change, Figure, FigureKind, Pose, Quat, Surface, UNTURNED, V3, Weapon, about, rotate,
    turned_by, unit,
};
use procraft_engine::mesh::read_obj;
use procraft_gpu::{FigureLight, FigureLook, FigureView, Gpu, LightKind, PartPicture, read_texture, wgpu};

/// Seen flat from in front, `turn` round, `across` of the figure's units over a `w` × `h` view
/// about `middle`.
fn flat(joints: Vec<(V3, Quat, V3)>, turn: Quat, middle: V3, across: f32, w: u32, h: u32) -> FigureLook {
    let k = 2.0 / across;
    let tall = k * w as f32 / h as f32;
    let row = |axis: V3, k: f32| {
        let a = rotate(turn, axis).map(|c| c * k);
        [a[0], a[1], a[2], -(a[0] * middle[0] + a[1] * middle[1] + a[2] * middle[2])]
    };
    let (x, y, z) = (row([1.0, 0.0, 0.0], k), row([0.0, 1.0, 0.0], tall), row([0.0, 0.0, -1.0], 0.1));
    let mut clip = [[0.0; 4]; 4];
    for (i, c) in clip.iter_mut().enumerate() {
        *c = [x[i], y[i], z[i] + if i == 3 { 0.5 } else { 0.0 }, if i == 3 { 1.0 } else { 0.0 }];
    }
    let eye = rotate(turn, [0.0, 0.0, 9.0]);
    let eye = [eye[0] + middle[0], eye[1] + middle[1], eye[2] + middle[2]];
    FigureLook {
        clip,
        turn,
        eye,
        lights: vec![sun(turn, [-0.67, 0.77, 0.77], [0.86, 0.845, 0.82])],
        sky: 1.0,
        shadows: false,
        round: (middle, across),
        chosen: None,
        chosen_twist: None,
        joints,
        props: Vec::new(),
        convert: None,
    }
}

/// A light from `toward` in the camera's space, as it is turned `turn`.
fn sun(turn: Quat, toward: V3, color: V3) -> FigureLight {
    let way = unit(rotate(turn, toward)).map(|c| -c);
    FigureLight { kind: LightKind::Sun, at: [0.0; 3], way, color, reach: 1.0, cone: [0.3, 0.4] }
}

/// With shadows, for a sheet of them.
fn lit(look: FigureLook) -> FigureLook {
    FigureLook { shadows: std::env::var_os("PROCRAFT_SHADOWS").is_some(), ..look }
}

fn joints(f: &Figure, pose: &Pose) -> Vec<(V3, Quat, V3)> {
    f.carriers(pose).iter().map(|c| (c.now.at, c.now.turn, c.rest)).collect()
}

fn gpu() -> Option<Gpu> {
    Gpu::headless().inspect_err(|e| eprintln!("skipped: {e}")).ok()
}

/// What `picture` gives, on its whole canvas.
fn whole(view: &mut FigureView, gpu: &Gpu, look: &FigureLook, w: u32, h: u32) -> Vec<u8> {
    let mut out = vec![0u8; (w * h * 4) as usize];
    if let Some((r, px)) = view.picture(gpu, look, w, h).unwrap() {
        let row = r.width() as usize * 4;
        for (y, line) in px.chunks_exact(row).enumerate() {
            let at = ((r.y0 as usize + y) * w as usize + r.x0 as usize) * 4;
            out[at..at + row].copy_from_slice(line);
        }
    }
    out
}

#[test]
fn a_figure_is_drawn_on_nothing_with_smooth_edges() {
    let Some(gpu) = gpu() else { return };
    let f = Figure::of(FigureKind::Hand { left: true });
    let mut view = FigureView::figure(&gpu, &f.mesh());
    let (w, h) = (300, 200);
    let look = flat(joints(f, &f.rest()), about([1.0, 0.0, 0.0], -1.5), [0.04, 0.0, 0.0], 0.45, w, h);
    let (r, px) = view.picture(&gpu, &look, w, h).unwrap().unwrap();
    assert_eq!(gpu.errors(), 0);
    assert!(r.x0 > 0 && r.y0 > 0 && r.x1 < w as i32 && r.y1 < h as i32, "within the view: {r:?}");
    let alpha: Vec<u8> = px.chunks_exact(4).map(|p| p[3]).collect();
    assert!(alpha.iter().filter(|a| **a == 255).count() > alpha.len() / 4);
    assert!(alpha.iter().any(|a| (1..255).contains(a)), "its edges are eased");
    assert!(px.chunks_exact(4).all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]), "premultiplied");
    // looked away from, there is nothing
    let mut off = look;
    off.clip[3][0] += 50.0;
    assert!(view.picture(&gpu, &off, w, h).unwrap().is_none());
}

/// A canvas larger than a piece comes together from its pieces without a seam.
#[test]
fn a_large_canvas_comes_from_pieces_as_it_would_whole() {
    let Some(gpu) = gpu() else { return };
    let obj = "v -1 -1 0\nv 1 -1 0\nv 1 1 0\nv -1 1 0\nf 1 2 3 4\n";
    let mesh = procraft_engine::mesh::to_look_at(|| read_obj(obj, None)).unwrap();
    let mut view = FigureView::model(&gpu, &mesh, &[]);
    let (w, h) = (2600, 2300);
    let look = flat(vec![([0.0; 3], UNTURNED, [0.0; 3])], about([0.0, 0.0, 1.0], 0.3), [0.0; 3], 3.2, w, h);
    let px = whole(&mut view, &gpu, &look, w, h);
    assert_eq!(gpu.errors(), 0);
    let alpha = |x: u32, y: u32| px[((y * w + x) * 4 + 3) as usize];
    // a square 2 wide of 3.2 across, turned: its area, with nothing missing where pieces meet
    let area: f64 = px.chunks_exact(4).map(|p| f64::from(p[3]) / 255.0).sum();
    let side = f64::from(w) / 1.6;
    assert!((area - side * side).abs() < side * 2.0, "{area} for {}", side * side);
    assert!((1000..1300).all(|y| alpha(2047, y) == 255 && alpha(2048, y) == 255));
}

#[test]
fn a_frame_with_nothing_changed_lays_the_picture_it_has() {
    let Some(gpu) = gpu() else { return };
    let f = Figure::of(FigureKind::Hand { left: false });
    let mut view = FigureView::figure(&gpu, &f.mesh());
    let (w, h) = (128, 128);
    let format = wgpu::TextureFormat::Bgra8Unorm;
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let onto = target.create_view(&Default::default());
    let look = flat(joints(f, &f.rest()), about([1.0, 0.0, 0.0], -1.5), [-0.04, 0.0, 0.0], 0.45, w, h);
    // smoothed over its first frames, and it says when it is done
    let more: Vec<bool> = (0..8).map(|_| view.show(&gpu, &onto, format, (w, h), &look, 1.0)).collect();
    assert_eq!(more, [true, true, true, true, false, false, false, false]);
    assert_eq!(view.draws(), 5);
    // how much of it shows is only how it is laid
    assert!(!view.show(&gpu, &onto, format, (w, h), &look, 0.5));
    assert_eq!(view.draws(), 5);
    let chosen = FigureLook { chosen: f.joint("hand", -1), ..look };
    assert!(view.show(&gpu, &onto, format, (w, h), &chosen, 1.0));
    assert_eq!(view.draws(), 6);
    let px = read_texture(&gpu, &target, w, h).unwrap();
    // (blue first in this format)
    assert!(px.chunks_exact(4).any(|p| p[0] > 150 && p[2] < 120), "the chosen part is blue");
    assert_eq!(gpu.errors(), 0);
}

#[test]
fn a_model_shows_its_materials_colour_and_its_picture() {
    let Some(gpu) = gpu() else { return };
    let obj = "v -2 -1 0\nv 0 -1 0\nv 0 1 0\nv -2 1 0\nv 2 -1 0\nv 2 1 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\n\
               usemtl red\nf 1/1 2/2 3/3 4/4\nusemtl map\nf 2/1 5/2 6/3 3/4\n";
    let mtl = "newmtl red\nKd 0.9 0.05 0.05\nnewmtl map\nmap_Kd map.png\n";
    let mesh = read_obj(obj, Some(mtl)).unwrap();
    // its top half green, its bottom blue
    let rgba: Vec<u8> = (0..16 * 16).flat_map(|i| if i < 128 { [0, 220, 0, 255] } else { [0, 0, 220, 255] }).collect();
    let mut view = FigureView::model(&gpu, &mesh, &[None, Some(PartPicture { width: 16, height: 16, rgba })]);
    let (w, h) = (200, 100);
    let look = flat(vec![([0.0; 3], UNTURNED, [0.0; 3])], UNTURNED, [0.0; 3], 4.0, w, h);
    let px = whole(&mut view, &gpu, &look, w, h);
    let at = |x: usize, y: usize| <[u8; 4]>::try_from(&px[(y * 200 + x) * 4..][..4]).unwrap();
    let (red, green, blue) = (at(50, 50), at(150, 20), at(150, 80));
    assert!(red[0] > 150 && red[1] < 90, "{red:?}");
    assert!(green[1] > 150 && green[2] < 90, "{green:?}");
    assert!(blue[2] > 150 && blue[1] < 90, "{blue:?}");
    assert_eq!(gpu.errors(), 0);
}

/// A picture much finer than the pixels it falls on shows its mean, not a sparkle of single dots;
/// one as fine as they are keeps every dot.
#[test]
fn a_model_far_off_shows_its_picture_smoothed() {
    let Some(gpu) = gpu() else { return };
    let obj = "v -2 -2 0\nv 2 -2 0\nv 2 2 0\nv -2 2 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nusemtl map\nf 1/1 2/2 3/3 4/4\n";
    let mesh = read_obj(obj, Some("newmtl map\nmap_Kd map.png\n")).unwrap();
    let contrast = |side: u32| {
        // black and white dots in turn
        let rgba = (0..side * side).flat_map(|i| [[0, 0, 0, 255], [255; 4]][((i % side + i / side) % 2) as usize]);
        let picture = PartPicture { width: side, height: side, rgba: rgba.collect() };
        let mut view = FigureView::model(&gpu, &mesh, &[Some(picture)]);
        let look = flat(vec![([0.0; 3], UNTURNED, [0.0; 3])], UNTURNED, [0.0; 3], 4.0, 100, 100);
        let px = whole(&mut view, &gpu, &look, 100, 100);
        let middle = (30..70).flat_map(|y| (30..70).map(move |x| (y * 100 + x) * 4)).map(|i| px[i]);
        middle.clone().max().unwrap() - middle.min().unwrap()
    };
    let (far, near) = (contrast(800), contrast(100));
    assert!(far < 30, "{far} between the dots of a picture eight times as fine as the pixels");
    // (softened a little: a pixel is the mean of a few drawings, each a part of it aside)
    assert!(near > 60, "{near} between the dots of a picture as fine as the pixels");
    assert_eq!(gpu.errors(), 0);
}

/// What is with a figure is drawn where it is put, as large as it is, in front of and behind the
/// figure as it lies; taken away again, it is gone; and a body shaped otherwise is drawn so.
#[test]
fn props_and_shapes_change_what_is_drawn() {
    let Some(gpu) = gpu() else { return };
    let (w, h) = (200, 200);
    let of = |view: &mut FigureView, look: &FigureLook| {
        let px = whole(view, &gpu, look, w, h);
        px.chunks_exact(4).filter(|p| p[3] > 127).count()
    };
    let bat = Weapon::Bat.mesh();
    let mut view = FigureView::nothing(&gpu);
    let mut look = flat(Vec::new(), about([1.0, 0.0, 0.0], 1.57), [0.0, 0.0, 0.3], 2.0, w, h);
    assert_eq!(of(&mut view, &look), 0);
    view.set_props(&gpu, &[(bat.clone(), 0), (bat, 1)]);
    look.props = vec![([0.0; 3], UNTURNED, 1.0), ([0.5, 0.0, 0.0], UNTURNED, 1.0)];
    let two = of(&mut view, &look);
    look.props[1].2 = 0.5;
    let less = of(&mut view, &look);
    assert!(two > 200 && less < two * 3 / 4 && less > two / 2, "{two} {less}");
    view.set_props(&gpu, &[]);
    assert_eq!(of(&mut view, &look), 0);

    let f = Figure::of(FigureKind::Body);
    let mut view = FigureView::figure(&gpu, &f.mesh());
    let look = |f: &Figure| flat(joints(f, &f.rest()), UNTURNED, [0.0, 0.9, 0.0], 2.2, w, h);
    let plain = of(&mut view, &look(f));
    let mut shape = BodyShape::default();
    shape.set(Change::Weight, 1.0);
    let wide = f.shaped(&shape);
    view.reshape(&gpu, &wide.mesh());
    let shaped = of(&mut view, &look(&wide));
    assert!(shaped > plain * 11 / 10, "{plain} {shaped}");
    assert_eq!(gpu.errors(), 0);
}

/// Red only from the left and blue only from the right, by a lamp and a spotlight; and what stands
/// before a light throws its shadow on what is behind.
#[test]
fn lights_colour_what_they_reach_and_throw_shadows() {
    let Some(gpu) = gpu() else { return };
    // a wall, and a board before it
    let board = |x: f32, z: f32, first: u32| {
        let corner = |(a, b)| format!("v {} {} {z}\n", a * x, b * x);
        let corners: String = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(corner).concat();
        format!(
            "{corners}vt 0 0\nf {}/1 {}/1 {}/1\nf {}/1 {}/1 {}/1\n",
            first,
            first + 1,
            first + 2,
            first,
            first + 2,
            first + 3
        )
    };
    let mesh = read_obj(&format!("{}{}", board(1.0, 0.0, 1), board(0.2, 0.5, 5)), None).unwrap();
    let mut view = FigureView::model(&gpu, &mesh, &[]);
    let (w, h) = (128u32, 128u32);
    let mut look = flat(vec![([0.0; 3], UNTURNED, [0.0; 3])], UNTURNED, [0.0; 3], 2.2, w, h);
    look.sky = 0.0;
    look.round = ([0.0; 3], 1.6);
    let of = |view: &mut FigureView, look: &FigureLook, x: f32, y: f32| {
        let px = whole(view, &gpu, look, w, h);
        let at = |v: f32| ((v / 2.2 + 0.5) * w as f32) as usize;
        let i = (at(-y) * w as usize + at(x)) * 4;
        [px[i], px[i + 1], px[i + 2]]
    };
    let lamp = |x: f32, color| FigureLight {
        kind: LightKind::Lamp,
        at: [x, 0.0, 0.5],
        way: [0.0, 0.0, -1.0],
        color,
        reach: 0.6,
        cone: [0.2, 0.3],
    };
    look.lights =
        vec![lamp(-0.8, [1.0, 0.0, 0.0]), FigureLight { kind: LightKind::Spot, ..lamp(0.8, [0.0, 0.0, 1.0]) }];
    let (left, right) = (of(&mut view, &look, -0.8, 0.0), of(&mut view, &look, 0.8, 0.0));
    assert!(left[0] > 150 && left[2] < 60, "{left:?}");
    assert!(right[2] > 150 && right[0] < right[2] / 2, "{right:?}");
    // the lights' colours go to the target's as the pictures' do: with red and blue changed over...
    look.convert = Some([[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]]);
    let over = of(&mut view, &look, -0.8, 0.0);
    assert!(over[2].abs_diff(left[0]) < 3 && over[0].abs_diff(left[2]) < 3, "{left:?} {over:?}");
    look.convert = None;
    let past = of(&mut view, &look, 0.8, 0.6);
    assert!(past[2] < 10, "outside the spotlight's cone: {past:?}");

    // from the front and up to the left: the board's shadow falls down to the right
    for kind in [LightKind::Sun, LightKind::Lamp, LightKind::Spot] {
        let far = [-1.8, 1.8, 1.8 + 0.5];
        let way = unit(far.map(|c| -c));
        look.lights = vec![FigureLight { kind, at: far, way, color: [1.0; 3], reach: 3.0, cone: [0.8, 0.9] }];
        look.shadows = false;
        let (open, clear) = (of(&mut view, &look, 0.45, -0.45), of(&mut view, &look, -0.7, -0.1));
        look.shadows = true;
        let (dark, still) = (of(&mut view, &look, 0.45, -0.45), of(&mut view, &look, -0.7, -0.1));
        assert!(open[0] > 100 && dark[0] < 40, "{kind:?} {open:?} {dark:?}");
        assert!(clear[0].abs_diff(still[0]) < 14, "{kind:?} {clear:?} {still:?}");
    }
    assert_eq!(gpu.errors(), 0);
}

/// Every figure and pose on a sheet, to look at: `PROCRAFT_FIGURES=<file>.rgba` (1920 wide).
#[test]
fn write_figures_to_look_at() {
    let Some(path) = std::env::var_os("PROCRAFT_FIGURES") else { return };
    let gpu = gpu().unwrap();
    let only = std::env::var("PROCRAFT_FIGURE").unwrap_or_default();
    let shape = std::env::var("PROCRAFT_SHAPE").unwrap_or_default();
    let shape = match shape.as_str() {
        "man" => BodyShape { kind: BodyType::RealMan, ..Default::default() },
        "woman" => BodyShape { kind: BodyType::RealWoman, ..Default::default() },
        _ => BodyShape::default(),
    };
    let shape = match std::env::var("PROCRAFT_SURFACE").unwrap_or_default().as_str() {
        "smooth" => BodyShape { surface: Surface::Smooth, ..shape },
        "head" => BodyShape { surface: Surface::PlanarHead, ..shape },
        _ => shape,
    };
    let made = |kind| Figure::of(kind).shaped(&shape);
    let cell = 480u32;
    let mut sheet: Vec<Vec<u8>> = Vec::new();
    let turned = |yaw: f32, pitch: f32| turned_by(about([0.0, 1.0, 0.0], yaw), about([1.0, 0.0, 0.0], -pitch));
    for kind in [FigureKind::Body, FigureKind::Hand { left: true }, FigureKind::Head] {
        if !format!("{kind:?}").contains(&only) {
            continue;
        }
        let f = &made(kind);
        let mut view = FigureView::figure(&gpu, &f.mesh());
        let turns = match kind {
            FigureKind::Hand { .. } => vec![[0.5, 0.5, -0.5, 0.5], [0.5, 0.5, 0.5, -0.5]],
            FigureKind::Head => vec![turned(0.45, 0.05), turned(0.0, 0.0), turned(1.57, 0.0)],
            FigureKind::Body => vec![turned(0.4, 0.05), turned(-2.4, 0.05)],
        };
        for name in procraft_engine::figure::preset_names(kind) {
            let pose = f.preset(name).unwrap();
            for turn in &turns {
                let (lo, hi) = f.bounds(&pose);
                let middle = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
                let across = (0..3).map(|k| hi[k] - lo[k]).fold(0.0f32, f32::max) * 1.1;
                sheet.push(whole(
                    &mut view,
                    &gpu,
                    &lit(flat(joints(f, &pose), *turn, middle, across, cell, cell)),
                    cell,
                    cell,
                ));
            }
        }
    }
    if only == "Mouth" {
        for kind in [FigureKind::Head, FigureKind::Body] {
            let f = &made(kind);
            let mut view = FigureView::figure(&gpu, &f.mesh());
            for open in [0.0, 1.0] {
                let (mut pose, jaw) = (f.rest(), f.joint("jaw", 0).unwrap());
                pose.angles[jaw][0] = f.joints[jaw].limits[0][1] * open;
                let at = f.placed(&pose)[f.joint("head", 0).unwrap()].at;
                for turn in [turned(0.6, 0.05), turned(0.0, -0.3)] {
                    sheet.push(whole(
                        &mut view,
                        &gpu,
                        &lit(flat(joints(f, &pose), turn, at, 0.34, cell, cell)),
                        cell,
                        cell,
                    ));
                }
            }
        }
    }
    if only == "Lights" {
        let f = &made(FigureKind::Head);
        let mut view = FigureView::figure(&gpu, &f.mesh());
        let turn = turned(0.5, 0.05);
        let (lo, hi) = f.bounds(&f.rest());
        let middle = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
        let at = |p: V3| {
            let q = rotate(turn, p.map(|c| c * 0.4));
            [middle[0] + q[0], middle[1] + q[1], middle[2] + q[2]]
        };
        let light = |kind, p: V3, color| FigureLight {
            kind,
            at: at(p),
            way: unit(rotate(turn, p.map(|c| -c))),
            color,
            reach: 0.4,
            cone: [0.3, 0.45],
        };
        for lights in [
            vec![light(LightKind::Sun, [-0.7, 0.7, 0.7], [0.9; 3])],
            vec![
                light(LightKind::Lamp, [-1.0, 0.3, 0.5], [1.0, 0.45, 0.15]),
                light(LightKind::Lamp, [1.0, 0.2, 0.3], [0.1, 0.3, 1.0]),
            ],
            vec![light(LightKind::Spot, [0.2, 1.5, 1.0], [1.6; 3])],
            vec![
                light(LightKind::Spot, [-0.4, -1.2, 0.8], [0.3, 1.0, 0.4]),
                light(LightKind::Sun, [0.9, 0.3, -0.7], [1.2, 0.3, 0.9]),
            ],
        ] {
            let mut look = flat(joints(f, &f.rest()), turn, middle, 0.5, cell, cell);
            look.shadows = true;
            look.round = (middle, 0.3);
            look.sky = 0.4;
            look.lights = lights;
            sheet.push(whole(&mut view, &gpu, &look, cell, cell));
        }
    }
    let boxed = |(lo, hi): (V3, V3)| {
        let middle = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
        (middle, (0..3).map(|k| hi[k] - lo[k]).fold(0.0f32, f32::max) * 1.1)
    };
    let plain = Figure::of(FigureKind::Body);
    if only == "Shapes" {
        let mut view = FigureView::figure(&gpu, &plain.mesh());
        let mut shapes: Vec<BodyShape> = [BodyType::Simple, BodyType::Man, BodyType::Woman]
            .map(|kind| BodyShape { kind, ..Default::default() })
            .into();
        for (kind, changes) in [
            (BodyType::Man, vec![(Change::Muscle, 1.0), (Change::Shoulders, 0.4)]),
            (BodyType::Man, vec![(Change::Weight, 1.0), (Change::Belly, 0.5)]),
            (BodyType::Man, vec![(Change::Weight, -1.0), (Change::Height, 1.0)]),
            (BodyType::Woman, vec![(Change::Chest, 0.8), (Change::Hips, 0.8), (Change::Waist, -0.6)]),
            (BodyType::Woman, vec![(Change::Muscle, 1.0)]),
            (BodyType::Woman, vec![(Change::Weight, 1.0)]),
        ] {
            let mut shape = BodyShape { kind, ..Default::default() };
            changes.into_iter().for_each(|(c, v)| shape.set(c, v));
            shapes.push(shape);
        }
        for shape in shapes {
            let f = plain.shaped(&shape);
            view.reshape(&gpu, &f.mesh());
            let pose = f.preset("standing").unwrap();
            for turn in [turned(0.0, 0.0), turned(0.6, 0.05), turned(1.57, 0.0), turned(3.6, 0.05)] {
                let look = flat(joints(&f, &pose), turn, [0.0, 0.93, 0.0], 2.05, cell, cell);
                sheet.push(whole(&mut view, &gpu, &look, cell, cell));
            }
        }
    }
    if only == "Weapons" {
        for &w in Weapon::ALL {
            let mut view = FigureView::nothing(&gpu);
            view.set_props(&gpu, &[(w.mesh(), 0)]);
            let (middle, across) = boxed(w.mesh().bounds());
            let turn = turned_by(about([1.0, 0.0, 0.0], 1.57), turned(0.35, 0.15));
            let mut look = flat(Vec::new(), turn, middle, across, cell, cell);
            look.props = vec![([0.0; 3], UNTURNED, 1.0)];
            sheet.push(whole(&mut view, &gpu, &look, cell, cell));
        }
    }
    if only == "Held" {
        for &w in Weapon::ALL {
            for left in [true, false] {
                let f = &made(FigureKind::Hand { left });
                let side = if left { 1 } else { -1 };
                let mut view = FigureView::figure(&gpu, &f.mesh());
                view.set_props(&gpu, &[(w.mesh(), f.carrier_count())]);
                let pose = f.holding(&f.rest(), side, w);
                let at = f.gripped(&f.placed(&pose), side, w, 0.0, false).unwrap();
                // from the palm's side, and from ahead
                for turn in [
                    turned_by(about([1.0, 0.0, 0.0], 1.75), turned(0.3, 0.0)),
                    turned_by(about([1.0, 0.0, 0.0], -1.2), turned(0.6, 0.0)),
                ] {
                    let mut look = flat(joints(f, &pose), turn, at.at, 0.36, cell, cell);
                    look.props = vec![(at.at, at.turn, 1.0)];
                    sheet.push(whole(&mut view, &gpu, &look, cell, cell));
                }
            }
        }
    }
    let mut out = Vec::new();
    for row in sheet.chunks(4) {
        for y in 0..cell as usize {
            for k in 0..4 {
                let line = cell as usize * 4;
                match row.get(k) {
                    Some(px) => out.extend(px[y * line..(y + 1) * line].chunks_exact(4).flat_map(|p| {
                        let under = 245 - (u16::from(p[3]) * 245 / 255) as u8;
                        [p[0] + under, p[1] + under, p[2] + under, 255]
                    })),
                    None => out.extend(vec![255; line]),
                }
            }
        }
    }
    std::fs::write(path, out).unwrap();
}
