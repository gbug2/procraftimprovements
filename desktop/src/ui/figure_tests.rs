//! The Poser, a drawing's card and the glass bars as the desktop's window draws them, on a headless
//! GPU; no window opens. `PROCRAFT_DUMP=dir` writes the pictures.

use std::sync::Arc;

use egui::{Event, Modifiers, PointerButton, Pos2, Vec2, pos2, vec2};
use procraft_core::{BodyBuild, CanvasSession, FigureChoice, Plugins, ThumbnailImage, WeaponPlace};

use super::reference_tests::Shot;

/// A picture with colour all over it, for the glass to bend.
fn colours() -> ThumbnailImage {
    let rgba = (0..1000u32 * 1400)
        .flat_map(|i| {
            let (x, y) = (i % 1400, i / 1400);
            let lit = (x / 50 + y / 50) % 2 == 0;
            [(x / 6) as u8, if lit { 190 } else { 120 }, 255 - (y / 5) as u8, 255]
        })
        .collect();
    ThumbnailImage { width: 1400, height: 1000, rgba }
}

/// A drawing of it, open in the window.
fn drawing() -> Option<Shot> {
    let mut shot = shot(CanvasSession::new(1400, 1000))?;
    let _ = shot.session.paste(colours());
    // big enough to lie under the bars
    shot.session.view_gesture(960.0, 600.0, 0.0, 0.0, 1.8, 0.0);
    shot.until("the canvas", |s| s.coloured());
    Some(shot)
}

fn shot(session: Arc<CanvasSession>) -> Option<Shot> {
    let dir = std::env::temp_dir().join(format!("procraft-figure-shots-{}", std::process::id()));
    Shot::of(Plugins::with_bundled(dir.to_string_lossy().into_owned()), session)
}

impl Shot {
    /// The picture's colours show in the middle of the window.
    fn coloured(&self) -> bool {
        let [r, g, b, a] = self.picture().get_pixel(1000, 640).0;
        a == 255 && r.min(g).min(b) < 230
    }

    fn button(&mut self, at: Pos2, button: PointerButton, pressed: bool) {
        self.events.push(Event::PointerButton { pos: at, button, pressed, modifiers: Modifiers::NONE });
        self.frame();
    }

    fn drag(&mut self, from: Pos2, by: Vec2, button: PointerButton) {
        self.events.push(Event::PointerMoved(from));
        self.frame();
        self.button(from, button, true);
        for i in 1..=8 {
            self.events.push(Event::PointerMoved(from + by * (i as f32 / 8.0)));
            self.frame();
        }
        self.button(from + by, button, false);
    }

    fn dots(&self) -> Vec<Pos2> {
        self.session.figure_shown().unwrap().dots.iter().map(|d| pos2(d.x, d.y)).collect()
    }
}

#[test]
fn a_body_is_posed_with_the_pointer_and_put_in_a_layer_of_its_own() {
    let Some(mut shot) = drawing() else { return };
    shot.keep("glass.png");
    let layers = shot.session.layers().len();
    let session = Arc::clone(&shot.session);
    shot.ui.open_poser(&session);
    shot.until("the body", |s| s.session.figure_shown().is_some() && s.ui.poser.busy());
    shot.keep("poser.png");
    let before = shot.dots();
    assert!(before.len() > 10, "{} joints", before.len());
    // a hand pulled down poses the arm alone
    let hand = before.iter().copied().max_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    shot.drag(hand, vec2(-60.0, 160.0), PointerButton::Primary);
    let after = shot.dots();
    let moved = before.iter().zip(&after).filter(|(a, b)| (**a - **b).length() > 3.0).count();
    assert!(moved > 0 && moved < before.len(), "{moved} of {} moved", before.len());
    // the right button moves the whole
    shot.drag(pos2(500.0, 900.0), vec2(80.0, 0.0), PointerButton::Secondary);
    let slid = shot.dots();
    assert!(after.iter().zip(&slid).all(|(a, b)| b.x - a.x > 30.0), "{after:?} {slid:?}");
    // a weapon in its hand
    shot.session.figure_weapon_add("sword".into(), WeaponPlace::RightHand);
    shot.until("the sword", |_| true);
    shot.keep("poser-posed.png");
    // Done
    let done = pos2(1920.0 - 36.0, 32.0);
    shot.events.push(Event::PointerMoved(done));
    shot.frame();
    shot.button(done, PointerButton::Primary, true);
    shot.button(done, PointerButton::Primary, false);
    shot.until("its layer", |s| !s.ui.poser.busy());
    shot.keep("poser-done.png");
    assert_eq!(shot.session.layers().len(), layers + 1);
}

#[test]
fn weapons_are_added_from_the_panel() {
    let Some(mut shot) = drawing() else { return };
    assert!(shot.session.figure_begin(FigureChoice::Weapons, String::new()));
    let session = Arc::clone(&shot.session);
    shot.ui.open_poser(&session);
    shot.until("the poser", |s| s.session.figure_shown().is_some() && s.ui.poser.busy());
    // Weapons in the bar, whose figures begin after the title
    assert!(shot.session.figure_begin(FigureChoice::Weapons, String::new()));
    shot.until("the weapons", |s| s.session.figure_shown().is_some_and(|f| f.choice == Some(FigureChoice::Weapons)));
    shot.keep("poser-weapons.png");
}

#[test]
fn a_card_leans_after_the_pointer() {
    let card = CanvasSession::open_card(colours(), "Test card".into()).unwrap();
    let Some(mut shot) = shot(card) else { return };
    shot.until("the card", |s| s.coloured());
    shot.keep("card.png");
    assert!(shot.session.model_tilts());
    let flat = shot.picture();
    for _ in 0..20 {
        shot.events.push(Event::PointerMoved(pos2(1700.0, 600.0)));
        shot.frame();
    }
    shot.keep("card-leant.png");
    let leant = shot.picture();
    let differ = flat.pixels().zip(leant.pixels()).filter(|(a, b)| a.0[0].abs_diff(b.0[0]) > 24).count();
    assert!(differ > 20_000, "{differ} pixels changed");
}

#[test]
fn the_extra_effects_light_the_glass_and_spring_the_panels_and_can_be_off() {
    let Some(mut shot) = drawing() else { return };
    shot.ui.prefs.extra_effects = false;
    shot.until("plain", |_| true);
    shot.keep("effects-off.png");
    let plain = shot.picture();
    shot.ui.prefs.extra_effects = true;
    let at = pos2(1650.0, 22.0);
    let tap = |shot: &mut Shot, at: Pos2| {
        shot.events.push(Event::PointerMoved(at));
        shot.frame();
        shot.button(at, PointerButton::Primary, true);
        shot.button(at, PointerButton::Primary, false);
    };
    let bar = |a: &image::RgbaImage, b: &image::RgbaImage| {
        let of = |p: &image::RgbaImage| {
            image::imageops::crop_imm(p, 0, 0, 1920, 48).to_image().pixels().map(|p| p.0).collect::<Vec<_>>()
        };
        of(a).iter().zip(of(b)).filter(|(a, b)| a[0].abs_diff(b[0]) > 8).count()
    };
    shot.step = 1.0 / 60.0;
    for _ in 0..40 {
        shot.events.push(Event::PointerMoved(at));
        shot.frame();
    }
    shot.keep("effects-light.png");
    let lit = bar(&plain, &shot.picture());
    assert!(lit > 500, "{lit} pixels of the bar lit");
    // the layers' button: its panel on the way open, and there
    tap(&mut shot, pos2(1788.0, 22.0));
    shot.frame();
    shot.frame();
    shot.keep("effects-opening.png");
    assert!(shot.ui.open.is_some());
    shot.until("the panel", |_| true);
    shot.step = 0.25;
    shot.frame();
    shot.keep("effects-panel.png");
    // off: the glass as it was
    shot.ui.open = None;
    shot.ui.prefs.extra_effects = false;
    shot.events.push(Event::PointerGone);
    shot.until("plain again", |_| true);
    let off = bar(&plain, &shot.picture());
    assert!(off < lit / 4, "{off} pixels still lit, of {lit}");
}

#[test]
fn a_realistic_body_is_shaped_and_lit_by_several_coloured_lights() {
    let Some(mut shot) = drawing() else { return };
    let session = Arc::clone(&shot.session);
    // all of the figure in the window
    session.view_gesture(960.0, 600.0, 0.0, 0.0, 0.55, 0.0);
    shot.ui.open_poser(&session);
    shot.until("the body", |s| s.session.figure_shown().is_some() && s.ui.poser.busy());
    shot.until("its dots", |_| true);
    shot.keep("body-first.png");
    for (name, build) in [("man", BodyBuild::RealisticMan), ("woman", BodyBuild::RealisticWoman)] {
        session.figure_build(build);
        shot.ui.poser.turn_to(false);
        shot.until("it built", |_| true);
        shot.keep(&format!("body-{name}.png"));
    }
    let figure = session.figure_shown().unwrap();
    assert!(figure.build_groups.iter().map(|g| g.sliders.len()).sum::<usize>() >= 20);
    // two more lights, one a spotlight dragged by its handle, in colours
    shot.ui.poser.turn_to(true);
    let before = shot.picture();
    let kinds: Vec<_> = figure.light_kinds.iter().map(|k| k.kind).collect();
    for (kind, colour) in kinds.iter().rev().zip([0xFF2D95, 0x20D5E8]) {
        assert!(session.figure_light_add(*kind));
        session.figure_light_color(colour);
        session.figure_let_go();
    }
    shot.until("the lights", |_| true);
    let handle = |s: &Shot| {
        let f = s.session.figure_shown().unwrap();
        let light = f.lights[f.light.unwrap() as usize].clone();
        pos2(light.x, light.y)
    };
    // (its handle is held in the window, under the bar)
    let from = handle(&shot);
    let seen = from.clamp(pos2(28.0, 92.0), pos2(1580.0, 1170.0));
    shot.drag(seen, vec2(-140.0, 190.0), PointerButton::Primary);
    let to = handle(&shot);
    assert!((to - seen - vec2(-140.0, 190.0)).length() < 30.0, "{from:?} {to:?}");
    shot.until("lit", |_| true);
    shot.keep("lights.png");
    let changed = before.pixels().zip(shot.picture().pixels()).filter(|(a, b)| a.0[1].abs_diff(b.0[1]) > 20).count();
    assert!(changed > 5_000, "{changed}");
    // one undo takes the whole drag back
    session.figure_step(true);
    shot.frame();
    assert!((handle(&shot) - from).length() < 2.0);
}
