//! Deleting. Keeps going past errors so one locked file doesn't stop the rest.

use std::fs;
use std::io;
use std::path::Path;

#[derive(Default, Debug, Clone)]
pub struct Outcome {
    pub freed: u64,
    pub failed: u64,
    pub first_error: Option<String>,
}

impl Outcome {
    fn err(&mut self, p: &Path, e: io::Error) {
        self.failed += 1;
        if self.first_error.is_none() {
            let hint = if e.kind() == io::ErrorKind::PermissionDenied {
                if cfg!(windows) { " (in use, or needs admin?)" } else { " (needs sudo?)" }
            } else {
                ""
            };
            self.first_error = Some(format!("{}: {e}{hint}", p.display()));
        }
    }
}

/// Refuse obviously dangerous paths even if something upstream goes wrong:
/// anything with fewer than two named parts (`/`, `/usr`, `C:\`,
/// `C:\Windows`) and the home folder itself.
fn too_shallow(p: &Path) -> bool {
    use std::path::Component;
    let named = p.components().filter(|c| matches!(c, Component::Normal(_))).count();
    named < 2 || crate::sys::home_dir().is_some_and(|h| h == p)
}

/// Delete `path` (file, symlink or directory tree). Symlinks are removed,
/// never followed.
pub fn delete(path: &Path) -> Outcome {
    let mut o = Outcome::default();
    if too_shallow(path) {
        o.err(path, io::Error::other("refusing to delete such a short path"));
        return o;
    }
    rm(path, &mut o);
    o
}

/// Delete everything inside folder `path` but keep the folder itself.
pub fn empty(path: &Path) -> Outcome {
    let mut o = Outcome::default();
    if too_shallow(path) {
        o.err(path, io::Error::other("refusing to empty such a short path"));
        return o;
    }
    match fs::read_dir(path) {
        Ok(rd) => {
            for e in rd {
                match e {
                    Ok(e) => rm(&e.path(), &mut o),
                    Err(e) => o.err(path, e),
                }
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => o.err(path, e),
    }
    o
}

/// Run a cleanup command (e.g. `docker image prune -af`). `bytes` is what
/// the tool estimated it would free; there is no exact number afterwards.
pub fn run(argv: &[String], bytes: u64) -> Outcome {
    let mut o = Outcome::default();
    let Some((prog, args)) = argv.split_first() else { return o };
    match std::process::Command::new(prog).args(args).stdin(std::process::Stdio::null()).output() {
        Ok(out) if out.status.success() => o.freed = bytes,
        Ok(out) => {
            o.failed = 1;
            let msg = String::from_utf8_lossy(&out.stderr);
            let msg = msg.lines().find(|l| !l.trim().is_empty()).unwrap_or("failed");
            o.first_error = Some(format!("{}: {msg}", argv.join(" ")));
        }
        Err(e) => {
            o.failed = 1;
            o.first_error = Some(format!("{}: {e}", argv.join(" ")));
        }
    }
    o
}

/// On Windows a directory symlink or junction (pnpm's node_modules is full
/// of them) must be removed with remove_dir; that removes only the link.
#[cfg(windows)]
fn is_dir_link(md: &fs::Metadata) -> bool {
    use std::os::windows::fs::FileTypeExt;
    md.file_type().is_symlink_dir()
}

#[cfg(not(windows))]
fn is_dir_link(_: &fs::Metadata) -> bool {
    false
}

/// remove_file, and on Windows retry once after clearing the read-only
/// flag (Go module cache, git objects and many installers set it).
fn remove_file(p: &Path, md: &fs::Metadata) -> io::Result<()> {
    match fs::remove_file(p) {
        Err(e) if cfg!(windows) && e.kind() == io::ErrorKind::PermissionDenied && md.permissions().readonly() => {
            let mut perm = md.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            fs::set_permissions(p, perm)?;
            fs::remove_file(p)
        }
        r => r,
    }
}

fn rm(p: &Path, o: &mut Outcome) {
    let md = match fs::symlink_metadata(p) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return,
        Err(e) => return o.err(p, e),
    };
    if is_dir_link(&md) {
        if let Err(e) = fs::remove_dir(p) {
            o.err(p, e);
        }
    } else if md.is_dir() {
        match fs::read_dir(p) {
            Ok(rd) => {
                for e in rd {
                    match e {
                        Ok(e) => rm(&e.path(), o),
                        Err(e) => o.err(p, e),
                    }
                }
            }
            Err(e) => return o.err(p, e),
        }
        if let Err(e) = fs::remove_dir(p) {
            o.err(p, e);
        }
    } else {
        let size = {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                md.blocks() * 512
            }
            #[cfg(not(unix))]
            {
                md.len()
            }
        };
        match remove_file(p, &md) {
            Ok(()) => o.freed += size,
            Err(e) => o.err(p, e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deletes_tree_and_counts() {
        let d = std::env::temp_dir().join(format!("pfae-clean-del-{}", std::process::id()));
        fs::create_dir_all(d.join("a/b")).unwrap();
        fs::write(d.join("a/b/f"), vec![1u8; 8192]).unwrap();
        fs::write(d.join("a/g"), b"x").unwrap();
        let o = delete(&d.join("a"));
        assert_eq!(o.failed, 0, "{:?}", o.first_error);
        assert!(o.freed >= 8192);
        assert!(!d.join("a").exists());
        fs::remove_dir_all(d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_symlinks() {
        let d = std::env::temp_dir().join(format!("pfae-clean-sym-{}", std::process::id()));
        fs::create_dir_all(d.join("keep")).unwrap();
        fs::write(d.join("keep/precious"), b"x").unwrap();
        fs::create_dir_all(d.join("cache")).unwrap();
        std::os::unix::fs::symlink(d.join("keep"), d.join("cache/link")).unwrap();
        let o = delete(&d.join("cache"));
        assert_eq!(o.failed, 0);
        assert!(d.join("keep/precious").exists());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn refuses_short_paths() {
        assert_eq!(delete(Path::new("/")).failed, 1);
        assert_eq!(delete(Path::new("/usr")).failed, 1);
        assert_eq!(empty(Path::new("/tmp")).failed, 1);
        #[cfg(windows)]
        {
            assert_eq!(delete(Path::new(r"C:\")).failed, 1);
            assert_eq!(delete(Path::new(r"C:\Windows")).failed, 1);
            assert_eq!(empty(Path::new(r"C:\Windows")).failed, 1);
        }
    }

    #[test]
    fn empty_keeps_folder() {
        let d = std::env::temp_dir().join(format!("pfae-clean-empty-{}", std::process::id()));
        fs::create_dir_all(d.join("t/sub")).unwrap();
        fs::write(d.join("t/sub/f"), vec![1u8; 4096]).unwrap();
        fs::write(d.join("t/g"), b"x").unwrap();
        let o = empty(&d.join("t"));
        assert_eq!(o.failed, 0, "{:?}", o.first_error);
        assert!(d.join("t").is_dir());
        assert_eq!(fs::read_dir(d.join("t")).unwrap().count(), 0);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn deletes_read_only_files() {
        let d = std::env::temp_dir().join(format!("pfae-clean-ro-{}", std::process::id()));
        fs::create_dir_all(d.join("c")).unwrap();
        let f = d.join("c/ro");
        fs::write(&f, b"x").unwrap();
        let mut p = fs::metadata(&f).unwrap().permissions();
        p.set_readonly(true);
        fs::set_permissions(&f, p).unwrap();
        let o = delete(&d.join("c"));
        assert_eq!(o.failed, 0, "{:?}", o.first_error);
        assert!(!d.join("c").exists());
        fs::remove_dir_all(d).unwrap();
    }

    /// A junction inside a folder is removed, and what it points to is kept.
    #[cfg(windows)]
    #[test]
    fn removes_junctions_without_following() {
        let d = std::env::temp_dir().join(format!("pfae-clean-junc-{}", std::process::id()));
        fs::create_dir_all(d.join("keep")).unwrap();
        fs::write(d.join("keep/precious"), b"x").unwrap();
        fs::create_dir_all(d.join("cache")).unwrap();
        let st = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(d.join("cache").join("link"))
            .arg(d.join("keep"))
            .output()
            .unwrap();
        assert!(st.status.success(), "{}", String::from_utf8_lossy(&st.stderr));
        let o = delete(&d.join("cache"));
        assert_eq!(o.failed, 0, "{:?}", o.first_error);
        assert!(!d.join("cache").exists());
        assert!(d.join("keep/precious").exists());
        fs::remove_dir_all(d).unwrap();
    }
}
