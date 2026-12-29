//! Extra effects, for a computer with power to spare (Actions > Prefs turns them off): the liquid
//! glass lit by the pointer, parting colours at its rims and rippling where it is pressed; panels
//! springing from their buttons and shrinking back; the gallery's artworks lifting and leaning
//! towards the pointer; a card swaying a little by itself.

use std::cell::Cell;

use egui::emath::TSTransform;
use egui::epaint::{ClippedShape, shape_transform::adjust_colors};
use egui::layers::ShapeIdx;
use egui::{Color32, Context, Id, LayerId, Mesh, Order, Pos2, Rect, Ui, Vec2, pos2, vec2};
use procraft_core::CanvasSession;
use procraft_gpu::RichGlass;

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
}

/// Whether the extra effects show, on this thread (the window's).
pub fn on() -> bool {
    ON.get()
}

pub fn set_on(on: bool) {
    ON.set(on);
}

/// How near (points) to glass the pointer lights it.
const LIGHT_NEAR: f32 = 130.0;
/// How fast the light follows the pointer, and comes and goes (shares of the way in a second, as an
/// exponent).
const LIGHT_FOLLOWS: f32 = 16.0;
const LIGHT_FADES: f32 = 7.0;
/// How fast a ripple runs (points a second) and how long it lasts (seconds).
const RIPPLE_SPEED: f32 = 520.0;
const RIPPLE_LASTS: f32 = 0.8;

/// How long a panel takes to spring open and to go (seconds).
const OPENS: f32 = 0.42;
const FADES_IN: f32 = 0.11;
const GOES: f32 = 0.15;
/// A frost's numbers in what a frame hands the canvas.
const FROST: usize = 6;

/// How big a panel shows `t` seconds after it opened: past its size a little, and back.
fn sprung(t: f32) -> f32 {
    if t >= OPENS { 1.0 } else { 1.0 - 0.16 * (-11.0 * t).exp() * (14.0 * t).cos() }
}

/// A panel as it was last drawn.
struct Panel {
    layer: LayerId,
    /// How its layer shows, and what it grows from (window points).
    shown: TSTransform,
    pivot: Pos2,
    shapes: Vec<ClippedShape>,
    frost: Vec<f32>,
    /// The interface's time it opened, or began to go.
    since: f64,
}

#[derive(Default)]
pub struct Flourish {
    light: Pos2,
    strength: f32,
    pressed: Option<(Pos2, f64)>,
    last: Option<f64>,
    panel: Option<Panel>,
    going: Option<Panel>,
}

/// Where a panel's frame says which layer it drew on.
fn drawn_on() -> Id {
    Id::unique("flourish panel") // i18n: literal
}

/// The hanging panel drawn now is on `layer`.
pub fn panel_drawn(ctx: &Context, layer: LayerId) {
    if on() {
        ctx.data_mut(|d| d.insert_temp(drawn_on(), Some(layer)));
    }
}

/// `grow` about `pivot`.
fn about(pivot: Pos2, grow: f32) -> TSTransform {
    TSTransform::new(pivot.to_vec2() * (1.0 - grow), grow)
}

/// `frost` shown `by` (points) and `alpha`.
fn frost_moved(frost: &[f32], by: TSTransform, alpha: f32, ppp: f32) -> Vec<f32> {
    let mut moved = Vec::with_capacity(frost.len());
    for &[l, t, r, b, corner, shows] in frost.as_chunks::<FROST>().0 {
        let at = |x: f32, y: f32| by * pos2(x / ppp, y / ppp) * ppp;
        let (min, max) = (at(l, t), at(r, b));
        moved.extend([min.x, min.y, max.x, max.y, corner * by.scaling, shows * alpha]);
    }
    moved
}

impl Flourish {
    /// The panel hanging from `button` was drawn or not, its frost `backdrops` from `from` on: it
    /// springs open, or what it last showed goes back to where it came from.
    pub fn panel(&mut self, ctx: &Context, button: Option<Pos2>, backdrops: &mut Vec<f32>, from: usize) {
        let layer = ctx.data_mut(|d| std::mem::take(d.get_temp_mut_or_default::<Option<LayerId>>(drawn_on())));
        if !on() {
            (self.panel, self.going) = (None, None);
            return;
        }
        let (now, ppp) = (ctx.input(|i| i.time), ctx.pixels_per_point());
        // another in its place, or none: it goes
        if self.panel.as_ref().is_some_and(|p| Some(p.layer) != layer) {
            self.going = self.panel.take().map(|p| Panel { since: now, ..p });
        }
        if let Some(layer) = layer {
            let since = self.panel.as_ref().map_or(now, |p| p.since);
            let t = (now - since) as f32;
            let shown = ctx.layer_transform_to_global(layer).unwrap_or(TSTransform::IDENTITY);
            let pivot = button.unwrap_or_else(|| ctx.content_rect().center());
            let shapes: Vec<ClippedShape> =
                ctx.graphics(|g| g.get(layer).map(|l| l.all_entries().cloned().collect()).unwrap_or_default());
            let frost = backdrops.get(from..).unwrap_or_default().to_vec();
            if t < OPENS {
                let (grow, alpha) = (about(pivot, sprung(t)), (t / FADES_IN).min(1.0));
                ctx.set_transform_layer(layer, grow * shown);
                fade(ctx, layer, alpha);
                backdrops.truncate(from);
                backdrops.extend(frost_moved(&frost, grow, alpha, ppp));
                ctx.request_repaint();
            }
            self.panel = Some(Panel { layer, shown, pivot, shapes, frost, since });
        }
        self.going = self.going.take().filter(|p| {
            let t = (now - p.since) as f32 / GOES;
            if t >= 1.0 {
                return false;
            }
            let (grow, alpha) = (about(p.pivot, 1.0 - 0.10 * t * t), 1.0 - t);
            let ghost = LayerId::new(Order::Middle, Id::unique("flourish going")); // i18n: literal
            ctx.set_transform_layer(ghost, grow * p.shown);
            ctx.graphics_mut(|g| {
                let list = g.entry(ghost);
                for s in &p.shapes {
                    let mut shape = s.shape.clone();
                    adjust_colors(&mut shape, move |c| *c = c.gamma_multiply(alpha));
                    list.add(s.clip_rect, shape);
                }
            });
            backdrops.extend(frost_moved(&p.frost, grow, alpha, ppp));
            ctx.request_repaint();
            true
        });
    }

    /// The glass over the canvas at `glass` (its frosts' numbers) as the pointer lights it and a
    /// press ripples through it, told to `session`.
    pub fn glass(&mut self, ctx: &Context, session: &CanvasSession, glass: &[f32]) {
        if !on() || !crate::look::liquid() {
            session.set_rich_glass(None);
            self.last = None;
            return;
        }
        let (now, ppp) = (ctx.input(|i| i.time), ctx.pixels_per_point());
        // (a first frame after a rest moves by one frame's worth)
        let step = self.last.map_or(0.016, |l| (now - l) as f32).min(0.05);
        self.last = Some(now);
        let away = |p: Pos2| {
            let from = |&[l, t, r, b, ..]: &[f32; FROST]| {
                Rect::from_min_max(pos2(l, t) / ppp, pos2(r, b) / ppp).distance_to_pos(p)
            };
            glass.as_chunks::<FROST>().0.iter().map(from).fold(f32::INFINITY, f32::min)
        };
        let (pointer, down, pressed) =
            ctx.input(|i| (i.pointer.latest_pos(), i.pointer.any_down(), i.pointer.primary_pressed()));
        if pressed && let Some(p) = pointer.filter(|p| away(*p) <= 0.0) {
            self.pressed = Some((p, now));
        }
        // (not while a stroke is drawn past it: the light stays put, and the canvas has the GPU)
        let near = pointer.filter(|p| away(*p) < LIGHT_NEAR && (!down || away(*p) <= 0.0));
        let wanted = if near.is_some() { 1.0 } else { 0.0 };
        if let Some(p) = near {
            self.light = if self.strength < 0.02 { p } else { ease(self.light, p, step * LIGHT_FOLLOWS) };
        }
        self.strength += (wanted - self.strength) * (1.0 - (-step * LIGHT_FADES).exp());
        if (self.strength - wanted).abs() < 0.01 {
            self.strength = wanted;
        }
        let rests = self.strength == wanted && near.is_none_or(|p| (p - self.light).length() < 0.5);
        let mut ripple = [0.0; 4];
        if let Some((p, since)) = self.pressed {
            let t = (now - since) as f32;
            if t < RIPPLE_LASTS {
                let left = 1.0 - t / RIPPLE_LASTS;
                ripple = [p.x * ppp, p.y * ppp, t * RIPPLE_SPEED * ppp, left * left];
            } else {
                self.pressed = None;
            }
        }
        if !rests || self.pressed.is_some() {
            ctx.request_repaint();
        } else {
            self.last = None;
        }
        // (dark, it lights from nowhere: nothing to draw again for as it moves)
        let at = if self.strength > 0.0 { self.light } else { Pos2::ZERO };
        session.set_rich_glass(Some(RichGlass { light: [at.x * ppp, at.y * ppp, self.strength], ripple }));
    }
}

fn ease(from: Pos2, to: Pos2, share: f32) -> Pos2 {
    from + (to - from) * (1.0 - (-share).exp())
}

/// What is on `layer` shown `alpha`.
fn fade(ctx: &Context, layer: LayerId, alpha: f32) {
    ctx.graphics_mut(|g| {
        let list = g.entry(layer);
        for i in 0..list.next_idx().0 {
            list.mutate_shape(ShapeIdx(i), |s| {
                adjust_colors(&mut s.shape, move |c| *c = c.gamma_multiply(alpha));
            });
        }
    });
}

/// The most a bar's button swells under the pointer.
pub const SWELLS: f32 = 1.24;
/// How far (points) from a button's middle the pointer still swells it.
const SWELLS_WITHIN: f32 = 44.0;

/// How big the glyph of the bar button at `rect` shows (laid out; `to_window` shows it), swelling as
/// the pointer nears it, its neighbours less, and giving under a press; with a glow behind it, in the
/// accent as far as it is `lit`.
pub fn swell(ui: &Ui, to_window: TSTransform, rect: Rect, lit: f32) -> f32 {
    if !on() {
        return 1.0;
    }
    let shown = to_window.mul_rect(rect);
    let (pointer, down) = ui.input(|i| (i.pointer.hover_pos(), i.pointer.any_down()));
    let near = pointer.map_or(0.0, |p| {
        let d = p - shown.center();
        // (from well under the bar it is nothing to it)
        let beside = if d.y.abs() > shown.height() * 0.75 { 0.0 } else { 1.0 };
        (-(d.x / SWELLS_WITHIN).powi(2) * 2.2).exp() * beside
    });
    let near = if near < 0.02 { 0.0 } else { near };
    let held = down && pointer.is_some_and(|p| shown.contains(p));
    let wanted = if held { -0.45 } else { near };
    let id = ui.scope_id().with(("swell", (rect.left() * 4.0) as i32));
    let now = ui.ctx().animate_value_with_time(id, wanted, 0.13);
    let glow = now.max(0.0).max(lit * 0.55);
    if glow > 0.01 {
        let ink = crate::look::mix(Color32::WHITE, crate::look::argb(crate::look::pc::ACCENT), lit);
        ui.painter().add(glowing(rect.center(), rect.height() * 0.62, ink.gamma_multiply(glow * 0.34)));
    }
    1.0 + now * (SWELLS - 1.0)
}

/// A soft round light, `ink` in its middle and nothing `radius` out.
fn glowing(centre: Pos2, radius: f32, ink: Color32) -> Mesh {
    const AROUND: u32 = 28;
    let mut mesh = Mesh::default();
    mesh.colored_vertex(centre, ink);
    for (share, left) in [(0.45_f32, 0.55_f32), (0.75, 0.16), (1.0, 0.0)] {
        for i in 0..AROUND {
            let a = i as f32 / AROUND as f32 * std::f32::consts::TAU;
            mesh.colored_vertex(centre + vec2(a.cos(), a.sin()) * radius * share, ink.gamma_multiply(left));
        }
    }
    for i in 0..AROUND {
        let j = (i + 1) % AROUND;
        mesh.add_triangle(0, 1 + i, 1 + j);
        for ring in 0..2 {
            let (a, b) = (1 + ring * AROUND + i, 1 + ring * AROUND + j);
            mesh.add_triangle(a, b, a + AROUND);
            mesh.add_triangle(b, b + AROUND, a + AROUND);
        }
    }
    mesh
}

/// The lights drifting behind the gallery: each its colour, how far it goes and how fast.
const AURORA: [([u8; 3], [f32; 4]); 4] = [
    ([40, 98, 255], [0.22, 0.30, 0.071, 0.053]),
    ([150, 52, 232], [0.74, 0.22, 0.047, 0.067]),
    ([0, 176, 172], [0.62, 0.80, 0.059, 0.043]),
    ([236, 66, 120], [0.18, 0.86, 0.041, 0.061]),
];

/// Slow coloured light over the gallery's background, at `screen`: still while the window isn't the
/// one in use.
pub fn aurora(ui: &Ui, screen: Rect) {
    if !on() {
        return;
    }
    const ACROSS: u32 = 36;
    const DOWN: u32 = 22;
    let (time, focused) = ui.input(|i| (i.time as f32, i.focused));
    let strong = if crate::look::light() { 0.16 } else { 0.24 };
    let lights = AURORA.map(|(ink, [x, y, fx, fy])| {
        let at = vec2(x + 0.17 * (time * fx * 4.0 + x * 9.0).sin(), y + 0.15 * (time * fy * 4.0 + y * 7.0).cos());
        (ink, at, 0.85 + 0.15 * (time * fx * 6.0).sin())
    });
    let wide = screen.width() / screen.height().max(1.0);
    let mut mesh = Mesh::default();
    for j in 0..=DOWN {
        for i in 0..=ACROSS {
            let p = vec2(i as f32 / ACROSS as f32, j as f32 / DOWN as f32);
            let (mut sum, mut all) = ([0.0_f32; 3], 0.0_f32);
            for (ink, at, bright) in lights {
                let d = (p - at) * vec2(wide, 1.0);
                let much = (-d.length_sq() * 5.0).exp() * bright;
                all += much;
                for (s, c) in sum.iter_mut().zip(ink) {
                    *s += f32::from(c) * much;
                }
            }
            let [r, g, b] = sum.map(|c| (c / all.max(1e-4)) as u8);
            let ink = Color32::from_rgb(r, g, b).gamma_multiply(all.min(1.0) * strong);
            mesh.colored_vertex(screen.min + p * screen.size(), ink);
        }
    }
    for j in 0..DOWN {
        for i in 0..ACROSS {
            let a = j * (ACROSS + 1) + i;
            mesh.add_triangle(a, a + 1, a + ACROSS + 1);
            mesh.add_triangle(a + 1, a + ACROSS + 2, a + ACROSS + 1);
        }
    }
    ui.painter().add(mesh);
    if focused {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(25));
    }
}

/// How long the gallery's pictures take to come as the app starts, one after another (seconds).
const COMES: f32 = 0.55;

/// A gallery picture at `rect` as it comes up into place, once, as the app starts.
pub fn risen(ui: &Ui, rect: Rect) -> Rect {
    if !on() {
        return rect;
    }
    let time = ui.input(|i| i.time);
    let began = ui.ctx().data_mut(|d| *d.get_temp_mut_or(Id::unique("gallery came"), time)); // i18n: literal
    let after = (rect.left() + rect.top() * 1.4).max(0.0) / 3200.0;
    let t = ((time - began) as f32 - after) / COMES;
    if t >= 1.0 {
        return rect;
    }
    ui.ctx().request_repaint();
    let left = (1.0 - t.clamp(0.0, 1.0)).powi(3);
    let size = rect.size() * (1.0 - 0.35 * left);
    Rect::from_center_size(rect.center() + vec2(0.0, 90.0 * left), size)
}

/// How far a picture leans at its corner (radians), rises (a share of its size), and how far off it
/// is seen from (its own sizes).
const LEANS: f32 = 0.24;
const RISES: f32 = 0.06;
const SEEN_FROM: f32 = 3.2;

/// A picture leant towards the pointer, `share` of the way up from lying flat.
#[derive(Clone, Copy)]
pub struct Leant {
    pub rect: Rect,
    /// The pointer, from the picture's middle (-1 to 1 each way).
    pub at: Vec2,
    pub share: f32,
}

impl Leant {
    /// Where point `p` of the picture shows.
    fn place(&self, p: Pos2) -> Pos2 {
        let size = self.rect.size().max_elem().max(1.0);
        let d = (p - self.rect.center()) / size;
        let (sx, cx) = (self.at.x * LEANS * self.share).sin_cos();
        let (sy, cy) = (self.at.y * LEANS * self.share).sin_cos();
        // the side under the pointer goes down, as if pressed
        let depth = d.x * sx + d.y * sy;
        let grow = (1.0 + RISES * self.share) * SEEN_FROM / (SEEN_FROM + depth);
        self.rect.center() + vec2(d.x * cx, d.y * cy) * size * grow
    }

    /// Its outline, corners rounded by `corner`.
    fn outline(&self, corner: f32) -> Vec<Pos2> {
        let r = self.rect;
        let inner = r.shrink(corner);
        let mut points = Vec::new();
        for (i, c) in
            [inner.right_bottom(), inner.left_bottom(), inner.left_top(), inner.right_top()].iter().enumerate()
        {
            for k in 0..=6 {
                let a = (i as f32 + k as f32 / 6.0) * std::f32::consts::FRAC_PI_2;
                points.push(*c + vec2(a.cos(), a.sin()) * corner);
            }
        }
        points
    }

    /// Its outline as it shows.
    pub fn edge(&self, corner: f32) -> Vec<Pos2> {
        self.outline(corner).into_iter().map(|p| self.place(p)).collect()
    }

    /// The picture (`texture`, or none, plain) as it shows, each point of it coloured by `colour`,
    /// given where it lies on the picture (-1 to 1 each way).
    pub fn mesh(&self, texture: Option<egui::TextureId>, corner: f32, colour: impl Fn(Vec2) -> Color32) -> Mesh {
        const RINGS: u32 = 8;
        let mut mesh = texture.map_or_else(Mesh::default, Mesh::with_texture);
        let (c, outline) = (self.rect.center(), self.outline(corner));
        let many = outline.len() as u32;
        let mut vertex = |p: Pos2| {
            let uv = if texture.is_some() {
                ((p - self.rect.min) / self.rect.size()).to_pos2()
            } else {
                egui::epaint::WHITE_UV
            };
            let color = colour((p - c) / (self.rect.size() * 0.5));
            mesh.vertices.push(egui::epaint::Vertex { pos: self.place(p), uv, color });
        };
        for ring in 0..=RINGS {
            for p in &outline {
                vertex(c + (*p - c) * (ring as f32 / RINGS as f32));
            }
        }
        for ring in 0..RINGS {
            for i in 0..many {
                let (a, b) = (ring * many + i, ring * many + (i + 1) % many);
                mesh.add_triangle(a, b, a + many);
                mesh.add_triangle(b, b + many, a + many);
            }
        }
        mesh
    }

    /// The light on it, brightest under the pointer.
    pub fn glare(&self, corner: f32) -> Mesh {
        self.mesh(None, corner, |p| {
            let far = (p - self.at).length_sq();
            Color32::from_white_alpha((70.0 * self.share * (-far * 1.6).exp()) as u8)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_springs_past_its_size_and_rests_at_it() {
        assert!(sprung(0.0) < 0.9);
        assert!((0..40).any(|i| sprung(i as f32 * 0.01) > 1.005));
        assert!((sprung(OPENS - 0.001) - 1.0).abs() < 0.004 && sprung(OPENS) == 1.0);
    }

    #[test]
    fn a_leant_picture_keeps_its_middle_and_lies_flat_at_none() {
        let rect = Rect::from_min_size(pos2(100.0, 50.0), vec2(200.0, 160.0));
        let flat = Leant { rect, at: vec2(0.7, -0.4), share: 0.0 };
        assert!((flat.place(rect.min) - rect.min).length() < 1e-3);
        let up = Leant { share: 1.0, ..flat };
        assert!((up.place(rect.center()) - rect.center()).length() < 1e-3);
        // the side under the pointer is farther: smaller
        assert!(up.place(rect.right_center()).x - 200.0 < 200.0 - up.place(rect.left_center()).x);
        let mesh = up.mesh(None, 8.0, |_| Color32::WHITE);
        assert!(mesh.is_valid());
    }
}
