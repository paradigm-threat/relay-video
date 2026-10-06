# Desktop app — Ubuntu-first playback

**Binary:** `relay-video-desktop` (eframe/egui)  
**Status:** Playback via ffmpeg CLI frame extract + virtual timeline scheduler. libav in-process decode optional with `--features libav`.

## Run

```bash
cd relay-video
cargo build -p relay-video-desktop --release
./target/release/relay-video-desktop
./target/release/relay-video-desktop "/path/to/fan-edit/project"
```

Requires `ffmpeg` and `ffprobe` on `PATH`.

## Milestones

### D1 — Plain playback ✅ (CLI decode)
- [x] Open MKV → decode frame to egui texture
- [x] Transport play/pause/seek on timeline

### D2 — Virtual timeline hard cuts ✅
- [x] `SegmentScheduler` maps output time → source seeks
- [x] Expanded timeline includes patch events

### D3 — Patches + libav (in progress)
- [ ] Patch file switch at join boundaries (scheduler wired; test with saved patches)
- [ ] Optional `libav` feature for in-process decode + VA-API
- [ ] Remapped SRT overlay

### D4 — Polish
- [ ] Continuous playback (decode thread, not per-frame CLI)
- [ ] cpal audio output
- [ ] A/B vs Python `render_final_mkv.py`

## Test

Import fan-edits project, open with local source MKV:

```bash
./scripts/import-fanedits.sh ~/dev/fan-edits
./target/release/relay-video-desktop "~/dev/fan-edits/KidFriendly/Spirited Away (2001) - Kid friendly"
```
