use eframe::{
    egui,
    egui_wgpu::{self, wgpu},
};
use std::sync::Arc;
#[repr(C)]
#[derive(Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Instance {
    pub rect: [f32; 4],
    pub color: [f32; 4],
    pub meta: [f32; 4],
}
#[derive(Default, Clone)]
pub struct Geometry {
    pub cards: Vec<Instance>,
    pub sections: Vec<Instance>,
    pub edges: Vec<Instance>,
}
struct Buffer {
    buffer: wgpu::Buffer,
    capacity: usize,
    count: u32,
    previous: Vec<Instance>,
}
impl Buffer {
    fn new(d: &wgpu::Device) -> Self {
        Self {
            buffer: d.create_buffer(&wgpu::BufferDescriptor {
                label: Some("scene instances"),
                size: 48,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            capacity: 1,
            count: 0,
            previous: Vec::new(),
        }
    }
    fn upload(&mut self, d: &wgpu::Device, q: &wgpu::Queue, data: &[Instance]) {
        if data.len() > self.capacity {
            self.capacity = data.len().next_power_of_two();
            self.buffer = d.create_buffer(&wgpu::BufferDescriptor {
                label: Some("scene instances"),
                size: (48 * self.capacity) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if self.previous.len() != data.len() {
            if !data.is_empty() {
                q.write_buffer(&self.buffer, 0, bytemuck::cast_slice(data));
            }
        } else {
            for range in changed_ranges(&self.previous, data) {
                q.write_buffer(
                    &self.buffer,
                    (range.start * std::mem::size_of::<Instance>()) as u64,
                    bytemuck::cast_slice(&data[range]),
                );
            }
        }
        self.previous.clear();
        self.previous.extend_from_slice(data);
        self.count = data.len() as u32;
    }
}
struct Resources {
    bg: wgpu::RenderPipeline,
    card: wgpu::RenderPipeline,
    edge: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
    cards: Buffer,
    sections: Buffer,
    edges: Buffer,
    revision: u64,
}
pub fn init(cc: &eframe::CreationContext<'_>) {
    let rs = cc
        .wgpu_render_state
        .as_ref()
        .expect("WGPU renderer required");
    let d = &rs.device;
    let shader = d.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Flow retained scene"),
        source: wgpu::ShaderSource::Wgsl(include_str!("scene.wgsl").into()),
    });
    let uniform = d.create_buffer(&wgpu::BufferDescriptor {
        label: Some("camera"),
        size: 32,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: uniform.as_entire_binding(),
        }],
    });
    let pipeline_layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[&layout],
        push_constant_ranges: &[],
    });
    let attrs = wgpu::vertex_attr_array![0=>Float32x4,1=>Float32x4,2=>Float32x4];
    let buffers = [wgpu::VertexBufferLayout {
        array_stride: 48,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &attrs,
    }];
    let pipeline = |vs, fs, instance| {
        d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(vs),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some(vs),
                buffers: if instance { &buffers } else { &[] },
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(fs),
                targets: &[Some(wgpu::ColorTargetState {
                    format: rs.target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview: None,
            cache: None,
        })
    };
    let r = Resources {
        bg: pipeline("bg_vs", "bg_fs", false),
        card: pipeline("card_vs", "card_fs", true),
        edge: pipeline("edge_vs", "edge_fs", true),
        uniform,
        bind,
        cards: Buffer::new(d),
        sections: Buffer::new(d),
        edges: Buffer::new(d),
        revision: u64::MAX,
    };
    rs.renderer.write().callback_resources.insert(r);
}
pub struct Callback {
    pub camera: [f32; 8],
    pub geometry: Arc<Geometry>,
    pub revision: u64,
    pub dots: bool,
}
impl egui_wgpu::CallbackTrait for Callback {
    fn prepare(
        &self,
        d: &wgpu::Device,
        q: &wgpu::Queue,
        _: &egui_wgpu::ScreenDescriptor,
        _: &mut wgpu::CommandEncoder,
        res: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let r = res.get_mut::<Resources>().unwrap();
        q.write_buffer(&r.uniform, 0, bytemuck::cast_slice(&self.camera));
        if r.revision != self.revision {
            r.cards.upload(d, q, &self.geometry.cards);
            r.sections.upload(d, q, &self.geometry.sections);
            r.edges.upload(d, q, &self.geometry.edges);
            r.revision = self.revision;
        }
        vec![]
    }
    fn paint(
        &self,
        _: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        res: &egui_wgpu::CallbackResources,
    ) {
        let r = res.get::<Resources>().unwrap();
        pass.set_bind_group(0, &r.bind, &[]);
        pass.set_pipeline(&r.bg);
        pass.draw(0..6, 0..1);
        pass.set_pipeline(&r.card);
        pass.set_vertex_buffer(0, r.sections.buffer.slice(..));
        pass.draw(0..6, 0..r.sections.count);
        pass.set_pipeline(&r.edge);
        pass.set_vertex_buffer(0, r.edges.buffer.slice(..));
        pass.draw(0..if self.dots { 774 } else { 768 }, 0..r.edges.count);
        pass.set_pipeline(&r.card);
        pass.set_vertex_buffer(0, r.cards.buffer.slice(..));
        pass.draw(0..6, 0..r.cards.count);
    }
}

fn changed_ranges(a: &[Instance], b: &[Instance]) -> Vec<std::ops::Range<usize>> {
    let mut result = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if a.get(i) == Some(&b[i]) {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        while i < b.len() && a.get(i) != Some(&b[i]) {
            i += 1;
        }
        result.push(start..i);
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sparse_upload_ranges() {
        let a = Instance {
            rect: [0.; 4],
            color: [0.; 4],
            meta: [0.; 4],
        };
        let mut b = vec![a; 5];
        b[1].rect[0] = 1.;
        b[2].rect[0] = 2.;
        b[4].rect[1] = 3.;
        assert_eq!(changed_ranges(&[a; 5], &b), vec![1..3, 4..5]);
    }
}
