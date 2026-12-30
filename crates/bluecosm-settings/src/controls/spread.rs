//! A new look that spreads as a circle from where you clicked. A picture of the window as it was
//! lies on top, with a growing hole in it.

use std::{sync::Arc, time::Instant};

use iced::{
    Element, Event, Length, Point, Rectangle, mouse, wgpu,
    widget::shader::{self, Viewport},
    window::Screenshot,
};

use bluecosm_ui::motion::Motion;

/// How long it takes, in milliseconds
const LENGTH: u64 = 650;

#[derive(Debug)]
pub struct Spread {
    before: Option<Arc<Screenshot>>,
    motion: Motion,
}

impl Default for Spread {
    fn default() -> Self {
        Self {
            before: None,
            motion: Motion::new(1.0, LENGTH),
        }
    }
}

impl Spread {
    /// Starts, with how the window looked until now.
    pub fn start(&mut self, before: Screenshot, now: Instant) {
        self.before = Some(Arc::new(before));
        self.motion.restart(0.0, 1.0, now);
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.motion.is_moving(now)
    }

    /// Lets go of the picture once nobody sees it any more.
    pub fn finish(&mut self, now: Instant) {
        if !self.is_moving(now) {
            self.before = None;
        }
    }

    /// Goes on top of the window. It also has to be there before it starts, to see the click.
    pub fn view<'a, M: 'a>(&self, now: Instant) -> Element<'a, M> {
        let before = self.before.clone().filter(|_| self.is_moving(now));
        shader::Shader::new(Circle {
            before,
            progress: self.motion.at(now),
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}

struct Circle {
    before: Option<Arc<Screenshot>>,
    progress: f32,
}

impl<M> shader::Program<M> for Circle {
    /// Where the last click was
    type State = Option<Point>;
    type Primitive = Hole;

    fn update(
        &self,
        clicked: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<shader::Action<M>> {
        if let Event::Mouse(mouse::Event::ButtonPressed(_)) = event {
            *clicked = cursor.land().position_in(bounds);
        }
        None
    }

    fn draw(&self, clicked: &Self::State, _: mouse::Cursor, bounds: Rectangle) -> Hole {
        let middle = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let center = clicked.unwrap_or(middle);
        Hole {
            before: self.before.clone(),
            center,
            radius: self.progress * farthest(center, bounds),
        }
    }
}

/// How far it is to the corner that is farthest away
fn farthest(from: Point, bounds: Rectangle) -> f32 {
    let x = from.x.max(bounds.width - from.x);
    let y = from.y.max(bounds.height - from.y);
    x.hypot(y)
}

#[derive(Debug)]
struct Hole {
    before: Option<Arc<Screenshot>>,
    center: Point,
    radius: f32,
}

struct Pipeline {
    /// Takes away what is outside the circle, and puts the picture there
    steps: [wgpu::RenderPipeline; 2],
    layout: wgpu::BindGroupLayout,
    circle: wgpu::Buffer,
    format: wgpu::TextureFormat,
    /// The picture that is loaded, by its place in memory
    loaded: Option<(usize, wgpu::BindGroup)>,
}

impl shader::Primitive for Hole {
    type Pipeline = Pipeline;

    fn prepare(
        &self,
        pipeline: &mut Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _: &Rectangle,
        _: &Viewport,
    ) {
        let Some(before) = &self.before else {
            pipeline.loaded = None;
            return;
        };
        let scale = before.scale_factor;
        let circle = [self.center.x, self.center.y, self.radius, 0.0];
        let bytes: Vec<u8> = circle
            .iter()
            .flat_map(|number| (number * scale).to_ne_bytes())
            .collect();
        queue.write_buffer(&pipeline.circle, 0, &bytes);
        let id = Arc::as_ptr(before) as usize;
        if pipeline.loaded.as_ref().is_none_or(|(old, _)| *old != id) {
            pipeline.loaded = Some((id, pipeline.load(before, device, queue)));
        }
    }

    fn draw(&self, pipeline: &Pipeline, pass: &mut wgpu::RenderPass<'_>) -> bool {
        if let Some((_, picture)) = &pipeline.loaded {
            pass.set_bind_group(0, picture, &[]);
            for step in &pipeline.steps {
                pass.set_pipeline(step);
                pass.draw(0..3, 0..1);
            }
        }
        true
    }
}

impl Pipeline {
    fn load(
        &self,
        before: &Screenshot,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> wgpu::BindGroup {
        let size = wgpu::Extent3d {
            width: before.size.width,
            height: before.size.height,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            texture.as_image_copy(),
            &before.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * size.width),
                rows_per_image: None,
            },
            size,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.circle.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
            ],
        })
    }
}

impl shader::Pipeline for Pipeline {
    fn new(device: &wgpu::Device, _: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::include_wgsl!("spread.wgsl"));
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let step = |name, blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("corners"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(name),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview: None,
                cache: None,
            })
        };
        let blend = |src_factor, dst_factor| {
            let part = wgpu::BlendComponent {
                src_factor,
                dst_factor,
                operation: wgpu::BlendOperation::Add,
            };
            wgpu::BlendState {
                color: part,
                alpha: part,
            }
        };
        let take = blend(wgpu::BlendFactor::Zero, wgpu::BlendFactor::OneMinusSrcAlpha);
        let add = blend(wgpu::BlendFactor::One, wgpu::BlendFactor::One);
        Self {
            steps: [step("clear", take), step("paint", add)],
            layout,
            circle: device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            format: if format.is_srgb() {
                wgpu::TextureFormat::Rgba8UnormSrgb
            } else {
                wgpu::TextureFormat::Rgba8Unorm
            },
            loaded: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::Size;

    #[test]
    fn reaches_the_farthest_corner() {
        let bounds = Rectangle::with_size(Size::new(400.0, 300.0));
        assert_eq!(farthest(Point::new(0.0, 0.0), bounds), 500.0);
        assert_eq!(farthest(Point::new(400.0, 300.0), bounds), 500.0);
        assert_eq!(farthest(Point::new(200.0, 150.0), bounds), 250.0);
    }
}
