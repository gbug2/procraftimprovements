//! Tilt to view on the desktop: a computer has no sensor to tell a tilt, so the model leans after
//! the pointer as it crosses the window, its metal catching the light as a tablet's does in the
//! hand. What the core is told is the gravity a device tilted so would feel (`tilt.rs` in the core,
//! which eases it, and holds the model still while it is painted). With a switch at the canvas's foot.

use egui::{Align2, Color32, CursorIcon, Id, Order, Rect, Sense, pos2, vec2};
use procraft_core::{CanvasSession, MotionSource, tr};

use crate::look::{Themed, Weight, argb, pc, text, text_width};

/// How far the model leans with the pointer at the window's edge (radians).
const FURTHEST: f32 = 0.42;
/// How long frames go on after the pointer last moved or pressed (seconds): the model eases to where
/// it leans, once it no longer holds still after a stroke.
const SETTLES_S: f64 = 2.0;
/// How far the model sways by itself (radians), and how long after the pointer last moved.
const SWAY: f32 = 0.07;
const SWAYS_S: f64 = 30.0;
const SWITCH_HEIGHT: f32 = 36.0;
const SWITCH_FILL: Themed = Themed(0xCF313135, 0xFAF0F0F0);
const SWITCH_GLASS: Themed = Themed(0x5C26262A, 0x73F4F4F4);

#[derive(Default)]
pub struct ModelTilt {
    /// The core was told how the device is held square on, since tilting began.
    begun: bool,
    /// Where the pointer last was (shares of the window from its middle, -1 to 1), and when it last
    /// moved or was down (the interface's time).
    at: [f32; 2],
    since: f64,
}

/// The way up a device feels leant `x` to the right and `y` down (radians).
fn gravity([x, y]: [f32; 2]) -> Vec<f32> {
    vec![-x.sin(), y.sin(), (1.0 - x.sin().powi(2) - y.sin().powi(2)).max(0.0).sqrt()]
}

impl ModelTilt {
    /// Tells the core how the model leans with the pointer at `pointer` (window pixels), and shows
    /// the switch, unless a tool is `busy` there.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        session: &CanvasSession,
        pointer: Option<(f32, f32)>,
        busy: bool,
        backdrops: &mut Vec<f32>,
    ) {
        if session.model_flat() {
            return;
        }
        let on = session.model_tilts();
        self.lean(ctx, session, pointer, on && !busy);
        if !busy {
            self.switch(ctx, session, on, backdrops);
        }
    }

    fn lean(&mut self, ctx: &egui::Context, session: &CanvasSession, pointer: Option<(f32, f32)>, on: bool) {
        if !on {
            self.begun &= session.model_tilts();
            return;
        }
        let (now, down) = ctx.input(|i| (i.time, i.pointer.any_down()));
        let tell = |lean| session.model_motion(MotionSource::Gravity, gravity(lean), 0, now * 1000.0);
        if !self.begun {
            *self = ModelTilt { begun: true, at: [0.0; 2], since: now };
            tell([0.0; 2]);
        }
        let window = ctx.content_rect();
        if let Some((x, y)) = pointer {
            let p = (pos2(x, y) / ctx.pixels_per_point() - window.center()) / (window.size() / 2.0).max(vec2(1.0, 1.0));
            let at = [p.x, p.y].map(|v| v.clamp(-1.0, 1.0));
            if at != self.at || down {
                (self.at, self.since) = (at, now);
            }
        }
        // (no farther in a corner than at an edge: past the core's furthest, square on would move)
        let [x, y] = self.at;
        let share = FURTHEST / x.hypot(y).max(1.0);
        // left alone, it sways a little by itself for a while
        let alone = now - self.since;
        let sways = crate::flourish::on() && !down && alone < SWAYS_S;
        let sway = if sways { ((alone - 1.5).min(SWAYS_S - alone) / 1.5).clamp(0.0, 1.0) as f32 * SWAY } else { 0.0 };
        let (a, b) = ((alone * 1.1).sin() as f32, (alone * 0.7).sin() as f32);
        tell([x * share + a * sway, y * share + b * sway]);
        if alone < SETTLES_S || sways {
            ctx.request_repaint();
        }
    }

    /// Tilt to view at the canvas's foot: blue while the model leans after the pointer.
    fn switch(&mut self, ctx: &egui::Context, session: &CanvasSession, on: bool, backdrops: &mut Vec<f32>) {
        let window = ctx.content_rect();
        egui::Area::new(Id::unique("model tilt")).fixed_pos(window.min).order(Order::Middle).show(ctx, |ui| {
            let label = tr("Tilt to view");
            let wide = text_width(ui.painter(), label, 14.0, Weight::Medium) + 36.0;
            let foot = pos2(window.center().x, window.bottom() - 16.0 - SWITCH_HEIGHT / 2.0);
            let pill = Rect::from_center_size(foot, vec2(wide, SWITCH_HEIGHT));
            crate::chrome::frost(backdrops, pill, SWITCH_HEIGHT / 2.0, ctx.pixels_per_point());
            crate::screen::claim(ui, pill);
            let glass = if crate::look::liquid() { SWITCH_GLASS } else { SWITCH_FILL };
            ui.painter().rect_filled(pill, SWITCH_HEIGHT / 2.0, if on { argb(pc::ACCENT) } else { argb(glass) });
            let ink = if on { Color32::WHITE } else { argb(pc::MENU_INK) };
            text(ui.painter(), pill.center(), Align2::CENTER_CENTER, label, 14.0, Weight::Medium, ink);
            let tapped =
                ui.interact(pill, ui.scope_id().with("tilt"), Sense::click()).on_hover_cursor(CursorIcon::Default);
            if tapped.clicked() {
                session.set_model_tilts(!on);
                self.begun = false;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_way_up_is_a_direction_leaning_with_the_pointer() {
        for lean in [[0.0, 0.0], [0.42, 0.0], [-0.3, 0.29]] {
            let up = super::gravity(lean);
            assert!((up.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 1e-5, "{up:?}");
        }
        assert_eq!(super::gravity([0.0, 0.0]), [0.0, 0.0, 1.0]);
        assert!(super::gravity([0.3, 0.0])[0] < 0.0 && super::gravity([0.0, 0.3])[1] > 0.0);
    }
}
