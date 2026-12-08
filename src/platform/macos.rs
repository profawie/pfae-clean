use super::{add, add_children, home_dev_caches};
use crate::target::{Kind, Target};
use std::path::{Path, PathBuf};

pub fn targets(home: &Path) -> Vec<Target> {
    let mut v = Vec::new();

    // Per-user app caches: one entry per app.
    add_children(&mut v, &home.join("Library/Caches"), Kind::App, false, "App cache: ");

    // Xcode / Apple dev tools.
    let dev = home.join("Library/Developer");
    add(&mut v, dev.join("Xcode/DerivedData"), "Xcode DerivedData", Kind::Dev, false);
    add(&mut v, dev.join("Xcode/iOS DeviceSupport"), "Xcode iOS DeviceSupport", Kind::Dev, false);
    add(&mut v, dev.join("Xcode/watchOS DeviceSupport"), "Xcode watchOS DeviceSupport", Kind::Dev, false);
    add(&mut v, dev.join("CoreSimulator/Caches"), "iOS Simulator caches", Kind::Dev, false);
    add(&mut v, home.join("Library/pnpm/store"), "pnpm store", Kind::Dev, false);

    home_dev_caches(home, &mut v);
    // ~/.cache is used by some cross-platform tools on macOS too.
    add_children(&mut v, &home.join(".cache"), Kind::Dev, false, "~/.cache: ");

    // System-wide: needs sudo to delete.
    add_children(&mut v, Path::new("/Library/Caches"), Kind::System, true, "System cache: ");

    v
}

pub fn skip_dirs(home: &Path) -> Vec<PathBuf> {
    vec![home.join("Library"), home.join(".Trash"), PathBuf::from("/System"), PathBuf::from("/Volumes")]
}
