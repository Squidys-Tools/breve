//! Drawing the lens: the pipeline, the parameters the shader takes, and a surface to draw on.

use bytemuck::{Pod, Zeroable};

use model::glass::Optics;

use super::{Gpu, Source, failed};
use crate::Error;

/// The notch's shape in window pixels: a rounded rectangle at `x`, `y`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Outline {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub radius: f32,
}

/// Where the lens window is, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// The window's top-left inside the reading it is drawn over.
    pub origin: (i32, i32),
    pub size: (u32, u32),
    pub scale: f32,
    pub outline: Outline,
    /// The blur's standard deviation, logical pixels: the *Glass* setting's, before the style's
    /// share of it.
    pub blur: f32,
    /// The *Glass style* setting's lens.
    pub optics: Optics,
    /// The page capsule, a second shape the lens bends behind too.
    pub capsule: Option<Outline>,
}

/// `Params` in lens.wgsl.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    source_size: [f32; 2],
    origin: [f32; 2],
    outline: [f32; 4],
    radius: f32,
    scale: f32,
    bevel: f32,
    strength: f32,
    blur: f32,
    dispersion: f32,
    saturation: f32,
    haze: f32,
    rim_light: f32,
    rim_shade: f32,
    glow: f32,
    profile: f32,
    capsule: [f32; 4],
    capsule_radius: f32,
    soften: f32,
    unused: [f32; 2],
}

pub(super) fn lens_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty,
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("glass lens"),
        entries: &[
            entry(
                0,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(
                1,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
            entry(
                2,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
        ],
    })
}

/// A full-screen-triangle pipeline for `shader` (entry points `vs` and `fs`) into `format`, with
/// premultiplied alpha blending off: the shader writes the final colour. `layout` of `None` lets
/// wgpu derive it from the shader.
pub(super) fn pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: Option<&wgpu::BindGroupLayout>,
    format: wgpu::TextureFormat,
    label: &str,
) -> wgpu::RenderPipeline {
    let pipeline_layout = layout.map(|layout| {
        device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(label),
            bind_group_layouts: &[Some(layout)],
            immediate_size: 0,
        })
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: pipeline_layout.as_ref(),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(format.into())],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

impl Gpu {
    /// Record the lens over `source` into `target`, whose pixels are the window's.
    pub(super) fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        target: &wgpu::TextureView,
        source: &Source,
        placed: Placed,
    ) -> Result<(), Error> {
        let Outline {
            x,
            y,
            width,
            height,
            radius,
        } = placed.outline;
        let optics = placed.optics;
        let capsule = placed.capsule.unwrap_or_default();
        let params = Params {
            source_size: [source.size.0 as f32, source.size.1 as f32],
            origin: [placed.origin.0 as f32, placed.origin.1 as f32],
            outline: [x, y, width, height],
            radius,
            scale: placed.scale,
            bevel: optics.bevel,
            strength: optics.strength,
            blur: placed.blur * optics.blur * placed.scale,
            dispersion: optics.dispersion,
            saturation: optics.saturation,
            haze: optics.haze,
            rim_light: optics.rim_light,
            rim_shade: optics.rim_shade,
            glow: optics.glow,
            profile: optics.profile,
            capsule: [capsule.x, capsule.y, capsule.width, capsule.height],
            capsule_radius: capsule.radius,
            soften: optics.soften,
            unused: [0.0; 2],
        };
        // One per draw: a lens window drawing while another is, on the one queue, can't share it.
        let uniforms = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("glass params"),
            size: size_of::<Params>() as u64,
            usage: wgpu::BufferUsages::UNIFORM,
            mapped_at_creation: true,
        });
        let mut mapped = uniforms
            .slice(..)
            .get_mapped_range_mut()
            .map_err(|why| failed("params", why))?;
        mapped.copy_from_slice(bytemuck::bytes_of(&params));
        drop(mapped);
        uniforms.unmap();
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass lens"),
            layout: &self.lens_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&source.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: uniforms.as_entire_binding(),
                },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("glass lens"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.draw(0..3, 0..1);
        Ok(())
    }
}

/// One lens window's surface, drawn with the shared [`Gpu`].
pub struct Painter {
    gpu: Gpu,
    surface: wgpu::Surface<'static>,
    pipeline: wgpu::RenderPipeline,
    config: wgpu::SurfaceConfiguration,
}

impl Painter {
    /// Draw on `target`: a window or a Wayland subsurface, as raw handles (`Arc` of anything with
    /// `raw-window-handle`'s window and display handles, or a `wgpu::SurfaceTarget` of your own).
    pub fn new(gpu: &Gpu, target: impl Into<wgpu::SurfaceTarget<'static>>) -> Result<Self, Error> {
        let surface = gpu
            .instance
            .create_surface(target)
            .map_err(|why| failed("surface", why))?;
        let capabilities = surface.get_capabilities(&gpu.adapter);
        let format = [
            wgpu::TextureFormat::Bgra8Unorm,
            wgpu::TextureFormat::Rgba8Unorm,
        ]
        .into_iter()
        .find(|format| capabilities.formats.contains(format))
        .ok_or_else(|| failed("surface", "no non-sRGB 8-bit format"))?;
        // The lens is translucent at its edge and shows the desktop through it.
        if !capabilities
            .alpha_modes
            .contains(&wgpu::CompositeAlphaMode::PreMultiplied)
        {
            return Err(failed("surface", "no premultiplied alpha"));
        }
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: 1,
            height: 1,
            present_mode: wgpu::PresentMode::AutoVsync,
            desired_maximum_frame_latency: 2,
            alpha_mode: wgpu::CompositeAlphaMode::PreMultiplied,
            color_space: wgpu::SurfaceColorSpace::default(),
            view_formats: vec![],
        };
        surface.configure(&gpu.device, &config);
        let pipeline = pipeline(
            &gpu.device,
            &gpu.lens_shader,
            Some(&gpu.lens_layout),
            format,
            "glass lens",
        );
        Ok(Self {
            gpu: gpu.clone(),
            surface,
            pipeline,
            config,
        })
    }

    /// Draw the lens for a window at `placed`. The surface only grows: the window clips what lies
    /// past its edge, and resizing buffers on every frame of the notch's spring would cost more
    /// than drawing a few spare pixels.
    pub fn draw(&mut self, source: &Source, placed: Placed) -> Result<(), Error> {
        let (width, height) = (placed.size.0.max(1), placed.size.1.max(1));
        if width > self.config.width || height > self.config.height {
            self.config.width = width.max(self.config.width);
            self.config.height = height.max(self.config.height);
            self.surface.configure(&self.gpu.device, &self.config);
        }
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            // Not drawable right now (hidden, or out of time); the next frame comes soon.
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.gpu.device, &self.config);
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Lost => return Err(failed("surface", "lost")),
            wgpu::CurrentSurfaceTexture::Validation => return Err(failed("surface", "invalid")),
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        self.gpu
            .draw(&mut encoder, &self.pipeline, &view, source, placed)?;
        self.gpu.queue.submit([encoder.finish()]);
        self.gpu.queue.present(frame);
        Ok(())
    }
}
