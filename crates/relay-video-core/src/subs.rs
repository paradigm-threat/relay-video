use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubtitleCue {
    pub start_sec: f64,
    pub end_sec: f64,
    pub text: String,
}

/// Parse minimal SRT (source timeline).
pub fn parse_srt(source: &str) -> Vec<SubtitleCue> {
    let mut cues = Vec::new();
    for block in source.split("\n\n") {
        let lines: Vec<&str> = block.lines().filter(|l| !l.trim().is_empty()).collect();
        if lines.len() < 2 {
            continue;
        }
        let tc_line = if lines[0].chars().all(|c| c.is_ascii_digit()) && lines.len() >= 3 {
            lines[1]
        } else {
            lines[0]
        };
        let Some((start, end)) = parse_tc_range(tc_line) else {
            continue;
        };
        let text_start = if lines[0] == tc_line { 1 } else { 2 };
        let text = lines[text_start..].join("\n");
        cues.push(SubtitleCue {
            start_sec: start,
            end_sec: end,
            text,
        });
    }
    cues
}

fn parse_tc_range(s: &str) -> Option<(f64, f64)> {
    let (a, b) = s.split_once("-->")?;
    Some((parse_tc(a.trim())?, parse_tc(b.trim())?))
}

fn parse_tc(s: &str) -> Option<f64> {
    let s = s.replace(',', ".");
    let (h, rest) = s.split_once(':')?;
    let (m, sec) = rest.split_once(':')?;
    let h: f64 = h.parse().ok()?;
    let m: f64 = m.parse().ok()?;
    let sec: f64 = sec.parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + sec)
}

/// Remap source-time cues onto output timeline using kept source spans.
pub fn remap_subtitles(cues: &[SubtitleCue], spans: &[(f64, f64)]) -> Vec<SubtitleCue> {
    let mut out = Vec::new();
    let mut out_t = 0.0_f64;
    for &(a, b) in spans {
        let seg_len = b - a;
        for c in cues {
            if c.end_sec <= a || c.start_sec >= b {
                continue;
            }
            let cs = c.start_sec.max(a);
            let ce = c.end_sec.min(b);
            out.push(SubtitleCue {
                start_sec: out_t + (cs - a),
                end_sec: out_t + (ce - a),
                text: c.text.clone(),
            });
        }
        out_t += seg_len;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remap_drops_removed_gap() {
        let cues = vec![SubtitleCue {
            start_sec: 25.0,
            end_sec: 26.0,
            text: "hi".into(),
        }];
        let spans = [(0.0, 10.0), (20.0, 30.0)];
        let out = remap_subtitles(&cues, &spans);
        assert_eq!(out.len(), 1);
        assert!((out[0].start_sec - 15.0).abs() < 0.01);
    }

    #[test]
    fn remap_drops_cue_in_gap() {
        let cues = vec![SubtitleCue {
            start_sec: 15.0,
            end_sec: 16.0,
            text: "gone".into(),
        }];
        let spans = [(0.0, 10.0), (20.0, 30.0)];
        let out = remap_subtitles(&cues, &spans);
        assert!(out.is_empty());
    }
}
