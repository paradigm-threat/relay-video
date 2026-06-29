# Save, render, and preview policy

**Native project first.** Kdenlive / Melt are **export targets**, not the authoring source of truth.

**Invariant:** The saved project on disk is never out of sync with rendered patch files. Playback always uses **baked patches** + source spans — never runtime multi-stream mixing (required for Android).

---

## 1. Project authority

| Artifact | Role |
|----------|------|
| `project.json` | **Canonical** edit state (spans, joins, assets) |
| `timeline.json` | Compiled output map (derived on save) |
| `patches/*` | Baked transitions — **must exist** before save completes |
| `*.kdenlive` / Melt XML | **Export only** — generated when needed, not edited in relay-video |
| `stamps/render.lock` | Recipe hashes + render generation at last successful save |

**Import:** `.kdenlive` / FanEdits JSON → one-time conversion to `project.json`.  
**Export:** menu action or part of save pipeline when user enables “also export Kdenlive”.

---

## 2. Save = render-then-write (blocking)

Save is **not** a quick JSON write. It is a **transaction**:

```
User: Save (or Save As)
  │
  ├─ 1. Compile project → timeline.json + patch recipes + recipe_hashes
  ├─ 2. If export enabled: diff kden/melt recipes → regenerate if stale
  ├─ 3. For each patch where file missing OR recipe_hash ≠ stamps: RENDER (blocking UI)
  ├─ 4. Verify patch files (duration, hash)
  ├─ 5. Write project.json, timeline.json, stamps/render.lock atomically
  └─ 6. Mark project "clean" (no unsaved render debt)
```

If any render **fails**, save aborts — disk state unchanged (or previous `render.lock` still valid).

**Close / Quit** with dirty state:
- Modal: “Transitions not rendered. Save and render / Discard / Cancel”
- Cannot reach a persisted “saved” state without step 3 completing.

### Git pre-commit hook (future, not v1)

Same invariant as save: hook runs compile + verify all `recipe_hash` entries have matching patch files. Document in `scripts/verify-project.sh` when ready — **not wired in v1**.

---

## 3. Edit dirtiness model

| State | Meaning | Playback |
|-------|---------|----------|
| **Clean** | All recipes rendered; matches `render.lock` | Full timeline |
| **Dirty — structural** | Spans cut/reordered; some joins need new recipe | See §4 |
| **Dirty — transition** | Join type/params changed; patch stale | See §4 |
| **Rendering** | Save or background job in flight | See §4 |

`edit_generation: u64` increments on every structural or transition change. Render jobs capture generation at start; if `generation` changed before write, **discard output** (cancel).

---

## 4. Preview when user changes a transition

### Principle

**We do not real-time-render final-quality transitions during playback.**  
The engine plays **one stream at a time** (source or patch file). That is non-negotiable for Android and matches the FanEdits virtual format.

Real-time **multi-stream mixing** (source + crossfade + replacement audio live) is **out of scope**.

### Join classes

| Join | Patch file? | Preview without render |
|------|-------------|------------------------|
| `hard_cut` / `seek_join` | No | **Yes — immediate** (source seek only) |
| `video_fade`, `dip_black`, `audio_fade`, `audio_replace`, `av_crossfade` | **Yes** | **No** until patch exists |

### Recommended approach (MVP): **stale gate**

When any join requires a patch and `recipe_hash` ≠ on-disk patch:

1. **Full-timeline play disabled** (play button greyed; tooltip: “Render transitions to preview”).
2. User may still **scrub source spans** that are not adjacent to a stale join (optional v1.1).
3. **“Render transitions”** (or Save) runs the render queue — blocking modal with progress.
4. When all stale patches done → play enabled → preview matches final output exactly.

This is the option you leaned toward — **we recommend it for MVP**.

### Render job control (performance + quick edits)

```
RenderQueue
  edit_generation: u64
  cancel_token: CancellationToken

on_edit():
  edit_generation++
  cancel_token.cancel()
  cancel_token = new()
  mark joins stale

on_save_or_render_preview():
  jobs = stale_recipes()
  for job in jobs:
    if cancelled(generation): abort
    render libav → patches/ (same code as save)
  if all ok: update stamps, set clean
```

- **Coalesce:** multiple edits while rendering → only latest generation writes files.
- **Priority:** render only **stale** joins, not whole film.
- **Target:** typical join &lt; 2 s video + audio → aim **&lt; 5 s wall** on desktop (720p–1080p); 4K patches may take longer — show per-join ETA.

### Post-MVP nice-to-have: **background auto-render**

After user changes a transition:

- UI stays responsive; **non-blocking** render queue (same cancel/generation rules).
- Play remains disabled until done (or until user hits a **clean** subset — see hybrid below).
- Status: “Rendering 2/5 transitions…” in status bar.

First MVP test: **manual** “Render” / Save only. Auto-render is Phase 2 UI polish.

### Optional desktop-only: **draft preview** (not MVP)

Low-res / short-window libav filter in RAM (360p, 0.5 s) to **approximate** a fade before bake. Risks:

- Looks different from final patch → user distrust.
- Second code path to maintain.
- Still heavy on Android → **desktop-only** if ever built.

**Recommendation:** skip draft preview until MVP proven; stale gate is enough.

### Hybrid playback (optional v1.1)

While transitions stale:

- Play **only** regions of the timeline where all joins in range are satisfied (hard cuts only).
- Stop or mute at first stale join boundary.

More complex UX; defer unless users complain about full-block preview.

### “Preview this join” button

Render **single** stale join → seek playhead to output window → loop 3 s.  
Uses same bake path as save (one patch). Good compromise without full-project render.

---

## 5. Kdenlive / Melt export on save

When user has export enabled (or “export for external QC”):

```
if kdenlive_recipe_hash != stamps.kdenlive_hash:
    generate .kdenlive from project.json (playlist2-equivalent)
if melt_export_enabled && melt_hash stale:
    generate melt XML fragment for patch recipes only
```

Kdenlive export does **not** replace patches — it references source + patch paths for humans who open the project in Kdenlive. Patches are still rendered by relay-video-render first.

---

## 6. Android implications

| Concern | Policy |
|---------|--------|
| Multi-stream decode | **Never** on playback path |
| Preview while editing | Same stale gate; render on device or pre-synced patches from desktop save |
| Save on phone | Same transaction; may be slower — show progress, allow cancel |
| Cancel render | Required — `edit_generation` + cooperative cancel in libav encode loop |

Editing on Android is viable **because** patches are short pre-baked files and playback is stream switching — not because we mix live.

---

## 7. UI copy (MVP)

| State | Play button | Primary action |
|-------|-------------|----------------|
| Clean | Play | Save (fast — verify only) |
| Dirty, hard cuts only | Play | Save (may be instant) |
| Dirty, stale patches | Disabled — “Render transitions to preview” | **Save and render** |
| Rendering | Disabled | **Cancel render** |

---

## 8. Phase mapping

| Phase | Deliverable |
|-------|-------------|
| MVP | Stale gate + blocking save + cancel + generation coalescing |
| MVP test | UI running; change transition → render → play matches bake |
| Post-MVP | Background auto-render after edit |
| Later | `scripts/verify-project.sh` + git pre-commit |
| Optional | Per-join preview loop; hybrid partial play |

---

*Editing model: [FANEDIT_PLUGIN.md](./FANEDIT_PLUGIN.md) · Playback: [ARCHITECTURE.md](./ARCHITECTURE.md)*
