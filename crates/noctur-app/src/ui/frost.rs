//! Real blur of what is drawn before it, for the frosted band over a scrolled list, popups of frosted glass
//! (`frosted`) and the page behind a dialog. A shader cannot read the frame it draws into, so `Frost` copies its area of the frame and blurs
//! the copy (frost.wgsl). That needs a frame that can be copied: the frame of a picture can, and the
//! window's can where its surface allows it, which iced_wgpu does only with Noctur's change
//! (vendor/iced_wgpu/NOCTUR.md). Where the frame cannot be copied, `available` turns false after the first
//! try, and the band falls back to the background glass.wgsl works out, the dialog to its plain veil.

use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};

use iced::advanced::layout::{self, Layout};
use iced::advanced::mouse;
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{Tree, Widget};
use iced::widget::shader::{Pipeline, Primitive, Viewport};
use iced::{Color, Element, Length, Rectangle, Size, Theme, wgpu};

use super::look::Look;

type Renderer = iced::Renderer;

/// Whether the frame can be copied: not known before the first frame, then yes or no.
static COPYABLE: AtomicU8 = AtomicU8::new(UNKNOWN);
const UNKNOWN: u8 = 0;
const YES: u8 = 1;
const NO: u8 = 2;

/// Whether real blur can be drawn: the window's surface can be copied (known once it is made), and the
/// last frame could be. Pictures drawn without a window have no surface, and their frames can be copied.
pub fn available() -> bool {
    let surface = iced_wgpu::window::compositor::SURFACE_COPYABLE.load(Ordering::Relaxed);
    surface != NO && COPYABLE.load(Ordering::Relaxed) != NO
}

/// Each blur in a frame has its own part of the uniform buffer.
const STRIDE: u64 = 256;
const SLOTS: u32 = 16;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    area: [f32; 4],
    tint: [f32; 4],
    solid: f32,
    end: f32,
    shown: f32,
    sat: f32,
    srgb: f32,
    radius: f32,
    shadow_y: f32,
    shadow_blur: f32,
    panel: [f32; 4],
    shadow: [f32; 4],
}

/// A panel of frosted glass: where, its corners, and its shadow.
#[derive(Debug, Clone, Copy)]
struct Panel {
    bounds: Rectangle,
    radius: f32,
    shadow: iced::Shadow,
}

/// A blur of the frame in `area`, frosted down to `solid` and fading out by `end` (heights in points
/// from the window's top), drawn as far as `shown` says.
#[derive(Debug)]
pub struct Frost {
    area: Rectangle,
    solid: f32,
    end: f32,
    shown: f32,
    tint: Color,
    saturation: f32,
    panel: Option<Panel>,
    /// How many times the copy is halved before it is brought back up: more blurs more.
    depth: usize,
    /// Worked out in `prepare` for `render`: the uniforms' slot, the textures, and the area in pixels.
    slot: AtomicU32,
    chain: AtomicU32,
    pixels: [AtomicU32; 4],
}

impl Frost {
    /// The band over a list: `area` takes in some room below the band, so that the blur at the band's
    /// bottom takes in what is under it; nothing is drawn below `end`.
    pub fn band(look: &'static Look, area: Rectangle, solid: f32, end: f32, shown: f32) -> Self {
        Self::new(area, solid, end, shown, look.sidebar.tint, look.sidebar.saturation, 3)
    }

    /// The whole of `area` blurred, without frost: behind a dialog.
    pub fn behind(area: Rectangle) -> Self {
        let bottom = area.y + area.height + 1.0;
        Self::new(area, bottom, bottom + 1.0, 1.0, Color::TRANSPARENT, 1.0, 4)
    }

    /// A popup's glass: what is under `bounds` blurred, under the popup's colour at the strength of the
    /// web glass (58 % in dark, 66 % in light), with rounded corners and the popup's shadow.
    fn panel(look: &'static Look, bounds: Rectangle, radius: f32) -> Self {
        let shadow = look.menu_shadow;
        let tint = Color { a: if look.dark { 0.58 } else { 0.66 }, ..look.menu };
        let area = bounds.expand(shadow.blur_radius + shadow.offset.y.abs());
        let mut frost = Self::new(area, 0.0, 0.0, 1.0, tint, PANEL_SATURATION, 4);
        frost.panel = Some(Panel { bounds, radius, shadow });
        frost
    }

    fn new(
        area: Rectangle,
        solid: f32,
        end: f32,
        shown: f32,
        tint: Color,
        saturation: f32,
        depth: usize,
    ) -> Self {
        Frost {
            area,
            solid,
            end,
            shown,
            tint,
            saturation,
            panel: None,
            depth,
            slot: AtomicU32::new(0),
            chain: AtomicU32::new(u32::MAX),
            pixels: Default::default(),
        }
    }

    /// Draws it, in a layer of its own over what is drawn before.
    pub fn draw(self, renderer: &mut Renderer) {
        let area = self.area;
        renderer.with_layer(area, |renderer| {
            iced_wgpu::primitive::Renderer::draw_primitive(renderer, area, self);
        });
    }
}

/// A popup's glass makes what is under it a little more vivid, as macOS's does.
const PANEL_SATURATION: f32 = 1.25;

/// The textures of one size and depth of blur: the copy, `depth` steps down, one fewer back up.
struct Chain {
    size: [u32; 2],
    depth: usize,
    copy: wgpu::Texture,
    /// Each step: the texture drawn into, and the bind group of what it is drawn from.
    steps: Vec<(wgpu::TextureView, wgpu::BindGroup, bool)>,
    compose: wgpu::BindGroup,
    used: bool,
}

pub struct FrostPipeline {
    format: wgpu::TextureFormat,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    compose: wgpu::RenderPipeline,
    source_layout: wgpu::BindGroupLayout,
    compose_layout: wgpu::BindGroupLayout,
    buffer: wgpu::Buffer,
    sampler: wgpu::Sampler,
    chains: Vec<Chain>,
    used: u32,
}

fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

impl FrostPipeline {
    fn pipeline(
        device: &wgpu::Device,
        module: &wgpu::ShaderModule,
        layout: &wgpu::BindGroupLayout,
        entry: &str,
        format: wgpu::TextureFormat,
        blend: Option<wgpu::BlendState>,
    ) -> wgpu::RenderPipeline {
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("frost"),
            bind_group_layouts: &[layout],
            push_constant_ranges: &[],
        });
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("frost"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("vs"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        })
    }

    /// The textures for a blur of `size` pixels, made the first time that size is asked for.
    fn chain(&mut self, device: &wgpu::Device, size: [u32; 2], depth: usize) -> usize {
        if let Some(at) = self.chains.iter().position(|chain| chain.size == size && chain.depth == depth) {
            self.chains[at].used = true;
            return at;
        }
        let texture = |size: [u32; 2], usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("frost"),
                size: wgpu::Extent3d {
                    width: size[0].max(1),
                    height: size[1].max(1),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage,
                view_formats: &[],
            })
        };
        let view = |texture: &wgpu::Texture| texture.create_view(&wgpu::TextureViewDescriptor::default());
        let source = |view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("frost"),
                layout: &self.source_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            })
        };
        let copy = texture(size, wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING);
        let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let part = |n: u32| [size[0].div_ceil(n), size[1].div_ceil(n)];
        // Down to a half, a quarter and so on, then back up to a half: the copy and each step in order.
        let scales = (1..=depth).chain((1..depth).rev()).map(|k| 1u32 << k);
        let mut views = vec![view(&copy)];
        views.extend(scales.map(|n| view(&texture(part(n), drawn))));
        let steps =
            (0..views.len() - 1).map(|i| (views[i + 1].clone(), source(&views[i]), i >= depth)).collect();
        let compose = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frost compose"),
            layout: &self.compose_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.buffer,
                        offset: 0,
                        size: wgpu::BufferSize::new(std::mem::size_of::<Uniforms>() as u64),
                    }),
                },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&views[0]) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&views[1]) },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&views[views.len() - 1]),
                },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        self.chains.push(Chain { size, depth, copy, steps, compose, used: true });
        self.chains.len() - 1
    }
}

impl Pipeline for FrostPipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("frost"),
            source: wgpu::ShaderSource::Wgsl(include_str!("frost.wgsl").into()),
        });
        let source_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frost"),
            entries: &[texture_entry(0), sampler_entry(1)],
        });
        let compose_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frost compose"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<Uniforms>() as u64),
                    },
                    count: None,
                },
                texture_entry(1),
                texture_entry(2),
                texture_entry(3),
                sampler_entry(4),
            ],
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("frost"),
            size: STRIDE * u64::from(SLOTS),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("frost"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let blend = Some(wgpu::BlendState::ALPHA_BLENDING);
        FrostPipeline {
            format,
            down: Self::pipeline(device, &module, &source_layout, "down", format, None),
            up: Self::pipeline(device, &module, &source_layout, "up", format, None),
            compose: Self::pipeline(device, &module, &compose_layout, "compose", format, blend),
            source_layout,
            compose_layout,
            buffer,
            sampler,
            chains: Vec::new(),
            used: 0,
        }
    }

    fn trim(&mut self) {
        self.used = 0;
        // A size not drawn in the frame, after the window was resized, is let go.
        self.chains.retain(|chain| chain.used);
        self.chains.iter_mut().for_each(|chain| chain.used = false);
    }
}

impl Primitive for Frost {
    type Pipeline = FrostPipeline;

    fn prepare(
        &self,
        pipeline: &mut FrostPipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let _timer = crate::frame_log::time(crate::frame_log::Part::Frost);
        let px = viewport.scale_factor();
        let res = viewport.physical_size();
        let x0 = (self.area.x * px).floor().clamp(0.0, res.width as f32) as u32;
        let y0 = (self.area.y * px).floor().clamp(0.0, res.height as f32) as u32;
        let x1 = ((self.area.x + self.area.width) * px).ceil().clamp(0.0, res.width as f32) as u32;
        let y1 = ((self.area.y + self.area.height) * px).ceil().clamp(0.0, res.height as f32) as u32;
        if x1 <= x0 || y1 <= y0 || pipeline.used >= SLOTS {
            self.chain.store(u32::MAX, Ordering::Relaxed);
            return;
        }
        let size = [x1 - x0, y1 - y0];
        let chain = pipeline.chain(device, size, self.depth);
        let slot = pipeline.used;
        pipeline.used += 1;
        let uniforms = Uniforms {
            area: [x0 as f32, y0 as f32, size[0] as f32, size[1] as f32],
            tint: [self.tint.r, self.tint.g, self.tint.b, self.tint.a],
            solid: self.solid * px,
            end: self.end * px,
            shown: self.shown,
            sat: self.saturation,
            srgb: if pipeline.format.is_srgb() { 1.0 } else { 0.0 },
            radius: self.panel.map_or(0.0, |panel| panel.radius * px),
            shadow_y: self.panel.map_or(0.0, |panel| panel.shadow.offset.y * px),
            shadow_blur: self.panel.map_or(0.0, |panel| panel.shadow.blur_radius * px),
            panel: self.panel.map_or([0.0; 4], |panel| {
                let b = panel.bounds;
                [b.x * px, b.y * px, b.width * px, b.height * px]
            }),
            shadow: self.panel.map_or([0.0; 4], |panel| {
                let c = panel.shadow.color;
                [c.r, c.g, c.b, c.a]
            }),
        };
        queue.write_buffer(&pipeline.buffer, u64::from(slot) * STRIDE, bytemuck::bytes_of(&uniforms));
        self.slot.store(slot, Ordering::Relaxed);
        self.chain.store(chain as u32, Ordering::Relaxed);
        for (cell, value) in self.pixels.iter().zip([x0, y0, size[0], size[1]]) {
            cell.store(value, Ordering::Relaxed);
        }
    }

    fn render(
        &self,
        pipeline: &FrostPipeline,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        _clip_bounds: &Rectangle<u32>,
    ) {
        let _timer = crate::frame_log::time(crate::frame_log::Part::Frost);
        let frame = target.texture();
        let copyable =
            frame.usage().contains(wgpu::TextureUsages::COPY_SRC) && frame.format() == pipeline.format;
        COPYABLE.store(if copyable { YES } else { NO }, Ordering::Relaxed);
        let Some(chain) = pipeline.chains.get(self.chain.load(Ordering::Relaxed) as usize) else { return };
        if !copyable {
            return;
        }
        let [x, y, width, height] = self.pixels.each_ref().map(|cell| cell.load(Ordering::Relaxed));
        let copying = crate::frame_log::time(crate::frame_log::Part::Copy);
        encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: frame,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyTextureInfo {
                texture: &chain.copy,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        drop(copying);
        for (into, from, up) in &chain.steps {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("frost blur"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: into,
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
            pass.set_pipeline(if *up { &pipeline.up } else { &pipeline.down });
            pass.set_bind_group(0, from, &[]);
            pass.draw(0..3, 0..1);
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("frost compose"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_viewport(x as f32, y as f32, width as f32, height as f32, 0.0, 1.0);
        pass.set_scissor_rect(x, y, width, height);
        pass.set_pipeline(&pipeline.compose);
        let offset = self.slot.load(Ordering::Relaxed) * STRIDE as u32;
        pass.set_bind_group(0, &chain.compose, &[offset]);
        pass.draw(0..3, 0..1);
    }
}

/// The page behind a dialog, blurred, where real blur can be drawn: it fills the window under the veil.
pub struct Behind;

impl<Message> Widget<Message, Theme, Renderer> for Behind {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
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
        if available() {
            Frost::behind(layout.bounds()).draw(renderer);
        }
    }
}

impl<'a, Message: 'a> From<Behind> for Element<'a, Message, Theme, Renderer> {
    fn from(behind: Behind) -> Self {
        Element::new(behind)
    }
}

/// A popup on frosted glass (a toast, a menu): what lies under it blurred where real blur can be drawn,
/// otherwise the popup's plain colour, with its shadow, and the lit glass rim with Liquid Glass on. The
/// content draws its own border.
pub struct Frosted<'a, Message> {
    content: Element<'a, Message, Theme, Renderer>,
    look: &'static Look,
    radius: f32,
}

pub fn frosted<'a, Message>(
    look: &'static Look,
    radius: f32,
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
) -> Frosted<'a, Message> {
    Frosted { content: content.into(), look, radius }
}

impl<Message> Widget<Message, Theme, Renderer> for Frosted<'_, Message> {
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
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &iced::Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, Message>,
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
        let (bounds, look) = (layout.bounds(), self.look);
        if available() {
            Frost::panel(look, bounds, self.radius).draw(renderer);
        } else {
            let border = iced::border::rounded(self.radius);
            let quad = renderer::Quad { bounds, border, shadow: look.menu_shadow, ..Default::default() };
            renderer.fill_quad(quad, look.menu);
        }
        renderer.with_layer(*viewport, |renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                layout,
                cursor,
                viewport,
            );
            super::glass::draw_rim(renderer, look, bounds, self.radius, cursor.position());
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: iced::Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

impl<'a, Message: 'a> From<Frosted<'a, Message>> for Element<'a, Message, Theme, Renderer> {
    fn from(frosted: Frosted<'a, Message>) -> Self {
        Element::new(frosted)
    }
}
