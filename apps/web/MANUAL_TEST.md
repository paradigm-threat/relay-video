# Manual test — Chrome & Firefox

Serve the demo, then run each row:

```bash
cd ~/dev/relay/relay-video/apps/web
npm run build:wasm   # once
npm run demo         # http://127.0.0.1:8765/
```

| Check | Chrome | Firefox |
|-------|--------|---------|
| Progressive `.mp4` H.264 | Log `engine=native` | Native |
| Matroska + H.264 fixture | Log `engine=wasm`, time advances, `mkv ended` | Same |
| Seek via **Seek 1.5s** | Meta jumps near 1.5s | Same |
| HEVC master (optional) | Plays only if `VideoDecoder.isConfigSupported`; else recommend compat MP4 | Often no HEVC → compat |
| Fallback / underrun | Theater ladder switches to 1080p URL | Same |

Agent verification (2026-10-06): Chrome DevTools — MP4 `engine=native`; Matroska `engine=wasm`, `t≈2.92/3.02`, `mkv ended`.

## Automated

```bash
cd apps/web && npm test
cargo test -p relay-video-wasm
```

Failures should surface **spoken** `userMessage` strings (no Chrome extension / “MKV plugin” wording).
