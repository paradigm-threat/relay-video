//! Human-readable time display (kdenlive-style `HH:MM:SS.sss`).

/// Format seconds as `HH:MM:SS.sss`.
pub fn format_time_sec(sec: f64) -> String {
    let sec = sec.max(0.0);
    let millis = (sec * 1000.0).round() as u64;
    let ms = millis % 1000;
    let total_sec = millis / 1000;
    let s = total_sec % 60;
    let total_min = total_sec / 60;
    let m = total_min % 60;
    let h = total_min / 60;
    format!("{h:02}:{m:02}:{s:02}.{ms:03}")
}

/// Format an inclusive range, e.g. `00:08:12.701–00:17:11.400`.
pub fn format_time_range(start_sec: f64, end_sec: f64) -> String {
    format!(
        "{}–{}",
        format_time_sec(start_sec),
        format_time_sec(end_sec)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_sub_hour() {
        assert_eq!(format_time_sec(492.701), "00:08:12.701");
    }

    #[test]
    fn formats_over_hour() {
        assert_eq!(format_time_sec(7472.288), "02:04:32.288");
    }

    #[test]
    fn range_uses_en_dash() {
        assert_eq!(
            format_time_range(0.0, 492.701),
            "00:00:00.000–00:08:12.701"
        );
    }
}
