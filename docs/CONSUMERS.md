# Consumer integration (one-way)

`relay-video` is a **standalone repository**. It does not depend on Relay, FanEdits, or any app framework.

Other projects may depend on `relay-video` crates **after** they are published or via path/git submodule — integration is always **consumer pulls relay-video**, never the reverse.

---

## Standalone usage (primary)

```bash
relay-video-desktop /path/to/movie.mkv
relay-video-desktop /path/to/package.fanedit/
relay-video-desktop --edit project.json
```

Develop and debug all playback/edit features here without running Relay.

---

## Future: Relay desktop

When ready, `relay-runtime-desktop` may add:

```toml
relay-video-playback = { git = "https://gitlab.com/clevertree/relay-video.git", branch = "main" }
```

and replace `video_mpv_ipc.rs` with a thin adapter implementing the existing `relay-video-player` prop bridge.

**That work lives in Relay repos**, not here.

---

## Future: FanEdits

FanEdits may call `relay-video-render` CLI or library for patch finalize instead of Python `render_final_mkv.py` — optional.

Format spec remains in FanEdits `docs/FANEDIT-VIRTUAL-PLAYBACK-PLAN.md`.

---

## Future: Android

`relay-video-ffi` cdylib + thin Kotlin shell in a separate app repo or Relay Android — consumes same `VirtualDemuxEngine`.

---

## Versioning

Tag releases `v0.x.y` on GitLab. Consumers pin git tag or crates.io when published.
