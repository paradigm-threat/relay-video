//! Playback decode performance counters.

use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default)]
pub struct PlaybackPerf {
    pub last_decode_ms: u64,
    pub avg_decode_ms: f64,
    pub decodes: u64,
    pub cache_hits: u64,
    pub decode_errors: u64,
    /// Decodes completed in the last rolling window.
    pub recent_decode_count: u32,
    recent_window_start: Option<Instant>,
}

impl PlaybackPerf {
    pub fn record_cache_hit(&mut self) {
        self.cache_hits += 1;
    }

    pub fn record_decode(&mut self, elapsed: Duration) {
        let ms = elapsed.as_millis() as u64;
        self.last_decode_ms = ms;
        self.decodes += 1;
        if self.avg_decode_ms <= 0.0 {
            self.avg_decode_ms = ms as f64;
        } else {
            self.avg_decode_ms = self.avg_decode_ms * 0.85 + ms as f64 * 0.15;
        }
        let now = Instant::now();
        if self
            .recent_window_start
            .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(1))
        {
            self.recent_window_start = Some(now);
            self.recent_decode_count = 0;
        }
        self.recent_decode_count += 1;
    }

    pub fn record_error(&mut self) {
        self.decode_errors += 1;
    }

    pub fn recent_decode_hz(&self) -> f64 {
        let Some(start) = self.recent_window_start else {
            return 0.0;
        };
        let secs = start.elapsed().as_secs_f64();
        if secs < 0.05 {
            // Warmup: not enough wall time yet — report count as approximate 1s rate.
            return self.recent_decode_count as f64;
        }
        self.recent_decode_count as f64 / secs
    }

    pub fn summary(&self) -> String {
        format!(
            "decode last {}ms avg {:.0}ms · {:.0}/s · {} ok · {} skip · {} err",
            self.last_decode_ms,
            self.avg_decode_ms,
            self.recent_decode_hz(),
            self.decodes,
            self.cache_hits,
            self.decode_errors
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn recent_hz_tracks_rate_over_window() {
        let mut perf = PlaybackPerf::default();
        for _ in 0..24 {
            perf.record_decode(Duration::from_micros(100));
        }
        let hz = perf.recent_decode_hz();
        assert!(hz > 20.0, "expected ~24/s, got {hz}");
    }

    #[test]
    fn recent_hz_resets_after_one_second() {
        let mut perf = PlaybackPerf::default();
        perf.record_decode(Duration::from_millis(1));
        thread::sleep(Duration::from_millis(1100));
        perf.record_decode(Duration::from_millis(1));
        assert_eq!(perf.recent_decode_count, 1);
    }
}
