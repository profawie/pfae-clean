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
            let hint = if e.kind() == io::ErrorKind::PermissionDenied { " (needs sudo/admin?)" } else { "" };
            self.first_error = Some(format!("{}: {e}{hint}", p.display()));
        }
    }
}

/// Refuse obviously dangerous paths even if something upstream goes wrong.
fn too_shallow(p: &Path) -> bool {
    p.components().count() < 3 || crate::sys::home_dir().is_some_and(|h| h == p)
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

fn rm(p: &Path, o: &mut Outcome) {
    let md = match fs::symlink_metadata(p) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return,
        Err(e) => return o.err(p, e),
    };
    if md.is_dir() {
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
        match fs::remove_file(p) {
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
    }
}
