//! Docker: ask the docker CLI what it could reclaim (`docker system df`) and
//! offer the matching prune commands. Volumes are never offered: they hold
//! data (databases etc), not caches.
//!
//! Works the same with Docker Desktop (macOS, Windows) and Docker Engine
//! (Linux). If docker is not installed or its daemon is not running, this
//! adds nothing.

use crate::target::{Action, Kind, Target};
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub fn targets() -> Vec<Target> {
    match run_df() {
        Some(out) => from_df(&out),
        None => Vec::new(),
    }
}

/// `docker system df` output, or None if docker is missing, not running,
/// or does not answer within a few seconds.
fn run_df() -> Option<String> {
    let mut child = Command::new("docker")
        .args(["system", "df", "--format", "{{json .}}"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stdout.read_to_string(&mut s);
        s
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        match child.try_wait().ok()? {
            Some(st) => break st,
            None if Instant::now() > deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    let out = reader.join().ok()?;
    status.success().then_some(out)
}

/// Turn `docker system df --format '{{json .}}'` lines into targets.
fn from_df(out: &str) -> Vec<Target> {
    let mut v = Vec::new();
    for line in out.lines() {
        let (Some(ty), Some(rec)) = (field(line, "Type"), field(line, "Reclaimable")) else { continue };
        let bytes = parse_size(rec.split_whitespace().next().unwrap_or(""));
        if bytes == 0 {
            continue;
        }
        let (label, argv): (&str, &[&str]) = match ty {
            "Images" => ("Docker images not used by any container (pulled again when needed)", &["docker", "image", "prune", "-a", "-f"]),
            "Containers" => ("Docker stopped containers", &["docker", "container", "prune", "-f"]),
            "Build Cache" => ("Docker build cache", &["docker", "builder", "prune", "-a", "-f"]),
            _ => continue, // "Local Volumes": data, never offered
        };
        let argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
        v.push(Target {
            path: PathBuf::from(format!("docker:{ty}")),
            label: label.to_string(),
            kind: Kind::Docker,
            admin: false,
            action: Action::Run { argv, bytes },
        });
    }
    v
}

/// Value of a string field in a flat JSON object, e.g. "Type":"Images".
fn field<'a>(json: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("\"{name}\":\"");
    let start = json.find(&key)? + key.len();
    let len = json[start..].find('"')?;
    Some(&json[start..start + len])
}

/// Docker's sizes ("1.23GB", "512kB", "0B") use powers of 1000.
fn parse_size(s: &str) -> u64 {
    let i = s.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(s.len());
    let Ok(n) = s[..i].parse::<f64>() else { return 0 };
    let mult = match s[i..].to_ascii_uppercase().as_str() {
        "" | "B" => 1.0,
        "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        _ => return 0,
    };
    (n * mult) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        assert_eq!(parse_size("0B"), 0);
        assert_eq!(parse_size("512kB"), 512_000);
        assert_eq!(parse_size("1.5GB"), 1_500_000_000);
        assert_eq!(parse_size("12MB"), 12_000_000);
        assert_eq!(parse_size("junk"), 0);
    }

    #[test]
    fn parses_system_df() {
        let out = r#"{"Active":"2","Reclaimable":"3.2GB (71%)","Size":"4.5GB","TotalCount":"9","Type":"Images"}
{"Active":"1","Reclaimable":"0B (0%)","Size":"20kB","TotalCount":"1","Type":"Containers"}
{"Active":"1","Reclaimable":"800MB (80%)","Size":"1GB","TotalCount":"4","Type":"Local Volumes"}
{"Active":"0","Reclaimable":"1.1GB","Size":"1.1GB","TotalCount":"30","Type":"Build Cache"}"#;
        let t = from_df(out);
        assert_eq!(t.len(), 2, "images + build cache; no empty containers, never volumes");
        assert_eq!(t[0].action, Action::Run { argv: vec!["docker".into(), "image".into(), "prune".into(), "-a".into(), "-f".into()], bytes: 3_200_000_000 });
        assert!(matches!(&t[1].action, Action::Run { argv, bytes: 1_100_000_000 } if argv[1] == "builder"));
        assert!(t.iter().all(|t| t.kind == Kind::Docker && !t.admin));
    }
}
