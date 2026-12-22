//! Workspace tooling: `cargo xtask <command>`.
//!
//! Pure Rust; external tools (`cargo`, `git`) are invoked through `std::process::Command`.

mod assets;
mod branding;
mod denywasm;
mod layers;
mod types;
mod wasm;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const USAGE: &str = "\
usage: cargo xtask <command>

commands:
  layers          enforce the crate dependency layering (plan.md §4.1)
  assets          check that every non-code asset is listed in docs/assets.md
  branding        fail on any forbidden brand, product or credit token (xtask/branding-denylist.txt)
  deny-wasm       fail when acadrust (MPL-2.0, server only) is in the wasm32 dependency tree
  types           export the protocol's TypeScript types into packages/protocol/src/generated
  types --check   fail when packages/protocol/src/generated is not up to date
  wasm            build the browser engine (release, wasm-opt) into packages/engine-client/wasm
  wasm --dev      quick unoptimized build with the test hooks
  wasm --check    cargo check --target wasm32-unknown-unknown for the wasm-safe crates
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rest: Vec<&str> = args.iter().skip(1).map(String::as_str).collect();
    let result = match args.first().map(String::as_str) {
        Some("layers") => cmd_layers(),
        Some("assets") => root().and_then(|r| assets::run(&r)),
        Some("branding") => root().and_then(|r| branding::run(&r)),
        Some("deny-wasm") => cmd_deny_wasm(),
        Some("types") if rest.is_empty() => root().and_then(|r| types::run(&r, false)),
        Some("types") if rest == ["--check"] => root().and_then(|r| types::run(&r, true)),
        Some("wasm") if rest == ["--check"] => cmd_wasm_check(),
        Some("wasm") if rest.is_empty() => root().and_then(|r| wasm::build(&r, false)),
        Some("wasm") if rest == ["--dev"] => root().and_then(|r| wasm::build(&r, true)),
        Some(cmd @ ("types" | "wasm")) => Err(format!("unknown options for `{cmd}`: {}\n\n{USAGE}", rest.join(" "))),
        Some("-h" | "--help" | "help") | None => {
            print!("{USAGE}");
            Ok(())
        }
        Some(other) => Err(format!("unknown command `{other}`\n\n{USAGE}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Workspace root (parent of the xtask crate).
fn root() -> Result<PathBuf, String> {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().map(Path::to_path_buf).ok_or_else(|| "xtask has no parent folder".to_string())
}

fn cargo() -> Result<Command, String> {
    let mut c = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    c.current_dir(root()?);
    Ok(c)
}

fn run(mut cmd: Command, what: &str) -> Result<(), String> {
    eprintln!("$ {what}");
    let status = cmd.status().map_err(|e| format!("{what}: failed to spawn: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("{what}: exited with {status}")) }
}

fn metadata() -> Result<serde_json::Value, String> {
    let out = cargo()?.args(["metadata", "--format-version", "1", "--no-deps"]).output().map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(format!("cargo metadata failed:\n{}", String::from_utf8_lossy(&out.stderr)));
    }
    serde_json::from_slice(&out.stdout).map_err(|e| format!("cargo metadata: bad JSON: {e}"))
}

fn cmd_layers() -> Result<(), String> {
    let crates = layers::from_metadata(&metadata()?)?;
    println!("Dependency layering (plan.md §4.1)\n");
    println!("{:<28} {:<14} workspace deps", "crate", "layer");
    for c in &crates {
        let ws: Vec<String> = c
            .deps
            .iter()
            .filter(|d| d.workspace)
            .map(|d| {
                let k = match d.kind {
                    layers::DepKind::Normal => "",
                    layers::DepKind::Dev => " (dev)",
                    layers::DepKind::Build => " (build)",
                };
                format!("{}{k}", layers::short_name(&d.name))
            })
            .collect();
        println!("{:<28} {:<14} {}", c.name, layers::describe(layers::classify(&c.name)), ws.join(", "));
    }
    let violations = layers::check(&crates);
    println!();
    if violations.is_empty() {
        println!("OK: {} crates, no layering violations.", crates.len());
        Ok(())
    } else {
        println!("{} violation(s):", violations.len());
        for v in &violations {
            println!("  - {v}");
        }
        Err(format!("{} layering violation(s)", violations.len()))
    }
}

/// Workspace packages that must build for wasm32: every crate up to L5 (the native-only DWG
/// bridge compiles to stubs there), the wasm facade and the render module.
fn wasm_set() -> Result<Vec<String>, String> {
    let crates = layers::from_metadata(&metadata()?)?;
    Ok(crates
        .into_iter()
        .filter(|c| match layers::classify(&c.name) {
            Some(layers::Class::Layer(l)) => l <= 5 || matches!(layers::short_name(&c.name), "wasm" | "wasm-render"),
            Some(layers::Class::Standalone) => true,
            _ => false,
        })
        .map(|c| c.name)
        .collect())
}

/// Fail when `acadrust` (server only, MPL-2.0) is reachable from any wasm-safe crate on wasm32.
fn cmd_deny_wasm() -> Result<(), String> {
    let set = wasm_set()?;
    let mut failures = Vec::new();
    for p in &set {
        let mut c = cargo()?;
        c.args(["tree", "-p", p, "--target", "wasm32-unknown-unknown", "-e", "normal,build", "-i", denywasm::FORBIDDEN, "--color", "never"]);
        eprintln!("$ cargo tree -p {p} --target wasm32-unknown-unknown -e normal,build -i {}", denywasm::FORBIDDEN);
        let out = c.output().map_err(|e| format!("cargo tree: failed to spawn: {e}"))?;
        let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        let outcome = denywasm::TreeOutcome { success: out.status.success(), stdout: &stdout, stderr: &stderr };
        if let Err(e) = denywasm::judge(p, &outcome) {
            failures.push(e);
        }
    }
    if failures.is_empty() {
        println!("OK: `{}` is not in the wasm32 dependency tree of {} crate(s).", denywasm::FORBIDDEN, set.len());
        Ok(())
    } else {
        Err(failures.join("\n"))
    }
}

fn cmd_wasm_check() -> Result<(), String> {
    let set = wasm_set()?;
    let mut c = cargo()?;
    c.args(["check", "--target", "wasm32-unknown-unknown"]);
    for p in &set {
        c.args(["-p", p]);
    }
    let result = run(c, &format!("cargo check --target wasm32-unknown-unknown -p {}", set.join(" -p ")));
    println!("\nwasm32-unknown-unknown check of {} crate(s): {}", set.len(), if result.is_ok() { "ok" } else { "FAILED" });
    for p in &set {
        println!("  {p}");
    }
    result
}
