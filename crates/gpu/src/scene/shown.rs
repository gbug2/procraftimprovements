//! The model as it was last drawn in the window, kept: a frame in which only its textures changed
//! draws again just the part of the window where the change shows, and one in which nothing did
//! only lays the picture. While the model turns on a weak GPU it is drawn at fewer pixels, and
//! sharp again once it rests.

use std::time::{Duration, Instant};

use procraft_engine::geom::IRect;

use super::{Inside, MeshView, Orbit, ViewUniform, mixed, transform};
use crate::{Gpu, SelectionLook, SmallDrawn, SurroundGrid};

/// The most pixels a model that moves is drawn at on a weak GPU.
const MOVING_PIXELS: f32 = 1.9e6;
/// How long a model rests before it is drawn at all its pixels again.
const RESTED: Duration = Duration::from_millis(120);

/// What of the window [`MeshView::show`] changed, and when to show it again though nothing else
/// asks for a frame (it was drawn at fewer pixels while it moved).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Showed {
    pub changed: IRect,
    pub again: Option<Instant>,
}

/// All that a picture of the model depends on but its textures.
#[derive(Clone, PartialEq)]
struct Look {
    view: Vec<u8>,
    grid: Option<SurroundGrid>,
    clear: [f64; 4],
    shown: Vec<Vec<std::ops::Range<u32>>>,
    backdrop: bool,
    studio: Option<Orbit>,
    lights: Vec<super::Light>,
    selection: Option<(wgpu::TextureView, usize, SelectionLook)>,
}

/// The textures' changes since the model was last shown.
pub(super) struct Stale {
    /// Something changed whose reach isn't known.
    all: bool,
    /// The texels that did, by part.
    texels: Vec<IRect>,
    /// The pixels where the stroke being drawn did (see [`super::LiveStroke`]).
    pixels: IRect,
}

impl Default for Stale {
    fn default() -> Stale {
        Stale { all: false, texels: Vec::new(), pixels: IRect::EMPTY }
    }
}

impl Stale {
    pub(super) fn all(&mut self) {
        self.all = true;
    }

    pub(super) fn pixels(&mut self, changed: IRect) {
        self.pixels = self.pixels.union(changed);
    }

    pub(super) fn texels(&mut self, part: usize, changed: IRect) {
        if self.texels.len() <= part {
            self.texels.resize(part + 1, IRect::EMPTY);
        }
        if let Some(t) = self.texels.get_mut(part) {
            *t = t.union(changed);
        }
    }
}

/// The picture kept, and what lays it.
pub(super) struct Kept {
    size: (u32, u32),
    view: wgpu::TextureView,
    look: Look,
    /// How many times it was laid small, and what changed since it last was.
    drawn_small: SmallDrawn,
    /// How many of its pixels the model fills, from the top left.
    filled: (u32, u32),
    moved: Option<Instant>,
    laid: wgpu::RenderPipeline,
    small: wgpu::RenderPipeline,
    /// The uniform and bindings to lay it over the window, and small.
    binds: [(wgpu::Buffer, wgpu::BindGroup); 2],
}

/// Where the model's corners and triangles are as it is seen: kept while it is seen the same way.
pub(super) struct Places {
    view_proj: [[f32; 4]; 4],
    corners: Vec<[f32; 4]>,
    /// Each triangle's box on the screen (clip space over w: x from, y from, x to, y to);
    /// everywhere, for one that reaches behind the eye.
    boxes: Vec<[f32; 4]>,
}

const EVERYWHERE: [f32; 4] = [f32::NEG_INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::INFINITY];

impl Places {
    fn new(view: &MeshView, view_proj: [[f32; 4]; 4]) -> Places {
        let corners: Vec<[f32; 4]> = view.positions.iter().map(|p| transform(view_proj, *p)).collect();
        let boxes = view
            .triangles
            .iter()
            .map(|t| {
                let mut b = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
                for &i in t {
                    let Some(c) = corners.get(i as usize) else { return EVERYWHERE };
                    if c[3].is_nan() || c[3] <= 1e-6 {
                        return EVERYWHERE;
                    }
                    let (x, y) = (c[0] / c[3], c[1] / c[3]);
                    b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
                }
                b
            })
            .collect();
        Places { view_proj, corners, boxes }
    }

    pub(super) fn corner(&self, i: u32) -> Option<[f32; 4]> {
        self.corners.get(i as usize).copied()
    }

    /// Whether triangle `t` lies wholly outside `left`..`right` and `bottom`..`top`.
    pub(super) fn outside(&self, t: usize, [left, right, top, bottom]: [f32; 4]) -> bool {
        self.boxes.get(t).is_some_and(|b| b[2] < left || b[0] > right || b[3] < bottom || b[1] > top)
    }
}

impl MeshView {
    /// Works out where the corners are as seen by `view_proj`, unless they are known.
    pub(super) fn place(&mut self, view_proj: [[f32; 4]; 4]) {
        if self.places.as_ref().is_none_or(|p| p.view_proj != view_proj) {
            self.places = Some(Places::new(self, view_proj));
        }
    }

    /// Draws the model over the whole of `target` as [`MeshView::render`] does (or, through
    /// `studio`, as [`MeshView::render_studio`]), but only what changed since it was last shown:
    /// the rest is as it was kept.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        width: u32,
        height: u32,
        clear: [f64; 4],
        studio: Option<Orbit>,
    ) -> Showed {
        let showed = self.keep(gpu, encoder, width, height, clear, studio);
        self.lay_kept(gpu, encoder, target, None);
        showed
    }

    /// Lays the model as last kept (see [`MeshView::keep`]) over `target`, of the same size: only
    /// `part` of it, if told, where the rest still holds the frame before.
    pub fn lay_kept(
        &self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        part: Option<IRect>,
    ) {
        if part.is_some_and(|p| p.is_empty()) {
            gpu.keep_window(encoder, target);
        } else if let Some(kept) = self.kept.as_ref() {
            lay(encoder, target, &kept.laid, &kept.binds[0].1, part.map(|p| (p, gpu.window_kept_load())));
        }
    }

    /// Brings the picture kept of the model up to date, as [`MeshView::show`] does before it lays it.
    pub fn keep(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        width: u32,
        height: u32,
        clear: [f64; 4],
        studio: Option<Orbit>,
    ) -> Showed {
        let size = (width.max(1), height.max(1));
        let full = IRect::from_size(size.0, size.1);
        let orbit = studio.unwrap_or(self.orbit);
        let look = Look {
            view: bytemuck::bytes_of(&self.view_uniform(&orbit, studio.is_some(), size)).to_vec(),
            grid: self.grid.filter(|_| self.backdrop.is_none()),
            clear,
            shown: (0..self.parts.len()).map(|i| self.shown_ranges(i)).collect(),
            backdrop: self.backdrop.is_some(),
            studio,
            lights: self.lights.clone(),
            selection: self.selection.as_ref().map(|s| (s.mask.clone(), s.part, s.look)),
        };
        let now = Instant::now();
        let first = self.kept.as_ref().is_none_or(|k| k.size != size);
        if first {
            // (a count no picture before it reached)
            let times = self.kept.as_ref().map_or(0, |k| k.drawn_small.times + 1);
            self.kept = Some(Kept::new(gpu, size, self.format, look.clone(), times));
        }
        let Some(kept) = self.kept.as_mut() else { return Showed { changed: full, again: None } };
        let moved = !first && kept.look != look;
        if moved {
            kept.moved = Some(now);
            kept.look = look;
        }
        let coarse = kept.filled != size;
        let rested = kept.moved.is_none_or(|at| now.saturating_duration_since(at) >= RESTED);
        let moving = kept.moved.filter(|_| moved);
        // while it moves, no more pixels than a weak GPU keeps up with (the bands of a selection
        // are of whole pixels)
        let pixels = size.0 as f32 * size.1 as f32;
        let filled = if moving.is_some() && pixels > MOVING_PIXELS && kept.look.selection.is_none() && gpu.is_weak() {
            let scale = (MOVING_PIXELS / pixels).sqrt();
            ((size.0 as f32 * scale).round().max(1.0) as u32, (size.1 as f32 * scale).round().max(1.0) as u32)
        } else {
            size
        };
        let view = kept.view.clone();
        let stale = std::mem::take(&mut self.stale);
        let changed = if first || moved || stale.all || (coarse && rested) {
            full
        } else {
            let dirty = self.shows_at(&orbit, &stale.texels, size);
            // (a pixel out: metal's relief looks at the pixels beside its own)
            let live = if stale.pixels.is_empty() { IRect::EMPTY } else { grown_free(stale.pixels, 1) };
            let dirty = dirty.union(live.intersect(full));
            // (a change to a picture of fewer pixels: all of it sharp, the brush is on it)
            if coarse && !dirty.is_empty() { full } else { dirty }
        };
        if !changed.is_empty() {
            let within = (changed != full).then_some(changed);
            self.draw(gpu, encoder, &view, size, filled, within, clear, studio, true);
            if let Some(kept) = self.kept.as_mut() {
                kept.drawn_small.changed = kept.drawn_small.changed.union(changed);
                if changed == full {
                    kept.fill(gpu, filled);
                }
            }
        }
        let Some(kept) = self.kept.as_ref() else { return Showed { changed, again: None } };
        let again = kept.moved.filter(|_| kept.filled != size).map(|at| at + RESTED);
        Showed { changed, again }
    }

    /// Lays the model as last shown (see [`MeshView::show`]) over a smaller `target`: what the
    /// glass over it blurs.
    pub fn show_small(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        (width, height): (u32, u32),
    ) {
        let Some(kept) = self.kept.as_mut() else { return };
        kept.drawn_small = SmallDrawn { times: kept.drawn_small.times + 1, changed: IRect::EMPTY };
        let (reach, last) = kept.reach();
        let aside = [reach[0] / width.max(1) as f32 / 4.0, reach[1] / height.max(1) as f32 / 4.0];
        let laid = [reach[0], reach[1], aside[0], aside[1], last[0], last[1], 0.0, 0.0];
        gpu.queue.write_buffer(&kept.binds[1].0, 0, bytemuck::cast_slice(&laid));
        lay(encoder, target, &kept.small, &kept.binds[1].1, None);
    }

    /// How often it was laid small, and what of the window changed since (for
    /// [`crate::Canvas::frost_over`]).
    pub fn drawn_small(&self) -> SmallDrawn {
        self.kept.as_ref().map_or(SmallDrawn { times: 0, changed: IRect::EMPTY }, |k| k.drawn_small)
    }

    /// How big the model was last shown.
    pub(super) fn shown_size(&self) -> Option<(u32, u32)> {
        self.kept.as_ref().map(|k| k.size)
    }

    /// Where on a window of `size` a change to `texels` (of each part's texture) shows.
    fn shows_at(&mut self, orbit: &Orbit, texels: &[IRect], size: (u32, u32)) -> IRect {
        let mut out = IRect::EMPTY;
        if texels.iter().all(|t| t.is_empty()) {
            return out;
        }
        self.place(orbit.view_proj(size.0 as f32 / size.1 as f32));
        for (part, changed) in texels.iter().enumerate() {
            if !changed.is_empty() {
                out = out.union(self.part_shows_at(part, *changed, size));
            }
        }
        out
    }

    fn part_shows_at(&self, part: usize, changed: IRect, size: (u32, u32)) -> IRect {
        let full = IRect::from_size(size.0, size.1);
        let (Some(p), Some(places)) = (self.parts.get(part), self.places.as_ref()) else { return IRect::EMPTY };
        let side = self.texture_size as f32;
        let (w, h) = (size.0 as f32, size.1 as f32);
        let whole = changed.width() >= self.texture_size && changed.height() >= self.texture_size;
        let mut out = IRect::EMPTY;
        // on the screen, a pixel out for the edges
        let mut show = |c: [f32; 4]| {
            let (x, y) = ((c[0] / c[3] * 0.5 + 0.5) * w, (0.5 - c[1] / c[3] * 0.5) * h);
            out = out.union(grown_free(super::pixels_round(x, y), 1));
        };
        let from = p.first as usize / 3;
        let to = (p.first + p.count) as usize / 3;
        for t in from..to {
            if places.outside(t, [-1.0, 1.0, 1.0, -1.0]) {
                continue;
            }
            let Some(tri) = self.triangles.get(t) else { continue };
            let corner = |i: u32| {
                let uv = self.uvs.get(i as usize)?;
                Some((places.corner(i)?, [uv[0] * side, (1.0 - uv[1]) * side]))
            };
            let (Some(a), Some(b), Some(c)) = (corner(tri[0]), corner(tri[1]), corner(tri[2])) else { continue };
            let corners = [a, b, c];
            let lo = [a.1[0].min(b.1[0]).min(c.1[0]), a.1[1].min(b.1[1]).min(c.1[1])];
            let hi = [a.1[0].max(b.1[0]).max(c.1[0]), a.1[1].max(b.1[1]).max(c.1[1])];
            // how far a texel is read from: the smaller levels' texels are of many, and there are
            // as many levels down as the triangle's texels are crowded on the screen
            let Some(crowded) = crowding(&corners, (w, h)) else {
                // it reaches behind the eye: not followed
                return full;
            };
            let margin = crowded.max(1.0) * 5.0 + 3.0;
            // a texture that repeats across the surface, one all of whose texels changed
            let repeats = lo[0] < 0.0 || lo[1] < 0.0 || hi[0] > side || hi[1] > side;
            if whole || repeats || margin * 2.0 >= side {
                corners.iter().for_each(|c| show(c.0));
                continue;
            }
            // (read across the texture's edges too, where it goes on from the other side)
            for (dx, dy) in [-1.0, 0.0, 1.0].into_iter().flat_map(|x| [-1.0, 0.0, 1.0].map(|y| (x * side, y * side))) {
                let edges = [
                    changed.x0 as f32 - margin + dx,
                    changed.x1 as f32 + margin + dx,
                    changed.y0 as f32 - margin + dy,
                    changed.y1 as f32 + margin + dy,
                ];
                if hi[0] < edges[0] || lo[0] > edges[1] || hi[1] < edges[2] || lo[1] > edges[3] {
                    continue;
                }
                for (c, _) in cut(&corners, edges) {
                    show(c);
                }
            }
        }
        out.intersect(full)
    }
}

/// The part of triangle `corners` whose texels lie within `edges` (x from and to, y from and to).
fn cut(corners: &[([f32; 4], [f32; 2]); 3], edges: [f32; 4]) -> Vec<([f32; 4], [f32; 2])> {
    let sides: [Inside; 4] = [|c, s| c[0] - s[0], |c, s| s[1] - c[0], |c, s| c[1] - s[2], |c, s| s[3] - c[1]];
    let mut corners = corners.to_vec();
    for side in sides {
        let off = |c: &([f32; 4], [f32; 2])| side([c.1[0], c.1[1], 0.0, 0.0], edges);
        let mut kept = Vec::with_capacity(corners.len() + 1);
        for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            let (da, db) = (off(a), off(b));
            if da >= 0.0 {
                kept.push(*a);
            }
            if (da >= 0.0) != (db >= 0.0) {
                let f = da / (da - db);
                kept.push((mixed(a.0, b.0, f), mixed(a.1, b.1, f)));
            }
        }
        corners = kept;
    }
    corners
}

/// The most texels triangle `corners` (clip space, texels) runs past from one pixel of a `w` × `h`
/// window to the next, anywhere on it; none if it reaches behind the eye.
fn crowding(corners: &[([f32; 4], [f32; 2]); 3], (w, h): (f32, f32)) -> Option<f32> {
    if corners.iter().any(|(c, _)| c[3].is_nan() || c[3] <= 1e-6) {
        return None;
    }
    // what runs evenly over the screen: 1/w, and the texel over w
    let at = corners.map(|(c, t)| {
        let q = 1.0 / c[3];
        ([c[0] * q * 0.5 * w, c[1] * q * 0.5 * h], [q, t[0] * q, t[1] * q])
    });
    let [(a, qa), (b, qb), (c, qc)] = at;
    let (e, f) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
    let area = e[0] * f[1] - e[1] * f[0];
    if area.abs() < 1e-6 {
        // edge on: as crowded as can be
        return Some(f32::MAX.sqrt());
    }
    let gradient = |a: f32, b: f32, c: f32| {
        let (de, df) = (b - a, c - a);
        [(de * f[1] - df * e[1]) / area, (df * e[0] - de * f[0]) / area]
    };
    let g = gradient(qa[0], qb[0], qc[0]);
    let (u, v) = (gradient(qa[1], qb[1], qc[1]), gradient(qa[2], qb[2], qc[2]));
    let most = corners.iter().map(|(c, t)| {
        let run = |d: [f32; 2], t: f32| [c[3] * (d[0] - t * g[0]), c[3] * (d[1] - t * g[1])];
        let (u, v) = (run(u, t[0]), run(v, t[1]));
        (u[0].hypot(v[0])).max(u[1].hypot(v[1]))
    });
    Some(most.fold(0.0, f32::max))
}

/// `rect` grown by `by` each way.
fn grown_free(rect: IRect, by: i32) -> IRect {
    IRect::new(
        rect.x0.saturating_sub(by),
        rect.y0.saturating_sub(by),
        rect.x1.saturating_add(by),
        rect.y1.saturating_add(by),
    )
}

fn lay(
    encoder: &mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    bind: &wgpu::BindGroup,
    part: Option<(IRect, wgpu::LoadOp<wgpu::Color>)>,
) {
    let load = part.map_or(wgpu::LoadOp::Clear(wgpu::Color::BLACK), |(_, load)| load);
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("model laid"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    if let Some((p, _)) = part {
        let at = |v: i32| u32::try_from(v).unwrap_or(0);
        pass.set_scissor_rect(at(p.x0), at(p.y0), p.width(), p.height());
    }
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bind, &[]);
    pass.draw(0..3, 0..1);
}

impl Kept {
    fn new(gpu: &Gpu, size: (u32, u32), format: wgpu::TextureFormat, look: Look, times: u64) -> Kept {
        let device = &gpu.device;
        let picture = gpu.texture(&wgpu::TextureDescriptor {
            label: Some("model as shown"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = picture.create_view(&wgpu::TextureViewDescriptor::default());
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("model laid"),
            entries: &[
                entry(
                    0,
                    wgpu::ShaderStages::VERTEX_FRAGMENT,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    wgpu::ShaderStages::FRAGMENT,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(2, wgpu::ShaderStages::FRAGMENT, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("model laid"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let binds = std::array::from_fn(|_| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("model laid"),
                size: 32,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("model laid"),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
                ],
            });
            (buffer, bind)
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("model laid"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/shown.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("model laid"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |colour| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("model laid"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_full"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(colour),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let (laid, small) = (pipeline("fs_laid"), pipeline("fs_small"));
        Kept {
            size,
            view,
            look,
            drawn_small: SmallDrawn { times, changed: IRect::EMPTY },
            filled: size,
            moved: None,
            laid,
            small,
            binds,
        }
    }

    /// The model fills this many of its pixels from now on.
    fn fill(&mut self, gpu: &Gpu, filled: (u32, u32)) {
        self.filled = filled;
        let (reach, last) = self.reach();
        let laid = [reach[0], reach[1], 0.0, 0.0, last[0], last[1], 0.0, 0.0];
        gpu.queue.write_buffer(&self.binds[0].0, 0, bytemuck::cast_slice(&laid));
    }

    /// How much of its sides the model fills, and the middle of the last pixel it does.
    fn reach(&self) -> ([f32; 2], [f32; 2]) {
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let (x, y) = (self.filled.0 as f32, self.filled.1 as f32);
        ([x / w, y / h], [(x - 0.5) / w, (y - 0.5) / h])
    }
}

/// `uniform` for a target of `size`.
pub(super) fn sized(uniform: ViewUniform, size: (u32, u32)) -> ViewUniform {
    let [exposure, level, ..] = uniform.params;
    ViewUniform { params: [exposure, level, size.0 as f32, size.1 as f32], ..uniform }
}
