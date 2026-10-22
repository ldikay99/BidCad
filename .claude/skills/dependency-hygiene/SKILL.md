---
name: dependency-hygiene
description: Use when adding, upgrading, auditing or removing any Rust crate or npm package, when editing Cargo.toml, package.json, deny.toml or lockfiles, and when preparing the supply-chain stages of the gate. Keeps every dependency on the latest stable release, vulnerability-free, licence-compliant and justified.
---

# Dependency Hygiene

Owner rule: libraries are always the latest stable, with no known vulnerabilities, code always current and working, no excuses.
No PHP, no Next.js. plan.md §3 lists the pinned choices and versions (checked 2026-10-22) and §10.4 the upgrade discipline:
latest stable, pinned in lockfiles, audited, licence-checked, no unmaintained crates/packages, upgrades in dedicated `deps:` commits with the gate green.

Who does what: the `dependency-manager` agent (sonnet) performs bumps and audits in its own worktree with scoped checks; the
orchestrator runs the full gate (stage 6 and 7) before merge/push. A specialist that needs a new dependency asks via the brief's
"New/changed dependencies" section and follows section 5 below before adding it.

---

## 1. Check what is latest

Always verify against the registry at the time of the task; the versions in plan.md are a snapshot.

### Rust

```bash
cargo search <crate> --limit 1                 # latest published version (one line)
cargo outdated -R --workspace                  # root deps only; if `cargo outdated` is installed (cargo install --locked cargo-outdated)
cargo update --workspace --dry-run             # what a lockfile refresh would change within semver ranges
cargo tree -d                                  # duplicated versions of the same crate (bloat, risk)
cargo tree -i <crate>                          # who pulls this crate in
cargo metadata --format-version 1 --no-deps | jq -r '.packages[] | "\(.name) \(.version)"'
rustc --version; cargo --version               # toolchain pinned in rust-toolchain.toml; check https://releases.rs for latest stable
```

Fallback without cargo-outdated: `curl -s https://crates.io/api/v1/crates/<crate> | jq -r '.crate.max_stable_version'`
(set a User-Agent header as crates.io requires: `-A "bidcad-dependency-check"`). `max_stable_version` excludes pre-releases.

### npm / pnpm

```bash
npm view <pkg> version                         # latest dist-tag
npm view <pkg> dist-tags --json | cat
pnpm outdated -r                               # workspace-wide: current / wanted / latest
pnpm outdated -r --format json | jq .          # machine-readable
pnpm why <pkg> -r                              # who depends on it
pnpm dedupe --check                            # lockfile duplication
node --version; pnpm --version                 # Node 24 LTS, pnpm per plan
```

"Latest stable" means the highest non-prerelease version of the maintained line. Do not adopt `-alpha/-beta/-rc/-next/-canary` unless
the owner approves in writing (then record it in REGLAS.md as an exception with date). For Node use the current LTS line.

---

## 2. Upgrade procedure (dedicated `deps:` commit)

1. In a dedicated worktree/branch (`agent/<task-id>`), start from a clean tree and a green scoped baseline.
2. Bump in small, coherent groups (e.g. `wgpu` family together, `tokio`/`axum`/`tower-http` together, `vite`+`@vitejs/plugin-react`, `react`+`react-dom`+types). One group per commit.
3. Rust:
   ```bash
   # edit version requirements in [workspace.dependencies] of the root Cargo.toml (single source of truth)
   cargo update -p <crate> --precise <ver>     # or: cargo update <crate>
   cargo check -p <affected-crate> --all-targets --locked
   ```
   npm: `pnpm up -r <pkg>@latest` (or edit `package.json` then `pnpm install`), commit `pnpm-lock.yaml`.
4. Fix breakages immediately (API changes, deprecations). Do not pin an old version to dodge work, and do not add `#[allow(deprecated)]` as a fix.
5. Read the changelog/release notes for breaking changes and security fixes; mention notable ones in the commit body.
6. Scoped checks by the agent (never the full gate): `scripts/test-scope.sh rust <crate>` for each affected crate, `scripts/test-scope.sh ts <package>`; plus the supply-chain tools below (they are allowed; they are not the gate).
7. Commit message:
   ```text
   deps: bump wgpu 30.0.0 -> 30.0.1

   Reason: <security fix | latest stable | needed by X>. Breaking changes handled: <...>.
   Audit: cargo deny OK, cargo audit OK.
   ```
8. Hand off to the orchestrator, who merges and runs the full gate (cargo deny/audit/machete, pnpm audit, wasm build, bundle size, E2E).
9. A dependency that cannot be upgraded to latest because upstream lags is documented in `docs/adr/` (or the commit body) with the blocking issue, the version we are on, a re-check date, and is tracked as a task in `TAREAS.md`. "No excuses" means the exception needs a real technical reason and an owner-visible record.

---

## 3. Rust supply-chain tools

### cargo deny (`deny.toml`)

```bash
cargo deny check                   # advisories, bans, licenses, sources
cargo deny check licenses
cargo deny check advisories
cargo deny list                    # licences present
```

`deny.toml` (root) must contain at least:

```toml
[advisories]
version = 2
yanked = "deny"
ignore = []                         # empty; every exception needs an id, reason and expiry date in a comment

[licenses]
version = 2
confidence-threshold = 0.93
allow = [
  "MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib", "Unicode-3.0",
  "OFL-1.1",                        # fonts only
]
exceptions = [
  # MPL-2.0 allowed ONLY for acadrust, which is used unmodified and only by the server/dwg crate
  { allow = ["MPL-2.0"], crate = "acadrust" },
]
# GPL-*, LGPL-*, AGPL-*, SSPL, BUSL, proprietary and unlicensed crates are denied (anything not in allow is denied)

[bans]
multiple-versions = "warn"          # raise to "deny" for crates we control
wildcards = "deny"
deny = [
  { crate = "openssl-sys" },        # prefer rustls
]

[sources]
unknown-registry = "deny"
unknown-git = "deny"                # no git dependencies
allow-registry = ["https://github.com/rust-lang/crates.io-index"]
allow-git = []
```

Rules: never add an exception to `[licenses].allow` for a copyleft licence; `acadrust` (MPL-2.0) must remain a dependency of
server-side crates only (`bidcad-dwg` is native/server) and must never be linked into the wasm. Check with
`cargo tree -p bidcad-wasm -i acadrust` (must say not found) after changes.

### cargo audit

```bash
cargo audit --deny warnings        # RustSec advisories against Cargo.lock (also flags unmaintained/yanked as warnings)
cargo audit fix --dry-run          # suggestion only, review
```
Fix by upgrading, or replacing the crate. Ignoring an advisory is allowed only when it does not affect our usage, with id, reason and expiry date in `deny.toml`/`audit.toml`, and logged in BITACORA.md.

### cargo machete (unused dependencies)

```bash
cargo machete                      # lists unused deps per crate
cargo machete --with-metadata      # more accurate, slower
```
Remove unused deps in the same change; a false positive is silenced with `[package.metadata.cargo-machete] ignored = ["name"]` plus a comment saying why.

Installation if missing (validate-and-install rule): `cargo install --locked cargo-deny cargo-audit cargo-machete cargo-outdated cargo-nextest`.

---

## 4. npm supply-chain tools

```bash
pnpm audit --prod                  # gate stage 7: production dependencies must have 0 vulnerabilities
pnpm audit --audit-level high      # also run on dev deps; fix or document anything >= moderate
pnpm licenses list --prod          # licence report (inputs to notices); must be within the same allow-list
pnpm install --frozen-lockfile     # CI/gate form; fails when the lock is out of date
```

- Frontend licence policy: same allow-list as Rust (MIT, Apache-2.0, BSD-2/3, ISC, Zlib, Unicode-3.0, OFL-1.1 fonts, CC0). Deny GPL/LGPL/AGPL, "UNLICENSED", unknown. `xtask notices` reads the pnpm report.
- Find unused: `pnpm dlx knip` (or `depcheck`) in a worktree; remove findings.
- Use `pnpm.overrides` only as a temporary patch for a transitive vulnerability, with a comment/ADR and a task to remove it.
- Do not add libraries with attribution requirements in the UI, icon/font libraries (plan §3.5), Next.js, PHP tooling, or `wasm-pack`/Trunk.

---

## 5. Lockfile discipline

- `Cargo.lock` and `pnpm-lock.yaml` are committed. Applications and workspace roots lock; never gitignore them.
- Gate and CI use `--locked` / `--frozen-lockfile`. If those fail, the lockfile was not committed with its change: fix the commit, do not drop the flag.
- Lockfile-only churn belongs in `deps:` commits. A feature commit that changes dependency versions silently is rejected in review.
- Tasks that touch the same lockfile are not run in parallel (see `parallel-agent-protocol`); the orchestrator merges them one at a time and regenerates the lock on conflict (`cargo update -w` / `pnpm install`), never hand-merges.
- Workspace dependencies: declare versions once in `[workspace.dependencies]` (Rust) and reference with `workspace = true`; in npm use a `catalog:` in `pnpm-workspace.yaml` for shared versions.
- Exact vs range: Cargo requirements use caret ranges of the latest minor (`"1.28"`); lockfile holds the exact version. npm uses exact or caret ranges consistently with the lockfile (`pnpm` saves `^` by default; keep it, or set `save-exact=true` for critical build tools).
- `rust-toolchain.toml` pins the stable toolchain version; bump it in its own `deps:` commit alongside `cargo clippy` warnings fixes.
- `.nvmrc`/`engines` and `packageManager` in `package.json` pin Node and pnpm versions.

## 6. wasm-bindgen lockstep

The `wasm-bindgen` crate version in `Cargo.lock` and the `wasm-bindgen` CLI used by `cargo xtask wasm` MUST be identical (the schema version is checked, mismatches fail at runtime or build).

```bash
grep -A1 '^name = "wasm-bindgen"$' Cargo.lock | tail -1       # crate version in the lock
wasm-bindgen --version                                         # CLI version
```

- `xtask wasm` verifies equality and fails with a clear message, printing the install command `cargo install --locked wasm-bindgen-cli --version <lock version>` (install if missing or different, per the install-if-missing rule).
- Bump crate and CLI together in one `deps:` commit; also keep `js-sys`, `web-sys`, `wasm-bindgen-futures`, `wasm-bindgen-test` and `serde-wasm-bindgen` compatible (they use the same release train).
- `wasm-opt` (binaryen) version is recorded in `xtask` constants/docs; bump deliberately and rerun size/perf budgets.
- Do not use `wasm-pack` (unmaintained; plan §3.5); call the CLI directly.
- After a bump: `cargo check --target wasm32-unknown-unknown` for the wasm crates, `cargo xtask wasm`, then `wasm-bindgen-test` in headless Chromium (scoped by the agent; the full run is the gate's).

---

## 7. Before adding any new dependency (mandatory checklist)

Put the answers in the handoff report ("New/changed dependencies") and the commit body. If any answer is "no" or "unknown", do not add it; write the code in-house or pick another crate.

1. **Necessity:** can std, an existing dependency or ~100 lines of own code do it? Prefer fewer dependencies.
2. **Maintenance status:** last release < 12 months (or declared complete and stable); recent commits/issues answered; not archived; no RUSTSEC "unmaintained" entry (`cargo audit` and https://rustsec.org); npm: not deprecated (`npm view <pkg> deprecated`), weekly downloads and maintainers sane.
3. **Licence:** in the allow-list (section 3); transitive deps too: `cargo tree -e normal --prefix none | sort -u` then `cargo deny check licenses`; npm: `pnpm licenses list`.
4. **Security:** no open advisories; unsafe usage reviewed for crates that parse hostile input; no build scripts doing network access; no install scripts on npm (`pnpm` blocks by default; allow only in `onlyBuiltDependencies` with justification).
5. **Size and wasm impact:** for crates in the wasm path or npm packages in the web bundle: measure before/after.
   ```bash
   cargo xtask wasm && ls -l packages/engine-client/dist/*.wasm       # before / after, raw and gzip/brotli
   cargo bloat --release --target wasm32-unknown-unknown --crates -n 20   # if cargo-bloat installed
   pnpm --filter web build && ls -l apps/web/dist/assets/*.js | sort -k5 -n | tail   # bundle budget
   ```
   Budgets are enforced by the gate (plan P12.1). Prefer default-features = false and enable only needed features. Avoid crates that pull `tokio`/`std::fs`/threads into wasm layers (layering rule §4.1: nothing below L5 depends on wgpu, web-sys, wasm-bindgen, axum, tokio, sqlx).
6. **wasm compatibility:** compiles for `wasm32-unknown-unknown` if used in a wasm-safe crate.
7. **Version:** latest stable at the time; check with section 1 commands; state the version in the commit.
8. **Duplicates:** `cargo tree -d` after adding; avoid a second copy of a crate already present at another major.
9. **Provenance:** crates.io / npm registry only; no git or URL dependencies; no names resembling known crates (typosquatting).
10. **Branding:** the dependency, its docs links and its metadata are not related to the source project's org (see `rebrand-compliance`).
11. **Records:** notices regenerate (`cargo xtask notices` adds its licence); `docs/adr/` entry for architecturally significant additions.

## 8. Removing or replacing a dependency

- Unused: `cargo machete` / knip; remove from the manifest, regenerate lock, run scoped tests.
- Unmaintained or vulnerable with no fix: open a task in `TAREAS.md`, replace with a maintained alternative or own code in a `deps:`/`refactor:` commit.
- After removal, run `cargo tree -i <crate>` to confirm it is gone from the graph and the lock.

## 9. Gate mapping (what the orchestrator runs)

| Gate stage | Command |
|---|---|
| 6 | `cargo deny check` · `cargo audit` · `cargo machete` |
| 7 | `pnpm install --frozen-lockfile` · `pnpm audit --prod` |
| 4 | wasm check + `cargo xtask wasm` (verifies bindgen lockstep) |
| 8 | web build with bundle size budget |
Specialists run only the checks relevant to their change (e.g. `cargo deny check licenses` for the crate they added) and report results.

## 10. Pitfalls

- Pinning to an old version "temporarily" and forgetting: always create a task and a re-check date.
- Bumping `wasm-bindgen` crate but not the CLI (or the reverse).
- Upgrading in the same commit as a feature; makes bisecting and review impossible.
- `cargo update` blindly in a feature branch: lock churn and unreviewed bumps; use `-p <crate>`.
- Ignoring an advisory without a documented reason and expiry.
- Enabling default features that drag in `std::fs`, threads or a second TLS stack.
- Using `pnpm audit` only for prod: dev tooling vulnerabilities (build chain) still matter; review them.
- Adding MPL-2.0 or LGPL crates "because it's fine": only `acadrust` (server) holds the MPL exception.
- Forgetting to regenerate `LICENSES/THIRD_PARTY_NOTICES.md` after dependency changes (`cargo xtask notices --check` fails in the gate).
