# Decode stack — Rust-native, performance-first

**Policy:** No subprocess `ffmpeg`/`ffprobe` on the playback hot path. All demux, decode, scale, and audio resample run through **`ffmpeg-next`** (libav Rust bindings) inside `relay-video-playback`.

Patch **authoring** (offline encode jobs) uses the same stack via `relay-video-render` — still in-process libav, not shelling out.

---

## 1. Why ffmpeg-next

| Option | Verdict |
|--------|---------|
| **`ffmpeg-next`** | **Primary** — mature libav access, HW hwaccel hooks, matches FanEdits codec matrix |
| `rust-av` | Pure Rust; revisit if LGPL linking is a blocker and coverage improves |
| mpv / CLI subprocess | **Rejected** for this repo — debug standalone without external players |
| ExoPlayer (Android) | Phase 3 only inside `relay-video-ffi` MediaCodec **sinks** fed by our demuxer, or libav on Android if built |

**Linking note:** libav is LGPL/GPL depending on build. Ship `LICENSE-FFMPEG` and dynamic link to system libav on Linux; document Windows/macOS dylib bundling in release notes.

---

## 2. Crate dependencies (planned)

```toml
# relay-video-playback/Cargo.toml
ffmpeg-next = { version = "7", default-features = false, features = ["codec", "format", "software-scaling", "software-resampling"] }

# relay-video-render — add encode features
ffmpeg-next = { features = ["codec", "format", "software-scaling", "software-resampling", "..."] }
```

HW decode features added per platform:

| Platform | libav hwaccel |
|----------|----------------|
| Linux VA-API | `hwaccel` + `vaapi` when available |
| Linux NVDEC | `cuda` / `nvdec` optional feature |
| Windows | D3D11VA / DXVA2 |
| macOS | VideoToolbox |

Probe at runtime; fall back to software decode with visible UI warning.

---

## 3. Pipeline (VirtualDemuxEngine)

```
libavformat — open source.mkv + patch files
     ↓
Timeline scheduler (output PTS → active segment)
     ↓
libavcodec  — video: prefer hwaccel ctx; audio: decode to PCM
     ↓
libswscale / libswresample — match output sink format
     ↓
VideoSink (wgpu texture / platform window)
AudioSink (cpal stream)
```

**Source span pass-through (future optimization):** when codec/timestamp allows, relay compressed packets without decode → re-mux to sink. Phase 1 decodes for simplicity; optimize after A/B matches reference MKV.

---

## 4. Probe

`relay-video-core::probe` wraps `ffmpeg_next::format::input` + stream parameters — replaces `ffprobe` CLI.

Exposed fields: duration, video codec, pix fmt, fps rational, audio channels, sample rate, subtitle stream index.

---

## 5. Patch render (offline)

`relay-video-render` uses libav **encoders**:

| Output | Encoder |
|--------|---------|
| Video patch | `libx265` / `libx264` (match source) |
| Audio patch | `aac` |

Filter graph for crossfades: `libavfilter` via `ffmpeg-next` filter API, or built in Rust PCM for short joins.

---

## 6. Dev environment

```bash
# Ubuntu
sudo apt install clang pkg-config libavcodec-dev libavformat-dev libavutil-dev \
  libswscale-dev libswresample-dev libavfilter-dev

# Verify HW (optional)
vainfo
```

**Minimum libav:** 4.4+ (distro ffmpeg 5.x/6.x dev packages on Ubuntu 22.04+).

---

## 7. Testing without Relay

All tests run in this repo:

```bash
cargo test -p relay-video-core
cargo test -p relay-video-playback
# integration: path to local FanEdits rip (env RELAY_VIDEO_TEST_RIP)
```

No CleverScript, gateway, or hook renderer required.

---

*Format coverage: [FORMATS.md](./FORMATS.md)*
