//! The Poser over the canvas, as the Android app's (ui/FigureUi.kt): a body, a hand, a head or
//! weapons (or a 3D model from a file) where it will lie in the drawing, a dot on each joint; its bar
//! (which figure, undo and redo, the panel, Cancel and Done) and its panel: poses to begin from, the
//! chosen part's sliders, the body's shape, weapons, and how the figure is seen. A drag from a part
//! poses it, one from beside it turns the whole; the right or middle button moves it, the wheel
//! sizes it and with Shift rolls it, as two fingers do all three. The figure is the core's (figure.rs).

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use egui::{Align2, Color32, Id, Key, Order, PointerButton, Pos2, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};
use procraft_core::{
    BodyBuild, CanvasSession, FigureChoice, FigureShown, FigureSlider, FigureWeaponGroup, ModelFile, WeaponPlace,
    figure_weapon_groups, tr,
};

use crate::icons;
use crate::look::{Look, Themed, Weight, argb, pc, text, text_width, wrapped};
use crate::panel::{self, PANEL_TITLE};
use crate::scroll::ScrollArea;

const BAR_HEIGHT: f32 = 64.0;
const PANEL_WIDTH: f32 = 300.0;
const PANEL_INSET: f32 = 12.0;
/// From this wide, the figures are picked in the bar itself and the panel stands open from the start.
const WIDE_FROM: f32 = 980.0;
/// How far a press moves before it is a drag rather than a click (points).
const SLOP: f32 = 6.0;
/// How much a point of the wheel sizes the figure, and with Shift rolls it (radians).
const WHEEL_SIZES: f32 = 0.003;
const WHEEL_ROLLS: f32 = 0.004;
const DONE_BLUE: u32 = 0xFF0190FF;
const GROUP: Themed = Themed(0x420C0C0C, 0xFFE8E8E8);
const CHIP: Themed = Themed(0x8C5A5A5A, 0x8CBEBEBE);
const INK: Themed = Themed(0xFFD2D2D2, 0xFF2E2E2E);
const HINT_FILL: Themed = Themed(0xCF313135, 0xFAF0F0F0);
const CHIP_HEIGHT: f32 = 36.0;
const CHIP_GAP: f32 = 8.0;
const SLIDER_HEIGHT: f32 = 59.0;

/// A model picked to place: its file's bytes and name, and the files picked with it.
pub type Model = (Vec<u8>, String, Vec<ModelFile>);

/// The parts of the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Tab {
    Pose,
    Body,
    Weapons,
}

/// A press in the view: where it began, and once it has gone past the slop, whether it has a part.
struct Press {
    from: Pos2,
    last: Pos2,
    holds: Option<bool>,
}

#[derive(Default)]
pub struct Poser {
    /// It shows over the canvas.
    open: bool,
    /// A figure or a model being made ready off the window's thread (a moment, the first time): why
    /// it couldn't be, if it couldn't.
    coming: Option<Receiver<Result<(), String>>>,
    /// The artwork's folder.
    dir: String,
    /// The panel shows (none: as the window is wide enough).
    panel_open: Option<bool>,
    tab: Option<Tab>,
    /// The figure the tab was picked for.
    tab_for: Option<FigureChoice>,
    /// Which kind of weapon is looked through, and where the next one goes.
    group: usize,
    place: Option<WeaponPlace>,
    weapons: Vec<FigureWeaponGroup>,
    press: Option<Press>,
    /// Something was done to the figure: the hint goes.
    touched: bool,
    /// How tall the panel's rows were last frame.
    rows: f32,
    /// The wheel moved the figure: one step to undo, ended once it rests.
    wheeled: Option<f64>,
    /// The panel springing open from Adjust, and back.
    springs: crate::flourish::Flourish,
}

impl Poser {
    /// It is open or on its way: nothing else of the interface shows.
    pub fn busy(&self) -> bool {
        self.open || self.coming.is_some()
    }

    /// Opens on the current layer's own figure, or the body; `dir` is the artwork's folder.
    pub fn begin(&mut self, session: &Arc<CanvasSession>, dir: String) {
        *self = Poser { dir: dir.clone(), weapons: figure_weapon_groups(), ..Poser::default() };
        self.bring(session, move |s| s.figure_open(dir).map(|_| ()).ok_or_else(String::new));
    }

    /// Opens on a 3D model, to be placed in the drawing.
    pub fn begin_model(&mut self, session: &Arc<CanvasSession>, (file, name, files): Model) {
        *self = Poser::default();
        self.bring(session, move |s| match s.figure_begin_model(file, name, files) {
            Ok(true) => Ok(()),
            Ok(false) => Err(String::new()),
            Err(e) => {
                log::error!("placing a model: {e}");
                let why = e.to_string();
                Err(why.split_once(": ").map_or(why.clone(), |(_, why)| why.to_owned()))
            }
        });
    }

    fn bring(
        &mut self,
        session: &Arc<CanvasSession>,
        open: impl FnOnce(&CanvasSession) -> Result<(), String> + Send + 'static,
    ) {
        let (tx, rx) = channel();
        let session = Arc::clone(session);
        std::thread::spawn(move || _ = tx.send(open(&session)));
        self.coming = Some(rx);
    }

    /// The artwork is put away: the figure goes, remembered as it was left.
    pub fn let_go(&mut self, session: &CanvasSession) {
        if let Some(coming) = self.coming.take() {
            // (what is on its way would open over nothing)
            _ = coming.recv();
        }
        if session.figure_shown().is_some() {
            session.figure_end(false);
        }
        self.open = false;
    }

    /// Shows it while it is open; a notice to show, if any.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        look: &mut Look,
        session: &Arc<CanvasSession>,
        backdrops: &mut Vec<f32>,
    ) -> Option<String> {
        if let Some(coming) = &self.coming {
            match coming.try_recv() {
                Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(16)),
                Ok(Ok(())) => {
                    self.coming = None;
                    self.open = true;
                }
                Ok(Err(why)) => {
                    self.coming = None;
                    if !self.open {
                        return Some(if why.is_empty() {
                            tr("This model can't be opened.").to_owned()
                        } else {
                            procraft_core::trf("This model can't be opened: {0}.", &[("0", &why)])
                        });
                    }
                }
                Err(TryRecvError::Disconnected) => self.coming = None,
            }
        }
        let Some(figure) = session.figure_shown().filter(|_| self.open) else {
            if self.coming.is_none() {
                self.open = false;
            } else {
                // (what it covers takes no presses meanwhile)
                let screen = ctx.content_rect();
                egui::Area::new(Id::unique("poser-coming")).fixed_pos(screen.min).show(ctx, |ui| {
                    ui.allocate_rect(screen, Sense::click_and_drag());
                    ui.put(Rect::from_center_size(screen.center(), Vec2::splat(48.0)), egui::Spinner::new().size(40.0));
                });
            }
            return None;
        };
        if self.tab_for != figure.choice {
            (self.tab, self.place, self.tab_for) = (None, None, figure.choice);
        }
        let screen = ctx.content_rect();
        let wide = screen.width() >= WIDE_FROM;
        self.view(ctx, session, &figure);
        let bar_bottom = screen.top() + if wide || figure.choice.is_none() { BAR_HEIGHT } else { BAR_HEIGHT + 50.0 };
        let bar = Rect::from_min_max(screen.min, pos2(screen.right(), bar_bottom));
        let closed = self.bar(ctx, look, session, &figure, bar, wide, backdrops);
        let from = backdrops.len();
        if self.panel_open.unwrap_or(wide) {
            self.panel(ctx, look, session, &figure, bar_bottom, backdrops);
        }
        let adjust = pos2(screen.right() - 96.0, bar_bottom);
        self.springs.panel(ctx, Some(adjust), backdrops, from);
        if !self.touched {
            hint(ctx, &figure, backdrops);
        }
        let closed = closed.or(crate::ui::escape(ctx).then_some(false))?;
        if session.figure_end(closed).is_none() && closed {
            // (it stays open, to be put right)
            let room = session.figure_shown().is_none_or(|f| f.room);
            if !room {
                crate::files::no_room(session);
                return None;
            }
            return Some(tr("None of it is on the canvas. Move it back with the right mouse button.").to_owned());
        }
        self.open = false;
        None
    }

    /// The canvas and the figure on it: its dots, and what the pointer and fingers do to it.
    fn view(&mut self, ctx: &egui::Context, session: &CanvasSession, figure: &FigureShown) {
        let (screen, ppp) = (ctx.content_rect(), ctx.pixels_per_point());
        egui::Area::new(Id::unique("poser-view")).fixed_pos(screen.min).order(Order::Middle).fade_in(false).show(
            ctx,
            |ui| {
                let view = ui.allocate_rect(screen, Sense::click_and_drag());
                for d in &figure.dots {
                    let at = pos2(d.x, d.y) / ppp;
                    let (r, fill) = if d.chosen {
                        (7.0, argb(pc::ACCENT))
                    } else {
                        (4.0, Color32::from_rgba_unmultiplied(255, 255, 255, 217))
                    };
                    ui.painter().circle(at, r, fill, Stroke::new(1.0, Color32::from_black_alpha(115)));
                }
                if let Some(touch) = ctx.multi_touch() {
                    // two fingers move, size and roll it; a second one ends the first one's drag
                    if self.press.take().is_some_and(|p| p.holds.is_some()) {
                        session.figure_let_go();
                    }
                    let (at, by) = (touch.center_pos * ppp, touch.translation_delta * ppp);
                    session.figure_move(at.x, at.y, by.x, by.y, touch.zoom_delta, touch.rotation_delta);
                    self.touched = true;
                    self.wheeled = Some(ui.input(|i| i.time));
                    return;
                }
                self.pointer(ui, session, &view, ppp);
            },
        );
    }

    fn pointer(&mut self, ui: &Ui, session: &CanvasSession, view: &egui::Response, ppp: f32) {
        let ours = |p: Pos2| ui.ctx().layer_id_at(p) == Some(ui.layer_id());
        let (pressed, down, at, now) =
            ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.interact_pos(), i.time));
        if pressed && let Some(p) = at.filter(|p| ours(*p)) {
            self.press = Some(Press { from: p, last: p, holds: None });
        }
        if let (Some(press), Some(p), true) = (self.press.as_mut(), at, down) {
            if press.holds.is_none() && (p - press.from).length() > SLOP {
                press.holds = Some(session.figure_press(press.from.x * ppp, press.from.y * ppp));
                self.touched = true;
            }
            let by = (p - press.last) * ppp;
            if by != Vec2::ZERO {
                match press.holds {
                    Some(true) => session.figure_drag(p.x * ppp, p.y * ppp),
                    Some(false) => session.figure_turn(by.x, by.y),
                    None => {}
                }
            }
            if press.holds.is_some() {
                press.last = p;
            }
        }
        if !down && let Some(press) = self.press.take() {
            // a click chooses the part under it, or beside the figure none
            if press.holds.is_none() && !session.figure_press(press.from.x * ppp, press.from.y * ppp) {
                session.figure_choose_none();
            }
            self.touched = true;
            session.figure_let_go();
        }
        // the right or the middle button moves it
        if view.dragged_by(PointerButton::Secondary) || view.dragged_by(PointerButton::Middle) {
            let by = view.drag_delta() * ppp;
            if let Some(p) = at.filter(|_| by != Vec2::ZERO) {
                session.figure_move(p.x * ppp, p.y * ppp, by.x, by.y, 1.0, 0.0);
                self.touched = true;
            }
        } else if view.drag_stopped() {
            session.figure_let_go();
        }
        // the wheel sizes it about the pointer, and with Shift rolls it
        let (scroll, pinch, roll) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers.shift));
        let wheel = scroll.y + if roll { scroll.x } else { 0.0 };
        if (wheel != 0.0 || pinch != 1.0)
            && let Some(p) = at.filter(|p| ours(*p))
        {
            let (scale, turn) = if roll { (1.0, wheel * WHEEL_ROLLS) } else { ((wheel * WHEEL_SIZES).exp(), 0.0) };
            session.figure_move(p.x * ppp, p.y * ppp, 0.0, 0.0, scale * pinch, turn);
            self.touched = true;
            self.wheeled = Some(now);
        } else if self.wheeled.is_some_and(|t| now - t > 0.3) {
            self.wheeled = None;
            session.figure_let_go();
        } else if self.wheeled.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        if view.hovered() && ui.input(|i| i.key_pressed(Key::Delete)) {
            session.figure_weapon_remove();
        }
    }

    /// The bar: Done (true) or Cancel (false), if either was tapped.
    #[allow(clippy::too_many_arguments)]
    fn bar(
        &mut self,
        ctx: &egui::Context,
        look: &mut Look,
        session: &Arc<CanvasSession>,
        figure: &FigureShown,
        bar: Rect,
        wide: bool,
        backdrops: &mut Vec<f32>,
    ) -> Option<bool> {
        let mut closed = None;
        crate::chrome::frost(backdrops, bar, 0.0, ctx.pixels_per_point());
        egui::Area::new(Id::unique("poser-bar")).fixed_pos(bar.min).order(Order::Foreground).fade_in(false).show(
            ctx,
            |ui| {
                ui.allocate_rect(bar, Sense::click());
                ui.painter().rect_filled(bar, 0, argb(pc::BAR));
                let y = bar.top() + BAR_HEIGHT / 2.0;
                let title = if figure.choice.is_some() { tr("Poser") } else { tr("3D model") };
                let title = text(
                    ui.painter(),
                    pos2(bar.left() + 20.0, y),
                    Align2::LEFT_CENTER,
                    title,
                    20.0,
                    Weight::Bold,
                    argb(PANEL_TITLE),
                );
                let done = Rect::from_center_size(pos2(bar.right() - 36.0, y), Vec2::splat(44.0));
                ui.painter().circle_filled(done.center(), 22.0, argb(DONE_BLUE));
                look.icon(ui, &icons::DONE_TICK, done.center(), 40.0, Color32::WHITE);
                if ui.interact(done, ui.scope_id().with("done"), Sense::click()).clicked() {
                    closed = Some(true);
                }
                let shown = self.panel_open.unwrap_or(wide);
                let ends = [(tr("Cancel"), false), (tr("Adjust"), shown)];
                let width = pills_width(ui, &ends);
                let left = done.left() - 10.0 - width;
                match pills(ui, pos2(left, y), &ends, true, "ends") {
                    Some(0) => closed = Some(false),
                    Some(_) => self.panel_open = Some(!shown),
                    None => {}
                }
                for (k, (icon, can)) in
                    [(&icons::REDO, figure.can_redo), (&icons::UNDO, figure.can_undo)].into_iter().enumerate()
                {
                    let at = Rect::from_center_size(pos2(left - 30.0 - 44.0 * k as f32, y), Vec2::splat(44.0));
                    look.icon(ui, icon, at.center(), 48.0, argb(INK).gamma_multiply(if can { 1.0 } else { 0.35 }));
                    if ui.interact(at, ui.scope_id().with(("step", k)), Sense::click()).clicked() && can {
                        session.figure_step(k == 1);
                    }
                }
                let Some(choice) = figure.choice else { return };
                let names = [
                    (FigureChoice::Body, tr("Body")),
                    (FigureChoice::LeftHand, tr("Left hand")),
                    (FigureChoice::RightHand, tr("Right hand")),
                    (FigureChoice::Head, tr("Head")),
                    (FigureChoice::Weapons, tr("Weapons")),
                ];
                let labels = names.map(|(c, name)| (name, c == choice));
                let at = if wide {
                    pos2(title.right() + 18.0, y)
                } else {
                    pos2(bar.center().x - pills_width(ui, &labels) / 2.0, bar.bottom() - 28.0)
                };
                let picked = pills(ui, at, &labels, self.coming.is_none(), "figures");
                if let Some((picked, _)) = picked.and_then(|i| names.get(i)).copied()
                    && picked != choice
                {
                    let dir = self.dir.clone();
                    self.bring(session, move |s| if s.figure_begin(picked, dir) { Ok(()) } else { Err(String::new()) });
                }
            },
        );
        closed
    }

    fn panel(
        &mut self,
        ctx: &egui::Context,
        look: &mut Look,
        session: &CanvasSession,
        figure: &FigureShown,
        bar_bottom: f32,
        backdrops: &mut Vec<f32>,
    ) {
        let weapons = figure.choice == Some(FigureChoice::Weapons);
        let mut tabs = Vec::new();
        if weapons {
            tabs.push((Tab::Weapons, tr("Weapons")));
        }
        tabs.push((Tab::Pose, if figure.presets.is_empty() { tr("View") } else { tr("Pose") }));
        if figure.build.is_some() {
            tabs.push((Tab::Body, tr("Body shape")));
        }
        if !figure.places.is_empty() && !weapons {
            tabs.push((Tab::Weapons, tr("Weapons")));
        }
        let first = tabs.first().map_or(Tab::Pose, |t| t.0);
        let tab = self.tab.unwrap_or(first);
        let head = if tabs.len() > 1 { 50.0 } else { 0.0 };
        let screen = ctx.content_rect();
        let most = (screen.bottom() - bar_bottom - 24.0).max(120.0);
        // (its rows as tall as they were last frame)
        let height = (head + self.rows.max(60.0) + 14.0).min(most);
        let corner = pos2(screen.right() - PANEL_INSET - PANEL_WIDTH, bar_bottom + 12.0);
        let rect = Rect::from_min_size(corner, vec2(PANEL_WIDTH, height));
        egui::Area::new(Id::unique("poser-panel")).fixed_pos(rect.min).order(Order::Foreground).fade_in(false).show(
            ctx,
            |ui| {
                ui.allocate_rect(rect, Sense::click());
                ui.ctx().set_transform_layer(ui.layer_id(), egui::emath::TSTransform::IDENTITY);
                panel::floating_frame(ui, look, "poser-panel", rect, 1.0, backdrops);
                crate::flourish::panel_drawn(ui.ctx(), ui.layer_id());
                let (left, width) = (rect.left() + PANEL_INSET, PANEL_WIDTH - PANEL_INSET * 2.0);
                if tabs.len() > 1 {
                    let track = Rect::from_min_size(pos2(left, rect.top() + 12.0), vec2(width, 38.0));
                    ui.painter().rect_filled(track, 19.0, argb(GROUP));
                    let each = (track.width() - 4.0) / tabs.len() as f32;
                    for (i, (t, name)) in tabs.iter().enumerate() {
                        let at = track.min + vec2(2.0 + each * i as f32, 2.0);
                        let cell = Rect::from_min_size(at, vec2(each, 34.0));
                        if *t == tab {
                            ui.painter().rect_filled(cell, 17.0, argb(pc::ACCENT));
                        }
                        let ink = if *t == tab { Color32::WHITE } else { argb(INK) };
                        let size = fitted_to(ui, name, 14.0, each - 10.0);
                        text(ui.painter(), cell.center(), Align2::CENTER_CENTER, name, size, Weight::Regular, ink);
                        if ui.interact(cell, ui.scope_id().with(("poser-tab", i)), Sense::click()).clicked() {
                            self.tab = Some(*t);
                        }
                    }
                }
                let list = Rect::from_min_max(pos2(left, rect.top() + head), rect.max - vec2(PANEL_INSET, 14.0));
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list));
                child.set_clip_rect(list.intersect(ui.clip_rect()));
                ScrollArea::vertical().id_salt(("poser", tab)).show(&mut child, |ui| {
                    let top = ui.cursor().min;
                    let mut rows = Rows { left: top.x, width, y: top.y };
                    self.rows_of(ui, session, figure, tab, &mut rows);
                    self.rows = rows.y - top.y;
                    ui.allocate_rect(Rect::from_min_size(top, vec2(width, self.rows)), Sense::hover());
                });
            },
        );
    }

    fn rows_of(&mut self, ui: &Ui, session: &CanvasSession, figure: &FigureShown, tab: Tab, rows: &mut Rows) {
        if let Some(part) = figure.part.as_deref().filter(|_| !figure.part_sliders.is_empty()) {
            rows.heading(ui, part);
            rows.sliders(ui, session, &figure.part_sliders);
        }
        if let Some(weapon) = &figure.weapon {
            rows.y += 10.0;
            if figure.places.len() > 1 {
                let places: Vec<_> = figure.places.iter().map(|&p| (place_name(p), p == weapon.place, true)).collect();
                if let Some(p) = rows.chips(ui, "weapon-place", &places).and_then(|i| figure.places.get(i)) {
                    session.figure_weapon_place(*p);
                }
                rows.y += CHIP_GAP;
            }
            let acts = [
                (tr("Turn around"), false, true),
                (tr("Copy"), false, figure.weapon_room),
                (tr("Remove"), false, true),
            ];
            match rows.chips(ui, "weapon-acts", &acts) {
                Some(0) => session.figure_weapon_flip(),
                Some(1) => session.figure_weapon_copy(),
                Some(_) => session.figure_weapon_remove(),
                None => {}
            }
        }
        match tab {
            Tab::Pose => {
                if !figure.presets.is_empty() {
                    rows.heading(ui, tr("Poses"));
                    let chips: Vec<_> = figure.presets.iter().map(|p| (p.label.as_str(), false, true)).collect();
                    if let Some(p) = rows.chips(ui, "poses", &chips).and_then(|i| figure.presets.get(i)) {
                        session.figure_preset(p.key.clone());
                    }
                }
                rows.heading(ui, tr("View"));
                rows.sliders(ui, session, &figure.view_sliders);
            }
            Tab::Body => {
                rows.heading(ui, tr("Body type"));
                let builds =
                    [(BodyBuild::Simple, tr("Simple")), (BodyBuild::Man, tr("Man")), (BodyBuild::Woman, tr("Woman"))];
                let chips = builds.map(|(b, name)| (name, figure.build == Some(b), true));
                if let Some((b, _)) = rows.chips(ui, "builds", &chips).and_then(|i| builds.get(i)) {
                    session.figure_build(*b);
                }
                rows.heading(ui, tr("Shape"));
                rows.sliders(ui, session, &figure.build_sliders);
            }
            Tab::Weapons => self.weapon_rows(ui, session, figure, rows),
        }
        rows.y += 12.0;
        if tab == Tab::Body {
            if rows.chips(ui, "reset-shape", &[(tr("Reset shape"), false, true)]).is_some() {
                session.figure_build_reset();
            }
            return;
        }
        let ends = [(tr("Reset"), false, true), (tr("Mirror"), false, true)];
        let ends = if figure.dots.is_empty() { ends.get(..1).unwrap_or_default() } else { &ends };
        match rows.chips(ui, "reset", ends) {
            Some(0) => session.figure_reset(),
            Some(_) => session.figure_mirror(),
            None => {}
        }
    }

    fn weapon_rows(&mut self, ui: &Ui, session: &CanvasSession, figure: &FigureShown, rows: &mut Rows) {
        let first = figure.places.first().copied().unwrap_or(WeaponPlace::Loose);
        let place = self.place.unwrap_or(first);
        if figure.places.len() > 1 {
            rows.heading(ui, tr("Add to"));
            let places: Vec<_> = figure.places.iter().map(|&p| (place_name(p), p == place, true)).collect();
            if let Some(p) = rows.chips(ui, "add-to", &places).and_then(|i| figure.places.get(i)) {
                self.place = Some(*p);
            }
        }
        rows.heading(ui, tr("Kind"));
        let kinds: Vec<_> =
            self.weapons.iter().enumerate().map(|(i, g)| (g.label.as_str(), i == self.group, true)).collect();
        let kind = rows.chips(ui, "kinds", &kinds);
        self.group = kind.unwrap_or(self.group);
        let Some(group) = self.weapons.get(self.group) else { return };
        rows.heading(ui, &group.label);
        // (a hand that is full takes another in its place)
        let can = figure.weapon_room || place != WeaponPlace::Loose;
        let chips: Vec<_> = group.weapons.iter().map(|w| (w.label.as_str(), false, can)).collect();
        if let Some(w) = rows.chips(ui, "weapons", &chips).and_then(|i| group.weapons.get(i)) {
            session.figure_weapon_add(w.key.clone(), place);
        }
    }
}

fn place_name(place: WeaponPlace) -> &'static str {
    match place {
        WeaponPlace::RightHand => tr("Right hand"),
        WeaponPlace::LeftHand => tr("Left hand"),
        WeaponPlace::Loose => tr("On its own"),
    }
}

/// `size`, or as much smaller as `words` need to be to fit `room`.
fn fitted_to(ui: &Ui, words: &str, size: f32, room: f32) -> f32 {
    let wide = text_width(ui.painter(), words, size, Weight::Regular);
    if wide > room { size * room / wide } else { size }
}

/// The panel's rows, laid out one under another.
struct Rows {
    left: f32,
    width: f32,
    y: f32,
}

impl Rows {
    fn heading(&mut self, ui: &Ui, words: &str) {
        let at = pos2(self.left + 6.0, self.y + 22.0);
        text(ui.painter(), at, Align2::LEFT_CENTER, words, 14.0, Weight::Medium, argb(PANEL_TITLE));
        self.y += 36.0;
    }

    /// Chips in as many lines as they need (each its words, whether it is lit, whether it can be
    /// tapped): the one tapped.
    fn chips(&mut self, ui: &Ui, id: &str, chips: &[(&str, bool, bool)]) -> Option<usize> {
        let mut tapped = None;
        let mut x = self.left;
        for (i, &(words, lit, can)) in chips.iter().enumerate() {
            let wide = (text_width(ui.painter(), words, 15.0, Weight::Regular) + 26.0).min(self.width);
            if x > self.left && x + wide > self.left + self.width {
                x = self.left;
                self.y += CHIP_HEIGHT + CHIP_GAP;
            }
            let chip = Rect::from_min_size(pos2(x, self.y), vec2(wide, CHIP_HEIGHT));
            x += wide + CHIP_GAP;
            let response = ui.interact(chip, ui.scope_id().with((id, i)), Sense::click());
            let fill = if lit { argb(pc::ACCENT) } else { argb(CHIP) };
            let fill =
                if response.hovered() && can && !lit { crate::look::mix(fill, Color32::GRAY, 0.35) } else { fill };
            ui.painter().rect_filled(chip, CHIP_HEIGHT / 2.0, fill);
            let ink = if lit { Color32::WHITE } else { argb(PANEL_TITLE).gamma_multiply(if can { 1.0 } else { 0.4 }) };
            let size = fitted_to(ui, words, 15.0, wide - 12.0);
            text(ui.painter(), chip.center(), Align2::CENTER_CENTER, words, size, Weight::Regular, ink);
            if response.clicked() && can {
                tapped = Some(i);
            }
        }
        if !chips.is_empty() {
            self.y += CHIP_HEIGHT;
        }
        tapped
    }

    /// Sliders in one rounded group.
    fn sliders(&mut self, ui: &Ui, session: &CanvasSession, sliders: &[FigureSlider]) {
        let tall = SLIDER_HEIGHT * sliders.len() as f32 + 8.0;
        let group = Rect::from_min_size(pos2(self.left, self.y), vec2(self.width, tall));
        ui.painter().rect_filled(group, 14.0, argb(GROUP));
        for (i, s) in sliders.iter().enumerate() {
            let top = pos2(self.left, self.y + SLIDER_HEIGHT * i as f32);
            let row = Rect::from_min_size(top, vec2(self.width, SLIDER_HEIGHT));
            let (value, let_go) = crate::transform::menu_slider_let_go(ui, row, &s.label, s.value, &s.shown);
            if let Some(v) = value {
                session.figure_slide(s.id, v);
            }
            if let_go {
                session.figure_let_go();
            }
        }
        self.y += tall;
    }
}

fn pills_width(ui: &Ui, pills: &[(&str, bool)]) -> f32 {
    pills.iter().map(|(words, _)| text_width(ui.painter(), words, 16.0, Weight::Regular) + 26.0).sum()
}

/// Buttons together in one capsule, from `at` (its left end's middle): the one tapped.
fn pills(ui: &Ui, at: Pos2, pills: &[(&str, bool)], enabled: bool, id: &str) -> Option<usize> {
    let capsule = Rect::from_min_size(at - vec2(0.0, 21.5), vec2(pills_width(ui, pills), 43.0));
    ui.painter().rect_filled(capsule, 21.5, argb(GROUP));
    ui.painter().rect_stroke(capsule, 21.5, Stroke::new(1.0, argb(pc::GLASS_MENU_EDGE)), egui::StrokeKind::Inside);
    let mut tapped = None;
    let mut x = capsule.left();
    for (i, (words, lit)) in pills.iter().enumerate() {
        let wide = text_width(ui.painter(), words, 16.0, Weight::Regular) + 26.0;
        let cell = Rect::from_min_size(pos2(x, capsule.top()), vec2(wide, 43.0));
        x += wide;
        if *lit {
            ui.painter().rect_filled(cell.shrink(2.0), 19.5, argb(pc::ACCENT));
        }
        let ink = if *lit { Color32::WHITE } else { argb(INK) };
        text(ui.painter(), cell.center(), Align2::CENTER_CENTER, words, 16.0, Weight::Regular, ink);
        if ui.interact(cell, ui.scope_id().with((id, i)), Sense::click()).clicked() && enabled {
            tapped = Some(i);
        }
    }
    tapped
}

/// What the pointer does, at the canvas's foot until something was done.
fn hint(ctx: &egui::Context, figure: &FigureShown, backdrops: &mut Vec<f32>) {
    let words = match figure.choice {
        None => tr("Drag to turn it. The right mouse button moves it, the wheel resizes it."),
        Some(FigureChoice::Weapons) => {
            tr("Drag a weapon to move it. Click one, then drag beside it to turn it alone. The wheel resizes it.")
        }
        Some(_) => tr(
            "Drag a hand, a foot or any part to pose it. Drag beside it to turn it. The right mouse button moves it, the wheel resizes it.",
        ),
    };
    let screen = ctx.content_rect();
    let area = egui::Area::new(Id::unique("poser-hint")).order(Order::Foreground).interactable(false);
    area.fixed_pos(screen.min).show(ctx, |ui| {
        let room = screen.width() - 64.0;
        let words = wrapped(ui.painter(), words, 14.0, Weight::Regular, argb(pc::MENU_INK), room);
        let size = words.size() + vec2(32.0, 18.0);
        let foot = pos2(screen.center().x, screen.bottom() - 18.0 - size.y / 2.0);
        let pill = Rect::from_center_size(foot, size);
        crate::chrome::frost(backdrops, pill, 18.0, ctx.pixels_per_point());
        ui.painter().rect_filled(pill, 18.0, argb(HINT_FILL));
        crate::look::draw_layout(ui.painter(), pill.center() - words.size() / 2.0, words, Color32::WHITE);
    });
}
