# Web app — `@clevertree/relay-video-web`

**Status:** v1 theater path started (native-first + WASM Matroska demux → WebCodecs).

## Purpose

Browser playback for Relay `@clevertree/video` / park theater hosts. **Not** a full fan-edit virtual timeline (that remains desktop/`relay-video-core`).

## Stack

- `relay-video-wasm` — Rust Matroska/WebM demux (wasm-pack) → `relay_video_wasm_pkg`
- `@clevertree/relay-video-web` (`apps/web/src/player.js`) — native HTML5 first; escalate to WASM + WebCodecs + canvas/WebAudio
- Capability probe via `VideoDecoder.isConfigSupported` (HEVC/AVC); underrun → compat MP4 ladder in the park host

**Rejected:** ffmpeg.wasm demux/decode for theater (too heavy for 4K masters).

## Milestones

- [x] W1: WASM demux + demo page (H.264 Matroska fixture)
- [x] W2: Native-first escalate from `buildRelayVideoPlayer`
- [ ] W3: Progressive Range demux for multi‑GB masters (v1 loads assembled buffer)
- [ ] W4: Virtual-timeline scheduler (separate; desktop-first)
