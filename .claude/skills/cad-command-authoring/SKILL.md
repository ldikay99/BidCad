---
name: cad-command-authoring
description: Use when adding, changing, renaming or debugging a CAD command in bidcad-engine (a CommandSpec, its JSON form, its interactive prompt machine, aliases, menu path, shortcut, undo behaviour), or when exposing a command in the web UI menus, toolbars, i18n and parity docs.
---

# Authoring a CAD command, end to end

Plan references: `plan.md` §2.2 (engine surface), §5.5 ("everything is a command"), §10.2-10.3,
success criterion 2 (every source command id, alias and prompt exists in BidCad). The code you
write lives in `crates/engine/src/cmd/` (`bidcad-engine`, layer L4). The reference implementation is
in the source repository `/media/dikay/Disco F/cadcraft` (read-only); paths below are relative to
it and carry over unchanged to the renamed `bidcad-*` crates.

Always combine with `rust-never-crash` (hostile parameters, no panics) and
`test-driven-development` (write the failing test first).

## 1. Mental model

A command has **two faces that must agree**:

1. **JSON form** `run: fn(&mut Session, &Value) -> Result<Value>`. Called by
   `Session::execute(id, &params)`. Deterministic, **never opens a dialog and never prompts**. Used by
   the UI (dialogs call it), MCP, CLI scripts, LISP, the collaboration hub (op log!), journal replay and
   tests. It is the source of truth for what the command does.
2. **Interactive machine** `Factory = fn(&Session) -> Result<Box<dyn Interactive>>`, a state machine
   driven by `Session::start(name)` / `input(Input)` / `cmdline(text)`. It collects the same
   parameters via prompts and finally performs the same edit (ideally by calling the same helper the JSON
   form uses; `SelectRun` literally calls `(spec.run)(s, &json!({"handles": ..}))`).

Everything else (menus, toolbar buttons, shortcuts, aliases, the command line, MCP `list_commands`) is
generated from the `CommandSpec` metadata. The UI never implements CAD behaviour.

## 2. `CommandSpec` (crates/engine/src/cmd/mod.rs)

```rust
pub type Run     = fn(&mut Session, &Value) -> Result<Value>;
pub type Enabled = fn(&Session) -> std::result::Result<(), String>;   // Err(reason) = disabled
pub type Factory = fn(&Session) -> Result<Box<dyn Interactive>>;

pub struct CommandSpec {
    pub id: &'static str,          // lower-case command name, unique, stable forever
    pub label: &'static str,       // English display name (also the i18n key)
    pub menu: &'static [&'static str],   // ["Draw","Circle","Center, Radius"]; empty = not in menus
    pub shortcut: Option<&'static str>,  // "Ctrl+Z", "F8"
    pub aliases: &'static [&'static str],// ["c"]; lower-case
    pub params: &'static str,      // human-readable JSON schema, shown by list_commands
    pub enabled: Enabled,          // default `has_doc`
    pub run: Run,
    pub undoable: bool,            // default true
    pub interactive: Option<Factory>,
    pub transparent: bool,         // may run inside another command as 'name
}
```

Builder (all `const fn`, chainable): `CommandSpec::new(id, label, run)` then `.menu(&[..])`,
`.key("Ctrl+..")`, `.alias(&[..])`, `.params("..")`, `.enabled(f)`, `.noundo()`, `.interactive(f)`,
`.transparent()`. Real example (`cmd/draw.rs`):

```rust
CommandSpec::new("circle", "Circle", run_circle)
    .menu(&["Draw", "Circle", "Center, Radius"])
    .alias(&["c"])
    .params("{center, radius} | {center, diameter} | {p1, p2} | {p1, p2, p3}")
    .interactive(|_| Ok(Box::new(CircleM::default()))),
```

### Field rules
- **id**: the lower-case desktop command name (`line`, `pline`, `zoom`). Parity with the source ids is a
  product requirement, so never invent a different id for an existing command. Sub-forms use dotted ids
  (`circle.cd`, `circle.2p`, `circle.3p`, `ui.language`); dashed ids (`-linetype`) are the
  command-line (no dialog) variants. `find_command` lower-cases, so ids must be lower-case literals.
  Ids are public API: MCP, scripts, saved journals and the op log reference them. Never rename; add a new
  id and keep the old one as an alias spec (`file::alias_specs()` shows how).
- **label**: English, title case, no trailing punctuation. It is the key into the i18n catalogs.
- **menu**: path under the standard menu bar names (Draw, Modify, Annotate/Dimension, Format, Tools,
  View, Insert, File, Edit, Window, Help). Leaf label is the **last** path element; menus in the web UI
  are generated from this. A command that is only reachable by typing has `menu = &[]`.
- **shortcut**: only when the desktop workflow has one; the web shortcut system (P5.8) detects conflicts
  against this table, so do not add speculative shortcuts.
- **aliases**: the short names users type (`l`, `c`, `pl`, `co`). Must be unique across all specs
  (`resolve_alias` takes the first match after command names and the user's PGP aliases). Check with
  `grep -rn '"yourtoken"' crates/engine/src/cmd` or add to the registry test below.
- **params**: one line, JSON-ish, `?` for optional, `|` for alternative forms, units in text
  (`angle (degrees)`). It is user documentation: keep it exact; the JSON helpers' names must match.
- **enabled**: `has_doc` (default), `has_selection`, `always`, or a custom `fn(&Session) -> Result<(), String>`
  returning a human reason ("nothing selected"). `Session::execute` and `start` both refuse with
  `EngineError::Disabled(id, reason)`; the UI greys the item and shows `disabledReason`.
- **undoable**: default true -> `execute` snapshots `(doc, selection)` before and pushes a
  `Snapshot { label: spec.label, .. }` if the `Arc<Drawing>` pointer changed. Use `.noundo()` for
  commands that do not edit the drawing or that manage undo themselves (UNDO/REDO, file open/save, view
  commands, queries). A `noundo` command that swaps the document records no step.
- **transparent**: only view/inquiry commands that make sense mid-command (`zoom`, `pan`, `dist`, `id`,
  `osnap`...). `Session::start("'zoom")` suspends the running command and resumes it afterwards.

## 3. Parameter helpers (use them, do not hand-roll)

In `cmd/mod.rs` (all finite-checking; see `rust-never-crash`):

| Helper | Use |
|---|---|
| `f64_or(p, "key", default)` | optional number, non-finite -> default |
| `f64_req(cmd, p, "key")?` | required number -> `BadParams` "`key` (number) is required" |
| `size_param(cmd, p, "key", zero_ok)?` | optional **positive** size; absent/null -> `None`; bad -> `BadParams` (never clamps) |
| `bool_or(p, "key", default)` | optional flag |
| `str_param(p, "key") -> Option<&str>` | optional string |
| `point_value(&Value)` | `[x,y]`, `{x,y}` or `"x,y"` / `"@dx,dy"` / `"d<a"` text -> finite `Vec2` |
| `point_param(p,"key")`, `point_req(cmd,p,"key")?`, `points_param(p,"key")` | point / required point / list of points (all-or-nothing) |
| `targets(s, p)?` | `handles` (hex strings or numbers) or `handle`, **else the current selection**; an unreadable handle is an error, never a silent fallback |
| `distinct_points(&pts)` | drop consecutive repeats (zero-length segments) |
| `bad(cmd, msg)` | build `EngineError::BadParams` |
| `ok()` | `Ok(Value::Null)` |

Conventions for parameter names (keep consistent so UI dialogs, MCP and scripts are predictable):
`center`, `radius`, `diameter`, `p1/p2/p3`, `base`, `from`/`to`, `delta: [dx,dy]`, `angle` in **degrees**
in JSON (`to_radians()` at the edge) and radians internally, `factor`, `distance`, `side: [x,y]`,
`handles: [hex]`, `closed`, `copy`, `count`, `layer`, `name`. Return values are JSON objects the caller
can use: `{ "handle": "1A" }`, `{ "handles": [...] }`, `{ "moved": n }`, optional `"message"` (the interactive
`SelectRun` echoes it to the command line).

Mutating the drawing (never touch `Drawing` internals directly from a command if a helper exists):
- add: `s.add_entity(kind)?` (applies current layer/colour/linetype/lineweight from CLAYER, CECOLOR,
  CELTYPE, CELWEIGHT, annotative scale) -> `Handle`; shape builders in `cmd/helpers.rs`: `line(a,b)`,
  `circle(c,r)`, `arc(&a)`, `lwpoly(verts, closed)`, `rect_vertices(a,b)`, `polygon_vertices(..)`.
- modify: `s.doc_mut()?.modify_entity(handle, |e| e.kind.transform(&m))?`; bulk transform/copy:
  `modify::transform_entities(s, &hs, &Mat3, copy)` (skips locked layers, returns changed handles).
- header vars: `s.doc_mut()?.header.set_f64("CIRCLERAD", r)`; settings: `sysvars`.
- log lines: `s.echo(msg)` (command history; capped at 5000).
- Do **not** push undo steps yourself and do **not** bump `revision`: `execute`/`finish` do it. Commands
  run by a LISP routine are grouped into one step automatically (`lisp_groups_undo`).
- After every command the engine runs `after_command` (groups pruned, constraints re-solved,
  associative dims/hatches updated) inside the same undo step; a new post-pass is added there once.
- Undo = whole-`Arc<Drawing>` snapshots (copy-on-write `EntityStore`), so a command may freely clone/modify;
  it does not hand-write inverse operations. A failed command is restored for panics
  (`catch_unwind`) and for NaN/inf results (`refuse_non_finite`); for ordinary errors **validate before
  mutating**.

## 4. The `Interactive` trait (crates/engine/src/prompt.rs)

```rust
pub trait Interactive: Send {
    fn name(&self) -> &'static str;                         // UPPER-CASE display name, e.g. "CIRCLE"
    fn prompt(&self, s: &Session) -> Prompt;                // pure; called every frame
    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step>;
    fn begin(&mut self, _s: &mut Session) -> Result<Step> { Ok(Step::Continue) } // once at start
    fn preview(&self, _s: &Session, _cursor: Vec2) -> Vec<EntityKind> { Vec::new() }   // rubber band
    fn preview_objects(&self, _s: &Session, _cursor: Vec2) -> Vec<Entity> { Vec::new() } // own properties
    fn drag(&self, _s: &Session, _cursor: Vec2) -> Option<Drag> { None }  // one-transform previews
    fn editing_mtext(&self) -> Option<MText> { None }
}
pub enum Step { Continue, Done, Cancel }
```

Rules:
- `prompt`, `preview`, `preview_objects`, `drag` are **pure and cheap** (`&self`, `&Session`): they run on
  every pointer move in the engine worker. No allocation storms, no document mutation, no logging. Build
  previews from the machine's own fields plus `cursor`.
- `begin` handles "pickfirst": if there is a selection and `s.settings.pickfirst`, `SelectPhase::begin(s)`
  returns a phase that is already `done`, and the command may finish in `begin` (return `Step::Done`).
- `input` returns `Ok(Step::Continue)` to keep prompting, `Done` when finished (the engine then pushes the
  single undo step and runs `after_command`), `Cancel` for Esc. **Invalid input returns
  `Err(EngineError::Other("message"))`**: the engine echoes it and re-prompts; the command survives (matches
  desktop behaviour). Only `EngineError::Internal` aborts and restores the drawing.
- The drawing may be edited as the command goes (LINE adds a segment per point); all of it is one undo
  step because `Running` stores `before` (the `Arc<Drawing>` at start).
- Never read the wall clock or random numbers; the journal replays JSON forms, but determinism of the
  interactive result must match too.
- Machines are wrapped in `guard::Guarded` automatically (`Session::start`); you do not add `catch_unwind`.
- Delegate to another machine with a field `delegate: Option<Box<dyn Interactive>>` (CIRCLE's `Ttr`): in
  every method `if let Some(d) = &self.delegate { return d.prompt(s) }` first.
- Reusable building blocks in `cmd/machines.rs`: `SelectPhase` ("Select objects:" with Remove/Add/Undo and
  pickfirst), `SelectRun::new(id, name)` / `::single(..)` / `::repeat(..)` (select, then call the JSON
  form with `{handles}`), `number(&str) -> Option<f64>` (units-aware), plus `SelectThen`/`DisplaceM` in
  `cmd/modify.rs` for base-point/displacement commands. Prefer them over custom selection code.

### `Prompt` and `Input`

```rust
Prompt::new("Specify center point for circle", Accept::POINT)
    .kw(&["3P", "2P", "Ttr (tan tan radius)"])      // keywords
    .base(p)            // rubber-band origin: enables ortho/polar/direct-distance entry
    .corner(p)          // base is a rectangle corner: ortho does not bend it
    .distance()         // asks for a distance from base; point answers = distance
    .deferred()         // resolves deferred tangent/perpendicular snaps (Input::Deferred)
    .default("0.5000")  // shown as <0.5000>; Enter takes it (you implement what Enter does)
    .picker(Picker::HatchPattern(name))   // UI may show a visual chooser; answer arrives as Input::Text
    .grip((handle, idx))                  // dynamic-input dims for a stretched grip
```
`Accept` flags: `POINT`, `POINT_OR_NUMBER`, `NUMBER`, `TEXT`, `SELECT` (point, select, enter);
all have `enter: true`. The prompt line is `Prompt::display()`: `"Specify next point or [Undo/Close] <x>:"`
(a message ending in `?` renders `" ["` instead of `" or ["`). `raw` shows the text verbatim (LISP).

`Input` (serde `{kind, value}` camelCase, goes over the worker protocol): `Point(Vec2)`,
`Deferred(SnapHit-ish)`, `Keyword(String)`, `Text(String)`, `Pick(Vec<Handle>)`, `Enter`, `Cancel`.
What arrives when the user types (`Session::typed`): empty -> `Enter`; text matching a keyword ->
`Keyword(<the keyword string exactly as in .kw()>)`; at a point prompt, parseable coordinates
(`3,4`, `@1,2`, `@5<90`, `#1,1`, `*3,4`) -> `Point`; a bare number at a `POINT_OR_NUMBER`/`NUMBER`
prompt -> `Text("5")` (parse with `number(&t)`); otherwise `Text`.

### Keyword conventions
- Written as in the prompt with the **shortcut letters capitalised**: `"Undo"`, `"Close"`, `"3P"`,
  `"Ttr (tan tan radius)"`. `Prompt::match_keyword` accepts the full word, the capital-letter shortcut
  (`U`), or an unambiguous prefix, case-insensitively; a whole keyword or its shortcut wins over a prefix
  of another keyword. Digits count as shortcut characters.
- In `input`, match on the **exact string you passed to `.kw()`** (`Input::Keyword(k) if k == "Undo"`).
  Define the strings as `const`s when used in several places (prompt and input) so they cannot drift.
- Keywords are matched against the English source text. The UI translates what it **displays**, but typing
  `_M` (underscore + English name) always works, which scripts and LISP rely on. Never localise inside the
  engine.
- Two keywords must not share a shortcut letter at the same prompt; choose capitals accordingly.
- Prompt messages follow the desktop wording ("Specify center point for circle", "Select objects",
  "Specify radius of circle"); errors use the desktop phrases ("Requires numeric distance or second
  point.", "Value must be positive and nonzero.").

## 5. Registration

1. New module? Add `mod square;` in `cmd/mod.rs` (private unless the UI needs it) **and**
   `v.extend(square::specs());` in `command_specs()`. Order matters only for duplicate-id resolution
   (`find_command` returns the first match) - there must be no duplicate id.
2. `pub fn specs() -> Vec<CommandSpec> { vec![ CommandSpec::new(..)..., ] }` in the module.
3. Group related commands per module (`draw`, `modify`, `layer`, `view`, ...). Do not grow
   `draw.rs`/`modify.rs` further; use a new module for new families.
4. Registry is process-global (`OnceLock<Vec<CommandSpec>>`); `fn` pointers only (no capturing closures):
   `|_| Ok(Box::new(M::default()))` is fine because it captures nothing.

## 6. Worked example: SQUARE (centre + half side)

`square {center, size, rotation?}` draws a closed `LwPolyline`. Interactive: centre point, then the half
side typed as a number **or** picked as a point (its distance from the centre), with a `Rotation` keyword.

```rust
// crates/engine/src/cmd/square.rs
use bidcad_geom::{PolyVertex, Vec2};
use serde_json::{Value, json};

use super::helpers::*;
use super::machines::number;
use super::*;
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

const KW_ROTATION: &str = "Rotation"; // one const for .kw() and the match arm

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec::new("square", "Square", run_square)
        .menu(&["Draw", "Rectangle", "Square"])
        .alias(&["sq"])
        .params("{center, size (half side), rotation?: degrees}")
        .interactive(|_| Ok(Box::new(SquareM::default())))]
}

fn square_vertices(c: Vec2, h: f64, rot: f64) -> Vec<PolyVertex> {
    [(-h, -h), (h, -h), (h, h), (-h, h)].into_iter().map(|(x, y)| PolyVertex::new(c + Vec2::new(x, y).rotate(rot))).collect()
}

/// Shared by both faces. Validates BEFORE touching the drawing.
fn make_square(s: &mut Session, c: Vec2, h: f64, rot: f64) -> Result<bidcad_doc::Handle> {
    if !(h.is_finite() && h > 1e-12 && rot.is_finite()) {
        return Err(bad("square", "size must be positive"));
    }
    s.add_entity(lwpoly(square_vertices(c, h, rot), true))
}

fn run_square(s: &mut Session, p: &Value) -> Result<Value> {          // JSON face: never prompts
    let c = point_req("square", p, "center")?;
    let h = size_param("square", p, "size", false)?.ok_or_else(|| bad("square", "`size` (positive number) is required"))?;
    let h = make_square(s, c, h, f64_or(p, "rotation", 0.0).to_radians())?;
    Ok(json!({ "handle": h.hex() }))
}

#[derive(Default)]
struct SquareM { center: Option<Vec2>, rotation: f64, asking_rotation: bool }

impl Interactive for SquareM {
    fn name(&self) -> &'static str { "SQUARE" }

    fn prompt(&self, _s: &Session) -> Prompt {
        match (self.center, self.asking_rotation) {
            (None, _) => Prompt::new("Specify center point of square", Accept::POINT),
            (Some(c), true) => Prompt::new("Specify rotation angle", Accept::POINT_OR_NUMBER).base(c),
            (Some(c), false) => Prompt::new("Specify half side of square", Accept::POINT_OR_NUMBER).kw(&[KW_ROTATION]).base(c).distance(),
        }
    }

    fn input(&mut self, s: &mut Session, i: Input) -> Result<Step> {
        let Some(c) = self.center else {
            return match i {
                Input::Point(p) => { self.center = Some(p); Ok(Step::Continue) }
                Input::Enter | Input::Cancel => Ok(Step::Cancel),
                _ => Err(EngineError::Other("Specify the center point.".into())),
            };
        };
        let positive = |_| EngineError::Other("Value must be positive and nonzero.".into());
        match i {
            Input::Keyword(k) if k == KW_ROTATION => { self.asking_rotation = true; Ok(Step::Continue) }
            Input::Text(t) if self.asking_rotation => {
                let deg = number(&t).ok_or_else(|| EngineError::Other("Requires a numeric angle.".into()))?;
                (self.rotation, self.asking_rotation) = (deg.to_radians(), false);
                Ok(Step::Continue)
            }
            Input::Point(p) if self.asking_rotation => { (self.rotation, self.asking_rotation) = (c.angle_to(p), false); Ok(Step::Continue) }
            Input::Point(p) => { make_square(s, c, c.dist(p), self.rotation).map_err(positive)?; Ok(Step::Done) }
            Input::Text(t) => {
                let h = number(&t).ok_or_else(|| EngineError::Other("Requires numeric distance or second point.".into()))?;
                make_square(s, c, h, self.rotation).map_err(positive)?;   // Err => message + re-prompt
                Ok(Step::Done)
            }
            Input::Enter | Input::Cancel => Ok(Step::Cancel),
            _ => Ok(Step::Continue),
        }
    }

    fn preview(&self, _s: &Session, cursor: Vec2) -> Vec<bidcad_doc::EntityKind> {   // pure, cheap
        let Some(c) = self.center else { return Vec::new() };
        if self.asking_rotation { return vec![line(c, cursor)]; }
        let h = c.dist(cursor);
        if h.is_finite() && h > 1e-12 { vec![lwpoly(square_vertices(c, h, self.rotation), true)] } else { Vec::new() }
    }
}

#[cfg(test)]
#[path = "square_tests.rs"]
mod tests;
```

Registration in `cmd/mod.rs`: add `mod square;` with the other `mod` lines and `v.extend(square::specs());`
inside `command_specs()` (after `draw2::specs()`).

Tests (`cmd/square_tests.rs`, same style as `cmd/draw2_tests.rs`):

```rust
use bidcad_doc::EntityKind;
use bidcad_geom::Vec2;
use serde_json::json;
use crate::{Input, Session};

fn last(s: &Session) -> EntityKind { s.doc().unwrap().model.last().unwrap().kind.clone() }

#[test]
fn square_json_and_command_line_agree() {
    let mut s = Session::new();
    s.execute("square", &json!({"center": [0, 0], "size": 2})).unwrap();
    let json_result = last(&s);
    s.cmdline("square 0,0 2").unwrap();               // centre, then half side typed as a number
    assert_eq!(last(&s), json_result);                // both faces produce the same entity
    s.cmdline("sq 0,0 2,0").unwrap();                 // alias + picked point (distance 2)
    assert_eq!(last(&s), json_result);
    assert!(s.running.is_none());
}

#[test]
fn square_rejects_bad_values_and_leaves_the_drawing_alone() {
    let mut s = Session::new();
    for p in [json!({"center":[0,0],"size":0}), json!({"center":[0,0],"size":-1}), json!({"center":[0,0]}),
              json!({"size":1}), json!({"center":[0,0],"size":"x"})] {
        assert!(s.execute("square", &p).is_err(), "{p}");
    }
    assert_eq!(s.doc().unwrap().model.len(), 0);
}

#[test]
fn square_prompts_keywords_preview_undo_cancel() {
    let mut s = Session::new();
    s.start("square").unwrap();
    assert!(s.prompt_text().contains("Specify center point of square"));
    s.input(Input::Point(Vec2::new(5.0, 5.0))).unwrap();
    assert!(s.prompt_text().contains("[Rotation]"));
    assert!(!s.preview(Vec2::new(6.0, 6.0)).is_empty());
    s.input(Input::Keyword("Rotation".into())).unwrap();
    s.input(Input::Text("45".into())).unwrap();
    s.input(Input::Text("2".into())).unwrap();
    assert!(s.running.is_none() && s.doc().unwrap().model.len() == 1);
    s.undo().unwrap();                                 // one command = one undo step
    assert_eq!(s.doc().unwrap().model.len(), 0);
    s.start("square").unwrap();
    s.input(Input::Point(Vec2::ZERO)).unwrap();
    s.cancel();
    assert!(s.running.is_none() && s.doc().unwrap().model.len() == 0);
}
```
The registry-wide tests in `src/tests.rs` (`hostile_params_never_panic`,
`every_interactive_command_starts_and_cancels`) pick the new command up automatically. Scoped run:
`scripts/test-scope.sh rust bidcad-engine square`.

## 7. Testing guide

- **JSON form**: success, each alternative form, each missing/invalid parameter (one assertion per failure
  mode), `handles` vs selection fallback, locked layers, result shape.
- **Interactive**: `s.cmdline("name arg arg")` (spaces end inputs, empty = Enter, `cmd {json}` runs the JSON
  form), `s.script(..)` for multi-line sessions, or `s.start(name)` + `s.input(Input::..)`. Assert
  `s.prompt_text()` per step, `s.running.is_none()` at the end, `s.log.last()`, `s.preview(cursor)`.
- **Undo**: one command = one step (`s.undo()` / `s.redo()`); **agreement** of both faces; **disabled**
  (`Disabled` error, nothing started); **hostility** (`1e308`, thousands of points, huge `count`).
- Process-wide statics (aliases, `OnceLock` hooks such as `set_io`) make tests order-dependent: serialise with
  a `static ONE_AT_A_TIME: Mutex<()>` as `crates/engine/tests/aliases.rs` does.
- Unit tests sit beside the module (`#[path = "x_tests.rs"] mod tests;`); public-API behaviour tests live in
  `crates/engine/tests/<topic>.rs`.
- A new entity kind also needs `bidcad-render` (DisplayList test), `bidcad-io` (DXF round trip) and the
  picking/snap code in `engine/snap.rs`.

## 8. Exposing the command in the web UI

The UI consumes `registry.commands` (protocol method) which is `CommandSpec::info(&Session)`:
`CommandInfo { id, label, menu: [..], shortcut, aliases, params, interactive, enabled, disabledReason }`
(serde camelCase; TypeScript type generated into `packages/protocol` by `cargo xtask types`; never
hand-written). Steps:

1. **Nothing to code for the command line**: typing the id or alias works as soon as it is registered;
   autocomplete reads `registry.commands`.
2. **Menus**: the menu bar is generated from `menu` paths + a curated layout JSON in
   `packages/workbench/src/workbench/menus/` (ordering, separators, icons). Add the leaf to the curated layout only
   if you need a specific position/separator; otherwise it appears by path.
3. **Toolbars / tool sets**: curated in `packages/workbench/src/workbench/toolbars/`; an entry is
   `{ command: "square", icon: "draw.square" }`. A button calls `engine.startCommand(id)`; it never
   contains geometry logic. Icons are original SVGs in `packages/ui-kit/icons` (no vendor artwork).
4. **Dialogs**: if the desktop command shows a dialog, the React dialog collects values and calls
   `cmd.execute {id, params}` with the JSON form; the interactive path (`cmd.start`) remains the
   command-line experience. Never duplicate the logic in TypeScript.
5. **i18n**: the English `label`, menu path elements, prompt messages and keyword display strings are
   catalog keys in `packages/i18n` (English source text = key; `es` first). Add rows for every new
   user-visible string: label, menu names, prompt messages, error messages. Command ids, aliases,
   keyword *input* strings and drawing data are never translated. Placeholder style `{n}`; plurals through
   `Intl.PluralRules`.
6. **Enabled state**: the UI shows `enabled`/`disabledReason` from the registry in the `StateDelta`
   refresh; do not re-implement conditions in React.
7. **Parity docs**: update `docs/parity.md` (generated by `cargo xtask parity` from the registry plus the
   curated catalogue of desktop menu leaves). A new command either closes a row ("done: command id,
   interactive: yes/no, JSON: yes/no, UI: menu/toolbar/dialog") or adds one. The automated parity test
   (task P5.9) walks `registry.commands`, starts every interactive command and cancels it; it must stay
   green.
8. **MCP / CLI**: `list_commands` and `bidcad-cli commands` read the same registry; `params` is what the
   agent sees, so keep it accurate.
9. **Protocol impact**: a new command needs no protocol change. A new *prompt feature* (new `Prompt`
   field, new `Input` kind, new `Picker`) does: follow `wasm-bridge`.

## 9. Pitfalls and checklist

Pitfalls:
- Mutating, then validating: the failed command leaves a half-edited drawing and a stray undo step.
- Parsing JSON by hand (`p["radius"].as_f64().unwrap()`): use the helpers.
- Angle units: JSON degrees, internal radians.
- Selection fallback: `targets()` falls back to the selection; destructive commands must not silently act
  on a stale selection from another command - call `s.set_selection(Vec::new())` after interactive picks
  as `SelectRun` does.
- Holding state across inputs by `Handle` only: re-fetch each time (the user can `U`ndo mid-command).
- Preview doing real work (re-tessellating huge sets per mouse move): use `drag()` for single-transform
  previews so the renderer draws uploaded geometry under a matrix instead of rebuilding.
- Forgetting the pickfirst path in `begin`.
- Aliases colliding with existing ones, or shadowing a command name.
- Keyword strings differing between `.kw()` and `input` match arms.
- A command that opens a dialog from the JSON form. Programmatic calls never open dialogs.
- `noundo` on a command that edits the drawing (edits are then not undoable and break journal replay).

Done when:
- [ ] `CommandSpec` complete (id, label, menu, aliases, params, shortcut, enabled, undo flag), registered once.
- [ ] JSON form validated, finite-checked, deterministic, no dialogs; interactive form agrees with it.
- [ ] Prompt wording and keywords match the desktop behaviour; invalid input re-prompts.
- [ ] Tests: JSON, interactive (`cmdline` script), undo, cancel, disabled, hostile; scoped run green.
- [ ] i18n rows (en + es), curated menu/toolbar entry if needed, `docs/parity.md` row, types regenerated if
      protocol touched (`cargo xtask types`).
- [ ] No `unwrap/expect/panic`, clippy clean for the crate.
