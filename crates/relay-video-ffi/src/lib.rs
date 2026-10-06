//! Android JNI / cdylib surface for relay-video demux.
//!
//! Progressive files keep **ExoPlayer** as the default sink. This crate will
//! later expose the same Matroska demux API as `relay-video-wasm` via JNI for
//! virtual spans / shared seek math — not WASM-in-WebView.
//!
//! Capability / recommend-compat UX should match the web theater ladder when
//! MediaCodec rejects a profile/level.

#![allow(dead_code)]

/// Placeholder until JNI bindings land. Returns a stable crate identity string.
pub fn crate_id() -> &'static str {
    "relay-video-ffi"
}

/// Mirror of the web host policy: when HW decode rejects, recommend the
/// park compatibility rung (`mediaWeb` / `mediaMobile`) rather than soft-decode.
pub fn recommend_compat_on_decode_reject() -> bool {
    true
}
