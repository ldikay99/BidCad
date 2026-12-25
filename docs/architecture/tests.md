# Tests: which test proves which promise

State: 2026-12-25. Words as in the [glossary](glossary.md). The words **built**, **in progress** and **designed** are those of the [README](README.md). Which text counts is said there too. What is written here about tests was read in their source. No test was run to write it.

| You want to | Go to |
|---|---|
| Understand it without programming | [1](#1-how-bidcad-is-checked) |
| Know which test to write | [2](#2-the-kinds-of-tests) |
| Know what proves a promise, and what does not | [3](#3-the-promises-and-their-proof) |
| Know what stops a change | [4](#4-the-gate) |
| Know whether a test can fail at all | [5](#5-runs-that-take-a-defence-out) |
| Compare pictures, measure speed | [6](#6-pictures-and-speed) |
| Look at a build by hand | [7](#7-by-hand) |
| Act on a test that fails now and then | [8](#8-a-test-that-fails-now-and-then) |
| Know what nothing checks | [9](#9-gaps) |

## 1. How BidCad is checked

A test is a small program that uses BidCad and says whether the answer is right. BidCad has many of them. They run on the development computer.

```mermaid
flowchart TB
  change["Somebody changes BidCad"]
  own["Tests of the touched parts"]
  join["The orchestrator puts the changes together"]
  gate["The gate: all checks in a fixed order"]
  green["Passed: the change is kept and pushed"]
  red["Failed: the change goes back"]
  hand["A person looks at what no test sees"]
  change --> own
  own --> join
  join --> gate
  gate --> green
  gate --> red
  red --> change
  green --> hand
```

In words: who changes something runs the tests of what they touched. The orchestrator puts the changes together and runs the gate, which is every check in a fixed order. A change that passes is kept and pushed. A change that fails goes back. Then a person looks at what no test can see.

Three things to know:

- **Nothing runs by itself.** Somebody has to start the gate. There is no computer elsewhere that runs it at each change.
- **A passed test says only what it asks.** It does not say that a drawing looks good, or that a printer prints it at the right size.
- **The look by hand is not a rule today.** [Section 7](#7-by-hand) is the list for it.

## 2. The kinds of tests

From the smallest to the largest. Each is run under `scripts/heavy.sh`, which lets a few run at a time and ends one that hangs.

| Kind | What it finds | Where it lives | How it is started |
|---|---|---|---|
| **Text checks** | Wrong layout of the code, warnings, wrong types, a part that uses a part it may not use | everywhere | part of every command below, and of the gate |
| **Unit tests of the engine and the other Rust parts** | A function that answers wrongly | `crates/*/src` | `scripts/test-scope.sh rust <crate> [filter]` |
| **Tests of a whole Rust part** | Files, commands, geometry, pictures, the command-line program as a whole | `crates/*/tests`, `apps/cli/tests` | the same |
| **Database tests** | Somebody reaches what is not theirs, two people write at once, money that does not add up | `crates/server-core/tests/sql` | `scripts/test-db.sh run` around the command above |
| **Server tests** (in progress, P15.2b) | A call that is answered to the wrong person, a secret in a log | `apps/server/tests`, `crates/server-core/src` | the same, with the database |
| **Unit tests of the page** | A function of the page that answers wrongly | `*.test.ts` beside the code | `scripts/test-scope.sh ts <package> [file]` |
| **Browser tests of parts** | A panel, the worker, recovery, in a real browser with the real engine | `*.browser.test.ts(x)` | the same, after `cargo xtask wasm --dev` |
| **Engine tests inside a browser** | The engine as the browser builds it | `crates/wasm/tests/web.rs` | **no script and no stage of the gate starts them** |
| **Whole-app tests** | What a person does, from the first click to the file | `e2e/specs` | `scripts/test-scope.sh e2e <spec> [--project chromium]` |
| **Speed** | BidCad got slower or larger | `e2e/perf`, `crates/*/benches` | `scripts/perf.sh` |

**How many.** Counted on `main` on 2026-12-25 as lines of the source: 3643 lines that mark a Rust test (`#[test]` or `#[tokio::test]` under `crates`, `apps`, `xtask`), 2009 lines that begin with `it(` or `test(` in the tests of `packages` and `apps`, and 38 files in `e2e/specs`. Tests that are made by a loop or a macro are not counted this way.

**Who may run what** ([R-44](../../REGLAS.md)): a specialist runs only the tests of what it touches. Only the orchestrator runs everything. Some instructions to specialists still ask for the whole browser suite after a change on screen; R-44 counts.

**Careful: some tests pass without having run.** A database test without a database prints `NOT TESTED` and passes, unless `BIDCAD_REQUIRE_TEST_DB` is set. A test that needs a graphics card prints `no adapter: skipped` and passes. A film test without a video encoder prints that it was skipped and passes. Read the output, not only the colour.

### Which test to write for a change

| You change | Write |
|---|---|
| A command, or what it accepts | An example for the walk over all commands (`crates/engine/tests/all/registry_walk.rs`), and a test that looks at the result. The walk itself tries hostile values |
| Geometry | A test with numbers that can be checked by hand, in that part |
| Reading or writing a file | A round trip (write, read, compare) and a damaged or oversized file |
| Something on screen | A browser test of the part, and a whole-app spec when a person does it in several steps |
| A colour of the theme | Its pair of text and background in the contrast test (`packages/ui-kit/src/tokens.test.ts`) |
| A text on screen | Nothing new: `packages/i18n/test/catalogs.test.ts` finds a missing key |
| What is drawn by the card | Two pictures that must agree: card and processor, or the same thing made two ways |
| A table or a rule of the database | A check, and the entry that takes its defence out ([5](#5-runs-that-take-a-defence-out)) |
| A call of the server | A row in the isolation tests. A call without a row fails there |
| A bug | First the test that fails, then the fix |

Test drawings are made by the tests or by hand. A test does not wait a fixed time: it waits for an event. [Section 9](#9-gaps) names where this is not kept.

## 3. The promises and their proof

Only names of tests that exist are written. Where there is none, it says **nothing proves this**.

### What BidCad does today (built)

**Drawing and commands**

| Promise | Proven by | Not shown |
|---|---|---|
| A command does what it says and is one step of undo | `crates/engine/tests/all/registry_walk.rs`: `every_command_in_the_registry_works_or_is_a_known_gap`, `every_command_that_needs_parameters_has_an_example_or_is_listed`. `crates/engine/src/tests.rs`: `line_via_command_line`, `trim_line_between_edges`, `fillet_two_lines` | The geometry of the result of every command. A known gap in the list of the walk stays green |
| Broken or huge values are refused, BidCad does not stop | `registry_walk.rs`: `hostile_variants_of_every_example_never_panic_and_leave_no_trace`. `crates/engine/src/tests.rs`: `hostile_params_never_panic`. Also `huge_values.rs`, `non_finite_edits.rs`, `malformed_handles.rs` | Random input is tried in a few places only (12 `proptest!` blocks under `crates` on `main`, counted with `git grep`). No fuzzing is set up |
| Selecting, grips and typed distances work as on a desktop program | `e2e/specs/interaction.spec.ts`: "window, crossing, Shift+click and two-click windows select like the desktop", "dragging a line's end grip stretches it", "dynamic input takes a distance, Tab, an angle and Enter" | |
| Every entry of the menus does something | `packages/workbench/src/workbench/menus/menuWalk.browser.test.tsx`: "places every command with a menu path and every curated id in the registry" | That it does the right thing |

**Files and printing**

| Promise | Proven by | Not shown |
|---|---|---|
| A drawing saved and opened again is the same | `crates/io/src/tests.rs`: `dxf_roundtrip_preserves_entities`, `second_roundtrip_is_stable`. `crates/io/tests/all/dxf_versions.rs`: `dxf_at_every_version_reads_back_the_same`, `dwg_at_every_version_reads_back` | That another program reads it. BidCad reads its own files |
| What BidCad does not understand is kept; what a file cannot hold is said | `crates/io/tests/all/roundtrip_audit.rs`: `unknown_entities_in_model_paper_and_blocks_are_kept`, `saving_twice_writes_the_same_records`. `crates/engine/tests/all/save_reports_not_saved.rs`: `save_lists_the_entities_the_file_does_not_keep` | Real files of other programs. All test files are invented |
| A damaged or oversized file does no harm | `crates/io/src/tests.rs`: `hostile_dxf_does_not_panic`, `oversized_dwg_and_dxf_are_rejected_early`, `damaged_dwg_opens_partially_and_says_what_it_left_out` | |
| Open and save in the page | `e2e/specs/engine.spec.ts`: "opens a DXF with the file input, saves it as a download and re-opens it", "shows that DWG needs the server" | DWG inside the browser is in progress (P15.14a), with tests on its branch |
| Prints and plots come at their scale | `apps/cli/tests/all/pdf.rs`: `a_printed_drawing_comes_back_at_its_size`. `crates/io/tests/all/plot_styles.rs`: `print_ready_pdf_asks_for_actual_size_and_reports_its_paper`. `e2e/specs/plot.spec.ts`: "a page is set up as A3 landscape at 1:100 and a layout is plotted to PDF" | What a printer and its print dialog do. **Nothing proves this** |
| A PDF plan comes in at its true size | `crates/engine/tests/all/pdf_import.rs`: `a_sheet_comes_in_at_its_true_size`. `e2e/specs/pdf.spec.ts`: "imports the marked sheet of a PDF and undoes it at once" | PDF files made by other programs |

**3D, rooms and measures**

| Promise | Proven by | Not shown |
|---|---|---|
| A plan becomes a building | `crates/engine/tests/all/model3d_from_plan.rs`: `a_plan_becomes_a_house_in_one_step`. `crates/scene/tests/all/plan.rs`: `a_room_in_every_wall_style`, `a_house_drawn_carelessly`, `the_same_drawing_gives_the_same_result`. `crates/engine/tests/all/model3d_storeys.rs`: `nothing_is_built_while_a_question_is_open` | Plans drawn with other habits. All test plans are invented |
| What was changed by hand stays when the plan is built again | `crates/engine/tests/all/model3d_follow.rs`: `a_wall_moves_and_keeps_what_was_done_to_it`, `what_was_added_by_hand_is_never_touched` | |
| Solids, walls, doors and windows are right and are saved | `crates/engine/tests/all/model3d.rs`: `every_solid_has_its_volume`, `everything_survives_saving`. `model3d_building.rs`: `doors_and_windows_go_into_the_wall_under_the_point`. `crates/scene/tests/all/build_walls.rs`: `openings_are_cut_exactly` | |
| One sees the building, walks in it and opens doors | `e2e/specs/view3d.spec.ts`: "plan to furnished 3D, a render and a GLB". `walk.spec.ts`: "walk in by a click, by keys, not through a wall, and leave". `split-view.spec.ts`: "a wall moved in the plan moves in the 3D view beside it". `crates/scene/tests/all/walk.rs`: `walls_stop_and_one_slides_along_them` | How it looks |
| Rooms have the right area and name | `crates/scene/tests/all/plan.rs`: `a_room_in_every_wall_style`, `a_house_in_four_units`, `diagonal_walls`, `curved_walls`. `crates/engine/tests/all/model3d_building.rs`: `schedules_as_rows_and_as_a_table` | |
| Distance and area are measured right | `crates/engine/tests/all/measure_distance_snapping.rs`: `distance_uses_model_units_for_two_snaps_in_the_same_viewport`. `inquiry_keywords.rs`: `area_object_add_and_subtract_keep_a_running_total`. `inquiry_z.rs`: `dist_between_two_levels_gives_the_3d_distance_and_the_rise` | A measuring command in the page: no whole-app spec types one |

**Render and video**

| Promise | Proven by | Not shown |
|---|---|---|
| Light behaves as light does | `crates/raytrace/tests/all/energy.rs`: `no_surface_returns_more_light_than_it_gets`, `sunlight_on_a_floor_is_as_calculated`. `picture.rs`: `a_room_is_bright_and_clean_by_day_and_by_lamplight` | Whether a person finds the picture good |
| Card and processor give the same picture | `crates/raytrace-gpu/tests/all/finish.rs`: `the_card_and_the_processor_finish_alike` | Other cards than the one of the computer. Skipped without a card |
| A render can be stopped | `crates/raytrace/tests/all/limits.rs`: `a_render_can_be_cancelled`, `hostile_bytes_are_errors` | |
| A video has all its images and their colours | `crates/film/tests/all/main.rs`: `a_draft_has_the_images_and_the_length_of_the_tour`, `the_images_have_the_colours_of_the_picture`, `a_video_that_is_stopped_leaves_nothing_and_the_old_file`. `e2e/specs/timeline.spec.ts`: "an animation is made with keys on the timeline and becomes a video" | That a video player plays it |

**History and recovery after a crash**

| Promise | Proven by | Not shown |
|---|---|---|
| Undo takes back whole steps | `crates/engine/tests/all/undo_control.rs`: `mark_and_back_undo_to_the_mark`, `begin_end_group_is_one_undo_step` | |
| A changed drawing is saved by itself and offered after a stop | `crates/engine/tests/all/autosave.rs`: `a_changed_drawing_is_written_savetime_minutes_after_the_change`, `recovery_offers_files_of_apps_that_stopped` | |
| The engine stops, and the drawing is back | `packages/engine-client/test/engine.browser.test.ts`: "respawns after a crash and restores the drawing from the IndexedDB journal", "treats an engine that stops answering as crashed", "journals into IndexedDB and restores a previous page's work on request". `packages/workbench/src/engine/files.browser.test.tsx`: "offers to restore a previous page's unsaved drawing" | The same in the built page: no whole-app test breaks the engine. A browser closed by the system, a full browser storage |
| The installed page starts without a connection | `e2e/specs/pwa.spec.ts`: "starts again without a connection...". `apps/web/src/sw/core.test.ts` | Only in one browser family |
| Every step is kept as a record (in progress, P15.5a) | On the branch: `records_follow_each_other_and_say_what_happened`, `every_command_leaves_records_that_can_be_played_alone` | Not in `main` |

**MCP, keyboard, themes, screens**

| Promise | Proven by | Not shown |
|---|---|---|
| A program can draw, check and export over MCP | `crates/mcp/src/tests.rs`: `agent_draws_a_plate_with_holes`, `errors_are_tool_errors_not_crashes`. `crates/mcp/tests/all/model3d.rs`: `an_agent_makes_checks_looks_at_changes_and_exports_a_house` | A real AI program |
| An AI over the web may not undo or touch files (the list is built, nothing uses it yet) | `crates/mcp/src/web_tests.rs`: `ai_cannot_touch_undo`, `no_tool_takes_a_file`, `who_only_looks_changes_nothing`, `every_command_of_the_program_is_in_the_file_and_no_other` | The connection over the web is designed |
| Keys do what they should, and typing is never a shortcut | `packages/workbench/src/workbench/shortcuts/keymap.test.ts`: "never treats typing as a shortcut", "never binds a registry shortcut on a browser-reserved chord". `e2e/specs/engine.spec.ts`: "toggles ORTHO with F8" | That a whole drawing can be made with the keyboard alone. Screen readers: **nothing proves this** |
| Dark and light themes are whole and readable | `packages/ui-kit/src/tokens.test.ts`: "dark and light themes define the same colour tokens", "meets 4.5:1 text contrast in the ... theme" (one per theme). `packages/workbench/src/state/canvasTheme.browser.test.tsx`. `e2e/specs/smoke.spec.ts`: "theme toggle switches and persists across reloads, on the workbench root only" | How each dialog looks in each theme |
| Phones and tablets can use it | `e2e/specs/qa2/qa2-layout.spec.ts`, `qa2-touch.spec.ts`, `qa2-dialogs.spec.ts` | Known faults are marked as such and do not fail: some dialogs on a phone held sideways, the size of touch buttons. No real device |

### What the server promises (in progress or designed)

The database (P15.2a) comes into `main` together with this folder; no program uses it yet. The names marked P15.2b and P15.5e are on the branches of these tasks.

| Promise | Proven by | Not shown |
|---|---|---|
| A wall stands between companies, in the database (P15.2a) | `crates/server-core/tests/sql/walls.rs`: `wall_inside_company`, `companies_are_apart_too`, `the_wall_between_workspaces_holds_alone`, `who_left_reads_nothing` | The calls of the server that do the real work |
| The same wall, in the server program (P15.2b) | `apps/server/tests/isolation/main.rs`: `every_operation_has_a_case`, `the_server_holds_alone`. `crates/server-core/src/tenant_tests.rs`: `the_server_holds_when_the_database_does_not`, `the_database_holds_when_the_server_does_not` | Shown on example calls only. The real calls are not built |
| One account is open in one place | database: `sessions.rs`: `two_live_sessions_are_impossible`, `ten_logins_one_live`, `an_end_takes_everything_pending`. `pens.rs`: `one_pen_for_one_session` | Logging in, and being asked before the other place is closed: not built, **nothing proves this** |
| Seats are given only for what was paid | `people.rs`, `money.rs`: `an_order_gives_the_seats_it_paid_for`, `a_period_is_paid_once`, `a_paid_order_is_not_rewritten`. `crates/server-core/src/values.rs`: `the_prices_are_the_ones_of_the_owner` | The payment provider and its messages (designed): **nothing proves this** |
| A call sent twice acts once (P15.2b) | `crates/server-core/src/once_tests.rs`: `a_repeat_gets_the_same_answer_and_does_nothing`, `equal_requests_at_the_same_moment_act_once` | |
| Logs and figures hold no secrets and no names (P15.2b) | `apps/server/tests/api.rs`: `logs_hold_no_secret`, `figures_hold_no_names` | |
| The server program never draws (P15.2b) | `xtask/src/server.rs`: `server_has_no_engine` | |
| A file that was accepted is not lost or changed (P15.5e) | `crates/server-core/src/blobs/tests`: `the_folder_answers_like_the_memory`, `stopped_at_every_step`, `killed_at_any_moment`, `power_cut_after_each_step`, `a_real_disk_that_is_full_and_then_read_only`, `every_damage_is_noticed` | A real loss of power: the power cut is a model. A broken disk |
| Deleting at the right time; a copy of the database can be brought back | **nothing proves this** (designed) | |

## 4. The gate

`scripts/gate.sh` runs the stages in this order and stops at the first that fails. Only the orchestrator starts it.

| Stage | What it stops |
|---|---|
| `fmt` | Rust code that is not laid out as the rules say |
| `clippy` | Any warning, also the calls that could stop the program (`unwrap`, `panic` and the like) |
| `test` | A failing Rust test |
| `server` (in progress, P15.2b) | A failing server test with a real database, which the stage before lets pass; prepared queries that are out of date |
| `wasm` | A part that no longer builds for the browser |
| `xtask` | A forbidden use between parts, a file of the product without a known origin, a name that may not stand in the product, a server-only converter in the browser build, out-of-date types between engine and page |
| `supply` | A library with a known hole or a forbidden licence, an unused library |
| `ts` | Wrong layout, types or a failing test of the page, a diagram of the documents that cannot be drawn |
| `build` | A page that does not build, a part that grew past its size budget |
| `e2e` | A failing whole-app test |
| `cleanup` | Leftovers of the run |

Two things make a gate green that checked less than one thinks:

- **One browser.** By default `e2e` runs in Chromium only. `--browsers all` adds Firefox and WebKit, and only then is the engine built as it ships; else the sizes of the engine are not judged. The rule of when to run all three is D-17 in [REGLAS.md](../../REGLAS.md).
- **Skipped Rust stages.** `fmt`, `clippy` and `test` are skipped when no Rust input changed since the last green gate. On `main` the list of inputs does not name `apps/cli` and `apps/server`; P15.2b adds them.

A stage whose part does not exist prints `SKIP`. `scripts/test-scope.sh` is not the gate: it checks one part and does not say that the whole holds.

## 5. Runs that take a defence out

A test that cannot fail proves nothing. So for some protections the test is run a second time with the protection removed. It must fail, and it must say why. A test that stays green then looks at something else.

| Where | What is taken out | Is it in the repository |
|---|---|---|
| Database (P15.2a) | A wall, a guard or a lock, one at a time: 173 entries in `crates/server-core/tests/sql/defences.rs`, counted as the entries of its list. One test, `every_check_fails_without_its_defence`, runs them all and names the check that must notice and the words it must say | Yes, it runs with the database tests |
| Server frame (in progress, P15.2b) | One of the two walls: `the_server_holds_alone`, `the_server_holds_when_the_database_does_not` and its opposite. `a_way_past_the_rules_is_seen` | These pairs, yes. The task list speaks of more runs; no file that repeats them was found |
| File storage (in progress, P15.5e) | The protections of the storage code, one at a time | **No.** It was done with a script that is not in the repository |
| The page | `e2e/specs/csp.spec.ts`: "the violation detector really detects an inline style (negative control)" | Yes |
| Engine, renderer, files | Nothing | **Nothing proves** that their tests would notice |

## 6. Pictures and speed

### How pictures are compared

No reference picture is stored in the repository. A test makes two pictures in the same run and compares them. A value here is one colour channel of one point, from 0 to 255.

| Compared | Allowed difference | Where |
|---|---|---|
| Finished render, card and processor | No value by more than 3; fewer than 1 value in 1000 by more than 1 | `crates/raytrace-gpu/tests/all/finish.rs` |
| Surfaces of the 3D view, card and processor | A relative difference of 4 in 1000, except at 1 place in 500 | `crates/render-gpu/src/view3d/layer_tests.rs` |
| The same object made in two ways, 3D view | Fewer than 1 value in 500 by more than 6 | `crates/render-gpu/src/view3d/tests.rs` |
| The same object made in two ways, processor render | Fewer than 1 value in 100 by more than 3 | `crates/raytrace/tests/all/surfaces.rs` |
| Screenshots of the page, before and after a step | No tolerance: equal byte for byte or not. A test first waits until two in a row are equal | `e2e/specs/view3d-modes.spec.ts`, `split-view.spec.ts`, `fonts.spec.ts` |

Pictures to look at are written when a variable is set: `BIDCAD_VIEW3D_OUT`, `BIDCAD_RENDER_OUT`, `BIDCAD_SPLIT_SHOTS`, `BIDCAD_MODE_SHOTS`.

**Tests that need the graphics card:** the pictures of `crates/render-gpu` and `crates/raytrace-gpu`, and the speed runs of the page. Without a card the first two pass without having looked.

### Speed

`perf/budgets.json` holds 46 limits (27 of time, 15 of size, 4 of memory, counted by their kind in the file). `scripts/perf.sh` builds the page as it ships and judges them; see [performance.md](../performance.md). A limit is never raised in the change that breaks it.

**Times on a busy computer do not count.** They say how busy it was, not how fast BidCad is. So a time is measured only when the load is at most 4 before and at most 8 during (the two numbers in `budgets.json`). Else the result is `SKIP-LOADED`: not passed and not failed. The gate judges sizes, never times.

## 7. By hand

Before a build goes out. Tick each line, and write down the browser and the computer. This is a list for a person; no rule asks for it today.

- [ ] Draw the plan of a small house in 2D: walls, doors, dimensions, a hatch, a text. Snaps and grips feel right.
- [ ] Make it 3D from the plan. Walk in, open a door, look at the rooms and their areas.
- [ ] Print one sheet at a scale on real paper. Measure a known wall with a ruler.
- [ ] Make a picture with the graphics card and one without. Both look right.
- [ ] Make a film and play it in a player that is not BidCad.
- [ ] Open a DXF and a DWG that another program made. Save, and open them there again.
- [ ] Close the tab in the middle of work. Open again: the work is offered back.
- [ ] Do one drawing with the keyboard alone.
- [ ] Look at menus, dialogs and the drawing in the dark and in the light theme.
- [ ] A real tablet with fingers and a pen; a real phone held upright and sideways.
- [ ] Two browsers of different families, one of them not the one of the gate.
- [ ] Install the page, take the network away, start it.
- [ ] A large drawing: pan, zoom and draw. Nothing stutters.
- [ ] When the server comes: two places for one account, a purchase, a seat given and taken back.

**What runs today, and where nothing runs:**

| Browser | What runs |
|---|---|
| Chromium | Everything of the page, on the development computer |
| Firefox, WebKit | The whole-app tests, only when asked (`--browsers all`). No touch tests in Firefox; offline and file opening only in Chromium |
| Browsers of real phones and tablets | **Nothing.** Sizes and touch are imitated |
| Any browser on another operating system than that of the development computer | **Nothing** |

## 8. A test that fails now and then

It is a finding. It is never run again until it is green: the settings have no retries (`retries: 0`). A fault that shows only now and then in a test happens to people too.

The way to find it:

1. Keep the output of the failed run. Give every run an end, so that a hang fails with a place instead of waiting.
2. Run that one test alone, many times. Keep what it made when it was good and when it was bad.
3. Compare the good and the bad. Fix the cause in the product, not the test.
4. Write a test that makes the fault happen every time, or often enough to be seen.

**Example 1: an endless loop that looked like a test that never ended** (file storage, in progress, P15.5e, 2026-12-25). The list of files comes in pages. As the comment in the code says, a folder that cannot be read would end the page at the same place for ever. No line fails then; the run just does not finish. Now such a folder is passed by and not opened again. `a_workspace_that_cannot_be_read_is_told` asks for the list in pages of several sizes, fails when a page does not move on, and waits for each page only so long.

**Example 2: a graphics card that left holes** (2026-12-25; the fix comes into `main` together with this folder). The first picture of a new device sometimes missed pieces, about one time in ten (the figure in the comment of the test). Through the older way of talking to the card, some cards are not ready for their first picture. Waiting and empty pictures made it rarer, no more. Now a new device draws one picture for nobody and reads it back before the first real one: [`first` in offscreen.rs](../../crates/render-gpu/src/view3d/offscreen.rs). The test `view3d_first_picture_of_a_new_device_is_whole` starts 24 new devices and compares their first and second picture. It passes without looking when there is no card, and it covers pictures made without a window. Nothing tries the first picture in the page.

## 9. Gaps

Not solved here. **Heavy**: a promise can break and nobody knows. **Medium**: part of a promise is not looked at. **Light**: it costs time or trust, not yet a promise.

| Weight | Gap |
|---|---|
| Heavy | No green full gate is recorded after 2026-11-05. The gate's own note of its last green run names a commit of that day, and on 2026-12-25 `main` had 311 commits after it (`git rev-list --count`). The task list says that no 3D commit has passed the full gate (P11.41, open) |
| Heavy | Nothing runs the gate by itself. There is no CI (P0.8, open) |
| Heavy | Database, card and film tests pass without having run. The gate has no stage that insists on a database (P15.2b adds it) |
| Heavy | No test takes a person through logging in, one place, paying or getting a seat: none of it is built |
| Heavy | Nothing proves the printed size on paper, or that another program opens BidCad's files. All test files are invented |
| Medium | The default gate runs one browser and tests an engine built for testing, not the one that ships |
| Medium | Nothing runs the 12 tests of `crates/wasm/tests/web.rs` |
| Medium | No whole-app test breaks the engine in the built page to see the drawing come back |
| Medium | No real phone or tablet, no other operating system |
| Medium | No stored reference pictures: when both sides of a comparison change the same way, nobody is told. The look of the 2D drawing on screen is judged by a person only |
| Medium | The take-out runs of the file storage cannot be repeated from the repository. Engine, renderer and files have none |
| Medium | A real loss of power and a broken disk are not tried (P15.5e models them) |
| Medium | Times are judged only when somebody starts `scripts/perf.sh` on a quiet computer |
| Medium | No accessibility checker; screen readers are not tried |
| Light | The rule "no fixed waits" is not kept: 8 calls of `waitForTimeout` in 4 files under `e2e/specs` and `e2e/support` on `main` (counted with `git grep`), and fixed waits in browser tests of `packages/engine-client` |
| Light | Two parts, `film` and `pick`, do not switch on the rule that forbids calls which stop the program |
| Light | The walk over all commands keeps its known gaps green |
