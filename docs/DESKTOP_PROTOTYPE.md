# Desktop prototype — standalone Ubuntu app

`relay-video-desktop` — **no Relay**. Native decode via [DECODE.md](./DECODE.md).

---

## 1. Goals

1. Play all [formats](./FORMATS.md) used in FanEdits rips without transcoding source spans.
2. Provide **playback controls** and a **minimal edit panel** (cut, reorder, transitions).
3. Prove the edit model before Android or Relay shell integration.
4. Stay dramatically simpler than Kdenlive — one source, one segment list, no tracks.

---

## 2. System requirements (Ubuntu)

```bash
sudo apt install clang pkg-config libavcodec-dev libavformat-dev libavutil-dev \
  libswscale-dev libswresample-dev vainfo
```

| Dependency | Role |
|------------|------|
| libav dev packages | **ffmpeg-next** link |
| VA-API | HW HEVC (optional) |

---

## 3. Application structure

```
relay-video-desktop
├── main.rs              # eframe entry, CLI args
├── app.rs               # App state machine: Player | Editor
├── playback/
│   └── virtual_demux.rs   # uses relay-video-playback crate
├── editor/
│   ├── segment_list.rs  # UI: ordered spans
│   ├── inspector.rs     # source in/out, join transition
│   ├── cut_tool.rs      # mark in/out on source, delete
│   └── compile.rs       # project → timeline.json + edl
├── media/
│   ├── probe.rs         # ffprobe wrapper
│   └── paths.rs         # FanEdits-style media roots
├── jobs/
│   └── patch_render.rs  # background ffmpeg queue
└── subs/
    └── remap.rs         # source SRT → output cues (shared with core)
```

### CLI

```bash
relay-video-desktop                          # empty — open file dialog
relay-video-desktop /path/to/movie.mkv       # source only
relay-video-desktop /path/to/project.fanedit # package
relay-video-desktop --import-kdenlive project.kdenlive --video rip.mkv
```

---

## 4. Screens & modes

### 4.1 Player mode (default on file open)

| Control | Binding |
|---------|---------|
| Play / Pause | Space, button |
| Seek ±10s | ← / → |
| Seek ±1 frame | `,` / `.` (when paused) |
| Volume | slider, mouse wheel |
| Fullscreen | `f` |
| Subtitles | `c` cycle off / remapped / burned (burned = fallback export only) |
| Open | `Ctrl+O` |

### 4.2 Editor mode (`E` or “Edit” tab)

Same video surface; playhead on **output** timeline.

| Action | How |
|--------|-----|
| **Set In / Out** | `I` / `O` at current source time (shown in inspector) |
| **Delete range** | Remove source `[in, out]`; merge adjacent spans |
| **Split segment** | At playhead source time |
| **Reorder** | Drag segment row |
| **Set transition** | Dropdown on join *after* segment N |
| **Preview** | Regenerate EDL + reload mpv |
| **Finalize** | Write `.fanedit/`, queue patch renders |

### 4.3 Transition picker (per join)

Maps to [FANEDIT_PLUGIN.md](./FANEDIT_PLUGIN.md) join types:

| UI label | Patch? | Notes |
|----------|--------|-------|
| Hard cut | No | Keyframe snap offered |
| Seek join | No | Same; explicit metadata |
| Video fade (short) | VideoPatch | `join_fade_sec` default 0.35 |
| Dip to black | VideoPatch | Long gap default |
| Audio fade | AudioPatch | Baked crossfade |
| Replace audio | AudioPatch | External asset picker |
| AV crossfade | AVPatch | Rare; both baked |

---

## 5. Native playback (Phase 1)

`VirtualDemuxEngine` demuxes source file, maps output PTS → active `SourceSpan`, seeks within container.

- **M1:** ffprobe open + duration; software decode one H.264 MKV to wgpu/egui texture
- **M2:** multi-span timeline seek map
- **M3:** VA-API hwaccel for HEVC
- **M4:** patch file switch at boundaries

No EDL reload — continuous engine state.

---

## 6. Milestones

### M1 — Shell (week 1)
- [ ] `eframe` window, dark theme
- [ ] Open MKV → mpv embed or float
- [ ] Transport bar works via IPC

### M2 — Probe & subs (week 1–2)
- [ ] ffprobe metadata panel (codec, res, duration, audio layout)
- [ ] Load sidecar SRT; show remapped subs (even before edits = identity map)

### M3 — Segment editor (week 2–3)
- [ ] `project.json` with source path + span list
- [ ] Cut / delete / reorder UI
- [ ] EDL regen + preview

### M4 — Compile & verify (week 3–4)
- [ ] Export `timeline.json` matching FanEdits schema
- [ ] Duration vs Python `parse_playlist2_segments` reference
- [ ] Import `.kdenlive` playlist2 (read-only)

### M5 — Patches (week 4+)
- [ ] Transition picker → recipe → ffmpeg render job
- [ ] Stale indicator on join row
- [ ] EDL includes patch files

---

## 7. Cross-platform notes

| OS | Phase 1 | Notes |
|----|---------|-------|
| **Ubuntu X11** | Primary | mpv embed |
| **Ubuntu Wayland** | Fallback | Floating mpv |
| **Windows** | Phase 4 | mpv `--wid` with Win32 child window; same egui app (cross-compile or native) |
| **macOS** | Phase 4 | mpv embed unreliable; prefer separate mpv window |

egui + eframe is cross-platform; mpv embed is the platform-specific layer.

---

## 8. Testing

| Test | Type |
|------|------|
| `relay-video-core` subtitle remap | unit |
| EDL generation from fixture timeline | unit |
| Open Spirited Away rip | manual |
| Duration match vs `render_final_mkv.py` | integration script |
| Patch render smoke | `ffmpeg` output ffprobe |

Fixture data: symlink to `~/Videos/FanEdits/KidFriendly/Spirited Away (2001) - Kid friendly/` (no media in git).

---

## 9. Out of scope for prototype

- Relay catalog browser
- IPFS / NAS auto-mount
- Melt headless (ffmpeg fades only unless needed)
- Wayland-native embed
- Multi-window

---

*Depends on [ARCHITECTURE.md](./ARCHITECTURE.md) Direction B — native `relay-video-playback`.*
