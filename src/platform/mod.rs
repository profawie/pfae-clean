//! Where caches live on each OS. Each OS module exposes `targets(home)`.
//! To add an OS: create a module with `pub fn targets(home: &Path) -> Vec<Target>`
//! and wire it in below.

use crate::target::{Action, Kind, Target};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as os;

#[cfg(all(unix, not(target_os = "macos")))]
mod linux;
#[cfg(all(unix, not(target_os = "macos")))]
use linux as os;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as os;

mod docker;

/// All known cache locations on this OS that exist right now, plus what
/// Docker could prune if its daemon is running.
pub fn targets(home: &Path) -> Vec<Target> {
    let mut v = os::targets(home);
    v.extend(docker::targets());
    let mut seen = HashSet::new();
    v.retain(|t| seen.insert(t.path.clone()));
    v
}

/// Directories the project scanner should never walk into.
pub fn skip_dirs(home: &Path) -> Vec<PathBuf> {
    os::skip_dirs(home)
}

/// Developer caches that sit in dot-folders of the home dir on every OS.
pub(crate) fn home_dev_caches(home: &Path, out: &mut Vec<Target>) {
    let list: &[(&str, &str)] = &[
        (".npm/_cacache", "npm cache"),
        (".cargo/registry/cache", "Cargo registry cache (.crate files)"),
        (".cargo/registry/src", "Cargo registry sources (extracted)"),
        (".cargo/git/checkouts", "Cargo git checkouts"),
        (".gradle/caches", "Gradle caches"),
        (".gradle/wrapper/dists", "Gradle wrapper distributions"),
        (".m2/repository", "Maven local repository"),
        (".pnpm-store", "pnpm store"),
        (".yarn/berry/cache", "Yarn berry cache"),
        (".bun/install/cache", "Bun install cache"),
        (".nuget/packages", "NuGet packages"),
        (".pub-cache", "Dart/Flutter pub cache"),
    ];
    for (rel, label) in list {
        // Join part by part so Windows paths get backslashes throughout.
        let path = rel.split('/').fold(home.to_path_buf(), |p, part| p.join(part));
        add(out, path, label, Kind::Dev, false);
    }
}

/// Add `path` if it exists.
pub(crate) fn add(out: &mut Vec<Target>, path: PathBuf, label: &str, kind: Kind, admin: bool) {
    if fs::symlink_metadata(&path).is_ok() {
        out.push(Target::new(path, label, kind, admin));
    }
}

/// Add folder `path` if it exists, to be emptied but kept (for folders the
/// OS or apps expect to exist, like Temp).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn add_empty(out: &mut Vec<Target>, path: PathBuf, label: &str, kind: Kind, admin: bool) {
    if fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir()) {
        out.push(Target { action: Action::Empty, ..Target::new(path, label, kind, admin) });
    }
}

/// Add every direct child of `dir` as its own target, so the user can pick
/// individual app caches instead of nuking the whole folder.
pub(crate) fn add_children(out: &mut Vec<Target>, dir: &Path, kind: Kind, admin: bool, prefix: &str) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name == ".DS_Store" {
            continue;
        }
        let (label, k) = match known_name(&name) {
            Some((l, dev)) => (l.to_string(), if dev { Kind::Dev } else { kind }),
            None => (format!("{prefix}{name}"), kind),
        };
        out.push(Target::new(e.path(), label, k, admin));
    }
}

/// Friendlier labels for well known cache folder names. Bool = is a dev tool.
fn known_name(name: &str) -> Option<(&'static str, bool)> {
    Some(match name {
        "Homebrew" => ("Homebrew downloads", true),
        "pip" => ("pip cache", true),
        "pypoetry" => ("Poetry cache", true),
        "uv" => ("uv cache", true),
        "go-build" => ("Go build cache", true),
        "Yarn" | "yarn" => ("Yarn cache", true),
        "CocoaPods" => ("CocoaPods cache", true),
        "ms-playwright" => ("Playwright browsers", true),
        "node-gyp" => ("node-gyp headers", true),
        "typescript" => ("TypeScript cache", true),
        "JetBrains" => ("JetBrains IDE caches", true),
        "com.apple.dt.Xcode" => ("Xcode cache", true),
        "org.swift.swiftpm" => ("SwiftPM cache", true),
        "huggingface" => ("Hugging Face models/datasets (big, re-download!)", true),
        "pre-commit" => ("pre-commit hook envs", true),
        "electron" => ("Electron downloads", true),
        "Google" => ("Google apps cache (Chrome etc)", false),
        "Spotify" | "com.spotify.client" => ("Spotify cache", false),
        "apt" => ("APT package cache", false),
        _ => return None,
    })
}
