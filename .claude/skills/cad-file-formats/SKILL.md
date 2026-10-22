---
name: cad-file-formats
description: Use when working on bidcad-dxf, bidcad-io or bidcad-dwg - reading or writing DXF/DWG/SVG, adding an entity or table to the file mapping, DXF versions and code pages, preserving unmodelled data, size limits and hostile-file handling, PDF/SVG/PNG export and plotting, round-trip tests with synthetic drawings, or any question about what source material is allowed (clean-room rule).
---

# CAD file formats: bidcad-dxf, bidcad-io, bidcad-dwg

Plan references: §2.1, §2.4, §2.6, §5.7, P1.x, P6.x, P7.7, P9.5-9.6. Always combine with `rust-never-crash`
(every reader here parses hostile bytes). The reference implementation is in the source repository
(`/media/dikay/Disco F/cadcraft`, read-only): `crates/dxf`, `crates/io`, `crates/dwg`. Paths below are relative to
it; the renamed crates are `bidcad-dxf` (L0, standalone), `bidcad-io` (L3), `bidcad-dwg` (L3, native only).

## 0. Clean-room and provenance rules (read first, non-negotiable)

1. **Formats come from public specifications only**: the published DXF reference documentation and other
   openly published format documents (SVG, PDF, PNG, TrueType specs, gzip/deflate RFCs). Describe the spec
   section in a comment next to the code that implements a record ("per the DXF reference, HATCH boundary path
   types"). If a behaviour cannot be justified from a public document, observe it from a **synthetic file you
   wrote yourself**, not from another program's source.
2. **Never read, copy, port or "look at for reference" GPL/LGPL/AGPL code**: LibreDWG, LibreCAD, QCAD, FreeCAD,
   SolveSpace, OpenCASCADE and anything derived from them. If you have seen their code, tell the orchestrator and
   do not implement that part. Permissively licensed code (MIT/Apache/BSD/Zlib/MPL used unmodified as a dependency)
   is fine through `cargo`, with a `deny.toml` licence entry.
3. **DWG** is not implemented by us. It goes through the `acadrust` crate (MPL-2.0), **unmodified**, behind the
   byte-level API of `bidcad-dwg` (nothing else in the workspace sees its types), **native only**
   (server, CLI, tests): on wasm32 `bidcad-dwg` compiles to stubs that return
   "DWG files can't be opened in the web build yet; save as DXF". Never vendor, patch or fork acadrust; fix problems
   by working around them in our bridge code (the source repairs merged table cells and table-style flags that way) or
   reporting upstream. A different DWG route needs an ADR and a licence review.
4. **No commercial-application artefacts in the repository**: never commit a file produced by the commercial reference
   application (its DXF/DWG/PDF/CTB/PAT/LIN/SHX/templates/icons/fonts/screenshots), even "just as a fixture", and never copy
   its help text, hatch patterns, linetype definitions or default templates. Names of installed files may be listed
   for orientation but their content is never read into the repo. Test data is **synthetic**: generated in code or
   hand-written minimal DXF text. A real-file corpus, if the owner licenses one, lives outside this repository and is
   only used by an opt-in test that is skipped when the corpus path is absent.
5. `cargo xtask assets` fails on any binary/non-code file not listed in `docs/assets.md`; `cargo xtask branding` fails on
   vendor names in code and docs (formats' own keywords such as `ACAD_*` dictionary names and `AcDb*` subclass markers
   are format identifiers, not branding, and are allowed where the specification requires them).

## 1. Architecture of the three crates

```
bytes --bidcad_dxf::parse--> Vec<Tag{code, Value}> --sections()/records()--> bidcad_io::dxf_read --> Drawing (bidcad-doc)
Drawing --bidcad_io::dxf_write::tags(d, Version)--> Vec<Tag> --write_ascii_as/write_binary--> bytes
DWG bytes --bidcad_dwg::dwg_to_dxf_noted--> DXF bytes --(same DXF reader)--> Drawing        (read)
Drawing --dxf_write::dwg_bridge(d, version) (R2000 DXF text)--> bidcad_dwg::dxf_to_dwg_as(.., code) --> DWG bytes (write)
```

### 1.1 `bidcad-dxf`: tags only
- `Tag { code: i32, value: Value }`, `Value::{Str, Real, Int, Bool, Hex}`; `kind_of(code)` gives the value kind of a group code per
  the specification's code ranges. Constructors `Tag::s/f/i/new`; accessors `str()`, `f64()`, `i64()`.
  `Value::as_f64` returns `0.0` for non-finite reals and unparsable strings: **a group value is never NaN/inf in the model**.
- `parse(bytes)` auto-detects binary DXF (`is_binary`: the binary-DXF sentinel (`BINARY_SENTINEL`)) vs ASCII; ASCII goes through
  `codepage::decode_ascii_file` first; `parse_ascii(&str)`, `parse_binary(&[u8])`, `parse_with_limit(bytes, max_tags)`.
- `MAX_TAGS = 50_000_000` -> `DxfError::TooLarge { tags, limit }` (checked while reading, never after allocating).
- `sections(&tags) -> Vec<Section{name, tags}>`, `records(&tags) -> Vec<(type_name, Vec<Tag>)>` (split on group 0).
- Writing: `write_ascii_as(tags, utf8)`, `write_binary(tags, utf8)`, `format_real(f64)` (shortest round-trip text; never writes
  `NaN`/`inf`).
- `Version::{R2000, R2004, R2007, R2010, R2013, R2018}` with `ALL`, `code()` (`AC1015`..`AC1032`), `year()`, `parse("2018"|"R2018"|"AC1032")`,
  `for_acadver(code)` (maps any `$ACADVER`, including unknown or future ones, to the nearest version we write: `..1018`->R2000, ... `_`->R2018),
  `utf8()` (>= R2007). **Default and "current" version: R2018.**
- Depends on nothing in the workspace (layer rule: standalone).

### 1.2 `bidcad-io`: model mapping
Public API (`crates/io/src/lib.rs`): `read(bytes, name) -> Result<Drawing>` (format by content: DWG magic `AC10dd`, else by extension:
`svg|svgz` -> `svg_read`, `dxf|""` -> `dxf_read`; unknown extension with > 4 bytes is tried as DXF), `write(d, name)`,
`write_with(d, name, &SaveOptions{version, binary})`, `write_framed(d, name, window)`, `read_dxf`, `write_dxf`, `save_version(d)`,
`entity_groups`/`entity_from_groups` (the `EntityCodec` that AutoLISP `entget/entmake/entmod` use), `png`, `png_framed`, `png_view`,
`pdf`, `pdf_sheets`, `pdf_items`, `plot` / `plotter::plot(d, space, &Value)`, `svg::export*`, `check_window`, `is_image`.
`IoError::{Format(String), Unsupported(String)}` (thiserror).

Module map: `dxf_read.rs` (+ `dxf_read/mtext_dxf.rs`; the main `read(bytes)` walks HEADER, CLASSES, TABLES, BLOCKS, ENTITIES, OBJECTS),
`dxf_write.rs`, `dxf_table.rs` (table styles), `dxf_ext.rs` (extension data: layer states, plot styles, constraints, annotative, `HANDSEED_KEY`),
`dxf_mline.rs`, `dxf_mleader.rs`, `dxf_image.rs`, `dxf_region.rs`, `dxf_xref.rs`, `dxf_raw.rs` (unmodelled data), `svg.rs`/`svg_read.rs`, `pdf.rs`
(+`pdf/fonts.rs`), `plotter.rs`. Compression uses `miniz_oxide` (pure Rust, wasm-safe); XML uses `quick-xml`.

## 2. Reader rules

- **One pass over tags, tolerant by default, strict on bounds.** An unknown record type is not an error: it is kept as `Unknown`/`foreign`
  data (section 4) and counted in `Drawing::skipped_records`. A malformed *value* in a known record falls back to the group's default
  (e.g. radius 0 -> the object is dropped with a note, not a panic).
- **Every count has a cap** (constants live next to the code; copy the style): `MAX_OBJECTS = 1_000_000` and `MAX_XDATA_GROUPS = 16_384`, `MAX_DEPTH = 64`,
  `MAX_HANDLE = 1 << 48` (`dxf_raw`); `MAX_HATCH_SOURCES = 4096`, `MAX_PATTERN_LINES = 1024`, `MAX_PATTERN_DASHES = 256`, `MAX_VPORT_TILES = 64`,
  `MAX_CELLS = 1_000_000` (`dxf_read`); `MAX_PARAMS`, `MAX_STYLES = 10_000` (`dxf_mline`); `MAX_ROOTS = 256`, `MAX_LINES = 4096`, `MAX_VERTICES = 100_000`,
  `MAX_ATTRIBS = 4096` (`dxf_mleader`); `MAX_CLIP = 100_000` (`dxf_image`); `MAX_PLOT_STYLE_TABLES = 1000`, `MAX_PLOT_STYLE_NAMES = 100_000`,
  `MAX_XDATA_ITEMS = 4096`, `MAX_PAYLOAD = 64 << 20`, `MAX_CONSTRAINTS = 1_000_000`, `MAX_LAYER_STATES = 100_000` (`dxf_ext`); SVG: `MAX_DECOMPRESSED = 64 << 20`,
  `MAX_ELEMENTS = 500_000`, `MAX_PATH_SEGMENTS = 100_000`, `MAX_CURVE_POINTS = 100_001`, `MAX_LAYERS = 256`, `MAX_TRANSFORM_DEPTH = 64`, `MAX_ARC_CHORDS = 10_000`
  (SVGZ inflate uses `decompress_to_vec_with_limit`: a gzip bomb fails cleanly); PDF: `MAX_PAGES = 256`, `MAX_SHEET_MM = 5080`, `MAX_LAYERS = 4096`, `MAX_LINKS = 10_000`,
  `MAX_URL = 2048`. Hitting a cap is an error or a **noted** omission, never a silent one.
- **Size limits at the edges**: DXF group count (above); DWG `Limits::DEFAULT { max_dwg_bytes: 512 << 20, max_dxf_bytes: 1 << 30 }` (input checked before the reader
  runs, DXF output checked **while written** by a `CappedWriter`, so a runaway conversion stops at the limit); browser builds use a lower configurable byte cap (wasm32
  has a 4 GB address space and parsing multiplies size several times). Server uploads are capped by the upload limit before the engine sees them.
- **Handles**: every handle the file uses is reserved (`d.bump_handseed(h)`) before anything new gets one, because `$HANDSEED` may be lower than real handles. Duplicate or
  dangling handles must not panic; dangling references are dropped (reactor lists, dictionaries) or written as `0`.
- **Recursion**: block inserts, nested dictionaries, ownership chains are depth-bounded (`MAX_BLOCK_DEPTH = 16` in doc, `MAX_DEPTH = 64` in `dxf_raw`); a block that inserts
  itself must not hang (test below).
- **Numbers**: use the finite-checking accessors; clamp enumerations (spline degree, polyline vertex flags); coordinates beyond a sane range (|v| > 1e12, see
  `MAX_WINDOW_COORD`) in an *export window* are refused by `check_window`.
- **Notes**: things left out are reported in `Drawing::read_notes` (shown to the user after open): DWG records skipped by the failsafe reader (count + types), orphaned DGN line
  style components, etc. "A partial read never passes for a complete one."
- **After read**: `read` returns a drawing that the renderer, `extents` and the engine may touch without further validation: reject or repair here, not downstream.

## 3. Writer rules, versions and code pages

- **DXF versions R2000-R2018** (`Version`). `write(d, name)`/`write_with` default to the drawing's own version (`save_version(d)`: `$ACADVER` mapped by
  `Version::for_acadver`, **R2018 for new drawings**); `SaveOptions { version: Option<Version>, binary: bool }`; binary applies to DXF only (`binary` with another
  extension is an error). The R2000 text (`write_dxf`) is also the input of the DWG bridge.
- **Encoding**: R2007+ (`Version::utf8()`) writes UTF-8. Older versions keep text in the `$DWGCODEPAGE` code page, which we avoid: non-ASCII characters are written as
  `\U+XXXX` escapes. Reading old files uses `codepage::decoder(name)` for `ANSI_1252`, `ANSI_874`, `ANSI_932` (Shift-JIS), `936` (GBK), `949` (EUC-KR), `950` (Big5),
  `ANSI_1250..1258`, `ISO8859_*`, `DOS437/850/852/866`, `MACINTOSH` through `encoding_rs`, with built-in DOS tables; **decoding never fails** (invalid bytes -> U+FFFD,
  line structure survives); an unknown code page falls back to `ANSI_1252`; a valid UTF-8 file wins whatever the header says; `\M+nXXXX` multi-byte escapes (East Asian)
  and the Shift-JIS trailing-backslash case are handled (tests `reads_text_in_its_code_page`, `shift_jis_backslash_trail_byte_is_not_an_escape`,
  `hostile_multibyte_never_panics`). Do not call `String::from_utf8(...).unwrap()` anywhere; use `from_utf8_lossy` or the decoder.
- **Numbers on output** go through `format_real`; refuse or sanitise non-finite values before they reach the tag list (a DXF containing `NaN` or `inf` is
  silently changed on reopen; the engine's `refuse_non_finite` normally prevents it, the writer must not rely on that).
- **Handles on write**: new objects get handles above everything kept (`foreign` objects are renumbered above the written ones). A drawing written by us carries its own
  next-handle record (`HANDSEED_KEY` in the named object dictionary), so its numbering is deterministic on reopen.
- **Determinism**: output bytes depend only on the drawing (sorted iteration, no clock, no random ids except where the format requires a GUID: derive it from the
  drawing content or accept the field in tests via a fixed seed). Round-trip and golden tests rely on it.
- **DWG write** = write R2000 DXF -> `bidcad_dwg::dxf_to_dwg_as(dxf, version_code)`; without an explicit version, at least R2004 (R2000 DWG has no true colour, transparency,
  table styles or gradients, so defaults must not lose them). Writable DWG versions: `bidcad_dwg::VERSIONS` (AC1015, AC1018, AC1021, AC1024, AC1027, AC1032).

## 4. Preserving unmodelled data (`dxf_raw`)

Anything the model does not understand must survive open -> save, otherwise saving destroys other programs' data. `dxf_raw::read` keeps, in `Drawing::foreign`
(`foreign::{Foreign, ForeignExtra, ForeignKey, ForeignObject}`, with `RawTag`/`Unknown` entities in the model): entities and objects of unknown types, other applications' xdata,
extension dictionaries, persistent reactors, colour-book colours, XRECORDs, DICTIONARYVARs, layer states, hyperlinks. `dxf_raw::finish` runs over the finished tag list:
places unknown entities among the written ones, re-attaches data to the records that still exist, and rewrites each reference to the thing that now has the role it named
(a reference to something deleted becomes `0` or is dropped; objects whose owner is gone go with it).
Rules when you add support for a new object/entity kind:
1. Model it in `bidcad-doc`, read it in `dxf_read*`, write it in `dxf_write`/`dxf_ext`, and **add its dictionary key / xdata application to the "modelled" lists** so the raw
   layer stops keeping a stale copy: `MODELLED_KEYS` (named-object-dictionary entries we write ourselves, plus every key that starts with our own application prefix),
   `MODELLED_XDICT_KEYS` (extension-dictionary entries: dimension associativity, draw order, annotation scale contexts), `OWN_APPS` (xdata applications we read and write).
   Forgetting this duplicates the object on save.
2. Add the round-trip test (section 6) and the "unknown data still survives" case.
3. Keep raw data bounded (`MAX_OBJECTS`, `MAX_XDATA_GROUPS`, `MAX_DATA_STORE_GROUPS = 1 << 26`, `MAX_DEPTH`).
4. Known remaining gap (plan §2.6, P9.6): DWG save drops unmodelled content because it goes through our DXF; closing it is a tracked task, not a quiet workaround.

## 5. DWG on the server/CLI (bidcad-dwg)

- API (native): `dwg_to_dxf(bytes)`, `dwg_to_dxf_with(bytes, Limits)`, `dwg_to_dxf_noted(bytes, Limits) -> (dxf_bytes, notes)`, `dxf_to_dwg(dxf)`, `dxf_to_dwg_as(dxf, "AC1032")`;
  `is_dwg(bytes)` (magic `AC10` + two digits), `version(bytes)`, `VERSIONS`, `Limits`.
- The reader runs in **failsafe mode** (`DwgReadOptions::failsafe()`): an undecodable object record is skipped, not fatal; `stats.record_stream_read == false` (damaged header or section
  map) means nothing was read and is an error with the reader's diagnostic. Notes list the number and types of skipped records.
- Every call into `acadrust` is wrapped in `catch_unwind` (third-party code may panic) -> `"the DWG reader failed on this file"`. This requires `panic = "unwind"`
  on native builds (never set `panic = "abort"` workspace-wide).
- Post-processing the bridge applies before our reader sees the DXF: `current_style_names`, `table_merges`, `table_style_rows`, `dimension_flags`, `drop_orphaned_dgn_components`
  (leftovers can number in the hundreds of thousands and blow the DXF limit), `add_header_vars`.
- In the product, DWG conversion is a **server endpoint** (`/api/v1/convert`, P6.2/P7.7): run the engine in a bounded blocking task with timeout and memory cap, stream progress,
  return notes, clear errors (size limit, damaged, unsupported pre-R13). The browser never links `acadrust`.
- DWG support is "read ~30%, write ~15%" in the source's own audit; do not promise fidelity in UI text; surface `read_notes`.
- Throughput of large DWG conversion is a known weakness (a 10 MB file once took minutes): benchmark before and after changes.

## 6. Tests: synthetic drawings only

Where: unit tests in `crates/io/src/tests.rs` (+ `dxf_read` etc.), integration tests in `crates/io/tests/<topic>.rs` (the source has ~60: `roundtrip_audit`, `dxf_versions`,
`codepages`, `skipped_records`, `mleader_roundtrip`, `hatch_pattern_def`, `xref_roundtrip`, `dwg_roundtrip_losses`, ...). Patterns to copy:

- **Hand-written DXF in the test** from a tiny helper (lines of `code value`), e.g. `roundtrip_audit.rs` writes a file "as another program might save it" with a made-up application
  `ACME` defining its own entity/object types; assert after `read_dxf` -> `write_dxf` -> `read_dxf` that unknown entities, xdata, dictionaries, reactors survive.
- **Generated drawings**: build a `Drawing` in code (`Drawing::new_metric()`, `d.add(&Space::Model, Common::default(), kind)`), cover every `EntityKind` and every table, write at **every version**
  (`for v in Version::ALL`) and as binary, read back, compare the model (`dxf_at_every_version_reads_back_the_same`), and compare **written bytes** of the second write to the first
  (idempotence: `write(read(write(d))) == write(d)` after the first normalisation).
- **DWG round trips** (native tests only, `#[cfg(not(target_arch = "wasm32"))]`): `write_with(.., "x.dwg", version)` then `read`: `dwg_at_every_version_reads_back`, `dwg_default_is_at_least_2004`.
  Dev-dependency on `acadrust` in `bidcad-io` tests to read our DWG as written is allowed (tests only).
- **Hostile files** (see `rust-never-crash` section 5.2): `hostile_dxf_does_not_panic` style literals (declared counts above data, bad spline degree, truncated ATTRIB, self-inserting block,
  absurd bulge) **plus** proptest/fuzz-style: truncation at every byte offset of a valid file, single-byte mutations with a fixed seed, huge group counts, `NaN`/`inf`/`1e308`
  values, handles `u64::MAX`, deeply nested dictionaries, 10 MB of one byte, gzip bomb for SVGZ, invalid UTF-8 in R2007+ files, every code page with garbage bytes. After a successful read, run
  `bidcad_render::build` and `extents` over the result: many crashes happen downstream.
- **Limits are tested**: set a small limit through the `*_with_limit` entry points (`parse_with_limit(bytes, 10)`, `Limits { max_dwg_bytes: 8, .. }`) and assert the typed error.
- **Exporters**: PDF/SVG/PNG are checked structurally (`svg.starts_with("<svg")`, PNG magic `\x89PNG`, PDF header/xref sanity, page count, layer OCGs, link annotations) and by golden
  fixtures built from synthetic drawings; PNG/raster comparisons use tolerance. `image_export_frames_window` shows the window/viewBox arithmetic being asserted exactly.
- **Fixtures**: text fixtures inline or under `crates/io/tests/data/` (the source keeps one small synthetic text file there). Binary fixtures are generated by the test, not committed.
  No file derived from a commercial application, ever (section 0).
- Never `unwrap()` outside tests; in tests it is allowed (`clippy.toml`).
- Scoped run: `scripts/test-scope.sh rust bidcad-io <filter>` / `bidcad-dxf` / `bidcad-dwg` (the last only on native).

## 7. Exporters: SVG, PNG, PDF, plot

All are pure Rust and wasm-safe (no system dependencies), driven by `bidcad_render::DisplayList` so they match the screen:
- **SVG** (`svg::export`, `export_window`, `export_window_with(.., transparency)`, `export_list`): polylines as `<polyline>`/paths with a `viewBox` equal to the window (no margin) or the extents
  plus margin; the default fits the extents. Import (`svg_read`): `quick-xml`, groups/transforms depth-bounded, `<a>/<switch>` containers, SVGZ with the inflate limit; unsupported elements skipped (`SKIP` list).
- **PNG** (`png`, `png_framed(d, space, w, h, window)`, `png_view`): `bidcad_render::build` with `transparency: true`, then the tiny-skia raster (`raster::render_png(&list, &View::fit(..), &RasterOptions)`).
  Cap `width`/`height` (refuse zero and absurd sizes; `width * height * 4` with `checked_mul`) before allocating a `Pixmap`.
- **PDF** (`pdf::pdf`, `pdf_sheets`, `pdf_items`, `plot`; `PdfOptions`): hand-written writer, flate via `miniz_oxide`, layers as optional content groups (`layers`, `include_off_layers`), hyperlinks
  from `PE_URL` xdata or `links`, embedded font subsets (`pdf/fonts.rs`) or text as geometry (`text_as_geometry`), paper sizes from `bidcad_render::PAPER_SIZES`, custom `paper_mm`,
  `fit`/`scale`/`center`/`offset`/`margins`/`window`, plot style table (`plot_style_table`; CTB/STB **text** readers exist, binary CTB/STB/PC3 are a tracked gap P9.5). The writer must keep
  paper size <= `MAX_SHEET_MM`, pages <= `MAX_PAGES`; `plot` takes JSON options (`{paper?, landscape?, fit?, lineweights?, ...}`) so it is reachable from `PLOT` and MCP; validate each key.
- In the browser, big exports run in the export worker (wasm `-Oz`); the engine's `deliver` hook hands the finished bytes to the main thread (see `wasm-bridge`).
- Fonts: the PDF/PNG/SVG text path uses `bidcad-fonts` (registry on the browser, system scan on server/CLI): register fonts before exporting or text silently falls back to the stroke font.
- Plots, exports and picks build with `Options { min_dash: 0.0, view: None }` (full detail, whole space) and `build_plot` (pens, per-prim layers); screen builds use `build`.

## 8. Procedure: add support for a new DXF entity/table/object

1. Read the relevant section of the public DXF reference; write a minimal synthetic DXF for it in a test (red).
2. Model: add the type to `bidcad-doc` (serde derive; `type_name`, `transform`, bounds in `entity_bounds`, picking/snaps if geometric).
3. Reader: map groups -> model in `dxf_read*` with caps and defaults; unknown subgroups still go to `foreign`.
4. Writer: model -> tags for every `Version` (some groups differ by version: e.g. R2000 has no true colour group 420 in some records; check the reference); keep ASCII and binary identical in content.
5. Update `MODELLED_KEYS`/`OWN_APPS` if it uses a dictionary or xdata.
6. Round-trip test at every version + binary + DWG bridge (native), hostile tests, idempotence test.
7. Renderer (`bidcad-render`), engine picking/snap/grips, and a command if it is user-creatable (`cad-command-authoring`).
8. Update `docs/parity.md` format rows and note any known loss in `read_notes`.

## 9. Pitfalls

- Treating `$ACADVER` as trustworthy: use `Version::for_acadver`; the file may say anything.
- `.parse::<f64>()` on a DXF value without the finite filter; `as usize` on a group-code integer.
- Writing a new feature to DXF but forgetting the DWG bridge (it consumes our R2000 text: check the feature survives it) and the `foreign` "modelled" lists (duplicates).
- Allocating from a declared count (HATCH `91`, SPLINE counts, TABLE rows) before reading that many items.
- Reading a whole 500 MB upload into a second `String` copy: decode in place or stream; the DXF reader's allocation is a multiple of input size - budget it.
- Depending on `HashMap` order when writing (non-deterministic output; breaks goldens and journal comparisons).
- Using `std::fs`, threads or `rayon` inside readers/writers (wasm): take `&[u8]`, return `Vec<u8>`.
- Committing a real-world drawing "just for a regression" - convert the failure into a minimal synthetic literal instead.
- Upgrading `acadrust` without rerunning the DWG round-trip suite and the licence/advisory checks (`cargo deny`); it must remain unmodified and behind `bidcad-dwg`.

Done when: synthetic round trips (all versions, ASCII + binary, DWG on native) green, hostile tests green, caps and notes in place, `foreign` lists updated, no real-world file added,
no spec-less behaviour guessed from GPL-licensed code, `cargo check --target wasm32-unknown-unknown -p bidcad-io -p bidcad-dxf` clean, `cargo xtask layers`/`assets`/`branding` clean,
no `unwrap/expect/panic`.
