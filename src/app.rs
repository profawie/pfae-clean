//! State shared by the TUI and plain modes.

use crate::clean;
use crate::target::{Action, Item, Kind};
use crate::util::human;
use std::path::PathBuf;

pub struct App {
    pub items: Vec<Item>,
    pub home: PathBuf,
    pub dry_run: bool,
    pub root: bool,
    pub free_before: Option<u64>,
}

#[derive(Default, Clone)]
pub struct Report {
    pub deleted: usize,
    pub freed: u64,
    pub failed_items: usize,
    pub errors: Vec<String>,
    pub free_before: Option<u64>,
    pub free_after: Option<u64>,
    pub dry_run: bool,
    /// Something was pruned with the docker CLI.
    pub docker: bool,
}

impl App {
    pub fn total(&self, idx: impl IntoIterator<Item = usize>) -> u64 {
        idx.into_iter().map(|i| self.items[i].bytes).sum()
    }

    pub fn needs_admin(&self, idx: &[usize]) -> usize {
        if self.root { 0 } else { idx.iter().filter(|&&i| self.items[i].target.admin).count() }
    }

    /// Delete the given items. `progress(done, total, current label)` is
    /// called before each one.
    pub fn delete(&self, idx: &[usize], mut progress: impl FnMut(usize, usize, &str)) -> Report {
        let mut r = Report { free_before: self.free_before, dry_run: self.dry_run, ..Default::default() };
        for (n, &i) in idx.iter().enumerate() {
            let it = &self.items[i];
            progress(n, idx.len(), &it.target.label);
            if self.dry_run {
                r.freed += it.bytes;
                r.deleted += 1;
                continue;
            }
            let o = match &it.target.action {
                Action::Delete => clean::delete(&it.target.path),
                Action::Empty => clean::empty(&it.target.path),
                Action::Run { argv, bytes } => clean::run(argv, *bytes),
            };
            if it.target.kind == Kind::Docker && o.failed == 0 {
                r.docker = true;
            }
            r.freed += o.freed;
            if o.failed == 0 {
                r.deleted += 1;
            } else {
                r.failed_items += 1;
                if let Some(e) = o.first_error {
                    r.errors.push(e);
                }
            }
        }
        r.free_after = crate::sys::free_space(&self.home);
        r
    }
}

impl Report {
    pub fn lines(&self) -> Vec<String> {
        let mut v = Vec::new();
        if self.dry_run {
            v.push(format!("DRY RUN: nothing deleted. Would free about {} from {} items.", human(self.freed), self.deleted));
        } else {
            v.push(format!("Deleted {} items, freed {}.", self.deleted, human(self.freed)));
            if self.failed_items > 0 {
                v.push(format!("{} items could not be fully deleted.", self.failed_items));
            }
        }
        let f = |x: Option<u64>| x.map(human).unwrap_or_else(|| "?".into());
        v.push(format!("Free space before: {}", f(self.free_before)));
        v.push(format!("Free space after:  {}", f(self.free_after)));
        if let (Some(a), Some(b)) = (self.free_before, self.free_after) {
            let d = b as i64 - a as i64;
            let sign = if d >= 0 { "+" } else { "-" };
            v.push(format!("Change:            {sign}{}", human(d.unsigned_abs())));
        }
        if !self.dry_run && cfg!(target_os = "macos") && self.freed > 0 {
            v.push("(macOS may take a moment to update free space; Time Machine local snapshots can also hold it.)".into());
        }
        if self.docker && !cfg!(target_os = "linux") {
            v.push("(Docker Desktop keeps images in a virtual disk file that may not shrink right away,".into());
            v.push(" so free space can go up by less than Docker reported.)".into());
        }
        for e in self.errors.iter().take(5) {
            v.push(format!("  ! {e}"));
        }
        if self.errors.len() > 5 {
            v.push(format!("  ... and {} more errors", self.errors.len() - 5));
        }
        v
    }
}
