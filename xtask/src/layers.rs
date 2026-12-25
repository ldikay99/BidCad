//! Dependency layering rules (plan.md §4.1).
//!
//! `L0 geom, dxf -> L1 color, doc -> L2 fonts, render, constraints, scene -> L3 io, dwg, pick -> L4 engine ->
//! L5 protocol, render-gpu -> L6 wasm, mcp, film, server-core -> apps`.
//!
//! The rule engine works on a small, metadata-independent model so it can be unit-tested;
//! `from_metadata` builds that model from `cargo metadata`.

use serde_json::Value;

/// Where a workspace crate sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Regular layered crate.
    Layer(u8),
    /// Layer 0, and additionally may depend on no workspace crate at all.
    Standalone,
    /// Test tooling: may depend on anything up to L5 (it sits at L6 for rule purposes); other
    /// crates may use it only as a dev-dependency.
    Testkit,
    /// Binaries and build tooling: exempt from the rules.
    Exempt,
}

impl Class {
    fn layer(self) -> Option<u8> {
        match self {
            Class::Layer(l) => Some(l),
            Class::Standalone => Some(0),
            Class::Testkit => Some(6),
            Class::Exempt => None,
        }
    }
}

/// The layering table. Names are package names without the `bidcad-` prefix.
pub const TABLE: &[(&str, Class)] = &[
    ("geom", Class::Layer(0)),
    ("mesh", Class::Layer(0)),
    ("dxf", Class::Standalone),
    ("web-protocol", Class::Standalone),
    ("color", Class::Layer(1)),
    ("doc", Class::Layer(1)),
    ("fonts", Class::Layer(2)),
    ("render", Class::Layer(2)),
    ("constraints", Class::Layer(2)),
    ("scene", Class::Layer(2)),
    ("raytrace", Class::Layer(3)),
    ("pick", Class::Layer(3)),
    ("dwg", Class::Layer(3)),
    ("io", Class::Layer(3)),
    ("pdf", Class::Layer(3)),
    ("engine", Class::Layer(4)),
    ("protocol", Class::Layer(5)),
    ("render-gpu", Class::Layer(5)),
    ("raytrace-gpu", Class::Layer(5)),
    ("wasm", Class::Layer(6)),
    ("wasm-render", Class::Layer(6)),
    ("wasm-trace", Class::Layer(6)),
    ("wasm-pdf", Class::Layer(6)),
    ("mcp", Class::Layer(6)),
    ("film", Class::Layer(6)),
    ("server-core", Class::Layer(6)),
    ("testkit", Class::Testkit),
    // apps and tooling
    ("cli", Class::Exempt),
    ("server", Class::Exempt),
    ("xtask", Class::Exempt),
];

/// Explicit orderings *within* a layer (earlier may be used by later).
pub const INTRA_LAYER_ORDER: &[&[&str]] = &[&["geom", "mesh"], &["color", "doc"], &["fonts", "scene", "render"], &["dwg", "io"]];

fn intra_layer_allowed(from: &str, to: &str) -> bool {
    let (from, to) = (short_name(from), short_name(to));
    INTRA_LAYER_ORDER.iter().any(|chain| match (chain.iter().position(|n| *n == from), chain.iter().position(|n| *n == to)) {
        (Some(f), Some(t)) => t < f,
        _ => false,
    })
}

/// A group of external crates that only some layers (or crates) may use. Entries ending in `*`
/// are prefixes.
pub struct Restricted {
    pub what: &'static str,
    pub crates: &'static [&'static str],
    /// First layer allowed to use them (`None`: no layer).
    pub min_layer: Option<u8>,
    /// Workspace crates (short names) allowed regardless of `min_layer`.
    pub only: &'static [&'static str],
}

/// External crates restricted by layer (plan.md §4.1, §3.5).
pub const RESTRICTED: &[Restricted] = &[
    Restricted {
        what: "UI toolkit",
        crates: &["egui*", "eframe", "winit", "rfd", "iced*", "druid*", "slint*", "gtk*", "bevy*", "fltk*", "tauri*"],
        min_layer: None,
        only: &[],
    },
    Restricted { what: "GPU", crates: &["wgpu*", "naga*"], min_layer: Some(5), only: &[] },
    Restricted {
        what: "browser binding",
        crates: &["wasm-bindgen", "wasm-bindgen-futures", "web-sys", "js-sys", "console_error_panic_hook", "serde-wasm-bindgen", "gloo*"],
        min_layer: None,
        // The wasm facade, and the browser renderer (L5), which draws through wgpu or, without a GPU context
        // in the worker, through the canvas 2D API (plan.md §4.1: nothing below L5 uses browser bindings).
        only: &["wasm", "wasm-render", "wasm-trace", "wasm-pdf", "render-gpu"],
    },
    Restricted {
        what: "server runtime",
        crates: &["axum*", "tokio*", "tower*", "hyper*", "sqlx*", "object_store", "argon2"],
        min_layer: None,
        only: &["server-core"],
    },
    Restricted { what: "MCP transport", crates: &["rmcp*"], min_layer: None, only: &["mcp", "server-core"] },
];

pub fn short_name(pkg: &str) -> &str {
    pkg.strip_prefix("bidcad-").unwrap_or(pkg)
}

pub fn classify(pkg: &str) -> Option<Class> {
    let s = short_name(pkg);
    TABLE.iter().find(|(n, _)| *n == s).map(|(_, c)| *c)
}

fn matches_name(pattern: &str, name: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => name == pattern,
    }
}

/// The restriction `dep` breaks when used by the workspace crate `krate` at `layer`, if any.
fn restriction(krate: &str, layer: u8, dep: &str) -> Option<&'static Restricted> {
    RESTRICTED.iter().find(|r| {
        r.crates.iter().any(|p| matches_name(p, dep)) && !r.only.contains(&short_name(krate)) && !r.min_layer.is_some_and(|min| layer >= min)
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepKind {
    Normal,
    Dev,
    Build,
}

#[derive(Debug, Clone)]
pub struct Dep {
    pub name: String,
    pub kind: DepKind,
    /// `true` if the dependency is a workspace member.
    pub workspace: bool,
}

#[derive(Debug, Clone)]
pub struct Crate {
    pub name: String,
    pub deps: Vec<Dep>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    Unregistered { krate: String },
    Upward { krate: String, dep: String, from: u8, to: u8, kind: DepKind },
    StandaloneHasWorkspaceDep { krate: String, dep: String },
    TestkitAsNormalDep { krate: String },
    Restricted { krate: String, dep: String, layer: u8, what: &'static str },
}

impl std::fmt::Display for Violation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Violation::Unregistered { krate } => write!(
                f,
                "{krate}: unknown workspace crate; give it a layer in xtask/src/layers.rs TABLE (plan.md §4.1) in the same commit that adds it"
            ),
            Violation::Upward { krate, dep, from, to, kind } => {
                write!(f, "{krate} (L{from}) -> {dep} (L{to}) [{kind:?}]: may only depend on strictly lower layers")
            }
            Violation::StandaloneHasWorkspaceDep { krate, dep } => {
                write!(f, "{krate}: standalone crate must not depend on workspace crate {dep}")
            }
            Violation::TestkitAsNormalDep { krate } => write!(f, "{krate}: bidcad-testkit may only be a dev-dependency"),
            Violation::Restricted { krate, dep, layer, what } => {
                write!(f, "{krate} (L{layer}) depends on {what} crate `{dep}`, which this crate may not use (plan.md §4.1)")
            }
        }
    }
}

/// Check all rules. Returns violations sorted for stable output.
pub fn check(crates: &[Crate]) -> Vec<Violation> {
    let mut out = Vec::new();
    for c in crates {
        let Some(class) = classify(&c.name) else {
            out.push(Violation::Unregistered { krate: c.name.clone() });
            continue;
        };
        if class == Class::Exempt {
            continue;
        }
        let layer = class.layer().unwrap_or(0);
        for d in &c.deps {
            // Self dev-dependencies (e.g. to enable features in tests) are fine.
            if d.name == c.name {
                continue;
            }
            if d.workspace {
                if class == Class::Standalone {
                    out.push(Violation::StandaloneHasWorkspaceDep { krate: c.name.clone(), dep: d.name.clone() });
                    continue;
                }
                match classify(&d.name) {
                    // Unregistered deps are reported on their own entry.
                    None => {}
                    Some(Class::Testkit) => {
                        if d.kind != DepKind::Dev {
                            out.push(Violation::TestkitAsNormalDep { krate: c.name.clone() });
                        }
                    }
                    Some(dc) => {
                        let to = dc.layer().unwrap_or(u8::MAX);
                        if to >= layer && !(to == layer && intra_layer_allowed(&c.name, &d.name)) {
                            out.push(Violation::Upward {
                                krate: c.name.clone(),
                                dep: d.name.clone(),
                                from: layer,
                                to: if to == u8::MAX { 7 } else { to },
                                kind: d.kind,
                            });
                        }
                    }
                }
            } else if let Some(r) = restriction(&c.name, layer, &d.name) {
                out.push(Violation::Restricted { krate: c.name.clone(), dep: d.name.clone(), layer, what: r.what });
            }
        }
    }
    out.sort_by_key(|v| v.to_string());
    out.dedup();
    out
}

/// Build the model from `cargo metadata --format-version 1 --no-deps`.
pub fn from_metadata(meta: &Value) -> Result<Vec<Crate>, String> {
    let pkgs = meta["packages"].as_array().ok_or("metadata: no packages array")?;
    let members: Vec<&str> = pkgs.iter().filter_map(|p| p["name"].as_str()).collect();
    let mut out = Vec::new();
    for p in pkgs {
        let name = p["name"].as_str().ok_or("package without name")?.to_owned();
        let mut deps = Vec::new();
        for d in p["dependencies"].as_array().into_iter().flatten() {
            let dname = d["name"].as_str().unwrap_or_default().to_owned();
            let kind = match d["kind"].as_str() {
                Some("dev") => DepKind::Dev,
                Some("build") => DepKind::Build,
                _ => DepKind::Normal,
            };
            let workspace = members.contains(&dname.as_str()) || d["path"].is_string();
            deps.push(Dep { name: dname, kind, workspace });
        }
        out.push(Crate { name, deps });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

pub fn describe(class: Option<Class>) -> String {
    match class {
        Some(Class::Layer(l)) => format!("L{l}"),
        Some(Class::Standalone) => "L0 standalone".into(),
        Some(Class::Testkit) => "testkit".into(),
        Some(Class::Exempt) => "exempt".into(),
        None => "UNREGISTERED".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(name: &str, deps: &[(&str, DepKind, bool)]) -> Crate {
        Crate { name: name.into(), deps: deps.iter().map(|(n, k, w)| Dep { name: (*n).into(), kind: *k, workspace: *w }).collect() }
    }
    use DepKind::*;

    #[test]
    fn the_planned_graph_passes() {
        let g = [
            c("bidcad-geom", &[("serde", Normal, false)]),
            c("bidcad-dxf", &[("encoding_rs", Normal, false)]),
            c("bidcad-color", &[("serde", Normal, false)]),
            c("bidcad-doc", &[("bidcad-geom", Normal, true), ("bidcad-color", Normal, true)]),
            c("bidcad-fonts", &[("bidcad-geom", Normal, true)]),
            c("bidcad-render", &[("bidcad-fonts", Normal, true), ("bidcad-doc", Normal, true), ("rayon", Normal, false)]),
            c("bidcad-constraints", &[("bidcad-doc", Normal, true)]),
            c("bidcad-dwg", &[("acadrust", Normal, false)]),
            c("bidcad-io", &[("bidcad-dwg", Normal, true), ("bidcad-render", Normal, true)]),
            c("bidcad-engine", &[("bidcad-render", Normal, true), ("bidcad-dxf", Normal, true), ("bidcad-io", Dev, true)]),
            c("bidcad-protocol", &[("bidcad-engine", Normal, true)]),
            c("bidcad-render-gpu", &[("bidcad-render", Normal, true), ("wgpu", Normal, false)]),
            c("bidcad-wasm", &[("bidcad-protocol", Normal, true), ("bidcad-render-gpu", Normal, true), ("wasm-bindgen", Normal, false)]),
            c("bidcad-mcp", &[("bidcad-engine", Normal, true), ("rmcp", Normal, false)]),
            c("bidcad-web-protocol", &[("serde", Normal, false)]),
            c("bidcad-server-core", &[("bidcad-web-protocol", Normal, true), ("sqlx", Normal, false), ("tokio", Normal, false)]),
            c("bidcad-cli", &[("bidcad-mcp", Normal, true)]),
            c("bidcad-server", &[("bidcad-server-core", Normal, true), ("tokio", Normal, false)]),
            c("xtask", &[("serde_json", Normal, false)]),
        ];
        assert!(check(&g).is_empty(), "{:?}", check(&g));
    }

    #[test]
    fn upward_dependency_flagged() {
        let v = check(&[c("bidcad-doc", &[("bidcad-engine", Normal, true)])]);
        assert!(matches!(v[..], [Violation::Upward { from: 1, to: 4, .. }]));
    }

    #[test]
    fn sideways_dependencies_follow_the_intra_layer_order() {
        let v = check(&[c("bidcad-fonts", &[("bidcad-render", Normal, true)])]);
        assert!(matches!(v[..], [Violation::Upward { from: 2, to: 2, .. }]));
        let v = check(&[c("bidcad-dwg", &[("bidcad-io", Normal, true)])]);
        assert!(matches!(v[..], [Violation::Upward { from: 3, to: 3, .. }]), "dwg comes before io");
        assert!(check(&[c("bidcad-io", &[("bidcad-dwg", Normal, true)])]).is_empty());
        let v = check(&[c("bidcad-render", &[("bidcad-constraints", Normal, true)])]);
        assert!(matches!(v[..], [Violation::Upward { from: 2, to: 2, .. }]), "no order between render and constraints");
        let v = check(&[c("bidcad-protocol", &[("bidcad-render-gpu", Normal, true)])]);
        assert!(matches!(v[..], [Violation::Upward { from: 5, to: 5, .. }]));
    }

    #[test]
    fn standalone_dxf_has_no_workspace_dependency() {
        let v = check(&[c("bidcad-dxf", &[("bidcad-geom", Normal, true)])]);
        assert!(matches!(v[..], [Violation::StandaloneHasWorkspaceDep { .. }]));
    }

    #[test]
    fn self_dev_dependency_ignored() {
        assert!(check(&[c("bidcad-doc", &[("bidcad-doc", Dev, true)])]).is_empty());
    }

    #[test]
    fn upward_dev_and_build_dependencies_flagged() {
        let v = check(&[c("bidcad-geom", &[("bidcad-doc", Dev, true)])]);
        assert!(matches!(v[..], [Violation::Upward { kind: Dev, .. }]));
        let v = check(&[c("bidcad-geom", &[("bidcad-doc", Build, true)])]);
        assert!(matches!(v[..], [Violation::Upward { kind: Build, .. }]));
    }

    #[test]
    fn restricted_external_crates_flagged_below_their_layer() {
        for dep in ["egui", "eframe", "winit", "rfd", "bevy_ecs"] {
            let v = check(&[c("bidcad-wasm", &[(dep, Normal, false)])]);
            assert!(matches!(v[..], [Violation::Restricted { what: "UI toolkit", .. }]), "{dep}: {v:?}");
        }
        for (krate, dep) in [
            ("bidcad-engine", "wgpu"),
            ("bidcad-render", "naga"),
            ("bidcad-engine", "web-sys"),
            ("bidcad-protocol", "wasm-bindgen"),
            ("bidcad-protocol", "js-sys"),
            ("bidcad-io", "tokio"),
            ("bidcad-wasm", "axum"),
            ("bidcad-mcp", "sqlx"),
            ("bidcad-engine", "rmcp"),
            ("bidcad-doc", "tower-http"),
        ] {
            let v = check(&[c(krate, &[(dep, Dev, false)])]);
            assert!(matches!(v[..], [Violation::Restricted { .. }]), "{krate} -> {dep}: {v:?}");
        }
        assert!(check(&[c("bidcad-render-gpu", &[("wgpu", Normal, false)])]).is_empty());
        assert!(check(&[c("bidcad-render-gpu", &[("web-sys", Normal, false), ("js-sys", Normal, false)])]).is_empty());
        assert!(check(&[c("bidcad-wasm", &[("wgpu", Normal, false), ("web-sys", Normal, false)])]).is_empty());
        assert!(check(&[c("bidcad-engine", &[("legui", Normal, false), ("tokenizer", Normal, false)])]).is_empty());
    }

    #[test]
    fn unknown_future_crate_fails_with_a_clear_message() {
        let v = check(&[c("bidcad-mystery", &[])]);
        assert!(matches!(&v[..], [Violation::Unregistered { krate }] if krate == "bidcad-mystery"));
        let msg = v[0].to_string();
        assert!(msg.contains("xtask/src/layers.rs") && msg.contains("unknown workspace crate"), "{msg}");
        // A dependency on an unregistered crate is reported once, on that crate's own entry.
        let v = check(&[c("bidcad-engine", &[("bidcad-mystery", Normal, true)]), c("bidcad-mystery", &[])]);
        assert_eq!(v.len(), 1, "{v:?}");
    }

    #[test]
    fn testkit_only_as_dev_dependency() {
        let v = check(&[c("bidcad-render", &[("bidcad-testkit", Normal, true)])]);
        assert!(matches!(v[..], [Violation::TestkitAsNormalDep { .. }]));
        assert!(check(&[c("bidcad-render", &[("bidcad-testkit", Dev, true)])]).is_empty());
        assert!(check(&[c("bidcad-testkit", &[("bidcad-engine", Normal, true)])]).is_empty());
    }

    #[test]
    fn apps_and_xtask_exempt() {
        for app in ["bidcad-cli", "bidcad-server", "xtask"] {
            assert!(check(&[c(app, &[("egui", Normal, false), ("bidcad-wasm", Normal, true)])]).is_empty());
        }
    }

    #[test]
    fn metadata_parsing() {
        let meta: Value = serde_json::from_str(
            r#"{"packages":[
                {"name":"bidcad-doc","dependencies":[
                    {"name":"bidcad-geom","kind":null,"path":"/x/crates/geom"},
                    {"name":"serde","kind":null},
                    {"name":"proptest","kind":"dev"}]},
                {"name":"bidcad-geom","dependencies":[]}
            ]}"#,
        )
        .unwrap();
        let g = from_metadata(&meta).unwrap();
        assert_eq!(g.len(), 2);
        let doc = g.iter().find(|c| c.name == "bidcad-doc").unwrap();
        assert!(doc.deps[0].workspace && !doc.deps[1].workspace);
        assert_eq!(doc.deps[2].kind, Dev);
        assert!(check(&g).is_empty());
        assert!(from_metadata(&serde_json::json!({})).is_err());
    }
}
