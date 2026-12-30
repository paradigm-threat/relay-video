use relay_video_core::import::{import_fanedit_dir, ImportError};
use std::path::{Path, PathBuf};

fn main() {
    let mut args = std::env::args().skip(1);
    let mut write = false;
    let mut root: Option<PathBuf> = None;
    let mut single: Option<PathBuf> = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--write" => write = true,
            "--fanedits-root" => {
                root = args.next().map(PathBuf::from);
            }
            "--project-dir" => {
                single = args.next().map(PathBuf::from);
            }
            "-h" | "--help" => {
                print_help();
                return;
            }
            other if other.starts_with('-') => {
                eprintln!("unknown flag: {other}");
                std::process::exit(2);
            }
            other => {
                single = Some(PathBuf::from(other));
            }
        }
    }

    let mut ok = 0usize;
    let mut fail = 0usize;

    if let Some(dir) = single {
        match import_one(&dir, write) {
            Ok(()) => ok += 1,
            Err(e) => {
                eprintln!("FAIL {}: {e}", dir.display());
                fail += 1;
            }
        }
    } else {
        let root = root.unwrap_or_else(|| PathBuf::from("/home/ari/Videos/FanEdits"));
        for dir in discover_project_dirs(&root) {
            match import_one(&dir, write) {
                Ok(()) => ok += 1,
                Err(e) => {
                    eprintln!("SKIP {}: {e}", dir.display());
                    fail += 1;
                }
            }
        }
    }

    eprintln!("import done: ok={ok} skip/fail={fail}");
    if fail > 0 && ok == 0 {
        std::process::exit(1);
    }
}

fn import_one(dir: &Path, write: bool) -> Result<(), ImportError> {
    let (project, report) = import_fanedit_dir(dir, write)?;
    println!(
        "{} spans={} source_exists={} subs={:?}{}",
        dir.display(),
        report.spans,
        report.source_exists,
        report.subtitles,
        if report.written { " [written]" } else { "" }
    );
    let _ = project;
    Ok(())
}

fn discover_project_dirs(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return out;
    };
    for cat in entries.flatten() {
        if !cat.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let Ok(sub) = std::fs::read_dir(cat.path()) else {
            continue;
        };
        for proj in sub.flatten() {
            if proj.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                out.push(proj.path());
            }
        }
    }
    out.sort();
    out
}

fn print_help() {
    eprintln!(
        "relay-video-import — convert FanEdits .kdenlive → project.json\n\
         \n\
         Usage:\n\
           relay-video-import --write --fanedits-root ~/Videos/FanEdits\n\
           relay-video-import --write --project-dir \".../Spirited Away...\"\n\
           relay-video-import \".../project dir\"  # dry-run\n"
    );
}
