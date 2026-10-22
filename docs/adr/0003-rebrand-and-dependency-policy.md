# ADR-0003: Rebrand and dependency-licence policy

- **Status:** Accepted
- **Date:** 2026-10-22
- **Related:** [plan.md](../../plan.md) §2.5, §10.6, §10.7, P1.1, P1.2, P1.6, P1.9 · [REGLAS.md](../../REGLAS.md) R-03, R-25, R-26, R-29, R-31; D-04, D-11, D-12 · [LICENSE](../../LICENSE)

## Context

- BidCad is the owner's own product, built by looking at the reference repository and creating something better (R-25). Its core is imported from that repository and renamed (plan P1.1, P1.2).
- Owner rules: no third-party credits and no third-party licence notices of any kind, anywhere (R-25, superseding the licence note of R-03); no AI-tool credits or AI tool/vendor names anywhere (R-26); no references to commercial CAD products (R-29). Drafting conventions are described neutrally and file-format byte sentinels that contain a product name are stored as byte arrays without the readable word (D-11).
- BidCad is proprietary: the root [LICENSE](../../LICENSE) (BidCad Proprietary License) forbids selling, redistributing or commercializing it (R-31). Every manifest declares it and nothing is published to crates.io or npm (D-12).
- Third-party dependencies remain third-party code. A copyleft licence would impose obligations that a proprietary product cannot accept, so licences must be checked even though no notices are published.
- `cargo xtask branding` must report zero findings on product surfaces (D-04); its scope is defined in plan §2.5.

## Decision

### A. Product identity
1. Every product surface shows only BidCad: UI (the About view shows name, version and build id only), README and docs, package and app metadata (no foreign authors, homepage or repository fields), generated outputs (DXF header comments, PDF producer and creator, SVG titles), HTTP headers (`Server`, `X-Powered-By`), wasm custom sections and global names.
2. No credits, notices, notice files, licence folders, copied copyright headers, "based on / powered by / fork of" statements, contributor lists or community links for the reference project or any third party (R-25).
3. No AI-tool credits: no credit trailers in commit messages, no "made by a tool" footers, no AI vendor or tool names in commits, docs or code (R-26).
4. No commercial CAD product or vendor names (R-29). Behaviour is described as "the desktop drafting convention" or "industry-standard behaviour" (D-11).
5. Renaming follows plan P1.2: crate prefix `bidcad-`, identifiers `bidcad_`, environment variables `BIDCAD_`, app id `com.bidcad.app`, stroke font "BidCad Stroke". The old-to-new replacement table lives in the agent tooling (the rebrand-compliance skill), outside product surfaces, because it must spell the old names.
6. Clean-room assets (plan §10.6): only original assets or assets under OFL-1.1, CC0-1.0 or a permissive licence. The asset register records, per file, the origin class (original, OFL, CC0, permissive), the SPDX licence identifier and the SHA-256 of the file, which is enough to prove licence safety; it records no author names, credits or links.

### B. Scope of `cargo xtask branding`
- **Inputs:** every tracked file (`git ls-files`), plus build outputs when present (`--dist`: the built web app and the wasm modules' strings and custom sections).
- **Surfaces checked:** file contents (text, and strings extracted from binary assets, fonts and wasm), file and directory names, manifest metadata fields, lockfile package names and sources; in the gate, also the commit messages on `main`.
- **Directories and files scanned (plan §2.5):** `crates/`, `apps/`, `packages/`, `e2e/`, `docs/`, `docker/`, `scripts/`, `xtask/`, `README.md`, assets, i18n catalogs, package and app metadata.
- **Patterns:** case-insensitive regular expressions kept only in `xtask/branding-denylist.txt`. That file is the only place they are spelled out; product documents, this ADR included, name the categories, never the tokens. Categories: the reference project's names, company, sites, community links, organisation names, app ids, contributors and environment-variable prefixes; commercial CAD product and vendor names; AI credit trailers and footers and every AI vendor or tool name R-26 lists.
- **Exclusions (exact and complete):** the denylist file itself; the internal development-governance files listed in plan §2.5, which must name the reference repository to direct the migration and are never shipped; the agent-tooling directory. No inline suppression comments, no per-file or per-directory ignores elsewhere, no exemption for test fixtures (fixtures are synthetic).
- **Output and behaviour:** one line per finding (`path:line:col: category -> snippet`), deterministic order, exit status 1 on any finding. The xtask has self-tests on temporary trees (a hit in `README.md` fails, a hit in an excluded governance file passes, a hit in a path name fails, a hit inside a binary asset fails, case variants fail).

### C. Dependency-licence policy
1. **Purpose.** The licence check exists only to keep BidCad free of copyleft obligations. It never produces, stores or publishes notices.
2. **Allow-list** (Rust through `cargo deny` `[licenses]`; npm through `pnpm licenses list --prod`): MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib and Unicode-3.0 for code; OFL-1.1 for fonts only; CC0-1.0 for data and assets. A new entry must be a permissive licence and is added by amending this ADR.
3. **Denied:** GPL, LGPL and AGPL of any version; SSPL; BUSL and other source-available or non-commercial terms; unknown or missing licences. Sources: crates.io and the npm registry only; no git or URL dependencies.
4. **Single MPL-2.0 exception: `acadrust`** (0.6.6, MPL-2.0 on crates.io), allowed only when all of these hold:
   - it is used **unmodified**: no patches, no vendoring, no fork;
   - it is a dependency of `bidcad-dwg` only, declared for non-wasm targets (as the reference's `crates/dwg/Cargo.toml` does), so it never enters the browser wasm;
   - it ships only in binaries that run under the owner's control (the server; the owner's own CLI use).

   Rationale: MPL-2.0 is file-level copyleft. BidCad's code lives in separate files, so the product is a "Larger Work" that may be distributed under terms of our choice (MPL-2.0 §1.7, §3.3). MPL-2.0 obligations attach to distribution (§3.1, §3.2) and it has no network-use clause, so running the server as an owner-operated service is not distribution. Distributing a binary that contains `acadrust` (a downloadable CLI, a container image, a desktop install) would require making its source available and telling recipients how to obtain it (§3.2(a)), which is a notice that R-25 excludes. Therefore any build meant for distribution leaves DWG support out, unless the owner decides otherwise first.
5. **Own manifests:** Cargo `license = "LicenseRef-BidCad-Proprietary"` with `license-file = "LICENSE"`; npm `"license": "UNLICENSED"` and `"private": true` (D-12). The npm licence check excludes BidCad's own workspace packages by name, since `UNLICENSED` is correct for them and denied for third parties.
6. **Fonts:** OFL-1.1 fonts are bundled unmodified. OFL-1.1 lets the required copyright and licence travel in the font file's machine-readable metadata; that embedded metadata is left intact (altering it would create a modified font). No separate notice files and no UI credits are added.

## Alternatives considered

| Alternative | Why rejected |
|---|---|
| Ship a third-party notices file or an "open-source licences" page | Forbidden by R-25 (which superseded the earlier licence note of R-03). |
| Allow LGPL dependencies through dynamic linking | Wasm and Rust binaries link statically; LGPL relinking obligations cannot be met in a proprietary bundle. |
| Allow MPL-2.0 in general | Every MPL file pulled in carries file-level obligations on distribution; one audited, server-only, unmodified exception is the most we accept. |
| Patch or fork `acadrust` | Modified MPL files must be published under MPL-2.0 (§3.1). If DWG support needs changes, the path is BidCad's own clean-room DWG code from public format knowledge (plan P9.6 decides when). |
| Branding check as an ad-hoc CI grep | Misses names inside binaries, file names, manifest metadata and lockfiles, and has no exact allow-list or self-tests. |
| Per-directory allow-lists or inline suppressions | Each exception erodes the guarantee; only the governance and tooling files that must name the reference are excluded. |
| Spell the denied tokens in this ADR or other docs | `docs/` is scanned, so the ADR itself would fail the check; the list belongs to the tool. |

## Consequences

- The import (P1.1) is followed by a dedicated purge (P1.6) and the check runs in gate stage 5 on every merge; agents must never write a denied token on a product surface, including commit messages.
- DWG is converted on the server only (plan P6.2); offline sessions cannot open DWG files.
- The asset register format above replaces the "author or source URL" column described in plan §10.6 and the rebrand-compliance skill (proposed follow-up).
- One file outside the scanned scope already names an AI tool in a comment (the root `.gitignore`); R-26 says "anywhere", so it is reported as a follow-up rather than exempted.

## Verification

- `cargo xtask branding` reports zero findings (gate stage 5), and its self-tests pass.
- `cargo deny check licenses bans sources` is green; `cargo tree -p bidcad-wasm -i acadrust --target wasm32-unknown-unknown` finds nothing (to be automated as an xtask check); `pnpm licenses list --prod` stays within the allow-list.
- The gate scans `git log --format=%B main` for AI credit trailers.
- Release checklist (plan P12.6): extract strings from the built web app and wasm modules and check them against the denylist categories; inspect DXF, PDF and SVG outputs and HTTP response headers for producer or server strings.

## References

- [REGLAS.md](../../REGLAS.md) R-03, R-25, R-26, R-29, R-31; D-04, D-11, D-12; [plan.md](../../plan.md) §2.5, §10.6, P1.9; [LICENSE](../../LICENSE).
- Mozilla Public License 2.0, §1.7, §3.1, §3.2, §3.3: `https://www.mozilla.org/en-US/MPL/2.0/`.
- SIL Open Font License 1.1, conditions 2 and 3: `https://openfontlicense.org/open-font-license-official-text/`.
- crates.io API, 2026-10-22: `acadrust` 0.6.6, licence MPL-2.0.
- Reference repository (read-only): `crates/dwg/Cargo.toml` (`acadrust` under `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]`).
