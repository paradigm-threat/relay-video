# Video consolidation — standalone repo

`relay-video` is an **independent GitLab project** (`clevertree/relay-video`). It owns all native playback, FanEdit timeline logic, and patch rendering.

**This repo has zero Relay dependencies.** Relay and other apps integrate later by depending on published `relay-video` crates (see [CONSUMERS.md](./CONSUMERS.md)).

---

## 1. What lives here

| Crate | Responsibility |
|-------|----------------|
| `relay-video-core` | Timeline, segments, manifest, subtitle remap, probe types |
| `relay-video-playback` | `VirtualDemuxEngine`, `PlaybackEngine`, ffmpeg-next demux/decode |
| `relay-video-render` | Patch encode, `recipe_hash`, libav filter graphs |
| `relay-video-desktop` | **Standalone** egui/winit app — playback + FanEdit panel |
| `relay-video-ffi` | Android JNI (later) |

---

## 2. Reference inventory (sibling projects — not dependencies)

When Relay adopts this library, these files become **thin adapters** only:

### relay-runtime-desktop (external)

| File today | Becomes |
|------------|---------|
| `video_mpv_ipc.rs` | **Removed** — consumers use `relay-video-playback` |
| `video_manager.rs` | Layout + prop bridge only |
| `video_props.rs` | Re-export `relay_video_core::props` or duplicate minimal bridge |
| `media_resolve.rs` | Relay-specific gateway URLs stay in Relay; file paths use `relay-video-core` |

### relay-client-android (external)

| File today | Becomes |
|------------|---------|
| `RelayVideoPlayerView.kt` | JNI → `relay-video-ffi` |

### relay-runtime (external)

| File | Note |
|------|------|
| `video_host.rs` | CleverScript VNode contract — unchanged, no link to this repo |

---

## 3. Decode policy

**Rust libav via `ffmpeg-next` only** — see [DECODE.md](./DECODE.md). No mpv subprocess in this repository.

---

## 4. FanEdits alignment

| FanEdits artifact | relay-video |
|-------------------|-------------|
| `FANEDIT-VIRTUAL-PLAYBACK-PLAN.md` | Format authority (external doc) |
| `playlist2` / `remove-*-ranges.json` | Import paths in desktop app |
| Python render scripts | Optional parallel until `relay-video-render` parity |

---

## 5. Migration timeline (for consumer repos)

| When | What |
|------|------|
| **Now** | Develop standalone `relay-video-desktop` |
| **v0.2** | Virtual playback A/B vs FanEdits reference MKV |
| **Later** | Relay PR: replace mpv with git dep on `relay-video-playback` |

No migration work is tracked in this repo's milestones until standalone app ships.

---

*Architecture: [ARCHITECTURE.md](./ARCHITECTURE.md)*
