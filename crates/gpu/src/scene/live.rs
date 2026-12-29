//! A stroke on the model while it is drawn: shown straight from the screen's canvas it is drawn on,
//! laid over the model's textures as they are read. Only as the pen lifts is it carried into them,
//! once: writing in textures of many times the screen's pixels each frame, however little of them,
//! is what a tablet's GPU can't keep up with.

use procraft_engine::geom::IRect;

use super::{
    GRAIN, GrainLook, MeshView, Place, ProjectUniform, Projector, TILE_UNITS_PER_PIXEL, ViewUniform, grain_views,
    grey_view, mesh_pipeline, mul,
};
use crate::Gpu;

/// What a stroke shown as it is drawn does to its layer.
pub enum LiveMode {
    /// Paints over it; with the layer's own texture, only over its paint, keeping its alpha.
    Paint { keeps_alpha: Option<wgpu::TextureView> },
    /// Erases it.
    Erase,
    /// Changes what is there (smudges it, paints it wet): the layer as it was seen on the screen.
    Laid { was: wgpu::TextureView },
}

/// The roughness or metalness a stroke lays down besides its colour (see [`super::MaterialLook`]).
pub struct LiveMaterial {
    pub amount: f32,
    pub source: Option<wgpu::TextureView>,
    pub tile: f32,
    pub follows_camera: bool,
}

/// A stroke being drawn on part `part` of the model, on a canvas the window's size.
pub struct LiveStroke {
    pub part: usize,
    /// That canvas's size.
    pub size: (u32, u32),
    /// The stroke there with its edges, grain and opacity taken in, on nothing (or, changing
    /// what is there, the layer as it looks now); and as its stamps built it up.
    pub now: wgpu::TextureView,
    pub built: wgpu::TextureView,
    pub mode: LiveMode,
    /// The stroke's opacity, and whether a paper grain is taken in in `now`, which its roughness
    /// and metalness don't take.
    pub opacity: f32,
    pub grained: bool,
    /// Its layer's opacity, and the pictures of the layers below and above it: those below with
    /// the background, or that alone (premultiplied).
    pub layer_opacity: f32,
    pub ground: [f32; 4],
    pub below: Option<wgpu::TextureView>,
    pub above: Option<wgpu::TextureView>,
    /// The roughness and metalness it lays down, where it does.
    pub materials: [Option<LiveMaterial>; 2],
}

/// The stroke shown, and its bindings (made again when what it may reach changes).
pub(super) struct Live {
    stroke: LiveStroke,
    bound: Option<(Option<wgpu::TextureView>, wgpu::BindGroup)>,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct LiveUniform {
    screen: [f32; 4],
    look: [f32; 4],
    ground: [f32; 4],
    space: [[f32; 4]; 4],
    materials: [[f32; 4]; 2],
}

/// What draws a model's surface with a stroke over it.
pub(super) struct LiveDraw {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    sampler: wgpu::Sampler,
    clear: wgpu::TextureView,
    white: wgpu::TextureView,
    /// A stroke's grain on the screen: its texture's side and views.
    grain: Option<(u32, wgpu::TextureView, wgpu::TextureView)>,
}

impl LiveDraw {
    fn new(
        gpu: &Gpu,
        view_layout: &wgpu::BindGroupLayout,
        part: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
        samples: u32,
    ) -> LiveDraw {
        let device = &gpu.device;
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let texture = |binding, filterable| {
            entry(
                binding,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            )
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("live stroke"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                texture(1, false),
                texture(2, false),
                texture(3, true),
                texture(4, true),
                texture(5, true),
                texture(6, true),
                texture(7, true),
                texture(8, true),
                entry(9, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        let clear = gpu.texture_with_data(
            &wgpu::TextureDescriptor {
                label: Some("nothing there"),
                size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            &[0; 4],
        );
        LiveDraw {
            pipeline: mesh_pipeline(gpu, &[Some(view_layout), Some(part), Some(&layout)], "fs_live", format, samples),
            uniform: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("live stroke"),
                size: std::mem::size_of::<LiveUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("live source"),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            clear: clear.create_view(&wgpu::TextureViewDescriptor::default()),
            white: grey_view(gpu, 1, &[255]),
            layout,
            grain: None,
        }
    }

    pub(super) fn pipeline(&self) -> &wgpu::RenderPipeline {
        &self.pipeline
    }

    fn bind(&self, gpu: &Gpu, stroke: &LiveStroke, within: Option<&wgpu::TextureView>) -> wgpu::BindGroup {
        let layer = match &stroke.mode {
            LiveMode::Paint { keeps_alpha } => keeps_alpha.as_ref(),
            LiveMode::Erase => None,
            LiveMode::Laid { was } => Some(was),
        };
        let source = |k: usize| stroke.materials.get(k).and_then(Option::as_ref).and_then(|m| m.source.as_ref());
        let texture =
            |binding, view| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(view) };
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("live stroke"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.uniform.as_entire_binding() },
                texture(1, &stroke.now),
                texture(2, &stroke.built),
                texture(3, layer.unwrap_or(&self.clear)),
                texture(4, stroke.below.as_ref().unwrap_or(&self.clear)),
                texture(5, stroke.above.as_ref().unwrap_or(&self.clear)),
                texture(6, within.unwrap_or(&self.white)),
                texture(7, source(0).unwrap_or(&self.white)),
                texture(8, source(1).unwrap_or(&self.white)),
                wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        })
    }
}

impl MeshView {
    /// Shows `stroke` over the model's textures from now on as it is drawn in the window (see
    /// [`MeshView::show`]); none: they show alone again.
    pub fn set_live(&mut self, gpu: &Gpu, stroke: Option<LiveStroke>) {
        if stroke.is_some() {
            self.live_ready(gpu);
        }
        self.live = stroke.map(|stroke| Live { stroke, bound: None });
    }

    /// The stroke shown changed within `changed` (its canvas's pixels, `size` big), or began or ended
    /// there.
    pub fn live_changed(&mut self, changed: IRect, size: (u32, u32)) {
        if changed.is_empty() {
            return;
        }
        // (the window, unless a frame of another size is drawn)
        let (w, h) = self.shown_size().unwrap_or(size);
        let (x, y) = (w as f32 / size.0.max(1) as f32, h as f32 / size.1.max(1) as f32);
        self.stale.pixels(IRect::new(
            (changed.x0 as f32 * x).floor() as i32,
            (changed.y0 as f32 * y).floor() as i32,
            (changed.x1 as f32 * x).ceil() as i32,
            (changed.y1 as f32 * y).ceil() as i32,
        ));
    }

    /// Makes what showing a stroke takes ahead of the first.
    pub(super) fn live_ready(&mut self, gpu: &Gpu) {
        if self.live_draw.is_none() {
            self.live_draw = Some(LiveDraw::new(gpu, &self.view_layout, &self.part_layout, self.format, self.samples));
        }
    }

    /// The part a stroke is shown on, and its bindings for a frame seen as `seen` says.
    pub(super) fn live_bind(&mut self, gpu: &Gpu, seen: &ViewUniform) -> Option<(usize, wgpu::BindGroup)> {
        let stroke = &self.live.as_ref()?.stroke;
        let side = self.texture_size.max(1) as f32;
        let texel = self.parts.get(stroke.part)?.span / self.unit.max(1e-6) / side;
        let materials = [0, 1].map(|k| {
            let Some(m) = stroke.materials.get(k).and_then(Option::as_ref) else { return [0.0; 4] };
            let tile = (m.tile * TILE_UNITS_PER_PIXEL).max(1e-4);
            // (the source's level as project.wgsl's `level_for` has it)
            let level =
                |view: &wgpu::TextureView| (texel / tile * view.texture().width() as f32).max(1.0).log2().max(0.0);
            let source = m.source.as_ref().map_or([0.0, 0.0], |view| [tile, level(view)]);
            [m.amount.clamp(0.0, 1.0), source[0], source[1], 1.0]
        });
        let follows = stroke.materials.iter().flatten().any(|m| m.follows_camera);
        let (mode, keeps) = match &stroke.mode {
            LiveMode::Paint { keeps_alpha } => (0.0, if keeps_alpha.is_some() { 1.0 } else { 0.0 }),
            LiveMode::Erase => (1.0, 0.0),
            LiveMode::Laid { .. } => (2.0, 0.0),
        };
        let flag = |on: bool| if on { 1.0 } else { 0.0 };
        let uniform = LiveUniform {
            screen: [stroke.size.0 as f32, stroke.size.1 as f32, mode, keeps],
            look: [stroke.layer_opacity, stroke.opacity, flag(stroke.grained), flag(stroke.below.is_some())],
            ground: stroke.ground,
            space: mul(self.grain_space(follows), unseen(seen.view)),
            materials,
        };
        let draw = self.live_draw.as_ref()?;
        gpu.queue.write_buffer(&draw.uniform, 0, bytemuck::bytes_of(&uniform));
        let within = self.within.clone();
        let live = self.live.as_mut()?;
        let bind = match &live.bound {
            Some((w, bind)) if *w == within => bind.clone(),
            _ => {
                let bind = draw.bind(gpu, &live.stroke, within.as_ref());
                live.bound = Some((within, bind.clone()));
                bind
            }
        };
        Some((live.stroke.part, bind))
    }

    /// A stroke's grain fixed to the model as the camera sees it, for a canvas `size` big on the
    /// screen: grey, in a square texture whose side comes with it, read as
    /// [`MeshView::project_grain`]'s is.
    pub fn draw_grain(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        part: usize,
        look: &GrainLook<'_>,
        (width, height): (u32, u32),
    ) -> Option<(u32, wgpu::TextureView)> {
        let (width, height) = (width.max(1), height.max(1));
        let shown = self.shown_ranges(part);
        let space = self.grain_space(look.follows_camera);
        let view_proj = self.orbit.view_proj(width as f32 / height as f32);
        self.live_ready(gpu);
        let projector = self.projector.get_or_insert_with(|| Projector::new(gpu));
        let draw = self.live_draw.as_mut()?;
        let side = width.max(height);
        if draw.grain.as_ref().is_none_or(|(s, ..)| *s != side) {
            let texture = gpu.texture(&wgpu::TextureDescriptor {
                label: Some("grain as seen"),
                size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: gpu.array_layers_least() },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: GRAIN,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let (whole, array) = grain_views(&texture);
            draw.grain = Some((side, whole, array));
        }
        let (_, target, array) = draw.grain.as_ref()?;
        gpu.queue.write_buffer(
            &projector.uniform,
            0,
            bytemuck::bytes_of(&ProjectUniform {
                view_proj,
                screen: [width as f32, height as f32, 0.0, 0.0],
                eye: [0.0; 4],
                picture: [[0.0; 4]; 2],
                place: Place::new(IRect::EMPTY, (1, 1), 1),
            }),
        );
        let bind = projector.bind(gpu, &projector.everywhere, None);
        let look_bind = projector.grain_look(gpu, look, space);
        let depth = super::seen_depth(gpu, (side, side));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("grain as seen"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_viewport(0.0, 0.0, width as f32, height as f32, 0.0, 1.0);
        pass.set_scissor_rect(0, 0, width, height);
        pass.set_pipeline(&projector.grain_seen_pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.set_bind_group(1, &look_bind, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        for range in shown {
            pass.draw_indexed(range, 0, 0..1);
        }
        drop(pass);
        Some((side, array.clone()))
    }
}

/// The world from the camera's space: `view` (a turn and a move) taken back.
fn unseen(view: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let [x, y, z, t] = view;
    let back = |k: [f32; 4]| -(k[0] * t[0] + k[1] * t[1] + k[2] * t[2]);
    [[x[0], y[0], z[0], 0.0], [x[1], y[1], z[1], 0.0], [x[2], y[2], z[2], 0.0], [back(x), back(y), back(z), 1.0]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_taken_back_leaves_a_point_where_it_was() {
        let view = super::super::look_at([3.0, 2.0, 5.0], [0.5, -0.2, 0.1], [0.0, 1.0, 0.0]);
        let both = mul(unseen(view), view);
        for (c, column) in both.iter().enumerate() {
            for (r, v) in column.iter().enumerate() {
                let same = if c == r { 1.0 } else { 0.0 };
                assert!((v - same).abs() < 1e-5, "{both:?}");
            }
        }
    }
}
