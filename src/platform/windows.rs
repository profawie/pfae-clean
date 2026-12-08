use super::{add, home_dev_caches};
use crate::target::{Kind, Target};
use std::path::{Path, PathBuf};

pub fn targets(home: &Path) -> Vec<Target> {
    let mut v = Vec::new();

    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        add(&mut v, local.join("Temp"), "User temp files", Kind::App, false);
        add(&mut v, local.join("npm-cache"), "npm cache", Kind::Dev, false);
        add(&mut v, local.join("pip/Cache"), "pip cache", Kind::Dev, false);
        add(&mut v, local.join("Yarn/Cache"), "Yarn cache", Kind::Dev, false);
        add(&mut v, local.join("pnpm/store"), "pnpm store", Kind::Dev, false);
        add(&mut v, local.join("go-build"), "Go build cache", Kind::Dev, false);
        add(&mut v, local.join("ms-playwright"), "Playwright browsers", Kind::Dev, false);
        add(&mut v, local.join("Microsoft/Windows/INetCache"), "Internet cache", Kind::App, false);
    }
    home_dev_caches(home, &mut v);

    // System-wide: needs an elevated (Administrator) shell.
    let windir = std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    add(&mut v, windir.join("Temp"), "Windows temp files", Kind::System, true);

    v
}

pub fn skip_dirs(home: &Path) -> Vec<PathBuf> {
    vec![home.join("AppData")]
}
