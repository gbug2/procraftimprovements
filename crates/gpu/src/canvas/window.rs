//! The window's frames drawn in part: a frame that looks as the last one did but for what was painted
//! draws only that part of the window again, where the picture drawn into still holds the last frame
//! (see [`Canvas::window_next`]). On a tablet's GPU, drawing all of a 2560x1600 window took longer
//! than the paint of most strokes, at every frame of them.

use procraft_engine::geom::{Affine, IRect, Vec2};

use super::{Backdrop, Canvas, LiquidGlass, SurroundGrid, Target, ViewLook};

/// How a frame showed the canvas: while the next shows it the same, only what was painted differs.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Shown {
    size: (u32, u32),
    format: wgpu::TextureFormat,
    to_screen: Affine,
    surround: [f32; 3],
    grid: Option<SurroundGrid>,
    convert: Option<[[f32; 3]; 3]>,
    lut: Option<u64>,
    crisp_from: f32,
    look: Option<ViewLook>,
    picture: Option<u64>,
    copy: Option<(u8, bool)>,
    glass: Option<Glass>,
}

#[derive(Clone, Debug, PartialEq)]
struct Glass {
    regions: Vec<[f32; 6]>,
    windows: Vec<[f32; 6]>,
    sigma: f32,
    window_sigma: f32,
    liquid: Option<LiquidGlass>,
}

/// The window as last drawn.
#[derive(Debug)]
pub(super) struct Window {
    /// The render about to begin draws the window (else some other target), and whether what it draws
    /// into holds the window's last frame.
    next: Option<bool>,
    last: Option<Shown>,
    /// Where the composite changed since (canvas pixels).
    pub(super) stale: IRect,
    /// Where the last frame drew over the canvas what its next won't (target pixels): paint ahead
    /// of the pen, and the brush cursor's outline.
    over: IRect,
    outline: (Vec<[f32; 4]>, f32),
    /// Where the last frame differs from the one before it (target pixels); none: anywhere.
    changed: Option<IRect>,
}

impl Default for Window {
    fn default() -> Self {
        Self {
            next: None,
            last: None,
            stale: IRect::EMPTY,
            over: IRect::EMPTY,
            outline: (Vec::new(), 0.0),
            changed: None,
        }
    }
}

/// Target pixels a changed canvas pixel shows past where it lies, by the averages and copies the
/// canvas is shown through zoomed out; and canvas pixels, by the smoothing between them zoomed in.
const PAST_TARGET: f32 = 4.0;
const PAST_CANVAS: f32 = 2.0;

/// Where `rect` of the canvas shows on a target of `size`, `to_screen` its map: with the pixels about
/// it that its own reach. None if that can't be told.
fn on_target(rect: IRect, to_screen: Affine, size: (u32, u32)) -> Option<IRect> {
    if rect.is_empty() {
        return Some(IRect::EMPTY);
    }
    let past = PAST_CANVAS;
    let (x0, y0) = (rect.x0 as f32 - past, rect.y0 as f32 - past);
    let (x1, y1) = (rect.x1 as f32 + past, rect.y1 as f32 + past);
    let corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].map(|(x, y)| to_screen.apply(Vec2::new(x, y)));
    bounds(corners.into_iter(), PAST_TARGET, size)
}

/// The pixels of a target of `size` within `past` of the box about `points`.
fn bounds(points: impl Iterator<Item = Vec2>, past: f32, size: (u32, u32)) -> Option<IRect> {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
    for p in points {
        if !(p.x.is_finite() && p.y.is_finite()) {
            return None;
        }
        (x0, y0, x1, y1) = (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y));
    }
    if x0 > x1 {
        return Some(IRect::EMPTY);
    }
    // (past what an integer holds, `as` gives its most)
    let rect = IRect::new(
        (x0 - past).floor() as i32,
        (y0 - past).floor() as i32,
        (x1 + past).ceil() as i32,
        (y1 + past).ceil() as i32,
    );
    Some(rect.intersect(IRect::from_size(size.0, size.1)))
}

/// The panels and windows of glass `b`, on a target of `size`, that a change `near` reaches (see
/// [`super::reaches_glass`]): the box about them. None if it can't be told.
pub(super) fn under_glass(
    near: IRect,
    to_screen: Affine,
    reach: f32,
    b: Backdrop<'_>,
    size: (u32, u32),
) -> Option<IRect> {
    let mut under = IRect::EMPTY;
    for region in b.regions.iter().chain(b.windows) {
        let alone = Backdrop { regions: std::slice::from_ref(region), windows: &[], ..b };
        if super::reaches_glass(near, to_screen, reach, alone) {
            let [x0, y0, x1, y1, ..] = *region;
            let corners = [Vec2::new(x0, y0), Vec2::new(x1, y1)];
            under = under.union(bounds(corners.into_iter(), PAST_TARGET, size)?);
        }
    }
    Some(under)
}

impl Canvas {
    /// The next render with a target draws the app's window; `kept`: what it draws into still holds
    /// the last frame this canvas drew so, whole. It then draws only what differs from it.
    pub fn window_next(&mut self, kept: bool) {
        self.window.next = Some(kept);
    }

    /// Where the window's last frame differs from the one before it (target pixels: left, top,
    /// right, bottom; nowhere: an empty one). None: it may anywhere.
    pub fn window_changed(&self) -> Option<IRect> {
        self.window.changed
    }

    /// What of `target` this render is to draw: none, all of it. `ahead`: where the paint ahead of
    /// the pen goes (canvas pixels); `glass`: with what its own picture was worked out again for (see
    /// `GlassReady::redrawn`).
    pub(super) fn window_part(
        &mut self,
        target: &Target<'_>,
        ahead: IRect,
        glass: Option<(Backdrop<'_>, Option<(IRect, f32)>)>,
        copy: Option<(u8, bool)>,
    ) -> Option<IRect> {
        let Some(kept) = self.window.next.take() else {
            // (another target's frame drew the glass's picture anew: the window's glass shows the one
            // before, and no later frame would tell)
            if glass.is_some_and(|(_, redrawn)| redrawn.is_some()) {
                self.window.last = None;
            }
            return None;
        };
        let shown = Shown {
            size: target.size,
            format: target.format,
            to_screen: target.to_screen,
            surround: target.surround,
            grid: target.grid,
            convert: target.convert,
            lut: target.lut.map(|l| l.id),
            crisp_from: target.crisp_from,
            look: target.look,
            picture: self.surround_picture_id(),
            copy,
            glass: glass.map(|(b, _)| Glass {
                regions: b.regions.to_vec(),
                windows: b.windows.to_vec(),
                sigma: b.sigma,
                window_sigma: b.window_sigma,
                liquid: b.liquid,
            }),
        };
        // what else is drawn over the canvas, which this doesn't follow
        let plain = target.traced
            && target.selection.is_none()
            && !self.selection_edge
            && self.sharp.is_none()
            && self.veil.is_none()
            && self.trace.is_none()
            && !self.board.shows();
        let same = plain && self.window.last.as_ref() == Some(&shown);
        self.window.last = plain.then_some(shown);

        let stale = std::mem::replace(&mut self.window.stale, IRect::EMPTY);
        let outline = self
            .cursor_outline
            .as_ref()
            .filter(|_| target.traced)
            .map_or((Vec::new(), 0.0), |o| (o.segments.clone(), o.width));
        let ends = |o: &(Vec<[f32; 4]>, f32)| {
            let points = o.0.iter().flat_map(|s| [Vec2::new(s[0], s[1]), Vec2::new(s[2], s[3])]);
            bounds(points, o.1.max(0.0) + PAST_TARGET, target.size)
        };
        let over = on_target(ahead.intersect(self.full()), target.to_screen, target.size);
        // (an outline that stays is drawn again only where the canvas under it changed)
        let moved = if outline == self.window.outline {
            Some(IRect::EMPTY)
        } else {
            ends(&outline).zip(ends(&self.window.outline)).map(|(a, b)| a.union(b))
        };
        let changed = on_target(stale, target.to_screen, target.size)
            .zip(over)
            .zip(moved)
            .map(|((stale, over), moved)| stale.union(over).union(self.window.over).union(moved));
        self.window.over = over.unwrap_or_else(|| IRect::from_size(target.size.0, target.size.1));
        self.window.outline = outline;
        // the glass drawn from its picture anew shows another where the change reaches it, and
        // there it may show all over it, its edges bending what is behind them
        let glass = glass.and_then(|(b, redrawn)| redrawn.map(|(near, reach)| (b, near, reach)));
        let under = glass
            .map_or(Some(IRect::EMPTY), |(b, near, reach)| under_glass(near, target.to_screen, reach, b, target.size));
        let changed = changed.zip(under).map(|(changed, under)| changed.union(under));
        self.window.changed = changed.filter(|_| kept && same);
        self.window.changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_part_is_found_on_the_window_with_what_it_reaches() {
        let half = Affine { a: 0.5, b: 0.0, c: 0.0, d: 0.5, e: 100.0, f: 0.0 };
        let at = |r| on_target(r, half, (1000, 800));
        assert_eq!(at(IRect::new(200, 200, 400, 300)), Some(IRect::new(195, 95, 305, 155)));
        // off the window's edges it stops at them, and nothing changed is nowhere
        assert_eq!(at(IRect::new(-900, 0, 9000, 20)), Some(IRect::new(0, 0, 1000, 15)));
        assert_eq!(at(IRect::EMPTY), Some(IRect::EMPTY));
        let lost = Affine { a: f32::NAN, ..half };
        assert_eq!(on_target(IRect::new(0, 0, 1, 1), lost, (10, 10)), None);
    }
}
