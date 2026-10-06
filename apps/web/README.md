# @clevertree/relay-video-web

Native-first Relay video for the browser:

1. Progressive **HTML5 `<video>`** when `canPlayType` looks good (MP4 / WebM).
2. Else **`relay-video-wasm`** demux (Matroska first) → **WebCodecs** → canvas + WebAudio.
3. On WebCodecs reject / underrun → park ladder should advance to H.264 compatibility MP4 (`mediaWeb` / `mediaMobile`).

## Build WASM

```bash
cd apps/web
npm run build:wasm
```

Copies `pkg/` into `relay-web-assets/wasm/relay_video_wasm_pkg/` for CDN publish.

## Tests

```bash
cd apps/web
npm test                                    # spoken errors + codec helpers
cargo test -p relay-video-wasm              # demux fixture open/seek
```

## Local demo (Chrome / Firefox)

```bash
cd apps/web
npm run build:wasm   # once
npm run demo         # http://127.0.0.1:8765/
```

| Check | Expected |
|-------|----------|
| Play MP4 | `engine=native` |
| Play Matroska H.264 | `engine=wasm`, frames on canvas |
| Seek Matroska | jumps ~1.5s |
| HEVC master (optional) | plays only if `VideoDecoder.isConfigSupported`; else recommend compat MP4 |

## MCP browser

Serve the demo, open `http://127.0.0.1:8765/`, click **Play Matroska** / **Play MP4**, snapshot the stages.
