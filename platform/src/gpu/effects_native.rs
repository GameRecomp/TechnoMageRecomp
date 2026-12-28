// SPDX-License-Identifier: MIT
//! The extended graphics' passes (`effects.rs`) run with wgpu.

use super::effects::{Corner, Effects, Pass, Plan, Slot, Uniforms, DRAWING, ENTRIES, SLOTS};
use super::native::Renderer;
use super::Command;
use crate::render::Scene;
use std::collections::HashMap;

const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Made when the extended graphics are first drawn.
pub(crate) struct Extended {
    effects: Effects,
    module: wgpu::ShaderModule,
    layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    pipelines: HashMap<usize, wgpu::RenderPipeline>,
    slots: [Option<wgpu::Texture>; SLOTS],
    depth: Option<wgpu::Texture>,
    uniforms: wgpu::Buffer,
    corners: Option<wgpu::Buffer>,
    smooth: wgpu::Sampler,
}

/// The passes' uniforms lie this far apart.
const STRIDE: u64 = (std::mem::size_of::<Uniforms>() as u64).next_multiple_of(256);
const PASSES: u64 = 24;

impl Extended {
    fn new(device: &wgpu::Device) -> Extended {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("extended graphics"),
            source: wgpu::ShaderSource::Wgsl(include_str!("effects.wgsl").into()),
        });
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty,
            count: None,
        };
        let mut entries = vec![entry(
            0,
            wgpu::ShaderStages::VERTEX_FRAGMENT,
            wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: None,
            },
        )];
        entries.extend([1, 2, 3, 4, 5, 8].map(|b| {
            let ty = wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            };
            entry(b, fragment, ty)
        }));
        let sampler = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        entries.extend([entry(6, fragment, sampler), entry(7, fragment, sampler)]);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("extended graphics"),
            entries: &entries,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("extended graphics"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        Extended {
            effects: Effects::default(),
            module,
            layout,
            pipeline_layout,
            pipelines: HashMap::new(),
            slots: Default::default(),
            depth: None,
            uniforms: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("extended graphics"),
                size: STRIDE * PASSES,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            corners: None,
            smooth: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("smooth"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
        }
    }

    fn pipeline(&mut self, device: &wgpu::Device, p: &Pass) -> wgpu::RenderPipeline {
        let (module, layout) = (&self.module, &self.pipeline_layout);
        let make = || {
            let attributes =
                wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x4];
            let buffers = [Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Corner>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &attributes,
            })];
            let draws = p.entry < DRAWING;
            let one = wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(ENTRIES[p.entry]),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(if draws { "vs_draw" } else { "vs_full" }),
                    compilation_options: Default::default(),
                    buffers: if draws { &buffers } else { &[] },
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: (p.to == Slot::Info).then(|| wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(ENTRIES[p.entry]),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: COLOR,
                        blend: p.adds.then_some(wgpu::BlendState {
                            color: one,
                            alpha: one,
                        }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        self.pipelines.entry(p.entry).or_insert_with(make).clone()
    }

    /// The picture of `slot`, `size` large.
    fn picture(&mut self, device: &wgpu::Device, slot: Slot, size: (u32, u32)) -> wgpu::Texture {
        let kept = &mut self.slots[slot as usize];
        if let Some(t) = kept.as_ref().filter(|t| (t.width(), t.height()) == size) {
            return t.clone();
        }
        kept.insert(make(device, size, COLOR)).clone()
    }
}

fn make(device: &wgpu::Device, size: (u32, u32), format: wgpu::TextureFormat) -> wgpu::Texture {
    let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
    if format == COLOR {
        // (All a target can be asked for: the whole picture takes its place.)
        usage |= wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::COPY_DST;
    }
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("extended graphics"),
        size: wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

impl Renderer {
    /// The world's draws made ready (`Effects::dress`).
    pub(crate) fn dress(&mut self, world: &mut [Command], s: &Scene) {
        let device = self.gpu().0;
        let x = self
            .extended
            .get_or_insert_with(|| Box::new(Extended::new(&device)));
        x.effects.dress(world, s);
    }

    /// The passes over the target, which holds the world as `world` draws it.
    pub(crate) fn extend(&mut self, world: &[Command], view: (u32, u32), s: &Scene) {
        let Some(target) = self.target_color() else {
            return;
        };
        let size = (target.width(), target.height());
        let (device, queue) = self.gpu();
        let mut x = match self.extended.take() {
            Some(x) => x,
            None => Box::new(Extended::new(&device)),
        };
        let plan = x.effects.plan(world, view, size, s, true);
        let whole = self.run(&mut x, &plan, &device, &queue, &target);
        // It is the target now, and the old one its picture for the next time.
        x.slots[Slot::Whole as usize] = Some(target);
        self.set_target_color(whole);
        self.extended = Some(x);
    }

    fn run(
        &mut self,
        x: &mut Extended,
        plan: &Plan,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::Texture,
    ) -> wgpu::Texture {
        let bytes: &[u8] = bytemuck::cast_slice(&plan.corners);
        if x.corners
            .as_ref()
            .is_none_or(|b| b.size() < bytes.len() as u64)
        {
            x.corners = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("extended graphics' corners"),
                size: (bytes.len() as u64).next_power_of_two().max(1 << 16),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        let corners = x.corners.clone().expect("made above");
        // (Before the work recorded so far, which reads neither of the two.)
        queue.write_buffer(&corners, 0, bytes);
        let mut all = vec![0u8; STRIDE as usize * plan.passes.len()];
        let (each, _) = all.as_chunks_mut::<{ STRIDE as usize }>();
        for (to, p) in each.iter_mut().zip(&plan.passes) {
            let u = bytemuck::bytes_of(&p.uniforms);
            to[..u.len()].copy_from_slice(u);
        }
        queue.write_buffer(&x.uniforms, 0, &all);
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("extended graphics"),
        });
        let mut whole = target.clone();
        for (k, p) in plan.passes.iter().enumerate() {
            let to = x.picture(device, p.to, p.size);
            if p.to == Slot::Whole {
                whole = to.clone();
            }
            let pipeline = x.pipeline(device, p);
            let white = self.white_view();
            let from: Vec<wgpu::TextureView> = p
                .from
                .iter()
                .map(|&s| match s {
                    Slot::World => view_of(target),
                    s => x.slots[s as usize]
                        .as_ref()
                        .map_or_else(|| white.clone(), view_of),
                })
                .collect();
            let bind = |first: &wgpu::TextureView, sampler: &wgpu::Sampler| {
                let mut entries = vec![wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &x.uniforms,
                        offset: 0,
                        size: wgpu::BufferSize::new(std::mem::size_of::<Uniforms>() as u64),
                    }),
                }];
                for (b, v) in std::iter::once(first).chain(&from[1..]).enumerate() {
                    entries.push(wgpu::BindGroupEntry {
                        // (6 and 7 are the samplers.)
                        binding: if b == 5 { 8 } else { b as u32 + 1 },
                        resource: wgpu::BindingResource::TextureView(v),
                    });
                }
                for (binding, s) in [(6, &x.smooth), (7, sampler)] {
                    entries.push(wgpu::BindGroupEntry {
                        binding,
                        resource: wgpu::BindingResource::Sampler(s),
                    });
                }
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(ENTRIES[p.entry]),
                    layout: &x.layout,
                    entries: &entries,
                })
            };
            // What it draws: its triangles, each piece with its texture.
            let mut binds = Vec::new();
            for piece in &plan.pieces[p.pieces.clone()] {
                binds.push(match &piece.texture {
                    Some(t) => {
                        let (v, s) = self.game_texture(t);
                        bind(&v, &s)
                    }
                    None => bind(&white, &x.smooth),
                });
            }
            if p.entry >= DRAWING {
                binds.push(bind(&from[0], &x.smooth));
            }
            let depth = (p.to == Slot::Info).then(|| {
                let kept = x.depth.take();
                let d = kept.filter(|t| (t.width(), t.height()) == p.size);
                let d = d.unwrap_or_else(|| make(device, p.size, DEPTH));
                let v = view_of(&d);
                x.depth = Some(d);
                v
            });
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(ENTRIES[p.entry]),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view_of(&to),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: depth.as_ref().map(|v| {
                    wgpu::RenderPassDepthStencilAttachment {
                        view: v,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Discard,
                        }),
                        stencil_ops: None,
                    }
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&pipeline);
            let at = [k as u32 * STRIDE as u32];
            if p.entry >= DRAWING {
                pass.set_bind_group(0, &binds[0], &at);
                pass.draw(0..3, 0..1);
                continue;
            }
            pass.set_vertex_buffer(0, corners.slice(..));
            for (piece, bind) in plan.pieces[p.pieces.clone()].iter().zip(&binds) {
                pass.set_bind_group(0, bind, &at);
                pass.draw(piece.corners.clone(), 0..1);
            }
        }
        self.defer(enc);
        whole
    }
}

fn view_of(t: &wgpu::Texture) -> wgpu::TextureView {
    t.create_view(&wgpu::TextureViewDescriptor::default())
}
