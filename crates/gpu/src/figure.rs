//! The Poser's view: a figure bent by its joints, or a model, drawn on nothing and laid over the
//! canvas, or read back at the canvas's own size to become a layer. It is drawn again only when it,
//! the camera or the window has changed: a frame for anything else lays the picture it has.
//!
//! Its edges are smoothed by drawing it a few times, each a part of a pixel aside, and taking the
//! mean: over as many frames once it stays still, so a drag costs one drawing a frame. It was drawn
//! with four samples a pixel instead, resolved as the pass ended, the samples and their 24-bit
//! depth in memory of the GPU's own tiles only (transient). On a Mali-G57 MC2 (a Lenovo Idea Tab
//! Plus, 2026-12) nothing of that pass seemed to reach its picture, not even its clear, and rows of
//! blocks the memory held before were laid over the canvas. Nothing else in the app draws so: here
//! too, now, is only what 3D painting draws with on the same GPUs (see `scene.rs`).

use procraft_engine::figure::{PropMesh, Quat, SkinVertex, SkinnedMesh, V3, cross, dot, rotate, scaled, sub, unit};
use procraft_engine::geom::IRect;
use procraft_engine::mesh::Mesh;

use crate::canvas::{buffer_init, read_texture};
use crate::{Gpu, GpuError};

/// The most joints a figure has (the shader's room).
pub const MOST_FIGURE_JOINTS: usize = 72;
/// The most lights there is room for.
pub const MOST_FIGURE_LIGHTS: usize = 6;
/// The side of the picture the lights' shadows share.
const SHADOWS: u32 = 2048;
/// A model of more triangles than this throws none: they would be drawn again for every light.
const MOST_SHADED: u32 = 400_000;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// How far aside each of a pixel's drawings is (pixels): the first in its middle, for while it
/// moves.
const ASIDE: [[f32; 2]; 5] = [[0.0, 0.0], [-0.125, -0.375], [0.375, -0.125], [-0.375, 0.125], [0.125, 0.375]];
/// The side of the pieces a picture is drawn and read back in: what a tablet has room to smooth at
/// once, however big the canvas.
const TILE: u32 = 2048;
/// A figure's clay.
const CLAY: [f32; 4] = [0.80, 0.775, 0.745, 1.0];

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct CornerGpu {
    position: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    /// (whole numbers as floats: every other corner the app draws is of floats)
    joints: [f32; 2],
    weight: f32,
    /// How much of its picture's side goes by over one of the figure's units.
    detail: f32,
    /// Two more joints, and how much of it is each one's.
    more: [f32; 2],
    shares: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
struct LightGpu {
    at: [f32; 4],
    way: [f32; 4],
    color: [f32; 4],
    more: [f32; 4],
    shadow: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ViewUniform {
    clip: [[f32; 4]; 4],
    right: [f32; 4],
    up: [f32; 4],
    eye: [f32; 4],
    light: [f32; 4],
    convert: [[f32; 4]; 3],
    lay: [f32; 4],
    lamps: [f32; 4],
    also: [f32; 4],
    lights: [LightGpu; MOST_FIGURE_LIGHTS],
    joints: [[[f32; 4]; 4]; MOST_FIGURE_JOINTS],
}

/// A colour picture for one of a model's parts: straight RGBA8, its rows from the top.
#[derive(Clone, Debug)]
pub struct PartPicture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LightKind {
    /// From one way, as far off as the sun.
    Sun,
    /// Every way from where it is.
    Lamp,
    /// A cone from where it is.
    Spot,
}

/// A light on a figure, in the figure's space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FigureLight {
    pub kind: LightKind,
    pub at: V3,
    /// The way it shines (a unit vector; a lamp's isn't used).
    pub way: V3,
    /// Linear, by how strong it is; a lamp's or a spotlight's is that at `reach` from it.
    pub color: V3,
    pub reach: f32,
    /// A spotlight's: how far off its middle its cone begins to fade, and where it ends (radians).
    pub cone: [f32; 2],
}

/// How a figure is seen, but for the window's size.
#[derive(Clone, Debug, PartialEq)]
pub struct FigureLook {
    /// Clip space from the figure's (columns).
    pub clip: [[f32; 4]; 4],
    /// The camera's turn and place in the figure's space.
    pub turn: Quat,
    pub eye: V3,
    /// The lights, no more than [`MOST_FIGURE_LIGHTS`], and how strong the sky is (1 as it was
    /// with one light).
    pub lights: Vec<FigureLight>,
    pub sky: f32,
    /// Whether the lights throw shadows, and a ball round all that throws them.
    pub shadows: bool,
    pub round: (V3, f32),
    /// The joint shown as chosen, and what of its twist is after the joints.
    pub chosen: Option<usize>,
    pub chosen_twist: Option<usize>,
    /// Where each joint is now, and the turn it has from rest, with its place at rest.
    pub joints: Vec<(V3, Quat, V3)>,
    /// Where each prop is, its turn and its size: moved by joints of their own, after the figure's.
    pub props: Vec<(V3, Quat, f32)>,
    /// sRGB's colours to the target's (rows, in linear light), if they differ.
    pub convert: Option<[[f32; 3]; 3]>,
}

struct Drawn {
    size: (u32, u32),
    depth: wgpu::TextureView,
    picture: wgpu::Texture,
    view: wgpu::TextureView,
    lay: wgpu::BindGroup,
    /// One more drawing of it, to be joined into the picture.
    more: wgpu::TextureView,
    join: wgpu::BindGroup,
    look: Option<FigureLook>,
    /// How many of its drawings (see [`ASIDE`]) the picture is the mean of.
    joined: usize,
}

/// A mesh on the GPU.
struct Solid {
    corners: wgpu::Buffer,
    triangles: wgpu::Buffer,
    /// Each part's run of the triangles' corners, and how it looks.
    parts: Vec<(std::ops::Range<u32>, wgpu::BindGroup)>,
}

/// A figure or model on the GPU, and what it holds or has about it.
pub struct FigureView {
    solid: Solid,
    /// The props, all in one.
    props: Option<Solid>,
    part_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    pipeline: wgpu::RenderPipeline,
    view: wgpu::Buffer,
    view_bind: wgpu::BindGroup,
    view_layout: wgpu::BindGroupLayout,
    /// What draws each light's shadow, and the picture of them once there are any.
    shade: Shade,
    shadows: Option<(wgpu::TextureView, wgpu::TextureView)>,
    /// What joins one more drawing into the picture.
    join: wgpu::RenderPipeline,
    lay_layout: wgpu::BindGroupLayout,
    lay_module: wgpu::ShaderModule,
    /// What lays the picture over a target, by the target's format.
    lay: Option<(wgpu::TextureFormat, wgpu::RenderPipeline)>,
    /// And over a smaller one.
    lay_small: Option<(wgpu::TextureFormat, wgpu::RenderPipeline)>,
    drawn: Option<Drawn>,
    /// How many times it was drawn (not only laid again).
    draws: u64,
}

/// What the lights' shadows are drawn with.
struct Shade {
    pipeline: wgpu::RenderPipeline,
    view: wgpu::BindGroup,
    /// Each light's number.
    which: Vec<wgpu::BindGroup>,
}

impl Solid {
    fn shade(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_vertex_buffer(0, self.corners.slice(..));
        pass.set_index_buffer(self.triangles.slice(..), wgpu::IndexFormat::Uint32);
        if let Some(end) = self.parts.iter().map(|(run, _)| run.end).max() {
            pass.draw_indexed(0..end, 0, 0..1);
        }
    }

    fn new(
        gpu: &Gpu,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        corners: &[CornerGpu],
        triangles: &[[u32; 3]],
        parts: &[(std::ops::Range<u32>, [f32; 4], Option<&PartPicture>)],
    ) -> Solid {
        let device = &gpu.device;
        let kept = wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST;
        let corners = buffer_init(device, "figure", bytemuck::cast_slice(corners), kept);
        let triangles =
            buffer_init(device, "figure triangles", bytemuck::cast_slice(triangles), wgpu::BufferUsages::INDEX);
        let blank = PartPicture { width: 1, height: 1, rgba: vec![0; 4] };
        let parts = parts
            .iter()
            .map(|(run, base, picture)| {
                let base = buffer_init(device, "figure colour", bytemuck::bytes_of(base), wgpu::BufferUsages::UNIFORM);
                let picture = part_texture(gpu, picture.unwrap_or(&blank))
                    .unwrap_or_else(|| part_texture_of(gpu, &[(1, 1, vec![0; 4])]));
                let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("figure part"),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: base.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&picture) },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
                    ],
                });
                (run.clone(), bind)
            })
            .collect();
        Solid { corners, triangles, parts }
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_vertex_buffer(0, self.corners.slice(..));
        pass.set_index_buffer(self.triangles.slice(..), wgpu::IndexFormat::Uint32);
        for (run, bind) in &self.parts {
            pass.set_bind_group(1, bind, &[]);
            pass.draw_indexed(run.clone(), 0, 0..1);
        }
    }
}

/// A figure's corners as the GPU takes them.
fn skin_corners(mesh: &SkinnedMesh) -> Vec<CornerGpu> {
    let corner = |v: &SkinVertex| CornerGpu {
        position: v.position,
        normal: v.normal,
        uv: [0.0; 2],
        joints: v.joints.map(f32::from),
        weight: v.weight,
        detail: 0.0,
        more: v.also.map(|(j, _)| f32::from(j)),
        shares: v.also.map(|(_, w)| w),
    };
    mesh.vertices.iter().map(corner).collect()
}

impl FigureView {
    /// A figure of clay.
    pub fn figure(gpu: &Gpu, mesh: &SkinnedMesh) -> FigureView {
        let all = 0..mesh.triangles.len() as u32 * 3;
        FigureView::new(gpu, &skin_corners(mesh), &mesh.triangles, &[(all, CLAY, None)])
    }

    /// No figure at all, for props by themselves.
    pub fn nothing(gpu: &Gpu) -> FigureView {
        // (a buffer can't be empty)
        let corner = CornerGpu {
            position: [0.0; 3],
            normal: [0.0; 3],
            uv: [0.0; 2],
            joints: [0.0; 2],
            weight: 0.0,
            detail: 0.0,
            more: [0.0; 2],
            shares: [0.0; 2],
        };
        FigureView::new(gpu, &[corner], &[[0; 3]], &[])
    }

    /// The figure's corners moved to `mesh`'s: the same mesh, shaped otherwise.
    pub fn reshape(&mut self, gpu: &Gpu, mesh: &SkinnedMesh) {
        let corners = skin_corners(mesh);
        let bytes: &[u8] = bytemuck::cast_slice(&corners);
        if bytes.len() as u64 == self.solid.corners.size() {
            gpu.queue.write_buffer(&self.solid.corners, 0, bytes);
        }
        self.changed();
    }

    /// Another figure's mesh in its place, whatever its corners are.
    pub fn remesh(&mut self, gpu: &Gpu, mesh: &SkinnedMesh) {
        let all = 0..mesh.triangles.len() as u32 * 3;
        let parts = [(all, CLAY, None)];
        self.solid = Solid::new(gpu, &self.part_layout, &self.sampler, &skin_corners(mesh), &mesh.triangles, &parts);
        self.changed();
    }

    /// `props` with the figure, each moved by the joint given with it (see [`FigureLook::props`]).
    pub fn set_props(&mut self, gpu: &Gpu, props: &[(std::sync::Arc<PropMesh>, usize)]) {
        let (mut corners, mut triangles, mut parts) = (Vec::new(), Vec::new(), Vec::new());
        for (mesh, joint) in props {
            let (first, from) = (corners.len() as u32, triangles.len() as u32);
            corners.extend(mesh.vertices.iter().map(|(position, normal)| CornerGpu {
                position: *position,
                normal: *normal,
                uv: [0.0; 2],
                joints: [*joint as f32; 2],
                weight: 0.0,
                detail: 0.0,
                more: [0.0; 2],
                shares: [0.0; 2],
            }));
            triangles.extend(mesh.triangles.iter().map(|t| t.map(|i| i + first)));
            let runs = mesh.runs.iter();
            parts.extend(runs.map(|(run, look)| ((from + run.start) * 3..(from + run.end) * 3, *look, None)));
        }
        let made = || Solid::new(gpu, &self.part_layout, &self.sampler, &corners, &triangles, &parts);
        self.props = (!triangles.is_empty()).then(made);
        self.changed();
    }

    /// What was drawn is of what it was.
    fn changed(&mut self) {
        if let Some(d) = self.drawn.as_mut() {
            d.look = None;
        }
    }

    /// A model, all of it on one joint, each part in its colour or (where `pictures` has one for
    /// it) its picture.
    pub fn model(gpu: &Gpu, mesh: &Mesh, pictures: &[Option<PartPicture>]) -> FigureView {
        let corners: Vec<CornerGpu> = mesh
            .vertices
            .iter()
            .zip(details(mesh))
            .map(|(v, detail)| CornerGpu {
                position: v.position,
                normal: v.normal,
                uv: v.uv,
                joints: [0.0; 2],
                weight: 0.0,
                detail,
                more: [0.0; 2],
                shares: [0.0; 2],
            })
            .collect();
        let parts: Vec<_> = mesh
            .parts
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let picture = pictures.get(i).and_then(Option::as_ref);
                let named = mesh.materials.iter().any(|m| m.name == p.material && m.color.is_some());
                // (its last: how much it shines)
                let c = if named { mesh.surface(i).0 } else { [CLAY[0], CLAY[1], CLAY[2]] };
                let shine = 1.0 - mesh.surface(i).1 * 0.8;
                (p.first as u32 * 3..(p.first + p.count) as u32 * 3, [c[0], c[1], c[2], shine], picture)
            })
            .collect();
        FigureView::new(gpu, &corners, &mesh.triangles, &parts)
    }

    fn new(
        gpu: &Gpu,
        corners: &[CornerGpu],
        triangles: &[[u32; 3]],
        parts: &[(std::ops::Range<u32>, [f32; 4], Option<&PartPicture>)],
    ) -> FigureView {
        let device = &gpu.device;
        let uniform = |binding, visibility| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let texture = |binding, filterable| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(label), entries })
        };
        let both = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let view_layout = layout("figure view", &[uniform(0, both), texture(2, false)]);
        let shade_layout = layout("figure shade", &[uniform(0, both)]);
        let lay_layout = layout("figure laid", &[uniform(0, both), texture(1, false)]);
        let part_layout = layout(
            "figure part",
            &[
                uniform(0, wgpu::ShaderStages::FRAGMENT),
                texture(1, true),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        );
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("figure"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/figure.wgsl").into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("figure"),
            bind_group_layouts: &[Some(&view_layout), Some(&part_layout)],
            immediate_size: 0,
        });
        let shade_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("figure shade"),
            bind_group_layouts: &[Some(&shade_layout), Some(&shade_layout)],
            immediate_size: 0,
        });
        let drawing = |label, layout, corner, colour| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some(corner),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<CornerGpu>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![
                            0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x2, 4 => Float32, 5 => Float32,
                            6 => Float32x2, 7 => Float32x2
                        ],
                    })],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(colour),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(FORMAT.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline = drawing("figure", &pipeline_layout, "corner", "shade");
        let shade = drawing("figure shade", &shade_pipeline_layout, "shaded_corner", "shaded");
        let view = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("figure view"),
            size: size_of::<ViewUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let one = |buffer: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("figure shade"),
                layout: &shade_layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
            })
        };
        let which = |i: usize| {
            let number = [i as f32, 0.0, 0.0, 0.0f32];
            one(&buffer_init(device, "figure light", bytemuck::bytes_of(&number), wgpu::BufferUsages::UNIFORM))
        };
        let shade = Shade { pipeline: shade, view: one(&view), which: (0..MOST_FIGURE_LIGHTS).map(which).collect() };
        let none = part_texture_of(gpu, &[(1, 1, vec![255; 4])]);
        let view_bind = view_bound(gpu, &view_layout, &view, &none);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("figure picture"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let solid = Solid::new(gpu, &part_layout, &sampler, corners, triangles, parts);
        // (weighed by the blend's constant: a new drawing's share of the mean)
        let shares = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Constant,
            dst_factor: wgpu::BlendFactor::OneMinusConstant,
            operation: wgpu::BlendOperation::Add,
        };
        let shares = wgpu::BlendState { color: shares, alpha: shares };
        let join = laying_pipeline(gpu, &lay_layout, &module, FORMAT, ("whole", "join"), shares);
        FigureView {
            join,
            solid,
            props: None,
            part_layout,
            sampler,
            pipeline,
            view,
            view_bind,
            view_layout,
            shade,
            shadows: None,
            lay_layout,
            lay_module: module,
            lay: None,
            lay_small: None,
            drawn: None,
            draws: 0,
        }
    }

    /// How many times it has been drawn, not counting frames that laid the picture it had.
    pub fn draws(&self) -> u64 {
        self.draws
    }

    /// Lays the figure as `look` sees it over `target` (`size` pixels), `opacity` of it showing.
    /// Whether it would be smoother shown so once more.
    pub fn show(
        &mut self,
        gpu: &Gpu,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        look: &FigureLook,
        opacity: f32,
    ) -> bool {
        let size = (size.0.max(1), size.1.max(1));
        if self.drawn.as_ref().is_none_or(|d| d.size != size) {
            self.drawn = Some(self.room(gpu, size));
        }
        let joined = self.drawn.as_ref().filter(|d| d.look.as_ref() == Some(look)).map_or(0, |d| d.joined);
        let aside = ASIDE.get(joined).copied();
        let clip = moved_aside(look.clip, aside.unwrap_or_default(), size);
        let seen = uniform(look, clip, pixel(look.clip, size.1), opacity, self.shades(look));
        gpu.queue.write_buffer(&self.view, 0, bytemuck::bytes_of(&seen));
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("figure") });
        if joined == 0 {
            self.shade(gpu, &mut encoder, look);
        }
        if aside.is_some() {
            self.draws += 1;
            if let Some(d) = self.drawn.as_ref() {
                self.draw(&mut encoder, d, joined);
            }
            if let Some(d) = self.drawn.as_mut() {
                if joined == 0 {
                    d.look = Some(look.clone());
                }
                d.joined = joined + 1;
            }
        }
        if self.lay.as_ref().is_none_or(|(f, _)| *f != format) {
            self.lay = Some((format, self.lay_pipeline(gpu, format, "whole", "lay")));
        }
        if let (Some(d), Some((_, pipeline))) = (self.drawn.as_ref(), self.lay.as_ref()) {
            lay_onto(&mut encoder, target, pipeline, &d.lay, 1.0);
        }
        gpu.queue.submit([encoder.finish()]);
        if self.draws == 1
            && let Some(d) = self.drawn.as_ref()
        {
            tell_drawn(gpu, d, look);
        }
        joined + 1 < ASIDE.len()
    }

    /// Lays the figure as last shown (see [`FigureView::show`]) over a smaller `target` in
    /// `encoder`, as much of it showing: what the glass over it blurs.
    pub fn show_small(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
    ) {
        if self.lay_small.as_ref().is_none_or(|(f, _)| *f != format) {
            self.lay_small = Some((format, self.lay_pipeline(gpu, format, "whole_small", "lay_small")));
        }
        if let (Some(d), Some((_, pipeline))) = (self.drawn.as_ref(), self.lay_small.as_ref()) {
            lay_onto(encoder, target, pipeline, &d.lay, 1.0);
        }
    }

    /// The figure as `look` sees it on a `width` × `height` canvas, read back (premultiplied
    /// RGBA8): what of the canvas it reaches, and that part's pixels; none if it reaches none of it.
    /// Waits for the GPU.
    pub fn picture(
        &mut self,
        gpu: &Gpu,
        look: &FigureLook,
        width: u32,
        height: u32,
    ) -> Result<Option<(IRect, Vec<u8>)>, GpuError> {
        let look = FigureLook { chosen: None, chosen_twist: None, ..look.clone() };
        let (w, h) = (width.max(1), height.max(1));
        let side = TILE.min(gpu.device.limits().max_texture_dimension_2d);
        let size = (side.min(w), side.min(h));
        let room = self.room(gpu, size);
        let mut tiles: Vec<(u32, u32, IRect, Vec<u8>)> = Vec::new();
        let shades = self.shades(&look);
        let mut shaded = false;
        for y0 in (0..h).step_by(size.1 as usize) {
            for x0 in (0..w).step_by(size.0 as usize) {
                let clip = tile_clip(look.clip, (w, h), (x0, y0), size);
                for (k, aside) in ASIDE.into_iter().enumerate() {
                    let seen = uniform(&look, moved_aside(clip, aside, size), pixel(look.clip, h), 1.0, shades);
                    gpu.queue.write_buffer(&self.view, 0, bytemuck::bytes_of(&seen));
                    let mut encoder = gpu
                        .device
                        .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("figure picture") });
                    if !shaded {
                        self.shade(gpu, &mut encoder, &look);
                        shaded = true;
                    }
                    self.draw(&mut encoder, &room, k);
                    gpu.queue.submit([encoder.finish()]);
                }
                let rgba = read_texture(gpu, &room.picture, size.0, size.1)?;
                // (the last tiles reach past the canvas)
                if let Some(r) = painted(&rgba, size.0, (w - x0).min(size.0), (h - y0).min(size.1)) {
                    tiles.push((x0, y0, r, rgba));
                }
            }
        }
        let on = |x0: u32, y0: u32, r: &IRect| IRect {
            x0: r.x0 + x0 as i32,
            y0: r.y0 + y0 as i32,
            x1: r.x1 + x0 as i32,
            y1: r.y1 + y0 as i32,
        };
        let Some(all) = tiles.iter().map(|(x, y, r, _)| on(*x, *y, r)).reduce(|a, b| a.union(b)) else {
            return Ok(None);
        };
        let row = all.width() as usize * 4;
        let mut out = vec![0u8; row * all.height() as usize];
        for (x0, y0, r, rgba) in &tiles {
            let place = on(*x0, *y0, r);
            for y in 0..r.height() as usize {
                let from = ((r.y0 as usize + y) * size.0 as usize + r.x0 as usize) * 4;
                let to = ((place.y0 - all.y0) as usize + y) * row + (place.x0 - all.x0) as usize * 4;
                let long = r.width() as usize * 4;
                if let (Some(a), Some(b)) = (out.get_mut(to..to + long), rgba.get(from..from + long)) {
                    a.copy_from_slice(b);
                }
            }
        }
        Ok(Some((all, out)))
    }

    /// Whether its lights' shadows are drawn.
    fn shades(&self, look: &FigureLook) -> bool {
        look.shadows && self.solid.parts.iter().map(|(run, _)| run.end / 3).max().unwrap_or(0) < MOST_SHADED
    }

    /// Draws how deep each light reaches, each in a tile of its own.
    fn shade(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, look: &FigureLook) {
        if !self.shades(look) || look.lights.is_empty() {
            return;
        }
        if self.shadows.is_none() {
            let texture = |label, format, usage| {
                let made = gpu.texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: SHADOWS, height: SHADOWS, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                });
                made.create_view(&Default::default())
            };
            let mut kept = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
            if crate::textures_uncompressed() {
                kept |= wgpu::TextureUsages::STORAGE_BINDING;
            }
            let deep = texture("figure shadows", FORMAT, kept);
            self.view_bind = view_bound(gpu, &self.view_layout, &self.view, &deep);
            self.shadows =
                Some((deep, texture("figure shadows' depth", DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT)));
        }
        let Some((deep, depth)) = &self.shadows else { return };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("figure shadows"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: deep,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::WHITE), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.shade.pipeline);
        pass.set_bind_group(0, &self.shade.view, &[]);
        let (across, side) = shadow_tiles(look.lights.len());
        for (i, which) in self.shade.which.iter().enumerate().take(look.lights.len()) {
            let (x, y) = (i as u32 % across * side, i as u32 / across * side);
            pass.set_viewport(x as f32, y as f32, side as f32, side as f32, 0.0, 1.0);
            pass.set_scissor_rect(x, y, side, side);
            pass.set_bind_group(1, which, &[]);
            self.solid.shade(&mut pass);
            if let Some(props) = &self.props {
                props.shade(&mut pass);
            }
        }
    }

    /// Room to draw it `size` big.
    fn room(&self, gpu: &Gpu, size: (u32, u32)) -> Drawn {
        let texture = |label, format, usage| {
            gpu.texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let mut kept = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        // (uncompressed where the canvas's own are: a Mali compresses none a shader can write)
        if crate::textures_uncompressed() {
            kept |= wgpu::TextureUsages::STORAGE_BINDING;
        }
        let picture = texture("figure drawn", FORMAT, kept | wgpu::TextureUsages::COPY_SRC);
        let view = picture.create_view(&wgpu::TextureViewDescriptor::default());
        let more = texture("figure drawn again", FORMAT, kept).create_view(&Default::default());
        let read = |label, view: &wgpu::TextureView| {
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &self.lay_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.view.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(view) },
                ],
            })
        };
        Drawn {
            size,
            depth: texture("figure depth", DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT)
                .create_view(&Default::default()),
            lay: read("figure laid", &view),
            join: read("figure joined", &more),
            picture,
            view,
            more,
            look: None,
            joined: 0,
        }
    }

    /// Draws it into `to`'s picture, which is the mean of `joined` drawings so far: the first
    /// straight into it, another beside it and then joined in.
    fn draw(&self, encoder: &mut wgpu::CommandEncoder, to: &Drawn, joined: usize) {
        self.draw_once(encoder, if joined == 0 { &to.view } else { &to.more }, &to.depth);
        if joined > 0 {
            lay_onto(encoder, &to.view, &self.join, &to.join, 1.0 / (joined as f64 + 1.0));
        }
    }

    fn draw_once(&self, encoder: &mut wgpu::CommandEncoder, to: &wgpu::TextureView, depth: &wgpu::TextureView) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("figure"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: to,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.view_bind, &[]);
        self.solid.draw(&mut pass);
        if let Some(props) = &self.props {
            props.draw(&mut pass);
        }
    }

    fn lay_pipeline(
        &self,
        gpu: &Gpu,
        format: wgpu::TextureFormat,
        corners: &str,
        colour: &str,
    ) -> wgpu::RenderPipeline {
        let blend = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
        laying_pipeline(gpu, &self.lay_layout, &self.lay_module, format, (corners, colour), blend)
    }
}

/// Tells the log what came of a figure's first drawing: how much of its picture is painted and
/// where, beside where its joints lie, so a log from a GPU that draws it wrong says so. Waits for
/// the GPU, once a figure.
fn tell_drawn(gpu: &Gpu, drawn: &Drawn, look: &FigureLook) {
    let (w, h) = drawn.size;
    let rgba = match read_texture(gpu, &drawn.picture, w, h) {
        Ok(rgba) => rgba,
        Err(e) => return log::warn!("the figure drawn couldn't be read back: {e}"),
    };
    let count = rgba.as_chunks::<4>().0.iter().filter(|px| px[3] != 0).count();
    let [right, up, back, at] = look.clip;
    let joints = look.joints.iter().map(|(p, ..)| {
        let on = |k: usize| right.get(k).zip(up.get(k)).zip(back.get(k).zip(at.get(k)));
        let on = |k| on(k).map_or(0.0, |((r, u), (b, a))| r * p[0] + u * p[1] + b * p[2] + a);
        let deep = on(3).max(f32::MIN_POSITIVE);
        ((on(0) / deep + 1.0) * 0.5 * w as f32, (1.0 - on(1) / deep) * 0.5 * h as f32)
    });
    let far = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let (x0, y0, x1, y1) = joints.fold(far, |b, (x, y)| (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y)));
    log::info!(
        "a figure drawn on {w}x{h}: {count} pixels painted, in {:?}; its joints in {x0:.0},{y0:.0} to {x1:.0},{y1:.0}",
        painted(&rgba, w, w, h).map(|r| (r.x0, r.y0, r.x1, r.y1))
    );
}

/// What lays a drawn picture over the whole of a `format` target by `module`'s `corners` and
/// `colour`.
fn laying_pipeline(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    (corners, colour): (&str, &str),
    blend: wgpu::BlendState,
) -> wgpu::RenderPipeline {
    let laid = gpu.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("figure laid"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("figure laid"),
        layout: Some(&laid),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(corners),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(colour),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState { format, blend: Some(blend), write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The drawn picture bound as `picture` laid over the whole of `target` by `pipeline`,
/// whose blend may take `share` as its constant.
fn lay_onto(
    encoder: &mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    picture: &wgpu::BindGroup,
    share: f64,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("figure laid"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_blend_constant(wgpu::Color { r: share, g: share, b: share, a: share });
    pass.set_bind_group(0, picture, &[]);
    pass.draw(0..3, 0..1);
}

/// How much of its picture's side goes by over one unit of `mesh`, at each corner: the mean of the
/// triangles there. The shader picks the picture's smaller levels by it, taking no derivatives,
/// which some phones' GPUs get wrong and then draw nothing at all.
fn details(mesh: &Mesh) -> Vec<f32> {
    let mut sums = vec![(0.0f32, 0.0f32); mesh.vertices.len()];
    for t in &mesh.triangles {
        let [Some(a), Some(b), Some(c)] = t.map(|i| mesh.vertices.get(i as usize)) else { continue };
        let side = |v: &V3| [v[0] - a.position[0], v[1] - a.position[1], v[2] - a.position[2]];
        let (p, q) = (side(&b.position), side(&c.position));
        let across = [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]];
        let area = across.iter().map(|c| c * c).sum::<f32>().sqrt();
        let (u, v) = ([b.uv[0] - a.uv[0], b.uv[1] - a.uv[1]], [c.uv[0] - a.uv[0], c.uv[1] - a.uv[1]]);
        let laid = (u[0] * v[1] - u[1] * v[0]).abs();
        let detail = (laid / area).sqrt();
        if detail.is_finite() {
            for i in t {
                if let Some((sum, n)) = sums.get_mut(*i as usize) {
                    *sum += detail;
                    *n += 1.0;
                }
            }
        }
    }
    sums.into_iter().map(|(sum, n)| sum / n.max(1.0)).collect()
}

/// How much of the figure's space a pixel of a picture `height` tall spans, for each unit of depth
/// (clip w), as `clip` sees it. Taken for the whole picture, so its pieces pick the same levels.
fn pixel(clip: [[f32; 4]; 4], height: u32) -> f32 {
    let dot = |a: V3, b: V3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let [right, up, back, _] = clip;
    let (down, deep) = ([right[1], up[1], back[1]], [right[3], up[3], back[3]]);
    // (where the figure is moved to on the canvas is in both: only what is across the view counts)
    let along = dot(down, deep).powi(2) / dot(deep, deep).max(f32::MIN_POSITIVE);
    let scale = (dot(down, down) - along).max(0.0).sqrt();
    2.0 / (scale * height as f32).max(1e-6)
}

/// How many tiles go across the shadows' picture for `lights` of them, and the side of each.
fn shadow_tiles(lights: usize) -> (u32, u32) {
    let across = match lights {
        0 | 1 => 1,
        2..=4 => 2,
        _ => 3,
    };
    (across, SHADOWS / across)
}

fn view_bound(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    view: &wgpu::Buffer,
    shadows: &wgpu::TextureView,
) -> wgpu::BindGroup {
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("figure view"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: view.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(shadows) },
        ],
    })
}

/// A light as the shader takes it, its shadow over the ball `round` in a tile `side` pixels wide.
fn light_gpu(light: &FigureLight, (middle, radius): (V3, f32), side: u32) -> LightGpu {
    let radius = radius.max(1e-6);
    let sun = light.kind == LightKind::Sun;
    let off = sub(middle, light.at);
    let far = dot(off, off).sqrt();
    let way = unit(if light.kind == LightKind::Lamp { off } else { light.way });
    let across = unit(cross(if way[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] }, way));
    let up = cross(way, across);
    // from where it looks, how wide, and how deep
    let from = if sun { sub(middle, scaled(way, radius)) } else { light.at };
    let deep = dot(sub(middle, from), way);
    let (near, end) = if sun { (0.0, 2.0 * radius) } else { ((deep - radius).max(radius * 0.02), deep + radius) };
    let end = end.max(near + radius * 0.1);
    let wide = match light.kind {
        LightKind::Sun => radius,
        // (all of the ball, from outside it; from inside, as much as one picture can hold)
        LightKind::Lamp if far > radius * 1.03 => radius / (far * far - radius * radius).sqrt(),
        LightKind::Lamp => 4.0,
        LightKind::Spot => light.cone[1].clamp(0.02, 1.33).tan() * 1.02,
    };
    let wide = wide.min(4.0f32.max(if sun { radius } else { 0.0 }));
    // (each a row over a point and 1)
    let row = |axis: V3, k: f32| [axis[0] * k, axis[1] * k, axis[2] * k, -dot(axis, from) * k];
    let [ax, ay] = [row(across, 1.0 / wide), row(up, 1.0 / wide)];
    let mut az = row(way, 1.0 / (end - near));
    az[3] -= near / (end - near);
    let aw = if sun { [0.0, 0.0, 0.0, 1.0] } else { row(way, 1.0) };
    let mut shadow = [[0.0; 4]; 4];
    for ((((column, x), y), z), w) in shadow.iter_mut().zip(ax).zip(ay).zip(az).zip(aw) {
        *column = [x, y, z, w];
    }
    let step = 2.0 * wide / side as f32;
    let kind = match light.kind {
        LightKind::Sun => 0.0,
        LightKind::Lamp => 1.0,
        LightKind::Spot => 2.0,
    };
    let wide_as = |v: V3, w: f32| [v[0], v[1], v[2], w];
    let toward = if sun { scaled(way, -1.0) } else { way };
    let [fades, ends] = light.cone;
    LightGpu {
        at: wide_as(light.at, kind),
        way: wide_as(toward, if sun { 1.0 } else { end }),
        color: wide_as(light.color, ends.cos()),
        more: [
            fades.min(ends - 0.005).cos(),
            light.reach * light.reach,
            if sun { step } else { 0.0 },
            if sun { 0.0 } else { step },
        ],
        shadow,
    }
}

fn uniform(look: &FigureLook, clip: [[f32; 4]; 4], pixel: f32, opacity: f32, shades: bool) -> ViewUniform {
    let (across, side) = shadow_tiles(look.lights.len());
    let mut lights = [LightGpu::default(); MOST_FIGURE_LIGHTS];
    for (to, light) in lights.iter_mut().zip(&look.lights) {
        *to = light_gpu(light, look.round, side);
    }
    let count = look.lights.len().min(MOST_FIGURE_LIGHTS) as f32;
    let number = |joint: Option<usize>| joint.map_or(-1.0, |i| i as f32);
    let wide = |v: V3, w: f32| [v[0], v[1], v[2], w];
    let mut joints = [[[0.0; 4]; 4]; MOST_FIGURE_JOINTS];
    for (m, (at, turn, rest)) in joints.iter_mut().zip(&look.joints) {
        // from rest: off the joint's place, turned, and to where the joint is
        let moved = rotate(*turn, *rest);
        *m = [
            wide(rotate(*turn, [1.0, 0.0, 0.0]), 0.0),
            wide(rotate(*turn, [0.0, 1.0, 0.0]), 0.0),
            wide(rotate(*turn, [0.0, 0.0, 1.0]), 0.0),
            [at[0] - moved[0], at[1] - moved[1], at[2] - moved[2], 1.0],
        ];
    }
    for (m, (at, turn, size)) in joints.iter_mut().skip(look.joints.len()).zip(&look.props) {
        *m = [
            wide(rotate(*turn, [*size, 0.0, 0.0]), 0.0),
            wide(rotate(*turn, [0.0, *size, 0.0]), 0.0),
            wide(rotate(*turn, [0.0, 0.0, *size]), 0.0),
            wide(*at, 1.0),
        ];
    }
    let convert = match look.convert {
        Some([a, b, c]) => [wide(a, 1.0), wide(b, 0.0), wide(c, 0.0)],
        None => [[0.0; 4]; 3],
    };
    ViewUniform {
        clip,
        right: wide(rotate(look.turn, [1.0, 0.0, 0.0]), 0.0),
        up: wide(rotate(look.turn, [0.0, 1.0, 0.0]), 0.0),
        eye: wide(look.eye, 1.0),
        light: wide([0.0; 3], number(look.chosen)),
        convert,
        lay: [opacity.clamp(0.0, 1.0), pixel, 0.0, 0.0],
        lamps: [count, look.sky.max(0.0), if shades { across as f32 } else { 0.0 }, side as f32],
        also: [number(look.chosen_twist), 0.0, 0.0, 0.0],
        lights,
        joints,
    }
}

/// `clip` with what it shows moved `aside` pixels of a `size` picture.
fn moved_aside(clip: [[f32; 4]; 4], aside: [f32; 2], size: (u32, u32)) -> [[f32; 4]; 4] {
    let (dx, dy) = (aside[0] * 2.0 / size.0 as f32, aside[1] * 2.0 / size.1 as f32);
    clip.map(|[x, y, z, k]| [x + dx * k, y + dy * k, z, k])
}

/// `clip`, which fills a `whole` picture, filling instead the `size` part of it from `at`.
fn tile_clip(clip: [[f32; 4]; 4], whole: (u32, u32), at: (u32, u32), size: (u32, u32)) -> [[f32; 4]; 4] {
    let (w, h) = (whole.0 as f32, whole.1 as f32);
    let (tw, th) = (size.0 as f32, size.1 as f32);
    let (sx, sy) = (w / tw, h / th);
    // the tile's middle, in the whole's clip space
    let (mx, my) = ((at.0 as f32 + tw / 2.0) / w * 2.0 - 1.0, 1.0 - (at.1 as f32 + th / 2.0) / h * 2.0);
    clip.map(|[x, y, z, k]| [(x - mx * k) * sx, (y - my * k) * sy, z, k])
}

/// The box of what is painted in the first `w` × `h` of `rgba` (`row` pixels wide).
fn painted(rgba: &[u8], row: u32, w: u32, h: u32) -> Option<IRect> {
    let mut found: Option<IRect> = None;
    for (y, line) in rgba.chunks_exact(row as usize * 4).take(h as usize).enumerate() {
        let on = |px: &[u8; 4]| px[3] != 0;
        let Some(line) = line.as_chunks::<4>().0.get(..w as usize) else { continue };
        if let (Some(a), Some(b)) = (line.iter().position(on), line.iter().rposition(on)) {
            let r = IRect { x0: a as i32, y0: y as i32, x1: b as i32 + 1, y1: y as i32 + 1 };
            found = Some(found.map_or(r, |f| f.union(r)));
        }
    }
    found
}

/// `picture` on the GPU, premultiplied, with its smaller levels, so a model far off doesn't sparkle.
fn part_texture(gpu: &Gpu, picture: &PartPicture) -> Option<wgpu::TextureView> {
    let (mut w, mut h) = (picture.width, picture.height);
    let most = gpu.device.limits().max_texture_dimension_2d;
    if w == 0 || h == 0 || w > most || h > most || picture.rgba.len() != w as usize * h as usize * 4 {
        return None;
    }
    let mut rgba = picture.rgba.clone();
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = u16::from(px[3]);
        for c in px.iter_mut().take(3) {
            *c = ((u16::from(*c) * a + 127) / 255) as u8;
        }
    }
    let mut levels = vec![(w, h, rgba)];
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let next = {
            let (_, _, above) = levels.last()?;
            let mut next = Vec::with_capacity(nw as usize * nh as usize * 4);
            for y in 0..nh {
                for x in 0..nw {
                    let mut sum = [0u32; 4];
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let (sx, sy) = ((x * 2 + dx).min(w - 1) as usize, (y * 2 + dy).min(h - 1) as usize);
                        let i = (sy * w as usize + sx) * 4;
                        for (s, c) in sum.iter_mut().zip(above.get(i..i + 4).unwrap_or(&[0; 4])) {
                            *s += u32::from(*c);
                        }
                    }
                    next.extend(sum.map(|s| ((s + 2) / 4) as u8));
                }
            }
            next
        };
        (w, h) = (nw, nh);
        levels.push((w, h, next));
    }
    Some(part_texture_of(gpu, &levels))
}

fn part_texture_of(gpu: &Gpu, levels: &[(u32, u32, Vec<u8>)]) -> wgpu::TextureView {
    let (w, h) = levels.first().map_or((1, 1), |(w, h, _)| (*w, *h));
    let texture = gpu.texture(&wgpu::TextureDescriptor {
        label: Some("figure picture"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: levels.len().max(1) as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (k, (w, h, rgba)) in levels.iter().enumerate() {
        gpu.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: k as u32,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(*h) },
            wgpu::Extent3d { width: *w, height: *h, depth_or_array_layers: 1 },
        );
    }
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}
