use std::path::PathBuf;

/// What kind of cache a target is. Used for display and grouping only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// System-wide cache (e.g. /Library/Caches). Usually needs admin to delete.
    System,
    /// Per-user application cache (e.g. ~/Library/Caches/<app>).
    App,
    /// Global developer tool cache (npm, cargo, gradle, Xcode...).
    Dev,
    /// Build output / dependencies inside a project (node_modules, target/...).
    Project,
}

impl Kind {
    pub fn tag(self) -> &'static str {
        match self {
            Kind::System => "system",
            Kind::App => "app",
            Kind::Dev => "dev",
            Kind::Project => "project",
        }
    }
}

/// Something that can be deleted.
#[derive(Clone, Debug)]
pub struct Target {
    pub path: PathBuf,
    pub label: String,
    pub kind: Kind,
    /// Lives in a system location, so deleting it needs root/admin.
    pub admin: bool,
}

/// A target after its size has been measured.
#[derive(Clone, Debug)]
pub struct Item {
    pub target: Target,
    pub bytes: u64,
    /// Entries inside that could not be read (permission denied etc).
    pub unreadable: u64,
}
