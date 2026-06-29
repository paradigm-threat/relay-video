# FanEdit plugin — editing model

The FanEdit plugin is not a general editor — it is a **segment compiler UI** over one source rip plus **pre-rendered transition patches**.

Spec alignment: [FanEdits virtual playback plan](~/Videos/FanEdits/docs/FANEDIT-VIRTUAL-PLAYBACK-PLAN.md).

---

## 1. Mental model

```
SOURCE (canonical)                 OUTPUT (what viewer sees)
|██████████████████████|           |██████|    |████|
0        cut        end            span1  join span2
         ^^^^^ removed gap
```

- User thinks in **two timebases**:
  - **Source time** — where to cut in the rip (matches SRT, `remove-*-ranges.json`).
  - **Output time** — playhead during preview (compressed after removals).
- The plugin **never** duplicates source media in the project — only JSON + small patches.

---

## 2. Project file (`.relay-video/project.json`)

```json
{
  "schema": "relay-video.project.v1",
  "title": "Spirited Away (2001) — Kid friendly",
  "source": {
    "path": "/path/to/rip.mkv",
    "fingerprint": "sha256:…"
  },
  "subtitles": {
    "path": "Spirited Away (2001) - Kid friendly.srt",
    "canonical": "source"
  },
  "spans": [
    {
      "id": "s1",
      "source_in": 0.0,
      "source_out": 4840.0,
      "join_after": { "type": "hard_cut" }
    },
    {
      "id": "s2",
      "source_in": 5478.0,
      "source_out": 7200.0,
      "join_after": { "type": "video_dip_black", "fade_sec": 0.5 }
    }
  ],
  "assets": {
    "ost-credits.mp3": { "path": "/path/to/replacement.flac" }
  }
}
```

**Spans** = kept source windows in **playback order** (reorder changes array order, not source times).

**`join_after`** on span N applies between span N and N+1.

---

## 3. Editing operations

### 3.1 Delete range (primary action)

1. User sets source `in` and `out` (player or numeric).
2. Operation removes that window from every span that overlaps it (may **split** spans).
3. Compiler records **removed gap** between new adjacent spans.
4. Default join: `hard_cut`; suggest `video_dip_black` if gap &gt; `join_fade_min_gap` (72 s, matching FanEdits).

### 3.2 Reorder

- Drag span row → changes output order only.
- Join transitions move with the **gap** they describe (stored on span before the gap).

### 3.3 Trim span ends

- Adjust `source_in` / `source_out` on one span (ripple-free).

### 3.4 Split span

- At source time T inside span: → two spans, `hard_cut` join between (editable).

### 3.5 Set transition (join types)

| `join_after.type` | Playback segment | Render job |
|-------------------|------------------|------------|
| `hard_cut` | `SeekJoin` | None if keyframe-aligned |
| `seek_join` | `SeekJoin` | None |
| `video_fade` | `VideoPatch` | ffmpeg/Melt: fade out/in |
| `video_dip_black` | `VideoPatch` | dip to black over `fade_sec` |
| `audio_fade` | `AudioPatch` | baked crossfade in patch file |
| `audio_replace` | `AudioPatch` | bake asset + optional tail |
| `av_crossfade` | `AvPatch` | both streams baked |

**v1 audio rule:** when `AudioPatch` active, it **replaces** source audio entirely (no runtime mix). Crossfade is **inside** the patch file.

### 3.6 External audio asset

- `audio_replace` join: pick file (FLAC, MP3, AAC).
- Compiler emits recipe: source tail + asset → `patches/a-NNNN.mka`.
- Video continues from `SourceSpan` during patch (`video_from: source` in `timeline.json`).

---

## 4. Compiler output

On **Finalize** or **Preview**:

1. **`timeline.json`** — `relay-video-core` / FanEdits-compatible events.
2. **`patches/manifest.json`** — recipes + `recipe_hash` + render status.
3. **`subs/en.source.srt`** — copy canonical subs.
4. Optional **`subs/en.shifted.srt`** — cache for external players.

### Patch stale rules

```
stale = recipe_hash != stamps[patch_id].hash
      OR source fingerprint changed
      OR patch file missing
```

UI: amber dot on join row → “Render patch” button.

---

## 5. Import / export

| Format | Direction | v1 priority |
|--------|-----------|-------------|
| `.relay-video/project.json` | native | **required** |
| `.fanedit/` | export/import | **required** |
| `.kdenlive` `playlist2` | import | high |
| `remove-*-ranges.json` | import with kdenlive | high |
| EDL / mpv concat | export for debug | optional |

### Kdenlive import

1. Parse `playlist2` `chain0` entries → spans.
2. Parse `remove-*-ranges.json` → infer `join_after` (`join_fade: false` → hard cut).
3. Probe `chain0` resource path; warn if missing.

---

## 6. Subtitles in the plugin

- Load **source** SRT with project.
- On span/gap change, **recompute** remapped cues (same algorithm as FanEdits `build_shifted_srt`).
- Overlay on video surface during preview.
- Suppress during `VideoPatch` intervals (fade/dip).

No burned-in subs in virtual playback.

---

## 7. Comparison to Kdenlive

| Kdenlive | FanEdit plugin |
|----------|----------------|
| Multi-track tractor | Single span list |
| Arbitrary effects | Fixed transition enum |
| Full render export | Patch-only render |
| Scene-per-subtitle blocks | Same *optional* import strategy |
| MLT XML | `project.json` + `timeline.json` |

**When to still use Kdenlive:** complex OST layering, overlays, fine frame trims with handles. Finish there → import → finalize in relay-video.

---

## 8. Plugin integration surfaces

| Host | Integration |
|------|-------------|
| **relay-video-desktop** | Built-in panel (Phase 1) |
| **relay-client-desktop** | “Edit in relay-video” spawns app with project path (Phase 3) |
| **CLI** | `relay-video compile project.json` (headless finalize) |

---

## 8. Save and preview

**Save is a transaction:** compile → render all stale patches → optional Kdenlive/Melt export → write JSON + `render.lock`. User cannot persist a project that references missing patches.

**Preview:** transitions that need patches **cannot play** until rendered (stale gate). Hard cuts preview immediately. See [PREVIEW_AND_RENDER.md](./PREVIEW_AND_RENDER.md).

Post-MVP: background auto-render with cancel when user edits again.

---

## 9. ffmpeg patch recipes (v1 examples)

### Audio fade join

```bash
# Pseudo: tail of span A + head of span B with acrossfade
ffmpeg -i source.mkv -i source.mkv \
  -filter_complex "[0:a]atrim=…,asetpts=PTS-STARTPTS[a0]; \
                   [1:a]atrim=…,asetpts=PTS-STARTPTS[a1]; \
                   [a0][a1]acrossfade=d=0.35:c1=tri:c2=tri[out]" \
  -map "[out]" patches/a-0002.mka
```

### Video dip

```bash
# Short black dip — or Melt if matching Kdenlive fades exactly
ffmpeg -f lavfi -i color=c=black:s=1920x1080:d=0.5 -i source.mkv … patches/v-0003.mkv
```

Exact graphs generated by compiler from join metadata.

---

*See [PLAN.md](./PLAN.md) for phase schedule.*
