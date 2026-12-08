use std::path::Path;

pub fn human(bytes: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{bytes} B") } else { format!("{v:.1} {}", U[i]) }
}

/// Word for "run elevated" on this OS, used in `[sudo]` / `[admin]` marks.
pub const ADMIN: &str = if cfg!(windows) { "admin" } else { "sudo" };

/// Show paths under home as ~/... (~\... on Windows)
pub fn pretty_path(p: &Path, home: &Path) -> String {
    match p.strip_prefix(home) {
        Ok(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        Err(_) => p.display().to_string(),
    }
}

/// Parse "1 3 5-7,9" or "all" into 0-based indices (sorted, unique).
pub fn parse_selection(s: &str, max: usize) -> Result<Vec<usize>, String> {
    let s = s.trim();
    if s.eq_ignore_ascii_case("all") || s == "*" {
        return Ok((0..max).collect());
    }
    let mut out = Vec::new();
    for part in s.split(|c: char| c == ',' || c.is_whitespace()).filter(|p| !p.is_empty()) {
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => (a, b),
            None => (part, part),
        };
        let a: usize = a.trim().parse().map_err(|_| format!("not a number: {part}"))?;
        let b: usize = b.trim().parse().map_err(|_| format!("not a number: {part}"))?;
        if a == 0 || b == 0 || a > max || b > max || a > b {
            return Err(format!("out of range: {part} (1-{max})"));
        }
        out.extend(a - 1..b);
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection() {
        assert_eq!(parse_selection("1 3 5-7,9", 10).unwrap(), vec![0, 2, 4, 5, 6, 8]);
        assert_eq!(parse_selection("all", 3).unwrap(), vec![0, 1, 2]);
        assert_eq!(parse_selection("2 2 1-2", 3).unwrap(), vec![0, 1]);
        assert_eq!(parse_selection("", 3).unwrap(), Vec::<usize>::new());
        assert!(parse_selection("0", 3).is_err());
        assert!(parse_selection("4", 3).is_err());
        assert!(parse_selection("3-1", 3).is_err());
        assert!(parse_selection("x", 3).is_err());
    }

    #[test]
    fn sizes() {
        assert_eq!(human(512), "512 B");
        assert_eq!(human(1536), "1.5 KB");
        assert_eq!(human(3 * 1024 * 1024 * 1024), "3.0 GB");
    }
}
