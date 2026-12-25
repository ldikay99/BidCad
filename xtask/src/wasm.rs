//! `cargo xtask wasm [--dev]`: build the browser engine and the modules beside it.
//!
//! Four modules, one after the other: `bidcad-wasm` (the engine), `bidcad-wasm-render` (the path tracer, loaded
//! only by render workers), `bidcad-wasm-trace` (realistic pictures on the graphics card) and `bidcad-wasm-pdf`
//! (the reader of PDF plans, loaded with the first one).
//!
//! 1. Check that the `wasm-bindgen` CLI is the version `Cargo.lock` pins for the crates.
//! 2. `cargo build -p <package> --target wasm32-unknown-unknown` with the module's
//!    release profile (`--dev`: `wasm-dev`, the engine with the `test-hooks` feature).
//! 3. `wasm-bindgen --target web` into `packages/engine-client/wasm/` (git-ignored).
//! 4. `wasm-opt -O3` (release only).
//! 5. Print raw, gzip and brotli sizes.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const OUT: &str = "packages/engine-client/wasm";

/// A browser module: a `cdylib` package and what is special about it.
struct Module {
    package: &'static str,
    /// Profile of release builds (workspace `Cargo.toml`).
    profile: &'static str,
    /// Features of development builds.
    dev_features: &'static [&'static str],
    /// Release builds use vector instructions (simd128), which every browser with an
    /// `OffscreenCanvas` in workers has; development builds do without and give the same results.
    vectors: bool,
    /// Largest gzip size of a release build, in bytes.
    max_gzip: Option<u64>,
}

/// Render and trace stand a little above what they have today; P15.25 brings them down again.
const MODULES: &[Module] = &[
    Module { package: "bidcad-wasm", profile: "wasm-release", dev_features: &["test-hooks"], vectors: false, max_gzip: None },
    Module { package: "bidcad-wasm-render", profile: "wasm-render", dev_features: &[], vectors: true, max_gzip: Some(416 << 10) },
    Module { package: "bidcad-wasm-trace", profile: "wasm-render", dev_features: &[], vectors: true, max_gzip: Some(320 << 10) },
    Module { package: "bidcad-wasm-pdf", profile: "wasm-pdf", dev_features: &[], vectors: true, max_gzip: Some(2100 << 10) },
];

impl Module {
    /// File name of the library and of everything made from it.
    fn name(&self) -> String {
        self.package.replace('-', "_")
    }
}

/// The wasm features rustc enables by default on wasm32-unknown-unknown (wasm-opt must accept them).
const WASM_OPT_FEATURES: &[&str] = &[
    "--enable-bulk-memory",
    "--enable-nontrapping-float-to-int",
    "--enable-sign-ext",
    "--enable-mutable-globals",
    "--enable-reference-types",
    "--enable-multivalue",
];

/// wasm-opt's thread count (`BINARYEN_CORES`) when the environment does not set one.
const WASM_OPT_THREADS: &str = "2";

/// The version `Cargo.lock` resolves for package `name`.
fn locked_version(root: &Path, name: &str) -> Result<String, String> {
    let lock = std::fs::read_to_string(root.join("Cargo.lock")).map_err(|e| format!("Cargo.lock: {e}"))?;
    let mut lines = lock.lines();
    while let Some(l) = lines.next() {
        if l.trim() == format!("name = \"{name}\"")
            && let Some(v) = lines.next().and_then(|v| v.trim().strip_prefix("version = \""))
        {
            return Ok(v.trim_end_matches('"').to_string());
        }
    }
    Err(format!("{name} is not in Cargo.lock"))
}

fn tool_version(tool: &str) -> Result<String, String> {
    let out =
        Command::new(tool).arg("--version").output().map_err(|e| format!("`{tool}` not found ({e}); install it (see CLAUDE.md, machine notes)"))?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn target_dir(root: &Path) -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|| root.join("target"))
}

pub fn build(root: &Path, dev: bool) -> Result<(), String> {
    let locked = locked_version(root, "wasm-bindgen")?;
    let cli = tool_version("wasm-bindgen")?;
    if cli.split_whitespace().nth(1) != Some(locked.as_str()) {
        return Err(format!("the wasm-bindgen CLI is `{cli}` but Cargo.lock pins wasm-bindgen {locked}: install the same version"));
    }
    // Built one by one: together, cargo would give each the other's features.
    MODULES.iter().try_for_each(|m| build_module(root, dev, m))
}

fn build_module(root: &Path, dev: bool, module: &Module) -> Result<(), String> {
    let (package, name) = (module.package, module.name());
    let profile = if dev { "wasm-dev" } else { module.profile };
    let mut c = super::cargo()?;
    c.args(["build", "-p", package, "--lib", "--target", "wasm32-unknown-unknown", "--profile", profile]);
    if dev && !module.dev_features.is_empty() {
        c.args(["--features", &module.dev_features.join(",")]);
    }
    let vectors = module.vectors && !dev;
    if vectors {
        c.env("CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS", "-C target-feature=+simd128");
    }
    super::run(c, &format!("cargo build -p {package} --target wasm32-unknown-unknown --profile {profile}"))?;
    let input = target_dir(root).join("wasm32-unknown-unknown").join(profile).join(format!("{name}.wasm"));
    let out = root.join(OUT);
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;

    let mut b = Command::new("wasm-bindgen");
    b.arg("--target").arg("web").arg("--out-dir").arg(&out).arg("--out-name").arg(&name).arg(&input);
    if dev {
        b.arg("--debug").arg("--keep-debug");
    }
    super::run(b, &format!("wasm-bindgen --target web --out-dir {OUT}"))?;

    let wasm = out.join(format!("{name}_bg.wasm"));
    let raw_before = std::fs::metadata(&wasm).map(|m| m.len()).unwrap_or(0);
    if !dev {
        tool_version("wasm-opt")?;
        let tmp = out.join(format!("{name}_bg.opt.wasm"));
        let mut o = Command::new("wasm-opt");
        // wasm-opt starts one thread per core; the machine is shared (REGLAS R-35), so cap it
        // unless the caller already chose a number.
        if std::env::var_os("BINARYEN_CORES").is_none() {
            o.env("BINARYEN_CORES", WASM_OPT_THREADS);
        }
        o.arg("-O3").args(WASM_OPT_FEATURES).args(vectors.then_some("--enable-simd")).arg(&wasm).arg("-o").arg(&tmp);
        super::run(o, "wasm-opt -O3")?;
        std::fs::rename(&tmp, &wasm).map_err(|e| format!("{}: {e}", wasm.display()))?;
    }
    println!("\n{} build of {package} ({profile}) in {OUT}/", if dev { "Development" } else { "Release" });
    if !dev {
        println!("  before wasm-opt: {}", human(raw_before));
    }
    for f in [format!("{name}_bg.wasm"), format!("{name}.js")] {
        let bytes = std::fs::read(out.join(&f)).map_err(|e| format!("{f}: {e}"))?;
        println!("  {f:<30} raw {:>10}  gzip {:>10}  brotli {:>10}", human(bytes.len() as u64), human(gzip_len(&bytes)), human(brotli_len(&bytes)?));
        if let Some(max) = module.max_gzip.filter(|m| !dev && gzip_len(&bytes) > *m) {
            return Err(format!("{f} is larger than its limit of {} (gzip)", human(max)));
        }
    }
    Ok(())
}

fn human(n: u64) -> String {
    if n >= 1 << 20 { format!("{:.2} MiB", n as f64 / f64::from(1 << 20)) } else { format!("{:.1} KiB", n as f64 / 1024.0) }
}

/// gzip -9 size: the deflate stream plus gzip's 18 bytes of header and trailer.
fn gzip_len(data: &[u8]) -> u64 {
    miniz_oxide::deflate::compress_to_vec(data, 9).len() as u64 + 18
}

/// brotli -q 11 size.
fn brotli_len(data: &[u8]) -> Result<u64, String> {
    let mut out = Vec::new();
    {
        let mut w = brotli::CompressorWriter::new(&mut out, 1 << 16, 11, 22);
        w.write_all(data).map_err(|e| format!("brotli: {e}"))?;
        w.flush().map_err(|e| format!("brotli: {e}"))?;
    }
    Ok(out.len() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasm_modules_have_their_own_files_and_the_same_bindings() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut names = std::collections::BTreeSet::new();
        for m in MODULES {
            let dir = root.join("crates").join(m.package.trim_start_matches("bidcad-"));
            let toml = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
            let locked = locked_version(&root, "wasm-bindgen").unwrap();
            assert!(toml.contains(&format!("wasm-bindgen = \"={locked}\"")), "{}", m.package);
            assert!(names.insert(m.name()));
        }
    }
}
