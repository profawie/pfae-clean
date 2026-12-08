use super::{add, add_children, home_dev_caches};
use crate::target::{Kind, Target};
use std::path::{Path, PathBuf};

pub fn targets(home: &Path) -> Vec<Target> {
    let mut v = Vec::new();

    let cache = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".cache"));
    add_children(&mut v, &cache, Kind::App, false, "~/.cache: ");
    add(&mut v, home.join(".local/share/pnpm/store"), "pnpm store", Kind::Dev, false);
    home_dev_caches(home, &mut v);

    // System-wide: needs sudo to delete.
    add_children(&mut v, Path::new("/var/cache"), Kind::System, true, "System cache: ");

    v
}

pub fn skip_dirs(home: &Path) -> Vec<PathBuf> {
    vec![home.join(".local/share/Trash"), PathBuf::from("/proc"), PathBuf::from("/sys")]
}
