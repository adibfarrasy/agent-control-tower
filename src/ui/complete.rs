#![allow(dead_code)]

use std::path::PathBuf;

pub fn expand_tilde(partial: &str) -> PathBuf {
    if partial == "~" {
        dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
    } else if let Some(rest) = partial.strip_prefix("~/") {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(rest)
    } else {
        PathBuf::from(partial)
    }
}

pub fn is_valid_dir(partial: &str) -> bool {
    expand_tilde(partial).is_dir()
}

pub fn candidates(partial: &str) -> Vec<String> {
    if partial.is_empty() {
        return Vec::new();
    }
    let expanded = expand_tilde(partial);
    let (base, prefix, trailing) = if partial.ends_with('/') {
        (expanded, String::new(), true)
    } else {
        let parent = expanded
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_default();
        let name = expanded
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        (parent, name, false)
    };
    let Ok(read) = std::fs::read_dir(&base) else {
        return Vec::new();
    };
    let entries: Vec<String> = read
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .map(|p| {
            let mut s = p.to_string_lossy().to_string();
            if !s.ends_with('/') {
                s.push('/');
            }
            s
        })
        .collect();
    if trailing {
        return entries;
    }
    ranked(entries, &prefix)
}

fn file_name(s: &str) -> String {
    PathBuf::from(s.trim_end_matches('/'))
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

// Case-insensitive prefix match, but exact-case (sensitive) prefix matches rank
// first; both groups alphabetical.
fn ranked(entries: Vec<String>, prefix: &str) -> Vec<String> {
    let pl = prefix.to_lowercase();
    let mut out: Vec<String> = entries
        .into_iter()
        .filter(|s| file_name(s).to_lowercase().starts_with(&pl))
        .collect();
    out.sort_by(|a, b| {
        let a_exact = file_name(a).starts_with(prefix);
        let b_exact = file_name(b).starts_with(prefix);
        b_exact.cmp(&a_exact).then_with(|| a.cmp(b))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("act-complete-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("alpha")).unwrap();
        std::fs::create_dir_all(dir.join("alpine")).unwrap();
        std::fs::create_dir_all(dir.join("beta")).unwrap();
        std::fs::write(dir.join("file.txt"), "x").unwrap();
        dir
    }

    #[test]
    fn prefix_matches_dirs_only() {
        let dir = fixture("prefix");
        let partial = dir.join("al").to_string_lossy().to_string();
        let got = candidates(&partial);
        assert_eq!(got.len(), 2);
        assert!(got.iter().all(|c| c.ends_with('/')));
        assert!(got.iter().any(|c| c.contains("alpha/")));
        assert!(got.iter().any(|c| c.contains("alpine/")));
        assert!(!got.iter().any(|c| c.contains("file.txt")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ranked_is_case_insensitive_with_exact_first() {
        let entries = vec![
            "/x/Alpha/".to_string(),
            "/x/alpine/".to_string(),
            "/x/alpha/".to_string(),
            "/x/beta/".to_string(),
        ];
        let got = ranked(entries, "al");
        assert_eq!(got.len(), 3);
        assert!(!got.iter().any(|c| c.contains("beta")));
        // Exact-case "al" matches come before the case-insensitive "Alpha".
        assert!(!got[0].contains("Alpha/"));
        assert!(got[0].contains("alpha/") || got[0].contains("alpine/"));
        // Case-insensitive-only match is last.
        assert!(got[2].contains("Alpha/"));
    }

    #[test]
    fn trailing_slash_lists_children() {
        let dir = fixture("slash");
        let partial = dir.to_string_lossy().to_string() + "/";
        let got = candidates(&partial);
        assert!(got.iter().any(|c| c.contains("beta/")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_returns_nothing() {
        assert!(candidates("").is_empty());
    }
}
