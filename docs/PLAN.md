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
- **Native `project.json` first** — Kdenlive/Melt are export-only ([PREVIEW_AND_RENDER.md](./PREVIEW_AND_RENDER.md))
- Single source, segment list, cut/reorder, per-join transitions
- **Save = render all stale patches, then write** — no out-of-sync project on disk
- Import `.kdenlive` one-time; export on save when enabled

---

## 2. Phases

### Phase 0 — Foundation ✅
- [x] GitLab repo, all plan docs including [PREVIEW_AND_RENDER.md](./PREVIEW_AND_RENDER.md)
- [x] `relay-video-core` — project, compile, stamps, subs
- [x] `relay-video-render` — save transaction, render queue, Kdenlive export stub
- [x] `relay-video-playback` — stale gate, VirtualDemuxEngine
- [x] `relay-video-desktop` — egui MVP (segment list, transitions, save, quit guard)
- [ ] `ffmpeg-next` real encode (`cargo build --features libav`)

### Phase 1 — Decode + playback
- [ ] libav demux/decode → wgpu texture + cpal audio
- [ ] Plain MKV playback in video surface
- [ ] Source-only virtual timeline seeks
- [ ] Subtitle overlay from source SRT remap

### Phase 2 — Real patches + polish
- [ ] libav filter graphs for crossfade / dip patches
- [ ] Background auto-render on edit (non-blocking UI)
- [ ] “Preview this join” loop
- [ ] A/B vs FanEdits reference MKV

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

## 7. Decisions (locked)

| Topic | Choice |
|-------|--------|
| Project format | **Native `project.json` first**; Kdenlive/Melt export feature |
| Save | **Blocking render-then-write**; confirm on quit if dirty |
| Preview | **Stale gate** — no full play until patches rendered (MVP) |
| Real-time transition render | **No** — baked patches only |
| Auto-render on edit | Post-MVP after UI test |
| Git pre-commit verify | `scripts/verify-project.sh` + `relay-video-verify` binary |

Open: **egui** vs iced (default egui).

---

*Preview/save detail: [PREVIEW_AND_RENDER.md](./PREVIEW_AND_RENDER.md)*
