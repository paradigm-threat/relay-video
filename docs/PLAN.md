# relay-video — master plan

**Goal:** Standalone Rust desktop player + minimal FanEdit editor. Virtual timeline over source + patches ([FanEdits format](https://gitlab.com/clevertree/fan-edits/-/blob/main/docs/FANEDIT-VIRTUAL-PLAYBACK-PLAN.md)).

**Constraints:** No Relay dependencies. Rust libav (`ffmpeg-next`) on all hot paths. Test via `relay-video-desktop` only.

---

## 1. Product summary

### Player
- Open source MKV/MP4 or `.fanedit/` package
- Transport: play/pause, seek, volume, fullscreen, subtitles
- `VirtualDemuxEngine` — source seeks + patch switches

### FanEdit editor (same app)
- Single source, segment list, cut/reorder, per-join transitions
- Finalize → `timeline.json` + patch render queue (`relay-video-render`)
- Import `.kdenlive` / FanEdits JSON (Phase 1b)

---

## 2. Phases

### Phase 0 — Repo bootstrap ✅
- [x] GitLab repo, plan docs
- [x] `relay-video-core`, `relay-video-playback` stubs
- [ ] `ffmpeg-next` linked probe + `open()`

### Phase 1 — Standalone desktop (Ubuntu)
- [ ] `relay-video-desktop` — egui + winit + wgpu/cpal
- [ ] libav decode → texture + audio
- [ ] Plain file playback
- [ ] FanEdit panel + `project.json`
- [ ] Source-only virtual timeline (hard seeks)
- [ ] Source SRT remap overlay

**Exit:** Spirited Away–style cut list; output duration matches FanEdits reference ±1 frame.

### Phase 2 — Patches + render
- [ ] `relay-video-render` — libav encode, filter graphs
- [ ] VideoPatch / AudioPatch in scheduler
- [ ] `recipe_hash` stale detection
- [ ] A/B vs `render_final_mkv.py`

### Phase 3 — Cross-platform desktop
- [ ] Windows, macOS builds
- [ ] Platform hwaccel (D3D11VA, VideoToolbox)

### Phase 4 — Android
- [ ] `relay-video-ffi` + MediaCodec sinks

### Later (external repos)
- Relay / FanEdits may add git deps — see [CONSUMERS.md](./CONSUMERS.md)

---

## 3. UI metaphor

```
┌─────────────────────────────────────────────────────────────┐
│  [video surface]                              [subs overlay] │
├─────────────────────────────────────────────────────────────┤
│  ◀◀  ▶  ⏸   ─────●──────────────────  01:23:45 / 02:10:00 │
├──────────────────────────┬──────────────────────────────────┤
│  Segments (output order) │  Join after selected segment      │
│  [ drag to reorder ]     │  Transition: [ Hard cut      ▼ ] │
│  [ Delete range ]        │  [ Render patch ]                │
└──────────────────────────┴──────────────────────────────────┘
```

---

## 4. Data flow

```mermaid
flowchart LR
  src[Source MKV] --> app[relay-video-desktop]
  subs[Source SRT] --> app
  app --> project[project.json]
  app --> core[relay-video-core compile]
  core --> timeline[timeline.json]
  core --> recipes[patch recipes]
  recipes --> render[relay-video-render libav]
  render --> patches[patches/]
  timeline --> playback[relay-video-playback]
  patches --> playback
  src --> playback
  playback --> app
```

---

## 5. FanEdits relationship

| FanEdits | relay-video |
|----------|-------------|
| Virtual playback spec | External format authority |
| Python scripts | Reference + optional import until Rust parity |
| `.kdenlive` | Import target |

---

## 6. Success criteria

- [ ] Ubuntu: HEVC 10-bit 4K with VA-API/NVDEC when available
- [ ] No subprocess on playback path
- [ ] Interactive edit without full re-encode
- [ ] Patch render &lt; 5 s for typical join on desktop
- [ ] `.fanedit/` round-trip

---

## 7. Open questions

1. **v1 import** — native `project.json` only, or `.kdenlive` on day one?
2. **UI** — egui vs iced (default: **egui** for speed)

---

*Decode: [DECODE.md](./DECODE.md) · Architecture: [ARCHITECTURE.md](./ARCHITECTURE.md)*
