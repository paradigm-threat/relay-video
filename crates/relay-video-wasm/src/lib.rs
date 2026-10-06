//! Relay video WASM demux — Matroska/WebM first; public API is container-agnostic.

use matroska_demuxer::{Frame, MatroskaFile, TrackType};
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::num::NonZeroU64;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console)]
    fn log(s: &str);
}

fn err(msg: impl ToString) -> JsValue {
    JsValue::from_str(&msg.to_string())
}

fn nz_u32(n: NonZeroU64) -> u32 {
    n.get().min(u32::MAX as u64) as u32
}

fn b64(bytes: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let a = chunk[0] as u32;
        let b = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let c = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (a << 16) | (b << 8) | c;
        out.push(T[((n >> 18) & 63) as usize]);
        out.push(T[((n >> 12) & 63) as usize]);
        out.push(if chunk.len() > 1 {
            T[((n >> 6) & 63) as usize]
        } else {
            b'='
        });
        out.push(if chunk.len() > 2 {
            T[(n & 63) as usize]
        } else {
            b'='
        });
    }
    String::from_utf8(out).unwrap_or_default()
}

#[derive(Serialize, Deserialize)]
struct TrackInfo {
    index: u32,
    kind: String,
    codec_id: String,
    codec_private_b64: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    sample_rate: Option<f64>,
    channels: Option<u32>,
    language: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct OpenMeta {
    /// Duration in nanoseconds when known
    duration_ns: Option<u64>,
    /// Matroska TimestampScale (nanoseconds per tick)
    timestamp_scale_ns: u64,
    tracks: Vec<TrackInfo>,
}

#[derive(Serialize, Deserialize)]
struct PacketOut {
    track: u32,
    kind: String,
    /// Microseconds for WebCodecs
    timestamp_us: u64,
    duration_us: Option<u64>,
    keyframe: bool,
    data_b64: String,
}

/// In-memory demux session (host supplies bytes via Range assembly or full fetch).
#[wasm_bindgen]
pub struct DemuxSession {
    file: MatroskaFile<Cursor<Vec<u8>>>,
    video_track: Option<u64>,
    audio_track: Option<u64>,
    timestamp_scale_ns: u64,
    duration_ns: Option<u64>,
    /// Frame buffered while verifying a seek landed on readable media.
    pending: Option<Frame>,
}

fn collect_tracks(file: &MatroskaFile<Cursor<Vec<u8>>>) -> (Option<u64>, Option<u64>, Vec<TrackInfo>) {
    let mut video_track = None;
    let mut audio_track = None;
    let mut tracks = Vec::new();
    for t in file.tracks() {
        let index = t.track_number().get();
        let kind = match t.track_type() {
            TrackType::Video => {
                if video_track.is_none() {
                    video_track = Some(index);
                }
                "video"
            }
            TrackType::Audio => {
                if audio_track.is_none() {
                    audio_track = Some(index);
                }
                "audio"
            }
            _ => "other",
        };
        let (width, height) = match t.video() {
            Some(v) => (Some(nz_u32(v.pixel_width())), Some(nz_u32(v.pixel_height()))),
            None => (None, None),
        };
        let (sample_rate, channels) = match t.audio() {
            Some(a) => (
                Some(a.sampling_frequency()),
                Some(nz_u32(a.channels())),
            ),
            None => (None, None),
        };
        tracks.push(TrackInfo {
            index: index.min(u32::MAX as u64) as u32,
            kind: kind.to_string(),
            codec_id: t.codec_id().to_string(),
            codec_private_b64: t.codec_private().map(b64),
            width,
            height,
            sample_rate,
            channels,
            language: t.language().map(|s| s.to_string()),
        });
    }
    (video_track, audio_track, tracks)
}

#[wasm_bindgen]
impl DemuxSession {
    #[wasm_bindgen(constructor)]
    pub fn open(data: &[u8]) -> Result<DemuxSession, JsValue> {
        let cursor = Cursor::new(data.to_vec());
        let file = MatroskaFile::open(cursor).map_err(|e| err(format!("demux open: {e}")))?;
        let info = file.info();
        let timestamp_scale_ns = info.timestamp_scale().get();
        // Info::duration is in TimestampScale units (float)
        let duration_ns = info.duration().map(|d| (d * timestamp_scale_ns as f64) as u64);
        let (video_track, audio_track, _) = collect_tracks(&file);
        Ok(DemuxSession {
            file,
            video_track,
            audio_track,
            timestamp_scale_ns,
            duration_ns,
            pending: None,
        })
    }

    #[wasm_bindgen]
    pub fn meta_json(&self) -> Result<String, JsValue> {
        let (_, _, tracks) = collect_tracks(&self.file);
        serde_json::to_string(&OpenMeta {
            duration_ns: self.duration_ns,
            timestamp_scale_ns: self.timestamp_scale_ns,
            tracks,
        })
        .map_err(err)
    }

    #[wasm_bindgen]
    pub fn video_track(&self) -> Option<u32> {
        self.video_track.map(|t| t as u32)
    }

    #[wasm_bindgen]
    pub fn audio_track(&self) -> Option<u32> {
        self.audio_track.map(|t| t as u32)
    }

    fn packet_from_frame(&self, frame: &Frame) -> Result<String, JsValue> {
        let track = frame.track;
        let kind = if Some(track) == self.video_track {
            "video"
        } else if Some(track) == self.audio_track {
            "audio"
        } else {
            "other"
        };
        let scale = self.timestamp_scale_ns.max(1);
        let timestamp_us = (frame.timestamp * scale) / 1000;
        let duration_us = frame.duration.map(|d| (d * scale) / 1000);
        let out = PacketOut {
            track: track as u32,
            kind: kind.to_string(),
            timestamp_us,
            duration_us,
            keyframe: frame.is_keyframe.unwrap_or(false),
            data_b64: b64(&frame.data),
        };
        serde_json::to_string(&out).map_err(err)
    }

    /// Seek using Matroska timestamp ticks (same unit as Frame.timestamp).
    /// Retries earlier cue points when a seek lands in a hole (no frames).
    #[wasm_bindgen]
    pub fn seek_ticks(&mut self, ticks: u64) -> Result<(), JsValue> {
        self.pending = None;
        let attempts = [
            ticks,
            ticks.saturating_sub(250),
            ticks.saturating_sub(1000),
            ticks.saturating_sub(5000),
            ticks / 2,
            0,
        ];
        let mut last_err: Option<String> = None;
        for t in attempts {
            match self.file.seek(t) {
                Ok(()) => {
                    let mut frame = Frame::default();
                    match self.file.next_frame(&mut frame) {
                        Ok(true) => {
                            self.pending = Some(frame);
                            return Ok(());
                        }
                        Ok(false) => {
                            last_err = Some(format!("seek landed past media at ticks={t}"));
                            continue;
                        }
                        Err(e) => {
                            last_err = Some(format!("next_frame after seek: {e}"));
                            continue;
                        }
                    }
                }
                Err(e) => {
                    last_err = Some(format!("seek: {e}"));
                    continue;
                }
            }
        }
        Err(err(last_err.unwrap_or_else(|| "seek failed".into())))
    }

    /// Seek to media time in microseconds.
    #[wasm_bindgen]
    pub fn seek_us(&mut self, us: u64) -> Result<(), JsValue> {
        let scale = self.timestamp_scale_ns.max(1);
        let ticks = (us * 1000) / scale;
        self.seek_ticks(ticks)
    }

    /// Pull next packet as JSON string, or `null` at EOF.
    #[wasm_bindgen]
    pub fn next_packet_json(&mut self) -> Result<JsValue, JsValue> {
        if let Some(frame) = self.pending.take() {
            let s = self.packet_from_frame(&frame)?;
            return Ok(JsValue::from_str(&s));
        }
        let mut frame = Frame::default();
        match self.file.next_frame(&mut frame) {
            Ok(true) => {
                let s = self.packet_from_frame(&frame)?;
                Ok(JsValue::from_str(&s))
            }
            Ok(false) => Ok(JsValue::NULL),
            Err(e) => Err(err(format!("next_frame: {e}"))),
        }
    }
}

#[wasm_bindgen(start)]
pub fn start() {
    log("[relay-video-wasm] loaded");
}

#[wasm_bindgen]
pub fn container_hint_from_url(url: &str) -> String {
    let u = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    if u.ends_with(".mkv") || u.ends_with(".mka") || u.ends_with(".mks") {
        "matroska".into()
    } else if u.ends_with(".webm") {
        "webm".into()
    } else if u.ends_with(".mp4") || u.ends_with(".m4v") || u.ends_with(".mov") {
        "mp4".into()
    } else {
        "unknown".into()
    }
}

#[cfg(test)]
mod tests {
    use super::{b64, collect_tracks, container_hint_from_url};
    use matroska_demuxer::{Frame, MatroskaFile};
    use std::fs;
    use std::io::Cursor;
    use std::path::PathBuf;

    fn fixture_mkv() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../apps/web/fixtures/sample-h264.mkv")
    }

    #[test]
    fn container_hint_matroska_and_mp4() {
        assert_eq!(container_hint_from_url("a.mkv"), "matroska");
        assert_eq!(container_hint_from_url("A.MKV?x=1"), "matroska");
        assert_eq!(container_hint_from_url("b.mp4"), "mp4");
        assert_eq!(container_hint_from_url("c.webm"), "webm");
    }

    #[test]
    fn open_sample_h264_mkv_has_avc_and_aac() {
        let path = fixture_mkv();
        assert!(path.exists(), "fixture missing at {}", path.display());
        let data = fs::read(&path).expect("read fixture");
        let mut file = MatroskaFile::open(Cursor::new(data)).expect("open matroska");
        let info = file.info();
        let scale = info.timestamp_scale().get();
        let duration_ns = info.duration().map(|d| (d * scale as f64) as u64);
        assert!(duration_ns.unwrap_or(0) > 0);
        let (video_track, audio_track, tracks) = collect_tracks(&file);
        assert!(video_track.is_some());
        assert!(audio_track.is_some());
        let v = tracks.iter().find(|t| t.kind == "video").expect("video");
        assert!(v.codec_id.contains("AVC"));
        assert!(v.codec_private_b64.as_ref().map(|s| !s.is_empty()).unwrap_or(false));
        let a = tracks.iter().find(|t| t.kind == "audio").expect("audio");
        assert!(a.codec_id.contains("AAC"));

        let mut frame = Frame::default();
        let mut saw_video_key = false;
        for _ in 0..40 {
            match file.next_frame(&mut frame) {
                Ok(true) => {
                    if Some(frame.track) == video_track && frame.is_keyframe.unwrap_or(false) {
                        assert!(!frame.data.is_empty());
                        // Length-prefixed NAL (avcC style) for WebCodecs with description.
                        assert!(frame.data.len() > 4);
                        let _ = b64(&frame.data);
                        saw_video_key = true;
                        break;
                    }
                }
                Ok(false) => break,
                Err(e) => panic!("next_frame: {e}"),
            }
        }
        assert!(saw_video_key, "expected a video keyframe in first packets");
    }

    #[test]
    fn seek_sample_midpoint_still_readable() {
        let path = fixture_mkv();
        assert!(path.exists(), "fixture missing");
        let data = fs::read(&path).unwrap();
        let mut file = MatroskaFile::open(Cursor::new(data)).unwrap();
        let scale = file.info().timestamp_scale().get().max(1);
        // 0.5s into the ~3s fixture
        let ticks = (500_000u64 * 1000) / scale;
        file.seek(ticks).expect("seek");
        let mut frame = Frame::default();
        let got = file.next_frame(&mut frame).expect("frame after seek");
        assert!(got, "expected media after mid-file seek");
        assert!(!frame.data.is_empty());
    }
}
