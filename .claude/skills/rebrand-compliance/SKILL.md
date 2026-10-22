---
name: rebrand-compliance
description: Use when importing, renaming or reviewing anything derived from the source repository, when adding any asset, string, URL, package metadata or doc, and when working on `cargo xtask branding`, `cargo xtask assets` or `cargo xtask notices`. Ensures zero third-party branding in the product while keeping the legally required notices in LICENSES/ only.
---

# Rebrand Compliance

Owner rule: the product contains **no credits or branding of the source project's authors**. Legal licence notices are kept
only in `LICENSES/THIRD_PARTY_NOTICES.md`, never in the UI, README, docs or marketing. (plan.md §2.5, §10.6, §10.7)

The source repository is `/media/dikay/Disco F/cadcraft` and is **read-only**: never edit, build in, or write files there.
All greps below are `grep`/`rg` reads against it. Do not copy anything from it that is on the "never copy" list (section 3).

---

## 1. What to search (case-insensitive)

Concrete list derived from grepping the source repo (ArtCraft, getartcraft, storytold, storyteller, discord, CADCraft, cadcraft,
craft-libs, craft-fonts, craftrules). Treat each as a forbidden token in BidCad outside `LICENSES/`.

| Category | Patterns (use `grep -rniE`) | Where they were found in the source |
|---|---|---|
| Old product name | `cadcraft`, `cad craft`, `cad-craft`, `CADCraft Stroke` | everywhere: crate names (`cadcraft-*`), `apps/cadcraft`, identifiers `cadcraft_*`, strings, workflows, packaging |
| Parent brand / company | `artcraft`, `art craft`, `getartcraft`, `storytold`, `storyteller`, `story teller`, `storyteller.ai` | `ATTRIBUTION.md`, `README.md`, About dialog (`ui-egui/src/dialogs.rs`), i18n TSVs, `desktop_theme.rs`, `native_menu.rs`, `build.rs`, workflows, packaging |
| Sister products | `designcraft`, `effectcraft`, `filmcraft`, `lightcraft`, `pdfcraft`, `photocraft`, `\b[a-z]+craft\b` (review each hit) | website link lists in README/About |
| App/bundle ids | `ai\.storyteller`, `ai.storyteller.cadcraft` | `packaging/linux/*.desktop`, `*.metainfo.xml.in`, flatpak manifests, `windows/cadcraft.wxs`, `main.rs` |
| Websites | `getartcraft\.com`, `artcraft\.ai`, any `https?://` containing a pattern above | README, About, metainfo, nfpm.yaml |
| Community links | `discord`, `discord\.gg`, `discord\.com` | About window, native menu, all 15 i18n TSVs |
| External git deps | `craft-libs`, `craft-docpath`, `craft-ui`, `craft-fonts`, `storytold/` (org in git URLs), `github\.com/storytold` | `Cargo.toml`, `Cargo.lock`, `crates/engine/Cargo.toml`, workflows |
| Contributor credit files | `craftrules`, `contributors`, `people.toml`, `contributors.json`, `credits`, `ATTRIBUTION`, `AUTHORS`, `Thanks to`, `Made by` | `contributors/**`, `docs/contributors.md`, `ui-egui/src/credits.rs`, `ui-egui/build.rs`, `docs/localization-parity.md` |
| Brand folders/files | `docs/brand`, `assets/app-icon`, `*logo*`, `*mark*`, `LICENSE-brand.txt`, `packaging/**` | `docs/brand/artcraft-*.svg/png`, `assets/app-icon`, `packaging/{linux,macos,windows,web}`, `icons.sh` |
| About-window credits | `About`, `credits`, `version_string`, `BUILD_SHA`, `copyright`, `Copyright (c)` in UI/strings | `dialogs.rs`, `credits.rs` |
| Packaging metadata | `nfpm`, `metainfo`, `.desktop`, `flatpak`, `wxs`, `Info.plist`, `bundle identifier`, `homepage`, `repository`, `authors` in `Cargo.toml`/`package.json` | `packaging/**`, `apps/*/Cargo.toml` |
| Env var prefixes | `CADCRAFT_`, `CRAFT_` (e.g. `CADCRAFT_CONFIG_DIR`, `CADCRAFT_LOCALE`, `CADCRAFT_CONTROL_PORT`, `CADCRAFT_BUILD_SHA`, `CADCRAFT_NO_NATIVE_MENU`, `CRAFT_FONTS_DIR`) | engine, apps, xtask, build scripts, tests |
| Config/paths | `.cadcraft`, `cadcraft.toml`, `~/.config/cadcraft`, `Application Support/CADCraft` | engine config code |
| CI | `uses: storytold/`, `artcraft` in workflow names, release workflows | `.github/workflows/*` (not copied at all) |
| Agent docs | `AGENTS.md`, `CLAUDE.md`, `ROADMAP.md` of the source | root docs (not copied; BidCad writes its own) |

Reproduce the survey (read-only) when planning a purge task:

```bash
SRC="/media/dikay/Disco F/cadcraft"
for p in ArtCraft getartcraft storytold storyteller discord CADCraft cadcraft craft-libs craft-fonts craftrules; do
  echo "== $p"; grep -rIil --exclude-dir=target --exclude-dir=node_modules --exclude-dir=.git "$p" "$SRC" | head -30
done
grep -rhoIE --exclude-dir=target --exclude-dir=.git 'https?://[A-Za-z0-9./_-]*(discord|artcraft|storyteller|storytold)[A-Za-z0-9./_-]*' "$SRC" | sort -u
grep -rhoIE --exclude-dir=target --exclude-dir=.git '\bCADCRAFT_[A-Z_]+|\bCRAFT_[A-Z_]+' "$SRC/crates" "$SRC/apps" "$SRC/xtask" | sort -u
```

Search BidCad itself with the same patterns (excluding `LICENSES/`):

```bash
cd "/media/dikay/Disco F/BidCad"
grep -rniIE 'cadcraft|cad[ -]craft|artcraft|getartcraft|storytold|storyteller|discord|craft-libs|craft-fonts|craftrules|craft-docpath|craft-ui|CRAFT_' \
  --exclude-dir=.git --exclude-dir=target --exclude-dir=node_modules --exclude-dir=LICENSES . | head -50
```

Beyond text: also check file and directory names (`find . -iname '*craft*'`), binary assets (PNG/ICO metadata with `exiftool` or `strings`),
`Cargo.lock`/`pnpm-lock.yaml` (package names/URLs), git remotes, generated outputs (DXF `$ACADVER` comments, SVG `<title>`, PDF
`/Producer`, `/Creator`), wasm custom sections, HTTP headers (`Server`, `X-Powered-By`), `User-Agent` strings and `window.__` names.

---

## 2. Replacement table

| Old | New |
|---|---|
| `CADCraft` (display name) | `BidCad` |
| `cadcraft` (lowercase word) | `bidcad` |
| `cadcraft-<crate>` (crate/package names) | `bidcad-<crate>` |
| `cadcraft_` (identifiers, module/file prefixes) | `bidcad_` |
| `CADCRAFT_` (env vars) | `BIDCAD_` |
| `CRAFT_FONTS_DIR` | removed (runtime font registry; no build input) |
| `ai.storyteller.cadcraft` (app/bundle id) | `com.bidcad.app` |
| `CADCraft Stroke` (font name) | `BidCad Stroke` |
| `craft-docpath` | own `bidcad_engine::docpath` (P1.3) |
| `craft-ui` | removed with egui |
| `apps/cadcraft`, `apps/cadcraft-cli`, `apps/cadcraft-web` | dropped / `apps/cli` (`bidcad-cli`) |
| product website, Discord, sister-product links | removed entirely (no replacement unless the owner supplies BidCad URLs) |
| About-window credits / contributors | removed; About shows only BidCad name, version, build id |
| README/ROADMAP/AGENTS/CLAUDE of the source | not copied; BidCad writes its own |

Do a mechanical rename in a dedicated commit (`refactor: rename ...`), then fix semantics by hand: strings that merely mentioned the product
inside sentences (error messages, i18n) need rewriting, not blind substitution. Apply bulk replace with care for case variants:

```bash
# dry run first; do it per case variant
grep -rlI 'CADCraft' crates apps | head
sed -i 's/CADCraft/BidCad/g; s/cadcraft_/bidcad_/g; s/CADCRAFT_/BIDCAD_/g; s/cadcraft-/bidcad-/g' <reviewed file list>
```

Do not run `sed -i` on binary files, lockfiles (regenerate instead) or the `LICENSES/` folder.

---

## 3. What is legally required (and where)

Keep, but ONLY in `LICENSES/THIRD_PARTY_NOTICES.md`:
1. The inherited **MIT** copyright notice and permission notice (we elect MIT from the source's MIT OR Apache-2.0). It is a legal notice, not a credit; it must appear in copies/substantial portions. Copy the text exactly from the source `LICENSE-MIT` (the file is read-only; copy contents into the notices file, do not copy brand text).
2. Every dependency's licence text/notice as its licence demands (MIT, Apache-2.0 incl. NOTICE files, BSD, ISC, Zlib, Unicode-3.0, OFL-1.1 for fonts).
3. The **MPL-2.0** notice for `acadrust` (used unmodified, server only): licence text and a pointer to the unmodified source (crates.io/repository URL of the crate itself).

Generated by `cargo xtask notices` (from `cargo metadata` + `cargo deny`/licence data + the pnpm licence report + a curated `LICENSES/inherited/` set).
Never hand-edit the generated file; edit the generator or the curated inputs.

Never place in the UI, README, docs, metadata, DXF/PDF producer strings, marketing, or code comments: author credits, "based on", "powered by",
"fork of", contributors, thanks, links to the source project, its Discord or website. Code comments must not name the source project either.
Do not claim BidCad's own licence is MIT/Apache; BidCad's licence for new code is an owner decision (plan.md §11); default is proprietary.

---

## 4. `cargo xtask branding` — design

Goal: the gate (stage 5) fails on any forbidden token outside `LICENSES/`.

- **Input:** tracked files from `git ls-files` (so it ignores `target/`, `node_modules/`, caches), plus the contents of the built `apps/web/dist` and wasm `.wasm` custom/data strings when present (`--dist` flag, run in the gate after the web build or in a later stage).
- **Patterns:** a case-insensitive deny list in `xtask/branding-denylist.txt` (one regex per line, comment lines `#`): `cadcraft`, `cad[ _-]?craft`, `artcraft`, `getartcraft`, `storytold`, `storyteller`, `discord`, `craft-(libs|fonts|docpath|ui)`, `craftrules`, `ai\.storyteller`, `CRAFT_FONTS_DIR`, plus any contributor names the owner lists. The list lives in the tool, not in the product docs; the xtask is a dev tool and not shipped.
- **Scopes scanned:** file contents (UTF-8 text; binary via a `strings`-style extraction for images/fonts/wasm), file and directory names, `Cargo.toml`/`package.json` metadata fields (`authors`, `homepage`, `repository`, `description`), lockfile package names and git sources.
- **Allow-list (exact, plan.md §2.5):** the path prefix `LICENSES/` (legal notices); the denylist file itself `xtask/branding-denylist.txt`; and the internal development-governance files that must name the source repository to direct the migration and are never shipped, packaged or served: `plan.md`, `REGLAS.md`, `TAREAS.md`, `BITACORA.md`, `CLAUDE.md`, `.claude/**`. Nothing else: no inline suppression comments, no per-file ignores elsewhere, no allow-list for tests/fixtures (fixtures must be synthetic).
- **Output:** one line per finding `path:line:col: pattern -> snippet`, exit code 1 if any finding, 0 otherwise. `--fix-suggest` prints the replacement table row. Deterministic ordering for stable logs.
- **Self-test:** unit tests with a temp tree (fixtures created at test time) proving: a hit in `README.md` fails; a hit in `LICENSES/THIRD_PARTY_NOTICES.md` passes; a hit in a path name fails; a hit inside a binary asset fails; case variants fail.
- **Failure policy:** no auto-pass for "legal reasons" anywhere but `LICENSES/`. If a legal notice must exist, it goes into the generated notices.

Complementary checks in the gate: `cargo xtask assets` (every non-code asset is listed and licensed), `cargo xtask notices --check` (generated file up to date).

---

## 5. Clean-room asset rules (plan.md §10.6)

BidCad never uses assets from Autodesk or any other vendor, nor from the source repo's brand/app-icon folders:

- NO vendor or source-project icons, logos, fonts, hatch patterns (`.pat`), linetype files (`.lin`), templates (`.dwt`/`.dxf` templates), help text, tooltips copied from manuals, screenshots, sample drawings.
- NO reading of GPL/LGPL/AGPL CAD sources (LibreDWG, LibreCAD, QCAD, FreeCAD, SolveSpace, OpenCASCADE).
- Every non-code asset is **original** (drawn in-house) or licensed **OFL / CC0 / permissive**, and has a row in `docs/assets.md`:

```markdown
| path | kind | origin (original/OFL/CC0/permissive) | author or source URL | licence | date added | notes |
```

- Fonts: OFL-1.1 only, kept with their licence texts in `LICENSES/`; bundled font families must not be renamed to look vendor-owned.
- Icons: the own SVG set in `packages/ui-kit/icons`; no icon libraries with attribution requirements.
- Hatch patterns and linetypes: authored from public geometric definitions (dash/gap numbers are not copyrightable but names/descriptions/file text copied from vendor files are avoided); provide original names where the dxf format does not mandate standard names (standard DXF names such as CONTINUOUS, HIDDEN, ANSI31 are format identifiers and may be used as identifiers only).
- Test fixtures: synthetic drawings generated by code (`cargo xtask sample`, proptest generators). No customer or vendor files.
- Command names/aliases are functional interface identifiers; prompts and help text must be written originally, not pasted from vendor documentation.
- The source repo's `assets/app-icon`, `docs/brand/**`, `packaging/**`, `contributors/**` are NEVER copied; BidCad draws its own icon.

`cargo xtask assets` fails when: a file under `apps/web/public`, `packages/*/assets`, `crates/**/assets` is not listed in `docs/assets.md`; a listed
file is missing; the licence column is not in the allowed set; a font lacks its licence file in `LICENSES/`.

---

## 6. Review checklist (every task that adds files, strings, deps, assets)

- [ ] `grep` for all denylist patterns over the changed files: zero hits outside `LICENSES/`
- [ ] No new file/dir name containing `craft` (unless a generic English word in a justified context, review each)
- [ ] Strings in Rust/TS/i18n mention only BidCad
- [ ] Env vars use `BIDCAD_`, ids use `com.bidcad.app`, crate names `bidcad-*`
- [ ] `Cargo.toml`/`package.json` metadata contains no foreign author, homepage or repository
- [ ] New dependency git sources are not the source project's org (avoid git deps; use crates.io releases)
- [ ] New assets are original/OFL/CC0/permissive and listed in `docs/assets.md`
- [ ] Generated outputs (DXF header comment, PDF producer, SVG title, HTTP headers) say BidCad or nothing
- [ ] `cargo xtask branding` and `cargo xtask assets` pass in the orchestrator's gate (agents may run them scoped: `cargo xtask branding` is cheap and allowed)
- [ ] Legal notices only in `LICENSES/THIRD_PARTY_NOTICES.md`, generated

## 7. Pitfalls

- Copying a file wholesale from the source "just to rename later": copy only what plan.md §6 P1.1 lists, then purge in the same task.
- Missing the plural/case variants (`Cadcraft`, `CadCraft`, `cad_craft`) and URL-encoded or split strings (`"Cad" + "Craft"`).
- Tests whose snapshots contain the old name or the stroke font name: regenerate snapshots after the rename (`cargo insta review`).
- Lockfiles still pointing at `git+https://github.com/storytold/...`: remove the dependency and regenerate the lock.
- Font family names embedded in font binaries or DXF STYLE tables (`CADCraft Stroke`).
- Leaving the MIT notice in the README "for safety": it belongs in `LICENSES/` only.
- Reading the source for behaviour is fine (porting code under its licence); reproducing its prose, README text or branding is not.
