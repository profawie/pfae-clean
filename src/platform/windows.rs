use super::{add, add_children, add_empty, home_dev_caches};
use crate::target::{Kind, Target};
use std::fs;
use std::path::{Path, PathBuf};

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|s| !s.is_empty()).map(PathBuf::from)
}

pub fn targets(home: &Path) -> Vec<Target> {
    let mut v = Vec::new();
    let local = env_dir("LOCALAPPDATA").unwrap_or_else(|| home.join(r"AppData\Local"));
    let roaming = env_dir("APPDATA").unwrap_or_else(|| home.join(r"AppData\Roaming"));

    user_caches(&mut v, &local, &roaming);
    dev_caches(&mut v, home, &local);
    docker_desktop(&mut v, &local);
    system_caches(&mut v);
    v
}

/// Temp files, crash dumps, shader caches, browser and Electron app caches.
fn user_caches(v: &mut Vec<Target>, local: &Path, roaming: &Path) {
    // Emptied, not removed: programs expect %TEMP% to exist. Files that are
    // in use are skipped and reported.
    add_empty(v, local.join("Temp"), "User temp files (%TEMP%)", Kind::App, false);
    if let Some(t) = env_dir("TEMP") {
        let same = |a: &Path, b: &Path| fs::canonicalize(a).ok().is_some_and(|a| fs::canonicalize(b).is_ok_and(|b| a == b));
        if !same(&t, &local.join("Temp")) {
            add_empty(v, t, "User temp files (%TEMP%)", Kind::App, false);
        }
    }
    add_empty(v, local.join(r"Microsoft\Windows\INetCache"), "Internet cache (INetCache)", Kind::App, false);
    add_empty(v, local.join(r"Microsoft\Windows\WER"), "Windows error reports (yours)", Kind::App, false);
    add(v, local.join("CrashDumps"), "Crash dumps", Kind::App, false);

    // GPU shader caches: rebuilt on demand (first launch of a game/app is slower).
    add(v, local.join("D3DSCache"), "DirectX shader cache", Kind::App, false);
    add_empty(v, local.join(r"NVIDIA\DXCache"), "NVIDIA DirectX shader cache", Kind::App, false);
    add_empty(v, local.join(r"NVIDIA\GLCache"), "NVIDIA OpenGL shader cache", Kind::App, false);
    add_empty(v, local.join(r"AMD\DxCache"), "AMD DirectX shader cache", Kind::App, false);
    add_empty(v, local.join(r"AMD\GLCache"), "AMD OpenGL shader cache", Kind::App, false);
    add_empty(v, local.join(r"Intel\ShaderCache"), "Intel shader cache", Kind::App, false);

    // Browsers.
    chromium(v, &local.join(r"Google\Chrome\User Data"), "Chrome");
    chromium(v, &local.join(r"Microsoft\Edge\User Data"), "Edge");
    chromium(v, &local.join(r"BraveSoftware\Brave-Browser\User Data"), "Brave");
    chromium(v, &roaming.join(r"Opera Software\Opera Stable"), "Opera");
    if let Ok(rd) = fs::read_dir(local.join(r"Mozilla\Firefox\Profiles")) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            add(v, e.path().join("cache2"), &format!("Firefox cache ({name})"), Kind::App, false);
        }
    }

    // Electron apps (VS Code, Slack, Discord, Postman...) keep a Chromium
    // cache in %APPDATA%\<app>.
    if let Ok(rd) = fs::read_dir(roaming) {
        for e in rd.flatten() {
            if !e.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let dir = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            let (app, kind) = match name.as_str() {
                "Code" => ("VS Code", Kind::Dev),
                "Cursor" | "Windsurf" | "Postman" | "bruno" | "GitHub Desktop" | "GitKraken" => (name.as_str(), Kind::Dev),
                _ => (name.as_str(), Kind::App),
            };
            for sub in ["Cache", "Code Cache", "CachedData", "CachedExtensionVSIXs"] {
                add(v, dir.join(sub), &format!("{app}: {sub}"), kind, false);
            }
        }
    }
}

/// Chromium-based browser: per profile, its HTTP, code and GPU caches.
fn chromium(v: &mut Vec<Target>, user_data: &Path, browser: &str) {
    let Ok(rd) = fs::read_dir(user_data) else { return };
    let mut profiles: Vec<(String, PathBuf)> = rd
        .flatten()
        .filter(|e| e.path().join("Preferences").is_file())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .collect();
    // Opera keeps its single profile in the User Data folder itself.
    if user_data.join("Preferences").is_file() {
        profiles.push(("profile".into(), user_data.to_path_buf()));
    }
    for (name, p) in profiles {
        add(v, p.join("Cache"), &format!("{browser} cache ({name})"), Kind::App, false);
        add(v, p.join("Code Cache"), &format!("{browser} code cache ({name})"), Kind::App, false);
        add(v, p.join("GPUCache"), &format!("{browser} GPU cache ({name})"), Kind::App, false);
        add(v, p.join(r"Service Worker\CacheStorage"), &format!("{browser} service worker cache ({name})"), Kind::App, false);
    }
}

/// Package manager and build tool caches. All can be downloaded or rebuilt.
fn dev_caches(v: &mut Vec<Target>, home: &Path, local: &Path) {
    let list: &[(&str, &str)] = &[
        ("npm-cache", "npm cache"),
        (r"pnpm\store", "pnpm store"),
        ("pnpm-cache", "pnpm metadata cache"),
        (r"Yarn\Cache", "Yarn cache"),
        (r"Yarn\Berry\cache", "Yarn berry cache"),
        (r"NuGet\v3-cache", "NuGet HTTP cache"),
        (r"NuGet\Cache", "NuGet legacy cache"),
        (r"NuGet\plugins-cache", "NuGet plugins cache"),
        (r"pip\Cache", "pip cache"),
        (r"uv\cache", "uv cache"),
        (r"pypoetry\Cache", "Poetry cache"),
        ("go-build", "Go build cache"),
        ("ms-playwright", "Playwright browsers"),
        (r"Cypress\Cache", "Cypress binaries"),
        (r"electron\Cache", "Electron downloads"),
        (r"electron-builder\Cache", "electron-builder cache"),
        (r"node-gyp\Cache", "node-gyp headers"),
        ("deno", "Deno cache"),
        (r"Pub\Cache", "Dart/Flutter pub cache"),
        ("Composer", "Composer cache"),
        (r"vcpkg\archives", "vcpkg binary cache"),
        (r"Microsoft\TypeScript", "TypeScript cache"),
    ];
    for (rel, label) in list {
        add(v, local.join(rel), label, Kind::Dev, false);
    }

    home_dev_caches(home, v);
    if let Some(cargo) = env_dir("CARGO_HOME").filter(|c| *c != home.join(".cargo")) {
        add(v, cargo.join(r"registry\cache"), "Cargo registry cache (.crate files)", Kind::Dev, false);
        add(v, cargo.join(r"registry\src"), "Cargo registry sources (extracted)", Kind::Dev, false);
        add(v, cargo.join(r"git\checkouts"), "Cargo git checkouts", Kind::Dev, false);
    }
    let gopath = env_dir("GOPATH").unwrap_or_else(|| home.join("go"));
    add(v, gopath.join(r"pkg\mod"), "Go module cache", Kind::Dev, false);
    add(v, home.join(r"scoop\cache"), "Scoop download cache", Kind::Dev, false);
    // Cross-platform tools that use ~/.cache on Windows too (Hugging Face, pre-commit...).
    add_children(v, &home.join(".cache"), Kind::Dev, false, "~/.cache: ");

    jetbrains(v, &local.join("JetBrains"));
}

/// JetBrains IDEs keep caches and indexes in %LOCALAPPDATA%\JetBrains\<IDE><version>.
/// Folders of IDE versions you no longer run are often the biggest win.
fn jetbrains(v: &mut Vec<Target>, dir: &Path) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut ides: Vec<(String, String, PathBuf)> = Vec::new(); // (product, version, path)
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(i) = name.find(|c: char| c.is_ascii_digit()) else { continue };
        if i == 0 || !e.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        ides.push((name[..i].to_string(), name[i..].to_string(), e.path()));
    }
    for (product, version, path) in &ides {
        let newest = ides.iter().filter(|(p, ..)| p == product).map(|(_, ver, _)| version_key(ver)).max();
        let old = newest.is_some_and(|n| n > version_key(version));
        let label = if old {
            format!("JetBrains {product} {version}: old version, whole folder")
        } else {
            format!("JetBrains {product} {version}: caches (rebuilt on start)")
        };
        if old {
            add(v, path.clone(), &label, Kind::Dev, false);
        } else {
            add(v, path.join("caches"), &label, Kind::Dev, false);
            add(v, path.join("index"), &format!("JetBrains {product} {version}: indexes (rebuilt on start)"), Kind::Dev, false);
        }
    }
}

/// "2026.2" -> [2026, 2] for comparing versions.
fn version_key(v: &str) -> Vec<u32> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// Docker Desktop's own log folder. Images, containers and build cache are
/// offered through the docker CLI (see docker.rs); the virtual disk file
/// itself is never offered because it holds all Docker data, volumes too.
fn docker_desktop(v: &mut Vec<Target>, local: &Path) {
    add_empty(v, local.join(r"Docker\log"), "Docker Desktop logs", Kind::Docker, false);
}

/// System-wide: needs an elevated (Administrator) terminal.
fn system_caches(v: &mut Vec<Target>) {
    let windir = env_dir("WINDIR").or_else(|| env_dir("SystemRoot")).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let programdata = env_dir("ProgramData").unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));

    add_empty(v, windir.join("Temp"), "Windows temp files", Kind::System, true);
    add_empty(v, windir.join(r"SoftwareDistribution\Download"), "Windows Update downloads", Kind::System, true);
    add_empty(v, windir.join(r"SoftwareDistribution\DeliveryOptimization"), "Delivery Optimization cache", Kind::System, true);
    add_empty(
        v,
        windir.join(r"ServiceProfiles\NetworkService\AppData\Local\Microsoft\Windows\DeliveryOptimization\Cache"),
        "Delivery Optimization cache",
        Kind::System,
        true,
    );
    add_empty(v, programdata.join(r"Microsoft\Windows\WER\ReportArchive"), "Windows error reports (archived)", Kind::System, true);
    add_empty(v, programdata.join(r"Microsoft\Windows\WER\ReportQueue"), "Windows error reports (queued)", Kind::System, true);
    add_empty(v, windir.join("Minidump"), "Crash minidumps", Kind::System, true);
    add(v, windir.join("MEMORY.DMP"), "Crash memory dump (MEMORY.DMP)", Kind::System, true);
    add_empty(v, windir.join("LiveKernelReports"), "Live kernel reports (dumps)", Kind::System, true);
    add_empty(v, windir.join("Prefetch"), "Prefetch (Windows rebuilds it; small gain, slower first app starts)", Kind::System, true);
}

pub fn skip_dirs(home: &Path) -> Vec<PathBuf> {
    let gopath = env_dir("GOPATH").unwrap_or_else(|| home.join("go"));
    vec![home.join("AppData"), home.join("scoop"), gopath.join("pkg")]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jetbrains_marks_old_versions() {
        let d = std::env::temp_dir().join(format!("pfae-jb-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        for name in ["WebStorm2025.3", "WebStorm2026.2", "WebStorm2026.10", "DataGrip2026.1", "Daemon"] {
            fs::create_dir_all(d.join(name).join("caches")).unwrap();
        }
        let mut v = Vec::new();
        jetbrains(&mut v, &d);
        let mut labels: Vec<_> = v.iter().map(|t| t.label.clone()).collect();
        labels.sort();
        assert_eq!(
            labels,
            [
                "JetBrains DataGrip 2026.1: caches (rebuilt on start)",
                "JetBrains WebStorm 2025.3: old version, whole folder",
                "JetBrains WebStorm 2026.10: caches (rebuilt on start)",
                "JetBrains WebStorm 2026.2: old version, whole folder",
            ]
        );
        fs::remove_dir_all(d).unwrap();
    }
}
