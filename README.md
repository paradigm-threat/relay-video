# relay-video

Standalone **Rust** video player and FanEdit editor — virtual timeline playback over source rips + pre-rendered transition patches. No Relay framework dependency.

**GitLab:** `git@gitlab.com:clevertree/relay-video.git`  
**Status:** MVP — `relay-video-desktop` app, save transaction, stale gate, patch bake via **ffmpeg CLI** (`--features libav` for in-process encode when dev libs installed).

## Run

```bash
cargo build -p relay-video-desktop --release
./target/release/relay-video-desktop
```

## Tests

Full workspace (unit + integration e2e with lavfi noise source):

```bash
./scripts/run-tests.sh
# or
cargo test --workspace
```

Hardware readiness (prints JSON report when run with `--nocapture`):

```bash
cargo test -p relay-video-integration-tests hardware_readiness_report -- --nocapture
```

Verify a saved project directory (patches match `stamps/render.lock`):

```bash
./scripts/verify-project.sh /path/to/project
```

Integration tests require `ffmpeg` and `ffprobe` on `PATH`. They skip gracefully if missing. Patch rendering uses subprocess ffmpeg — **no** `libavcodec-dev` required for tests.

## Logging

Desktop app logs to **stderr** and a log file:

- Default file: `~/.cache/relay-video/logs/relay-video.log`
- Override directory: `RELAY_VIDEO_LOG_DIR=/path/to/dir`
- Verbosity: `RUST_LOG=relay_video_desktop=debug,relay_video_render=debug cargo run -p relay-video-desktop`

Logged events include startup hardware probe, project open/save, patch bake timings (`elapsed_ms`), ffprobe/ffmpeg subprocess duration, and playback gate state.

## Accessibility

The desktop UI uses a **high-contrast dark theme** (WCAG-oriented body text and control chrome). **Text size** controls are in the top toolbar: **A−** / **A+** / **Reset** (85%–250%, saved to `~/.cache/relay-video/ui.json`). Shortcuts: **Ctrl+=** / **Ctrl+-** / **Ctrl+0** (Cmd on macOS).

## FanEdits import

Convert existing `.kdenlive` timelines to `project.json`:

```bash
./scripts/import-fanedits.sh ~/Videos/FanEdits
# or one project:
cargo run -p relay-video-core --bin relay-video-import -- --write \
  --project-dir "~/Videos/FanEdits/KidFriendly/Spirited Away (2001) - Kid friendly"
```

Open in the editor (imports from `.kdenlive` if `project.json` is missing):

```bash
./target/release/relay-video-desktop "/path/to/fan-edit/project"
```

**File → Recent projects** lists recently opened dirs. **Revert** discards unsaved edits and staging renders (`.relay-video/staging/`, gitignored); patches on disk are untouched until **Save and render** commits.

## What this is

| In scope (v1) | Out of scope (v1) |
|---------------|-------------------|
| Standalone desktop app (Linux → Windows → macOS) | Relay / CleverScript integration |
| Play source + `.fanedit` virtual timeline | Multi-track timelines |
| Cut / reorder / set join transitions | Full NLE |
| Patch-only render queue (ffmpeg libs via Rust) | Subprocess `ffmpeg` CLI in hot path |
| Source-canonical subtitle remap | Runtime multi-stream audio mixing |

## Related projects (optional integration later)

| Project | Relationship |
|---------|----------------|
| [FanEdits](https://gitlab.com/clevertree/fan-edits) | `.fanedit` format, `playlist2`, Python compile scripts |
| [FanEdit virtual playback spec](https://gitlab.com/clevertree/fan-edits/-/blob/main/docs/FANEDIT-VIRTUAL-PLAYBACK-PLAN.md) | Package format authority |
| Relay clients (separate checkouts) | May depend on **released** `relay-video` crates later — not vice versa |

## Docs

| Document | Contents |
|----------|----------|
| [docs/PLAN.md](docs/PLAN.md) | Roadmap and milestones |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Native driver, decode stack |
| [docs/DECODE.md](docs/DECODE.md) | **ffmpeg-next**, hwaccel, format matrix |
| [docs/DESKTOP_PROTOTYPE.md](docs/DESKTOP_PROTOTYPE.md) | Ubuntu-first standalone app |
| [docs/FANEDIT_PLUGIN.md](docs/FANEDIT_PLUGIN.md) | Edit model and transitions |
| [docs/FORMATS.md](docs/FORMATS.md) | Containers and codecs |
| [docs/PREVIEW_AND_RENDER.md](docs/PREVIEW_AND_RENDER.md) | Save transaction, stale gate, cancel |

## Build

**System libraries (Ubuntu):**

```bash
sudo apt install clang pkg-config libavcodec-dev libavformat-dev libavutil-dev \
  libswscale-dev libswresample-dev vainfo
```

```bash
git clone git@gitlab.com:clevertree/relay-video.git
cd relay-video
cargo build -p relay-video-desktop --release
cargo test
./target/release/relay-video-desktop
```

With libav (after installing dev packages):

```bash
cargo build -p relay-video-render --features libav
```

## Crate layout

```
crates/
  relay-video-core/       # timeline, manifest, subs remap, probe types, scheduler
  relay-video-playback/   # VirtualDemuxEngine, decode, stale gate
  relay-video-render/     # patch bake, save transaction
apps/
  desktop/                # standalone egui app (Ubuntu-first)
  web/                      # WASM component (planned)
  android/                  # JNI + ExoPlayer (planned)
```

## License

MIT OR Apache-2.0
