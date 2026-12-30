//! The moving background and the glass on it, drawn by one shader (glass.wgsl).
//!
//! iced draws, inside one layer, plain rectangles first, then these shapes, then images and text. A widget
//! that puts plain rectangles on glass therefore draws them in a layer of its own (`Glass` does that for
//! its content).

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse, overlay};
use iced::animation::{Animation, Easing};
use iced::widget::shader::{Pipeline, Primitive, Viewport};
use iced::{Color, Event, Length, Point, Rectangle, Size, Theme, Vector, wgpu, window};

use super::Element;
use super::look::{Look, Pane, Pill};
use super::motion::lerp;

type Renderer = iced::Renderer;

/// Each shape on screen has its own part of one uniform buffer, used again in every frame.
const STRIDE: u64 = 1280;
const SLOTS: u32 = 512;
/// The slot of a shape that found none.
const LEFT_OUT: u32 = u32::MAX;

/// The gradient's pace.
const SPEED: f32 = 0.45;
/// How far around a shape its shadow reaches, in points.
const SHADOW_ROOM: f32 = 14.0;
/// The gradient's texture has a pixel for this many of the window's each way; the gradient is smooth.
const GRADIENT_SCALE: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    rect: [f32; 4],
    tint: [f32; 4],
    shadow: [f32; 4],
    res: [f32; 2],
    pointer: [f32; 2],
    time: f32,
    px: f32,
    radius: f32,
    bend: f32,
    fall: f32,
    sat: f32,
    distortion: f32,
    swirl: f32,
    kind: f32,
    srgb: f32,
    scale: f32,
    light: f32,
    rim: f32,
    glow: f32,
    fade_from: f32,
    fade_to: f32,
    cached: f32,
    pad: [f32; 3],
    colors: [[f32; 4]; 6],
}

/// The graph of the speeds, as the shader takes it.
#[derive(Debug, Clone)]
pub struct Curves {
    /// For each moment the heights of download and upload in points, and their slopes.
    pub points: Vec<[f32; 4]>,
    /// Where the first moment is, and the distance between two, in points.
    pub from: f32,
    pub step: f32,
    /// Where the pointer is.
    pub hair: Option<f32>,
}

/// The most moments a graph can have: the length of the shader's list.
pub const MOMENTS: usize = 60;

/// Where the gradient is in its course. Every glass on screen reads the same clock.
#[derive(Debug, Clone, Default)]
pub struct Clock(Rc<Cell<f32>>);

impl Clock {
    pub fn at(seconds: f32) -> Self {
        Clock(Rc::new(Cell::new(seconds)))
    }

    fn now(&self) -> f32 {
        self.0.get()
    }
}

#[derive(Debug, Clone)]
enum Shape {
    /// With a radius, a picture of the whole background in that rectangle.
    Background {
        radius: f32,
    },
    Card(Pane, f32),
    Pane(Pane),
    Pill(Pill, f32),
    Groove(Color, f32),
    Primary,
    Graph(Curves),
    Lens(Box<Lens>),
    /// The lit glass rim alone, over a surface something else draws; with `true`, its right edge only.
    Rim(f32, bool),
    /// The frosted band over the top of a scrolled list: solid down to the first height (points from the
    /// window's top), fading out by the second.
    Edge(f32, f32),
}

/// What a lens lies on.
#[derive(Debug, Clone, Copy)]
pub enum Under {
    /// The glass of a card or of the sidebar.
    Pane(Pane),
    /// A dialog's colour.
    Solid(Color),
}

/// 1.5.5's Liquid Glass lens, on a switch's knob or on the sidebar's selection. Lengths are in points.
#[derive(Debug, Clone)]
pub struct Lens {
    pub body: Rectangle,
    pub radius: f32,
    pub under: Under,
    /// The switch's track or the segmented control's groove under the lens: where, its colour and its
    /// corners.
    pub track: Option<(Rectangle, Color, f32)>,
    /// How far in from the rim the glass bends, and how far it bends what is under it at most.
    pub bevel: f32,
    pub refraction: f32,
    pub dispersion: f32,
    /// 1 is the resting look, 0 clear glass.
    pub frost: f32,
    pub rim: f32,
    pub top: f32,
    pub caustic: f32,
    pub inner: f32,
    pub shadow: Color,
    pub shadow_softness: f32,
    pub shadow_offset: f32,
    pub magnification: f32,
    /// How much what is seen through the rim is softened.
    pub blur: f32,
    /// The resting look: this colour over what is under, by its alpha; the rim darkens it by `rest_edge`.
    pub rest: Color,
    pub rest_edge: f32,
    /// The light of a press: where, how white, how far it reaches.
    pub press_light: Option<(Point, f32, f32)>,
    /// How much the pointer lights the rim.
    pub hover: f32,
    /// 1.5.5's design unit in points: the rim's line and the shading's bands are measured in it.
    pub unit: f32,
    /// Resting glass: how much of `rest` covers what the glass bends.
    pub cover: f32,
    /// Tinted glass thins towards its rim by this much (1.5.5's `edgeClear`).
    pub edge_clear: f32,
    /// The whole glass brightened by this factor (1: as it is).
    pub brightness: f32,
}

/// The page's own background, for a control that lies on no glass.
pub const PAGE: Under =
    Under::Pane(Pane { tint: Color::TRANSPARENT, saturation: 1.6, shadow: Color::TRANSPARENT });

/// 1.5.5's resting glass (liquid-glass/glass-layer.tsx, clear, as glass.tsx puts it on the chosen
/// segment, the sidebar's chosen row and the glass buttons): what lies under it bent at the rim, `tint`
/// over it by its alpha, and lit as a lens is, at full strength. Its optics are designed for glass 120
/// units tall.
pub fn resting(look: &'static Look, tint: Color, body: Rectangle, radius: f32, under: Under) -> Lens {
    pressed(look, tint, body, radius, under, 0.0, body.height)
}

/// The same glass `press` of the way into a press (0 to 1), as 1.5.5 deepens its bevel, bend and
/// shadow; shaded for the height it has at rest.
pub fn pressed(
    look: &'static Look,
    tint: Color,
    body: Rectangle,
    radius: f32,
    under: Under,
    press: f32,
    rest_height: f32,
) -> Lens {
    const DESIGN: f32 = 120.0;
    let unit = rest_height / DESIGN;
    let pc = press.clamp(0.0, 1.0);
    let pill = radius >= body.height / 2.0 - 0.5;
    let radius = radius.min(body.height / 2.0).min(body.width / 2.0);
    let bevel = lerp(DESIGN * 0.42, 62.0, pc);
    let bevel = if pill { bevel } else { bevel.min(radius / unit * 1.2) };
    Lens {
        body,
        radius,
        under,
        track: None,
        bevel: bevel * unit,
        refraction: lerp(44.0, 37.0, pc) * unit,
        dispersion: 0.0,
        frost: 0.0,
        // 1.5.5's light theme shades the inside of white glass less (LIGHT_OPTICS).
        rim: 0.55,
        top: 0.3,
        caustic: 0.08,
        inner: if look.dark { 0.1 } else { 0.04 },
        shadow: Color { a: 0.12 * lerp(0.55, 1.0, pc), ..Color::BLACK },
        shadow_softness: 34.0 * lerp(0.6, 1.0, pc) * unit,
        shadow_offset: 22.0 * lerp(0.5, 1.0, pc) * unit,
        magnification: 0.0,
        blur: 1.0,
        rest: Color { a: 1.0, ..tint },
        rest_edge: 0.0,
        press_light: None,
        hover: 0.0,
        unit,
        cover: tint.a,
        edge_clear: 0.0,
        brightness: 1.0,
    }
}

#[derive(Debug)]
struct Drawing {
    shape: Shape,
    look: &'static Look,
    /// The shape itself: its corner, in points from the corner of the primitive's bounds, and its size.
    /// The bounds leave room for the shadow, and hold only the part of a tall card that is in view.
    from: Vector,
    size: Size,
    time: f32,
    pointer: Option<Point>,
    glow: f32,
    slot: AtomicU32,
}

pub struct GlassPipeline {
    pipeline: wgpu::RenderPipeline,
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    srgb: bool,
    used: u32,
    /// The gradient at the window's pixels, drawn once a frame by `gradient_pipeline`.
    gradient_pipeline: wgpu::RenderPipeline,
    texture_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    texture: wgpu::Texture,
    texture_group: wgpu::BindGroup,
    /// What the texture holds: the moment, the window's size and the gradient's colours.
    holds: Option<GradientKey>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct GradientKey {
    time: f32,
    res: [f32; 2],
    colors: [[f32; 4]; 6],
}

impl GlassPipeline {
    fn texture(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        size: [u32; 2],
    ) -> (wgpu::Texture, wgpu::BindGroup) {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glass gradient"),
            size: wgpu::Extent3d { width: size[0].max(1), height: size[1].max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass gradient"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
            ],
        });
        (texture, group)
    }

    /// Draws the gradient into the texture before the frame, with the uniforms in `slot`.
    fn draw_gradient(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, slot: u32, size: [u32; 2]) {
        let current = self.texture.size();
        if [current.width, current.height] != size {
            (self.texture, self.texture_group) =
                Self::texture(device, &self.texture_layout, &self.sampler, size);
        }
        let view = self.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("glass gradient") });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("glass gradient"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.gradient_pipeline);
            pass.set_bind_group(0, &self.bind_group, &[slot * STRIDE as u32]);
            pass.draw(0..3, 0..1);
        }
        queue.submit(Some(encoder.finish()));
    }
}

impl Pipeline for GlassPipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("glass"),
            source: wgpu::ShaderSource::Wgsl(include_str!("glass.wgsl").into()),
        });
        let size = (std::mem::size_of::<Uniforms>() + MOMENTS * 16) as u64;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glass"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(size),
                },
                count: None,
            }],
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("glass"),
            size: STRIDE * u64::from(SLOTS),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(size),
                }),
            }],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glass gradient"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("glass gradient"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let (texture, texture_group) = Self::texture(device, &texture_layout, &sampler, [1, 1]);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glass"),
            bind_group_layouts: &[&layout, &texture_layout],
            push_constant_ranges: &[],
        });
        let gradient_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glass gradient"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let gradient_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("glass gradient"),
            layout: Some(&gradient_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_gradient"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("glass"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        Self {
            pipeline,
            buffer,
            bind_group,
            srgb: format.is_srgb(),
            used: 0,
            gradient_pipeline,
            texture_layout,
            sampler,
            texture,
            texture_group,
            holds: None,
        }
    }

    fn trim(&mut self) {
        self.used = 0;
    }
}

const fn parts(color: Color) -> [f32; 4] {
    [color.r, color.g, color.b, color.a]
}

impl Primitive for Drawing {
    type Pipeline = GlassPipeline;

    fn prepare(
        &self,
        pipeline: &mut GlassPipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let _timer = crate::frame_log::time(crate::frame_log::Part::Glass);
        let px = viewport.scale_factor();
        let res = viewport.physical_size();
        let clear = Color::TRANSPARENT;
        let (kind, tint, shadow, saturation, radius, rim) = match &self.shape {
            Shape::Background { radius, .. } => (0.0, clear, clear, 1.0, *radius * px, 0.0),
            // With Liquid Glass the card's rim is lit glass that answers the pointer (`rim` 2); without,
            // 1.5.5's skin ring.
            Shape::Card(pane, radius) => (
                1.0,
                pane.tint,
                pane.shadow,
                pane.saturation,
                *radius,
                if super::motion::liquid() { 2.0 } else { 0.0 },
            ),
            Shape::Pane(pane) => (2.0, pane.tint, clear, pane.saturation, 0.0, 0.0),
            Shape::Pill(pill, radius) => (3.0, pill.tint, pill.shadow, 1.0, *radius, pill.rim),
            Shape::Groove(color, radius) => (4.0, *color, clear, 1.0, *radius, 0.0),
            Shape::Primary => (5.0, clear, self.look.primary_shadow, 1.0, bounds.height, 0.0),
            Shape::Graph(curves) => {
                (6.0, self.look.accent, self.look.accent_text, curves.points.len() as f32, 0.0, 0.0)
            }
            Shape::Rim(radius, _) => (8.0, clear, clear, 1.0, *radius, 0.0),
            Shape::Edge(..) => (9.0, self.look.sidebar.tint, clear, self.look.sidebar.saturation, 0.0, 0.0),
            Shape::Lens(lens) => match lens.under {
                Under::Pane(pane) => (7.0, pane.tint, lens.shadow, pane.saturation, 0.0, 0.0),
                Under::Solid(_) => (7.0, clear, lens.shadow, 1.0, 0.0, 0.0),
            },
        };
        let mut colors = self.look.mesh.map(parts);
        if let (Shape::Primary, Some(shades)) = (&self.shape, self.look.primary) {
            colors[..4].copy_from_slice(&shades.map(parts));
        }
        let (mut bend, mut fall, mut glow) = (0.04, 14.0, self.glow);
        if let Shape::Rim(_, edge) = self.shape {
            bend = if edge { 1.0 } else { 0.0 };
        }
        if let Shape::Lens(lens) = &self.shape {
            glow = lens.hover;
        }
        if let Shape::Graph(curves) = &self.shape {
            colors[0] = parts(self.look.fg3);
            (bend, fall, glow) = (curves.from, curves.step, curves.hair.unwrap_or(-1.0));
        }
        let fade = match self.shape {
            Shape::Edge(solid, end) => (solid, end),
            Shape::Rim(_, true) => SIDEBAR_RIM_FADE,
            _ => (0.0, 0.0),
        };
        // The window's background draws the gradient into the texture once a frame; the shapes after it
        // with the same colours read it. A picture of a skin has colours of its own.
        let key = GradientKey { time: self.time, res: [res.width as f32, res.height as f32], colors };
        let window = !matches!(self.shape, Shape::Background { radius, .. } if radius > 0.0)
            && !matches!(self.shape, Shape::Primary | Shape::Graph(_));
        let mut uniforms = Uniforms {
            rect: [
                (bounds.x + self.from.x) * px,
                (bounds.y + self.from.y) * px,
                self.size.width * px,
                self.size.height * px,
            ],
            tint: parts(tint),
            shadow: parts(shadow),
            res: [res.width as f32, res.height as f32],
            pointer: self.pointer.map_or([-1e5, -1e5], |p| [p.x * px, p.y * px]),
            time: self.time,
            px,
            radius,
            bend,
            fall,
            sat: saturation,
            distortion: 0.5,
            swirl: 0.25,
            kind,
            srgb: if pipeline.srgb { 1.0 } else { 0.0 },
            scale: 0.85,
            light: if self.look.dark { 0.0 } else { 1.0 },
            rim,
            glow,
            fade_from: fade.0 * px,
            fade_to: fade.1 * px,
            cached: 0.0,
            pad: [0.0; 3],
            colors,
        };
        // Each shape of a frame has its own part of the buffer; past the last, a shape is left out rather
        // than overwrite the values of one drawn before it.
        if pipeline.used >= SLOTS {
            self.slot.store(LEFT_OUT, Ordering::Relaxed);
            return;
        }
        if matches!(self.shape, Shape::Background { radius, .. } if radius <= 0.0)
            && pipeline.holds != Some(key)
            && pipeline.used + 1 < SLOTS
        {
            let size = [res.width.div_ceil(GRADIENT_SCALE), res.height.div_ceil(GRADIENT_SCALE)];
            let slot = pipeline.used;
            pipeline.used += 1;
            let gradient = Uniforms { rect: [0.0, 0.0, size[0] as f32, size[1] as f32], ..uniforms };
            queue.write_buffer(&pipeline.buffer, u64::from(slot) * STRIDE, bytemuck::bytes_of(&gradient));
            pipeline.draw_gradient(device, queue, slot, size);
            pipeline.holds = Some(key);
        }
        if window && pipeline.holds == Some(key) {
            uniforms.cached = 1.0;
        }
        // A lens is drawn by a widget without the clock: it reads the gradient the background drew in
        // this frame.
        if let (Shape::Lens(_), Some(held)) = (&self.shape, pipeline.holds)
            && held.res == key.res
            && held.colors == colors
        {
            uniforms.time = held.time;
            uniforms.cached = 1.0;
        }
        let slot = pipeline.used;
        pipeline.used += 1;
        self.slot.store(slot, Ordering::Relaxed);
        let at = u64::from(slot) * STRIDE;
        queue.write_buffer(&pipeline.buffer, at, bytemuck::bytes_of(&uniforms));
        if let Shape::Graph(curves) = &self.shape {
            let points = &curves.points[..curves.points.len().min(MOMENTS)];
            let after = at + std::mem::size_of::<Uniforms>() as u64;
            queue.write_buffer(&pipeline.buffer, after, bytemuck::cast_slice(points));
        }
        if let Shape::Lens(lens) = &self.shape {
            let after = at + std::mem::size_of::<Uniforms>() as u64;
            queue.write_buffer(&pipeline.buffer, after, bytemuck::cast_slice(&lens_values(lens, px)));
        }
    }

    fn draw(&self, pipeline: &GlassPipeline, pass: &mut wgpu::RenderPass<'_>) -> bool {
        let slot = self.slot.load(Ordering::Relaxed);
        if slot == LEFT_OUT {
            return true;
        }
        let offset = slot * STRIDE as u32;
        pass.set_pipeline(&pipeline.pipeline);
        pass.set_bind_group(0, &pipeline.bind_group, &[offset]);
        pass.set_bind_group(1, &pipeline.texture_group, &[]);
        pass.draw(0..3, 0..1);
        true
    }
}

/// The lens's values in the order glass.wgsl reads them from `speeds`.
fn lens_values(lens: &Lens, px: f32) -> [[f32; 4]; 10] {
    let rect = |r: Rectangle| [r.x * px, r.y * px, r.width * px, r.height * px];
    let (track, track_color, track_radius) =
        lens.track.map_or(([0.0; 4], [0.0; 4], 0.0), |(r, c, radius)| (rect(r), parts(c), radius * px));
    let solid = match lens.under {
        Under::Solid(color) => parts(Color { a: 1.0, ..color }),
        Under::Pane(_) => [0.0; 4],
    };
    let (at, white, reach) = lens.press_light.unwrap_or((Point::ORIGIN, 0.0, 0.0));
    [
        track,
        track_color,
        [lens.bevel * px, lens.refraction * px, lens.dispersion, lens.frost],
        [lens.rim, lens.top, lens.caustic, lens.inner],
        [lens.shadow_softness * px, lens.shadow_offset * px, lens.magnification, lens.blur * px],
        parts(lens.rest),
        solid,
        [at.x * px, at.y * px, white, reach * px],
        [lens.radius * px, lens.rest_edge, lens.unit * px, track_radius],
        [lens.cover, lens.edge_clear, lens.brightness, 0.0],
    ]
}

struct Draw<'a> {
    look: &'static Look,
    time: f32,
    pointer: Option<Point>,
    glow: f32,
    renderer: &'a mut Renderer,
}

impl Draw<'_> {
    fn shape(self, bounds: Rectangle, shape: Shape) {
        self.shape_within(bounds, shape, None);
    }

    /// Draws only what lies in `view`. The graphics driver refuses an area over 8,192 pixels high, which a
    /// card with a long list on it passes; the whole program would end there.
    fn shape_within(self, bounds: Rectangle, shape: Shape, view: Option<Rectangle>) {
        let inset = match &shape {
            Shape::Background { .. } | Shape::Pane(_) | Shape::Rim(..) | Shape::Edge(..) => 0.0,
            // A moving lens's wide shadow reaches 1.6 offsets and 1.5 softnesses below it (glass.wgsl);
            // drawn in less room, it ended in a straight cut.
            Shape::Lens(lens) => SHADOW_ROOM.max(1.6 * lens.shadow_offset + 1.5 * lens.shadow_softness + 1.0),
            _ => SHADOW_ROOM,
        };
        let whole = bounds.expand(inset);
        // A point more on each side, so that rounding to pixels cuts nothing off.
        let Some(area) = view.map_or(Some(whole), |view| whole.intersection(&view.expand(1.0))) else {
            return;
        };
        let drawing = Drawing {
            shape,
            look: self.look,
            from: Vector::new(bounds.x - area.x, bounds.y - area.y),
            size: bounds.size(),
            time: self.time,
            pointer: self.pointer,
            glow: self.glow,
            slot: AtomicU32::new(0),
        };
        iced_wgpu::primitive::Renderer::draw_primitive(self.renderer, area, drawing);
    }
}

/// Draws a pill of glass, for the controls. `glow` is how much the pointer lights its rim.
pub fn draw_pill(
    renderer: &mut Renderer,
    look: &'static Look,
    pill: Pill,
    bounds: Rectangle,
    radius: f32,
    pointer: Option<Point>,
    glow: f32,
) {
    Draw { look, time: 0.0, pointer, glow, renderer }.shape(bounds, Shape::Pill(pill, radius));
}

/// Draws the lit glass rim of a surface drawn by something else (a dialog), with Liquid Glass on.
pub fn draw_rim(
    renderer: &mut Renderer,
    look: &'static Look,
    bounds: Rectangle,
    radius: f32,
    pointer: Option<Point>,
) {
    if super::motion::liquid() {
        let glow = if pointer.is_some_and(|at| bounds.contains(at)) { 1.0 } else { 0.0 };
        Draw { look, time: 0.0, pointer, glow, renderer }.shape(bounds, Shape::Rim(radius, false));
    }
}

/// Draws a lens of Liquid Glass.
pub fn draw_lens(renderer: &mut Renderer, look: &'static Look, lens: Lens, pointer: Option<Point>) {
    let bounds = lens.body;
    Draw { look, time: 0.0, pointer, glow: 0.0, renderer }.shape(bounds, Shape::Lens(Box::new(lens)));
}

/// Draws the primary button's shaded pill, as light draws it with reduced motion.
pub fn draw_primary(renderer: &mut Renderer, look: &'static Look, bounds: Rectangle, glow: f32) {
    Draw { look, time: 0.0, pointer: None, glow, renderer }.shape(bounds, Shape::Primary);
}

/// Draws the speeds.
pub fn draw_curves(renderer: &mut Renderer, look: &'static Look, curves: Curves, bounds: Rectangle) {
    Draw { look, time: 0.0, pointer: None, glow: 0.0, renderer }.shape(bounds, Shape::Graph(curves));
}

/// Draws the recess a segmented control or a bar lies in.
pub fn draw_groove(
    renderer: &mut Renderer,
    look: &'static Look,
    color: Color,
    bounds: Rectangle,
    radius: f32,
) {
    Draw { look, time: 0.0, pointer: None, glow: 0.0, renderer }.shape(bounds, Shape::Groove(color, radius));
}

/// The moving background. It keeps the clock: it moves it on `fps` times a second while `moving`, which
/// redraws the window, and redraws it at once when the pointer moves, for the light that follows it.
pub struct Background {
    look: &'static Look,
    clock: Clock,
    moving: bool,
    fps: u32,
    radius: f32,
}

impl Background {
    pub fn new(look: &'static Look, clock: Clock, moving: bool, fps: u32) -> Self {
        Background { look, clock, moving, fps: fps.clamp(1, 120), radius: 0.0 }
    }

    /// The whole background, standing still, in a rectangle with round corners.
    pub fn picture(look: &'static Look, clock: Clock, radius: f32) -> Self {
        Background { look, clock, moving: false, fps: 1, radius }
    }
}

#[derive(Default)]
struct Pace {
    last: Option<Instant>,
}

impl<Message> Widget<Message, Theme, Renderer> for Background {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Pace>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Pace::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let size = Widget::<Message, Theme, Renderer>::size(self);
        layout::atomic(limits, size.width, size.height)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let pace = tree.state.downcast_mut::<Pace>();
        match event {
            Event::Window(window::Event::RedrawRequested(now)) if self.moving => {
                let step = Duration::from_secs(1) / self.fps;
                let last = *pace.last.get_or_insert(*now);
                let since = now.saturating_duration_since(last);
                if since >= step {
                    // A pause, such as a window that was hidden, is no reason for a jump.
                    let seconds = since.min(4 * step).as_secs_f32();
                    self.clock.0.set(self.clock.now() + seconds * SPEED);
                    pace.last = Some(*now);
                    shell.request_redraw_at(*now + step);
                } else {
                    shell.request_redraw_at(last + step);
                }
            }
            Event::Window(window::Event::RedrawRequested(_)) => pace.last = None,
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) => {
                shell.request_redraw()
            }
            _ => {}
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let look = self.look;
        Draw { look, time: self.clock.now(), pointer: None, glow: 0.0, renderer }
            .shape(layout.bounds(), Shape::Background { radius: self.radius });
    }
}

impl<'a, Message: 'a> From<Background> for Element<'a, Message> {
    fn from(background: Background) -> Self {
        Element::new(background)
    }
}

/// Glass around some content: a card, or the sidebar's pane.
pub struct Glass<'a, Message> {
    content: Element<'a, Message>,
    look: &'static Look,
    clock: Clock,
    pane: bool,
    /// Whether it grows under the pointer.
    grows: bool,
    on_press: Option<Box<dyn Fn(Point) -> Message + 'a>>,
}

/// A card: it lights up and grows a little under the pointer.
pub fn card<'a, Message>(
    look: &'static Look,
    clock: &Clock,
    content: impl Into<Element<'a, Message>>,
) -> Glass<'a, Message> {
    Glass { content: content.into(), look, clock: clock.clone(), pane: false, grows: true, on_press: None }
}

/// A plain pane without corners or a rim.
pub fn pane<'a, Message>(
    look: &'static Look,
    clock: &Clock,
    content: impl Into<Element<'a, Message>>,
) -> Glass<'a, Message> {
    Glass { content: content.into(), look, clock: clock.clone(), pane: true, grows: false, on_press: None }
}

impl<'a, Message> Glass<'a, Message> {
    /// Keeps its size under the pointer, and only lights up: a card that holds a whole list.
    pub fn still(mut self) -> Self {
        self.grows = false;
        self
    }

    /// What a click does; it gets the pointer's place in the window.
    pub fn on_press(mut self, message: impl Fn(Point) -> Message + 'a) -> Self {
        self.on_press = Some(Box::new(message));
        self
    }
}

const CARD_RADIUS: f32 = 14.0;
/// How much a card grows on each side under the pointer.
const GROWTH: f32 = 1.5;
/// With Liquid Glass a card under the pointer swells further, as glass.
const LIQUID_GROWTH: f32 = 2.0;

struct Hover {
    over: Animation<bool>,
    now: Instant,
    pressed: bool,
}

impl<Message> Widget<Message, Theme, Renderer> for Glass<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Hover>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Hover {
            over: Animation::new(false).easing(Easing::EaseOutCubic).duration(Duration::from_millis(380)),
            now: Instant::now(),
            pressed: false,
        })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        if self.pane {
            return;
        }
        let hover = tree.state.downcast_mut::<Hover>();
        let over = cursor.is_over(layout.bounds());
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                hover.now = *now;
                if over != hover.over.value() {
                    hover.over.go_mut(over, *now);
                }
                if hover.over.is_animating(*now) {
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if over && self.on_press.is_some() && !shell.is_event_captured() =>
            {
                hover.pressed = true;
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if std::mem::take(&mut hover.pressed) =>
            {
                if let (true, Some(on_press), Some(at)) = (over, &self.on_press, cursor.position()) {
                    shell.publish(on_press(at));
                    shell.capture_event();
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let inner =
            self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer);
        if inner == mouse::Interaction::None && self.on_press.is_some() && cursor.is_over(layout.bounds()) {
            return mouse::Interaction::Pointer;
        }
        inner
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(visible) = bounds.expand(SHADOW_ROOM).intersection(viewport) else { return };
        let look = self.look;
        let time = self.clock.now();
        if self.pane {
            Draw { look, time, pointer: None, glow: 0.0, renderer }.shape(bounds, Shape::Pane(look.sidebar));
            // With Liquid Glass the pane's right edge is a lit glass rim that answers the pointer.
            if super::motion::liquid() {
                let glow = if cursor.position().is_some() { 1.0 } else { 0.0 };
                Draw { look, time, pointer: cursor.position(), glow, renderer }
                    .shape(bounds, Shape::Rim(0.0, true));
            }
        } else {
            let hover = tree.state.downcast_ref::<Hover>();
            let over = hover.over.interpolate(0.0, 1.0, hover.now);
            let pointer = cursor.position();
            let growth = match (self.grows, super::motion::liquid()) {
                (false, _) => 0.0,
                (true, true) => LIQUID_GROWTH,
                (true, false) => GROWTH,
            };
            Draw { look, time, pointer, glow: over, renderer }.shape_within(
                bounds.expand(growth * over),
                Shape::Card(look.card, CARD_RADIUS),
                Some(*viewport),
            );
        }
        renderer.with_layer(visible, |renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                layout,
                cursor,
                viewport,
            );
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

impl<'a, Message: 'a> From<Glass<'a, Message>> for Element<'a, Message> {
    fn from(glass: Glass<'a, Message>) -> Self {
        Element::new(glass)
    }
}

/// A surface drawn by its content (a dialog) with the lit glass rim over its frame.
pub struct Rimmed<'a, Message> {
    content: Element<'a, Message>,
    look: &'static Look,
    radius: f32,
}

pub fn rimmed<'a, Message>(
    look: &'static Look,
    radius: f32,
    content: impl Into<Element<'a, Message>>,
) -> Rimmed<'a, Message> {
    Rimmed { content: content.into(), look, radius }
}

impl<Message> Widget<Message, Theme, Renderer> for Rimmed<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        // The rim's light follows the pointer.
        if let Event::Mouse(mouse::Event::CursorMoved { .. }) = event
            && super::motion::liquid()
        {
            shell.request_redraw();
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
        draw_rim(renderer, self.look, layout.bounds(), self.radius, cursor.position());
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

impl<'a, Message: 'a> From<Rimmed<'a, Message>> for Element<'a, Message> {
    fn from(rimmed: Rimmed<'a, Message>) -> Self {
        Element::new(rimmed)
    }
}

/// A list that reaches up to the window's top and scrolls under what stands at the page's top (its title,
/// a bar), as macOS's lists scroll under the toolbar. The top is drawn over this by the page; this draws a
/// frosted band under it, solid as far down as the top reaches (`cover` points) and fading out over
/// `EDGE_SOFT` more. The band shows as the list leaves its start, so a list at its start shows no band.
/// The pointer does nothing to the list under the solid part. The list's scroll bar is drawn here, below
/// the top, as macOS's starts below the toolbar: iced's own runs from the list's top edge and cannot be
/// moved down, so the list hides it.
pub struct ScrollEdge<'a, Message> {
    content: Element<'a, Message>,
    look: &'static Look,
    clock: Clock,
    cover: f32,
}

/// Where the sidebar's lit right edge comes in from the window's top, in points: none beside a page's
/// title, where the frosted band of a scrolled list meets the sidebar, in full below it.
const SIDEBAR_RIM_FADE: (f32, f32) = (50.0, 86.0);

/// How far the list scrolls before the band shows in full. It comes in eased, slowly at first, so that it
/// does not appear at once as the list leaves its start.
const EDGE_SHOW: f32 = 72.0;
/// The shortest time the band takes to come in or go, in seconds. A quick swipe reaches 72 pt in a frame
/// or two; the band then still fades over about nine frames at 60 Hz, eighteen at 120. A scroll slower
/// than 72 pt in this time (480 pt a second) is followed as it goes.
const EDGE_FADE: f32 = 0.15;

/// How much of the band the place the list is scrolled to asks for: none at its start, all from 72 pt.
fn band_target(scrolled: f32) -> f32 {
    let t = (scrolled / EDGE_SHOW).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The band's next opacity: towards `target`, by at most what `dt` seconds of the shortest fade allow.
fn band_follow(band: f32, target: f32, dt: f32) -> f32 {
    let most = dt / EDGE_FADE;
    if (target - band).abs() <= most { target } else { band + most.copysign(target - band) }
}
/// How far the band fades out below the top: short, so that its edge reads clearly, yet soft enough to
/// stay glass.
const EDGE_SOFT: f32 = 4.0;
/// How far below the band the blur reads what is there.
const EDGE_BLUR_ROOM: f32 = 24.0;

pub fn scroll_edge<'a, Message: 'a>(
    look: &'static Look,
    clock: &Clock,
    cover: f32,
    content: impl Into<Element<'a, Message>>,
) -> ScrollEdge<'a, Message> {
    // The wheel is paced inside the band, so the band and the scroll bar follow the list as it is shown.
    ScrollEdge { content: super::pace::paced(content).into(), look, clock: clock.clone(), cover }
}

/// The scroll bar: its width, its distance from the list's edges, and the shortest its scroller gets.
const BAR_WIDTH: f32 = 6.0;
const BAR_MARGIN: f32 = 3.0;
const BAR_SHORTEST: f32 = 24.0;

#[derive(Default)]
struct Edge {
    /// How far the list is scrolled from its start, how high the list is, and how high its content.
    scrolled: f32,
    shown: f32,
    whole: f32,
    /// A button went down on the list outside the band: until it is let go, the list has the pointer
    /// everywhere, so that dragging out of the list goes on.
    held: bool,
    /// Where on the scroller the pointer took it, while it drags it.
    grabbed: Option<f32>,
    /// How much of the band shows, as it follows the place the list is scrolled to, and the frame it
    /// last moved in; none while it rests.
    band: f32,
    band_last: Option<std::time::Instant>,
}

/// Scrolls the first scroll area inside to this distance from its start.
struct ScrollTo(f32, bool);

impl Operation for ScrollTo {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        if !self.1 {
            operate(self);
        }
    }

    fn scrollable(
        &mut self,
        _id: Option<&iced::widget::Id>,
        _bounds: Rectangle,
        _content_bounds: Rectangle,
        _translation: Vector,
        state: &mut dyn iced::advanced::widget::operation::Scrollable,
    ) {
        if !self.1 {
            state.scroll_to(iced::widget::scrollable::AbsoluteOffset { x: None, y: Some(self.0) });
            self.1 = true;
        }
    }
}

impl<Message> ScrollEdge<'_, Message> {
    /// Reads how far the list is scrolled and how high it is into the state; with `true` when it moved.
    fn look_at(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer) -> bool {
        let found = super::pace::first_scroll(&mut self.content, &mut tree.children[0], layout, renderer);
        let [scrolled, shown, whole] =
            found.map_or([0.0; 3], |seen| [seen.translation.y, seen.shown.height, seen.whole.height]);
        let state = tree.state.downcast_mut::<Edge>();
        let moved = scrolled != state.scrolled;
        (state.scrolled, state.shown, state.whole) = (scrolled, shown, whole);
        crate::frame_log::note_scroll(scrolled);
        moved
    }

    /// The scroll bar's rail and its scroller, below the top; none when the list does not scroll.
    fn bar(&self, state: &Edge, bounds: Rectangle) -> Option<(Rectangle, Rectangle)> {
        let room = state.whole - state.shown;
        let top = bounds.y + self.cover + BAR_MARGIN;
        let height = bounds.y + bounds.height - BAR_MARGIN - top;
        if room < 1.0 || height < BAR_SHORTEST {
            return None;
        }
        let rail = Rectangle {
            x: bounds.x + bounds.width - BAR_MARGIN - BAR_WIDTH,
            y: top,
            width: BAR_WIDTH,
            height,
        };
        // The scroller stands for the part of the list below the top.
        let seen = (state.shown - self.cover).max(1.0) / (state.whole - self.cover).max(1.0);
        let length = (height * seen).clamp(BAR_SHORTEST, height);
        let y = top + (height - length) * (state.scrolled / room).clamp(0.0, 1.0);
        Some((rail, Rectangle { y, height: length, ..rail }))
    }

    /// Where the pointer takes the scroll bar: the rail and the margins beside it.
    fn over_bar(&self, state: &Edge, bounds: Rectangle, cursor: mouse::Cursor) -> bool {
        self.bar(state, bounds).is_some_and(|(rail, _)| {
            let reach = Rectangle { x: rail.x - BAR_MARGIN, width: BAR_WIDTH + 2.0 * BAR_MARGIN, ..rail };
            cursor.is_over(reach)
        })
    }

    /// Scrolls the list so that the scroller, held `grab` below its top, is under the pointer at `y`.
    fn drag(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, y: f32, grab: f32) {
        let state = tree.state.downcast_ref::<Edge>();
        let Some((rail, scroller)) = self.bar(state, layout.bounds()) else { return };
        let room = state.whole - state.shown;
        let travel = (rail.height - scroller.height).max(1.0);
        let to = ((y - grab - rail.y) / travel).clamp(0.0, 1.0) * room;
        let list = &mut tree.children[0];
        self.content.as_widget_mut().operate(list, layout, renderer, &mut ScrollTo(to, false));
        self.look_at(tree, layout, renderer);
        // A list held at its end (Logs while it follows) counts from there.
        if (tree.state.downcast_ref::<Edge>().scrolled - to).abs() > 0.5 {
            let list = &mut tree.children[0];
            self.content.as_widget_mut().operate(list, layout, renderer, &mut ScrollTo(room - to, false));
            self.look_at(tree, layout, renderer);
        }
    }

    /// The pointer as the list gets it: away while it is over the solid band.
    fn for_list(&self, state: &Edge, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Cursor {
        let under = cursor.position().is_some_and(|at| bounds.contains(at) && at.y < bounds.y + self.cover);
        if under && !state.held { cursor.levitate() } else { cursor }
    }
}

impl<Message> Widget<Message, Theme, Renderer> for ScrollEdge<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Edge>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Edge::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let node = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        self.look_at(tree, Layout::new(&node), renderer);
        node
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let state = tree.state.downcast_ref::<Edge>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if self.over_bar(state, bounds, cursor) && !shell.is_event_captured() =>
            {
                let (Some(at), Some((_, scroller))) = (cursor.position(), self.bar(state, bounds)) else {
                    return;
                };
                // A press beside the scroller takes it by its middle.
                let grab = if (scroller.y..scroller.y + scroller.height).contains(&at.y) {
                    at.y - scroller.y
                } else {
                    scroller.height / 2.0
                };
                tree.state.downcast_mut::<Edge>().grabbed = Some(grab);
                self.drag(tree, layout, renderer, at.y, grab);
                shell.capture_event();
                shell.request_redraw();
                return;
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) if state.grabbed.is_some() => {
                let grab = state.grabbed.unwrap_or_default();
                self.drag(tree, layout, renderer, position.y, grab);
                shell.request_redraw();
                return;
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.grabbed.is_some() => {
                tree.state.downcast_mut::<Edge>().grabbed = None;
                shell.capture_event();
                shell.request_redraw();
                return;
            }
            _ => {}
        }
        let state = tree.state.downcast_mut::<Edge>();
        if let Event::Mouse(mouse::Event::ButtonPressed(_)) = event {
            state.held =
                cursor.position().is_some_and(|at| bounds.contains(at) && at.y >= bounds.y + self.cover);
        }
        let inner = self.for_list(state, bounds, cursor);
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            inner,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        if let Event::Mouse(mouse::Event::ButtonReleased(_)) = event {
            tree.state.downcast_mut::<Edge>().held = false;
        }
        let over_before = tree.state.downcast_ref::<Edge>().whole;
        if self.look_at(tree, layout, renderer) || over_before != tree.state.downcast_ref::<Edge>().whole {
            shell.request_redraw();
        }
        // The band follows the scroll on each frame, at most as fast as its shortest fade, and asks for
        // frames only until it is where the scroll puts it.
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let state = tree.state.downcast_mut::<Edge>();
            let target = band_target(state.scrolled);
            if super::motion::still() || state.band == target {
                (state.band, state.band_last) = (target, None);
            } else {
                let dt = super::motion::since(&mut state.band_last, *now);
                state.band = band_follow(state.band, target, dt);
                if state.band == target {
                    state.band_last = None;
                } else {
                    shell.request_redraw();
                }
            }
        }
        // The scroll bar shows while the pointer is on the list, so it is redrawn as the pointer comes
        // and goes.
        if let Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) = event {
            shell.request_redraw();
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let inner = self.for_list(tree.state.downcast_ref::<Edge>(), layout.bounds(), cursor);
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, inner, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let state = tree.state.downcast_ref::<Edge>();
        let inner = self.for_list(state, bounds, cursor);
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, inner, viewport);
        self.draw_band(state, renderer, bounds);
        // The scroll bar, over the band: as iced's own does, it shows while the pointer is on the list, more
        // on the bar itself and most while it drags it.
        let Some((_, scroller)) = self.bar(state, bounds) else { return };
        let on_list =
            cursor.position().is_some_and(|at| bounds.contains(at) && at.y >= bounds.y + self.cover);
        let strength = if state.grabbed.is_some() {
            0.45
        } else if self.over_bar(state, bounds, cursor) {
            0.4
        } else if on_list {
            0.18
        } else {
            return;
        };
        let color = Color { a: strength, ..self.look.fg };
        renderer.with_layer(bounds, |renderer| {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: scroller,
                    border: iced::border::rounded(BAR_WIDTH / 2.0),
                    ..Default::default()
                },
                color,
            );
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

impl<Message> ScrollEdge<'_, Message> {
    /// The frosted band, once the list has left its start.
    fn draw_band(&self, state: &Edge, renderer: &mut Renderer, bounds: Rectangle) {
        let shown = state.band;
        if shown <= 0.0 {
            return;
        }
        let (look, time) = (self.look, self.clock.now());
        let (solid, end) = (bounds.y + self.cover, bounds.y + self.cover + EDGE_SOFT);
        if super::frost::available() {
            // The content under the band, blurred; the copy reaches a little lower than the band, so
            // that the blur at its bottom takes in what is under it.
            let area =
                Rectangle { height: (self.cover + EDGE_SOFT + EDGE_BLUR_ROOM).min(bounds.height), ..bounds };
            super::frost::Frost::band(look, area, solid, end, shown).draw(renderer);
            return;
        }
        let band = Rectangle { height: (self.cover + EDGE_SOFT).min(bounds.height), ..bounds };
        renderer.with_layer(band, |renderer| {
            Draw { look, time, pointer: None, glow: shown, renderer }.shape(band, Shape::Edge(solid, end));
        });
    }
}

impl<'a, Message: 'a> From<ScrollEdge<'a, Message>> for Element<'a, Message> {
    fn from(edge: ScrollEdge<'a, Message>) -> Self {
        Element::new(edge)
    }
}

#[cfg(test)]
mod tests {
    use super::{band_follow, band_target};

    // Guards against the frosted band appearing at once: a quick swipe moves the list past 72 pt between
    // two frames, and the band must still take several frames to come in, and to go when the list is back
    // at its start.
    #[test]
    fn a_quick_swipe_still_fades_the_band() {
        let frame = 1.0 / 120.0;
        let mut band = 0.0;
        let mut frames = 0;
        while band < 1.0 {
            band = band_follow(band, band_target(400.0), frame);
            frames += 1;
        }
        assert!(frames >= 15, "in {frames} frames");
        let after_one = band_follow(1.0, band_target(0.0), frame);
        assert!(after_one > 0.9, "{after_one}");
    }

    // Guards against a slow scroll lagging behind: a target that moves slower than the fade is followed
    // as it goes.
    #[test]
    fn a_slow_scroll_is_followed_as_it_goes() {
        let frame = 1.0 / 120.0;
        let mut band = 0.0;
        for step in 1..=120 {
            let target = band_target(step as f32 * 0.6);
            band = band_follow(band, target, frame);
            assert_eq!(band, target, "at {step}");
        }
    }
}
