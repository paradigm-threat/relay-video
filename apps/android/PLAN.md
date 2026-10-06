# Android app — native virtual playback

**Status:** Stub crate `relay-video-ffi` exists. Progressive theater stays on ExoPlayer.

## Purpose

Native Android / Fire TV player sharing demux/seek math via `relay-video-ffi` (JNI). **No browser WASM on device.**

## Playback policy (parity with web)

1. **Default:** ExoPlayer progressive (already broad Matroska/HEVC support).
2. **Later:** JNI demux from `relay-video-ffi` only where needed (virtual spans / shared seek).
3. **Compat UX:** when MediaCodec rejects profile/level, recommend `mediaWeb` / `mediaMobile` H.264 MP4 — same ladder copy as Flashback web (“Full quality needs a capable device — switching to 1080p for compatibility”).

## Stack (planned)

- `relay-video-ffi` cdylib — same demux API as `relay-video-wasm` exports
- `FanEditVirtualPlayerView` — ExoPlayer/MediaCodec segment driver
- Standalone APK first; Relay client integration later

## Milestones

- [x] A0: `crates/relay-video-ffi` stub + recommend-compat policy flag
- [ ] A1: JNI + demux open/seek unit tests
- [ ] A2: ExoPlayer span seeks + patch switches
- [ ] A3: Fire TV leanback UI + D-pad
