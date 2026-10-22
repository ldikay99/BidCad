//! `cargo xtask assets`: every non-code file of the product (fonts, images, icons, data files)
//! is listed in `docs/assets.md` with its origin (plan.md §10.6).
//!
//! Scanned: the files under `crates/`, `apps/`, `packages/` and `xtask/`. Source code,
//! configuration, documentation and test fixtures (anything under a `tests/`, `fixtures/`,
//! `testdata/`, `snapshots/` or `proptest-regressions/` folder) need no entry. Every other file
//! must appear as `` `path` `` in the first column of the table in `docs/assets.md`, with an
//! origin of `original`, `OFL`, `CC0` or `permissive`; every listed path must exist.

use std::path::Path;

/// The asset register, relative to the workspace root.
pub const REGISTER: &str = "docs/assets.md";
/// Folders whose files are checked.
const SCOPES: &[&str] = &["crates/", "apps/", "packages/", "xtask/"];
/// Extensions of source code, configuration and documentation.
const CODE_EXT: &[&str] = &[
    "rs", "ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs", "css", "scss", "html", "wgsl", "glsl", "sql", "sh", "py", "toml", "json", "jsonc",
    "yaml", "yml", "lock", "md",
];
/// File names that are configuration whatever their extension.
const CONFIG_NAMES: &[&str] = &[".gitignore", ".gitattributes", ".editorconfig", ".npmrc", ".nvmrc", "branding-denylist.txt"];
/// Folders holding test fixtures.
const FIXTURE_DIRS: &[&str] = &["tests", "fixtures", "testdata", "snapshots", "proptest-regressions"];
/// Accepted values of the origin column.
const ORIGINS: &[&str] = &["original", "ofl", "cc0", "permissive"];

/// Whether `rel` (relative, `/`-separated) is a product asset that needs a register entry.
pub fn is_asset(rel: &str) -> bool {
    if !SCOPES.iter().any(|s| rel.starts_with(s)) {
        return false;
    }
    let mut parts: Vec<&str> = rel.split('/').collect();
    let name = parts.pop().unwrap_or_default();
    if parts.iter().any(|p| FIXTURE_DIRS.contains(p)) || CONFIG_NAMES.contains(&name) {
        return false;
    }
    let ext = Path::new(name).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
    !CODE_EXT.contains(&ext.as_str())
}

/// One row of the register: (path, origin).
fn rows(register: &str) -> Vec<(String, String)> {
    register
        .lines()
        .filter_map(|l| {
            let cells: Vec<&str> = l.trim().strip_prefix('|')?.split('|').map(str::trim).collect();
            let path = cells.first()?.strip_prefix('`')?.strip_suffix('`')?;
            Some((path.to_string(), cells.get(2).copied().unwrap_or_default().to_string()))
        })
        .collect()
}

/// Problems: assets without an entry, entries whose file is gone, entries with an unknown origin.
pub fn check(files: &[String], register: &str, exists: impl Fn(&str) -> bool) -> Vec<String> {
    let rows = rows(register);
    let mut out = Vec::new();
    for f in files.iter().filter(|f| is_asset(f)) {
        if !rows.iter().any(|(p, _)| p == f) {
            out.push(format!("{f}: not listed in {REGISTER}"));
        }
    }
    for (path, origin) in &rows {
        if !exists(path) {
            out.push(format!("{REGISTER}: `{path}` is listed but does not exist"));
        }
        if !ORIGINS.contains(&origin.to_ascii_lowercase().as_str()) {
            out.push(format!("{REGISTER}: `{path}` has origin `{origin}`; use one of {}", ORIGINS.join(", ")));
        }
    }
    out
}

/// `cargo xtask assets`.
pub fn run(root: &Path) -> Result<(), String> {
    let files = crate::branding::list_files(root)?;
    let register = std::fs::read_to_string(root.join(REGISTER)).map_err(|e| format!("{REGISTER}: {e}"))?;
    let problems = check(&files, &register, |p| root.join(p).is_file());
    if problems.is_empty() {
        println!("assets: {} asset file(s), all listed in {REGISTER}", files.iter().filter(|f| is_asset(f)).count());
        return Ok(());
    }
    for p in &problems {
        println!("  {p}");
    }
    Err(format!("{} asset problem(s)", problems.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "| path | kind | origin | author or source | licence | date added | notes |\n|---|---|---|---|---|---|---|\n";

    #[test]
    fn code_config_docs_and_fixtures_need_no_entry() {
        for f in [
            "crates/x/src/lib.rs",
            "crates/x/Cargo.toml",
            "apps/web/src/main.tsx",
            "apps/web/package.json",
            "crates/render-gpu/src/shader.wgsl",
            "crates/io/tests/data/door.txt",
            "crates/engine/src/snapshots/a.snap",
            "packages/ui-kit/README.md",
            "xtask/branding-denylist.txt",
            "docs/images/x.png",
            "README.md",
        ] {
            assert!(!is_asset(f), "{f}");
        }
        for f in ["apps/web/public/fonts/a.woff2", "packages/ui-kit/icons/line.svg", "crates/doc/assets/acad.pat", "xtask/data/list.txt"] {
            assert!(is_asset(f), "{f}");
        }
    }

    #[test]
    fn unlisted_missing_and_badly_sourced_assets_fail() {
        let files: Vec<String> = ["apps/web/public/a.svg", "apps/web/public/b.png", "crates/x/src/lib.rs"].map(String::from).to_vec();
        let register = format!(
            "{HEADER}| `apps/web/public/a.svg` | icon | original | BidCad | proprietary | 2026-10-22 | |\n\
             | `apps/web/public/gone.svg` | icon | CC0 | x | CC0 | 2026-10-22 | |\n\
             | `apps/web/public/c.svg` | icon | vendor | x | ? | 2026-10-22 | |\n"
        );
        let exists = |p: &str| p != "apps/web/public/gone.svg";
        let problems = check(&files, &register, exists);
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems[0].contains("b.png") && problems[0].contains("not listed"));
        assert!(problems[1].contains("gone.svg") && problems[1].contains("does not exist"));
        assert!(problems[2].contains("c.svg") && problems[2].contains("origin `vendor`"));
    }

    #[test]
    fn an_empty_register_passes_without_assets() {
        assert!(check(&["crates/x/src/lib.rs".to_string()], HEADER, |_| true).is_empty());
    }
}
