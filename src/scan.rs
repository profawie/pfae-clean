//! Measuring sizes and finding project build/dependency folders.

use crate::target::{Action, Item, Kind, Target};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Bytes on disk taken by a file (allocated blocks where the OS tells us).
fn on_disk(md: &fs::Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        md.blocks() * 512
    }
    #[cfg(not(unix))]
    {
        md.len()
    }
}

/// Total size of `path` (file or dir, symlinks are not followed).
/// Returns (bytes, number of entries that could not be read).
pub fn disk_usage(path: &Path) -> (u64, u64) {
    let mut bytes = 0;
    let mut bad = 0;
    let Ok(md) = fs::symlink_metadata(path) else { return (0, 1) };
    if !md.is_dir() {
        return (on_disk(&md), 0);
    }
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let rd = match fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(_) => {
                bad += 1;
                continue;
            }
        };
        for e in rd {
            let Ok(e) = e else {
                bad += 1;
                continue;
            };
            let Ok(md) = e.metadata() else {
                bad += 1;
                continue;
            };
            if md.is_dir() {
                stack.push(e.path());
            } else {
                bytes += on_disk(&md);
            }
        }
    }
    (bytes, bad)
}

/// Measure all targets in parallel.
pub fn measure(targets: Vec<Target>, mut progress: impl FnMut(usize, usize) + Send) -> Vec<Item> {
    let n = targets.len();
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let out: Mutex<Vec<Option<Item>>> = Mutex::new(vec![None; n]);
    let progress = Mutex::new(&mut progress);
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(16);
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= n {
                    break;
                }
                let (bytes, unreadable) = match &targets[i].action {
                    Action::Run { bytes, .. } => (*bytes, 0),
                    Action::Delete | Action::Empty => disk_usage(&targets[i].path),
                };
                out.lock().unwrap()[i] = Some(Item { target: targets[i].clone(), bytes, unreadable });
                let d = done.fetch_add(1, Ordering::Relaxed) + 1;
                (progress.lock().unwrap())(d, n);
            });
        }
    });
    out.into_inner().unwrap().into_iter().flatten().collect()
}

/// Walk `roots` (not following symlinks, max `depth` levels) looking for
/// project folders that can be regenerated: node_modules, Rust target/, etc.
pub fn find_projects(roots: &[PathBuf], depth: usize, skip: &[PathBuf]) -> Vec<Target> {
    let mut out = Vec::new();
    for root in roots {
        walk(root, depth, skip, &mut out);
    }
    out
}

fn walk(dir: &Path, depth: usize, skip: &[PathBuf], out: &mut Vec<Target>) {
    if depth == 0 || skip.iter().any(|s| s == dir) {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        // file_type() does not follow symlinks.
        let Ok(ft) = e.file_type() else { continue };
        if !ft.is_dir() {
            continue;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        let path = e.path();
        if let Some(what) = classify(dir, &name) {
            let project = dir.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            out.push(Target::new(path, format!("{what} · {project}"), Kind::Project, false));
            continue; // never descend into something we will offer to delete
        }
        if name.starts_with('.') || name == "Library" && cfg!(target_os = "macos") {
            continue;
        }
        walk(&path, depth - 1, skip, out);
    }
}

/// Is `parent/name` a regenerable project folder? Returns a label.
pub fn classify(parent: &Path, name: &str) -> Option<&'static str> {
    let has = |f: &str| parent.join(f).exists();
    // Any file in `parent` ending in one of `exts` (e.g. a .csproj).
    let has_ext = |exts: &[&str]| {
        fs::read_dir(parent).is_ok_and(|rd| {
            rd.flatten().any(|e| {
                let n = e.file_name().to_string_lossy().to_ascii_lowercase();
                exts.iter().any(|x| n.ends_with(x))
            })
        })
    };
    let dotnet = || has_ext(&[".csproj", ".fsproj", ".vbproj"]);
    let gradle = || has("build.gradle") || has("build.gradle.kts") || has("settings.gradle") || has("settings.gradle.kts");
    Some(match name {
        "node_modules" => "node_modules",
        "target" if has("Cargo.toml") => "Rust target/",
        ".gradle" if gradle() => "Gradle .gradle/",
        "build" if gradle() => "Gradle build/",
        "Pods" if has("Podfile") => "CocoaPods Pods/",
        ".dart_tool" if has("pubspec.yaml") => "Dart .dart_tool/",
        "bin" if dotnet() => ".NET bin/",
        "obj" if dotnet() => ".NET obj/",
        ".vs" if has_ext(&[".sln", ".slnx"]) || dotnet() => "Visual Studio .vs/",
        ".next" => "Next.js .next/",
        ".nuxt" => "Nuxt .nuxt/",
        ".svelte-kit" => "SvelteKit .svelte-kit/",
        ".turbo" => "Turborepo .turbo/",
        ".parcel-cache" => "Parcel cache",
        ".angular" => "Angular cache",
        ".pytest_cache" => ".pytest_cache",
        ".mypy_cache" => ".mypy_cache",
        ".ruff_cache" => ".ruff_cache",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pfae-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn finds_projects_and_respects_markers() {
        let root = tmp("scan");
        let app = root.join("code/app");
        fs::create_dir_all(app.join("node_modules/x/node_modules")).unwrap();
        fs::create_dir_all(root.join("code/rs/target/debug")).unwrap();
        fs::write(root.join("code/rs/Cargo.toml"), "").unwrap();
        fs::create_dir_all(root.join("code/notrust/target")).unwrap();
        fs::write(app.join("node_modules/x/a.js"), vec![0u8; 10_000]).unwrap();

        let mut found = find_projects(&[root.clone()], 6, &[]);
        found.sort_by(|a, b| a.path.cmp(&b.path));
        let paths: Vec<_> = found.iter().map(|t| t.path.strip_prefix(&root).unwrap().to_path_buf()).collect();
        assert_eq!(paths, vec![PathBuf::from("code/app/node_modules"), PathBuf::from("code/rs/target")]);

        let (bytes, bad) = disk_usage(&app.join("node_modules"));
        assert!(bytes >= 10_000, "{bytes}");
        assert_eq!(bad, 0);
        fs::remove_dir_all(root).unwrap();
    }
}
