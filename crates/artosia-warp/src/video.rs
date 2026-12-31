//! Paints the projector's video and camera slots (`artosia_slides::feed`) with Artosia's own
//! shader (`video.wgsl`).

use std::collections::HashMap;
use std::time::Instant;

use artosia_slides::feed::{Curve, Effort, Feed, Frame, Matrix, Shown, WHITE, Which, effort};

const SHADER: &str = include_str!("video.wgsl");
const FLOATS: usize = 40;

/// The projector's two feeds.
#[derive(Clone, Default)]
pub struct Feeds {
    pub background: Feed,
    pub item: Feed,
}

impl Feeds {
    fn get(&self, which: Which) -> &Feed {
        match which {
            Which::Background => &self.background,
            Which::Item => &self.item,
        }
    }

    pub fn moving(&self) -> bool {
        self.background.moving() || self.item.moving()
    }
}

/// One feed's frame on the graphics chip.
struct Loaded {
    size: (u32, u32),
    number: u64,
    luma: wgpu::Texture,
    chroma: wgpu::Texture,
    uniforms: wgpu::Buffer,
    group: wgpu::BindGroup,
    frame: Shown,
}

pub(crate) struct Painter {
    layout: wgpu::BindGroupLayout,
    module: wgpu::ShaderModule,
    sampler: wgpu::Sampler,
    pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
    loaded: [Option<Loaded>; 2],
}

fn texture(device: &wgpu::Device, (width, height): (u32, u32), format: wgpu::TextureFormat) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("artosia video"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn upload(queue: &wgpu::Queue, texture: &wgpu::Texture, bytes: &[u8], row: u32) {
    let size = texture.size();
    queue.write_texture(texture.as_image_copy(), bytes, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(size.height) }, size);
}

/// Where a picture of `size` goes in `rect`: covering it, or whole inside it.
fn image_rect(rect: [f32; 4], size: (u32, u32), fill: bool) -> [f32; 4] {
    let [x, y, w, h] = rect;
    let (iw, ih) = (size.0.max(1) as f32, size.1.max(1) as f32);
    let (sx, sy) = (w / iw, h / ih);
    let scale = if fill { sx.max(sy) } else { sx.min(sy) };
    // Under a pixel from filling exactly: no thin black line, and no scaling at 1:1.
    let snap = |v: f32, whole: f32| if (v - whole).abs() < 1.0 { whole } else { v };
    let (dw, dh) = (snap(iw * scale, w), snap(ih * scale, h));
    [x + ((w - dw) / 2.0).round(), y + ((h - dh) / 2.0).round(), dw, dh]
}

/// Centred upright places to centred places in the frame, for quarter turns clockwise.
fn turn(turns: u8) -> [f32; 4] {
    match turns % 4 {
        0 => [1.0, 0.0, 0.0, 1.0],
        1 => [0.0, 1.0, -1.0, 0.0],
        2 => [-1.0, 0.0, 0.0, -1.0],
        _ => [0.0, -1.0, 1.0, 0.0],
    }
}

fn uniforms(frame: &Frame, rect: [f32; 4], fill: bool, origin: [f32; 2], srgb: bool) -> [f32; FLOATS] {
    let image = image_rect(rect, frame.upright(), fill);
    let size = [frame.width as f32, frame.height as f32];
    let shown = if frame.turns % 2 == 1 { [image[3], image[2]] } else { [image[2], image[3]] };
    let ratio = [size[0] / shown[0].max(1.0), size[1] / shown[1].max(1.0)];
    let exact = ratio.iter().all(|r| (r - 1.0).abs() < 1e-4) && image[0].fract() == 0.0 && image[1].fract() == 0.0;
    let (kr, kb) = frame.matrix.weights();
    let (black, stretch, colour) = if frame.full_range { (0.0, 1.0, 1.0) } else { (16.0 / 255.0, 255.0 / 219.0, 255.0 / 224.0) };
    let (curve, peak) = match frame.curve {
        Curve::Sdr => (0.0, 1.0),
        Curve::Hlg => (1.0, 1000.0 / WHITE),
        Curve::Pq(peak) => (2.0, (peak / WHITE).max(1.01)),
    };
    let first = |on: bool| if on { 0.25 } else { 0.0 };
    let mut u = [0.0; FLOATS];
    u[0..4].copy_from_slice(&rect);
    u[4..8].copy_from_slice(&image);
    u[8..12].copy_from_slice(&[origin[0], origin[1], size[0], size[1]]);
    u[12..16].copy_from_slice(&turn(frame.turns));
    u[16..20].copy_from_slice(&[kr, kb, black, stretch]);
    u[20..24].copy_from_slice(&[colour, curve, peak, f32::from(u8::from(frame.matrix == Matrix::Bt2020))]);
    u[24..28].copy_from_slice(&[first(frame.on_first[0]), first(frame.on_first[1]), ratio[0], ratio[1]]);
    u[28..31].copy_from_slice(&[f32::from(u8::from(effort() == Effort::Full)), f32::from(u8::from(srgb)), f32::from(u8::from(exact))]);
    let tone = &frame.tone;
    u[31] = f32::from(u8::from(!tone.is_off()));
    u[32..40].copy_from_slice(&[tone.black, tone.gain, tone.gamma, tone.vibrance, tone.cast[0], tone.cast[1], tone.sharpen, 0.0]);
    u
}

impl Painter {
    pub fn new(device: &wgpu::Device) -> Painter {
        let plane = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("artosia video"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None },
                plane(1),
                plane(2),
                wgpu::BindGroupLayoutEntry { binding: 3, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        Painter {
            layout,
            module: device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("artosia video"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) }),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor { label: Some("artosia video"), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() }),
            pipelines: HashMap::new(),
            loaded: [None, None],
        }
    }

    /// Takes the frame due now from the feed of `which` and puts it on the graphics chip.
    pub fn load(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, feeds: &Feeds, which: Which) {
        let place = &mut self.loaded[which as usize];
        let Some(shown) = feeds.get(which).take(Instant::now()) else {
            *place = None;
            return;
        };
        let size = (shown.frame.width, shown.frame.height);
        if place.as_ref().is_none_or(|loaded| loaded.size != size) {
            let luma = texture(device, size, wgpu::TextureFormat::R8Unorm);
            let chroma = texture(device, (size.0 / 2, size.1 / 2), wgpu::TextureFormat::Rg8Unorm);
            let uniforms = device.create_buffer(&wgpu::BufferDescriptor { label: Some("artosia video"), size: FLOATS as u64 * 4, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("artosia video"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&luma.create_view(&Default::default())) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&chroma.create_view(&Default::default())) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                ],
            });
            *place = Some(Loaded { size, number: 0, luma, chroma, uniforms, group, frame: shown.clone() });
        }
        if let Some(loaded) = place.as_mut().filter(|loaded| loaded.number != shown.number) {
            upload(queue, &loaded.luma, &shown.frame.luma, size.0);
            upload(queue, &loaded.chroma, &shown.frame.chroma, size.0);
            loaded.number = shown.number;
            loaded.frame = shown;
        }
    }

    pub fn forget(&mut self, which: Which) {
        self.loaded[which as usize] = None;
    }

    /// Makes the pipeline for a target of `format` when it is not there yet.
    pub(crate) fn make(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat) {
        let (layout, module) = (&self.layout, &self.module);
        self.pipelines.entry(format).or_insert_with(|| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("artosia video"), bind_group_layouts: &[Some(layout)], immediate_size: 0 });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("artosia video"),
                layout: Some(&layout),
                vertex: wgpu::VertexState { module, entry_point: Some("vs"), buffers: &[], compilation_options: Default::default() },
                fragment: Some(wgpu::FragmentState { module, entry_point: Some("fs"), targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })], compilation_options: Default::default() }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        });
    }

    /// Draws the loaded frame of `which` into `rect` of the pass.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, pass: &mut wgpu::RenderPass<'_>, format: wgpu::TextureFormat, which: Which, fill: bool, rect: [f32; 4], origin: [f32; 2], srgb: bool) {
        self.make(device, format);
        let Some(loaded) = &self.loaded[which as usize] else { return };
        let values = uniforms(&loaded.frame.frame, rect, fill, origin, srgb);
        let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_ne_bytes()).collect();
        queue.write_buffer(&loaded.uniforms, 0, &bytes);
        pass.set_pipeline(&self.pipelines[&format]);
        pass.set_bind_group(0, &loaded.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shader that does not compile shows nothing at all, and says so only on the projector.
    #[test]
    fn every_shader_compiles() {
        for (name, text) in [("video", SHADER), ("warp", include_str!("warp.wgsl")), ("live", include_str!("live.wgsl"))] {
            let module = naga::front::wgsl::parse_str(text).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(text)));
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty()).validate(&module).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        }
    }

    #[test]
    fn a_picture_covers_its_slot_or_shows_whole() {
        let wall = [0.0, 0.0, 1920.0, 1080.0];
        assert_eq!(image_rect(wall, (1920, 1080), true), wall);
        assert_eq!(image_rect(wall, (1440, 1080), false), [240.0, 0.0, 1440.0, 1080.0]);
        assert_eq!(image_rect(wall, (1440, 1080), true), [0.0, -180.0, 1920.0, 1440.0]);
        assert_eq!(image_rect(wall, (854, 480), true)[2..], [1921.5, 1080.0], "854 is a little wider than 16 to 9");
    }

    #[test]
    fn a_picture_at_its_own_size_is_not_scaled() {
        let frame = Frame { width: 1920, height: 1080, ..Frame::default() };
        assert_eq!(uniforms(&frame, [0.0, 0.0, 1920.0, 1080.0], true, [0.0; 2], true)[30], 1.0);
        assert_eq!(uniforms(&frame, [0.0, 0.0, 2560.0, 1440.0], true, [0.0; 2], true)[30], 0.0);
        // Filmed upright: turned, it stands inside the screen.
        let phone = Frame { turns: 1, ..frame };
        let u = uniforms(&phone, [0.0, 0.0, 1920.0, 1080.0], false, [0.0; 2], true);
        assert!((u[6] - 607.5).abs() < 0.01 && u[7] == 1080.0, "{u:?}");
    }
}
