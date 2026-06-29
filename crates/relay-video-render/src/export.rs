use relay_video_core::project::Project;
use relay_video_core::timeline::EditTimeline;
use std::path::Path;

/// Minimal Kdenlive/Melt-compatible export stub (playlist2-style segment list).
pub fn write_kdenlive_stub(
    path: &Path,
    project: &Project,
    timeline: &EditTimeline,
) -> std::io::Result<()> {
    let mut out = String::new();
    out.push_str("<?xml version='1.0' encoding='utf-8'?>\n");
    out.push_str("<!-- relay-video export stub — open in Kdenlive for external QC -->\n");
    out.push_str("<mlt version=\"7.33.0\">\n");
    out.push_str(&format!(
        " <chain id=\"chain0\" resource=\"{}\"/>\n",
        xml_escape(&project.source.path)
    ));
    out.push_str(" <playlist id=\"playlist2\">\n");
    for ev in &timeline.events {
        if ev.source_in_sec.is_none() {
            continue;
        }
        let a = ev.source_in_sec.unwrap();
        let b = ev.source_out_sec.unwrap();
        out.push_str(&format!(
            "  <entry producer=\"chain0\" in=\"{}\" out=\"{}\"/>\n",
            sec_to_tc(a),
            sec_to_tc(b)
        ));
    }
    out.push_str(" </playlist>\n");
    out.push_str("</mlt>\n");
    std::fs::write(path, out)
}

fn sec_to_tc(sec: f64) -> String {
    let h = (sec / 3600.0).floor() as u32;
    let m = ((sec % 3600.0) / 60.0).floor() as u32;
    let s = sec % 60.0;
    format!("{h:02}:{m:02}:{s:06.3}")
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
