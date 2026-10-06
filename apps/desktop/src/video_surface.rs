//! GPU video surface — upload runs on a background thread so egui stays responsive.

use eframe::egui_wgpu;
use eframe::wgpu;
use egui::{Context, TextureId, Ui};
use relay_video_playback::agent_log;
use relay_video_playback::DecodedFrame;
use std::sync::mpsc::{self, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Instant;

pub struct VideoSurface {
    gpu: Option<GpuVideo>,
    queued_generation: u64,
    log_accum_ms: f64,
}

struct GpuVideo {
    egui_id: Arc<Mutex<Option<TextureId>>>,
    upload_tx: mpsc::SyncSender<UploadJob>,
    _upload_thread: JoinHandle<()>,
}

struct UploadJob {
    rgba: Arc<Vec<u8>>,
    width: u32,
    height: u32,
    generation: u64,
}

impl VideoSurface {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let gpu = cc.wgpu_render_state.as_ref().map(|rs| {
            tracing::info!("video surface: wgpu async upload thread");
            GpuVideo::spawn(rs.clone())
        });
        if gpu.is_none() {
            tracing::error!("video surface: wgpu render state missing — enable Renderer::Wgpu");
        }
        Self {
            gpu,
            queued_generation: 0,
            log_accum_ms: 0.0,
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        _ctx: &Context,
        frame: Option<&DecodedFrame>,
        generation: u64,
    ) {
        let Some(frame) = frame else {
            ui.label("No video frame — open a project with media on disk.");
            return;
        };
        let Some(gpu) = &self.gpu else {
            ui.colored_label(
                egui::Color32::RED,
                "Video requires wgpu renderer (relaunch with default build).",
            );
            return;
        };

        if generation != self.queued_generation {
            if frame.validate().is_ok() {
                gpu.queue_upload(frame, generation);
                self.queued_generation = generation;
            }
        }

        let Some(tex_id) = *gpu.egui_id.lock().unwrap() else {
            ui.label("Waiting for first GPU frame…");
            return;
        };

        let avail = ui.available_size();
        let aspect = frame.width as f32 / frame.height.max(1) as f32;
        let mut w = avail.x;
        let mut h = w / aspect;
        if h > avail.y {
            h = avail.y;
            w = h * aspect;
        }
        ui.image((tex_id, egui::vec2(w, h)));
    }
}

impl GpuVideo {
    fn spawn(render_state: egui_wgpu::RenderState) -> Self {
        let egui_id = Arc::new(Mutex::new(None));
        let (upload_tx, upload_rx) = mpsc::sync_channel(1);
        let id_out = Arc::clone(&egui_id);
        let upload_thread = thread::spawn(move || {
            upload_loop(render_state, upload_rx, id_out);
        });
        Self {
            egui_id,
            upload_tx,
            _upload_thread: upload_thread,
        }
    }

    fn queue_upload(&self, frame: &DecodedFrame, generation: u64) {
        let job = UploadJob {
            rgba: Arc::clone(&frame.rgba),
            width: frame.width,
            height: frame.height,
            generation,
        };
        match self.upload_tx.try_send(job) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {}
            Err(TrySendError::Disconnected(_)) => {
                tracing::error!("video upload thread exited");
            }
        }
    }
}

fn upload_loop(
    render_state: egui_wgpu::RenderState,
    rx: mpsc::Receiver<UploadJob>,
    egui_id: Arc<Mutex<Option<TextureId>>>,
) {
    let mut texture: Option<wgpu::Texture> = None;
    let mut tex_id: Option<TextureId> = None;
    let mut upload_buf: Vec<u8> = Vec::new();
    let mut last_log = Instant::now();

    while let Ok(mut job) = rx.recv() {
        while let Ok(newer) = rx.try_recv() {
            job = newer;
        }

        let t0 = Instant::now();
        let width = job.width;
        let height = job.height;
        let needs_new = texture.as_ref().is_none_or(|t| t.width() != width || t.height() != height);

        if needs_new {
            let tex = render_state
                .device
                .create_texture(&texture_desc(width, height));
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            tex_id = Some(match tex_id {
                Some(id) => {
                    render_state
                        .renderer
                        .write()
                        .update_egui_texture_from_wgpu_texture(
                            &render_state.device,
                            &view,
                            wgpu::FilterMode::Linear,
                            id,
                        );
                    id
                }
                None => render_state.renderer.write().register_native_texture(
                    &render_state.device,
                    &view,
                    wgpu::FilterMode::Linear,
                ),
            });
            *egui_id.lock().unwrap() = tex_id;
            texture = Some(tex);
            upload_buf.clear();
        }

        let Some(tex) = texture.as_ref() else {
            continue;
        };

        let unpadded_bpr = width * 4;
        let padded_bpr = aligned_bytes_per_row(unpadded_bpr);
        let data: &[u8] = if padded_bpr == unpadded_bpr {
            job.rgba.as_slice()
        } else {
            let needed = (padded_bpr * height) as usize;
            upload_buf.resize(needed, 0);
            for row in 0..height as usize {
                let src_start = row * unpadded_bpr as usize;
                let dst_start = row * padded_bpr as usize;
                upload_buf[dst_start..dst_start + unpadded_bpr as usize]
                    .copy_from_slice(&job.rgba[src_start..src_start + unpadded_bpr as usize]);
            }
            &upload_buf
        };

        render_state.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: tex,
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
                width,
                height,
                depth_or_array_layers: 1,
            },
        );

        let upload_ms = t0.elapsed().as_secs_f64() * 1000.0;
        if last_log.elapsed().as_secs_f64() >= 2.0 {
            // #region agent log
            agent_log(
                "ui",
                "D",
                "video_surface.rs:async_upload",
                "background write_texture",
                &format!(
                    r#"{{"upload_ms":{upload_ms:.2},"w":{width},"h":{height},"gen":{}}}"#,
                    job.generation
                ),
            );
            // #endregion
            last_log = Instant::now();
        }
    }
}

fn texture_desc(width: u32, height: u32) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some("relay-video-frame"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    }
}

pub(crate) fn aligned_bytes_per_row(unpadded: u32) -> u32 {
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
