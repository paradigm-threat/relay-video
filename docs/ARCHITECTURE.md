# Architecture — native standalone playback

**Stack:** `relay-video-playback` + **ffmpeg-next** (libav). Standalone `relay-video-desktop` app — **no Relay crates**.

External integration: [CONSUMERS.md](./CONSUMERS.md).

---

## Context: what relay already has

| Component | Location | Capability |
|-----------|----------|------------|
| Inline mpv embed | `relay-runtime-desktop/src/video_mpv_ipc.rs` | X11 wid embed, JSON IPC, play/pause/seek |
| Video manager | `relay-runtime-desktop/src/video_manager.rs` | Layout sync, subtitle JSON to mpv |
| Fan-edits catalog | `relay-client-desktop` + fan-edits `index.json` | README browser, not a real editor |

relay-video can **reuse** mpv IPC patterns but needs a **virtual timeline driver** and **edit UI** that relay-runtime-desktop does not provide today.

---

## Direction A — mpv-first hybrid (recommended Phase 1)

```
┌─────────────────────────────────────────┐
│  relay-video-desktop (egui or winit)    │
│  ├─ Edit state (relay-video-core)       │
│  ├─ FanEdit panel                       │
│  └─ MpvEmbedPlayer (fork mpv_ipc)      │
└──────────────┬──────────────────────────┘
               │ concat / edl / per-span load
┌──────────────▼──────────────────────────┐
│  mpv (system binary)                    │
│  hwdec=auto-safe, demux ffmpeg           │
└─────────────────────────────────────────┘
               │ spawn for patches
┌──────────────▼──────────────────────────┐
│  ffmpeg / Melt CLI (patch render)       │
└─────────────────────────────────────────┘
```

### How virtual timeline works in v1
1. **Source-only POC:** Generate mpv **EDL** or **concat demuxer** file listing kept spans with in/out points; mpv plays as one file.
2. **With patches:** EDL entries alternate `source.mkv` clips and `patches/v-NNN.mkv`; audio patches via separate edl or `lavfi` — still single stream (patch replaces audio for window).
3. **Edit loop:** On timeline change, regenerate EDL (milliseconds) → `mpv loadfile` reload.

### Pros
- **Fastest** to full format support (everything mpv/ffmpeg plays).
- HW decode on Linux (VA-API/NVDEC) for HEVC 10-bit 4K.
- Matches FanEdits tooling (ffmpeg CLI for patches).
- Low risk for Ubuntu prototype.

### Cons
- Reload on every edit change can flash/black-frame.
- Fine-grained A/V independence (video source + audio patch) awkward in EDL.
- Harder to ship on Android (mpv mobile immature).
- Less control over frame-accurate switch than native driver.

### Best for
Phase 1 desktop prototype, plain playback, source-only virtual edits, patch preview.

---

## Direction B — Native Rust virtual driver

```
┌─────────────────────────────────────────┐
│  relay-video-desktop                    │
└──────────────┬──────────────────────────┘
               │
┌──────────────▼──────────────────────────┐
│  relay-video-playback                   │
│  scheduler · seek index · stream switch │
└──────────────┬──────────────────────────┘
               │
     ┌─────────┴─────────┐
     ▼                   ▼
 ffmpeg-next /      wgpu / sdl2 /
 rust-av decode      libmpv bindings
```

### Pros
- Full control over patch boundaries, buffering, subtitle sync.
- Same crate on desktop + Android (JNI).
- Aligns with [FanEdit virtual playback plan](~/Videos/FanEdits/docs/FANEDIT-VIRTUAL-PLAYBACK-PLAN.md).
- Video pass-through possible (compressed packet relay).

### Cons
- **Largest** engineering effort.
- 10-bit HEVC pass-through + Android HW path is non-trivial.
- Must implement or bind decoders for all target formats.

### Best for
Phase 2+, Android, production FanEdit playback without mpv dependency.

---

## Direction C — Extend relay-client-desktop

Embed FanEdit editor as a **mode** in existing Relay shell (winit + tiny-skia + inline mpv).

### Pros
- Single app for catalog + edit + play.
- Reuses layout, fonts, hook renderer.

### Cons
- Couples video editor release to Relay client.
- tiny-skia UI is not ideal for dense segment lists / inspectors — may need egui overlay.
- Harder to test in isolation.

### Best for
Phase 3 integration after standalone prototype proves edit model.

---

## Direction D — libVLC

Similar to Direction A but `libvlc` bindings instead of mpv subprocess.

### Pros
- Unified library API (no subprocess IPC).
- Android VLC SDK exists.

### Cons
- Rust bindings less mature than mpv CLI approach.
- Virtual timeline still custom.
- Heavier dependency.

### Best for
Fallback if mpv embed proves unstable on Wayland/Windows.

---

## Stack

| Phase | Playback | Shell | Patch render |
|-------|----------|-------|--------------|
| **1** | `VirtualDemuxEngine` + ffmpeg-next | `relay-video-desktop` (egui) | stub |
| **2** | + patches | same | `relay-video-render` (libav encode) |
| **3** | + hwaccel all OS | Windows/macOS | same |
| **4** | `relay-video-ffi` | Android app | same |

No mpv. No Relay dependencies in this repository.

---

## Crate boundaries

| Crate | Responsibility |
|-------|----------------|
| `relay-video-core` | `EditTimeline`, `JoinTransition`, subtitle remap, `recipe_hash`, compile to `timeline.json` |
| `relay-video-playback` | `PlaybackEngine`, `VirtualDemuxEngine` |
| `relay-video-render` | Patch encode, `recipe_hash` |
| `relay-video-desktop` | App shell, file dialogs, FanEdit panel, job queue for patch renders |
| `relay-video-ffi` (later) | `cdylib` for Android |

---

## PlaybackEngine trait (sketch)

```rust
pub trait PlaybackEngine {
    fn load(&mut self, package: &FanEditPackage) -> Result<()>;
    fn play(&mut self);
    fn pause(&mut self);
    fn seek_output(&mut self, t_sec: f64);
    fn output_duration(&self) -> f64;
    fn output_position(&self) -> f64;
    fn set_subtitles(&mut self, cues: &[RemappedCue]);
    fn attach_video_surface(&mut self, platform: VideoSurface);
}
```

Phase 1: `VirtualDemuxEngine` with ffmpeg-next demux/decode.  
See [DECODE.md](./DECODE.md).

---

## Risk matrix

| Risk | Mitigation |
|------|------------|
| mpv reload flash on edit | Debounce recompile; “Preview” button vs live reload |
| X11 embed + Wayland | Phase 1 X11 only; document; mpv floating window fallback |
| EDL audio patch mismatch | Phase 1: audio patches baked into short mkv with silent video track for edl |
| 10-bit HEVC software decode | Never — mpv `hwdec=auto-safe` or error if unavailable |

---

*See [DESKTOP_PROTOTYPE.md](./DESKTOP_PROTOTYPE.md) for Phase 1 milestones.*
