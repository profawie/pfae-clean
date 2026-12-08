use std::path::{Path, PathBuf};

/// What kind of cache a target is. Used for display and grouping only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// System-wide cache (e.g. /Library/Caches). Usually needs admin to delete.
    System,
    /// Per-user application cache (e.g. ~/Library/Caches/<app>).
    App,
    /// Global developer tool cache (npm, cargo, gradle, Xcode...).
    Dev,
    /// Docker images, containers and build cache, cleaned with the docker CLI.
    Docker,
    /// Build output / dependencies inside a project (node_modules, target/...).
    Project,
}

impl Kind {
    pub fn tag(self) -> &'static str {
        match self {
            Kind::System => "system",
            Kind::App => "app",
            Kind::Dev => "dev",
            Kind::Docker => "docker",
            Kind::Project => "project",
        }
    }
}

/// How a target is cleaned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Delete the path itself (file or whole folder).
    Delete,
    /// Delete everything inside the folder but keep the folder, for places
    /// the OS expects to exist (e.g. C:\Windows\Temp).
    Empty,
    /// Run a command instead of deleting files (e.g. `docker image prune`).
    /// `bytes` is the size the tool says it would reclaim.
    Run { argv: Vec<String>, bytes: u64 },
}

/// Something that can be cleaned.
#[derive(Clone, Debug)]
pub struct Target {
    /// Folder or file to delete. For `Action::Run` it is only used as a
    /// unique key.
    pub path: PathBuf,
    pub label: String,
    pub kind: Kind,
    /// Lives in a system location, so deleting it needs root/admin.
    pub admin: bool,
    pub action: Action,
}

impl Target {
    pub fn new(path: PathBuf, label: impl Into<String>, kind: Kind, admin: bool) -> Self {
        Target { path, label: label.into(), kind, admin, action: Action::Delete }
    }

    /// Where it is, for display: the path (as ~/... under home) or the command.
    pub fn location(&self, home: &Path) -> String {
        match &self.action {
            Action::Run { argv, .. } => argv.join(" "),
            Action::Empty => format!("{}{}*", crate::util::pretty_path(&self.path, home), std::path::MAIN_SEPARATOR),
            Action::Delete => crate::util::pretty_path(&self.path, home),
        }
    }
}

/// A target after its size has been measured.
#[derive(Clone, Debug)]
pub struct Item {
    pub target: Target,
    pub bytes: u64,
    /// Entries inside that could not be read (permission denied etc).
    pub unreadable: u64,
}
