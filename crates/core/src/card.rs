//! 3D cards: a drawing made into a card to hold and turn, its metallic paint shining as the
//! device is tilted. A card is a model like any other (see `scene3d.rs`), its mesh made here
//! rather than brought in: painting, layers, undo, lighting, saving and sharing are a model's.

use std::sync::Arc;

use procraft_engine::mesh::Mesh;
use procraft_engine::profile::Profile;
use procraft_gpu::Orbit;

use crate::layers::ThumbnailImage;
use crate::scene3d::{DEFAULT_TEXTURE_SIZE, stretched};
use crate::tilt::{MotionSource, Tilt};
use crate::{CanvasSession, MobileError};

/// The environment a card is lit by until another is chosen: slanting bands of light in front of
/// it, one for metal anywhere on it to catch as it tilts (`tools/env/make_foil.py`).
const CARD_ENVIRONMENT: &str = "foil";

/// How much of the window a new card takes along the side it fills, and the field of view it is
/// seen through (radians): narrow, so that tilting it doesn't throw its near side off the window.
const CARD_SHARE: f32 = 0.84;
const CARD_VIEW: f32 = 0.6;

/// Whether the card `mesh` is one made here of a drawing, not one opened from another app's file.
pub(crate) fn is_ours(mesh: &Mesh) -> bool {
    mesh.parts.iter().map(|p| p.material.as_str()).eq([procraft_engine::card::FRONT, procraft_engine::card::BACK])
}

/// `orbit` seeing all of the card `mesh` in a window `size`.
pub(crate) fn held_up(mesh: &Mesh, orbit: Orbit, size: (u32, u32)) -> Orbit {
    let Some((lo, hi)) = mesh.bounds() else { return orbit };
    let orbit = Orbit { fov: CARD_VIEW, ..orbit };
    let aspect = size.0.max(1) as f32 / size.1.max(1) as f32;
    // the height seen a unit off
    let tall = 2.0 * (orbit.fov_y(aspect) / 2.0).tan();
    let distance = ((hi[0] - lo[0]) / (tall * aspect)).max((hi[1] - lo[1]) / tall) / CARD_SHARE;
    Orbit { distance: distance + (hi[2] - lo[2]) / 2.0, ..orbit }
}

/// The name of the environment a new card is lit by.
#[uniffi::export]
pub fn card_environment() -> String {
    CARD_ENVIRONMENT.to_owned()
}

#[uniffi::export]
impl CanvasSession {
    /// The drawing as a card's front is made of it ([`Self::open_card`]): its
    /// [`Self::canvas_thumbnail`], in sRGB as a model's textures are, whatever profile it is in
    /// (its colours would else be taken for others, duller).
    pub fn card_picture(&self, max_side: u32) -> Option<ThumbnailImage> {
        let mut picture = self.canvas_thumbnail(max_side)?;
        let st = self.shared.lock();
        match crate::colour::display_table(&st.doc, Profile::Srgb) {
            Some(table) => table.apply_rgba(&mut picture.rgba, true),
            None => st.doc.profile.convert_pixels(&mut picture.rgba, Profile::Srgb),
        }
        Some(picture)
    }

    /// A new artwork named `name`: `picture` (a drawing's [`Self::card_picture`]) as the front of a
    /// card, its back blank.
    #[uniffi::constructor]
    pub fn open_card(picture: ThumbnailImage, name: String) -> Result<Arc<CanvasSession>, MobileError> {
        let refused = || MobileError::File { reason: crate::tr("The card couldn't be made.").to_owned() };
        let (obj, mtl) = procraft_engine::card::card(picture.width, picture.height);
        let front = stretched(&picture, DEFAULT_TEXTURE_SIZE).ok_or_else(refused)?;
        let mtl = crate::scene3d::ModelFile { name: procraft_engine::card::MATERIALS.into(), bytes: mtl.into_bytes() };
        let session = Self::open_model(obj.into_bytes(), "card.obj".into(), vec![mtl], name, DEFAULT_TEXTURE_SIZE)?;
        if !session.set_model_texture(0, 0, front) {
            return Err(refused());
        }
        if let Some(scene) = session.shared.lock().scene.as_mut() {
            scene.card = true;
        }
        Ok(session)
    }

    /// Whether the model painted on is a drawing's card.
    pub fn model_is_card(&self) -> bool {
        self.shared.lock().scene.as_ref().is_some_and(|s| s.card)
    }

    /// Whether the model moves with the device's tilt.
    pub fn model_tilts(&self) -> bool {
        self.shared.lock().scene.as_ref().is_some_and(|s| s.tilt.is_some())
    }

    /// Moves the model with the device's tilt from now on ([`Self::model_motion`]), seen as it is
    /// now while the device is held as it is now; or puts it back.
    pub fn set_model_tilts(&self, on: bool) {
        let mut st = self.shared.lock();
        let Some(scene) = st.scene.as_mut() else { return };
        if scene.tilt.is_some() == on {
            return;
        }
        scene.tilt = on.then(Tilt::default);
        scene.lean_to([0.0; 2]);
        self.shared.frame(&mut st);
    }

    /// A motion sensor's reading at `time_ms`, the screen turned `turns` quarter turns from the
    /// device's own way up. The model holds still while it is painted, and for a moment after. A
    /// frame is drawn only if it moved.
    pub fn model_motion(&self, source: MotionSource, values: Vec<f32>, turns: u32, time_ms: f64) {
        let mut st = self.shared.lock();
        let Some(scene) = st.scene.as_mut() else { return };
        // shown flat or in the Lighting Studio there is nothing to move, and nothing drawn yet
        // to lean
        let held = scene.held_still();
        let Some(tilt) = scene.tilt.as_mut() else { return };
        if let Some(lean) = tilt.reading(source, &values, turns, time_ms, held) {
            scene.lean_to(lean);
            self.shared.frame(&mut st);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PointerKind;
    use crate::scene3d::tests::{frame, frame_pixels, painted, sample, shown};

    /// A drawing `w` by `h`: dark blue, its top left quarter red.
    fn drawing(w: u32, h: u32) -> ThumbnailImage {
        let red = |x, y| x < w / 2 && y < h / 2;
        let pixel = |x, y| if red(x, y) { [200, 20, 20, 255] } else { [20, 24, 60, 255] };
        ThumbnailImage {
            width: w,
            height: h,
            rgba: (0..h).flat_map(|y| (0..w).flat_map(move |x| pixel(x, y))).collect(),
        }
    }

    fn environment() -> Vec<u8> {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../android/app/src/main/assets/environments/foil.hdr");
        std::fs::read(path).unwrap()
    }

    /// The device's right side tipped away by `angle`, held for a second from `start`.
    fn tip(s: &CanvasSession, angle: f32, start: f64) {
        let up = vec![-angle.sin() * 9.81, 0.0, angle.cos() * 9.81];
        for i in 0..100 {
            s.model_motion(MotionSource::Gravity, up.clone(), 0, start + f64::from(i) * 10.0);
        }
    }

    fn light(px: &[u8]) -> i32 {
        px.iter().take(3).map(|&c| i32::from(c)).sum()
    }

    /// Keeps `pixels` as a picture in `PROCRAFT_CARD_PICTURES`, if set.
    fn keep(name: &str, side: u32, pixels: &[u8]) {
        if let Ok(dir) = std::env::var("PROCRAFT_CARD_PICTURES") {
            image::save_buffer(format!("{dir}/{name}.png"), pixels, side, side, image::ColorType::Rgba8).unwrap();
        }
    }

    #[test]
    fn a_drawing_becomes_a_card_whose_metal_shines_as_it_tilts() {
        let side = 200;
        let s = CanvasSession::open_card(drawing(320, 200), "Card".into()).unwrap();
        assert_eq!(s.model_info().unwrap().texture_sets, ["Front", "Back"]);
        assert!(s.model_is_card() && !s.model_tilts());
        assert!(is_ours(&s.shared.lock().scene.as_ref().unwrap().mesh));
        assert!(s.take_model_warnings().is_empty());
        if !shown(&s) {
            return;
        }
        assert!(s.set_model_environment(card_environment(), environment()));
        frame(&s, side);
        // the drawing the right way up
        let px = frame_pixels(&s, side);
        let at = |px: &[u8], x: u32, y: u32| px[((y * side + x) * 4) as usize..][..4].to_vec();
        let (red, blue) = (at(&px, 60, 80), at(&px, 140, 120));
        assert!(red[0] > red[2] + 60 && blue[2] > blue[0], "{red:?} {blue:?}");

        // a mirror stroke across the lower half
        s.set_studio_setting("metallic_amount".into(), 1.0);
        s.set_studio_setting("roughness_amount".into(), 0.1);
        s.set_color(1.0, 0.8, 0.3);
        s.stroke_begin(PointerKind::Stylus, vec![sample(50.0, 115.0, 0.0)]);
        s.stroke_end((1..=20).map(|i| sample(50.0 + f32::from(i as u8) * 5.0, 115.0, f64::from(i) * 8.0)).collect());
        frame(&s, side);

        s.set_model_tilts(true);
        tip(&s, 0.0, 10_000.0);
        let flat = frame_pixels(&s, side);
        keep("flat", side, &flat);
        tip(&s, 0.3, 20_000.0);
        let tipped = frame_pixels(&s, side);
        keep("tipped", side, &tipped);
        // the metal's light changes far more than the plain paint's beside it
        let change = |y: u32| {
            let across = 70..130;
            let n = across.len() as i32;
            across.map(|x| (light(&at(&tipped, x, y)) - light(&at(&flat, x, y))).abs()).sum::<i32>() / n
        };
        let (metal, plain) = (change(115), change(135));
        assert!(metal > 2 * plain + 20, "metal {metal}, plain {plain}");

        // turned off, it is seen as it was
        s.set_model_tilts(false);
        let back = frame_pixels(&s, side);
        let off = back.iter().zip(&flat).filter(|(a, b)| a.abs_diff(**b) > 2).count();
        assert!(off < back.len() / 200, "{off}");
    }

    /// The card shows the drawing in its very colours, square on and tilted, lit by the card's
    /// environment, by another or by none yet, and so does paint laid on it, dull or glossy.
    #[test]
    fn a_card_shows_the_drawing_in_its_own_colours() {
        let side = 200;
        let s = CanvasSession::open_card(drawing(320, 200), "Card".into()).unwrap();
        if !shown(&s) {
            return;
        }
        let at = |px: &[u8], x: u32, y: u32| px[((y * side + x) * 4) as usize..][..3].to_vec();
        let same = |what: &str| {
            let px = frame_pixels(&s, side);
            for ((x, y), drawn) in [((60, 80), [200, 20, 20]), ((140, 120), [20, 24, 60]), ((60, 130), [20, 24, 60])] {
                let seen = at(&px, x, y);
                assert!(seen.iter().zip(drawn).all(|(a, b)| a.abs_diff(b) <= 1), "{what}: {seen:?}, drawn {drawn:?}");
            }
        };
        frame(&s, side);
        same("with no environment");
        assert!(s.set_model_environment(card_environment(), environment()));
        frame(&s, side);
        same("square on");
        s.set_model_tilts(true);
        tip(&s, 0.0, 0.0);
        for (k, angle) in [0.15, 0.3].into_iter().enumerate() {
            tip(&s, angle, 10_000.0 * (k + 1) as f64);
            same("tilted");
        }
        s.set_model_tilts(false);
        // plain paint, glossy: its own colour, as it is drawn and once it is laid
        let mut solid = procraft_engine::library::foils().brushes.swap_remove(0);
        solid.set_setting("metallic_amount", 0.0);
        solid.set_setting("roughness_amount", 0.05);
        *s.shared.lock().brush_mut(crate::ToolKind::Paint).unwrap() = solid;
        s.set_brush_size(1.0);
        s.set_brush_opacity(1.0);
        s.set_color(0.2, 0.8, 0.4);
        s.stroke_begin(PointerKind::Stylus, vec![sample(80.0, 115.0, 0.0)]);
        s.stroke_add((1..=20).map(|i| sample(80.0 + f32::from(i as u8) * 2.0, 115.0, f64::from(i) * 8.0)).collect());
        let drawing = at(&frame_pixels(&s, side), 100, 115);
        s.stroke_end(vec![sample(122.0, 115.0, 170.0)]);
        frame(&s, side);
        let laid = at(&frame_pixels(&s, side), 100, 115);
        for (what, seen) in [("as it is drawn", drawing), ("once laid", laid)] {
            assert!(seen.iter().zip([51, 204, 102]).all(|(a, b)| a.abs_diff(b) <= 2), "{what}: {seen:?}");
        }
    }

    /// A glittering brush's burnt edges are for where its second takes paint away: with none drawn
    /// on a card they don't blacken all its paint fades out over.
    #[test]
    fn a_dual_brushs_burnt_edges_leave_no_black_patch_on_a_card() {
        use procraft_engine::document::BlendMode;
        let side = 200;
        let s = CanvasSession::open_card(drawing(320, 200), "Card".into()).unwrap();
        if !shown(&s) {
            return;
        }
        frame(&s, side);
        let mut soft = procraft_engine::brush::Brush { hardness: 0.0, ..procraft_engine::brush::Brush::round_pen() };
        soft.secondary = Some(Box::new(soft.clone()));
        soft.set_setting("burnt_edges", 1.0);
        soft.set_setting("burnt_blend", BlendMode::LinearBurn.id() as f32);
        *s.shared.lock().brush_mut(crate::ToolKind::Paint).unwrap() = soft;
        s.set_brush_size(1.0);
        s.set_color(1.0, 0.9, 0.5);
        let bare = frame_pixels(&s, side);
        s.stroke_begin(PointerKind::Stylus, vec![sample(80.0, 120.0, 0.0)]);
        s.stroke_end((1..=20).map(|i| sample(80.0 + f32::from(i as u8) * 2.0, 120.0, f64::from(i) * 8.0)).collect());
        frame(&s, side);
        let painted = frame_pixels(&s, side);
        let pixels = || bare.as_chunks::<4>().0.iter().zip(painted.as_chunks::<4>().0);
        assert!(pixels().any(|(a, b)| light(b) > light(a) + 60), "nothing painted");
        let darker = pixels().filter(|&(a, b)| light(b) < light(a) - 6).count();
        assert_eq!(darker, 0);
    }

    /// A drawing in another colour profile keeps its look on the card, whose colours are sRGB.
    #[test]
    fn a_wide_drawing_gives_its_card_the_colours_it_shows() {
        let picture = |profile: &str| {
            let s = CanvasSession::new(32, 32);
            assert!(s.set_new_profile(profile.into()));
            s.set_background_color(0.8, 0.3, 0.2, true);
            s.prepare_offscreen().then(|| s.card_picture(32).unwrap().rgba)
        };
        let (Some(plain), Some(wide)) = (picture("sRGB IEC61966-2.1"), picture("Display P3")) else { return };
        assert!(plain[..4].iter().zip([204, 77, 51, 255]).all(|(a, b)| a.abs_diff(b) <= 1), "{:?}", &plain[..4]);
        // the same numbers are a stronger red in Display P3
        let [r, g, b] = Profile::DisplayP3.convert([0.8, 0.3, 0.2], Profile::Srgb).map(|v| (v * 255.0).round() as u8);
        assert!(r > 210, "{r}");
        assert!(wide[..3].iter().zip([r, g, b]).all(|(a, b)| a.abs_diff(b) <= 1), "{:?}, not {r} {g} {b}", &wide[..4]);
    }

    #[test]
    fn painting_holds_a_tilting_card_still_and_it_saves_as_it_rests() {
        let s = CanvasSession::open_card(drawing(200, 320), "Card".into()).unwrap();
        if !shown(&s) {
            return;
        }
        let orbit = |s: &CanvasSession| s.shared.lock().scene.as_ref().and_then(|c| c.view_orbit()).unwrap();
        frame(&s, 200);
        let rest = orbit(&s);
        s.set_model_tilts(true);
        tip(&s, 0.0, 0.0);
        tip(&s, 0.3, 1000.0);
        let leaned = orbit(&s);
        assert!(leaned.eye()[0] < rest.eye()[0] - 1.0, "{:?}", leaned.eye());
        s.stroke_begin(PointerKind::Stylus, vec![sample(95.0, 100.0, 0.0)]);
        tip(&s, -0.3, 2000.0);
        assert_eq!(orbit(&s), leaned);
        s.stroke_end(vec![sample(110.0, 100.0, 60.0)]);
        frame(&s, 200);
        assert!(painted(&s) > 0);

        let dir = std::env::temp_dir().join(format!("procraft-card-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        s.save(dir.to_string_lossy().into_owned()).unwrap();
        let again = CanvasSession::open(dir.to_string_lossy().into_owned()).unwrap();
        assert!(again.model_is_card() && !again.model_tilts());
        assert!(shown(&again));
        frame(&again, 200);
        assert!(orbit(&again).rotation.iter().zip(rest.rotation).all(|(a, b)| (a - b).abs() < 1e-4));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_card_fills_the_window_whichever_way_it_is_held() {
        for (w, h) in [(320, 200), (200, 320), (200, 200)] {
            let s = CanvasSession::open_card(drawing(w, h), "Card".into()).unwrap();
            let st = s.shared.lock();
            let mesh = &st.scene.as_ref().unwrap().mesh;
            for size in [(2560, 1600), (1600, 2560), (1000, 1000)] {
                let orbit = held_up(mesh, Orbit::framing(mesh), size);
                let seen = |x: f32, y: f32| {
                    let (from, along) = orbit.sight(size.0 as f32 * x, size.1 as f32 * y, size.0, size.1);
                    mesh.first_surface(from, along, |_| false).is_some()
                };
                // its long way across the window reaches near the edge, and nothing past it
                assert!(seen(0.09, 0.5) || seen(0.5, 0.09), "{w}x{h} in {size:?}");
                assert!(!seen(0.07, 0.5) && !seen(0.5, 0.07), "{w}x{h} in {size:?}");
            }
        }
    }

    /// A patch of each of the first nine `brushes` (given the card), in `size` (their size dials'),
    /// three to a row, square on and tilted: kept to look at (see [`keep`]) as `name`-0 and on.
    fn patches(name: &str, brushes: impl Fn(&CanvasSession) -> Vec<procraft_engine::brush::Brush>, size: f32) {
        let side = 900;
        let s = CanvasSession::open_card(drawing(1000, 1000), "Card".into()).unwrap();
        assert!(shown(&s));
        s.shared.lock().window_size = (side, side);
        assert!(s.set_model_environment(card_environment(), environment()));
        frame(&s, side);
        let brushes = brushes(&s);
        for source in brushes.iter().flat_map(|b| [&b.metallic, &b.roughness]).filter_map(|m| m.image) {
            while crate::brush_files::fine_source(source).is_none() {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
        for (i, brush) in brushes.iter().take(9).enumerate() {
            *s.shared.lock().brush_mut(crate::ToolKind::Paint).unwrap() = brush.clone();
            s.set_brush_size(size);
            s.set_brush_opacity(1.0);
            let [r, g, b] = [[1.0, 0.72, 0.25], [0.85, 0.87, 0.9], [0.95, 0.45, 0.35]][i % 3];
            s.set_color(r, g, b);
            let (left, top) = (110.0 + 240.0 * (i % 3) as f32, 110.0 + 240.0 * (i / 3) as f32);
            let at = |k: u8| {
                let (row, along) = (k / 8, f32::from(k % 8) / 7.0);
                let along = if row.is_multiple_of(2) { along } else { 1.0 - along };
                sample(left + 20.0 + 160.0 * along, top + 20.0 + 11.0 * f32::from(row), f64::from(k) * 12.0)
            };
            s.stroke_begin(PointerKind::Stylus, vec![at(0)]);
            for k in 1..127 {
                s.stroke_add(vec![at(k)]);
            }
            s.stroke_end(vec![at(127)]);
            frame(&s, side);
        }
        s.set_model_tilts(true);
        for (k, angle) in [0.0f32, 0.12, 0.25, 0.4].into_iter().enumerate() {
            tip(&s, angle, 10_000.0 * (k + 1) as f64);
            keep(&format!("{name}-{k}"), side, &frame_pixels(&s, side));
        }
    }

    #[test]
    #[ignore = "draws pictures to look at"]
    fn the_metallic_brushes_on_a_card() {
        patches("foils", |_| procraft_engine::library::foils().brushes, 0.9);
    }

    /// The brushes of the brush set file `PROCRAFT_CARD_BRUSHES`, to hold ours against.
    #[test]
    #[ignore = "draws pictures to look at"]
    fn a_files_brushes_on_a_card() {
        let Ok(path) = std::env::var("PROCRAFT_CARD_BRUSHES") else { return };
        let bytes = std::fs::read(path).unwrap();
        for skipped in [0, 9] {
            let brushes = |s: &CanvasSession| {
                let set = s.import_brushes(bytes.clone()).unwrap() as usize;
                s.shared.lock().library[set].brushes.iter().skip(skipped).cloned().collect()
            };
            patches(&format!("file{skipped}"), brushes, 0.35);
        }
    }

    /// Gold on a Multiply layer is metal all the same: the layer's mode is for its colour.
    #[test]
    fn a_layers_blend_mode_leaves_its_metal_alone() {
        let s = CanvasSession::open_card(drawing(320, 200), "Card".into()).unwrap();
        if !shown(&s) {
            return;
        }
        s.shared.lock().window_size = (200, 200);
        assert!(s.set_layer_blend(s.layers()[0].id, procraft_engine::document::BlendMode::Multiply.id()));
        *s.shared.lock().brush_mut(crate::ToolKind::Paint).unwrap() =
            procraft_engine::library::foils().brushes[0].clone();
        s.set_brush_size(1.0);
        s.set_brush_opacity(1.0);
        s.stroke_begin(PointerKind::Stylus, vec![sample(60.0, 100.0, 0.0)]);
        s.stroke_end((1..12).map(|i| sample(60.0 + 7.0 * f32::from(i as u8), 100.0, f64::from(i) * 12.0)).collect());
        frame(&s, 200);
        s.set_model_channel(2);
        frame(&s, 200);
        let st = &mut *s.shared.lock();
        let metal = st.canvas.as_mut().unwrap().read_composite(st.gpu.as_ref().unwrap()).unwrap();
        assert!(metal.chunks(4).any(|p| p[0] > 200), "no metal: {:?}", metal.chunks(4).map(|p| p[0]).max());
    }

    /// The card in the artwork file `PROCRAFT_CARD_FILE`, as it opens and with foil and glitter laid
    /// across it, tilted too.
    #[test]
    #[ignore = "draws pictures to look at"]
    fn a_files_card_with_foil_on_it() {
        let Ok(path) = std::env::var("PROCRAFT_CARD_FILE") else { return };
        let side = 900;
        let s = CanvasSession::open_package(path).unwrap();
        assert!(s.model_is_card() && !is_ours(&s.shared.lock().scene.as_ref().unwrap().mesh));
        assert!(shown(&s));
        s.shared.lock().window_size = (side, side);
        let name = s.model_environment().unwrap_or_else(|| "studio".into());
        let light = format!("{}/../../android/app/src/main/assets/environments/{name}.hdr", env!("CARGO_MANIFEST_DIR"));
        assert!(s.set_model_environment(name, std::fs::read(light).unwrap()));
        frame(&s, side);
        keep("card-opened", side, &frame_pixels(&s, side));
        let foils = procraft_engine::library::foils().brushes;
        for (i, foil) in [0, 7, 1].into_iter().enumerate() {
            *s.shared.lock().brush_mut(crate::ToolKind::Paint).unwrap() = foils[foil].clone();
            s.set_brush_size(1.0);
            s.set_brush_opacity(1.0);
            s.set_color(1.0, 0.72, 0.25);
            let at = |k: u8| {
                sample(300.0 + 10.0 * f32::from(k), 330.0 + 90.0 * i as f32 - 2.0 * f32::from(k), f64::from(k) * 12.0)
            };
            s.stroke_begin(PointerKind::Stylus, vec![at(0)]);
            s.stroke_end((1..30).map(at).collect());
            frame(&s, side);
        }
        s.set_model_tilts(true);
        for (k, angle) in [0.0, 0.25].into_iter().enumerate() {
            tip(&s, angle, 10_000.0 * (k + 1) as f64);
            keep(&format!("card-{k}"), side, &frame_pixels(&s, side));
        }
    }

    #[test]
    fn an_empty_picture_makes_no_card() {
        let none = ThumbnailImage { width: 0, height: 0, rgba: Vec::new() };
        assert!(CanvasSession::open_card(none, "Card".into()).is_err());
    }

    /// What a frame costs while a card is painted on, and at rest, printed; what the stroke left
    /// in the card's three textures kept in `PROCRAFT_CARD_PICTURES`, if set.
    #[test]
    #[ignore = "a measurement"]
    fn what_a_painted_frame_costs() {
        let side = 1600;
        // (the texture's side can be set, and strokes carried into it as they are drawn)
        let texture = std::env::var("PROCRAFT_CARD_SIDE").ok().and_then(|v| v.parse().ok());
        let texture = texture.unwrap_or(crate::scene3d::DEFAULT_TEXTURE_SIZE);
        let (obj, mtl) = procraft_engine::card::card(320, 200);
        let mtl = crate::scene3d::ModelFile { name: procraft_engine::card::MATERIALS.into(), bytes: mtl.into_bytes() };
        let s =
            CanvasSession::open_model(obj.into_bytes(), "card.obj".into(), vec![mtl], "Card".into(), texture).unwrap();
        if !shown(&s) {
            return;
        }
        s.shared.lock().scene.as_mut().unwrap().never_live = std::env::var_os("PROCRAFT_CARD_CARRIED").is_some();
        s.shared.lock().window_size = (side, side);
        s.set_model_environment(card_environment(), environment());
        let time = |frames: u16, each: &mut dyn FnMut(u16)| {
            let start = std::time::Instant::now();
            for i in 0..frames {
                each(i);
                frame(&s, side);
            }
            s.shared.lock().gpu.as_ref().unwrap().wait().unwrap();
            start.elapsed().as_secs_f64() * 1000.0 / f64::from(frames)
        };
        for _ in 0..4 {
            frame(&s, side);
        }
        s.set_studio_setting("metallic_amount".into(), 1.0);
        s.set_studio_setting("roughness_amount".into(), 0.2);
        let at = |i: u16| {
            let t = f32::from(i) / 60.0;
            sample(500.0 + 600.0 * t, 800.0 + 150.0 * (t * 9.0).sin(), f64::from(i) * 11.0)
        };
        let start = std::time::Instant::now();
        s.stroke_begin(PointerKind::Stylus, vec![at(0)]);
        println!("the first touch holds the app {:.1} ms", start.elapsed().as_secs_f64() * 1000.0);
        frame(&s, side);
        s.shared.lock().gpu.as_ref().unwrap().wait().unwrap();
        println!("and shows in {:.1} ms", start.elapsed().as_secs_f64() * 1000.0);
        let painting = time(60, &mut |i| s.stroke_add(vec![at(i)]));
        let start = std::time::Instant::now();
        s.stroke_end(vec![at(60)]);
        frame(&s, side);
        s.shared.lock().gpu.as_ref().unwrap().wait().unwrap();
        let lifting = start.elapsed().as_secs_f64() * 1000.0;
        let resting = time(20, &mut |_| ());
        println!("painting {painting:.1} ms a frame, lifting {lifting:.1} ms, at rest {resting:.1} ms");
        // the first strokes and later ones: how long the pen's touch and its lift take
        let ms = |start: std::time::Instant| {
            s.shared.lock().gpu.as_ref().unwrap().wait().unwrap();
            start.elapsed().as_secs_f64() * 1000.0
        };
        for n in 0..5 {
            let start = std::time::Instant::now();
            s.stroke_begin(PointerKind::Stylus, vec![at(n)]);
            frame(&s, side);
            let touch = ms(start);
            for i in 1..30 {
                s.stroke_add(vec![at(n + i)]);
                frame(&s, side);
            }
            ms(start);
            let start = std::time::Instant::now();
            s.stroke_end(vec![at(n + 30)]);
            let ended = start.elapsed().as_secs_f64() * 1000.0;
            frame(&s, side);
            println!("stroke {n}: touching {touch:.1} ms, lifting {:.1} ms ({ended:.1} ms holding the app)", ms(start));
        }
        // under a bar of glass along the top and one down the side, as the interface has them
        let edge = side as f32;
        s.shared.lock().backdrops = vec![[0.0, 0.0, edge, 90.0, 0.0, 1.0], [20.0, 400.0, 100.0, 1200.0, 30.0, 1.0]];
        s.stroke_begin(PointerKind::Stylus, vec![at(0)]);
        frame(&s, side);
        let painting = time(60, &mut |i| s.stroke_add(vec![at(i)]));
        s.stroke_end(vec![at(60)]);
        frame(&s, side);
        let turning = time(20, &mut |i| {
            let mut st = s.shared.lock();
            st.scene.as_mut().unwrap().lean_to([0.002 * f32::from(i), 0.0]);
        });
        println!("under glass: painting {painting:.1} ms a frame, turning {turning:.1} ms");
        for channel in 0..3 {
            s.set_model_channel(channel);
            let mut guard = s.shared.lock();
            let st = &mut *guard;
            let (canvas, gpu) = (st.canvas.as_mut().unwrap(), st.gpu.as_ref().unwrap());
            canvas.render(gpu, &mut st.doc, None);
            let pixels = canvas.read_composite(gpu).unwrap();
            drop(guard);
            keep(&format!("painted-{channel}"), DEFAULT_TEXTURE_SIZE, &pixels);
        }
    }
}
