//! The window's frames drawn in part (`Canvas::window_next` in the GPU crate): a stroke's frames
//! drawn one after another into one picture, each only where it differs from the last, show just
//! what each drawn whole would.

// (the helpers too are the test's)
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use procraft_engine::geom::{Affine, IRect};
use procraft_engine::profile::Profile;
use procraft_engine::view::View;
use procraft_gpu::wgpu;

use crate::{CanvasSession, PenSample, PointerKind};

const WINDOW: (u32, u32) = (640, 400);
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

fn sample(x: f32, y: f32, time_ms: f64) -> PenSample {
    PenSample { x, y, pressure: 0.7, tilt: 0.0, orientation: 0.0, time_ms, roll: 0.0 }
}

fn picture(s: &CanvasSession) -> (wgpu::Texture, wgpu::TextureView) {
    let gpu = s.shared.lock().gpu.clone().unwrap();
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("window"),
        size: wgpu::Extent3d { width: WINDOW.0, height: WINDOW.1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    (texture, view)
}

/// A frame of the window into `window` (which holds the last), then the same drawn whole into
/// `whole`: both alike pixel for pixel, `what` it was. (Wet paint may lay more of itself in the
/// second of them: then once more, until neither has any to lay.) Where the first said it differs
/// from the last.
fn frame(
    s: &CanvasSession,
    window: &(wgpu::Texture, wgpu::TextureView),
    whole: &(wgpu::Texture, wgpu::TextureView),
    what: &str,
) -> Option<IRect> {
    let started = std::time::Instant::now();
    let mut first = None;
    for round in 0..4 {
        let mut st = s.shared.lock();
        st.window_kept = Some(true);
        st.draw_frame(&window.1, FORMAT, WINDOW, Profile::Srgb, started);
        let changed = st.window_changed.take();
        st.draw_frame(&whole.1, FORMAT, WINDOW, Profile::Srgb, started);
        let gpu = st.gpu.clone().unwrap();
        drop(st);
        let first = *first.get_or_insert(changed);
        let read = |t: &wgpu::Texture| procraft_gpu::read_texture(&gpu, t, WINDOW.0, WINDOW.1).unwrap();
        let (part, all) = (read(&window.0), read(&whole.0));
        let differ = part.chunks(4).zip(all.chunks(4)).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i);
        let at: Vec<(u32, u32)> = differ.map(|i| (i as u32 % WINDOW.0, i as u32 / WINDOW.0)).collect();
        if at.is_empty() {
            return first;
        }
        assert!(round < 3, "{what}: {} pixels differ, the first {:?} (drawn {changed:?})", at.len(), at.first());
    }
    first.flatten()
}

#[test]
fn a_strokes_frames_drawn_in_part_show_what_whole_ones_do() {
    let Some(s) = crate::tests::session(512, WINDOW.0) else { return };
    s.resize_window(WINDOW.0, WINDOW.1);
    let (window, whole) = (picture(&s), picture(&s));
    let turned = |scale: f32, turn: f32, e: f32, f: f32| {
        let (c, d) = (scale * turn.cos(), scale * turn.sin());
        View::from_affine(Affine { a: c, b: d, c: -d, d: c, e, f })
    };
    let views = [
        ("fitted", View::fit((512, 512), WINDOW)),
        ("zoomed in", turned(3.0, 0.0, -400.0, -500.0)),
        ("turned", turned(1.3, 0.4, 150.0, -100.0)),
        ("zoomed out", turned(0.3, 0.0, 250.5, 130.25)),
        ("further out, turned", turned(0.22, 1.1, 320.0, 120.0)),
    ];
    let library = s.brush_library();
    let brush = |wanted: &str| {
        let found = library
            .iter()
            .enumerate()
            .find_map(|(i, set)| set.brushes.iter().position(|b| b.name == wanted).map(|j| (i as u32, j as u32)));
        found.unwrap()
    };
    for (name, view) in views {
        // (zoomed out, shown from smaller copies of the canvas too, as on OpenGL ES)
        s.shared.lock().canvas.as_mut().unwrap().show_from_copies(name != "zoomed out");
        for (glass, wanted) in [(false, "Round Pen"), (true, "Ibis"), (true, "Olympus")] {
            let what = format!("{name}, {wanted}, glass {glass}");
            s.shared.lock().view = Some(view);
            let (panels, windows) = if glass {
                (
                    vec![0.0, 0.0, 640.0, 24.0, 0.0, 1.0, 4.0, 100.0, 30.0, 300.0, 8.0, 1.0],
                    vec![8.0, 110.0, 26.0, 200.0, 6.0, 1.0],
                )
            } else {
                (Vec::new(), Vec::new())
            };
            s.set_liquid_glass(glass);
            s.set_glass(panels, windows);
            let (set, index) = brush(wanted);
            s.select_brush(set, index);
            s.set_brush_size(0.1);
            // (the view or the glass new: drawn whole)
            let first = frame(&s, &window, &whole, &what);
            assert!(first.is_none() || wanted == "Olympus", "{what}: the first frame in part");
            // across the middle of the canvas as it shows, out over its edge, and to the glass
            let at = |k: usize| {
                let t = k as f32 / 24.0;
                sample(300.0 - 290.0 * t * t, 200.0 + 60.0 * (t * 6.0).sin(), k as f64 * 8.0)
            };
            s.stroke_begin(PointerKind::Stylus, vec![at(0)]);
            let mut in_part = 0;
            for k in 0..12 {
                s.stroke_add(vec![at(2 * k + 1), at(2 * k + 2)]);
                if let Some(drawn) = frame(&s, &window, &whole, &what) {
                    in_part += 1;
                    let area = i64::from(drawn.width()) * i64::from(drawn.height());
                    assert!(glass || area < 640 * 400 / 2, "{what}: {drawn:?} drawn again");
                }
            }
            s.stroke_end(vec![]);
            assert!(in_part == 12, "{what}: {in_part} of 12 frames in part");
            for _ in 0..3 {
                frame(&s, &window, &whole, &what);
            }
            s.undo();
            frame(&s, &window, &whole, &what);
            // a frame that changes nothing draws nothing
            let still = frame(&s, &window, &whole, &what);
            assert!(still.is_some_and(|r| r.is_empty()), "{what}: {still:?} of a still frame");
        }
    }
    let errors = s.shared.lock().gpu.as_ref().map_or(0, procraft_gpu::Gpu::errors);
    assert_eq!(errors, 0, "GPU validation errors");
}

/// The brush cursor's outline follows the pen over a canvas that doesn't change: drawn where it is,
/// and gone from where it was.
#[test]
fn an_outline_moved_is_drawn_in_part() {
    let Some(s) = crate::tests::session(512, WINDOW.0) else { return };
    s.resize_window(WINDOW.0, WINDOW.1);
    let (window, whole) = (picture(&s), picture(&s));
    frame(&s, &window, &whole, "first");
    for k in 0..6 {
        let (x, y, r) = (200.0 + 25.0 * k as f32, 150.0 + 10.0 * k as f32, 20.0 + k as f32);
        let ring = (0..24).map(|i| (i as f32 / 24.0 * std::f32::consts::TAU).sin_cos());
        let ring = ring.map(|(a, b)| [x + r * a, y + r * b]).collect();
        s.shared.lock().cursor_outline = (vec![ring], 2.0);
        let drawn = frame(&s, &window, &whole, "outline");
        assert!(drawn.is_some_and(|d| !d.is_empty() && d.width() < 120), "{drawn:?}");
    }
    s.shared.lock().cursor_outline = (Vec::new(), 2.0);
    assert!(frame(&s, &window, &whole, "outline gone").is_some_and(|d| !d.is_empty()));
}

/// A model's frames in part too, under panels of glass and beside them: while a stroke is drawn on
/// it, as it is carried into the textures and undone, and whole again once the glass moves.
#[test]
fn a_models_frames_drawn_in_part_show_what_whole_ones_do() {
    for (glass, never_live) in [(false, false), (true, false), (true, true)] {
        let what = format!("glass {glass}, carried as it is drawn {never_live}");
        let model = crate::scene3d::tests::CUBE.as_bytes().to_vec();
        let s = CanvasSession::open_model(model, "cube.obj".into(), Vec::new(), "Cube".into(), 256).unwrap();
        if !crate::scene3d::tests::shown(&s) {
            return;
        }
        s.resize_window(WINDOW.0, WINDOW.1);
        let (window, whole) = (picture(&s), picture(&s));
        s.set_liquid_glass(true);
        if glass {
            let bar = vec![0.0, 0.0, 640.0, 24.0, 0.0, 1.0, 300.0, 150.0, 380.0, 390.0, 8.0, 1.0];
            s.set_glass(bar, vec![8.0, 110.0, 26.0, 200.0, 6.0, 1.0]);
        }
        s.set_brush_size(0.15);
        assert!(frame(&s, &window, &whole, &what).is_none(), "{what}: the first frame in part");
        s.shared.lock().scene.as_mut().unwrap().never_live = never_live;
        // (the first frames settle what a stroke is set up with)
        for _ in 0..3 {
            frame(&s, &window, &whole, &what);
        }
        for stroke in 0..2 {
            let what = format!("{what}, stroke {stroke}");
            let y = 190.0 + 20.0 * stroke as f32;
            let at = |k: usize| sample(230.0 + 6.0 * k as f32, y + 2.0 * k as f32, k as f64 * 8.0);
            s.stroke_begin(PointerKind::Stylus, vec![at(0)]);
            let mut painted = 0;
            for k in 1..14 {
                s.stroke_add(vec![at(k)]);
                let drawn = frame(&s, &window, &whole, &what).expect("in part");
                let area = i64::from(drawn.width()) * i64::from(drawn.height());
                painted += u32::from(area > 0);
                // (the first stroke on a model gives it what a stroke's metal goes in: shown whole)
                let small = glass || area < 640 * 400 / 100 || (stroke == 0 && k == 1);
                assert!(small, "{what}, frame {k}: {drawn:?} drawn again");
            }
            assert!(painted > 4, "{what}: {painted} frames painted");
            s.stroke_end(vec![]);
            for _ in 0..3 {
                assert!(frame(&s, &window, &whole, &what).is_some(), "{what}: whole as it lifted");
            }
        }
        s.undo();
        assert!(frame(&s, &window, &whole, &what).is_some_and(|d| !d.is_empty()), "{what}: undone");
        let still = frame(&s, &window, &whole, &what);
        assert!(still.is_some_and(|r| r.is_empty()), "{what}: {still:?} of a still frame");
        // the glass moved: drawn whole
        s.set_glass(vec![0.0, 0.0, 640.0, 40.0, 0.0, 1.0], Vec::new());
        assert!(frame(&s, &window, &whole, &what).is_none(), "{what}: the glass moved");
        let errors = s.shared.lock().gpu.as_ref().map_or(0, procraft_gpu::Gpu::errors);
        assert_eq!(errors, 0, "GPU validation errors");
    }
}
