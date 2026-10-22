//! `cargo xtask types [--check]`: export the protocol's TypeScript types (`ts-rs`, through the
//! `export_typescript_to_env_dir` test of `bidcad-protocol`) into `packages/protocol/src/generated`,
//! or check that the committed files are up to date.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const GENERATED: &str = "packages/protocol/src/generated";

/// Every file under `dir`, keyed by its path relative to `dir` (with `/`).
fn files(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut out = BTreeMap::new();
    if !dir.exists() {
        return Ok(out);
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))? {
            let p = e.map_err(|e| format!("{}: {e}", d.display()))?.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let rel = p.strip_prefix(dir).map_err(|e| e.to_string())?;
                let key = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
                out.insert(key, std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?);
            }
        }
    }
    Ok(out)
}

/// Generate into a fresh temporary folder.
fn generate(root: &Path) -> Result<PathBuf, String> {
    let tmp = std::env::temp_dir().join(format!("bidcad-xtask-types-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let mut c = super::cargo()?;
    c.current_dir(root).env("BIDCAD_TS_OUT", &tmp).args([
        "test",
        "-p",
        "bidcad-protocol",
        "--lib",
        "--",
        "--exact",
        "tests::export_typescript_to_env_dir",
        "--quiet",
    ]);
    if let Err(e) = super::run(c, "cargo test -p bidcad-protocol (TypeScript export)") {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(e);
    }
    Ok(tmp)
}

pub fn run(root: &Path, check: bool) -> Result<(), String> {
    let tmp = generate(root)?;
    let result = finish(root, &tmp, check);
    let _ = std::fs::remove_dir_all(&tmp);
    result
}

fn finish(root: &Path, tmp: &Path, check: bool) -> Result<(), String> {
    let fresh = files(tmp)?;
    if fresh.is_empty() {
        return Err("the TypeScript export produced no files".into());
    }
    let out = root.join(GENERATED);
    let current = files(&out)?;
    let mut stale: Vec<String> = Vec::new();
    for (k, v) in &fresh {
        match current.get(k) {
            Some(old) if old == v => {}
            Some(_) => stale.push(format!("changed: {k}")),
            None => stale.push(format!("missing: {k}")),
        }
    }
    for k in current.keys().filter(|k| !fresh.contains_key(*k)) {
        stale.push(format!("not generated any more: {k}"));
    }
    if check {
        if stale.is_empty() {
            println!("{GENERATED}: {} files, up to date.", fresh.len());
            return Ok(());
        }
        for s in &stale {
            println!("  {s}");
        }
        return Err(format!("{GENERATED} is stale ({} files): run `cargo xtask types` and commit the result", stale.len()));
    }
    let _ = std::fs::remove_dir_all(&out);
    for (k, v) in &fresh {
        let p = out.join(k);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&p, v).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    println!("{GENERATED}: wrote {} files ({} changed).", fresh.len(), stale.len());
    Ok(())
}
