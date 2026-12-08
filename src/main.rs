mod app;
mod clean;
mod platform;
mod scan;
mod sys;
mod target;
mod ui;
mod util;

use app::App;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::PathBuf;
use util::{ADMIN, human, parse_selection, pretty_path};

const HELP: &str = "\
pfae-clean: find and delete system and developer caches.

USAGE: pfae-clean [OPTIONS]

OPTIONS:
  --dry-run          Show what would be deleted, delete nothing
  --plain            No full-screen UI: numbered list + prompt
  --root <DIR>       Where to look for project folders (node_modules, target/ ...).
                     Can repeat. Default: your home folder
  --no-projects      Skip the project folder scan
  --depth <N>        How deep to look for projects (default 6)
  --min-size <MB>    Hide items smaller than this (default 1)
  -h, --help         Show this help
  -V, --version      Show version

Your own caches never need sudo or admin. To also clean system-wide
caches (e.g. /Library/Caches, C:\\Windows\\Temp), run with sudo on
macOS/Linux or from an Administrator terminal on Windows.";

struct Opts {
    dry_run: bool,
    plain: bool,
    roots: Vec<PathBuf>,
    projects: bool,
    depth: usize,
    min_bytes: u64,
}

fn parse_args() -> Result<Opts, String> {
    let mut o = Opts { dry_run: false, plain: false, roots: vec![], projects: true, depth: 6, min_bytes: 1024 * 1024 };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut val = |name: &str| args.next().ok_or(format!("{name} needs a value"));
        match a.as_str() {
            "--dry-run" | "-n" => o.dry_run = true,
            "--plain" => o.plain = true,
            "--no-projects" => o.projects = false,
            "--root" => o.roots.push(PathBuf::from(val("--root")?)),
            "--depth" => o.depth = val("--depth")?.parse().map_err(|_| "--depth needs a number")?,
            "--min-size" => {
                let mb: f64 = val("--min-size")?.parse().map_err(|_| "--min-size needs a number (MB)")?;
                o.min_bytes = (mb * 1024.0 * 1024.0) as u64;
            }
            "-h" | "--help" => {
                println!("{HELP}");
                std::process::exit(0);
            }
            "-V" | "--version" => {
                println!("pfae-clean {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            _ => return Err(format!("unknown option: {a} (see --help)")),
        }
    }
    Ok(o)
}

fn main() {
    let opts = match parse_args() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
    };
    let Some(home) = sys::home_dir() else {
        eprintln!("error: cannot find your home folder");
        std::process::exit(1);
    };
    if let Err(e) = run(opts, home) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn run(opts: Opts, home: PathBuf) -> io::Result<()> {
    let free_before = sys::free_space(&home);

    eprint!("Looking for caches…");
    let mut targets = platform::targets(&home);
    if opts.projects {
        let roots = if opts.roots.is_empty() { vec![home.clone()] } else { opts.roots.clone() };
        eprint!("\rLooking for project folders in {}…", roots.iter().map(|r| pretty_path(r, &home)).collect::<Vec<_>>().join(", "));
        targets.extend(scan::find_projects(&roots, opts.depth, &platform::skip_dirs(&home)));
    }
    let show = io::stderr().is_terminal();
    let mut items = scan::measure(targets, |d, n| {
        if show && (d % 8 == 0 || d == n) {
            eprint!("\r\x1b[2KMeasuring sizes… {d}/{n}");
        }
    });
    if show {
        eprint!("\r\x1b[2K");
    } else {
        eprintln!();
    }

    items.retain(|i| i.bytes >= opts.min_bytes);
    items.sort_by_key(|i| std::cmp::Reverse(i.bytes));
    if items.is_empty() {
        println!("Nothing worth cleaning found (try --min-size 0).");
        return Ok(());
    }

    let app = App { items, home, dry_run: opts.dry_run, root: sys::is_root(), free_before };
    let tty = io::stdin().is_terminal() && io::stdout().is_terminal();
    let report = if opts.plain || !tty { plain(&app)? } else { ui::run(&app)? };
    if let Some(r) = report {
        println!();
        for l in r.lines() {
            println!("{l}");
        }
    }
    Ok(())
}

/// Non-interactive-screen mode: numbered list, type numbers, confirm.
fn plain(app: &App) -> io::Result<Option<app::Report>> {
    let free = app.free_before.map(human).unwrap_or_else(|| "?".into());
    println!("pfae-clean v{}   Free space: {free}{}", env!("CARGO_PKG_VERSION"), if app.dry_run { "   [DRY RUN]" } else { "" });
    println!();
    for (i, it) in app.items.iter().enumerate() {
        let sudo = if it.target.admin { format!(" [{ADMIN}]") } else { String::new() };
        let plus = if it.unreadable > 0 { "+" } else { " " };
        println!(
            "{:>4}. {:>10}{plus} {:<7} {}{sudo}\n{:>24}{}",
            i + 1,
            human(it.bytes),
            it.target.kind.tag(),
            it.target.label,
            "",
            it.target.location(&app.home)
        );
    }
    println!("\nTotal: {}", human(app.total(0..app.items.len())));

    let stdin = io::stdin();
    let mut line = String::new();
    let picked = loop {
        print!("\nNumbers to delete (e.g. 1 3 5-7, 'all', or Enter to quit): ");
        io::stdout().flush()?;
        line.clear();
        if stdin.lock().read_line(&mut line)? == 0 || line.trim().is_empty() || line.trim() == "q" {
            return Ok(None);
        }
        match parse_selection(&line, app.items.len()) {
            Ok(v) if !v.is_empty() => break v,
            Ok(_) => continue,
            Err(e) => println!("{e}"),
        }
    };

    println!();
    for &i in &picked {
        println!("  {:>3}. {:>10}  {}", i + 1, human(app.items[i].bytes), app.items[i].target.label);
    }
    let admin = app.needs_admin(&picked);
    if admin > 0 {
        println!("\n{admin} item(s) need {ADMIN} and will probably fail.");
    }
    print!(
        "\n{} {} items ({})? This cannot be undone. [y/N] ",
        if app.dry_run { "Simulate deleting" } else { "Permanently delete" },
        picked.len(),
        human(app.total(picked.iter().copied()))
    );
    io::stdout().flush()?;
    line.clear();
    stdin.lock().read_line(&mut line)?;
    if !matches!(line.trim(), "y" | "Y" | "yes") {
        println!("Cancelled, nothing deleted.");
        return Ok(None);
    }
    Ok(Some(app.delete(&picked, |d, n, label| println!("[{}/{n}] {label}", d + 1))))
}
