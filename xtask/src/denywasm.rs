//! `cargo xtask deny-wasm`: the server-only DWG converter (`acadrust`, MPL-2.0) must never be
//! part of a wasm32 build. For every wasm-safe workspace crate this runs
//! `cargo tree -p <crate> --target wasm32-unknown-unknown -e normal,build -i acadrust` and fails
//! when the inverted tree is not empty. Dev-dependencies are left out on purpose: tests never
//! compile for wasm32 and `bidcad-io` reads its own DWG output back with `acadrust` there.

/// The crate that must stay out of the wasm32 dependency tree.
pub const FORBIDDEN: &str = "acadrust";

/// What `cargo tree -i <FORBIDDEN>` reported for one package.
pub struct TreeOutcome<'a> {
    pub success: bool,
    pub stdout: &'a str,
    pub stderr: &'a str,
}

/// Decide whether one package's inverted tree is clean. `Err` carries the offending tree or the
/// cargo failure, so the check can never pass because cargo did not run.
pub fn judge(package: &str, out: &TreeOutcome<'_>) -> Result<(), String> {
    if !out.success {
        // A graph without the crate at all is the best possible result.
        if out.stderr.contains("did not match any packages") {
            return Ok(());
        }
        return Err(format!("{package}: cargo tree failed:\n{}", out.stderr.trim()));
    }
    let found = out.stdout.lines().any(|l| l.split_whitespace().next() == Some(FORBIDDEN));
    if found { Err(format!("{package}: `{FORBIDDEN}` is in the wasm32 dependency tree:\n{}", out.stdout.trim())) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome<'a>(success: bool, stdout: &'a str, stderr: &'a str) -> TreeOutcome<'a> {
        TreeOutcome { success, stdout, stderr }
    }

    #[test]
    fn an_empty_inverted_tree_passes() {
        let o = outcome(true, "", "warning: nothing to print.\n");
        assert!(judge("bidcad-io", &o).is_ok());
    }

    #[test]
    fn a_missing_package_passes() {
        let o = outcome(false, "", "error: package ID specification `acadrust` did not match any packages");
        assert!(judge("bidcad-io", &o).is_ok());
    }

    #[test]
    fn acadrust_in_the_tree_fails() {
        let o = outcome(true, "acadrust v0.6.6\n└── bidcad-dwg v0.1.0\n    └── bidcad-io v0.1.0\n", "");
        let err = judge("bidcad-io", &o).unwrap_err();
        assert!(err.contains("bidcad-io") && err.contains("acadrust v0.6.6"));
    }

    #[test]
    fn a_similarly_named_crate_is_not_a_match() {
        let o = outcome(true, "acadrust-derive v0.1.0\n", "");
        assert!(judge("bidcad-io", &o).is_ok());
    }

    #[test]
    fn a_cargo_failure_never_passes() {
        let o = outcome(false, "", "error: could not read the manifest");
        assert!(judge("bidcad-io", &o).is_err());
    }
}
