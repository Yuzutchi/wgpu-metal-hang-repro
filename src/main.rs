//! Run: `cargo run --release -- <iterations>`. 0 is the control run. A large
//! count (200000000 on my M5 Pro) hangs the GPU briefly for the whole
//! system
//!
//! Afterwards only the system log shows the aborts

use std::sync::Arc;

const SIZE: u32 = 64;
/// Written into each readback buffer before the copy, so a copy that never ran reads as the sentinel and not 0
const SENTINEL: f32 = -1.0;

const SHADER: &str = r#"
@group(0) @binding(0) var<uniform> iterations: u32;

// One triangle covering the whole target
@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

// The loop's result is the output, so the compiler can't remove the loop
@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    var x = pos.x;
    for (var i = 0u; i < iterations; i++) {
        x = fract(x * 1.0001 + 0.37);
    }
    return vec4<f32>(1.0 + x, 0.0, 0.0, 1.0);
}
"#;

fn main() {
    let iterations: u32 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    desc.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(desc);
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();

    // Every way wgpu could report the abort but none of them fires. They print only if they do, so silence means no report
    device.set_device_lost_callback(|reason, msg| println!("device lost: {reason:?} {msg}"));
    device.on_uncaptured_error(Arc::new(|e| println!("uncaptured error: {e}")));
    let scope = device.push_error_scope(wgpu::ErrorFilter::Internal);

    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&Default::default());
    let uniform = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    // The count comes from a uniform, so the compiler can't fold the loop
    queue.write_buffer(&uniform, 0, &iterations.to_le_bytes());
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::TextureFormat::R32Float.into())],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: uniform.as_entire_binding(),
        }],
    });

    // Clear the target, then optionally run the loop over it
    // Read pixel (0, 0) back in a second submission
    let draw = |clear: f64, run_loop: bool| {
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: clear,
                            g: 0.0,
                            b: 0.0,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            if run_loop {
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &bind, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        queue.submit([encoder.finish()]);
        read(&device, &queue, &target)
    };

    // Frame 2 shows whether the queue still works after frame 1's abort
    println!(
        "frame 1 (loop {iterations}): {} (expected 1-2)",
        draw(0.0, true)
    );
    println!("frame 2 (clear only): {} (expected 2)", draw(2.0, false));
    println!("error scope: {:?}", pollster::block_on(scope.pop()));
}

/// Pixel (0, 0) of `target`, waiting for the GPU. Reads [`SENTINEL`] if the copy never ran
fn read(device: &wgpu::Device, queue: &wgpu::Queue, target: &wgpu::Texture) -> f32 {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 256,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: true,
    });
    buffer
        .slice(..)
        .get_mapped_range_mut()
        .unwrap()
        .copy_from_slice(&[SENTINEL.to_le_bytes(); 64].concat());
    buffer.unmap();
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(256),
                rows_per_image: None,
            },
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |r| r.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let bytes = slice.get_mapped_range().unwrap();
    f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}
