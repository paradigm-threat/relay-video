//! Minimal wgpu context for headless write_texture benchmarks.

use relay_video_playback::DecodedFrame;

pub struct GpuCtx {
    queue: wgpu::Queue,
    texture: wgpu::Texture,
    pub width: u32,
    pub height: u32,
    upload_buf: Vec<u8>,
}

impl GpuCtx {
    pub fn new(width: u32, height: u32) -> Self {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..Default::default()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .expect("no wgpu adapter");
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("playback-bench"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .expect("wgpu device");

        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("bench-frame"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });

        Self {
            queue,
            texture,
            width,
            height,
            upload_buf: Vec::new(),
        }
    }

    pub fn upload(&mut self, frame: &DecodedFrame) {
        let unpadded_bpr = self.width * 4;
        let padded_bpr = aligned_bytes_per_row(unpadded_bpr);
        let height = self.height;
        let data: &[u8] = if padded_bpr == unpadded_bpr {
            frame.rgba.as_slice()
        } else {
            let needed = (padded_bpr * height) as usize;
            self.upload_buf.resize(needed, 0);
            for row in 0..height as usize {
                let src_start = row * unpadded_bpr as usize;
                let dst_start = row * padded_bpr as usize;
                self.upload_buf[dst_start..dst_start + unpadded_bpr as usize]
                    .copy_from_slice(&frame.rgba[src_start..src_start + unpadded_bpr as usize]);
            }
            &self.upload_buf
        };

        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bpr),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
    }
}

pub fn aligned_bytes_per_row(unpadded: u32) -> u32 {
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    unpadded.div_ceil(align) * align
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_padding_for_640_wide_frame() {
        assert_eq!(aligned_bytes_per_row(640 * 4), 2560);
    }
}
