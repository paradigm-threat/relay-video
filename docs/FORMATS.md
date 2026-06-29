# Media formats — support matrix

Formats commonly used in the FanEdits repo and what relay-video should support at each phase.

**Strategy:** Delegate decode/demux to **mpv/ffmpeg** in Phase 1; declare support via probe + policy table; native driver (Phase 2) matches the same matrix.

---

## 1. Containers (v1 must-play)

| Container | Extensions | FanEdits usage | Phase 1 | Notes |
|-----------|------------|----------------|---------|-------|
| Matroska | `.mkv` | **Primary** — all rips & finals | ✅ mpv | Default authoring container |
| MPEG-4 | `.mp4`, `.m4v` | Some rips, patches | ✅ mpv | |
| Audio-only | `.mka`, `.aac`, `.flac` | Audio patches, OST assets | ✅ mpv/ffmpeg | Patch or replacement asset |

**Easy add (mpv/ffmpeg):** `.webm`, `.mov`, `.avi` — enable if probe succeeds; no special UI.

---

## 2. Video codecs

| Codec | Profile | FanEdits usage | Phase 1 playback | Phase 1 edit (source span) | Patch render |
|-------|---------|----------------|------------------|---------------------------|--------------|
| **H.264 / AVC** | 8-bit 4:2:0 | Spirited Away rip, many 720p | ✅ HW | ✅ pass-through via mpv | libx264 |
| **HEVC / H.265** | 8-bit | Common 1080p/4K rips | ✅ HW | ✅ pass-through | libx265 |
| **HEVC** | **10-bit** | 4K Joy releases | ✅ HW (VA-API/NVDEC) | ✅ pass-through | libx265 10-bit |
| VP9 | 8/10-bit | Rare in library | ✅ mpv | ✅ | libvpx-vp9 |
| AV1 | 8/10-bit | Future rips | ✅ mpv if built with av1 | ✅ | libsvtav1 (slow) |

**Policy:** On open, `ffprobe` and show warning if codec is decode-only in software and HW unavailable.

### Pixel formats
- `yuv420p` — default
- `yuv420p10le` — HEVC 10-bit; match FanEdits `render_final_mkv.py` (`yuv420p10le` when source is 10-bit)

---

## 3. Audio codecs

| Codec | Layout | FanEdits usage | Phase 1 | Patch output |
|-------|--------|----------------|---------|--------------|
| **AAC** | stereo / 5.1 | Final exports, patches | ✅ | **Preferred patch codec** |
| **AC-3 / E-AC-3** | 5.1 | Blu-ray rips (Spirited Away stream 1) | ✅ mpv | Transcode to AAC in patches |
| **FLAC** | stereo | OST assets | ✅ | Decode → AAC in patch |
| **MP3** | stereo | OST | ✅ | Decode → AAC in patch |
| **Opus** | stereo | Easy web add | ✅ mpv | Optional patch codec |
| DTS / TrueHD | 5.1/7.1 | Some rips | ⚠️ if ffmpeg licensed | Transcode when baking patches |

**v1 rule:** Patch files normalize to **AAC** at source channel layout (stereo or 5.1) and sample rate (48 kHz preferred).

**v1 playback:** Single audio stream — source AC-3 pass-through in mpv OK; when `AudioPatch` active, switch to patch AAC.

---

## 4. Subtitles

| Format | Role | Support |
|--------|------|---------|
| **SRT** | Canonical source-time subs | ✅ load + remap |
| **ASS/SSA** | Kdenlive preview subs | ⚠️ import convert to SRT or parse for overlay |
| PGS / VOBSUB | Blu-ray | ❌ v1 — extract to SRT externally |
| mkv embedded | Rip subs | Extract on import via `ffmpeg -map 0:s:0` |

---

## 5. Frame rate & timebase

| Rate | Handling |
|------|----------|
| 23.976 (`24000/1001`) | Default for film; all TC math uses rational fps |
| 24 / 25 / 29.97 / 30 | Probe from stream |
| Edit TC display | HH:MM:SS.mmm on source & output |

Segment boundaries: frame-quantize using source fps (match `sec_to_tc` in `kdenlive_from_subs.py`).

---

## 6. Resolution

| Tier | Examples | Notes |
|------|----------|-------|
| 720p | Spirited Away | Prototype perf baseline |
| 1080p | Most FanMixes | |
| 4K HEVC 10-bit | Serenity-class | HW decode required |

UI: show probe badge `4K HEVC 10-bit 5.1` in status bar.

---

## 7. Probe API (`relay-video-desktop`)

Wrap `ffprobe -v error -show_format -show_streams -of json`:

```json
{
  "duration_sec": 7250.5,
  "format": "matroska",
  "video": { "codec": "hevc", "width": 3840, "height": 2160, "pix_fmt": "yuv420p10le", "fps": "24000/1001" },
  "audio": { "codec": "ac3", "channels": 6, "sample_rate": 48000 },
  "subtitle_streams": [{ "codec": "ass", "index": 4 }]
}
```

**Gate:** refuse edit mode if duration probe fails (same as FanEdits EBML gate).

---

## 8. Keyframe / snap policy

For `hard_cut` / `seek_join`:

1. Optional `ffprobe` keyframe index (same as `snap_removal_edges_to_keyframes_meta` in Python).
2. Snap span edges to nearest keyframe **inside** span (shrink span) or emit 1-GOP `VideoPatch` if user disables snap.

UI toggle: **Snap cuts to keyframes** (default on).

---

## 9. “Easy integrate” checklist

Enable without custom code (mpv/ffmpeg):

- [x] MKV/H.264/HEVC/AC-3/AAC
- [x] MP4/H.264/AAC
- [x] FLAC/MP3/WAV assets
- [ ] AV1 (depends on local ffmpeg build)
- [ ] Dolby Vision — **out of scope** (treat as HDR HEVC base layer only if mpv plays)

---

## 10. Reference rips in FanEdits library

| Project | Video | Audio | Subs |
|---------|-------|-------|------|
| Spirited Away kid-friendly | H.264 8-bit 1280×692 | AC-3 5.1 | ASS → SRT |
| Serenity Unjossed (typical) | HEVC 10-bit 4K | AAC or AC-3 | SRT |
| Final renders | HEVC (`libx265`) | AAC 5.1 224k | SRT muxed |

Use Spirited Away for **functional** tests; Serenity-class for **perf** tests.

---

*Playback engine details: [ARCHITECTURE.md](./ARCHITECTURE.md)*
