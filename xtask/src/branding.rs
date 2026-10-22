//! `cargo xtask branding`: no third-party branding, credits or commercial product names on any
//! product surface (plan.md §2.5).
//!
//! Every file of the repository (tracked and untracked-but-not-ignored, never `target/`,
//! `node_modules/` or `.git/`) is scanned: its path, and its contents (text line by line; binary
//! files through their printable ASCII runs). The patterns are case-insensitive regular
//! expressions, one per line, in `xtask/branding-denylist.txt`. The only files not scanned are
//! that list itself and the internal development-governance files, which are never shipped.

use std::path::Path;

use regex::Regex;

/// The pattern list, relative to the workspace root.
pub const DENYLIST: &str = "xtask/branding-denylist.txt";

/// Files never scanned: the pattern list and the internal governance files (exact paths).
const ALLOWED_FILES: &[&str] = &[DENYLIST, "plan.md", "REGLAS.md", "TAREAS.md", "BITACORA.md", "CLAUDE.md"];
/// Folders never scanned (governance) — path prefixes.
const ALLOWED_PREFIXES: &[&str] = &[".claude/"];
/// Folders skipped wherever they appear: build outputs, dependencies, version control.
const SKIPPED_DIRS: &[&str] = &["target", "node_modules", ".git"];
/// Files larger than this are scanned up to this many bytes.
const MAX_SCAN_BYTES: usize = 256 << 20;
/// Shortest printable run taken from a binary file.
const MIN_BINARY_RUN: usize = 4;

/// One compiled denylist entry.
pub struct Pattern {
    pub source: String,
    re: Regex,
}

/// Parse a denylist: one regular expression per line, `#` comments and blank lines ignored, all
/// matched case-insensitively.
pub fn parse_denylist(text: &str) -> Result<Vec<Pattern>, String> {
    let mut out = Vec::new();
    for (no, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let re = Regex::new(&format!("(?i){line}")).map_err(|e| format!("{DENYLIST}:{}: bad pattern `{line}`: {e}", no + 1))?;
        out.push(Pattern { source: line.to_string(), re });
    }
    if out.is_empty() {
        return Err(format!("{DENYLIST}: no patterns"));
    }
    Ok(out)
}

/// A forbidden token found. `line` 0 means the file's path; `line` and `col` are 1-based
/// otherwise (for binary files `line` is 1 and `col` the byte offset + 1).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Finding {
    pub path: String,
    pub line: usize,
    pub col: usize,
    pub pattern: String,
    pub snippet: String,
}

impl std::fmt::Display for Finding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.line == 0 {
            write!(f, "{}: path name: {} -> {}", self.path, self.pattern, self.snippet)
        } else {
            write!(f, "{}:{}:{}: {} -> {}", self.path, self.line, self.col, self.pattern, self.snippet)
        }
    }
}

/// Whether `rel` (a `/`-separated path relative to the root) is exempt from the scan.
pub fn is_allowed(rel: &str) -> bool {
    ALLOWED_FILES.contains(&rel) || ALLOWED_PREFIXES.iter().any(|p| rel.starts_with(p))
}

fn in_skipped_dir(rel: &str) -> bool {
    rel.split('/').any(|c| SKIPPED_DIRS.contains(&c))
}

/// The files to scan under `root`: from git when `root` is a work tree, else a directory walk.
pub fn list_files(root: &Path) -> Result<Vec<String>, String> {
    let git = std::process::Command::new("git").current_dir(root).args(["ls-files", "-z", "--cached", "--others", "--exclude-standard"]).output();
    let mut files = match git {
        Ok(out) if out.status.success() => {
            String::from_utf8_lossy(&out.stdout).split('\0').filter(|f| !f.is_empty() && root.join(f).is_file()).map(str::to_owned).collect()
        }
        _ => walk(root)?,
    };
    files.retain(|f| !in_skipped_dir(f));
    files.sort();
    files.dedup();
    Ok(files)
}

/// Every file under `root` (relative, `/`-separated), skipping [`SKIPPED_DIRS`].
pub fn walk(root: &Path) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let rd = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for entry in rd.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                if !SKIPPED_DIRS.contains(&name.as_str()) {
                    stack.push(p);
                }
            } else if ft.is_file()
                && let Ok(rel) = p.strip_prefix(root)
            {
                out.push(rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"));
            }
        }
    }
    out.sort();
    Ok(out)
}

/// A short excerpt of `line` around byte range `start..end`, on character boundaries.
fn snippet(line: &str, start: usize, end: usize) -> String {
    const CONTEXT: usize = 40;
    let mut a = start.saturating_sub(CONTEXT);
    while a > 0 && !line.is_char_boundary(a) {
        a -= 1;
    }
    let mut b = end.saturating_add(CONTEXT).min(line.len());
    while b < line.len() && !line.is_char_boundary(b) {
        b += 1;
    }
    line.get(a..b).unwrap_or(line).trim().to_string()
}

/// Matches of every pattern in `text`, as (pattern, byte start, byte end).
fn matches<'a>(patterns: &'a [Pattern], text: &str) -> Vec<(&'a str, usize, usize)> {
    let mut out = Vec::new();
    for p in patterns {
        for m in p.re.find_iter(text) {
            out.push((p.source.as_str(), m.start(), m.end()));
        }
    }
    out
}

/// Printable ASCII runs of at least [`MIN_BINARY_RUN`] bytes, with their byte offsets.
fn printable_runs(bytes: &[u8]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut run = String::new();
    for (i, &b) in bytes.iter().enumerate() {
        if (0x20..0x7F).contains(&b) || b == b'\t' {
            if run.is_empty() {
                start = i;
            }
            run.push(char::from(b));
        } else {
            if run.len() >= MIN_BINARY_RUN {
                out.push((start, std::mem::take(&mut run)));
            }
            run.clear();
        }
    }
    if run.len() >= MIN_BINARY_RUN {
        out.push((start, run));
    }
    out
}

/// Scan the path and contents of each file in `files` (relative to `root`).
pub fn scan(root: &Path, files: &[String], patterns: &[Pattern]) -> Result<Vec<Finding>, String> {
    let mut out = Vec::new();
    for rel in files {
        if is_allowed(rel) || in_skipped_dir(rel) {
            continue;
        }
        for (pattern, s, e) in matches(patterns, rel) {
            out.push(Finding { path: rel.clone(), line: 0, col: s + 1, pattern: pattern.into(), snippet: snippet(rel, s, e) });
        }
        let path = root.join(rel);
        let mut bytes = std::fs::read(&path).map_err(|e| format!("{rel}: {e}"))?;
        bytes.truncate(MAX_SCAN_BYTES);
        match std::str::from_utf8(&bytes) {
            Ok(text) => {
                for (no, line) in text.lines().enumerate() {
                    for (pattern, s, e) in matches(patterns, line) {
                        let col = line.get(..s).map_or(s, |p| p.chars().count()) + 1;
                        out.push(Finding { path: rel.clone(), line: no + 1, col, pattern: pattern.into(), snippet: snippet(line, s, e) });
                    }
                }
            }
            Err(_) => {
                for (offset, run) in printable_runs(&bytes) {
                    for (pattern, s, e) in matches(patterns, &run) {
                        out.push(Finding {
                            path: rel.clone(),
                            line: 1,
                            col: offset + s + 1,
                            pattern: pattern.into(),
                            snippet: format!("(binary) {}", snippet(&run, s, e)),
                        });
                    }
                }
            }
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// `cargo xtask branding`.
pub fn run(root: &Path) -> Result<(), String> {
    let list = std::fs::read_to_string(root.join(DENYLIST)).map_err(|e| format!("{DENYLIST}: {e}"))?;
    let patterns = parse_denylist(&list)?;
    let files = list_files(root)?;
    let findings = scan(root, &files, &patterns)?;
    if findings.is_empty() {
        println!("branding: {} files scanned against {} patterns, no findings", files.len(), patterns.len());
        return Ok(());
    }
    for f in &findings {
        println!("{f}");
    }
    Err(format!("{} branding finding(s): remove or rewrite them (plan.md §2.5)", findings.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A temporary tree removed when dropped.
    struct Tree(PathBuf);

    impl Tree {
        fn new(name: &str) -> Tree {
            let dir = std::env::temp_dir().join(format!("bidcad-xtask-branding-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Tree(dir)
        }
        fn file(&self, rel: &str, bytes: &[u8]) -> &Tree {
            let p = self.0.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, bytes).unwrap();
            self
        }
        fn findings(&self) -> Vec<Finding> {
            // A neutral test token stands in for real brand names.
            let patterns = parse_denylist("# test list\n\nacme[ _-]?widgets\nzorbex\n").unwrap();
            scan(&self.0, &walk(&self.0).unwrap(), &patterns).unwrap()
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_hit_in_a_product_file_fails_with_its_position() {
        let t = Tree::new("readme");
        t.file("README.md", b"# Title\n\nMade with Acme Widgets.\n").file("crates/x/src/lib.rs", b"fn ok() {}\n");
        let f = t.findings();
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!((f[0].path.as_str(), f[0].line, f[0].col), ("README.md", 3, 11));
        assert!(f[0].to_string().starts_with("README.md:3:11: acme[ _-]?widgets -> "), "{}", f[0]);
    }

    #[test]
    fn case_variants_fail() {
        let t = Tree::new("case");
        t.file("a.txt", b"ZORBEX\nZorBex\nacme_widgets\nACME-WIDGETS\n");
        assert_eq!(t.findings().len(), 4);
    }

    #[test]
    fn governance_files_and_the_list_itself_pass() {
        let t = Tree::new("allowed");
        t.file("plan.md", b"zorbex\n")
            .file("REGLAS.md", b"zorbex\n")
            .file("TAREAS.md", b"zorbex\n")
            .file("BITACORA.md", b"zorbex\n")
            .file("CLAUDE.md", b"zorbex\n")
            .file(".claude/agents/a.md", b"zorbex\n")
            .file(".claude/skills/s/SKILL.md", b"zorbex\n")
            .file(DENYLIST, b"zorbex\n");
        assert!(t.findings().is_empty(), "{:?}", t.findings());
        // The same names elsewhere are product files.
        t.file("docs/plan.md", b"zorbex\n").file("LICENSES/notice.txt", b"zorbex\n");
        let paths: Vec<String> = t.findings().into_iter().map(|f| f.path).collect();
        assert_eq!(paths, ["LICENSES/notice.txt", "docs/plan.md"]);
    }

    #[test]
    fn a_hit_in_a_path_name_fails() {
        let t = Tree::new("path");
        t.file("assets/zorbex-logo/icon.txt", b"clean\n").file("crates/acme_widgets.rs", b"clean\n");
        let f = t.findings();
        assert_eq!(f.len(), 2, "{f:?}");
        assert!(f.iter().all(|f| f.line == 0 && f.to_string().contains("path name")));
    }

    #[test]
    fn a_hit_inside_a_binary_asset_fails() {
        let t = Tree::new("binary");
        let mut png = vec![0x89, b'P', b'N', b'G', 0, 0, 0xFF, 0xFE];
        png.extend_from_slice(b"tEXtSoftware\0Zorbex Paint\0");
        png.extend_from_slice(&[0xC3, 0x28, 0, 1, 2]);
        t.file("apps/web/public/icon.png", &png);
        let f = t.findings();
        assert_eq!(f.len(), 1, "{f:?}");
        assert!(f[0].snippet.starts_with("(binary)"), "{}", f[0]);
    }

    #[test]
    fn build_outputs_and_dependencies_are_skipped() {
        let t = Tree::new("skipped");
        t.file("target/debug/zorbex", b"zorbex").file("node_modules/zorbex/index.js", b"zorbex").file(".git/config", b"zorbex");
        assert!(t.findings().is_empty());
    }

    #[test]
    fn the_shipped_denylist_parses() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let text = std::fs::read_to_string(root.join(DENYLIST)).unwrap();
        let patterns = parse_denylist(&text).unwrap();
        assert!(patterns.len() >= 20, "{}", patterns.len());
        assert!(parse_denylist("# only comments\n\n").is_err());
        assert!(parse_denylist("(unclosed\n").is_err());
    }
}
